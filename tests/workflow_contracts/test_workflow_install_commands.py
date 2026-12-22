"""Guard executable-install detection around comments and here-documents."""

import pytest
from hypothesis import given
from hypothesis import strategies as st

from workflow_install_commands import pgtestkit_installs


@pytest.mark.parametrize("gap", ["\n", "\n\n", "\n\n\n"])
def test_install_after_a_comment_remains_executable(gap: str) -> None:
    """Comment termination must survive grouped newline punctuation."""
    run = f"# preparation{gap}cargo binstall pgtestkit@0.9.0\n"
    assert pgtestkit_installs(run) == [("0.9.0", True)], (
        f"the install following the comment must be detected in {run!r}"
    )


@pytest.mark.parametrize(
    "run",
    [
        "cat <<'EOF'\ncargo binstall pgtestkit@0.9.0\nEOF\n",
        'cat <<"EOF"\ncargo binstall pgtestkit@0.9.0\nEOF\n',
        "cat <<'E F'\nE\\\nF\ncargo binstall pgtestkit@0.9.0\nE F\n",
        "cat <<EOF\nx\\\nEOF\ncargo binstall pgtestkit@0.9.0\nEOF\n",
        "cat <<EOF\ncargo binstall pgtestkit@0.9.0\nEOF\n",
        "cat <<-EOF\n\tcargo binstall pgtestkit@0.9.0\n\tEOF\n",
        "cat <<A <<'B'\ncargo binstall pgtestkit@0.9.0\nA\n"
        "cargo binstall pgtestkit@0.9.0\nB\n",
    ],
)
def test_here_document_input_does_not_install_a_package(run: str) -> None:
    """Literal input cannot satisfy the executable installation contract."""
    assert pgtestkit_installs(run) == [], (
        f"here-document contents must not count as an install in {run!r}"
    )
    following = run + "cargo binstall pgtestkit@0.9.0\n"
    assert pgtestkit_installs(following) == [("0.9.0", True)], (
        f"the executable install after the here-document must be detected in {following!r}"
    )


def test_quoted_here_document_operator_does_not_hide_the_next_install() -> None:
    """An operator printed as quoted text must not open a here-document."""
    run = 'echo "<<EOF"\ncargo binstall pgtestkit@0.9.0\n'
    assert pgtestkit_installs(run) == [("0.9.0", True)], (
        "quoted output must not hide a later executable install"
    )


@given(
    version=st.from_regex(r"[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}", fullmatch=True),
    delimiter=st.text(alphabet="ABCDEF_", min_size=1, max_size=12),
    newlines=st.integers(min_value=1, max_value=8),
)
def test_only_executable_install_survives(
    version: str, delimiter: str, newlines: int
) -> None:
    """Vary the release, delimiter and comment gap around a real install."""
    install = f"cargo binstall pgtestkit@{version}"
    prefix = f"cat <<'{delimiter}'\n{install}\n{delimiter}\n# {install}"
    run = prefix + "\n" * newlines + install
    assert pgtestkit_installs(run) == [(version, True)], (
        f"expected exactly one executable install in {run!r}"
    )


@pytest.mark.parametrize(
    "opening, body", [("EOF", "x\\\\\nEOF"), ("'EOF'", "x\\\nEOF"), ("EOF", "E\\\nOF")]
)
def test_body_terminator_releases_the_next_command(opening: str, body: str) -> None:
    """Escaped backslashes and quoted delimiters preserve physical line breaks."""
    run = f"cat <<{opening}\n{body}\ncargo binstall pgtestkit@0.9.0\n"
    assert pgtestkit_installs(run) == [("0.9.0", True)], f"missed install in {run!r}"
