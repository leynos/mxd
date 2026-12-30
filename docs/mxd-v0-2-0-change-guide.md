# mxd v0.2.0 change guide

This guide describes the configuration, command-line, and database-startup
behaviour that lands in the mxd v0.2.0 development line. No mxd release has
been published yet, so there is no released version to upgrade from. The guide
exists so that anyone running the server binaries from source knows what the
current behaviour is and can check a deployment against it.

## Scope

Most of the change is confined to the configuration adapter and the
command-line surface. The Hotline protocol and the database schema behave as
before, and the administrative commands behave as before apart from the SQLite
audit described below. Configuration discovery, layering, and selection is the
main change.

## SQLite capability audit

Both server runtimes and the `create-user` subcommand now audit the SQLite
library they link before serving requests or writing data. The library must be
3.35.0 or later and must provide the `JSON1` extension's `json_each` function
and recursive common table expression support. A missing capability stops the
command with an error naming it. PostgreSQL deployments are unaffected.

The audit checks the library the binary actually links, not whichever `sqlite3`
shell is installed, so a host whose `sqlite3 --version` looks recent can still
fail. Source builds use `libsqlite3-sys` 0.40.0, which probes for a system
SQLite of 3.45.3 or later; a library below that version, or one that
`pkg-config` cannot find, falls back to direct linking, while the 3.35.0
capability floor still applies at start-up. To force a static link from a
static archive supplied through `SQLITE3_LIB_DIR`, also set
`SQLITE3_NO_PKG_CONFIG=1`: `SQLITE3_STATIC=1` alone may still link dynamically
on `libsqlite3-sys` 0.40.0. Operators must verify the resulting linkage with
`ldd`, `readelf` or the build script's `rustc-link-lib` output before relying
on a static link. The RUSTSEC-2026-0459 audit exception is removed, but hosts
linking a system SQLite older than 3.54.0 remain responsible for their
distribution's security update. See the
[user guide's SQLite runtime requirements](users-guide.md#sqlite-runtime-requirements)
for the per-build detail and the
[recovery steps](users-guide.md#recovering-from-a-failed-start-up-audit).

## Configuration precedence

Values resolve in this order, from lowest to highest priority:

- built-in defaults;
- discovered configuration files;
- environment variables;
- values supplied explicitly on the command line.

Each field resolves on its own, so a file may set `database` while the
environment sets `argon2_m_cost`, and the merged result takes the
highest-priority value for each. An explicit command-line value wins even when
it equals the built-in default: passing `--bind` with the default address still
overrides a file or environment value.

The shared server configuration is available to both `mxd` and
`mxd-wireframe-server`, and each option has an environment-variable spelling:

| Option                     | Environment variable         |
| :------------------------- | :--------------------------- |
| `--bind`                   | `MXD_BIND`                   |
| `--database`               | `MXD_DATABASE`               |
| `--migration-timeout-secs` | `MXD_MIGRATION_TIMEOUT_SECS` |
| `--argon2-m-cost`          | `MXD_ARGON2_M_COST`          |
| `--argon2-t-cost`          | `MXD_ARGON2_T_COST`          |
| `--argon2-p-cost`          | `MXD_ARGON2_P_COST`          |

Table 1: Server configuration options and their environment variables.

When `--migration-timeout-secs` is unset, startup uses the built-in timeout. A
value of `0` is normalized back to that default rather than disabling the
migration watchdog.

## Selecting a configuration file

Automatic discovery may find nothing, which is not an error. To require one
specific file, set `MXD_CONFIG_PATH` or pass `--config-path PATH`. A selected
file becomes required:

- a selected file that does not exist fails startup instead of falling through
  to discovery;
- a selected file that cannot be read fails startup with the filesystem error;
- a selected file that cannot be parsed fails startup with the parse
  diagnostic.

In every failure case startup exits non-zero, writes the diagnostic to standard
error, and writes nothing to standard output.

## OrthoConfig v0.12.0 compatibility changes

The configuration library moved from OrthoConfig v0.10.0 to v0.12.0. Three
changes can break a configuration that worked before.

### `extends` chains are limited to 64 files

A configuration file may name a parent with `extends`. The chain resolves
ancestor-first and may contain at most 64 files, including the selected file. A
longer chain fails startup with an error naming the limit and the resolved
chain; a repeated file is reported as a cycle. A missing or malformed parent
also fails startup.

Action: flatten any `extends` chain that names more than 64 files before
upgrading.

### Scalar and object environment keys conflict

Environment keys that share a parent are deep-merged. Setting one key as both a
scalar and an object, such as `MXD_BIND` and `MXD_BIND__HOST`, fails with a
conflict diagnostic rather than being resolved by the order in which the
platform enumerates the variables.

Action: remove one of the two keys, or rename one so the paths no longer
overlap.

### Malformed JSON5 and YAML files are file errors

A malformed JSON5 or YAML selected file is now reported as a file error with
the path attached, matching malformed TOML. The exit status and streams are
unchanged: startup exits non-zero, writes the diagnostic to standard error, and
writes nothing to standard output.

Action: check any monitoring that matched the previous error category and match
the file-error category instead.

## Global option placement

Global options belong before a subcommand. `create-user` takes its username and
password as positional arguments, so the invocation is:

```sh
mxd --database mxd.db create-user alice secret
```

A global option placed after the subcommand is rejected by the parser, as is a
`--` separator placed before the subcommand. An option value that happens to
spell a subcommand name is not treated as a subcommand boundary, so
`--database create-user` sets the database path rather than ending the global
options.

## Corrected documentation, not a parsing change

Earlier drafts of the users' guide showed `create-user` taking `--username` and
`--password` flags. The command has always accepted positional arguments; the
user guide example was wrong and has been corrected. No parsing behaviour
changed for that command, and no configuration key was renamed.

## Checking a setup

To confirm a deployment resolves configuration the way this guide describes:

1. Run the binary with `--help` and confirm the shared options are listed.
2. Set one option through a file and a different value through its
   environment variable, then start the server and confirm the environment
   value took effect.
3. Point `MXD_CONFIG_PATH` at a path that does not exist and confirm startup
   exits non-zero with a `load configuration` diagnostic.
4. Start a SQLite-backed server and confirm it reaches its listening
   announcement, which it prints only after the SQLite audit has passed. That
   is the only audit either server runtime announces. The legacy server also
   audits PostgreSQL, but only in a build compiled without the `sqlite`
   feature, and it announces nothing for that audit. The Wireframe server never
   audits PostgreSQL, so in that runtime a PostgreSQL announcement confirms no
   database check at all.

The configuration behaviour is covered by the process-level tests in
`tests/cli_contracts.rs` and by the configuration loader tests in
`src/server/cli_tests.rs`. The audit is covered by the tests in
`src/db/audit/tests.rs` and `src/db/audit/version_tests.rs`, and by the
entry-point ordering tests in `src/server/legacy/unit_tests.rs`,
`src/server/wireframe/tests.rs`, and the `tests` module of
`src/server/admin.rs`.
