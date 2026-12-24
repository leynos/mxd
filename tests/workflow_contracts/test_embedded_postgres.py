"""Every PostgreSQL test in CI runs against an embedded cluster.

The postgres leg once ran against a `postgres:15` service container reached
through `POSTGRES_TEST_URL`, so the embedded path the suite is written for
never ran in CI at all. Both are gone, and these contracts keep them gone:
no job declares a service container, no workflow sets the URL, and no Rust
source reads it.

The embedded path brings obligations of its own, asserted here per job that
runs the PostgreSQL tests. Each process generates its own superuser password
unless `PG_PASSWORD` fixes one, and a cluster directory left by one process
then refuses the next, so each such job pins it. A cluster bootstrap failure
is cached for the rest of a test process, so the binaries are downloaded by
`make warm-postgres` before the tests start rather than by the first test.
No job pins the PostgreSQL bundle: pgtestkit 0.9.1 extracts hard links, so the
newest bundle works; see the no-pin contract for why.

The tests themselves run in parallel. pgtestkit gives every cluster its own
data directory, so the single-slot test group that serialized the 0.5.x runs
is gone, and a contract keeps it gone.

The binstalled `pgtestkit@<version>` release archive installs both the setup
binary and matching `pg_worker`; its version is checked against `Cargo.lock`
here, so the worker cannot drift from the linked library by convention.
"""

from __future__ import annotations

import json
import tomllib
import typing as typ

import pytest
from ci_workflow_reader import REPO_ROOT, repository_documents
from workflow_install_commands import pgtestkit_installs

if typ.TYPE_CHECKING:
    import collections.abc as cabc

WARM_COMMAND: typ.Final = "make warm-postgres"
TOKEN_EXPRESSION: typ.Final = "${{ github.token }}"
PROFILE: typ.Final = "postgres"
URL_VARIABLE: typ.Final = "POSTGRES_TEST_URL"
CRATE: typ.Final = "pgtestkit"
OLD_CRATE: typ.Final = "pg-embed-setup-unpriv"
SOURCE_INSTALL: typ.Final = "cargo install pgtestkit --version 0.9.2"


class PostgresTestStep(typ.NamedTuple):
    """A job that runs the PostgreSQL tests, and what its test step must set.

    Attributes
    ----------
    workflow : str
        File name of the workflow under `.github/workflows`.
    job_id : str
        Identifier of the job that runs the PostgreSQL tests.
    step_name : str
        Name of the step inside that job that invokes the tests.
    profile : str
        The nextest profile the step must select, as a literal or expression.
    """

    workflow: str
    job_id: str
    step_name: str
    profile: str


POSTGRES_TEST_STEPS: typ.Final = (
    PostgresTestStep("ci.yml", "coverage", "Generate coverage for Postgres", PROFILE),
    PostgresTestStep(
        "coverage-main.yml",
        "coverage-upload",
        "Generate coverage for Postgres",
        PROFILE,
    ),
)


@pytest.fixture(scope="module")
def documents() -> cabc.Mapping[str, cabc.Mapping[str, object]]:
    """This repository's parsed workflows."""
    return repository_documents()


def _jobs(document: cabc.Mapping[str, object]) -> dict[str, dict[str, object]]:
    """Every job in a workflow that parses to a mapping, by identifier."""
    declared = document.get("jobs")
    if not isinstance(declared, dict):
        return {}
    return {name: job for name, job in declared.items() if isinstance(job, dict)}


def _steps(job: cabc.Mapping[str, object]) -> list[dict[str, object]]:
    """A job's steps that parse to mappings, in order."""
    declared = job.get("steps")
    if not isinstance(declared, list):
        return []
    return [step for step in declared if isinstance(step, dict)]


def _text(document: cabc.Mapping[str, object]) -> str:
    """Every key and value of a parsed document, as one searchable text."""
    return json.dumps(document, default=str)


def test_no_job_declares_a_service_container(
    documents: cabc.Mapping[str, cabc.Mapping[str, object]],
) -> None:
    """A service is how an external database would come back."""
    offenders = [
        f"{workflow}:{name}"
        for workflow, document in documents.items()
        for name, job in _jobs(document).items()
        if "services" in job
    ]
    assert not offenders, f"these jobs declare services: {offenders}"


def test_no_workflow_mentions_the_external_url(
    documents: cabc.Mapping[str, cabc.Mapping[str, object]],
) -> None:
    """Read from every key and value, so an env block or a run body counts."""
    offenders = [
        workflow
        for workflow, document in documents.items()
        if URL_VARIABLE in _text(document)
    ]
    assert not offenders, f"{URL_VARIABLE} appears in {offenders}"


def test_no_rust_source_reads_the_external_url() -> None:
    """The suite has no route to an external server to be switched on."""
    roots = ("src", "tests", "test-util", "validator")
    offenders = sorted(
        str(path.relative_to(REPO_ROOT))
        for root in roots
        for path in (REPO_ROOT / root).rglob("*.rs")
        if URL_VARIABLE in path.read_text(encoding="utf-8")
    )
    assert not offenders, f"{URL_VARIABLE} is read in {offenders}"


@pytest.mark.parametrize(
    "expected",
    POSTGRES_TEST_STEPS,
    ids=[f"{step.workflow}:{step.job_id}" for step in POSTGRES_TEST_STEPS],
)
def test_the_postgres_tests_run_serialized_after_the_download(
    expected: PostgresTestStep,
    documents: cabc.Mapping[str, cabc.Mapping[str, object]],
) -> None:
    """The password is pinned, the profile set, and the warm-up run first."""
    where = f"{expected.workflow}:{expected.job_id}"
    job = _jobs(documents[expected.workflow])[expected.job_id]
    job_env = job.get("env")
    assert isinstance(job_env, dict) and job_env.get("PG_PASSWORD"), (
        f"{where} must pin PG_PASSWORD, or a cluster directory left by one test "
        "process refuses the next"
    )
    steps = _steps(job)
    positions = [
        i for i, step in enumerate(steps) if step.get("name") == expected.step_name
    ]
    assert len(positions) == 1, f"expected one {expected.step_name!r} step in {where}"
    (test_at,) = positions
    env = steps[test_at].get("env")
    assert isinstance(env, dict) and env.get("NEXTEST_PROFILE") == expected.profile, (
        f"{where} {expected.step_name!r} must set NEXTEST_PROFILE to "
        f"{expected.profile!r}"
    )
    warm_at = [i for i, step in enumerate(steps) if step.get("run") == WARM_COMMAND]
    assert len(warm_at) == 1 and warm_at[0] < test_at, (
        f"{where} must run {WARM_COMMAND!r} once, before {expected.step_name!r}"
    )


@pytest.mark.parametrize(
    "expected",
    POSTGRES_TEST_STEPS,
    ids=[f"{step.workflow}:{step.job_id}" for step in POSTGRES_TEST_STEPS],
)
def test_the_warm_up_is_authenticated(
    expected: PostgresTestStep,
    documents: cabc.Mapping[str, cabc.Mapping[str, object]],
) -> None:
    """The warm-up sends the workflow token, or GitHub may refuse it with 403.

    postgresql_embedded lists releases through the GitHub API, which rate limits
    anonymous callers by runner address. A refusal fails the warm-up, and with
    it the only PostgreSQL run in the job.
    """
    where = f"{expected.workflow}:{expected.job_id}"
    job = _jobs(documents[expected.workflow])[expected.job_id]
    (warm,) = [s for s in _steps(job) if s.get("run") == WARM_COMMAND]
    env = warm.get("env")
    assert isinstance(env, dict) and env.get("GITHUB_TOKEN") == TOKEN_EXPRESSION, (
        f"{where} warm-up must set GITHUB_TOKEN to {TOKEN_EXPRESSION!r}, found {env!r}"
    )


def _nextest_config() -> dict[str, object]:
    """The parsed nextest configuration."""
    return tomllib.loads(
        (REPO_ROOT / ".config" / "nextest.toml").read_text(encoding="utf-8")
    )


def test_the_postgres_profile_does_not_serialize_the_tests() -> None:
    """No single-slot group, and no override that applies one to every test.

    pg-embed-setup-unpriv 0.5.x shared one data directory between every cluster
    in a run, so the profile had to run one test at a time. pgtestkit gives each
    cluster its own directory, and the profile now runs at the default
    parallelism; a reintroduced group or `all()` override would silently undo
    that and hide the throughput the migration was for.
    """
    config = _nextest_config()
    groups = config.get("test-groups") or {}
    assert "pg-embed" not in groups, f"the serializing group returned: {groups}"
    overrides = config["profile"][PROFILE].get("overrides") or []
    wide = [o for o in overrides if o.get("filter") == "all()" and "test-group" in o]
    assert not wide, f"an override serializes every test again: {wide}"


def test_the_postgres_profile_keeps_its_time_budget() -> None:
    """The profile still exists, with the slow timeouts it had.

    Removing the serialization must not quietly take the cold-start headroom
    with it: a cold cluster start was measured at 156 s, well past the default
    60 s slow timeout.
    """
    config = _nextest_config()
    profile = config["profile"][PROFILE]
    assert profile["global-timeout"] == "60m", profile
    assert profile["slow-timeout"]["period"] == "300s", profile["slow-timeout"]


def test_no_postgres_job_pins_the_bundle(documents) -> None:
    """No job that runs the PostgreSQL tests pins the PostgreSQL bundle.

    pgtestkit 0.9.1 extracts hard links, so the newest bundle works and the
    exact `PG_VERSION_REQ` pin the 0.6 harness needed is gone.
    """
    for expected in POSTGRES_TEST_STEPS:
        where = f"{expected.workflow}:{expected.job_id}"
        job = _jobs(documents[expected.workflow])[expected.job_id]
        scopes = {
            "workflow": documents[expected.workflow].get("env"),
            "job": job.get("env"),
            **{
                f"step {step.get('name')!r}": step.get("env")
                for step in _steps(job)
                if step.get("name") == expected.step_name
                or step.get("run") == WARM_COMMAND
            },
        }
        for scope, env in scopes.items():
            assert not (isinstance(env, dict) and "PG_VERSION_REQ" in env), (
                f"{where}: the {scope} env pins the PostgreSQL bundle"
            )


def _assert_helper_install(
    job: cabc.Mapping[str, object], where: str, locked: str
) -> None:
    """Require one exact helper version in the job's run steps.

    The version must come from `cargo binstall`, whose `pgtestkit` release
    archive contains both binaries at that version. A job installing
    `pgtestkit@0.9.10` fails for lock `0.9.1`.
    """
    versions: list[tuple[str | None, bool]] = []
    for step in _steps(job):
        run = step.get("run")
        if isinstance(run, str):
            versions.extend(pgtestkit_installs(run))
    assert versions == [(locked, True)], (
        f"{where} must install {CRATE}@{locked} exactly once with cargo "
        f"binstall, found {versions}"
    )


@pytest.mark.parametrize(
    ("run", "valid"),
    [
        ("cargo binstall pgtestkit@0.9.1", True),
        (f"cargo binstall pgtestkit@0.9.1\n{SOURCE_INSTALL}", False),
        ("cargo binstall pgtestkit@0.9.1 # trailing comment", True),
        ("cargo binstall something-else", False),
        ("cargo binstall pgtestkit@0.9.10", False),
        ("cargo install pgtestkit@0.9.1", False),
        ("cargo binstall pgtestkit@0.9.1 pgtestkit@0.9.2", False),
        ("cargo binstall pgtestkit@0.9.1 pgtestkit@0.9.1", False),
        ("cargo binstall cargo-nextest\ncargo install pgtestkit@0.9.1", False),
        ("# cargo binstall pgtestkit@0.9.1", False),
        ('echo "cargo binstall pgtestkit@0.9.1"', False),
    ],
    ids=[
        "locked",
        "version-option-source-install",
        "trailing-comment",
        "missing",
        "prefix",
        "not-binstall",
        "multiple-versions",
        "duplicate",
        "mixed-command",
        "commented-out",
        "quoted-echo",
    ],
)
def test_helper_install_contract_rejects_missing_or_wrong_versions(
    run: str, valid: bool
) -> None:
    """The version contract refuses missing, partial and duplicate installs."""
    job = {"steps": [{"run": run}]}
    if valid:
        _assert_helper_install(job, "test", "0.9.1")
    else:
        with pytest.raises(AssertionError, match="must install"):
            _assert_helper_install(job, "test", "0.9.1")


@pytest.mark.parametrize(
    "prefix",
    [
        "env",
        "MODE=test",
        "A=1 B='two words'",
        "env -i MODE=test",
        "sudo",
        "sudo -u builder",
        "sudo CI=1",
        "command",
        "time",
        "time -p command env -u MODE",
    ],
)
def test_wrapped_install_is_counted_once(prefix: str) -> None:
    """Accept a wrapped release install but reject an additional source install."""
    release = "cargo binstall pgtestkit@0.9.1"
    _assert_helper_install({"steps": [{"run": f"{prefix} {release}"}]}, "test", "0.9.1")
    run = f"{release}\n{prefix} cargo install pgtestkit@0.9.2"
    with pytest.raises(AssertionError, match="must install"):
        _assert_helper_install({"steps": [{"run": run}]}, "test", "0.9.1")


def test_unknown_wrapper_option_cannot_hide_a_second_install() -> None:
    """Fail closed when the boundary between wrapper and installer is unclear."""
    run = "cargo binstall pgtestkit@0.9.1\nenv -S cargo install pgtestkit@0.9.2"
    with pytest.raises(ValueError, match="unsupported env option"):
        _assert_helper_install({"steps": [{"run": run}]}, "test", "0.9.1")


def test_the_installed_helper_matches_the_locked_version(documents) -> None:
    """Both workflows install the crate version the lockfile holds.

    CI runs `pgtestkit` from the pinned release archive for the warm-up and to
    install `pg_worker` while the tests link the crate from `Cargo.lock`. If
    the two disagree, the warm-up fills a cache for one version and the tests
    look for another.
    """
    lock = tomllib.loads((REPO_ROOT / "Cargo.lock").read_text(encoding="utf-8"))
    versions = [p["version"] for p in lock["package"] if p["name"] == CRATE]
    assert len(versions) == 1, f"expected one {CRATE} in Cargo.lock, found {versions}"
    (locked,) = versions
    for expected in POSTGRES_TEST_STEPS:
        job = _jobs(documents[expected.workflow])[expected.job_id]
        _assert_helper_install(job, f"{expected.workflow}:{expected.job_id}", locked)


def test_the_old_package_is_gone_from_the_lockfile_and_workflows(
    documents: cabc.Mapping[str, cabc.Mapping[str, object]],
) -> None:
    """The migration left no `pg-embed-setup-unpriv` dependency behind."""
    lock = tomllib.loads((REPO_ROOT / "Cargo.lock").read_text(encoding="utf-8"))
    old_packages = [p["name"] for p in lock["package"] if p["name"] == OLD_CRATE]
    assert not old_packages, (
        f"the retired package remains in Cargo.lock: {old_packages}"
    )
    offenders = [
        workflow
        for workflow, document in documents.items()
        if OLD_CRATE in _text(document) or "pg_embedded_setup_unpriv" in _text(document)
    ]
    assert not offenders, f"the retired helper name remains in workflows: {offenders}"


def test_one_pgtestkit_and_one_ortho_config_resolve() -> None:
    """The lockfile carries a single pgtestkit and a single ortho_config."""
    lock = tomllib.loads((REPO_ROOT / "Cargo.lock").read_text(encoding="utf-8"))
    for package in (CRATE, "ortho_config"):
        versions = sorted(p["version"] for p in lock["package"] if p["name"] == package)
        assert len(versions) == 1, (
            f"expected one {package} in Cargo.lock, found {versions}"
        )
        if package == CRATE:
            assert versions == ["0.9.1"], f"expected pgtestkit 0.9.1, found {versions}"
