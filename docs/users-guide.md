# User guide

This guide explains how to run both server binaries and how to use their shared
administrative subcommands. The command-line interface (CLI) definitions live in
`mxd::server::cli`, while the active networking runtime is selected by the
`legacy-networking` Cargo feature.

## SQLite runtime requirements

The SQLite library that the binary links must be 3.35.0 or later and must
provide the `JSON1` extension's `json_each` function and support for recursive
common table expressions. The server uses `json_each` to split slash-delimited
paths and recursive CTEs to walk the file-node hierarchy. Source builds using
`libsqlite3-sys` 0.40.0 (with the `bundled_bindings` feature enabled by Diesel)
use pregenerated SQLite 3.54.1 bindings and probe for a system library at
3.45.3 or later, although the start-up audit retains the 3.35.0 capability
floor for MXD's queries. When the system SQLite is below 3.45.3, or
`pkg-config` cannot find it, the probe does not fail the build:
`libsqlite3-sys` falls back to linking the system `sqlite3` library directly
(or the library named by `SQLITE3_LIB_DIR`/`SQLITE3_STATIC`), and the start-up
audit still enforces the 3.35.0 capability floor. To force a static link from a
supplied `SQLITE3_LIB_DIR` archive on `libsqlite3-sys` 0.40.0, also set
`SQLITE3_NO_PKG_CONFIG=1`: the crate's `pkg-config` probe does receive
`SQLITE3_STATIC=1` (`pkg-config` 0.3.32 passes `--static`), but on the
development host it still emitted a non-static `rustc-link-lib=sqlite3` because
`pkg-config` only emits `static=sqlite3` when it finds a `libsqlite3.a` outside
the system library roots. Disabling the probe takes the crate's fallback path
and emits `rustc-link-lib=static=sqlite3` from `SQLITE3_LIB_DIR`.

A system SQLite older than 3.54.0 may still be exposed to CVE-2026-119375
(RUSTSEC-2026-0459) when opening a database file and sibling `-wal` written by
a less trusted party. The dependency advisory no longer applies to MXD's
un-bundled `libsqlite3-sys` 0.40.0 build, but the linked system library's own
security updates remain the operator's responsibility.

The default SQLite build links the system shared library rather than bundling
its own, so a machine that runs such a build needs a shared library that meets
these requirements. A build that links SQLite statically instead carries the
library inside the binary and needs no SQLite shared library on the host.

Both server runtimes and the `create-user` subcommand audit the library they
are linked to at start-up. If a capability is missing, the command exits with
an error naming it, before binding its listening socket and before writing any
data. The `sqlite3` command-line tool is a separate build, so its version says
nothing about the library the daemon links; the start-up audit is the
authoritative check.

### Recovering from a failed start-up audit

The audit runs before any migration and before the subcommand inserts anything,
so a rejected library leaves the schema and the stored data unchanged and
retrying is safe. Opening the connection can still create a missing database
file, so check for that rather than assuming no file appears. This capability
check changes no table and requires no schema migration; upgrading `SQLite`
does not require exporting or rebuilding the database.

If the binary links the system library, upgrade the shared `SQLite` library on
the host to 3.35.0 or later with `JSON1` and recursive CTE support, then start
the command again. Compare with `sqlite3 --version` only as a hint about which
library is installed, since that tool is a separate build; the start-up audit
is what decides.

If the binary was built to link `SQLite` statically with `SQLITE3_STATIC=1`,
the library is fixed at build time and upgrading the host changes nothing.
Rebuild against a newer `SQLite`, or set `SQLITE3_LIB_DIR` to a directory
holding one, and rebuild. On `libsqlite3-sys` 0.40.0 the crate's `pkg-config`
probe can still emit a non-static `rustc-link-lib=sqlite3` even with
`SQLITE3_STATIC=1` set (as observed on the development host; see the runtime
requirements above), so confirm the resulting linkage with `ldd`, `readelf` or
the build script's `rustc-link-lib` output before relying on a static link; the
start-up audit checks SQLite capabilities rather than reporting the library
path or linkage mode. When supplying a static archive through
`SQLITE3_LIB_DIR`, also set `SQLITE3_NO_PKG_CONFIG=1` so the fallback links it
statically.

To confirm the fix, rerun the command that previously failed and require it to
reach the point where the audit has demonstrably finished. Do not read the
absence of a capability error as success on its own: a command that exits early
for an unrelated reason, or one whose output you did not capture, also prints
no capability error.

For a server, wait for its listening announcement — `mxd listening on …` on the
legacy runtime, or `mxd-wireframe-server listening on …` on the Wireframe
runtime. Both are printed only after the audit has passed, so seeing one is
proof that every probe ran and passed.

For `create-user`, require the command to exit successfully and print
`User <name> created`.

## Launching the legacy server

- Build the sqlite variant with `make sqlite` or the postgres variant with
  `make postgres`. The `legacy-networking` feature is enabled by default, so the
  `mxd` binary is available.
- Start the daemon with
  `cargo run --bin mxd -- --bind 0.0.0.0:5500 --database mxd.db`.
- Override `MXD_`-prefixed environment variables or drop-in `.mxd.toml` files
  to persist defaults; the server merges file and env layers before applying
  CLI overrides via `ortho-config`.
- The listener prints `mxd listening on …` once the Tokio accept loop is
  running. Use `Ctrl-C` (and `SIGTERM` on Unix) for an orderly shutdown.

## Launching the Wireframe server

- Build the sqlite variant with `make APP=mxd-wireframe-server sqlite` or the
  postgres variant with `make APP=mxd-wireframe-server postgres`. The targets
  reuse the shared CLI module, so both binaries honour the same flags,
  environment overrides, and `.mxd.toml` defaults.
- Start the daemon with
  `cargo run --bin mxd-wireframe-server -- --bind 0.0.0.0:6600 --database mxd.db`.
  The binary prints `mxd-wireframe-server listening on …` after the Wireframe
  listener binds.
- Administrative subcommands such as `create-user` remain available because
  the bootstrap calls `mxd::server::run_command` before starting the listener.
- The Wireframe listener now decodes the Hotline 12-byte handshake preamble,
  uses the upstream preamble hooks to send the 8-byte reply (0 on success, 1
  for invalid protocol, 2 for unsupported version, 3 for handshake timeout),
  drops idle sockets after the five-second handshake timeout before routing,
  and records the negotiated sub-protocol ID and sub-version in per-connection
  state. The metadata stays available for the lifetime of the connection, so
  compatibility shims can branch on client quirks, and it is cleared during
  teardown to avoid leaking between sessions. The transaction framing adapter
  keeps Hotline's native multi-fragment wire contract while configuring
  explicit inbound Wireframe budgets for one full logical request (20-byte
  header plus up to 1 MiB of payload). A fragmented request must complete
  within five seconds of its first fragment. When that limit passes, the server
  releases the partial request without routing it and keeps the connection open
  while the client is idle; if a later fragment of that request arrives, the
  server closes the connection. The server accepts one concurrent fragmented
  assembly per connection; a second fragmented request on the same connection
  is rejected and counted as a deserialization failure (the connection closes
  after repeated failures). Buffered partial requests count against an
  aggregate per-connection memory budget of 1,048,596 bytes (the 20-byte header
  plus 1 MiB payload) plus 64 bytes per active partial; when that budget is
  exhausted the server rejects the fragmented request without routing it.
  Fragmented requests above the logical cap are disconnected. Valid fragmented
  requests that stay within the cap and budget continue to route normally.
  Routing error replies preserve transaction IDs and types when a header is
  available. Routing failures emit a `tracing` warning
  (`transaction routing failed closed`) with `operation`, `connection_id`, `ty`,
  `id` and a fixed `error_category`, and increment
  `mxd_route_fail_closed_total{error_category}`. Refused outbound pushes during
  broadcast and disconnect fan-out emit a warning with only the fixed
  `OutboundError` variant (`error`) and the numeric `target`, and increment
  `mxd_outbound_push_refusals_total{error}`; awaited push refusals increment
  the same counter and are logged by the retrying caller. Wireframe's metrics
  counters, mxd's adapter counters and all structured logs are inert unless the
  operator installs a `metrics` recorder and a `tracing` subscriber. The shipped
  `mxd` and `mxd-wireframe-server` binaries install neither; production
  subscriber initialization is tracked by issue #683, and the journald strategy
  is described in the design guide. See the Wireframe library guide for the
  emitted metrics and log fields.
- The wireframe adapter automatically detects clients that XOR-encode text
  fields (for example, SynHX with the `encode` toggle enabled). Once detected,
  inbound payloads are decoded and outbound replies are encoded to match the
  client, without any additional configuration.
- Login reply compatibility now depends on client metadata. SynHX is detected
  via handshake sub-version `2` and receives only the server version field
  (160). Hotline 1.8.5 and 1.9 clients are identified by the login request's
  version field (160) and receive the banner fields 161/162 in addition to the
  server version.
- Compatibility behaviour is unchanged by roadmap item 1.5.4; that milestone
  adds bounded Kani verification for XOR complement/field-selection round-trips
  and login sub-version/version gating invariants against independent protocol
  literals.
- Presence parity is now available in the wireframe server. After a successful
  login, users whose account carries the `NO_AGREEMENT` privilege are
  immediately visible to peers. Users who must accept the server agreement
  first become visible only after sending the Agreed transaction (121) and the
  session reaches `Online`. `Get User Name List` (300) and `Notify Change User`
  (301) are emitted only once the session is `Online`. Once online,
  `Notify Delete User` (302), `Get Client Info Text` (303), and
  `Set Client User Info` (304) behave as before: disconnects remove the user,
  info lookup returns the visible name with blank info text, and session
  nickname/icon/options updates notify peers.
- Internal release validation uses
  `docs/internal-compatibility-matrix.md` as the compatibility source of truth.
  Release-note QA sign-off must reference that matrix using the checklist in
  `docs/release-notes-qa-sign-off.md`.
- `WireframeRouter` is the sole public routing entrypoint. It embeds a
  `CompatibilityLayer` that applies XOR decoding, login-version recording, and
  banner-field augmentation on every routed transaction. Compatibility hooks
  cannot be accidentally bypassed by new routes. No user-visible behaviour
  change.
- Roadmap item 1.5.6 is complete: the guardrail routing entrypoint now wires
  `AuthStrategy` for login dispatch and `LoginReplyAugmenter` for login reply
  decoration. Default Hotline 1.8.5/1.9 and SynHX behaviour remains unchanged,
  so this is an internal architecture refactor rather than a user-visible
  protocol change.

## Selecting a runtime

- Keep the legacy loop enabled (default) to run the classic `mxd` daemon.
- Disable it with `--no-default-features --features "sqlite toml"` to obtain a
  Wireframe-only build; the `mxd` binary is skipped via `required-features` and
  `server::run()` invokes the Wireframe runtime.
- `make test-wireframe-only` exercises the Wireframe-first configuration and
  runs the behaviour scenarios that assert the feature gate.

## Listing nested news categories

News category list requests can target the root news hierarchy or a nested
bundle path. A root request lists every top-level bundle and category.
Supplying a bundle path lists only the bundles and categories directly below
that bundle, which lets clients browse a hierarchy one level at a time.

For protocol transaction 370 (`NewsCategoryNameList`), send the path parameter
as `/` for the root or as a slash-separated bundle path for a nested bundle.
For example:

```plaintext
/
/Releases
/Releases/2026
```

If the hierarchy contains bundle `/Releases/2026` with categories
`Announcements` and `Maintenance`, a category-list request for `/Releases/2026`
returns those two names and omits sibling categories from `/Releases` or `/`. A
request for a missing path returns the same unsupported path error as other
invalid news lookups.

## Startup configuration reference

Both server binaries share the same startup configuration surface through
`AppConfig`.

- `--bind` / `MXD_BIND` set the listener bind address. Example:
  `cargo run --bin mxd -- --bind 0.0.0.0:5500`.
- `--database` / `MXD_DATABASE` set the database URL or sqlite path. Example:
  `MXD_DATABASE=postgres://localhost/mxd cargo run --bin mxd`.
- `--migration-timeout-secs` / `MXD_MIGRATION_TIMEOUT_SECS` map to the
  `migration_timeout_secs` field and set an optional migration timeout in
  seconds as an integer. Example:
  `cargo run --bin mxd -- --migration-timeout-secs 30` or
  `MXD_MIGRATION_TIMEOUT_SECS=30 cargo run --bin mxd-wireframe-server`.

When `--migration-timeout-secs` is unset, startup uses the built-in default
migration timeout. A value of `0` is normalized back to that default rather
than disabling the watchdog.

Configuration values are resolved in this order: built-in defaults, discovered
configuration files, environment variables, then values explicitly supplied on
the command line. An explicit CLI value takes precedence even when it matches
the built-in default. Optional discovered files may be absent; a selected file
that cannot be read or parsed causes startup to fail with a diagnostic. Set
`MXD_CONFIG_PATH` or pass `--config-path PATH` to select a required file; mxd
does not fall through to automatic discovery when that selection fails.

A configuration file may declare a parent with `extends`. OrthoConfig resolves
the chain ancestor-first and bounds it to 64 files, including the selected
file. A longer chain fails startup with an error naming the limit and the
resolved chain; a repeated file is reported as a cycle. This limit is new in
OrthoConfig v0.12.0: a chain that was longer than 64 files under v0.10.0 must
be flattened before upgrading. A missing or malformed parent also fails startup.

Environment keys that share a parent are deep-merged. Setting one key as both a
scalar and an object, such as `MXD_BIND` and `MXD_BIND__HOST`, is rejected with
a conflict diagnostic rather than resolved by the order in which the platform
enumerates the variables.

A malformed JSON5 or YAML selected file is reported as a file error with the
path attached, like malformed TOML. The
[mxd v0.2.0 change guide](mxd-v0-2-0-change-guide.md#orthoconfig-v0120-compatibility-changes)
records the upgrade actions for these changes.

### OrthoConfig reference

The [OrthoConfig user's guide](ortho-config-users-guide.md) documents the
library's embedding, localization, and testing APIs. Imported relative links
from the upstream guides land here; use the provenance documents for the
authoritative mapping.

#### Resolve discovery and merging without process state

See
[resolve discovery and merging without process state](ortho-config-users-guide.md#resolve-discovery-and-merging-without-process-state)
in the OrthoConfig user's guide for the injected-source pattern.

## File metadata baseline

Roadmap item 3.1.1 is an internal schema milestone rather than a new protocol
feature. Fresh databases now create the additive `file_nodes`, `permissions`,
`user_permissions`, `groups`, `user_groups`, and `resource_permissions` tables
used by the new file-sharing adapter, while the legacy `files` and `file_acl`
tables remain in place until roadmap item 3.1.2 backfills existing metadata.

There is no user-visible command change at this milestone:
`Get File Name List (200)` still behaves as before, but the backing lookup is
additive during the upgrade window. Fresh databases resolve visible top-level
entries from `file_nodes` and `resource_permissions` only, while upgraded or
mixed-state databases merge visible entries from `file_nodes`/
`resource_permissions` with legacy `files`/`file_acl` rows until roadmap item
3.1.2 backfills the new tables. This union is implemented in `src/db/files.rs`;
operators should treat mixed-state listings cautiously until backfill
completes. Folder traversal, alias operations, file comments, and
drop-box-specific transport behaviour remain scheduled for later roadmap items.
For the schema split and the planned backfill path, refer to `docs/design.md`
and `docs/file-sharing-design.md`.

## Creating users

The `create-user` subcommand now runs entirely inside the library so that it is
available to every binary. Supply the username and password as positional
arguments. Put global configuration options such as `--database` before the
subcommand. Missing values produce the same
`missing username`/`missing password` errors that the new `rstest-bdd`
scenarios cover. Example:

```sh
cargo run --bin mxd -- --database mxd.db create-user alice secret
```

The command runs pending migrations before inserting the user. Errors bubble up
unchanged, so the shell exit code remains reliable in automation scripts.

## Testing against PostgreSQL

Integration tests and developer machines can exercise the postgres backend by
installing the `pgtestkit` tools from crates.io, warming the binary cache, and
running the PostgreSQL tests. Set `PG_BINARY_CACHE_DIR` once so the warm-up and
the tests share one cache, then run `make warm-postgres` so the version and
worker checks run before setup and cache validation follows it:

<!-- tested-example: users-guide-warm-postgres -->
```sh
export PG_BINARY_CACHE_DIR="${PG_BINARY_CACHE_DIR:-$PWD/.pg-embedded/binaries}"
cargo binstall pgtestkit@0.9.1
make warm-postgres
```

A `pgtestkit` release archive installs both the `pgtestkit` setup binary and
the matching `pg_worker` helper. Keep `pg_worker` on `PATH` or set
`PG_EMBEDDED_WORKER` to its absolute path: every cluster lifecycle, including
unprivileged execution, runs through the worker. The `make warm-postgres` and
`make test-postgres` tool checks compare the setup binary's version with
`Cargo.lock` and verify the SHA-256 digests of both binaries against the pinned
`pgtestkit` 0.9.1 release archives for the host target. The test harness
repeats the `pg_worker` digest check before any cluster starts, including raw
Cargo invocations and `PG_EMBEDDED_WORKER` selections. A matching release
worker is accepted wherever `PG_EMBEDDED_WORKER` points; a different release or
a source-built worker is rejected. Published archives cover Linux x86_64 and
aarch64 GNU, macOS x86_64 and aarch64, and Windows x86_64 MSVC. Because
`pg_worker` has no version query (upstream
[#522](https://github.com/leynos/pg-embed-setup-unpriv/issues/522)), digest
identity against the pinned release is the version check. The warm-up stages a
PostgreSQL distribution with unprivileged ownership, so the
`postgresql_embedded` crate can start temporary clusters without root access.
After warming the cache, run `make test` to execute sqlite, postgres, and
wireframe-only suites; the postgres jobs automatically reuse the cached
binaries. Both server binaries honour the same `MXD_DATABASE` and `--database`
values, allowing the cache to be warmed once and then switching between
`cargo run --bin mxd` and `cargo run --bin mxd-wireframe-server` without
additional setup. Refer to `docs/pgtestkit-users-guide.md` for cluster path
customization and privilege troubleshooting details.

`make test-postgres` reuses a cached bundle matching `PG_VERSION_REQ` even if a
newer release exists. With no matching cached bundle, the harness selects the
highest matching release. To try a specific bundle, use an exact requirement
such as `PG_VERSION_REQ='=17.11.0'`. A bare version allows compatible releases.

## Behaviour coverage

Unit tests for the CLI live next to `src/server/cli.rs` and rely on `rstest`
fixtures to validate configuration loading across env, dotfile, and CLI layers.
High-level behaviour tests are defined in `tests/features/create_user_command`
and `tests/features/runtime_selection.feature`, bound via `rstest-bdd`. They
cover successful account creation, missing-credential errors, and runtime
selection so the adapter strategy remains observable to end users. Wireframe
routing behaviour suites now run through the `mxd-wireframe-server` binary by
default via shared `test-util` harnesses, covering login compatibility,
authenticated-session continuity, file listing, and news routing flows in
`cargo test`. Verification-focused behaviour scenarios for the session gating
Stateright model live in `tests/features/session_gating_verification.feature`
and are bound by the `mxd-verification` test harness. Compatibility
verification also includes Kani harnesses in `src/wireframe/compat/kani.rs` and
`src/wireframe/compat_policy/kani.rs`, which check bounded XOR complement and
field-selection invariants and login-gating thresholds against independent
protocol literals without changing runtime behaviour. Presence validation now
also includes `rstest` routing coverage for `300/303/304`, a router-level
`rstest-bdd` scenario for join/update/delete flows, and a direct unit test of
the wireframe disconnect hook that emits `302`.
