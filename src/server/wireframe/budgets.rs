//! Unit tests for explicit Hotline memory budgets and assembly limits.

use std::{
    num::NonZeroUsize,
    time::{Duration, Instant},
};

use budget_support::*;
use rstest::{fixture, rstest};
use wireframe::message_assembler::{
    MessageAssemblyError,
    MessageAssemblyState,
    MessageSeriesError,
};

use super::*;

// Independent protocol oracle from docs/protocol.md (20-byte header plus
// 1 MiB payload) and Wireframe alpha2's documented 64-byte assembly entry
// charge. These literals intentionally avoid production constants so drift in
// the cap, entry charge or aggregate budgets makes the tests fail.
const ORACLE_HEADER_BYTES: usize = 20;
const ORACLE_LOGICAL_BYTES: usize = 1_048_576 + ORACLE_HEADER_BYTES;
const ORACLE_ENTRY_BYTES: usize = 64;
const ORACLE_AGGREGATE_BYTES: usize = ORACLE_LOGICAL_BYTES + ORACLE_ENTRY_BYTES;

#[fixture]
fn configured_state() -> MessageAssemblyState {
    let budgets = explicit_memory_budgets();
    let config = explicit_message_assembly_config();
    MessageAssemblyState::with_budgets(
        config.max_message_size().expect("message cap"),
        config.expiry().expect("expiry"),
        Some(budgets.bytes_per_connection().get()),
        Some(budgets.bytes_in_flight().get()),
    )
    .with_max_concurrent_assemblies(config.max_concurrent_assemblies())
}

#[test]
fn budgets_reserve_one_exact_logical_message_plus_entry_charge() {
    let budgets = explicit_memory_budgets();
    let aggregate = ORACLE_AGGREGATE_BYTES;
    assert_eq!(
        (
            budgets.bytes_per_message().as_usize(),
            budgets.bytes_per_connection().as_usize(),
            budgets.bytes_in_flight().as_usize(),
        ),
        (ORACLE_LOGICAL_BYTES, aggregate, aggregate),
        "per-message cap stays logical while aggregate budgets include entry charge"
    );
}

#[test]
fn configured_limits_match_independent_protocol_oracle() {
    assert_eq!(HEADER, ORACLE_HEADER_BYTES, "header length oracle");
    assert_eq!(MAX, ORACLE_LOGICAL_BYTES, "logical message cap oracle");
    assert_eq!(ENTRY, ORACLE_ENTRY_BYTES, "entry charge oracle");
    let config = explicit_message_assembly_config();
    assert_eq!(
        (
            config.max_message_size().map(NonZeroUsize::get),
            config.expiry(),
            config.max_concurrent_assemblies().map(NonZeroUsize::get),
        ),
        (Some(ORACLE_LOGICAL_BYTES), Some(IO_TIMEOUT), Some(1)),
        "assembly cap, expiry and concurrent limit must match the independent oracle"
    );
}

#[rstest]
fn exact_limit_fragmented_message_is_admitted_with_entry_charge(
    configured_state: MessageAssemblyState,
) {
    let mut state = configured_state;
    let metadata = vec![0u8; ORACLE_HEADER_BYTES];
    let body_len = ORACLE_LOGICAL_BYTES - ORACLE_HEADER_BYTES;
    let first_body = vec![1u8; 1024];
    let rest = vec![2u8; body_len - first_body.len()];
    let first = FirstFrame::new(1, metadata.clone(), first_body.clone(), body_len);
    admit_first(&mut state, &first);
    assert_charge(
        &state,
        ORACLE_HEADER_BYTES + first_body.len() + ORACLE_ENTRY_BYTES,
        "first fragment charges metadata, body and entry overhead",
    );
    let complete = state
        .accept_continuation_frame(&continuation(1, 1, &rest, true), &rest)
        .expect("continuation completes")
        .expect("assembled message");
    assert_eq!(complete.body().len(), body_len, "assembled body length");
    assert_charge(&state, 0, "completion releases charge");
    assert_eq!(state.buffered_count(), 0, "completion removes the partial");
}

#[rstest]
#[case(
    FirstFrame::new(
        2,
        vec![0u8; ORACLE_HEADER_BYTES],
        vec![0u8; 1024],
        ORACLE_LOGICAL_BYTES - ORACLE_HEADER_BYTES + 1,
    ),
    "MessageTooLarge"
)]
#[case(
    FirstFrame::new(9, Vec::new(), b"abcd".to_vec(), 2),
    "DeclaredTotalTooSmall"
)]
fn rejected_first_frame_does_not_charge(
    configured_state: MessageAssemblyState,
    #[case] first: FirstFrame,
    #[case] expected: &str,
) {
    let mut state = configured_state;
    let err = first_rejected(&mut state, &first);
    match expected {
        "MessageTooLarge" => assert!(
            matches!(err, MessageAssemblyError::MessageTooLarge { .. }),
            "expected MessageTooLarge, got {err:?}"
        ),
        "DeclaredTotalTooSmall" => assert!(
            matches!(err, MessageAssemblyError::DeclaredTotalTooSmall { .. }),
            "expected DeclaredTotalTooSmall, got {err:?}"
        ),
        other => panic!("unexpected rejection case {other}"),
    }
    assert_charge(&state, 0, "rejected frame is not charged");
}

#[test]
fn aggregate_budget_rejects_one_byte_over_charged_limit() {
    let budget = ORACLE_AGGREGATE_BYTES - 1;
    let mut state = MessageAssemblyState::with_budgets(
        NonZeroUsize::new(ORACLE_LOGICAL_BYTES * 2).expect("cap"),
        IO_TIMEOUT,
        Some(NonZeroUsize::new(budget).expect("non-zero aggregate budget")),
        None,
    )
    .with_max_concurrent_assemblies(Some(NonZeroUsize::new(1).expect("non-zero cap")));
    let body_len = ORACLE_LOGICAL_BYTES - ORACLE_HEADER_BYTES;
    let first = FirstFrame::new(
        3,
        vec![0u8; ORACLE_HEADER_BYTES],
        vec![0u8; body_len],
        body_len,
    );
    let err = first_rejected(&mut state, &first);
    assert!(
        matches!(err, MessageAssemblyError::ConnectionBudgetExceeded { .. }),
        "expected ConnectionBudgetExceeded, got {err:?}"
    );
}

#[rstest]
fn empty_body_partial_still_charges_entry_overhead(configured_state: MessageAssemblyState) {
    let mut state = configured_state;
    let first = FirstFrame::new(4, Vec::new(), Vec::new(), 1);
    admit_first(&mut state, &first);
    assert_charge(
        &state,
        ORACLE_ENTRY_BYTES,
        "empty partial still consumes the entry charge",
    );
    state.purge_expired_at(Instant::now() + IO_TIMEOUT + Duration::from_millis(1));
    assert_charge(&state, 0, "expiry releases entry charge");
}

#[rstest]
fn concurrent_cap_is_one_assembly(configured_state: MessageAssemblyState) {
    let mut state = configured_state;
    admit_first(
        &mut state,
        &FirstFrame::new(5, Vec::new(), b"ab".to_vec(), 4),
    );
    let second = FirstFrame::new(6, Vec::new(), b"cd".to_vec(), 4);
    let err = first_rejected(&mut state, &second);
    assert!(
        matches!(
            err,
            MessageAssemblyError::TooManyConcurrentAssemblies { .. }
        ),
        "expected TooManyConcurrentAssemblies, got {err:?}"
    );
}

#[rstest]
fn duplicate_first_frame_keeps_original_charge(configured_state: MessageAssemblyState) {
    let mut state = configured_state;
    let first = FirstFrame::new(16, Vec::new(), b"ab".to_vec(), 4);
    admit_first(&mut state, &first);
    let charge = state.total_charged_bytes();
    let duplicate = FirstFrame::new(16, Vec::new(), b"cd".to_vec(), 4);
    let err = first_rejected(&mut state, &duplicate);
    assert!(
        matches!(err, MessageAssemblyError::DuplicateFirstFrame { .. }),
        "expected DuplicateFirstFrame, got {err:?}"
    );
    assert_charge(&state, charge, "duplicate is not recharged");
}

#[rstest]
fn expiry_releases_charge_and_allows_new_assembly(configured_state: MessageAssemblyState) {
    let mut state = configured_state;
    let start = Instant::now();
    let first = FirstFrame::new(7, vec![0u8; 4], b"ab".to_vec(), 4);
    admit_first_at(&mut state, &first, start);
    let purged = state.purge_expired_at(start + IO_TIMEOUT);
    assert_eq!(purged.buffered().len(), 1, "expired partial reported");
    assert_charge(&state, 0, "expiry releases charge");
    let replacement = FirstFrame::new(8, vec![0u8; 4], b"cd".to_vec(), 4);
    admit_first_at(&mut state, &replacement, start + IO_TIMEOUT);
}

#[rstest]
fn charge_accumulates_across_continuations_and_releases_on_completion(
    configured_state: MessageAssemblyState,
) {
    let mut state = configured_state;
    let metadata = vec![0u8; ORACLE_HEADER_BYTES];
    let (first_body, middle, last) = (vec![1u8; 10], vec![2u8; 20], vec![3u8; 34]);
    let first = FirstFrame::new(10, metadata.clone(), first_body.clone(), 64);
    admit_first(&mut state, &first);
    assert_charge(
        &state,
        metadata.len() + first_body.len() + ORACLE_ENTRY_BYTES,
        "first fragment charge mismatch",
    );
    assert!(
        state
            .accept_continuation_frame(&continuation(10, 1, &middle, false), &middle)
            .expect("middle fragment admitted")
            .is_none(),
        "message remains incomplete after middle fragment"
    );
    assert_charge(
        &state,
        metadata.len() + first_body.len() + middle.len() + ORACLE_ENTRY_BYTES,
        "continuation charge accumulates on the partial",
    );
    let complete = state
        .accept_continuation_frame(&continuation(10, 2, &last, true), &last)
        .expect("final fragment completes")
        .expect("assembled message");
    assert_eq!(complete.body().len(), 64, "assembled body length mismatch");
    assert_charge(&state, 0, "completion releases charge");
}

#[rstest]
#[case(
    FirstFrame::new(
        11,
        vec![0u8; ORACLE_HEADER_BYTES],
        b"ab".to_vec(),
        4,
    ),
    "DeclaredTotalExceeded",
    "abandoned partial releases charge"
)]
#[case(
    FirstFrame::new(13, vec![0u8; 4], b"ab".to_vec(), 6),
    "DeclaredTotalMismatch",
    "failed completion releases charge"
)]
fn invalid_continuation_removes_partial_and_releases_charge(
    configured_state: MessageAssemblyState,
    #[case] first: FirstFrame,
    #[case] expected: &str,
    #[case] charge_message: &str,
) {
    let mut state = configured_state;
    admit_first(&mut state, &first);
    assert!(state.total_charged_bytes() > 0, "partial is charged");
    let header = match expected {
        "DeclaredTotalExceeded" => continuation(11, 1, b"cde", false),
        "DeclaredTotalMismatch" => continuation(13, 1, b"cd", true),
        other => panic!("unexpected continuation case {other}"),
    };
    let body: &[u8] = if expected == "DeclaredTotalExceeded" {
        b"cde"
    } else {
        b"cd"
    };
    let err = continuation_rejected(&mut state, &header, body);
    match expected {
        "DeclaredTotalExceeded" => assert!(
            matches!(err, MessageAssemblyError::DeclaredTotalExceeded { .. }),
            "expected DeclaredTotalExceeded, got {err:?}"
        ),
        "DeclaredTotalMismatch" => assert!(
            matches!(err, MessageAssemblyError::DeclaredTotalMismatch { .. }),
            "expected DeclaredTotalMismatch, got {err:?}"
        ),
        other => panic!("unexpected continuation case {other}"),
    }
    assert_charge(&state, 0, charge_message);
    assert_eq!(
        state.buffered_count(),
        0,
        "invalid continuation removes partial"
    );
}

#[rstest]
fn mismatched_continuation_length_retains_charge_until_expiry(
    configured_state: MessageAssemblyState,
) {
    let mut state = configured_state;
    let start = Instant::now();
    let first = FirstFrame::new(14, vec![0u8; 4], b"ab".to_vec(), 4);
    admit_first_at(&mut state, &first, start);
    let header = continuation(14, 1, b"cde", false);
    let err = state
        .accept_continuation_frame_at(&header, b"cd", start)
        .expect_err("declared body length must match bytes");
    assert!(
        matches!(
            err,
            MessageAssemblyError::Series(MessageSeriesError::ContinuationBodyLengthMismatch { .. })
        ),
        "expected ContinuationBodyLengthMismatch, got {err:?}"
    );
    assert!(
        state.total_charged_bytes() > 0,
        "retained partial keeps charge"
    );
    let purged = state.purge_expired_at(start + IO_TIMEOUT);
    assert_eq!(purged.buffered().len(), 1, "retained partial expires");
    assert_charge(&state, 0, "expiry releases retained charge");
}

#[rstest]
fn missing_first_frame_continuation_is_rejected_without_charge(
    configured_state: MessageAssemblyState,
) {
    let mut state = configured_state;
    let header = continuation(15, 1, b"ab", true);
    let err = continuation_rejected(&mut state, &header, b"ab");
    assert!(
        matches!(
            err,
            MessageAssemblyError::Series(MessageSeriesError::MissingFirstFrame { .. })
        ),
        "expected MissingFirstFrame, got {err:?}"
    );
    assert_charge(&state, 0, "missing first frame is not charged");
}
