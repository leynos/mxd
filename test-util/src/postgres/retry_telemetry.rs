//! Record embedded bootstrap outcomes independently of the retry policy.

use std::time::{Duration, Instant};

use super::SLOT_CONTENTION_ATTEMPTS;

/// Keep completion telemetry outside retry decisions.
pub(super) fn record_success(started: Instant, attempt: u32) {
    metrics::histogram!("mxd_test_postgres_bootstrap_seconds")
        .record(started.elapsed().as_secs_f64());
    tracing::debug!(
        attempt,
        max_attempts = SLOT_CONTENTION_ATTEMPTS,
        outcome = "success",
        "embedded PostgreSQL bootstrap completed"
    );
}

/// Record a recoverable slot collision.
pub(super) fn record_retry(attempt: u32, delay: Duration) {
    metrics::counter!("mxd_test_postgres_retry_attempts_total").increment(1);
    tracing::warn!(
        attempt,
        max_attempts = SLOT_CONTENTION_ATTEMPTS,
        delay_seconds = delay.as_secs_f64(),
        error_category = "slot_contention",
        outcome = "retry",
        "retrying embedded PostgreSQL bootstrap"
    );
}

/// Record terminal latency and distinguish exhausted slot retries.
pub(super) fn record_failure(started: Instant, attempt: u32, contention: bool) {
    let category = if contention {
        "slot_contention"
    } else {
        "other"
    };
    if contention {
        metrics::counter!("mxd_test_postgres_retry_exhausted_total").increment(1);
    }
    metrics::histogram!("mxd_test_postgres_bootstrap_seconds")
        .record(started.elapsed().as_secs_f64());
    tracing::warn!(
        attempt,
        max_attempts = SLOT_CONTENTION_ATTEMPTS,
        error_category = category,
        outcome = "failure",
        "embedded PostgreSQL bootstrap failed; cause returned to caller"
    );
}
