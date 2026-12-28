//! Integration tests for the concurrency, time-zone and template-key behaviour
//! of the embedded `PostgreSQL` harness.
//!
//! The cases guard properties that the serial nextest profile used to provide
//! by accident, or that a change of `PostgreSQL` bundle or migration set could
//! quietly break:
//!
//! - two test databases alive at once must be separate databases, because the parallel profile runs
//!   many fixtures concurrently;
//! - the cluster must resolve `UTC`, because diesel's `PgConnection::establish` sends `SET TIME
//!   ZONE 'UTC'` before it returns a connection, so a bundle with incomplete time-zone data fails
//!   every database test at the first connection rather than in an assertion; and
//! - the shared template database must be named from the embedded Diesel migration metadata, so a
//!   change in the migration set forces template recreation instead of reusing a stale template;
//!   and
//! - a selected `pg_worker` whose contents do not match the pinned pgtestkit release is rejected
//!   before a cluster starts, even when set directly through `PG_EMBEDDED_WORKER`.

#[cfg(feature = "postgres")]
use anyhow::{Context, Result};
#[cfg(feature = "postgres")]
use diesel::{Connection, RunQueryDsl, pg::PgConnection, sql_query, sql_types::Text};
#[cfg(feature = "postgres")]
use test_util::{PostgresTestDb, fixture_fs::write_executable, postgres::PostgresTestDbError};

/// Reads a single text column from a one-row query.
#[cfg(feature = "postgres")]
fn query_text(connection: &mut PgConnection, sql: &str) -> Result<String> {
    #[derive(Debug, diesel::QueryableByName)]
    struct TextValue {
        #[diesel(sql_type = Text)]
        value: String,
    }

    let row = sql_query(sql)
        .get_result::<TextValue>(connection)
        .with_context(|| format!("running query {sql}"))?;
    Ok(row.value)
}

/// Two fixtures that are alive at the same time must hold separate databases.
///
/// Before the parallel profile this was guaranteed by running one test at a
/// time. The harness now runs many at once, so the isolation has to come from
/// the database names rather than from the schedule.
#[cfg(feature = "postgres")]
#[test]
fn concurrent_test_databases_are_isolated() -> Result<()> {
    let first = PostgresTestDb::new()?;
    let second = PostgresTestDb::new()?;

    let mut first_connection = PgConnection::establish(first.url.as_ref())?;
    let mut second_connection = PgConnection::establish(second.url.as_ref())?;

    let first_name = query_text(&mut first_connection, "SELECT current_database() AS value")?;
    let second_name = query_text(&mut second_connection, "SELECT current_database() AS value")?;
    anyhow::ensure!(
        first_name != second_name,
        "two live fixtures shared the database {first_name}"
    );

    // A table created through one fixture must be invisible to the other,
    // which is the property a later test actually depends on.
    sql_query("CREATE TABLE isolation_probe (id integer PRIMARY KEY)")
        .execute(&mut first_connection)
        .context("creating the probe table in the first database")?;
    let probe_visible = query_text(
        &mut second_connection,
        "SELECT (to_regclass('public.isolation_probe') IS NOT NULL)::text AS value",
    )?;
    anyhow::ensure!(
        probe_visible == "false",
        "the probe table leaked into the second database"
    );

    Ok(())
}

/// The cluster must accept an explicit `UTC` time zone.
///
/// This is the regression test for a `PostgreSQL` bundle whose time-zone aliases
/// were not extracted: the zone data is missing, so `SET TimeZone` fails, and
/// diesel's connect handshake fails with it before any test assertion runs.
#[cfg(feature = "postgres")]
#[test]
fn cluster_accepts_the_utc_time_zone() -> Result<()> {
    let db = PostgresTestDb::new()?;
    let mut connection = PgConnection::establish(db.url.as_ref())?;

    // `SHOW` names its column after the variable, so alias it rather than
    // expecting the `AS value` the helper's other queries use.
    sql_query("SET TimeZone = 'UTC'").execute(&mut connection)?;
    let zone = query_text(
        &mut connection,
        "SELECT current_setting('TimeZone') AS value",
    )?;
    anyhow::ensure!(zone == "UTC", "the cluster resolved UTC as {zone}");

    // The `Etc/UTC` alias must resolve too. It is a separate hard link in the
    // bundles that ship their own time-zone data, so a partially extracted
    // tree can accept UTC while failing Etc/UTC.
    sql_query("SET TimeZone = 'Etc/UTC'").execute(&mut connection)?;
    let etc_zone = query_text(
        &mut connection,
        "SELECT current_setting('TimeZone') AS value",
    )?;
    anyhow::ensure!(
        etc_zone == "Etc/UTC" || etc_zone == "UTC",
        "the cluster resolved Etc/UTC as {etc_zone}"
    );

    Ok(())
}

/// Check the real shared cluster contains the current migration key.
/// Unit fixtures separately exercise changes to the migration set.
#[cfg(feature = "postgres")]
#[test]
fn template_database_name_tracks_embedded_migrations() -> Result<()> {
    let db = PostgresTestDb::new_from_template()?;
    let mut connection = PgConnection::establish(db.url.as_ref())?;

    let template_present = query_text(
        &mut connection,
        concat!(
            "SELECT EXISTS(SELECT 1 FROM pg_database ",
            "WHERE datname = 'template_00000000000007_8')::text AS value"
        ),
    )?;
    anyhow::ensure!(
        template_present == "true",
        concat!(
            "the shared cluster should hold the template database named from ",
            "the latest embedded migration version and migration count"
        )
    );

    Ok(())
}

/// Runs one cluster entry point and returns its result with the database
/// dropped immediately on the (expected) error path.
#[cfg(feature = "postgres")]
fn start_with_operation(operation: &str) -> std::result::Result<(), PostgresTestDbError> {
    match operation {
        "new" => PostgresTestDb::new().map(|_| ()),
        "new_async" => {
            let runtime = tokio::runtime::Runtime::new().map_err(|error| {
                PostgresTestDbError::EmbeddedBootstrapFailed(format!(
                    "building test runtime: {error}"
                ))
            })?;
            runtime.block_on(async { PostgresTestDb::new_async().await.map(|_| ()) })
        }
        "new_from_template" => PostgresTestDb::new_from_template().map(|_| ()),
        other => Err(PostgresTestDbError::EmbeddedBootstrapFailed(format!(
            "unknown worker rejection operation: {other}"
        ))),
    }
}

/// A mismatched explicit worker must be rejected before any cluster starts.
///
/// The test re-enters this binary once per cluster entry point with
/// `PG_EMBEDDED_WORKER` pointing at a file whose contents do not match the
/// pinned release digest. Using child processes keeps the test process
/// environment untouched.
#[cfg(feature = "postgres")]
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "distinguish the isolated child invocation from its parent test"
)]
fn mismatched_worker_override_is_rejected() -> Result<()> {
    const MISSING: &str = "MXD_TEST_MISSING_WORKER";
    const OPERATION: &str = "MXD_TEST_MISMATCHED_WORKER_OPERATION";
    if let Ok(operation) = std::env::var(OPERATION) {
        let Err(error) = start_with_operation(&operation) else {
            anyhow::bail!("a mismatched pg_worker must fail cluster startup for {operation}");
        };
        let message = error.to_string();
        let expected = if std::env::var_os(MISSING).is_some() {
            "cannot access pg_worker"
        } else {
            "does not match the pinned"
        };
        anyhow::ensure!(
            message.contains("verifying pg_worker") && message.contains(expected),
            "unexpected worker verification error for {operation}: {message}"
        );
        return Ok(());
    }

    let directory = tempfile::tempdir()?;
    let worker = directory.path().join("pg_worker");
    write_executable(&worker, b"mismatched worker")?;
    let exe = std::env::current_exe()?;
    for (operation, missing) in [
        ("new", false),
        ("new_async", false),
        ("new_from_template", false),
        ("new_from_template", true),
    ] {
        let mut child = std::process::Command::new(&exe);
        let selected = if missing {
            child.env(MISSING, "1");
            directory.path().join("absent")
        } else {
            child.env_remove(MISSING);
            worker.clone()
        };
        let output = test_util::subprocess::output_with_timeout(
            child
                .arg("--exact")
                .arg("mismatched_worker_override_is_rejected")
                .env(OPERATION, operation)
                .env("PG_EMBEDDED_WORKER", selected),
            std::time::Duration::from_secs(60),
            "worker or backend rejection check",
        )?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::ensure!(
            output.status.success() && stdout.contains("1 passed"),
            "worker verification child failed for {operation}: status={} stdout={stdout} \
             stderr={stderr}",
            output.status
        );
    }
    Ok(())
}

/// The explicit shared constructor must preserve ambient backend rejection.
#[cfg(feature = "postgres")]
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "distinguish the isolated child invocation from its parent test"
)]
fn shared_cluster_rejects_an_unsupported_backend() -> Result<()> {
    const CHILD: &str = "MXD_TEST_BACKEND_REJECTION";
    if std::env::var_os(CHILD).is_some() {
        let Err(error) = PostgresTestDb::new_from_template() else {
            anyhow::bail!("unsupported backend started a shared cluster");
        };
        anyhow::ensure!(
            error.to_string().contains("unsupported PG_TEST_BACKEND"),
            "unexpected backend failure: {error}"
        );
        return Ok(());
    }
    let output = test_util::subprocess::output_with_timeout(
        std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", "shared_cluster_rejects_an_unsupported_backend"])
            .env(CHILD, "1")
            .env("PG_TEST_BACKEND", "sqlite"),
        std::time::Duration::from_secs(60),
        "worker or backend rejection check",
    )?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    anyhow::ensure!(
        output.status.success() && stdout.contains("1 passed"),
        "backend rejection child failed: {stdout} {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}
