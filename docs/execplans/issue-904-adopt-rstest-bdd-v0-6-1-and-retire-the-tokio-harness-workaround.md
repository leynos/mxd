# Adopt rstest-bdd v0.6.1 and retire the Tokio harness workaround

This ExecPlan is a living document. Keep `Constraints`, `Tolerances`, `Risks`,
`Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan`
current.

Status: COMPLETE

## Purpose / big picture

Move mxd from the published `rstest-bdd` v0.6.0 family to the published v0.6.1
family, then retire the v0.6.0 one-poll `TokioHarness` workaround wherever the
repaired harness proves equivalent. After the change, scenarios bound with
`harness = rstest_bdd_harness_tokio::TokioHarness` await async steps to
completion, so `create_user_bdd`, `wireframe_handshake_metadata` and
`wireframe_transaction_encoding` use file-scoped `scenarios!` bindings without
manual Rust stubs.

Success is observable when a genuinely suspending async step mutates borrowed
world state under the canonical Tokio harness, the three workaround suites
discover a new feature scenario without a Rust binding, every published
rstest-bdd family crate resolves at exactly 0.6.1 with
`compile-time-validation` retained, refreshed upstream guides match their
provenance checksums, and all required local and hosted gates pass on the
delivered head.

## Constraints

- Use only the published `rstest-bdd`/`rstest-bdd-macros`/
  `rstest-bdd-harness-tokio` 0.6.1 crates; no Git, path, prerelease or
  unreleased upstream checkout.
- Preserve compile-time validation, existing scenario assertions, scenario
  isolation, async runtime safety, and intentionally manual bindings.
- Keep the refreshed `docs/rstest-bdd-users-guide.md` and
  `docs/rstest-bdd-v0-6-0-migration-guide.md` byte-for-byte equal to the
  upstream `v0.6.1` commit; do not edit vendored text for local gates.
- Do not adopt aspirational v0.7 APIs or the unreleased v0.6.1 beta
  `#[harness_context]` marker.
- Keep every code file under 400 lines, use en-GB-oxendict spelling, and
  preserve the existing Rust toolchain policy; the upstream floor is Rust 1.88
  and the current pinned compiler is nightly 2026-12-01.
- Do not implement the custom Wireframe server harness from issues #769/#401 or
  the AFL container fix from #834; reconcile their guidance separately.
- Run formatting, format checks, lint, and tests sequentially for this
  worktree. Do not parallelize full repository gates.

## Tolerances (exception triggers)

- Scope: stop if the migration requires production behaviour changes or
  unrelated dependency churn beyond the BDD family closure.
- Dependencies: stop before adding a runtime dependency outside the
  `rstest-bdd` family or enabling a new feature set.
- Behaviour: stop if a previously passing scenario fails for a product defect
  rather than a test or migration defect, or if an eligible suite cannot use
  `TokioHarness` without changing its I/O or fixture contract.
- Validation: stop if the same gate fails twice without new diagnostics; record
  unavailable lanes rather than claiming them green.
- Review: clear deterministic local gates before each CodeRabbit review; do not
  ignore or suppress substantive findings.

## Risks

- Risk: a partial 0.6.1 graph pairs new macros with an old harness. Severity:
  high; likelihood: medium. Mitigation: align all family crates in one targeted
  Cargo update and prove versions from locked metadata/trees across feature
  sets.
- Risk: retiring the workaround loses scenario discovery or changes socket,
  timer, or fixture behaviour. Severity: high; likelihood: medium. Mitigation:
  compare before/after nextest inventories, add automatic-discovery evidence,
  and exercise SQLite, PostgreSQL, and wireframe-only lanes.
- Risk: a test passes without executing its generated wrapper, as trybuild's
  binary-only pass can do. Severity: medium; likelihood: medium. Mitigation:
  keep wrapper execution in `fixture_scenarios` test mode and add suspending
  step coverage.
- Risk: v0.6.1 patch changes alter Outline placeholder, DocString, Examples-row
  or tag-filter semantics. Severity: medium; likelihood: low. Mitigation:
  evidence negative repository searches for absent constructs and add focused
  regression tests for affected contracts.
- Risk: shared compile admission or embedded PostgreSQL host pressure makes
  long gates slow. Severity: medium; likelihood: medium. Mitigation: run gates
  sequentially, retain logs, and distinguish queue time from defects.

## Progress

- [x] (2026-12-28) Renamed the branch to
  `issue-904-adopt-rstest-bdd-v0-6-1-and-retire-the-tokio-harness-workaround`,
  set the Lody session title, posted the session link to issue #904, fetched
  `origin/main`, and inspected repository instructions and overlapping PRs.
- [x] (2026-12-28) Recorded the baseline: commit
  `5b86c0c9f1dddd7ae4d3c642955ea3084bce9800`, rustc
  `1.102.0-nightly (75a3786af 2026-11-30)`, cargo
  `1.102.0-nightly (39eba940b 2026-11-27)`, 8 workspace members and 461 locked
  packages; BDD family at 0.6.0 (Rust floor 1.88); 18 root feature files with
  83 scenarios, 2 UI features, no outlines or DocStrings, one feature tag, and
  one existing ignored TLC test.
- [x] (2026-12-28) Refreshed both upstream guides byte-for-byte from the
  verified `v0.6.1` commit, updated the provenance record and 13-link map, and
  refreshed the documentation indexes and comments. `make check-fmt`,
  `make markdownlint`, and `make nixie` passed.
- [x] (2026-12-29) Updated the BDD family requirements and lockfile to 0.6.1
  in one targeted update, retaining `compile-time-validation`; proved the
  locked 0.6.1 graph and feature retention across the default, SQLite,
  PostgreSQL, wireframe-only/TOML, verification and UI consumers, with six
  changed lockfile entries and no unrelated churn.
- [x] (2026-12-29) Added `tests/tokio_harness_canary.rs` with the canonical
  `TokioHarness` and a controlled one-shot signal; on 0.6.0 it failed at the
  one-poll boundary
  (`async step yielded Pending inside a harness-provided runtime…`), and on
  0.6.1 it passed (4 passed, 2 ignored probes) with `rstest_bdd_migration` (6
  passed), `transaction_streaming` (3 passed) and `outbound_messaging_bdd` (2
  passed) green.
- [x] (2026-12-29) Migrated `create_user_bdd`, `wireframe_handshake_metadata`
  and `wireframe_transaction_encoding` to file-scoped `scenarios!` with explicit
  `TokioHarness`; deleted the transaction-encoding child probe module,
  retargeted `tests/bdd_binding_coverage.rs` to the remaining intentional
  manual bindings, added a valid empty-`Transaction` `TryFrom` scenario for
  automatic-discovery proof, and added fallible-fixture regression cases to
  `tests/rstest_bdd_migration.rs`. The focused SQLite lane passed all eight
  selected test targets, including the newly discovered encoding scenario and
  fallible-fixture success/error cases, after fixing an `include_str!` path and
  a missing `given` import; the focused PostgreSQL and SQLite-plus-TOML lanes
  passed the same targets (with `create_user_bdd` intentionally empty under
  PostgreSQL).
- [x] (2026-12-29) Updated `tests/rstest-bdd-ui` test-mode wrappers and the
  named-harness trybuild fixture with a suspending `TokioHarness` step over a
  borrowed mutable world; updated `docs/developers-guide.md` behavioural and UI
  guidance to v0.6.1, documented retained manual bindings, custom-adapter
  contract and the immutable pgtestkit example decision in provenance.
  `make test-rstest-bdd-ui` passed (16 tests, 0 skipped, exit 0), including the
  suspending `tokio_harness_suspends_mutable_world` wrapper, the compile-fail
  control and the test-mode `fixture_scenarios` wrappers.
- [x] (2026-12-30) Ran the final sequential gates across the pre-rebase
  migration heads; the provenance record names the head each gate ran on:
  `c051c17` for `make check-fmt` (3 s) and `make markdownlint` (12 s);
  `a213cf9` for `make check-locked` (1 s), `make nixie` (2 s) and
  `make typecheck` (1481 s), and the `make lint-postgres` attempt that failed
  in Whitaker on `unwrap_or_else`; `896fa12` for `make lint-postgres` (593 s),
  `make lint-sqlite` (6570 s) and `make lint-wireframe-only` (1510 s) after
  replacing it with `let ... else`; and `95879a2` for `make test` (4706 s;
  PostgreSQL 561, SQLite 642, wireframe-only 615, UI 16, verification 69, fuzz
  8, concurrency 7 and 7 doctests, members 28), `make test-rstest-bdd-ui` (2573
  s; 16 tests), `make check-fmt`, `make markdownlint` and `make interrogate` (1
  s, 100% coverage), all exit 0. The first `make test` on `896fa12` failed in
  `test-sqlite` because `RSTEST_TIMEOUT=20` runs generated scenarios through
  rstest's worker-thread timeout wrapper; fixed in `95879a2` by capturing an
  `Arc<AtomicU32>` drop counter from the `world` fixture.
- [x] (2026-12-30) Cleared the CodeRabbit agent review: the first review on
  `95879a2` raised five minor findings (issue URL footnote, paired
  `allow`/`expect` fixture suppressions in three test files, and the
  empty-iterator reporting assertion). Fixtures now use comment-and-expression
  bodies that avoid `unused_braces` and Clippy `let_and_return`; the canary
  error probe documents that 0.6.1 records only a completed pass. A second
  review raised one comment-wording finding, fixed in `9919254`. The full
  sequential gate suite reran clean on `9919254` (all exit 0), and the third
  CodeRabbit agent review reported zero findings.
- [x] (2026-12-30) Landed the prerequisite PR #909 (merging as
  `4f6be426a86288cd10797c550ff95d5edf258ea6`): it pinned `tiny_http` 0.12.2 so
  `make audit` survives RUSTSEC-2026-0729/0730 and set
  `cache-provider: external` on every coverage `generate-coverage` step so the
  offline resolver keeps the 0.6.1 registry. Rebased this branch onto merged
  `main` (16 commits, head `16450f3`) and opened draft PR #908. Hosted CI on
  `16450f3` passed every check, including required `coverage`,
  `validator-sqlite` and `build-test-result`.
- [x] (2026-12-30) Marked PR #908 ready and recorded the documentation-only
  heads: `9adc3ae` (post-rebase evidence, `[skip ci]`), `3332e9b` (empty commit
  to run CI) and `114ccfd` (wrap the provenance validation lanes).
  `make check-fmt` and `make markdownlint` passed on `114ccfd`, and hosted CI
  runs on `16450f3`, `3332e9b` and `114ccfd` passed every check. CodeRabbit's
  review of `114ccfd` left one inline finding (the validation record did not
  name the head of each lane and gate, and the documentation gates needed a
  rerun on `114ccfd`) and one failed pre-merge check (roadmap item 6.2.4 was
  not checked off and the developers' guide lacked a canary paragraph). The
  repair commit attributes each focused lane and gate to its commit, checks off
  roadmap item 6.2.4, and adds the canary paragraph.
- [x] (2026-12-30) Cleared CodeRabbit's second review round and merged PR #908.
  CodeRabbit's review `6564023105` on `2c5f1b8` raised two minor inline
  findings (the ExecPlan claimed `9adc3ae` ran hosted CI, and the fixture path
  was relative to `tests/rstest-bdd-ui` instead of the repository) and a Title
  check warning about roadmap item 6.2.4. Both were fixed in `366866a`; its
  commit body quoted the skip marker literally, which made GitHub skip CI, so
  the message was amended to `4b823a6`. The PR title became "Adopt rstest-bdd
  v0.6.1 and retire the Tokio harness workaround (6.2.4) (#904)". Hosted CI
  passed every check on `4b823a6`, all review threads were resolved, CodeRabbit
  approved `4b823a6` (review `6565129231`) with all 14 pre-merge checks
  passing, and the PR was squash-merged as
  `766f1a7a997831a91f90ea123b7bd5e45da47413` at 19:11 UTC.

## Surprises & discoveries

- Observation: the v0.6.1 annotated tag object is
  `6a5077b30b3b27edf45621d4afd404752a84de9c` and peels to commit
  `8af5c213384660dba3ce095386d735974b899d62` ("Prepare nested Cargo fixtures
  before timed tests (#1011) (#1109)"). Evidence: clean-environment
  `git ls-remote` and `git fetch` of `refs/tags/v0.6.1`. Impact: this immutable
  commit is the import authority.
- Observation: the v0.6.1 guides add an "Upgrading from v0.6.0 to v0.6.1"
  section to the existing `v0-6-0-migration-guide.md`; there is no separate
  v0.6.1 migration guide. Evidence: upstream tree at the verified commit.
  Impact: preserve the existing destination filename and refresh its bytes.
- Observation: mxd has no `Scenario Outline`, `Examples:`, DocString fences or
  angle-bracket tokens in its `.feature` files, no `tags =` filters, and no
  colon/dot tags; only `@create-user` labels one feature. Evidence: repository
  search on 2026-12-28. Impact: the v0.6.1 Outline, DocString, empty-row and
  punctuated-tag fixes are inapplicable to current mxd scenarios and will be
  recorded with negative search evidence.
- Observation: issue #834 remains open for the AFL image's missing
  `tests/rstest-bdd-ui` workspace member, and issue #769/PR #401 remain open
  for the custom Wireframe harness design. Evidence: GitHub state on
  2026-12-28. Impact: do not conflate those fixes with this migration.
- Observation: the shareable guide pair is currently recorded in the
  established `docs/rstest-bdd-v0-6-0-provenance.md` record and
  `docs/rstest-bdd-v0-6-0-link-map.json`; both are named for the guide pair,
  not just the crate version. Evidence: repository references. Impact: update
  those records with the v0.6.1 source commit and hashes while preserving the
  historical v0.6.0 import evidence.

- Observation: the upstream v0.9.0 pgtestkit guide is an immutable verbatim
  import whose `guide-bdd-dependencies` example still pins
  `rstest-bdd = "0.6.0"` and `rstest-bdd-macros = "0.6.0"`. Evidence:
  `docs/pgtestkit-users-guide.md:186` and
  `docs/pgtestkit-v0-9-0-provenance.md`. Impact: do not hand-edit the import;
  repository-authored guidance and manifests use 0.6.1, and the provenance
  record explains the upstream text.
- Observation: v0.6.1 `utils/fixtures.rs` is unchanged from 0.6.0 and still
  supports by-value `Result<T, E>`/`StepResult<T, E>` fixture unwrapping; the
  upstream test-only `allow_fixture_expansion_lints` macro is private and
  rejected locally. Evidence: crate-source diff and upstream
  `tests/result_fixture.rs`. Impact: the migration script adds explicit
  fallible fixture success and failure propagation tests without the private
  macro.
- Observation: `make test` sets `RSTEST_TIMEOUT=20`, and rstest then wraps
  every generated scenario test, including `#[ignore]` probes, in
  `execute_with_timeout_sync`, which runs the test on a worker thread. The
  canary's thread-local drop counter therefore saw zero drops although the
  world was dropped on the worker thread. Evidence: failed `make test` log at
  `test2` first attempt and `cargo rustc -Zunpretty=expanded` with
  `RSTEST_TIMEOUT=20`, showing
  `execute_with_timeout_sync(move || suspended_step_probe(_world), ...)`.
  Impact: capture an `Arc<AtomicU32>` drop counter from the `world` fixture so
  teardown is observed on whichever thread drops the world; the rerun passed
  all three root lanes.

## Decision log

- Decision: use the verified tag commit
  `8af5c213384660dba3ce095386d735974b899d62` as the only authority for
  refreshed upstream guides. Rationale: the issue requires published-tag
  provenance; local `main` and prereleases are excluded. Date/Author:
  2026-12-28 / agent.
- Decision: preserve the historical guide and provenance filenames and update
  their contents to distinguish v0.6.1 imports from historical v0.6.0 evidence.
  Rationale: existing links and directory indexes remain valid and the upstream
  migration-guide filename did not change. Date/Author: 2026-12-28 / agent.
- Decision: prove the repair with a red/green canary before migrating the
  workaround suites. Rationale: the differential test must show the actual
  one-poll failure on 0.6.0 and completion on 0.6.1, not merely a passing test
  after the bump. Date/Author: 2026-12-28 / agent.

- Decision: keep the remaining index-selected and feature-gated manual
  bindings in `handshake_bdd.rs`, `preamble.rs`, `server/wireframe/bdd.rs` and
  `runtime_selection_bdd.rs`, and retain the migration scenario under an
  external Tokio test. Rationale: these bindings have deliberate selection or
  regression roles independent of the retired one-poll restriction, while the
  three workaround suites are proven equivalent under `scenarios!` and
  `TokioHarness`. Date/Author: 2026-12-29 / agent.
- Decision: leave the imported `docs/pgtestkit-users-guide.md` bytes unchanged
  and record its upstream 0.6.0 example in provenance. Rationale: it is a
  verbatim tag import protected by its checksum and header; local guidance is
  updated separately. Date/Author: 2026-12-29 / agent.

## Outcomes & retrospective

Milestones EP-M1 through EP-M4 are complete and the local gates of EP-M5 pass:
the published 0.6.1 family is locked across the workspace, the differential
canary exhibits the 0.6.0 one-poll failure and 0.6.1 pass, the three workaround
suites use `scenarios!` with `TokioHarness`, the UI contracts execute the
suspending mutable-world wrapper, patch regression evidence is recorded, and
all sequential gates (`check-fmt`, the three lint lanes plus interrogate,
`typecheck`, `check-locked`, `test`, `test-rstest-bdd-ui`, `markdownlint`,
`nixie`, `test-workflow-contracts`) pass on head `9919254` after CodeRabbit
review raised and the branch cleared its findings (final review: zero
findings). Hosted CI, draft PR publication and merge followed, as recorded
below.

After the prerequisite PR #909 merged into `main`, the branch was rebased onto
`4f6be426a86288cd10797c550ff95d5edf258ea6` and the complete sequential gate
suite reran clean on `16450f3`; hosted CI on that head passed every check,
including the required `coverage`, `validator-sqlite` and `build-test-result`
checks. The documentation-only heads `9adc3ae`, `3332e9b` and `114ccfd` ran
`make check-fmt` and `make markdownlint` (both exit 0). Hosted CI ran on
`3332e9b` and `114ccfd` and passed every check; `9adc3ae` was pushed with
`[skip ci]` and so had no hosted run, which is why the empty commit `3332e9b`
followed it. CodeRabbit's review of `114ccfd` required per-commit attribution
of the validation lanes and gates, plus checking off roadmap item 6.2.4 and
documenting the canary in the developers' guide; those documentation repairs
landed before the final review request. CodeRabbit's second review round raised
two minor documentation findings, fixed in `4b823a6`; the review `6565129231`
then approved `4b823a6` with zero actionable comments and 14/14 pre-merge
checks passing, hosted CI passed every check on `4b823a6`, and PR #908 was
squash-merged into `main` as `766f1a7a997831a91f90ea123b7bd5e45da47413`,
closing issue #904. The task is complete; the upstream rstest-bdd repository
needs no change because the v0.6.1 harness repair is already published, and no
local workaround remains.

## Surprises & discoveries (continued)

- Observation: on 0.6.0 the canary's error scenario failed at the one-poll
  diagnostic before reaching the intended `canary step failure`, confirming
  that the red result is at the harness polling boundary rather than an
  assertion defect. Evidence: `/tmp/canary-red4-issue-904-...out`. Impact: the
  canary is a faithful differential witness.
- Observation: the targeted update changed exactly the six family entries and
  their checksums; `cargo tree` needed no other package changes. Evidence:
  `git diff -- Cargo.lock`. Impact: no dependency churn outside the family
  closure to reconcile.

## Context and orientation

The workspace root `Cargo.toml` owns inherited BDD requirements for the root
package, `crates/mxd-verification` and `tests/rstest-bdd-ui`. The only
maintained lockfile is `Cargo.lock`. Behavioural suites live in `tests/` and
inline test modules in `src/wireframe/` and `src/server/wireframe/`.

The v0.6.0 workaround is documented in `docs/developers-guide.md` under
"Behavioural testing strategy": `TokioHarness` polled async steps once, so
`tests/create_user_bdd.rs`, `tests/wireframe_handshake_metadata.rs` and
`tests/wireframe_transaction_encoding.rs` used named `#[scenario]` bindings
under external current-thread Tokio tests, guarded by
`tests/bdd_binding_coverage.rs`. The remaining manual bindings are intentional:
index-selected `#[scenario]` wrappers in `src/wireframe/handshake_bdd.rs`,
`src/wireframe/preamble.rs`, `src/server/wireframe/bdd.rs`, and the
feature-gated runtime-selection bindings in `tests/runtime_selection_bdd.rs`.

The existing migration regressions in `tests/rstest_bdd_migration.rs` pin
aliased `Result` error propagation and successful overrides, underscore fixture
key normalization, and a genuinely suspending step bound through an external
Tokio test. The existing compile-time package `tests/rstest-bdd-ui` pins named
`TokioHarness` selection, mutable-world async steps, and the missing-scenario
compile-fail diagnostic.

The proposed new canary feature for `tests/features/` is:

```gherkin
Feature: Tokio harness suspension contracts
  Scenario: A suspended async step mutates borrowed world state
    Given a tokio harness world with an empty event log
    When a synchronous step records "sync"
    And an async step waits for a controlled signal and records "async"
    Then the event log records the mixed step order
    And the controlled signal value is 7

  Scenario: A fallible async step returns a value after suspending
    Given a tokio harness world with an empty event log
    When a fallible async step suspends and returns 11
    Then the fallible value 11 is observed
```

## Conformance basis

The issue brief[^issue-904] and the published upstream `v0.6.1` users' guide
and migration guide at commit `8af5c213384660dba3ce095386d735974b899d62` are
the governing sources. No repository Terms of Reference, technical design, or
ADR governs this test dependency migration.

[^issue-904]: <https://github.com/leynos/mxd/issues/904>

- `REQ-GRAPH`: every BDD family package resolves at 0.6.1 across all workspace
  feature sets with `compile-time-validation` retained. Trace:
  `REQ-GRAPH -> EP-M2 -> locked cargo metadata/tree`.
- `REQ-DOCS`: refreshed guides match the verified commit and provenance
  records source, paths, SHA-256 and link mappings. Trace:
  `REQ-DOCS -> EP-M1 -> SHA-256 verification and provenance`.
- `REQ-PATCH`: every v0.6.1 patch change has repository evidence and focused
  regression coverage where applicable. Trace:
  `REQ-PATCH -> EP-M2/EP-M4 -> provenance matrix and canary/regression tests`.
- `REQ-MIGRATE`: the repaired Tokio harness retires eligible workaround
  bindings without losing discovery or I/O coverage. Trace:
  `REQ-MIGRATE -> EP-M3 -> scenario inventories, canary, migrated suites`.
- `REQ-GATES`: all required gates and reviews pass on the final head. Trace:
  `REQ-GATES -> EP-M5 -> gate logs, CI checks, PR equilibrium`.

## Verification plan

- Obligation `V-DOC`: both imported guides equal the upstream blobs at commit
  `8af5c213384660dba3ce095386d735974b899d62`. Method: SHA-256 comparison against
  `git show COMMIT:PATH`, recorded in the provenance record. Domain: the two
  guide paths and link-map JSON. Non-vacuity: hashes computed independently
  from the verified commit and repository worktree, and the link map lists
  every relative target found by inspection.
- Obligation `V-GRAPH`: the workspace lock resolves `rstest-bdd`,
  `rstest-bdd-macros`, `rstest-bdd-harness`, `rstest-bdd-harness-tokio`,
  `rstest-bdd-patterns` and `rstest-bdd-policy` at exactly 0.6.1, with
  `compile-time-validation` enabled and no 0.6.0 family package. Method: locked
  `cargo metadata`/`cargo tree` inspection for default, PostgreSQL,
  SQLite-plus-TOML and verification/UI packages. Non-vacuity: explicit search
  for stale versions and a lockfile diff reviewed outside the family closure.
- Obligation `V-CANARY`: a scenario bound with canonical
  `harness = rstest_bdd_harness_tokio::TokioHarness` requires a genuinely
  suspending async step to mutate a borrowed world observed by a following
  step, verifies mixed sync/async order, fallible return, error propagation,
  teardown and availability of the harness runtime. Method: focused integration
  test executed against the 0.6.0 graph first (must fail at the one-poll
  boundary) and the 0.6.1 graph second (must pass). Non-vacuity: the async step
  awaits a controlled tokio signal that is not ready on its first poll, and the
  following step asserts the post-resume mutation.
- Obligation `V-DISCOVERY`: migrated suites automatically discover and execute
  a newly added valid feature scenario without a Rust binding, and retain all
  prior scenarios. Method: compare before/after nextest inventories for the
  relevant feature lanes; add a new valid scenario to migrated feature files
  and observe generated tests execute. Non-vacuity: the added scenarios use
  existing step definitions with distinct values and appear as new executable
  tests without any `#[scenario]` binding.
- Obligation `V-REGRESSION`: aliased `Result` Err/Ok, fixture override and
  underscore key contracts, fallible fixtures, and runtime-isolation contracts
  remain effective. Method: existing and extended `rstest_bdd_migration` tests
  plus feature-lane runs. Non-vacuity: negative cases assert the Err path or
  stale fixture path does not silently become a payload.
- Obligation `V-UI`: compile-pass fixtures, compile-fail control and test-mode
  `fixture_scenarios` wrappers compile and execute under v0.6.1. Method:
  `make test-rstest-bdd-ui` and direct test-mode wrapper assertions.
  Non-vacuity: the missing-scenario fixture must fail and the wrapper steps
  must actually execute in test mode; trybuild binary-only compilation is not
  accepted as wrapper-execution evidence.
- Obligation `V-GATES`: required local gates run sequentially on the final head
  and hosted checks pass. Method: `make check-fmt`, `make lint`,
  `make typecheck`, `make check-locked`, `make test`, `make test-rstest-bdd-ui`,
  `make markdownlint`, `make spelling`, `make nixie`, and applicable
  CI-specific checks. Non-vacuity: record exact commands, exit status, compiler
  identity, feature-lane counts, skipped tests and unavailable lanes; inspect
  failures before fixes.
- External axioms: crates.io publishes the 0.6.1 family with the upstream tag
  metadata; Cargo resolves SemVer-compatible requirements per published
  metadata; trybuild runs the pinned compiler and snapshots; hosted services
  report results for the checked commit. The tests do not attempt to prove
  third-party crate internals.

## Plan of work

### EP-M1: baseline and provenance refresh

Record the baseline commit, compiler, locked graph, scenario inventory and
overlapping issue state. Fetch annotated tag `v0.6.1`, verify its peeled
commit, extract `docs/users-guide.md` and `docs/v0-6-0-migration-guide.md`
byte-for-byte, compute checksums and update the provenance record and link map.
Acceptance: hashes match `git show` at the verified commit; historical guides
remain unchanged; local documentation indexes describe the refreshed imports.

### EP-M2: dependency alignment and differential canary

Add a focused suspending Tokio-harness canary before changing the dependency
requirement, run it against 0.6.0 and record the one-poll failure. Then update
`Cargo.toml` requirements and perform one targeted Cargo update of the BDD
family, retaining `compile-time-validation`. Prove the locked graph across
relevant feature combinations, run the canary green, and record the lockfile
diff outside the family closure. Acceptance: red then green canary evidence,
all family packages exactly 0.6.1, no 0.6.0 package, existing migration tests
still pass.

### EP-M3: retire workaround bindings and refresh UI contracts

Migrate `create_user_bdd`, `wireframe_handshake_metadata` and
`wireframe_transaction_encoding` to file-scoped `scenarios!` with explicit
`TokioHarness`, preserving world ownership, borrowed async state and
synchronous teardown. Retarget `tests/bdd_binding_coverage.rs` to the remaining
intentional manual bindings and add automatic-discovery proof by adding a new
valid scenario without a Rust binding. Update `tests/rstest-bdd-ui` contracts
and `fixture_scenarios` to exercise the chosen wrappers in test mode while
keeping the named-harness, mutable-world and missing-scenario contracts.
Acceptance: scenario inventory comparison, migrated suite tests, canary, UI
package gate.

### EP-M4: patch disposition and documentation reconciliation

Record the disposition of every v0.6.1 patch item: Outline placeholders and
single-pass substitution, DocString media-type stripping, data-table Outlines
and empty Examples rows, punctuated tag filters, private upstream lint macro
removal, async-suspending Tokio steps, and fallible fixtures/aliased results.
Use negative repository searches where inapplicable; add focused tests for any
affected local contract. Update `docs/developers-guide.md`, `docs/CONTENTS.md`,
`docs/repository-layout.md`, provenance and relevant comments to describe
supported 0.6.1 practices. Coordinate issue #769 and PR #401 with the 0.6.1
custom-harness contract (synchronous adapters stay synchronous unless they opt
into `run_async`); check #834 remains separate.

### EP-M5: final gates and delivery

Run all required gates sequentially on the final head, capture logs with exit
status, request `coderabbit review --agent` after each major milestone and
clear concerns, commit checkpoints with `[skip ci]` and milestone commits
without it, push over SSH, open a draft PR with `Closes #904` and the Lody
session link, then use `pr-babysitting` to reach equilibrium and merge once
authorized. Acceptance: green required checks and cleared review findings on
the exact head, complete ExecPlan, and merged PR.

## Concrete steps

1. Verify imports:

   ```sh
   git show 8af5c213384660dba3ce095386d735974b899d62:docs/users-guide.md | sha256sum
   git show 8af5c213384660dba3ce095386d735974b899d62:docs/v0-6-0-migration-guide.md | sha256sum
   sha256sum docs/rstest-bdd-users-guide.md docs/rstest-bdd-v0-6-0-migration-guide.md
   ```

2. Targeted dependency update after editing `Cargo.toml` requirements:

   ```sh
   cargo update -p rstest-bdd -p rstest-bdd-macros \
     -p rstest-bdd-harness -p rstest-bdd-harness-tokio \
     -p rstest-bdd-patterns -p rstest-bdd-policy
   ```

3. Focused validation for each milestone, then the complete sequential gates:

   ```sh
   make check-fmt
   make lint
   make typecheck
   make check-locked
   make test
   make test-rstest-bdd-ui
   make markdownlint
   make spelling
   make nixie
   ```

   Capture long outputs with `tee` under `/tmp` and preserve each exit status.
   Do not overlap gates for this worktree.

## Validation and acceptance

The work is accepted when all of the following hold on the final head:

- The published BDD family resolves only at 0.6.1 across the root, verification
  and UI consumers, with `compile-time-validation` retained and the lockfile
  diff explained.
- Upstream guides and provenance match the verified commit; local docs no
  longer describe the one-poll restriction as current; every patch change has
  an evidenced disposition.
- The differential canary fails on the 0.6.0 graph at the one-poll boundary and
  passes on the 0.6.1 graph; eligible suites use `scenarios!` with canonical
  `TokioHarness`, and a new scenario is discovered without a Rust binding.
- Alias, fixture, runtime-isolation and compile-time contracts remain
  effective; before/after scenario inventories, skipped tests and lane outcomes
  are recorded.
- Sequential local gates and applicable hosted checks pass; CodeRabbit
  findings are cleared; the PR is merged at equilibrium.

## Idempotence and recovery

The dependency update is a normal Cargo lockfile edit and can be re-run
targeted. The imported guide files are overwritten from the verified commit and
verified by checksum; no local edits are kept in them. If a canary fails on
0.6.1, inspect whether the harness actually awaited the step before changing
any assertion. Preserve every failing gate log and re-run a gate only after
fixing its cause. Checkpoint commits carry `[skip ci]`; only completed
milestones trigger CI.

## Interfaces and dependencies

No production API, domain invariant, wire format or persistence format changes.
The only dependency change is the published `rstest-bdd` family to 0.6.1, with
macro compile-time validation retained. Test-only contracts change:
`TokioHarness` now awaits suspending async steps, `scenarios!` becomes the
binding form for eligible suites, and compile-time UI contracts remain in the
non-published `rstest-bdd-ui-tests` package. The custom Wireframe harness
design and AFL container issue remain separate.

## Revision note

2026-12-28: Created the branch-named ExecPlan with baseline evidence, the
v0.6.1 tag resolution, constraints, milestones, verification obligations and
delivery steps.

2026-12-29: Recorded EP-M2 completion: targeted 0.6.1 dependency update with
verified lockfile diff and feature retention, plus the 0.6.0 red / 0.6.1 green
canary evidence and preserved regression suites. Remaining work is EP-M3
through EP-M5.

2026-12-29: Recorded EP-M3/EP-M4 implementation progress: three workaround
suites migrated to `scenarios!` with `TokioHarness`, manual-binding guard
retargeted, automatic-discovery scenario and fallible-fixture regressions
added, UI test-mode suspending wrapper and named-harness fixture updated,
developers' guide and provenance refreshed, and imported-pgtestkit decision
recorded. Focused lane tests, the full sequential gate record, CodeRabbit
review, PR publication and merge remain pending.

2026-12-30: Recorded the full sequential local gate record on head `95879a2`
and the `RSTEST_TIMEOUT` worker-thread canary teardown fix. EP-M1–EP-M4 and the
local-gate portion of EP-M5 are complete; CodeRabbit review, hosted CI, draft
PR publication and merge remain.

2026-12-30: Recorded the post-review repair cycle and the clean gate rerun on
head `9919254`; CodeRabbit review now reports zero findings. Remaining EP-M5
work is pushing the branch, opening the draft PR, clearing hosted CI and
merging at equilibrium.

2026-12-30: Recorded the prerequisite PR #909 merge, the rebase onto `main`
(head `16450f3`), the post-rebase sequential gate rerun, and the green hosted
CI run. Remaining work is CodeRabbit review approval and merge.

2026-12-30: Addressed CodeRabbit's review of `114ccfd`: the provenance record
now attributes each focused lane and gate to its commit (including the
pre-rebase `lint-pg2` Whitaker failure on `a213cf9` fixed in `896fa12`, and the
`make test` failure on `896fa12` fixed in `95879a2`), the documentation-only
heads and hosted CI runs are recorded, roadmap item 6.2.4 is checked off with
its completion note, and the developers' guide describes
`tests/tokio_harness_canary.rs`. The final review request and merge remain.

2026-12-30: Recorded the final state. CodeRabbit's review of `2c5f1b8` raised
two minor documentation findings (an overstated hosted-CI claim for `9adc3ae`
and a fixture path relative to the wrong directory) and a Title check warning;
all three were fixed in `4b823a6`, including the PR title carrying `(6.2.4)`. A
commit message that quoted the skip marker literally had caused GitHub to skip
CI for `366866a`; amending the message fixed it. CodeRabbit approved `4b823a6`
(review `6565129231`, 14/14 pre-merge checks), hosted CI passed, and PR #908
merged as `766f1a7a997831a91f90ea123b7bd5e45da47413`, closing issue #904. The
plan status is COMPLETE; no follow-on work remains in scope.
