//! Unit tests for the outbound Hotline protocol adapter.
//!
//! These tests cover the compatibility bridge, the fail-closed `before_send`
//! policy (missing connection identity, a connection whose bridge entry has
//! been released, and a frame that cannot be re-encoded) and the receiver
//! transformation. They complement the real-socket lifecycle suites under
//! `tests/wireframe_production_lifecycle*.rs`, which exercise the same policy
//! through a server-assigned `ConnectionContext`.
//!
//! Upstream `wireframe` 0.4.0-alpha2 exposes no public constructor that
//! attaches a `ConnectionId` to a `ConnectionContext` (`with_published_id` is
//! crate-private), so the identity-bearing cases start a minimal Wireframe
//! server whose protocol captures the real context published during
//! `on_connection_setup`. That context carries the server-allocated identifier
//! the production server hands to `before_send`, so the lookup-miss and
//! live-state branches run through the production hook rather than a copy of
//! its policy.

use std::sync::Arc;

use rstest::rstest;
use wireframe::hooks::ConnectionContext;

use super::*;
use crate::{
    field_id::FieldId,
    transaction::{FrameHeader, Transaction, decode_params, encode_params},
    transaction_type::{FILE_NAME_LIST_ID, TransactionType},
    wireframe::test_helpers::xor_bytes,
};

#[path = "protocol_context_tests.rs"]
mod context;

use context::{live_protocol_and_context, published_connection_context, published_id};

fn outbound_tx(bytes: Vec<u8>) -> HotlineFrame { HotlineFrame::OutboundTransaction(bytes) }

fn sample_transaction() -> (Transaction, Vec<u8>) {
    let payload = encode_params(&[(FieldId::Data, b"message".as_ref())]).expect("payload encodes");
    let payload_len = u32::try_from(payload.len()).expect("payload length fits u32");
    let header = FrameHeader {
        flags: 0,
        is_reply: 1,
        ty: TransactionType::Error.into(),
        id: 9,
        error: 0,
        total_size: payload_len,
        data_size: payload_len,
    };
    let tx = Transaction { header, payload };
    let bytes = tx.to_bytes();
    (tx, bytes)
}

/// Build a wire transaction whose payload skips parameter validation.
///
/// A non-reply file-list request bypasses payload decoding in
/// `parse_transaction`, so it parses successfully while carrying bytes that
/// `XorCompatibility::encode_payload` cannot decode. That reaches the
/// encode-failure branch in `apply_xor_compat`.
fn bypass_payload_transaction() -> Vec<u8> {
    let payload = b"\x00\x01not-a-param-block".to_vec();
    let payload_len = u32::try_from(payload.len()).expect("payload length fits u32");
    let header = FrameHeader {
        flags: 0,
        is_reply: 0,
        ty: FILE_NAME_LIST_ID,
        id: 21,
        error: 0,
        total_size: payload_len,
        data_size: payload_len,
    };
    Transaction { header, payload }.to_bytes()
}

#[rstest]
fn bridge_registers_and_removes_live_state() {
    let bridge = ConnectionCompatBridge::new();
    let compat = Arc::new(XorCompatibility::enabled());
    let id = ConnectionId::new(7);

    assert!(
        bridge.register(id, &compat),
        "first registration must report a new entry"
    );
    assert!(
        Arc::ptr_eq(&bridge.lookup(id).expect("live state"), &compat),
        "lookup must return the registered compatibility state"
    );

    bridge.remove(id);
    assert!(
        bridge.lookup(id).is_none(),
        "removed compatibility state must no longer be visible"
    );
    assert_eq!(bridge.len(), 0, "removal must empty the bridge");
}

#[rstest]
fn bridge_does_not_retain_dropped_state() {
    let bridge = ConnectionCompatBridge::new();
    let id = ConnectionId::new(8);
    {
        let compat = Arc::new(XorCompatibility::enabled());
        bridge.register(id, &compat);
    }

    assert!(
        bridge.lookup(id).is_none(),
        "weak bridge must not retain state"
    );
}

#[rstest]
fn before_send_fails_closed_without_connection_identity() {
    let protocol = HotlineProtocol::default();
    let (_, bytes) = sample_transaction();
    let mut frame = outbound_tx(bytes.clone());
    let mut ctx = ConnectionContext::default();

    protocol.before_send(&mut frame, &mut ctx);

    assert!(
        matches!(frame, HotlineFrame::Invalid(ref invalid) if invalid == &bytes),
        "missing identity must mark frame invalid, got {frame:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn before_send_fails_closed_when_bridge_has_no_live_state() {
    let mut ctx = published_connection_context().await;
    let protocol = HotlineProtocol::new(Arc::new(ConnectionCompatBridge::new()));
    let (_, bytes) = sample_transaction();
    let mut frame = outbound_tx(bytes.clone());

    protocol.before_send(&mut frame, &mut ctx);

    assert_marked_invalid(&frame, &bytes, "bridge lookup miss must mark frame invalid");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn before_send_fails_closed_after_bridge_entry_is_removed() {
    let mut live = live_protocol_and_context().await;
    let id = published_id(&live.ctx);
    live.bridge.remove(id);
    let (_, bytes) = sample_transaction();
    let mut frame = outbound_tx(bytes.clone());

    live.protocol.before_send(&mut frame, &mut live.ctx);

    assert_marked_invalid(
        &frame,
        &bytes,
        "released bridge entry must mark frame invalid",
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn before_send_encodes_text_fields_when_bridge_has_live_state() {
    let mut live = live_protocol_and_context().await;
    let (tx, bytes) = sample_transaction();
    let mut frame = outbound_tx(bytes);

    live.protocol.before_send(&mut frame, &mut live.ctx);

    assert_xor_reply(&frame, &tx);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn before_send_marks_unencodable_payload_invalid_when_bridge_is_live() {
    let mut live = live_protocol_and_context().await;
    let bytes = bypass_payload_transaction();
    let mut frame = outbound_tx(bytes.clone());

    live.protocol.before_send(&mut frame, &mut live.ctx);

    assert_marked_invalid(&frame, &bytes, "encode failure must mark the frame invalid");
}

/// Assert a fail-closed `before_send` turned the frame into `Invalid` with the
/// original bytes.
fn assert_marked_invalid(frame: &HotlineFrame, expected: &[u8], reason: &str) {
    assert!(
        matches!(frame, HotlineFrame::Invalid(bytes) if bytes == expected),
        "{reason}, got {frame:?}"
    );
}

/// Assert `frame` is a reply whose only text field was XOR-encoded once.
fn assert_xor_reply(frame: &HotlineFrame, expected: &Transaction) {
    let HotlineFrame::OutboundTransaction(encoded) = frame else {
        panic!("live bridge state must keep an outbound transaction, got {frame:?}");
    };
    let reply = parse_transaction(encoded).expect("parse reply");
    assert_eq!(
        reply.header, expected.header,
        "XOR transformation must preserve the transaction header"
    );
    let params = decode_params(&reply.payload).expect("decode params");
    assert_eq!(params.len(), 1, "reply must contain one parameter");
    assert_eq!(
        params[0].0,
        FieldId::Data,
        "reply must preserve the parameter field id"
    );
    assert_eq!(
        xor_bytes(&params[0].1),
        b"message",
        "reply text field must be XOR-encoded exactly once"
    );
}

#[rstest]
fn xor_compat_transforms_text_fields_once() {
    let (tx, bytes) = sample_transaction();
    let compat = XorCompatibility::enabled();
    let mut frame = outbound_tx(bytes);

    apply_xor_compat(&mut frame, &compat).expect("XOR encode succeeds");

    assert_xor_reply(&frame, &tx);
}

#[rstest]
fn disabled_compat_leaves_transaction_unchanged() {
    let (_, bytes) = sample_transaction();
    let compat = XorCompatibility::disabled();
    let mut frame = outbound_tx(bytes.clone());

    apply_xor_compat(&mut frame, &compat).expect("disabled path succeeds");

    assert_eq!(
        frame,
        HotlineFrame::OutboundTransaction(bytes),
        "disabled compatibility must leave the transaction unchanged"
    );
}

#[rstest]
fn malformed_transaction_marks_frame_invalid() {
    let compat = XorCompatibility::enabled();
    let mut frame = outbound_tx(b"bad".to_vec());

    let err = apply_xor_compat(&mut frame, &compat).expect_err("malformed fails");

    assert!(
        err.contains("invalid Hotline transaction"),
        "malformed transaction should report the parse failure, got {err}"
    );
    assert_eq!(
        frame,
        HotlineFrame::Invalid(b"bad".to_vec()),
        "malformed transaction must be marked invalid"
    );
}

#[rstest]
fn unencodable_payload_marks_frame_invalid() {
    let compat = XorCompatibility::enabled();
    let bytes = bypass_payload_transaction();
    let mut frame = outbound_tx(bytes.clone());

    let err = apply_xor_compat(&mut frame, &compat).expect_err("encode payload fails");

    assert!(
        err.contains("failed to encode Hotline payload"),
        "encode failure should report the payload failure, got {err}"
    );
    assert_eq!(
        frame,
        HotlineFrame::Invalid(bytes),
        "unencodable payload must mark the frame invalid"
    );
}

#[rstest]
fn lifecycle_hooks_do_not_panic() {
    let protocol = HotlineProtocol::default();
    let mut ctx = ConnectionContext::default();

    protocol.on_command_end(&mut ctx);
    protocol.handle_error((), &mut ctx);
    assert!(
        protocol.stream_end_frame(&mut ctx).is_none(),
        "no stream terminator frame is configured"
    );
}
