# Post-adoption assessment: `diesel-cte-ext` v0.4.0-beta1 in mxd

This record is the concise downstream qualification report for adopting the
published `diesel-cte-ext` v0.4.0-beta1 prerelease in Marrakesh Express Daemon
(MXD). It records the exact versions and graph, the real SQLite and PostgreSQL
paths exercised, the prepared-statement identity regression, and the follow-up
needed before replacing the beta pin with stable v0.4.0.

## Scope and verified inputs

- MXD candidate revision: working branch
  `issue-905-adopt-diesel-cte-ext-v0-4-0-beta1-and-qualify-mxd-as-a-downstream-beta-consumer`,
  based on `5b86c0c9f1dddd7ae4d3c642955ea3084bce9800`.
- Upstream prerelease: `diesel-cte-ext` v0.4.0-beta1, the crates.io tarball
  with `.cargo_vcs_info.json` commit `582c8b38759633e7e67a5e2247717c2170c8fed1`
  and checksum
  `3cf03560e2802e1cf69e55b6bacfb77432f85332a1387bf6af26980031af65ac`.
- Release notes[^1]; migration guide[^2]; publication workflow run[^3].
- Locked graph (root `Cargo.lock`, 466 packages): `diesel` 2.4.1,
  `diesel-async` 0.10.1, `diesel_migrations` 2.4.0, `diesel_derives` 2.4.1,
  `diesel-cte-ext` 0.4.0-beta1 from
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
  adapters, the generated path property test and the PostgreSQL legacy-upgrade
  test also passed (9 tests in
  `/tmp/issue-905/test-property-postgres-path-3.out`).
- Legacy-schema upgrade paths: SQLite's pre-4.1.1 schema upgraded with
  migrations resolves seeded legacy bundle/category/article rows through the
  CTE helpers and then creates a new root article; the PostgreSQL legacy
  upgrade test resolves the same seeded rows through read-only CTE path
  queries. Both passed.
- The beta prepared-statement identity correction:
  `tests/cte_statement_cache.rs` executes typed `WithCte` queries with
  different runtime column lists on one SQLite connection and checks the
  swapped projected rows `(1, Some(30))` and `(30, Some(1))`; it also checks
  raw-SQL CTE rendering; the generated sequence properties execute 32
  pinned-seed sequences of up to eight CTE queries per single SQLite connection
  and compare each step with a fresh connection. All five tests passed
  (`/tmp/issue-905/test-property-sqlite-cache-3.out`). MXD production code uses
  only recursive `WithRecursive` through the path helpers and does not call
  non-recursive `WithCte`, so this test is explicitly a minimal consumer
  regression for upstream behaviour rather than a daemon production path.
- Existing protocol and startup paths: the repository's SQLite, PostgreSQL,
  wireframe-only, workspace-member, migration, startup/audit and validator
  suites are run through the normal local gates and hosted pull-request CI. The
  qualifying hosted CI run is 52613906598[^4] at candidate
  `43038c68739f4bdfb8c7de98c2697afc1c95c8f4`: the coverage job ran 809 SQLite
  tests (809 passed, 1 pre-existing skip) and 781 PostgreSQL tests (781 passed,
  1 pre-existing skip), with `generate-coverage` reporting `provider=external`,
  and all three `build-test` legs, `validator-sqlite`, `docs-tooling`,
  `build-test-result`, `Kani` and the other workflows passed.

### Property-based qualification

The generated path property in `src/db/tests/cte_path_tests/path_property.rs`
runs 64 pinned-seed paths over the seeded news and file-node trees on both
SQLite and embedded PostgreSQL, comparing `list_names_at_path` and
`resolve_file_node_path` against an in-memory model that includes valid,
unknown, empty interior and over-depth paths. `tests/cte_statement_cache.rs`
runs 32 pinned-seed sequences of generated `WithCte` specifications on one
SQLite connection and compares each step with a fresh connection; a second
property generates sequences of typed CTE projections with alternating runtime
column lists to cover the prepared-statement identity path. Both generated
properties passed alongside the fixed cases (5 tests in
`/tmp/issue-905/test-property-sqlite-cache-3.out`).

## Baseline and candidate differences

No production CTE query semantics changed: the same bundle/category, file-node
and article fixtures return the same rows, ordering, and error variants in the
shared SQLite/PostgreSQL scenarios. The beta's `WithRecursive` is non-static,
and the prepared-statement regression confirms that runtime CTE SQL is not
reused across distinct queries. The migration from the Git pin to crates.io
required no code changes beyond the manifest/feature updates; no compiler or
resolution defect was found in the beta during these paths.

SQLite linkage changed from `libsqlite3-sys` 0.35.0 to 0.40.0. Diesel 2.4
enables the crate's `bundled_bindings` feature, so the compiled bindings are
the pregenerated SQLite 3.54.1 set; the build script still probes `pkg-config`
for at least 3.45.3 and emitted `cargo:rustc-link-lib=sqlite3`, so MXD linked
the system shared library (development host `pkg-config` reported 3.46.1). No
static `libsqlite3.a` was installed on the qualification host, so
`SQLITE3_STATIC=1` could not be exercised locally; the default system linkage,
`pkg-config` path, and runtime capability audit were exercised. The
`SQLITE3_LIB_DIR` fallback remains the documented way to select a specific
library.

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
baseline revision; this was unrelated to the Diesel upgrade. A focused lockfile
update moved `tiny_http` to the advisory-patched 0.12.2 within `stateright`'s
`0.12` requirement, so `make audit` passes with no new exception.

The lockfile update exposed a CI cache interaction rather than a dependency
defect: the shared `generate-coverage` action's built-in GitHub cache restored
an older `~/.cargo/registry` archive (`Linux-llvmcov-*`) after the job's
`cargo fetch --locked` had downloaded `tiny_http` 0.12.2, so the offline
coverage resolver saw only 0.12.0 in run `52607824735` at `0aece09`. Passing
`cache-provider: external` on the coverage steps leaves registry ownership with
the job's setup-rust and `Swatinem/rust-cache`; a workflow contract pins the
setting. This is a repository CI fix, not an upstream `diesel-cte-ext` finding.

PR #863 and issue #361 proposed removing the temporary Git pin for a released
extension version. This beta adoption supersedes that intermediate change;
stable v0.4.0 adoption remains a follow-up once upstream publishes and MXD
qualifies it. Issues #767 (Wireframe alpha) and #904 (rstest-bdd) are parallel
dependency adoptions; if either lands first, the combined lockfile and feature
graph must be requalified before merge.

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

No confirmed upstream defect was found in the beta for the exercised paths. The
`WithCte` prepared-statement identity correction behaves as documented,
recursive CTEs resolve correctly on both backends, and `pgtestkit` 0.9.1
remains compatible. The full local gates and hosted pull-request CI are
recorded in pull request #907; hosted run `52613906598` at `43038c6` is green
on the required checks (`coverage`, `validator-sqlite`, `build-test-result`)
and the full test suites. Paths not exercised: production non-recursive
`WithCte` (MXD has no production call site), a locally statically linked SQLite
build (no static library on the host), and performance benchmarking (no
comparable methodology).

[^1]: <https://github.com/leynos/diesel-cte-ext/releases/tag/v0.4.0-beta1>

[^2]: <https://github.com/leynos/diesel-cte-ext/blob/v0.4.0-beta1/docs/v0-4-0-migration-guide.md>

[^3]: <https://github.com/leynos/diesel-cte-ext/actions/runs/52431720132>

[^4]: <https://github.com/leynos/mxd/actions/runs/52613906598>
