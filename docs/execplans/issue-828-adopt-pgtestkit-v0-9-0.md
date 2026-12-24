# Adopt pgtestkit v0.9.0 as the embedded-PostgreSQL test harness (#828)

This ExecPlan is a living document. The sections `Constraints`, `Tolerances`,
`Risks`, `Progress`, `Surprises & Discoveries`, `Decision Log`, and
`Outcomes & Retrospective` must be kept up to date as work proceeds.

Status: IN REVIEW — merge pending

No `PLANS.md` was found in the repository root.

> **Current release (2026-12-23):** The branch now ships `pgtestkit` 0.9.1.
> The 0.9.0 implementation evidence and measurements in this plan and the
> postmortem remain historical records. The 0.9.1 upgrade updates the
> dependency and checksum manifest, restores the disabled-format contracts in
> PostgreSQL builds, and keeps the same harness design.

## Purpose / big picture

Move mxd's embedded-PostgreSQL test harness from `pg-embed-setup-unpriv` 0.7.0
to the published `pgtestkit` 0.9.0 release and evaluate the new library for
real-world downstream adoption. `pgtestkit` is the renamed continuation of
`pg-embed-setup-unpriv`; the two names share the 0.9.0 release code, and later
releases publish only `pgtestkit`.

Success is observable when:

- `Cargo.lock` contains exactly one resolved `pgtestkit` version, `0.9.0`,
  with no remaining `pg-embed-setup-unpriv` package and a single `ortho_config`
  version.
- Every cluster lifecycle verifies its `pg_worker` against the pinned official
  release digests before starting, including both coverage lanes and
  `make warm-postgres`, and an explicit `PG_EMBEDDED_WORKER` receives the same
  verification.
- The PostgreSQL suites pass with the PostgreSQL tests shown to have executed,
  and the workflow contracts reflect the `pgtestkit` names and worker contract.
- Both upstream guides are vendored from the verified `v0.9.0` commit with
  provenance, the superseded guides are retired, and repository-owned guidance
  records the harness requirements and migration scope.
- Representative before-and-after performance measurements are recorded, and
  the post-adoption postmortem reports documentation, performance, API
  flexibility, ergonomics, engineering outcomes and upstream recommendations.
- A draft pull request is opened, reviewed through CodeRabbit to equilibrium,
  and merged.

## Approved revision of 21 December 2026

The maintainer approved this revision before implementation. Verify the selected
`pg_worker` against the pinned release, including explicit
`PG_EMBEDDED_WORKER` overrides. Pass the verified absolute path explicitly to
pgtestkit. Never fall back to another executable on `PATH`. For shared clusters
publish a versioned copy without replacing an existing installation, verify
that copy before handoff and retain it through exit-time shutdown. Provisioning
must preserve an in-use install. Mid-run replacement and arbitrary concurrent
filesystem mutation are unsupported.

This supersedes the request to hash between pgtestkit's internal retries. Keep
the upstream shared singleton and retry loop intact. Retain the direct sync and
async per-attempt checks, fallback ownership and cleanup. Stop and report any
supported route that cannot preserve the installation.

Validate raw Cargo and Make entry points, both coverage lanes and
`make warm-postgres`. Exercise valid shared startup, template reuse and
cleanup, missing and mismatched selections before launch, and repeat
provisioning with an existing installation. Run the existing sequential gates
and request new assessments against the published plan and head. All other
acceptance criteria remain in force.

## Constraints

- Do not change the SQLite backend or its tests.
- Keep PostgreSQL opt-in through features; keep `validator --features postgres`
  building with `test-util` as a normal dependency.
- Preserve the shared cluster's process-lifetime ownership and exit-time
  shutdown with no leaked postmaster.
- Keep `PG_VERSION_REQ` unset by default; contract tests must keep enforcing
  that.
- Keep the binstalled tool version matched to the locked library version under
  the `pgtestkit` name.
- Keep template-database isolation, the slot-race retry policy and cached
  fallback from #668 working unless the assessment demonstrates they are
  superseded.
- Do not mutate the process environment. The `clippy.toml` ban on `set_var`
  and `remove_var` stays.
- Do not introduce speculative abstractions or depend on undocumented library
  internals.
- Keep every source file under 400 lines and use en-GB-oxendict spelling.
- Use source files, manifests, scripts, contracts and documentation from the
  published crate release; do not substitute an unreleased upstream checkout.

## Tolerances (exception triggers)

- Blocker: stop if the published `pgtestkit` 0.9.0 crate and the `v0.9.0` tag
  do not correspond, or if the release archive lacks `pg_worker`.
- Dependency: stop if adopting 0.9.0 requires a crate beyond the version bumps
  named in this plan.
- Validation: stop if the same gate fails twice without new diagnostics.
- Isolation: stop if default-parallel PostgreSQL runs show cross-test
  contamination rather than a throughput or connection-limit problem.
- Upstream: stop and escalate if a required capability is missing from the
  published release; a partial migration must not be presented as complete.

## Risks

- Risk: every lifecycle now launches `pg_worker`, so an unprovisioned worker
  fails coverage lanes with `WorkerBinaryMissing`. Severity: high. Likelihood:
  confirmed. Mitigation: binstall `pgtestkit@<locked>` installs both the setup
  binary and `pg_worker`; add contract checks and verify on a clean PATH.
- Risk: removing `ensure_worker_env` and `with_worker_guard` changes shared
  cluster environment handling. Severity: medium. Likelihood: low. Mitigation:
  0.9.0 passes the prepared environment in the worker request; keep ambient
  construction and verify the shared cluster survives process exit.
- Risk: the removed `ScopedEnv` and `with_worker_guard` APIs have no direct
  replacements. Severity: medium. Likelihood: confirmed. Mitigation: replace
  them with the documented injected-environment constructors only where tests
  inject configuration; the production harness reads the ambient environment.
- Risk: stale binary caches filled by older releases retain broken time-zone
  data. Severity: medium. Likelihood: low for fresh CI caches. Mitigation: test
  a fresh extraction with 0.9.0 and decide whether the `UTC` repair is still
  needed and document the finding.
- Risk: the slot-claim race upstream fixed in 0.7.0 makes the local retry and
  fallback redundant. Severity: low. Likelihood: confirmed. Mitigation: assess
  against the 0.9.0 claim-guard implementation and record the justification for
  any retained mechanism.
- Risk: the vendoring tool may alter protected regions or fail to pin relative
  links. Severity: medium. Likelihood: low. Mitigation: verify the checkout
  commit independently, inspect the diff against upstream, and run
  documentation gates.

## Surprises & Discoveries

- Observation: the published `pgtestkit` 0.9.0 crate checksum
  `be1bf85a822b7a7798c052977ab1936f4a7c945784401cb2a168e02ef46bd5b0` matches
  the crates.io metadata, and the `v0.9.0` annotated tag object
  `4092e89d3529cdf75c8140f19a6d421fbd01eab0` peels to commit
  `30f421f5ffa9647fd730bff33cf708223d4b7815`. The published crate's `src/` and
  `docs/` trees are byte-identical to that tag, and `.cargo_vcs_info.json`
  names the same commit. Evidence: independent `git ls-remote`, crate tarball
  SHA-256, and `diff -rq` against the checkout. Impact: the prerequisite is
  verified.
- Observation: the `pgtestkit-x86_64-unknown-linux-gnu-v0.9.0.tgz` release
  archive contains both `pgtestkit` and `pg_worker`, and
  `cargo binstall --no-confirm --install-path <dir> pgtestkit@0.9.0` installs
  both binaries. Evidence: archive listing and a test install. Impact: one
  binstall step can provision a version-aligned worker and setup binary.
- Observation: upstream changelog places the `.claim-guard` slot-claim
  ordering fix in 0.7.0, which this repository already uses. The local retry
  and cached fallback were added for the 0.6.3 race in #668. Impact: the
  assessment must decide whether to retain them as defence or retire them, with
  explicit rationale.
- Observation: `pgtestkit` 0.9.0 depends on `ortho_config` 0.12.0 with
  `json5`, `yaml` and `toml` features always enabled. Previously
  `pg-embed-setup-unpriv` 0.7.0 used a separate `ortho_config` 0.9.0 copy, so
  its features did not unify with mxd's 0.12.0. With one shared 0.12.0, Cargo
  unifies those features into a PostgreSQL test build: ortho_config parses
  JSON5 and YAML even when mxd's own `json5` and `yaml` features are off. The
  first full `make test-postgres` run failed four `disabled_formats` cases (161
  passed, 4 failed, 384 not run under fail-fast) for that reason. The mxd
  binary's non-test dependency graph does not include `pgtestkit`, so the
  shipped format surface is unchanged.

## Decision Log

- Decision: target the new package name `pgtestkit` 0.9.0, not the final
  old-name `pg-embed-setup-unpriv` 0.9.0. Rationale: the old name exists only
  for consumers unable to rename, and this repository is adopting the new name.
  Date/Author: 2026-12-17.

- Decision: vendor both guides with `vendor_tagged_guides_cli.py` rather than
  by hand. Rationale: it pins relative links to the release commit and inserts
  the canonical provenance note. Date/Author: 2026-12-17.

- Decision: retain the slot-contention retry and cached fallback in
  `test-util/src/postgres/{embedded,shared}.rs` and link them to
  [leynos/pg-embed-setup-unpriv#516](https://github.com/leynos/pg-embed-setup-unpriv/issues/516).
  Rationale: the `.claim-guard` ordering fix is present in 0.9.0 source, but
  #516 is still open and has no confirming cross-process test or typed
  slot-contention error; the issue's acceptance criterion removes the retry
  only if #516 confirms the fix. Date/Author: 2026-12-17.

- Decision: remove the `warm-postgres` UTC/UCT timezone repair. Rationale: a
  fresh extraction by the matching 0.9.0 `pg_worker` of PostgreSQL 19.0.0
  contains `share/timezone/UTC`, `UTC`, `UCT` and `Etc/UTC` as regular files,
  and a probe connection is recorded below. Date/Author: 2026-12-17. Superseded
  2026-12-18: fresh extractions need no repair, but an existing incomplete
  cache entry with `.complete` and `bin/` is trusted by `pgtestkit` and could
  still lack `UTC`; see the cache-verification decision below.

- Decision: check worker alignment indirectly with
  `make check-pgtestkit-tools` (locked version from `Cargo.lock` equals
  `pgtestkit --version`, and an executable `pg_worker` is resolved from
  `PG_EMBEDDED_WORKER` or `PATH`; when resolved from `PATH` it must be in the
  same directory as the verified `pgtestkit`). Rationale: `pg_worker` rejects
  `--version` and `--help`, so the single `cargo binstall pgtestkit@<locked>`
  archive is the only alignment boundary the release offers; requiring
  co-location prevents a stale ambient worker from running the extraction.
  Upstream issue
  [#522](https://github.com/leynos/pg-embed-setup-unpriv/issues/522) tracks a
  worker version query. Date/Author: 2026-12-17. Revised 2026-12-18:
  `PG_EMBEDDED_WORKER` no longer bypasses the co-location check; it may only
  name the sibling `pg_worker`. The worker still has no version query, so this
  is explicitly an indirect provenance proxy and the limitation is accepted in
  the postmortem, with #522 tracking direct verification. Superseded
  2026-12-20: the worker is checked by SHA-256 against the pinned official
  v0.9.0 release binary digests in
  `test-util/src/postgres/pgtestkit-release-checksums.txt`. The Make preflight
  verifies the setup binary's version and both release digests, and the harness
  repeats the worker digest check before any cluster start, so raw Cargo runs
  and explicit `PG_EMBEDDED_WORKER` selections are covered too. A matching
  release worker is accepted wherever `PG_EMBEDDED_WORKER` points; a different
  release or source-built worker is rejected. A contract test keeps the
  manifest version aligned with `Cargo.lock`; #522 remains an ergonomics
  request for a direct worker version query.

- Decision: keep `pgtestkit::test_support::hash_directory` for the template key.
  Rationale: the users' guide documents that path; upstream issue
  [#525](https://github.com/leynos/pg-embed-setup-unpriv/issues/525) proposes a
  documented re-export. Date/Author: 2026-12-17. Superseded 2026-12-18: the
  hidden module is not used; the template key now derives from the embedded
  Diesel migrations through the public `diesel::migration::MigrationSource` API
  (latest migration version and count). This removes the hidden-API exception
  rather than accepting it.

- Decision: preserve stale-cache protection in `warm-postgres` with
  `scripts/verify-pgtestkit-cache.sh`. Rationale: `pgtestkit` reuses a cache
  entry holding `.complete` and `bin/` without checking timezone data, and
  older skip-hard-link extractions can leave `share/timezone/UTC` missing or
  dangling while `UCT` exists. The script repairs a missing or dangling `UTC`
  alias from `UCT` (including through a symlinked cache root), accepts a
  resolvable symlink, and otherwise fails with the exact `rm -rf` recovery
  command; it also rejects an empty or lock-only cache and a missing throwaway
  install root. Date/Author: 2026-12-18.

- Decision: measure local before-and-after performance on the same host with
  the baseline source at `3657c9d` and its `pg-embed-setup-unpriv` 0.7.0 helper
  pair against the migrated tree and `pgtestkit` 0.9.0 helper pair, repeating
  warm cache runs and recording cold cache conditions separately. Rationale: CI
  lane timings and the earlier other-repository probe are not controlled
  comparisons; repeated local runs under identical cache and parallelism
  conditions give the evidence the issue requests, while CI remains reported as
  non-controlled. Date/Author: 2026-12-18.

- Decision: exclude `cli_tests/disabled_formats.rs` from PostgreSQL test
  builds and document why in `docs/design.md`. Rationale: `pgtestkit`
  unconditionally enables `ortho_config`'s `json5`, `yaml` and `toml` features,
  which Cargo unifies into the single 0.12.0 dependency in that test graph, so
  those formats parse even with mxd's features off; the contracts still run in
  sqlite, wireframe-only and format-feature lanes. Date/Author: 2026-12-18.

## Progress

- [x] (2026-12-22) Observe retry decisions through an injected callback and
  report cache outcomes separately from initialization. Supply the verifier at
  strategy selection and name the cache creation and mode changes.

- [x] (2026-12-22) Pass one captured verifier through the primary shared
  handoff and any slot-contention fallback. Check that a verifier rejection
  takes precedence over a valid ambient worker. Keep the upstream singleton,
  fallback cache, bounded direct retries and shutdown hook intact.

- [x] (2026-12-22) Reject private existing cache directories without widening
  access. Pass captured lifecycle inputs into provisioning and resolve the
  cache base once before publishing or verifying the worker.

- [x] (2026-12-22) Rebase 27 commits onto `fc597e0` after #832. Retain the
  worker preflight and the upstream removal of the UI timeout proof target from
  `.PHONY`. The range comparison showed only that overlap. Preserve the
  original performance baseline and refresh the engineering delta.

- [x] (2026-12-22) Record initial direct provisioning failures outside the
  retry loop. Retain both diagnostic streams on probe timeout and skip quoted
  here-document input before joining continued commands. Join unquoted body
  continuations before matching delimiters. Exercise generated release,
  delimiter and comment combinations.

- [x] (2026-12-21) Formal review found that preparation errors could bypass
  the existing terminal measurement. Preserve that measurement and exercise the
  retry policy through a local recorder. Check the setup digest before
  executing the binary and bound child probes. Cover workflow comment and
  here-document handling.

- [x] (2026-12-21) Separate provisioning from read-only attempt checks.
  Inject configuration at lifecycle entry and separate retry telemetry. Run all
  PostgreSQL harness unit tests, including template version fixtures, worker
  properties and the fallback shutdown regression. Invoke cache repair
  explicitly before read-only verification.

- [x] (2026-12-21) Reproduced rejection of a newly created root cache under
  umask `0002`. Request directory mode `0755` at creation and retain unsafe
  existing-directory rejection. Reconcile engineering counts against `3657c9d`.

### Mapped-root regression procedure

Use a fresh multi-ID `podman unshare` namespace on Linux. Bind a fresh
mode-0755 directory over `/var/cache` inside the namespace only. Set `HOME` to
a mode-0700 directory containing the pinned worker and point
`PG_EMBEDDED_WORKER` there. Give `nobody` a writable copy of the PostgreSQL
binary cache and set `PG_BINARY_CACHE_DIR` to that copy. Set `umask 0002`
before running the PostgreSQL integration test executable twice with
`--exact template_database_name_tracks_embedded_migrations`. Require both runs
to pass, an unchanged worker inode under `/var/cache/mxd-pgtestkit`, and
execute access as `nobody`. In a fresh namespace pre-create the cache directory
with mode `0775` and require rejection before bootstrap.

### Delivery record

- [x] (2026-12-21) Restored backend validation and made the root worker
  traversable by `nobody`. Verified warm-up and two separate real template
  starts under `podman unshare`, with a private home and isolated `/var/cache`.
  The worker retained its inode. Host root was not tested. The local sequence
  passed with 548 PostgreSQL and 19 worker tests.

- [x] (2026-12-21) Recorded the revised installation contract before editing
  implementation. Pass verified versioned paths to explicit constructors and
  `shared_cluster_handle_with`. Preserve the upstream retry loop.

- [x] (2026-12-21) Split manifest row validation and remove the process-wide
  worker verification cache. Check the selected file on direct startup and
  after each slot contention delay. Exercise replacement during synchronous and
  asynchronous retries and rejection by the direct cluster helper.

- [x] (2026-12-17) Confirmed the `pgtestkit` 0.9.0 crates.io checksum, the
  annotated tag object and peeled commit, crate/source correspondence, and
  release-archive contents including `pg_worker`.
- [x] (2026-12-17) Renamed the branch to
  `issue-828-adopt-pgtestkit-v0-9-0`, set its `origin/` tracking branch, and
  renamed the Lody session.
- [x] (2026-12-17) Vendored `docs/pgtestkit-users-guide.md` and
  `docs/pgtestkit-v0-9-0-migration-guide.md` from commit
  `30f421f5ffa9647fd730bff33cf708223d4b7815` using `agent-helper-scripts` at
  `170c087825e98aae753c671ecee79a262264aa64`.
- [x] (2026-12-17) Record CI baseline measurements and prove the fresh
  extraction time-zone behaviour and the upstream claim-guard ordering.
- [x] (2026-12-17) Complete the harness surface assessment and document
  requirements and scope in this plan and the repository-owned docs.
- [x] (2026-12-17) Implement the dependency, code, worker and workflow changes
  in commit `8fb9534`.
- [x] (2026-12-18) Verify correctness, behavioural equivalence and test
  execution locally, including the full PostgreSQL suite, the other test
  targets, and the formatting, typecheck and lint gates.
- [x] (2026-12-18) Evaluate performance before and after locally and record the
  CI baseline and the after-measurement limitations in the postmortem.
  Controlled warm-up, full PostgreSQL suite (3 repetitions per side), focused
  provisioning (4 workloads × 5 repetitions per side) and parallel/serial
  contention (4-test subset × 3 repetitions per side) measurements are complete
  against the `3657c9d` baseline snapshot; results are in the postmortem
  Performance section.
- [x] (2026-12-17) Publish the post-adoption postmortem at
  `docs/postmortems/pgtestkit-v0-9-0-adoption.md` and record upstream findings.
- [x] (2026-12-20) Address the first CodeRabbit assessments (assessment-repair
  commit on top of `59e6730`): verify and repair legacy cache timezone states,
  make the worker check refuse an out-of-tree `PG_EMBEDDED_WORKER`, replace the
  hidden `hash_directory` import with public Diesel migration metadata, record
  controlled local performance measurements, and record clean-install/root/
  push-only verification outcomes.
- [x] (2026-12-20) Address the second CodeRabbit assessments (on `df6cf99`):
  split the workflow contract tests so every source file stays under 400 lines,
  and correct the template documentation to state that `new_from_template`
  clones a reset, empty `public` schema with no migrations applied and that
  migration metadata only keys the template name.
- [x] (2026-12-20) Address the third CodeRabbit assessments (on `90f5c43`):
  rebase the branch onto `main` `3657c9d` so the stale-base modification to
  `tests/dependabot_policy/test_dependabot_policy.py` is no longer in the
  pull-request diff. The original-issue assessment accepted the adoption with
  the recorded worker-version exception and found no other in-scope defect.
- [x] (2026-12-20) Address the formal CodeRabbit review at `4d97bec`: state the
  worker-version limit in design and user documentation, keep the vendored
  migration guide's upstream wording under a recorded style exception, mark the
  users' guide setup example and route it through `make warm-postgres`, make
  the ambient shadowing fixture create a matching sibling worker, and parse
  executable shell commands in the workflow installation contract.
- [x] (2026-12-20) Address the CodeRabbit reconciliation and assessment
  findings at `0051338`: replace sibling-directory worker co-location with
  pinned official release SHA-256 verification in
  `scripts/verify-pgtestkit-tools.sh` and the per-attempt runtime check in
  `test-util/src/postgres/worker.rs`, correct the Makefile help text, add
  matching/mismatched worker, setup-digest, manifest and lifecycle entry-point
  tests, keep worker file access capability-scoped through `fixture_fs`
  helpers, and update repository documentation.
- [x] Open draft [PR #831](https://github.com/leynos/mxd/pull/831) and mark
  it ready for review after validation.
- [x] (2026-12-22) Run full local gates on `b824e74`. All passed, including
  334 workflow contracts, 548 PostgreSQL tests and 53 harness tests. The
  [hosted run](https://github.com/leynos/mxd/actions/runs/50977294835) passed
  all three required checks. Python CodeQL analyses `2459775607` (head) and
  `2458887439` (base) used matching configuration and reported no errors.
- [ ] Reconcile the final CodeRabbit review and verify the published head.
- [ ] Squash-merge #831 and verify the landing and main coverage run.

## Outcomes & Retrospective

### Baseline measurements (recorded 2026-12-17)

- Repository revision at start: `169c02f45033540140e34b2daadd628a2bf54cf9`
  (`main`). Branch `issue-828-adopt-pgtestkit-v0-9-0` starts from it.
- Locked dependency before adoption: `pg-embed-setup-unpriv` 0.7.0 with
  `ortho_config` 0.9.0 alongside the workspace's 0.12.0.
- CI baseline from GitHub Actions step timestamps:
  - `main` run `49936266038`, job `coverage-upload`:
    `Install pg-embed-setup-unpriv` 1 s (23:58:26-23:58:27), `Download the
    embedded PostgreSQL binaries` 17 s (23:58:27-23:58:44), `Generate coverage
    for Postgres` 115 s (23:58:44-00:00:39). Whole job 23:55:23-00:01:00.
  - green PR run `49929780939`, job `coverage`:
    `Install pg-embed-setup-unpriv` 3 s (23:28:38-23:28:41), `Download the
    embedded PostgreSQL binaries` 28 s (23:28:41-23:29:09), `Generate coverage
    for Postgres` 192 s (23:29:09-23:32:21). Whole job 23:16:45-23:33:12.
- Local baseline `make test-postgres` (initially attempted as a cold build):
  the first cold-build attempt was stopped by the background task time limit
  while still compiling (compile-admission queue congestion). A prebuilt
  baseline target for the `git archive 3657c9d` snapshot later completed, and
  the controlled baseline suite runs in the Performance section of the
  postmortem are the recorded baseline (three repetitions; 549 tests each, one
  host-load wireframe startup failure in repetition 2).

### Assessment repair outcomes (assessment-repair commit on top of 59e6730, 2026-12-20)

- Legacy cache: new `scripts/verify-pgtestkit-cache.sh` (90 lines) validates
  the binary cache and throwaway install tree after `make warm-postgres`,
  repairs a missing or dangling `share/timezone/UTC` alias from `UCT`
  (including through a symlinked cache root), accepts a resolvable alias, and
  fails with the exact `rm -rf` recovery command for an unrepairable entry or
  tree. The full-suite cold/warm runs on both sides left fresh 0.9.0
  extractions with regular `UTC`/`UCT`/`Etc/UTC` files, so the repair path is
  covered by contract tests rather than by a fresh extraction.
- Worker check: `make check-pgtestkit-tools` now requires the resolved
  `pg_worker` to be an executable named `pg_worker` in the verified `pgtestkit`
  binary's canonical directory even when `PG_EMBEDDED_WORKER` is set; the
  variable may only select that sibling. The comparison follows symlinks
  (`pwd -P`). Because the worker has no version query, the check is documented
  as an indirect provenance proxy and accepted as a limitation (upstream #522);
  it runs for `make test-postgres` and `make warm-postgres` only. (Superseded
  2026-12-20 by the pinned-release checksum verification recorded under Fourth
  assessment repair outcomes.)
- Public API: `test-util/src/postgres/common.rs` derives the template key
  `template_<latest_migration_version>_<migration_count>` from
  `mxd::db::MIGRATIONS` through the public Diesel
  `diesel::migration::{Migration, MigrationSource}` API instead of
  `pgtestkit::test_support::hash_directory`. An integration test in
  `tests/postgres_harness_isolation.rs` asserts that the shared cluster holds
  `template_00000000000007_8` (8 embedded migrations, latest version
  `00000000000007`); the unit test first added in `test-util` was removed
  because `make test-postgres` runs the root package only.
- Controlled performance: baseline snapshot (`git archive 3657c9d`, matching
  the pull-request base) with the published 0.7.0 helper pair against the
  migrated tree with the 0.9.0 pair. Warm-up, three cold and five warm
  repetitions per side:
  - cold median 21.731 s baseline (22.356, 21.731, 19.487) versus 20.337 s
    after (20.449, 20.337, 18.819);
  - warm median 1.232 s baseline (1.181, 1.294, 1.099, 1.565, 1.232) versus
    1.232 s after (1.258, 1.182, 1.232, 1.216, 1.488);
  - cold peak descendant RSS sum median 117,128 KB baseline versus
    124,224 KB after; single-process peaks 85,156 KB versus 86,108 KB;
  - cache 119 MB both sides; warm throwaway tree 119 MB (install only)
    baseline versus 158 MB (119 MB install plus 40 MB initialized data
    directory) after.
- Controlled full PostgreSQL suite, three repetitions per side at default
  parallelism, fresh `PG_EMBED_ROOT` each run:
  - baseline nextest wall 23.077, 18.117, 35.186 s (median 23.077) with 549
    tests per run; repetition 2 failed one host-load wireframe test-server
    startup (`wireframe_xor_compat_xor_encoded_login_succeeds`, 548/549), the
    other two passed 549/549;
  - after nextest wall 25.380, 20.758, 80.801 s (median 25.380) with 546 tests
    passing in every run (the four postgres-excluded `disabled_formats` cases
    removed, template integration test added); repetition 3 ran during a host
    load spike to 112;
  - medians baseline / after: sum of test times 340.031 / 390.969 s, longest
    test 7.271 / 9.937 s, average concurrency 14.73 / 15.40, peak descendant
    RSS sum 1,659,360 / 1,944,876 KB; 0 leftover processes both sides, root
    119 MB baseline versus 174 MB after (one after repetition had one leftover
    async-cluster `base` directory, consistent with the documented async-drop
    caveat).
- Controlled focused provisioning, five repetitions per side, fresh
  `PG_EMBED_ROOT` each run (test time median baseline / after):
  - fresh-cluster UTC 1.880 / 6.995 s (baseline load 33.8–36.7, after
    33.4–62.7);
  - two-cluster isolation 9.214 / 3.734 s (baseline load 69.8–76.6, after
    53.8–69.0; baseline range 3.991–20.590 s);
  - template clone + force drop 2.818 / 2.310 s;
  - admin 2.386 / 2.662 s;
  - all focused runs passed with 0 leftovers; root 119 MB both sides; peak RSS
    about 120–166 MB for one live cluster and 198–259 MB for two.
- Controlled contention subset (UTC, isolation, template drop, admin), three
  repetitions per side, parallel versus `--jobs 1`:
  - parallel median process wall 6.365 s baseline versus 6.819 s after; serial
    median 11.046 versus 11.560 s; parallel/serial wall ratio 1.74× baseline
    and 1.70× after;
  - peak postmasters 4 parallel versus 2 serial; 0 leftovers; first parallel
    repetition on each side coincided with host load 74–79 and took 19–24 s,
    showing host-load startup contention rather than a test lock or serializing
    group (the postgres nextest profile has neither on either side).
- Clean-install verification:
  `cargo binstall --no-confirm --install-path <dir> pgtestkit@0.9.0` into a
  fresh directory installed `pg_worker` and `pgtestkit` in 3.844 s; a
  `make warm-postgres` with a temporary HOME directory and fresh cache resolved
  those binaries and passed the cache verification script.
- Root-mode evidence: `sudo -n true` reports `sudo: a password is required`;
  `unshare --user --map-root-user` yields uid 0 inside the namespace but
  `su nobody` and Python `os.setgroups` fail with EPERM. The later multi-ID
  Podman probe supersedes this earlier limitation.

- Commit `8fb9534` migrated `test-util` to `pgtestkit` 0.9.0, regenerated
  `Cargo.lock` (one `pgtestkit` 0.9.0, one `ortho_config` 0.12.0, no
  `pg-embed-setup-unpriv`), removed the `ensure_worker_env` and
  `with_worker_guard` calls, switched to
  `pgtestkit::fixtures::shared_cluster_handle`, renamed the setup binary to
  `pgtestkit` and the Makefile target/contracts, added
  `make check-pgtestkit-tools`, and removed the timezone repair.
- The fresh `pgtestkit` 0.9.0 extraction of PostgreSQL 19.0.0 has regular files
  `share/timezone/UTC`, `share/timezone/UCT` and `share/timezone/Etc/UTC` in
  the binary cache (`/home/leynos/.cache/pgtestkit-828-cold/binaries/19.0.0`).
  The upstream claim-guard ordering is present in
  `src/bootstrap/prepare/cluster_slot/mod.rs` (`claim_slot_with_hooks` acquires
  `.claim-guard` before `sweep` and `lock_new_slot`); upstream #516 remains
  open, so the local retry/fallback is retained and linked to it.
- Local workflow contract modules (`test_embedded_postgres.py`,
  `test_postgres_make_targets.py`, `test_binstall_token.py`,
  `test_binstall_token_execution.py`) all pass: 57 passed before the final ruff
  formatting, 34 passed for the two postgres modules after formatting.
- `make check-pgtestkit-tools` passes with the installed `pgtestkit 0.9.0` and
  the matching `pg_worker` in the same directory; it fails in tests for setup
  version drift, a missing worker, a `pg_worker` shadowing from another
  directory on `PATH`, and an out-of-tree `PG_EMBEDDED_WORKER`.
- `make typecheck-postgres` passed (exit 0) on the migrated tree; the run took
  59 m 36 s because the shared compile-admission queue was congested.
- Diesel UTC probe on 0.9.0: the standalone probe in
  `/home/leynos/.cache/pgtestkit-828-diesel-probe` (`pgtestkit = "=0.9.0"` with
  `async-api`, Diesel 2.3 `postgres`) started a cluster via
  `TestCluster::new_split`, connected with `PgConnection::establish`, ran
  `SET TIME ZONE 'UTC'` and `SELECT current_setting('TimeZone')` against the
  fresh cache `/home/leynos/.cache/pgtestkit-828-perf-valid` with the matching
  0.9.0 worker. It printed `timezone=UTC` and exited 0; no postmaster remained
  afterwards. The build waited 39 m 38 s in compile admission before running.
- The baseline snapshot's prebuilt target was completed and the controlled
  baseline suite runs completed: 549 tests per run (all 3 repetitions), nextest
  wall 23.077 s / 18.117 s / 35.186 s, with one host-load wireframe startup
  failure in repetition 2; see the postmortem Performance section. The earlier
  cold-build attempt was stopped by the background task time limit while still
  compiling, and the CI step timestamps above are the recorded CI baseline.
- Vendoring reproducibility: re-running the recorded
  `vendor_tagged_guides_cli.py` invocation produced byte-identical output; the
  SHA-256 hashes match `docs/pgtestkit-v0-9-0-provenance.md`.
- Documentation and contract gates that do not compile Rust pass on the
  current tree: `make check-fmt` (cargo fmt check + mdtablefix),
  `make spelling`, `make markdownlint` (0 issues in 85 files), `make nixie`
  (all diagrams valid), `make interrogate` (100%), and
  `make test-workflow-contracts` (301 passed).
- Final local gate run on the assessment-repair tree (2026-12-20, sequential
  with `/tmp/gate-issue-828-*.out` logs):
  - `make check-fmt` passed; `make markdownlint` 0 issues in 85 files;
    `make nixie` all diagrams valid; `make test-workflow-contracts` 301 passed;
    `make check-locked` passed.
  - `make typecheck` passed all three feature sets (2,307 s shared-admission
    time); `make lint` passed (interrogate 100% over 546 definitions, Clippy and
    Whitaker for all three feature sets; 5,760 s shared-admission time).
  - `make test-postgres` passed 546/546 in 29.5 s nextest time, including
    `template_database_name_tracks_embedded_migrations` and the PostgreSQL-named
    tests; `make test-sqlite` 633/633; `make test-wireframe-only` 606/606;
    `make test-rstest-bdd-ui` 3/3; `make test-verification` 69 passed with 1
    pre-existing skip; `make test-fuzz-harness` 8/8; `make test-concurrency` 7/7
    plus 7 doctests; `make test-members` 28/28; `make test-doc` passed all 7
    documentation suites.
  - `make test-rstest-bdd-ui` ran with the worktree-default `target/` because
    its trybuild fixtures resolve feature-file paths relative to the Cargo
    target directory; an earlier attempt with `CARGO_TARGET_DIR` outside the
    worktree failed for that path reason only and is superseded.
- Local `make warm-postgres` with the matching 0.9.0 `pgtestkit`/`pg_worker`
  pair (the worker named with `PG_EMBEDDED_WORKER`) measured 23 s with a cold
  cache (119 MB binary cache, 157 MB throwaway install/data tree, 2,753 files
  extracted including `share/timezone/UTC` and `UCT`) and 1 s with a populated
  cache. An earlier anonymous cold run hit GitHub HTTP 403 from the API, so
  local cold warming needs `GITHUB_TOKEN`; details and caveats are in the
  postmortem.
- Stale worker discovery (2026-12-17): the Makefile prepends
  `$(HOME)/.cargo/bin` to `PATH`, so a residual 0.5.2 `pg_worker` from the old
  package was executed instead of the matching 0.9.0 worker in the install
  directory even when the caller prepended it. The old worker's extractor
  skipped tar hard links, producing 2,500 instead of 2,753 files with
  `share/timezone/UTC`, `UCT` and `Etc/UTC` missing.
  `make check-pgtestkit-tools` then required the resolved `pg_worker` to be the
  executable named `pg_worker` beside the verified `pgtestkit` binary, even when
  `PG_EMBEDDED_WORKER` was set; contract tests cover the shadowing and
  out-of-tree environment cases. That rule was later superseded by pinned
  release SHA-256 verification, which accepts a matching explicit worker
  anywhere.
- Related mxd work was closed with evidence: #526 (no `file_serial` remains and
  the postgres profile has no serializing group), #148 (the old
  `postgres-setup-unpriv` crate is gone), and PRs #117 and #121
  (`POSTGRES_TEST_URL` is rejected by the current design and contracts). #315
  and #218 remain independent.
- PostgreSQL suite verification (2026-12-18): `make test-postgres` with the
  matching 0.9.0 worker and populated cache passed 545 tests, 0 failed, 0
  skipped across 37 binaries in 18.8 s of nextest test time (23 s warm
  invocation), including the PostgreSQL-named tests and
  `postgres_harness_isolation`, `postgres_force_drop_cleanup`, and
  `admin_postgres`. The first full run failed four `disabled_formats` tests
  because `pgtestkit`'s unconditional `ortho_config` format features unify into
  mxd's single 0.12.0 dependency (upstream #531); the module is now excluded
  from postgres builds and the feature unification is documented in
  `docs/design.md`. The sqlite and format-feature lanes still exercise those
  contracts. No postmaster remained after the run; dead slot lock/pgpass files
  remain for the next sweep and the documented best-effort async drop can leave
  one slot data directory until then.
- Full local gate run on `206a3ac` (2026-12-18, shared compile admission heavily
  loaded; durations include compile-queue waits):
  - `make check-fmt` passed (10 s); `make typecheck` passed (1,798 s);
    `make lint` passed (6,555 s, interrogate 100%).
  - `make test-postgres` passed 545/545 in 17.5 s of nextest time (21 s warm
    invocation) after one rerun. The first run in this gate series had one
    startup failure in
    `wireframe_xor_compat_xor_encoded_news_article_body_is_accepted` with no
    underlying cause recorded beneath `failed to start wireframe test server`
    on the shared host at load average 14.7; the scenario passed standalone
    three times and in the two earlier full-suite runs (545/545), and the
    rerun passed 545/545.
  - `make test-sqlite` 633/633; `make test-wireframe-only` 606/606;
    `make test-rstest-bdd-ui` 3/3; `make test-verification` 69 passed, 1 skipped
    (pre-existing skip); `make test-fuzz-harness` 8/8; `make test-concurrency`
    7/7 plus 7 doctests; `make test-members` 28/28; `make test-doc` passed all
    documentation suites.
  - `make markdownlint` 0 issues in 84 files; `make nixie` all diagrams valid;
    `make test-workflow-contracts` 295 passed; `make check-locked` passed.
- Draft pull request #831 opened at head `c4daf8b` (base `3657c9d`). Hosted
  pull-request run `50373215444` passed every check, including the `coverage`
  job: `Install pgtestkit` 4 s, `Download the embedded PostgreSQL binaries` 21
  s, `Generate coverage for Postgres` 252 s with nextest reporting 709 tests
  run, 709 passed, 1 skipped; the job log shows `admin_postgres` and
  `postgres_harness_isolation` passing. CodeRabbit review findings were
  addressed in `c4daf8b` and the documentation/Python gates rerun (workflow
  contracts 296 passed).
- Upstream findings were filed or confirmed:
  [#521](https://github.com/leynos/pg-embed-setup-unpriv/issues/521)
  (`ensure_worker_env` removal),
  [#522](https://github.com/leynos/pg-embed-setup-unpriv/issues/522)
  (`pg_worker --version`),
  [#524](https://github.com/leynos/pg-embed-setup-unpriv/issues/524)
  (cross-release upgrade index),
  [#525](https://github.com/leynos/pg-embed-setup-unpriv/issues/525) (documented
  `hash_directory` path),
  [#526](https://github.com/leynos/pg-embed-setup-unpriv/issues/526)
  (setup-only CLI worker requirement and error hint), and
  [#531](https://github.com/leynos/pg-embed-setup-unpriv/issues/531)
  (`ortho_config` format features always enabled on a shared 0.12.0 graph). The
  adoption postmortem links each finding with evidence.

### Second assessment repair outcomes (on top of `df6cf99`, 2026-12-20)

The second CodeRabbit assessments (`pr831-execplan-20261220-df6cf99` and
`pr831-original-issue-20261220-df6cf99`) confirmed the first-round repairs and
left two items:

- Source-file length: `tests/workflow_contracts/test_postgres_make_targets.py`
  had exactly 400 lines, while the plan requires every source file to stay
  under 400 lines. The file is split by concern: the recipe assertions remain in
  `test_postgres_make_targets.py` (51 lines), the warm-up/cache/worker
  assertions move to `test_pgtestkit_warm_cache.py` (178 lines), and shared
  Make probes and fake-host builders move to `pgtestkit_make_support.py` (188
  lines). The same 21 contract cases run, and the developer guide records the
  new file layout.
- Template documentation: `PostgresTestDb::new_from_template()` passes
  `reset_postgres_db`, so the template holds an empty `public` schema and no
  migrations are applied. The doc comments in `embedded.rs` and `common.rs`,
  the template row in the harness site table above, and the developers' guide
  now state that the embedded Diesel migration metadata supplies only the
  template cache-key name. The template setup error message now says
  `template setup failed` and the isolation test's module comment no longer
  implies a stale migrated schema.

Both assessments also recorded the previously accepted limitations: the worker
check is indirect because `pg_worker` has no version query (upstream #522), raw
cargo invocations bypass the Make check, root privilege mode remains
unverified, and the fresh-cluster UTC timing difference is not attributed
because host load varied and the in-process versus subprocess worker execution
mode is a hypothesis. (The worker-check and raw-Cargo limitations are
superseded by the pinned-release checksum verification recorded under Fourth
assessment repair outcomes; the later Podman probe covers privilege drop.
Timing attribution remains unchanged.)

Final local gate run on the pre-rebase tree (2026-12-20, head `90f5c43`,
sequential, logs `/tmp/gate2-*.out`): `make check-fmt` passed;
`make markdownlint` 0 issues in 85 files; `make nixie` all diagrams valid;
`make spelling` passed; `make test-workflow-contracts` 301 passed;
`make check-locked` passed; `make typecheck` passed all three feature sets;
`make lint` passed (interrogate 100% over 548 definitions, Clippy and Whitaker
for all three feature sets); `make test-postgres` passed 546/546 in 23.6 s
nextest time; `make test-sqlite` 633/633 in 7.3 s; `make test-wireframe-only`
606/606 in 7.0 s; `make test-rstest-bdd-ui` 3/3 in 61.8 s nextest time
(worktree-default `target/`); `make test-verification` 69 passed with 1
pre-existing skip; `make test-fuzz-harness` 8/8; `make test-concurrency` 7/7
plus 7 doctests; `make test-members` 28/28; `make test-doc` passed all 7
documentation suites. The combined run of the eight Rust test targets plus
`make fetch` took 1,952 s including shared compile-admission waiting; the UI
target took 145 s.

### Third assessment repair outcomes (rebase onto `3657c9d`, 2026-12-20)

The third CodeRabbit assessments (`pr831-execplan-20261220-90f5c43` and
`pr831-original-issue-20261220-90f5c43`) were requested at head `90f5c43`. The
original-issue assessment found the adoption substantially implemented, with
only the previously accepted worker-version exception, and no other in-scope
correctness defect. The ExecPlan assessment kept one plan constraint:
`tests/dependabot_policy/test_dependabot_policy.py` was modified by the
pull-request diff and exceeded 400 lines.

The file was not changed by this work. The branch had been cut from `169c02f`,
while the pull-request base had advanced to `3657c9d`, where `#829` changed
that pre-existing 495-line file. The branch diff against the live base
therefore showed a reversal of `#829` and kept the file over the line limit.
The branch was rebased cleanly onto `3657c9d` (14 commits replayed; initial
rebased head `040d19d`, followed by documentation and review-repair commits).
The file is now identical to `main` at 495 lines and is absent from the
pull-request diff. All in-scope file deltas and the harness behaviour are
unchanged.

Rebased-tree local gate rerun (2026-12-20, sequential, logs `/tmp/gate3-*.out`):
`make check-fmt` passed (4 s); `make markdownlint` 0 issues in 85 files (12 s);
`make nixie` all diagrams valid (2 s); `make spelling` passed (9 s);
`make test-workflow-contracts` 301 passed (10 s); `make check-locked` passed (1
s); `make typecheck` passed all three feature sets (9 s); `make lint` passed
(249 s; interrogate 100% over 548 definitions, Clippy and Whitaker for all
three feature sets); `make test-postgres` passed 546/546 in 21.3 s nextest time;
`make test-sqlite` 633/633 in 7.5 s; `make test-wireframe-only` 606/606 in 7.4
s; `make test-verification` 69 passed with 1 pre-existing skip;
`make test-fuzz-harness` 8/8; `make test-concurrency` 7/7 plus 7 doctests;
`make test-members` 28/28; `make test-doc` passed all 7 documentation suites
(18 doctests, 11 ignored); `make test-rstest-bdd-ui` 3/3 in 61 s
(worktree-default `target/`). The eight Rust test targets plus `make fetch`
took 327 s; the full gate series took 684 s.

### Formal CodeRabbit review repair outcomes (2026-12-20)

The formal CodeRabbit review at head `4d97bec` (review `6428728611`) requested
changes with six inline findings and a pre-merge Linked Issues warning. The
review-repair commit addresses them:

- `docs/design.md` now says a matching worker is required, not guaranteed: that
  review-repair revision compared the setup binary with `Cargo.lock` and
  verified worker co-location, but could not verify the worker's version because
  `pg_worker` has no version query, and raw Cargo invocations bypassed the
  check (upstream #522). `README.md` stated the same limit. The later
  assessment repair below replaced co-location with pinned release digest
  verification and added a runtime check for raw Cargo runs.
- The vendored `docs/pgtestkit-v0-9-0-migration-guide.md` retains upstream
  prose, including second-person wording, so its imported hash stays
  reproducible. `docs/documentation-style-guide.md` now exempts vendored
  upstream guides, and `docs/pgtestkit-v0-9-0-provenance.md` records this
  exception.
- `docs/users-guide.md` replaces the direct `pgtestkit` setup command with
  `make warm-postgres`, after setting `PG_BINARY_CACHE_DIR`, and marks the
  changed example `<!-- tested-example: users-guide-warm-postgres -->`.
- `tests/workflow_contracts/pgtestkit_make_support.py`'s ambient layout now
  creates both the matching sibling `pg_worker` beside the setup binary and a
  stale ambient worker in `~/.cargo/bin`; the shadowing test asserts the
  location-mismatch diagnostic, and the outside-worker test also has a valid
  sibling.
- New `tests/workflow_contracts/workflow_install_commands.py` tokenizes shell
  run bodies with `shlex`, so installer and package matches come only from
  executable command words rather than comments or quoted `echo` text; small
  tokenizer helpers keep its CodeScene complexity below the thresholds.
  `test_embedded_postgres.py` uses it and adds parameterized commented-out,
  quoted-echo and trailing-comment cases; the workflow contract suite now has
  304 tests.
- The Linked Issues warning (worker version) remains the recorded accepted
  exception: the issue requirement cannot be satisfied directly because
  `pg_worker` exposes no version query (upstream
  [#522](https://github.com/leynos/pg-embed-setup-unpriv/issues/522)); the
  original-issue and ExecPlan assessments accept that limitation. A
  reconciliation comment records the evidence. (Superseded 2026-12-20 by the
  pinned-release checksum verification recorded under Fourth assessment repair
  outcomes.)

Review-repair local gates (2026-12-20, sequential, logs `/tmp/gate4-*.out`):
`make check-fmt` passed (3 s); `make markdownlint` 0 issues in 85 files (10 s);
`make nixie` all diagrams valid (1 s); `make spelling` passed (6 s);
`make test-workflow-contracts` 304 passed (7 s); `make check-locked` passed (1
s); `make typecheck` passed all three feature sets (4 s); `make lint` passed
(16 s; interrogate 100% over 552 definitions, Clippy and Whitaker for all three
feature sets); `make test-postgres` 546/546 in 22.9 s nextest time;
`make test-sqlite` 633/633 in 6.6 s; `make test-wireframe-only` 606/606 in 6.6
s; `make test-verification` 69 passed with 1 pre-existing skip;
`make test-fuzz-harness` 8/8; `make test-concurrency` 7/7 plus 7 doctests;
`make test-members` 28/28; `make test-doc` passed all 7 documentation suites
(18 doctests, 11 ignored); `make test-rstest-bdd-ui` 3/3 in 779 s (including a
504.9 s worktree rebuild). The eight Rust test targets plus `make fetch` took
222 s. The documentation gates were rerun after the final documentation edits
and `make fmt`.

A follow-up commit splits the workflow tokenizer into small helpers so its
CodeScene complexity stays below thresholds. Verification of that final tree
(2026-12-20, sequential, logs `/tmp/gate5-*.out` and
`/tmp/gate5-test-postgres-rerun.out`) passed `make check-fmt`,
`make markdownlint` (85 files, 0 issues), `make nixie`, `make spelling`,
`make test-workflow-contracts` (304 passed), `make check-locked`,
`make typecheck`, and `make lint` (16 s; interrogate 100% over 555 definitions,
Clippy and Whitaker for all three feature sets). One `make test-postgres` run
hit a transient embedded `pg_ctl` start failure
(`session_privileges_authenticated_user_can_post_news`) while host load was
about 15; its isolated rerun passed 546/546 in 28.2 s nextest time. The
remaining suites also passed: SQLite 633/633, wireframe-only 606/606,
verification 69 passed with 1 skip, fuzz-harness 8/8, concurrency 7/7 plus 7
doctests, members 28/28, documentation suites all passing, and rstest-bdd UI
3/3. `make test-rstest-bdd-ui` used the worktree `target/` because the trybuild
fixtures resolve from it.

### Fourth assessment repair outcomes (on top of `0051338`, 2026-12-20)

The CodeRabbit reconciliation and assessments at `0051338` left two findings:
the issue requires a verifiable worker check on every lifecycle, including
explicit `PG_EMBEDDED_WORKER` selection and raw Cargo runs, rather than
co-location alone; and the `check-pgtestkit-tools` help text overstated the
check. Both are addressed as follows:

- Pinned release digests:
  `test-util/src/postgres/pgtestkit-release-checksums.txt` records the SHA-256
  digests of `pg_worker` and `pgtestkit` extracted from all five official
  v0.9.0 release archives. Each archive digest was checked against its published
  `.sha256` asset before extraction. The manifest's `version` line is kept
  equal to the single `pgtestkit` version in `Cargo.lock` by
  `tests/workflow_contracts/test_pgtestkit_release_checksums.py`.
- Make preflight: `scripts/verify-pgtestkit-tools.sh` checks the locked version
  against `pgtestkit --version`, the host target against the manifest, and both
  binary SHA-256 digests. It accepts a matching worker named by
  `PG_EMBEDDED_WORKER` anywhere and rejects version drift, missing or malformed
  manifests, missing workers, and setup or worker digest mismatches. The
  Makefile passes `PGTESTKIT_RELEASE_CHECKSUMS` (overridable by contract tests)
  and the help text now reads "Verify the pgtestkit version and both release
  checksums".
- Runtime check: `test-util/src/postgres/worker.rs` resolves the selected
  worker like `pgtestkit` (`PG_EMBEDDED_WORKER`, else the first executable
  `pg_worker` on `PATH`, skipping empty and `.` entries), validates it as a
  regular executable file, hashes it with SHA-256, and compares it with the
  host target's pinned digest. The result is cached with `OnceLock` for the
  process lifetime. `start_embedded_postgres_with_strategy` (covering `new` and
  `new_from_template`) and `start_embedded_postgres_async` call it before any
  cluster starts, so raw Cargo invocations and explicit overrides are covered.
  `sha2 = "0.10.9"` was added as an optional `test-util` dependency under the
  `postgres` feature.
- Tests: `test-util/src/postgres/worker_tests.rs` adds 12 unit tests for
  manifest parsing, malformed manifests, override and `PATH` selection, file
  validation and digest checking (`make test-postgres` runs them explicitly).
  `tests/postgres_harness_isolation.rs` adds a child-process integration test
  that sets a mismatched `PG_EMBEDDED_WORKER` and exercises `new`, `new_async`
  and `new_from_template` in separate processes. Make contract tests cover a
  matching explicit worker, mismatched explicit worker, stale ambient worker
  shadowing a matching sibling, mismatched sibling, wrong setup digest, an
  empty explicit override, a wrong manifest version, missing manifest and
  missing worker; the new manifest contract test adds two cases, and
  `test_postgres_make_targets.py` asserts the corrected tool-check help line.
  The workflow contract suite now reports 313 passed.
- Capability-scoped access: `test-util/src/fixture_fs.rs` gained crate-internal
  `read_bytes` and `metadata` helpers that resolve symbolic links through
  `cap_std::fs::Dir` handles. `worker.rs`, `worker_tests.rs` and
  `tests/postgres_harness_isolation.rs` use these helpers instead of `std::fs`;
  the existing `fixture_fs` unit tests moved to `fixture_fs_tests.rs` so every
  source file stays under 400 lines, and `docs/developers-guide.md` records the
  worker verifier as a permitted caller.
- Documentation: `README.md`, `docs/users-guide.md`, `docs/design.md`,
  `docs/developers-guide.md` and `docs/pgtestkit-v0-9-0-provenance.md` describe
  the pinned digest verification, the release archive checksums and the fact
  that digest identity is the version check until upstream #522 provides a
  direct query.

Final local gate results for this repair are recorded in the postmortem's
Verification evidence section. Gate10 (logs `/tmp/gate10-*.out`) passed all
repository gates on the repair tree: `make lint` (409 s; interrogate 568/568),
`make test-postgres` (547 nextest tests plus 12 worker unit tests),
`make test-sqlite` (633), `make test-wireframe-only` (606),
`make test-rstest-bdd-ui` (3), `make test-verification` (69 passed, 1 skipped),
`make test-fuzz-harness` (8), `make test-concurrency` (7 plus 7 doctests),
`make test-members` (28), and `make test-doc` (18 passed, 11 ignored). Gate11
(logs `/tmp/gate11-*.out`) rechecked the help-line contract test and final
documentation edits: 313 workflow contracts, interrogate 569/569, cached lint
(18 s), and the documentation gates all passed.

## Context and orientation

### Verified upstream inputs

| Item                  | Value                                                              |
| --------------------- | ------------------------------------------------------------------ |
| Repository            | `https://github.com/leynos/pg-embed-setup-unpriv`                  |
| Tag                   | `v0.9.0`, tag object `4092e89d3529cdf75c8140f19a6d421fbd01eab0`    |
| Peeled commit         | `30f421f5ffa9647fd730bff33cf708223d4b7815`                         |
| Crate checksum        | `be1bf85a822b7a7798c052977ab1936f4a7c945784401cb2a168e02ef46bd5b0` |
| Vendoring tool commit | `170c087825e98aae753c671ecee79a262264aa64`                         |

The vendoring invocation used from the worktree root:

```sh
uv run --script /home/leynos/git/agent-helper-scripts/scripts/vendor_tagged_guides_cli.py \
    --tag v0.9.0 \
    --repository leynos/pg-embed-setup-unpriv \
    --source /home/leynos/.cache/pgtestkit-828-upstream/docs \
    --output docs \
    --map users-guide.md=pgtestkit-users-guide.md \
    --map v0-9-0-migration-guide.md=pgtestkit-v0-9-0-migration-guide.md
```

The upstream checkout was verified independently: `git ls-remote` returned the
tag and peeled commit above, `git rev-parse HEAD` in the checkout equalled the
peeled commit, and `.cargo_vcs_info.json` in the published crate named the same
SHA. The upstream `docs/users-guide.md` SHA-256 is
`a5543f8b025f232db9b6697a385e7d92483878784feca23d8bc06b0b195fc997`, the
`docs/v0-9-0-migration-guide.md` SHA-256 is
`67f51f03ce150ef3b22db82ea00823b227e023b56bc51baf3c51a6c777764398`, and the
read-only `CHANGELOG.md` hash is
`35285d38adc31e8da8da541cb85b0572a2a0948c9cc06a8f79349738f1bc8bee`.

### Existing harness surface (confirmed during assessment)

- **Dependency:** `test-util/Cargo.toml:15` declares
  `pg-embedded-setup-unpriv = { package = "pg-embed-setup-unpriv", version =
  "0.7.0", optional = true, features = ["async-api"] }`.
  Only the `postgres` feature enables it. The root crate reaches `test-util`
  through a dev-dependency; `validator` uses `test-util` as a normal dependency.
- **Code:** `test-util/src/postgres/common.rs` uses
  `test_support::hash_directory`; `embedded.rs` uses `TestCluster::new_split`,
  `TestCluster::start_async_split`, `ClusterHandle` connection helpers,
  `create_database`, `ensure_template_exists` and
  `create_database_from_template`; `shared.rs` uses
  `test_support::shared_cluster_handle`, `test_support::ensure_worker_env`,
  `ClusterGuard::with_worker_guard`, `register_shutdown_on_exit` and a
  deliberate `std::mem::forget`. Unit tests cover the template methods.
- **Setup binary:** `make warm-postgres` runs `pg_embedded_setup_unpriv`;
  both coverage workflows run
  `cargo binstall --no-confirm pg-embed-setup-unpriv@0.7.0`. The Makefile also
  repairs `UCT`/`UTC` time-zone links after warming.
- **Worker:** `pg_worker` is not provisioned by the repository and
  `PG_EMBEDDED_WORKER` is never set by the workflows or Makefile.
- **Environment:** CI sets `PG_BINARY_CACHE_DIR` and `PG_PASSWORD`; the
  Makefile sets `PG_WARM_DIR`, `PG_PASSWORD`, `PG_RUNTIME_DIR` and
  `PG_DATA_DIR`. `PG_VERSION_REQ` is intentionally unset and asserted by
  contracts. No `.pg.toml` or `PG_CONFIG_PATH` is used. `clippy.toml` bans
  process-environment mutation.
- **Orchestration:** PostgreSQL tests run under
  `--no-default-features --features "postgres test-support legacy-networking"`.
  The `postgres` nextest profile retains timeout headroom and no test group.
  Only the two coverage jobs execute the suite; `build-test (postgres)` lints
  and builds.
- **Known 0.9.0 removals:** `TestCluster::with_worker_guard`, `ScopedEnv`,
  `test_support::scoped_env` and `test_support::ensure_worker_env` are removed.
  Every cluster lifecycle now requires `pg_worker`. The upstream v0.9.0
  changelog and migration guide mention the first three but not
  `ensure_worker_env`; record that documentation gap in the postmortem and
  report it upstream.

### Upstream capabilities to map

- `pgtestkit::fixtures` exports the documented `rstest` fixtures and
  shared-cluster helpers, including process-lifetime shutdown registration.
- Split handle/guard constructors remain available synchronously and
  asynchronously; template database helpers are unchanged.
- Worker discovery uses `PATH`, `PG_EMBEDDED_WORKER` or
  `TestBootstrapConfig::with_worker_binary`.
- Injected environments (`*_with_env`, `MapEnv`) replace process-environment
  mutation.
- Shared clusters retry transient bootstrap failures with bounded backoff.
- Release archives contain both `pgtestkit` and `pg_worker`.

### Harness site assessment (2026-12-17)

| Site                                                                   | Ownership and settings                                                                                                                                                                     | pgtestkit 0.9.0 mapping                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | Classification                                           |
| ---------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------- |
| `test-util/Cargo.toml` dependency and `postgres` feature               | Library linked by `test-util`; `async-api` only                                                                                                                                            | `pgtestkit = "0.9.0"`, `dep:pgtestkit`; one `ortho_config` 0.12.0 resolves                                                                                                                                                                                                                                                                                                                                                                                                                             | Directly migrated                                        |
| `test-util/src/postgres/common.rs` template key                        | `hash_directory("migrations")` first 8 hex chars                                                                                                                                           | Embedded Diesel migration metadata via public `diesel::migration::MigrationSource` (`MIGRATIONS`): latest version and count; no hidden `pgtestkit` test-support module used                                                                                                                                                                                                                                                                                                                            | Migrated to supported public API                         |
| `embedded.rs` fresh cluster start (`PostgresTestDb::new`, `new_async`) | Per-test cluster; `TestCluster::new_split`, `start_async_split`; guard owned by `EmbeddedPg`; drop stops and cleans cluster and drops DB                                                   | `new_split_with` and `start_async_split_with`; `pg_worker` required for setup/start/stop/cleanup                                                                                                                                                                                                                                                                                                                                                                                                       | Migrated; slot-retry retained as defence linked to #516  |
| `embedded.rs` template path (`PostgresTestDb::new_from_template`)      | Process-shared cluster via `shared_cluster_handle`; per-test DB cloned from a template with a reset empty `public` schema; migration metadata keys the template name; test drop deletes DB | `pgtestkit::fixtures::shared_cluster_handle_with`; template key from embedded Diesel migration metadata; unchanged `ensure_template_exists`, `create_database_from_template`, `create_database`                                                                                                                                                                                                                                                                                                        | Migrated; fallback retained linked to #516               |
| `shared.rs` fallback cluster                                           | Fallback started via `TestCluster::new_split`, guard leaked after `register_shutdown_on_exit`                                                                                              | `ensure_worker_env`/`with_worker_guard` removed; lifecycle environment now passed in worker request. Fallback registers shutdown then forgets guard                                                                                                                                                                                                                                                                                                                                                    | Adapted: removed APIs; no replacement needed             |
| Settings and environment                                               | Ambient `PG_*`, `PG_PASSWORD`, `PG_BINARY_CACHE_DIR`, `PG_VERSION_REQ`; no `.pg.toml`, no process env mutation                                                                             | Ambient resolution and injected `*_with_env`/`MapEnv` available; harness uses ambient values, no mutation                                                                                                                                                                                                                                                                                                                                                                                              | Intentionally retained; no injected-env site needed      |
| Worker provisioning                                                    | Previously absent                                                                                                                                                                          | `cargo binstall pgtestkit@<locked>` in both coverage lanes; `make check-pgtestkit-tools` compares `pgtestkit --version` with `Cargo.lock` and checks the setup and worker SHA-256 digests against `test-util/src/postgres/pgtestkit-release-checksums.txt` through `scripts/verify-pgtestkit-tools.sh`. The harness repeats the worker digest check before every cluster lifecycle, covering raw Cargo runs and matching `PG_EMBEDDED_WORKER` paths; mismatches and source-built workers are rejected. | Adapted; pinned-digest verification for Make and runtime |
| `warm-postgres` setup and timezone repair                              | `pg_embedded_setup_unpriv` plus `UCT`/`UTC` repair from #665                                                                                                                               | Fresh `pgtestkit` 0.9.0 extraction of 19.0.0 contains `UTC`, `UCT`, `Etc/UTC` as regular files; `scripts/verify-pgtestkit-cache.sh` repairs missing/dangling `UTC` from `UCT` in legacy cache entries and install tree, and fails with actionable `rm -rf` guidance for unrepairable entries; setup binary renamed `pgtestkit`; worker required for its setup lifecycle                                                                                                                                | Adapted; legacy repair and validation retained           |
| CI workflows                                                           | Both coverage lanes install helper and warm; `PG_BINARY_CACHE_DIR`, `PG_PASSWORD`; `PG_VERSION_REQ` unset                                                                                  | `cargo binstall --no-confirm pgtestkit@0.9.0` installs both binaries from the same release archive                                                                                                                                                                                                                                                                                                                                                                                                     | Directly migrated                                        |
| Serialization and profiles                                             | Default parallelism; `postgres` nextest profile, no test group; `RSTEST_TIMEOUT` omitted because `TestCluster` is `!Send`                                                                  | `ClusterGuard` remains `!Send`; profile unchanged                                                                                                                                                                                                                                                                                                                                                                                                                                                      | Intentionally retained                                   |
| Failure policy                                                         | No skip; bootstrap failure fails test                                                                                                                                                      | Unchanged                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | Directly migrated                                        |
| Privilege modes                                                        | Runs unprivileged locally and in CI; `pg_worker` path also supports root-to-`nobody`; root mode not available in this environment                                                          | Versioned home cache or root-owned system cache, both with explicit worker paths                                                                                                                                                                                                                                                                                                                                                                                                                       | Mapped root verified via Podman                          |

## Plan of work

Stage A: baseline and assessment.

Confirm the current revision and dependency graph, record baseline PostgreSQL
test and warm-up measurements, capture cold-cache time-zone evidence, and map
each local harness site to a documented `pgtestkit` capability. Classify every
site as directly migratable, requiring adaptation, blocked or intentionally
retained.

Stage B: dependency, code and provisioning migration.

Switch `test-util` to `pgtestkit = "0.9.0"` with `async-api`, regenerate
`Cargo.lock`, rename crate paths and the setup binary, migrate to
`pgtestkit::fixtures` and documented environment-injection APIs, remove the
removed worker-env/guard calls, provision `pg_worker` alongside the setup
binary in both coverage lanes and `make warm-postgres`, and add version
alignment checks. Remove superseded workarounds only where the assessment
justifies it.

Stage C: documentation and contracts.

Add the provenance record, update `docs/CONTENTS.md`,
`docs/repository-layout.md`, `docs/developers-guide.md`, `docs/users-guide.md`,
`docs/design.md`, `README.md` and `AGENTS.md`; retire the superseded vendored
guides and update links; update workflow contract tests.

Stage D: verification, performance and postmortem.

Run formatting, lint, type-checking, tests, workflow contracts and
documentation gates; prove PostgreSQL tests executed and verify Diesel connects
with `SET TIME ZONE 'UTC'` from a fresh extraction; compare representative
workloads before and after; write and link the postmortem; raise or update
upstream issues for actionable findings; run CodeRabbit review; open and merge
the PR.

## Concrete steps

All commands run from the worktree root unless stated otherwise.

1. Confirm the locked dependency graph:

   ```sh
   cargo tree -i ortho_config
   cargo tree -d | rg 'pgtestkit|pg-embed-setup-unpriv'
   ```

2. Warm the cache locally with the matching tools. The Makefile prepends
   `$(HOME)/.cargo/bin` to `PATH`, so a stale worker there shadows a worker
   installed elsewhere on the caller's `PATH`. The tool check and the runtime
   harness reject any worker whose SHA-256 does not match the pinned official
   release digest; a matching `PG_EMBEDDED_WORKER` path is accepted wherever it
   points.

   ```sh
   PATH="$PGTESTKIT_BIN:$PATH" \
     PG_EMBEDDED_WORKER="$PGTESTKIT_BIN/pg_worker" \
     PG_BINARY_CACHE_DIR=... make warm-postgres
   ```

3. Run the PostgreSQL suite with the installed worker available:

   ```sh
   PATH="$PGTESTKIT_BIN:$PATH" \
     PG_EMBEDDED_WORKER="$PGTESTKIT_BIN/pg_worker" \
     make test-postgres
   ```

4. Run the commit and documentation gates in order, stopping at the first
   failure:

   ```sh
   make check-fmt
   make lint
   make typecheck
   make test
   make test-postgres
   make markdownlint
   make nixie
   make spelling
   make test-workflow-contracts
   ```

Long output goes to `/tmp/<action>-mxd-<branch>.out` through `tee`.

## Validation and acceptance

- `pgtestkit` 0.9.0 is pinned and verified; no `pg-embed-setup-unpriv`
  dependency remains.
- Both upstream guides are vendored from the exact release commit with
  provenance and valid links; superseded vendored guides are retired.
- Repository-specific harness requirements and migration scope are documented.
- Agreed sites use supported, documented `pgtestkit` APIs.
- Every cluster lifecycle has a `pg_worker` from the same release archive,
  verified by SHA-256 against the pinned official release digests. The Make
  preflight checks the setup version and both binaries, and the harness checks
  the worker before any cluster starts, including raw Cargo invocations,
  template and async entry points, and explicit `PG_EMBEDDED_WORKER`
  selections; a matching worker is accepted wherever the variable points, while
  mismatched or source-built workers are rejected. `pg_worker` exposes no
  version query (upstream #522), so digest identity against the locked release
  is the version check. The manifest version is contract-tested against
  `Cargo.lock`.
- Retained harness mechanisms carry explicit justifications.
- Existing behavioural and resource-management invariants are preserved.
- Coverage lanes provision a matching `pg_worker` and pass with the PostgreSQL
  tests executed.
- The missing `ensure_worker_env` documentation is reported upstream.
- Applicable verification gates pass with PostgreSQL execution evidence.
- Representative performance measurements are recorded with limitations.
- Superseded dependencies, workarounds and infrastructure are removed.
- The postmortem covers documentation, performance, API flexibility and
  ergonomics, and actionable findings link to upstream issues.
- Related issues and pull requests are closed, updated or sequenced.
- No undocumented workaround or material unresolved regression remains
  concealed.

## Idempotence and recovery

All changes are source and configuration level and re-runnable. The vendored
guides are generated and can be regenerated from the pinned upstream checkout.
Local worker installations live outside the worktree and can be replaced by
running `cargo binstall` again. Keep commits small so a partial rollback stays
surgical.

## Artefacts and notes

Baseline measurements and before-and-after comparisons are recorded here as
they are collected.

## Interfaces and dependencies

Dependencies to end with:

- `test-util/Cargo.toml`:
  `pgtestkit = { version = "0.9.0", optional = true, features = ["async-api"] }`
  and optional `sha2 = "0.10.9"` under the `postgres` feature.
- `test-util/src/postgres/pgtestkit-release-checksums.txt` and
  `scripts/verify-pgtestkit-tools.sh` share the pinned release digests.
- No `pg-embed-setup-unpriv` package in `Cargo.lock`; one `pgtestkit` 0.9.0
  and one `ortho_config` 0.12.0.
- `pg_worker` installed at the locked `pgtestkit` version for every cluster
  lifecycle.

Interfaces that must not change:

- `test_util::postgres::PostgresTestDb::{new, new_async, new_from_template}`
- `test_util::postgres::{postgres_db, postgres_db_fast}`
- `PostgresTestDbError::{EmbeddedBootstrapFailed, EmbeddedInitFailed}`
- `make test-postgres` and `make warm-postgres`
- `validator --features postgres`

## Revision note

Initial draft, 2026-12-17, after independently verifying the published
`pgtestkit` 0.9.0 release, vendoring both upstream guides, and beginning the
baseline measurement.

Revision 2, 2026-12-18, after the first CodeRabbit assessments: restored legacy
cache timezone verification and repair, tightened the indirect worker check,
replaced the hidden `hash_directory` dependency with embedded Diesel migration
metadata, and added controlled local performance and verification evidence (see
Outcomes & Retrospective).

Revision 3, 2026-12-20: completed the controlled local performance evidence
(warm-up, full suite, focused provisioning and contention results), recorded
the final sequential local gate results on the assessment-repair tree, and
updated the Verification evidence and Limitations in the postmortem.

Revision 4, 2026-12-20, after the second CodeRabbit assessments: split the
workflow contract tests to keep every source file under 400 lines and corrected
the template documentation so it no longer calls the template migrated or
migrated schema-bearing.

Revision 5, 2026-12-20, after the third CodeRabbit assessments: rebased onto
`main` `3657c9d` so the pre-existing
`tests/dependabot_policy/test_dependabot_policy.py` modification left by the
stale branch base is no longer in the pull-request diff, and recorded the
original-issue assessment outcome and the rebased-tree gate rerun.

Revision 6, 2026-12-20, after the formal CodeRabbit review at `4d97bec`:
recorded the worker-version limit in design and user documentation, documented
the vendored-guide wording exception, routed the users' guide setup example
through `make warm-postgres` with a tested-example marker, strengthened the
ambient worker shadowing fixture, and replaced workflow regex matching with
shell-command tokenization plus comment/echo rejection cases.

Revision 7, 2026-12-20, after the CodeRabbit reconciliation and assessments at
`0051338`: replaced sibling-directory worker co-location with pinned official
release SHA-256 verification in both the Make preflight and a per-attempt
runtime check before every cluster lifecycle, corrected the Makefile help text,
added unit, integration and contract tests for matching/mismatched, explicit,
sibling and setup-digest cases plus a help-line contract test, routed worker
file access through capability-scoped `fixture_fs` helpers, and updated the
repository documentation.

Revision 8, 2026-12-22. The maintainer approved verification before the
upstream shared handoff on 21 December. The harness keeps the verified
versioned worker through shutdown without replacing an installation in use.
Direct attempts and fallback starts recheck the captured selection. The
upstream shared retry loop stays intact. Concurrent replacement remains
unsupported. Rebased onto `fc597e0` after #832, retained the worker preflight
and rejected private existing root cache directories without widening their
permissions. Separated retry observation from policy, added bounded probes and
covered shell continuations in the workflow contracts. The plan and issue
assessments on `b824e74` found no remaining substantive implementation defect.
The formal review and merge remain open.

Revision 9, 2026-12-22. The formal review on `8b94607` identified a gap in
descendant cleanup on capture errors and false positives and negatives in the
workflow installation contract. Cover these alongside the existing timeout and
shell cases. Correct the shared-cluster file map and the second paired
test-time comparison. Final review and merge remain pending.

Revision 10, 2026-12-22. Exercise fallback selection and all four labelled
cache outcomes with the local recorder. Check that text decoding rejects
invalid UTF-8 while binary reads preserve the bytes. Generate sequences of
shell fragments and their expected installs together to test the parser against
an independent result.

Revision 11, 2026-12-23. The formal review of `f32b4d0` found a wrapped install
could escape the exactly-once contract. Count leading assignments and supported
wrappers, test both a valid wrapped install and a second source install, and
reject ambiguous wrapper options. The published workflows use direct installs.

Revision 12, 2026-12-23. Move the branch from `pgtestkit` 0.9.0 to 0.9.1:
update the dependency and lockfile entry, replace the pinned release checksums,
update current version references, and correct the disabled-format
feature-unification note. Upstream 0.9.1 removes YAML configuration support,
makes `json5` and `toml` explicit features, and fixes #531, so the JSON5 and
YAML disabled-format contracts run again in PostgreSQL test builds. `pgtestkit`
0.9.1 no longer contributes `serde-saphyr` or `smallvec` 2.x to the dependency
graph; the remaining `Cargo.lock` entries come from mxd's own optional `yaml`
feature enabling `ortho_config/yaml`, so they are retained rather than removing
YAML support. The `yaml` feature also keeps `smallvec 2.0.0-beta.4` locked; a
future lockfile refresh may resolve `serde-saphyr` to a release requiring a
newer Rust compiler, so this should be revisited when YAML support is next
touched. Historical 0.9.0 measurements remain unchanged.

Local gates on the 0.9.1 candidate (2026-12-23, sequential, logs
`/tmp/gate-0.9.1-*.out`): `make check-fmt` passed; `make markdownlint` reported
0 issues in 85 files; `make nixie` validated all diagrams;
`make test-workflow-contracts` passed 361 tests; `make check-locked` passed;
`make typecheck` passed all three feature sets; `make lint` passed (interrogate
100%; Clippy and Whitaker clean for all three feature sets); `make test` passed
all suites (552 PostgreSQL nextest tests plus 57 `test-util` postgres lib
tests, 633 SQLite, 606 wireframe-only, 3 rstest-bdd UI, 3 verification, 69 fuzz
with 1 skipped, 8 concurrency plus 7 doctests, 29 member tests, and workspace
doctests). The restored disabled-format contracts ran in the PostgreSQL test
build.

Revision 13, 2026-12-23. The formal review of `f25b4ff` reported four minor
workflow-contract findings. Classify shell assignments before quote removal so
`"CI=1"` is an executable name while `CI="1"` remains an assignment; apply
per-wrapper assignment rules so `command CI=1` and `sudo CI=1` are rejected
while `CI=1 command` and `command env CI=1` are accepted; count
`cargo install pgtestkit --version …` and package arguments after Cargo and
wrapper options; and ignore words consumed by `env -u` and `sudo -u`. Mark the
v0.9.0 checksum verification in the provenance record as historical. The
workflow contract suite now runs 383 tests.

Revision 14, 2026-12-23. CodeScene flagged the first repair's helper functions
for complexity (`_after_options` Complex Method and Overall Code Complexity,
`_install_arguments` Bumpy Road Ahead). Split wrapper-option consumption into
`_wrapper_step`, version parsing into `_version_argument`, and executable
peeling into `_is_wrapper` and `_peel_prefix`. Local `cs review` scores
`workflow_install_commands.py` 10.0 with no findings; the contract suite still
passes 383 tests.

Revision 15, 2026-12-23. The reassessment of `a1afb7b` found one remaining
workflow-contract defect: `sudo` accepts `VAR=value` assignments before the
command, so ignoring a second `sudo CI=1 cargo install pgtestkit --version …`
could let the exactly-once check pass. Revision 13's rejection of assignments
after `sudo` was therefore wrong. Treat assignments after `sudo` as decoded
arguments while keeping `command` strict, add wrapped-install contract cases
including `sudo CI=1` for both a sole release install and a second source
install, and record the workflow contract suite now passing 387 tests.
