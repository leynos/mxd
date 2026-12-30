"""Exercise the release step with a local stand-in for the GitHub CLI."""

import subprocess
from pathlib import Path

import pytest
from ci_workflow_reader import repository_documents


@pytest.mark.parametrize("exists", [False, True])
def test_release_tag_is_one_literal_argument(tmp_path: Path, exists: bool) -> None:
    """Preserve tag punctuation through both lookup and draft creation."""
    steps = repository_documents()["release.yml"]["jobs"]["release"]["steps"]
    step = next(s for s in steps if s.get("name") == "Ensure release exists (draft)")
    assert step["env"]["RELEASE_TAG"] == "${{ github.ref_name }}"
    assert "${{" not in step["run"]
    tag = "v1.2.3-$build"
    stub = tmp_path / "gh"
    stub.write_text(
        '#!/bin/sh\nprintf "%s\\n" "$@" >> calls\n'
        '[ "$2" != view ] || [ "$EXISTS" = yes ]\n'
    )
    stub.chmod(0o700)
    subprocess.run(
        ["/bin/bash", "-c", step["run"]],
        cwd=tmp_path,
        env={
            "PATH": str(tmp_path),
            "EXISTS": "yes" if exists else "no",
            "RELEASE_TAG": tag,
        },
        check=True,
        timeout=5,
    )
    expected = ["release", "view", tag]
    if not exists:
        expected.extend(
            [
                "release",
                "create",
                tag,
                "--draft",
                "--verify-tag",
                "--notes",
                f"Automated release for {tag}",
            ]
        )
    assert (tmp_path / "calls").read_text().splitlines() == expected
