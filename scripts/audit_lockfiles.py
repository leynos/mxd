"""Audit each independent Rust lockfile from its manifest directory."""

import os
import subprocess
import sys
from pathlib import Path


def raise_walk_error(error: OSError) -> None:
    """Propagate directory errors so an unreadable subtree cannot pass."""
    raise error


def audit(cargo: list[str]) -> int:
    """Run the supplied Cargo command, e.g. audit(["cargo"]), from the repo root."""
    audited = skipped = 0
    for root, dirs, files in os.walk(".", onerror=raise_walk_error):
        dirs[:] = sorted(set(dirs) - {"target", "node_modules", ".venv"})
        if "Cargo.toml" not in files:
            continue
        manifest = Path(root) / "Cargo.toml"
        if "Cargo.lock" not in files:
            print(f"Skipping Rust manifest without adjacent lockfile {manifest}")
            skipped += 1
            continue
        print(f"Auditing Rust manifest {manifest}", flush=True)
        result = subprocess.run([*cargo, "audit"], cwd=root, check=False)
        if result.returncode:
            print(f"cargo audit failed for {manifest} (exit {result.returncode})")
            return result.returncode
        audited += 1
    print(
        f"Audit summary: {audited} manifest(s) audited, "
        f"{skipped} manifest(s) skipped (no adjacent Cargo.lock)"
    )
    if not audited:
        print("No lockfile-backed Rust manifests were audited", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(audit(sys.argv[1:] or ["cargo"]))
