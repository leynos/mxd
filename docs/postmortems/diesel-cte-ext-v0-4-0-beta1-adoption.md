# Post-adoption assessment: `diesel-cte-ext` v0.4.0-beta1 in mxd

This record is the concise downstream qualification report for adopting the
published `diesel-cte-ext` v0.4.0-beta1 prerelease in Marrakesh Express Daemon
(MXD). It records the exact versions and graph, the real SQLite and PostgreSQL
paths exercised, the prepared-statement identity regression, and the follow-up
needed before replacing the beta pin with stable v0.4.0.

## Scope and verified inputs

- MXD candidate revision: working branch

  ```text
  issue-905-adopt-diesel-cte-ext-v0-4-0-beta1-and-qualify-mxd-as-a-downstream-beta-consumer
  ```

  rebased onto `main` at `766f1a7a997831a91f90ea123b7bd5e45da47413` (which
  includes PR #908, the rstest-bdd v0.6.1 adoption from issue #904, and
  transitively the prerequisite `tiny_http`/coverage-cache fixes from PR #909);
  the original baseline for comparison is
  `5b86c0c9f1dddd7ae4d3c642955ea3084bce9800`.
- Upstream prerelease: `diesel-cte-ext` v0.4.0-beta1, the crates.io tarball
  with `.cargo_vcs_info.json` commit `582c8b38759633e7e67a5e2247717c2170c8fed1`
  and checksum
  `3cf03560e2802e1cf69e55b6bacfb77432f85332a1387bf6af26980031af65ac`.
- Release notes[^1]; migration guide[^2]; publication workflow run[^3].
- Locked graph (root `Cargo.lock`, 591 `[[package]]` entries at this rebased
  head; 586 at the pre-adoption baseline.
  `cargo metadata --locked --offline --format-version 1` reports 466 packages
  in its resolved graph, 8 workspace members and 458 dependencies. Root
  requirement `diesel` `2.4`, `diesel-async` `0.10`, `diesel_migrations` `2.4`):
  `diesel` 2.4.1, `diesel-async` 0.10.1, `diesel_migrations` 2.4.0,
  `diesel_derives` 2.4.1, `diesel-cte-ext` 0.4.0-beta1 from
  `registry+https://github.com/rust-lang/crates.io-index`, `libsqlite3-sys`
  0.40.0, and `pq-sys` 0.7.5. `pgtestkit` remains 0.9.1 in the PostgreSQL test
  graph only.
- Baseline graph (revision `5b86c0c`) had `diesel` 2.3.14, `diesel-async`
  0.9.2, `diesel_migrations` 2.3.2, `diesel_derives` 2.3.4, `libsqlite3-sys`
  0.35.0, and the Git-pinned `diesel-cte-ext` 0.1.0 at
  `1457bb199adefd0ed368dfa9458fd4f07ae81679`. Main coverage run `52378748442` at
  `970d82c` and push-main run `52381868218` at `5b86c0c` provide the baseline
  qualification receipts.

## Resolution and feature graph

The root manifest declares the exact requirement `diesel-cte-ext` version
`=0.4.0-beta1` with `default-features = false` and `features = ["async"]`. The
root `sqlite` and `postgres` features each forward the corresponding extension
backend feature and `diesel-cte-ext/async`; beta1 requires that explicit
`async` feature because backend features no longer activate `diesel-async`.

`cargo metadata --locked` reports one `diesel-cte-ext` 0.4.0-beta1 package with
no Git or path source, and `cargo tree --locked` finds one member of each
Diesel family version for SQLite, PostgreSQL and wireframe-only feature sets.
The normal SQLite and wireframe trees contain `libsqlite3-sys` 0.40.0 (features
`bundled_bindings`, `default`, `min_sqlite_version_3_45_3`, `pkg-config`, and
`vcpkg`, without `bundled`) and no PostgreSQL driver. The normal PostgreSQL
tree contains `pq-sys` 0.7.5, no `libsqlite3-sys`, and no `pgtestkit`; the
PostgreSQL test graph adds only `pgtestkit` 0.9.1 with `async-api` and no
Diesel edge. A fresh isolated consumer with no inherited lockfile resolved
`diesel-cte-ext` 0.4.0-beta1, `diesel` 2.4.1, `diesel-async` 0.10.1, and
`libsqlite3-sys` 0.40.0 from crates.io.

## Scenarios exercised

- MXD production recursive path CTEs on independently migrated SQLite and
  embedded PostgreSQL databases: root and nested bundle/category listings
  (including trailing slash, ordering, empty and absent paths), path-based root
  article creation, article listing and lookup, negative controls for missing
  and invalid paths, transaction rollback on failed path lookup and on a forced
  post-insert link failure, and repeated path queries on one connection.
  File-node recursive path and alias resolution, child listing, empty-database
  behaviour, invalid interior segments, and root visibility checks run through
  the same shared scenarios. All seven shared SQLite scenarios, the generated
  path property test and the legacy-upgrade test passed (9 tests in
  `/tmp/issue-905/test-property-sqlite-path-2.out`); the seven PostgreSQL
  adapters and the generated path property test also passed (8 tests in
  `/tmp/issue-905/test-property-postgres-repair-1.out`).
- Legacy-schema upgrade paths: SQLite's pre-4.1.1 schema upgraded with
  migrations resolves seeded legacy bundle/category/article rows through the
  CTE helpers and then creates a new root article; the PostgreSQL legacy
  upgrade test resolves the same seeded rows through read-only CTE path queries
  (it ran in the separate schema-alignment suite, not in the 8-test targeted
  filter above; it passed in hosted PostgreSQL coverage). Both passed.
- The beta prepared-statement identity correction:
  `tests/cte_statement_cache.rs` executes typed `WithCte` queries with
  different runtime column lists on one SQLite connection and checks the
  swapped projected rows `(1, Some(30))` and `(30, Some(1))`; it also checks
  raw-SQL CTE rendering. The generated raw-SQL sequence property executes 32
  pinned-seed sequences of up to eight CTE queries per single SQLite connection
  and compares each step with both an explicit expected value and a fresh
  connection. The generated typed projection property executes 32 pinned-seed
  sequences of up to eight runtime column lists on a shared connection and
  checks explicit expected projections `(1, Some(30))` or `(30, Some(1))`. All
  five SQLite tests passed
  (`/tmp/issue-905/test-property-sqlite-cache-repair-2.out` and re-run
  `/tmp/issue-905/test-cte-sqlite-8.out`).
  `tests/cte_statement_cache_postgres.rs` covers the same correction on
  embedded PostgreSQL: two tests on one connection execute typed `WithCte`
  queries with those two runtime column lists and assert `(1, Some(30))`,
  `(30, Some(1))`, and the repeated first projection, plus a four-step
  alternating sequence; both passed against embedded PostgreSQL 19.0
  (`/tmp/issue-905/test-cte-pg-8.out`). The PostgreSQL test requires
  `pgtestkit` 0.9.1, an embedded `PostgreSQL` 19.0 install and the pinned
  worker, and runs in the PostgreSQL test lane (not the SQLite lane, because
  `tests/cte_statement_cache_postgres.rs` is compiled only with the `postgres`
  feature). MXD production code uses only recursive `WithRecursive` through the
  path helpers and does not call non-recursive `WithCte`, so both test files
  are explicitly minimal consumer regressions for upstream behaviour rather
  than daemon production paths.
- Existing protocol and startup paths: the repository's SQLite, PostgreSQL,
  wireframe-only, workspace-member, migration, startup/audit and validator
  suites are run through the normal local gates and hosted pull-request CI. The
  latest qualifying hosted CI run on the rebased candidate is 52837367454[^4] at
  `0607c0d5cb26b89361e0ee92730051bb16b57913` (base
  `766f1a7a997831a91f90ea123b7bd5e45da47413`, after PR #908 combined the
  rstest-bdd v0.6.1 adoption with this change); its coverage job ran 822 SQLite
  tests (822 passed, 4 skips) and 794 PostgreSQL tests (794 passed, 4 skips,
  including the two new `cte_statement_cache_postgres` tests) with both
  `generate-coverage` steps reporting `provider=external` (`setup-rust` reported
  `provider=github` for its own cache), and all three `build-test` legs,
  `validator-sqlite`, `docs-tooling`, `build-test-result`, Kani, Loom, Proofs,
  Release Dry Run, CodeQL and the analysis workflows passed. The four skips per
  lane match the main coverage run `52820610904` at the same base `766f1a7`
  (808 SQLite and 784 PostgreSQL tests with 4 skips each); they are the three
  scenario skips introduced by PR #908 plus one pre-existing skip. The
  preceding rebased-head runs are 52835334937 at
  `13e7efc764e668cd7cba4390d538170ecd12937d`, 52831503576 at
  `939fe8199ea7950e6c88c1b7d309c39327b11855` and 52825665953 at
  `d119bcd75dfcfabf54a93df8c6dcdcae00573d75`, all successful with the same
  822/794 counts and four skips per lane, and earlier qualifying runs are
  52818868284[^5] at `82a90a7418a774636edd08b11613f8171cd8cec0` (base
  `4f6be426a86288cd10797c550ff95d5edf258ea6`, after PR #909; 812 SQLite and 784
  PostgreSQL tests passed, 1 skip each), 52822892231 at `4fe25fa` (same 812/784
  counts), 52810265145 at `a6e6919`, 52799708726[^6] at
  `94c221371fb564ee417d5f456a9f5a8c6cafa011`, 52784141316[^7] at
  `4ce1834684cf8b8c73b2a7d5173d650e71a07db9` (812 SQLite and 782 PostgreSQL
  tests), 52702982237[^8] at `ecf896d4a18c8df7e536b326678d9761137154d1`
  (pre-rebase base) and 52671660584[^9] at
  `be32100aaace131ee48378339e18e289af71dd09` (earlier repair tip). The
  PostgreSQL coverage leg ran validator login and XOR integration tests against
  the PostgreSQL server (`validator::login` and `validator::xor_compat`
  passed). CodeScene's hosted review passed on `0607c0d`, `13e7efc`, `939fe81`,
  `d119bcd`, `82a90a7`, `94c2213` and `4ce1834` (all six quality gates), and
  local `cs delta 766f1a7 0607c0d --error-on-warnings` is clean; the earlier
  `766f1a7..13e7efc`, `766f1a7..939fe81`, `766f1a7..d119bcd`,
  `4f6be42..82a90a7`, `4f6be42..94c2213` and other deltas were also clean.

### Property-based qualification

The generated path property in `src/db/tests/cte_path_tests/path_property.rs`
runs 64 pinned-seed paths over the seeded news and file-node trees on both
SQLite and embedded PostgreSQL, comparing `list_names_at_path` and
`resolve_file_node_path` against an in-memory model that includes valid,
unknown, empty interior and over-depth paths. `tests/cte_statement_cache.rs`
runs 32 pinned-seed sequences of generated `WithCte` specifications on one
SQLite connection and compares each step with both its expected value and a
fresh connection; a second property generates sequences of typed CTE
projections with alternating runtime column lists on the shared connection and
checks explicit expected projections to cover the prepared-statement identity
path. Both generated properties passed alongside the fixed cases (5 tests in
`/tmp/issue-905/test-property-sqlite-cache-repair-2.out`). The PostgreSQL
statement-cache target adds two fixed cases on embedded PostgreSQL 19.0
(`/tmp/issue-905/test-cte-pg-8.out`); hosted CI runs 52818868284 at `82a90a7`
and 52799708726 at `94c2213` include that target in the PostgreSQL coverage
lane (784 tests passed, 1 pre-existing skip), and the SQLite target's five
tests also pass in the current SQLite lane
(`/tmp/issue-905/test-cte-sqlite-8.out`).

## Baseline and candidate differences

No production CTE query semantics changed in the code diff: no production
(non-test) source file under `src/` was edited for this adoption, and the
baseline CI receipts show the existing production path, migration and protocol
suites passing. The new shared scenarios were also replayed on the known-good
Git-pinned baseline at `5b86c0c9f1dddd7ae4d3c642955ea3084bce9800` with the same
test files copied onto that revision: the SQLite path suite passed 9/9
(`/tmp/issue-905/baseline-cte-path-tests.out`) and the PostgreSQL path suite
passed 8/8 (`/tmp/issue-905/baseline-cte-path-postgres-tests.out`). The only
candidate-versus-baseline behavioural difference demonstrated by the new tests
is the prepared-statement identity correction: on the Git pin, the replayed
`tests/cte_statement_cache.rs` failed 2 of 5 tests with
`typed_with_cte_queries_honour_their_runtime_column_lists` returning
`(1, Some(30))` for the swapped `(bundle_id, id)` column list and
`typed_with_cte_sequences_keep_per_query_projections` failing on its first
generated sequence (`/tmp/issue-905/baseline-statement-cache.out`); on beta1
all 5 SQLite tests pass
(`/tmp/issue-905/test-property-sqlite-cache-repair-2.out`) and the two
PostgreSQL statement-cache tests pass on embedded PostgreSQL 19.0
(`/tmp/issue-905/test-cte-pg-8.out`); the PostgreSQL test file was added after
the baseline replay and so was not replayed on the Git pin. The PostgreSQL
statement-cache test file was not replayed on the Git pin (the baseline replay
predates it, and it is a consumer regression for upstream behaviour rather than
MXD production code). The beta's `WithRecursive` is non-static and recursive
CTE rendering already passed for both revisions. The migration from the Git pin
to crates.io required no production code changes beyond the manifest/feature
updates; no compiler or resolution defect was found in the beta during these
paths.

SQLite linkage changed from `libsqlite3-sys` 0.35.0 to 0.40.0. Diesel 2.4
enables the crate's `bundled_bindings` feature, so the compiled bindings are
the pregenerated SQLite 3.54.1 set; the build script still probes `pkg-config`
for at least 3.45.3 and emitted `cargo:rustc-link-lib=sqlite3`, so MXD linked
the system shared library (development host `pkg-config` reported 3.46.1). A
static `libsqlite3.a` is not installed in the host's default library path, so a
cached system SQLite 3.46.1 static archive from an existing container layer was
supplied through `SQLITE3_LIB_DIR` with `SQLITE3_STATIC=1`,
`SQLITE3_NO_PKG_CONFIG=1`. `pkg-config` 0.3.32 does read `SQLITE3_STATIC` and
passes `--static`, but on this host the successful probe still emitted
`cargo:rustc-link-lib=sqlite3` without `static=`: `pkg-config` only emits
`static=sqlite3` when it finds a `libsqlite3.a` outside the system library roots
(`/usr` by default). Setting `SQLITE3_NO_PKG_CONFIG=1` forces the fallback
that emits `cargo:rustc-link-lib=static=sqlite3` and links the archive from
`SQLITE3_LIB_DIR`. A minimal probe crate with `libsqlite3-sys = "=0.40.0"` and
no MXD code confirmed this: it compiled and ran with `ldd` showing no
`libsqlite3.so` in the fallback case (`sqlite version: 3.46.1`), and
`libsqlite3.so.0` in the pkg-config case. The same variables were used for the
MXD SQLite static-archive test run, which passed 9 CTE path tests, 57
`db::audit` tests and 5 `cte_statement_cache` tests
(`/tmp/issue-905/static-candidate-tests.out`); the built `mxd` binaries have no
`libsqlite3.so` dependency. The default system linkage, `pkg-config` path,
static `SQLITE3_LIB_DIR` path and runtime capability audit are exercised;
`SQLITE3_STATIC=1` against a host static archive in the default library path
remains unexercised because none is installed there. The `SQLITE3_LIB_DIR`
fallback remains the documented way to select a specific library; the
pkg-config interaction is recorded as upstream `libsqlite3-sys`/`pkg-config`
friction rather than a `diesel-cte-ext` defect. Upstream, rusqlite issue
`#510`[^10] tracks explicit `SQLITE3_LIB_DIR`/`SQLITE3_STATIC` selection being
ignored in favour of `pkg-config`, and rusqlite pull request `#2057`[^11]
describes the related `SQLITE3_STATIC=1`/`SQLITE3_LIB_DIR` case. The minimal
reproduction is the probe crate above: with `SQLITE3_LIB_DIR` pointing at a
directory holding `libsqlite3.a` (no `pkgconfig/sqlite3.pc`) and
`SQLITE3_STATIC=1`, the build script's `pkg-config` probe succeeds against the
host system library and emits `cargo:rustc-link-lib=sqlite3` with
`cargo:rustc-link-search=native=/usr/lib64`, so the binary dynamically links
`libsqlite3.so.0` rather than the archive in `SQLITE3_LIB_DIR`; expected, the
archive in `SQLITE3_LIB_DIR` is linked statically
(`rustc-link-lib=static=sqlite3`, no `libsqlite3.so` in `ldd`), actual as
described. Setting `SQLITE3_NO_PKG_CONFIG=1` yields the expected static link.
No new upstream issue was filed because these tracking items already cover the
finding; the `diesel-cte-ext` beta itself showed no defect. This is an observed
host result rather than a guarantee for every successful probe: a `pkg-config`
probe can emit `static=sqlite3` when it locates an archive outside the system
library roots.

The reproduction is two source files. `Cargo.toml` declares the same
`libsqlite3-sys` 0.40.0 feature set MXD uses:

```toml
[package]
name = "static-probe"
version = "0.0.0"
edition = "2021"

[dependencies]
libsqlite3-sys = { version = "=0.40.0", default-features = false, features = [
    "bundled_bindings", "min_sqlite_version_3_45_3", "pkg-config", "vcpkg",
] }
```

`src/main.rs` prints the version of the library the binary actually links:

```rust
fn main() {
    let version = unsafe { std::ffi::CStr::from_ptr(libsqlite3_sys::sqlite3_libversion()) };
    println!("sqlite version: {}", version.to_str().unwrap_or("invalid"));
}
```

With a static archive copied to `/tmp/sqlite-static/lib/libsqlite3.a` (no
`pkgconfig/sqlite3.pc` beside it), run the two cases from the crate directory:

```sh
# Prerequisite: populate an empty Cargo cache and create the probe crate's
# lockfile before the offline probes (or remove --offline from both commands).
cargo fetch

# actual: pkg-config probe succeeds against the host library and emits
# cargo:rustc-link-lib=sqlite3; ldd shows libsqlite3.so.0
SQLITE3_LIB_DIR=/tmp/sqlite-static/lib SQLITE3_STATIC=1 \
    cargo run -vv --offline --target-dir target/pkg-config
ldd target/pkg-config/debug/static-probe | grep sqlite3

# expected: SQLITE3_NO_PKG_CONFIG=1 takes the fallback, emits
# cargo:rustc-link-lib=static=sqlite3 from SQLITE3_LIB_DIR, and ldd lists
# no libsqlite3.so
SQLITE3_LIB_DIR=/tmp/sqlite-static/lib SQLITE3_STATIC=1 SQLITE3_NO_PKG_CONFIG=1 \
    cargo run -vv --offline --target-dir target/static
ldd target/static/debug/static-probe | grep sqlite3 || echo no-libsqlite3-so
```

On the recorded host both printed `sqlite version: 3.46.1` (the version of that
host's system SQLite and copied archive; other hosts or archives will report
their own version), and `cargo -vv` shows the build script's
`cargo:rustc-link-lib` output. The difference is the linkage reported by `ldd`:
the first lists `libsqlite3.so.0`, the second lists no `libsqlite3.so`.

No performance claim is made: the shared-host wall times are not comparable
across revisions.

## Audit and issue reconciliation

RUSTSEC-2026-0459 affects `libsqlite3-sys` before 0.39.0 through the SQLite
copy bundled by that crate. The locked graph selects patched `libsqlite3-sys`
0.40.0 with no `bundled` or `bundled-sqlcipher` feature, so MXD does not ship
the vulnerable bundled copy. `make audit` passes without the
`.cargo/audit.toml` exception, and the exception tracked by issue #709 was
removed. Hosts linking system SQLite older than 3.54.0 remain responsible for
their distro's CVE-2026-119375 update; the start-up audit checks capability,
not that advisory.

Hosted CI's dependency audit also flagged RUSTSEC-2026-0729 and
RUSTSEC-2026-0730 against `tiny_http` 0.12.0, a pre-existing dependency of
`stateright` 0.31 in the `mxd-verification` workspace member and present at the
baseline revision; this was unrelated to the Diesel upgrade. During the initial
beta qualification a focused lockfile update moved `tiny_http` to the
advisory-patched 0.12.2 within `stateright`'s `0.12` requirement, and that
lockfile change exposed a CI cache interaction rather than a dependency defect:
the shared `generate-coverage` action's built-in GitHub cache restored an older
`~/.cargo/registry` archive (`Linux-llvmcov-*`) after the job's
`cargo fetch --locked` had downloaded `tiny_http` 0.12.2, so the offline
coverage resolver saw only 0.12.0 in run `52607824735` at `0aece09`. Passing
`cache-provider: external` on the coverage steps leaves registry ownership with
the job's setup-rust and `Swatinem/rust-cache`; a workflow contract pins the
setting. Both fixes were later landed separately on `main` as PR #909
(`4f6be42`), and this branch was rebased onto that base, so the current PR diff
contains neither the `tiny_http` lockfile update nor the workflow cache change.
Neither is an upstream `diesel-cte-ext` finding.

PR #863 and issue #361 proposed removing the temporary Git pin for a released
extension version. This beta adoption supersedes that intermediate change;
stable v0.4.0 adoption remains a follow-up once upstream publishes and MXD
qualifies it. Issues #767 (Wireframe alpha) and #904 (rstest-bdd) are parallel
dependency adoptions. The rstest-bdd v0.6.1 adoption (#904) landed on `main` as
PR #908 (`766f1a7`), and this branch was rebased onto that tip; the rebase
combined the two lockfile families without conflicts (the `rstest-bdd` 0.6.1
entries replace 0.6.0 while the `diesel-cte-ext` beta1 and Diesel 2.4 entries
are unchanged), and the rebased candidate is requalified by hosted pull-request
CI before merge. If #767 lands first, the combined lockfile and feature graph
must likewise be requalified before merge.

## Migration recommendations

Pin exact `=0.4.0-beta1` while the prerelease is being qualified, enable
`default-features = false` with only the needed backend feature, and add the
explicit `async` feature alongside a backend feature when using async
connections. Align `diesel` 2.4, `diesel-async` 0.10, and `diesel_migrations`
2.4 across all manifests. Keep `libsqlite3-sys` 0.39 or later on system-SQLite
linkages so the advisory exception is unnecessary. Do not replace the exact
beta requirement with a caret `0.4` requirement until stable v0.4.0 is
published and requalified.

## Upstream findings

No new confirmed upstream defect was found in beta1 for the exercised paths
(the baseline Git pin's statement-cache identity defect is recorded above). The
`WithCte` prepared-statement identity correction behaves as documented on
SQLite (five tests) and embedded PostgreSQL (two tests), recursive CTEs resolve
correctly on both backends, and `pgtestkit` 0.9.1 remains compatible. The only
upstream friction observed is in `libsqlite3-sys` 0.40.0/`pkg-config` (on the
development host the `pkg-config` probe emitted a non-static
`rustc-link-lib=sqlite3` despite `SQLITE3_STATIC=1` and `SQLITE3_LIB_DIR`; the
minimal probe crate locked `pkg-config` 0.3.34, while MXD's lockfile uses
0.3.32), already tracked by rusqlite issue `#510`[^10] and pull request
`#2057`[^11] with the minimal probe crate reproduction above; no duplicate
issue was filed and this is not a `diesel-cte-ext` defect. The full local gates
and hosted pull-request CI are recorded in pull request #907; hosted run
52837367454[^4] at `0607c0d` (base `766f1a7`) is green on the required checks
(`coverage`, `validator-sqlite`, `build-test-result`) and the full test suites,
with 52835334937 at `13e7efc`, 52831503576 at `939fe81` and 52825665953 at
`d119bcd` (all successful, same 822/794 counts and four skips per lane),
52818868284[^5] at `82a90a7`, 52822892231 at `4fe25fa`, 52799708726[^6] at
`94c2213`, 52784141316[^7] at `4ce1834`, 52702982237[^8] at `ecf896d` and
52671660584[^9] at `be32100` covering the earlier heads. Paths not exercised:
production non-recursive `WithCte` (MXD has no production call site; the
PostgreSQL qualification is a minimal consumer regression), a host-default
`SQLITE3_STATIC=1` build through pkg-config against a static archive inside the
system library roots (no static `libsqlite3.a` is installed in the default
library path; the outside-roots case was run in the probe above and still
linked the shared library, and the cached archive `SQLITE3_LIB_DIR` with
`SQLITE3_NO_PKG_CONFIG=1` check is recorded above), a separately invoked local
`make test-validator-postgres` (the hosted PostgreSQL coverage leg ran its
validator tests; the SQLite validator target passed), and performance
benchmarking (no comparable methodology).

[^1]: <https://github.com/leynos/diesel-cte-ext/releases/tag/v0.4.0-beta1>

[^2]: <https://github.com/leynos/diesel-cte-ext/blob/v0.4.0-beta1/docs/v0-4-0-migration-guide.md>

[^3]: <https://github.com/leynos/diesel-cte-ext/actions/runs/52431720132>

[^4]: <https://github.com/leynos/mxd/actions/runs/52837367454>

[^5]: <https://github.com/leynos/mxd/actions/runs/52818868284>

[^6]: <https://github.com/leynos/mxd/actions/runs/52799708726>

[^7]: <https://github.com/leynos/mxd/actions/runs/52784141316>

[^8]: <https://github.com/leynos/mxd/actions/runs/52702982237>

[^9]: <https://github.com/leynos/mxd/actions/runs/52671660584>

[^10]: <https://github.com/rusqlite/rusqlite/issues/510>

[^11]: <https://github.com/rusqlite/rusqlite/pull/2057>
