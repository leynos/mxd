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


@pytest.mark.parametrize("argument", ['"#"', "'#'", r"\#", "prefix#suffix"])
def test_hash_arguments_do_not_hide_an_extra_install(argument: str) -> None:
    """Only an unquoted hash beginning a word starts a comment."""
    run = (
        "cargo binstall pgtestkit@0.9.0\n"
        f"echo {argument}; cargo install pgtestkit@0.9.1"
    )
    assert pgtestkit_installs(run) == [("0.9.0", True), ("0.9.1", False)], (
        f"hash argument hid the prohibited additional install in {run!r}"
    )


@pytest.mark.parametrize("argument", ['";"', "'&&'", r"\;", '"\n"'])
def test_quoted_operators_do_not_create_an_install(argument: str) -> None:
    """Printed operators remain words until a real separator is reached."""
    printed = f"echo {argument} cargo binstall pgtestkit@0.9.0"
    assert pgtestkit_installs(printed) == [], (
        f"printed command text counted as an installation in {printed!r}"
    )
    run = printed + "; cargo binstall pgtestkit@0.9.1"
    assert pgtestkit_installs(run) == [("0.9.1", True)], (
        f"real separator did not release the executable installation in {run!r}"
    )


@pytest.mark.parametrize(
    "prefix",
    [
        'echo "pgtestkit@0.9.0"',
        "printf '%s' pgtestkit@0.9.0",
        "cargo check pgtestkit@0.9.0",
        "cargo +stable check pgtestkit@0.9.0",
    ],
)
def test_non_install_packages_do_not_count_toward_installations(prefix: str) -> None:
    """Only cargo install and binstall contribute to the exactly-once check."""
    run = prefix + "\ncargo binstall pgtestkit@0.9.0"
    assert pgtestkit_installs(run) == [("0.9.0", True)], (
        f"non-install package argument counted as an installation in {run!r}"
    )


@pytest.mark.parametrize(
    "run, expected",
    [
        ('"ca"rgo binstall pgtestkit@"0.9.0"', [("0.9.0", True)]),
        ("cargo +stable install 'pgtestkit@0.9.0'", [("0.9.0", False)]),
        ("car\\\ngo binstall pgtestkit@0.9.0", [("0.9.0", True)]),
        ('# ignored "; cargo install pgtestkit@0.9.1\n\n', []),
    ],
)
def test_shell_words_are_decoded_after_comment_and_operator_classification(
    run: str, expected: list[tuple[str, bool]]
) -> None:
    """Preserve quoted and continued executable words without parsing comments."""
    assert pgtestkit_installs(run) == expected, (
        f"unexpected executable installations in {run!r}"
    )


@st.composite
def _shell_step(draw: st.DrawFn) -> tuple[str, tuple[str, bool] | None]:
    """Build shell fragments and their expected effects without parsing text."""
    version = draw(st.from_regex(r"[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}", fullmatch=True))
    binstall = draw(st.booleans())
    verb = "binstall" if binstall else "install"
    install = f"cargo {verb} pgtestkit@{version}"
    kind = draw(st.sampled_from(["install", "comment", "quoted", "input", "operator"]))
    if kind == "comment":
        return f"# {install}\n", None
    if kind == "input":
        delimiter = draw(st.text(alphabet="ABCDE_", min_size=1, max_size=10))
        opener = draw(st.sampled_from([delimiter, f"'{delimiter}'", f'"{delimiter}"']))
        dash, indent = draw(st.sampled_from([("", ""), ("-", "\t")]))
        return f"cat <<{dash}{opener}\n{indent}{install}\n{indent}{delimiter}\n", None
    quote = draw(st.sampled_from(["'", '"']))
    if kind == "quoted":
        return f"echo {quote}{install}{quote}\n", None
    separator = draw(st.sampled_from([";", "&&", "||", "|", "\n", "\n\n"]))
    if kind == "operator":
        return f"echo {quote}{separator}{quote} {install}\n", None
    cargo = draw(
        st.sampled_from(["cargo", "car\\\ngo", r"car\go", "'cargo'", '"cargo"'])
    )
    prefix = draw(st.sampled_from(['echo "#"', "echo '#'", r"echo \#", "echo word"]))
    package = draw(
        st.sampled_from([f"pgtestkit@{version}", f"{quote}pgtestkit@{version}{quote}"])
    )
    return f"{prefix} {separator} {cargo} {verb} {package}\n", (version, binstall)


@given(steps=st.lists(_shell_step(), min_size=1, max_size=10))
def test_only_cargo_commands_contribute_in_order(
    steps: list[tuple[str, tuple[str, bool] | None]],
) -> None:
    """Every install contributes once and literal shell data contributes nothing."""
    run = "".join(fragment for fragment, _ in steps)
    expected = [effect for _, effect in steps if effect is not None]
    assert pgtestkit_installs(run) == expected, (
        f"wrong installation sequence in {run!r}"
    )
