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

_ASSIGNMENT = re.compile(r"[A-Za-z_][A-Za-z_0-9]*=")
_WRAPPER_FLAGS = {
    "env": {"-i", "--ignore-environment", "--"},
    "sudo": {"-n", "-E", "--"},
    "command": {"-p", "--"},
    "time": {"-p", "--"},
}
_WRAPPER_VALUES = {"env": {"-u", "--unset"}, "sudo": {"-u", "--user"}}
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


def _shell_commands(run: str) -> list[list[str]]:
    """Split a shell run body into executable token lists."""
    groups = groupby(_shell_tokens(run), _is_separator)
    return [
        [shlex.split(token, comments=False)[0] for token in group]
        for separator, group in groups
        if not separator
    ]


def _after_options(words: list[str], wrapper: str, index: int) -> int:
    """Consume known wrapper options and reject ambiguous installer syntax."""
    while index < len(words) and words[index].startswith("-"):
        option = words[index]
        if option in _WRAPPER_VALUES.get(wrapper, set()):
            index += 2
        elif option in _WRAPPER_FLAGS[wrapper]:
            index += 1
        else:
            raise ValueError(f"unsupported {wrapper} option in pgtestkit install")
        if option == "--":
            break
    return index


def _executable(words: list[str]) -> list[str]:
    """Peel only recognized prefixes, never search arbitrary arguments for Cargo."""
    index = 0
    while index < len(words):
        word = words[index]
        if _ASSIGNMENT.match(word):
            index += 1
        elif word in _WRAPPER_FLAGS:
            index = _after_options(words, word, index + 1)
        else:
            break
    return words[index:]


def _cargo_install_kind(command: list[str]) -> str | None:
    """Return the install subcommand only for an executable Cargo install."""
    if command[:1] != ["cargo"]:
        return None
    rest = command[1:]
    if rest and rest[0].startswith("+"):
        rest = rest[1:]
    return rest[0] if rest[:1] in (["install"], ["binstall"]) else None


def _installed_packages(command: list[str]) -> Iterator[tuple[str, bool]]:
    """Extract version arguments from an actual Cargo installation."""
    versions = [m.group(1) for word in command if (m := _PACKAGE.fullmatch(word))]
    if not versions:
        return
    kind = _cargo_install_kind(_executable(command))
    if kind is None:
        return
    for version in versions:
        yield version, kind == "binstall"


def pgtestkit_installs(run: str) -> list[tuple[str, bool]]:
    """Return `(version, uses_binstall)` for executable `pgtestkit` installs."""
    return [
        item
        for command in _shell_commands(run)
        for item in _installed_packages(command)
    ]
