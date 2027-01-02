# Repository layout

This document describes the organization of the mxd codebase and the purpose of
each major directory and file.

## Top-level structure

```text
mxd/
├── AGENTS.md              # Assistant coding guidelines
├── Cargo.lock             # Dependency lock file
├── Cargo.toml             # Workspace and package manifest
├── LICENSE                # Project licence
├── Makefile               # Build and development tasks
├── README.md              # Project overview and quick start
├── build.rs               # Build script for code generation
├── clippy.toml            # Clippy configuration
├── codecov.yml            # Code coverage configuration
├── diesel.toml            # Diesel Object–relational mapping (ORM) configuration
├── migrations/            # Database schema migrations
├── rust-toolchain.toml    # Rust toolchain specification
├── src/                   # Source code
├── tests/                 # Integration and behavioural tests
├── docs/                  # Documentation
├── crates/                # Additional crate workspaces
├── cli-defs/              # CLI definition utilities
├── fuzz/                  # Fuzzing harness
├── test-util/             # Test utilities and fixtures
└── validator/             # Protocol validation harness
```

## Source code organization (`src/`)

The `src/` directory follows a hexagonal architecture pattern, separating
domain logic from infrastructure adapters.

```text
src/
├── lib.rs                 # Library entry point
├── main.rs                # Legacy server binary entry point
├── bin/                   # Additional binary entry points
│   ├── gen_corpus.rs      # Fuzzing corpus generator
│   └── mxd_wireframe_server.rs  # Wireframe server binary
├── db/                    # Database adapter (Diesel ORM)
├── domain/                # Core domain logic
├── server/                # Server runtime and CLI
│   ├── admin.rs           # Administrative subcommands
│   ├── cli.rs             # CLI argument parsing
│   ├── legacy.rs          # Legacy networking runtime
│   ├── wireframe.rs       # Wireframe bootstrap
│   └── mod.rs             # Server module entry
├── transaction/           # Hotline transaction handling
├── wireframe/             # Wireframe protocol adapter
└── wireframe_compat/      # Compatibility layer for Wireframe
```

## Documentation (`docs/`)

Documentation is organized by purpose and audience.

### Core documentation

- `design.md` — Comprehensive architecture and design decisions.
- `protocol.md` — Hotline protocol specification and implementation notes.
- `roadmap.md` — Implementation roadmap with phases and tasks.
- `execplans/3-1-1-file-node-schema-and-permission-model.md` — File metadata
  and permission-model execution plan.
- `users-guide.md` — End-user guide for running the server.
- `mxd-v0-2-0-change-guide.md` — Configuration and command-line changes in the
  v0.2.0 development line.
- `developers-guide.md` — Developer workflow and quality gates.

### Architecture and decisions

- `documentation-style-guide.md` — Conventions for authoring documentation.
- `adopting-hexagonal-architecture-in-the-mxd-wireframe-migration.md` —
  Hexagonal architecture adoption notes.
- `adrs/adr-*.md` — Architectural Decision Records (ADRs):
  - `adrs/adr-0001-separate-login-authentication-and-reply-augmentation.md`
  - `adrs/adr-0002-compatibility-guardrails-and-augmentation.md`
  - `adrs/adr-0003-split-login-authentication-and-reply-augmentation.md`
  - `adrs/adr-0005-outbound-push-and-broadcast-policy.md`

### Feature-specific documentation

- `chat-schema.md` — Chat system data model.
- `news-schema.md` — News system data model.
- `file-sharing-design.md` — File sharing architecture.
- `cte-extension-design.md` — Common Table Expression extension design.
- `internal-compatibility-matrix.md` — Client compatibility matrix.
- `verification-strategy.md` — Testing and verification approach.
- `fuzzing.md` — Fuzzing harness documentation.

### User guides

- `ortho-config-users-guide.md` — OrthoConfig v0.12.0 configuration guide.
- `ortho-config-v0-12-0-migration-guide.md` — OrthoConfig v0.12.0 migration
  guide.
- `ortho-config-v0-11-0-migration-guide.md` — OrthoConfig v0.11.0 migration
  guide.
- `ortho-config-v0-10-0-migration-guide.md` — Historical OrthoConfig v0.10.0
  migration guide.
- `ortho-config-v0-9-0-migration-guide.md` — Historical OrthoConfig v0.9.0
  migration guide.
- `ortho-config-v0-7-0-migration-guide.md` — Historical OrthoConfig v0.7.0
  migration guide.
- `ortho-config-v0-6-0-migration-guide.md` — Historical OrthoConfig v0.6.0
  migration guide.
- `ortho-config-v0-12-0-provenance.md` — Upstream source, checksums, and link
  mappings for the v0.12.0 import.
- `ortho-config-v0-10-0-provenance.md` — Historical v0.10.0 import provenance.
- `v0-9-0-migration-guide.md`, `v0-10-0-migration-guide.md`,
  `v0-11-0-migration-guide.md`, and `v0-12-0-migration-guide.md` —
  Upstream-relative landing pages that forward to the imported copies.
- `pgtestkit-users-guide.md` — Immutable upstream `pgtestkit` v0.9.0 users'
  guide.
- `pgtestkit-v0-9-0-migration-guide.md` — Immutable upstream v0.9.0 migration
  guide.
- `pgtestkit-v0-9-0-provenance.md` — Upstream source, checksums, and link
  mappings for the pgtestkit v0.9.0 import.
- `rstest-bdd-users-guide.md` — Behaviour-driven testing guide.
- `rstest-bdd-v0-5-0-migration-guide.md` — Historical migration guide for
  rstest-bdd v0.5.0.
- `rstest-bdd-v0-6-0-migration-guide.md` — Immutable upstream v0.6.1 guide
  (historical v0.6.0 path; includes the v0.6.1 upgrade section).
- `rstest-bdd-v0-6-0-provenance.md` — v0.6.1 import provenance, historical
  v0.6.0 evidence, and local migration notes.
- `rstest-bdd-v0-6-0-link-map.json` — Upstream relative-link destinations.
- `rust-testing-with-rstest-fixtures.md` — Testing patterns with rstest.
- `rust-doctest-dry-guide.md` — Doctest patterns guide.
- `whitaker-users-guide.md` — Whitaker component guide.
- `wireframe-users-guide.md` — Wireframe library guide.
- `wireframe-v0-2-0-to-v0-3-0-migration-guide.md` — Wireframe v0.3.0 migration.
- `wireframe-v0-3-0-to-v0-4-0-alpha2-migration-guide.md` — Wireframe alpha2
  migration and provenance.

### Planning and process

- `migration-plan-moving-mxd-protocol-implementation-to-wireframe.md` —
  Protocol migration plan.
- `complexity-antipatterns-and-refactoring-strategies.md` — Refactoring
  guidance.
- `reliable-testing-in-rust-via-dependency-injection.md` — Testing strategies.
- `supporting-both-sqlite3-and-postgresql-in-diesel.md` — Dual-database
  support notes.
- `release-notes-qa-sign-off.md` — QA sign-off checklist.
- `mermaid-validation.md` — Mermaid diagram validation.
- `codescene-cli.md` — CodeScene CLI notes.

### Postmortems (`docs/postmortems/`)

- `pgtestkit-v0-9-0-adoption.md` — Evidence-led assessment of the pgtestkit
  0.9.0 adoption.
- `diesel-cte-ext-v0-4-0-beta1-adoption.md` — Downstream qualification report
  for the diesel-cte-ext v0.4.0-beta1 beta adoption.

### Execution plans (`docs/execplans/`)

Detailed execution plans for roadmap tasks:

- `issue-669-migrate-from-ortho-config-v0-3-0-to-v0-10-0.md` — Migration
  evidence and validation plan.
- `wireframe-v0-3-0-migration.md`
- `1-2-4-model-handshake-readiness.md`
- `1-3-4-kani-harnesses-for-transaction-framing-invariants.md`
- `1-4-2-route-transactions-through-wireframe.md`
- `1-4-3-introduce-a-shared-session-context.md`
- `1-4-4-outbound-transport-and-messaging-traits.md`
- `1-4-5-reply-builder.md`
- `1-4-6-model-routed-transactions-and-session-gating.md`
- `1-5-1-detect-clients-that-xor-encode-text-fields.md`
- `1-5-2-gate-protocol-quirks-on-the-handshake-sub-version.md`
- `1-5-3-internal-compatibility-matrix.md`
- `1-5-4-verify-xor-and-sub-version-compatibility.md`
- `1-5-6-split-login-authentication-strategies-from-reply-augmentation.md`
- `1-6-1-port-unit-and-integration-tests.md`
- `3-1-1-file-node-schema-and-permission-model.md`
- `afl-circular-dependency-issue.md`
- `adopt-pg-embed-setup-v0-5-0.md`
- `adopt-rstest-bdd-v0-4-0.md`
- `adopt-rstest-bdd-v0-5-0.md`

## Tests (`tests/`)

```text
tests/
├── features/              # BDD feature files (including canary and migration)
├── bdd_binding_coverage.rs  # Guard for intentionally manual scenario bindings
├── create_user_bdd.rs     # SQLite-gated scenarios! suite
├── rstest_bdd_migration.rs # Migration regression contracts and fallible fixture
├── tokio_harness_canary.rs # Suspending TokioHarness differential canary
├── transaction_streaming.rs
├── wireframe_handshake_metadata.rs
├── wireframe_transaction_encoding.rs
├── wireframe_transaction.rs
└── wireframe_xor_compat.rs
```

## Crates (`crates/`)

Additional workspace crates:

```text
crates/
├── mxd-concurrency/       # Shared-state kernels, model-checked with Loom
└── mxd-verification/      # Formal verification and model checking
```

## Database migrations (`migrations/`)

Diesel database schema migrations for SQLite and PostgreSQL.

## Supporting directories

- `cli-defs/` — Shared CLI definition utilities.
- `fuzz/` — AFL++ fuzzing harness.
- `test-util/` — Shared test utilities and fixtures.
- `validator/` — Protocol validation using `hx` client and `expectrl`.
- `.cargo/` — Cargo configuration.
- `.config/` — Tool configurations (nextest, etc.).
- `.github/` — GitHub Actions workflows.
- `scripts/` — Development and utility scripts.
