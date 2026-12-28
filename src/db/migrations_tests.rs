//! Tests for migration timeout configuration and watchdog cancellation.

use std::time::Duration;

use diesel::result::Error as DieselError;
use rstest::rstest;
use tokio_util::sync::CancellationToken;

use super::{DEFAULT_MIGRATION_TIMEOUT, migration_timeout, run_with_migration_timeout};

#[rstest]
#[case(None, DEFAULT_MIGRATION_TIMEOUT)]
#[case(Some(0), DEFAULT_MIGRATION_TIMEOUT)]
#[case(Some(7), Duration::from_secs(7))]
fn migration_timeout_maps_configuration_to_duration(
    #[case] input: Option<u64>,
    #[case] expected: Duration,
) {
    assert_eq!(migration_timeout(input), expected);
}

#[tokio::test]
async fn migration_watchdog_allows_work_that_finishes_in_time() {
    let result =
        run_with_migration_timeout(Duration::from_secs(1), CancellationToken::new(), async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            Ok::<(), DieselError>(())
        })
        .await;

    let inner = result.expect("watchdog should not trip for completed work");
    assert_eq!(inner.expect("inner migration work should succeed"), ());
}

#[tokio::test]
async fn migration_watchdog_cancels_work_and_reports_the_applied_timeout() {
    let err =
        run_with_migration_timeout(Duration::from_millis(1), CancellationToken::new(), async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            Ok::<(), DieselError>(())
        })
        .await
        .expect_err("cancelled work should time out");

    let DieselError::SerializationError(inner) = err else {
        panic!("timeout should be wrapped as a serialization error");
    };

    assert_eq!(inner.to_string(), "migration execution exceeded 1ms");
}

#[cfg(feature = "sqlite")]
mod reporting {
    //! Use synchronous connections so scoped dispatch captures the worker.
    use anyhow::{Result, ensure};
    use diesel::{Connection, SqliteConnection, connection::SimpleConnection};
    use diesel_migrations::MigrationHarness;
    use tokio_util::sync::CancellationToken;

    use super::super::{MIGRATIONS, execute_migrations_sync};
    use crate::wireframe::test_helpers::tracing::RecordingSubscriber;

    #[test]
    fn backfill_reports_committed_counts_once() -> Result<()> {
        let mut conn = SqliteConnection::establish(":memory:")?;
        for _ in 0..7 {
            conn.run_next_migration(MIGRATIONS)
                .map_err(anyhow::Error::from_boxed)?;
        }
        conn.batch_execute(
            "INSERT INTO news_bundles (name) VALUES ('private');
            INSERT INTO news_categories (name) VALUES ('one'),('two');",
        )?;
        let capture = RecordingSubscriber::default();
        let token = CancellationToken::new();
        tracing::subscriber::with_default(capture.clone(), || {
            execute_migrations_sync(&mut conn, &token)?;
            execute_migrations_sync(&mut conn, &token)
        })?;
        let events = capture.take_events();
        let phases: Vec<_> = events
            .iter()
            .filter(|event| event.field("version") == Some("00000000000007"))
            .collect();
        let [start, end] = phases.as_slice() else {
            anyhow::bail!("unexpected events: {events:?}")
        };
        ensure!(
            start.field("phase") == Some("start") && end.field("phase") == Some("complete"),
            "incorrect phase order"
        );
        ensure!(
            start.field("started_at").is_some() && end.field("ended_at").is_some(),
            "missing timestamps"
        );
        ensure!(
            end.field("bundles") == Some("1") && end.field("categories") == Some("2"),
            "incorrect backfill counts"
        );
        ensure!(
            !format!("{events:?}").contains("private"),
            "row data leaked"
        );
        Ok(())
    }

    #[test]
    fn failed_step_has_no_completion_event() -> Result<()> {
        let mut conn = SqliteConnection::establish(":memory:")?;
        conn.batch_execute("CREATE TABLE users (id INTEGER PRIMARY KEY)")?;
        let capture = RecordingSubscriber::default();
        let result = tracing::subscriber::with_default(capture.clone(), || {
            execute_migrations_sync(&mut conn, &CancellationToken::new())
        });
        ensure!(result.is_err(), "expected a schema collision");
        let events = capture.take_events();
        ensure!(
            events
                .iter()
                .any(|e| e.level() == tracing::Level::ERROR
                    && e.field("phase") == Some("apply_failed")),
            "missing failure event"
        );
        ensure!(
            !events.iter().any(|e| e.field("phase") == Some("complete")),
            "failed step reported completion"
        );
        ensure!(
            !format!("{events:?}").contains("already exists"),
            "raw database error leaked"
        );
        Ok(())
    }
}
