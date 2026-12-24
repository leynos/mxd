"""Extract executable `pgtestkit` installs from workflow shell run bodies.

The workflow contract must not treat shell comments or quoted `echo` text as
installation commands. Tokenizing the run body keeps the check tied to the
commands a shell would execute.
"""

from __future__ import annotations

import re
import shlex
from collections.abc import Iterator
from itertools import groupby
from typing import NamedTuple

_ASSIGNMENT = re.compile(r"[A-Za-z_][A-Za-z_0-9]*=")
_WRAPPER_FLAGS = {
    "env": {"-i", "--ignore-environment", "--"},
    "sudo": {"-n", "-E", "--"},
    "command": {"-p", "--"},
    "time": {"-p", "--"},
}
_WRAPPER_VALUES = {
    "env": {"-u", "--unset", "-C", "--chdir", "-S", "--split-string"},
    "sudo": {"-u", "--user", "-g", "--group", "-h", "--host"},
}
# None forbids assignments after the wrapper; True uses decoded arguments and
# False uses the raw shell word, as the shell does for `time`. `sudo` accepts
# VAR=value arguments before the command, while `command` does not.
_WRAPPER_ASSIGNMENTS: dict[str, bool | None] = {
    "env": True,
    "sudo": True,
    "command": None,
    "time": False,
}
_INSTALL_VALUE_OPTIONS = frozenset(
    {
        "--index",
        "--registry",
        "--git",
        "--branch",
        "--tag",
        "--rev",
        "--path",
        "--root",
        "--message-format",
        "--color",
        "--config",
        "-Z",
        "--bin",
        "--example",
        "--features",
        "-F",
        "--jobs",
        "-j",
        "--profile",
        "--target",
        "--target-dir",
        "--targets",
        "--manifest-path",
        "--bin-dir",
        "--pkg-fmt",
        "--pkg-url",
        "--rate-limit",
        "--strategies",
        "--disable-strategies",
        "--maximum-resolution-timeout",
        "--github-token",
    }
)
_SPLIT_STRING_OPTIONS = frozenset({"-S", "--split-string"})
_PACKAGE = re.compile(r"pgtestkit@(.+)")
_SEPARATOR = re.compile(r"[;&|<>()\n]+")
_SHELL_TOKEN = re.compile(
    r"(?P<comment>\#[^\n]*)"
    rf"|(?P<separator>{_SEPARATOR.pattern})"
    r"|(?P<word>(?:[^\s;&|<>()'\"\\]|'[^']*'|\"(?:\\[\s\S]|[^\"\\])*\"|\\[\s\S])+)"
)


def _delimiter(tokens: Iterator[str]) -> tuple[str, bool, bool]:
    """Decode a delimiter and its tab-stripping and quoting flags."""
    raw = next(tokens, "")
    strip_tabs = raw.startswith("-")
    if strip_tabs:
        raw = raw[1:] or next(tokens, "")
    delimiter = "".join(shlex.split(raw))
    return delimiter, strip_tabs, raw != delimiter


def _heredocs(line: str) -> Iterator[tuple[str, bool, bool]]:
    """Preserve quotes so a quoted redirection remains ordinary text."""
    if "<<" not in line:
        return
    # Preserve quotes so a quoted "<<" remains ordinary command text.
    lexer = shlex.shlex(line, posix=False, punctuation_chars=";&|<>()")
    lexer.whitespace_split = True
    tokens = iter(lexer)
    for token in tokens:
        if token == "<<":
            yield _delimiter(tokens)


def _logical_lines(lines: Iterator[str]) -> Iterator[str]:
    """Join unquoted body lines ending in an odd number of backslashes."""
    pending = ""
    for line in lines:
        text = line.rstrip("\r\n")
        trailing = len(text) - len(text.rstrip("\\"))
        if trailing % 2:
            pending += text[:-1]
            continue
        yield pending + text
        pending = ""


def _skip_body(
    lines: Iterator[str], delimiter: str, strip_tabs: bool, quoted: bool
) -> None:
    """Consume input through the matching delimiter."""
    for line in lines if quoted else _logical_lines(lines):
        candidate = line.lstrip("\t") if strip_tabs else line
        if candidate.rstrip("\r\n") == delimiter:
            break


def _without_heredoc_bodies(run: str) -> str:
    """Keep command lines while dropping their queued here-document input."""
    lines = iter(run.splitlines(keepends=True))
    commands: list[str] = []
    for line in lines:
        commands.append(line)
        for delimiter, strip_tabs, quoted in _heredocs(line):
            _skip_body(lines, delimiter, strip_tabs, quoted)
    return "".join(commands)


def _shell_tokens(run: str) -> Iterator[str]:
    """Keep raw quotes until operators and comments have been classified."""
    source = _without_heredoc_bodies(run).replace("\\\n", "")
    end = 0
    for token in _SHELL_TOKEN.finditer(source):
        if source[end : token.start()].strip():
            raise ValueError("unsupported or unterminated shell token")
        end = token.end()
        if token.lastgroup != "comment":
            yield token.group()
    if source[end:].strip():
        raise ValueError("unsupported or unterminated shell token")


def _is_separator(token: str) -> bool:
    """Report whether the token separates shell commands."""
    return _SEPARATOR.fullmatch(token) is not None


class _ShellWord(NamedTuple):
    """A shell word in its raw quoted form and its decoded form."""

    raw: str
    text: str


def _shell_commands(run: str) -> list[list[_ShellWord]]:
    """Split a shell run body into executable token lists."""
    groups = groupby(_shell_tokens(run), _is_separator)
    return [
        [_ShellWord(token, shlex.split(token, comments=False)[0]) for token in group]
        for separator, group in groups
        if not separator
    ]


def _is_option(word: str) -> bool:
    """Report whether a shell word is parsed as a command-line option."""
    return word.startswith("-")


def _wrapper_step(words: list[_ShellWord], wrapper: str, index: int) -> int:
    """Consume one wrapper option and return the next word index."""
    option = words[index].text
    if option in _WRAPPER_FLAGS[wrapper]:
        return index + 1
    if option not in _WRAPPER_VALUES.get(wrapper, set()):
        raise ValueError(f"unsupported {wrapper} option in pgtestkit install")
    # `env -S` consumes the next word as its own command string, not as a
    # plain argument, so reject it rather than guess its parsing.
    if option in _SPLIT_STRING_OPTIONS or index + 1 >= len(words):
        raise ValueError(f"unsupported {wrapper} option in pgtestkit install")
    return index + 2


def _after_options(words: list[_ShellWord], wrapper: str, index: int) -> int:
    """Consume known wrapper options and reject ambiguous installer syntax."""
    while index < len(words) and _is_option(words[index].text):
        option = words[index].text
        index = _wrapper_step(words, wrapper, index)
        if option == "--":
            break
    return index


def _is_assignment(word: _ShellWord, allow_decoded: bool | None) -> bool:
    """Apply the assignment rule of the current shell or wrapper position."""
    if allow_decoded is None:
        return False
    candidate = word.text if allow_decoded else word.raw
    return _ASSIGNMENT.match(candidate) is not None


def _is_wrapper(word: _ShellWord, time_available: bool) -> bool:
    """Report whether a word names a wrapper usable at this pipeline position."""
    if word.text == "time":
        return time_available
    return word.text in _WRAPPER_FLAGS


def _peel_prefix(words: list[_ShellWord]) -> int:
    """Return the index where the executable command begins."""
    index = 0
    allow_decoded: bool | None = False
    # Bash recognizes `time` only at the start of a pipeline, before any
    # assignment or other wrapper.
    time_available = True
    while index < len(words):
        word = words[index]
        if _is_wrapper(word, time_available):
            index = _after_options(words, word.text, index + 1)
            allow_decoded = _WRAPPER_ASSIGNMENTS[word.text]
            time_available = False
        elif _is_assignment(word, allow_decoded):
            index += 1
            time_available = False
        else:
            break
    return index


def _executable(words: list[_ShellWord]) -> list[str]:
    """Peel only recognized prefixes, never search arbitrary arguments for Cargo."""
    index = _peel_prefix(words)
    return [word.text for word in words[index:]]


def _cargo_install(command: list[str]) -> tuple[str, list[str]] | None:
    """Return the install kind and arguments for an executable Cargo install."""
    if command[:1] != ["cargo"]:
        return None
    rest = command[1:]
    if rest and rest[0].startswith("+"):
        rest = rest[1:]
    if not rest or rest[0] not in ("install", "binstall"):
        return None
    return rest[0], rest[1:]


def _version_argument(argument: str, rest: Iterator[str]) -> tuple[bool, str | None]:
    """Consume a `--version` option or its value, reporting whether it matched."""
    if argument.startswith("--version="):
        return True, argument.removeprefix("--version=")
    if argument == "--version":
        return True, next(rest, None)
    return False, None


def _install_arguments(arguments: list[str]) -> tuple[list[str], str | None]:
    """Return package arguments and any `--version` value."""
    packages: list[str] = []
    version: str | None = None
    rest = iter(arguments)
    for argument in rest:
        if argument == "--":
            packages.extend(rest)
            break
        is_version, value = _version_argument(argument, rest)
        if is_version:
            version = value
        elif argument in _INSTALL_VALUE_OPTIONS:
            next(rest, None)
        elif not _is_option(argument):
            packages.append(argument)
    return packages, version


def _installed_packages(
    command: list[_ShellWord],
) -> Iterator[tuple[str | None, bool]]:
    """Extract pgtestkit package specifications from a Cargo installation."""
    install = _cargo_install(_executable(command))
    if install is None:
        return
    kind, arguments = install
    packages, version = _install_arguments(arguments)
    for package in packages:
        if package == "pgtestkit":
            yield version, kind == "binstall"
        elif (match := _PACKAGE.fullmatch(package)) is not None:
            yield match.group(1), kind == "binstall"


def pgtestkit_installs(run: str) -> list[tuple[str | None, bool]]:
    """Return `(version, uses_binstall)` for executable `pgtestkit` installs.

    A version is `None` when the install names the package without pinning a
    version, which still counts as an installation for the exactly-once check.
    """
    return [
        item
        for command in _shell_commands(run)
        for item in _installed_packages(command)
    ]
