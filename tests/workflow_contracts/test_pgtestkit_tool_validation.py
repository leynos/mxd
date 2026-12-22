"""Validate tool inputs before execution and exercise private staging failures."""

from __future__ import annotations

import os
import shutil
import subprocess
from pathlib import Path

import pytest

from ci_workflow_reader import REPO_ROOT
from pgtestkit_make_support import make_host, warm_up


@pytest.mark.parametrize(
    ("defect", "message"),
    [
        ("duplicate_version", "repeat the version line"),
        ("duplicate_target", "repeat target"),
        ("extra_field", "malformed pgtestkit release checksums line"),
        ("short_digest", "invalid worker digest"),
        ("uppercase_digest", "invalid worker digest"),
        ("missing_target", "no entry for target"),
    ],
)
def test_manifest_failure_prevents_setup_execution(
    tmp_path: Path, defect: str, message: str
) -> None:
    """Malformed manifests fail before even the setup version query executes."""
    host = make_host(tmp_path)
    manifest = Path(host.env["PGTESTKIT_RELEASE_CHECKSUMS"])
    lines = manifest.read_text().splitlines()
    row = lines[2]
    if defect == "duplicate_version":
        lines.append("version 0.9.0")
    elif defect == "duplicate_target":
        lines.extend(lines[2:])
    elif defect == "extra_field":
        lines[2] += " extra"
    elif defect in {"short_digest", "uppercase_digest"}:
        fields = row.split()
        fields[1] = "abc" if defect == "short_digest" else "A" * 64
        lines[2] = " ".join(fields)
    else:
        lines = lines[:2]
    manifest.write_text("\n".join(lines) + "\n")
    result = warm_up(tmp_path, host)
    assert result.returncode != 0, f"accepted manifest defect {defect}"
    assert message in result.stderr, result.stderr
    assert not (tmp_path / "setup-called").exists(), (
        f"setup executed before rejecting {defect}"
    )


def test_unsupported_host_prevents_setup_execution(tmp_path: Path) -> None:
    """Host rejection must happen before the setup binary is invoked."""
    host = make_host(tmp_path)
    uname = tmp_path / "home" / ".cargo" / "bin" / "uname"
    uname.write_text("#!/bin/sh\necho unsupported\n")
    uname.chmod(0o755)
    result = warm_up(tmp_path, host)
    assert result.returncode != 0, "unsupported host must fail"
    assert "no pinned pgtestkit release checksums for host" in result.stderr, (
        result.stderr
    )
    assert not (tmp_path / "setup-called").exists(), "setup ran on unsupported host"


def test_setup_digest_is_checked_before_version_query(tmp_path: Path) -> None:
    """A modified setup cannot perform side effects through its version query."""
    host = make_host(tmp_path)
    setup = tmp_path / "home" / ".cargo" / "bin" / "pgtestkit"
    setup.write_text(setup.read_text() + "\n# changed executable\n")
    result = warm_up(tmp_path, host)
    assert result.returncode != 0, "modified setup must fail digest validation"
    assert "does not match the pinned" in result.stderr, result.stderr
    assert not (tmp_path / "setup-called").exists(), "unverified setup executed"


@pytest.mark.parametrize("corrupt", [False, True])
def test_private_stage_rechecks_digest_and_cleans_up(
    tmp_path: Path, corrupt: bool
) -> None:
    """Call the production staging unit without changing its privilege selector."""
    host = make_host(tmp_path)
    source = tmp_path / "home" / ".cargo" / "bin" / "pg_worker"
    setup = source.with_name("pgtestkit")
    digest = (
        Path(host.env["PGTESTKIT_RELEASE_CHECKSUMS"])
        .read_text()
        .splitlines()[2]
        .split()[1]
    )
    shim_dir = tmp_path / "shim"
    shim_dir.mkdir()
    install = shutil.which("install")
    assert install, "install is required for the staging contract"
    stage_record = tmp_path / "stage"
    shim = shim_dir / "install"
    shim.write_text(
        "#!/bin/sh\nfor destination do :; done\n"
        f'printf "%s\\n" "$destination" > "{stage_record}"\n'
        f'"{install}" "$@"\n' + ('printf corrupt > "$destination"\n' if corrupt else "")
    )
    shim.chmod(0o755)
    script = REPO_ROOT / "scripts" / "verify-pgtestkit-tools.sh"
    result = subprocess.run(  # noqa: S603 - fixed repository script and fixture paths
        [
            "bash",
            "-c",  # noqa: S607 - bash is on PATH
            'source "$1"; stage_worker_for_setup "$2" "$3" "$4" 0.9.0',
            "stage-test",
            str(script),
            str(source),
            digest,
            str(setup),
        ],
        env={**os.environ, "PATH": f"{shim_dir}:{os.defpath}"},
        capture_output=True,
        text=True,
        timeout=30,
        check=False,
    )
    stage = Path(stage_record.read_text().strip())
    assert not stage.exists(), f"staged executable survived cleanup: {stage}"
    assert not stage.parent.exists(), f"private stage survived cleanup: {stage.parent}"
    if corrupt:
        assert result.returncode != 0, "corrupted stage must fail"
        assert "staged pg_worker does not match" in result.stderr, result.stderr
        assert not (tmp_path / "setup-called").exists(), "setup ran with corrupt stage"
    else:
        assert result.returncode == 0, result.stderr
        assert Path((tmp_path / "worker-used").read_text().strip()) == stage, (
            f"setup did not receive staged worker {stage}"
        )
