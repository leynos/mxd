"""The local warm-up validates and repairs the pgtestkit cache and worker.

`make warm-postgres` is the local twin of the CI warm-up steps in
`test_embedded_postgres.py`. These cases run the recipe against a fake
`pgtestkit` placed where the Makefile's `PATH` looks first. The verification
script repairs legacy missing or dangling `UTC` aliases from `UCT` and fails
with an actionable removal command when the timezone data cannot be repaired.
"""

from __future__ import annotations

import os
from pathlib import Path

from pgtestkit_make_support import (
    MATCHING_WORKER,
    STALE_WORKER,
    CacheLayout,
    make_host,
    run_make,
    warm_up,
    write_release_checksums,
)


def test_warm_postgres_runs_pgtestkit_and_verifies_the_cache() -> None:
    """The warm-up invokes `pgtestkit` and then the cache verification script."""
    recipe = run_make("--dry-run", "warm-postgres", "PG_WARM_DIR=/scratch/warm")
    assert recipe.returncode == 0, recipe.stdout + recipe.stderr
    assert "./scripts/verify-pgtestkit-tools.sh " in recipe.stdout, recipe.stdout
    assert " --warm" in recipe.stdout, recipe.stdout
    assert "verify-pgtestkit-cache.sh" in recipe.stdout, recipe.stdout
    assert "pg_embedded_setup_unpriv" not in recipe.stdout, recipe.stdout


def test_warm_postgres_succeeds_when_the_cache_is_filled(tmp_path: Path) -> None:
    """Warm-up succeeds and uses throwaway directories when the cache is valid."""
    host = make_host(tmp_path)
    result = warm_up(tmp_path, host)
    assert result.returncode == 0, result.stdout + result.stderr
    actual = host.seen.read_text("utf-8").split()
    expected = [f"{tmp_path}/warm/install", f"{tmp_path}/warm/data"]
    assert actual == expected, f"expected warm-up directories {expected}, got {actual}"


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
        host = make_host(case_dir, layout)
        result = warm_up(case_dir, host)
        assert result.returncode == 0, f"case {index}: {result.stdout}{result.stderr}"
        for tree in (host.cache, case_dir / "warm" / "install"):
            utc = tree / "19.0.0" / "share" / "timezone" / "UTC"
            assert utc.is_symlink(), f"case {index}: {utc} must be repaired"
            assert os.readlink(utc) == "UCT", f"case {index}: {utc} must point to UCT"


def test_warm_postgres_rejects_an_unrepairable_cache_entry(tmp_path: Path) -> None:
    """An entry missing both timezone files fails with removal instructions."""
    host = make_host(tmp_path, CacheLayout(timezone="missing_both"))
    result = warm_up(tmp_path, host)
    assert result.returncode != 0, "a stale cache entry must fail the warm-up"
    assert "share/timezone/UTC" in result.stderr, result.stderr
    assert "rm -rf" in result.stderr, result.stderr


def test_warm_postgres_fails_when_the_install_root_is_missing(
    tmp_path: Path,
) -> None:
    """A warm-up that does not create its throwaway install tree fails."""
    host = make_host(tmp_path, CacheLayout(installs_runtime_root=False))
    result = warm_up(tmp_path, host)
    assert result.returncode != 0, "a missing install root must fail the warm-up"
    assert "did not create" in result.stderr, result.stderr


def test_warm_postgres_fails_when_nothing_was_downloaded(tmp_path: Path) -> None:
    """An empty cache after the setup binary ran fails the recipe."""
    host = make_host(tmp_path, CacheLayout(populates_cache=False))
    result = warm_up(tmp_path, host)
    assert result.returncode != 0, "an empty cache must fail the warm-up"


def test_warm_postgres_fails_when_the_cache_has_no_complete_entry(
    tmp_path: Path,
) -> None:
    """A non-empty cache holding only lock files is rejected."""
    host = make_host(tmp_path, CacheLayout(populates_cache=False))
    locks = host.cache / ".locks"
    locks.mkdir()
    (locks / "19.0.0.lock").touch()
    result = warm_up(tmp_path, host)
    assert result.returncode != 0, "a lock-only cache must fail the warm-up"
    assert "no complete version entry" in result.stderr, result.stderr


def test_warm_postgres_requires_a_cache_directory(tmp_path: Path) -> None:
    """Without `PG_BINARY_CACHE_DIR` the recipe names the missing variable."""
    host = make_host(tmp_path)
    env = {
        "HOME": host.env["HOME"],
        "PGTESTKIT_RELEASE_CHECKSUMS": host.env["PGTESTKIT_RELEASE_CHECKSUMS"],
    }
    result = run_make("warm-postgres", f"PG_WARM_DIR={tmp_path}/warm", env=env)
    assert result.returncode != 0, "a missing cache directory must fail"
    assert "PG_BINARY_CACHE_DIR" in result.stderr, result.stderr


def test_warm_postgres_fails_when_the_setup_version_drifts(tmp_path: Path) -> None:
    """A setup binary from another release fails the tool-version check."""
    host = make_host(tmp_path, CacheLayout(setup_version="pgtestkit 0.9.2"))
    result = run_make("warm-postgres", f"PG_WARM_DIR={tmp_path}/warm", env=host.env)
    assert result.returncode != 0, "version drift must fail the warm-up"
    assert "version mismatch" in result.stderr, result.stderr
    assert not host.seen.exists(), "the setup binary must not run after a mismatch"


def test_warm_postgres_fails_when_the_worker_is_missing(tmp_path: Path) -> None:
    """The version check requires an executable `pg_worker` to be present."""
    host = make_host(tmp_path, CacheLayout(worker="missing"))
    result = run_make("warm-postgres", f"PG_WARM_DIR={tmp_path}/warm", env=host.env)
    assert result.returncode != 0, "a missing worker must fail the warm-up"
    assert "pg_worker" in result.stderr, result.stderr
    assert not host.seen.exists(), "the setup binary must not run without a worker"


def test_warm_postgres_fails_when_a_stale_worker_shadows_the_matching_one(
    tmp_path: Path,
) -> None:
    """A stale worker earlier on PATH is refused by its release checksum.

    A matching sibling exists beside the setup binary, but the Makefile puts
    the ambient `~/.cargo/bin` ahead on PATH. The selected worker's digest
    differs from the pinned release digest, so the checker refuses it.
    """
    host = make_host(tmp_path, CacheLayout(worker="ambient"))
    result = run_make("warm-postgres", f"PG_WARM_DIR={tmp_path}/warm", env=host.env)
    assert result.returncode != 0, "a shadowing worker must fail the warm-up"
    assert "pg_worker at" in result.stderr, result.stderr
    assert "does not match the pinned" in result.stderr, result.stderr
    assert not host.seen.exists(), "the setup binary must not run with a stale worker"


def test_warm_postgres_rejects_a_mismatched_sibling_worker(tmp_path: Path) -> None:
    """A worker beside the setup binary from another release is refused."""
    host = make_host(tmp_path)
    sibling = tmp_path / "home" / ".cargo" / "bin" / "pg_worker"
    sibling.write_text(STALE_WORKER, encoding="utf-8")
    sibling.chmod(0o755)
    result = run_make("warm-postgres", f"PG_WARM_DIR={tmp_path}/warm", env=host.env)
    assert result.returncode != 0, "a mismatched sibling worker must fail the warm-up"
    assert "pg_worker at" in result.stderr, result.stderr
    assert "does not match the pinned" in result.stderr, result.stderr
    assert not host.seen.exists(), "the setup binary must not run with a stale sibling"


def test_warm_postgres_accepts_a_sibling_worker_from_the_environment(
    tmp_path: Path,
) -> None:
    """`PG_EMBEDDED_WORKER` may name the worker beside the setup binary."""
    host = make_host(tmp_path, CacheLayout(worker="ambient"))
    worker = tmp_path / "install-bin" / "pg_worker"
    env = {**host.env, "PG_EMBEDDED_WORKER": str(worker)}
    result = warm_up(tmp_path, host, env=env)
    assert result.returncode == 0, result.stdout + result.stderr


def test_warm_postgres_accepts_a_matching_worker_from_the_environment(
    tmp_path: Path,
) -> None:
    """A matching `PG_EMBEDDED_WORKER` outside the install is accepted."""
    host = make_host(tmp_path, CacheLayout(worker="beside"))
    source = tmp_path / "home" / ".cargo" / "bin" / "pg_worker"
    elsewhere = tmp_path / "worker-bin"
    elsewhere.mkdir()
    worker = elsewhere / "pg_worker"
    worker.write_text(source.read_text("utf-8"), encoding="utf-8")
    worker.chmod(0o755)
    env = {**host.env, "PG_EMBEDDED_WORKER": str(worker)}
    result = warm_up(tmp_path, host, env=env)
    assert result.returncode == 0, result.stdout + result.stderr
    selected = Path((tmp_path / "worker-used").read_text().strip())
    if os.geteuid() == 0:
        assert selected.parent.name.startswith("mxd-pgtestkit-"), (
            f"expected a private versioned stage, got {selected}"
        )
        assert not selected.exists(), "root warm-up must remove its private stage"
    else:
        assert selected == worker, f"expected selected worker {worker}, got {selected}"


def test_warm_postgres_rejects_a_mismatched_worker_from_the_environment(
    tmp_path: Path,
) -> None:
    """A `PG_EMBEDDED_WORKER` from another release is refused."""
    host = make_host(tmp_path, CacheLayout(worker="beside"))
    elsewhere = tmp_path / "worker-bin"
    elsewhere.mkdir()
    worker = elsewhere / "pg_worker"
    worker.write_text("#!/usr/bin/env sh\nexit 3\n", encoding="utf-8")
    worker.chmod(0o755)
    env = {**host.env, "PG_EMBEDDED_WORKER": str(worker)}
    result = warm_up(tmp_path, host, env=env)
    assert result.returncode != 0, "a mismatched explicit worker must be refused"
    assert "pg_worker at" in result.stderr, result.stderr
    assert "does not match the pinned" in result.stderr, result.stderr
    assert not host.seen.exists(), (
        "the setup binary must not run with a mismatched worker"
    )


def test_warm_postgres_rejects_an_empty_worker_override(tmp_path: Path) -> None:
    """An empty `PG_EMBEDDED_WORKER` is rejected rather than treated as unset."""
    host = make_host(tmp_path)
    env = {**host.env, "PG_EMBEDDED_WORKER": ""}
    result = run_make("warm-postgres", f"PG_WARM_DIR={tmp_path}/warm", env=env)
    assert result.returncode != 0, "an empty explicit worker must be refused"
    assert "PG_EMBEDDED_WORKER is set but empty" in result.stderr, result.stderr
    assert not host.seen.exists(), (
        "the setup binary must not run with an empty override"
    )


def test_warm_postgres_rejects_a_manifest_with_the_wrong_version(
    tmp_path: Path,
) -> None:
    """A checksum manifest for another release fails the tool check."""
    host = make_host(tmp_path)
    manifest = Path(host.env["PGTESTKIT_RELEASE_CHECKSUMS"])
    manifest.write_text(
        manifest.read_text("utf-8").replace("version 0.9.1", "version 0.9.2"),
        encoding="utf-8",
    )
    result = run_make("warm-postgres", f"PG_WARM_DIR={tmp_path}/warm", env=host.env)
    assert result.returncode != 0, "a manifest version mismatch must fail the warm-up"
    assert "release checksums are for version '0.9.2'" in result.stderr, result.stderr
    assert not host.seen.exists(), (
        "the setup binary must not run with mismatched checksums"
    )


def test_warm_postgres_rejects_a_setup_binary_with_a_wrong_checksum(
    tmp_path: Path,
) -> None:
    """A setup binary that does not match the pinned digest fails the check."""
    host = make_host(tmp_path)
    manifest = Path(host.env["PGTESTKIT_RELEASE_CHECKSUMS"])
    write_release_checksums(manifest, "#!/usr/bin/env sh\nexit 9\n", MATCHING_WORKER)
    result = run_make("warm-postgres", f"PG_WARM_DIR={tmp_path}/warm", env=host.env)
    assert result.returncode != 0, "a setup checksum mismatch must fail the warm-up"
    assert "pgtestkit at" in result.stderr, result.stderr
    assert "does not match the pinned" in result.stderr, result.stderr
    assert not host.seen.exists(), "the setup binary must not run after a mismatch"


def test_warm_postgres_fails_when_release_checksums_are_missing(
    tmp_path: Path,
) -> None:
    """A missing release checksum manifest fails before setup runs."""
    host = make_host(tmp_path)
    env = {
        **host.env,
        "PGTESTKIT_RELEASE_CHECKSUMS": str(tmp_path / "missing-checksums.txt"),
    }
    result = warm_up(tmp_path, host, env=env)
    assert result.returncode != 0, "a missing checksum manifest must fail the warm-up"
    assert "release checksums file not found" in result.stderr, result.stderr
    assert not host.seen.exists(), "the setup binary must not run without checksums"


def test_test_postgres_requires_the_pgtestkit_tools(tmp_path: Path) -> None:
    """`test-postgres` checks for the worker before running tests."""
    host = make_host(tmp_path, CacheLayout(worker="missing"))
    result = run_make("test-postgres", env=host.env)
    assert result.returncode != 0, "missing worker must fail test-postgres"
    assert "pg_worker" in result.stderr, result.stderr


def test_verification_does_not_repair_a_missing_alias(tmp_path: Path) -> None:
    """Verify-only invocation must leave legacy entries untouched."""
    host = make_host(tmp_path, CacheLayout(timezone="missing_utc"))
    install = tmp_path / "warm" / "install"
    result = run_make(
        "--eval=check-only:\n\t@./scripts/verify-pgtestkit-cache.sh "
        f'"{host.cache}" "{install}"',
        "check-only",
        env=host.env,
    )
    assert result.returncode != 0, "verify-only must reject a missing alias"
    assert "share/timezone/UTC" in result.stderr, result.stderr
    for root in (host.cache, install):
        timezone = root / "19.0.0" / "share" / "timezone"
        assert (timezone / "UCT").exists(), f"expected source timezone {timezone}/UCT"
        assert not (timezone / "UTC").exists(), f"verify-only repaired {timezone}/UTC"
