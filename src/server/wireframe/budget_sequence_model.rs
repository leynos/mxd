//! Logical model and step runner for message-assembly budget properties.
//!
//! The model tracks live partials independently of `MessageAssemblyState`
//! so generated first-frame, continuation and expiry sequences can check
//! admission, charges and release at every step.

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use proptest::{prop_assert_eq, test_runner::TestCaseError};
use wireframe::message_assembler::{
    ContinuationFrameHeader,
    FrameSequence,
    MessageAssemblyState,
    MessageKey,
};

use super::{
    budget_properties::{
        AGGREGATE,
        ContinuationCandidate,
        EXPIRY_MILLIS,
        FirstCandidate,
        MAX_CONCURRENT,
        MAX_MESSAGE,
        Step,
        accept_first,
        state_with_cap,
    },
    budget_support::ENTRY,
};

#[derive(Debug, Clone)]
struct PartialModel {
    metadata: usize,
    body: usize,
    total: Option<usize>,
    sequence: Option<u32>,
    started_ms: u64,
}

impl PartialModel {
    const fn charge(&self) -> usize { self.metadata + self.body + ENTRY }
}

fn purge_expired(model: &mut BTreeMap<u8, PartialModel>, now_ms: u64) {
    // Alpha2 evicts a partial once its age reaches the expiry timeout.
    model.retain(|_, partial| now_ms.saturating_sub(partial.started_ms) < EXPIRY_MILLIS);
}

fn first_declared_total_valid(candidate: &FirstCandidate<'_>) -> bool {
    let Some(declared) = candidate.total else {
        return true;
    };
    let body_len = candidate.body.len();
    if declared < body_len {
        return false;
    }
    !candidate.last || declared == body_len
}

fn first_size_admissible(candidate: &FirstCandidate<'_>) -> bool {
    let counted_body = candidate.total.unwrap_or(0).max(candidate.body.len());
    candidate.metadata + counted_body <= MAX_MESSAGE
}

fn first_can_start_partial(
    model: &BTreeMap<u8, PartialModel>,
    candidate: &FirstCandidate<'_>,
) -> bool {
    if model.len() >= MAX_CONCURRENT {
        return false;
    }
    let current: usize = model.values().map(PartialModel::charge).sum();
    current + candidate.metadata + candidate.body.len() + ENTRY <= AGGREGATE
}

fn first_outcome(
    model: &mut BTreeMap<u8, PartialModel>,
    now_ms: u64,
    candidate: &FirstCandidate<'_>,
) -> bool {
    purge_expired(model, now_ms);
    if model.contains_key(&candidate.key) {
        return false;
    }
    if !first_declared_total_valid(candidate) || !first_size_admissible(candidate) {
        return false;
    }
    if candidate.last {
        return true;
    }
    if !first_can_start_partial(model, candidate) {
        return false;
    }
    model.insert(
        candidate.key,
        PartialModel {
            metadata: candidate.metadata,
            body: candidate.body.len(),
            total: candidate.total,
            sequence: None,
            started_ms: now_ms,
        },
    );
    true
}

#[derive(Clone, Copy)]
enum SequenceUpdate {
    Set(Option<u32>),
    Reject,
    RejectAndRemove,
}

const fn sequence_mismatch(current: Option<u32>, incoming: Option<u32>) -> bool {
    matches!((current, incoming), (Some(expected), Some(actual)) if expected != actual)
}

const fn sequence_invalid_without_removal(current: Option<u32>, incoming: Option<u32>) -> bool {
    current.is_some() && incoming.is_none()
}

const fn sequence_at_maximum(incoming: Option<u32>, last: bool) -> bool {
    matches!(incoming, Some(sequence) if sequence == u32::MAX && !last)
}

fn sequence_update(current: Option<u32>, incoming: Option<u32>, last: bool) -> SequenceUpdate {
    if sequence_invalid_without_removal(current, incoming) {
        return SequenceUpdate::RejectAndRemove;
    }
    if sequence_mismatch(current, incoming) {
        return SequenceUpdate::Reject;
    }
    if sequence_at_maximum(incoming, last) {
        return SequenceUpdate::RejectAndRemove;
    }
    SequenceUpdate::Set(incoming.map(|sequence| sequence.wrapping_add(1)))
}

fn continuation_exceeds_budget(
    model: &BTreeMap<u8, PartialModel>,
    key: u8,
    live: &PartialModel,
    body_len: usize,
) -> bool {
    let other_charge: usize = model
        .iter()
        .filter(|(model_key, _)| **model_key != key)
        .map(|(_, item)| item.charge())
        .sum();
    let violations = [
        live.metadata + live.body + body_len > MAX_MESSAGE,
        live.total
            .is_some_and(|declared| live.body + body_len > declared),
        other_charge + live.charge() + body_len > AGGREGATE,
    ];
    violations.into_iter().any(|violated| violated)
}

fn apply_sequence_update(
    model: &mut BTreeMap<u8, PartialModel>,
    key: u8,
    update: SequenceUpdate,
) -> bool {
    match update {
        SequenceUpdate::Set(sequence) => match model.get_mut(&key) {
            Some(entry) => {
                entry.sequence = sequence;
                true
            }
            None => false,
        },
        SequenceUpdate::Reject => false,
        SequenceUpdate::RejectAndRemove => {
            model.remove(&key);
            false
        }
    }
}

fn finish_continuation(
    model: &mut BTreeMap<u8, PartialModel>,
    key: u8,
    body_len: usize,
    last: bool,
) -> bool {
    let Some(partial) = model.get_mut(&key) else {
        return false;
    };
    partial.body += body_len;
    if !last {
        return true;
    }
    let Some(completed) = model.remove(&key) else {
        return false;
    };
    completed
        .total
        .is_none_or(|declared| declared == completed.body)
}

fn continuation_outcome(
    model: &mut BTreeMap<u8, PartialModel>,
    now_ms: u64,
    candidate: &ContinuationCandidate<'_>,
) -> bool {
    purge_expired(model, now_ms);
    let body_len = candidate.body.len();
    if candidate.header_len != body_len {
        return false;
    }
    let Some(live) = model.get(&candidate.key) else {
        return false;
    };
    let update = sequence_update(live.sequence, candidate.sequence, candidate.last);
    let budget_exceeded = continuation_exceeds_budget(model, candidate.key, live, body_len);
    if !apply_sequence_update(model, candidate.key, update) {
        return false;
    }
    if budget_exceeded {
        model.remove(&candidate.key);
        return false;
    }
    finish_continuation(model, candidate.key, body_len, candidate.last)
}

fn assert_model_matches(
    state: &MessageAssemblyState,
    model: &BTreeMap<u8, PartialModel>,
    step: usize,
) -> Result<(), TestCaseError> {
    let expected: usize = model.values().map(PartialModel::charge).sum();
    prop_assert_eq!(
        state.total_charged_bytes(),
        expected,
        "step {} charged bytes must equal live partial charges",
        step
    );
    prop_assert_eq!(
        state.buffered_count(),
        model.len(),
        "step {} buffered count must match live partials",
        step
    );
    Ok(())
}

pub(super) struct StepRunner {
    state: MessageAssemblyState,
    model: BTreeMap<u8, PartialModel>,
    start: Instant,
    now_ms: u64,
}

impl StepRunner {
    pub(super) fn new() -> Self {
        Self {
            state: state_with_cap(),
            model: BTreeMap::new(),
            start: Instant::now(),
            now_ms: 0,
        }
    }

    fn now(&self) -> Instant { self.start + Duration::from_millis(self.now_ms) }

    pub(super) fn run(mut self, steps: &[Step]) {
        for (index, step) in steps.iter().enumerate() {
            self.run_step(step, index);
        }
        self.finish();
    }

    fn run_step(&mut self, step: &Step, index: usize) {
        self.now_ms = self.now_ms.saturating_add(step.advance_ms());
        match step {
            Step::First {
                key,
                metadata,
                body,
                total,
                last,
                ..
            } => {
                let candidate = FirstCandidate {
                    key: *key,
                    metadata: *metadata,
                    body,
                    total: *total,
                    last: *last,
                };
                let expected = first_outcome(&mut self.model, self.now_ms, &candidate);
                let now = self.now();
                let accepted = accept_first(&mut self.state, &candidate, now);
                assert_eq!(
                    accepted, expected,
                    "first-frame admission mismatch at step {index}"
                );
            }
            Step::Continuation {
                key,
                sequence,
                declared_len,
                body,
                last,
                ..
            } => {
                let candidate = ContinuationCandidate {
                    key: *key,
                    sequence: *sequence,
                    header_len: declared_len.unwrap_or(body.len()),
                    body,
                    last: *last,
                };
                let expected = continuation_outcome(&mut self.model, self.now_ms, &candidate);
                let header = ContinuationFrameHeader {
                    message_key: MessageKey(u64::from(candidate.key)),
                    sequence: candidate.sequence.map(FrameSequence),
                    body_len: candidate.header_len,
                    is_last: candidate.last,
                };
                let now = self.now();
                let accepted = self
                    .state
                    .accept_continuation_frame_at(&header, candidate.body, now)
                    .is_ok();
                assert_eq!(
                    accepted, expected,
                    "continuation admission mismatch at step {index}"
                );
            }
            Step::Expire { .. } => {
                purge_expired(&mut self.model, self.now_ms);
                self.state.purge_expired_at(self.now());
            }
        }
        assert_model_matches(&self.state, &self.model, index).expect("model matches state");
    }

    fn finish(mut self) {
        self.now_ms = self.now_ms.saturating_add(1_000);
        self.state.purge_expired_at(self.now());
        assert_eq!(
            self.state.total_charged_bytes(),
            0,
            "purge releases every remaining partial charge"
        );
        assert_eq!(
            self.state.buffered_count(),
            0,
            "purge releases every partial"
        );
    }
}
