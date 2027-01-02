//! Test context helpers for the outbound Hotline protocol adapter tests.
//!
//! Upstream `wireframe` 0.4.0-alpha2 keeps `ConnectionContext::with_published_id`
//! crate-private, so a `ConnectionId` can only reach a `ConnectionContext`
//! through a real server. These helpers capture the genuine context published
//! during `on_connection_setup` and pair it with a live compatibility
//! registration, letting the identity-bearing `before_send` cases run through
//! the production hook.

use std::{
    net::{Ipv4Addr, SocketAddr, TcpListener as StdTcpListener},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use tokio::net::TcpStream;
use wireframe::{
    app::{Envelope, WireframeApp},
    hooks::{ConnectionContext, WireframeProtocol},
    push::PushHandle,
    serializer::BincodeSerializer,
    server::WireframeServer,
    session::ConnectionId,
};
use wireframe_testing::spawn_wireframe_server_on;

use super::super::{ConnectionCompatBridge, HotlineProtocol, XorCompatibility};
use crate::wireframe::codec::{HotlineFrame, HotlineFrameCodec};

/// Register enabled XOR compatibility for `connection_id` and assert it is new.
fn register_live_compat(
    bridge: &ConnectionCompatBridge,
    connection_id: ConnectionId,
) -> Arc<XorCompatibility> {
    let compat = Arc::new(XorCompatibility::enabled());
    assert!(
        bridge.register(connection_id, &compat),
        "registration must report a new entry"
    );
    compat
}

/// Return the published connection identifier from `ctx`.
pub(super) fn published_id(ctx: &ConnectionContext) -> ConnectionId {
    ctx.connection_id()
        .expect("published context carries a connection identifier")
}

/// Minimal protocol that records the context Wireframe publishes at setup.
struct ContextCapturingProtocol {
    captured: Arc<Mutex<Option<ConnectionContext>>>,
}

impl WireframeProtocol for ContextCapturingProtocol {
    type Frame = HotlineFrame;
    type ProtocolError = ();

    fn on_connection_setup(&self, _handle: PushHandle<Self::Frame>, ctx: &mut ConnectionContext) {
        *self
            .captured
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(ctx.clone());
    }
}

/// Return the `ConnectionContext` a real Wireframe server publishes at setup.
///
/// `ConnectionContext::default()` has no connection identifier, and upstream
/// offers no public constructor that attaches one. Running one connection
/// through a minimal server captures the genuine context, including its
/// server-allocated `ConnectionId`, so the identity-bearing `before_send`
/// branches can be driven directly.
pub(super) async fn published_connection_context() -> ConnectionContext {
    let captured: Arc<Mutex<Option<ConnectionContext>>> = Arc::new(Mutex::new(None));
    let protocol = ContextCapturingProtocol {
        captured: Arc::clone(&captured),
    };
    let app: WireframeApp<BincodeSerializer, (), Envelope, HotlineFrameCodec> =
        WireframeApp::default().with_protocol(protocol);
    let listener = StdTcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
        .expect("reserve loopback listener");
    let addr = listener.local_addr().expect("listener address");
    let mut running = spawn_wireframe_server_on(WireframeServer::from_app(app), listener)
        .await
        .expect("start minimal Wireframe server");
    let client = TcpStream::connect(addr)
        .await
        .expect("connect to minimal Wireframe server");
    let deadline = Instant::now() + Duration::from_secs(5);
    let context = loop {
        let ready = captured
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if let Some(context) = ready {
            break context;
        }
        assert!(
            Instant::now() < deadline,
            "connection setup did not publish a context within the wait budget"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    drop(client);
    running.shutdown().await.expect("shut down minimal server");
    assert!(
        context.connection_id().is_some(),
        "server-published context must carry a connection identifier"
    );
    context
}

/// Published context with a live compatibility registration and the protocol
/// whose bridge entry it backs.
pub(super) struct LiveProtocol {
    pub(super) ctx: ConnectionContext,
    pub(super) bridge: Arc<ConnectionCompatBridge>,
    pub(super) protocol: HotlineProtocol,
    // The bridge holds only a weak reference, so the test keeps the
    // registration alive for the whole case.
    _compat: Arc<XorCompatibility>,
}

/// Build a published context with a live XOR registration and its protocol.
pub(super) async fn live_protocol_and_context() -> LiveProtocol {
    let ctx = published_connection_context().await;
    let id = published_id(&ctx);
    let bridge = Arc::new(ConnectionCompatBridge::new());
    let compat = register_live_compat(&bridge, id);
    let protocol = HotlineProtocol::new(Arc::clone(&bridge));
    LiveProtocol {
        ctx,
        bridge,
        protocol,
        _compat: compat,
    }
}
