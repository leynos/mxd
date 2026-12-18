# Post-adoption assessment: `pgtestkit` 0.9.0 in mxd

This record assesses adopting `pgtestkit` 0.9.0 as mxd's embedded-PostgreSQL
test harness, replacing `pg-embed-setup-unpriv` 0.7.0. It distinguishes what
the migration demonstrated from what remained hypothesis or unverified, and it
recommends upstream actions with links to tracked issues. The historical
execution record, including the living plan's contemporaneous notes, is
[`docs/execplans/issue-828-adopt-pgtestkit-v0-9-0.md`](../execplans/issue-828-adopt-pgtestkit-v0-9-0.md).

## Scope and verified inputs

- Adopted version: `pgtestkit` 0.9.0, crates.io checksum
  `be1bf85a822b7a7798c052977ab1936f4a7c945784401cb2a168e02ef46bd5b0`.
- Release tag: `v0.9.0`, annotated tag object
  `4092e89d3529cdf75c8140f19a6d421fbd01eab0`, peeled commit
  `30f421f5ffa9647fd730bff33cf708223d4b7815`.
- The published crate's `src/` and `docs/` are byte-identical to the tagged
  source, and `.cargo_vcs_info.json` names that commit.
- The Linux release archive `pgtestkit-x86_64-unknown-linux-gnu-v0.9.0.tgz`
  has SHA-256
  `75e9ceb43cde77e3eacffc6c10a7bee465716851a39e031b84e253ff35b7fe10` and
  contains both `pgtestkit` and `pg_worker`.
- Both upstream guides are vendored from that commit; see
  [`docs/pgtestkit-v0-9-0-provenance.md`](../pgtestkit-v0-9-0-provenance.md).
- The repository-specific migration inventory and the site-by-site assessment
  are in the ExecPlan's "Harness site assessment" and "Existing harness
  surface" sections.

## Documentation

### Sufficiency for the migration

The v0.9.0 migration guide was sufficient for the package rename and the
documented API removals (`TestCluster::with_worker_guard`, `ScopedEnv`, and
`test_support::scoped_env`). The v0.8.0 guide covered the intermediate step:
this repository constructs settings through the library accessors, so the new
`runtime_preflight` struct field required no code change, and the workspace's
`ortho_config` 0.12.0 already satisfies the 0.11.0 requirement. The lockfile
regeneration confirmed one `ortho_config` 0.12.0 and one `pgtestkit` 0.9.0.

The adoption required one undocumented compile-time discovery:
`test_support::ensure_worker_env` was removed in 0.9.0 without an entry in the
change log or the migration guide. Its replacement model, discovering the
worker through `PATH`, `PG_EMBEDDED_WORKER`, or
`TestBootstrapConfig::with_worker_binary` and passing the environment in the
worker request, is documented elsewhere; the removal itself was only
discoverable by compiling. This is tracked upstream as
[leynos/pg-embed-setup-unpriv#521](https://github.com/leynos/pg-embed-setup-unpriv/issues/521).

Crossing from 0.7.0 required the v0.8.0 guide as well as the v0.9.0 guide.
Finding the intermediate guide depended on the issue's own prerequisite list;
the upstream guides link the adjacent steps only from deep sections, and a
per-release index is tracked as
[leynos/pg-embed-setup-unpriv#524](https://github.com/leynos/pg-embed-setup-unpriv/issues/524).

Capability discoverability was otherwise adequate. The users' guide clearly
documents `pgtestkit::fixtures`, the split constructors, template databases,
the test-cluster lifetime and cleanup rules, the warm-cache recipe, and
`hash_directory`. Three documentation details still required source inspection
or direct experiment:

- `hash_directory` is documented in the users' guide at
  `pgtestkit::test_support::hash_directory`, but that module is
  `#[doc(hidden)]` on docs.rs. The guide example compiles, yet API docs do not
  present it. Issue
  [#487](https://github.com/leynos/pg-embed-setup-unpriv/issues/487) proposed a
  documented `fixtures` module but did not extend it to this hash helper. A
  follow-up was raised as
  [#525](https://github.com/leynos/pg-embed-setup-unpriv/issues/525).
- The guide does not state that `pg_worker` has no `--version` (and no
  `--help`). Verifying alignment from the worker binary is therefore
  impossible; the only supported indirect check is the sibling `pgtestkit`
  binary's `--version` plus checking that `pg_worker` exists alongside it. This
  is tracked upstream as
  [#522](https://github.com/leynos/pg-embed-setup-unpriv/issues/522), raised
  during another downstream adoption. A concrete downstream consequence was
  observed locally: the Makefile prepends `$(HOME)/.cargo/bin` to `PATH`, so a
  residual 0.5.2 `pg_worker` from the old package, earlier in `PATH` than the
  0.9.0 install directory, was executed by `pgtestkit`. Its older extractor
  skipped tar hard links: the fresh 19.0.0 extraction had 253 fewer
  `share/timezone` files, with `UTC`, `UCT` and `Etc/UTC` missing, while the
  matching 0.9.0 worker extracted all 2,753 files with `UTC` and `UCT` present.
  `make check-pgtestkit-tools` now rejects that shadowing by requiring the
  resolved `pg_worker` to sit beside the resolved `pgtestkit`, unless
  `PG_EMBEDDED_WORKER` names one explicitly.
- The guide says every lifecycle uses `pg_worker` and that both CLI binaries
  ship in the release archive, but its CLI and warm-cache walkthroughs do not
  say that the setup-only `pgtestkit` invocation (the warm-up command) itself
  requires `pg_worker` on `PATH` or `PG_EMBEDDED_WORKER`. It does: running
  `pgtestkit` from a copy of the setup binary with no worker on `PATH` failed
  with `bootstrap failed: pg_worker binary not found` and exited 1, even with a
  warm binary cache. This is a documentation gap for adopters who provision
  only the setup binary for a warm-up job. The error text also suggests
  `cargo install --path . --bin pg_worker`, which is developer-oriented for a
  binstalled end user. This is tracked upstream as
  [#526](https://github.com/leynos/pg-embed-setup-unpriv/issues/526).

### Useful examples

The users' guide examples for `pgtestkit::fixtures::shared_cluster_handle`,
`shared_cluster_handle_with`, and the `TestBootstrapConfig` worker override
were directly usable. The v0.9.0 migration guide's before/after snippets also
made the scope of the removed guard wrappers clear. The worker-provisioning
example using `cargo binstall pgtestkit@<version>` was the basis for both
coverage lanes and `make warm-postgres`.

### Ambiguities that required source or test inspection

- Whether the 0.7.0 slot-claim fix was complete, and whether the local
  slot-contention retry could be removed. The change log and release notes
  describe the `.claim-guard` ordering fix but provide no cross-process test;
  upstream issue
  [#516](https://github.com/leynos/pg-embed-setup-unpriv/issues/516) remains
  open and requests a typed slot-contention error and retry in direct
  constructors. Inspection of `src/bootstrap/prepare/cluster_slot/mod.rs`
  confirmed `claim_slot_with_hooks` holds `.claim-guard` across both the dead
  slot sweep and `lock_new_slot`. Because the issue is unconfirmed, the retry
  and cached fallback in `test-util/src/postgres/embedded.rs` are retained and
  linked to #516 rather than removed.
- The fresh-extraction time-zone behaviour was verified directly rather than
  inferred from release notes: a fresh 0.9.0 extraction of PostgreSQL 19.0.0
  with the matching 0.9.0 `pg_worker` contains regular files
  `share/timezone/UTC`, `share/timezone/UCT`, and `share/timezone/Etc/UTC`. A
  standalone Diesel 2.3 probe (`TestCluster::new_split`, then
  `PgConnection::establish`, `SET TIME ZONE 'UTC'`, and
  `SELECT current_setting('TimeZone')` against the fresh cache
  `/home/leynos/.cache/pgtestkit-828-perf-valid`) printed `timezone=UTC` and
  exited 0; no postmaster process remained afterwards. The `warm-postgres`
  repair from #665 is therefore removed. The guide's cache documentation warns
  that an old cache entry from a skip-hard-link download can remain stale, and
  an old worker can produce one; that is documented in the developers' guide
  and guarded by the tool check rather than repaired automatically.

## Performance

### Measurements taken

Representative timings on the development host (6 cores, 64 GB RAM; shared
compile-admission contention was present throughout, so Cargo build times are
not attributable to `pgtestkit`):

| Workload                                                 | Before (baseline)                                                                                       | After                                                                                                     | Notes                                                                                                                                                      |
| -------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| CI `Install pg-embed-setup-unpriv` / `Install pgtestkit` | 1–3 s                                                                                                   | 4 s (`ci.yml` run 50373215444, 19:50:24–19:50:28)                                                         | CI step timestamps; `cargo binstall pgtestkit@0.9.0` installs both binaries                                                                                |
| CI `Download the embedded PostgreSQL binaries`           | 17 s (`main` run 49936266038), 28 s (PR run 49929780939)                                                | 21 s (`ci.yml` run 50373215444, 19:50:28–19:50:49)                                                        | warm-up step before tests; cold cache on the runner                                                                                                        |
| CI `Generate coverage for Postgres`                      | 115 s on `main`, 192 s on PR 49929780939                                                                | 252 s (`ci.yml` run 50373215444, 19:50:49–19:55:01); nextest summary 709 tests run, 709 passed, 1 skipped | includes tests and coverage upload; includes `admin_postgres` and `postgres_harness_isolation` cases                                                       |
| Local `make warm-postgres`, cold cache                   | not recorded before adoption                                                                            | 23 s; 119 MB binary cache; 157 MB throwaway install/data tree                                             | matching 0.9.0 worker via `PG_EMBEDDED_WORKER`; includes authenticated GitHub API lookup, PostgreSQL 19.0.0 download and extraction; 2,753 files extracted |
| Local `make warm-postgres`, warm cache                   | not recorded before adoption                                                                            | 1 s (same populated cache); 158 MB throwaway tree                                                         | matching 0.9.0 worker; only extraction of the throwaway install/data tree runs                                                                             |
| Local `make test-postgres`                               | not completed: stopped by background task time limit during cold compilation under admission contention | 545 tests passed; nextest test wall 18.8 s (23 s warm invocation)                                         | first full run exposed 4 disabled-format failures from `ortho_config` feature unification; fixed and rerun twice; see verification note below              |
| PostgreSQL test counts and wall time                     | not recorded                                                                                            | 545 passed locally; 709 passed, 1 skipped in CI coverage lane; 0 failed                                   | local run `--no-default-features --features "postgres test-support legacy-networking"`; includes 29 PostgreSQL-named tests; nextest profile `postgres`     |

The local `make warm-postgres` runs used the installed `pgtestkit` 0.9.0 setup
binary and, after the tool check was tightened, the matching `pg_worker` named
explicitly with `PG_EMBEDDED_WORKER`. They completed without the timezone
repair and with a cache containing `share/timezone/UTC` and `UCT`, confirming
the reduced warm-up works end to end. Cache and throwaway directory sizes were
measured with `du -sh`. Earlier runs that resolved an ambient 0.5.2 `pg_worker`
from `~/.cargo/bin` produced a 253-file-short extraction without `UTC`/`UCT`;
their timings are excluded, and that failure mode is described under
Documentation.

### Limitations

- The baseline local `make test-postgres` did not complete: the background
  task was stopped by the system time limit while Cargo was still compiling,
  and the compile-admission queue on the shared host was heavily congested. No
  local baseline test duration or count exists. The CI baseline above is from
  step timestamps in existing GitHub Actions runs and concerns the PostgreSQL
  coverage steps, not a controlled benchmark.
- The CI after measurements come from pull-request run 50373215444 (`ci.yml`
  coverage job at head `c4daf8b`, GitHub-hosted runner) and compare a single
  run against single baseline runs on `main` and a prior PR; the coverage job
  includes other work whose build/compile cache state varies between runs, so
  the PostgreSQL step's 252 s versus the 115–192 s baseline is not a controlled
  comparison. The local command times include shared compile-admission waits
  and package-cache lock contention from other agents, so only the nextest
  summary duration (18.8 s local, 73.1 s in CI) is a clean test-wall
  measurement.
- No controlled before/after comparison of per-test database provisioning was
  possible without running the old harness on the same host under the same
  admission conditions. The template-clone path and its harness code are
  unchanged by the migration, so the expected provisioning cost is the same;
  this is a reasoned expectation, not a measurement.
- Peak resident memory was not measured. After the full local run, no
  `/var/tmp/pg-embed-1000` postmaster process remained; dead slot lock and
  pgpass files remain under `/var/tmp/pg-embed-1000/data` and are swept by the
  next bootstrap. Async clusters dropped without an explicit `stop_async()`
  (the documented best-effort path used by the existing `new_async` wrapper)
  can leave one slot data directory behind until that sweep; the full run left
  one 56 MB directory, while a library-only run using the same async helper
  left six. The `pgtestkit` guide documents this async-drop caveat.

### Findings and hypotheses

- **Demonstrated:** worker provisioning is now a first-class prerequisite.
  Both the coverage lanes and `make warm-postgres` obtain `pgtestkit` and
  `pg_worker` from one `cargo binstall pgtestkit@<locked>` archive, and
  `make check-pgtestkit-tools` fails on setup-binary version drift, a missing
  worker, or a `pg_worker` from another directory shadowing the verified
  install. The local `warm-postgres` timings confirm the warm-up succeeds on
  the installed pair.
- **Demonstrated:** the timezone repair is unnecessary for fresh 0.9.0
  extractions; removing it removes filesystem walking over the cache and
  install tree from the warm-up.
- **Demonstrated:** a cold warm-up depends on authenticated GitHub API access.
  An anonymous local run failed with `HTTP status client error (403 Forbidden)`
  for `https://api.github.com/repos/theseus-rs/postgresql-binaries/releases`;
  with `GITHUB_TOKEN` set, the matching 0.9.0 worker completed the cold warm-up
  in 23 s and filled the cache. CI already sets the token on the warm-up step,
  and the developers' guide now records the local symptom.
- **Demonstrated:** the local PostgreSQL suite executed and passed: 545 tests
  run, 545 passed, 0 skipped across 37 binaries in 18.8 s of nextest test time.
  The PostgreSQL-named tests all ran, including
  `postgres_harness_isolation::{concurrent_test_databases_are_isolated,cluster_accepts_the_utc_time_zone}`,
  `postgres_force_drop_cleanup::dropping_fast_database_forcibly_terminates_leaked_connections`,
  and `admin_postgres::create_user_against_embedded_postgres`.
- **Demonstrated:** adopting the single `ortho_config` 0.12.0 unified format
  features across the test graph. `pgtestkit` enables `ortho_config`'s `json5`,
  `yaml` and `toml` features, so a postgres test build parsed those formats
  even with mxd's `json5` and `yaml` features off; the first full run failed
  four `disabled_formats` contracts (161 passed, 4 failed, 384 not run under
  fail-fast). The module is now excluded from postgres test builds and the
  unification is documented in `docs/design.md`; the mxd binary's non-test
  graph does not include `pgtestkit`, so the shipped format surface is
  unchanged.
- **Hypothesis (supported, not controlled):** because the parallel PostgreSQL
  test leg uses separate cluster data directories per process and already ran
  without a nextest serializing group before the migration, the adoption should
  not materially change suite wall time. The after-run is 18.8 s for 545 tests
  at default parallelism; no local baseline exists for comparison.
- **Unexplained/not attributable:** the development host's compile-admission
  queue dominates local build durations and made a local baseline impossible
  within the session; it is unrelated to `pgtestkit`.

## API flexibility

`pgtestkit` 0.9.0 expressed every requirement mxd has without a local
compatibility layer:

- **Shared cluster and process-lifetime ownership:** `pgtestkit::fixtures`
  supplies `shared_cluster_handle` with process-exit shutdown registration. The
  fallback path in `shared.rs` uses the documented split constructor
  (`TestCluster::new_split`), `register_shutdown_on_exit`, and the deliberate
  guard leak (`std::mem::forget`) the upstream shared singleton uses. This was
  a direct fit.
- **Template databases:** `ensure_template_exists`,
  `create_database_from_template`, and `create_database` remain available and
  unchanged through the handle; no workaround was needed.
- **Async and sync lifecycle:** `TestCluster::new_split` and
  `start_async_split` remain send-safe split APIs; the existing
  `spawn_blocking` wrapper in `embedded.rs` stays because the async template
  helpers tracked in
  [leynos/pg-embed-setup-unpriv#515](https://github.com/leynos/pg-embed-setup-unpriv/issues/515)
  are not yet available. This is a feature gap, not a migration blocker.
- **Injected environment:** the library provides `*_with_env` constructors
  and `MapEnv`; mxd's harness reads ambient `PG_*` configuration and performs
  no process-environment mutation, so no injected-env site was required in the
  production harness. This matches the repository's design and is intentionally
  retained.
- **Worker provisioning:** worker discovery through `PATH`,
  `PG_EMBEDDED_WORKER`, and `TestBootstrapConfig::with_worker_binary` worked as
  documented. The missing worker version query is an ergonomics and operability
  gap, not an expression problem: the single release archive makes version
  alignment enforceable by checking the sibling setup binary plus worker
  presence.
- **Privilege modes:** only unprivileged execution was available on this
  host, so the root-to-`nobody` worker path was not exercised here. The
  library's documented worker rules are unchanged and the harness does not
  branch on privilege mode.

### Proposed extensions and fit

- A typed slot-contention error and retry in direct constructors (#516)
  would let mxd delete the message-matching retry and cached fallback in
  `embedded.rs`/`shared.rs`. This is upstream-owned functionality and would
  benefit any adopter starting clusters concurrently.
- Async database and template helpers (#515) would remove mxd's last
  `spawn_blocking` wrapper in `embedded.rs`. The need is generic.
- A `pg_worker --version` query (#522) would make worker alignment checkable
  directly in any CI or local provisioning recipe; the sibling-binary check is
  a general workaround, not mxd-specific.
- A single warm-cache helper
  ([#519](https://github.com/leynos/pg-embed-setup-unpriv/issues/519)) would
  replace the throwaway-bootstrap recipe in `make warm-postgres` and CI with a
  verified operation. mxd's empty-cache guard exists only because population is
  best-effort.
- Documenting worker discovery for launchers that do not inherit `PATH`
  ([#520](https://github.com/leynos/pg-embed-setup-unpriv/issues/520)) would
  help adopters whose test runners are not interactive shells; mxd's Makefile
  and CI both inherit `PATH`, so this did not block it.

None of these proposals would require mxd-specific behaviour. The only
repository-interaction point worth noting upstream is `hash_directory`: the
v0.9.0 guide documents `test_support::hash_directory` while the module is
hidden from docs.rs, so adopters following the guide use a path absent from
generated API docs. Issue
[#487](https://github.com/leynos/pg-embed-setup-unpriv/issues/487) addressed
the fixtures module; a follow-up could expose `hash_directory` under the
documented `fixtures` module or re-export it from the crate root.

## API ergonomics

### Discoverability and naming

The `pgtestkit` name and `pgtestkit::fixtures` module are clearer than the old
`pg-embed-setup-unpriv` / `test_support` names. The split between `fixtures`
(documented) and `test_support` (hidden, still needed for `hash_directory`) is
the main discoverability wrinkle.

### Type signatures and defaults

- The split handle/guard design composes well with mxd's `EmbeddedPg` owner:
  the guard lives in the test type and its drop performs cleanup. This is
  unchanged from 0.7.0 and worked without adaptation.
- `ClusterGuard` remains `!Send` (`PhantomData<Rc<()>>`), so `rstest`'s
  timeout feature cannot wrap the PostgreSQL fixtures and `make test-postgres`
  intentionally omits `RSTEST_TIMEOUT`. This is a documented and accepted
  constraint, not friction introduced by the new name.
- The 0.9.0 removal of `ensure_worker_env` and `with_worker_guard` actually
  simplified mxd's fallback path: the environment travels in the worker
  request, so no process-global environment guard is needed. The removal was
  undocumented (#521) but the resulting API is cleaner.
- The `TestBootstrapConfig::with_worker_binary` escape hatch for a worker not
  on `PATH` is the clear documented injection point; mxd uses `PATH` in CI and
  the Makefile and accepts `PG_EMBEDDED_WORKER` in the tool check.

### Before and after code

Before the migration, the shared fallback path in `shared.rs` used two removed
APIs and a wrapper guard:

```rust
use pg_embedded_setup_unpriv::{
    ClusterHandle,
    test_support::{ensure_worker_env, shared_cluster_handle as upstream_shared_cluster_handle},
};

let worker_guard = ensure_worker_env();
let (handle, guard) = start_cluster_retrying_slot_contention()?;
let guarded = guard.with_worker_guard(worker_guard);
handle.register_shutdown_on_exit()?;
std::mem::forget(guarded);
```

After migration it uses the documented `fixtures` path and 0.9.0's
worker-request model:

```rust
use pgtestkit::{ClusterHandle, fixtures::shared_cluster_handle as upstream_shared_cluster_handle};

let (handle, guard) = start_cluster_retrying_slot_contention()?;
handle.register_shutdown_on_exit()?;
std::mem::forget(guard);
```

The manifest change is similarly small:

```toml
# before
pg-embedded-setup-unpriv = {
    package = "pg-embed-setup-unpriv",
    version = "0.7.0",
    optional = true,
    features = ["async-api"],
}

# after
pgtestkit = { version = "0.9.0", optional = true, features = ["async-api"] }
```

### Boilerplate and error handling

- Provisioning both binaries is one `cargo binstall` step, but checking their
  alignment required a custom Makefile target and contract tests because the
  worker has no version query. That is avoidable boilerplate once #522 is
  addressed.
- `pgtestkit::BootstrapError` continues to display only its outermost
  context, so mxd retains `describe_error_chain` to render the full causal
  chain in test bootstrap errors. This was pre-existing.
- `pgtestkit` 0.9.0 removed `ScopedEnv` without a direct replacement; mxd's
  tests do not depend on it, so no workaround was needed, but adopters that
  injected test environment through it must move to `*_with_env` constructors.
- The failure mode when the worker is missing is clear (`WorkerBinaryMissing`)
  and immediate for every lifecycle operation, including the setup-only CLI.
- The `warm-postgres` recipe works, but its cache-emptiness guard and
  throwaway layout remain local glue because cache population is best-effort;
  #519 proposes returning a verified complete entry.

### Fit with `rstest`, `rstest-bdd` and nextest

The fixtures continued to work with `rstest` as before the rename. The `!Send`
guard remains the reason `RSTEST_TIMEOUT` is omitted. Nextest runs the
PostgreSQL leg at default parallelism with the `postgres` profile timeouts and
no serializing group; no migration change was needed to `.config/nextest.toml`
beyond comments.

## Engineering outcomes

### Harness code and dependency delta

Measured from commit `8fb9534` against its parent `169c02f`, excluding
generated vendored guides, the lockfile, and historical/planning docs:

- Rust harness code changed only in `test-util/Cargo.toml` and four small
  files under `test-util/src/postgres/`: `common.rs` (+1/-1, import rename),
  `embedded.rs` (+12/-11, import rename and comment updates), `mod.rs` (+1/-1,
  module doc), and `shared.rs` (+10/-14, removed two wrapper calls and the
  guard wrapper, changed the fixture import, added a doc comment). Net
  production harness code is two lines smaller: the `ensure_worker_env` call and
  `with_worker_guard` wrapper are gone.
- `Cargo.lock` removed 15 package entries and added one (`pgtestkit` 0.9.0),
  net 14 fewer (600 to 586): the retired `pg-embed-setup-unpriv` 0.7.0, the
  duplicate `ortho_config` 0.9.0 and `ortho_config_macros` 0.9.0, the `dirs`
  5.0.1, `dirs-sys` 0.4.1 and `redox_users` 0.4.6 subtree, and the nine
  `windows-sys` 0.48.0, `windows-targets` 0.48.5 and import-library 0.48
  entries. One `ortho_config` 0.12.0 and one `pgtestkit` 0.9.0 remain.
- Local infrastructure: `Makefile` gained `check-pgtestkit-tools` (setup
  version and worker-location check) and the `PGTESTKIT_VERSION` lookup, and
  lost the UTC/UCT timezone-repair lines from `warm-postgres`. The net recipe
  is slightly larger because the worker check guards against shadowing.
- CI workflows: both coverage lanes changed the binstall step from
  `pg-embed-setup-unpriv@0.7.0` to `pgtestkit@0.9.0`; no new steps were added,
  because one archive supplies the worker.
- Tests and contracts: `test_embedded_postgres.py` and
  `test_postgres_make_targets.py` were updated to the new name and now assert
  the worker requirement, version drift, the removed timezone repair, and
  absence of the old package. Added coverage is roughly 100 lines across the
  two contract modules, offset by the removed timezone-repair assertions.
  `src/server/cli_tests.rs` excludes the disabled-format contract module from
  postgres test builds, and `docs/design.md` records the feature-unification
  reason.
- Documentation: two v0.9.0 guides vendored (2,517 lines including generated
  notices), three superseded pg-embed guides retired (1,315 lines), provenance
  record added, and repository docs updated.

### Verification evidence

- `make test-postgres` with the matching `pgtestkit`/`pg_worker` pair and the
  populated cache passed 545 tests in 18.8 s of nextest test time (23 s for the
  warm invocation) and reran twice with the same result. The run includes the
  PostgreSQL-named tests, the isolation and force-drop integration tests, and
  the admin server test against embedded PostgreSQL.
- Full local gate run on `206a3acc` (2026-12-18): `make check-fmt` passed;
  `make typecheck` passed all three feature sets; `make lint` passed
  (interrogate 100%, Clippy and Whitaker for all three feature sets);
  `make test-sqlite` 633/633; `make test-wireframe-only` 606/606;
  `make test-rstest-bdd-ui` 3/3 with all compile-time UI cases matching;
  `make test-verification` 69 passed and 1 pre-existing skip;
  `make test-fuzz-harness` 8/8; `make test-concurrency` 7/7 plus 7 doctests;
  `make test-members` 28/28; `make test-doc` passed all 7 documentation suites;
  `make markdownlint` 0 issues in 84 files; `make nixie` all diagrams valid;
  `make test-workflow-contracts` 295 passed; `make check-locked` passed.
  Durations include heavy shared compile-admission waits and are not
  attributable to the change.
- Hosted CI in pull-request run 50373215444 (`ci.yml` at head `c4daf8b`)
  passed the `coverage` job: `Install pgtestkit` 4 s,
  `Download the embedded PostgreSQL binaries` 21 s, and
  `Generate coverage for Postgres` 252 s with the nextest summary reporting 709
  tests run, 709 passed, 1 skipped. The job log contains the PostgreSQL test
  names (`admin_postgres`, `postgres_harness_isolation`) as passing, confirming
  the PostgreSQL tests actually ran. All other pull-request checks passed as
  well (CodeQL, docs-tooling, Kani, TLC, Loom, Release Dry Run, build-test
  lanes, and CodeScene Code Health Review with 6 quality gates passed).
- In that gate series the first `make test-postgres` run failed one of 545
  tests: `wireframe_xor_compat_xor_encoded_news_article_body_is_accepted`
  reported `failed to start wireframe test server` at
  `test-util/src/wireframe_bdd_world.rs:98`, with no underlying bind or I/O
  cause logged, on a host at load average 14.7 on 6 cores. The scenario passed
  standalone three times, passed in both earlier full-suite runs on the same
  head, and the warm rerun passed 545/545 in 21 s. This is recorded as a
  host-load flake in the existing wireframe server startup path, not a
  `pgtestkit` regression; the log is preserved at
  `/tmp/test-postgres-mxd-issue-828-adopt-pgtestkit-v0-9-0-2.out`.
- The first full run of the postgres feature set failed four
  `disabled_formats` cases because `pgtestkit`'s unconditional `ortho_config`
  format features unify into mxd's single `ortho_config` 0.12.0 dependency
  (#531); the module is now excluded from postgres builds and the feature
  unification is documented. The sqlite and format-feature lanes still exercise
  those contracts.
- After the run, no postmaster under `/var/tmp/pg-embed-1000` remained. Dead
  slot lock and pgpass files remain to be swept by the next bootstrap, and the
  documented best-effort async drop path can leave one data-directory slot
  behind (56 MB) until that sweep; no postmaster process is leaked.

### Eliminated and retained mechanisms

- **Eliminated:** `warm-postgres` UTC/UCT repair (verified redundant);
  old package alias and duplicate `ortho_config`/`dirs` dependency trees;
  `ensure_worker_env`/`with_worker_guard` guard plumbing; vendored pg-embed
  guides.
- **Introduced:** Makefile tool-version check and `PGTESTKIT_VERSION`;
  contract tests for worker presence, version drift, and the retired package;
  provenance record; ExecPlan and this postmortem.
- **Retained with justification:** slot-contention retry with bounded
  backoff and cached fallback (linked to #516, pending upstream confirmation);
  `describe_error_chain`; template provisioning and process-shared cluster;
  `postgres` nextest profile timeouts; no `RSTEST_TIMEOUT` (guard `!Send`).
- **Not introduced:** any compatibility shim, process-environment mutation,
  or local replacement for worker handling.

### Migration effort and difficulties

The code change itself is small; the effort was concentrated in three areas:

1. Discovering and adapting the undocumented `ensure_worker_env` removal,
   including verifying that every lifecycle now needs `pg_worker`.
2. Provisioning and version-aligning `pg_worker` without a worker version
   query, resulting in `check-pgtestkit-tools` and contract tests.
3. Verification under heavy shared-host compile admission contention, which
   prevented a local baseline run from completing and made full-gate runs
   time-consuming.

### Remaining technical debt and limitations

- Worker/library alignment is checked indirectly (setup binary version plus
  worker presence) because upstream provides no worker version query (#522).
- `hash_directory` is imported from the hidden `test_support` module,
  following the upstream guide; this depends on a hidden path until upstream
  exposes it (#525).
- The slot retry and cached fallback remain as defence until #516 is
  resolved; they are not known to be redundant today.
- `spawn_blocking` remains in `embedded.rs` until async template helpers
  (#515) exist.
- Root privilege mode was not exercised locally; only unprivileged mode was
  available on this host.
- `warm-postgres` still relies on a local empty-cache check because cache
  population is best-effort (#519).
- The single-`ortho_config` dependency graph unifies `pgtestkit`'s
  unconditional `json5`, `yaml` and `toml` features into mxd's postgres test
  build; the disabled-format contracts are excluded there until upstream gates
  those features (#531).
- CI after-adoption timings are recorded in the Performance section from the
  draft pull-request run; the PostgreSQL coverage step's timing varies with
  runner cache state and is not a controlled comparison.

## Upstream recommendations

| Finding                                                             | Evidence                                                                                                                                   | Affected boundary                                             | Proposed direction                                                                                              | Priority   | Issue                                                              |
| ------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- | ---------- | ------------------------------------------------------------------ |
| `ensure_worker_env` removal undocumented                            | Compile error when adopting 0.9.0; neither changelog nor migration guide names it                                                          | v0.9.0 changelog, migration guide task 6                      | Add the removal and its replacement model to both, and audit the public-API diff for other omissions            | Medium     | [#521](https://github.com/leynos/pg-embed-setup-unpriv/issues/521) |
| No `pg_worker --version` / `--help`                                 | `pg_worker --version` exits 1 with `InvalidArgs`; adopters cannot check worker alignment directly                                          | `pg_worker` argument parser; users' guide worker provisioning | Handle version/help before loading config; document sibling-binary check for older releases                     | Low/Medium | [#522](https://github.com/leynos/pg-embed-setup-unpriv/issues/522) |
| `hash_directory` documented under hidden `test_support`             | Users' guide uses `pgtestkit::test_support::hash_directory`; module is `#[doc(hidden)]`                                                    | `pgtestkit::fixtures` / crate root docs                       | Re-export `hash_directory` from the documented `fixtures` module (or root) while keeping the old path as alias  | Low        | [#525](https://github.com/leynos/pg-embed-setup-unpriv/issues/525) |
| Slot contention retry and typed error                               | Local message-matching retry linked to open upstream issue; `.claim-guard` fix present in source but not confirmed by a cross-process test | Direct and async cluster constructors                         | Add bounded retry and a typed slot-contention error as already requested                                        | Medium     | [#516](https://github.com/leynos/pg-embed-setup-unpriv/issues/516) |
| Async database and template helpers                                 | `embedded.rs` keeps a `spawn_blocking` wrapper                                                                                             | Async API                                                     | Provide async template/database helper methods                                                                  | Low        | [#515](https://github.com/leynos/pg-embed-setup-unpriv/issues/515) |
| Cache warming is best-effort with no complete-entry helper          | `warm-postgres` needs a throwaway bootstrap plus an empty-cache guard                                                                      | Cache API                                                     | Export a single verified warm-cache operation                                                                   | Low        | [#519](https://github.com/leynos/pg-embed-setup-unpriv/issues/519) |
| Worker discovery when `PATH` is not inherited is undocumented       | Launchers without user `PATH` miss `pg_worker`                                                                                             | Users' guide prerequisites/troubleshooting                    | Document discovery order and worker location                                                                    | Low        | [#520](https://github.com/leynos/pg-embed-setup-unpriv/issues/520) |
| Setup-only CLI needs `pg_worker` but the walkthroughs do not say so | `pgtestkit` fails with `bootstrap failed: pg_worker binary not found` even with a warm cache; hint suggests `cargo install --path .`       | Users' guide CLI/warm-up sections; worker error text          | Document worker prerequisite for CLI and warm-up; improve binstalled-user hint                                  | Low/Medium | [#526](https://github.com/leynos/pg-embed-setup-unpriv/issues/526) |
| No composite upgrade path for consumers crossing several releases   | v0.9.0 guide links only adjacent step; v0.7.0/v0.8.0 guides linked from deep sections                                                      | Migration guides index                                        | Add an index or "upgrading from earlier releases" section linking the steps in order                            | Low        | [#524](https://github.com/leynos/pg-embed-setup-unpriv/issues/524) |
| `ortho_config` format features always enabled on shared 0.12.0      | Downstream postgres test builds parse JSON5 and YAML with their own features off; four mxd disabled-format tests failed until excluded     | `pgtestkit` `Cargo.toml` `ortho_config` dependency / features | Gate `ortho_config`'s `json5`, `yaml` and `toml` behind `pgtestkit`'s own features, or document the unification | Medium     | [#531](https://github.com/leynos/pg-embed-setup-unpriv/issues/531) |

The `pg-embed-setup-unpriv` issue tracker remains the canonical location for
these reports for v0.9.0; the repository name is retained upstream for this
release.
