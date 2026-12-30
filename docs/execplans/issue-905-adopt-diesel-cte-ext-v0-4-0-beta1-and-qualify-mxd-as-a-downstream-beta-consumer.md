# Adopt diesel-cte-ext v0.4.0-beta1 and qualify MXD as a downstream beta consumer (#905)

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS (implementation, baseline/static-linkage evidence, hosted
CI and the documentation repairs from reviews `6564284221`, `6564853400`,
`6565700226`, `6566032209` and `6566442994` are complete; hosted CI run
`52837367454` at `0607c0d` (base `766f1a7`) passed all jobs, including 822
SQLite and 794 PostgreSQL tests (the four skips per lane match main run
`52820610904` at `766f1a7`), including the two new
`cte_statement_cache_postgres` tests (`generate-coverage` steps
`provider=external`, matching the external-provider workflow contract; the
`setup-rust` notice reported `provider=github` for its own cache), and
CodeScene approved `0607c0d`. The preceding rebased-head runs `52835334937` at
`13e7efc`, `52831503576` at `939fe81` and `52825665953` at `d119bcd` (base
`766f1a7`) passed with the same 822/794 counts. Earlier runs `52818868284` at
`82a90a7` (base `4f6be42`), `52799708726` at `94c2213` and `52810265145` at
`a6e6919` recorded 812 SQLite and 784 PostgreSQL tests, and the earlier runs
listed in the Outcomes section recorded fewer still; CodeRabbit reviewed
`4fe25fa` with no actionable comments and all 14 pre-merge checks passing. The
branch was rebased onto `main` at `4f6be42` after PR #909 landed the
`tiny_http`/coverage-cache fixes, and then onto `766f1a7` after PR #908
(rstest-bdd v0.6.1, issue #904) landed. CodeRabbit reviewed `d119bcd` (review
`6565700226`, documentation findings addressed in `0028337` and `a73c899`),
`939fe81` (review `6566032209`, one minor inline finding repaired in `13e7efc`)
and `0607c0d` (review `6566442994`, 14/14 pre-merge checks passed, two minor
inline findings `5103039441` and `5103039452` repaired in `ef69638` and
confirmed in replies `5103084801` and `5103086152`); remaining gates are the
CodeRabbit review of this Revision 30 head, the renewed assessments of it,
approval and merge)

Branch:

```plaintext
issue-905-adopt-diesel-cte-ext-v0-4-0-beta1-and-qualify-mxd-as-a-downstream-beta-consumer
```

Roadmap item: none. Tracked by issue #905[^1].

No `PLANS.md` was found in the repository root.

## Purpose / big picture

The adoption baseline pinned `diesel-cte-ext` to the Git revision `1457bb19`
because the published `0.2.0` crate requires `diesel-async` 0.7 while the
baseline used 0.9; the candidate instead uses the published
`diesel-cte-ext = "=0.4.0-beta1"` release with `diesel-async` 0.10. The
published beta targets Diesel 2.4 and `diesel-async` 0.10, makes the `sqlite`
and `postgres` features independent, requires an explicit `async` feature, and
fixes prepared-statement cache identity for the `WithCte` query type. Adopting
it is a real downstream qualification, not only a version bump: MXD must
resolve the published crate without path or Git overrides, run its recursive
CTE paths on both SQLite and PostgreSQL, prove the prepared-statement fix
behaves correctly, assess the SQLite advisory exception in #709, and report
upstream defects with minimal reproducers if any are found.

Success is observable when the manifests and lockfile use the published beta
and a single coherent Diesel family; the locked feature matrices contain no
unintended duplicate Diesel packages or backend leakage; the existing SQLite,
PostgreSQL, wireframe-only, workspace-member, validator, migration, startup and
protocol paths still pass; the prepared-statement identity regression fails on
the old static-QueryId behaviour and passes on beta1, while compatibility tests
that preserve baseline behaviour pass on both revisions; `cargo audit` is rerun
and #709 is reconciled against the actually selected SQLite library; a concise
adoption report and hosted CI evidence exist; and a draft PR is reviewed and
merged.

## Constraints

- Replace the workspace Git pin with the exact registry requirement
  `diesel-cte-ext = "=0.4.0-beta1"`, retaining `default-features = false`. Keep
  explicit `async` and backend features at the call sites that need them. Do
  not use a caret-only `0.4` requirement, Git, path patches or a local
  substitute crate.
- Upgrade `diesel` to 2.4, `diesel-async` to 0.10 and `diesel_migrations` to
  2.4 coherently in the root manifest, `test-util/Cargo.toml`, `validator` and
  every other manifest that names them. Preserve feature isolation, the
  `sync-connection-wrapper` SQLite connection type, and the `bb8` pool.
- Keep `pgtestkit` at its existing `0.9.1` release unless the aligned graph
  proves it cannot coexist; if incompatible, raise a linked reproducible
  upstream issue rather than enabling an unintended Diesel backend.
- Do not change production behaviour except where required by the beta API or
  a confirmed correctness fix. Do not add mocks, skips or vacuous assertions.
- Keep all source files under 400 lines, use en-GB-oxendict spelling, begin
  every module with `//!` documentation, and add custom diagnostics to every
  assertion. Avoid `expect` in production and shared fixtures.
- Keep existing migrations, protocol behaviour, CLI contracts and historical
  ExecPlans unchanged. Do not retroactively edit completed plans.
- Preserve compiler admission (`RUSTC_WRAPPER`, `RUSTDOC` and the Make gate
  flags). Do not run duplicate full-suite builds on Rohga when hosted CI can
  provide qualification evidence.
- Keep the working tree on the task branch and commit checkpoint progress with
  `[skip ci]`; omit the marker only from the milestone commit that should run
  pull-request CI.
- Respect parallel work on #767 (Wireframe alpha adoption), #904 (rstest-bdd
  adoption) and PR #863 (the older released-pin change). Do not overwrite their
  uncommitted work; requalify if their changes land first.

## Tolerances (exception triggers)

- Blocker: stop if the published crate cannot resolve from crates.io with the
  exact beta requirement without a path, Git or local substitute.
- Dependency: stop if adoption requires a crate outside the named Diesel
  family upgrade, or if `pgtestkit` 0.9.1 conflicts with Diesel 2.4 in a way
  that cannot be resolved without an upstream change.
- Validation: stop if the same gate fails twice without new diagnostics.
- Correctness: stop if a real database path fails or changes observable rows,
  ordering, rollback or error semantics without an explained baseline/candidate
  cause.
- Upstream: stop and file or escalate a minimal reproducible issue if a
  confirmed `diesel-cte-ext` beta defect is found; do not hide it in MXD.
- Scope: stop if the change extends beyond dependency manifests, lockfiles,
  targeted CTE tests, audit configuration, documentation and the adoption
  report. Out-of-scope work (#768, #769, #401, #807) is not implemented here.
- Budget: use the repository file and lint limits; the ExecPlan itself is
  excluded from source-size and change budgets. Escalate if changes exceed
  roughly 500 code lines, 150 configuration lines or 350 documentation lines.

## Risks

- Risk: Diesel 2.4 changes query traits (`RunQueryDslSupport`), async error or
  transaction bounds, and `diesel-async` 0.10 connection APIs. Severity: high.
  Likelihood: medium. Mitigation: compile focused feature sets early, adjust
  only MXD-owned call sites, and run the existing daemon suites.
- Risk: SQLite feature unification is broader than one backend because of
  workspace test targets and dev-dependencies. Severity: medium. Likelihood:
  high. Mitigation: inspect both `cargo tree -e normal` and `-e all` per
  feature set, and distinguish workspace-wide unification from normal daemon
  edges.
- Risk: `libsqlite3-sys` version selection and system-vs-bundled linkage affect
  #709. Severity: medium. Likelihood: medium. Mitigation: record locked
  `libsqlite3-sys`, `pkg-config` result, build logs and `cargo audit` output;
  remove `.cargo/audit.toml` exception only with evidence that the vulnerable
  bundled path is absent for the supported linkage.
- Risk: prepared-statement cache regression is subtle and backend-specific.
  Severity: high. Likelihood: low after beta fix. Mitigation: add a minimal
  consumer regression with distinct runtime CTE names/columns or SQL on the
  same connection and distinguishable rows, and document that this covers an
  upstream behaviour MXD does not directly exercise.
- Risk: overlapping dependency changes from #767 or #904 create lockfile
  conflicts. Severity: medium. Likelihood: medium. Mitigation: record exact
  base commit, keep edits locality-focused, and requalify after integration if
  either lands.

## Progress

- [x] (2026-12-29 00:00Z) Reconnaissance, branch/session setup, and baseline
  receipts collected.
- [x] (2026-12-29 04:15Z) Plan published and baseline recorded in this document.
- [x] (2026-12-29 04:15Z) `EP-M1` Manifests, lockfile and resolution matrix
  upgraded to the exact beta and coherent Diesel 2.4 family; fresh isolated
  resolution recorded.
- [x] `EP-M2` Audit assessment (#709), pgtestkit qualification and any required
  compatibility code changes completed. Audit exception removed and
  `make audit` passed; all three feature-set typechecks passed; SQLite Clippy
  and Whitaker passed in `make lint-sqlite`; hosted `build-test` Clippy and
  Whitaker legs for all three feature sets passed in run `52613906598`.
- [x] `EP-M3` Cross-backend CTE path coverage and prepared-statement identity
  regression added. All seven shared scenarios and the legacy-upgrade test
  passed on both SQLite (8 tests) and embedded PostgreSQL (8 tests). The
  prepared-statement identity regression passed on SQLite (five
  `cte_statement_cache` tests, including the swapped typed projections) and on
  embedded PostgreSQL (two `cte_statement_cache_postgres` tests, including
  `(1, Some(30))` and `(30, Some(1))` projections; added for review
  `6563252177`).
- [x] `EP-M4` Documentation, adoption report, local gates and hosted CI
  qualification completed. Hosted run `52613906598` at `43038c6` passed all
  jobs, including coverage (809 SQLite tests, 781 PostgreSQL tests, both with
  one pre-existing skip) after the `cache-provider: external` workflow fix.
- [ ] (2026-12-30) `EP-M5` progress: hosted CI for repair tip `be32100` passed
  (run `52671660584`: 812 SQLite and 782 PostgreSQL tests passed, one
  pre-existing skip each; all build-test legs, validator-sqlite, docs-tooling,
  build-test-result, Kani and other workflows passed); the documentation-only
  follow-up `16db745` also passed its own run `52692146418` (812 and 782 tests,
  `provider=external`, all required checks and CodeScene green), and no code
  changed after `be32100`, so later documentation-only commits carry their own
  hosted checks without altering the qualified code. CodeScene's hosted review
  passed all six gates, local `cs delta ca5719a..be32100 --error-on-warnings`
  was clean, and CodeRabbit confirmed both pre-merge warnings resolved. The
  corrected documentation commit records the report property wording, the
  baseline replay negative control, the static SQLite linkage outcome and the
  EP-M5/over-budget disposition. The PR is ready; hosted CI run `52702982237` at
  `ecf896d` passed all jobs (812 SQLite and 782 PostgreSQL tests, one
  pre-existing skip each, `provider=external`), CodeScene approved, and the
  CodeRabbit formal review `6562462615` on `ecf896d` reported two minor
  documentation findings (limit the no-defect claim to beta1; add a
  `cargo fetch --locked` prerequisite to the offline probe commands), both
  repaired in the following documentation-only commit (`1f34338`); CodeRabbit
  confirmed the ExecPlan half addressed (`5099954561`) but rejected the
  `cargo fetch --locked` prerequisite because a fresh probe crate has no
  lockfile (`5099959639`); `cargo fetch` without `--locked` is the repair on
  the rebased branch. The branch was then rebased onto `main` at `4f6be42` (PR
  #909) and the conflict in
  `tests/workflow_contracts/test_coverage_cache_provider.py` resolved by
  keeping main's version, the already-landed `tiny_http` lockfile commit
  dropped, and the workflow cache commit skipped because main already has the
  fix. Hosted CI run `52784141316` at rebased head `4ce1834` (base `4f6be42`)
  passed all jobs (812 SQLite and 782 PostgreSQL tests, one pre-existing skip
  each, `provider=external`; validator login/XOR, build-test legs,
  validator-sqlite, docs-tooling, build-test-result, Kani, Loom, Proofs,
  Release Dry Run and CodeQL passed); CodeScene's hosted review passed on
  `4ce1834`. CodeRabbit review `6563252177` on `4ce1834` reported three minor
  findings (separate backend coverage in EP-M3; qualify the `WithCte`
  statement-cache correction on PostgreSQL; qualify the `3.46.1` probe output
  as host-specific) and a Developer Documentation pre-merge warning; these are
  repaired in `94c2213` (PostgreSQL `tests/cte_statement_cache_postgres.rs`
  added; report/ExecPlan updated with run `52784141316`). Hosted CI run
  `52799708726` at `94c2213` then passed all jobs: 812 SQLite tests (812
  passed, 1 pre-existing skip) and 784 PostgreSQL tests (784 passed, 1
  pre-existing skip, including the two new `cte_statement_cache_postgres`
  tests), `provider=external`, all build-test legs, validator-sqlite,
  docs-tooling, build-test-result, Kani, Loom, Proofs, Release Dry Run, CodeQL
  and the analysis workflows; CodeScene passed on `94c2213` and local
  `cs delta 4f6be42 94c2213 --error-on-warnings` is clean. CodeRabbit formal
  review `6564284221` on `94c2213` reported one minor finding (`5101311884`:
  cite the later hosted run for PostgreSQL statement-cache coverage) and two
  pre-merge warnings (User-Facing Documentation: update
  `docs/mxd-v0-2-0-change-guide.md` SQLite capability audit; Developer
  Documentation: document the `diesel-cte-ext` dependency and feature contract
  in `docs/developers-guide.md`); these were repaired and pushed as `a6e6919`;
  hosted CI run `52810265145` at `a6e6919` passed all jobs (812 SQLite, 784
  PostgreSQL tests, `provider=external`; all other workflows and CodeScene
  green), and the ExecPlan and original-issue assessments on `a6e6919`
  (Revision 20) reported no confirmed correctness defect but flagged the
  blocking CodeRabbit Module-Level Documentation pre-merge gate. CodeRabbit
  formal review `6564853400` on `a6e6919` reported three minor documentation
  findings (wrap the developers' guide link line at 80 columns; renumber the
  adoption report's footnotes in order of appearance; mark the review repairs
  complete in the ExecPlan Status) and the Module-Level Documentation pre-merge
  warning for the one-line module doc in
  `src/db/tests/cte_path_tests/upgrade.rs`. Those repairs were committed and
  pushed as `82a90a7`; hosted CI run `52818868284` at `82a90a7` passed all jobs
  (812 SQLite, 784 PostgreSQL tests, `provider=external`; all other workflows
  and CodeScene green) and local `cs delta 4f6be42 82a90a7 --error-on-warnings`
  is clean. After PR #908 landed on `main` as `766f1a7`, the branch was rebased
  onto it (head `d119bcd`); hosted CI run `52825665953` at `d119bcd` passed all
  jobs (822 SQLite, 794 PostgreSQL tests, 4 skips per lane matching main run
  `52820610904`, `provider=external`; CodeScene passed; local
  `cs delta 766f1a7 d119bcd --error-on-warnings` clean). CodeRabbit reviewed
  `d119bcd` and requested documentation-record corrections only; those were
  pushed as `0028337` (591-package lockfile count with the 466 `cargo metadata`
  explanation, rebased-head run citation, footnote ordering, fenced branch
  identifier, baseline wording, Revision 24) and `a73c899` (fenced branch
  block, rusqlite footnotes, baseline wording, Revision 25). The `d119bcd`
  assessments (ExecPlan Revision 23 and original issue) found no confirmed
  correctness defect and requested two record corrections: the `466` metadata
  count explanation and the active status listing the `d119bcd` review as
  outstanding. Those were corrected in `939fe81` (Revision 26); hosted CI run
  `52831503576` at `939fe81` passed all jobs (822 SQLite, 794 PostgreSQL tests,
  4 skips per lane, `provider=external`, CodeScene passed, local
  `cs delta 766f1a7 939fe81 --error-on-warnings` clean) and the ExecPlan
  Revision 26 and original-issue assessments on `939fe81` reported no confirmed
  correctness defect or remaining implementation omission. CodeRabbit review
  `6566032209` on `939fe81` (14/14 pre-merge checks passed) reported one minor
  inline finding (`5102781807`) about the not-exercised static-link wording,
  repaired in `13e7efc` and answered in reply `5102809556`; hosted CI run
  `52835334937` at `13e7efc` passed all jobs (822 SQLite, 794 PostgreSQL tests,
  4 skips per lane, `provider=external`, CodeScene passed, local
  `cs delta 766f1a7 13e7efc --error-on-warnings` clean). The ExecPlan Revision
  27 assessment on `13e7efc` (comment `8234182365`) found no confirmed
  production correctness defect and asked to correct the adoption report's
  latest-run claim so it names the latest passing run rather than `d119bcd`;
  Revision 28 corrected the report and the Status/Outcomes record. CodeRabbit
  reviewed `0607c0d` (review `6566442994`, 14/14 pre-merge checks passed) with
  two minor inline findings: `5103039441` (the Status implied 822/794 for runs
  `52818868284`, `52799708726` and `52810265145` that recorded 812/784; they
  now carry their own 812/784 counts) and `5103039452` (the Status named
  `13e7efc` for the outstanding review while the Revision 28 record named the
  Revision 28 head; the Status now records the completed review of `0607c0d`
  and the repairs in `ef69638`). The ExecPlan Revision 29 and original-issue
  assessments on `ef69638` (comments `8234741542` and `8234800915`) found no
  confirmed production correctness defect or remaining implementation omission
  and asked to clarify the coverage cache providers and correct the report's
  latest-run claim; this Revision 30 head does both. Still open: observe the
  CodeRabbit review of this head, renew the assessments on it, request final
  approval, merge, and reconcile issues 361, 863 and 709.

## Surprises & discoveries

- Observation: the published `diesel-cte-ext 0.4.0-beta1` manifest has
  independent `sqlite` and `postgres` features (`diesel-async?/sqlite` and
  `diesel-async?/postgres`), and its `async` feature adds `diesel-async/tokio`
  and `async-connection-wrapper`. The old Git pin's `postgres` and `sqlite`
  features directly enabled `diesel-async` backends. Evidence: extracted beta
  crate `Cargo.toml` and pinned crate source. Impact: MXD must explicitly enable
  `async` alongside each backend feature rather than relying on backend
  features to pull it in.
- Observation: the pinned base dependency graph contains one `diesel 2.3.14`,
  `diesel-async 0.9.2`, `diesel_migrations 2.3.2`, `diesel_derives 2.3.4`,
  `libsqlite3-sys 0.35.0`, `pq-sys 0.7.5`, and Git `diesel-cte-ext 0.1.0`
  (`1457bb19`). `pgtestkit 0.9.1` appears in PostgreSQL test edges and not in
  the normal mxd daemon graph. Evidence: `/tmp/mxd-904-baseline/metadata.json`
  and `/tmp/issue-905/baseline-full-tree-*.txt`.
- Observation: the current system SQLite is 3.46.1
  (`pkg-config --modversion sqlite3`), while the baseline
  `libsqlite3-sys 0.35.0` builds without the bundled feature and links the
  system library. `libsqlite3-sys` 0.39+ bundles SQLite 3.54.1, and Diesel 2.4
  expands its range to `<0.41.0`. Impact: the audit exception must be judged
  against actual linkage and selected version, not only the advisory's
  bundled-copy wording.
- Observation: the branch base is `5b86c0c` (an actions-only bump over
  `970d82c`). Main coverage run `52378748442` at `970d82c` succeeded and is an
  equivalent baseline qualification receipt for database/protocol tests;
  push-main run `52381868218` at `5b86c0c` also succeeded. Evidence: GitHub run
  metadata and `/tmp/issue-905/baseline-coverage-main.log`.
- Observation: PR #863 is an open draft replacing the Git pin with a released
  requirement, touching only `Cargo.lock`, `Cargo.toml` and
  `docs/cte-extension-design.md`; issue #361 is the historical pin-removal
  task. This issue supplies the beta-specific scope and supersedes that
  intermediate approach. #904 has uncommitted work in another worktree and #767
  is a parallel wireframe dependency adoption.
- Observation: Diesel 2.4 enables `libsqlite3-sys`'s `bundled_bindings`
  feature, so `libsqlite3-sys` 0.40.0 compiles the pregenerated SQLite 3.54.1
  bindings (`SQLITE_VERSION_NUMBER = 3054001` and the generated `bindgen.rs`),
  not the 3.45.3 `min_sqlite_version_3_45_3` binding set. The build script
  still probes `pkg-config` with `atleast_version("3.45.3")` and emitted
  `cargo:rustc-link-lib=sqlite3`, so MXD linked the system SQLite 3.46.1 shared
  library. Evidence: `libsqlite3-sys` 0.40.0 `build.rs` and `sqlite3/`, and
  `target/debug/build/libsqlite3-sys/4c8ca6aac95f0462/run/stdout`. Impact:
  documentation was corrected to distinguish the compiled 3.54.1 bindings from
  the 3.45.3 build-time system-library probe.
- Observation: the targeted SQLite nextest run with the `test(cte_path_tests)`
  filter selected only the seven shared scenarios and the legacy-upgrade test;
  the `cte_statement_cache` integration binary is a separate target and must be
  selected by `--test cte_statement_cache` or a matching test name. Both runs
  passed: shared scenarios/upgrade 8/8 and statement cache 3/3. Evidence:
  `/tmp/issue-905/test-sqlite-cte-2.out` and
  `/tmp/issue-905/test-sqlite-cache-1.out`.
- Observation: hosted CI's `make audit` (postgres leg) failed on
  RUSTSEC-2026-0729 and RUSTSEC-2026-0730 against `tiny_http` 0.12.0, pulled in
  by `stateright` 0.31 in `mxd-verification` and already present at baseline. A
  focused offline lockfile update selected patched `tiny_http` 0.12.2 within
  `stateright`'s `0.12` requirement, after which `make audit` passes with only
  the removed #709 exception absent and no new audit exception. Evidence:
  hosted job 162786030362 and local `make audit`.
- Observation: the hosted `coverage` job then failed offline with `tiny_http`
  locked to 0.12.2 but only 0.12.0 visible in the crates.io index. The shared
  `generate-coverage` action restored its own older `Linux-llvmcov-*` Cargo
  registry archive on top of the job's fresh `cargo fetch --locked`. Passing
  `cache-provider: external` disables that action cache; a workflow contract
  (`tests/workflow_contracts/test_coverage_cache_provider.py`) pins the setting
  on all three coverage jobs. Evidence: job 162790293659 log and the workflow
  contract test. Both fixes were subsequently landed on `main` as PR #909
  (`4f6be42`); the branch was rebased onto that base, so this PR's diff no
  longer includes them.
- Observation: the PostgreSQL shared CTE scenarios and legacy upgrade passed
  against offline cached pgtestkit 19.0.0 binaries with `PG_BINARY_CACHE_DIR`,
  `PG_EMBEDDED_WORKER` and `PG_PASSWORD` supplied. Evidence:
  `/tmp/issue-905/test-postgres-cte-2.out`.
- Observation: the application workspace root category is unique by name
  (`idx_categories_root_name_unique` and `idx_news_categories_unique` on
  `(name, IFNULL(bundle_id, -1))`), so the shared CTE fixture cannot seed both
  a root `General` category and nested `General`; it uses root `TopCategory`
  and nested `General`. Evidence: migrations `00000000000007_align_news_schema`
  for SQLite and PostgreSQL.

- Observation: replaying the candidate's new tests on baseline `5b86c0c` with
  the same test files copied onto that revision showed SQLite CTE path tests
  9/9 passing (`/tmp/issue-905/baseline-cte-path-tests.out`) and PostgreSQL CTE
  path tests 8/8 passing
  (`/tmp/issue-905/baseline-cte-path-postgres-tests.out`), showing the shared
  compatibility scenarios preserve baseline fixtures and semantics. The replayed
  `tests/cte_statement_cache.rs` failed 2 of 5 on the old Git pin: the swapped
  typed projection returned `(1, Some(30))` instead of `(30, Some(1))` and the
  generated typed property failed on its first sequence
  (`/tmp/issue-905/baseline-statement-cache.out`); on beta1 all 5 pass. This is
  the recorded red negative control for the prepared-statement identity fix.
- Observation: the candidate's code size exceeds the plan's approximate
  500-code-line escalation threshold: `git diff --numstat 5b86c0c..HEAD` shows
  1795 added and 7 deleted code lines (net 1788), 141 added and 89 deleted
  configuration lines (net 52), and 362 added and 27 deleted non-ExecPlan
  documentation lines (net 335). The estimate omitted the test harness modules
  required by EP-M3 (`cte_path_tests`, property tests and the statement-cache
  regression, plus the coverage workflow contract test). The overrun is
  test-only: no production (non-test) source file changed, and the user's
  existing instruction to complete and commit the work, together with the
  issue's requirement for real database coverage and review agreement, carries
  the work forward (D12).
- Observation: CodeRabbit's first summary review identified two pre-merge
  warnings: `src/db/tests/cte_path_tests/` was undocumented in the developers'
  guide, and the new path and statement-cache invariants had fixed cases only.
  The repair adds `path_property.rs` (64 fixed-seed generated paths compared
  against an in-memory tree model on SQLite and PostgreSQL), two statement
  cache property tests in `tests/cte_statement_cache.rs` (32 fixed-seed
  generated sequences each), the developer-guide harness section, and the
  below-3.45.3 SQLite build fallback note in the users' guide. The rollback
  scenario now installs a backend trigger to force a failure after insertion
  and verifies row rollback, and the visibility scenario has a positive root
  grant control. Evidence: `/tmp/issue-905/test-property-sqlite-path-2.out`,
  `/tmp/issue-905/test-property-postgres-path-3.out`,
  `/tmp/issue-905/test-property-sqlite-cache-3.out`.
- Observation: on this host, `libsqlite3-sys` 0.40.0's `pkg-config` probe
  emitted a non-static `cargo:rustc-link-lib=sqlite3` despite
  `SQLITE3_STATIC=1` and `SQLITE3_LIB_DIR`: `pkg-config` 0.3.32 does read
  `SQLITE3_STATIC` and passes `--static`, but it only emits `static=sqlite3`
  when it finds a `libsqlite3.a` outside the system library roots (`/usr`).
  Passing `SQLITE3_NO_PKG_CONFIG=1` forces the fallback, which emits
  `cargo:rustc-link-lib=static=sqlite3` and links the archive supplied through
  `SQLITE3_LIB_DIR`; a minimal probe crate with `libsqlite3-sys = "=0.40.0"`
  and no MXD code compiled and ran with `ldd` showing no `libsqlite3.so`
  (`sqlite version: 3.46.1`). This is an upstream `libsqlite3-sys`/`pkg-config`
  behaviour, not a `diesel-cte-ext` beta defect. Evidence: probe crate
  `mxd.scratch/evidence/pr-907-review/static-probe` and logs
  `/tmp/issue-905/static-probe-run.out`,
  `/tmp/issue-905/static-probe-dyn-fallback.out` and
  `/tmp/issue-905/static-probe-pkg.out` (the latter links `libsqlite3.so.0`
  dynamically). The upstream tracking is rusqlite issue `#510` and pull request
  `#2057`; no new issue was filed because they cover the finding. The MXD
  SQLite static-archive test run with `SQLITE3_LIB_DIR` and
  `SQLITE3_NO_PKG_CONFIG=1` passed the 9 CTE path tests, 57 `db::audit` tests
  and 5 `cte_statement_cache` tests
  (`/tmp/issue-905/static-candidate-tests.out`); `ldd` on the built `mxd`
  binaries shows no `libsqlite3.so` dependency, and the build script output
  records `cargo:rustc-link-lib=static=sqlite3`.
- Observation: `git diff --stat 4f6be42..HEAD` shows no production (non-test)
  source file under `src/` changed on this branch; all code additions are test
  modules (`src/db/tests/cte_path_tests/`, `src/db/schema_alignment_tests/`,
  `tests/cte_statement_cache.rs`, and the review-`6563252177` PostgreSQL
  regression `tests/cte_statement_cache_postgres.rs`) plus manifest and
  lockfile configuration. The branch was rebased onto `main` at `4f6be42` after
  PR #909 landed the `tiny_http` and coverage-cache fixes, so this diff
  excludes those changes and the hosted checks are evaluated on the new
  base/head candidate. On the rebased base the test-only change is 1650 added /
  2 deleted code lines (net 1648), configuration 123/85 (net 38) and
  non-ExecPlan documentation 506/29 (net 477), plus the review repair's
  `tests/cte_statement_cache_postgres.rs` (about 120 lines) and small
  documentation additions; the documentation budget is exceeded because the
  adoption report and guide sections record the static-linkage and baseline
  evidence; the ExecPlan D12 disposition is retained.

## Decision log

- D1. Decision: keep `diesel-cte-ext` in `[workspace.dependencies]` as the
  exact requirement `=0.4.0-beta1` with `default-features = false` and
  `features = ["async"]`, and retain per-backend feature forwarding in the root
  `sqlite`/`postgres` features. Rationale: one declaration prevents feature
  divergence across workspace members; explicit `async` is required by beta1;
  the exact requirement is required by the adoption task and excludes stable
  0.4. Date/Author: 2026-12-29, agent.
- D2. Decision: use caret requirements `diesel = "2.4"`,
  `diesel-async = "0.10"` and `diesel_migrations = "2.4"` consistently in root,
  `test-util` and `validator`, keeping `default-features = false` and existing
  feature lists. Rationale: matches repository dependency policy and the beta
  family's minimum versions; lockfile pins the exact resolved releases.
  Date/Author: 2026-12-29, agent.
- D3. Decision: record baseline qualification from existing receipts rather
  than recompiling a full baseline. Use `5b86c0c` metadata and main coverage run
  `52378748442`/`52381868218` as evidence; run focused local gates only for
  candidate and new tests, then rely on hosted CI for full qualification.
  Rationale: the user explicitly asked to reuse baseline receipts where
  possible and avoid expensive local full-suite rebuilds on Rohga. Date/Author:
  2026-12-29, agent.
- D4. Decision: preserve `pgtestkit` 0.9.1 and its optional `diesel-support`
  disabled state until the locked graph or tests demonstrate a conflict.
  Rationale: MXD uses only `async-api`; the optional Diesel edge is not active
  in the current manifest, and the aligned graph must be verified before
  proposing a dependency change. Date/Author: 2026-12-29, agent.

- Decision (D5): remove `.cargo/audit.toml` entirely rather than narrowing its
  ignore list. Evidence: `Cargo.lock` selects `libsqlite3-sys` 0.40.0, the
  locked feature graph has no `bundled` or `bundled-sqlcipher` feature,
  `make audit` passes with no advisory exception, and the advisory's vulnerable
  path is the bundled SQLite copy in `libsqlite3-sys` before 0.39.0. The build
  links system SQLite 3.46.1 on this host; the developers' guide and users'
  guide record that host security updates for CVE-2026-119375 remain the
  operator's responsibility. Date/Author: 2026-12-29, agent.
- Decision (D6): keep the beta runtime CTE tests in shared backend-agnostic
  bodies with SQLite and PostgreSQL adapters, and extend the existing
  PostgreSQL legacy upgrade test with read-only `list_names_at_path` and
  `list_article_titles` assertions rather than assuming the legacy sequence
  state for a new synthetic insert. Date/Author: 2026-12-29, agent.
- Decision (D7): document `libsqlite3-sys` 0.40.0 as compiling the 3.54.1
  `bundled_bindings` set while probing a system SQLite at 3.45.3 or later;
  retain the system-linkage evidence and do not claim the crate uses 3.45.3
  bindings. Rationale: direct crate and generated-file evidence. Date/Author:
  2026-12-29, agent.
- Decision (D8): name the shared fixture's root category `TopCategory` while
  keeping nested `Bundle/General`; this preserves the root/nested path contrast
  under both backends' unique root-category constraints. Date/Author:
  2026-12-29, agent.
- Decision (D9): rename the `SeededFileTree` fields from the uniform `*_id`
  suffix to `owner`, `folder`, `file` and `alias` after Clippy's
  `struct_field_names` denied the first SQLite lint run. Date/Author:
  2026-12-29, agent.

- D10. Decision: implement CodeRabbit's property recommendations with pinned
  seeds (64 path cases, 32 statement-cache cases) and no failure persistence,
  and use an in-memory model rather than comparing against a second database
  query for the path property. Rationale: keeps the invariant oracle
  independent of the implementation under test and bounds CI time while
  covering valid, unknown, empty and over-depth paths. Date/Author: 2026-12-30,
  agent.
- D11. Decision: replace the path-lookup-only rollback check with a trigger that
  rejects the post-insert link update on both backends, and add a positive root
  visibility grant. Rationale: the previous test could not observe removal of
  the transaction wrapper, and the visibility assertion had no positive
  control. Date/Author: 2026-12-30, agent.
- D12. Decision: record the over-budget test-only increase (1795 added / 7
  deleted code lines, net 1788, against the plan's approximate 500-code-line
  threshold) and continue within the user's instruction to complete and commit
  the work, because no production (non-test) source changed and the overrun is
  the test harness required by EP-M3 and review: `cte_path_tests` shared
  bodies, property tests, the statement-cache regression and the coverage
  cache-provider workflow contract. Splitting the tests out would not remove
  the need for them in this beta qualification; configuration (net 52) and
  non-ExecPlan documentation (net 335) remain within their thresholds.
  Date/Author: 2026-12-30, agent.
- D13. Decision: qualify static SQLite linkage by supplying a cached system
  SQLite 3.46.1 static archive through `SQLITE3_LIB_DIR` with
  `SQLITE3_NO_PKG_CONFIG=1` (and note that on this host the pkg-config probe
  emitted a non-static link despite `SQLITE3_STATIC=1`); record the upstream
  `libsqlite3-sys`/`pkg-config` observation as non-`diesel-cte-ext` friction,
  tracked by rusqlite issue `#510` and pull request `#2057` with the probe
  crate as a minimal reproduction. Date/Author: 2026-12-30, agent.

## Outcomes & retrospective

Hosted CI run 52613906598[^2] at `43038c6` passed all jobs: the SQLite coverage
suite (809 passed, 1 skipped), PostgreSQL coverage suite (781 passed, 1
skipped), all three `build-test` Clippy/Whitaker legs, `validator-sqlite`,
`docs-tooling`, `build-test-result`, `Kani` and the release/analysis workflows.
Later qualifying hosted runs: 52671660584[^3] at `be32100` (812 SQLite and 782
PostgreSQL tests passed, one pre-existing skip each, all required checks),
52702982237[^4] at `ecf896d` (same test counts, `provider=external`, all jobs),
52784141316[^5] at rebased head `4ce1834` (base `4f6be42`, same test counts,
`provider=external`, all jobs, CodeScene passed), 52799708726[^6] at `94c2213`
(812 SQLite and 784 PostgreSQL tests passed, one pre-existing skip each,
`provider=external`, all jobs, CodeScene passed), 52818868284[^7] at `82a90a7`
(base `4f6be42`; the same 812 SQLite and 784 PostgreSQL test counts,
`provider=external`, all jobs, CodeScene passed; run `52810265145` at `a6e6919`
repeated the same counts and green checks as the first documentation repair
landed), 52825665953[^8] at the rebased head `d119bcd` (base `766f1a7`; 822
SQLite and 794 PostgreSQL tests passed, 4 skips per lane matching main run
`52820610904` at `766f1a7`, `provider=external`, all jobs, CodeScene passed),
52831503576 at `939fe81` (same 822/794 counts and skips, all jobs, CodeScene
passed), 52835334937[^9] at `13e7efc` (same 822/794 counts and skips,
`provider=external`, all jobs, CodeScene passed; local
`cs delta 766f1a7 13e7efc --error-on-warnings` clean) and 52837367454[^10] at
`0607c0d` (same 822/794 counts and skips, `generate-coverage` steps
`provider=external` with `setup-rust` reporting `provider=github`, all jobs,
CodeScene passed; local `cs delta 766f1a7 0607c0d --error-on-warnings` clean),
which is the latest qualifying run. The cross-backend CTE scenarios and
legacy-upgrade checks preserve the baseline rows, ordering, errors and rollback
semantics on both backends. The prepared-statement identity regression has a
SQLite target (five tests) and an embedded PostgreSQL target (two tests, added
for review `6563252177`); the SQLite target serves as the negative control: it
fails twice on the baseline Git pin and passes on beta1, and the PostgreSQL
target passes on beta1 as recorded above. No new upstream `diesel-cte-ext`
defect was found in beta1 (the negative control did reveal the statement-cache
identity defect in the baseline Git pin recorded above). Migration friction was
limited to the explicit beta pin, the required `async` feature, the coherent
Diesel 2.4 family upgrade, and two CI-side issues discovered during
qualification and since landed on `main` as PR #909: the pre-existing
`tiny_http` advisory and the `generate-coverage` action's stale Cargo registry
cache. Stable v0.4.0 adoption remains a follow-up after upstream publishes and
MXD requalifies it.

## Context and orientation

- Repository: Marrakesh Express Daemon (MXD), a Rust workspace with resolver 2
  and edition 2024. Workspace members are `.` (`mxd`), `cli-defs`,
  `crates/mxd-concurrency`, `crates/mxd-verification`, `fuzz`, `test-util`,
  `validator` and `tests/rstest-bdd-ui`. There is one tracked lockfile,
  `Cargo.lock`; all fixture manifests are workspace members, not independent
  lockfiles.
- Baseline revision: `5b86c0c9f1dddd7ae4d3c642955ea3084bce9800`, with
  `/tmp/mxd-904-baseline/metadata.json` recording 461 packages, 8 workspace
  members, 56 workspace targets and single versions: `diesel 2.3.14`,
  `diesel-async 0.9.2`, `diesel_migrations 2.3.2`, `diesel_derives 2.3.4`,
  `libsqlite3-sys 0.35.0`, `pq-sys 0.7.5`, `diesel-cte-ext 0.1.0` from Git
  `1457bb19`. Lockfile SHA-256 is recorded in
  `/tmp/issue-905/baseline-sha256.txt`.
- Toolchain: `rust-toolchain.toml` pins `nightly-2026-12-01`; observed
  `rustc 1.102.0-nightly (75a3786af 2026-11-30)` and
  `cargo 1.102.0-nightly (39eba940b 2026-11-27)`. The beta's MSRV is Rust 1.88;
  MXD's application requirement documented in `docs/developers-guide.md` is
  Rust 1.94 or newer.
- Build gates: Makefile targets wrap `cargo fmt --all -- --check`,
  `mdtablefix --check`,
  `cargo check`/`cargo clippy --workspace --all-targets -- -D warnings`,
  Whitaker, `cargo nextest` (fallback `cargo test`), and documentation tests.
  Feature sets are SQLite `--features "sqlite test-support"`, PostgreSQL
  `--no-default-features --features "postgres test-support legacy-networking"`,
  and wireframe-only
  `--no-default-features --features "sqlite toml test-support"`. `make fetch`
  runs `cargo fetch --locked`; post-fetch commands use `--offline --locked`.
- Test inventory baseline: 239 Rust source files and 505 test/attribute
  occurrences; 56 workspace targets. Existing relevant suites include
  `tests/news_categories.rs` (root/nested/trailing-slash/empty/invalid-path
  category listing over TCP), `tests/news_articles.rs` (article path lookup,
  listing, creation and rollback-related paths),
  `tests/file_nodes_repository.rs` (path and alias resolution through
  `build_test_db`), `src/db/tests/file_node_tests/` (shared backend-agnostic
  and PostgreSQL embedded tests), `tests/news_*`,
  `tests/sqlite_audit_rejection.rs`, `tests/postgres_harness_isolation.rs`,
  validator suites, and workflow contract tests under
  `tests/workflow_contracts/`.
- CTE inventory: MXD uses `diesel-cte-ext` only through the recursive
  `builders::with_recursive`/`WithRecursive` path:
  - `src/news_path.rs::build_path_cte` and `build_path_cte_with_conn` build
    bundle and category path CTEs from `CTE_SEED_SQL`, backend-specific
    `BUNDLE_STEP_SQL`/`CATEGORY_STEP_SQL` and `BUNDLE_BODY_SQL`/
    `CATEGORY_BODY_SQL` (SQLite uses `json_each`, PostgreSQL uses
    `json_array_elements_text ... WITH ORDINALITY`).
  - `src/db/bundles.rs::bundle_id_from_path` and
    `src/db/categories.rs::category_id_from_path` call the async CTE builder
    and are reached through `list_names_at_path`, `get_article`,
    `list_article_titles` and `create_root_article` (the latter inside an async
    `conn.transaction` closure).
  - `src/db/file_path.rs::build_path_cte`/`build_path_cte_with_conn` and
    `src/db/files.rs::file_node_id_from_path` resolve `file_nodes` paths for
    `resolve_file_node_path`, `list_child_file_nodes` and ACL/alias flows.
  - `src/db/audit/probes.rs` uses raw Diesel `sql_query` probes for recursive
    CTE and JSON1 capability checks, not `diesel-cte-ext`.
  - Pool-mediated server paths reach these through `src/news_handlers/`
    (`handle_category_list`, `handle_article_titles`, `handle_article_data`)
    and `src/db/connection.rs` (`SyncConnectionWrapper<SqliteConnection>` on
    SQLite, `AsyncPgConnection` on PostgreSQL, `bb8::Pool` via
    `AsyncDieselConnectionManager`).
- No non-recursive `WithCte` production call exists in MXD; the beta's
  prepared-statement identity correction for `WithCte` therefore requires a
  focused minimal consumer regression in MXD's test suite, explicitly marked as
  covering upstream behaviour not reached by daemon queries. The recursive
  `WithRecursive` path is also non-static in beta1 and must be exercised on a
  reused connection with distinct runtime bind/SQL values.
- Fixtures: `test-util/src/fixtures/mod.rs` and `test-util/src/postgres/`
  provision SQLite temporary files and pgtestkit embedded clusters; PostgreSQL
  tests use `PostgresTestDb::new_async`, `#[fixture] postgres_db` and
  `with_embedded_pg`; `test-util/src/server/mod.rs` launches real server
  binaries with SQLite or PostgreSQL. Existing setup helpers include
  `setup_news_categories_root_db`, `setup_news_categories_nested_db`,
  `setup_news_db`, `setup_news_with_article`, `setup_login_db` and
  `setup_files_db`.
- Documentation to update: `docs/cte-extension-design.md` (currently describes
  v0.1.0, always-enabled `async`, and old feature forwarding), `docs/design.md`
  (CTE dependency history and versions), `docs/developers-guide.md` (SQLite
  linkage/audit and dependency notes), and a concise adoption report under
  `docs/` or the PR body. Keep `docs/CONTENTS.md` and
  `docs/repository-layout.md` synchronized if a new report page is added.
- Skills used for this work: `execplans`, `rust-router`,
  `hexagonal-architecture`, `codegraph-mcp`; use `firecrawl-mcp` only for
  external dependency/source research gaps.

## Conformance basis

Upstream artefacts inspected:

- `diesel-cte-ext` v0.4.0-beta1 release tag and published crate (crate tarball
  SHA-256 `3cf03560e2802e1cf69e55b6bacfb77432f85332a1387bf6af26980031af65ac`,
  `.cargo_vcs_info.json` commit `582c8b38759633e7e67a5e2247717c2170c8fed1`),
  including `docs/v0-4-0-migration-guide.md` and
  `docs/releases/v0.4.0-beta1.md`.
- `diesel` 2.4.1, `diesel-async` 0.10.1, `diesel_migrations` 2.4.0 metadata
  (Rust 1.88 MSRV; Diesel 2.4 `RunQueryDslSupport`; independent backend
  features).
- Repository guidance: `AGENTS.md`, `docs/developers-guide.md`,
  `docs/users-guide.md`, `docs/cte-extension-design.md`, `docs/design.md`, and
  issues #361, #709, #767, #904 and #905.

Derived requirements (`REQ`) and baseline-to-target gaps (`GAP`):

```plaintext
REQ-beta-pin        -> EP-M1 -> locked metadata/tree shows crates.io 0.4.0-beta1
REQ-diesel-family   -> EP-M1 -> no duplicate/incompatible Diesel packages
REQ-fresh-resolve   -> EP-M1 -> isolated consumer without lockfile resolves beta
REQ-audit-709       -> EP-M2 -> selected libsqlite3-sys and audit evidence
REQ-pgtestkit       -> EP-M2 -> 0.9.1 coexists in PostgreSQL test graph
REQ-cte-paths       -> EP-M3 -> both backends exercise bundle/category/file paths
REQ-stmt-identity   -> EP-M3 -> distinct runtime SQL on shared connection
REQ-regression      -> EP-M3 -> existing assertions/scenarios preserved
REQ-real-suites     -> EP-M4 -> hosted CI and local targeted gates pass
REQ-report          -> EP-M4 -> adoption report with exact versions and links
GAP-git-pin         -> EP-M1 -> manifest currently points at Git 1457bb19
GAP-diesel-split    -> EP-M1 -> beta requires Diesel 2.4/diesel-async 0.10
GAP-audit-pending   -> EP-M2 -> RUSTSEC-2026-0459 exception review date passed
GAP-cte-regression  -> EP-M3 -> no prepared-statement identity regression
```

## Verification plan

Invariants, lemmas and axioms:

- Invariant I1 (resolution): every manifest and the single lockfile resolve
  exactly one `diesel-cte-ext 0.4.0-beta1` from
  `registry+https://github.com/rust-lang/crates.io-index`, with no Git/path
  source; one coherent Diesel family (`diesel 2.4.x`, `diesel-async 0.10.x`,
  `diesel_migrations 2.4.x`, `diesel_derives 2.4.x`) and no unintended backend
  feature in a normal daemon edge. Verification: `cargo metadata --locked`,
  `cargo tree -e normal` and `-e all` for SQLite, PostgreSQL, wireframe-only,
  validator and workspace members; fresh checkout resolution with no inherited
  lockfile. Non-vacuity: the old pin and any duplicate version would make the
  assertion fail.
- Invariant I2 (path semantics): for representative root, nested, trailing
  slash, empty and absent paths, bundle/category/file resolution returns the
  same rows, ordering and errors as baseline, and recursive CTEs terminate on
  finite path lengths and missing segments. Verification: cross-backend
  integration tests using existing fixture helpers, including negative controls
  for invalid/absent paths and transactional rollback on `create_root_article`.
  Non-vacuity: tests assert concrete IDs/names and failure variants, not only
  query success.
- Invariant I3 (prepared-statement identity): successive executions on one
  connection using distinct runtime CTE names/columns or different SQL return
  their own rows and cannot reuse a cached statement for another query.
  Verification: focused minimal consumer regression using `WithCte` (marked
  upstream-only coverage) and recursive CTE reuse through MXD's path helpers; a
  deliberately stale cache or old static QueryId implementation must make it
  fail.
- Invariant I4 (audit and linkage): the selected `libsqlite3-sys` and
  linkage mode determine whether RUSTSEC-2026-0459 applies; `cargo audit`
  passes without the exception only when the vulnerable path is absent.
  Verification: inspect locked version, build script/features, `pkg-config`,
  build logs and audit output; record system SQLite 3.46.1 versus bundled
  3.54.1 behaviour. Axiom: the advisory and crate build scripts are external
  interfaces, exercised through actual builds and audit.
- Invariant I5 (compatibility): existing PostgreSQL/SQLite/wireframe/member
  and validator suites preserve non-vacuity and pass; `pgtestkit 0.9.1` remains
  compatible. Verification: `make check-locked`, `make check-fmt`,
  `make typecheck`, targeted `make test-sqlite`, `make test-postgres`,
  `make test-wireframe-only`, `make test-members`, validator suites, and hosted
  pull-request CI. A failing test is reported, not skipped.

Verification methods are proportionate: finite `rstest`/integration cases for
backend path matrices and CLI/startup paths; focused unit tests for SQL
building/QueryId properties; `cargo metadata`/`tree` for resolution; real
database execution for SQL behaviour. No formal proof is warranted for a
dependency upgrade; the proof obligation is verification through real
interfaces and negative controls.

## Milestones

### EP-M1 — Manifest, lockfile and resolution matrix

Replace the Git pin with the exact beta requirement and remove the stale TODO;
upgrade `diesel`, `diesel-async` and `diesel_migrations` coherently in the root,
`test-util` and `validator` manifests. Regenerate `Cargo.lock` with a focused
update. Record locked metadata/tree for normal and test edges, confirm beta
registry source and single Diesel family, and run a fresh isolated checkout
resolution without an inherited lockfile. Acceptance: locked metadata/tree
assertions pass, `make check-locked` passes, and the isolated consumer resolves
exact beta1 from crates.io. Recovery: revert manifest and lockfile change
atomically if resolution cannot be made coherent.

### EP-M2 — Audit, pgtestkit and compatibility code

Assess #709 from the actual selected `libsqlite3-sys`, features, build-script
linkage and system SQLite version; run `cargo audit`/`make audit`; remove
`.cargo/audit.toml` only with evidence, otherwise update rationale and link.
Qualify `pgtestkit 0.9.1` in the PostgreSQL test graph. Compile the affected
feature sets and fix any MXD-owned Diesel 2.4/diesel-async 0.10 API or bound
changes while preserving architecture. Acceptance: audit result recorded,
pgtestkit has one compatible version and no accidental Diesel edge, and all
three feature-set checks pass. Recovery: keep the exception with documented
evidence if the vulnerable path remains; file an upstream issue rather than
patching dependencies.

### EP-M3 — CTE path coverage and prepared-statement regression

Add targeted tests for every production CTE path on SQLite and PostgreSQL:
bundle/category lookup (root, nested, trailing slash, empty/absent, invalid),
file-node path/alias resolution, pool-mediated server category/article paths,
and transaction rollback/error behaviour in `create_root_article`. Add a
focused minimal consumer regression for the beta `WithCte` prepared-statement
identity correction using distinct runtime CTE names/columns or SQL on one
connection, with distinguishable rows, and explicitly mark that MXD does not
use non-recursive `WithCte` in production. Add recursive CTE reuse coverage for
`WithRecursive`. Acceptance: the prepared-statement regression fails for the
old static-QueryId behaviour/incorrect SQL and passes on beta1; compatibility
tests that preserve baseline behaviour should pass on both revisions; existing
assertions and scenarios remain intact; no database mocks or skips replace real
execution.

### EP-M4 — Documentation, report and qualification

Update `docs/cte-extension-design.md`, `docs/design.md` and
`docs/developers-guide.md` for the exact beta pin, independent backend/async
features, Diesel 2.4/diesel-async 0.10, correctness fix and audit/linkage
facts. Add a concise beta adoption report with MXD/upstream revisions and
versions, graph and hosted-run links, exercised scenarios, baseline/candidate
differences, upstream issue links if any, migration recommendations and the
stable-v0.4.0 follow-up. Run `make fmt`/`make check-fmt`, Markdown gates,
focused local gates and hosted PR CI; compare against baseline receipts.
Acceptance: documentation gates pass, CI is green on the milestone commit, and
report facts match actual outputs.

### EP-M5 — PR, review, reconciliation and merge

Commit checkpoint work with `[skip ci]`, push each commit, and create a draft
PR titled with `(#905)` and body containing `Closes #905` plus the Lody session
link in `## References`. Run `coderabbit review --agent` after major
milestones, clear all concerns, reconcile #361/#863 and overlapping #767/#904,
and use `$pr-babysitting` until equilibrium and merge. Acceptance: PR merged or
an intractable impasse reported with evidence.

## Revision note

Revision 1, 2026-12-29: initial self-contained plan created during
reconnaissance, recording baseline receipts, constraints, verification plan and
milestones for issue #905.

Revision 2, 2026-12-29: recorded audit-exception removal (D5), backend test
adapter decisions (D6), updated EP-M1 completion and EP-M2/EP-M3 status, and
kept remaining work explicit pending the admission-queued SQLite typecheck.

Revision 3, 2026-12-29: corrected the `libsqlite3-sys` bindings/probe fact
(D7), fixed the shared root-category fixture name for backend uniqueness (D8),
recorded the build-artefact evidence, and noted that SQLite typecheck completed
while PostgreSQL typecheck remains admission-queued.

Revision 4, 2026-12-29: recorded completed PostgreSQL and wireframe-only
typechecks, the successful SQLite Clippy/Whitaker gate, and the Clippy
`struct_field_names` fix (D9); execution of the new database tests remains in
progress.

Revision 5, 2026-12-29: recorded the passing targeted SQLite shared scenarios,
legacy-upgrade test and statement-cache regression, plus the observation that
the integration test target needs its own nextest selection. PostgreSQL
targeted execution remains in progress.

Revision 6, 2026-12-29: recorded passing PostgreSQL shared scenarios and
legacy-upgrade test (8 tests) alongside the SQLite results; checkpoint commit
`849c042` pushed with `[skip ci]`. Remaining Clippy/Whitaker feature-set gates
and hosted CI follow.

Revision 7, 2026-12-29: recorded the hosted-CI audit finding for `tiny_http`
and its focused lockfile fix; draft PR #907 opened and the next hosted CI run
will qualify the corrected tip.

Revision 8, 2026-12-29: recorded the second hosted CI failure—the
`generate-coverage` action restoring a stale Cargo registry over the fresh
fetch—and its `cache-provider: external` fix with a workflow contract; the
corrected tip is qualifying in hosted CI.

Revision 9, 2026-12-29: hosted CI run 52613906598 at `43038c6` passed all jobs
and was recorded in the report; CodeRabbit's four documentation style findings
were fixed (fenced branch name, wrapped CONTENTS link, footnotes for external
URLs), and the final tip is qualifying.

Revision 10, 2026-12-30: addressed CodeRabbit's two pre-merge warnings by
adding the CTE path harness documentation, the Rust 1.88 floor note, pinned
property tests for path resolution and statement-cache sequences, the SQLite
below-3.45.3 fallback documentation, a true post-insert rollback scenario and a
positive visibility control; recorded the new qualification logs and updated
the adoption report.

Revision 11, 2026-12-30: recorded the hosted Whitaker complexity findings on
`da05f32` (rollback body complexity, bumpy path checks) and CodeScene's Large
Method/Code Duplication findings; decomposed those helpers, unified the typed
CTE loader, replaced the path checks with combined match predicates that also
satisfy Clippy, re-ran targeted SQLite (14 tests) and PostgreSQL (9 tests)
suites plus focused Clippy for both backend feature sets, and verified a clean
CodeScene delta for the repair.

Revision 12, 2026-12-30: corrected the adoption report's property-test
description (raw-SQL sequence property compares shared results with a fresh
connection; typed projection property checks explicit expected tuples on the
shared connection), recorded the baseline replay at `5b86c0c` (SQLite path
tests 9/9, PostgreSQL path tests 8/8, `cte_statement_cache` 2/5 failing on the
Git pin and 5/5 on beta1 as the EP-M3 red negative control), recorded the
static SQLite archive qualification (`SQLITE3_LIB_DIR` +
`SQLITE3_NO_PKG_CONFIG=1`, 9 CTE path + 57 `db::audit` + 5 statement-cache
tests passing, no `libsqlite3.so` dependency and
`rustc-link-lib=static=sqlite3`; the pkg-config probe linked dynamically on
this host despite `SQLITE3_STATIC=1`), updated the developer guide with the
linkage finding, updated EP-M5 Progress with the exact 1788-net-code-line
test-only over-budget and base-divergence observations, and recorded D12
(test-only over-budget escalation disposition) and D13 (static-linkage
qualification). Remaining work: commit/push these corrections, renew CodeRabbit
assessments for the new head, mark the PR ready after green hosted CI and
CodeScene, obtain formal approval and merge, then reconcile #361/#863 and #709
and record the stable-v0.4.0 follow-up.

Revision 13, 2026-12-30: updated EP-M5 Progress and the adoption report to cite
hosted run `52692146418` on documentation-only follow-up `16db745`, and
clarified that later documentation-only commits carry their own hosted checks
without changing the qualified code. No code changed. Remaining work is
unchanged: CodeRabbit assessment follow-up on the corrected head, readiness,
formal approval, reconciliation of #361/#863 and #709, and merge.

Revision 14, 2026-12-30: addressed CodeRabbit's assessment reply on Revision 13
(`aa97af8`): aligned the success-summary paragraph with EP-M3 (the identity
regression fails on the old static-QueryId behaviour while compatibility tests
pass on both revisions), qualified the developers' and users' guide statements
that `SQLITE3_STATIC=1` links statically because `libsqlite3-sys` 0.40.0's
pkg-config probe emitted a non-static link on this host (tell readers to verify
linkage and set `SQLITE3_NO_PKG_CONFIG=1` when supplying a static archive), and
linked upstream rusqlite issue `#510` and pull request `#2057` with the minimal
probe reproduction in the adoption report. Remaining work: commit and push,
then request confirmation on the new head and proceed to readiness, formal
review and merge.

Revision 15, 2026-12-30: addressed CodeRabbit's assessment reply on Revision 14
(`d9ad58b`): removed the users' guide claim that the start-up audit's reported
library can confirm static linkage (the audit checks capabilities and reports
no library path or linkage mode; readers now verify with `ldd`, `readelf` or
the build script's `rustc-link-lib` output), linked rusqlite issue `#510` and
pull request `#2057` in the developers' guide and adoption report, and added
the accessible probe-crate source and commands to the report. Remaining work:
commit and push, request confirmation on the new head, then proceed to
readiness, formal review and merge.

Revision 16, 2026-12-30: addressed the formal CodeRabbit review on `51e281b`
and Codex finding 5095345876: replaced the backslash-escaped newline in
`DROP_TRIGGER_SQL` with `concat!()`, corrected the ExecPlan Outcomes summary so
the cross-backend compatibility tests preserve baseline behaviour while the
SQLite-only statement-cache regression is the negative control, added `ldd`
checks and `cargo -vv` link directives to both probe reproduction commands, and
corrected the `pkg-config` wording in both guides and the report: `pkg-config`
0.3.32 does read `SQLITE3_STATIC` and passes `--static`, and only emits
`static=sqlite3` when it finds an archive outside the system library roots; the
non-static link is the observed development-host result, not a guarantee for
every successful probe. The `SQLITE3_LIB_DIR` plus `SQLITE3_NO_PKG_CONFIG=1`
fallback and the explicit `=0.4.0-beta1` requirement hold: the issue explicitly
asks for the exact pre-release requirement, which overrides the general caret
mandate for this beta pin. Remaining work: commit and push, then request
confirmation on the new head and proceed to formal approval and merge.

Revision 17, 2026-12-30: resumed CodeRabbit after the branch review pause
(queue request `af119305`, bumped to the queue head); CodeRabbit completed the
formal review `6562462615` on `ecf896d` with two minor findings: limited the
ExecPlan and report "no upstream defect" statements to "no new defect in beta1"
while preserving the baseline Git pin's recorded statement-cache identity
defect, and added a `cargo fetch --locked` prerequisite to the two `--offline`
probe commands in the adoption report (or noted removing `--offline`) so the
reproduction works with an empty Cargo cache. Both are documentation-only
repairs. Remaining work: commit and push, renew assessments and formal
approval, merge, then reconcile #361/#863 and #709.

Revision 18, 2026-12-30: PR #909 landed the prerequisite `tiny_http` 0.12.2 and
`cache-provider: external` fixes on `main` (`4f6be42`), making this PR's copy
conflict; rebased the branch onto `4f6be42`, dropped the now-upstream
`tiny_http` lock commit, skipped the cache-workflow commit whose change main
already carries, and kept `main`'s enhanced
`tests/workflow_contracts/test_coverage_cache_provider.py` on the conflict.
Also repaired the CodeRabbit-rejected probe prerequisite: a fresh probe crate
has no lockfile, so the report now uses `cargo fetch` (not `--locked`) before
the offline probes. Updated the report scope and Audit/issue reconciliation,
ExecPlan outcomes, observations, EP-M5 progress and bdiff totals for the new
base. Remaining work: push the rebased branch with an explicit lease, run
hosted CI and CodeScene on the new candidate, request confirmation of the
`cargo fetch` repair, renew assessments and formal approval, merge, then
reconcile #361/#863 and #709.

Revision 19, 2026-12-30: hosted CI run `52784141316` at rebased head `4ce1834`
(base `4f6be42`) passed all jobs (812 SQLite and 782 PostgreSQL tests,
`provider=external`, validator login/XOR, build-test legs, docs-tooling, Kani,
Loom, Proofs, Release Dry Run and CodeQL) and CodeScene passed; recorded the
run in Status, EP-M5 Progress and Outcomes, and added qualifying run citations
`52671660584` (`be32100`) and `52702982237` (`ecf896d`). CodeRabbit formal
review `6563252177` on `4ce1834` reported three minor findings and a Developer
Documentation pre-merge warning; repaired EP-M3 backend separation (shared
scenarios on both backends; statement-cache regression on SQLite and embedded
PostgreSQL), added `tests/cte_statement_cache_postgres.rs` (two tests, passed
on embedded PostgreSQL 19.0), qualified the `3.46.1` probe output as
host-specific, and updated the adoption report, developers' guide, CTE design
and design notes to match. Remaining work: push the repair, renew CodeRabbit
assessments and formal approval, merge, then reconcile issues 361, 863 and 709.

Revision 20, 2026-12-30: recorded hosted CI run `52799708726` at `94c2213` (base
`4f6be42`), which passed all jobs with 812 SQLite and 784 PostgreSQL tests
(including the two new `cte_statement_cache_postgres` tests) and
`provider=external`; CodeScene passed on `94c2213` and local
`cs delta 4f6be42 94c2213 --error-on-warnings` is clean. Addressed CodeRabbit
formal review `6564284221` on `94c2213`: inline finding `5101311884` corrected
the report's hosted statement-cache coverage citation to run `52799708726` at
`94c2213`, and the two pre-merge warnings were repaired by updating
`docs/mxd-v0-2-0-change-guide.md`'s SQLite capability audit to match the users'
guide and adding the `diesel-cte-ext` dependency and feature contract section to
`docs/developers-guide.md` with a Prerequisites link; the documentation edits
also cite hosted run `52799708726` in the adoption report. Remaining work: push
the repair, renew CodeRabbit assessments and formal approval, merge, then
reconcile issues 361, 863 and 709.

Revision 21, 2026-12-30: addressed CodeRabbit formal review `6564853400` on
`a6e6919` and the pre-merge Module-Level Documentation warning: expanded the
module docstring of `src/db/tests/cte_path_tests/upgrade.rs` to state the
scenario's purpose, utility, function and fixture relationships; wrapped the
`diesel-cte-ext` contract link in `docs/developers-guide.md` at 80 columns;
renumbered the adoption report's footnotes in order of appearance; and marked
the review-`6564284221` repairs as complete in the Status line while recording
the review-`6564853400` repairs and their push as remaining work. The ExecPlan
completeness (Revision 20) and original-issue assessments on `a6e6919` found no
confirmed correctness defect and pointed to the blocking module-doc gate, which
this revision repairs. Remaining work: push the repair, obtain renewed
assessments and formal approval, merge, then reconcile #361/#863 and #709.

Revision 22, 2026-12-30: recorded hosted CI run `52818868284`[^7] at repair
commit `82a90a7` (base `4f6be42`), which passed all jobs with 812 SQLite and
784 PostgreSQL tests (including the two new `cte_statement_cache_postgres`
tests), `provider=external`, and CodeScene; local
`cs delta 4f6be42 82a90a7 --error-on-warnings` is also clean. Updated the
adoption report's hosted-run citation and footnotes to cite this latest run,
noted run `52810265145` at `a6e6919`, and moved the review-`6564853400` repairs
out of the open-work list in the Status line and EP-M5. Remaining work: observe
the resumed CodeRabbit review of `82a90a7`, renew the ExecPlan completeness
(Revision 22) and original-issue assessments, obtain formal approval, merge,
then reconcile issues 361, 863 and 709.

Revision 23, 2026-12-30: PR #908 (rstest-bdd v0.6.1, issue #904) landed on
`main` as `766f1a7a997831a91f90ea123b7bd5e45da47413` after the previous base
`4f6be42`. The branch was rebased onto `766f1a7` with no conflicts; the
resulting tree equals the previously computed merge tree,
`cargo metadata --locked --offline` accepts the combined lockfile, and the
rebase combined the `rstest-bdd` 0.6.1 entries with the unchanged
`diesel-cte-ext` beta1 and Diesel 2.4 entries as issue #905 requires for a
combined candidate. The rebased candidate is requalified by hosted pull-request
CI and CodeScene on the new base/head; the ExecPlan and original-issue
assessments are renewed for that candidate. Remaining work: observe the
CodeRabbit review of the rebased head, obtain renewed assessments and formal
approval, merge, then reconcile issues 361, 863 and 709.

Revision 24, 2026-12-30: recorded hosted CI run `52825665953`[^8] at the
rebased head `d119bcd` (base `766f1a7`), which passed all jobs with 822 SQLite
and 794 PostgreSQL tests (including the two new `cte_statement_cache_postgres`
tests), 4 skips per lane matching main run `52820610904` at `766f1a7`,
`provider=external`, and CodeScene; local
`cs delta 766f1a7 d119bcd --error-on-warnings` is clean. Corrected the adoption
report's locked-graph count (591 `[[package]]` entries at this head; 586 at the
baseline; 466 is the `cargo metadata` dependency graph count), updated its
hosted-run citations and footnotes to cite this run, and updated the Status and
Outcomes accordingly as the CodeRabbit assessments on `d119bcd` requested.
Remaining work: complete the CodeRabbit review of `d119bcd`, obtain renewed
assessments (Revision 24) and formal approval, merge, then reconcile issues
361, 863 and 709.

Revision 25, 2026-12-30: CodeRabbit formal review `6565700226` on `d119bcd`
requested documentation-record corrections only (move the long branch
identifier into a fenced code block; distinguish the earlier `4f6be42`-based
qualification from the `766f1a7` rebase; move the rusqlite tracking links into
footnotes; identify the Git pin as the baseline) and a Developer Documentation
pre-merge warning that repeated the Status and package-count points. Those
corrections were committed on top of the run-citation update as `0028337`;
`make fmt`, `check-fmt`, `markdownlint`, `nixie` and `spelling` pass. Remaining
work: observe the CodeRabbit review of `0028337`, renew the ExecPlan (Revision
25) and original-issue assessments, obtain formal approval, merge, then
reconcile issues 361, 863 and 709.

Revision 26, 2026-12-30: addressed the two record corrections requested by the
ExecPlan Revision 23 and original-issue assessments on `d119bcd`: replaced the
`466` `cargo metadata` explanation with the exact command and its resolved
counts (466 packages: 8 workspace members and 458 dependencies; root
`Cargo.lock` has 591 `[[package]]` entries), and aligned the active Status so
the completed CodeRabbit review of `d119bcd` is distinguished from the review
of the documentation-repair head. Remaining work: observe the CodeRabbit review
of the documentation-repair head, renew the ExecPlan (Revision 26) and
original-issue assessments, obtain formal approval, merge, then reconcile
issues 361, 863 and 709.

Revision 27, 2026-12-30: CodeRabbit formal review `6566032209` on `939fe81`
(14/14 pre-merge checks passed) reported one minor inline finding
(`5102781807`): the not-exercised list named a static archive "outside" the
system library roots, while the untested case is an archive inside those roots
because none is installed in the default library path. Corrected the adoption
report wording and confirmed the ExecPlan and original-issue assessments on
`939fe81` found no confirmed correctness defect or remaining implementation
omission. Remaining work: confirm the repair, request final approval, merge,
and reconcile issues 361, 863 and 709.

Revision 28, 2026-12-30: the ExecPlan Revision 27 assessment on `13e7efc`
(comment `8234182365`) found no confirmed production correctness defect and
asked to correct the adoption report's latest-run claim, which still named
`d119bcd` as the latest qualifying run although `939fe81` and `13e7efc` had
since passed hosted CI. The adoption report now cites run `52835334937` at
`13e7efc` as the latest qualifying run and keeps `52831503576` at `939fe81` and
`52825665953` at `d119bcd` as preceding rebased-head runs; the Status, EP-M5
progress and Outcomes records were aligned with it. Remaining work: observe the
CodeRabbit review of this head, renew the ExecPlan (Revision 28) and
original-issue assessments, request final approval, merge, and reconcile issues
361, 863 and 709.

Revision 29, 2026-12-30: CodeRabbit formal review `6566442994` on `0607c0d`
(14/14 pre-merge checks passed) reported two minor inline findings.
`5103039441`: the Status grouped runs `52818868284`, `52799708726` and
`52810265145` under the later 822/794 counts although they recorded 812 SQLite
and 784 PostgreSQL tests; the Status now gives those runs their own 812/784
counts. `5103039452`: the Status named `13e7efc` as the head awaiting review
while the Revision 28 record named the Revision 28 head; the Status now records
the completed review of `0607c0d` (review `6566442994`, with the two repairs in
this Revision 29 head) and hosted run `52837367454` at `0607c0d` (822/794
counts, `generate-coverage` steps `provider=external` with `setup-rust`
reporting `provider=github` for its own cache, CodeScene approved, local
`cs delta` clean). Remaining work: confirm the two repairs, renew the ExecPlan
(Revision 29) and original-issue assessments, request final approval, merge,
and reconcile issues 361, 863 and 709.

Revision 30, 2026-12-30: the ExecPlan Revision 29 and original-issue
assessments on `ef69638` (comments `8234741542` and `8234800915`) found no
confirmed production correctness defect or remaining implementation omission
and asked for two qualification-record corrections. First, the Status, Outcomes
and Revision 29 described run `52837367454` with `cache-provider: github`; the
log shows `setup-rust` used `provider=github` for its own cache while both
`generate-coverage` steps used `provider=external`, and the record now
distinguishes them without changing the workflow. Second, the adoption report
still called the `13e7efc` run the latest qualifying run; it now cites run
`52837367454` at `0607c0d` as the latest qualifying run and keeps `52835334937`
at `13e7efc`, `52831503576` at `939fe81` and `52825665953` at `d119bcd` as
preceding rebased-head runs. Remaining work: observe the CodeRabbit review of
this head, renew the ExecPlan (Revision 30) and original-issue assessments,
request final approval, merge, and reconcile issues 361, 863 and 709.

[^1]: <https://github.com/leynos/mxd/issues/905>

[^2]: <https://github.com/leynos/mxd/actions/runs/52613906598>

[^3]: <https://github.com/leynos/mxd/actions/runs/52671660584>

[^4]: <https://github.com/leynos/mxd/actions/runs/52702982237>

[^5]: <https://github.com/leynos/mxd/actions/runs/52784141316>

[^6]: <https://github.com/leynos/mxd/actions/runs/52799708726>

[^7]: <https://github.com/leynos/mxd/actions/runs/52818868284>

[^8]: <https://github.com/leynos/mxd/actions/runs/52825665953>

[^9]: <https://github.com/leynos/mxd/actions/runs/52835334937>

[^10]: <https://github.com/leynos/mxd/actions/runs/52837367454>
