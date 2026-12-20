"""Extract executable `pgtestkit` installs from workflow shell run bodies.

The workflow contract must not treat shell comments or quoted `echo` text as
installation commands. Tokenizing the run body keeps the check tied to the
commands a shell would execute.
"""

from __future__ import annotations

import re
import shlex
from collections.abc import Iterator

_PACKAGE = re.compile(r"pgtestkit@(.+)")
_SEPARATOR_CHARS = frozenset(";&|<>()\n")


def _shell_tokens(run: str) -> Iterator[str]:
    """Yield tokens from a shell run body, with newlines as separators."""
    lexer = shlex.shlex(
        run.replace("\\\n", " "), posix=True, punctuation_chars=";&|<>()\n"
    )
    lexer.whitespace = " \t\r"
    lexer.whitespace_split = True
    lexer.commenters = ""
    yield from lexer


def _uncommented(tokens: Iterator[str]) -> Iterator[str]:
    """Drop shell comment text while keeping newline separators."""
    in_comment = False
    for token in tokens:
        if in_comment:
            in_comment = token != "\n"
            if not in_comment:
                yield token
        elif token.startswith("#"):
            in_comment = True
        else:
            yield token


def _is_separator(token: str) -> bool:
    """Report whether the token separates shell commands."""
    return bool(token) and all(ch in _SEPARATOR_CHARS for ch in token)


def _shell_commands(run: str) -> list[list[str]]:
    """Split a shell run body into executable token lists."""
    commands: list[list[str]] = []
    current: list[str] = []
    for token in _uncommented(_shell_tokens(run)):
        if _is_separator(token):
            if current:
                commands.append(current)
                current = []
        else:
            current.append(token)
    if current:
        commands.append(current)
    return commands


def _uses_cargo_binstall(command: list[str]) -> bool:
    """Report whether the executable command is `cargo binstall`."""
    if not command or command[0] != "cargo":
        return False
    rest = command[1:]
    if rest and rest[0].startswith("+"):
        rest = rest[1:]
    return bool(rest) and rest[0] == "binstall"


def pgtestkit_installs(run: str) -> list[tuple[str, bool]]:
    """Return `(version, uses_binstall)` for executable `pgtestkit` installs."""
    installs: list[tuple[str, bool]] = []
    for command in _shell_commands(run):
        uses_binstall = _uses_cargo_binstall(command)
        for token in command:
            match = _PACKAGE.fullmatch(token)
            if match:
                installs.append((match.group(1), uses_binstall))
    return installs
