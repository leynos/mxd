# Architectural decision record (ADR) 0005: Adopt cargo-audit

## Status

Accepted on 2026-05-28.
[Pull request #323](https://github.com/leynos/mxd/pull/323) adopted
`cargo-audit` for local and continuous integration (CI) checks.

## Date

2026-12-26

## Context and problem statement

A passing build says nothing about advisories published since Cargo resolved
the dependencies. Before #323, contributors had no automated repository gate
that compared the resolved versions with the RustSec advisory database.
Checking every manifest independently would also give misleading results where
a workspace member shares the root lockfile.

## Decision outcome

Use `make audit` locally and in CI. CI installs the tool with
`cargo binstall --no-confirm cargo-audit`. The underlying `rust-audit` target
discovers manifests outside build and dependency directories. It runs
`cargo audit` in each directory with an adjacent `Cargo.lock`, reports skipped
manifests and fails if no audit succeeds. Workspace members without their own
lockfile rely on the workspace audit.

## Goals and non-goals

A vulnerability finding should fail the gate unless an explicit exception
applies. Informational advisories remain warnings under the default policy. A
successful audit does not establish that the dependency graph is free of
unknown defects or that the manifest admits the submitted lockfile. The separate
`make check-locked` gate checks the latter.

## Migration plan

The adoption refreshed the root lockfile and removed the stale
`validator/Cargo.lock`. Future independent workspaces need their own current
lockfile beside the manifest to enter the audit.

## Consequences

Each CI audit needs access to refresh the advisory database. The same lockfile
can therefore fail tomorrow without a source change. An audit command failure
needs investigation even when the cause is connectivity.

CI subsequently exempted Dependabot pull requests because an unrelated advisory
could block dependency updates. A weekly
[scheduled audit](../../.github/workflows/audit.yml) checks the default branch
to cover that gap. The [CI workflow](../../.github/workflows/ci.yml) and
[Makefile](../../Makefile) retain the same entry point.
