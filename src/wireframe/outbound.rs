//! Wireframe outbound messaging adapter.
//!
//! This module maps domain transactions onto Wireframe push handles stored in
//! the shared [`SessionRegistry`]. Wireframe owns connection identifiers and
//! publishes each connection's handle under its [`ConnectionId`]; the adapter
//! only translates the domain [`OutboundConnectionId`] to that identifier.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use async_trait::async_trait;
use tracing::warn;
use wireframe::{
    push::{PushError, PushHandle, PushPolicy, PushPriority},
    session::{ConnectionId, SessionRegistry},
};

use crate::{
    presence::{PresenceRegistry, build_notify_delete_user},
    server::outbound::{
        OutboundConnectionId,
        OutboundError,
        OutboundMessaging,
        OutboundPriority,
        OutboundTarget,
    },
    transaction::Transaction,
    wireframe::codec::HotlineFrame,
};

/// Per-connection outbound state and disconnect cleanup.
///
/// The Wireframe connection runtime publishes the push handle before
/// connection setup, so this value does not allocate an identifier or store a
/// second handle table. It owns the at-most-once cleanup of the connection's
/// registry entry and presence snapshot, including the `302` disconnect
/// notification fan-out.
pub struct WireframeOutboundConnection {
    id: OutboundConnectionId,
    sessions: Arc<SessionRegistry<HotlineFrame>>,
    presence: Arc<PresenceRegistry>,
    cleaned: AtomicBool,
}

impl WireframeOutboundConnection {
    /// Create outbound state for a connection.
    #[must_use]
    pub const fn new(
        id: OutboundConnectionId,
        sessions: Arc<SessionRegistry<HotlineFrame>>,
        presence: Arc<PresenceRegistry>,
    ) -> Self {
        Self {
            id,
            sessions,
            presence,
            cleaned: AtomicBool::new(false),
        }
    }

    /// Return the outbound connection identifier.
    #[must_use]
    pub const fn id(&self) -> OutboundConnectionId { self.id }

    /// Return the Wireframe connection identifier for this connection.
    #[must_use]
    pub const fn connection_id(&self) -> ConnectionId { ConnectionId::new(self.id.as_u64()) }

    /// Publish a push handle for this connection.
    ///
    /// Production code relies on Wireframe's connection publication before
    /// setup; this helper is retained for unit fixtures that drive the
    /// messaging adapter directly.
    pub fn register_handle(&self, handle: &PushHandle<HotlineFrame>) -> bool {
        let inserted = self.sessions.insert(self.connection_id(), handle);
        if !inserted {
            warn!(
                connection_id = self.id.as_u64(),
                "outbound push handle already registered"
            );
        }
        inserted
    }

    /// Remove the connection's registrations and deliver disconnect fan-out.
    ///
    /// Cleanup runs at most once. Registration removal and the non-blocking
    /// fan-out complete synchronously, so cancellation cannot leave stale
    /// entries or half-delivered notifications.
    pub fn cleanup(&self) {
        let Some(plan) = self.take_disconnect_plan() else {
            return;
        };
        push_disconnect_notifications(&self.sessions, plan);
    }

    /// Remove the connection's registrations without delivering fan-out.
    ///
    /// Returns the queued disconnect plan when a presence snapshot was
    /// removed. Removal of the session handle always happens on the first call,
    /// even when no presence snapshot exists.
    fn take_disconnect_plan(&self) -> Option<DisconnectPlan> {
        if self.cleaned.swap(true, Ordering::AcqRel) {
            return None;
        }
        self.sessions.remove(&self.connection_id());
        let removal = self.presence.remove(self.id)?;
        let user_id = removal.departed.user_id;
        let bytes = match build_notify_delete_user(user_id) {
            Ok(message) => message.to_bytes(),
            Err(error) => {
                warn!(?error, user_id, "failed to encode notify-delete-user");
                return None;
            }
        };
        Some(DisconnectPlan {
            peer_ids: removal.remaining_peer_ids,
            bytes,
        })
    }

    /// Synchronously remove registrations and deliver best-effort fan-out.
    ///
    /// `Drop` uses this path for connections whose task was aborted before
    /// asynchronous teardown could run. Removal of the session handle and
    /// presence snapshot and the non-blocking `302` fan-out all happen before
    /// returning, so stale registrations cannot survive.
    pub(crate) fn remove_and_notify(&self) {
        let Some(plan) = self.take_disconnect_plan() else {
            return;
        };
        push_disconnect_notifications(&self.sessions, plan);
    }
}

impl Drop for WireframeOutboundConnection {
    fn drop(&mut self) { self.remove_and_notify(); }
}

struct DisconnectPlan {
    peer_ids: Vec<OutboundConnectionId>,
    bytes: Vec<u8>,
}

fn push_disconnect_notifications(sessions: &SessionRegistry<HotlineFrame>, plan: DisconnectPlan) {
    let frame = HotlineFrame::OutboundTransaction(plan.bytes);
    for connection_id in plan.peer_ids {
        let Some(handle) = sessions.get(&ConnectionId::new(connection_id.as_u64())) else {
            continue;
        };
        if let Err(error) = try_push_frame(&handle, frame.clone(), PushPriority::High) {
            warn!(
                ?error,
                target = connection_id.as_u64(),
                "disconnect push failed"
            );
        }
    }
}

fn try_push_frame(
    handle: &PushHandle<HotlineFrame>,
    frame: HotlineFrame,
    priority: PushPriority,
) -> Result<(), OutboundError> {
    handle
        .try_push(frame, priority, PushPolicy::ReturnErrorIfFull)
        .map_err(map_push_error)
}

/// Wireframe implementation of outbound messaging over the shared registry.
#[derive(Clone)]
pub struct WireframeOutboundMessaging {
    current_id: OutboundConnectionId,
    sessions: Arc<SessionRegistry<HotlineFrame>>,
}

impl WireframeOutboundMessaging {
    /// Create a messaging adapter for one connection and the shared registry.
    #[must_use]
    pub const fn new(
        current_id: OutboundConnectionId,
        sessions: Arc<SessionRegistry<HotlineFrame>>,
    ) -> Self {
        Self {
            current_id,
            sessions,
        }
    }

    /// Return the outbound identifier for the current connection.
    #[must_use]
    pub const fn connection_id(&self) -> OutboundConnectionId { self.current_id }

    fn handle_for(&self, target: OutboundTarget) -> Option<PushHandle<HotlineFrame>> {
        let id = match target {
            OutboundTarget::Current => self.current_id,
            OutboundTarget::Connection(id) => id,
        };
        self.sessions.get(&ConnectionId::new(id.as_u64()))
    }

    async fn push_frame(
        handle: &PushHandle<HotlineFrame>,
        frame: HotlineFrame,
        priority: OutboundPriority,
    ) -> Result<(), OutboundError> {
        let result = match priority {
            OutboundPriority::High => handle.push_high_priority(frame).await,
            OutboundPriority::Low => handle.push_low_priority(frame).await,
        };
        result.map_err(map_push_error)
    }
}

#[async_trait]
impl OutboundMessaging for WireframeOutboundMessaging {
    async fn push(
        &self,
        target: OutboundTarget,
        message: Transaction,
        priority: OutboundPriority,
    ) -> Result<(), OutboundError> {
        let Some(handle) = self.handle_for(target) else {
            return Err(OutboundError::TargetUnavailable);
        };
        let frame = HotlineFrame::OutboundTransaction(message.to_bytes());
        Self::push_frame(&handle, frame, priority).await
    }

    async fn broadcast(
        &self,
        message: Transaction,
        priority: OutboundPriority,
    ) -> Result<(), OutboundError> {
        let handles = self.sessions.active_handles();
        if handles.is_empty() {
            return Err(OutboundError::TargetUnavailable);
        }
        let frame = HotlineFrame::OutboundTransaction(message.to_bytes());
        let mut first_error = None;
        let push_priority = match priority {
            OutboundPriority::High => PushPriority::High,
            OutboundPriority::Low => PushPriority::Low,
        };
        for (_, handle) in handles {
            if let Err(error) = try_push_frame(&handle, frame.clone(), push_priority) {
                // Keep delivering to healthy receivers; report the first error
                // so callers still learn that the broadcast was incomplete.
                first_error.get_or_insert(error);
            }
        }
        first_error.map_or(Ok(()), Err)
    }
}

const fn map_push_error(error: PushError) -> OutboundError {
    match error {
        PushError::QueueFull => OutboundError::QueueFull,
        PushError::RateLimited => OutboundError::RateLimited,
        PushError::FrameTooLarge { size, max } => OutboundError::FrameTooLarge { size, max },
        // A closed lane and unknown future push errors both mean messaging
        // cannot be delivered, so callers see one stable closed-queue failure.
        _ => OutboundError::QueueClosed,
    }
}

#[cfg(test)]
#[path = "outbound_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "outbound_cleanup_tests.rs"]
mod outbound_cleanup_tests;
