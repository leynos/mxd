"""The local PostgreSQL recipes carry the settings the embedded cluster needs.

`make test-postgres` and `make warm-postgres` are the local twins of the CI
steps that `test_embedded_postgres.py` holds, so a local run must not differ
from CI on the points that made CI fail: the PostgreSQL nextest profile, the
pinned superuser password, no PostgreSQL bundle pin (the harness chooses),
throwaway directories for the warm-up, and a warm-up that fails when it
downloads nothing. The profile runs at default parallelism; the former
single-slot group is removed. The test recipe is read from `make --dry-run`;
the warm-up recipe is executed against a fake `pgtestkit` placed where the
Makefile's `PATH` looks first, so the emptiness guard is driven rather than
merely matched. The time-zone repair was removed once a fresh `pgtestkit`
0.9.0 extraction proved to carry both `UTC` and `UCT` as regular files.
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
    """What the fake setup binary leaves in the cache.

    `populates_cache` controls whether anything is downloaded at all.
    `setup_version` is what `pgtestkit --version` reports. `has_worker`
    controls whether `pg_worker` is installed beside the setup binary.
    """

    populates_cache: bool = True
    setup_version: str = "pgtestkit 0.9.0"
    has_worker: bool = True


def _host(tmp_path: Path, layout: CacheLayout = CacheLayout()) -> Host:
    """Build a host whose `pgtestkit` leaves the cache in `layout`'s shape."""
    bin_dir = tmp_path / "home" / ".cargo" / "bin"
    bin_dir.mkdir(parents=True)
    cache = tmp_path / "cache"
    cache.mkdir()
    seen = tmp_path / "seen.txt"
    body = f"""#!/usr/bin/env sh
if [ "${{1:-}}" = "--version" ]; then
  echo "{layout.setup_version}"
  exit 0
fi
echo "${{PG_RUNTIME_DIR:-}} ${{PG_DATA_DIR:-}}" > "{seen}"
"""
    if layout.populates_cache:
        body += f'echo binary > "{cache}/postgres.tar"\n'
    fake = bin_dir / FAKE_NAME
    fake.write_text(body, encoding="utf-8")
    fake.chmod(0o755)
    if layout.has_worker:
        worker = bin_dir / "pg_worker"
        worker.write_text("#!/usr/bin/env sh\nexit 0\n", encoding="utf-8")
        worker.chmod(0o755)
    env = {
        "HOME": str(tmp_path / "home"),
        "PATH": f"{bin_dir}:/usr/bin:/bin",
        "PG_BINARY_CACHE_DIR": str(cache),
    }
    return Host(env=env, cache=cache, seen=seen)


def test_warm_postgres_runs_pgtestkit_without_a_timezone_repair() -> None:
    """The warm-up invokes `pgtestkit` and the obsolete repair is gone."""
    recipe = _dry_run("warm-postgres", "PG_WARM_DIR=/scratch/warm")
    assert "pgtestkit" in recipe, recipe
    assert "pg_embedded_setup_unpriv" not in recipe, recipe
    assert "timezone" not in recipe, "the time-zone repair must be gone"


def test_warm_postgres_succeeds_when_the_cache_is_filled(tmp_path: Path) -> None:
    """Warm-up succeeds and uses throwaway directories when the cache fills."""
    host = _host(tmp_path)
    result = _make("warm-postgres", f"PG_WARM_DIR={tmp_path}/warm", env=host.env)
    assert result.returncode == 0, result.stdout + result.stderr
    assert host.seen.read_text("utf-8").split() == [
        f"{tmp_path}/warm/install",
        f"{tmp_path}/warm/data",
    ]


def test_warm_postgres_fails_when_nothing_was_downloaded(tmp_path: Path) -> None:
    """An empty cache after the setup binary ran fails the recipe."""
    host = _host(tmp_path, CacheLayout(populates_cache=False))
    result = _make("warm-postgres", f"PG_WARM_DIR={tmp_path}/warm", env=host.env)
    assert result.returncode != 0, "an empty cache must fail the warm-up"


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
    host = _host(tmp_path, CacheLayout(has_worker=False))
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
    host = _host(tmp_path)
    install_bin = tmp_path / "install-bin"
    install_bin.mkdir()
    (install_bin / FAKE_NAME).write_text(
        (tmp_path / "home" / ".cargo" / "bin" / FAKE_NAME).read_text("utf-8"),
        encoding="utf-8",
    )
    (install_bin / FAKE_NAME).chmod(0o755)
    (tmp_path / "home" / ".cargo" / "bin" / FAKE_NAME).unlink()
    stale = tmp_path / "home" / ".cargo" / "bin" / "pg_worker"
    stale.write_text("#!/usr/bin/env sh\nexit 0\n", encoding="utf-8")
    stale.chmod(0o755)
    env = {**host.env, "PATH": f"{install_bin}:/usr/bin:/bin"}
    result = _make("warm-postgres", f"PG_WARM_DIR={tmp_path}/warm", env=env)
    assert result.returncode != 0, "a shadowing worker must fail the warm-up"
    assert "not beside" in result.stderr, result.stderr
    assert not host.seen.exists(), "the setup binary must not run with a stale worker"


def test_warm_postgres_accepts_a_worker_from_the_environment(tmp_path: Path) -> None:
    """`PG_EMBEDDED_WORKER` satisfies the worker check without `PATH`."""
    host = _host(tmp_path, CacheLayout(has_worker=False))
    elsewhere = tmp_path / "worker-bin"
    elsewhere.mkdir()
    worker = elsewhere / "pg_worker"
    worker.write_text("#!/usr/bin/env sh\nexit 0\n", encoding="utf-8")
    worker.chmod(0o755)
    env = {**host.env, "PG_EMBEDDED_WORKER": str(worker)}
    result = _make("warm-postgres", f"PG_WARM_DIR={tmp_path}/warm", env=env)
    assert result.returncode == 0, result.stdout + result.stderr


def test_test_postgres_requires_the_pgtestkit_tools(tmp_path: Path) -> None:
    """`test-postgres` depends on the tool check, so missing tools fail early."""
    recipe = _dry_run("test-postgres")
    assert "pgtestkit is missing from Cargo.lock" in recipe, recipe
    host = _host(tmp_path, CacheLayout(has_worker=False))
    result = _make("test-postgres", env=host.env)
    assert result.returncode != 0, "missing worker must fail test-postgres"
    assert "pg_worker" in result.stderr, result.stderr
