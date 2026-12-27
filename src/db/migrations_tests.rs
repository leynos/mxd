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

#[tokio::test]
async fn watchdog_allows_current_step_to_finish_and_blocks_the_next() {
    let token = CancellationToken::new();
    let mut finished = false;
    let mut started_next = false;
    let outcome = run_with_migration_timeout(Duration::ZERO, token.clone(), async {
        super::ensure_migrations_not_cancelled(&token)?;
        // The first step cannot finish before cancellation. The watchdog
        // must poll it again during grace to observe its completion.
        token.cancelled().await;
        finished = true;
        super::ensure_migrations_not_cancelled(&token)?;
        started_next = true;
        Ok::<(), DieselError>(())
    })
    .await;
    assert!(
        matches!(outcome, Err(DieselError::SerializationError(_))),
        "timeout must win even if the worker completes"
    );
    assert!(finished, "the in-flight step must be polled through grace");
    assert!(
        !started_next,
        "the next step must not start after cancellation"
    );
}
