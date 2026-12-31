//! Shared fixture builders for the Hotline memory-budget tests.
//!
//! The unit tests in `src/server/wireframe/budgets.rs` use these helpers to
//! construct assembled first and continuation frames with the configured
//! 20-byte logical header, body fragments, and 64-byte entry charge; the
//! integration suite in `tests/wireframe_memory_budgets.rs` exercises the same
//! limits over sockets through `src/server/wireframe/builder.rs`.

use std::time::Instant;

use wireframe::message_assembler::{
    ContinuationFrameHeader,
    EnvelopeId,
    EnvelopeRouting,
    FirstFrameHeader,
    FirstFrameInput,
    FrameSequence,
    MESSAGE_ASSEMBLY_ENTRY_OVERHEAD_BYTES,
    MessageAssemblyError,
    MessageAssemblyState,
    MessageKey,
};

use crate::wireframe::message_assembly::HOTLINE_LOGICAL_MESSAGE_BYTES;

pub(super) const MAX: usize = HOTLINE_LOGICAL_MESSAGE_BYTES;
pub(super) const ENTRY: usize = MESSAGE_ASSEMBLY_ENTRY_OVERHEAD_BYTES;
pub(super) const HEADER: usize = crate::transaction::HEADER_LEN;

pub(super) struct FirstFrame {
    header: FirstFrameHeader,
    metadata: Vec<u8>,
    body: Vec<u8>,
}

impl FirstFrame {
    pub(super) fn new(key: u64, metadata: Vec<u8>, body: Vec<u8>, total: usize) -> Self {
        Self {
            header: FirstFrameHeader {
                message_key: MessageKey(key),
                metadata_len: metadata.len(),
                body_len: body.len(),
                total_body_len: Some(total),
                is_last: false,
            },
            metadata,
            body,
        }
    }

    pub(super) fn input(&self) -> FirstFrameInput<'_> {
        FirstFrameInput::new(
            &self.header,
            EnvelopeRouting {
                envelope_id: EnvelopeId(1),
                correlation_id: None,
            },
            self.metadata.clone(),
            &self.body,
        )
        .expect("matching first-frame lengths")
    }
}

pub(super) fn continuation(
    key: u64,
    sequence: u32,
    body: &[u8],
    is_last: bool,
) -> ContinuationFrameHeader {
    ContinuationFrameHeader {
        message_key: MessageKey(key),
        sequence: Some(FrameSequence(sequence)),
        body_len: body.len(),
        is_last,
    }
}

pub(super) fn admit_first(state: &mut MessageAssemblyState, first: &FirstFrame) {
    let accepted = state
        .accept_first_frame(first.input())
        .expect("first frame admitted");
    assert!(
        accepted.is_none(),
        "fragmented first frame must stay incomplete"
    );
}

pub(super) fn admit_first_at(state: &mut MessageAssemblyState, first: &FirstFrame, at: Instant) {
    let accepted = state
        .accept_first_frame_at(first.input(), at)
        .expect("first frame admitted");
    assert!(
        accepted.is_none(),
        "fragmented first frame must stay incomplete"
    );
}

pub(super) fn first_rejected(
    state: &mut MessageAssemblyState,
    first: &FirstFrame,
) -> MessageAssemblyError {
    state
        .accept_first_frame(first.input())
        .expect_err("first frame must be rejected")
}

pub(super) fn continuation_rejected(
    state: &mut MessageAssemblyState,
    header: &ContinuationFrameHeader,
    body: &[u8],
) -> MessageAssemblyError {
    state
        .accept_continuation_frame(header, body)
        .expect_err("continuation must be rejected")
}

pub(super) fn assert_charge(state: &MessageAssemblyState, expected: usize, message: &str) {
    assert_eq!(state.total_charged_bytes(), expected, "{message}");
}
