//! Wireframe outbound messaging adapter.
//!
//! This module implements the outbound messaging trait for the wireframe
//! transport, mapping domain transactions to wireframe push queues.

use std::sync::{
    Arc,
    OnceLock,
    atomic::{AtomicU64, Ordering},
};

use async_trait::async_trait;
use tracing::warn;
use wireframe::{
    push::{PushError, PushHandle},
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
};

/// Shared registry for mapping outbound connection identifiers to push handles.
pub struct WireframeOutboundRegistry {
    /// Allocates stable identifiers for registered outbound connections.
    next_id: AtomicU64,
    /// Tracks push handles by connection identifier for notifications.
    sessions: SessionRegistry<Vec<u8>>,
}

impl Default for WireframeOutboundRegistry {
    fn default() -> Self {
        Self {
            next_id: AtomicU64::new(1),
            sessions: SessionRegistry::default(),
        }
    }
}

impl WireframeOutboundRegistry {
    /// Allocate a new outbound connection identifier.
    #[must_use]
    pub fn allocate_id(&self) -> OutboundConnectionId {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        OutboundConnectionId::new(id)
    }

    /// Registers the push handle used for this connection.
    fn insert(&self, id: OutboundConnectionId, handle: &PushHandle<Vec<u8>>) {
        self.sessions.insert(ConnectionId::new(id.as_u64()), handle);
    }

    /// Stops routing new messages to a disconnected connection.
    fn remove(&self, id: OutboundConnectionId) {
        self.sessions.remove(&ConnectionId::new(id.as_u64()));
    }

    /// Looks up a live push handle by connection identifier.
    fn handle_for(&self, id: OutboundConnectionId) -> Option<PushHandle<Vec<u8>>> {
        self.sessions.get(&ConnectionId::new(id.as_u64()))
    }

    /// Returns the handles that can still receive outbound messages.
    fn active_handles(&self) -> Vec<PushHandle<Vec<u8>>> {
        self.sessions
            .active_handles()
            .into_iter()
            .map(|(_, handle)| handle)
            .collect()
    }
}

/// Per-connection outbound state for wireframe messaging.
pub struct WireframeOutboundConnection {
    /// Identity used to route notifications and remove presence.
    id: OutboundConnectionId,
    /// Shared registry used to find recipients for pushes.
    registry: Arc<WireframeOutboundRegistry>,
    /// Presence state updated when this connection disconnects.
    presence: Arc<PresenceRegistry>,
    /// Runtime used to send notifications when construction occurs outside a runtime.
    runtime_handle: Option<tokio::runtime::Handle>,
    /// Handle installed after the Wireframe connection is ready.
    handle: OnceLock<PushHandle<Vec<u8>>>,
}

impl WireframeOutboundConnection {
    /// Create a new outbound connection state.
    #[must_use]
    pub fn new(
        id: OutboundConnectionId,
        registry: Arc<WireframeOutboundRegistry>,
        presence: Arc<PresenceRegistry>,
    ) -> Self {
        Self::new_with_runtime_handle(
            id,
            registry,
            presence,
            tokio::runtime::Handle::try_current().ok(),
        )
    }

    /// Create a new outbound connection state with an explicit runtime handle.
    #[must_use]
    pub const fn new_with_runtime_handle(
        id: OutboundConnectionId,
        registry: Arc<WireframeOutboundRegistry>,
        presence: Arc<PresenceRegistry>,
        runtime_handle: Option<tokio::runtime::Handle>,
    ) -> Self {
        Self {
            id,
            registry,
            presence,
            runtime_handle,
            handle: OnceLock::new(),
        }
    }

    /// Return the outbound connection identifier.
    #[must_use]
    pub const fn id(&self) -> OutboundConnectionId { self.id }

    /// Register the push handle for this connection.
    pub fn register_handle(&self, handle: &PushHandle<Vec<u8>>) {
        if self.handle.set(handle.clone()).is_err() {
            warn!("outbound push handle already registered");
            return;
        }
        self.registry.insert(self.id, handle);
    }

    /// Returns the installed handle once connection setup completes.
    fn handle(&self) -> Option<PushHandle<Vec<u8>>> { self.handle.get().cloned() }

    /// Registry shared by this outbound connection.
    fn registry(&self) -> &WireframeOutboundRegistry { &self.registry }

    /// Removes this peer and returns recipients plus the encoded notice.
    fn take_disconnect_notification(&self) -> Option<(i32, Vec<OutboundConnectionId>, Vec<u8>)> {
        let removal_result = self.presence.remove(self.id);
        self.registry.remove(self.id);
        let removal = removal_result?;
        let user_id = removal.departed.user_id;
        let encoded_message = build_notify_delete_user(user_id).map_err(|error| {
            warn!(?error, user_id, "failed to encode notify-delete-user");
        });
        let message = encoded_message.ok()?;
        Some((user_id, removal.remaining_peer_ids, message.to_bytes()))
    }

    /// Starts notification delivery after disconnect state is recorded.
    fn spawn_disconnect_notification(
        &self,
        registry: Arc<WireframeOutboundRegistry>,
        peer_ids: Vec<OutboundConnectionId>,
        bytes: Vec<u8>,
    ) {
        let Some(runtime_handle) = &self.runtime_handle else {
            warn!("no runtime handle available for disconnect notification");
            return;
        };
        runtime_handle.spawn(async move {
            push_disconnect_notifications(registry, peer_ids, bytes).await;
        });
    }
}

impl Drop for WireframeOutboundConnection {
    fn drop(&mut self) {
        let Some((_user_id, peer_ids, bytes)) = self.take_disconnect_notification() else {
            return;
        };
        let registry = Arc::clone(&self.registry);
        self.spawn_disconnect_notification(registry, peer_ids, bytes);
    }
}

/// Sends a disconnect notice to each remaining peer.
async fn push_disconnect_notifications(
    registry: Arc<WireframeOutboundRegistry>,
    peer_ids: Vec<OutboundConnectionId>,
    bytes: Vec<u8>,
) {
    for connection_id in peer_ids {
        push_disconnect_notification(&registry, connection_id, &bytes).await;
    }
}

/// Pushes one encoded disconnect notice to a registered connection.
async fn push_disconnect_notification(
    registry: &WireframeOutboundRegistry,
    connection_id: OutboundConnectionId,
    bytes: &[u8],
) {
    let Some(handle) = registry.handle_for(connection_id) else {
        return;
    };
    if let Err(error) = handle.push_high_priority(bytes.to_vec()).await {
        warn!(
            ?error,
            target = connection_id.as_u64(),
            "disconnect push failed"
        );
    }
}

/// Wireframe implementation of outbound messaging.
#[derive(Clone)]
pub struct WireframeOutboundMessaging {
    /// Keeps connection state alive for each messaging adapter clone.
    connection: Arc<WireframeOutboundConnection>,
}

impl WireframeOutboundMessaging {
    /// Create a new wireframe outbound messaging adapter.
    #[must_use]
    pub const fn new(connection: Arc<WireframeOutboundConnection>) -> Self { Self { connection } }

    /// Return the outbound identifier for the current connection.
    #[must_use]
    pub fn connection_id(&self) -> OutboundConnectionId { self.connection.id() }

    /// Sends bytes through the connection push handle.
    async fn push_bytes(
        handle: &PushHandle<Vec<u8>>,
        bytes: Vec<u8>,
        priority: OutboundPriority,
    ) -> Result<(), OutboundError> {
        let result = match priority {
            OutboundPriority::High => handle.push_high_priority(bytes).await,
            OutboundPriority::Low => handle.push_low_priority(bytes).await,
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
        let maybe_handle = match target {
            OutboundTarget::Current => self.connection.handle(),
            OutboundTarget::Connection(id) => self.connection.registry().handle_for(id),
        };
        let Some(handle) = maybe_handle else {
            return Err(OutboundError::TargetUnavailable);
        };
        Self::push_bytes(&handle, message.to_bytes(), priority).await
    }

    async fn broadcast(
        &self,
        message: Transaction,
        priority: OutboundPriority,
    ) -> Result<(), OutboundError> {
        let handles = self.connection.registry().active_handles();
        if handles.is_empty() {
            return Err(OutboundError::TargetUnavailable);
        }
        let bytes = message.to_bytes();
        for handle in handles {
            Self::push_bytes(&handle, bytes.clone(), priority).await?;
        }
        Ok(())
    }
}

/// Converts Wireframe queue failures into stable application errors.
const fn map_push_error(error: PushError) -> OutboundError {
    match error {
        PushError::QueueFull => OutboundError::QueueFull,
        _ => OutboundError::QueueClosed,
    }
}

#[cfg(test)]
#[path = "outbound_tests.rs"]
mod tests;
