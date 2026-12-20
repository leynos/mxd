"""The local PostgreSQL recipes carry the settings the embedded cluster needs.

`make test-postgres` and `make warm-postgres` are the local twins of the CI
steps in `test_embedded_postgres.py`: the `postgres` nextest profile, the pinned
superuser password, no bundle pin, and throwaway warm-up directories. The
warm-up cache and worker checks live in `test_pgtestkit_warm_cache.py`, and the
tool-check help text is asserted here.
"""

from __future__ import annotations

from pgtestkit_make_support import dry_run, recipe_environment, run_make


def test_makefile_exports_no_bundle_requirement() -> None:
    """With the caller's variable absent, no recipe environment carries a pin."""
    assert "PG_VERSION_REQ" not in recipe_environment()


def test_a_caller_supplied_bundle_requirement_is_not_rewritten() -> None:
    """A caller's exact requirement reaches recipes as given, not replaced."""
    assert recipe_environment("PG_VERSION_REQ==17.11.0")["PG_VERSION_REQ"] == "=17.11.0"


def test_test_postgres_selects_the_serializing_profile() -> None:
    """The recipe runs under the `postgres` nextest profile."""
    assert "NEXTEST_PROFILE=postgres" in dry_run("test-postgres")


def test_test_postgres_pins_a_password_by_default() -> None:
    """A local run agrees on one superuser password across test processes."""
    assert 'PG_PASSWORD="mxd-embedded-test"' in dry_run("test-postgres")


def test_test_postgres_password_can_be_overridden() -> None:
    """A caller's `PG_PASSWORD` wins over the default."""
    recipe = dry_run("test-postgres", "PG_PASSWORD=caller-choice")
    assert 'PG_PASSWORD="caller-choice"' in recipe
    assert "mxd-embedded-test" not in recipe


def test_postgres_recipes_do_not_pin_the_bundle() -> None:
    """Neither recipe sets `PG_VERSION_REQ`: the harness selects the bundle."""
    assert "PG_VERSION_REQ" not in dry_run("test-postgres")
    assert "PG_VERSION_REQ" not in dry_run("warm-postgres", "PG_WARM_DIR=/scratch/warm")


def test_warm_postgres_uses_throwaway_directories() -> None:
    """The warm-up installs under `PG_WARM_DIR`, not the tests' cluster."""
    recipe = dry_run("warm-postgres", "PG_WARM_DIR=/scratch/warm")
    assert 'PG_RUNTIME_DIR="/scratch/warm/install"' in recipe
    assert 'PG_DATA_DIR="/scratch/warm/data"' in recipe


def test_make_help_advertises_the_release_checksum_check() -> None:
    """The tool-check help line names both verified release checksums."""
    result = run_make("help")
    assert result.returncode == 0, result.stdout + result.stderr
    help_line = next(
        (
            line
            for line in result.stdout.splitlines()
            if "check-pgtestkit-tools" in line
        ),
        "",
    )
    assert help_line, result.stdout
    assert "Verify the pgtestkit version and both release checksums" in help_line, (
        help_line
    )
