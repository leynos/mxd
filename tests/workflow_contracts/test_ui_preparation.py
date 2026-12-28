"""Exercise the UI build handoff at the Make and nextest process boundaries."""

import os
import pathlib
import re
import subprocess
import tempfile

import pytest
from hypothesis import given, strategies as st

from ci_workflow_reader import REPO_ROOT, repository_documents
from test_rstest_bdd_ui_gate import CARGO_STUB, TARGET, _nextest_config


@pytest.mark.parametrize("runner", ["nextest", "cargo"])
@pytest.mark.parametrize("failure", ["fetch", "warm", ""])
def test_offline_order(tmp_path: pathlib.Path, runner: str, failure: str) -> None:
    """Observe fetch, preparation and consumption from a grandchild of Make."""
    cargo = tmp_path / "cargo"
    cargo.write_text(CARGO_STUB, encoding="utf-8")
    cargo.chmod(0o755)
    events = tmp_path / "events"
    result = subprocess.run(
        ["make", "-j2", f"CARGO={cargo}", "MAKECMDGOALS=", TARGET],
        cwd=REPO_ROOT,
        capture_output=True,
        timeout=120,
        env={
            **os.environ,
            "CARGO_NET_OFFLINE": "false",
            "RUNNER": runner,
            "MXD_UI_RELEASE": "1" if runner == "cargo" else "0",
            "FAIL": failure,
            "EVENTS": str(events),
            "RECORDED": str(tmp_path / "recorded"),
        },
    )
    assert (result.returncode != 0) == bool(failure), result.stderr
    fetch, *runs = events.read_text().splitlines()
    assert fetch == "false fetch --locked", fetch
    assert len(runs) == {"fetch": 0, "warm": 1, "": 2}[failure], runs
    for index, run in enumerate(runs):
        offline, command, *args = run.partition(" -- ")[0].split()
        assert command == ("nextest" if index and runner == "nextest" else "test"), (
            runner,
            failure,
            run,
        )
        assert "--offline" in args and "--locked" in args, args
        assert offline == "true", run
        assert ("--release" in args) == (runner == "cargo"), args


@pytest.mark.parametrize("failure", ["warm", ""])
def test_direct_setup(tmp_path: pathlib.Path, failure: str) -> None:
    """Direct nextest must publish offline readiness only after a real warm-up."""
    cargo = tmp_path / "cargo"
    cargo.write_text(CARGO_STUB, encoding="utf-8")
    cargo.chmod(0o755)
    handoff = tmp_path / "nextest.env"
    handoff.touch()
    events = tmp_path / "events"
    setup = _nextest_config()["scripts"]["setup"]["warm-rstest-bdd-ui"]
    result = subprocess.run(
        setup["command"],
        cwd=REPO_ROOT,
        capture_output=True,
        timeout=120,
        env={
            **os.environ,
            "CARGO": str(cargo),
            "NEXTEST_ENV": str(handoff),
            "NEXTEST_RUN_ID": "probe",
            "FAIL": failure,
            "EVENTS": str(events),
            "RECORDED": str(tmp_path / "recorded"),
            "RUSTFLAGS": "--cfg probe",
            "CARGO_BUILD_TARGET": "aarch64-unknown-linux-gnu",
            "MXD_UI_RELEASE": "1",
            "CARGO_NET_OFFLINE": "false",
            "NESTED_BUILDS_PREPARED": "1",
        },
    )
    assert (result.returncode != 0) == bool(failure), result.stderr
    if failure:
        assert not handoff.read_text(), "failed setup published evidence"
    else:
        fields = dict(line.split("=", 1) for line in handoff.read_text().splitlines())
        assert fields == {
            "CARGO_NET_OFFLINE": "true",
            "MXD_UI_RUN": "probe",
            "MXD_UI_SESSION": "probe",
            "NESTED_BUILDS_PREPARED": "0123456789abcdef",
        }, result
    fetch, warm = events.read_text().splitlines()
    assert fetch == "true fetch --locked" and warm.startswith("true test "), warm
    assert "--release" in warm.split(), warm


@pytest.mark.parametrize(
    ("receipt", "reason"),
    [
        ("fedcba9876543210", b""),
        ("0123456789abcdef", b"does not match"),
        ("0123456789abcde", b"Missing UI warm-up evidence"),
        ("0123456789ABCDEF", b"Missing UI warm-up evidence"),
    ],
)
def test_make_receipt(tmp_path: pathlib.Path, receipt: str, reason: bytes) -> None:
    """Publish only a well-formed receipt for this run."""
    log = tmp_path / "warm.log"
    log.write_text(f"MXD_UI_READY={receipt}\n", encoding="utf-8")
    handoff = tmp_path / "nextest.env"
    handoff.touch()
    setup = _nextest_config()["scripts"]["setup"]["warm-rstest-bdd-ui"]
    result = subprocess.run(
        setup["command"],
        cwd=REPO_ROOT,
        capture_output=True,
        timeout=120,
        env={
            **os.environ,
            "MXD_UI_RUN": str(log),
            "NESTED_BUILDS_PREPARED": "fedcba9876543210",
            "NEXTEST_ENV": str(handoff),
            "NEXTEST_RUN_ID": "probe",
        },
    )
    if not reason:
        assert result.returncode == 0, result.stderr
        assert dict(
            line.split("=", 1) for line in handoff.read_text().splitlines()
        ) == {
            "MXD_UI_SESSION": "probe",
            "MXD_UI_RUN": str(log),
            "CARGO_NET_OFFLINE": "true",
            "NESTED_BUILDS_PREPARED": receipt,
        }, "successful setup must publish exactly the expected handoff fields"
        return
    assert result.returncode != 0, "accepted a stale receipt"
    assert not handoff.read_bytes(), "stale setup published evidence"
    assert reason in result.stderr, result
    assert b"make test-rstest-bdd-ui" in result.stderr, result


@given(
    st.one_of(
        st.text().filter(lambda s: "\n" not in s),
        st.from_regex("[0-9a-f]{16}", fullmatch=True),
    )
)
def test_receipt_line(value: str) -> None:
    """Only a full lowercase hexadecimal receipt is valid on one log line."""
    with tempfile.NamedTemporaryFile() as log:
        log.write(f"MXD_UI_READY={value}\n".encode())
        log.flush()
        result = subprocess.run(
            ["sh", "scripts/ui-setup.sh", "receipt", log.name],
            cwd=REPO_ROOT,
            capture_output=True,
            timeout=10,
        )
    assert (result.returncode == 0) == bool(re.fullmatch("[0-9a-f]{16}", value)), result


def test_offline_consumers() -> None:
    """Every CI test and coverage consumer must pass offline mode to children."""
    documents = repository_documents()
    coverage = [
        "Build wireframe server for coverage",
        "Generate coverage for SQLite",
        "Generate coverage for Postgres",
    ]
    for file, job, names in [
        ("ci.yml", "build-test", ["Test", "Test rstest-bdd UI contracts"]),
        (
            "ci.yml",
            "validator-sqlite",
            ["Build wireframe server for validator", "Run validator harness"],
        ),
        ("ci.yml", "coverage", coverage),
        ("coverage-main.yml", "coverage-upload", coverage),
        (
            "coverage-main.yml",
            "coverage-warmup",
            [
                coverage[0],
                "Compile the SQLite instrumented tests",
                "Compile the Postgres instrumented tests",
            ],
        ),
    ]:
        steps = documents[file]["jobs"][job]["steps"]
        for name in names:
            (step,) = [step for step in steps if step.get("name") == name]
            assert (step.get("env") or {}).get("CARGO_NET_OFFLINE") == "true", (
                file,
                job,
                name,
            )
