"""Extract executable `pgtestkit` installs from workflow shell run bodies.

The workflow contract must not treat shell comments or quoted `echo` text as
installation commands. Tokenizing the run body keeps the check tied to the
commands a shell would execute.
"""

from __future__ import annotations

import re
import shlex

_PACKAGE = re.compile(r"pgtestkit@(.+)")
_SEPARATOR_CHARS = frozenset(";&|<>()\n")


def _shell_commands(run: str) -> list[list[str]]:
    """Split a shell run body into executable token lists."""
    lexer = shlex.shlex(
        run.replace("\\\n", " "), posix=True, punctuation_chars=";&|<>()\n"
    )
    lexer.whitespace = " \t\r"
    lexer.whitespace_split = True
    lexer.commenters = ""
    commands: list[list[str]] = []
    current: list[str] = []
    in_comment = False
    for token in lexer:
        if in_comment:
            if token == "\n":
                in_comment = False
                if current:
                    commands.append(current)
                    current = []
            continue
        if token.startswith("#"):
            in_comment = True
            continue
        if token and all(ch in _SEPARATOR_CHARS for ch in token):
            if current:
                commands.append(current)
                current = []
            continue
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
