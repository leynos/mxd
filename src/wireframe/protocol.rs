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
#[path = "protocol_tests.rs"]
mod tests;
