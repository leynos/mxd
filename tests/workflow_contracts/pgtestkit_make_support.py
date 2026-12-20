"""Shared probes for the local `pgtestkit` Makefile contract tests.

The recipe tests, the warm-up cache tests, and the worker checks all need to
invoke `make` without the caller's PostgreSQL settings and to build a fake
home whose `pgtestkit` binary leaves a chosen cache layout. Keeping those
builders together lets the test modules stay focused on the contract each
asserts.
"""

from __future__ import annotations

import os
import subprocess
import typing as typ
from pathlib import Path

from ci_workflow_reader import REPO_ROOT

if typ.TYPE_CHECKING:
    import collections.abc as cabc

FAKE_NAME = "pgtestkit"

# Make runs `$(CARGO) nextest --version` while parsing. Under the fake home that
# would send rustup looking for a toolchain, so an inert command stands in: the
# recipes under test never invoke Cargo.
INERT_CARGO = "true"
AMBIENT = (
    "PG_PASSWORD",
    "PG_BINARY_CACHE_DIR",
    "PG_WARM_DIR",
    "PG_VERSION_REQ",
    "PG_EMBEDDED_WORKER",
)


def run_make(
    *args: str, env: cabc.Mapping[str, str] | None = None
) -> subprocess.CompletedProcess[str]:
    """Run make in the repository root, without the caller's PostgreSQL settings.

    The variables are scrubbed because Make reads its `?=` defaults from the
    environment: a CI job that pins `PG_PASSWORD` would otherwise change what
    the default cases observe.
    """
    base = {k: v for k, v in os.environ.items() if k not in AMBIENT}
    return subprocess.run(  # noqa: S603 - fixed argv, no shell
        ["make", f"CARGO={INERT_CARGO}", *args],  # noqa: S607 - make is on PATH
        cwd=REPO_ROOT,
        env={**base, **(env or {})},
        check=False,
        text=True,
        capture_output=True,
        timeout=60,
    )


def dry_run(target: str, *overrides: str) -> str:
    """Return the recipe make would run for `target`."""
    result = run_make("--dry-run", target, *overrides)
    assert result.returncode == 0, result.stdout + result.stderr
    return result.stdout


def recipe_environment(*overrides: str) -> dict[str, str]:
    """Return the environment a Makefile recipe receives.

    A probe target is appended with `--eval`, so exports declared in the
    Makefile (which never appear in `--dry-run` text) show up in what the
    recipe sees.
    """
    result = run_make(
        "--eval=envprobe:\n\t@env",
        "envprobe",
        *overrides,
    )
    assert result.returncode == 0, result.stdout + result.stderr
    return dict(
        line.split("=", 1) for line in result.stdout.splitlines() if "=" in line
    )


class Host(typ.NamedTuple):
    """A fake home whose Cargo bin directory holds the stand-in tools."""

    env: dict[str, str]
    cache: Path
    seen: Path


class CacheLayout(typ.NamedTuple):
    """What the fake setup binary leaves in the cache and install tree.

    `populates_cache` controls whether the cache holds a complete entry.
    `setup_version` is what `pgtestkit --version` reports. `worker` controls
    the worker layout: beside the setup binary, beside it plus a stale
    `pg_worker` in the ambient `~/.cargo/bin` that the Makefile puts first on
    `PATH`, or absent. `timezone` selects the timezone shape: valid, missing
    `UTC`, dangling `UTC`, or both files absent. `installs_runtime_root`
    controls the throwaway installation tree, and `symlinked_cache_root`
    reaches the cache by symlink.
    """

    populates_cache: bool = True
    setup_version: str = "pgtestkit 0.9.0"
    worker: typ.Literal["beside", "ambient", "missing"] = "beside"
    timezone: typ.Literal["valid", "missing_utc", "dangling_utc", "missing_both"] = (
        "valid"
    )
    installs_runtime_root: bool = True
    symlinked_cache_root: bool = False


def populate_tree(root: Path, layout: CacheLayout, *, complete: bool) -> None:
    """Create a version entry in `root` shaped by `layout`."""
    entry = root / "19.0.0"
    (entry / "bin").mkdir(parents=True, exist_ok=True)
    if complete:
        (entry / ".complete").touch()
    timezone = entry / "share" / "timezone"
    timezone.mkdir(parents=True, exist_ok=True)
    if layout.timezone != "missing_both":
        (timezone / "UCT").touch()
    if layout.timezone == "valid":
        (timezone / "UTC").touch()
    elif layout.timezone == "dangling_utc":
        (timezone / "UTC").symlink_to("nowhere")


def make_host(tmp_path: Path, layout: CacheLayout | None = None) -> Host:
    """Build a host whose `pgtestkit` leaves the cache in `layout`'s shape."""
    layout = layout or CacheLayout()
    bin_dir = tmp_path / "home" / ".cargo" / "bin"
    bin_dir.mkdir(parents=True)
    cache = tmp_path / "cache"
    cache.mkdir()
    cache_root = cache
    if layout.symlinked_cache_root:
        cache_root = tmp_path / "cache-link"
        cache_root.symlink_to(cache, target_is_directory=True)
    seen = tmp_path / "seen.txt"
    body = f"""#!/usr/bin/env sh
if [ "${{1:-}}" = "--version" ]; then
  echo "{layout.setup_version}"
  exit 0
fi
echo "${{PG_RUNTIME_DIR:-}} ${{PG_DATA_DIR:-}}" > "{seen}"
"""
    if layout.populates_cache:
        populate_tree(cache, layout, complete=True)
    if layout.installs_runtime_root:
        populate_tree(tmp_path / "warm" / "install", layout, complete=False)
    if layout.worker == "ambient":
        # The Makefile puts ~/.cargo/bin first on PATH, so this stale worker
        # shadows the matching sibling beside the setup binary.
        setup_dir = tmp_path / "install-bin"
        setup_dir.mkdir()
        path = f"{setup_dir}:/usr/bin:/bin"
        workers = [setup_dir / "pg_worker", bin_dir / "pg_worker"]
    else:
        setup_dir = bin_dir
        path = f"{bin_dir}:/usr/bin:/bin"
        workers = [] if layout.worker == "missing" else [setup_dir / "pg_worker"]
    fake = setup_dir / FAKE_NAME
    fake.write_text(body, encoding="utf-8")
    fake.chmod(0o755)
    for worker in workers:
        worker.write_text("#!/usr/bin/env sh\nexit 0\n", encoding="utf-8")
        worker.chmod(0o755)
    env = {
        "HOME": str(tmp_path / "home"),
        "PATH": path,
        "PG_BINARY_CACHE_DIR": str(cache_root),
    }
    return Host(env=env, cache=cache, seen=seen)


def warm_up(
    tmp_path: Path,
    host: Host,
    *extra: str,
    env: dict[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    """Run `warm-postgres` against the fake host."""
    return run_make(
        "warm-postgres",
        f"PG_WARM_DIR={tmp_path}/warm",
        *extra,
        env=env or host.env,
    )
