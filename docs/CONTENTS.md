# Documentation contents

This file provides a guide to the mxd documentation, organized by purpose and
audience.

## Getting started

Start here for newcomers to the project.

- [`../README.md`](../README.md) — Project overview, quick start, and basic
  usage.
- [`users-guide.md`](users-guide.md) — Guide to running the server binaries
  and using administrative commands.
- [`mxd-v0-2-0-change-guide.md`](mxd-v0-2-0-change-guide.md) — What changed in
  the v0.2.0 development line, and how to check a deployment's configuration.
- [`developers-guide.md`](developers-guide.md) — Developer workflow, quality
  gates, and local setup.

## Understanding the architecture

Documents that explain the system's design and structure.

- [`design.md`](design.md) — Comprehensive architecture document covering the
  hexagonal (ports-and-adapters) design, runtime selection, and component
  boundaries.
- [`repository-layout.md`](repository-layout.md) — Organization of the codebase
  and the purpose of each directory.
- [`adopting-hexagonal-architecture-in-the-mxd-wireframe-migration.md`](adopting-hexagonal-architecture-in-the-mxd-wireframe-migration.md)
  — Notes on adopting hexagonal architecture during the Wireframe migration.

## Protocol and data models

Reference documentation for the Hotline protocol and data models.

- [`protocol.md`](protocol.md) — Hotline protocol specification, message
  formats, and transaction types.
- [`chat-schema.md`](chat-schema.md) — Chat system data model and schema.
- [`news-schema.md`](news-schema.md) — News system data model and schema.
- [`file-sharing-design.md`](file-sharing-design.md) — File sharing
  architecture and design.
- [`cte-extension-design.md`](cte-extension-design.md) — Common Table
  Expression extension for Diesel.

## Development guides

Detailed guides for specific development concerns.

### Testing

- [`rstest-bdd-users-guide.md`](rstest-bdd-users-guide.md) — Behaviour-driven
  development with rstest-bdd.
- [`rstest-bdd-wireframe-server-harness-design.md`](rstest-bdd-wireframe-server-harness-design.md)
  — Proposed in-process harness for mxd Wireframe server behavioural tests.
- [`rstest-bdd-v0-5-0-migration-guide.md`](rstest-bdd-v0-5-0-migration-guide.md)
  — Historical migration to rstest-bdd v0.5.0.
- [`rstest-bdd-v0-6-0-migration-guide.md`](rstest-bdd-v0-6-0-migration-guide.md)
  — Immutable upstream v0.6.1 migration guide (historical v0.6.0 path).
- [`rstest-bdd-v0-6-0-provenance.md`](rstest-bdd-v0-6-0-provenance.md)
  — Verified v0.6.1 import provenance, migration evidence, and clickable
  upstream links for the imported guides' relative references.
- [`rstest-bdd-v0-6-0-link-map.json`](rstest-bdd-v0-6-0-link-map.json)
  — Machine-readable relative-link mapping; Markdown links are in the
  provenance document.
- [`rust-testing-with-rstest-fixtures.md`](rust-testing-with-rstest-fixtures.md)
  — Testing patterns using rstest fixtures.
- [`rust-doctest-dry-guide.md`](rust-doctest-dry-guide.md) — Patterns for
  avoiding duplication in Rust doctests.
- [`reliable-testing-in-rust-via-dependency-injection.md`](reliable-testing-in-rust-via-dependency-injection.md)
  — Testing strategies using dependency injection.
- [`verification-strategy.md`](verification-strategy.md) — Overall testing and
  verification approach.
- [`fuzzing.md`](fuzzing.md) — Fuzzing harness setup and usage.

### Database

- [`supporting-both-sqlite3-and-postgresql-in-diesel.md`](supporting-both-sqlite3-and-postgresql-in-diesel.md)
  — Dual-database support implementation.
- [`pgtestkit-users-guide.md`](pgtestkit-users-guide.md) — Immutable upstream
  `pgtestkit` v0.9.0 users' guide for the embedded PostgreSQL test harness.
- [`pgtestkit-v0-9-0-migration-guide.md`](pgtestkit-v0-9-0-migration-guide.md)
  — Immutable upstream migration guide from v0.8.0 to v0.9.0.
- [`pgtestkit-v0-9-0-provenance.md`](pgtestkit-v0-9-0-provenance.md) — Upstream
  source, checksums, and link mappings for the pgtestkit v0.9.0 import.

### Configuration and utilities

- [`ortho-config-users-guide.md`](ortho-config-users-guide.md) — Configuration
  guide for OrthoConfig v0.12.0.
- [`ortho-config-v0-12-0-migration-guide.md`](ortho-config-v0-12-0-migration-guide.md)
  — OrthoConfig v0.12.0 migration guide.
- [`ortho-config-v0-11-0-migration-guide.md`](ortho-config-v0-11-0-migration-guide.md)
  — OrthoConfig v0.11.0 migration guide.
- [`ortho-config-v0-10-0-migration-guide.md`](ortho-config-v0-10-0-migration-guide.md)
  — Historical OrthoConfig v0.10.0 migration guide.
- [`ortho-config-v0-9-0-migration-guide.md`](ortho-config-v0-9-0-migration-guide.md)
  — Historical OrthoConfig v0.9.0 migration guide.
- [`ortho-config-v0-7-0-migration-guide.md`](ortho-config-v0-7-0-migration-guide.md)
  — Historical OrthoConfig v0.7.0 migration guide.
- [`ortho-config-v0-6-0-migration-guide.md`](ortho-config-v0-6-0-migration-guide.md)
  — Historical OrthoConfig v0.6.0 migration guide.
- [`ortho-config-v0-12-0-provenance.md`](ortho-config-v0-12-0-provenance.md)
  — Upstream source, checksums, and link mappings for the v0.12.0 import.
- [`ortho-config-v0-10-0-provenance.md`](ortho-config-v0-10-0-provenance.md)
  — Historical v0.10.0 import provenance.
- `v0-9-0-migration-guide.md`, `v0-10-0-migration-guide.md`,
  `v0-11-0-migration-guide.md`, and `v0-12-0-migration-guide.md` —
  Upstream-relative landing pages that forward to the imported copies.
- [`whitaker-users-guide.md`](whitaker-users-guide.md) — Whitaker component
  guide.
- [`wireframe-users-guide.md`](wireframe-users-guide.md) — Wireframe library
  usage guide.
- [`wireframe-v0-2-0-to-v0-3-0-migration-guide.md`](wireframe-v0-2-0-to-v0-3-0-migration-guide.md)
  — Migrating from Wireframe v0.2.0 to v0.3.0.
- [`wireframe-v0-3-0-to-v0-4-0-alpha2-migration-guide.md`][wireframe-migration]
  — Migrating from Wireframe v0.3.0 to v0.4.0-alpha2 with provenance and local
  mxd adaptations.

[wireframe-migration]: wireframe-v0-3-0-to-v0-4-0-alpha2-migration-guide.md

## Planning and roadmap

Documents for project planning and tracking progress.

- [`roadmap.md`](roadmap.md) — Implementation roadmap with phases, steps, and
  measurable tasks.
- [`postmortems/pgtestkit-v0-9-0-adoption.md`](postmortems/pgtestkit-v0-9-0-adoption.md)
  — Post-adoption assessment of pgtestkit 0.9.0.
- [`postmortems/diesel-cte-ext-v0-4-0-beta1-adoption.md`][diesel-cte-beta1]
  — Downstream qualification report for the diesel-cte-ext v0.4.0-beta1
  adoption.
- [`migration-plan-moving-mxd-protocol-implementation-to-wireframe.md`](migration-plan-moving-mxd-protocol-implementation-to-wireframe.md)
  — Detailed plan for migrating protocol handling to Wireframe.
- [`execplans/issue-759-migrate-from-ortho-config-v0-10-0-to-v0-12-0.md`](execplans/issue-759-migrate-from-ortho-config-v0-10-0-to-v0-12-0.md)
  — Evidence and validation plan for the OrthoConfig v0.12.0 migration.
- [`execplans/issue-669-migrate-from-ortho-config-v0-3-0-to-v0-10-0.md`](execplans/issue-669-migrate-from-ortho-config-v0-3-0-to-v0-10-0.md)
  — Evidence and validation plan for the OrthoConfig v0.10.0 migration.
- [`execplans/`](execplans/) — Execution plans for individual roadmap tasks.

## Architectural decisions

Architectural Decision Records (ADRs) capture significant design decisions.

- [`adrs/adr-0001-separate-login-authentication-and-reply-augmentation.md`](adrs/adr-0001-separate-login-authentication-and-reply-augmentation.md)
  — ADR 0001: Separate login authentication and reply augmentation (superseded).
- [`adrs/adr-0002-compatibility-guardrails-and-augmentation.md`](adrs/adr-0002-compatibility-guardrails-and-augmentation.md)
  — ADR 0002: Compatibility guardrails and augmentation (accepted; amended by
  ADR-0004).
- [`adrs/adr-0003-split-login-authentication-and-reply-augmentation.md`](adrs/adr-0003-split-login-authentication-and-reply-augmentation.md)
  — ADR 0003: Split login authentication and reply augmentation (proposed).
- [`adrs/adr-0004-amend-adr-0002-status-summary.md`](adrs/adr-0004-amend-adr-0002-status-summary.md)
  — ADR 0004: Amendment to the ADR 0002 status summary (accepted).
- [`adrs/adr-0005-outbound-push-and-broadcast-policy.md`][adr-0005]
  — ADR 0005: Outbound push and broadcast policy (accepted).

## Reference

Quick reference and miscellaneous documentation.

- [`documentation-style-guide.md`](documentation-style-guide.md) — Conventions
  for authoring documentation (spelling, formatting, ADR templates).
- [`internal-compatibility-matrix.md`](internal-compatibility-matrix.md) —
  Client compatibility matrix for release validation.
- [`release-notes-qa-sign-off.md`](release-notes-qa-sign-off.md) — QA sign-off
  checklist for releases.
- [`complexity-antipatterns-and-refactoring-strategies.md`](complexity-antipatterns-and-refactoring-strategies.md)
  — Guidance on recognizing and addressing code complexity.
- [`mermaid-validation.md`](mermaid-validation.md) — Validating Mermaid
  diagrams in documentation.
- [`codescene-cli.md`](codescene-cli.md) — CodeScene CLI notes.

[adr-0005]: adrs/adr-0005-outbound-push-and-broadcast-policy.md
[diesel-cte-beta1]: postmortems/diesel-cte-ext-v0-4-0-beta1-adoption.md

## Document conventions

This documentation follows the conventions defined in
[`documentation-style-guide.md`](documentation-style-guide.md):

- British English (en-GB-oxendict) spelling.
- Sentence case for headings.
- 80-column wrap for paragraphs.
- 120-column wrap for code blocks.
- Oxford comma where it aids comprehension.
- Footnotes for references using `[^label]` syntax.
