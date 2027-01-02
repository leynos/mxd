//! Property tests for the configured message-assembly memory budgets.
//!
//! These tests complement the example-based cases in `budgets.rs` by
//! exercising generated first-frame/continuation sequences against a small
//! logical cap. An independent model of live partials tracks metadata, body
//! and 64-byte entry charges so every step checks the alpha2 state's charged
//! total, admission outcome and terminal release without relying on its
//! internals. The aggregate property pins admission to the documented
//! `header + body + 64` rule, and the arithmetic property checks the
//! production derivation across the protocol boundary.

use std::{
    num::NonZeroUsize,
    time::{Duration, Instant},
};

use proptest::prelude::*;
use wireframe::message_assembler::{
    EnvelopeId,
    EnvelopeRouting,
    FirstFrameHeader,
    FirstFrameInput,
    MessageAssemblyState,
    MessageKey,
};

use super::{budget_sequence_model::StepRunner, budget_support::ENTRY};

pub(super) const EXPIRY_MILLIS: u64 = 50;
pub(super) const EXPIRY: Duration = Duration::from_millis(EXPIRY_MILLIS);
pub(super) const MAX_MESSAGE: usize = 16;
pub(super) const AGGREGATE: usize = 3 * (MAX_MESSAGE + ENTRY);
pub(super) const MAX_CONCURRENT: usize = 3;
pub(super) const AGGREGATE_PROPERTY_BUDGET: usize = MAX_MESSAGE + ENTRY;

pub(super) fn state_with_cap() -> MessageAssemblyState {
    MessageAssemblyState::with_budgets(
        NonZeroUsize::new(MAX_MESSAGE).expect("nonzero cap"),
        EXPIRY,
        NonZeroUsize::new(AGGREGATE),
        NonZeroUsize::new(AGGREGATE),
    )
    .with_max_concurrent_assemblies(NonZeroUsize::new(MAX_CONCURRENT))
}

#[derive(Debug, Clone)]
pub(super) enum Step {
    First {
        key: u8,
        metadata: usize,
        body: Vec<u8>,
        total: Option<usize>,
        last: bool,
        advance_ms: u64,
    },
    Continuation {
        key: u8,
        sequence: Option<u32>,
        declared_len: Option<usize>,
        body: Vec<u8>,
        last: bool,
        advance_ms: u64,
    },
    Expire {
        advance_ms: u64,
    },
}

impl Step {
    pub(super) const fn advance_ms(&self) -> u64 {
        match self {
            Self::First { advance_ms, .. }
            | Self::Continuation { advance_ms, .. }
            | Self::Expire { advance_ms } => *advance_ms,
        }
    }
}

pub(super) struct FirstCandidate<'a> {
    pub(super) key: u8,
    pub(super) metadata: usize,
    pub(super) body: &'a [u8],
    pub(super) total: Option<usize>,
    pub(super) last: bool,
}

pub(super) struct ContinuationCandidate<'a> {
    pub(super) key: u8,
    pub(super) sequence: Option<u32>,
    pub(super) header_len: usize,
    pub(super) body: &'a [u8],
    pub(super) last: bool,
}

fn body_strategy() -> impl Strategy<Value = Vec<u8>> { prop::collection::vec(any::<u8>(), 0..=8) }

fn sequence_strategy() -> impl Strategy<Value = Option<u32>> {
    prop_oneof![Just(None), (0u32..=4).prop_map(Some)]
}

pub(super) fn total_strategy() -> impl Strategy<Value = Option<usize>> {
    prop_oneof![Just(None), (0usize..=MAX_MESSAGE + 1).prop_map(Some)]
}

fn step_strategy() -> impl Strategy<Value = Step> {
    prop_oneof![
        (
            0u8..3,
            0usize..=MAX_MESSAGE,
            body_strategy(),
            total_strategy(),
            any::<bool>(),
            0u64..=60,
        )
            .prop_map(
                |(key, metadata, body, total, last, advance_ms)| Step::First {
                    key,
                    metadata,
                    body,
                    total,
                    last,
                    advance_ms,
                }
            ),
        (
            0u8..3,
            sequence_strategy(),
            prop_oneof![
                Just(None),
                (0usize..=MAX_MESSAGE).prop_map(Some),
                (0usize..=8).prop_map(Some),
            ],
            body_strategy(),
            any::<bool>(),
            0u64..=60,
        )
            .prop_map(|(key, sequence, declared_len, body, last, advance_ms)| {
                Step::Continuation {
                    key,
                    sequence,
                    declared_len,
                    body,
                    last,
                    advance_ms,
                }
            },),
        (0u64..=120).prop_map(|advance_ms| Step::Expire { advance_ms }),
    ]
}

pub(super) fn accept_first(
    state: &mut MessageAssemblyState,
    candidate: &FirstCandidate<'_>,
    now: Instant,
) -> bool {
    let header = FirstFrameHeader {
        message_key: MessageKey(u64::from(candidate.key)),
        metadata_len: candidate.metadata,
        body_len: candidate.body.len(),
        total_body_len: candidate.total,
        is_last: candidate.last,
    };
    let input = FirstFrameInput::new(
        &header,
        EnvelopeRouting {
            envelope_id: EnvelopeId(u32::from(candidate.key)),
            correlation_id: None,
        },
        vec![0xa5; candidate.metadata],
        candidate.body,
    )
    .expect("header lengths match slices");
    state.accept_first_frame_at(input, now).is_ok()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]
    #[test]
    fn budget_charge_sequences_match_live_partial_model(
        steps in prop::collection::vec(step_strategy(), 1..=16)
    ) {
        StepRunner::new().run(&steps);
    }
}
