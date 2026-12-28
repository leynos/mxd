"""Check offline Makefile recipes and the setup in .config/nextest.toml.

After successful preparation, scripts/ui-setup.sh passes
NESTED_BUILDS_PREPARED, MXD_UI_RUN and MXD_UI_SESSION
to tests/rstest-bdd-ui/tests/ui.rs. The tests use test_rstest_bdd_ui_gate's
CARGO_STUB, TARGET and _nextest_config to observe this without building crates.
ci_workflow_reader supplies REPO_ROOT and repository_documents for CI checks.
Compare pgtestkit_make_support.dry_run verifier arguments with the lock via
test_pgtestkit_release_checksums._locked_pgtestkit_version.
"""

import os
import pathlib
import re
import subprocess
import tempfile

import pytest
from hypothesis import given, strategies as st

from ci_workflow_reader import REPO_ROOT, repository_documents
from pgtestkit_make_support import dry_run
from test_pgtestkit_release_checksums import _locked_pgtestkit_version
from test_rstest_bdd_ui_gate import CARGO_STUB, TARGET, _nextest_config


@pytest.mark.parametrize(
    "target",
    (
        "test test-rstest-bdd-ui test-postgres test-sqlite test-wireframe-only test-verification test-members "
        "test-fuzz-harness test-concurrency check-loom test-loom test-doc "
        "validator-sqlite-server validator-postgres-server "
        "test-validator-sqlite test-validator-postgres"
    ).split(),
)
def test_make_offline(target: str, tmp_path: pathlib.Path) -> None:
    """Check each independent entry point, including secondary Cargo calls."""
    override = tmp_path / "log.mk"
    override.write_text("override UI_LOG := unused\n")
    recipe = dry_run(target, "-f", "Makefile", "-f", str(override))
    fetch, *runs = [line for line in recipe.splitlines() if "true" in line.split()]
    assert fetch == "true fetch --locked" and runs, recipe
    for run in runs:
        flags = {"CARGO_NET_OFFLINE=true", "--offline", "--locked"}
        assert flags <= set(run.split()), run
    if "validator" in target:
        build = runs[0]
        error = f"{target} needs the backend server build, got {build}"
        assert "true build" in build and "--bin mxd-wireframe-server" in build, error
        if "postgres" in target:
            features = '--no-default-features --features "postgres legacy-networking"'
            assert features in build, error
            assert "--target-dir target/postgres" in build, error
        else:
            assert "--features sqlite" in build, error


def test_locked_version(tmp_path: pathlib.Path) -> None:
    """Check the verifier argument against the lock and a distinctive fixture."""
    target = "check-pgtestkit-tools"
    locked = _locked_pgtestkit_version()
    real = dry_run(target)
    assert f'verify-pgtestkit-tools.sh "{locked}"' in real, f"need {locked} in {real}"
    (tmp_path / "Cargo.lock").write_text(
        '[[package]]\nname = "other"\nversion = "1.2.3"\n[[package]]\nname = "pgtestkit"\nversion = "4.5.6"\n'
    )
    recipe = dry_run(target, "-C", str(tmp_path), "-f", str(REPO_ROOT / "Makefile"))
    assert 'verify-pgtestkit-tools.sh "4.5.6"' in recipe, f"need 4.5.6 in {recipe}"


def _invoke(root: pathlib.Path, failure: str | bytes, **env: str) -> list[str]:
    """Exercise Make or nextest and check the complete setup handoff."""
    cargo = root / "cargo"
    cargo.write_text(CARGO_STUB, encoding="utf-8")
    cargo.chmod(0o755)
    events = root / "events"
    events.touch()
    handoff = root / "nextest.env"
    handoff.touch()
    command = _nextest_config()["scripts"]["setup"]["warm-rstest-bdd-ui"]["command"]
    if "RUNNER" in env:
        command = ["make", "-j2", "MAKECMDGOALS=", TARGET]
    else:
        env.update(NEXTEST_ENV=str(handoff), NEXTEST_RUN_ID="probe")
    env.update(
        CARGO=str(cargo),
        CARGO_NET_OFFLINE="false",
        EVENTS=str(events),
        RECORDED=str(root / "recorded"),
        FAIL=failure if isinstance(failure, str) else "",
    )
    result = subprocess.run(
        command, cwd=REPO_ROOT, capture_output=True, timeout=120, env=os.environ | env
    )
    assert (result.returncode != 0) == bool(failure), result.stderr
    if isinstance(failure, bytes) and failure:
        assert failure in result.stderr, result
        assert b"make test-rstest-bdd-ui" in result.stderr, result
    _check_handoff(handoff, {} if failure or "RUNNER" in env else env)
    return events.read_text().splitlines()


def _check_handoff(handoff: pathlib.Path, env: dict[str, str]) -> None:
    """Only successful nextest setup writes to the environment file."""
    if not env:
        assert not handoff.read_bytes(), "unexpected setup evidence"
    else:
        expected = "fedcba9876543210" if "MXD_UI_RUN" in env else "0123456789abcdef"
        fields = dict(line.split("=", 1) for line in handoff.read_text().splitlines())
        assert fields == {
            "CARGO_NET_OFFLINE": "true",
            "MXD_UI_RUN": env.get("MXD_UI_RUN", "probe"),
            "MXD_UI_SESSION": "probe",
            "NESTED_BUILDS_PREPARED": expected,
        }, fields


@pytest.mark.parametrize("runner", ["nextest", "cargo"])
@pytest.mark.parametrize("failure", ["fetch", "warm", ""])
def test_offline_order(tmp_path: pathlib.Path, runner: str, failure: str) -> None:
    """Observe fetch, preparation and consumption from a grandchild of Make."""
    release = "1" if runner == "cargo" else "0"
    fetch, *runs = _invoke(tmp_path, failure, RUNNER=runner, MXD_UI_RELEASE=release)
    assert fetch == "false fetch --locked", fetch
    assert len(runs) == {"fetch": 0, "warm": 1, "": 2}[failure], runs
    for index, run in enumerate(runs):
        offline, command, *args = run.partition(" -- ")[0].split()
        expected = "nextest" if index and runner == "nextest" else "test"
        assert command == expected, run
        assert "--offline" in args and "--locked" in args, args
        assert offline == "true", run
        assert ("--release" in args) == (runner == "cargo"), args


@pytest.mark.parametrize("failure", ["warm", ""])
def test_direct_setup(tmp_path: pathlib.Path, failure: str) -> None:
    """Direct nextest must publish offline readiness only after a real warm-up."""
    fetch, warm = _invoke(
        tmp_path,
        failure,
        RUSTFLAGS="--cfg probe",
        CARGO_BUILD_TARGET="aarch64-unknown-linux-gnu",
        MXD_UI_RELEASE="1",
        NESTED_BUILDS_PREPARED="1",
    )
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
    ready = "fedcba9876543210"
    calls = _invoke(tmp_path, reason, MXD_UI_RUN=str(log), NESTED_BUILDS_PREPARED=ready)
    assert not calls, f"receipt handoff unexpectedly invoked Cargo: {calls}"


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
    validator = ["Build wireframe server for validator", "Run validator harness"]
    warm = [
        coverage[0],
        "Compile the SQLite instrumented tests",
        "Compile the Postgres instrumented tests",
    ]
    for file, job, names in [
        ("ci.yml", "build-test", ["Test", "Test rstest-bdd UI contracts"]),
        ("ci.yml", "validator-sqlite", validator),
        ("ci.yml", "coverage", coverage),
        ("coverage-main.yml", "coverage-upload", coverage),
        ("coverage-main.yml", "coverage-warmup", warm),
    ]:
        steps = documents[file]["jobs"][job]["steps"]
        for name in names:
            (step,) = [step for step in steps if step.get("name") == name]
            env = step.get("env") or {}
            assert env.get("CARGO_NET_OFFLINE") == "true", (file, job, name)
