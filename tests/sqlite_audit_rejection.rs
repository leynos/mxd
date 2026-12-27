//! End-to-end rejection by the `SQLite` capability audit.
//!
//! The in-process tests in `src/server` drive each entry point's run function
//! directly, with a thread-local failure seam. Those prove the ordering, but
//! they cannot prove the *shipped command* fails: a `main` that swallowed the
//! error, a runtime that never reached the audit, or an exit code that stayed
//! zero would leave every one of them passing. These tests run the real
//! binaries as subprocesses and assert what an operator observes: a non-zero
//! exit, the audit's context on standard error, and no readiness line.
//!
//! # The failure channel
//!
//! A subprocess cannot see the in-process thread-local seam, so it is told to
//! fail through `MXD_TEST_FAIL_NEXT_SQLITE_AUDIT` instead. The value names one
//! of the audit's capabilities. That channel is compiled in only under
//! `test-support`, which the integration-test build enables and neither release
//! binary does, so the binaries these tests run are test artefacts, not the
//! shipped ones.
//!
//! The probes read no table, so no database file can make them fail on demand.
//! An environment variable is therefore the only way to reach the rejection
//! path from outside the process, and its absence from a release build is the
//! property that keeps it from being a production backdoor. `test-support` is a
//! normal build flag, not `cfg(test)`, which does not exist in a binary built
//! for another crate to execute.
//!
//! # CI behaviour
//!
//! The binaries are built by Cargo's own test harness through
//! `CARGO_BIN_EXE_*`, so they match the feature set the tests were compiled
//! with and need no separate build step.

#![cfg(all(feature = "sqlite", feature = "test-support"))]

use std::{
    net::TcpListener,
    path::Path,
    process::{Command, Output},
};

use anyhow::{Context, Result, ensure};
use cap_std::{ambient_authority, fs::Dir};
use diesel::{QueryableByName, sql_query, sql_types::Text};
use diesel_async::{AsyncConnection, RunQueryDsl};
use mxd::db::DbConnection;
use rstest::rstest;
use tempfile::TempDir;

/// The environment variable the audited binary reads to fail its next audit.
///
/// A literal rather than the crate's constant on purpose: a test that imported
/// the constant would pass even if the binary read a different name, because
/// both sides would move together. The literal is the contract across the
/// process boundary.
const AUDIT_FAILURE_ENV: &str = "MXD_TEST_FAIL_NEXT_SQLITE_AUDIT";

/// The context every entry point attaches to an audit failure.
const AUDIT_CONTEXT: &str = "SQLite capability audit failed";

/// Create-user must reject every capability through the real command, and
/// leave the database without a schema or a user.
///
/// Each of the three capabilities is exercised, so a failure attributed to only
/// the first probe would be caught. The expected description is part of the
/// case rather than derived from the label, so the assertion states what the
/// operator should read.
///
/// The schema check queries the file rather than trusting the exit status: the
/// command opens the connection before auditing, and opening a `SQLite`
/// connection creates the file, so the file's existence proves nothing. The
/// schema is what the audit must have prevented. A plain `#[test]` with an
/// explicit runtime, rather than `#[tokio::test]`, because the subprocess call
/// blocks and would otherwise stall the runtime's worker thread.
#[rstest]
#[case("version", "sqlite version")]
#[case("json1_json_each", "SQLite JSON1 json_each")]
#[case("recursive_cte", "SQLite recursive CTE")]
fn create_user_reports_rejection(#[case] capability: &str, #[case] expected: &str) -> Result<()> {
    let temp_dir = TempDir::new().context("create temporary directory")?;
    let database = temp_dir.path().join("rejected.mxd.db");

    let output = run_create_user(&database, capability, "warn")?;
    assert_warning(&output, capability)?;
    assert_audit_rejected(&output, expected)?;

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("build a runtime for the schema check")?;
    let tables = runtime.block_on(table_names(&database))?;
    assert_no_schema_written(&tables)
}

/// The Wireframe server must exit non-zero without binding its listener.
///
/// Its `main` reports failure through `ExitCode` rather than by returning an
/// error, so this also checks that the conversion preserves a non-zero status.
#[test]
fn wireframe_server_fails_before_binding() -> Result<()> {
    assert_server_fails_before_binding(&ServerRun {
        server: Server::Wireframe,
        capability: "json1_json_each",
        expected: "SQLite JSON1 json_each",
        bind_error: "failed to bind wireframe server",
        readiness: "mxd-wireframe-server listening on",
    })
}

/// The legacy server must exit non-zero without binding its listener.
///
/// Gated on `legacy-networking` because the `mxd` binary declares that feature
/// as required: in the Wireframe-only lane it is not built, so
/// `CARGO_BIN_EXE_mxd` is not defined and the test could not run.
#[cfg(feature = "legacy-networking")]
#[test]
fn legacy_server_fails_before_binding() -> Result<()> {
    assert_server_fails_before_binding(&ServerRun {
        server: Server::Legacy,
        capability: "version",
        expected: "sqlite version",
        bind_error: "Address already in use",
        readiness: "mxd listening on",
    })
}

/// The per-server facts a rejection run needs, named rather than positional.
///
/// Grouping the five strings keeps the two server tests to a single literal
/// table each, so neither repeats the run-and-assert body.
struct ServerRun {
    /// Which server binary this run exercises.
    server: Server,
    /// The capability the audit is told to fail with.
    capability: &'static str,
    /// The description the audit's error must print.
    expected: &'static str,
    /// A bind-error marker the run must not print, proving audit-before-bind.
    bind_error: &'static str,
    /// The readiness line the run must not print.
    readiness: &'static str,
}

/// Run the server described by `run` against an occupied port and assert the
/// audit rejected it before binding.
///
/// The address is already occupied by this test, so a run that bound before
/// auditing would fail with the bind error instead; asserting the *absence* of
/// that marker, and of the readiness line, is what makes the ordering
/// observable from outside.
fn assert_server_fails_before_binding(run: &ServerRun) -> Result<()> {
    let temp_dir = TempDir::new().context("create temporary directory")?;
    let database = temp_dir.path().join("rejected.mxd.db");
    let (occupied, bind_addr) = occupy_local_port()?;

    let output = Command::new(run.server.path())
        .env_clear()
        .env(AUDIT_FAILURE_ENV, run.capability)
        .env("MXD_BIND", bind_addr)
        .env("MXD_DATABASE", &database)
        .output()
        .with_context(|| format!("run {}", run.server.name()))?;
    drop(occupied);

    assert_warning(&output, run.capability)?;
    assert_audit_rejected(&output, run.expected)?;
    ensure!(
        !stderr(&output).contains(run.bind_error),
        "the audit must run before the listener binds; stderr was:\n{}",
        stderr(&output)
    );
    ensure!(
        !stdout(&output).contains(run.readiness),
        "the server must not announce readiness after a failed audit; stdout was:\n{}",
        stdout(&output)
    );
    Ok(())
}

/// Which of the two server binaries a rejection run exercises.
///
/// `mxd` requires `legacy-networking`, which the Wireframe-only lane disables,
/// so the `Legacy` variant exists only where that binary is built; its test is
/// gated on the same feature.
#[derive(Clone, Copy)]
enum Server {
    /// The Wireframe runtime, always built.
    Wireframe,
    /// The legacy runtime, built only with `legacy-networking`.
    #[cfg(feature = "legacy-networking")]
    Legacy,
}

impl Server {
    /// The binary's name, for a failure message.
    const fn name(self) -> &'static str {
        match self {
            Self::Wireframe => "mxd-wireframe-server",
            #[cfg(feature = "legacy-networking")]
            Self::Legacy => "mxd",
        }
    }

    /// Resolve the binary path the harness built for this feature set.
    fn path(self) -> std::path::PathBuf {
        match self {
            Self::Wireframe => std::path::PathBuf::from(env!("CARGO_BIN_EXE_mxd-wireframe-server")),
            #[cfg(feature = "legacy-networking")]
            Self::Legacy => std::path::PathBuf::from(env!("CARGO_BIN_EXE_mxd")),
        }
    }
}

/// Assert that `tables` holds neither a migration table nor a user table.
///
/// Kept as its own function so the test body reads as one claim and the
/// `ensure!` diagnostics can carry the actual table list.
fn assert_no_schema_written(tables: &[String]) -> Result<()> {
    ensure!(
        !tables
            .iter()
            .any(|name| name == "__diesel_schema_migrations"),
        "no migration may run when the audit fails; tables: {tables:?}"
    );
    ensure!(
        !tables.iter().any(|name| name == "users"),
        "no user table may exist when the audit fails; tables: {tables:?}"
    );
    Ok(())
}

/// List the tables in the database file at `database`.
///
/// `sqlite_master` always answers, even for a database with no schema, so a
/// genuinely absent file would surface as a connection error rather than as a
/// vacuous empty list.
async fn table_names(database: &Path) -> Result<Vec<String>> {
    #[derive(QueryableByName)]
    struct TableName {
        #[diesel(sql_type = Text)]
        name: String,
    }

    let mut conn = DbConnection::establish(&database.to_string_lossy())
        .await
        .context("open the rejected database")?;
    let rows = sql_query("SELECT name FROM sqlite_master WHERE type = 'table'")
        .load::<TableName>(&mut conn)
        .await
        .context("list the rejected database's tables")?;
    Ok(rows.into_iter().map(|row| row.name).collect())
}

/// Run `create-user` against `database`, arranged to reject `capability`.
///
/// The Argon2 costs are lowered because the password is hashed before the
/// audit runs; this test is about the audit's ordering, not key stretching.
fn run_create_user(database: &Path, capability: &str, level: &str) -> Result<Output> {
    let environment = TempDir::new().context("create isolated configuration root")?;
    stage_discovery_directories(environment.path())?;

    Command::new(env!("CARGO_BIN_EXE_mxd-wireframe-server"))
        .env_clear()
        .env("MXD_LOG_LEVEL", level)
        .env("HOME", environment.path().join("home"))
        .env("XDG_CONFIG_HOME", environment.path().join("xdg-home"))
        .env("XDG_CONFIG_DIRS", environment.path().join("xdg-dirs"))
        .env("MXD_ARGON2_M_COST", "1024")
        .env("MXD_ARGON2_T_COST", "1")
        .env("MXD_ARGON2_P_COST", "1")
        .env(AUDIT_FAILURE_ENV, capability)
        .current_dir(environment.path())
        .args([
            "--database",
            &database.to_string_lossy(),
            "create-user",
            "rejected-user",
            "rejected-password",
        ])
        .output()
        .context("run create-user")
}

/// Create the discovery directories a confined `create-user` run needs.
///
/// `HOME`, `XDG_CONFIG_HOME` and `XDG_CONFIG_DIRS` all point inside `root`, so
/// a developer's own `.mxd.toml` cannot change what the subprocess does. The
/// directories go through `cap_std` like the repository's other fixtures, so
/// the ambient-authority use stays explicit and bounded.
fn stage_discovery_directories(root: &Path) -> Result<()> {
    let directory = Dir::open_ambient_dir(root, ambient_authority())
        .context("open isolated configuration root")?;
    for name in ["home", "xdg-home", "xdg-dirs"] {
        directory
            .create_dir(name)
            .with_context(|| format!("create isolated {name} directory"))?;
    }
    Ok(())
}

/// Bind a loopback port and hold it, returning the socket and its address.
///
/// The holder must outlive the subprocess, so it is returned rather than
/// dropped: releasing it early would let a misordered run bind successfully and
/// the test would then hang or pass for the wrong reason.
fn occupy_local_port() -> Result<(TcpListener, String)> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).context("occupy a local port")?;
    let address = listener
        .local_addr()
        .context("resolve the occupied address")?;
    Ok((listener, address.to_string()))
}

/// Assert the process failed the way a rejected audit requires.
///
/// Check the command diagnostic separately from the structured warning.
fn assert_audit_rejected(output: &Output, expected: &str) -> Result<()> {
    ensure!(
        !output.status.success(),
        "a rejected audit must exit non-zero; status was {:?}\nstderr:\n{}",
        output.status.code(),
        stderr(output)
    );
    ensure!(
        stderr(output).contains(AUDIT_CONTEXT),
        "stderr must carry the audit context; stderr was:\n{}",
        stderr(output)
    );
    ensure!(
        stderr(output).contains(expected),
        "stderr must name the failing capability ({expected}); stderr was:\n{}",
        stderr(output)
    );
    Ok(())
}

/// Decode the subprocess's standard error for assertion messages.
fn stderr(output: &Output) -> String { String::from_utf8_lossy(&output.stderr).into_owned() }

/// Decode the subprocess's standard output for assertion messages.
fn stdout(output: &Output) -> String { String::from_utf8_lossy(&output.stdout).into_owned() }

fn assert_warning(output: &Output, capability: &str) -> Result<()> {
    let log = stderr(output);
    let mut warnings = log
        .lines()
        .filter(|line| line.contains("WARN") && line.contains(AUDIT_CONTEXT));
    let event = warnings.next().context("missing production audit event")?;
    ensure!(
        event.contains(&format!("capability=\"{capability}\"")),
        "unexpected capability: {event}"
    );
    ensure!(warnings.next().is_none(), "duplicate audit warning");
    Ok(())
}

#[test]
fn filtering_keeps_command_failure() -> Result<()> {
    let directory = TempDir::new()?;
    let output = run_create_user(&directory.path().join("filtered.db"), "version", "error")?;
    assert_audit_rejected(&output, "sqlite version")?;
    ensure!(
        !stderr(&output).contains("capability="),
        "warning should be filtered"
    );
    Ok(())
}
