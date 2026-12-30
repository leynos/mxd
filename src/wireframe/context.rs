//! Per-connection state for Wireframe protocol handling.
//!
//! Alpha2 lends each connection a setup value through [`ConnectionView`];
//! [`ConnectionState`] owns the session, compatibility, real peer/context and
//! outbound identity. Invalid setup fails closed without domain registration.

use std::sync::Arc;

use tokio::sync::Mutex;
use wireframe::{
    app::ConnectionView,
    session::{ConnectionId, SessionRegistry},
};

use crate::{
    handler::{Context, Session},
    presence::PresenceRegistry,
    server::outbound::OutboundConnectionId,
    wireframe::{
        codec::HotlineFrame,
        compat::XorCompatibility,
        compat_policy::ClientCompatibility,
        connection::HandshakeMetadata,
        outbound::{WireframeOutboundConnection, WireframeOutboundMessaging},
        preamble::HotlinePreamble,
        protocol::ConnectionCompatBridge,
    },
};

/// Shared registries used to publish connection state for outbound delivery.
#[derive(Clone)]
pub struct ConnectionRegistries {
    sessions: Arc<SessionRegistry<HotlineFrame>>,
    compat_bridge: Arc<ConnectionCompatBridge>,
}

impl ConnectionRegistries {
    /// Create the session and compatibility registries used by one factory.
    #[must_use]
    pub const fn new(
        sessions: Arc<SessionRegistry<HotlineFrame>>,
        compat_bridge: Arc<ConnectionCompatBridge>,
    ) -> Self {
        Self {
            sessions,
            compat_bridge,
        }
    }
}

/// Shared dependencies used to construct and clean up connection state.
#[derive(Clone)]
pub struct ConnectionStateFactory {
    pool: crate::db::DbPool,
    argon2: Arc<argon2::Argon2<'static>>,
    presence: Arc<PresenceRegistry>,
    sessions: Arc<SessionRegistry<HotlineFrame>>,
    compat_bridge: Arc<ConnectionCompatBridge>,
}

impl ConnectionStateFactory {
    /// Build a factory from the shared application dependencies.
    #[must_use]
    pub fn new(
        pool: crate::db::DbPool,
        argon2: Arc<argon2::Argon2<'static>>,
        presence: Arc<PresenceRegistry>,
        registries: ConnectionRegistries,
    ) -> Self {
        Self {
            pool,
            argon2,
            presence,
            sessions: registries.sessions,
            compat_bridge: registries.compat_bridge,
        }
    }

    /// Create connection-owned state from the alpha2 setup view; missing
    /// preamble, peer or identifier yields fail-closed unregistered state.
    #[must_use]
    pub fn build(&self, view: &ConnectionView<'static>) -> ConnectionState {
        let Some(preamble) = view.preamble::<HotlinePreamble>() else {
            return ConnectionState::invalid();
        };
        let Some(peer) = view.peer_addr() else {
            return ConnectionState::invalid();
        };
        let Some(connection_id) = view.connection_id() else {
            return ConnectionState::invalid();
        };
        let outbound_id = OutboundConnectionId::new(connection_id.as_u64());
        let handshake = HandshakeMetadata::from(preamble.handshake());
        let xor = Arc::new(XorCompatibility::from_handshake(&handshake));
        let client = Arc::new(ClientCompatibility::from_handshake(&handshake));
        let context = Context {
            peer,
            pool: self.pool.clone(),
            argon2: Arc::clone(&self.argon2),
            presence: Arc::clone(&self.presence),
            presence_connection_id: outbound_id,
        };
        let outbound = Arc::new(WireframeOutboundConnection::new(
            outbound_id,
            Arc::clone(&self.sessions),
            Arc::clone(&self.presence),
        ));
        let messaging = WireframeOutboundMessaging::new(outbound_id, Arc::clone(&self.sessions));
        let registered = self.compat_bridge.register(connection_id, &xor);
        if !registered {
            tracing::warn!(
                ?connection_id,
                "replacing stale connection compatibility registration"
            );
        }
        let registration = ConnectionRegistration {
            connection_id,
            outbound,
            compat_bridge: Arc::clone(&self.compat_bridge),
        };
        ConnectionState {
            session: Mutex::new(Session::default()),
            context: Some(context),
            handshake,
            xor,
            client,
            outbound_id,
            messaging: Some(messaging),
            registration: Some(registration),
        }
    }
}

/// Per-connection state lent to handlers and middleware.
pub struct ConnectionState {
    session: Mutex<Session>,
    context: Option<Context>,
    handshake: HandshakeMetadata,
    xor: Arc<XorCompatibility>,
    client: Arc<ClientCompatibility>,
    outbound_id: OutboundConnectionId,
    messaging: Option<WireframeOutboundMessaging>,
    registration: Option<ConnectionRegistration>,
}

impl ConnectionState {
    /// Construct a fail-closed state with no domain registration.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn invalid() -> Self { Self::invalid_inner() }
    #[cfg(not(any(test, feature = "test-support")))]
    pub(crate) fn invalid() -> Self { Self::invalid_inner() }

    fn invalid_inner() -> Self {
        let handshake = HandshakeMetadata::default();
        let client = ClientCompatibility::from_handshake(&handshake);
        Self {
            session: Mutex::new(Session::default()),
            context: None,
            handshake,
            xor: Arc::new(XorCompatibility::disabled()),
            client: Arc::new(client),
            outbound_id: OutboundConnectionId::new(0),
            messaging: None,
            registration: None,
        }
    }

    /// Return whether setup validated all required connection inputs.
    #[must_use]
    pub const fn is_valid(&self) -> bool { self.registration.is_some() && self.context.is_some() }

    /// Borrow the session mutex for connection-scoped access.
    #[must_use]
    pub const fn session(&self) -> &Mutex<Session> { &self.session }

    /// Borrow the domain context carrying the real peer and shared deps.
    #[must_use]
    pub const fn context(&self) -> Option<&Context> { self.context.as_ref() }

    /// Return negotiated handshake metadata.
    #[must_use]
    pub const fn handshake(&self) -> &HandshakeMetadata { &self.handshake }

    /// Return XOR compatibility for this connection.
    #[must_use]
    pub const fn xor(&self) -> &Arc<XorCompatibility> { &self.xor }

    /// Return client compatibility policy for this connection.
    #[must_use]
    pub const fn client(&self) -> &Arc<ClientCompatibility> { &self.client }

    /// Return the outbound/presence identifier for this connection.
    #[must_use]
    pub const fn outbound_id(&self) -> OutboundConnectionId { self.outbound_id }

    /// Borrow the outbound connection adapter, when setup was valid.
    #[must_use]
    pub fn outbound(&self) -> Option<&WireframeOutboundConnection> {
        self.registration.as_ref().map(|r| r.outbound.as_ref())
    }

    /// Borrow the outbound messaging adapter, when setup was valid.
    #[must_use]
    pub const fn messaging(&self) -> Option<&WireframeOutboundMessaging> { self.messaging.as_ref() }

    /// Remove all registrations and fan out disconnect notifications once.
    pub fn cleanup(&mut self) {
        if let Some(registration) = self.registration.take() {
            registration.cleanup();
        }
    }

    /// Borrow the connection identifier when setup was valid.
    #[must_use]
    pub fn connection_id(&self) -> Option<ConnectionId> {
        self.registration.as_ref().map(|r| r.connection_id)
    }
}

impl Drop for ConnectionState {
    fn drop(&mut self) {
        if let Some(registration) = self.registration.take() {
            registration.begin_cleanup();
        }
    }
}

struct ConnectionRegistration {
    connection_id: ConnectionId,
    outbound: Arc<WireframeOutboundConnection>,
    compat_bridge: Arc<ConnectionCompatBridge>,
}

impl ConnectionRegistration {
    fn begin_cleanup(self) {
        self.compat_bridge.remove(self.connection_id);
        self.outbound.remove_and_notify();
    }

    fn cleanup(self) {
        self.compat_bridge.remove(self.connection_id);
        self.outbound.cleanup();
    }
}

#[cfg(test)]
mod tests {
    //! Tests for connection setup state and fail-closed handling.

    use std::net::SocketAddr;

    use rstest::rstest;
    use wireframe::{push::PushQueues, session::ConnectionId};

    use super::*;
    use crate::{
        presence::PresenceSnapshot,
        protocol::{PROTOCOL_ID, VERSION},
        wireframe::test_helpers::{dummy_pool, preamble_bytes},
    };

    fn factory() -> ConnectionStateFactory {
        ConnectionStateFactory::new(
            dummy_pool(),
            Arc::new(argon2::Argon2::default()),
            Arc::new(PresenceRegistry::default()),
            ConnectionRegistries::new(Arc::default(), Arc::default()),
        )
    }
    fn preamble_view() -> HotlinePreamble {
        HotlinePreamble::try_from(preamble_bytes(*PROTOCOL_ID, *b"CHAT", VERSION, 7))
            .expect("valid preamble")
    }
    fn full_view(id: u64, peer: &str) -> ConnectionView<'static> {
        let peer: SocketAddr = peer.parse().expect("valid addr");
        let view = ConnectionView::detached()
            .with_connection_id(ConnectionId::new(id))
            .with_peer_addr(Some(peer));
        view.with_preamble(preamble_view())
    }

    #[rstest]
    fn valid_setup_state_registers_compat_and_starts_unauthenticated() {
        let factory = factory();
        let peer: SocketAddr = "127.0.0.1:9000".parse().expect("valid addr");
        let state = factory.build(&full_view(4, "127.0.0.1:9000"));
        assert!(state.is_valid(), "valid inputs must produce valid state");
        let context = state.context().expect("valid context");
        assert_eq!(context.peer, peer, "state must retain the real peer");
        assert_eq!(state.handshake().sub_version, 7, "metadata must match");
        assert!(
            factory.compat_bridge.lookup(ConnectionId::new(4)).is_some(),
            "valid setup must register the compatibility bridge entry"
        );
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        runtime.block_on(async {
            let session = state.session().lock().await;
            assert!(
                session.user_id.is_none(),
                "connection starts unauthenticated"
            );
        });
    }
    #[rstest]
    #[case(Some(5), Some("127.0.0.1:9001"), false)]
    #[case(Some(7), None, true)]
    #[case(None, Some("127.0.0.1:9003"), true)]
    fn missing_setup_inputs_fail_closed_without_registration(
        #[case] id: Option<u64>,
        #[case] peer: Option<&str>,
        #[case] with_preamble: bool,
    ) {
        let factory = factory();
        let mut view = ConnectionView::detached();
        if let Some(value) = id {
            view = view.with_connection_id(ConnectionId::new(value));
        }
        if let Some(addr) = peer {
            view = view.with_peer_addr(Some(addr.parse().expect("peer")));
        }
        if with_preamble {
            view = view.with_preamble(preamble_view());
        }
        let state = factory.build(&view);
        assert!(!state.is_valid(), "missing input must fail closed");
        assert!(state.context().is_none(), "invalid state has no context");
        assert!(state.outbound().is_none(), "invalid state has no outbound");
        if let Some(value) = id {
            assert!(
                factory
                    .compat_bridge
                    .lookup(ConnectionId::new(value))
                    .is_none(),
                "invalid setup must not register a bridge entry"
            );
        }
    }
    #[rstest]
    fn cleanup_and_drop_release_registrations_at_most_once() {
        let factory = factory();
        for (id, peer, use_cleanup) in [
            (9_u64, "127.0.0.1:9004", true),
            (6_u64, "127.0.0.1:9002", false),
        ] {
            let mut state = factory.build(&full_view(id, peer));
            let outbound_id = state.outbound_id();
            let (_queues, handle) = PushQueues::<HotlineFrame>::builder()
                .high_capacity(1)
                .low_capacity(1)
                .build()
                .expect("push queues");
            assert!(
                state
                    .outbound()
                    .expect("valid state has outbound")
                    .register_handle(&handle),
                "valid state must accept the published handle"
            );
            factory
                .presence
                .upsert(PresenceSnapshot {
                    connection_id: outbound_id,
                    user_id: 7,
                    display_name: "alice".to_owned(),
                    icon_id: 0,
                    status_flags: 0,
                })
                .expect("presence snapshot");
            let key = ConnectionId::new(id);
            assert!(
                factory.compat_bridge.lookup(key).is_some(),
                "valid setup must register the compatibility bridge entry"
            );
            if use_cleanup {
                state.cleanup();
                state.cleanup();
                drop(state);
            } else {
                drop(state);
            }
            assert!(
                factory.compat_bridge.lookup(key).is_none(),
                "cleanup or drop must release the bridge registration"
            );
            assert!(
                factory.sessions.get(&key).is_none(),
                "cleanup or drop must release the session handle"
            );
            assert!(
                factory.presence.snapshot_for_user_id(7).is_none(),
                "cleanup or drop must release presence state"
            );
        }
    }
}
