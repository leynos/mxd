# Post-adoption assessment: `pgtestkit` 0.9.0 in mxd

This record assesses adopting `pgtestkit` 0.9.0 as mxd's embedded-PostgreSQL
test harness, replacing `pg-embed-setup-unpriv` 0.7.0. It distinguishes what
the migration demonstrated from what remained hypothesis or unverified, and it
recommends upstream actions with links to tracked issues. The historical
execution record, including the living plan's contemporaneous notes, is
[`docs/execplans/issue-828-adopt-pgtestkit-v0-9-0.md`](../execplans/issue-828-adopt-pgtestkit-v0-9-0.md).

> **0.9.1 update (2026-12-23):** The branch now ships `pgtestkit` 0.9.1.
> The 0.9.0 measurements, assessments and upstream recommendations below
> remain historical evidence. Version 0.9.1 removes YAML configuration
> support, makes `json5` and `toml` explicit pgtestkit features, repairs stale
> binary cache entries automatically, and resolves upstream #531, so the
> disabled-format contracts are restored in PostgreSQL test builds.

## Revised worker handoff

The original implementation checked the selected file but left discovery to
pgtestkit. The revised harness checks both the source and a versioned copy
published without overwriting an existing file. It passes the verified path to
the explicit constructors and `shared_cluster_handle_with`. Direct retry tests
simulate replacement during backoff. The shared fixture checks at handoff only.
Its private retries and shutdown rely on an unchanged install. Mid-run
replacement is unsupported. No check guarantees protection against arbitrary
concurrent filesystem mutation.

The repeat-publication regression checks preservation of a live file. The
template test exercises the real shared fixture, while isolated children
exercise missing and mismatched overrides. The workflow contracts exercise
warm-up with simulated tools. Hosted execution of the main coverage lane
requires a merge.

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
  contains both `pgtestkit` and `pg_worker`. All five official v0.9.0 release
  archives were checked against their published `.sha256` assets before the
  extracted binary digests were recorded in
  `test-util/src/postgres/pgtestkit-release-checksums.txt`; archive digests are
  listed in the provenance record.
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
  [#525](https://github.com/leynos/pg-embed-setup-unpriv/issues/525). mxd
  initially followed the guide, then removed the dependency: the template key
  is now derived from the embedded Diesel migrations through the public
  `diesel::migration::MigrationSource` API, so the harness imports no hidden
  `test_support` path. The upstream documentation gap remains for other
  adopters.
- The guide does not state that `pg_worker` has no `--version` (and no
  `--help`). The original preflight inferred alignment from the sibling
  `pgtestkit` binary's `--version` and the presence of `pg_worker`. The missing
  worker version query is tracked upstream as
  [#522](https://github.com/leynos/pg-embed-setup-unpriv/issues/522), raised
  during another downstream adoption. A concrete downstream consequence was
  observed locally: the Makefile prepends `$(HOME)/.cargo/bin` to `PATH`, so a
  residual 0.5.2 `pg_worker` from the old package, earlier in `PATH` than the
  0.9.0 install directory, was executed by `pgtestkit`. Its older extractor
  skipped tar hard links: the fresh 19.0.0 extraction had 253 fewer
  `share/timezone` files, with `UTC`, `UCT` and `Etc/UTC` missing, while the
  matching 0.9.0 worker extracted all 2,753 files with `UTC` and `UCT` present.
  `make check-pgtestkit-tools` initially rejected that shadowing by requiring
  the resolved `pg_worker` to be the executable named `pg_worker` in the
  verified `pgtestkit` binary's directory, including when `PG_EMBEDDED_WORKER`
  was set. That co-location rule was later superseded by pinned-release SHA-256
  verification (see the assessment and review reconciliation repair entry in
  Verification evidence below). The Make preflight compares both binaries with
  the official v0.9.0 digests. The harness independently checks the selected
  worker on each startup. Both accept a matching worker wherever
  `PG_EMBEDDED_WORKER` points and reject a mismatched or source-built worker.
  Until upstream #522 provides a worker version query, digest identity is the
  version proof and requires maintaining the pinned digest manifest when the
  locked release changes.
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
  slot sweep and `lock_new_slot`. Because the issue is unconfirmed, the retry in
  `test-util/src/postgres/retry_policy.rs` and the cached fallback in
  `test-util/src/postgres/shared.rs` remain linked to #516.
- The fresh-extraction time-zone behaviour was verified directly rather than
  inferred from release notes: a fresh 0.9.0 extraction of PostgreSQL 19.0.0
  with the matching 0.9.0 `pg_worker` contains regular files
  `share/timezone/UTC`, `share/timezone/UCT`, and `share/timezone/Etc/UTC`. A
  standalone Diesel 2.3 probe (`TestCluster::new_split`, then
  `PgConnection::establish`, `SET TIME ZONE 'UTC'`, and
  `SELECT current_setting('TimeZone')` against the fresh cache
  `/home/leynos/.cache/pgtestkit-828-perf-valid`) printed `timezone=UTC` and
  exited 0; no postmaster process remained afterwards. A fresh extraction needs
  no timezone repair. However, an older cache entry from a skip-hard-link
  download can remain stale locally or on a persisted runner, and `pgtestkit`
  trusts an entry with `.complete` and `bin/` without checking its timezone
  data. `make warm-postgres` therefore runs
  `scripts/verify-pgtestkit-cache.sh`, which repairs a missing or dangling
  `share/timezone/UTC` alias from `UCT` (including through a symlinked cache
  root) and otherwise fails with an actionable `rm -rf` command for an
  incomplete entry or tree. This preserves the effect of the old #665 repair
  for legacy entries while documenting that fresh 0.9.0 extractions need none.

## Performance

### Method and environment

The controlled local comparison ran the unchanged baseline source snapshot
(`git archive 3657c9d`, the pull-request base) against the migrated worktree on
the same host, same day, with consistent 0.2 s RSS sampling.

- Host: Rocky Linux 10.2 (kernel 6.12.0-211.62.1.el10_2.x86_64), AMD Ryzen 9
  3900 with 24 logical CPUs visible, 125 GiB RAM. This session's cgroup allowed
  18 CPUs and 96 GiB. Shared compile-admission capacity was four, and the host
  load average from other agents was roughly 26–112 during the measured runs,
  so wall-clock times are noisy; raw repetitions and medians are shown rather
  than a single number.
- Tools: baseline used the published `pg-embed-setup-unpriv` 0.7.0 helper pair
  in `/home/leynos/.cache/pgtestkit-828-baseline-070` with its own populated
  cache (`...-baseline-cache`); after used the installed `pgtestkit` 0.9.0 pair
  with the populated cache `...-after-cold1-cache`. The separately verified
  clean-install pair (the same two binaries from
  `cargo binstall pgtestkit@0.9.0` into `...-clean-install`) is used for the
  suite runs. Both sides used PostgreSQL 19.0.0 from the same upstream release
  archive.
- Warm-up: `make warm-postgres` with a fresh throwaway `PG_RUNTIME_DIR` and
  `PG_DATA_DIR` under `/tmp` each repetition. Cold repetitions used a new empty
  `PG_BINARY_CACHE_DIR` with a scoped `GITHUB_TOKEN` for the release lookup;
  warm repetitions used the already-populated cache. Five warm repetitions and
  three cold repetitions per side. Where a run failed for an unrelated reason
  (an anonymous GitHub 403, an empty token), that attempt was discarded and
  repeated; the discarded attempts are listed below.
- Rust suite: `cargo nextest run --locked` with `--no-default-features` and
  features `postgres test-support legacy-networking` through
  `/tmp/bench_runner3.py`, with `NEXTEST_PROFILE=postgres`, a fresh
  `PG_EMBED_ROOT` per run, and prebuilt target directories
  (`...-baseline-target` and `~/.cache/pgtestkit-828-after-target`) so
  compilation was outside the measured window. The worktree `target/` directory
  was removed by an external host cleanup partway through the focused runs, so
  the after side was rebuilt with the same flags into the stable cache
  directory before measurements resumed. The after side used
  `RUSTFLAGS="-D warnings -Zthreads=8 -Clink-arg=-fuse-ld=mold"`, matching the
  repository gate; the baseline side used the same toolchain without gate
  flags, which does not affect test execution. The runner sampled descendant
  process RSS every 0.2 s, plus any `postgres` process whose command line
  contained the run's unique `PG_EMBED_ROOT`, and recorded `du` sizes, slot
  directories, and leftover processes after each run.
- Focused provisioning: individual PostgreSQL tests selected with nextest's
  `-E` filter, each in a fresh `PG_EMBED_ROOT`, to compare per-test database
  provisioning and check serial (`-j 1`) versus default parallelism.
- Caveat: 0.7.0 runs unprivileged bootstrap in-process and ignores the worker
  (`test_support/fixtures.rs`
  `worker_binary_from_env_ignores_env_for_unprivileged_bootstrap`), while 0.9.0
  selects the subprocess worker when one resolves. The comparison therefore
  includes that execution-mode change, which is part of adopting 0.9.0 rather
  than a controllable variable.

### Warm-up results

`make warm-postgres` (seconds; median in bold):

| Side     | Cold cache (3 reps)                 | Warm cache (5 reps)                           | Cold peak descendant RSS sum     | Single-process peak           | Warm directory size                                      |
| -------- | ----------------------------------- | --------------------------------------------- | -------------------------------- | ----------------------------- | -------------------------------------------------------- |
| Baseline | 22.356, 21.731, 19.487 → **21.731** | 1.181, 1.294, 1.099, 1.565, 1.232 → **1.232** | **117,128 KB** (110,356–123,980) | **85,156 KB** (79,436–92,780) | 119 MB install only                                      |
| After    | 20.449, 20.337, 18.819 → **20.337** | 1.258, 1.182, 1.232, 1.216, 1.488 → **1.232** | **124,224 KB** (117,208–125,556) | **86,108 KB** (80,100–91,484) | **158 MB** (119 MB install + 40 MB initialized data dir) |

Warm-cache peak descendant RSS sum median was 80,328 KB baseline and 83,672 KB
after (single-process median 58,760 KB vs 56,676 KB). The warm-up cost is
therefore comparable within host noise: cold is about 6% faster after and warm
is identical at the median, while the after side leaves a 40 MB initialized
`data` directory in the throwaway tree (157–158 MB versus 118–119 MB). The
binary cache is 119 MB on both sides. The after timings include the new
`scripts/verify-pgtestkit-cache.sh` pass over the cache and install tree.

Discarded failed attempts: one baseline anonymous cold run returned GitHub HTTP
403 during release lookup, and one after cold run with an empty token exited 2
after 0.3 s. Earlier non-controlled runs that resolved an ambient 0.5.2
`pg_worker` produced a 253-file-short extraction without `UTC`/`UCT`; those
timings are excluded and the failure mode is described under Documentation.

### Full PostgreSQL suite results

Three repetitions per side at nextest's default parallelism, each with a fresh
`PG_EMBED_ROOT`:

| Run        | Host load before → after | Process wall | nextest wall | Sum of test times | Longest test | Avg concurrency | Tests passed       | Peak RSS sum (marked)       | Peak postmasters | Root size | Leftover processes |
| ---------- | ------------------------ | ------------ | ------------ | ----------------- | ------------ | --------------- | ------------------ | --------------------------- | ---------------- | --------- | ------------------ |
| Baseline 1 | 26.24 → 31.44            | 25.484 s     | 23.077 s     | 340.031 s         | 7.271 s      | 14.73           | 549/549            | 1,219,780 KB (843,096 KB)   | 13               | 119 MB    | 0                  |
| Baseline 2 | 29.67 → 28.62            | 21.224 s     | 18.117 s     | 259.220 s         | 6.779 s      | 14.31           | 548/549 (1 failed) | 1,734,092 KB (1,267,408 KB) | 17               | 119 MB    | 0                  |
| Baseline 3 | 42.85 → 58.75            | 39.161 s     | 35.186 s     | 599.024 s         | 10.810 s     | 17.02           | 549/549            | 1,659,360 KB (1,156,612 KB) | 18               | 119 MB    | 0                  |
| After 1    | 29.88 → 35.58            | 28.365 s     | 25.380 s     | 390.969 s         | 9.937 s      | 15.40           | 546/546            | 1,475,500 KB (1,040,608 KB) | 16               | 174 MB    | 0                  |
| After 2    | 28.62 → 28.23            | 23.929 s     | 20.758 s     | 312.537 s         | 7.480 s      | 15.06           | 546/546            | 1,944,876 KB (1,420,380 KB) | 17               | 174 MB    | 0                  |
| After 3    | 61.31 → 111.91           | 100.217 s    | 80.801 s     | 1,386.403 s       | 22.100 s     | 17.16           | 546/546            | 2,067,696 KB (1,581,908 KB) | 18               | 174 MB    | 0                  |

Medians per side (baseline / after): process wall 25.484 / 28.365 s, nextest
wall 23.077 / 25.380 s, sum of test times 340.031 / 390.969 s, longest test
7.271 / 9.937 s, average concurrency 14.73 / 15.40, peak RSS sum 1,659,360 /
1,944,876 KB. All after repetitions passed. The one baseline failure was
`wireframe_xor_compat::wireframe_xor_compat_xor_encoded_login_succeeds` in
repetition 2, panicking at `tests/wireframe_xor_compat.rs:138` with
`failed to start wireframe test server`; that test passed in baseline
repetitions 1 and 3 and in every after repetition, and belongs to the same
host-load-sensitive wireframe test-server startup class observed before the
migration. It is reported rather than discarded.

The baseline ran 549 tests and the after tree ran 546: the four
`mxd::server::cli::tests::disabled_formats` cases are excluded from PostgreSQL
test builds because `pgtestkit`'s `ortho_config` features unify format parsing
(the contract is covered by the default test build), and the after tree adds
the template-name integration test
(`template_database_name_tracks_embedded_migrations`).

Test counts and wall time are close, but the medians are 10–15% longer on the
after side in repetitions 1 and 2 (paired at moderate host load), and
repetition 3 was 2.3× longer during a load spike to 112. Test-time sums reduce
the effect of scheduling differences. The sums after adoption were
approximately 15% higher in repetition 1 and 21% higher in repetition 2. In
repetition 3 the sum was 2.3 times the baseline. The difference was not uniform
across workloads: in the focused runs below, the fresh-cluster UTC test was
slower after (median 6.995 vs 1.880 s), the two-cluster isolation test was
faster after under lower host load (3.734 vs 9.214 s, baseline load 69.8–76.6
versus after 53.8–69.0), and template-clone and admin medians were close (2.310
vs 2.818 s and 2.662 vs 2.386 s). Wireframe BDD binaries, which start a fresh
cluster per scenario, were markedly slower after in paired suite runs. That
fresh-cluster pattern is consistent with the execution-mode change (0.7.0
bootstraps in-process for unprivileged runs; 0.9.0 launches the `pg_worker`
subprocess for setup, start, stop and cleanup), because tests that start fresh
clusters pay for worker spawns while template-clone tests do not. The
measurements do not isolate that variable from host load, so the effect on
fresh-cluster tests is recorded as a hypothesis rather than a proven
attribution; the suite is not shown to be faster or slower beyond host noise.

Both sides left zero processes under the run's root after completion and no
slot data directories in the reported run (`slot_entries=0`). The after root
was 174 MB versus 119 MB baseline; one after repetition showed one leftover
`base` data directory from an async cluster dropped without an explicit
`stop_async()`, consistent with the documented best-effort async-drop caveat,
and it is swept on the next bootstrap. Peak postmasters were 13–18 per side,
matching nextest's concurrent cluster count.

### Focused provisioning and contention results

Single-test workloads, five repetitions per side, each in a fresh
`PG_EMBED_ROOT`; test time is nextest's per-test duration and process wall is
the complete `cargo nextest run` invocation. The UTC and admin tests start one
fresh cluster each via `PostgresTestDb::new()`; isolation starts two fresh
clusters concurrently; the template test uses
`PostgresTestDb::new_from_template()` and forcibly drops a leaked connection.

| Workload              | Side     | Test time median (range) | Process wall median (range) | Peak RSS sum median (range)  | Marked RSS median | Peak postmasters | Root   | Leftovers | Host load range |
| --------------------- | -------- | ------------------------ | --------------------------- | ---------------------------- | ----------------- | ---------------- | ------ | --------- | --------------- |
| UTC, fresh cluster    | Baseline | 1.880 s (1.799–3.021)    | 3.648 s (3.625–6.731)       | 125,800 KB (121,200–131,284) | 85,272 KB         | 1                | 119 MB | 0         | 33.8–36.7       |
| UTC, fresh cluster    | After    | 6.995 s (2.699–9.767)    | 14.816 s (4.975–16.539)     | 125,236 KB (120,060–165,952) | 56,380 KB         | 1                | 119 MB | 0         | 33.4–62.7       |
| Isolation, 2 clusters | Baseline | 9.214 s (3.991–20.590)   | 19.938 s (9.059–26.080)     | 219,248 KB (209,916–258,840) | 176,892 KB        | 2                | 119 MB | 0         | 69.8–76.6       |
| Isolation, 2 clusters | After    | 3.734 s (3.184–4.573)    | 5.415 s (4.770–7.407)       | 203,372 KB (198,240–254,496) | 144,728 KB        | 2                | 119 MB | 0         | 53.8–69.0       |
| Template clone + drop | Baseline | 2.818 s (2.479–3.945)    | 5.506 s (4.326–8.546)       | 135,592 KB (125,596–166,216) | 93,748 KB         | 1                | 119 MB | 0         | 48.2–52.8       |
| Template clone + drop | After    | 2.310 s (1.963–3.315)    | 4.131 s (3.893–6.491)       | 129,728 KB (125,232–151,808) | 89,244 KB         | 1                | 119 MB | 0         | 40.9–49.7       |
| Admin, fresh cluster  | Baseline | 2.386 s (2.282–3.281)    | 4.238 s (4.118–7.154)       | 127,972 KB (119,264–147,012) | 84,720 KB         | 1                | 119 MB | 0         | 33.1–39.0       |
| Admin, fresh cluster  | After    | 2.662 s (2.357–4.152)    | 4.896 s (3.977–7.744)       | 134,928 KB (126,048–149,584) | 92,500 KB         | 1                | 119 MB | 0         | 34.5–35.7       |

All focused runs passed and left no process under the run root. The UTC
fresh-cluster test is the clearest after-side cost in this set: baseline
repetitions at load 33.8–36.7 took 1.80–3.02 s, whereas after repetition 1 at
load 33.4 took 2.70 s, repetitions 2–3 at load 33.6–35.8 took 6.22–7.00 s, and
repetitions 4–5 at load 55.2–62.7 took 7.40–9.77 s. Host load does not explain
the difference between baseline and after repetitions 2–3 at the same load; the
subprocess worker lifecycle is a plausible contributor but was not isolated.
The isolation result moves the other way while its baseline load was 70–77
versus after 54–69, and its baseline range (3.99–20.59 s) is wide, so it is not
evidence of a speedup beyond load noise. Template-clone and admin medians are
close (differences smaller than their ranges). Root size was 119 MB on both
sides for every single-test run, and peak RSS scales with the number of live
clusters: about 120–166 MB for one cluster and 198–259 MB for two.

Contention was tested with a four-test subset (UTC, isolation, template drop
and admin) at nextest's default parallelism (`par`) and with `--jobs 1`
(`serial`), three repetitions per side in fresh roots:

| Side     | Mode     | Process wall (reps) → median    | Sum of test times (reps) → median | Peak postmasters | Leftovers | Host loads       |
| -------- | -------- | ------------------------------- | --------------------------------- | ---------------- | --------- | ---------------- |
| Baseline | `par`    | 23.757, 6.365, 5.799 → 6.365    | 37.900, 12.117, 11.201 → 12.117   | 4                | 0         | 79.2, 70.7, 59.6 |
| After    | `par`    | 19.466, 6.819, 5.866 → 6.819    | 32.283, 13.851, 10.417 → 13.851   | 4                | 0         | 74.4, 65.2, 57.4 |
| Baseline | `serial` | 11.897, 11.046, 9.323 → 11.046  | 10.416, 9.174, 7.672 → 9.174      | 2                | 0         | 54.3, 54.1, 43.5 |
| After    | `serial` | 14.724, 10.264, 11.560 → 11.560 | 13.177, 8.150, 9.643 → 9.643      | 2                | 0         | 56.3, 46.8, 40.5 |

All runs passed four of four tests. The parallel median was 6.365 s baseline
and 6.819 s after versus 11.046 s and 11.560 s serial, a 1.74× and 1.70×
wall-time gain from running the four tests at once. Average concurrency (sum of
test times divided by wall) was 1.60, 1.90 and 1.93 baseline and 1.66, 2.03 and
1.78 after in the three parallel repetitions. The first parallel repetition on
each side ran at host load 74–79 and took 3–4× longer than the later parallel
repetitions (23.757 s baseline, 19.466 s after), showing cluster-start
contention under host load rather than a nextest lock or serializing group:
neither side configures a test group for the postgres profile. The serial run
is the serial share of this subset: forcing `--jobs 1` roughly doubles the wall
time versus parallel while halving the peak postmasters from four to two, which
is the expected one-cluster-per-test-process behaviour.

### CI results

CI timings are from GitHub Actions step timestamps on shared GitHub-hosted
runners and are not a controlled comparison: build and Cargo cache state vary
between runs, and the PostgreSQL coverage step includes other work.

| Workload                                                 | Before (baseline)                                          | After                                                                                                                                                                                                                    |
| -------------------------------------------------------- | ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| CI `Install pg-embed-setup-unpriv` / `Install pgtestkit` | 1 s (`main` run 49936266038), 3 s (PR run 49929780939)     | 4 s (`ci.yml` run 50373215444 at `c4daf8b`), cache hit 0 s (run 50380687386 at `59e6730`, run 50581799985 at `df6cf99`, run 50586711611 at `90f5c43`, run 50589385543 at `4d97bec`)                                      |
| CI `Download the embedded PostgreSQL binaries`           | 17 s (`main` run 49936266038), 28 s (PR run 49929780939)   | 21 s (`c4daf8b`), 20 s (`59e6730`, `df6cf99`), 18 s (`90f5c43`, `4d97bec`)                                                                                                                                               |
| CI `Generate coverage for Postgres`                      | 115 s (`main` run 49936266038), 192 s (PR run 49929780939) | 252 s (`c4daf8b`, 709 tests run, 709 passed, 1 skipped), 142 s (`59e6730`, same 709/709, 1 skipped), 164 s (`df6cf99`, 710/710, 1 skipped), 157 s (`90f5c43`, 710/710, 1 skipped), 133 s (`4d97bec`, 710/710, 1 skipped) |
| Local `make test-postgres`                               | see full PostgreSQL suite results above                    | see full PostgreSQL suite results above                                                                                                                                                                                  |

The after runs at different heads show the step duration tracking runner
conditions rather than a fixed regression: the same 709-test PostgreSQL
coverage lane took 252 s and then 142 s, and the 710-test lane took 164 s at
`df6cf99`, 157 s at `90f5c43` (65.9 s nextest time) and 133 s at `4d97bec`
(60.4 s nextest time). The job logs list the PostgreSQL test names
(`admin_postgres`, `postgres_harness_isolation`, `postgres_force_drop_cleanup`)
as passed, including `template_database_name_tracks_embedded_migrations` at
each head, so the tests actually ran in CI.

The local `make warm-postgres` runs used the installed `pgtestkit` 0.9.0 setup
binary and, after the tool check was tightened, the matching `pg_worker` named
explicitly with `PG_EMBEDDED_WORKER`. They completed without an unconditional
timezone repair and with a cache containing `share/timezone/UTC` and `UCT`,
confirming the cache verification works end to end; the legacy repair path is
covered by contract tests rather than by a fresh extraction. Cache and
throwaway directory sizes were measured with `du -sh`.

### Limitations

- The host was shared with other agents throughout: load averages of roughly
  26–112 on 24 logical CPUs (cgroup limit 18 CPUs), and compile-admission
  contention from four shared slots. Local wall-clock times include that noise.
  The benchmark was run on one machine (AMD Ryzen 9 3900, Rocky Linux 10.2) and
  is not a cross-platform or CI-runner measurement; CI timings are reported
  separately and are not controlled.
- Warm-up repetitions were not perfectly interleaved: the warm baseline set ran
  before the warm after set, and the cold sets were run on either side of the
  22:49–22:51 UTC window. The raw repetitions and medians are reported so the
  spread is visible. Cold runs used a freshly populated cache and therefore
  contacted the GitHub release API; timings include the network download and
  vary with that service.
- Baseline ran `pg-embed-setup-unpriv` 0.7.0, whose unprivileged bootstrap runs
  in-process and ignores `pg_worker`, while `pgtestkit` 0.9.0 launches the
  `pg_worker` subprocess when one resolves. That execution-mode difference is
  inherent in the adoption and is included in the after timings; it is not a
  variable the benchmark could separate unchanged.
- Peak RSS is sampled every 0.2 s over the process tree and by root-path marker;
  short spikes between samples could be missed. Single-process peak and sum of
  descendant processes are reported separately because Rust test binaries and
  spawned `postgres` processes are not comparable 1:1.
- Only unprivileged mode was benchmarked. A later Podman user namespace
  enabled separate functional checks of root-to-`nobody` execution.
- The main-branch coverage workflow runs only on pushes to `main`, so its
  result at this head can only be verified after merge; this is an accepted
  pre-merge limitation. The pull-request coverage lane was run and passed.
- Async clusters dropped without an explicit `stop_async()` (the documented
  best-effort path used by the existing `new_async` wrapper) can leave one slot
  data directory behind until the next bootstrap sweep; the post-run directory
  observations are recorded with the suite results above. The `pgtestkit` guide
  documents this async-drop caveat.

### Findings and hypotheses

- **Demonstrated:** worker provisioning is now a first-class prerequisite.
  Both the coverage lanes and `make warm-postgres` obtain `pgtestkit` and
  `pg_worker` from one `cargo binstall pgtestkit@<locked>` archive.
  `make check-pgtestkit-tools` fails on setup-binary version drift, a missing
  worker, or a worker whose SHA-256 does not match the pinned official release
  digest, and the harness repeats the worker digest check before every cluster
  lifecycle, including raw Cargo runs and explicit `PG_EMBEDDED_WORKER`
  selections. The local `warm-postgres` timings confirm the warm-up succeeds on
  the installed pair.
- **Demonstrated:** a fresh 0.9.0 extraction needs no timezone repair; the
  unconditional rewrite was replaced by validation plus legacy repair in
  `scripts/verify-pgtestkit-cache.sh`, so stale entries are still handled but a
  healthy cache is only checked. The warm-up cost is comparable to 0.7.0 (see
  warm-up results), while the after side leaves a 40 MB initialized data
  directory in the throwaway tree.
- **Demonstrated:** a cold warm-up depends on authenticated GitHub API access.
  An anonymous local run failed with `HTTP status client error (403 Forbidden)`
  for `https://api.github.com/repos/theseus-rs/postgresql-binaries/releases`;
  with `GITHUB_TOKEN` set, the matching 0.9.0 worker completed the cold warm-up
  in 20.3 s (median) and filled the cache. CI already sets the token on the
  warm-up step, and the developers' guide now records the local symptom.
- **Demonstrated:** the PostgreSQL suites executed and passed. The full
  PostgreSQL-feature nextest suite ran 546 tests on the after side and passed
  all three controlled repetitions, with the PostgreSQL-named tests present
  (`postgres_harness_isolation`, `postgres_force_drop_cleanup`,
  `admin_postgres`), and the local `make test-postgres` gate runs 546 root
  package tests. The controlled baseline-versus-after suite results are
  recorded above; the after medians were 10–15% slower in paired repetitions 1
  and 2 and 2.3× slower during a load spike in repetition 3, which the noise
  and the in-process versus subprocess execution-mode change do not allow
  attributing to one cause.
- **Demonstrated:** adopting the single `ortho_config` 0.12.0 unified format
  features across the test graph. `pgtestkit` enables `ortho_config`'s `json5`,
  `yaml` and `toml` features, so a postgres test build parsed those formats
  even with mxd's `json5` and `yaml` features off; the first full run failed
  four `disabled_formats` contracts (161 passed, 4 failed, 384 not run under
  fail-fast). The module is now excluded from postgres test builds and the
  unification is documented in `docs/design.md`; the mxd binary's non-test
  graph does not include `pgtestkit`, so the shipped format surface is
  unchanged.
- **Demonstrated:** the postgres nextest profile has no serializing test group
  on either side (the configuration is unchanged apart from a comment), and the
  four-test contention subset ran faster with default parallelism than with
  `--jobs 1` on both sides: median process wall 6.365 vs 11.046 s baseline
  (1.74×) and 6.819 vs 11.560 s after (1.70×), with peak postmasters falling
  from four to two. The first parallel repetition on each side coincided with
  host load 74–79 and took 19–24 s; later parallel repetitions at load 57–71
  took about 6 s. This is host-load contention on cluster startup, not a test
  lock or serializing group.
- **Hypothesis (supported by focused runs and paired per-test timings, not
  isolated):** the after side's slower fresh-cluster UTC runs (median 6.995 vs
  1.880 s) and wireframe BDD binaries reflect 0.9.0's subprocess worker mode:
  unprivileged 0.7.0 bootstraps in-process, whereas 0.9.0 spawns `pg_worker`
  for setup, start, stop and cleanup. Template-clone operations run as direct
  handle methods and do not pay a worker spawn per cluster; the template-clone
  and admin focused medians were close between sides (2.310 vs 2.818 s and
  2.662 vs 2.386 s). Host load varied too much to separate the effects, and the
  isolation test median moved the other way under different load; the
  controlled focused provisioning and contention runs are summarized in the
  section above.
- **Unexplained/not attributable:** the development host's compile-admission
  queue dominates local build durations; the worktree `target/` directory was
  removed by external host cleanup partway through the focused benchmark runs
  and the after tree was rebuilt into a cache directory. Neither is related to
  `pgtestkit` behaviour.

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
  unchanged through the handle. The template key no longer uses the hidden
  `test_support::hash_directory`; it is derived from the embedded Diesel
  migrations through the public `diesel::migration::MigrationSource` API, so no
  hidden `pgtestkit` module is imported.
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
  gap, not an expression problem: mxd proves the worker's release identity by
  SHA-256 against the official release archives and accepts a matching worker
  wherever `PG_EMBEDDED_WORKER` points. The library itself offers no built-in
  digest or version check, so each adopter must maintain such a manifest until
  upstream provides a direct query.
- **Privilege modes:** root publishes the executable under
  `/var/cache/mxd-pgtestkit` because `nobody` cannot traverse a private root
  home. Root warm-up stages a verified copy under `/var/tmp` until setup exits.
  Unprivileged runs use the home cache for cluster lifecycles.

### Proposed extensions and fit

- A typed slot-contention error and retry in direct constructors (#516)
  would let mxd delete the message-matching retry and cached fallback in
  `embedded.rs`/`shared.rs`. This is upstream-owned functionality and would
  benefit any adopter starting clusters concurrently.
- Async database and template helpers (#515) would remove mxd's last
  `spawn_blocking` wrapper in `embedded.rs`. The need is generic.
- A `pg_worker --version` query (#522) would make worker alignment checkable
  directly in any CI or local provisioning recipe and remove the need for mxd's
  pinned release digest manifest and runtime hash check; digest verification is
  a general workaround, not mxd-specific.
- A single warm-cache helper
  ([#519](https://github.com/leynos/pg-embed-setup-unpriv/issues/519)) would
  replace the throwaway-bootstrap recipe in `make warm-postgres` and CI with a
  verified operation. mxd's cache-validation guard exists only because
  population is best-effort and an existing complete entry is trusted without
  timezone validation.
- Documenting worker discovery for launchers that do not inherit `PATH`
  ([#520](https://github.com/leynos/pg-embed-setup-unpriv/issues/520)) would
  help adopters whose test runners are not interactive shells; mxd's Makefile
  and CI both inherit `PATH`, so this did not block it.

None of these proposals would require mxd-specific behaviour. The one
repository-interaction point worth noting upstream is `hash_directory`: the
v0.9.0 guide documents `test_support::hash_directory` while the module is
hidden from docs.rs, so adopters following the guide use a path absent from
generated API docs. mxd no longer depends on it after replacing the template
key with embedded Diesel migration metadata, but the upstream guide still
points at the hidden helper. Issue
[#487](https://github.com/leynos/pg-embed-setup-unpriv/issues/487) addressed
the fixtures module; a follow-up could expose `hash_directory` under the
documented `fixtures` module or re-export it from the crate root.

## API ergonomics

### Discoverability and naming

The `pgtestkit` name and `pgtestkit::fixtures` module are clearer than the old
`pg-embed-setup-unpriv` / `test_support` names. The split between `fixtures`
(documented) and `test_support` (hidden, and still the guide's suggested path
for `hash_directory`) is the main discoverability wrinkle, although mxd's
shipped harness no longer imports the hidden module.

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
  the Makefile, accepts a matching `PG_EMBEDDED_WORKER` path anywhere, and
  rejects a worker whose pinned release digest does not match.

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

The template-key helper also moved from the hidden test-support helper to
supported public metadata:

```rust
// before
use pg_embedded_setup_unpriv::test_support::hash_directory;
let hash = hash_directory("migrations")?;
let prefix = hash.get(..8).unwrap_or(&hash);
DatabaseName::new(format!("template_{prefix}"))

// after
use diesel::{
    migration::{Migration, MigrationSource},
    pg::Pg,
};
use mxd::db::MIGRATIONS;

let migrations =
    <diesel_migrations::EmbeddedMigrations as MigrationSource<Pg>>::migrations(&MIGRATIONS)?;
let latest = migrations
    .iter()
    .map(|migration| migration.name().version().to_string())
    .max();
```

### Boilerplate and error handling

- Provisioning both binaries is one `cargo binstall` step, but proving their
  release identity required pinned digest data, a Make preflight script, a
  runtime hash check and contract tests because the worker has no version
  query. That is avoidable boilerplate once #522 is addressed.
- `pgtestkit::BootstrapError` continues to display only its outermost
  context, so mxd retains `describe_error_chain` to render the full causal
  chain in test bootstrap errors. This was pre-existing.
- `pgtestkit` 0.9.0 removed `ScopedEnv` without a direct replacement; mxd's
  tests do not depend on it, so no workaround was needed, but adopters that
  injected test environment through it must move to `*_with_env` constructors.
- The failure mode when the worker is missing is clear (`WorkerBinaryMissing`)
  and immediate for every lifecycle operation, including the setup-only CLI.
- The `warm-postgres` recipe works, but its cache validation and throwaway
  layout remain local glue because cache population is best-effort and an old
  cache entry is trusted without timezone validation; #519 proposes returning a
  verified complete entry.

### Fit with `rstest`, `rstest-bdd` and nextest

The fixtures continued to work with `rstest` as before the rename. The `!Send`
guard remains the reason `RSTEST_TIMEOUT` is omitted. Nextest runs the
PostgreSQL leg at default parallelism with the `postgres` profile timeouts and
no serializing group; no migration change was needed to `.config/nextest.toml`
beyond comments.

## Engineering outcomes

### Harness code and dependency delta

Measured against `fc597e0` with `git diff --numstat fc597e0`. Counts below
separate test support, release inputs and imported documentation.

The thirteen Rust harness files under `test-util/src/postgres/` added 2,259
lines and removed 181. This includes `retry_tests.rs`, `subprocess_tests.rs`,
`worker_properties.rs` and `worker_tests.rs` (+613/-6 together). The remaining
nine files account for +1,646/-175, including inline unit tests. Separately,
`fixture_fs.rs` and `fixture_fs_tests.rs` together changed by +277/-194.
Infrastructure (`.config`, `.github`, `Makefile`, `scripts` and
`tests/workflow_contracts`) added 1,571 lines and removed 288. These totals
exclude documentation, the lockfile and the integration tests reported
separately below.

- The thirteen changed Rust files under `test-util/src/postgres/` cover the
  migration key (`common.rs`), lifecycle and retry policy (`embedded.rs`,
  `shared.rs`, `retry_policy.rs`, `retry_telemetry.rs`, `retry_tests.rs`),
  module wiring (`mod.rs`), probe deadlines (`subprocess.rs`,
  `subprocess_tests.rs`), worker validation (`worker.rs`), publication and
  explicit configuration (`worker_install.rs`) and worker tests
  (`worker_tests.rs`, `worker_properties.rs`). The 12-line release manifest
  pins digests. The root cache rejects unexpected existing directory modes
  without widening access. Primary and fallback starts use the same captured
  worker verifier. The PostgreSQL feature adds optional `sha2`. The filesystem
  helpers in `fixture_fs.rs` now follow symlinks for metadata and reads, and
  their tests moved to `fixture_fs_tests.rs`. The `ensure_worker_env` call,
  `with_worker_guard` wrapper and hidden `hash_directory` import are gone.
- `Cargo.lock` removed 153 lines and added 14, and its package count fell from
  600 to 586 (net 14 fewer): the retired `pg-embed-setup-unpriv` 0.7.0, the
  duplicate `ortho_config` 0.9.0 and `ortho_config_macros` 0.9.0, the `dirs`
  5.0.1, `dirs-sys` 0.4.1 and `redox_users` 0.4.6 subtree, and the nine
  `windows-sys` 0.48.0, `windows-targets` 0.48.5 and import-library 0.48
  entries. One `ortho_config` 0.12.0 and one `pgtestkit` 0.9.0 remain.
- Local infrastructure: the `Makefile` contains the `PGTESTKIT_VERSION` and
  `PGTESTKIT_RELEASE_CHECKSUMS` lookups, the `check-pgtestkit-tools` preflight
  invocation, the `test-postgres` harness unit-test run, and the
  `verify-pgtestkit-cache.sh` invocation; `scripts/verify-pgtestkit-cache.sh`
  adds 98 new lines; `scripts/verify-pgtestkit-tools.sh` adds the pinned-digest
  preflight (176 new lines). The Makefile changed +24/-25 and
  `.config/nextest.toml` changed +3/-3 (comments only).
- CI workflows: both coverage lanes changed the binstall step from
  `pg-embed-setup-unpriv@0.7.0` to `pgtestkit@0.9.0` (+14/-6 in each of
  `ci.yml` and `coverage-main.yml`). Each job adds a step to allocate a private
  versioned directory for the two release executables.
- Tests and contracts: `test_embedded_postgres.py` (+113/-36) and the local
  PostgreSQL recipe/cache contracts were updated to the new name and now assert
  the worker requirement, version drift, removal of the old package, and the
  legacy cache repair/failure cases. To keep every source file under 400 lines,
  the local contracts are split across `test_postgres_make_targets.py`
  (+28/-212, recipe and tool-check help assertions),
  `test_pgtestkit_warm_cache.py` (301 new lines, warm-up/cache/worker
  assertions) and `pgtestkit_make_support.py` (233 new lines, shared probes and
  fake-host builders). The formal review added `workflow_install_commands.py`
  (175 new lines) for shell-command tokenization, with regressions in
  `test_workflow_install_commands.py` (177 lines) and setup checks in
  `test_pgtestkit_tool_validation.py` (136 lines). The checksum repair added
  `test_pgtestkit_release_checksums.py` (79 new lines) and expanded the
  warm-cache and support fixtures with pinned release manifests, matching and
  stale workers and checksum-failure cases.
  `tests/postgres_harness_isolation.rs` adds a template-key integration test
  against a real shared cluster and a child-process test for mismatched
  `PG_EMBEDDED_WORKER` across `new`, `new_from_template` and `new_async`. The
  isolation suite (+163/-32) also rejects missing workers and unsupported
  backends. `src/server/cli_tests.rs` (+10/-1) and
  `src/server/cli_tests/disabled_formats.rs` (+2/-1) exclude the
  disabled-format contract module from postgres test builds, and
  `docs/design.md` records the feature-unification reason.
- Documentation: two v0.9.0 guides vendored (2,131 and 386 lines, plus a
  129-line provenance record), three superseded pg-embed guides retired (697,
  429 and 189 lines, 1,315 in total), and repository docs updated.
- Related repository work: #667 (precedent) and #665 (time zone repair) stay
  closed; mxd #526 and #148 were closed with evidence during this adoption (no
  `file_serial` remains and the old setup crate is gone); #315 and #218 remain
  independent; PRs #117 and #121 (`POSTGRES_TEST_URL`) are out of scope and
  were closed. Upstream issue #526, an unrelated CLI documentation gap, stays
  open in the upstream tracker.

### Verification evidence

- Final local gate run on the assessment-repair tree (2026-12-20, on top of
  `59e6730`; sequential, logs `/tmp/gate-issue-828-*.out`): `make check-fmt`
  passed; `make markdownlint` 0 issues (85 files); `make nixie` all diagrams
  valid; `make test-workflow-contracts` 301 passed; `make check-locked` passed;
  `make typecheck` passed all three feature sets; `make lint` passed
  (interrogate 100% over 546 definitions, Clippy and Whitaker for all three
  feature sets); `make test-postgres` 546/546 passed, 0 skipped in 29.5 s
  nextest time, including
  `postgres_harness_isolation::cluster_accepts_the_utc_time_zone`,
  `template_database_name_tracks_embedded_migrations`,
  `concurrent_test_databases_are_isolated`,
  `postgres_force_drop_cleanup::dropping_fast_database_forcibly_terminates_leaked_connections`,
  and `admin_postgres::create_user_against_embedded_postgres`;
  `make test-sqlite` 633/633; `make test-wireframe-only` 606/606;
  `make test-rstest-bdd-ui` 3/3 (run with the worktree-default `target/`
  because its trybuild fixtures resolve feature-file paths relative to the
  Cargo target directory); `make test-verification` 69 passed and 1
  pre-existing skip; `make test-fuzz-harness` 8/8; `make test-concurrency` 7/7
  plus 7 doctests; `make test-members` 28/28 (one pre-existing unused-`rstest`
  manifest warning from `test-util/Cargo.toml`); `make test-doc` passed all 7
  documentation suites. Durations include heavy shared compile-admission waits
  (lint 96 min, typecheck 38 min) and are not attributable to the change.
- Second-assessment repair gate run (2026-12-20, on top of `df6cf99`;
  sequential, logs `/tmp/gate2-*.out`): `make check-fmt` passed;
  `make markdownlint` 0 issues (85 files); `make nixie` all diagrams valid;
  `make spelling` passed; `make test-workflow-contracts` 301 passed;
  `make check-locked` passed; `make typecheck` passed all three feature sets;
  `make lint` passed (interrogate 100% over 548 definitions, Clippy and
  Whitaker for all three feature sets); `make test-postgres` 546/546 passed, 0
  skipped in 23.6 s nextest time; `make test-sqlite` 633/633 in 7.3 s;
  `make test-wireframe-only` 606/606 in 7.0 s; `make test-rstest-bdd-ui` 3/3 in
  61.8 s nextest time (worktree-default `target/`); `make test-verification` 69
  passed and 1 pre-existing skip; `make test-fuzz-harness` 8/8;
  `make test-concurrency` 7/7 plus 7 doctests; `make test-members` 28/28;
  `make test-doc` passed all 7 documentation suites. The combined run of the
  eight Rust test targets plus `make fetch` took 1,952 s including shared
  compile-admission waiting; the UI target took 145 s.
- Third-assessment outcome and rebase (2026-12-20, assessed head `90f5c43`):
  the original-issue assessment accepted the adoption with only the recorded
  worker-version exception and no other in-scope correctness defect (that
  exception was later superseded by pinned-release checksum verification; see
  the assessment and review reconciliation repair entry below). The ExecPlan
  assessment's remaining item was
  `tests/dependabot_policy/test_dependabot_policy.py` appearing modified and
  over 400 lines in the pull-request diff. That file was untouched by this
  work; the branch had been cut from `169c02f` and its diff against live `main`
  (`3657c9d`, which contains `#829`'s edit to the file) reverted `#829`. The
  branch was rebased cleanly onto `3657c9d` (initial rebased head `040d19d`,
  followed by the documentation commit); the file is identical to `main` at 495
  lines and is not in the pull-request diff.
- Rebased-tree local gate run (2026-12-20, sequential, logs `/tmp/gate3-*.out`):
  `make check-fmt` passed (4 s); `make markdownlint` 0 issues in 85 files (12
  s); `make nixie` all diagrams valid (2 s); `make spelling` passed (9 s);
  `make test-workflow-contracts` 301 passed (10 s); `make check-locked` passed
  (1 s); `make typecheck` passed all three feature sets (9 s); `make lint`
  passed (249 s; interrogate 100% over 548 definitions, Clippy and Whitaker for
  all three feature sets); `make test-postgres` 546/546 in 21.3 s nextest time;
  `make test-sqlite` 633/633 in 7.5 s; `make test-wireframe-only` 606/606 in
  7.4 s; `make test-verification` 69 passed and 1 pre-existing skip;
  `make test-fuzz-harness` 8/8; `make test-concurrency` 7/7 plus 7 doctests;
  `make test-members` 28/28; `make test-doc` passed all 7 documentation suites
  (18 doctests, 11 ignored); `make test-rstest-bdd-ui` 3/3 in 61 s
  (worktree-default `target/`). The eight Rust test targets plus `make fetch`
  took 327 s; the full gate series took 684 s.
- Formal CodeRabbit review repair outcomes (2026-12-20, review `6428728611` at
  head `4d97bec`): documentation now states the worker-version limit (design,
  users' guide, README, ExecPlan, and postmortem), the vendored migration
  guide's upstream wording is retained under a documented style exception in
  the style guide and provenance record, the users' guide setup example routes
  through `make warm-postgres` and carries a tested-example marker, the ambient
  worker fixture creates a matching sibling plus a stale ambient worker and the
  shadowing test asserts the location-mismatch diagnostic, and the workflow
  installation contract tokenizes shell commands so comments and quoted `echo`
  text cannot satisfy it. At that head the worker-version pre-merge warning
  remained an accepted upstream-#522 exception; it was superseded by the
  pinned-release checksum repair recorded below.
- Review-repair local gate run (2026-12-20, sequential, logs
  `/tmp/gate4-*.out`): `make check-fmt` passed (3 s); `make markdownlint` 0
  issues in 85 files (10 s); `make nixie` all diagrams valid (1 s);
  `make spelling` passed (6 s); `make test-workflow-contracts` 304 passed (7 s);
  `make check-locked` passed (1 s); `make typecheck` passed all three feature
  sets (4 s); `make lint` passed (16 s; interrogate 100% over 552 definitions,
  Clippy and Whitaker for all three feature sets); `make test-postgres` 546/546
  in 22.9 s nextest time; `make test-sqlite` 633/633 in 6.6 s;
  `make test-wireframe-only` 606/606 in 6.6 s; `make test-verification` 69
  passed and 1 pre-existing skip; `make test-fuzz-harness` 8/8;
  `make test-concurrency` 7/7 plus 7 doctests; `make test-members` 28/28;
  `make test-doc` passed all 7 documentation suites (18 doctests, 11 ignored);
  `make test-rstest-bdd-ui` 3/3 in 779 s (including a 504.9 s worktree
  rebuild). The eight Rust test targets plus `make fetch` took 222 s. The
  documentation gates were rerun after the final documentation edits and
  `make fmt`.
- Tokenizer-refactor local gate run (2026-12-20, sequential, logs
  `/tmp/gate5-*.out` and `/tmp/gate5-test-postgres-rerun.out`): the workflow
  tokenizer was split into small helpers to keep CodeScene complexity below
  thresholds. All gates passed: `make check-fmt`, `make markdownlint` (85
  files, 0 issues), `make nixie`, `make spelling`,
  `make test-workflow-contracts` (304 passed), `make check-locked`,
  `make typecheck`, and `make lint` (interrogate 100% over 555 definitions,
  Clippy and Whitaker for all three feature sets). One `make test-postgres` run
  hit a transient embedded `pg_ctl` start failure
  (`session_privileges_authenticated_user_can_post_news`) while host load was
  about 15; an isolated rerun passed 546/546 in 28.2 s nextest time. SQLite
  633/633, wireframe-only 606/606, verification 69 passed with 1 skip,
  fuzz-harness 8/8, concurrency 7/7 plus 7 doctests, members 28/28,
  documentation suites all passing, and rstest-bdd UI 3/3.
- Assessment and review reconciliation repair (2026-12-20, on top of `0051338`;
  local gate results recorded below): CodeRabbit's reconciliation and
  assessments required a verifiable worker check on every lifecycle and
  corrected Makefile help text. The repair adds
  `test-util/src/postgres/pgtestkit-release-checksums.txt` (official v0.9.0
  worker and setup digests for all five release targets, archive digests
  checked against the published `.sha256` assets),
  `scripts/verify-pgtestkit-tools.sh` (locked setup version plus both binary
  digests, accepting a matching explicit worker anywhere),
  `test-util/src/postgres/worker.rs` (per-start worker resolution, validation
  and SHA-256 verification called before sync, template and async cluster
  starts), 13 worker unit tests in `worker_tests.rs`,
  `test-util/src/fixture_fs.rs` (crate-internal symlink-following `read_bytes`
  and `metadata` helpers used by the worker verifier, with its tests moved to
  `fixture_fs_tests.rs` so every source file stays under 400 lines), the
  `mismatched_worker_override_is_rejected` child-process integration test for
  `new`, `new_async` and `new_from_template`, expanded Make contract tests for
  matching/mismatched explicit and sibling workers, wrong setup digest, empty
  explicit override, wrong manifest version and missing manifest, a
  `test_postgres_make_targets.py` case asserting the corrected help line, and
  `test_pgtestkit_release_checksums.py` tying the manifest version to
  `Cargo.lock`. The workflow contract suite reports 313 passed. The Makefile
  help text now reads "Verify the pgtestkit version and both release
  checksums". The subsequent handoff repair added `worker_install.rs` and
  exercised versioned publication, explicit configuration, missing workers and
  unsupported backends. Both coverage jobs now allocate a fresh installation
  directory. The warm-up passes the checked worker explicitly. Documentation is
  updated in `README.md`, `docs/users-guide.md`, `docs/design.md`,
  `docs/developers-guide.md`, `docs/pgtestkit-v0-9-0-provenance.md`, the
  ExecPlan and this postmortem.
- Assessment and review reconciliation gate run (2026-12-20, on top of
  `0051338`, sequential, logs `/tmp/gate10-*.out`): `make check-fmt` passed (4
  s); `make markdownlint` 0 issues in 85 files (15 s); `make nixie` all
  diagrams valid (2 s); `make spelling` passed (8 s);
  `make test-workflow-contracts` 312 passed in 6.16 s (7 s);
  `make check-locked` passed (1 s); `make typecheck` passed all three feature
  sets (5 s); `make lint` passed (409 s; interrogate 100% over 568 definitions,
  Clippy and Whitaker for all three feature sets); `make test-postgres` 547/547
  passed, 0 skipped in 20.940 s nextest time, followed by the second recipe's
  12/12 `postgres::worker` unit tests; `make test-sqlite` 633/633 in 6.809 s;
  `make test-wireframe-only` 606/606 in 6.617 s; `make test-rstest-bdd-ui` 3/3
  in 41.147 s nextest time (worktree-default `target/`; the gate took 836 s
  including the 5m18s trybuild dependency compile and shared compile-admission
  waits); `make test-verification` 69 passed and 1 pre-existing skip;
  `make test-fuzz-harness` 8/8; `make test-concurrency` 7/7 plus 7 doctests;
  `make test-members` 28/28; `make test-doc` passed all 7 documentation suites
  (18 passed, 11 ignored). Three earlier lint attempts in this gate series were
  fixed before the final pass: an unused `PermissionsExt` import in
  `fixture_fs_tests.rs`, a Whitaker `bumpy_road_function` finding in
  `resolve_final` (split into `resolve_link_target` and `open_link_step`), and
  sqlite-only dead code for `fixture_fs::metadata` (gated on
  `test`/`postgres`). The help-line contract test and the final documentation
  edits were added after this run; the affected doc, contract and lint gates
  were rerun (recorded below).
- Final documentation and help-line contract-test gate run (2026-12-20, logs
  `/tmp/gate11-*.out`): after the help-line contract test and documentation
  edits, `make check-fmt` passed (3 s); `make markdownlint` 0 issues in 85
  files (10 s); `make nixie` all diagrams valid (1 s); `make spelling` passed
  (7 s); `make test-workflow-contracts` 313 passed in 6.76 s (8 s) after
  formatting the new test with ruff; `make check-locked` passed (2 s);
  `make typecheck` passed all three feature sets (3 s); `make lint` passed (18
  s cached; interrogate 100% over 569 definitions, Clippy and Whitaker for all
  three feature sets). The first `make test-workflow-contracts` attempt failed
  only `ruff format --check` on `test_postgres_make_targets.py`; the file was
  formatted and the gate rerun. `cs delta 3657c9d` reported no issues with the
  uncommitted changes included.

- Hosted pull-request CI in `CI` run 50589385543 at `4d97bec` passed all jobs:
  `Install pgtestkit` 0 s (cached), `Download the embedded PostgreSQL binaries`
  18 s, and `Generate coverage for Postgres` 133 s (60.4 s nextest time), with
  the nextest summary reporting 710 tests run, 710 passed, 1 skipped and the
  isolation, UTC and template-key tests passing in the log; SQLite coverage
  reported 786 tests run, 786 passed, 1 skipped. The required `coverage`,
  `validator-sqlite` and `build-test-result` checks passed, and CodeScene
  approved the head with 6 quality gates passed.
- Hosted pull-request CI in `CI` run 50586711611 at `90f5c43` passed all jobs:
  `Install pgtestkit` 0 s (cached), `Download the embedded PostgreSQL binaries`
  18 s, and `Generate coverage for Postgres` 157 s (65.9 s nextest time), with
  the nextest summary reporting 710 tests run, 710 passed, 1 skipped and the
  isolation, UTC and template-key tests passing in the log.
- `make test-postgres` with the matching `pgtestkit`/`pg_worker` pair and the
  populated cache passed 545 tests in 18.8 s of nextest test time (23 s for the
  warm invocation) and reran twice with the same result (before the
  template-name integration test was added; the final tree runs 546). The run
  includes the PostgreSQL-named tests, the isolation and force-drop integration
  tests, and the admin server test against embedded PostgreSQL.
- Clean-install verification (2026-12-18): a fresh
  `cargo binstall --no-confirm --install-path <dir> pgtestkit@0.9.0` installed
  both `pgtestkit` and `pg_worker` in 3.84 s; a `make warm-postgres` with a
  throwaway HOME and a fresh `PG_BINARY_CACHE_DIR` resolved that pair (not the
  user's `~/.cargo/bin`), filled the 119 MB cache, and passed
  `scripts/verify-pgtestkit-cache.sh`.
- Cache-regression verification: the 21 local PostgreSQL contract tests across
  `tests/workflow_contracts/test_postgres_make_targets.py` and
  `tests/workflow_contracts/test_pgtestkit_warm_cache.py` passed, covering
  recipe settings, missing, dangling and symlink-root `UTC` alias repair from
  `UCT`, actionable failure for an unrepairable entry with `share/timezone/UTC`
  and `rm -rf`, missing install root, empty and lock-only caches, setup-version
  drift, missing worker, a shadowing ambient worker, and an out-of-tree
  `PG_EMBEDDED_WORKER`. The full `make test-workflow-contracts` suite reported
  301 passed.
- Worker-check verification (updated 2026-12-20): `make check-pgtestkit-tools`
  checks `pgtestkit --version` against the locked version and SHA-256 digests
  of both `pgtestkit` and `pg_worker` against the pinned official v0.9.0
  release manifest. A matching worker selected by `PG_EMBEDDED_WORKER` is
  accepted anywhere; mismatched siblings, mismatched explicit workers, wrong
  setup digests, missing manifests and missing workers fail before setup runs.
  The Rust harness repeats the worker digest check before `new`,
  `new_from_template` and `new_async` start a cluster, so raw Cargo invocations
  are covered as well. Because `pg_worker` exposes no version query (upstream
  #522), digest identity is the version check.
- Root-mode evidence (21 December 2026). A simple single-ID namespace could
  not switch groups. A multi-ID `podman unshare` namespace allowed the switch to
  `nobody`. With a mode-0700 home and private bind mount for `/var/cache`,
  warm-up and two separate template tests passed. The worker remained
  executable by `nobody` and retained its inode across both starts. No
  PostgreSQL process remained for the probe. This covers namespace root on
  Linux x86-64. Host root and other platforms were not exercised.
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
- Hosted pull-request CI in `CI` run 50581799985 at `df6cf99` passed all 7 jobs:
  the `coverage` job (156076390552) ran `Install pgtestkit` in 0 s (cached),
  `Download the embedded PostgreSQL binaries` in 20 s, and
  `Generate coverage for Postgres` in 164 s with the nextest summary reporting
  710 tests run, 710 passed, 1 skipped (62.0 s nextest time); its log shows
  `postgres_harness_isolation` tests (`cluster_accepts_the_utc_time_zone`,
  `template_database_name_tracks_embedded_migrations`,
  `concurrent_test_databases_are_isolated`) passing. The SQLite coverage step
  reported 786 tests run, 786 passed, 1 skipped. The other pull-request
  workflows at that head (CodeQL analyses, TLA+ Verification, Loom check,
  Proofs, CodeScene Code Health Review) passed; the Release Dry Run's
  `build-linux` jobs were still queued and are not required checks.
- In that gate series the first `make test-postgres` run failed one of 545
  tests: `wireframe_xor_compat_xor_encoded_news_article_body_is_accepted`
  reported `failed to start wireframe test server` at
  `test-util/src/wireframe_bdd_world.rs:98`, with no underlying bind or I/O
  cause logged, on the shared host at load average 14.7. The scenario passed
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

- **Eliminated:** unconditional `warm-postgres` UTC/UCT repair for fresh
  extractions (replaced by validation plus legacy repair in
  `scripts/verify-pgtestkit-cache.sh`); old package alias and duplicate
  `ortho_config`/`dirs` dependency trees;
  `ensure_worker_env`/`with_worker_guard` guard plumbing; vendored pg-embed
  guides; hidden `test_support::hash_directory` import.
- **Introduced:** Makefile tool-version and release-checksum preflight with
  `PGTESTKIT_VERSION` and `PGTESTKIT_RELEASE_CHECKSUMS`;
  `scripts/verify-pgtestkit-tools.sh`; `scripts/verify-pgtestkit-cache.sh` for
  cache completeness and legacy timezone repair; per-start worker digest
  verification in `test-util/src/postgres/worker.rs`; crate-internal
  symlink-following `read_bytes` and `metadata` helpers in `fixture_fs.rs` used
  by the worker verifier; pinned release manifest and contract tests for the
  locked version and the tool-check help line; contract tests for worker
  presence, version drift, matching and mismatched workers, legacy cache states
  and the retired package; provenance record; ExecPlan and this postmortem.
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
2. Provisioning and verifying `pg_worker` without a worker version query,
   resulting in a pinned official release digest manifest, the Make preflight,
   a per-attempt runtime hash check and contract tests; the direct query
   remains tracked upstream in #522.
3. Verification under heavy shared-host compile admission contention, which
   made full-gate runs time-consuming and required a dedicated baseline source
   tree and cache for the controlled local comparison.

### Remaining technical debt and limitations

- Worker/library alignment is verified by SHA-256 against the official v0.9.0
  release binaries in both the Make preflight and a runtime check before
  handoff and each direct attempt, including raw Cargo runs and explicit
  `PG_EMBEDDED_WORKER` selections. The remaining burden is maintenance: each
  locked pgtestkit upgrade must refresh the pinned digest manifest, and the
  contract test fails if the manifest version drifts from `Cargo.lock`.
  Upstream provides no worker version query (#522), so digest identity is the
  version proof until it does.
- The hidden `test_support::hash_directory` dependency is removed: mxd derives
  the template key from public Diesel migration metadata. The upstream guide
  still points adopters to the hidden path (#525).
- The slot retry and cached fallback remain as defence until #516 is
  resolved; they are not known to be redundant today.
- `spawn_blocking` remains in `embedded.rs` until async template helpers
  (#515) exist.
- Privilege-drop evidence covers the mapped Podman environment only.
  Host root and a cold root-mode download remain unverified.
- `warm-postgres` still relies on local cache validation and legacy timezone
  repair because cache population is best-effort and an existing entry is
  trusted without timezone validation (#519).
- The single-`ortho_config` dependency graph unifies `pgtestkit`'s
  unconditional `json5`, `yaml` and `toml` features into mxd's postgres test
  build; the disabled-format contracts are excluded there until upstream gates
  those features (#531).
- CI after-adoption timings are recorded in the Performance section from the
  draft pull-request run; the PostgreSQL coverage step's timing varies with
  runner cache state and is not a controlled comparison. The main-branch
  coverage workflow runs only on pushes to `main`, so its result at this head
  can only be verified after merge; this is an accepted pre-merge limitation.

## Upstream recommendations

| Finding                                                             | Evidence                                                                                                                                   | Affected boundary                                             | Proposed direction                                                                                              | Priority   | Issue                                                              |
| ------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- | ---------- | ------------------------------------------------------------------ |
| `ensure_worker_env` removal undocumented                            | Compile error when adopting 0.9.0; neither changelog nor migration guide names it                                                          | v0.9.0 changelog, migration guide task 6                      | Add the removal and its replacement model to both, and audit the public-API diff for other omissions            | Medium     | [#521](https://github.com/leynos/pg-embed-setup-unpriv/issues/521) |
| No `pg_worker --version` / `--help`                                 | `pg_worker --version` exits 1 with `InvalidArgs`; mxd had to pin official release binary SHA-256 digests and hash the worker at runtime    | `pg_worker` argument parser; users' guide worker provisioning | Handle version/help before loading config; document how to verify older releases until a query exists           | Low/Medium | [#522](https://github.com/leynos/pg-embed-setup-unpriv/issues/522) |
| `hash_directory` documented under hidden `test_support`             | Users' guide uses `pgtestkit::test_support::hash_directory`; module is `#[doc(hidden)]`                                                    | `pgtestkit::fixtures` / crate root docs                       | Re-export `hash_directory` from the documented `fixtures` module (or root) while keeping the old path as alias  | Low        | [#525](https://github.com/leynos/pg-embed-setup-unpriv/issues/525) |
| Slot contention retry and typed error                               | Local message-matching retry linked to open upstream issue; `.claim-guard` fix present in source but not confirmed by a cross-process test | Direct and async cluster constructors                         | Add bounded retry and a typed slot-contention error as already requested                                        | Medium     | [#516](https://github.com/leynos/pg-embed-setup-unpriv/issues/516) |
| Async database and template helpers                                 | `embedded.rs` keeps a `spawn_blocking` wrapper                                                                                             | Async API                                                     | Provide async template/database helper methods                                                                  | Low        | [#515](https://github.com/leynos/pg-embed-setup-unpriv/issues/515) |
| Cache warming is best-effort with no complete-entry helper          | `warm-postgres` needs a throwaway bootstrap plus cache validation and legacy timezone repair                                               | Cache API                                                     | Export a single verified warm-cache operation                                                                   | Low        | [#519](https://github.com/leynos/pg-embed-setup-unpriv/issues/519) |
| Worker discovery when `PATH` is not inherited is undocumented       | Launchers without user `PATH` miss `pg_worker`                                                                                             | Users' guide prerequisites/troubleshooting                    | Document discovery order and worker location                                                                    | Low        | [#520](https://github.com/leynos/pg-embed-setup-unpriv/issues/520) |
| Setup-only CLI needs `pg_worker` but the walkthroughs do not say so | `pgtestkit` fails with `bootstrap failed: pg_worker binary not found` even with a warm cache; hint suggests `cargo install --path .`       | Users' guide CLI/warm-up sections; worker error text          | Document worker prerequisite for CLI and warm-up; improve binstalled-user hint                                  | Low/Medium | [#526](https://github.com/leynos/pg-embed-setup-unpriv/issues/526) |
| No composite upgrade path for consumers crossing several releases   | v0.9.0 guide links only adjacent step; v0.7.0/v0.8.0 guides linked from deep sections                                                      | Migration guides index                                        | Add an index or "upgrading from earlier releases" section linking the steps in order                            | Low        | [#524](https://github.com/leynos/pg-embed-setup-unpriv/issues/524) |
| `ortho_config` format features always enabled on shared 0.12.0      | Downstream postgres test builds parse JSON5 and YAML with their own features off; four mxd disabled-format tests failed until excluded     | `pgtestkit` `Cargo.toml` `ortho_config` dependency / features | Gate `ortho_config`'s `json5`, `yaml` and `toml` behind `pgtestkit`'s own features, or document the unification | Medium     | [#531](https://github.com/leynos/pg-embed-setup-unpriv/issues/531) |

The `pg-embed-setup-unpriv` issue tracker remains the canonical location for
these reports for v0.9.0; the repository name is retained upstream for this
release.
