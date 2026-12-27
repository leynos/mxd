//! Decide when to retry a direct `PostgreSQL` start after slot contention.
//!
//! The embedded start helpers supply worker verification, launch and backoff.
//! The observer in `retry_telemetry.rs` translates decisions into measurements.

use std::{error::Error as StdError, future::Future, time::Duration};

use pgtestkit::TestBootstrapConfig;

use super::{
    EmbeddedPgError,
    SLOT_CONTENTION_ATTEMPTS,
    SLOT_CONTENTION_BACKOFF,
    describe_error_chain,
    is_slot_contention,
};

/// Decides what a failed cluster start means.
///
/// `Ok` carries how long to wait before the next attempt, so a lost slot race
/// costs another bootstrap. `Err` carries the failure to report, either
/// because the attempt budget is spent or because the failure is something
/// other than the lost slot race.
/// For example, the first lost slot gets a 25 ms delay; an unrelated error
/// is returned immediately.
fn slot_contention_retry(attempt: u32, error: &impl StdError) -> Result<Duration, EmbeddedPgError> {
    if attempt < SLOT_CONTENTION_ATTEMPTS && is_slot_contention(error) {
        Ok(SLOT_CONTENTION_BACKOFF * attempt)
    } else {
        Err(EmbeddedPgError::BootstrapFailed(format!(
            "bootstrapping embedded PostgreSQL: {}",
            describe_error_chain(error)
        )))
    }
}

/// Policy outcomes carry no recording or timing dependencies.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Attempt {
    /// The cluster became ready and its startup count is recorded.
    Success(u32),
    /// Retry after the supplied delay following a recoverable failure.
    Retry(u32, Duration),
    /// Stop after the recorded starts, marking whether retry budget ended.
    Failed {
        /// Number of cluster launches attempted before stopping.
        starts: u32,
        /// Whether another recoverable failure consumed the last retry.
        exhausted: bool,
    },
}

/// Verify before each start and report decisions to the supplied observer.
pub(super) async fn run_attempts<T, E, Start, StartFuture, Wait, WaitFuture>(
    prepare: impl Fn() -> Result<TestBootstrapConfig, EmbeddedPgError>,
    mut start: Start,
    mut wait: Wait,
    mut observe: impl FnMut(Attempt),
) -> Result<T, EmbeddedPgError>
where
    E: StdError,
    Start: FnMut(TestBootstrapConfig) -> StartFuture,
    StartFuture: Future<Output = Result<T, E>>,
    Wait: FnMut(Duration) -> WaitFuture,
    WaitFuture: Future<Output = ()>,
{
    let mut attempt = 0;
    loop {
        // The selected binary can be replaced during backoff.
        let config = prepare().inspect_err(|_| {
            observe(Attempt::Failed {
                starts: attempt,
                exhausted: false,
            });
        })?;
        attempt += 1;
        match start(config).await {
            Ok(value) => {
                observe(Attempt::Success(attempt));
                return Ok(value);
            }
            Err(error) => match slot_contention_retry(attempt, &error) {
                Ok(delay) => {
                    observe(Attempt::Retry(attempt, delay));
                    wait(delay).await;
                }
                Err(failure) => {
                    observe(Attempt::Failed {
                        starts: attempt,
                        exhausted: is_slot_contention(&error),
                    });
                    return Err(failure);
                }
            },
        }
    }
}
