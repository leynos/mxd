"""Every `generate-coverage` step leaves Cargo registry caching to its job.

The job restores its Cargo registry and runs `cargo fetch --locked` before any
coverage step. The shared `generate-coverage` action's own `actions/cache`
restore (`Linux-llvmcov-*`) replaces that freshly fetched registry with an
older archive, hiding newly locked crates from the offline resolver later in
the step. Passing `cache-provider: external` disables the action's cache while
keeping the ratchet baseline, which is outside the action's Cargo cache.

The query below reads both workflows and drives the judgement against mutated
documents, because the healthy tree only exercises the accepted shape.
"""

from __future__ import annotations

import typing as typ

import pytest
from ci_workflow_jobs import job_by_coordinate, job_records
from ci_workflow_reader import repository_documents

if typ.TYPE_CHECKING:
    import collections.abc as cabc

    from ci_workflow_records import JobRecord, StepRecord

COVERAGE_ACTION: typ.Final = "generate-coverage"
#: The jobs whose steps call the shared coverage action.
COVERAGE_JOBS: typ.Final[tuple[tuple[str, str], ...]] = (
    ("ci.yml", "coverage"),
    ("coverage-main.yml", "coverage-upload"),
    ("coverage-main.yml", "coverage-warmup"),
)


def coverage_steps(job: JobRecord) -> tuple[StepRecord, ...]:
    """Return the steps of ``job`` that call ``generate-coverage``.

    Parameters
    ----------
    job
        The parsed job whose steps are filtered.

    Returns
    -------
    tuple[StepRecord, ...]
        Every step whose ``uses`` names the shared coverage action, in
        declaration order.
    """
    return tuple(
        step
        for step in job.steps
        if step.uses is not None and COVERAGE_ACTION in step.uses
    )


def cache_provider_defects(job: JobRecord) -> tuple[str, ...]:
    """Describe coverage steps that let the action own the Cargo registry.

    Parameters
    ----------
    job
        The parsed job to inspect.

    Returns
    -------
    tuple[str, ...]
        One sentence per defect, empty when every coverage step delegates
        registry caching to its job.
    """
    steps = coverage_steps(job)
    if not steps:
        return (f"{job.workflow}:{job.job_id} declares no {COVERAGE_ACTION} step",)
    defects = []
    for step in steps:
        provider = step.with_values.get("cache-provider")
        if provider != "external":
            label = step.name or step.uses or "unnamed step"
            defects.append(
                f"{job.workflow}:{job.job_id}:{label} must pass "
                f"cache-provider: external, not {provider!r}"
            )
    return tuple(defects)


def coverage_job_defects(
    documents: cabc.Mapping[str, cabc.Mapping[str, object]],
) -> tuple[str, ...]:
    """Describe every coverage job that violates the cache-provider contract.

    Every job in both workflows that calls ``generate-coverage`` is inspected,
    not only the coordinates named by :data:`COVERAGE_JOBS`, so a new coverage
    job cannot escape the contract.

    Parameters
    ----------
    documents
        Parsed workflows keyed by file name.

    Returns
    -------
    tuple[str, ...]
        One sentence per defect across all coverage jobs, empty when every
        one delegates registry caching to its job.
    """
    defects = []
    for job in job_records(documents):
        if coverage_steps(job):
            defects.extend(cache_provider_defects(job))
    return tuple(defects)


def test_every_generate_coverage_step_delegates_cargo_caching() -> None:
    """Neither workflow lets the shared action restore a stale Cargo registry."""
    documents = repository_documents()
    for workflow, job_id in COVERAGE_JOBS:
        job = job_by_coordinate(workflow, job_id, documents)
        defects = cache_provider_defects(job)
        assert not defects, f"coverage caching can hide the locked crates: {defects}"
    defects = coverage_job_defects(documents)
    assert not defects, f"coverage caching can hide the locked crates: {defects}"


def test_a_new_coverage_job_without_external_cache_is_refused() -> None:
    """A coverage job outside the pinned list is still inspected."""
    documents = {
        "ci.yml": {
            "jobs": {
                "extra": {
                    "runs-on": "ubuntu-latest",
                    "steps": [_coverage_step()],
                }
            }
        }
    }
    defects = coverage_job_defects(documents)
    assert len(defects) == 1, (
        f"one unguarded coverage job must yield one defect: {defects}"
    )
    assert "ci.yml:extra" in defects[0], (
        f"the defect must name the offending job: {defects[0]}"
    )


def _job_from_mapping(job: cabc.Mapping[str, object]) -> JobRecord:
    """Parse a small workflow document into the named job's record.

    Parameters
    ----------
    job
        The job mapping, merged into a one-job ``ci.yml`` document.

    Returns
    -------
    JobRecord
        The parsed ``ci.yml:coverage`` job.
    """
    document = {"ci.yml": {"jobs": {"coverage": {"runs-on": "ubuntu-latest", **job}}}}
    return job_by_coordinate("ci.yml", "coverage", document)


def _coverage_step(provider: object = ...) -> dict[str, object]:
    """Build a coverage step mapping carrying ``provider`` when supplied.

    Parameters
    ----------
    provider
        The ``cache-provider`` value to set, omitted when the default sentinel
        is given.

    Returns
    -------
    dict[str, object]
        A step mapping calling the shared coverage action.
    """
    with_values = {}
    if provider is not ...:
        with_values["cache-provider"] = provider
    return {
        "name": "Generate coverage for SQLite",
        "uses": "leynos/shared-actions/.github/actions/generate-coverage@sha",
        "with": with_values,
    }


@pytest.mark.parametrize("provider", [None, "github", "", "GitHub"])
def test_a_coverage_step_without_external_cache_is_refused(provider: object) -> None:
    """A missing, default or misspelled cache-provider is a defect.

    Parameters
    ----------
    provider
        The ``cache-provider`` value under test; ``None`` omits the key.
    """
    step = _coverage_step() if provider is None else _coverage_step(provider)
    good = {
        "name": "Generate coverage for Postgres",
        "uses": "leynos/shared-actions/.github/actions/generate-coverage@sha",
        "with": {"cache-provider": "external"},
    }
    job = _job_from_mapping({"steps": [step, good]})
    defects = cache_provider_defects(job)
    assert len(defects) == 1, f"one defective step must yield one defect: {defects}"
    assert "Generate coverage for SQLite" in defects[0], (
        f"the defect must name the offending step: {defects[0]}"
    )


def test_a_job_without_a_coverage_step_is_refused() -> None:
    """A job that lost its coverage step cannot claim the contract."""
    job = _job_from_mapping(
        {"steps": [{"name": "Checkout", "uses": "actions/checkout@v7.0.1"}]}
    )
    defects = cache_provider_defects(job)
    assert defects == ("ci.yml:coverage declares no generate-coverage step",), (
        f"a missing coverage step must be named: {defects}"
    )


@pytest.mark.parametrize(
    ("provider", "accepted"),
    [("external", True), ("github", False), (None, False)],
)
def test_a_single_mutated_step_flips_the_verdict(
    provider: object, accepted: bool
) -> None:
    """Drive the judgement directly over the accepted and refused values.

    Parameters
    ----------
    provider
        The ``cache-provider`` value under test; ``None`` omits the key.
    accepted
        Whether the mutated step must satisfy the contract.
    """
    step = _coverage_step() if provider is None else _coverage_step(provider)
    job = _job_from_mapping({"steps": [step]})
    defects = cache_provider_defects(job)
    assert (not defects) is accepted, (
        f"cache-provider {provider!r} should be accepted={accepted}, saw {defects}"
    )
