//! Record only embedded names, timestamps, outcome categories and row counts.
//! The returned error retains the full source chain for the caller.

use diesel::{Connection, RunQueryDsl, migration::Migration, result::QueryResult};
use diesel_migrations::MigrationHarness;
use tracing::{error, info};

use super::{super::connection::Backend, wrap_harness_error};

#[cfg(feature = "sqlite")]
pub(super) type SyncConnection = diesel::sqlite::SqliteConnection;
#[cfg(feature = "postgres")]
pub(super) type SyncConnection = diesel::pg::PgConnection;

/// Both alignment scripts touch every bundle and category. Keep the table
/// locks until the counts are collected so concurrent inserts cannot inflate
/// the result. Diesel runs the embedded migration in a nested savepoint.
fn align_news(conn: &mut SyncConnection, step: &dyn Migration<Backend>) -> QueryResult<(i64, i64)> {
    use diesel::QueryDsl;

    use crate::schema::{news_bundles, news_categories};
    conn.transaction(|inner| {
        inner.run_migration(step).map_err(wrap_harness_error)?;
        let bundles = news_bundles::table.count().get_result(inner)?;
        let categories = news_categories::table.count().get_result(inner)?;
        Ok((bundles, categories))
    })
}

/// Report completion only after the migration and its ledger entry commit.
pub(super) fn apply(conn: &mut SyncConnection, step: &dyn Migration<Backend>) -> QueryResult<()> {
    let name = step.name();
    let version = name.version();
    let started_at = chrono::Utc::now().timestamp_millis();
    info!(target:"mxd::migration",%name,%version,started_at,phase="start","applying migration");
    let result = if version == diesel::migration::MigrationVersion::from("00000000000007") {
        align_news(conn, step).map(Some)
    } else {
        conn.run_migration(step)
            .map(|_| None)
            .map_err(wrap_harness_error)
    };
    let ended_at = chrono::Utc::now().timestamp_millis();
    match result {
        Ok(Some((bundles, categories))) => {
            info!(target:"mxd::migration",%name,%version,started_at,ended_at,
            phase="complete",bundles,categories,"news backfill committed");
        }
        Ok(None) => info!(target:"mxd::migration",%name,%version,started_at,ended_at,
            phase="complete","migration committed"),
        Err(error) => {
            error!(target:"mxd::migration",%name,%version,started_at,ended_at,
                phase="apply_failed","migration failed");
            return Err(error);
        }
    }
    Ok(())
}
