"""Exercise the actual Make recipes with harmless recording tools."""

from __future__ import annotations

import json
import os
from pathlib import Path
import subprocess

from ci_backend_runs import LINT_LEG_FLAGS


def test_workspace_lint_lanes(tmp_path: Path) -> None:
    """Every matrix leg must check the same features with all three tools."""
    tool = tmp_path / "record"
    tool.write_text(
        """#!/usr/bin/env python3
import json, os, sys
if sys.argv[1:] == ["nextest", "--version"]:
    sys.exit(0)
with open(os.environ["RECORD"], "a") as output:
    print(json.dumps([sys.argv[1:], os.getenv("RUSTFLAGS"), os.getenv("RUSTDOCFLAGS")]), file=output)
"""
    )
    tool.chmod(0o700)
    log = tmp_path / "commands"
    for lane, flags in LINT_LEG_FLAGS.items():
        log.write_text("")
        subprocess.run(
            [
                "make",
                f"lint-{lane}",
                f"CARGO={tool}",
                f"WHITAKER={tool}",
            ],
            env={
                **os.environ,
                "RECORD": str(log),
                "RUSTDOCFLAGS": "--document-private-items",
            },
            cwd=Path(__file__).resolve().parents[2],
            check=True,
        )
        commands = [json.loads(line) for line in log.read_text().splitlines()]
        assert len(commands) == 3, commands
        feature_args = flags.split()
        feature_args[-1] = feature_args[-1].replace(",", " ")
        (doc,) = [
            entry
            for entry in commands
            if entry[0] == ["doc", "--workspace", "--no-deps", *feature_args]
        ]
        assert doc[2] == "--document-private-items -D warnings", lane
        assert any(
            args
            == [
                "clippy",
                *feature_args,
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ]
            for args, _, _ in commands
        ), lane
        assert any(
            args == ["--all", "--", "--workspace", *feature_args, "--all-targets"]
            and rustflags == "-D warnings"
            for args, rustflags, _ in commands
        ), lane
