//! Property tests for aggregate budget arithmetic and production budget derivation.
//!
//! These tests complement the sequence properties in
//! `src/server/wireframe/budget_properties.rs` and the boundary examples in
//! `src/server/wireframe/budgets.rs`. They assert that admission succeeds
//! exactly when `header + body + 64` fits the aggregate budget and that the
//! production derivation matches the protocol oracle at boundary values.

use std::{num::NonZeroUsize, time::Instant};

use proptest::prelude::*;
use wireframe::message_assembler::MessageAssemblyState;

use super::{
    budget_properties::{
        AGGREGATE_PROPERTY_BUDGET,
        EXPIRY,
        FirstCandidate,
        MAX_CONCURRENT,
        accept_first,
        total_strategy,
    },
    budget_support::{ENTRY, HEADER, MAX},
    *,
};

fn aggregate_state() -> MessageAssemblyState {
    let generous_message = NonZeroUsize::new(1_024).expect("nonzero message cap");
    let aggregate = NonZeroUsize::new(AGGREGATE_PROPERTY_BUDGET).expect("nonzero budget");
    MessageAssemblyState::with_budgets(generous_message, EXPIRY, Some(aggregate), Some(aggregate))
        .with_max_concurrent_assemblies(NonZeroUsize::new(MAX_CONCURRENT))
}

fn production_boundary_oracle(metadata: usize, body_len: usize) -> (bool, bool) {
    let charged = metadata + body_len + ENTRY;
    let aggregate = MAX + ENTRY;
    let admitted = charged <= aggregate;
    let fits = metadata + body_len <= MAX;
    (admitted, fits)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]
    #[test]
    fn aggregate_admission_matches_header_body_entry_arithmetic(
        metadata in 0usize..=HEADER,
        body_len in 0usize..=AGGREGATE_PROPERTY_BUDGET + 1,
        total in total_strategy(),
    ) {
        let mut state = aggregate_state();
        let body = vec![0u8; body_len];
        let expected_size_ok = metadata + total.unwrap_or(0).max(body_len) <= 1_024;
        let expected_declared_ok = total.is_none_or(|declared| declared >= body_len);
        let expected_aggregate_ok = metadata + body_len + ENTRY <= AGGREGATE_PROPERTY_BUDGET;
        let candidate = FirstCandidate {
            key: 0,
            metadata,
            body: &body,
            total,
            last: false,
        };
        let accepted = accept_first(&mut state, &candidate, Instant::now());
        prop_assert_eq!(
            accepted,
            expected_size_ok && expected_declared_ok && expected_aggregate_ok,
            "aggregate admission must match header {} + body {} + entry {} arithmetic",
            metadata,
            body_len,
            ENTRY
        );
    }

    #[test]
    fn production_budget_boundary_arithmetic_matches_protocol_oracle(
        metadata in prop_oneof![Just(0usize), Just(HEADER), 0usize..=HEADER],
        body_len in prop_oneof![
            Just(0usize),
            Just(MAX - HEADER),
            Just(MAX),
            Just(MAX + 1),
            Just(MAX - HEADER + 1),
            0usize..=MAX + 1,
        ],
    ) {
        let budgets = explicit_memory_budgets();
        let config = explicit_message_assembly_config();
        let logical = budgets.bytes_per_message().as_usize();
        let aggregate = budgets.bytes_per_connection().as_usize();
        let (admitted, fits) = production_boundary_oracle(metadata, body_len);
        prop_assert_eq!(logical, MAX, "per-message budget must match logical cap");
        prop_assert_eq!(
            config.max_message_size().map(NonZeroUsize::get),
            Some(logical),
            "assembly cap matches per-message budget"
        );
        prop_assert_eq!(aggregate, logical + ENTRY, "connection budget includes entry charge");
        prop_assert_eq!(
            budgets.bytes_in_flight().as_usize(),
            aggregate,
            "in-flight budget matches connection budget"
        );
        prop_assert_eq!(
            metadata + body_len + ENTRY <= aggregate,
            admitted,
            "aggregate charged boundary matches oracle"
        );
        prop_assert_eq!(
            metadata + body_len <= logical,
            fits,
            "logical message boundary matches oracle"
        );
    }
}
