//! Backend feature audits: prove the linked database provides what the code uses.
//!
//! The audits run once, at process start-up and before `create-user` writes
//! anything, so a library that lacks a required capability fails the command
//! rather than the first query that happens to need it. Each audit is
//! read-only: it executes fixed probes and returns an error naming the first
//! capability that failed, leaving the caller to decide how to report it.
//!
//! The [`audit_sqlite_features`] audit enforces three things against the
//! library the binary actually links, not whichever `sqlite3` shell is
//! installed:
//!
//! - the library is at least [`MINIMUM_SQLITE_VERSION`] (3.35.0), because the `sqlite` Cargo
//!   feature enables Diesel's `returning_clauses_for_sqlite_3_35`, which emits `RETURNING` clauses
//!   that older libraries reject at run time;
//! - the `JSON1` extension's `json_each` table-valued function runs and returns the rows the path
//!   resolver will consume, rather than merely existing;
//! - recursive common table expressions evaluate to the expected rows, which is what the file-node
//!   path traversal depends on.
//!
//! The [`audit_postgres_features`] audit covers the `PostgreSQL` backend. Only
//! the legacy server runs it, and only in a build compiled without the
//! `sqlite` feature.
//!
//! The `SQLite` entry point is called from three places, each of which owns a
//! different failure boundary: `src/server/admin.rs` before `create-user` writes
//! anything, `src/server/legacy/mod.rs` at start-up, and
//! `src/server/wireframe/mod.rs` after the pool is established and before the
//! listener binds. All three reach it through the re-export at `src/db/mod.rs`,
//! as does the `PostgreSQL` entry point.
//!
//! Reporting is a boundary responsibility, not an audit one. The audit returns
//! [`SqliteAuditError`], which carries the failing capability as data; each
//! boundary emits the structured warning and attaches its own context. Keeping
//! the event out of this module is what lets the audit be tested for silence:
//! an audit that logged on its own would make a boundary's event impossible to
//! attribute, and a test that only checked the returned error could not tell
//! the two apart.
//!
//! Probe text and its expected rows live in the private `probes` submodule,
//! which keeps a query and the answer it must produce next to each other.
//! Testing this module needs a way to fail an audit on demand, which the pure
//! probes cannot provide; `src/db/mod.rs` therefore re-exports the test-only
//! `fail_next_audit` from `test_seam`, so an entry point above the audit can
//! inject a failure without widening the audit's surface.
//!
//! The probes are pure expressions that read no table, so no database state
//! can make them fail on demand. The test-only `test_seam` module exists for
//! that reason: without it the failure path could not be exercised at all, and
//! a regression reducing an audit to a no-op would leave every test passing.

#[cfg(any(feature = "postgres", feature = "sqlite"))]
use diesel::QueryableByName;
#[cfg(feature = "sqlite")]
use diesel::result::Error as DieselError;
#[cfg(feature = "postgres")]
use diesel::result::QueryResult;
use diesel_async::RunQueryDsl;
#[cfg(feature = "sqlite")]
use tracing::instrument;

#[cfg(feature = "sqlite")]
use super::connection::DbConnection;

#[cfg(feature = "sqlite")]
mod error;
#[cfg(feature = "sqlite")]
mod probes;

#[cfg(feature = "sqlite")]
pub use self::error::SqliteAuditError;
#[cfg(feature = "sqlite")]
use self::error::{Capability, probe_failure};
#[cfg(all(test, feature = "sqlite"))]
pub(crate) use self::error::{Capability as TestCapability, probe_failure_for_tests};

// The seam exists for unit tests and for integration tests, which run the real
// binary and so need a channel that crosses a process boundary. `test-support`
// is what makes that channel exist; neither shipped release binary enables it,
// so production builds contain neither the module nor its call site.
#[cfg(all(any(test, feature = "test-support"), feature = "sqlite"))]
pub(crate) mod test_seam;

/// Minimum `SQLite` version the application requires.
///
/// The floor exists because the `sqlite` Cargo feature enables Diesel's
/// `returning_clauses_for_sqlite_3_35`, which emits `RETURNING` clauses that
/// older libraries reject at run time.
#[cfg(feature = "sqlite")]
const MINIMUM_SQLITE_VERSION: (u32, u32, u32) = (3, 35, 0);

/// Verify that `SQLite` supports features required by the application.
///
/// The audit runs three checks, in order:
///
/// 1. The linked library reports a version at or above 3.35.0.
/// 2. The JSON1 `json_each` function returns the expected rows.
/// 3. A recursive common table expression returns the expected rows.
///
/// Each check runs a query and inspects its result, so that a library which
/// accepts the syntax but computes the wrong answer is still rejected.
///
/// The audit emits no events. Reporting is the caller's job: each entry-point
/// boundary turns the returned error into a structured warning and its own
/// context, so an operator sees one event per failed start-up rather than one
/// from each layer. [`SqliteAuditError::capability_label`] supplies the
/// bounded label for that event.
///
/// # Errors
/// Returns [`SqliteAuditError`] if any capability is missing, if a probe query
/// fails, or if a probe returns rows other than the expected ones. The error's
/// display text names the capability at fault, and
/// [`SqliteAuditError::capability_label`] names it as a telemetry field.
///
/// # Examples
///
/// A caller reports the failure without inspecting its message:
///
/// ```ignore
/// if let Err(error) = audit_sqlite_features(&mut conn).await {
///     tracing::warn!(
///         capability = error.capability_label(),
///         %error,
///         "SQLite capability audit failed"
///     );
///     return Err(error.into());
/// }
/// ```
#[cfg(feature = "sqlite")]
#[must_use = "handle the result"]
pub async fn audit_sqlite_features(conn: &mut DbConnection) -> Result<(), SqliteAuditError> {
    run_sqlite_probes(conn).await
}

/// Run the three probes in order, stopping at the first failure.
///
/// Each failing step is labelled with the capability it proves, so the caller
/// can report that label without re-deriving it from error text.
/// `probe_failure` is the only place that knows which probe ran, and attaching
/// the label there keeps that knowledge local rather than re-parsed downstream.
///
/// # Errors
///
/// Returns the first failing [`Capability`] and its driver error, and does not
/// run the remaining probes. A version below the documented floor or an
/// unparsable version string fails the version probe; a query the linked
/// library cannot execute fails that query's probe; and rows that differ from
/// the expected constant fail the corresponding row validator.
#[cfg(feature = "sqlite")]
async fn run_sqlite_probes(conn: &mut DbConnection) -> Result<(), SqliteAuditError> {
    // Read before the first `await`: the thread-local half of the seam belongs
    // to the installing thread, and everything below this point may resume on a
    // blocking-pool thread.
    #[cfg(any(test, feature = "test-support"))]
    if let Some(failure) = test_seam::injected_failure() {
        return Err(failure);
    }

    fetch_sqlite_version(conn)
        .await
        .and_then(|version| ensure_supported_sqlite_version(&version))
        .map_err(|error| SqliteAuditError::new(Capability::Version, error))?;

    probes::fetch_json_each_rows(conn)
        .await
        .and_then(|rows| validate_json_each_rows(&rows))
        .map_err(|error| SqliteAuditError::new(Capability::Json1JsonEach, error))?;

    probes::fetch_recursive_cte_rows(conn)
        .await
        .and_then(|rows| validate_recursive_cte_rows(&rows))
        .map_err(|error| SqliteAuditError::new(Capability::RecursiveCte, error))
}

/// Read the version string reported by the linked `SQLite` library.
///
/// The span names the storage boundary this crosses, so a slow or failing
/// audit is visible in a trace alongside the rest of the database work rather
/// than only as an error after the fact.
#[cfg(feature = "sqlite")]
async fn fetch_sqlite_version(conn: &mut DbConnection) -> Result<String, DieselError> {
    // Read before the query is awaited, and before any `.await` at all, so the
    // thread-local override stays on the thread that installed it. A result
    // injection is only ever installed in-process, so `cfg(test)` is the whole
    // predicate; the environment channel carries aborts, not results.
    #[cfg(test)]
    if let Some(version) = test_seam::injected_sqlite_version() {
        return Ok(version);
    }

    traced_sqlite_version(conn).await
}

/// The audited half of [`fetch_sqlite_version`], behind a span.
///
/// The span is on this helper rather than the caller because `#[instrument]`
/// expands to statements before the body, and the caller declares its row type
/// inside the body; `clippy::items_after_statements` rejects that ordering.
/// Splitting keeps both rules satisfied without an allowance.
#[cfg(feature = "sqlite")]
#[instrument(
    name = "sqlite_capability_audit.version",
    skip_all,
    fields(capability = "version")
)]
async fn traced_sqlite_version(conn: &mut DbConnection) -> Result<String, DieselError> {
    use diesel::{sql_query, sql_types::Text};

    #[derive(QueryableByName)]
    struct SqliteVersion {
        #[diesel(sql_type = Text)]
        version: String,
    }

    sql_query("SELECT sqlite_version() AS version")
        .get_result::<SqliteVersion>(conn)
        .await
        .map(|row| row.version)
        .map_err(|error| probe_failure(Capability::Version, &error.to_string()))
}

/// Parse and range-check the version string reported by `sqlite_version()`.
///
/// Accepts a leading `major.minor.patch` triple and ignores any trailing text.
/// `sqlite_version()` returns the bare triple, so trailing text should not
/// occur; the tolerance is defensive, so that a library whose version string
/// carries an unexpected suffix is still recognized rather than rejected as
/// unparsable. Returns the "unable to parse" error when no such prefix is
/// present, so that an unrecognized library is never mistaken for a supported
/// one.
#[cfg(feature = "sqlite")]
fn ensure_supported_sqlite_version(raw: &str) -> Result<(u32, u32, u32), DieselError> {
    let parsed = parse_version_triple(raw).ok_or_else(|| {
        DieselError::QueryBuilderError(Box::new(std::io::Error::other(format!(
            "unable to parse sqlite version: {raw}"
        ))))
    })?;

    if parsed < MINIMUM_SQLITE_VERSION {
        let (major, minor, patch) = parsed;
        return Err(DieselError::QueryBuilderError(Box::new(
            std::io::Error::other(format!(
                "sqlite version {major}.{minor}.{patch} is not supported (require >= 3.35.0)"
            )),
        )));
    }

    Ok(parsed)
}

/// Extract the leading `major.minor.patch` triple from a version string.
#[cfg(feature = "sqlite")]
fn parse_version_triple(raw: &str) -> Option<(u32, u32, u32)> {
    let mut fields = raw.split_whitespace().next()?.split('.');
    let major: u32 = fields.next()?.parse().ok()?;
    let minor: u32 = fields.next()?.parse().ok()?;
    let patch: u32 = fields.next()?.parse().ok()?;
    Some((major, minor, patch))
}

/// Whether the JSON1 probe rows match the expected constant exactly, in order.
#[cfg(feature = "sqlite")]
fn json_each_rows_match(rows: &[(i32, String)]) -> bool {
    rows.len() == probes::EXPECTED_JSON_EACH_ROWS.len()
        && rows.iter().zip(probes::EXPECTED_JSON_EACH_ROWS.iter()).all(
            |((key, value), (expected_key, expected_value))| {
                key == expected_key && value == expected_value
            },
        )
}

/// Describe a row mismatch without disclosing the rows.
///
/// The detail is copied into the returned error, which a boundary writes to
/// whatever sink its subscriber uses. The expected output is a compile-time
/// constant in this module and safe to name; the rows actually read from the
/// database are not, so only their count is reported and the contents are
/// described rather than reproduced.
#[cfg(feature = "sqlite")]
fn row_mismatch_detail(observed: usize, expected: usize) -> String {
    if observed == expected {
        return "row contents did not match the expected constant".to_owned();
    }

    format!("expected {expected} rows, observed {observed}")
}

/// Check that the JSON1 probe returned exactly the expected rows, in order.
#[cfg(feature = "sqlite")]
fn validate_json_each_rows(rows: &[(i32, String)]) -> Result<(), DieselError> {
    if json_each_rows_match(rows) {
        return Ok(());
    }

    let detail = row_mismatch_detail(rows.len(), probes::EXPECTED_JSON_EACH_ROWS.len());
    Err(probe_failure(Capability::Json1JsonEach, &detail))
}

/// Check that the recursive CTE probe returned exactly the expected rows.
#[cfg(feature = "sqlite")]
fn validate_recursive_cte_rows(rows: &[i32]) -> Result<(), DieselError> {
    if rows == probes::EXPECTED_RECURSIVE_CTE_ROWS {
        return Ok(());
    }

    let detail = row_mismatch_detail(rows.len(), probes::EXPECTED_RECURSIVE_CTE_ROWS.len());
    Err(probe_failure(Capability::RecursiveCte, &detail))
}

/// Verify that the Postgres server meets application requirements.
///
/// Checks that the connected `PostgreSQL` server version is at least 14.
/// Executes a version query and parses the result, returning an error if the version is unsupported
/// or cannot be determined.
///
/// # Returns
///
/// - `Ok(())` if the server version is 14 or higher.
/// - An error if the version is below 14 or cannot be parsed.
///
/// # Examples
///
/// ```
/// # use mxd::db::audit_postgres_features;
/// # async fn check(conn: &mut diesel_async::AsyncPgConnection) {
/// let result = audit_postgres_features(conn).await;
/// assert!(result.is_ok());
/// # }
/// ```
///
/// # Errors
/// Returns any error produced by the version query or if the version string cannot be parsed.
#[cfg(feature = "postgres")]
#[must_use = "handle the result"]
pub async fn audit_postgres_features(
    conn: &mut diesel_async::AsyncPgConnection,
) -> QueryResult<()> {
    use diesel::{result::Error as DieselError, sql_query, sql_types::Text};

    #[derive(QueryableByName)]
    struct PgVersion {
        #[diesel(sql_type = Text)]
        version: String,
    }

    let row: PgVersion = sql_query("SELECT version()").get_result(conn).await?;

    let major = row
        .version
        .split_whitespace()
        .nth(1)
        .and_then(|v| v.split('.').next())
        .and_then(|v| v.parse::<u32>().ok())
        .ok_or_else(|| {
            DieselError::QueryBuilderError(Box::new(std::io::Error::other(format!(
                "unable to parse postgres version: {}",
                row.version
            ))))
        })?;

    if major < 14 {
        return Err(DieselError::QueryBuilderError(Box::new(
            std::io::Error::other(format!(
                "postgres version {major} is not supported (require >= 14)"
            )),
        )));
    }

    Ok(())
}

// `clippy` decides whether a module counts as test code by looking for a
// literal `#[cfg(test)]` attribute; the combined form hides the test modules
// from that check, so `allow-expect-in-tests` stops applying to them. Keep the
// predicate in two attributes so `clippy.toml` can still tell these are tests.
#[cfg(test)]
#[cfg(feature = "sqlite")]
mod tests;

#[cfg(test)]
#[cfg(feature = "sqlite")]
mod version_tests;
