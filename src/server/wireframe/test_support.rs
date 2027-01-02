//! Test-support seam for the production Wireframe application graph.
//!
//! Integration tests that exercise the real Wireframe lifecycle need the
//! same unbound server the daemon starts, without duplicating its route,
//! middleware, budget or handshake configuration. This module exposes the
//! production builder plus opt-in lifecycle observation and fault injection
//! used only by focused migration tests.

use std::{
    net::SocketAddr,
    pin::Pin,
    sync::{Arc, Mutex},
    time::Duration,
};

use wireframe::{
    app::{ConnectionView, Envelope, Handler},
    push::PushQueuesBuilder,
    session::{ConnectionId, SessionRegistry},
};

pub use super::HotlineServer;
use crate::{
    presence::PresenceRegistry,
    wireframe::{
        codec::HotlineFrame,
        context::{ConnectionRegistries, ConnectionState, ConnectionStateFactory},
        preamble::HotlinePreamble,
        protocol::{ConnectionCompatBridge, HotlineProtocol},
    },
};

/// Error returned by the test-support server builders.
#[derive(Debug, thiserror::Error)]
pub enum TestSupportError {
    /// The production application graph could not be assembled.
    #[error("failed to build production Wireframe application graph")]
    BuildApplication(#[source] anyhow::Error),
    /// The test lifecycle hooks could not be installed on the application.
    #[error("failed to install test lifecycle hooks")]
    InstallLifecycle(#[source] anyhow::Error),
}

/// Observed connection setup facts for focused lifecycle verification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionSetupRecord {
    /// Server-allocated connection identifier, when setup received one.
    pub connection_id: Option<ConnectionId>,
    /// Real peer address from the accepted socket, when available.
    pub peer_addr: Option<SocketAddr>,
    /// Negotiated Hotline preamble sub-version, when decoded.
    pub sub_version: Option<u16>,
    /// Whether setup produced a valid connection state.
    pub is_valid: bool,
}

/// Test-only setup transform invoked after state construction.
pub type SetupTransform = Arc<
    dyn Fn(ConnectionState) -> Pin<Box<dyn std::future::Future<Output = ConnectionState> + Send>>
        + Send
        + Sync,
>;

/// Test-only teardown observer invoked before production cleanup.
pub type TeardownObserver = Arc<
    dyn Fn(ConnectionId) -> Pin<Box<dyn std::future::Future<Output = ()> + Send>> + Send + Sync,
>;

/// Test-only controls applied to the production application graph.
#[derive(Clone, Default)]
pub struct LifecycleOptions {
    /// Optional delay or failure hook run after setup state construction.
    pub setup_transform: Option<SetupTransform>,
    /// Optional short preamble timeout for focused socket tests.
    pub handshake_timeout: Option<Duration>,
    /// Optional push-queue template for capacity and rate tests.
    pub push_queues: Option<PushQueuesBuilder<HotlineFrame>>,
    /// Optional teardown observer run before production cleanup.
    pub teardown_observer: Option<TeardownObserver>,
    /// When true, route handlers panic after middleware dispatch.
    pub panic_on_route: bool,
}

struct SetupInfo {
    connection_id: Option<ConnectionId>,
    peer_addr: Option<SocketAddr>,
    sub_version: Option<u16>,
    is_valid: bool,
}

type SetupObserver = Arc<dyn Fn(&SetupInfo) + Send + Sync>;

/// Build the production unbound Hotline server from explicit shared
/// dependencies.
///
/// # Errors
///
/// Returns an error when the production application graph cannot be built.
pub fn build_server(
    pool: crate::db::DbPool,
    argon2: Arc<argon2::Argon2<'static>>,
    presence: Arc<PresenceRegistry>,
) -> Result<HotlineServer, TestSupportError> {
    super::ApplicationBuilder {
        pool,
        argon2,
        presence,
    }
    .build_server()
    .map_err(TestSupportError::BuildApplication)
}

/// Build the production server with shared registries, lifecycle options and
/// setup recording.
///
/// # Errors
///
/// Returns an error when the production application graph cannot be built.
pub fn build_observed_server_with_options(
    pool: crate::db::DbPool,
    argon2: Arc<argon2::Argon2<'static>>,
    presence: Arc<PresenceRegistry>,
    options: LifecycleOptions,
) -> Result<ObservedHotlineServer, TestSupportError> {
    let setups = Arc::new(Mutex::new(Vec::new()));
    let observer_setups = Arc::clone(&setups);
    let observer: SetupObserver = Arc::new(move |info| {
        observer_setups
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(ConnectionSetupRecord {
                connection_id: info.connection_id,
                peer_addr: info.peer_addr,
                sub_version: info.sub_version,
                is_valid: info.is_valid,
            });
    });
    let sessions = Arc::new(SessionRegistry::<HotlineFrame>::new());
    let compat_bridge = Arc::new(ConnectionCompatBridge::new());
    let state_factory = ConnectionStateFactory::new(
        pool.clone(),
        argon2,
        Arc::clone(&presence),
        ConnectionRegistries::new(Arc::clone(&sessions), Arc::clone(&compat_bridge)),
    );
    let base = super::builder::base_app(
        HotlineProtocol::new(Arc::clone(&compat_bridge)),
        Arc::clone(&sessions),
    );
    let hooked = install_test_lifecycle(base, &state_factory, options.clone(), Some(observer))?;
    let queued = match options.push_queues {
        Some(template) => hooked.with_push_queues(template),
        None => hooked,
    };
    let handler: Handler<Envelope> = if options.panic_on_route {
        Arc::new(panicking_route_handler)
    } else {
        Arc::new(super::builder::noop_route_handler)
    };
    let finalized = super::builder::finalize_app(queued, pool, &handler)
        .map_err(TestSupportError::BuildApplication)?;
    let timeout = options
        .handshake_timeout
        .unwrap_or(crate::protocol::HANDSHAKE_TIMEOUT);
    let server = super::ApplicationBuilder::server_from_app(finalized, timeout);
    Ok(ObservedHotlineServer {
        server,
        sessions,
        compat_bridge,
        presence,
        setups,
    })
}

/// Build the production server with shared registries and setup recording.
///
/// # Errors
///
/// Returns an error when the production application graph cannot be built.
pub fn build_observed_server(
    pool: crate::db::DbPool,
    argon2: Arc<argon2::Argon2<'static>>,
    presence: Arc<PresenceRegistry>,
) -> Result<ObservedHotlineServer, TestSupportError> {
    build_observed_server_with_options(pool, argon2, presence, LifecycleOptions::default())
}

fn install_test_lifecycle(
    app: super::builder::HotlineApp,
    state_factory: &ConnectionStateFactory,
    options: LifecycleOptions,
    observer: Option<SetupObserver>,
) -> Result<super::builder::HotlineApp, TestSupportError> {
    let factory = state_factory.clone();
    let setup_transform = options.setup_transform;
    let teardown_observer = options.teardown_observer;
    let setup_app = app
        .on_connection_setup(move |view: ConnectionView<'static>| {
            let connection_factory = factory.clone();
            let transform = setup_transform.clone();
            let setup_observer = observer.clone();
            async move {
                let mut state = connection_factory.build(&view);
                if let Some(transform_fn) = transform {
                    state = transform_fn(state).await;
                }
                if let Some(record) = setup_observer.as_ref() {
                    record(&SetupInfo {
                        connection_id: view.connection_id(),
                        peer_addr: view.peer_addr(),
                        sub_version: view
                            .preamble::<HotlinePreamble>()
                            .map(|preamble| preamble.handshake().sub_version),
                        is_valid: state.is_valid(),
                    });
                }
                state
            }
        })
        .map_err(|error| TestSupportError::InstallLifecycle(anyhow::Error::from(error)))?;
    setup_app
        .on_connection_teardown(move |state: ConnectionState| {
            let teardown = teardown_observer.clone();
            async move {
                let mut owned = state;
                if let (Some(callback), Some(id)) = (teardown, owned.connection_id()) {
                    callback(id).await;
                }
                owned.cleanup();
            }
        })
        .map_err(|error| TestSupportError::InstallLifecycle(anyhow::Error::from(error)))
}

/// Route handler stub that panics to exercise caught handler failures.
fn panicking_route_handler<'request>(
    _: &'request Envelope,
    _: ConnectionView<'request>,
) -> Pin<Box<dyn Future<Output = ()> + Send + 'request>> {
    Box::pin(async { panic!("injected route handler panic") })
}

/// Production unbound server paired with the shared registries and setup
/// observations used by its immutable application graph.
pub struct ObservedHotlineServer {
    server: HotlineServer,
    sessions: Arc<SessionRegistry<HotlineFrame>>,
    compat_bridge: Arc<ConnectionCompatBridge>,
    presence: Arc<PresenceRegistry>,
    setups: Arc<Mutex<Vec<ConnectionSetupRecord>>>,
}

impl ObservedHotlineServer {
    /// Return the shared session registry used by outbound lookup.
    #[must_use]
    pub fn sessions(&self) -> Arc<SessionRegistry<HotlineFrame>> { Arc::clone(&self.sessions) }

    /// Return the shared compatibility bridge used by `before_send`.
    #[must_use]
    pub fn compat_bridge(&self) -> Arc<ConnectionCompatBridge> { Arc::clone(&self.compat_bridge) }

    /// Return the shared presence registry used by domain dispatch.
    #[must_use]
    pub fn presence(&self) -> Arc<PresenceRegistry> { Arc::clone(&self.presence) }

    /// Return a snapshot of recorded setup facts in observation order.
    ///
    /// Each record is appended after the setup hook completes, including any
    /// awaited setup transform. A delayed setup can therefore appear after a
    /// later connection; the order is completion/observation order rather than
    /// socket acceptance order.
    #[must_use]
    pub fn setups(&self) -> Vec<ConnectionSetupRecord> {
        self.setups
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Borrow the shared setup-record log for observation after moving the
    /// server into a lifecycle harness.
    ///
    /// The log preserves observation order (completion of the setup hook), not
    /// socket acceptance order; concurrent or delayed setups can be appended in
    /// any completion order.
    #[must_use]
    pub fn setups_handle(&self) -> Arc<Mutex<Vec<ConnectionSetupRecord>>> {
        Arc::clone(&self.setups)
    }

    /// Consume the observation wrapper and return the unbound server.
    #[must_use]
    pub fn into_server(self) -> HotlineServer { self.server }
}
