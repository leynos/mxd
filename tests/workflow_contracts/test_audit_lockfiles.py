"""Run the real Make audit entry point against isolated lockfile trees."""

import os
import shutil
import subprocess
from pathlib import Path

import pytest
from ci_workflow_reader import REPO_ROOT


@pytest.mark.parametrize(
    ("members", "failure"),
    [
        ([], False),
        ([("member", False)], False),
        ([(".", True), ("member", False), ("other crate", True)], False),
        ([(".", True), ("other", True)], True),
    ],
)
def test_audit_tree(
    tmp_path: Path, members: list[tuple[str, bool]], failure: bool
) -> None:
    """Check selection, empty discovery and failure after an earlier success."""
    shutil.copy(REPO_ROOT / "Makefile", tmp_path)
    (tmp_path / "scripts").mkdir()
    shutil.copy(REPO_ROOT / "scripts/audit_lockfiles.py", tmp_path / "scripts")
    excluded = [
        (f"nested/{name}/crate", True) for name in ("target", ".venv", "node_modules")
    ]
    for name, locked in members + excluded:
        directory = tmp_path / name
        directory.mkdir(parents=True, exist_ok=True)
        (directory / "Cargo.toml").touch()
        if locked:
            (directory / "Cargo.lock").touch()
    stub = tmp_path / "cargo-stub"
    stub.write_text(
        '#!/bin/sh\n[ "$*" = audit ] || exit 1\npwd >> "$LOG"\n'
        '[ "$PWD" != "$FAIL_AT" ] || exit 17\n'
    )
    stub.chmod(0o700)
    log = tmp_path / "calls"
    scratch = tmp_path / "scratch"
    scratch.mkdir()
    result = subprocess.run(
        ["make", "audit", f"CARGO={stub}"],
        cwd=tmp_path,
        env={
            **os.environ,
            "TMPDIR": str(scratch),
            "LOG": str(log),
            "FAIL_AT": str(tmp_path / "other") if failure else "",
        },
        capture_output=True,
        text=True,
        timeout=15,
        check=False,
    )
    expected = [str(tmp_path / name) for name, locked in members if locked]
    assert (result.returncode == 0) == (bool(expected) and not failure), result
    assert (log.read_text().splitlines() if log.exists() else []) == expected
    assert not list(scratch.iterdir())
    if not expected:
        assert "No lockfile-backed Rust manifests" in result.stderr
    if failure:
        assert "other/Cargo.toml (exit 17)" in result.stdout
