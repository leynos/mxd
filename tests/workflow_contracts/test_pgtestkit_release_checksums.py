"""The pinned pgtestkit release checksums track the locked dependency version.

`pg_worker` has no version query, so the runtime harness and the Makefile
preflight verify it by SHA-256 against the official release archives. These
contracts keep the checked-in manifest aligned with `Cargo.lock` and complete
for every published target.
"""

from __future__ import annotations

import re
import tomllib
from ci_workflow_reader import REPO_ROOT

MANIFEST_PATH = (
    REPO_ROOT / "test-util" / "src" / "postgres" / "pgtestkit-release-checksums.txt"
)
LOCKFILE_PATH = REPO_ROOT / "Cargo.lock"
OFFICIAL_TARGETS = {
    "aarch64-apple-darwin",
    "aarch64-unknown-linux-gnu",
    "x86_64-apple-darwin",
    "x86_64-pc-windows-msvc",
    "x86_64-unknown-linux-gnu",
}
DIGEST = re.compile(r"^[0-9a-f]{64}$")


def _parse_manifest() -> tuple[str, dict[str, tuple[str, str]]]:
    """Return the manifest version and per-target worker/setup digests."""
    version: str | None = None
    targets: dict[str, tuple[str, str]] = {}
    for raw_line in MANIFEST_PATH.read_text("utf-8").splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        fields = line.split()
        if fields[0] == "version":
            assert version is None, "the manifest must have one version line"
            assert len(fields) == 2, f"malformed version line: {line}"
            version = fields[1]
            continue
        assert len(fields) == 3, f"malformed target line: {line}"
        target, worker_digest, setup_digest = fields
        assert target not in targets, f"duplicate target entry: {target}"
        assert DIGEST.fullmatch(worker_digest), f"invalid worker digest for {target}"
        assert DIGEST.fullmatch(setup_digest), f"invalid setup digest for {target}"
        targets[target] = (worker_digest, setup_digest)
    assert version is not None, "the manifest must declare a version"
    return version, targets


def _locked_pgtestkit_version() -> str:
    """Read the single locked pgtestkit version from Cargo.lock."""
    lockfile = tomllib.loads(LOCKFILE_PATH.read_text("utf-8"))
    versions = [
        package["version"]
        for package in lockfile["package"]
        if package["name"] == "pgtestkit"
    ]
    assert len(versions) == 1, f"expected one locked pgtestkit, found {versions}"
    return versions[0]


def test_pinned_checksums_match_the_locked_version() -> None:
    """The checksum manifest records the pgtestkit version from Cargo.lock."""
    version, _targets = _parse_manifest()
    locked = _locked_pgtestkit_version()
    assert version == locked, (
        f"checksum manifest version {version} must match Cargo.lock {locked}"
    )


def test_pinned_checksums_cover_every_official_release_target() -> None:
    """The manifest records worker and setup digests for every release target."""
    _version, targets = _parse_manifest()
    assert set(targets) == OFFICIAL_TARGETS, (
        f"pinned targets {sorted(targets)} must match official release targets"
    )
