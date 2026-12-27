//! Regression and property tests for the `PostgreSQL` slot retry policy.

use std::{
    cell::{Cell, RefCell},
    future::ready,
    time::Duration,
};

use futures_util::FutureExt;
use proptest::prelude::*;
use rstest::rstest;

use super::{
    SLOT_CONTENTION_ATTEMPTS,
    retry_slot_contention,
    start_cluster_async_retrying_slot_contention,
};
use crate::postgres::test_errors::NestedError;

/// Verify nested slot errors respect the attempt limit and increasing delays.
#[rstest]
#[case(2, true, 3, vec![25, 50])]
#[case(SLOT_CONTENTION_ATTEMPTS, false, SLOT_CONTENTION_ATTEMPTS, vec![25, 50, 75, 100, 125, 150, 175])]
fn retries_nested_slot_errors_with_bounded_backoff(
    #[case] failures: u32,
    #[case] succeeds: bool,
    #[case] expected_attempts: u32,
    #[case] expected_delays_ms: Vec<u64>,
) {
    let attempts = Cell::new(0);
    let delays = RefCell::new(Vec::new());
    let result = retry_slot_contention(
        || Ok(crate::postgres::embedded::test_config()),
        |_| {
            attempts.set(attempts.get() + 1);
            ready(if attempts.get() <= failures {
                Err(NestedError::new(
                    "slot lock /test is already held: exhaustion source marker",
                ))
            } else {
                Ok(())
            })
        },
        |delay| {
            delays.borrow_mut().push(delay);
            ready(())
        },
    )
    .now_or_never()
    .expect("ready callbacks never suspend");
    assert_eq!(
        result.is_ok(),
        succeeds,
        "retries nested slot errors with bounded backoff: result.is_ok()"
    );
    if !succeeds {
        assert!(
            result
                .expect_err("retry exhaustion")
                .to_string()
                .contains("exhaustion source marker"),
            "retries nested slot errors with bounded backoff"
        );
    }
    assert_eq!(
        attempts.get(),
        expected_attempts,
        "retries nested slot errors with bounded backoff: attempts.get()"
    );
    assert_eq!(
        *delays.borrow(),
        expected_delays_ms
            .into_iter()
            .map(Duration::from_millis)
            .collect::<Vec<_>>(),
        "retries nested slot errors with bounded backoff"
    );
}

/// Verify a different terminal error keeps its source after contention retries.
#[test]
fn unrelated_terminal_failure_preserves_source_after_retries() {
    let attempts = Cell::new(0);
    let delays = RefCell::new(Vec::new());
    let result = retry_slot_contention(
        || Ok(crate::postgres::embedded::test_config()),
        |_| {
            attempts.set(attempts.get() + 1);
            let cause = if attempts.get() <= 2 {
                "slot lock /test is already held"
            } else {
                "unrelated terminal source marker"
            };
            ready(Err::<(), _>(NestedError::new(cause)))
        },
        |delay| {
            delays.borrow_mut().push(delay);
            ready(())
        },
    )
    .now_or_never()
    .expect("ready callbacks never suspend");
    assert!(
        result
            .expect_err("terminal failure")
            .to_string()
            .contains("unrelated terminal source marker"),
        "unrelated terminal failure preserves source after retries"
    );
    assert_eq!(
        attempts.get(),
        3,
        "unrelated terminal failure preserves source after retries: attempts.get()"
    );
    assert_eq!(
        *delays.borrow(),
        vec![Duration::from_millis(25), Duration::from_millis(50)],
        "unrelated terminal failure preserves source after retries"
    );
}

/// Verify async retry yields while recovering from nested contention.
#[tokio::test]
async fn asynchronous_retry_yields_and_recovers_from_nested_slot_error() {
    let attempts = Cell::new(0);
    let delays = RefCell::new(Vec::new());
    let result = start_cluster_async_retrying_slot_contention(
        || Ok(crate::postgres::embedded::test_config()),
        |_| {
            attempts.set(attempts.get() + 1);
            ready(if attempts.get() == 1 {
                Err(NestedError::new("slot lock /test is already held"))
            } else {
                Ok(())
            })
        },
        |delay| {
            delays.borrow_mut().push(delay);
            tokio::task::yield_now()
        },
    )
    .await;
    assert!(
        result.is_ok(),
        "asynchronous retry yields and recovers from nested slot error: expected result.is_ok()"
    );
    assert_eq!(
        attempts.get(),
        2,
        "asynchronous retry yields and recovers from nested slot error: attempts.get()"
    );
    assert_eq!(
        *delays.borrow(),
        vec![Duration::from_millis(25)],
        "asynchronous retry yields and recovers from nested slot error"
    );
}

/// Verify the async adapter preserves a terminal cause after a yielded retry.
#[tokio::test]
async fn asynchronous_retry_reports_nested_terminal_cause() {
    let attempts = Cell::new(0);
    let delays = RefCell::new(Vec::new());
    let result = start_cluster_async_retrying_slot_contention(
        || Ok(crate::postgres::embedded::test_config()),
        |_| {
            attempts.set(attempts.get() + 1);
            let cause = if attempts.get() == 1 {
                "slot lock /test is already held"
            } else {
                "async terminal source marker"
            };
            ready(Err::<(), _>(NestedError::new(cause)))
        },
        |delay| {
            delays.borrow_mut().push(delay);
            tokio::task::yield_now()
        },
    )
    .await;
    assert!(
        result
            .expect_err("terminal failure")
            .to_string()
            .contains("async terminal source marker"),
        "asynchronous retry reports nested terminal cause"
    );
    assert_eq!(
        attempts.get(),
        2,
        "asynchronous retry reports nested terminal cause: attempts.get()"
    );
    assert_eq!(
        *delays.borrow(),
        vec![Duration::from_millis(25)],
        "asynchronous retry reports nested terminal cause"
    );
}

proptest! {
    /// Check retry limits, delays and outcomes across mixed error sequences.
    #[test]
    fn retry_policy_stops_at_first_terminal_event(failures in 0_u32..16, unrelated_at in 0_u32..16) {
        let attempts = Cell::new(0_u32);
        let delays = RefCell::new(Vec::new());
        let result = retry_slot_contention(|| Ok(crate::postgres::embedded::test_config()), |_| {
                let index = attempts.get();
                attempts.set(index + 1);
                ready(if index == unrelated_at {
                    Err(NestedError::new("unrelated startup failure"))
                } else if index < failures {
                    Err(NestedError::new("slot lock /test is already held"))
                } else {
                    Ok(())
                })
            },
            |delay| { delays.borrow_mut().push(delay); ready(()) },
        ).now_or_never().expect("ready callbacks never suspend");
        let terminal_index = failures.min(unrelated_at).min(SLOT_CONTENTION_ATTEMPTS - 1);
        let expected_attempts = terminal_index + 1;
        let expected_success = failures < SLOT_CONTENTION_ATTEMPTS && failures < unrelated_at;
        let expected_delays = (1..expected_attempts).map(|n| Duration::from_millis(u64::from(n) * 25)).collect::<Vec<_>>();
        prop_assert_eq!(attempts.get(), expected_attempts);
        prop_assert_eq!(result.is_ok(), expected_success);
        prop_assert_eq!(&*delays.borrow(), &expected_delays);
    }
}

/// Observe retry decisions independently of the metrics recorder.
#[test]
fn observed_attempts_preserve_start_counts() {
    use super::{Attempt, run_attempts};

    let mut decisions = Vec::new();
    let starts = Cell::new(0);
    let result = run_attempts(
        || Ok(super::test_config()),
        |_| {
            starts.set(starts.get() + 1);
            ready(if starts.get() == 1 {
                Err(NestedError::new("slot lock /test is already held"))
            } else {
                Ok(())
            })
        },
        |_| ready(()),
        |decision| decisions.push(decision),
    )
    .now_or_never()
    .expect("ready callbacks must not suspend");
    result.expect("second attempt should succeed");
    assert_eq!(
        decisions,
        [
            Attempt::Retry(1, Duration::from_millis(25)),
            Attempt::Success(2)
        ],
        "observer should receive one retry and one terminal outcome"
    );
}
