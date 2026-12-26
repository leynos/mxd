"""Exercise the actual install pipeline with deterministic command output."""

import os
import subprocess
from pathlib import Path

import pytest
from ci_workflow_reader import repository_documents


@pytest.mark.parametrize(
    ("diagnostic", "strategy", "status"),
    [
        ("Installing binaries...", "binary", 0),
        (
            "The package cargo-audit v1 will be installed from source (with cargo)",
            "source",
            0,
        ),
        ("No change", "unknown", 0),
        ("Installation failed", "unknown", 17),
    ],
)
def test_install_summary(
    tmp_path: Path, diagnostic: str, strategy: str, status: int
) -> None:
    """The job log keeps diagnostics and the summary omits arbitrary output."""
    steps = repository_documents()["audit.yml"]["jobs"]["audit"]["steps"]
    run = next(step["run"] for step in steps if "cargo binstall" in step.get("run", ""))
    summary = tmp_path / "summary"
    stub = tmp_path / "cargo"
    stub.write_text('#!/bin/sh\necho "$DIAGNOSTIC" >&2\nexit "$STATUS"\n')
    stub.chmod(0o700)
    result = subprocess.run(
        ["bash", "-e", "-c", run],
        env={
            "PATH": f"{tmp_path}:{os.defpath}",
            "GITHUB_STEP_SUMMARY": str(summary),
            "DIAGNOSTIC": diagnostic,
            "STATUS": str(status),
        },
        capture_output=True,
        text=True,
        check=False,
        timeout=10,
    )
    assert result.returncode == status, result
    assert diagnostic in result.stdout
    report = summary.read_text()
    assert f"Tool cargo-audit used strategy {strategy}" in report
    assert report.split()[-2].isdigit()
    assert diagnostic not in report
