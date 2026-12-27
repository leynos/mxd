"""Exercise the application preflight against an offline lockfile mismatch."""

from __future__ import annotations

import os
import subprocess
from pathlib import Path

MAKEFILE = Path(__file__).resolve().parents[2] / "Makefile"


def test_locked_preflight_preserves_a_rejected_graph(tmp_path: Path) -> None:
    """Changing the local package must fail without repairing its lockfile."""
    manifest = tmp_path / "Cargo.toml"
    lock = tmp_path / "Cargo.lock"
    (tmp_path / "src").mkdir()
    (tmp_path / "src/lib.rs").touch()
    manifest.write_text('[package]\nname = "fixture"\nversion = "1.0.0"\n')
    env = {**os.environ, "CARGO_NET_OFFLINE": "true", "LC_ALL": "C"}
    subprocess.run(
        ["cargo", "generate-lockfile", "--offline"],
        cwd=tmp_path,
        env=env,
        check=True,
        timeout=30,
    )
    original = lock.read_bytes()
    command = ["make", "-f", str(MAKEFILE), "check-locked"]
    subprocess.run(command, cwd=tmp_path, env=env, check=True, timeout=30)
    assert lock.read_bytes() == original, "accepted lockfile changed"
    manifest.write_text(manifest.read_text().replace("1.0.0", "2.0.0"))
    result = subprocess.run(
        command,
        cwd=tmp_path,
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
    )
    assert result.returncode != 0, "preflight accepted the stale graph"
    assert "--locked" in result.stderr, result.stderr
    assert lock.read_bytes() == original, "failed preflight repaired the submission"
