# rstest-bdd v0.6.0/v0.6.1 migration evidence

Status: v0.6.1 migration implementation complete. The complete sequential gate
suite passed on the pre-rebase head `9919254` and on `16450f3`, the rebased
head on merged `main`. The documentation-only heads that followed, through
`114ccfd`, passed `make check-fmt` and `make markdownlint` (both exit 0 on
`114ccfd`) and hosted CI. PR #908 review and merge are pending. Local notes are
separate from the immutable upstream copies. This document records the current
v0.6.1 import and adoption evidence, and preserves the historical v0.6.0
migration record below.

## Authoritative imports

The upstream repository is [leynos/rstest-bdd][upstream-v061]. The annotated
`v0.6.1` tag object `6a5077b30b3b27edf45621d4afd404752a84de9c` was fetched from
an otherwise clean environment and peeled to commit
`8af5c213384660dba3ce095386d735974b899d62` ("Prepare nested Cargo fixtures
before timed tests (#1011) (#1109)"), exactly the commit recorded by the tag.
Imports were extracted with `git show COMMIT:PATH` and verified with SHA-256.

| Original path                    | Destination                                 | SHA-256 of v0.6.1 import                                           |
| -------------------------------- | ------------------------------------------- | ------------------------------------------------------------------ |
| `docs/users-guide.md`            | `docs/rstest-bdd-users-guide.md`            | `456c9c981efd81428d722ec3d5a2a73224bd6930cd7ba07ff64b55c5f9872bd6` |
| `docs/v0-6-0-migration-guide.md` | `docs/rstest-bdd-v0-6-0-migration-guide.md` | `7791cce3628036ffc59f187fbf5407e413328133e50b3ce59bb49793ec9e22a1` |

*Table 1: Byte-for-byte imports from the verified v0.6.1 commit.*

The previous v0.6.0 import came from tag object
`0880b4fa1c2797d7d34f537420d9fe75e28a25c4` at commit
`72fb22635670e456545ca368805ba4c1c9d7bd69`; its hashes were
`1e9f4d1b6607fdf83df979676f1a682218cd6751381d374cb98b701778b798b2` for the
users' guide and
`6e76c10028f9962134f6158732cf1645ae1b0beba3018bccd3bc3e88b2c38985` for the
migration guide. Those hashes are historical and are superseded by Table 1.

The adjacent [machine-readable link map](rstest-bdd-v0-6-0-link-map.json)
records all 13 relative targets in the imported v0.6.1 guides. Markdown
renderers do not apply JSON mappings, so the following links make each
preserved relative target navigable without changing the upstream text. Every
link points to the same verified v0.6.1 commit.

From `rstest-bdd-users-guide.md`:

- `v0-6-0-migration-guide.md#migrate-a-stateful-gpui-test` points to the
  [upstream migration guide][upstream-v061-gpui-migration].

From `rstest-bdd-v0-6-0-migration-guide.md`:

- `adr-006-fallible-scenario-functions.md` points to
  [ADR 006][upstream-v061-adr-006].
- `adr-007-harness-context-injection.md` points to
  [ADR 007][upstream-v061-adr-007].
- `adr-009-consistent-implicit-fixture-name-normalization.md` points to
  [ADR 009][upstream-v061-adr-009].
- `adr-012-guard-based-stepcontext-borrowing.md` points to
  [ADR 012][upstream-v061-adr-012].
- `developers-guide.md` points to the
  [upstream developers' guide][upstream-v061-developers].
- `rstest-bdd-design.md` and its `#2761`, `#2762`, `#2763`, and `#2765`
  anchors point to the [upstream design][upstream-v061-design],
  [borrow-constraint section][upstream-v061-design-2761],
  [interim GPUI section][upstream-v061-design-2762],
  [v0.6.0 beta section][upstream-v061-design-2763], and
  [v0.7.0 redesign section][upstream-v061-design-2765], respectively.
- `users-guide.md#published-gpui-022-stateful-step-variants` and
  `users-guide.md#stateful-gpui-scenarios-with-durable-handles` point to the
  [published GPUI variants][upstream-v061-users-variants] and
  [durable-handle guidance][upstream-v061-users-handles], respectively.

Links to upstream `main` and `latest` remain part of the untouched text; they
are not migration authority. For rstest-bdd package API references, select
version `0.6.1` on docs.rs.

## v0.6.1 baseline and repository inventory

Baseline: `5b86c0c9f1dddd7ae4d3c642955ea3084bce9800`, equal to `origin/main`
when the branch started. The starting branch was `session/cc83e952`, renamed
locally to
`issue-904-adopt-rstest-bdd-v0-6-1-and-retire-the-tokio-harness-workaround` for
tracking
`origin/issue-904-adopt-rstest-bdd-v0-6-1-and-retire-the-tokio-harness-workaround`.
The working tree was clean. No nested `AGENTS.md`, submodule manifest, or
independent maintained lockfile was found. There is one workspace with eight
members: root, `cli-defs`, `crates/mxd-concurrency`, `crates/mxd-verification`,
`fuzz`, `test-util`, `validator`, and `tests/rstest-bdd-ui`. All share the root
`Cargo.lock`. The root, verification crate, and UI package consume the
inherited BDD dependencies.

The baseline requirements and resolved packages start at `0.6.0`: `rstest-bdd`,
`rstest-bdd-macros`, `rstest-bdd-harness`, `rstest-bdd-harness-tokio`,
`rstest-bdd-patterns`, and `rstest-bdd-policy`. The macro dependency enables
`compile-time-validation`; its default features remain enabled. There are no
BDD aliases, Git/path replacements, patches, or strict-validation overrides.
`rstest` remains the direct workspace requirement at `0.27.0`.

The baseline contains 18 root feature files with 83 `Scenario:` declarations,
plus the two `tests/rstest-bdd-ui/tests/ui` feature files. There are no
Scenario Outlines, `Examples:` tables, DocStrings, angle-bracket tokens, or
`tags =` filters; only `@create-user` tags one feature. Runtime selection
chooses one of two declarations through `legacy-networking`, and
`tests/create_user_bdd.rs` is gated on the `sqlite` feature. The only ignored
Rust test is `crates/mxd-verification/tests/tlc_handshake.rs`, which requires
Docker. The workaround suites at baseline are `tests/create_user_bdd.rs` (2
named bindings), `tests/wireframe_handshake_metadata.rs` (3 named bindings) and
`tests/wireframe_transaction_encoding.rs` plus its `scenarios.rs` child (10
named bindings), guarded by `tests/bdd_binding_coverage.rs`.

Overlapping GitHub state on 2026-12-28: [PR #401][pr-401] (Wireframe server
harness design) and [issue #769][issue-769] (custom-harness contract) are open
and remain separate work; [issue #834][issue-834] (AFL image missing the
`tests/rstest-bdd-ui` workspace member) is open and separate. No open
rstest-bdd migration PR was present.

### v0.6.1 compiler policy

The repository pins `nightly-2026-12-01` in `rust-toolchain.toml`, with
rustfmt, Clippy, llvm-tools-preview, rust-analyzer and the Cranelift component.
Baseline identities are `rustc 1.102.0-nightly (75a3786af 2026-11-30)`, host
`x86_64-unknown-linux-gnu`, LLVM 23.1.6; Cargo
`1.102.0-nightly (39eba940b 2026-11-27)`, rustfmt
`1.12.0-nightly (75a3786afb 2026-11-30)`, Clippy `0.1.102`, and Whitaker
`0.4.0`. There is no root `rust-version` or separate stable MSRV policy. All
six rstest-bdd 0.6.1 packages declare Rust 1.88, equal to the upstream floor;
the highest declared `rust_version` in the baseline locked graph is 1.91. No
edition or Polonius policy changes.

### v0.6.1 patch applicability

| Change                           | Evidence and disposition                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| -------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Underscore fixture normalization | Existing `tests/rstest_bdd_migration.rs` fixture-key cases retain implicit normalization, one-underscore removal, and explicit preservation.                                                                                                                                                                                                                                                                                                                                                                                |
| Aliased step errors and payloads | `tests/rstest_bdd_migration.rs` pins `ConsumerResult<T>` `Err` propagation and successful typed overrides.                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Fallible fixtures/results        | The suspension canary proves a fallible async step returns a value that overrides the matching `actual` fixture and that a failing async step stops later steps. `tests/rstest_bdd_migration.rs` retains aliased `Result` success and error propagation and now pins a `Result<FallibleWorld, String>` fixture: its inner world is inserted with `?`, mutated across steps, and a failing fixture returns `fixture initialization failed` to the caller of an ignored generated probe. No private lint macro is used.       |
| Tokio async step suspension      | `TokioHarness` now awaits async steps to completion; a focused canary proves a controlled-channel suspension mutates borrowed world state, with mixed sync/async, fallible return, error propagation, teardown and runtime-availability checks. The three named-binding workaround suites (`create_user_bdd`, `wireframe_handshake_metadata`, `wireframe_transaction_encoding`) return to file-scoped `scenarios!` with explicit `TokioHarness`; their socket, timer, channel and SQLite I/O is now awaited by the harness. |
| Outline placeholders             | Negative search: no `Scenario Outline`, `Examples:`, or angle-bracket tokens exist in tracked feature files. The literal-token and single-substitution semantics have no current local consumer. A typo in a local feature cannot be a misspelt outline placeholder because no outline exists.                                                                                                                                                                                                                              |
| DocString media types            | Negative search: no `"""` or backtick DocString fences are present in tracked feature files, and no step consumes DocStrings; there is no consumer-side stripping to remove. Significant-whitespace behaviour has no local consumer.                                                                                                                                                                                                                                                                                        |
| Outline data tables/empty rows   | Negative search: no Outlines, `Examples:`, data tables, or Background-bearing Outlines exist in tracked feature files. Rows are therefore not skipped or renumbered locally.                                                                                                                                                                                                                                                                                                                                                |
| Punctuated tag filters           | Negative search: no `tags =` filter or colon/full-stop tag exists in tracked `.rs` or `.feature` files; only `@create-user` labels a feature. Exact matching is unaffected locally.                                                                                                                                                                                                                                                                                                                                         |
| Private upstream lint macro      | Negative search: no `rstest_bdd_test_macros` or `allow_fixture_expansion_lints` exists in repository code or manifests; the v0.6.1 guides mention the old attribute only in migration advice.                                                                                                                                                                                                                                                                                                                               |
| Synchronous custom adapters      | No custom `HarnessAdapter` is implemented in mxd. The v0.6.1 harness addition is additive: a synchronous adapter keeps calling `run` and is not automatically async. An adapter that drives its own executor can opt in through `request.run_async(context)`. #769 (prove the custom contract) and PR #401 (design still records the v0.6.0 one-poll text) remain separate; local `docs/developers-guide.md` records the v0.6.1 contract without implementing the lifecycle.                                                |
| Dependency lockstep              | The six published family packages must update together because 0.6.1 macros call the 0.6.1 async runner.                                                                                                                                                                                                                                                                                                                                                                                                                    |

*Table 2: v0.6.1 changes and repository evidence.*

### v0.6.1 dependency alignment

The root `Cargo.toml` requirements for `rstest-bdd`, `rstest-bdd-macros` and
`rstest-bdd-harness-tokio` moved from `0.6.0` to `0.6.1`; the macro entry
retains `compile-time-validation`. One targeted `cargo update` for the six
published family packages resolved them together:

```text
Updating rstest-bdd v0.6.0 -> v0.6.1
Updating rstest-bdd-harness v0.6.0 -> v0.6.1
Updating rstest-bdd-harness-tokio v0.6.0 -> v0.6.1
Updating rstest-bdd-macros v0.6.0 -> v0.6.1
Updating rstest-bdd-patterns v0.6.0 -> v0.6.1
Updating rstest-bdd-policy v0.6.0 -> v0.6.1
```

`git diff -- Cargo.lock` contains only those six version and checksum entries;
no other locked package changed. `cargo metadata --locked` reports `^0.6.1` for
every root, `mxd-verification` and `rstest-bdd-ui-tests` requirement, with
`compile-time-validation` present on each macro dependency. Locked `cargo tree`
queries confirm `rstest-bdd v0.6.1` for the default, SQLite
(`sqlite test-support`), PostgreSQL
(`--no-default-features --features "postgres test-support legacy-networking"`),
wireframe-only/TOML
(`--no-default-features --features "sqlite toml test-support"`) and
`mxd-verification` feature sets. The resolved metadata lists the macro's
`compile-time-validation` feature alongside its default features.

The imported immutable `docs/pgtestkit-users-guide.md` (upstream `v0.9.0`,
checksum recorded in `docs/pgtestkit-v0-9-0-provenance.md`) still contains its
upstream example dependency pins `rstest-bdd = "0.6.0"` and
`rstest-bdd-macros = "0.6.0"` in `guide-bdd-dependencies`. That file is a
verbatim upstream import whose header forbids hand editing; it is not
repository-authored guidance and no local loader or gate consumes that example.
The repository-authored `docs/developers-guide.md`, manifests and lockfile use
v0.6.1. Leave the imported pgtestkit copy unchanged and refresh it only by
re-importing a later upstream tag.

### v0.6.1 validation and progress

The new `tests/tokio_harness_canary.rs` scenarios use the canonical
`harness = rstest_bdd_harness_tokio::TokioHarness` with a borrowed world. On
the locked 0.6.0 graph, the three scenario tests and both ignored-binding
probes failed at the actual one-poll boundary with the 0.6.0 diagnostic:

```text
async step yielded Pending inside a harness-provided runtime; multi-poll async
steps are not supported under a harness — use
`runtime = "tokio-current-thread"` or an `async fn` scenario signature instead
```

On the locked 0.6.1 graph the same focused suite passed (4 passed, 0 failed, 2
intentionally ignored probes). The probes separately confirm world teardown and
that a failed scenario is never recorded as passed. Both runs used the working
tree later committed as `9ec5ca4` (rebased as `cf4938a`); the red run is
`/tmp/canary-red4-issue904-...out` and the green run is
`/tmp/canary-green-issue904-...out`.

After retiring the workaround bindings, three focused feature lanes ran the
same eight selected test targets with `CARGO_NET_OFFLINE=true` set. Gate logs
below abbreviate the
`issue904-issue-904-adopt-rstest-bdd-v0-6-1-and-retire-the-tokio-harness-workaround.out`
suffix as `issue904-...`. Each lane ran before the rebase onto `main`; the
table names the pre-rebase commit or tree it exercised and the rebased commit
carrying the same patch:

| Lane             | Commit exercised                    | Evidence                                         |
| ---------------- | ----------------------------------- | ------------------------------------------------ |
| SQLite           | working tree of `c2ff959`/`14885b1` | `/tmp/migration-tests-issue904-...-2.out`        |
| PostgreSQL       | head `c2ff959`/`14885b1`            | `/tmp/migration-tests-postgres-issue904-...out`  |
| SQLite-plus-TOML | head `368e603`/`78dc438`            | `/tmp/migration-tests-wireframe-issue904-...out` |

```sh
cargo test --offline --locked --features "sqlite test-support" \
  --test create_user_bdd --test wireframe_handshake_metadata \
  --test wireframe_transaction_encoding --test bdd_binding_coverage \
  --test tokio_harness_canary --test rstest_bdd_migration \
  --test transaction_streaming --test outbound_messaging_bdd

cargo test --offline --locked --no-default-features \
  --features "postgres test-support legacy-networking" \
  --test create_user_bdd --test wireframe_handshake_metadata \
  --test wireframe_transaction_encoding --test bdd_binding_coverage \
  --test tokio_harness_canary --test rstest_bdd_migration \
  --test transaction_streaming --test outbound_messaging_bdd

cargo test --offline --locked --no-default-features \
  --features "sqlite toml test-support" \
  --test create_user_bdd --test wireframe_handshake_metadata \
  --test wireframe_transaction_encoding --test bdd_binding_coverage \
  --test tokio_harness_canary --test rstest_bdd_migration \
  --test transaction_streaming --test outbound_messaging_bdd
```

The first command (SQLite lane) passed the following per-target results:
`bdd_binding_coverage` 5 passed; the three migrated suites 2 passed
(`create_user_bdd`), 3 passed (`wireframe_handshake_metadata`) and 11 passed
(`wireframe_transaction_encoding`, including the newly discovered empty
`Transaction` `TryFrom` scenario); `tokio_harness_canary` 4 passed and 2
ignored probes; `rstest_bdd_migration` 8 passed and 1 ignored probe (aliased
`Result`, fixture keys, fallible fixture success, and failing fixture error
propagation); `transaction_streaming` 3 passed and `outbound_messaging_bdd` 2
passed. The new `wireframe_transaction_encoding` test
`wireframe_transaction_encoding_encodes_a_valid_empty_transaction_via_tryfrom_and_matches_legacy_encoding`
appeared and passed with no Rust binding, proving automatic discovery. The
first run exposed two compile errors in the new code (an `include_str!` path
that needed `runtime_selection_bdd.rs` relative to `tests/`, and a missing
`given` macro import in `tests/rstest_bdd_migration.rs`); both were fixed and
the rerun is the evidence above. Evidence:
`/tmp/migration-tests-issue904-...-2.out`.

The second command (PostgreSQL lane) passed: `bdd_binding_coverage` 5 passed;
`create_user_bdd` 0 tests (its crate is `#![cfg(feature = "sqlite")]`, so it is
intentionally empty in the PostgreSQL lane); `outbound_messaging_bdd` 2,
`rstest_bdd_migration` 8 passed and 1 ignored probe, `tokio_harness_canary` 4
passed and 2 ignored probes, `transaction_streaming` 3,
`wireframe_handshake_metadata` 3 and `wireframe_transaction_encoding` 11
passed. Evidence: `/tmp/migration-tests-postgres-issue904-...out`.

The third command (SQLite-plus-TOML lane) passed: `bdd_binding_coverage` 5
passed; `create_user_bdd` 2 passed; `outbound_messaging_bdd` 2 passed;
`rstest_bdd_migration` 8 passed and 1 ignored probe; `tokio_harness_canary` 4
passed and 2 ignored probes; `transaction_streaming` 3 passed;
`wireframe_handshake_metadata` 3 passed; and `wireframe_transaction_encoding`
11 passed. Evidence: `/tmp/migration-tests-wireframe-issue904-...out`.

`make test-rstest-bdd-ui` passed on head `c051c17` (rebased as `4c55b3e`),
recorded in `a213cf9` (rebased as `6e1a8db`), with 16 tests (0 skipped) through
a warmed nested trybuild build under locked offline Cargo. The compile-pass
fixture `tests/rstest-bdd-ui/tests/ui/pass_named_harness.rs` compiled with its
suspending `TokioHarness` step over a borrowed mutable world, the
missing-scenario compile-fail control still failed as expected, and the
test-mode `fixture_scenarios` wrappers executed `named_scenario`,
`async_mutable_world` and `tokio_harness_suspends_mutable_world`; the latter
yields with `tokio::task::yield_now().await`, mutates the borrowed world and is
checked by a synchronous `Then`. Evidence: `/tmp/ui3-issue904-...out`.

### Final sequential gate record

The implementation was linted and tested before the review repairs. The
migration code and the canary teardown fix first met each gate across three
heads, because a failing lint or test was repaired before the next gate ran.
The table names the pre-rebase head each gate ran on and the rebased commit
that carries the same patch:

| Gate                       | Head run on         | Result | Evidence                                                                  |
| -------------------------- | ------------------- | ------ | ------------------------------------------------------------------------- |
| `make check-fmt`           | `c051c17`/`4c55b3e` | exit 0 | `checkfmt3-issue904-...out` (3 s)                                         |
| `make markdownlint`        | `c051c17`/`4c55b3e` | exit 0 | `mdlint3-issue904-...out` (12 s; spelling gate included)                  |
| `make nixie`               | `a213cf9`/`6e1a8db` | exit 0 | `nixie-issue904-...out` (2 s)                                             |
| `make check-locked`        | `a213cf9`/`6e1a8db` | exit 0 | `locked-issue904-...out` (1 s)                                            |
| `make typecheck`           | `a213cf9`/`6e1a8db` | exit 0 | `typecheck2-issue904-...out` (1481 s)                                     |
| `make lint-postgres`       | `a213cf9`/`6e1a8db` | exit 2 | `lint-pg2-issue904-...out` (3412 s; Whitaker finding, see below)          |
| `make interrogate`         | `a213cf9`/`6e1a8db` | exit 0 | `lint-pg2-issue904-...out` (prerequisite of the failed lint-postgres run) |
| `make lint-postgres`       | `896fa12`/`ec2985e` | exit 0 | `lint-pg3-issue904-...out` (593 s)                                        |
| `make lint-sqlite`         | `896fa12`/`ec2985e` | exit 0 | `lint-sqlite-issue904-...out` (6570 s)                                    |
| `make lint-wireframe-only` | `896fa12`/`ec2985e` | exit 0 | `lint-wf-issue904-...out` (1510 s)                                        |
| `make test`                | `896fa12`/`ec2985e` | exit 2 | `test-issue904-...out` (2095 s; `test-sqlite` canary teardown, see below) |
| `make test`                | `95879a2`/`4ed8ef0` | exit 0 | `test2-issue904-...out` (4706 s; lane counts in the text below)           |
| `make test-rstest-bdd-ui`  | `95879a2`/`4ed8ef0` | exit 0 | `ui3-issue904-...out` (2573 s; 16 tests, 0 skipped)                       |
| `make check-fmt`           | `95879a2`/`4ed8ef0` | exit 0 | `checkfmt4-issue904-...out` (2 s)                                         |
| `make markdownlint`        | `95879a2`/`4ed8ef0` | exit 0 | `mdlint4-issue904-...out` (10 s; spelling gate included)                  |
| `make interrogate`         | `95879a2`/`4ed8ef0` | exit 0 | `interrogate-issue904-...out` (1 s)                                       |

The `make lint-postgres` attempt on `a213cf9` failed in Whitaker with
`no_unwrap_or_else_panic` on the canary's `failure.unwrap_or_else(|| panic!)`.
Commit `896fa12` (rebased as `ec2985e`) replaced it with a `let ... else` that
keeps the same panic diagnostic, and the `lint-pg3` run on `896fa12` passed.

The `make test` first attempt on `896fa12` failed in `test-sqlite`: under
`RSTEST_TIMEOUT=20` rstest wraps the generated `#[ignore]` probe in
`execute_with_timeout_sync`, which runs it on a worker thread, so the canary's
thread-local drop counter observed zero drops. The fix in commit `95879a2`
(rebased as `4ed8ef0`) replaces the thread-local counter with an
`Arc<AtomicU32>` captured from the `world` fixture, observing teardown on
whichever thread drops the world. The full `make test` rerun on `95879a2`
passed. The three skipped tests per root lane are the three ignored probes
added by the migration (two canary probes and the failing-fixture probe in
`rstest_bdd_migration`), each driven by an ordinary passing test; the one
skipped verification test is the existing Docker/TLC model check. `make test`
includes `test-rstest-bdd-ui`, which was also run separately.

### Post-review repair gate record

CodeRabbit agent review on commit `95879a2` raised five minor findings: the
issue URL in the ExecPlan prose, forbidden paired `allow`/`expect` fixture
suppressions in three test files, and the canary reporting assertion that would
pass on an empty iterator. The repairs, recorded in `0d072ad` (rebased as
`c61278f`), removed the suppressions by giving each fixture a
comment-and-expression body (avoiding both `unused_braces` and Clippy's
`let_and_return`), converted the issue URL to a footnote, and documented that
the 0.6.1 scenario guard records only a completed pass, so a failed scenario
emits no record.

The `let_and_return` repair was applied after the lint suites on `95879a2` had
passed: `final-lint-pg-issue904-...out` failed Clippy on `0d072ad` (the `world`
fixture body and the `actual` fixture's `let value = 0; value`), and commit
`5ed843b` (rebased as `05c403f`) moved the fixture values into expression
bodies. A second review raised one comment-wording finding on the reporting
assertion, fixed in commit `9919254` (rebased as `a20a8a5`), and the canary's
module header and probe name were aligned in `b460477` and `1276c5f` (rebased as
`d86fba0` and `095d554`).

The complete sequential gate suite was rerun on `9919254` after those commits,
with every code file at its final content (the rebased equivalents are
`c61278f`, `05c403f`, `d86fba0`, `095d554` and `a20a8a5`), each with its exit
status captured under `/tmp`:

| Gate                           | Commit    | Result | Evidence                                                      |
| ------------------------------ | --------- | ------ | ------------------------------------------------------------- |
| `make check-fmt`               | `9919254` | exit 0 | `final6-fmt-issue904-...out` (2 s)                            |
| `make lint-postgres`           | `9919254` | exit 0 | `final6-lint-pg-issue904-...out` (45 s)                       |
| `make lint-sqlite`             | `9919254` | exit 0 | `final6-lint-sqlite-issue904-...out` (22 s)                   |
| `make lint-wireframe-only`     | `9919254` | exit 0 | `final6-lint-wf-issue904-...out` (20 s)                       |
| `make typecheck`               | `9919254` | exit 0 | `final6-typecheck-issue904-...out` (4 s)                      |
| `make check-locked`            | `9919254` | exit 0 | `final6-locked-issue904-...out` (0 s)                         |
| `make test`                    | `9919254` | exit 0 | `final6-test-issue904-...out` (199 s; lanes as listed above)  |
| `make test-rstest-bdd-ui`      | `9919254` | exit 0 | `final6-ui-issue904-...out` (46 s; 16 tests, 0 skipped)       |
| `make markdownlint`            | `9919254` | exit 0 | `final6-mdlint-issue904-...out` (8 s; spelling gate included) |
| `make nixie`                   | `9919254` | exit 0 | `final6-nixie-issue904-...out` (3 s)                          |
| `make interrogate`             | `9919254` | exit 0 | `final6-interrogate-issue904-...out` (1 s)                    |
| `make test-workflow-contracts` | `9919254` | exit 0 | `final6-workflow-issue904-...out` (8 s)                       |

The third CodeRabbit agent review on `9919254` reported zero findings. Commit
`917d786` (rebased as `16450f3`) then recorded this gate evidence in the
ExecPlan and this document; it touches only those two Markdown files.

### Post-rebase gate record

PR #909 (the prerequisite that updated `tiny_http` to 0.12.2 for `make audit`
and added `cache-provider: external` to the coverage workflows) was merged into
`main` as `4f6be426a86288cd10797c550ff95d5edf258ea6`. The migration branch was
rebased onto that commit, replaying 16 commits to head
`16450f3faf61970f288127024df9e0e449a63c52`. The rebased commits carry the same
code as the pre-rebase commits named above: `8188aa5` (guides), `cf4938a`
(v0.6.1 adoption and canary), `14885b1` (suite migration), `78dc438` and
`961a9ce` (lane evidence), `4c55b3e` (UI lint fix), `6e1a8db` (UI evidence),
`ec2985e` (`let ... else`), `4ed8ef0` (canary teardown), `cd05bc3` (gate
evidence), `c61278f` (review repairs), `05c403f` (`let_and_return`), `d86fba0`
and `095d554` (canary wording), `a20a8a5` (assertion comment) and `16450f3`
(post-review record).

The complete sequential gate suite was rerun on `16450f3`, each with its exit
status captured under `/tmp`:

| Gate                           | Commit    | Result | Evidence                                                        |
| ------------------------------ | --------- | ------ | --------------------------------------------------------------- |
| `make check-fmt`               | `16450f3` | exit 0 | `main1-fmt-issue904-...out` (2 s)                               |
| `make markdownlint`            | `16450f3` | exit 0 | `main1-mdlint-issue904-...out` (10 s; spelling gate included)   |
| `make nixie`                   | `16450f3` | exit 0 | `main1-nixie-issue904-...out` (1 s)                             |
| `make check-locked`            | `16450f3` | exit 0 | `main1-locked-issue904-...out` (2 s)                            |
| `make interrogate`             | `16450f3` | exit 0 | `main1-interrogate-issue904-...out` (1 s)                       |
| `make test-workflow-contracts` | `16450f3` | exit 0 | `main1-workflow-issue904-...out` (9 s; 436 passed)              |
| `make audit`                   | `16450f3` | exit 0 | `main1-audit-issue904-...out` (3 s)                             |
| `make lint-postgres`           | `16450f3` | exit 0 | `main1-lint-pg-issue904-...out` (232 s)                         |
| `make lint-sqlite`             | `16450f3` | exit 0 | `main1-lint-sqlite-issue904-...out` (253 s)                     |
| `make lint-wireframe-only`     | `16450f3` | exit 0 | `main1-lint-wf-issue904-...out` (94 s)                          |
| `make typecheck`               | `16450f3` | exit 0 | `main1-typecheck-issue904-...out` (38 s)                        |
| `make test`                    | `16450f3` | exit 0 | `main1-test-issue904-...out` (980 s; same lane counts as above) |
| `make test-rstest-bdd-ui`      | `16450f3` | exit 0 | `main1-ui-issue904-...out` (32 s; 16 tests, 0 skipped)          |

### Post-rebase documentation and review-repair record

The heads after `16450f3` changed Markdown files only. Each documentation head
ran `make check-fmt` and `make markdownlint` after its last edit and had no
Rust or workflow change since the `16450f3` suite above:

| Head      | Change                                                         | `make check-fmt`                          | `make markdownlint`                     |
| --------- | -------------------------------------------------------------- | ----------------------------------------- | --------------------------------------- |
| `9adc3ae` | Record the post-rebase gate evidence (pushed with `[skip ci]`) | exit 0, `main1-docfmt-issue904-...-2.out` | exit 0, `main1-docmd-issue904-...out`   |
| `3332e9b` | Empty commit to run hosted CI on the true tip                  | exit 0, `main2-fmt-issue904-...out`       | exit 0, `main2-mdlint-issue904-...out`  |
| `114ccfd` | Wrap the provenance validation lanes within 80 columns         | exit 0, `doc114-fmt-issue904-...out`      | exit 0, `doc114-mdlint-issue904-...out` |

The first `main1-docfmt` attempt on the `9adc3ae` working tree exited 2 because
`mdtablefix` would reformat the new table; the table was formatted and the
rerun above passed. The provenance table for the focused lanes was reflowed the
same way before `114ccfd`. Reflog entries (`git reflog --date=iso`) record the
commit time of each head above, which establishes the head each gate ran on.

Hosted pull-request CI passed every check, including the required `coverage`,
`validator-sqlite` and `build-test-result` checks, on `16450f3` (run
`52776199029`), on `3332e9b` (run `52782069973`) and on `114ccfd` (run
`52785244496`). An earlier hosted run on the pre-rebase head `917d786` failed in
`build-test (postgres)` and `coverage`; both failures were fixed by the
prerequisite #909 merge into `main`.

CodeRabbit reviewed `114ccfd` on 30 December 2026 and left one inline finding
on this validation section ("The validation record does not name the reviewed
head") and one failed Developer Documentation pre-merge check (roadmap item
6.2.4 and the canary paragraph in the developers' guide). The repair commit
after `114ccfd` corrects the gate attribution above, checks off roadmap item
6.2.4 with its completion note citing PR #908, and adds the canary paragraph to
the developers' guide. Its `make check-fmt` and `make markdownlint` results on
the repair head are recorded in the pull request thread for that commit.

### Scenario inventory comparison and ignored controls

Before the migration the root feature inventory was 18 files and 83 scenarios
(baseline recorded above), plus the two UI feature files with one scenario
each. The committed canary added two feature files and three scenarios (86
scenarios total at commit `9ec5ca4`). The migration adds the empty `Transaction`
`TryFrom` discovery scenario (87 root scenarios in 20 feature files), two
fallible-fixture migration scenarios (89 root scenarios), and one UI
`mutable_world.feature` scenario (three UI scenarios across two files). All
three migrated suites preserved their original scenario counts (2, 3 and 10
before discovery adds the 11th encoding scenario); the replaced manual bindings
were 2 named `create_user_bdd` bindings, 3 named `wireframe_handshake_metadata`
bindings and 10 named `wireframe_transaction_encoding` bindings, and the guard
now checks 4 indexed suites and the named migration bindings (5 test cases in
`bdd_binding_coverage`). Ignored probes increased from the single existing
Docker-requiring TLC test to add the two canary probes and one failing-fixture
probe; both canary probes and the failing-fixture probe are driven by ordinary
tests in the focused run, and no previously running scenario became ignored or
skipped. Evidence: source inventory at `HEAD` and current feature files, plus
the focused SQLite output above.

## Historical v0.6.0 migration evidence

The material below records the original adoption of v0.6.0 on 2026-10-02
through 2026-10-12. It remains historical evidence and is not retrospectively
rewritten.

### Historical authoritative imports

The upstream repository is [leynos/rstest-bdd][upstream]. A clean-environment
Git fetch of `refs/tags/v0.6.0` resolved to
`72fb22635670e456545ca368805ba4c1c9d7bd69`, exactly the surveyed commit.
Imports were extracted with `git show COMMIT:PATH` before dependency or test
edits. Both guides were read before implementation.

| Original path                    | Destination                                 | SHA-256                                                            |
| -------------------------------- | ------------------------------------------- | ------------------------------------------------------------------ |
| `docs/users-guide.md`            | `docs/rstest-bdd-users-guide.md`            | `1e9f4d1b6607fdf83df979676f1a682218cd6751381d374cb98b701778b798b2` |
| `docs/v0-6-0-migration-guide.md` | `docs/rstest-bdd-v0-6-0-migration-guide.md` | `6e76c10028f9962134f6158732cf1645ae1b0beba3018bccd3bc3e88b2c38985` |

*Table 3: Historical byte-for-byte imports from the verified v0.6.0 commit.*

### Historical baseline and repository inventory

Baseline: `b52f971833d666a5a5769386e47ae03e6c680a42`. The starting branch was
`session/dca659dd`; the working tree was clean. No nested `AGENTS.md`,
submodule manifest, or independent maintained lockfile was found. There is one
workspace with seven manifests: root, `cli-defs`, `crates/mxd-concurrency`,
`crates/mxd-verification`, `fuzz`, `test-util`, and `validator`. All share the
root `Cargo.lock`. The root and verification crate consume the inherited BDD
dependencies; the other five packages do not directly consume BDD. Existing
historical v0.4/v0.5 plans and guides remain historical records.

Both inherited requirements and resolved packages start at `0.5.0`:
`rstest-bdd`, `rstest-bdd-macros`, `rstest-bdd-patterns`, and
`rstest-bdd-policy`. The macro dependency enables `compile-time-validation`;
its default features remain enabled. There are no BDD aliases, Git/path
replacements, patches, or strict-validation overrides. The workspace's
unrelated Diesel and configuration Git dependencies remain unchanged.

The baseline contains 145 step definitions in the root integration tests,
verification tests, and the inline `src/wireframe` and `src/server/wireframe`
test modules. It contains 82 Gherkin scenario declarations across the root and
verification suites. Runtime selection chooses one of two declarations through
`legacy-networking`. Baseline nextest inventories contain 65 executable feature
scenarios for PostgreSQL and 67 each for SQLite and wireframe-only. No scenario
outlines are present. The differences follow existing backend and networking
gates.

An existing open draft migration, [PR #615][existing-pr], was discovered before
creating a duplicate. Its implementation already handles the Tokio polling
boundary. GitHub renamed its head branch to `adopt-rstest-bdd-v0-6-0` through
the branch-rename API, which closed the original PR. Its migration commit
`69e313d6a8fdbe0db361c721f5a7a244da245991` is retained for a replacement draft
PR, with no duplicate open migration PR. The local branch tracks
`origin/adopt-rstest-bdd-v0-6-0`.

### Historical compiler policy

At the migration baseline commit, the repository pinned `nightly-2025-11-08`,
with rustfmt, Clippy, llvm-tools-preview, and rust-analyzer components. The
baseline and original migration candidate used
`rustc 1.93.0-nightly (843f8ce2e 2025-11-07)`, host `x86_64-unknown-linux-gnu`,
LLVM 21.1.3. There was no advertised `rust-version` or separate stable MSRV
policy. Cargo reported `1.93.0-nightly (636800288 2025-10-31)`; rustfmt
reported 1.8.0-nightly and Clippy 0.1.93 at the rustc commit.

The rebased PR base includes main commit
[`f19f250`](https://github.com/leynos/mxd/commit/f19f250edf9f8375db406efa60edf305680fbcef),
which moved the shared pin to `nightly-2026-03-26`. That base change followed
the PostgreSQL test-stack update to `postgresql_embedded`,
`postgresql_commands`, and `postgresql_archive` 0.20.4, whose declared floor is
Rust 1.94. Locked metadata for the rebased graph contains 588 packages; its
highest declared `rust_version` is 1.94.0 (`postgresql_archive` 0.20.4). All
six rstest-bdd 0.6.0 packages declare Rust 1.88. The repository still has no
root `rust-version` or separate stable MSRV policy.

The current pinned identity is `rustc 1.96.0-nightly (80d0e4be6 2026-03-25)`,
host `x86_64-unknown-linux-gnu`, LLVM 22.1.2; Cargo is
`1.96.0-nightly (e84cb639e 2026-03-21)`, rustfmt is 1.9.0-nightly, and Clippy
is 0.1.96 at the rustc commit. The required components are installed. This
nightly change is inherited from the rebased main branch, not introduced by the
rstest-bdd migration. No edition or Polonius policy changed.

At the original migration candidate, the locked PostgreSQL dependencies
`postgresql_embedded`, `postgresql_commands`, and `postgresql_archive` 0.20.2
declared Rust 1.92, and `cargo-platform` 0.3.3 declared Rust 1.91. Those floors
were supported by that candidate's pinned nightly. No separate stable floor is
claimed to have been tested.

The installed Whitaker driver independently selects `nightly-2026-05-28` for
Dylint. Its validated identity is
`rustc 1.98.0-nightly (57d06900f 2026-05-27)`, LLVM 22.1.6, with cargo-dylint
6.0.1. All three canonical Whitaker feature lanes pass with that existing tool
selection. No Polonius flag or borrow-checker policy changes.

### Historical applicability matrix

| Change                             | Evidence and applied action                                                                                                                     |
| ---------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| Underscore fixture normalization   | Existing remaps remain exact; three regression cases verify implicit normalization, one underscore removal, and explicit preservation.          |
| Aliased step errors and payloads   | `CommandResult` is stored as workflow state, not a step return. Consumer regressions verify error propagation and successful typed overrides.   |
| Scenario results/fallible fixtures | Existing scenario bodies return unit and fixtures provide owned worlds. No payload or borrowed-result migration is needed.                      |
| Tokio runtime selector             | Five consumers migrated: two ready-step suites select canonical TokioHarness; three suspending suites use external Tokio tests.                 |
| Custom adapters/context/GPUI       | No existing implementation or consumer; design proposals do not authorize new harnesses.                                                        |
| Direct runtime methods             | No direct caller at baseline; new regression tests handle the must-use `InsertOutcome` with `is_inserted()`. No bypass-reporting consumer.      |
| Reporting paths                    | No owned JSON/JUnit snapshots or cargo-bdd consumers. Verification binds a root feature outside its crate manifest; that path remains absolute. |
| Language-server APIs               | No dependency or owned integration; no discovery/indexing migration.                                                                            |
| Feature rebuild inputs             | All bound files share the manifest filesystem root. No hermetic build-input manifest needs changing.                                            |
| Older release migration            | Starting version is 0.5.0, so no intervening pre-0.5 migration is needed.                                                                       |

*Table 4: Historical v0.6.0 breaking changes and demonstrated inapplicable
surfaces.*

### Historical dependency alignment

The root workspace requirements change from `"0.5.0"` to `"0.6.0"` for runtime
and macros, preserving `compile-time-validation` and default features. Both
existing consumers inherit these requirements. The root test dependency adds
only `rstest-bdd-harness-tokio = "0.6.0"` for its existing ready-step suites.
The base harness is transitive; no GPUI shim or upstream path dependency is
imported.

The single lockfile resolves runtime, macros, patterns, policy, harness, and
Tokio harness to final `0.6.0`, with no old BDD package or prerelease. The
retained migration commit supplies the Cargo-generated lockfile. A targeted
`cargo update -p rstest-bdd --precise 0.6.0` confirmed that version but
reselected five unrelated Windows dependency edges; restoring the retained
lockfile avoids that unnecessary churn. Locked metadata validates the graph.

Necessary BDD transitive changes include Gherkin 0.14 to 0.16, ctor 0.2 to 1.0,
typed-builder 0.15 to 0.23, derive_more 2.0 to 2.1, proc-macro-error3, and
cargo_metadata 0.23. Redundant cap-std/cap-primitives 3.x and older macro
support disappear; existing 4.x capability dependencies remain. Unrelated
package versions and Git revisions are unchanged.

### Historical documentation and API discrepancies

The imported v0.6.0 text labels the harness-context marker as v0.6.1 beta and
concurrent fixture guards/lifecycle guidance as v0.7.0. These labels were not
instructions to adopt later-release APIs. The published runtime and macro
packages' `.cargo_vcs_info.json` both identify the verified commit. Inspection
of that immutable source and the registry packages shows `borrow_mut(&self)`,
`try_borrow_mut`, and macro marker classification already present. Existing
consumers did not need those APIs; retain `#[from(...)]` spelling and existing
scenario isolation without assuming additional lifecycle guarantees.

The v0.6.0 user guide said async steps were unsupported under TokioHarness,
whereas its migration guide and published wrapper implementation permitted a
single immediate poll. Published
`rstest-bdd-macros/src/codegen/wrapper/emit/mod.rs` explicitly failed on
`Poll::Pending` with the harness-runtime error. Suspending steps therefore used
an async scenario under an external current-thread Tokio test attribute until
v0.6.1 replaced that wrapper path.

### Historical validation and progress

- 2026-10-02: skills loaded, clean baseline inspected, existing PR discovered,
  tag verified, guides imported/read, and relative-link map recorded.
- Baseline `make test`: passed at the baseline commit. PostgreSQL 488/488,
  SQLite 493/493, wireframe-only 491/491, verification 69 passed with one
  existing TLC skip, concurrency 7/7. SQLite doctests: 5 passed, 4 existing
  ignores. Concurrency doctests: 7 passed. Log: `/tmp/mxd-baseline-test.out`.
- Baseline `make check-locked` passed. Metadata contains 591 packages and
  seven workspace members. Three nextest JSON inventories were captured in
  `/tmp/mxd-baseline-nextest-{postgres,sqlite,wireframe-only}.json` before
  edits.
- The baseline alias regression compiled, then failed at its intended
  assertion (exit 101): 0.5.0 boxed an aliased `Err` as a payload. Log:
  `/tmp/mxd-alias-baseline-red.out`. The migrated suite keeps that contract.
- Retained the existing migration commit and replaced positional async
  bindings with checked feature names. Extracted transaction-encoding scenario
  bindings to keep each Rust file below 400 lines.
- Migrated focused tests: 9 passed (6 consumer regressions and 3 binding
  coverage checks). Formatting, locked metadata, and all three typecheck
  configurations passed. Full lint/test and final inventory comparisons also
  passed; all original scenario bindings are accounted for.

| Root feature lane                                  | Baseline | Migrated | Skips |
| -------------------------------------------------- | -------- | -------- | ----- |
| PostgreSQL + legacy networking + test support      | 488      | 497      | 0     |
| SQLite + default features + test support           | 493      | 502      | 0     |
| SQLite + TOML + test support, no legacy networking | 491      | 500      | 0     |

*Table 5: Historical passed root test lanes; each adds the same nine
regressions.*

The additions are two alias-result tests, three fixture-key cases, one
suspending scenario, and three feature-binding coverage cases. Existing feature
files are unchanged. The new feature adds one scenario declaration (82 to 83)
and six step definitions (145 to 151). Fifteen existing async scenarios retain
their feature names and step bodies but acquire explicit Rust test names; ten
bindings move into the encoding test's child module.

The historical sequential validation passed:

- `make fmt`, `make check-fmt`, `make check-locked`, `make typecheck`, and
  `make lint`, including all three Clippy and Whitaker configurations.
- `make test`: the root lanes above; verification 69 passed with the existing
  Docker-required TLC skip; concurrency 7 passed and 7 doctests passed; SQLite
  workspace doctests 5 passed with 4 existing ignored examples.
- `make markdownlint`, `make nixie`, `make test-workflow-contracts` (172),
  `make test-spelling-gate` (14), `make test-codescene-boundary` (83), and
  `make test-dependabot-policy` (18).
- `make check-loom`, `make test-loom` (all 5 expected models, maximum
  preemptions 3), and `make test-loom-runner` (18).
- `make test-validator-sqlite` and `make test-validator-postgres`: 37 tests
  each, with `MXD_VALIDATOR_FAIL_CLOSED=true` and SynHX release 0.1.48.1
  installed by the repository script with its published checksum verification.
- `make audit`: passed with the existing warnings detailed below.

#### Historical rebased candidate validation (2026-10-11)

The current main base was `65eb8ca39214dbbc4ef4651c5b7ee6c8f2d23542`. All 17
assigned local targets passed sequentially on the rebased candidate:
`make check-fmt`, `make lint`, `make typecheck`, `make test`,
`make -o spelling markdownlint`, `make nixie`, `make check-locked`,
`make test-workflow-contracts`, `make test-spelling-gate`,
`make test-codescene-boundary`, `make test-dependabot-policy`, `make audit`,
`make check-loom`, `make test-loom`, `make test-loom-runner`,
`make test-validator-sqlite`, and `make test-validator-postgres`. Gate logs and
durations are recorded in
`/tmp/gate-results-dca659dd-c303-4df0-b113-2d19de1540c9-adopt-rstest-bdd-v0-6-0.tsv`.

The three root Nextest feature lanes passed 497, 502, and 500 tests, with no
skips. Verification passed 69 tests with the existing Docker-required TLC
scenario skipped; fuzz passed 8, concurrency passed 7, and concurrency doctests
passed 7. SQLite doctests passed 5 with 4 existing ignored examples. The
feature inventory remains 18 files and 83 declarations, versus 17 files and 82
declarations at the rebased main base: the sole addition is
`Yielding steps retain fixture overrides`. The migration's nine regression
tests remain included. Validator SQLite and PostgreSQL gates both passed, as
did all three Clippy and configured typecheck lanes.

Cargo refreshed the lock metadata during lint/typecheck. The update selects
`thiserror` 2.0.21 for the graph, including the rstest-bdd 0.6.0 runtime,
macros, harness, patterns, and policy packages, and records dependencies for
`hashbrown` 0.16.0. `make check-locked` and the full test and audit targets
passed with that lockfile. The duplicate `rstest` 0.26.1 is only a dependency of
`pg-embed-setup-unpriv` 0.5.2; the workspace's direct `rstest` remains 0.27.0.
No duplicate rstest-bdd runtime or macro versions remain. The audit reported
the same four allowed warnings listed above.

[upstream-v061]: https://github.com/leynos/rstest-bdd/tree/8af5c213384660dba3ce095386d735974b899d62
[upstream-v061-gpui-migration]: https://github.com/leynos/rstest-bdd/blob/8af5c213384660dba3ce095386d735974b899d62/docs/v0-6-0-migration-guide.md#migrate-a-stateful-gpui-test
[upstream-v061-adr-006]: https://github.com/leynos/rstest-bdd/blob/8af5c213384660dba3ce095386d735974b899d62/docs/adr-006-fallible-scenario-functions.md
[upstream-v061-adr-007]: https://github.com/leynos/rstest-bdd/blob/8af5c213384660dba3ce095386d735974b899d62/docs/adr-007-harness-context-injection.md
[upstream-v061-adr-009]: https://github.com/leynos/rstest-bdd/blob/8af5c213384660dba3ce095386d735974b899d62/docs/adr-009-consistent-implicit-fixture-name-normalization.md
[upstream-v061-adr-012]: https://github.com/leynos/rstest-bdd/blob/8af5c213384660dba3ce095386d735974b899d62/docs/adr-012-guard-based-stepcontext-borrowing.md
[upstream-v061-developers]: https://github.com/leynos/rstest-bdd/blob/8af5c213384660dba3ce095386d735974b899d62/docs/developers-guide.md
[upstream-v061-design]: https://github.com/leynos/rstest-bdd/blob/8af5c213384660dba3ce095386d735974b899d62/docs/rstest-bdd-design.md
[upstream-v061-design-2761]: https://github.com/leynos/rstest-bdd/blob/8af5c213384660dba3ce095386d735974b899d62/docs/rstest-bdd-design.md#2761-borrow-constraint-exposed-by-gpui-adoption
[upstream-v061-design-2762]: https://github.com/leynos/rstest-bdd/blob/8af5c213384660dba3ce095386d735974b899d62/docs/rstest-bdd-design.md#2762-interim-gpui-state-pattern
[upstream-v061-design-2763]: https://github.com/leynos/rstest-bdd/blob/8af5c213384660dba3ce095386d735974b899d62/docs/rstest-bdd-design.md#2763-v060-beta2-quick-wins
[upstream-v061-design-2765]: https://github.com/leynos/rstest-bdd/blob/8af5c213384660dba3ce095386d735974b899d62/docs/rstest-bdd-design.md#2765-v070-pre-100-redesign
[upstream-v061-users-variants]: https://github.com/leynos/rstest-bdd/blob/8af5c213384660dba3ce095386d735974b899d62/docs/users-guide.md#published-gpui-022-stateful-step-variants
[upstream-v061-users-handles]: https://github.com/leynos/rstest-bdd/blob/8af5c213384660dba3ce095386d735974b899d62/docs/users-guide.md#stateful-gpui-scenarios-with-durable-handles
[upstream]: https://github.com/leynos/rstest-bdd/tree/72fb22635670e456545ca368805ba4c1c9d7bd69
[existing-pr]: https://github.com/leynos/mxd/pull/615
[pr-401]: https://github.com/leynos/mxd/pull/401
[issue-769]: https://github.com/leynos/mxd/issues/769
[issue-834]: https://github.com/leynos/mxd/issues/834
