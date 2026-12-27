"""Each gate this repository claims to run, asserted as a step that runs it.

A gate is a promise that a class of defect cannot reach ``main``. The promise
is kept by a step, and a step keeps it only when three things hold: its whole
``run`` body is the gate command, the step carries no ``if``, neither it nor
its job carries ``continue-on-error``, and nothing changes the shell or the
directory the body runs in: no ``shell`` or ``working-directory`` on the step,
and no ``defaults.run`` on the job or the workflow.

Whole-value equality is the point. A step whose body merely *contains*
``make check-fmt`` is satisfied by ``make check-fmt || true``, by
``make check-fmt &``, and by a body that runs the gate and then exits zero
regardless. Each of those reads as a gate in a diff and gates nothing, which is
worse than having no step at all, because the absence would be noticed.

A condition is judged by key presence rather than by value, because a reader
that coerced ``if`` to text would report the YAML boolean ``false`` as an empty
string and call the step unconditional.

The lockfile gate is here for the same reason as the rest. `cargo metadata
--locked` refuses a `Cargo.lock` the manifest does not
admit; an unlocked build is free to rewrite the lockfile and will
quietly resolve the mismatch away. Three Dependabot pull requests have moved a
dependency across a major boundary in `Cargo.lock` alone, and each time `main`
carried a lockfile nothing built from until somebody ran cargo.
"""

from __future__ import annotations

import typing as typ

import pytest
from ci_workflow_jobs import job_by_coordinate
from ci_workflow_reader import repository_documents

if typ.TYPE_CHECKING:
    import collections.abc as cabc

    from ci_workflow_jobs import JobRecord

APPLICATION_JOBS: typ.Final = (
    ("ci.yml", "build-test"),
    ("ci.yml", "validator-sqlite"),
    ("ci.yml", "coverage"),
    ("coverage-main.yml", "coverage-upload"),
    ("coverage-main.yml", "coverage-warmup"),
    ("build-and-package.yml", "build"),
)
VERIFY_LOCK: typ.Final = "git diff --exit-code HEAD -- Cargo.lock"

# Each gate, as (workflow, job, the whole run body the step must carry).
PINNED_GATES: typ.Final[tuple[tuple[str, str, str], ...]] = (
    *(
        (w, j, c)
        for w, j in APPLICATION_JOBS
        for c in ("make check-locked", VERIFY_LOCK)
    ),
    ("ci.yml", "build-test", "make check-fmt"),
    ("ci.yml", "docs-tooling", "make test-workflow-contracts"),
    ("ci.yml", "docs-tooling", "make spelling"),
    ("ci.yml", "docs-tooling", "make nixie"),
    ("ci.yml", "validator-sqlite", "make test-validator-sqlite"),
    ("fuzz.yml", "fuzz", "make test-fuzz-harness"),
    ("loom.yml", "models", "make test-loom"),
    ("loom-check.yml", "check", "make check-loom"),
    ("loom-check.yml", "check", "make test-concurrency"),
    ("loom-check.yml", "check", "make test-loom-runner"),
    ("proofs.yml", "kani", "make kani"),
)


@pytest.fixture(scope="module")
def documents() -> cabc.Mapping[str, cabc.Mapping[str, object]]:
    """This repository's parsed workflows."""
    return repository_documents()


def _gating_steps(job: JobRecord, command: str) -> tuple[int, ...]:
    """The indices of every step in a job that unconditionally runs a command.

    Parameters
    ----------
    job
        The job to search.
    command
        The whole ``run`` body a step must carry. Compared after stripping
        trailing whitespace only, because a block scalar ends in a newline the
        author did not write and cannot see.

    Returns
    -------
    tuple[int, ...]
        The positions of the gating steps, empty when the job has none.
    """
    if job.run_defaults:
        # A `defaults.run` shell or directory reaches every step below it,
        # so no step in the job runs the command as written.
        return ()
    return tuple(
        step.index
        for step in job.steps
        if step.run is not None
        and step.run.strip() == command
        and not step.has_condition
        and not step.has_continue_on_error
        and not step.execution_overrides
    )


@pytest.mark.parametrize(
    ("workflow", "job_id", "command"),
    PINNED_GATES,
    ids=[f"{w}:{j}:{c}" for w, j, c in PINNED_GATES],
)
def test_a_gate_runs_and_its_verdict_is_kept(
    workflow: str,
    job_id: str,
    command: str,
    documents: cabc.Mapping[str, cabc.Mapping[str, object]],
) -> None:
    """Each pinned gate is a step that runs it and whose failure stops the job.

    The job's own ``continue-on-error`` is checked alongside the step's: a job
    carrying it discards every verdict inside while leaving each command
    untouched, so a gate contract reading only the step would pass against a
    lane that cannot fail.
    """
    job = job_by_coordinate(workflow, job_id, documents)
    assert not job.has_continue_on_error, (
        f"{workflow}:{job_id} carries continue-on-error, so no gate in it can fail"
    )
    assert not job.has_condition, (
        f"{workflow}:{job_id} carries an if, which can switch every gate in it off"
    )
    gating = _gating_steps(job, command)
    assert len(gating) == 1, (
        f"{workflow}:{job_id} has {len(gating)} steps whose whole run body is "
        f"{command!r} and which carry neither if, continue-on-error, shell nor "
        f"working-directory, under defaults.run {list(job.run_defaults)}; "
        f"expected exactly one, with no defaults. Steps present: "
        f"{[step.run for step in job.steps if step.run is not None]}"
    )


@pytest.mark.parametrize(("workflow", "job_id"), APPLICATION_JOBS)
def test_the_lockfile_gate_precedes_every_command_that_could_rewrite_it(
    workflow: str,
    job_id: str,
    documents: cabc.Mapping[str, cabc.Mapping[str, object]],
) -> None:
    """The lockfile check runs before anything that resolves the lockfile.

    Placed after a build it would assert a file that build had already
    rewritten, which is the one arrangement in which the gate reads as green
    while the defect it exists for is present in the tree under review.
    """
    job = job_by_coordinate(workflow, job_id, documents)
    (gate,) = _gating_steps(job, "make check-locked")
    resolving = tuple(
        step.index
        for step in job.steps
        if (
            step.run is not None
            and step.index != gate
            and ("cargo " in step.run or "make " in step.run)
        )
        or any(
            name in (step.uses or "")
            for name in ("/rust-build-release@", "/generate-coverage@")
        )
    )
    assert resolving, f"expected {workflow}:{job_id} to resolve dependencies"
    (verify,) = _gating_steps(job, VERIFY_LOCK)
    assert max(resolving) < verify, "lockfile verification must follow builds"
    assert gate < min(resolving), (
        f"make check-locked runs at step {gate}, after a command at step "
        f"{min(resolving)} that may have rewritten the lockfile first"
    )
