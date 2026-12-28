"""Exercise the UI build handoff at the Make and nextest process boundaries."""

import os
import pathlib
import subprocess

import pytest

from ci_workflow_reader import REPO_ROOT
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
        ("0123456789abcdef", b"does not match"),
        ("0123456789abcde", b"Missing UI warm-up evidence"),
        ("0123456789ABCDEF", b"Missing UI warm-up evidence"),
    ],
)
def test_invalid_make_receipt(
    tmp_path: pathlib.Path, receipt: str, reason: bytes
) -> None:
    """Reject stale or malformed receipts without publishing readiness."""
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
    assert result.returncode != 0, "accepted a stale receipt"
    assert not handoff.read_bytes(), "stale setup published evidence"
    assert reason in result.stderr, result
    assert b"make test-rstest-bdd-ui" in result.stderr, result
