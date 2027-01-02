# Migrate from Wireframe v0.3.0 to v0.4.0-alpha2

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: ACTIVE — CodeRabbit observability repair, CodeScene test refactor,
ExecPlan wrapping repair, Developer Documentation repair, the formal-review
encoder/oracle repair (D27) and the second formal-review `before_send`/trybuild
repair (D28) are committed; D27 was committed at `9c77ed6` with gate-18 passing
all 24 local gates and hosted CI green on `baaea0b`; D28 is committed at
`de4fef3` with its CodeScene duplication refactor `afb0733` and the Whitaker
module-size split `687c9c5`; gate-19 passed all 24 local gates on `f897b29` and
the gate-19 record was committed as `cfc1983`, where hosted CI and the
auxiliary Proofs, Loom check, TLA+ and Release Dry Run workflows are green; the
reconciliation of formal review `6586199618` (CHANGES_REQUESTED on `baaea0b`)
is posted as comment `8297893142` and CodeRabbit's reply `8297918407` confirms
all three findings resolved; D15 expanded-breach and D24 deviation acceptances
recorded (comment 8285502303, not a GitHub approval); renewed candidate-bound
ExecPlan, original-issue and proof assessments are requested on the repair
head; merge pending

Branch: `issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2`

Roadmap item: 1.7 in `docs/roadmap.md` (Wireframe runtime/tooling adoption),
with migration evidence linked to issues 324, 767 and 806.

## Purpose / big picture

mxd currently uses Wireframe v0.3.0. v0.3.0 invokes the application factory
once per accepted connection and hides per-connection handshake data in a
task-local plus process-wide task-ID registry (`src/wireframe/connection.rs`).
Wireframe v0.4.0-alpha2 runs the factory once per server, prepares one
immutable application, publishes each connection before setup, and lends
connection identity, preamble and setup state through `ConnectionView` and
`ConnectionContext` for hook context (it does not lend application setup
state). It also runs `before_send` on every outbound frame, including handler
replies and queued pushes, charges 64 bytes per active partial assembly against
aggregate budgets, and exposes `wireframe_testing::spawn_wireframe_server_on`
for lifecycle tests.

After this work, two overlapping Hotline clients with different negotiated
sub-versions and XOR states can use one immutable production application graph
without sharing mutable session, compatibility or outbound state. Connection
state is owned by each connection's setup value, removed exactly once when the
connection ends or its owner is dropped, and a missing setup state fails closed
without dispatching or registering domain presence. The production server keeps
the SQLite audit before bind, flushes the readiness line only after successful
preparation and binding, and preserves Hotline wire bytes, the 20-byte header,
32 KiB physical / 1 MiB logical limits and five-second preamble timeout.

The delivered dependency pair is `wireframe = "0.4.0-alpha2"` and
`wireframe_testing = "0.4.0-alpha2"` (caret requirements per root `AGENTS.md`,
locked to exactly alpha2; upstream tag commit
`109b9b67c69c6325fba743959c817e5c0c8bdd52`). This plan separates the dependency
and runtime migration from the broader in-process BDD harness programme (issues
768/769 and PR 401); only focused migration verification uses
`wireframe_testing`'s published lifecycle harness.

## Constraints

- Preserve Hotline wire behaviour: 12-byte preamble exchange, eight-byte
  handshake replies and error codes, five-second `protocol::HANDSHAKE_TIMEOUT`,
  20-byte transaction headers, 32 KiB physical frame and 1 MiB logical payload
  limits, reply ID/type preservation, XOR text-field compatibility and
  sequential request policy.
- Keep `wireframe` types in `src/wireframe/` and `src/server/wireframe/`.
  Domain modules (`src/commands/`, `src/handler.rs`, `src/presence.rs`,
  `src/server/outbound.rs`) use only domain/port types. Do not use fabricated
  peers, correlation IDs, thread-locals or Tokio task IDs for connection
  identity.
- Use matching published alpha2 crates with caret requirements in `Cargo.toml`
  (`"0.4.0-alpha2"`), and verify `Cargo.lock` resolves both crates to exactly
  `0.4.0-alpha2` with no duplicate Wireframe version. Rust 1.95 is the minimum;
  the repository toolchain is nightly 2026-12-01 (rustc 1.102 nightly).
- Build one immutable prepared application per server run. Use
  `WireframeServer::from_app` or a startup-only `WireframeServer::new` factory;
  no per-connection route or middleware graph. Preserve the SQLite capability
  audit before bind and the flushed `mxd-wireframe-server listening on {addr}`
  readiness line only after preparation and bind succeed.
- Use published Wireframe APIs only. Do not adopt unrelated newer client,
  streaming, native-protocol/Deku or zero-copy features. `ProtocolHooks` and
  `ConnectionContext` must use alpha2's published API; `ConnectionContext` is
  `#[non_exhaustive]`.
- Keep each Rust source file at or below 400 lines, include module-level `//!`
  comments, provide rustdoc and custom assertion messages, use en-GB-oxendict
  spelling in prose, and follow root `AGENTS.md` error, observability and
  testing rules. Do not use `unwrap`/`expect` in production or shared fixtures.
- Do not edit completed ExecPlans
  (`docs/execplans/wireframe-v0-3-0-migration.md` and earlier) retroactively.
  Record current migration observations here.
- Coordinate with issue 768: if its shared unbound builder seam is present or
  agreed, reuse it; otherwise define the narrow shared builder seam in
  `src/server/wireframe/builder.rs` without duplicating the production route
  graph, and record the coordination in the Decision log. Keep the
  subprocess-based `TestServer` layer narrow. Do not absorb issue 769's custom
  harness, issue 843's testkit work, issue 904's rstest-bdd upgrade or Hotline
  conformance decisions from issues 777/781.

## Tolerances (exception triggers)

Comparison base is commit `5b86c0c9f1dddd7ae4d3c642955ea3084bce9800`; count
non-ExecPlan files with `git diff --stat` against that base and classify by
purpose: production/test/build logic as code, manifests/lockfiles/workflows as
configuration, prose/guides as documentation; this ExecPlan is excluded from
all budgets. After rebasing onto `origin/main` at
`4f6be426a86288cd10797c550ff95d5edf258ea6` (which includes PR #909's
`tiny_http` lockfile bump and `cache-provider: external` setting), current diff
statistics were measured against that base; after the later rebase onto
`origin/main` at `766f1a7` (which includes PR #908), current diff statistics
were measured against `766f1a7`; after the final rebase onto `origin/main` at
`43b9a15` (which includes PR #907's `diesel-cte-ext` 0.4.0-beta1 adoption and
PR #913), current diff statistics are measured against `43b9a15` (89 files,
6,388 net code lines, 908 documentation lines and 60 configuration lines after
the observability repair, CodeScene test refactor, review-documentation
repairs, the formal-review encoder/oracle repair, the second formal-review
`before_send`/trybuild repair, its CodeScene duplication refactor and the
protocol context test module split); the original budgets and escalation
decisions remain unchanged.

- Files: originally 40 non-ExecPlan files; adjusted to 43 for the task-mandated
  migration guide (`docs/wireframe-v0-3-0-to-v0-4-0-alpha2-migration-guide.md`)
  plus at most two focused lifecycle/assembly fixtures, while keeping every
  Rust file at or below 400 lines. Any change beyond 43 files requires an
  explicit escalation; do not add broader harness or BDD feature files.
- Code: stop and escalate if code changes exceed 2,000 net lines (churn is
  not used); the previous v0.3.0 migration changed a handful of adapter files,
  while this migration intentionally replaces the per-connection factory,
  hooks, middleware, budgets and fixtures.
- Configuration: stop and escalate if configuration changes exceed 150 net
  lines (expected: two manifest requirements and `Cargo.lock`).
- Documentation: stop and escalate if documentation changes exceed 600 net
  lines excluding ExecPlan files (expected: users guide refresh, new migration
  guide with provenance, design/roadmap/index updates).
- Interface: stop and escalate if a public mxd API beyond the wireframe
  adapter's existing public types must change in a way that affects external
  consumers. Internal adapter/test-support changes are authorized.
- Dependencies: stop and escalate if any crate beyond the two alpha2
  Wireframe crates must be added or if `Cargo.lock` contains two Wireframe
  versions. Do not add `metrics-exporter-prometheus` or `tracing-subscriber`
  unless production code uses them directly.
- Architecture: stop and escalate if a second session registry, strong
  reference cycle, registry lock held across an await, or per-request
  connection lookup by task ID/correlation ID appears necessary.
- Iterations: stop after four failed repair attempts on the same focused
  test/gate and record the failure logs before continuing.
- Ambiguity: if alpha2 behaviour cannot be established from the published
  crate source or tests, pause and record options rather than guessing.

## Risks

- Risk: a single shared middleware/protocol instance accidentally captures
  per-connection session, XOR compatibility or peer state. Severity: high.
  Likelihood: high without care. Mitigation: make the middleware and protocol
  hold only shared deps plus a narrow state bridge; create connection state in
  `on_connection_setup` and read it from
  `ServiceRequest::connection().state::<...>()` and the bridge.
- Risk: `before_send` now sees codec-wrapped frames and runs for pushes as
  well as replies, so applying XOR to a `Vec<u8>` that is still an envelope or
  applying it twice corrupts bytes. Severity: high. Likelihood: high.
  Mitigation: define one adapter frame representation/encoder, verify the exact
  alpha2 order (`serialize -> wrap_payload -> before_send -> encode`) and
  transform only the receiver-specific payload once; assert real socket bytes
  for replies, pushes and broadcasts.
- Risk: setup preemption/abort skips teardown, leaving stale presence/outbound
  entries. Severity: high. Likelihood: medium. Mitigation: create RAII
  ownership guards in setup before external registration, make cleanup
  idempotent and synchronous, deliver disconnect fan-out through fail-fast
  non-blocking pushes from the guard, and test close/drain preemption plus task
  abort.
- Risk: alpha2 charges 64 bytes per partial assembly, rejecting valid
  exact-limit Hotline requests. Severity: high. Likelihood: high without
  adjustment. Mitigation: keep per-message cap at
  `HOTLINE_LOGICAL_MESSAGE_BYTES`, compute aggregate budgets with checked
  addition of `MESSAGE_ASSEMBLY_ENTRY_OVERHEAD_BYTES`, configure
  `MessageAssemblyConfig` atomically (expiry, cap, one concurrent assembly),
  and test exact-fit and one-over with retained charges.
- Risk: startup ordering regresses readiness or audit. Severity: high.
  Likelihood: medium. Mitigation: retain the existing ordering test, add a test
  that preparation failure never announces readiness, and announce only after
  bind/preparation succeeds.
- Risk: scope creep into the harness programme. Severity: medium. Likelihood:
  medium. Mitigation: use `wireframe_testing` only for focused migration
  scenarios; leave `MxdWireframeHarness`, wrapper removal and unrelated
  rstest-bdd/testkit work outside this branch.

## Progress

- [x] (2026-12-28 00:00Z) Reconnaissance of alpha2 crate source, upstream
      migration guide and release notes, current mxd adapter and tests, and
      issue 768/PR 401 design state completed.
- [x] (2026-12-29) ExecPlan approved; implementation started.
- [x] (2026-12-29) EP-M1 manifest and lock set to `wireframe = "0.4.0-alpha2"`
      and `wireframe_testing = "0.4.0-alpha2"`; `cargo tree --offline --locked
      -i wireframe` shows one version of each (compile-level check pending in
      the shared build queue).
- [x] EP-M1 compile-level API migration: source migration compiles with
      `sqlite test-support`; `cargo check --offline --locked --features
      "sqlite test-support" --tests` and the 499-test library suite pass
      (`/tmp/check-issue767.log`, `/tmp/test-lib-issue767.log`). Rust 1.95
      library check also passes for `sqlite test-support` (`/tmp/check195.log`,
      `cargo +1.95 check --offline --locked --features "sqlite test-support"
      --lib`), and the test-target check passes with `/tmp/check195-tests.log`
      (`--tests`).
- [x] EP-M2 immutable prepared app, connection setup state, bridge and RAII
      cleanup: builder seam, `ConnectionView` setup, `ConnectionState`,
      `HotlineProtocol` weak bridge, middleware fail-closed path and
      registration guard are implemented. Cleanup is synchronous and
      idempotent (`ConnectionRegistration` removes bridge/outbound entries
      once; `WireframeOutboundConnection` uses an atomic removal guard), and
      `sqlite test-support` unit and real-socket lifecycle tests pass,
      including invalid setup, malformed-frame decode rejection, handler panic
      and setup preemption while the transport is released before teardown.
- [x] EP-M3 outbound frame adapter, pushes/broadcasts/disconnect fan-out:
      `HotlineFrameCodec` frame enum and protocol `before_send`, registry-backed
      outbound handles, at-most-once cleanup and fail-fast broadcast/fan-out
      are implemented; real-socket two-client tests verify reply, directed
      push, broadcast, 301/302 and receiver-specific XOR/plaintext bytes.
- [x] EP-M4 assembly policy, checked budget arithmetic and boundary tests:
      explicit `MessageAssemblyConfig` and checked aggregate budgets are
      implemented; unit boundary tests live in `src/server/wireframe/budgets.rs`
      and `tests/wireframe_memory_budgets.rs` covers exact-fit over a socket
      (32 physical frames at the 64-byte entry charge), oversized rejection,
      stalled continuation and declared-length handling.
- [x] (2026-12-30) Focused production-builder lifecycle tests
      (`wireframe_testing` harness) and memory-budget tests pass with
      `sqlite test-support`: 17 integration tests (5 `_lifecycle` cases
      including the unmodified production-builder two-client case, 7 `_life`
      failure/cleanup cases, 1 `_abort` runtime-drop case, 4
      `wireframe_memory_budgets` subprocess cases), plus focused
      context/outbound unit tests. The unmodified production
      builder case
      (`unmodified_production_builder_serves_two_clients_and_cleans_up`)
      verifies setup/teardown, presence 301/302, plaintext and XOR file-list
      replies, continued service and shutdown without test lifecycle callbacks.
      Logs: the focused lifecycle production log and
      `/tmp/kani-mxd-hardened-final.out` (the full focused path is in
      Artefacts and notes).
- [x] (2026-12-30) The migration guide, users guide, design, developers guide,
      roadmap, verification strategy and docs index are refreshed against
      alpha2 source, including `PreparedApp`/`handle_connection_result`,
      `ConnectionView`/`request.connection().state`, `from_fn_boxed`,
      `MessageAssemblyConfig`/entry-charge semantics, the `wireframe_testing`
      lifecycle harness and the weak `ConnectionCompatBridge`.
- [x] (2026-12-30) Added `tests/wireframe_production_lifecycle_abort.rs`: a real
      production server runs on a private Tokio runtime and drops that runtime
      while a client is online, proving invocation teardown is skipped and the
      RAII state removes session, bridge and presence registrations. Focused
      run passes under `sqlite test-support` and PostgreSQL; see the abort log
      paths in Artefacts and notes.
- [x] (2026-12-30) Full repository gates: `make check-fmt`, `make markdownlint`,
      `make nixie`, `make interrogate`, `make lint-sqlite`,
      `make lint-postgres`, `make lint-wireframe-only`, `make test-sqlite`
      (677 passed, 3 skipped), `make test-wireframe-only` (650 passed,
      3 skipped), `make test-concurrency`, `make check-loom` and
      `make test-loom` (4 models) pass. `make test-postgres` (596 mxd
      nextest tests plus 58 test-util tests, 3 skipped), `make
      test-rstest-bdd-ui` (16 passed), `make test-verification` (69 passed,
      1 skipped), `make test-fuzz-harness` (8 passed), `make test-members`
      (28 passed), `make test-doc` (14 passed, 10 ignored),
      `make test-loom-runner` (18 passed), `make test-spelling-gate` (14
      cases), `make test-workflow-contracts` (436 passed), `make audit` (11
      allowed warnings), `make check-locked` and Kani (11 harnesses verified,
      0 failures, 179s) pass on the pre-repair tree `61a167e`, byte-identical
      to published `5c417a04`. Logs use the Artefacts and notes `<gate>`
      template with a `-2` suffix. This is the historical pre-repair gate
      status; the post-repair full reruns on the repair trees are recorded in
      the later gate-17, gate-18 and gate-19 entries below, with gate-19
      passing all 24 gates on the D28 tree `f897b29`.
- [x] D13 tolerance breach: after the observability repair, CodeScene test
      refactor, review-documentation repairs, the formal-review encoder/oracle
      repair, the second formal-review `before_send`/trybuild repair and its
      CodeScene duplication refactor, the diff against current `origin/main`
      (`43b9a15`) is 89 non-ExecPlan files, 6,388 net code lines (churn 10,448;
      budget 2,000), 908 net documentation lines (churn 2,466; budget 600) and
      60 net configuration lines (churn 306; within 150). Files exceed the
      43-file budget, code exceeds 2,000 by 4,388 lines, and documentation
      exceeds 600 by 308 lines; the code growth
      includes the new observability/property test files, the metrics test
      helper, the `src/wireframe/protocol_tests.rs` suite, the shared
      `src/transaction/oracle_assertions.rs` source and the three protocol-limit
      trybuild fixtures, and the documentation growth includes ADR-0005, the
      observability sections and the updated compile-time contract text. The
      reviewer accepted the recorded D15 breach on `e6df762` (plan blob
      `bd0c1586e36b79758c934e20546c41edc886893b`, assessment comment
      8263705958, not a GitHub approval); the rebase onto `43b9a15` preserved
      the code and documentation totals and recorded 58 net configuration lines
      (churn 304) at that point, and the later observability and
      review-documentation repairs raise the current configuration total to 60
      net lines (churn 306); no threshold was silently changed. The current
      totals are disclosed for reconciliation after the second repair.
- [~] (2026-12-30) Post-delivery CI/review repair: fixed Kani's
      `queries overflow the depth limit` with `#![recursion_limit = "256"]`;
      removed `FieldId::Name` from the XOR text-field set so SynHX display
      names stay plaintext while credentials decode, with regression tests and
      real-socket push/broadcast XOR checks on `FieldId::Data`; applied all
      CodeRabbit minor/trivial findings (error enum, rstest fixture,
      parameterized fail-closed cases, protocol copy removal, departing-handle
      cleanup setup, timeout-rejecting closure asserts, split lifecycle helper
      modules with Rustdoc and no module-wide dead-code suppression, refactored
      CodeScene hotspots and documentation corrections); rebased onto
      `origin/main` and dropped the duplicate workflow/lockfile changes now
      supplied by PR #909. Local Kani (9 harnesses), SQLite (667), PostgreSQL
      (586 plus 58), wireframe-only (640), lint, Loom and metadata gates pass
      after the rebase. Post-assessment repairs added the independent budget
      oracle and three failing-before-fix mutation controls (logs listed in
      the Artefacts and notes budget-mutation block), the unmodified
      production builder two-client test, hardened Kani
      assertions and verification docs, an explicit `OutboundError` variant
      tolerance, and corrected roadmap 1.7.2 ownership. Local Kani now verifies
      11 hardened harnesses (`/tmp/kani-mxd-hardened-final.out`).
- [x] (2026-12-30) Updated PR 401 owning harness design blocker 5 and sections
      9/12.5/13 plus its PR description; pushed commits `a07a807`, `3cdb0c1`
      and `8d40c49` to `agent/rstest-bdd-wireframe-harness-design` and verified
      the remote head matches. PR 401 review/merge remains outside this
      branch's closure.
- [x] (2026-12-30) CodeRabbit/proof assessment repairs: expanded the four
      module-level docs; documented `OutboundError::RateLimited` and
      `FrameTooLarge` in the developers guide; added ADR-0005 and the design
      outbound policy section; documented alpha2 observability boundaries in
      the users and migration guides; added structured
      setup/teardown/fail-closed and unmapped-decode logs; added budget
      sequence and aggregate arithmetic
      `proptest` suites plus an at-most-once cleanup property test; corrected
      the verification-strategy framing/compatibility harness inventory and
      recorded the removed Loom model's rationale. Focused tests pass
      (`/tmp/test-767-context-8.out`, `/tmp/test-767-budget-properties.out`,
      `/tmp/test-767-budget-tests.out`, `/tmp/test-767-budget-arith.out`,
      `/tmp/test-767-handshake.out`, `/tmp/test-767-routes-fail.out`,
      `/tmp/check-767-focus-6.out`).
- [x] (2026-12-30) #843 handoff: posted the alpha2 testkit/budget evidence and
      revalidation request to issue #843
      (<https://github.com/leynos/mxd/issues/843#issuecomment-8236793704>).
      Issue #843's own acceptance remains open and is owned by #843. Issues #324
      and #806 remain separately assessed and open; no closure is claimed here.
- [x] (2026-12-31) Final candidate gate rerun on `c684107` after the CodeScene
      advisory repair: extracted the first-frame and continuation model
      predicates, deduplicated the event selectors, split the cleanup and
      fail-closed test helpers, and grouped cleanup-test inputs into typed
      structures. All 24 gates pass on that tree: check-fmt, markdownlint
      (89 files, 0 issues), nixie, interrogate (580/580), lint-sqlite,
      lint-postgres, lint-wireframe-only, test-sqlite (686 passed, 3 skipped),
      test-wireframe-only (659 passed, 3 skipped), test-postgres (605 mxd + 58
      test-util passed, 3 skipped), test-rstest-bdd-ui (16 passed),
      test-verification (69 passed, 1 skipped), test-fuzz-harness (8 passed),
      test-concurrency (5 + 3 doctests), test-members (28 passed), test-doc
      (14 passed, 10 ignored across crates), check-loom, test-loom (4 models),
      test-loom-runner (18 passed), test-spelling-gate (14 passed),
      test-workflow-contracts (436 passed), audit (the Makefile passes with 11
      allowed warnings on the tracked manifests; in this working tree it also
      probes the ignored local `.kani-snapshots` Kani cache and reports an
      unrelated nested-store failure there), check-locked and kani (11
      harnesses verified, 0 failures). Logs use the Artefacts and notes
      `<gate>` template with a `-12` suffix. The earlier `-10.out` run on
      `dc4324f` had the same 23 non-Kani passes
      and is retained as the pre-CodeScene-repair evidence.
- [x] (2026-12-31) Gate-13 rerun on the cleanup-property-repaired tree
      (`7051779`): all 24 gates pass. check-fmt, markdownlint (89 files, 0
      issues), nixie, interrogate (580/580), lint-sqlite, lint-postgres,
      lint-wireframe-only, test-sqlite (686 passed, 3 skipped),
      test-wireframe-only (659 passed, 3 skipped), test-postgres (605 mxd + 58
      test-util passed, 3 skipped), test-rstest-bdd-ui (16 passed),
      test-verification (69 passed, 1 skipped), test-fuzz-harness (8 passed),
      test-concurrency (5 + 3 doctests), test-members (28 passed), test-doc
      (14 passed, 10 ignored across crates), check-loom, test-loom (4 models),
      test-loom-runner (18 passed), test-spelling-gate (14 passed),
      test-workflow-contracts (436 passed), audit (the tracked manifests report
      11 allowed warnings and no vulnerability failure; in this working tree the
      find also probes the ignored local `.kani-snapshots` Kani cache and
      reports an unrelated nested-store vulnerability failure there, which the
      Makefile does not turn into a failure), check-locked and kani
      (11 harnesses verified, 0 failures). Logs use the Artefacts and notes
      `<gate>` template with a `-13` suffix. The earlier `-12.out` run on
      `c684107` remains the pre-cleanup-repair
      evidence.
- [x] (2027-01-01) Gate-14 rerun on the rebased tree (`fe10dff` against
      `43b9a15`): all 24 gates pass. check-fmt, markdownlint (91 files, 0
      issues), nixie, interrogate (580/580), lint-sqlite, lint-postgres,
      lint-wireframe-only, test-sqlite (700 passed, 3 skipped),
      test-wireframe-only (673 passed, 3 skipped), test-postgres (615 mxd + 58
      test-util passed, 3 skipped), test-rstest-bdd-ui (16 passed),
      test-verification (69 passed, 1 skipped), test-fuzz-harness (8 passed),
      test-concurrency (5 + 3 doctests), test-members (28 passed), test-doc
      (14 passed, 10 ignored across crates), check-loom, test-loom (4 models),
      test-loom-runner (18 passed), test-spelling-gate (14 passed),
      test-workflow-contracts (436 passed), audit (the tracked manifests report
      11 allowed warnings and no vulnerability failure; in this working tree the
      find also probes the ignored local `.kani-snapshots` Kani cache and
      reports an unrelated nested-store vulnerability failure there, which the
      Makefile does not turn into a failure), check-locked and kani
      (11 harnesses verified, 0 failures). Logs use the Artefacts and notes
      `<gate>` template with a `-14` suffix. The `-13.out` run on `7051779`
      remains the pre-rebase evidence.
- [x] (2027-01-01) CodeRabbit observability repair: added
      `src/wireframe/telemetry.rs` with bounded counters and a fixed
      `OutboundError` variant label mapping; counted and warned refused
      broadcast/disconnect pushes and awaited push refusals; promoted
      fail-closed routing to `warn!` with `mxd_route_fail_closed_total`; added
      `src/wireframe/test_helpers/metrics.rs` and
      `src/wireframe/outbound_telemetry_tests.rs` plus updated fail-closed
      tests; declared `metrics = "0.24.2"` directly (D24); updated the users,
      Wireframe and migration guides and the design guide observability caveat.
      Focused tests pass (`/tmp/focus-outbound-767.out`,
      `/tmp/focus-failclosed-767.out`). The full gate-15 rerun on the final
      tree passes all 24 gates: check-fmt, markdownlint (91 files, 0 issues),
      nixie, interrogate (580/580), lint-sqlite, lint-postgres,
      lint-wireframe-only, test-sqlite (707 passed, 3 skipped),
      test-wireframe-only (680 passed, 3 skipped), test-postgres (622 mxd + 58
      test-util passed, 3 skipped), test-rstest-bdd-ui (16 passed),
      test-verification (69 passed, 1 skipped), test-fuzz-harness (8 passed),
      test-concurrency (5 + 3 doctests), test-members (28 passed), test-doc
      (14 passed, 10 ignored across crates), check-loom, test-loom (4 models),
      test-loom-runner (18 passed), test-spelling-gate (14 passed),
      test-workflow-contracts (436 passed), audit (the tracked manifests report
      11 allowed warnings and no vulnerability failure; the working tree also
      probes the ignored local `.kani-snapshots` cache and reports an unrelated
      nested-store failure there, which the Makefile does not turn into a
      failure), check-locked and kani (11 harnesses verified, 0 failures).
      Logs use the Artefacts and notes `<gate>` template with a `-15`
      suffix. During the gate-15 run, markdownlint first failed on four
      spelling errors introduced by this repair (the `markdownlint` `-15`
      log); the spellings were corrected to "initialization", and
      markdownlint and check-fmt were rerun to pass on the final docs.
- [x] (2027-01-01) CodeScene review repair: the hosted CodeScene review on
      `8823d6b` failed `CODE_HEALTH` because
      `src/wireframe/outbound_telemetry_tests.rs` scored 8.94 for code
      duplication and one large method. Refactored the test module by merging
      the two missing-target tests into one parameterized `rstest` and
      extracting `refusal_queues`, `drive_refusal` and
      `expected_refusal_error`; `cs check` on
      `src/wireframe/outbound_telemetry_tests.rs` now scores 10.00 (326 lines),
      with no coverage removed. The focused test
      filter passes (7 passed). The full gate-16 rerun on the final tree passes
      all 24 gates: check-fmt, markdownlint, nixie, interrogate,
      lint-sqlite, lint-postgres, lint-wireframe-only, test-sqlite (707 passed,
      3 skipped), test-wireframe-only (680 passed, 3 skipped), test-postgres
      (622 mxd + 58 test-util passed, 3 skipped), test-rstest-bdd-ui
      (16 passed), test-verification (69 passed, 1 skipped),
      test-fuzz-harness (8 passed), test-concurrency (5 + 3 doctests),
      test-members (28 passed), test-doc (14 passed, 10 ignored),
      check-loom, test-loom (4 models), test-loom-runner (18 passed),
      test-spelling-gate (14 passed), test-workflow-contracts (436 passed),
      audit (11 allowed warnings; the ignored local `.kani-snapshots` probe
      still reports an unrelated nested-store failure), check-locked and kani
      (11 harnesses verified, 0 failures). Logs use the Artefacts and notes
      `<gate>` template with a `-16` suffix. Counts against `43b9a15` are now
      79 files, 5,964 code lines (churn 9,948), 804 documentation lines and 60
      configuration lines; later developer-guide and review repairs raise the
      totals to 79 files, 5,972 code lines (churn 9,956), 859 documentation
      lines (churn 2,405) and 60 configuration lines (churn 306).

- [x] (2027-01-01) CodeRabbit review repair on `6c19727`: addressed all six
      inline findings (D26). Corrected the fragment-expiry wording in
      `docs/users-guide.md` and the migration guide to match upstream
      proactive purge behaviour (idle expiry releases the partial without
      closing; a later fragment closes), corrected the aggregate budget to
      1,048,596 bytes plus 64 bytes per active partial, removed the
      second-person pronoun from the Wireframe guide `Ping` boundary sentence,
      switched the telemetry description to `concat!()`, and added custom
      diagnostic messages to the metrics/tracing helper doc examples, with
      literal braces in the `counter_entries` message escaped as
      `{{error=QueueFull}}` after the CodeRabbit confirmation caught the
      format-string hazard. Validation on the repaired tree: `make check-fmt`
      passes, `make markdownlint` reports 0 issues in 91 files, and the SQLite
      `test-support` library check passes. During the gate-17 rerun on
      `f42e896` the `audit` gate again probes the ignored local
      `.kani-snapshots` cache after the root manifest and reports the unrelated
      nested-store failure there; the recipe's trailing summary keeps the
      Makefile target at exit 0, and the tracked manifests report 11 allowed
      warnings and no vulnerability failure. The gate-17 results are recorded
      below.
- [x] (2027-01-01) Full gate-17 rerun on the final tree `f42e896` (clean
      working tree): all 24 gates pass. check-fmt, markdownlint (91 files, 0
      issues), nixie, interrogate (100.0%), lint-sqlite, lint-postgres,
      lint-wireframe-only, test-sqlite (707 passed/3 skipped),
      test-wireframe-only (680 passed/3 skipped), test-postgres (622 mxd + 58
      test-util passed/3 skipped), test-rstest-bdd-ui (16 passed),
      test-verification (69 passed/1 skipped), test-fuzz-harness (8 passed),
      test-concurrency (5 + 3 doctests), test-members (28 passed), test-doc
      (14 passed/10 ignored), check-loom, test-loom (4 models),
      test-loom-runner (18 passed), test-spelling-gate (14 passed),
      test-workflow-contracts (436 passed), audit (the root manifest reports 11
      allowed warnings and no vulnerability failure; the working tree also
      probes the ignored local `.kani-snapshots` cache and reports an unrelated
      nested-store failure there, which the Makefile does not turn into a
      failure), check-locked and kani (11 harnesses verified, 0 failures). Logs
      use the Artefacts and notes `<gate>` template with a `-17` suffix. The
      first invocation was interrupted during `test-rstest-bdd-ui`; the resumed
      invocation skipped the already-passed gates and finished through kani.
      Independent tracked-lockfile audit after the assessment:
      `git ls-files '*Cargo.lock'` lists only the root `Cargo.lock`, and running
      `cargo audit` directly on it exits 0 with 11 allowed warnings and no
      vulnerability failure
      (`/tmp/audit-tracked-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2-17.out`);
      the `rust-audit` recipe's masking of a later failed batch predates this PR
      and is recorded as an evidence gap, not a vulnerability.
- [x] (2027-01-01) Review publication and renewed assessments on the final
      head `6576bd4` (base `43b9a15`, plan blob
      `943984cdbd30bae8085d55c57aa2982c35fdc0ef`; code tree unchanged from
      `f42e896`):
  - Published review index: comment
    `https://github.com/leynos/mxd/pull/911#issuecomment-8285182660` (24 rows,
    patched to head `6576bd4` with request and confirmation links).
  - Top-level reconciliation of review 6581452052, review 6583157450 and the
    live summary rows: comment
    `https://github.com/leynos/mxd/pull/911#issuecomment-8285187587`; the
    reply (comment 8285231463) resolved the scoped code, documentation,
    telemetry and pre-merge findings and confirmed the current totals, and the
    Testing (Compile-Time / Ui) row now passes on the live summary; the
    Linked Issues generated row remains inconclusive per CodeRabbit and cannot
    be changed from a reply, with the dependency and CI evidence confirmed.
  - ExecPlan assessment `mxd911-execplan-6576bd4-5` (request 8285679388,
    reply 8285703647): both documentation corrections clear; no new
    production defect; the direct audit log was unavailable to CodeRabbit as
    an inspection limitation. Earlier rounds on `2445255` (reply 8285295127)
    and `e164426` (reply 8285502303) requested the D15 reconciliation and then
    accepted the expanded D15 breach and the D24 deviation (not a GitHub
    approval).
  - Original-issue assessment `mxd911-issue-6576bd4-6` (request 8285680176,
    reply 8285782201): no confirmed production defect; the audit log was an
    inspection limitation; hosted checks green on `6576bd4`.
  - Proof assessment `mxd911-proof-6576bd4-7` (request 8285680785, reply
    8285731498): satisfactory within its stated bounds; only the ExecPlan
    changed since `2445255` (reply 8285379342).
  - Hosted CI on `6576bd4`: CI 53166476673, Proofs 53166476592 (Kani 11
    harnesses, 0 failures), Loom check 53166476639, TLA+ Verification
    53166476602 and Release Dry Run 53166476883 all success; CodeScene
    approved `6576bd4` (review 6584646829); the direct root `Cargo.lock`
    audit (exit 0, 596 crates, 11 allowed warnings, no vulnerability) is
    recorded in the log above.
  - Formal CodeRabbit review is paused after `6c19727`; `@coderabbitai resume`
    was queued through `comenq` (entry `89446c4a`, bumped to the queue head)
    for the ready PR.
- [x] (2027-01-01) Formal CodeRabbit review outcome on `de5e845` and repair
      (D27): the resumed review posted review `6584842394` (CHANGES_REQUESTED)
      and pre-merge checks comment `6584842843` with three findings:
  - Testing (Overall) ERROR: no direct `HotlineFrameEncoder::encode` tests for
    `HotlineFrame::Invalid` / `HotlineFrame::InboundEnvelope` rejection and
    `OutboundTransaction` encoding. Repaired in
    `src/wireframe/codec/frame_tests.rs`; the focused
    `wireframe::codec::frame::tests` plus `transaction` tests pass (14 passed).
  - Testing (Compile-Time / Ui) WARNING: trybuild coverage requested for the
    Kani-only `const _` oracle assertions and the `test-support` gate.
    Repaired by moving the oracle literals and equality assertions out of
    `#[cfg(kani)]` into a normal-build `const _` block in
    `src/transaction/mod.rs`; the Kani harness now imports them, so every
    ordinary build enforces the limit invariants. Two negative-control
    mutations (one constant at a time) each failed `cargo check` with E0080
    and the custom message; sources restored identically (logs
    `/tmp/oracle-mutation-frame-data-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2.out`,
    `/tmp/oracle-mutation-payload-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2.out`).
    The trybuild non-applicability rationale is recorded in the ExecPlan (D27),
    the PR description and the developers' guide.
  - Title check WARNING: PR title changed to
    `Migrate wireframe v0.3.0 to v0.4.0-alpha2 (1.7.2) (#767)`.
  - Validation: `make check-fmt` clean; clippy on the SQLite `test-support`
    feature set clean; documentation edits to `docs/developers-guide.md` and
    `docs/verification-strategy.md` lint clean. Full gates and hosted CI are
    rerun on the repair commit before the reconciliation reply.
  - Full gate-18 rerun on the repair tree `9c77ed6` (clean working tree): all
    24 gates pass. check-fmt, markdownlint (91 files, 0 issues), nixie,
    interrogate (100.0%), lint-sqlite, lint-postgres, lint-wireframe-only,
    test-sqlite (710 passed/3 skipped), test-wireframe-only (683 passed/3
    skipped), test-postgres (625 mxd + 58 test-util passed/3 skipped),
    test-rstest-bdd-ui (16 passed), test-verification (69 passed/1 skipped),
    test-fuzz-harness (8 passed), test-concurrency (5 + 3 doctests),
    test-members (28 passed), test-doc (14 passed/10 ignored), check-loom,
    test-loom (4 models), test-loom-runner (18 passed), test-spelling-gate (14
    passed), test-workflow-contracts (436 passed), audit (root manifest: 11
    allowed warnings and no vulnerability failure; the ignored local
    `.kani-snapshots` probe again reports its unrelated nested-store failure,
    which the Makefile does not turn into a failure), check-locked and kani (11
    harnesses verified, 0 failures). Logs use the Artefacts and notes `<gate>`
    template with an `-18` suffix. The first invocation was interrupted by the
    background-task limit after the first 14 gates; the resumed invocation
    skipped the passed gates and finished through kani.
- [x] (2027-01-01) Second formal CodeRabbit review on `baaea0b` and repair
      (D28): the resumed review posted review `6586199618` (CHANGES_REQUESTED)
      and pre-merge checks comment `6586199931` with three actionable findings:
  - Testing (Overall) ERROR: the `before_send` fail-closed branch for a present
    connection identifier whose bridge lookup returns `None` was untested.
    Repaired by moving the protocol unit tests to
    `src/wireframe/protocol_tests.rs` and adding identity-bearing tests that
    capture a genuine server-published `ConnectionContext` (no public
    constructor attaches a `ConnectionId`; `with_published_id` is
    crate-private) through a minimal `WireframeApp` protocol and drive
    `HotlineProtocol::before_send` directly for the lookup-miss, removed-entry,
    live-state XOR and `encode_payload` failure cases; the existing
    missing-identity test remains. Focused `wireframe::protocol::tests` run:
    12 passed.
  - Testing (Unit And Behavioural) ERROR: the same lookup-miss gap; the
    `encode_payload` failure branch is now reached through the production hook
    by `before_send_marks_unencodable_payload_invalid_when_bridge_is_live`.
  - Testing (Compile-Time / Ui) WARNING: the oracle `const _` assertions had no
    reproducible trybuild coverage and the "duplicates cargo check" rationale
    was rejected. Repaired by moving the assertion block to
    `src/transaction/oracle_assertions.rs`, included by
    `src/transaction/mod.rs` and by three trybuild fixtures in
    `tests/rstest-bdd-ui/tests/ui/`: a matching-limit pass fixture and two
    drifted compile-fail fixtures whose recorded `.stderr` expects `E0080`
    with the custom oracle message. The `test-support` feature-gate note
    remains, now limited to that gate. The developers' guide and verification
    strategy now describe the compile-fail contract.
  - Validation: focused `wireframe::protocol::tests` (12 passed); the
    `TRYBUILD=overwrite` warm-up generated both `.stderr` snapshots (the pass
    fixture and both fail fixtures reported `ok` on that run); and
    `make test-rstest-bdd-ui` passed all six UI fixtures. Follow-up `afb0733`
    (CodeScene): the first hosted CodeScene run on `de4fef3` failed the
    advisory Code Duplication gate on `src/wireframe/protocol_tests.rs`
    (score 9.39). Shared helpers and a `LiveProtocol` fixture removed the
    duplication; local `cs check` scores 10.00 and the focused
    `wireframe::protocol::tests` rerun passed 12 tests. Follow-up `687c9c5`:
    Whittaker's `module-max-lines` lint rejected `src/wireframe/protocol_tests.rs`
    at 404 lines (limit 400), so the server-context capture helpers moved to the
    sibling `src/wireframe/protocol_context_tests.rs`; the tests file is 288
    lines, both files score 10.00 in `cs check`, and the focused rerun passed 12
    tests. Full gates and hosted CI follow on the D28 commit.
- [x] (2027-01-01) Gate-18 rerun recorded and hosted CI green on `baaea0b`:
      the gate-18 record was committed as `baaea0b` (docs only) and pushed;
      hosted CI and auxiliary workflows passed on that SHA before the resumed
      CodeRabbit review `6586199618`.
- [x] (2027-01-02) Gate-19 full 24-gate rerun on the D28 repair tree
      `f897b29` (code tree of `687c9c5`, which differs from
      `de4fef3`/`afb0733` only in `src/wireframe/protocol_tests.rs`,
      `src/wireframe/protocol_context_tests.rs` and the ExecPlan; clean working
      tree): all 24 gates pass. check-fmt, markdownlint (91 files, 0 issues),
      nixie, interrogate (580/580, 100.0%), lint-sqlite, lint-postgres,
      lint-wireframe-only, test-sqlite (715 passed/3 skipped),
      test-wireframe-only (688 passed/3 skipped), test-postgres (630 mxd + 58
      test-util passed/3 skipped), test-rstest-bdd-ui (16 passed), test-doc (14
      passed/10 ignored), check-loom, test-loom (4 models), test-loom-runner
      (18 passed), test-spelling-gate (14 passed), test-workflow-contracts (436
      passed), check-locked and kani (11 harnesses verified, 0 failures).
      test-verification (69 passed/1 skipped), test-fuzz-harness (8 passed),
      test-concurrency (5 + 3 doctests) and test-members (28 passed) match the
      gate-18 counts. The audit gate audited the root manifest (11 allowed
      warnings, no vulnerability failure) and again probed the ignored local
      `.kani-snapshots` cache, reporting the unrelated nested-store failure that
      the Makefile's trailing summary keeps at exit 0. Logs use the Artefacts
      and notes `<gate>` template with a `-19` suffix.
- [x] (2027-01-02) Review `6586199618` reconciled and hosted CI green on
      `cfc1983`: the top-level reconciliation comment
      `https://github.com/leynos/mxd/pull/911#issuecomment-8297893142`
      answers the three findings, and CodeRabbit's reply
      `https://github.com/leynos/mxd/pull/911#issuecomment-8297918407`
      confirms Testing (Overall), Testing (Unit And Behavioural) and the
      oracle-assertion part of Testing (Compile-Time / Ui) as resolved. The
      review index comment `8285182660` is patched to head `cfc1983` (31
      rows). Hosted runs on `cfc1983` all succeeded: CI 53242429925
      (`coverage`, `validator-sqlite`, the three `build-test` legs,
      `build-test-result`, `check`, `docs-tooling`), Proofs 53242429655 (Kani),
      Loom check 53242429856, TLA+ Verification 53242429806, Release Dry Run
      53242429967 and CodeQL run 53242421430; hosted CodeScene approved the
      tree. A direct `cargo audit -n -f Cargo.lock` on the tracked root
      lockfile scanned 596 crate dependencies, reported 11 allowed warnings and
      exited 0 with no vulnerability failure
      (`/tmp/audit-tracked-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2-19b.out`),
      matching the earlier direct audit because the lockfile is unchanged
      since `f42e896`. Renewed candidate-bound ExecPlan, original-issue and
      proof assessments on `cfc1983` (plan blob
      `3b6b8ee66017369d89cd70e68727b01014e45f44`) and CodeRabbit formal
      review after its paused state remain pending.

## Surprises & discoveries

- Observation: upstream v0.4.0-alpha2 has no outbound `before_send` error
  return; Rust mxd owns encoding of an already-built `Envelope` through
  `HotlineFrameCodec`/`parse_transaction`, so the hook must be able to
  transform the final wire frame exactly once. Evidence: alpha2
  `src/app/codec_driver/outbound.rs` runs `encode_message_frame` (serialize then
  `FrameCodec::wrap_payload`) before `pipeline.before_send_frame`, and queued
  pushes run `prepare_push` before `write_prepared` without wrapping. Impact:
  adapter frame shape and hook placement must be designed together (see
  Decision log).
- Observation: alpha2 `SessionRegistry` is already the application's
  published connection registry and allocates monotonic `ConnectionId`s; mxd's
  `WireframeOutboundRegistry` duplicates that registry and allocates a second
  ID sequence. Evidence: `src/session.rs` and `src/wireframe/outbound.rs`.
  Impact: reuse Wireframe's registry and `ConnectionId`; convert to domain
  `OutboundConnectionId` at the adapter boundary and avoid a second registry.
- Observation: alpha2 setup runs after publication but before framing; close
  or drain can preempt setup and then teardown is not invoked. Evidence:
  `src/app/inbound_handler/process_support.rs::await_setup` and
  `src/app/connection_runtime/mod.rs`. Impact: external registrations need RAII
  ownership created inside setup so a dropped setup future or aborted
  connection cannot leak.
- Observation: exact-limit assembly now costs `HOTLINE_LOGICAL_MESSAGE_BYTES`
  plus the 64-byte entry overhead against aggregate budgets. Evidence:
  `src/message_assembler/budget.rs::checked_first_frame_charge` and
  `state_flow.rs::accept_first_frame`. Impact: aggregate budgets must be
  recalculated with checked arithmetic while keeping `bytes_per_message` at the
  logical payload limit.
- Observation: issue 768 is open with no branch/implementation yet; the PR 401
  design document exists only on `agent/rstest-bdd-wireframe-harness-design`
  and names blocker 2 (shared builder) and blocker 5 (this migration). Impact:
  introduce a narrow shared unbound builder seam now and coordinate/comment on
  768; update the harness design via a follow-up or owning branch, not this
  migration's unrelated scope.

- Observation: alpha2 `ConnectionView` setup carries the connection ID, peer
  and typed preamble, while `ConnectionContext` exposes only ID, peer and
  preamble, not setup state. `before_send` therefore cannot read
  `ConnectionState` directly. Evidence: `src/hooks/connection_context.rs`,
  `src/app/connection_view.rs`. Impact: use `ConnectionView` in
  `on_connection_setup` for connection state and a narrow `ConnectionId`-keyed
  weak bridge for `before_send` (D6).
- Observation: alpha2 `SessionRegistry` publishes the push handle before app
  setup (`publish_connection`), and `build_connection_actor` runs protocol
  `on_connection_setup` after app setup; preemption during setup returns
  without teardown. Evidence: `src/app/inbound_handler/actor.rs`,
  `src/app/inbound_handler/process_support.rs`,
  `src/app/connection_runtime/mod.rs`. Impact: outbound lookup can use
  `ConnectionView::connection_id()` and `SessionRegistry::get` directly;
  cleanup must be RAII from setup and idempotent (D7).
- Observation: alpha2 encodes handler replies by serializing `Envelope`,
  calling `wrap_payload`, then `before_send`, then encoder; queued pushes are
  already `F::Frame` and skip `wrap_payload` but run `before_send` before
  writing. Evidence: `src/app/codec_driver/outbound.rs`,
  `src/app/outbound_encoding.rs`, `src/app/frame_handling/response*.rs`. Impact:
  `HotlineFrameCodec::Frame` must distinguish inbound serialized envelopes
  from outbound raw Hotline transactions so `frame_payload` feeds
  `parse_envelope` for inbound and encoder/push limits see the raw transaction
  for outbound; `wrap_payload` extracts the envelope payload into an outbound
  transaction frame (D6).
- Observation: alpha2 inbound `parse_envelope` uses `FrameMetadata::parse` on
  `F::frame_payload(frame)` and rejects trailing bytes; the Hotline decoder
  must return a frame whose `frame_payload` is the serialized `Envelope`, and
  the message assembler receives the envelope payload (first/continuation
  internal layout). Evidence: `src/app/inbound_handler/dispatch.rs`,
  `src/app/frame_handling/assembly.rs`. Impact: preserve inbound payload layout
  `tag|key|...|body` inside the envelope payload.
- Observation: alpha2 `WireframeApp::fallback` is not wrapped by `wrap`
  middleware and receives only a `ResponseHandler`; the production graph must
  keep placeholder routes on all `ROUTE_IDS` plus fallback so middleware
  handles every Hotline transaction. Evidence: `src/app/builder/routing.rs`.
  Impact: preserve both fallback and route registrations with the new
  two-argument handler signatures.
- Observation: alpha2 `MessageAssemblyConfig` replaces the whole config
  including `max_concurrent_assemblies`; configure cap, expiry and concurrency
  in one
  `MessageAssemblyConfig::new().with_max_message_size(...)
  .with_expiry(…).with_max_concurrent_assemblies(…)`
  call. Evidence: `src/app/builder/config.rs`,
  `src/app/message_assembly_config.rs`. Impact: avoid
  `.max_concurrent_assemblies` before `.message_assembly`.
- Observation: `cargo test` suites include in-process adapter tests and
  subprocess BDD worlds; subprocess worlds use raw Hotline framing and remain
  valid, while `handshake_bdd`/`handshake_metadata` fixtures must migrate to
  setup views and state. Impact: rewrite focused unit/BDD fixtures, retain
  subprocess `TestServer` layer.

## Decision log

- D1. Decision: keep mxd's `HotlineFrameCodec` frame shape and logical limits,
  but introduce one adapter-side encoding path for replies and pushes so alpha2
  `before_send` observes a complete Hotline wire frame exactly once. Rationale:
  alpha2's documented order is serialize -> codec `wrap_payload` ->
  `before_send` -> codec encode; pushing pre-built transaction bytes and
  applying XOR at the sender would either double-encode or corrupt frames. The
  concrete shape will be validated by a focused unit/real-socket test before
  implementation is considered complete. Date/Author: 2026-12-28 / assistant.
- D2. Decision: use Wireframe's `SessionRegistry<Frame>` and `ConnectionId` for
  outbound addressing; map `ConnectionId::as_u64()` to the domain
  `OutboundConnectionId` at the adapter boundary rather than maintaining a
  second full session registry. Rationale: issue requirements prefer the
  published registry and forbid a second full registry; the mapping preserves
  domain isolation and monotonic unique identity. Date/Author: 2026-12-28 /
  assistant.
- D3. Decision: connection-owned setup state will carry the session
  (`std::sync::Mutex` or async mutex held only within the connection),
  `XorCompatibility`, `ClientCompatibility`, routing peer/context, outbound
  identity and an RAII cleanup guard; protocol `before_send` will use the
  smallest app-owned bridge keyed by Wireframe `ConnectionId` with weak
  references to the connection's compatibility state. Rationale: alpha2
  `ConnectionContext` does not lend application setup state; a weak,
  connection-guarded bridge avoids cycles and cross-connection state sharing.
  Date/Author: 2026-12-28 / assistant.
- D4. Decision: configure `MessageAssemblyConfig` with
  `max_message_size = HOTLINE_LOGICAL_MESSAGE_BYTES`,
  `expiry = transaction::IO_TIMEOUT`, and `max_concurrent_assemblies = 1` in
  one builder call; compute aggregate budgets as checked
  `HOTLINE_LOGICAL_MESSAGE_BYTES + MESSAGE_ASSEMBLY_ENTRY_OVERHEAD_BYTES`.
  Rationale: exact-limit sequential Hotline assemblies must be admitted under
  alpha2's entry charge without widening wire limits. Date/Author: 2026-12-28 /
  assistant.
- D5. Decision: introduce `src/server/wireframe/builder.rs` with one private
  unbound server builder shared by daemon startup and (when authorized by its
  owning work) a test-support seam; do not duplicate routes. Rationale: issue
  768 has not landed and the migration must keep the production graph shared.
  Date/Author: 2026-12-28 / assistant.

- D6. Decision: replace `HotlineFrameCodec::Frame = Vec<u8>` with an explicit
  `HotlineFrame` enum. `InboundEnvelope(Vec<u8>)` carries serialized `Envelope`
  bytes for inbound decoding/`parse_envelope`; `OutboundTransaction(Vec<u8>)`
  carries raw Hotline transaction bytes for handler replies (produced by
  `wrap_payload` parsing the serialized `Envelope` and extracting its payload)
  and queued pushes; an invalid/undecodable wrapped payload becomes an outbound
  frame the encoder rejects with `InvalidData` rather than panicking.
  `frame_payload` returns serialized Envelope bytes for inbound and raw
  transaction bytes for outbound; `before_send` transforms only
  `OutboundTransaction` raw transaction payload once. Rationale: satisfies
  alpha2's inbound `FrameMetadata` contract and outbound
  `serialize -> wrap_payload -> before_send -> encode` order while preserving
  Hotline wire bytes and push frame-size limits. Date/Author: 2026-12-29 /
  assistant.
- D7. Decision: connection setup state (`ConnectionState`) owns the async-mutex
  `Session`, `XorCompatibility` and `ClientCompatibility` (behind `Arc`), real
  peer, `Context`/pool/Argon2, `OutboundConnectionId` derived from published
  `ConnectionId`, and an RAII `ConnectionRegistration` guard. Setup registers
  the outbound/presence entry and a weak `ConnectionId`-keyed compatibility
  reference in the shared bridge; the guard owns removal, presence `301`/`302`
  fan-out and bridge cleanup exactly once (using an explicit `closed`
  atomic/idempotent path). Teardown takes state by value and invokes the
  guard's cleanup; drop does the same for preemption/abort, without awaiting
  locks in `Drop`. `ConnectionState::session` is guarded by
  `tokio::sync::Mutex` because alpha2 lends shared `&C` across awaits;
  `OutboundMessaging` reads the published handle from `SessionRegistry` via the
  state's `OutboundConnectionId`. Date/Author: 2026-12-29 / assistant.
- D8. Decision: the shared `TransactionMiddleware` and `WireframeRouter` hold
  only immutable shared dependencies (pool and compatibility policy
  constructors); all per-connection state is read from
  `req.connection().state::<ConnectionState>()`. Missing/wrong state returns an
  internal parse error reply and does not dispatch or register presence; the
  real peer from setup state is passed to every error/dispatch context (#250).
  Date/Author: 2026-12-29 / assistant.
- D10. Decision: a connection whose setup state is missing or invalid carries no
  compatibility bridge entry, so `before_send` marks its outbound frames
  `Invalid` and the codec encoder rejects them, closing the connection instead
  of emitting an application error reply; the middleware also fails closed
  before domain dispatch. Rationale: alpha2 setup can only reject the
  connection by returning an error/empty state; refusing to send domain bytes
  without valid setup state keeps the fail-closed guarantee simple and
  observable. Date/Author: 2026-12-29 / assistant.
- D11. Decision: `ConnectionRegistration` is held inside `ConnectionState` and
  taken out of an `Option` by teardown or `Drop`, so bridge removal and
  outbound/presence removal run at most once; the outbound connection
  synchronously removes its registry/presence entries and attempts the
  disconnect fan-out with non-blocking `try_push` (see D14). Rationale:
  preemption/abort can skip async teardown, and `Drop` cannot await.
  Date/Author: 2026-12-29 / assistant; reconciled with D14 2026-12-30.
- D12. Decision: broadcasts attempt every live receiver and return the first
  error rather than short-circuiting, so one failed lane cannot suppress
  disconnect notifications to others. Date/Author: 2026-12-29 / assistant.
- D9. Decision: build one immutable production app with a startup-only builder;
  keep `WireframeBootstrap::prepare` parsing and `run` pool/audit ordering, then
  `build_app` once,
  `WireframeServer::from_app(app).with_preamble::<HotlinePreamble>()`,
  `handshake::install`, bind and announce readiness only after bind. No
  synthetic factory validation remains. Focused lifecycle tests use
  `wireframe_testing::spawn_wireframe_server_on` with the same builder and a
  pre-bound std listener where appropriate. Date/Author: 2026-12-29 / assistant.
- D13. Decision: allow one task-mandated migration guide and at most two
  focused lifecycle/assembly integration fixtures beyond the original 40-file
  tolerance (43 total non-ExecPlan files), without adding a second production
  route graph or a BDD feature file. Rationale: the issue explicitly requires a
  provenance-bearing migration guide and real-socket verification against the
  production builder; existing focused fixtures are already at the 400-line
  per-file ceiling. Date/Author: 2026-12-30 / assistant.
- D15. Decision: D13 tolerances are breached by the completed migration and
  its post-assessment repairs. The breach was first recorded against the
  then-current `origin/main` (`766f1a7`) on the cleanup-repaired tree,
  including the untracked repair files in the working tree: 74 files, code
  5,342 net lines (churn 9,318), configuration 58 net lines (churn 288),
  documentation 708 net lines (churn 2,200); ExecPlan and `docs/execplans/` are
  excluded. The pre-repair committed tree (`61a167e`/`5c417a04`) was 65 files,
  code 3,833 net lines (churn 7,557), configuration 58 (churn 288),
  documentation 416 (churn 1,906); the repair added five Rust test modules, two
  new documentation/ADR files, and expanded verification/observability text.
  Options: (a) retain the full focused lifecycle/unit evidence and accept the
  breach, (b) drop some focused lifecycle/unit coverage to shrink files and
  code, (c) split the migration into stacked commits. Trade-off: the extra
  files and code are the real-socket lifecycle/budget fixtures (including
  runtime-drop abort cleanup), rewritten connection/outbound unit coverage, and
  the property/fail-closed tracing tests required by the issue and review; the
  documentation growth is the alpha2 users-guide refresh, migration guide,
  ADR-0005, design and developer guides; splitting would not lower the final
  diff and would weaken acceptance evidence. The reviewer accepted that
  recorded breach on `e6df762` (plan blob
  `bd0c1586e36b79758c934e20546c41edc886893b`, assessment comment 8263705958,
  not a GitHub approval); that acceptance is scoped to the `e6df762` revision
  and its recorded totals. After the rebase onto `43b9a15` (after PR #907 and
  PR #913) and the later observability, CodeScene, developer-guide,
  review-documentation and formal-review encoder/oracle repairs, the current
  non-ExecPlan change against `43b9a15` is 89 files, 6,388 net code lines
  (churn 10,448), 908 net documentation lines (churn 2,466) and 60 net
  configuration lines (churn 306), with `Makefile` counted as code per the
  plan's classification rule. These expanded totals were disclosed for
  reconciliation and are not waived by the earlier acceptance; no budget was
  raised silently. The reviewer accepted both the expanded D15 breach at the
  `e164426` totals (79 files, 5,972 net code lines with churn 9,956, 859 net
  documentation lines with churn 2,405, 60 net configuration lines with churn
  306) and the D24 dependency deviation for candidate `e164426` (assessment
  comment 8285502303, not a GitHub approval); the later D27 repair raised the
  same categories to the current totals and the resulting difference is
  disclosed here and in the review reconciliation; the second formal-review
  repair raises them again to 89 files, 6,388 net code lines (churn 10,448) and
  908 net documentation lines (churn 2,466), disclosed for the renewed
  candidate-bound reconciliation. Date/Author: 2026-12-30 / assistant;
  current-totals reconciliation 2027-01-01.
- D14. Decision: disconnect fan-out and broadcasts use the non-blocking
  `PushHandle::try_push` with `PushPolicy::ReturnErrorIfFull` so a full peer
  lane cannot hold teardown or another peer's notification indefinitely;
  `PushError::QueueFull`, `Closed`, `RateLimited` and `FrameTooLarge` remain
  distinct, and each peer is attempted exactly once. Rationale: alpha2
  `setup_hold` already refuses full lanes during setup; after setup the same
  fail-fast policy prevents a disconnected peer's backlog from becoming a
  teardown deadlock while preserving at-most-once registrations. Date/Author:
  2026-12-30 / assistant.

- D16. Decision: add independent protocol oracle constants and mutation
  controls for budget accounting. `src/server/wireframe/budgets.rs` now pins
  the 20-byte header, 1 MiB payload + header logical cap, 64-byte entry charge
  and aggregate budget from literals rather than production constants, and
  asserts the configured assembly limits. Three temporary mutations were each
  applied alone and rejected by the focused `budget_tests`: (a) omitting the
  entry charge from `AGGREGATE_BUDGET_BYTES` failed the reserve and exact-limit
  tests, (b) lowering `with_max_message_size` by one failed the oracle and
  exact-limit tests, and (c) raising `HOTLINE_LOGICAL_MESSAGE_BYTES` by one
  failed the oracle, reserve and rejection tests. The sources were restored
  exactly; the three logs are listed in the Artefacts and notes budget-mutation
  block. Date/Author: 2026-12-30 / assistant.
- D17. Decision: exercise the unmodified production builder with a dedicated
  two-client real-socket test, separate from the observed test lifecycle
  harness. `tests/lifecycle_common/production.rs` (`Fixture::production` and
  `ProductionServer::start`) starts the unmodified builder on a pre-bound
  listener; `tests/wireframe_production_lifecycle.rs` logs in plain `alice` and
  XOR `bob`, checks the 301, 303 and receiver-specific file-list bytes (granting
  `bob` the fixture ACL in test setup), drops the XOR client and checks the
  302 and remaining service, then checks presence cleanup and clean shutdown.
  Internal session/bridge registries remain private to that builder;
  observed-harness tests continue to cover their direct state and directed
  push/broadcast paths. Date/Author: 2026-12-30 / assistant.
- D18. Decision: harden the existing Kani harnesses without claiming
  unbounded or lifecycle proof. The codec harness compares header validation
  and fragment chunking against independent 1 MiB/32 KiB literals, checks
  contiguous offsets and lengths, and covers `u32` payloads up to two 32 KiB
  fragments; the reader continuation harness uses independent field
  comparisons; compatibility policy uses independent threshold literals; XOR
  asserts the exact `0xff` complement, Data transformation, Name/numeric
  exclusions and round-trip for bounded slices (0..=8 bytes) with fixed
  four-byte field witnesses. Larger symbolic payload-vector harnesses were
  rejected by Kani's memory envelope and were not retained. All 11 harnesses
  verify with the pinned snapshot (`/tmp/kani-mxd-hardened-final.out`). Tokio
  concurrency, lifecycle interleavings and unbounded inputs remain outside
  Kani; the hosted Loom check only compiles/lints, while local `make test-loom`
  explores the bounded models. Date/Author: 2026-12-30 / assistant.
- D19. Decision: the public `OutboundError` enum gains `RateLimited` and
  `FrameTooLarge` to preserve distinct `PushError` outcomes. The package is
  unpublished (`publish = false`, version 0.1.0) and in-repository exhaustive
  matches were updated; no external consumer is known. This is recorded as an
  interface tolerance in the migration guide; any external exhaustive match
  must handle the new variants. Date/Author: 2026-12-30 / assistant.
- D20. Decision: keep coordination scopes separate. Issue #768 owns the
  shared-builder acceptance though this branch provides
  `src/server/wireframe/builder.rs` and `test_support::build_server`; issue
  #843 owns roadmap 1.7.2, which was corrected back to unchecked while keeping
  #767's alpha2 evidence as input; #904 was delivered separately on main (PR
  #908, commit 766f1a7) before this branch was rechecked, so this branch does
  not absorb it; #324 and #806 remain open for their own acceptance (this
  migration removes the registry entirely, runs hooks on the real server, and
  adds 301/302/XOR evidence/design notes without closing them); #401 and
  #777/#781 are untouched except for the #401 blocker 5 document update.
  Date/Author: 2026-12-30 / assistant.
- D21. Decision: record the Rust 1.95 minimum with the library and test-target
  check results (`cargo +1.95 check --offline --locked` with
  `--features "sqlite test-support"` for `--lib`, exit 0, `/tmp/check195.log`,
  and for `--tests`, exit 0, `/tmp/check195-tests.log`). The checked-in
  development toolchain remains `nightly-2026-12-01`; the `+1.95` run used the
  stable toolchain already installed on the host and did not bypass compile
  admission. Date/Author: 2026-12-30 / assistant.
- D22. Decision: document alpha2 observability boundaries and add adapter
  structured logs plus bounded adapter counters, without adding a metrics
  exporter or tracing subscriber to mxd binaries. The CodeRabbit observability
  review (review `6581452052`) required counters for push refusals and
  fail-closed routing and warning-level logs, so the adapter now emits
  `mxd_outbound_push_refusals_total{error}` (fixed `OutboundError` variant
  label only) and `mxd_route_fail_closed_total{error_category}` through the
  `metrics` facade, logs refused broadcast/disconnect pushes at `warn!` with
  only the fixed error variant and numeric target, logs fail-closed routing at
  `warn!`, and warns for broadcasts with no active targets. Awaited push
  refusals increment the same counter and are logged by the retrying caller
  (`push_with_retry_to_peer`). No connection-scoped `tracing` span is added in
  `on_connection_setup`: upstream alpha2 wraps each connection in `connection`
  (`peer_addr`) and `prepared_connection` (`outcome`, `elapsed_ms`) spans,
  adapter events carry `connection_id` fields, and a span guard cannot cross
  async boundaries. The `mxd` and `mxd-wireframe-server` binaries install no
  recorder or subscriber (issue #683 owns production subscriber initialization;
  the metrics backend remains a separate design decision), and the users,
  Wireframe and migration guides record that both upstream and adapter
  metrics/logs are inert without operator configuration and cite that
  deployment path. Verified from the published alpha2 source: the default
  `wireframe` feature set enables `metrics`; assembly rejections log `warn!`
  through `DeserFailureTracker` with fixed contexts
  (`message assembly first frame rejected`,
  `message assembly first frame malformed`,
  `message assembly continuation frame rejected`,
  `message assembly continuation frame length mismatch`, plus streaming
  equivalents); these cover budget, declared-total, size and
  concurrent-assembly refusals and increment
  `wireframe_errors_total{kind="deserialization"}`; codec errors increment
  `wireframe_codec_errors_total{error_type,recovery_policy}`; expiry increments
  `wireframe_message_assemblies_expired_total{kind="buffered"|"streaming"}` and
  logs debug `purged expired message assemblies`; backpressure warns at the
  hard cap and logs a debug pause under soft pressure; preamble rejection logs
  `operation="preamble_decode"` with a fixed `rejection_category` and
  increments the two preamble/decode rejection counters. Connection actors log
  `connection opened` at info, `connection closed`/`connection aborted ...` at
  info, and finalizer teardown at debug/error with fixed outcome labels. mxd
  has no `metrics` recorder or `tracing-subscriber` dependency, so those
  counters are no-ops unless an operator installs recorders; the adapter adds
  info setup (`connection_id`, `outcome="ready"`), info teardown
  (`connection_id`, `outcome="cleaned"|"dropped"`), warn fail-closed setup
  (`reason` fixed, `connection_id` when present), warn fail-closed routing
  (`operation="route_request"`, `ty`, `id`, `error_category`, `connection_id`
  when present) and warn unmapped handshake decode (`error_category`) events.
  This provides diagnosis without duplicating upstream counters or adding an
  unauthorized dependency. Concurrency-cap refusal follows the same
  first-frame/continuation rejection path (including streaming routes), so the
  document's assembly diagnostics and the adapter's logs cover it; no separate
  mxd metric is added. The users guide and migration guide record these signals
  and the no-recorder/no-op caveat. Date/Author: 2026-12-30 / assistant.
- D23. Decision: verification for the repair adds sampled `proptest` models
  for assembly charge sequences and aggregate arithmetic, and a sampled
  cleanup-order property for at-most-once release. The assembly property models
  first frames, continuations (including duplicates, sequence errors, declared
  totals, expiry, completion and size/budget boundaries) and asserts
  `total_charged_bytes()` equals the live-partial charge sum and terminal
  releases; the aggregate property asserts admission exactly when
  `header + body + 64` fits the aggregate budget and pins the production
  derivation. These are bounded sampled checks, not exhaustive proofs; the
  cleanup property generates pre-cleanup histories and asserts normal, drop and
  panic-unwinding paths release session, bridge and presence registrations at
  most once, deliver one disconnect notification and emit one teardown log. The
  removed Loom `ContextRegistry` model has no equivalent kernel under alpha2's
  connection-owned `ConnectionState`: there is no shared mutex or task-ID
  lookup to schedule, so real-socket lifecycle tests, RAII inspection and the
  cleanup property carry the obligation, with the limitation recorded in
  `docs/verification-strategy.md`. Independent predicates in the budget/Kani
  tests are assertions, not recorded mutation tests; the three budget mutation
  controls remain separate evidence, and no Kani mutation run is claimed.
  Date/Author: 2026-12-30 / assistant.

- D24. Decision: declare `metrics = "0.24.2"` directly in `mxd/Cargo.toml` so
  the adapter can emit its bounded counters through the `metrics` facade, as
  required by the CodeRabbit observability review. `wireframe` 0.4.0-alpha2
  enables the default `metrics` feature but does not re-export the facade and
  keeps its push-refusal helpers crate-private, so mxd cannot emit a
  push-refusal counter without using `metrics` directly. Issue #767's
  dependency policy ("declare telemetry crates directly only if used") permits
  this direct use; `test-util` already declares the same optional crate. The
  manifest requirement is `metrics = "0.24.2"`; the locked version already
  present in `Cargo.lock` through `wireframe` and `wireframe_testing` is
  `0.24.6`, so the lock change only adds the dependency edge to `mxd` and no
  new crate version enters the lockfile. This is a tolerance deviation from "no
  crate beyond the two alpha2 Wireframe crates"; configuration lines remain
  within the 150-net-line budget (60 net lines total), no exporter runtime or
  subscriber is added, and the observability review is the recorded reviewer
  requirement motivating the deviation. The reviewer accepted this D24
  deviation for candidate `e164426` (assessment comment 8285502303, not a
  GitHub approval). Date/Author: 2027-01-01 / assistant.

- D25. Decision: close the CodeRabbit Developer Documentation pre-merge warning
  by documenting the build and tooling facts this repair introduced.
  `docs/developers-guide.md` Prerequisites now state the actual compilation
  floor: both alpha2 Wireframe crates declare `rust-version = "1.95"`, the
  repository toolchain stays `nightly-2026-12-01`, and the floor was checked
  locally with `cargo +1.95 check --offline --locked` for `--lib` and `--tests`
  with `--features "sqlite test-support"` (D21). The guide explains that
  `clippy.toml` keeps `msrv = "1.94.0"` as a conservative Clippy suggestion
  floor because the workspace declares no `rust-version` and Whitaker lints on
  an older nightly; it does not change the compiler used. A new "Adapter
  telemetry" subsection records the direct `metrics = "0.24.2"` dependency
  (D24), both counters `mxd_outbound_push_refusals_total{error}` and
  `mxd_route_fail_closed_total{error_category}` with their fixed label
  vocabularies and warning events, their inertness without an operator
  recorder/subscriber, and links to the users' guide. The "Wireframe adapter
  connection state" section now names `ConnectionRegistries` alongside
  `ConnectionStateFactory`. The migration guide records that the 1.95 floor is
  new relative to v0.3.0 because the alpha2 manifests declare it, and the
  developers' guide's build-standard bullet no longer refers to a removed
  CI-compatibility step as if it existed. Documentation only; no runtime code
  changed. Date/Author: 2027-01-01 / assistant.

- D26. Decision: repair the six CodeRabbit review findings on `6c19727`
  without changing runtime behaviour. `docs/users-guide.md` and the migration
  guide now say an expired fragmented request is released at the five-second
  limit and that only a later fragment of that request closes the connection
  (upstream `InboundExpiry` purges at `next_expiry` without closing the socket,
  and `fail_if_timed_out` plus the codec error ends the connection when the
  late continuation arrives), and state the aggregate per-connection budget as
  1,048,596 bytes (20-byte header plus 1 MiB payload) plus 64 bytes per active
  partial. The Wireframe users' guide boundary sentence uses neutral
  second-person-free wording. `src/wireframe/telemetry.rs` builds the
  `mxd_outbound_push_refusals_total` description with `concat!()` instead of an
  escaped newline, and the doc-example assertions in
  `src/wireframe/test_helpers/metrics.rs` and
  `src/wireframe/test_helpers/tracing.rs` carry custom diagnostic messages; the
  `counter_entries` message escapes its literal braces as `{{error=QueueFull}}`
  so the example remains valid format-string syntax if compiled. Date/Author:
  2027-01-01 / assistant.

- D27. Decision: repair the three findings of CodeRabbit's formal review
  `6584842394` (CHANGES_REQUESTED) on `de5e845` without changing runtime
  behaviour. (a) Testing (Overall): added direct `HotlineFrameEncoder` unit
  tests in `src/wireframe/codec/frame_tests.rs`; an `rstest` table over
  `HotlineFrame::Invalid` and `HotlineFrame::InboundEnvelope` asserts
  `InvalidData` and an empty destination buffer, and
  `encoder_writes_the_same_bytes_as_the_hotline_codec_for_an_outbound_transaction`
  asserts `Ok` and byte equality with `HotlineCodec`. (b) Testing
  (Compile-Time / Ui): the Kani-only `const _` oracle-equality assertions moved
  from the `#[cfg(kani)]` module `src/wireframe/codec/kani.rs` to a normal-build
  `const _` block in `src/transaction/mod.rs` alongside the oracle literals
  `ORACLE_MAX_PAYLOAD_SIZE = 1_048_576` and
  `ORACLE_MAX_FRAME_DATA = 32 * 1024`; the Kani harness imports those constants
  instead of redeclaring them, so every ordinary build enforces the limits and
  there is one source of truth. Two negative-control runs mutated one constant
  at a time and observed `cargo check` fail with E0080 and the custom oracle
  message (logs
  `/tmp/oracle-mutation-frame-data-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2.out`
  and
  `/tmp/oracle-mutation-payload-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2.out`,
  sources restored identically). Trybuild coverage was recorded as not
  applicable in the ExecPlan, PR description and developers' guide: trybuild
  compiles all fixtures in one feature set, so the `test-support` gate on
  `HotlineServer`/`test_support` is exercised positively by the
  `required-features = ["test-support"]` integration targets, and the oracle
  assertions are enforced by every ordinary build; `tests/rstest-bdd-ui` does
  not depend on `mxd`. (c) Title check: PR title changed to
  `Migrate wireframe v0.3.0 to v0.4.0-alpha2 (1.7.2) (#767)`. Validation:
  `make check-fmt` clean,
  `cargo clippy --features "sqlite test-support" --all-targets -D warnings`
  clean, the focused `wireframe::codec::frame::tests` and `transaction` tests
  pass (14 passed). Date/Author: 2027-01-01 / assistant.
- D28. Decision: repair the three actionable findings of CodeRabbit's formal
  review `6586199618` (CHANGES_REQUESTED) on `baaea0b` without changing runtime
  behaviour. (a) Testing (Overall, ERROR): the `before_send` fail-closed branch
  for a present `ConnectionId` with no live bridge entry now has direct unit
  coverage. Because upstream `wireframe` 0.4.0-alpha2 keeps
  `ConnectionContext::with_published_id` crate-private, the
  `src/wireframe/protocol_tests.rs` suite starts a minimal `WireframeApp` on
  `WireframeServer::from_app` with a protocol that clones the real context
  during `on_connection_setup`, then drives `HotlineProtocol::before_send`
  directly for the lookup-miss, removed-entry, live-state XOR and
  `encode_payload` failure branches. (b) Testing (Unit And Behavioural, ERROR):
  the same gap and the `encode_payload` failure branch are covered by
  `before_send_fails_closed_when_bridge_has_no_live_state`,
  `before_send_fails_closed_after_bridge_entry_is_removed` and
  `before_send_marks_unencodable_payload_invalid_when_bridge_is_live`. (c)
  Testing (Compile-Time / Ui, WARNING): the oracle assertion block moved to
  `src/transaction/oracle_assertions.rs` and is included by
  `src/transaction/mod.rs` and by three `tests/rstest-bdd-ui/tests/ui/`
  fixtures: `pass_protocol_limit_assertions.rs` (matching limits) and
  `fail_protocol_limit_payload.rs` / `fail_protocol_limit_frame_data.rs`
  (drifted limits) with recorded `.stderr` expecting `E0080` and the custom
  oracle message. The `test-support` feature-gate note remains as the only
  harness limitation. The developers' guide and verification strategy were
  rewritten accordingly. Validation: focused `wireframe::protocol::tests` (12
  passed); `TRYBUILD=overwrite` warm-up produced the `.stderr` snapshots with a
  pass fixture and both fail fixtures `ok`; `make test-rstest-bdd-ui` passed
  all six UI fixtures. Date/Author: 2027-01-02 / assistant.

## Outcomes & retrospective

The migration delivers the alpha2 runtime model: one immutable prepared
application graph, connection-owned setup state created from `ConnectionView`,
receiver-specific `before_send` XOR on replies and queued pushes, explicit
`MessageAssemblyConfig` and aggregate budgets that account for the 64-byte
entry charge, and at-most-once cleanup on normal, error, panic, preemption and
runtime-drop paths. Focused real-socket suites distinguish observed test
lifecycle hooks from the unmodified production builder, and the hardened Kani
harness and budget oracle/mutation controls record both what is verified and
what remains bounded.

Lessons recorded for future work: alpha2's setup/teardown window makes RAII
ownership in `ConnectionState` essential because preemption can skip teardown;
the entry charge is part of aggregate admission even though per-message caps
remain logical; production lifecycle wiring needs a test through the unmodified
builder rather than only observed hooks; test fixture ACLs must grant both
login users when exercising XOR text replies; independent protocol literals and
negative mutation controls expose shared-constant drift; and Kani memory limits
require small bounded witnesses rather than broad symbolic vectors. The D15
file/code breach was accepted by the reviewer on `e6df762` (assessment comment
8263705958, not a GitHub approval); roadmap 1.7.2 remains owned by issue #843,
and issues #324, #768, #806, #843 and #904 retain their separate acceptance and
delivery paths.

## Conformance basis

Upstream inspected source: `wireframe 0.4.0-alpha2` and
`wireframe_testing 0.4.0-alpha2` from crates.io, corresponding to tag commit
`109b9b67c69c6325fba743959c817e5c0c8bdd52` (28 December 2026); upstream
`docs/v0-4-0-migration-guide.md`, `docs/v0-3-0-to-v0-4-0-migration-guide.md`,
`docs/v0-4-0-alpha2-release-notes.md`, ADR 012 (prepared app/connection
runtime), ADR 014 (shutdown), ADR 015 (declared body length), ADR 017
(extractors/app_data removed), ADR 019/021 (assembly caps/entry charge), ADR
031 (connection view lending). Repository baseline: commit
`5b86c0c9f1dddd7ae4d3c642955ea3084bce9800`; design in `docs/design.md`, users
guide `docs/wireframe-users-guide.md`, roadmap 1.7.

Requirements and gaps:

- REQ-DEP: both crates resolve to 0.4.0-alpha2 exactly in locked builds.
- REQ-A: one immutable prepared production app graph; no per-connection factory
  relying on ambient handshake context.
- REQ-B: connection identity, real peer, preamble and negotiated
  compatibility come from `ConnectionView`/`ConnectionContext` only; #250 peer
  propagation into domain dispatch/error contexts preserved.
- REQ-C: `before_send` runs once on replies, pushes, broadcasts and disconnect
  fan-out; one receiver-specific XOR transform; exact wire bytes/correlation
  and limits preserved; push errors (`Closed`, `QueueFull`, `RateLimited`,
  `FrameTooLarge`) distinct.
- REQ-D: setup/teardown normal, error, panic and preemption/abort semantics;
  presence/outbound cleanup at most once, no stale registrations; missing or
  invalid setup state fails closed before dispatch/domain registration.
- REQ-E: explicit alpha2 assembly config (cap, expiry, one concurrent), checked
  budgets including 64-byte entry charge; exact-fit admitted, one-over and
  excess/concurrent/abandoned rejected; charges released on completion/expiry.
- REQ-F: startup audit before bind, preparation failures cannot announce
  readiness, bounded idle shutdown and terminal errors preserved.
- REQ-G: focused migration verification uses published `wireframe_testing`
  lifecycle harness against the production route graph on SQLite and
  PostgreSQL; existing subprocess/BDD suites remain valid.
- REQ-DOC: refresh users guide, add v0.3.0 -> v0.4.0-alpha2 migration guide with
  provenance/local adaptation, update index/design/roadmap and harness blocker
  evidence, link #324/#806, and record the outbound push/broadcast policy
  (ADR-0005) and alpha2 observability boundaries.

Trace: REQ-DEP -> EP-M1 -> locked `cargo metadata`/verify; REQ-A/B/D -> EP-M2
-> lifecycle integration tests; REQ-C -> EP-M3 -> real-socket tests; REQ-E ->
EP-M4 -> assembly/budget tests; REQ-F -> EP-M2/EP-M5; REQ-G -> EP-M5 -> focused
`wireframe_testing` tests and full gates; REQ-DOC -> EP-M5.

## Verification plan

### Abstract model

Each accepted connection is published under a unique monotonic `ConnectionId`
before setup. Setup receives a `ConnectionView` with that ID, real peer and
accepted preamble; it returns a `Sync + Send + 'static` state value. All
handlers and middleware for that connection borrow that state; the state is
moved by value to teardown exactly once after processing. On preemption, setup
failure or a dropped/aborted connection future with constructed state, RAII
drop guards clean external registrations whenever that state is dropped;
incomplete setup has no state, and process abort (`panic=abort`) runs no
destructors and is outside this guarantee. Outbound frames are serialized as
`Envelope`, wrapped by the adapter codec, passed once through `before_send`
with a receiver-scoped XOR state lookup, encoded to Hotline wire bytes and
written. Inbound physical fragments are decoded to assembly frames; one logical
message is assembled with cap `20 + 1 MiB`, expiry five seconds, concurrent
limit one, and charged bytes equal retained metadata/body plus 64 bytes per
active partial.

### Invariants and lemmas

- INV-ID: two live connections always have distinct `ConnectionId`s and
  distinct state values; lookup by one never returns the other's state.
- INV-STATE: every handler/middleware invocation sees setup state matching its
  `ConnectionView::connection_id()` and preamble; missing/wrong state is
  rejected before domain dispatch or presence registration.
- INV-XOR: each outbound frame is XOR-transformed zero or one time according
  to its receiver's state; frames for different receivers never share mutable
  compatibility state.
- INV-CLEAN: presence and outbound ownership are removed at most once, exactly
  once for normal/error/panic teardown and via RAII for preemption/abort; no
  stale entry remains after connection task ends.
- INV-ASM: for one logical message with retained bytes `R` (metadata plus
  body), the size and budget gates require `R <= 1,048,596`,
  `R + 64 <= aggregate budget`, and active assembly count <= 1 as necessary
  admission conditions; malformed declared lengths are also rejected. These
  conditions do not by themselves prove admission. Charges are released on
  completion, expiry or rejection, except that a duplicate first frame retains
  the original partial and charge, and a continuation whose declared body
  length differs from the supplied bytes retains the partial and charge until
  expiry.
- INV-READY: no readiness line or `ready_signal` occurs unless pool setup,
  audit and application preparation/bind succeeded; shutdown drains idle
  clients within the configured bound and reports terminal errors.

### Axioms (trusted, not verified here)

- AXIOM-ALPHA2: published alpha2 crate source/API semantics for
  `ConnectionView`, `ConnectionContext`, `PreparedApp`, `SessionRegistry`,
  `before_send`, `MessageAssemblyState` accounting, `ServerShutdown` and
  `wireframe_testing` are treated as documented external contracts.
- AXIOM-TCP: loopback TCP preserves byte order and delivers full frames under
  bounded reads/writes used by tests.
- AXIOM-CLOCK: test deadlines are generous relative to local machine
  scheduling; no wall-clock performance claim is made.

### Methods per obligation

- INV-ID / INV-STATE / INV-XOR / INV-CLEAN: lifecycle integration tests using
  the real production builder and two overlapping real Hotline clients
  (different handshake sub-versions and XOR/plaintext modes), `rstest`
  parameterization, and bounded socket helpers; use
  `wireframe_testing::spawn_wireframe_server_on` for focused lifecycle tests
  and raw Hotline framing. Negative controls: missing state fixture, preempted
  setup, intentional close/abort, receiver mismatch.
- INV-ASM: `rstest` boundary tests (exact limit, one over, oversized,
  malformed declared lengths, concurrent second partial, expired partial,
  abandoned/released charge, duplicate first frame and body-length mismatch
  retention) plus direct `MessageAssemblyState` accounting checks; compare
  against an independent arithmetic oracle for cap and 64-byte entry charge.
  Added `proptest` sequences
  (`budget_charge_sequences_match_live_partial_model` in
  `src/server/wireframe/budget_properties.rs` with its step model in
  `budget_sequence_model.rs`) for generated first/continuation/expiry steps
  against an independent live-partial model, and aggregate arithmetic properties
  (`aggregate_admission_matches_header_body_entry_arithmetic` and
  `production_budget_boundary_arithmetic_matches_protocol_oracle` in
  `budget_arithmetic_properties.rs`). These are sampled bounded checks, with
  sizes `0..=MAX_MESSAGE+1` including the exact boundary, not exhaustive
  proofs. Negative controls mutate `explicit_memory_budgets`,
  `HOTLINE_LOGICAL_MESSAGE_BYTES` and `explicit_message_assembly_config` (max
  message size) and must fail the focused budget tests; the mutation runs and
  their logs are recorded in Decision log D16 and Artefacts and notes. No Kani
  mutation run is claimed.
- INV-CLEAN: the cleanup property test
  (`cleanup_after_any_sequence_emits_one_teardown_per_build`) generates
  pre-cleanup step histories and normal/drop/panic-unwinding paths, asserting
  bridge, session and presence release exactly once, one disconnect
  notification and one teardown info event. The removed `ContextRegistry` Loom
  model has no shared-kernel equivalent under `ConnectionState`, so real socket
  lifecycle suites, RAII inspection and the property test carry the obligation;
  that limitation is recorded in `docs/verification-strategy.md`.
- INV-READY: existing SQLite audit/bind ordering test plus preparation/startup
  failure test with a pre-bound listener/readiness receiver; shutdown test
  asserting bounded drain and terminal error classification. Negative control:
  inject failure before bind/prepare and assert no readiness/acceptance.
- Focused tests and full gates run sequentially on the candidate worktree;
  `make check-fmt`, `make lint`, `make test` (SQLite/PostgreSQL/wireframe-only
  and documentation lanes), `make test-rstest-bdd-ui`, `make markdownlint`,
  `make spelling` and `make nixie` when diagrams change. Record actual logs and
  pass/fail evidence in this plan. Existing Kani harnesses provide bounded
  assurance for framing, XOR and compatibility-policy predicates (five framing
  harnesses in `src/transaction/reader/kani.rs`, `src/wireframe/codec/kani.rs`
  and `src/header_util/kani.rs`; six compatibility/policy harnesses in
  `src/wireframe/compat/kani.rs` and `src/wireframe/compat_policy/kani.rs`).
  They compare independent protocol literals/complements and bounded slice
  witnesses, cover the reader's 64-byte limit and one-over case, 64 KiB
  fragments through two physical fragments, 4-byte field witnesses and symbolic
  slices 0..=8 bytes, but exclude the reply-header payload overflow and codec
  wrap/encode; independent predicates are assertions, not recorded mutation
  tests. The compile-time oracle equality assertions now live in
  `src/transaction/oracle_assertions.rs`, included by `src/transaction/mod.rs`
  outside `#[cfg(kani)]`, so every ordinary build rejects drift from the 1 MiB
  and 32 KiB literals; two negative-control mutations and the trybuild
  compile-fail fixtures confirm that rejection, and `HotlineFrameEncoder` unit
  tests pin the fail-closed rejections and `HotlineCodec` parity. They do not
  prove Tokio concurrency or the full lifecycle, and the hosted Loom check
  compiles and lints the models rather than exploring interleavings. The
  lifecycle relies on real-socket, unit and abort tests plus RAII inspection;
  no complete formal lifecycle proof is claimed.

### Suggested BDD features

Existing features under `tests/features/` (`wireframe_handshake.feature`,
`wireframe_xor_compat.feature`, `wireframe_presence.feature`,
`outbound_messaging.feature`) already cover user-visible handshake, XOR,
presence and push behaviour. Add focused Rust integration scenarios rather than
a new BDD framework; if a scenario is added to a feature, keep it synchronized
with the runner and bounded deadlines.

## Plan of work

### EP-M1 dependency bump and compile-level API migration

Update `Cargo.toml` to `wireframe = "0.4.0-alpha2"` and add
`wireframe_testing = "0.4.0-alpha2"` to dev-dependencies. Regenerate
`Cargo.lock` using the shared Cargo cache (no isolated cache), then verify
`cargo metadata --locked --format-version 1` and
`cargo tree --locked -i wireframe` show one version `0.4.0-alpha2` for both
crates. Fix compile breakage in handler aliases,
`Service::call(&self, ServiceRequest<'_>)`, `ConnectionContext::default()`,
removed `app_data`/extractors, `ProtocolHooks` and `ConnectionError`/`Response`
matches, `MessageAssembler` borrows and `PushError` variants. Keep tests
compiling as early feedback; do not retain obsolete task-local handoff on the
production path.

### EP-M2 immutable app and connection-owned state

Create a narrow shared builder seam (`src/server/wireframe/builder.rs`) that
builds one `HotlineApp` from the shared pool, Argon2, presence and outbound
bridge and returns an unbound `WireframeServer` with preamble/handshake hooks,
preserving audit-before-bind and readiness announcement ordering in the daemon.
Implement `on_connection_setup(ConnectionView<'static>)` for each connection:
validate `HotlinePreamble`, `peer_addr`, `connection_id`; create
connection-owned session (`Sync` mutex), XOR/client compatibility, routing
peer/outbound identity and RAII registration guard; register the receiver's
compatibility state in the app-owned bridge keyed by `ConnectionId`; reject
missing/invalid setup so no handler dispatch or domain registration occurs.
Adapt `TransactionMiddleware` to read only from
`req.connection().state::<...>()`, with shared router and pool; preserve #250
peer in command and error contexts. Register teardown to release state and make
cleanup idempotent, including preemption/drop guards. Remove
`take_current_context`/task-local registry from production and obsolete
helpers/tests once migrated.

### EP-M3 outbound frames and protocol hook

Adapt `HotlineProtocol` to alpha2 `WireframeProtocol`: use `SessionRegistry` and
`ConnectionId` from app/protocol setup, map to `OutboundConnectionId`, and
implement one consistent adapter encoder/decoder path. Ensure `before_send`
receives the exact wire frame on handler replies and queued pushes after codec
wrapping, looks up the receiver's compatibility state through the weak bridge,
and applies XOR once; preserve envelope/header correlation and physical/logical
limits. Map `PushError::{Closed, QueueFull, RateLimited, FrameTooLarge}`
distinctly into domain errors, handle a full setup lane immediately, and make
disconnect fan-out/removal at most once with no strong cycles or locks held
across awaits. Add real-socket tests for replies, directed pushes, broadcasts,
301/302 presence and XOR/plaintext bytes.

### EP-M4 assembly and budgets

Configure `HotlineMessageAssembler` with an explicit `MessageAssemblyConfig`
(`HOTLINE_LOGICAL_MESSAGE_BYTES`, `IO_TIMEOUT`, `max_concurrent_assemblies(1)`)
in one call; keep fragmentation disabled and codec wire limits unchanged.
Recalculate `bytes_per_connection` and `bytes_in_flight` using checked addition
of `MESSAGE_ASSEMBLY_ENTRY_OVERHEAD_BYTES` so one exact-limit logical request
fits while per-message cap remains unchanged. Add unit/boundary tests for
exact-fit, one-over, declared lengths, excess/concurrent/abandoned partials,
expiry, release of charges, and malformed/oversized frames; distinguish codec
framing, envelope/push limits and retained partial charges.

### EP-M5 focused verification, documentation and delivery

Use `wireframe_testing::spawn_wireframe_server_on` / `RunningWireframeServer`
in focused migration tests against the same production builder on SQLite and
PostgreSQL, covering two overlapping clients and
lifecycle/failure/preemption/abort paths; keep subprocess tests for process
contracts. Refresh `docs/wireframe-users-guide.md` and add a
`docs/wireframe-v0-3-0-to-v0-4-0-alpha2-migration-guide.md` with upstream
provenance (tag commit, crates.io versions) and local adaptations; update
`docs/CONTENTS.md`, `docs/design.md` architecture/state/budget evidence and
`docs/roadmap.md` evidence; record coordination with 768/401/843/904/777/781.
Run the full gates sequentially (via `scrutineer` per repository policy),
commit checkpoints with `[skip ci]` and milestone commits without it, push via
SSH clean environment, create draft PR titled with `(#767)`, `Closes #767` and
`## References` containing the Lody session link, run
`coderabbit review --agent` after milestones, and merge via `$pr-babysitting`
once equilibrium is reached.

## Milestones and plateaus

`EP-M1` dependency/compile plateau:

- Requirements: REQ-DEP, compile portions of REQ-A/B/C/E.
- Acceptance: locked metadata/tree shows both crates alpha2 and `cargo check`
  succeeds for SQLite and wireframe-only feature sets after API adaptation.
- Recovery: revert manifest/lock/compile edits; no wire/runtime change yet.
- Compatibility decision: none (internal dependency migration; no external
  compatibility layer).

`EP-M2` lifecycle plateau:

- Requirements: REQ-A/B/D/F.
- Acceptance: focused production-builder lifecycle tests pass; missing state
  fails closed; startup failure never announces readiness; no task-local
  handshake context remains in production.
- Recovery: revert to EP-M1 commit and restore old adapter temporarily only as
  a local branch checkpoint (not merged compatibility theatre).
- Remaining gap: outbound framing and assembly budget changes.

`EP-M3` outbound plateau:

- Requirements: REQ-C (and REQ-B peer propagation).
- Acceptance: real two-client socket tests verify replies, pushes,
  broadcasts, disconnect fan-out, distinct XOR/plaintext bytes and error
  mapping.
- Remaining gap: assembly budgets and docs.

`EP-M4` assembly plateau:

- Requirements: REQ-E.
- Acceptance: exact-limit and one-over/expiry/concurrency/charge-release tests
  pass; no Hotline wire limit widened.

`EP-M5` closure plateau:

- Requirements: REQ-G/REQ-DOC and delivery instructions.
- Acceptance: documented provenance, refreshed guide/index/design/roadmap,
  focused SQLite/PostgreSQL and full gates pass; PR reviewed and merged.

## Concrete steps

Working directory: repository worktree root.

```sh
# EP-M1 (apply any needed Cargo.toml then regenerate resolution without --locked)
cargo update -p wireframe --precise 0.4.0-alpha2
cargo fetch --locked
cargo metadata --locked --format-version 1 > /tmp/metadata.json
cargo tree --locked -i wireframe
cargo check --offline --locked --features "sqlite test-support"
cargo check --offline --locked --no-default-features --features "sqlite toml test-support"

# EP-M2-E4 focused tests (examples; use nextest when available)
cargo test --offline --locked --features "sqlite test-support" --test wireframe_handshake_metadata
cargo test --offline --locked --features "sqlite test-support" --test wireframe_memory_budgets
cargo test --offline --locked --features "sqlite test-support" --test wireframe_xor_compat
cargo test --offline --locked --features "sqlite test-support" --test wireframe_transaction

# EP-M5 gates (sequential; delegate to scrutineer or tee with pipefail)
set -o pipefail
make check-fmt
make lint
make test
make test-rstest-bdd-ui
make markdownlint
make nixie
make spelling
```

Record gate logs under `/tmp/` using the branch name; update this section with
actual commands and results as work proceeds.

## Validation and acceptance

Done means: locked builds resolve exactly `wireframe 0.4.0-alpha2` and
`wireframe_testing 0.4.0-alpha2`; production uses one immutable prepared graph
and no ambient handshake context; two real overlapping Hotline clients exercise
the same graph with distinct peers/IDs/sessions/XOR state and presence
broadcasts; lifecycle tests cover invalid/unsupported/stalled/aborted
preambles, failed callback, pipelined request, missing state, full setup queue,
normal/error/panic cleanup and preempted/aborted setup; no stale metadata,
presence or outbound entries remain; startup failure cannot announce readiness;
exact-limit assembly succeeds with 64-byte entry charge and all
rejection/expiry/release cases pass; docs/index/design/roadmap updated with
provenance and evidence links; and full repository gates plus focused
SQLite/PostgreSQL tests pass with recorded logs.

## Idempotence and recovery

Dependency changes that need a new resolution are applied with
`cargo update ...` (without `--locked`); validation and test commands then run
with `--locked`; never edit `Cargo.lock` by hand. Focused tests use ephemeral
loopback ports and bounded waits, and restore fixture resources. If a gate
fails, keep the candidate commit, read the captured log, apply a focused fix,
and rerun only after the fix (avoid cold builds and online installs). Temporary
faults in budget/lifecycle tests must be reverted before any commit.

## Artefacts and notes

Reconnaissance facts and exact alpha2 source paths are recorded in the
Surprises & discoveries section. Add red/green transcripts and gate log paths
here as milestones complete.

Focused lifecycle and budget logs:

```plaintext
/tmp/test-issue767-focused-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2.out
/tmp/test-issue767-focused-lib-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2.out
/tmp/test-issue767-lifecycle-life-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2.out
/tmp/focused-lifecycle-production-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2.out
```

Post-assessment focused repair logs:

```plaintext
/tmp/check-767-focus-6.out
/tmp/test-767-context-8.out
/tmp/test-767-budget-properties.out
/tmp/test-767-budget-tests.out
/tmp/test-767-budget-arith.out
/tmp/test-767-handshake.out
/tmp/test-767-routes-fail.out
```

Full-gate logs from the final pre-repair candidate (`61a167e` tree, identical to
`5c417a04`) use the template
`/tmp/<gate>-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2-2.out` for
`check-fmt`, `markdownlint`, `nixie`, `interrogate`, `lint-sqlite`,
`lint-postgres`, `lint-wireframe-only`, `test-sqlite`, `test-wireframe-only`,
`test-postgres`, `test-rstest-bdd-ui`, `test-verification`, `test-fuzz-harness`,
`test-concurrency`, `test-members`, `test-doc`, `check-loom`, `test-loom`,
`test-loom-runner`, `check-locked`, `test-workflow-contracts`,
`test-spelling-gate`, `audit` and `kani`. Post-repair full gates must be rerun
under a fresh suffix before publication.

Budget mutation control logs:

```plaintext
/tmp/budget-mutation-aggregate-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2.out
/tmp/budget-mutation-max-size-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2.out
/tmp/budget-mutation-logical-cap-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2.out
```

Hardened Kani logs (11 harnesses verified):

```plaintext
/tmp/kani-mxd-hardened-final.out
/tmp/kani-hardened-single.out
/tmp/kani-hardened-xor-name.out
/tmp/kani-hardened-xor-numeric.out
/tmp/kani-hardened-xor-four.out
/tmp/kani-hardened-codec.out
/tmp/kani-hardened-reader-policy-other.out
```

Abort lifecycle logs:

```plaintext
/tmp/test-issue767-abort-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2.out
/tmp/test-pg-focused-issue767.out
```

Formal-review repair (D27) focused logs:

```plaintext
/tmp/clippy-pr911-encoder-oracle.out
/tmp/nextest-pr911-encoder-oracle.out
/tmp/oracle-mutation-frame-data-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2.out
/tmp/oracle-mutation-payload-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2.out
```

Gate-18 rerun logs follow the `<gate>` template above with an `-18` suffix.

Second formal-review repair (D28) focused logs:

```plaintext
/tmp/test-protocol-r2.out
/tmp/test-protocol-r2b-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2.out
/tmp/test-protocol-r2c-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2.out
/tmp/ui-r2-warm.out
/tmp/test-rstest-bdd-ui-issue-767-migrate-from-wireframe-v0-3-0-to-v0-4-0-alpha2-r2.out
```

Gate-19 rerun logs follow the `<gate>` template above with a `-19` suffix.

## Interfaces and dependencies

Authorized dependencies: `wireframe = "0.4.0-alpha2"` in `mxd/Cargo.toml`,
`wireframe_testing = "0.4.0-alpha2"` in dev-dependencies, and (by the
CodeRabbit observability repair recorded as D24) `metrics = "0.24.2"` in
`mxd/Cargo.toml` for adapter counters through the `metrics` facade. No other
new dependency is authorized. Internally, `HotlineApp` becomes a
`WireframeApp<BincodeSerializer, ConnectionSetupState, Envelope,
HotlineFrameCodec>`-shaped
app (exact state type named in implementation), with connection state value
structured to expose `ConnectionView::state::<...>()`. The protocol bridge is
owned by the adapter and keyed by `wireframe::session::ConnectionId`; domain
outbound identity remains `OutboundConnectionId`. `MessageAssemblyConfig` and
budget constructors are configured in `src/server/wireframe/builder.rs` (or the
existing budgets module if kept). Reuse existing `HotlineCodec`,
`HotlineTransaction`, `XorCompatibility`, `ClientCompatibility`,
`PresenceRegistry`, `WireframeRouter`, and `OutboundMessaging`; do not
duplicate the production route graph or create a second session registry.

## Revision note

- 2026-12-28: Initial ExecPlan drafted from alpha2 source/docs and baseline
  reconnaissance; implementation not yet started.
- 2026-12-29: Corrected the upstream tag commit to
  `109b9b67c69c6325fba743959c817e5c0c8bdd52`, recorded EP-M1..M4 implementation
  progress, and logged decisions D10-D12 for fail-closed invalid setup,
  at-most-once RAII cleanup and best-effort broadcast.
- 2026-12-30: Updated living progress with passing `sqlite test-support`
  compile/library/focused evidence (499 lib tests, outbound/handshake/budget/
  presence suites), corrected stale budget-test paths, approved D13 file
  tolerance for the mandatory migration guide and focused fixtures, and
  recorded D14 fail-fast disconnect/broadcast fan-out for bounded teardown.
- 2026-12-30: Reconciled D7/D11/risk wording with the implemented synchronous
  at-most-once cleanup and D14 fan-out; recorded the current 200-test
  `wireframe::` library run and clean formatting check. Remaining work is
  focused production-builder socket/lifecycle verification, documentation
  refresh, and gate/delivery closure.
- 2026-12-30: Added the focused production-builder lifecycle suites using the
  alpha2 `wireframe_testing` harness and test-support observation hooks
  (`build_observed_server_with_options`, setup records, teardown hook and panic
  injection). Verified two overlapping plaintext/XOR clients over one shared
  application, failed/stalled/aborted/invalid preambles, failed success
  callback, pipelined first request, invalid-state fail-closed, full setup
  queue refusal, setup preemption, bounded idle shutdown, malformed-frame
  processing-error teardown, caught handler panic teardown ordering and
  exact-limit fragmented assembly; updated the users guide, design/developer
  guides, roadmap and added the v0.3.0 to v0.4.0-alpha2 migration guide with
  provenance. Focused lifecycle/budget (14 tests) and context/outbound (14
  tests) runs pass under `sqlite test-support`; formatting and all-test
  compilation pass. D13 breach is recorded as D15. Full repository gates and
  PostgreSQL runs remain.
- 2026-12-30: Refreshed the alpha2 users guide against upstream source
  (`PreparedApp`, `ConnectionView`, `from_fn_boxed`, `MessageAssemblyConfig`,
  `wireframe_testing` harness, codec/fixture renames), corrected design and
  developer guide snippets, added
  `tests/wireframe_production_lifecycle_abort.rs` for runtime-drop RAII
  cleanup, updated roadmap evidence and D15 statistics, and recorded passing
  full SQLite/PostgreSQL/wireframe-only, Markdown, spelling, nixie, lint, Loom,
  UI, verification, fuzz, member and doctest gates. Delivery (commit, push,
  draft PR, review, merge and PR 401 blocker 5) follows.
- 2026-12-30: Post-delivery CI/review repair: added recursion limit for Kani,
  removed `FieldId::Name` from XOR handling with SynHX-plaintext regression
  coverage, and applied CodeRabbit and CodeScene fixes (documented
  helpers/modules, strict closure assertions, docs wording and examples).
  Rebased onto `origin/main` (`4f6be42`), dropping duplicate workflow and
  lockfile changes now supplied by PR #909. Local Kani (9 harnesses), lint,
  formatting, documentation, workflow-contract, SQLite/PostgreSQL/
  wireframe-only, Loom and metadata gates pass after the rebase; the repair
  commit is complete and ready for publication.
- 2026-12-30: Post-assessment repair: added the independent budget oracle and
  three mutation controls, the unmodified production-builder two-client test,
  hardened Kani harnesses (11 verified; independent literals/complements,
  contiguous offsets, field-selection witnesses, documented bounds), corrected
  roadmap 1.7.2 ownership to #843, split coordination dispositions for
  #324/#768/#806/#843/#904/#401, and added the Outcomes & retrospective
  section. PR 401 document/description were updated; final sequential gates,
  publication, renewed assessments and merge remain.

Revision note (2026-12-30): this revision added the independent budget oracle
and mutation controls, unmodified production-builder two-client coverage,
hardened Kani assertions and documented bounds, coordination dispositions, and
the Outcomes & retrospective section, and updated PR 401 blocker 5. Final
sequential gates, publication, renewed assessments and merge remain.

- 2026-12-30: Applied the CodeRabbit and proof-assessment repairs: expanded
  module docs, developer/design/ADR/users/migration documentation, structured
  setup/teardown/fail-closed/unmapped-decode logs, budget sequence and
  aggregate arithmetic `proptest` suites, the at-most-once cleanup property,
  corrected the verification-strategy framing/compatibility harness inventory
  and Loom limitation, updated D15 counts to 73 files / 4,986 code lines / 669
  documentation lines, and recorded D22 (observability) and D23 (sampled
  properties and Loom gap). Focused repair checks pass; full gates,
  publication, renewed assessments, #843 handoff, #324/#806 assessment and PR
  911 merge remain.
- 2026-12-30: Final candidate cleanup: split the budget sequence model into
  `src/server/wireframe/budget_properties.rs` and
  `src/server/wireframe/budget_sequence_model.rs` to keep every file below 400
  lines, simplified the sequence update predicates for Whitaker, updated the
  verification-strategy path, added the #843 handoff comment and refreshed the
  design guide's server-hook wording. D13/D15/Progress counts are 74 files,
  5,342 code lines, 708 documentation lines and 58 configuration lines; full
  gates, publication, renewed assessments and merge remain.
- (2026-12-31) CodeScene advisory repair: extracted predicates and update
  helpers from `first_outcome`/`continuation_outcome` in
  `src/server/wireframe/budget_sequence_model.rs`, deduplicated the event
  selectors in `src/wireframe/context_tests.rs`, split the cleanup accounting in
  `src/wireframe/context_cleanup_tests.rs`, and split the fail-closed
  diagnostic assertions in `src/wireframe/routes/tests/fail_closed_logging.rs`;
  then grouped cleanup-test inputs into typed structures so the advisory
  duplication and primitive-obsession gates pass. Behaviour is unchanged;
  focused tests and lint gates were rerun, followed by the full 24-gate run on
  `c684107` (`-12.out` logs). The gate-13 rerun on the cleanup-repaired tree
  passed all 24 gates; final counts against `766f1a7` are 74 files, 5,342 net
  code lines (churn 9,318), 708 documentation lines (churn 2,200), 58
  configuration lines (churn 288) and 74 non-ExecPlan files.
- (2026-12-31) Proof-assessment repair: the cleanup order property
  (`src/wireframe/context_cleanup_tests.rs`) now executes each generated
  `Cleanup`, `Fail` and `Drop` step against `ConnectionState` in sequence,
  releases registrations at the first terminal drop and asserts the post-step
  state and teardown outcome; the generated steps now drive the test instead of
  only checking liveness. The panic-unwinding branch keeps the state alive
  through the synthetic panic so unwinding drops it, and per-step assertions
  check that the recipient receives one 302 only after release. Final D13/D15
  counts are 74 files, 5,342 net code lines (churn 9,318), 708 documentation
  lines and 58 configuration lines, measured against `766f1a7`.
- (2026-12-31) Gate-13 evidence: the full 24-gate rerun on `7051779` passed
  (`-13.out` logs), superseding the `-12.out` evidence taken before the
  cleanup-property repair. D15 remains a recorded tolerance breach awaiting
  reviewer acceptance.
- (2026-12-31) Final assessment and D15 disposition: the reviewer accepted the
  recorded D15 tolerance breach on `e6df762` (plan blob
  `bd0c1586e36b79758c934e20546c41edc886893b`, assessment comment 8263705958,
  not a GitHub approval). Corrected the configuration churn to 288 (and the
  pre-repair code churn to 7,557) and marked the D13 tolerance-breach progress
  item accepted; PR 911 merge remains the only delivery step.
- (2027-01-01) Gate-14 evidence: the full 24-gate rerun on the rebased
  `fe10dff` passed (`-14.out` logs), with test-sqlite at 700 passed, 3 skipped,
  test-wireframe-only at 673 passed, 3 skipped, and test-postgres at 615 mxd +
  58 test-util passed, 3 skipped. This supersedes the `-13.out` evidence taken
  before the rebase onto `43b9a15`.
- (2026-12-31) Rebased onto `origin/main` at `43b9a15` (PR #907 `diesel-cte-ext`
  0.4.0-beta1 adoption and PR #913) to clear the `Cargo.lock` conflict. The
  lockfile conflict was resolved from the new main side and `wireframe` updated
  offline to the locked alpha2 pair; `cargo metadata --locked` and the focused
  `wireframe::context::tests` suite (7 passed) pass on the rebased tree. Counts
  against `43b9a15` are 74 files, 5,342 code lines (churn 9,318), 708
  documentation lines (churn 2,200) and 58 configuration lines (churn 304); the
  full gate rerun on the rebased tree is required before merge.

- (2027-01-01) CodeRabbit observability repair: declared `metrics = "0.24.2"`
  directly (D24) and added bounded adapter counters
  `mxd_outbound_push_refusals_total{error}` and
  `mxd_route_fail_closed_total{error_category}`, warning logs for refused
  pushes and fail-closed routing, and their tests/helpers; amended D22 and
  updated the users, Wireframe and migration guides and the design
  observability caveat. Counts against `43b9a15` are now 79 files, 5,955 code
  lines, 804 documentation lines and 60 configuration lines. The full gate-15
  rerun passed all 24 gates (Artefacts and notes `<gate>` template, `-15`
  suffix): test-sqlite 707 passed/3 skipped, test-wireframe-only 680/3,
  test-postgres 622 mxd + 58 test-util/3, test-doc 14 passed/10 ignored, Kani
  11 harnesses verified, and markdownlint 91 files with 0 issues. Publication,
  review responses, renewed assessments and merge remain.

- (2027-01-01) CodeScene test refactor: the hosted CodeScene review on
  `8823d6b` failed `CODE_HEALTH` on `src/wireframe/outbound_telemetry_tests.rs`
  (duplication and a large method). Merged the two missing-target tests into a
  single parameterized `rstest` and extracted shared refusal helpers, raising
  the file score to 10.00 with 326 lines and no lost coverage. Counts against
  `43b9a15` are now 79 files, 5,964 code lines (churn 9,948), 804 documentation
  lines and 60 configuration lines. The full gate-16 rerun passed all 24 gates
  (Artefacts and notes `<gate>` template, `-16` suffix): test-sqlite 707
  passed/3 skipped, test-wireframe-only 680/3, test-postgres 622 mxd + 58
  test-util/3, test-doc 14 passed/10 ignored, Kani 11 harnesses verified, and
  markdownlint 0 issues. Publication, review responses, renewed assessments and
  merge remain.

- (2027-01-01) CodeRabbit inline-confirmation follow-up: the first confirmation
  reply accepted the `VersionedMessage` tag and Kani diagnostic fixes and left
  the `docs/CONTENTS.md` Markdown thread partly fixed because several ExecPlan
  prose lines still embedded long `/tmp` log paths (99-103 columns). Reworded
  those prose references to point at the existing Artefacts and notes fenced
  blocks and re-wrapped the remaining overlong prose lines so every non-code
  ExecPlan line fits 80 columns; `make check-fmt` and `make markdownlint` pass
  with 0 issues in 91 files. No behaviour changed.

- (2027-01-01) CodeRabbit Developer Documentation repair: the pre-merge
  Developer Documentation warning on `55ddb95` (stale Rust 1.94 floor in
  `docs/developers-guide.md`, absent `metrics`/counter documentation, and
  `ConnectionRegistries` missing from the adapter section) is addressed in D25.
  `docs/developers-guide.md` now states the real 1.95 compilation floor (both
  alpha2 crates declare `rust-version = "1.95"`) with its verification
  commands, explains the lower `clippy.toml` `msrv` suggestion floor, adds an
  "Adapter telemetry" subsection for `metrics = "0.24.2"` and the two bounded
  counters and warning events (inert without operator configuration, linking
  the users' guide), names `ConnectionRegistries` in the adapter connection
  state section, and corrects the build-standard bullet that referred to a
  removed CI compatibility step. The migration guide states the 1.95
  requirement and verification command explicitly. Documentation only:
  `make check-fmt`, `make markdownlint` (0 issues in 91 files) and `make nixie`
  pass; counts grow by the documentation lines only.

- (2027-01-01) CodeRabbit review repair on `6c19727`: six inline findings are
  addressed in D26. The users and migration guides now state that an expired
  fragment is released without closing the connection and only a later fragment
  of the expired request closes it, and give the aggregate budget as 1,048,596
  bytes plus 64 bytes per active partial; the Wireframe guide uses neutral
  wording at the `Ping` boundary; the telemetry description uses `concat!()`;
  and the helper doc-example assertions carry custom diagnostic messages.
  `make check-fmt`, `make markdownlint` (0 issues in 91 files) and
  `cargo check --offline --locked --features "sqlite test-support" --lib` pass;
  the full gate-17 rerun and push follow.

- (2027-01-01) Refresh current statistics after review-documentation repairs:
  against `43b9a15` the non-ExecPlan diff is 79 files with 5,972 net code lines
  (churn 9,956), 859 net documentation lines (churn 2,405) and 60 net
  configuration lines (churn 306). The Tolerances, D13 breach and gate-16
  progress passages now carry these totals; the full gate-17 rerun on the final
  tree follows.
- (2027-01-01) Correct the churn classification of the `Makefile` hunk: the
  plan's rule counts executable build logic as code, and the independent
  recount used in the review also leaves `Makefile` out of configuration. The
  current totals against `43b9a15` are therefore 5,972 net code lines (churn
  9,956) and 60 net configuration lines (churn 306); net line counts and the
  documentation totals are unchanged. The D13 breach, the gate-16 progress
  summary and the statistics revision note now carry the corrected churn
  figures, and the earlier historical entries remain as recorded for their own
  revisions.

- (2027-01-01) Record the full gate-17 rerun on the final tree `f42e896`: all
  24 local gates passed, including 707 SQLite tests, 680 wireframe-only tests,
  622 mxd plus 58 test-util PostgreSQL tests, 16 rstest-bdd UI tests, 69
  verification tests, 8 fuzz-harness tests, 5 concurrency tests plus 3
  doctests, 28 member tests, 14 doctests, 4 Loom models, 18 Loom-runner tests,
  14 spelling-gate tests, 436 workflow-contract tests, 11 Kani harnesses with 0
  failures, 100.0% interrogate coverage and 0 markdownlint issues in 91 files.
  The audit gate audited the root manifest (11 allowed warnings, no
  vulnerability failure) and again probed the ignored local `.kani-snapshots`
  cache, reporting the unrelated nested-store failure that the Makefile's
  trailing summary keeps at exit 0. The first gate-17 invocation was
  interrupted during `test-rstest-bdd-ui`; the resumed invocation skipped the
  passed gates and completed through `kani`. Status and Progress now carry the
  result; review publication, renewed assessments and merge remain.

- (2027-01-01) D15 current-totals reconciliation: the review reconciliation
  reply on `2445255` confirmed the scoped code, documentation, telemetry and
  pre-merge findings and the current totals (79 files, 5,972 net code lines
  with churn 9,956, 859 net documentation lines with churn 2,405, 60 net
  configuration lines with churn 306), but noted that the D15 decision still
  described the older 74-file totals as the actual change against current
  `43b9a15`. D15 now separates the historical `766f1a7` breach and its
  `e6df762` acceptance from the current totals against `43b9a15`, scopes the
  acceptance to the assessed revision, and discloses the expanded totals for
  reconciliation.

- (2027-01-01) Follow-up assessment corrections: the ExecPlan follow-up reply
  on `e164426` accepted both the expanded D15 breach at the current totals and
  the D24 dependency deviation (assessment comment 8285502303, not a GitHub
  approval) and noted two documentation inaccuracies. D13 now attributes the 58
  net configuration lines (churn 304) to the rebase and the current 60 net
  lines (churn 306) to the later observability and review-documentation
  repairs. D24 distinguishes the `metrics = "0.24.2"` manifest requirement from
  the locked `0.24.6` version already present in `Cargo.lock` and records the
  reviewer's acceptance. D15 records the acceptance of the expanded breach.

- (2027-01-01) Publication and assessment record: the review index (comment
  8285182660), top-level reconciliation (comment 8285187587) and the renewed
  ExecPlan (reply 8285703647), original-issue (reply 8285782201) and proof
  (reply 8285731498) assessments are recorded in Progress. The ExecPlan
  follow-up accepted the expanded D15 breach and the D24 deviation (comment
  8285502303, not a GitHub approval). The direct root `Cargo.lock` audit
  evidence and the hosted CI runs on `6576bd4` are recorded. CodeRabbit formal
  review resume is queued through `comenq`; merge follows its outcome.

- (2027-01-01) Formal-review repair D27: CodeRabbit review `6584842394` on
  `de5e845` requested changes. D27 records the direct `HotlineFrameEncoder`
  tests in `src/wireframe/codec/frame_tests.rs`, the move of the oracle
  literals and compile-time equality assertions from `#[cfg(kani)]` to a
  normal-build `const _` block in `src/transaction/mod.rs` with two
  negative-control mutation logs, and the trybuild non-applicability rationale
  (the `test-support` gate is exercised by
  `required-features = ["test-support"]` integration targets; the oracle checks
  now run in ordinary builds). The developers' guide and verification strategy
  describe both changes. Status, Progress, Tolerances, D13/D15 and D27 carry
  the then-current 80-file totals (6,050 net code lines with churn 10,056, 885
  documentation lines with churn 2,435, 60 configuration lines with churn 306);
  the second repair, its CodeScene duplication refactor and the protocol
  context test module split raise them to 89 files, 6,388 net code lines (churn
  10,448), 908 documentation lines (churn 2,466) and 60 configuration lines
  (churn 306). Full gates and hosted CI are rerun on the repair commit before
  the reconciliation reply.

- (2027-01-01) Record the full gate-18 rerun on the repair tree `9c77ed6`: all
  24 local gates passed, including 710 SQLite tests, 683 wireframe-only tests,
  625 mxd plus 58 test-util PostgreSQL tests, 16 rstest-bdd UI tests, 69
  verification tests, 8 fuzz-harness tests, 5 concurrency tests plus 3
  doctests, 28 member tests, 14 doctests, 4 Loom models, 18 Loom-runner tests,
  14 spelling-gate tests, 436 workflow-contract tests, 11 Kani harnesses with 0
  failures, 100.0% interrogate coverage and 0 markdownlint issues in 91 files.
  The audit gate audited the root manifest (11 allowed warnings, no
  vulnerability failure) and again probed the ignored local `.kani-snapshots`
  cache, reporting the unrelated nested-store failure that the Makefile's
  trailing summary keeps at exit 0. The first gate-18 invocation was stopped by
  the background-task time limit after the first 14 gates; the resumed
  invocation skipped the passed gates and completed through `kani`. Status and
  Progress now carry the result; push, hosted CI on the repair head, the
  reconciliation reply, renewed candidate-bound assessments and merge remain.

- 2027-01-02: Second formal-review repair (D28): added the
  `src/wireframe/protocol_tests.rs` unit suite with a captured server-published
  `ConnectionContext` to exercise the `before_send` lookup-miss, removed-entry,
  live-state and `encode_payload` branches; moved the oracle assertion block to
  `src/transaction/oracle_assertions.rs` shared with three trybuild fixtures
  and their recorded `.stderr` snapshots; rewrote the compile-time contract
  sections of the developers' guide and verification strategy; updated the
  totals to 89 files, 6,388 net code lines (churn 10,448) and 908 documentation
  lines (churn 2,466) with 60 configuration lines. The CodeScene duplication
  refactor `afb0733` and the Whitaker module-size split `687c9c5` followed
  `de4fef3`, bringing the local `cs check` score of
  `src/wireframe/protocol_tests.rs` and
  `src/wireframe/protocol_context_tests.rs` to 10.00. Status and Progress now
  point at D28, with gate-19, hosted CI, reconciliation and renewed
  candidate-bound assessments pending.

- 2027-01-02: Recorded the gate-19 full 24-gate rerun on the D28 repair tree
  `f897b29` (all 24 pass, `-19.out` logs) and the CodeScene duplication refactor
  `afb0733` and Whitaker module-size split `687c9c5` that preceded it. Status
  now points at `de4fef3`/`f897b29`; hosted CI on the repair head,
  reconciliation, renewed candidate-bound assessments and merge remain.

- 2027-01-02: Recorded the review `6586199618` reconciliation (comment
  8297893142, CodeRabbit reply 8297918407 confirming all three findings
  resolved), the review index comment `8285182660` patched to `cfc1983`, the
  green hosted CI, Proofs, Loom check, TLA+ Verification, Release Dry Run and
  CodeQL runs on `cfc1983`, and the direct root `Cargo.lock` audit on the
  unchanged lockfile (596 crates, 11 allowed warnings, exit 0, log with the
  `-19b` suffix). Status and Progress now point at `cfc1983`; the renewed
  candidate-bound assessments and the formal CodeRabbit review after the paused
  state remain pending.
