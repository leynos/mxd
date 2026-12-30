//! `WireframeProtocol` adapter for Hotline transaction routing.
//!
//! One immutable application graph serves every connection, so this adapter
//! holds only shared state. Per-connection XOR compatibility is registered in
//! a narrow bridge keyed by Wireframe's server-allocated [`ConnectionId`] and
//! looked up when `before_send` runs for that connection's frame. The bridge
//! stores weak references, so a connection's state is never kept alive past
//! its own lifetime.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, Weak},
};

use tracing::warn;
use wireframe::{
    hooks::{ConnectionContext, WireframeProtocol},
    push::PushHandle,
    session::ConnectionId,
};

use crate::{
    transaction::{HEADER_LEN, parse_transaction},
    wireframe::{codec::HotlineFrame, compat::XorCompatibility},
};

/// Weak registry mapping Wireframe connection identifiers to XOR state.
///
/// The application's connection setup registers the weak reference and its
/// teardown removes it. Locks are held only for the map operation; no await
/// occurs while the lock is held.
#[derive(Default, Debug)]
pub struct ConnectionCompatBridge {
    entries: Mutex<HashMap<ConnectionId, Weak<XorCompatibility>>>,
}

impl ConnectionCompatBridge {
    /// Create an empty compatibility bridge.
    #[must_use]
    pub fn new() -> Self { Self::default() }

    /// Register the compatibility state for `connection_id`.
    ///
    /// Returns `true` when there was no previous entry for the identifier.
    pub fn register(&self, connection_id: ConnectionId, compat: &Arc<XorCompatibility>) -> bool {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        entries
            .insert(connection_id, Arc::downgrade(compat))
            .is_none()
    }

    /// Look up live compatibility state for `connection_id`.
    #[must_use]
    pub fn lookup(&self, connection_id: ConnectionId) -> Option<Arc<XorCompatibility>> {
        let entries = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        entries.get(&connection_id).and_then(Weak::upgrade)
    }

    /// Remove the registration for `connection_id`.
    pub fn remove(&self, connection_id: ConnectionId) {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        entries.remove(&connection_id);
    }

    /// Return the number of registered entries, including dead weak refs.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len()
    }

    /// Return whether the bridge currently holds no entries.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_empty()
    }
}

/// `WireframeProtocol` implementation for the Hotline protocol.
///
/// The adapter is shared by every connection. `before_send` looks up the
/// receiver's XOR state through [`ConnectionCompatBridge`] and applies the
/// receiver-specific transformation once to each outbound transaction frame.
/// If the connection identifier is missing or its state has been released, the
/// frame is marked invalid so the codec rejects it instead of writing unsafe
/// bytes.
#[derive(Clone, Default)]
pub struct HotlineProtocol {
    bridge: Arc<ConnectionCompatBridge>,
}

impl HotlineProtocol {
    /// Create a protocol adapter backed by `bridge`.
    #[must_use]
    pub const fn new(bridge: Arc<ConnectionCompatBridge>) -> Self { Self { bridge } }

    /// Return the shared compatibility bridge.
    #[must_use]
    pub const fn bridge(&self) -> &Arc<ConnectionCompatBridge> { &self.bridge }
}

impl WireframeProtocol for HotlineProtocol {
    type Frame = HotlineFrame;
    type ProtocolError = ();

    fn on_connection_setup(&self, _handle: PushHandle<Self::Frame>, ctx: &mut ConnectionContext) {
        if ctx.connection_id().is_none() {
            warn!("hotline connection setup missing server connection identifier");
        }
    }

    fn before_send(&self, frame: &mut Self::Frame, ctx: &mut ConnectionContext) {
        let HotlineFrame::OutboundTransaction(_) = frame else {
            return;
        };
        let Some(connection_id) = ctx.connection_id() else {
            warn!("outbound Hotline frame has no connection identifier; rejecting frame");
            mark_invalid(frame);
            return;
        };
        let Some(compat) = self.bridge.lookup(connection_id) else {
            warn!(
                ?connection_id,
                "outbound Hotline frame has no live compatibility state; rejecting frame"
            );
            mark_invalid(frame);
            return;
        };
        if let Err(error) = apply_xor_compat(frame, &compat) {
            warn!(
                ?error,
                ?connection_id,
                "failed to encode outbound Hotline frame"
            );
        }
    }

    fn on_command_end(&self, _ctx: &mut ConnectionContext) {}

    fn handle_error(&self, _error: Self::ProtocolError, _ctx: &mut ConnectionContext) {}

    fn stream_end_frame(&self, _ctx: &mut ConnectionContext) -> Option<Self::Frame> { None }
}

fn mark_invalid(frame: &mut HotlineFrame) {
    if let HotlineFrame::OutboundTransaction(bytes) = frame {
        *frame = HotlineFrame::Invalid(std::mem::take(bytes));
    }
}

/// Apply receiver-specific XOR transformation to an outbound transaction.
///
/// Non-transaction frames and disabled compatibility are left untouched. A
/// transaction that cannot be parsed or re-encoded is replaced with
/// [`HotlineFrame::Invalid`], which the Hotline encoder rejects.
fn apply_xor_compat(
    frame: &mut HotlineFrame,
    compat: &XorCompatibility,
) -> Result<(), &'static str> {
    let HotlineFrame::OutboundTransaction(bytes) = frame else {
        return Ok(());
    };
    if !compat.is_enabled() {
        return Ok(());
    }
    let Ok(tx) = parse_transaction(bytes) else {
        *frame = HotlineFrame::Invalid(std::mem::take(bytes));
        return Err("invalid Hotline transaction bytes");
    };
    let Ok(encoded) = compat.encode_payload(&tx.payload) else {
        *frame = HotlineFrame::Invalid(std::mem::take(bytes));
        return Err("failed to encode Hotline payload");
    };
    if encoded == tx.payload {
        return Ok(());
    }
    let mut header_buf = [0u8; HEADER_LEN];
    tx.header.write_bytes(&mut header_buf);
    let mut output = Vec::with_capacity(HEADER_LEN + encoded.len());
    output.extend_from_slice(&header_buf);
    output.extend_from_slice(&encoded);
    *frame = HotlineFrame::OutboundTransaction(output);
    Ok(())
}

#[cfg(test)]
mod tests {
    //! Tests for this module.

    use rstest::rstest;
    use wireframe::hooks::{ConnectionContext, WireframeProtocol};

    use super::*;
    use crate::{
        field_id::FieldId,
        transaction::{FrameHeader, Transaction, decode_params, encode_params},
        transaction_type::TransactionType,
        wireframe::test_helpers::xor_bytes,
    };

    fn outbound_tx(bytes: Vec<u8>) -> HotlineFrame { HotlineFrame::OutboundTransaction(bytes) }

    fn sample_transaction() -> (Transaction, Vec<u8>) {
        let payload =
            encode_params(&[(FieldId::Data, b"message".as_ref())]).expect("payload encodes");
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

    #[rstest]
    fn xor_compat_transforms_text_fields_once() {
        let (tx, bytes) = sample_transaction();
        let compat = XorCompatibility::enabled();
        let mut frame = outbound_tx(bytes);

        apply_xor_compat(&mut frame, &compat).expect("XOR encode succeeds");

        let HotlineFrame::OutboundTransaction(encoded) = frame else {
            panic!("expected outbound transaction");
        };
        let reply = parse_transaction(&encoded).expect("parse reply");
        assert_eq!(
            reply.header, tx.header,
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
}
