//! Narrow shared builder for the production Wireframe application graph.
//!
//! The application is constructed once per server from shared dependencies and
//! then prepared immutably by Wireframe. Connection-specific state is produced
//! by the alpha2 setup hook from the accepted preamble, real peer address and
//! published connection identifier.

use std::{
    future::Future,
    net::SocketAddr,
    num::NonZeroUsize,
    pin::Pin,
    sync::Arc,
    time::Duration,
};

use anyhow::{Context, Result, anyhow};
use argon2::Argon2;
use tokio::sync::oneshot;
use wireframe::{
    app::{
        BudgetBytes,
        ConnectionView,
        Envelope,
        Handler,
        MemoryBudgets,
        MessageAssemblyConfig,
        WireframeApp,
    },
    message_assembler::MESSAGE_ASSEMBLY_ENTRY_OVERHEAD_BYTES,
    serializer::BincodeSerializer,
    server::{Bound, PrebuiltAppFactory, ServerShutdown, Unbound, WireframeServer},
    session::SessionRegistry,
};

use super::AppFactoryError;
use crate::{
    db::DbPool,
    presence::PresenceRegistry,
    protocol,
    transaction::IO_TIMEOUT,
    wireframe::{
        codec::{HotlineFrame, HotlineFrameCodec},
        context::{ConnectionRegistries, ConnectionState, ConnectionStateFactory},
        handshake,
        message_assembly::{HOTLINE_LOGICAL_MESSAGE_BYTES, HotlineMessageAssembler},
        preamble::HotlinePreamble,
        protocol::{ConnectionCompatBridge, HotlineProtocol},
        route_ids::{FALLBACK_ROUTE_ID, ROUTE_IDS},
        router::WireframeRouter,
        routes::{TransactionMiddleware, TransactionMiddlewareConfig},
    },
};

/// Production Wireframe application type with connection-owned state.
pub(crate) type HotlineApp =
    WireframeApp<BincodeSerializer, ConnectionState, Envelope, HotlineFrameCodec>;

/// Server type returned by the production builder before binding.
pub type HotlineServer = WireframeServer<
    PrebuiltAppFactory<BincodeSerializer, ConnectionState, Envelope, HotlineFrameCodec>,
    HotlinePreamble,
    Unbound,
    BincodeSerializer,
    ConnectionState,
    Envelope,
    HotlineFrameCodec,
>;

/// Bound production server type.
pub(crate) type HotlineBoundServer = WireframeServer<
    PrebuiltAppFactory<BincodeSerializer, ConnectionState, Envelope, HotlineFrameCodec>,
    HotlinePreamble,
    Bound,
    BincodeSerializer,
    ConnectionState,
    Envelope,
    HotlineFrameCodec,
>;

const AGGREGATE_BUDGET_BYTES: usize =
    match HOTLINE_LOGICAL_MESSAGE_BYTES.checked_add(MESSAGE_ASSEMBLY_ENTRY_OVERHEAD_BYTES) {
        Some(bytes) => bytes,
        None => panic!("Hotline aggregate assembly budget overflowed usize"),
    };

/// Build explicit Wireframe memory budgets for the Hotline adapter.
#[must_use]
pub(crate) const fn explicit_memory_budgets() -> MemoryBudgets {
    let per_message = BudgetBytes::new(non_zero(HOTLINE_LOGICAL_MESSAGE_BYTES));
    let aggregate = BudgetBytes::new(non_zero(AGGREGATE_BUDGET_BYTES));
    MemoryBudgets::new(per_message, aggregate, aggregate)
}

/// Build explicit protocol-level message-assembly limits for Hotline.
#[must_use]
pub(crate) const fn explicit_message_assembly_config() -> MessageAssemblyConfig {
    MessageAssemblyConfig::new()
        .with_max_message_size(non_zero(HOTLINE_LOGICAL_MESSAGE_BYTES))
        .with_expiry(IO_TIMEOUT)
        .with_max_concurrent_assemblies(non_zero(1))
}

/// Convert a positive byte/count value to [`NonZeroUsize`] in const context.
const fn non_zero(raw: usize) -> NonZeroUsize {
    match NonZeroUsize::new(raw) {
        Some(value) => value,
        None => panic!("expected a strictly positive Hotline assembly limit"),
    }
}

/// Assemble the immutable base application shared by production and tests.
pub(crate) fn base_app(
    protocol: HotlineProtocol,
    sessions: Arc<SessionRegistry<HotlineFrame>>,
) -> HotlineApp {
    HotlineApp::default()
        .with_session_registry(sessions)
        .fragmentation(None)
        .memory_budgets(explicit_memory_budgets())
        .message_assembly(explicit_message_assembly_config())
        .with_message_assembler(HotlineMessageAssembler::new())
        .with_protocol(protocol)
}

/// Wrap middleware and register placeholder routes for every Hotline route.
pub(crate) fn finalize_app(
    app: HotlineApp,
    pool: DbPool,
    handler: &Handler<Envelope>,
) -> Result<HotlineApp> {
    let wrapped_app = app.wrap(TransactionMiddleware::new(TransactionMiddlewareConfig {
        router: WireframeRouter::new(),
        pool,
    }))?;
    let fallback_app = wrapped_app.route(FALLBACK_ROUTE_ID, handler.clone())?;
    ROUTE_IDS
        .iter()
        .try_fold(fallback_app, |acc, id| acc.route(*id, handler.clone()))
        .context("failed to register Hotline route handlers")
}

/// Route handler stub that performs no work.
pub(crate) fn noop_route_handler<'request>(
    _: &'request Envelope,
    _: ConnectionView<'request>,
) -> Pin<Box<dyn Future<Output = ()> + Send + 'request>> {
    Box::pin(async {})
}

fn install_connection_lifecycle(
    app: HotlineApp,
    state_factory: ConnectionStateFactory,
) -> Result<HotlineApp> {
    let setup_factory = state_factory;
    let setup_app = app
        .on_connection_setup(move |view: ConnectionView<'static>| {
            let connection_factory = setup_factory.clone();
            async move { connection_factory.build(&view) }
        })
        .context("failed to install wireframe connection setup")?;
    setup_app
        .on_connection_teardown(|state: ConnectionState| async move {
            let mut owned_state = state;
            owned_state.cleanup();
        })
        .context("failed to install wireframe connection teardown")
}

/// Shared dependencies used to build one immutable application.
pub(crate) struct ApplicationBuilder {
    /// Database connection pool shared by all connections.
    pub(crate) pool: DbPool,
    /// Shared Argon2 instance for password hashing.
    pub(crate) argon2: Arc<Argon2<'static>>,
    /// Shared presence registry.
    pub(crate) presence: Arc<PresenceRegistry>,
}

impl ApplicationBuilder {
    /// Build the production application once from the shared dependencies.
    pub(crate) fn build_app(&self) -> Result<HotlineApp> {
        let sessions = Arc::new(SessionRegistry::<HotlineFrame>::new());
        let compat_bridge = Arc::new(ConnectionCompatBridge::new());
        let factory = self.state_factory(Arc::clone(&sessions), Arc::clone(&compat_bridge));
        Self::build_app_with_state_factory(
            factory,
            HotlineProtocol::new(compat_bridge),
            self.pool.clone(),
            sessions,
        )
    }

    /// Build an application with an explicit state factory.
    pub(crate) fn build_app_with_state_factory(
        state_factory: ConnectionStateFactory,
        protocol: HotlineProtocol,
        pool: DbPool,
        sessions: Arc<SessionRegistry<HotlineFrame>>,
    ) -> Result<HotlineApp> {
        let app = base_app(protocol, sessions);
        let hooked_app = install_connection_lifecycle(app, state_factory)?;
        let handler: Handler<Envelope> = Arc::new(noop_route_handler);
        finalize_app(hooked_app, pool, &handler)
    }

    /// Build the unbound production server with Hotline preamble hooks.
    pub(crate) fn build_server(&self) -> Result<HotlineServer> {
        let app = self
            .build_app()
            .map_err(AppFactoryError::BuildApplication)?;
        Ok(Self::server_from_app(app, protocol::HANDSHAKE_TIMEOUT))
    }

    fn state_factory(
        &self,
        sessions: Arc<SessionRegistry<HotlineFrame>>,
        compat_bridge: Arc<ConnectionCompatBridge>,
    ) -> ConnectionStateFactory {
        ConnectionStateFactory::new(
            self.pool.clone(),
            Arc::clone(&self.argon2),
            Arc::clone(&self.presence),
            ConnectionRegistries::new(sessions, compat_bridge),
        )
    }

    /// Build the unbound server from a prebuilt application.
    pub(crate) fn server_from_app(app: HotlineApp, timeout: Duration) -> HotlineServer {
        let server = WireframeServer::from_app(app).with_preamble::<HotlinePreamble>();
        handshake::install(server, timeout)
    }

    /// Bind a built server and return it with its resolved local address.
    pub(crate) fn bind(
        server: HotlineServer,
        bind_addr: SocketAddr,
    ) -> Result<(HotlineBoundServer, SocketAddr)> {
        let bound_server = server
            .bind(bind_addr)
            .context("failed to bind wireframe server")?;
        let addr = bound_server
            .local_addr()
            .ok_or_else(|| anyhow!("failed to get local address"))?;
        Ok((bound_server, addr))
    }

    /// Spawn a bound server after signalling readiness through `ready_tx`.
    pub(crate) async fn spawn_bound(
        bound: HotlineBoundServer,
    ) -> Result<(SocketAddr, ServerShutdown, oneshot::Receiver<()>)> {
        let (ready_tx, ready_rx) = oneshot::channel();
        let signalling_bound = bound.ready_signal(ready_tx);
        let addr = signalling_bound
            .local_addr()
            .ok_or_else(|| anyhow!("failed to get local address"))?;
        let shutdown = signalling_bound
            .spawn()
            .await
            .context("wireframe server terminated")?;
        Ok((addr, shutdown, ready_rx))
    }
}

#[cfg(test)]
#[path = "budgets.rs"]
mod budget_tests;

#[cfg(test)]
#[path = "budgets_support.rs"]
mod budget_support;

#[cfg(test)]
#[path = "budget_properties.rs"]
mod budget_properties;

#[cfg(test)]
#[path = "budget_sequence_model.rs"]
mod budget_sequence_model;

#[cfg(test)]
#[path = "budget_arithmetic_properties.rs"]
mod budget_arithmetic_properties;
