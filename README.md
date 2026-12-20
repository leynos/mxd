# mxd

[![Ask DeepWiki](https://deepwiki.com/badge.svg)](
https://deepwiki.com/leynos/mxd)

Marrakesh Express Daemon

Hop aboard the Marrakesh Express — a compact but spirited
[Hotline](https://hotline.fandom.com/wiki/Virtual1%27s_Hotline_Server_Protocol_Guide)
server written in Rust. It speaks just enough of the protocol for that retro
BBS flair. The server uses Tokio for async networking and Diesel's async
extension to keep users safely stored in SQLite. Passwords are salted and
hashed with Argon2, whose knobs are adjustable via `--argon2-m-cost`,
`--argon2-t-cost`, and `--argon2-p-cost`.

Commands arrive line by line through a `BufReader`. At present, only a `LOGIN`
command is supported; invalid attempts earn an `ERR` reply. Each session
remains open so multiple commands can be processed until the client disconnects.

Tokio keeps everything asynchronous, and this project aims to be the skeleton
for a more complete Hotline implementation. See the `docs/` directory for a
dive into the protocol and how we juggle SQLite and PostgreSQL migrations.

If you use SQLite as the persistence engine, the linked SQLite library must be
**3.35.0 or later** and must provide the `JSON1` extension's `json_each`
function and support for recursive common table expressions. The legacy server,
the Wireframe server, and the `create-user` subcommand each audit the library
they are running against before serving requests or writing data, and exit with
an error naming any missing capability.

The requirements apply to the library linked into the binary, not to whichever
`sqlite3` tool happens to be installed. See the
[user guide's SQLite runtime requirements](docs/users-guide.md#sqlite-runtime-requirements)
for which library a given build uses, and the
[developers' guide](docs/developers-guide.md) for how to check the candidate
library before building.

When using PostgreSQL, run against a server version **14 or newer**. The daemon
checks this at startup and refuses to launch on older versions.

mxd supports both SQLite and PostgreSQL backends. Select one at compile time
using `--features sqlite` or `--features postgres`. Exactly one of these
features must be enabled for a successful build. Because the `sqlite` feature
is enabled by default, you must disable default features when opting into
PostgreSQL:

```bash
cargo run --no-default-features --features postgres -- --help
```

The same applies to `cargo build` and `cargo test` commands targeting
PostgreSQL. **Note**: PostgreSQL backend support is currently a work in
progress.

## Running

Build the project and run the daemon. Specify a bind address and database *URL*
if the defaults don't tickle your fancy. For SQLite, use a filesystem path,
while PostgreSQL requires a standard `postgres://` URL. Enable the appropriate
backend feature when compiling:

```bash

cargo build --features sqlite

# Run server listening on the default address
cargo run --features sqlite -- --bind 0.0.0.0:5500 --database mxd.db

# PostgreSQL example
# cargo run --no-default-features --features postgres -- --database postgres://user:pass@localhost/mxd
```

### Creating users

Use the `create-user` subcommand to add accounts:

```bash
cargo run --features sqlite -- create-user alice secret
```

### Managing migrations

Install the `diesel` CLI with both back-end features so you can run migrations
manually when needed:

```bash
cargo install diesel_cli --no-default-features --features sqlite,postgres
```

### Running tests

```bash
cargo test
```

Integration tests live in the repository's `tests/` directory.

When the `postgres` feature is enabled, every database test runs against an
embedded PostgreSQL cluster started by `pgtestkit` 0.9.0. There is no external
database option, and a cluster that fails to start fails the test rather than
skipping it. Every cluster lifecycle launches `pg_worker`; install the official
release tools with `cargo binstall pgtestkit@0.9.0` and keep `pg_worker` on
`PATH` or set `PG_EMBEDDED_WORKER`. The Make targets compare the setup binary's
version with `Cargo.lock` and check both binaries' SHA-256 digests against the
pinned release checksums; the test harness repeats the `pg_worker` digest check
before any cluster starts. `pg_worker` has no version query (upstream #522), so
the digest identifies the release; a different release or source-built worker
is rejected.

- Inject `postgres_db` into any test that needs Postgres.
- The `public` schema is dropped and recreated **before** each test and again on
  teardown, so every test runs against a pristine schema regardless of reuse.

## Validation harness

The `validator` crate provides a compatibility check using the `hx` client and
`expectrl` to ensure mxd speaks the Hotline protocol correctly. Install the
pinned SynHX client with the shared helper script and run the validator from
the repository root:

```bash
export HX_BIN_DIR="$HOME/.local/bin"
./scripts/install-synhx.sh
# Choose one way to expose the installed `hx` binary to later commands.
export PATH="$HX_BIN_DIR:$PATH"
# or
export MXD_VALIDATOR_HX_BINARY="$HX_BIN_DIR/hx"
make test-validator-sqlite
```

The validator now resolves an explicit prebuilt `mxd-wireframe-server` binary
instead of falling back to `cargo run` during test startup. Use
`make test-validator-postgres` after preparing local PostgreSQL support with
`pgtestkit` and `pg_worker` if you need the postgres validator path.

## Fuzzing

The repository includes an AFL++ harness under `fuzz/`. See
[docs/fuzzing.md](docs/fuzzing.md) for build commands, Docker usage and how the
nightly GitHub Actions job integrates AFL++. Crash files are written to
`artifacts/main/crashes`.
