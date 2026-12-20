"""The local PostgreSQL recipes carry the settings the embedded cluster needs.

`make test-postgres` and `make warm-postgres` are the local twins of the CI
steps in `test_embedded_postgres.py`: the `postgres` nextest profile, the pinned
superuser password, no bundle pin, throwaway warm-up directories, and a warm-up
that fails when it downloads nothing or leaves an incomplete cache entry. The
test recipe is read from `make --dry-run`; the warm-up recipe runs against a
fake `pgtestkit` placed where the Makefile's `PATH` looks first. The
verification script repairs legacy missing or dangling `UTC` aliases from `UCT`
and fails with an actionable removal command when the timezone data cannot be
repaired.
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


def _make(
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


def _dry_run(target: str, *overrides: str) -> str:
    """Return the recipe make would run for `target`."""
    result = _make("--dry-run", target, *overrides)
    assert result.returncode == 0, result.stdout + result.stderr
    return result.stdout


def _recipe_environment(*overrides: str) -> dict[str, str]:
    """Return the environment a Makefile recipe receives.

    A probe target is appended with `--eval`, so exports declared in the Makefile
    (which never appear in `--dry-run` text) show up in what the recipe sees.
    """
    result = _make(
        "--eval=envprobe:\n\t@env",
        "envprobe",
        *overrides,
    )
    assert result.returncode == 0, result.stdout + result.stderr
    return dict(
        line.split("=", 1) for line in result.stdout.splitlines() if "=" in line
    )


def test_makefile_exports_no_bundle_requirement() -> None:
    """With the caller's variable absent, no recipe environment carries a pin."""
    assert "PG_VERSION_REQ" not in _recipe_environment()


def test_a_caller_supplied_bundle_requirement_is_not_rewritten() -> None:
    """A caller's exact requirement reaches recipes as given, not replaced."""
    assert (
        _recipe_environment("PG_VERSION_REQ==17.11.0")["PG_VERSION_REQ"] == "=17.11.0"
    )


def test_test_postgres_selects_the_serializing_profile() -> None:
    """The recipe runs under the `postgres` nextest profile."""
    assert "NEXTEST_PROFILE=postgres" in _dry_run("test-postgres")


def test_test_postgres_pins_a_password_by_default() -> None:
    """A local run agrees on one superuser password across test processes."""
    assert 'PG_PASSWORD="mxd-embedded-test"' in _dry_run("test-postgres")


def test_test_postgres_password_can_be_overridden() -> None:
    """A caller's `PG_PASSWORD` wins over the default."""
    recipe = _dry_run("test-postgres", "PG_PASSWORD=caller-choice")
    assert 'PG_PASSWORD="caller-choice"' in recipe
    assert "mxd-embedded-test" not in recipe


def test_postgres_recipes_do_not_pin_the_bundle() -> None:
    """Neither recipe sets `PG_VERSION_REQ`: the harness selects the bundle."""
    assert "PG_VERSION_REQ" not in _dry_run("test-postgres")
    assert "PG_VERSION_REQ" not in _dry_run(
        "warm-postgres", "PG_WARM_DIR=/scratch/warm"
    )


def test_warm_postgres_uses_throwaway_directories() -> None:
    """The warm-up installs under `PG_WARM_DIR`, not the tests' cluster."""
    recipe = _dry_run("warm-postgres", "PG_WARM_DIR=/scratch/warm")
    assert 'PG_RUNTIME_DIR="/scratch/warm/install"' in recipe
    assert 'PG_DATA_DIR="/scratch/warm/data"' in recipe


class Host(typ.NamedTuple):
    """A fake home whose Cargo bin directory holds the stand-in tools."""

    env: dict[str, str]
    cache: Path
    seen: Path


class CacheLayout(typ.NamedTuple):
    """What the fake setup binary leaves in the cache and install tree.

    `populates_cache` controls whether the cache holds a complete entry.
    `setup_version` is what `pgtestkit --version` reports. `worker` controls
    where `pg_worker` sits: beside the setup binary, in the ambient
    `~/.cargo/bin` that the Makefile puts first on `PATH`, or absent.
    `timezone` selects the timezone shape: valid, missing `UTC`, dangling
    `UTC`, or both files absent. `installs_runtime_root` controls the throwaway
    installation tree, and `symlinked_cache_root` reaches the cache by symlink.
    """

    populates_cache: bool = True
    setup_version: str = "pgtestkit 0.9.0"
    worker: typ.Literal["beside", "ambient", "missing"] = "beside"
    timezone: typ.Literal["valid", "missing_utc", "dangling_utc", "missing_both"] = (
        "valid"
    )
    installs_runtime_root: bool = True
    symlinked_cache_root: bool = False


def _populate_tree(root: Path, layout: CacheLayout, *, complete: bool) -> None:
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


def _host(tmp_path: Path, layout: CacheLayout | None = None) -> Host:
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
        _populate_tree(cache, layout, complete=True)
    if layout.installs_runtime_root:
        _populate_tree(tmp_path / "warm" / "install", layout, complete=False)
    if layout.worker == "ambient":
        setup_dir = tmp_path / "install-bin"
        setup_dir.mkdir()
        path = f"{setup_dir}:/usr/bin:/bin"
        worker_dir = bin_dir
    else:
        setup_dir = bin_dir
        path = f"{bin_dir}:/usr/bin:/bin"
        worker_dir = bin_dir
    fake = setup_dir / FAKE_NAME
    fake.write_text(body, encoding="utf-8")
    fake.chmod(0o755)
    if layout.worker != "missing":
        worker = worker_dir / "pg_worker"
        worker.write_text("#!/usr/bin/env sh\nexit 0\n", encoding="utf-8")
        worker.chmod(0o755)
    env = {
        "HOME": str(tmp_path / "home"),
        "PATH": path,
        "PG_BINARY_CACHE_DIR": str(cache_root),
    }
    return Host(env=env, cache=cache, seen=seen)


def _warm(
    tmp_path: Path,
    host: Host,
    *extra: str,
    env: dict[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    """Run `warm-postgres` against the fake host."""
    return _make(
        "warm-postgres",
        f"PG_WARM_DIR={tmp_path}/warm",
        *extra,
        env=env or host.env,
    )


def test_warm_postgres_runs_pgtestkit_and_verifies_the_cache() -> None:
    """The warm-up invokes `pgtestkit` and then the cache verification script."""
    recipe = _dry_run("warm-postgres", "PG_WARM_DIR=/scratch/warm")
    assert "pgtestkit" in recipe, recipe
    assert "verify-pgtestkit-cache.sh" in recipe, recipe
    assert "pg_embedded_setup_unpriv" not in recipe, recipe


def test_warm_postgres_succeeds_when_the_cache_is_filled(tmp_path: Path) -> None:
    """Warm-up succeeds and uses throwaway directories when the cache is valid."""
    host = _host(tmp_path)
    result = _warm(tmp_path, host)
    assert result.returncode == 0, result.stdout + result.stderr
    assert host.seen.read_text("utf-8").split() == [
        f"{tmp_path}/warm/install",
        f"{tmp_path}/warm/data",
    ]


def test_warm_postgres_repairs_legacy_utc_aliases(tmp_path: Path) -> None:
    """Missing, dangling, and symlink-root UTC aliases are repaired from UCT."""
    cases = (
        CacheLayout(timezone="missing_utc"),
        CacheLayout(timezone="dangling_utc"),
        CacheLayout(timezone="missing_utc", symlinked_cache_root=True),
    )
    for index, layout in enumerate(cases):
        case_dir = tmp_path / str(index)
        case_dir.mkdir()
        host = _host(case_dir, layout)
        result = _warm(case_dir, host)
        assert result.returncode == 0, f"case {index}: {result.stdout}{result.stderr}"
        for tree in (host.cache, case_dir / "warm" / "install"):
            utc = tree / "19.0.0" / "share" / "timezone" / "UTC"
            assert utc.is_symlink(), f"case {index}: {utc} must be repaired"
            assert os.readlink(utc) == "UCT", f"case {index}: {utc} must point to UCT"


def test_warm_postgres_rejects_an_unrepairable_cache_entry(tmp_path: Path) -> None:
    """An entry missing both timezone files fails with removal instructions."""
    host = _host(tmp_path, CacheLayout(timezone="missing_both"))
    result = _warm(tmp_path, host)
    assert result.returncode != 0, "a stale cache entry must fail the warm-up"
    assert "share/timezone/UTC" in result.stderr, result.stderr
    assert "rm -rf" in result.stderr, result.stderr


def test_warm_postgres_fails_when_the_install_root_is_missing(
    tmp_path: Path,
) -> None:
    """A warm-up that does not create its throwaway install tree fails."""
    host = _host(tmp_path, CacheLayout(installs_runtime_root=False))
    result = _warm(tmp_path, host)
    assert result.returncode != 0, "a missing install root must fail the warm-up"
    assert "did not create" in result.stderr, result.stderr


def test_warm_postgres_fails_when_nothing_was_downloaded(tmp_path: Path) -> None:
    """An empty cache after the setup binary ran fails the recipe."""
    host = _host(tmp_path, CacheLayout(populates_cache=False))
    result = _warm(tmp_path, host)
    assert result.returncode != 0, "an empty cache must fail the warm-up"


def test_warm_postgres_fails_when_the_cache_has_no_complete_entry(
    tmp_path: Path,
) -> None:
    """A non-empty cache holding only lock files is rejected."""
    host = _host(tmp_path, CacheLayout(populates_cache=False))
    locks = host.cache / ".locks"
    locks.mkdir()
    (locks / "19.0.0.lock").touch()
    result = _warm(tmp_path, host)
    assert result.returncode != 0, "a lock-only cache must fail the warm-up"
    assert "no complete version entry" in result.stderr, result.stderr


def test_warm_postgres_requires_a_cache_directory(tmp_path: Path) -> None:
    """Without `PG_BINARY_CACHE_DIR` the recipe names the missing variable."""
    host = _host(tmp_path)
    env = {"HOME": host.env["HOME"]}
    result = _make("warm-postgres", f"PG_WARM_DIR={tmp_path}/warm", env=env)
    assert result.returncode != 0, "a missing cache directory must fail"
    assert "PG_BINARY_CACHE_DIR" in result.stderr, result.stderr


def test_warm_postgres_fails_when_the_setup_version_drifts(tmp_path: Path) -> None:
    """A setup binary from another release fails the tool-version check."""
    host = _host(tmp_path, CacheLayout(setup_version="pgtestkit 0.9.1"))
    result = _make("warm-postgres", f"PG_WARM_DIR={tmp_path}/warm", env=host.env)
    assert result.returncode != 0, "version drift must fail the warm-up"
    assert "version mismatch" in result.stderr, result.stderr
    assert not host.seen.exists(), "the setup binary must not run after a mismatch"


def test_warm_postgres_fails_when_the_worker_is_missing(tmp_path: Path) -> None:
    """The version check requires an executable `pg_worker` to be present."""
    host = _host(tmp_path, CacheLayout(worker="missing"))
    result = _make("warm-postgres", f"PG_WARM_DIR={tmp_path}/warm", env=host.env)
    assert result.returncode != 0, "a missing worker must fail the warm-up"
    assert "pg_worker" in result.stderr, result.stderr
    assert not host.seen.exists(), "the setup binary must not run without a worker"


def test_warm_postgres_fails_when_a_stale_worker_shadows_the_matching_one(
    tmp_path: Path,
) -> None:
    """A worker from another directory earlier on PATH is refused.

    The worker has no version query, so the only alignment boundary is the
    directory the one release archive installed into. An older ambient
    `pg_worker` ahead on PATH would otherwise run instead of the one beside the
    verified setup binary.
    """
    host = _host(tmp_path, CacheLayout(worker="ambient"))
    result = _make("warm-postgres", f"PG_WARM_DIR={tmp_path}/warm", env=host.env)
    assert result.returncode != 0, "a shadowing worker must fail the warm-up"
    assert "not beside" in result.stderr, result.stderr
    assert not host.seen.exists(), "the setup binary must not run with a stale worker"


def test_warm_postgres_accepts_a_sibling_worker_from_the_environment(
    tmp_path: Path,
) -> None:
    """`PG_EMBEDDED_WORKER` may name the worker beside the setup binary."""
    host = _host(tmp_path, CacheLayout(worker="ambient"))
    setup_dir = tmp_path / "install-bin"
    worker = setup_dir / "pg_worker"
    worker.write_text("#!/usr/bin/env sh\nexit 0\n", encoding="utf-8")
    worker.chmod(0o755)
    env = {**host.env, "PG_EMBEDDED_WORKER": str(worker)}
    result = _warm(tmp_path, host, env=env)
    assert result.returncode == 0, result.stdout + result.stderr


def test_warm_postgres_rejects_a_worker_from_the_environment_outside_the_install(
    tmp_path: Path,
) -> None:
    """A `PG_EMBEDDED_WORKER` outside the setup binary's directory is refused."""
    host = _host(tmp_path, CacheLayout(worker="missing"))
    elsewhere = tmp_path / "worker-bin"
    elsewhere.mkdir()
    worker = elsewhere / "pg_worker"
    worker.write_text("#!/usr/bin/env sh\nexit 0\n", encoding="utf-8")
    worker.chmod(0o755)
    env = {**host.env, "PG_EMBEDDED_WORKER": str(worker)}
    result = _warm(tmp_path, host, env=env)
    assert result.returncode != 0, "an out-of-tree explicit worker must be refused"
    assert "not beside" in result.stderr, result.stderr
    assert not host.seen.exists(), (
        "the setup binary must not run with a mismatched worker"
    )


def test_test_postgres_requires_the_pgtestkit_tools(tmp_path: Path) -> None:
    """`test-postgres` depends on the tool check, so missing tools fail early."""
    recipe = _dry_run("test-postgres")
    assert "pgtestkit is missing from Cargo.lock" in recipe, recipe
    host = _host(tmp_path, CacheLayout(worker="missing"))
    result = _make("test-postgres", env=host.env)
    assert result.returncode != 0, "missing worker must fail test-postgres"
    assert "pg_worker" in result.stderr, result.stderr
