//! Record embedded bootstrap outcomes independently of the retry policy.

use std::{
    error::Error as StdError,
    future::Future,
    time::{Duration, Instant},
};

use pgtestkit::TestBootstrapConfig;

use super::{Attempt, EmbeddedPgError, SLOT_CONTENTION_ATTEMPTS, run_attempts};

/// Retry a whole bootstrap after a lost slot race, using the caller's wait.
/// For example, one lost slot followed by success starts twice and waits once.
#[tracing::instrument(skip_all, fields(operation = "cluster_start"))]
pub(in crate::postgres) async fn retry_slot_contention<T, E, Start, StartFuture, Wait, WaitFuture>(
    prepare: impl Fn() -> Result<TestBootstrapConfig, EmbeddedPgError>,
    start: Start,
    wait: Wait,
) -> Result<T, EmbeddedPgError>
where
    E: StdError,
    Start: FnMut(TestBootstrapConfig) -> StartFuture,
    StartFuture: Future<Output = Result<T, E>>,
    Wait: FnMut(Duration) -> WaitFuture,
    WaitFuture: Future<Output = ()>,
{
    let started = Instant::now();
    run_attempts(prepare, start, wait, |event| match event {
        Attempt::Success(attempt) => record_success(started, attempt),
        Attempt::Retry(attempt, delay) => record_retry(attempt, delay),
        Attempt::Failed { starts, exhausted } => record_failure(started, starts, exhausted),
    })
    .await
}

/// Account for initial direct provisioning failures before retry timing starts.
pub(super) fn direct_provision<T, E>(provision: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
    let started = Instant::now();
    provision().inspect_err(|_| record_failure(started, 0, false))
}

/// Keep completion telemetry outside retry decisions.
fn record_success(started: Instant, attempt: u32) {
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
fn record_retry(attempt: u32, delay: Duration) {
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
fn record_failure(started: Instant, attempt: u32, contention: bool) {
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

/// Record successful selection of the upstream shared cluster.
pub(in crate::postgres) fn record_primary() {
    tracing::debug!(
        source = "primary",
        outcome = "success",
        "shared cluster selected"
    );
}

/// Count selections before waiting for a potentially slow initializer.
pub(in crate::postgres) fn record_selection() {
    metrics::counter!("mxd_test_postgres_fallback_selected_total").increment(1);
}

/// Distinguish a cached result from a new fallback initialization.
pub(in crate::postgres) fn record_fallback(success: bool, initialized: bool) {
    let outcome = if success { "success" } else { "failure" };
    let cache_state = if initialized { "initialized" } else { "reused" };
    metrics::counter!("mxd_test_postgres_fallback_cache_total", "outcome" => outcome, "state" => cache_state).increment(1);
    tracing::warn!(
        source = "fallback",
        error_category = "slot_contention",
        cache_state,
        outcome,
        "shared cluster fallback selected"
    );
}

#[cfg(test)]
mod tests {
    //! Exercise retry measurements through the policy with a thread-local recorder.

    use std::{
        cell::Cell,
        future::ready,
        sync::{
            Arc,
            atomic::{AtomicU64, Ordering},
        },
    };

    use futures_util::FutureExt;
    use metrics::{
        Counter,
        Gauge,
        Histogram,
        HistogramFn,
        Key,
        KeyName,
        Metadata,
        Recorder,
        SharedString,
        Unit,
    };
    use rstest::rstest;

    use super::super::{
        EmbeddedPgError,
        SLOT_CONTENTION_ATTEMPTS,
        retry_slot_contention,
        test_config,
    };
    use crate::postgres::test_errors::NestedError;

    #[derive(Default)]
    struct Samples(AtomicU64);

    impl HistogramFn for Samples {
        fn record(&self, value: f64) {
            assert!(
                value.is_finite() && value >= 0.0,
                "invalid duration: {value}"
            );
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    #[derive(Default)]
    struct BootstrapRecorder {
        selection: Arc<AtomicU64>,
        expected_cache: Option<Key>,
        cache: Arc<AtomicU64>,
        retries: Arc<AtomicU64>,
        exhausted: Arc<AtomicU64>,
        durations: Arc<Samples>,
    }

    impl Recorder for BootstrapRecorder {
        fn describe_counter(&self, _: KeyName, _: Option<Unit>, _: SharedString) {}
        fn describe_gauge(&self, _: KeyName, _: Option<Unit>, _: SharedString) {}
        fn describe_histogram(&self, _: KeyName, _: Option<Unit>, _: SharedString) {}

        fn register_counter(&self, key: &Key, _: &Metadata<'_>) -> Counter {
            if self.expected_cache.as_ref() == Some(key) {
                return Counter::from_arc(Arc::clone(&self.cache));
            }
            match key.name() {
                "mxd_test_postgres_fallback_selected_total" => {
                    Counter::from_arc(Arc::clone(&self.selection))
                }
                "mxd_test_postgres_retry_attempts_total" => {
                    Counter::from_arc(Arc::clone(&self.retries))
                }
                "mxd_test_postgres_retry_exhausted_total" => {
                    Counter::from_arc(Arc::clone(&self.exhausted))
                }
                _ => Counter::noop(),
            }
        }

        fn register_gauge(&self, _: &Key, _: &Metadata<'_>) -> Gauge { Gauge::noop() }

        fn register_histogram(&self, key: &Key, _: &Metadata<'_>) -> Histogram {
            if key.name() == "mxd_test_postgres_bootstrap_seconds" {
                Histogram::from_arc(Arc::clone(&self.durations))
            } else {
                Histogram::noop()
            }
        }
    }

    #[rstest]
    #[case(true, true, "success", "initialized")]
    #[case(false, true, "failure", "initialized")]
    #[case(true, false, "success", "reused")]
    #[case(false, false, "failure", "reused")]
    fn selection_and_cache_metrics_distinguish_each_outcome(
        #[case] success: bool,
        #[case] initialized: bool,
        #[case] outcome: &'static str,
        #[case] state: &'static str,
    ) {
        let expected = Key::from_parts(
            "mxd_test_postgres_fallback_cache_total",
            vec![
                metrics::Label::new("outcome", outcome),
                metrics::Label::new("state", state),
            ],
        );
        let recorder = BootstrapRecorder {
            expected_cache: Some(expected),
            ..BootstrapRecorder::default()
        };
        metrics::with_local_recorder(&recorder, || {
            super::record_selection();
            assert_eq!(
                recorder.selection.load(Ordering::Relaxed),
                1,
                "expected one selection"
            );
            super::record_fallback(success, initialized);
        });
        assert_eq!(
            recorder.cache.load(Ordering::Relaxed),
            1,
            "expected one {outcome}/{state} observation"
        );
    }

    #[rstest]
    #[case(Ok(()), 0)]
    #[case(Err("invalid worker"), 1)]
    fn only_failed_provisioning_records_a_terminal_sample(
        #[case] outcome: Result<(), &str>,
        #[case] samples: u64,
    ) {
        let recorder = BootstrapRecorder::default();
        let result =
            metrics::with_local_recorder(&recorder, || super::direct_provision(|| outcome));
        assert_eq!(result, outcome, "provisioning must preserve its result");
        assert_eq!(
            recorder.durations.0.load(Ordering::Relaxed),
            samples,
            "wrong initial sample count"
        );
        assert_eq!(
            recorder.exhausted.load(Ordering::Relaxed),
            0,
            "provisioning cannot exhaust retries"
        );
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Scenario {
        Success,
        Retry,
        Exhaustion,
        Terminal,
        Preparation,
    }

    #[rstest]
    #[case(Scenario::Success, 0, 0)]
    #[case(Scenario::Retry, 1, 0)]
    #[case(Scenario::Exhaustion, SLOT_CONTENTION_ATTEMPTS - 1, 1)]
    #[case(Scenario::Terminal, 0, 0)]
    #[case(Scenario::Preparation, 1, 0)]
    fn records_one_terminal_sample(
        #[case] scenario: Scenario,
        #[case] retries: u32,
        #[case] exhausted: u64,
    ) {
        let recorder = BootstrapRecorder::default();
        let starts = Cell::new(0);
        let prepare = || {
            if scenario == Scenario::Preparation && starts.get() == 1 {
                Err(EmbeddedPgError::BootstrapFailed(
                    "preparation rejected".into(),
                ))
            } else {
                Ok(test_config())
            }
        };
        let start = |_| {
            starts.set(starts.get() + 1);
            ready(match scenario {
                Scenario::Success => Ok(()),
                Scenario::Retry if starts.get() == 2 => Ok(()),
                Scenario::Terminal => Err(NestedError::new("unrelated failure")),
                _ => Err(NestedError::new("slot lock /test is already held")),
            })
        };
        let result = metrics::with_local_recorder(&recorder, || {
            retry_slot_contention(prepare, start, |_| ready(()))
                .now_or_never()
                .expect("ready callbacks must not suspend")
        });
        assert_eq!(
            result.is_ok(),
            matches!(scenario, Scenario::Success | Scenario::Retry),
            "unexpected result for {scenario:?}"
        );
        if scenario == Scenario::Preparation {
            assert_eq!(
                starts.get(),
                1,
                "failed preparation must prevent the next start"
            );
        }
        assert_eq!(
            recorder.durations.0.load(Ordering::Relaxed),
            1,
            "missing or repeated duration for {scenario:?}"
        );
        assert_eq!(
            recorder.retries.load(Ordering::Relaxed),
            u64::from(retries),
            "wrong retry count for {scenario:?}"
        );
        assert_eq!(
            recorder.exhausted.load(Ordering::Relaxed),
            exhausted,
            "wrong exhaustion count for {scenario:?}"
        );
    }
}
