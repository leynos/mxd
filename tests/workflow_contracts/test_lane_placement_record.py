"""Every lane that moved to Ubicloud records where it ran in its job summary.

A lane's placement and cache state decide what it costs and how long it takes,
and a lane that moved should be readable without opening its log. The last step
of each such lane writes the lane, the runner, the event, the fork flag, the
cache hit and the status to the job summary under ``always()``, so a failing
lane is recorded too. Queue wait and duration cannot be known from inside a
job; the jobs API supplies them.
"""

from __future__ import annotations

import collections.abc as cabc
import os
import pathlib
import subprocess
import tempfile
import typing as typ

import pytest
from ci_workflow_reader import repository_documents

#: The ``ci.yml`` lanes that record their placement (``docs-tooling`` now runs
#: hosted but keeps the step).
RECORDED_LANES: typ.Final = (
    "docs-tooling",
    "build-test",
    "validator-sqlite",
    "coverage",
)
STEP_NAME: typ.Final = "Record the lane's placement"
#: The exact expression each input must bind, for every lane. The cache input
#: belongs to the lanes with a Rust cache; docs-tooling has no cache to report.
COMMON_ENV: typ.Final = {
    "LANE": "${{ github.job }}",
    "RUNNER_ENVIRONMENT": "${{ runner.environment }}",
    "RUNNER_LABEL": "${{ runner.name }}",
    "EVENT": "${{ github.event_name }}",
    "FORK": "${{ github.event.pull_request.head.repo.fork || false }}",
    "JOB_STATUS": "${{ job.status }}",
}
CACHE_STEP: typ.Final[dict[str, str | None]] = {
    "docs-tooling": None,
    "build-test": "rust-cache",
    "validator-sqlite": "rust-cache",
    "coverage": "rust-cache",
}
#: The one lane that is a matrix, and the input naming its leg.
#: The action that owns each lane's cache step, so a reference to the cache id
#: cannot quietly point at some other step that happens to carry the id.
CACHE_ACTION: typ.Final = {
    "build-test": "Swatinem/rust-cache@",
    "validator-sqlite": "Swatinem/rust-cache@",
    "coverage": "Swatinem/rust-cache@",
}
MATRIX_LANE: typ.Final = "build-test"
MATRIX_LEG: typ.Final = "${{ matrix.name }}"


@pytest.fixture(scope="module")
def documents() -> cabc.Mapping[str, cabc.Mapping[str, object]]:
    """Parse the repository's workflows once for every test in this module."""
    return repository_documents()


def _steps(
    lane: str, documents: cabc.Mapping[str, cabc.Mapping[str, object]]
) -> list[dict[str, object]]:
    """Return a lane's steps from the real ``ci.yml``.

    Parameters
    ----------
    lane
        The job name.
    documents
        The parsed workflows, from the ``documents`` fixture.

    Returns
    -------
    list[dict[str, object]]
        The step mappings, in order.
    """
    jobs = documents["ci.yml"]["jobs"]
    assert isinstance(jobs, dict), "ci.yml has no jobs mapping"
    steps = jobs[lane]["steps"]
    assert isinstance(steps, list), f"{lane} has no steps"
    return steps


def _last_step(
    lane: str, documents: cabc.Mapping[str, cabc.Mapping[str, object]]
) -> dict[str, object]:
    """Return a lane's last step from the real ``ci.yml``.

    Parameters
    ----------
    lane
        The job name.
    documents
        The parsed workflows, from the ``documents`` fixture.

    Returns
    -------
    dict[str, object]
        The step mapping.
    """
    return _steps(lane, documents)[-1]


@pytest.mark.parametrize("lane", RECORDED_LANES)
def test_a_moved_lane_ends_by_recording_its_placement(
    lane: str, documents: cabc.Mapping[str, cabc.Mapping[str, object]]
) -> None:
    """End each lane with an ``always()`` step that writes the job summary.

    Parameters
    ----------
    lane
        The ``ci.yml`` job to read.
    documents
        The parsed workflows, from the ``documents`` fixture.
    """
    step = _last_step(lane, documents)
    assert step.get("name") == STEP_NAME, (
        f"{lane} must end with {STEP_NAME!r}, not {step.get('name')!r}"
    )
    assert step.get("if") == "${{ always() }}", (
        f"{lane}: the record must run on failure too, found {step.get('if')!r}"
    )
    assert "GITHUB_STEP_SUMMARY" in str(step.get("run")), (
        f"{lane}: the record must write to the job summary"
    )


def _expected_env(lane: str) -> dict[str, str]:
    """Return the environment a lane's record must bind, expression by expression.

    Parameters
    ----------
    lane
        The job name.

    Returns
    -------
    dict[str, str]
        Input name to the exact expression it must hold.
    """
    expected = dict(COMMON_ENV)
    if CACHE_STEP[lane] is not None:
        expected["CACHE_HIT"] = f"${{{{ steps.{CACHE_STEP[lane]}.outputs.cache-hit }}}}"
    if lane == MATRIX_LANE:
        expected["MATRIX_LEG"] = MATRIX_LEG
    return expected


@pytest.mark.parametrize("lane", RECORDED_LANES)
def test_each_input_binds_its_exact_expression(
    lane: str, documents: cabc.Mapping[str, cabc.Mapping[str, object]]
) -> None:
    """Bind each input to the expression it names, and no other.

    A presence check accepts a wrong fork expression or a cache reference to a
    step the lane does not have, which would write a confident, false summary.

    Parameters
    ----------
    lane
        The ``ci.yml`` job to read.
    documents
        The parsed workflows, from the ``documents`` fixture.
    """
    environment = _last_step(lane, documents).get("env")
    assert environment == _expected_env(lane), (
        f"{lane}: the record binds {environment}, expected {_expected_env(lane)}"
    )
    if CACHE_STEP[lane] is not None:
        cache = [s for s in _steps(lane, documents) if s.get("id") == CACHE_STEP[lane]]
        assert len(cache) == 1, (
            f"{lane}: the cache input reads step {CACHE_STEP[lane]!r}, "
            f"found {len(cache)}"
        )
        assert str(cache[0].get("uses")).startswith(CACHE_ACTION[lane]), (
            f"{lane}: step {CACHE_STEP[lane]!r} must be {CACHE_ACTION[lane]!r}, "
            f"found {cache[0].get('uses')!r}"
        )
    script = str(_last_step(lane, documents).get("run"))
    unused = [
        name
        for name in _expected_env(lane)
        if f"${{{name}" not in script and f"${name}" not in script
    ]
    assert not unused, f"{lane}: the record never reads {unused}"


class RenderCase(typ.NamedTuple):
    """One job outcome the record is run against."""

    status: str
    cache_hit: str
    cache_text: str


#: Job status, cache output and the summary text each must render. An empty
#: cache output is what a lane whose cache step did not run hands the script,
#: and the ``n/a`` fallback exists for exactly that case.
RENDER_CASES: typ.Final = (
    pytest.param(RenderCase("success", "true", "true"), id="hit"),
    pytest.param(RenderCase("failure", "false", "false"), id="failed-miss"),
    pytest.param(RenderCase("cancelled", "", "n/a"), id="cache-step-never-ran"),
)


@pytest.mark.parametrize("lane", RECORDED_LANES)
@pytest.mark.parametrize("case", RENDER_CASES)
def test_the_record_renders_every_field_into_the_summary(
    lane: str,
    case: RenderCase,
    documents: cabc.Mapping[str, cabc.Mapping[str, object]],
) -> None:
    """Run the step's script and read what it writes, not only what it names.

    A job that failed or missed its cache must say so, and a cache step that
    never ran must read ``n/a`` rather than a blank.

    Parameters
    ----------
    lane
        The ``ci.yml`` job to read.
    case
        The job status and cache output the record is handed, and the cache
        text the summary must show for them.
    documents
        The parsed workflows, from the ``documents`` fixture.
    """
    status, cache_hit, cache_text = case
    script = str(_last_step(lane, documents)["run"])
    values = {
        "LANE": lane,
        "RUNNER_LABEL": "runner-7",
        "RUNNER_ENVIRONMENT": "self-hosted",
        "EVENT": "pull_request",
        "FORK": "false",
        "JOB_STATUS": status,
        "CACHE_HIT": cache_hit,
        "MATRIX_LEG": "sqlite",
    }
    with tempfile.TemporaryDirectory() as scratch:
        summary = pathlib.Path(scratch) / "summary.md"
        subprocess.run(  # noqa: S603 - fixed argument vector over repository text
            ["bash", "-euo", "pipefail", "-c", script],
            env={**os.environ, **values, "GITHUB_STEP_SUMMARY": str(summary)},
            check=True,
        )
        rendered = summary.read_text(encoding="utf-8")
    for fragment in (
        f"lane: {lane}",
        "runner-7 (self-hosted)",
        "event: pull_request, fork: false",
        f"status so far: {status}",
    ):
        assert fragment in rendered, (
            f"{lane}: the summary lacks {fragment!r}:\n{rendered}"
        )
    if CACHE_STEP[lane] is not None:
        assert f"exact cache hit: {cache_text}\n" in rendered, (
            f"{lane}: the summary lacks its cache line:\n{rendered}"
        )
    else:
        assert "exact cache hit" not in rendered, (
            f"{lane}: the summary reports a cache the lane no longer has"
        )
    if lane == MATRIX_LANE:
        assert "(sqlite)" in rendered, f"{lane}: the summary omits its matrix leg"
