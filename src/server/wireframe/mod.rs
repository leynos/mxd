//! Wireframe-based server runtime.
//!
//! This module bootstraps the Hotline protocol server using wireframe's
//! connection handling with a custom `HotlineFrameCodec` for the 20-byte
//! header framing. Routing is handled by middleware that dispatches Hotline
//! transactions to domain commands.
//!
//! # Architecture
//!
//! The bootstrap process:
//!
//! 1. Establishes a database connection pool
//! 2. Audits the linked `SQLite` library, when that feature is enabled
//! 3. Creates a shared Argon2 instance for password hashing
//! 4. Builds a `WireframeServer` with Hotline preamble hooks
//! 5. Registers the Hotline frame codec and routes
//! 6. Binds and runs the server
//!
//! [`HotlineFrameCodec`]: crate::wireframe::codec::HotlineFrameCodec

#![expect(
    clippy::shadow_reuse,
    reason = "intentional shadowing for server building"
)]
#![expect(
    clippy::print_stdout,
    reason = "intentional console output for server status"
)]

mod budgets;

use std::{
    io::{self, Write},
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, ToSocketAddrs},
    sync::Arc,
};

use anyhow::{Context, Result, anyhow};
use argon2::Argon2;
use thiserror::Error;
use tokio::sync::Mutex as TokioMutex;
use tracing::warn;
use wireframe::{
    app::{Envelope, Handler, WireframeApp},
    serializer::BincodeSerializer,
    server::WireframeServer,
};

use super::{AppConfig, ResolvedCli, load_cli};
use crate::{
    db::{DbPool, establish_pool},
    handler::Session,
    presence::PresenceRegistry,
    protocol,
    server::admin,
    wireframe::{
        codec::HotlineFrameCodec,
        compat::XorCompatibility,
        compat_policy::ClientCompatibility,
        connection::{HandshakeMetadata, take_current_context},
        handshake,
        message_assembly::HotlineMessageAssembler,
        outbound::{
            WireframeOutboundConnection,
            WireframeOutboundMessaging,
            WireframeOutboundRegistry,
        },
        preamble::HotlinePreamble,
        protocol::HotlineProtocol,
        route_ids::{FALLBACK_ROUTE_ID, ROUTE_IDS},
        router::WireframeRouter,
        routes::{TransactionMiddleware, TransactionMiddlewareConfig},
    },
};

/// Concrete Wireframe app used by the Hotline server.
type HotlineApp = WireframeApp<BincodeSerializer, (), Envelope, HotlineFrameCodec>;

/// Failures encountered while assembling a connection app.
#[derive(Debug, Error)]
enum AppFactoryError {
    /// No negotiated handshake context was available for app construction.
    #[error("missing handshake context in app factory")]
    MissingHandshakeContext,
    /// The accepted connection had no peer address to bind into its context.
    #[error("peer address missing in app factory")]
    MissingPeerAddress,
    /// Wireframe rejected the server's app configuration.
    #[error("failed to build wireframe application")]
    BuildApplication(#[source] anyhow::Error),
}

/// Parse CLI arguments and start the Wireframe runtime.
///
/// # Errors
///
/// Returns any error emitted while parsing configuration or starting the Wireframe runtime.
pub async fn run() -> Result<()> {
    let cli = load_cli()?;
    run_with_cli(cli).await
}

/// Execute the Wireframe runtime with a resolved [`ResolvedCli`].
///
/// # Errors
///
/// Returns any error raised while running administrative commands or binding
/// the Wireframe listener.
pub async fn run_with_cli(cli: ResolvedCli) -> Result<()> {
    let ResolvedCli { config, command } = cli;
    if let Some(command) = command {
        admin::run_command(command, &config).await
    } else {
        run_daemon(config).await
    }
}

/// Prepare shared server state and run the Wireframe listener.
async fn run_daemon(config: AppConfig) -> Result<()> {
    let bootstrap = WireframeBootstrap::prepare(config)?;
    bootstrap.run().await
}

/// Inputs shared while preparing the Wireframe listener and its apps.
#[derive(Clone, Debug)]
struct WireframeBootstrap {
    /// Address on which the listener accepts connections.
    bind_addr: SocketAddr,
    /// Validated process configuration shared with connection apps.
    config: Arc<AppConfig>,
}

impl WireframeBootstrap {
    /// Build bootstrap state after database and security checks pass.
    fn prepare(config: AppConfig) -> Result<Self> {
        let bind_addr = parse_bind_addr(&config.bind)?;
        Ok(Self {
            bind_addr,
            config: Arc::new(config),
        })
    }

    /// Establish the pool, audit the linked `SQLite` library, then serve.
    ///
    /// The `sqlite` audit runs after the pool is established and before the
    /// listener binds, so an incompatible library fails startup rather than the
    /// first query.
    ///
    /// # Errors
    ///
    /// Returns an error if the pool cannot be established, if the `SQLite`
    /// capability audit fails, or if binding or serving fails.
    async fn run(self) -> Result<()> {
        let Self { bind_addr, config } = self;
        println!("mxd-wireframe-server using database {}", config.database);
        println!("mxd-wireframe-server binding to {}", config.bind);

        let pool = establish_pool(&config.database)
            .await
            .context("failed to establish database pool")?;
        // Audit the linked SQLite library before binding the listener, so an
        // incompatible library fails the startup rather than the first query.
        // Reporting belongs here rather than inside the audit, so the warning
        // an operator sees is attributable to this entry point.
        #[cfg(feature = "sqlite")]
        {
            let mut conn = pool.get().await.context("failed to get db connection")?;
            if let Err(error) = crate::db::audit_sqlite_features(&mut conn).await {
                return Err(
                    crate::server::audit_report::report_sqlite_audit_failure(error)
                        .context(crate::server::audit_report::SQLITE_AUDIT_CONTEXT),
                );
            }
        }
        let argon2 = Arc::new(admin::argon2_from_config(&config)?);

        let outbound_registry = Arc::new(WireframeOutboundRegistry::default());
        let presence = Arc::new(PresenceRegistry::default());
        validate_app_factory(&pool, &argon2, &outbound_registry, &presence)
            .context("failed to validate wireframe app factory")?;
        let app_factory = {
            let pool = pool.clone();
            let argon2 = Arc::clone(&argon2);
            let outbound_registry = Arc::clone(&outbound_registry);
            let presence = Arc::clone(&presence);
            move || build_app_for_connection(&pool, &argon2, &outbound_registry, &presence)
        };

        let server = WireframeServer::new(app_factory).with_preamble::<HotlinePreamble>();
        let server = handshake::install(server, protocol::HANDSHAKE_TIMEOUT);
        let server = server
            .bind(bind_addr)
            .context("failed to bind wireframe server")?;
        let addr = server
            .local_addr()
            .ok_or_else(|| anyhow!("failed to get local address"))?;

        announce_listening(addr);

        server.run().await.context("wireframe server terminated")?;
        Ok(())
    }
}

/// Report the address after the listener begins accepting clients.
fn announce_listening(addr: SocketAddr) {
    println!("mxd-wireframe-server listening on {addr}");
    // Explicit flush ensures the message reaches piped stdout immediately,
    // which is critical for test harness readiness detection.
    if let Err(error) = io::stdout().flush() {
        warn!(%error, "failed to flush stdout");
    }
}

/// Build an app for one peer using the prepared shared state.
fn build_app_for_connection(
    pool: &DbPool,
    argon2: &Arc<Argon2<'static>>,
    outbound_registry: &Arc<WireframeOutboundRegistry>,
    presence: &Arc<PresenceRegistry>,
) -> std::result::Result<HotlineApp, AppFactoryError> {
    try_build_app(pool, argon2, outbound_registry, presence)
}

/// Construct the app while preserving typed setup failures.
fn try_build_app(
    pool: &DbPool,
    argon2: &Arc<Argon2<'static>>,
    outbound_registry: &Arc<WireframeOutboundRegistry>,
    presence: &Arc<PresenceRegistry>,
) -> std::result::Result<HotlineApp, AppFactoryError> {
    let build_context = build_app_context(pool, argon2, outbound_registry, presence)?;
    map_build_application_result(build_app(build_context))
}

/// Collect the dependencies needed by one connection app.
fn build_app_context<'a>(
    pool: &'a DbPool,
    argon2: &'a Arc<Argon2<'static>>,
    outbound_registry: &'a Arc<WireframeOutboundRegistry>,
    presence: &'a Arc<PresenceRegistry>,
) -> std::result::Result<AppBuildContext<'a>, AppFactoryError> {
    // Missing connection context indicates handshake setup failed; abort the
    // connection rather than running without routing state. Returning a
    // degraded app would accept traffic with broken routing and state.
    let context = take_current_context().ok_or(AppFactoryError::MissingHandshakeContext)?;
    let (handshake, peer) = context.into_parts();
    let peer = peer.ok_or(AppFactoryError::MissingPeerAddress)?;
    let compat = Arc::new(XorCompatibility::from_handshake(&handshake));
    let client_compat = Arc::new(ClientCompatibility::from_handshake(&handshake));
    Ok(AppBuildContext {
        pool,
        argon2,
        outbound_registry,
        presence,
        peer,
        compat,
        client_compat,
    })
}

/// Borrowed services and negotiated settings for app construction.
struct AppBuildContext<'a> {
    /// Connection pool shared by request handlers.
    pool: &'a DbPool,
    /// Password verifier shared by login handlers.
    argon2: &'a Arc<Argon2<'static>>,
    /// Registry for pending outbound Wireframe replies.
    outbound_registry: &'a Arc<WireframeOutboundRegistry>,
    /// Registry of authenticated client presence.
    presence: &'a Arc<PresenceRegistry>,
    /// Remote endpoint captured from the accepted socket.
    peer: SocketAddr,
    /// Shared policy for legacy password compatibility.
    compat: Arc<XorCompatibility>,
    /// Negotiated client compatibility settings.
    client_compat: Arc<ClientCompatibility>,
}

/// Assemble the Wireframe routes and connection-local state.
fn build_app(context: AppBuildContext<'_>) -> wireframe::app::Result<HotlineApp> {
    let AppBuildContext {
        pool,
        argon2,
        outbound_registry,
        presence,
        peer,
        compat,
        client_compat,
    } = context;
    let outbound_id = outbound_registry.allocate_id();
    let session = Arc::new(TokioMutex::new(Session::default()));
    let outbound_connection = Arc::new(WireframeOutboundConnection::new_with_runtime_handle(
        outbound_id,
        Arc::clone(outbound_registry),
        Arc::clone(presence),
        Some(tokio::runtime::Handle::current()),
    ));
    let outbound_messaging = WireframeOutboundMessaging::new(Arc::clone(&outbound_connection));
    let router = WireframeRouter::new(Arc::clone(&compat), client_compat);
    let protocol = HotlineProtocol::new(
        pool.clone(),
        Arc::clone(argon2),
        outbound_connection,
        Arc::clone(&compat),
    );

    let app = HotlineApp::default()
        .fragmentation(None)
        .memory_budgets(budgets::explicit_memory_budgets())
        .with_message_assembler(HotlineMessageAssembler::new())
        .with_protocol(protocol)
        .wrap(TransactionMiddleware::new(TransactionMiddlewareConfig {
            router,
            pool: pool.clone(),
            session: Arc::clone(&session),
            peer,
            messaging: Arc::new(outbound_messaging),
            presence: Arc::clone(presence),
            presence_connection_id: outbound_id,
        }))?;

    let handler = routing_placeholder_handler();
    let app = app.route(FALLBACK_ROUTE_ID, handler.clone())?;
    ROUTE_IDS
        .iter()
        .try_fold(app, |app, id| app.route(*id, handler.clone()))
}

/// Convert framework build errors into server-facing failures.
fn map_build_application_result(
    result: wireframe::app::Result<HotlineApp>,
) -> std::result::Result<HotlineApp, AppFactoryError> {
    result.map_err(|e| AppFactoryError::BuildApplication(anyhow!("wireframe error: {e}")))
}

/// Check app prerequisites before handing the app to the listener.
fn validate_app_factory(
    pool: &DbPool,
    argon2: &Arc<Argon2<'static>>,
    outbound_registry: &Arc<WireframeOutboundRegistry>,
    presence: &Arc<PresenceRegistry>,
) -> Result<()> {
    let peer = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0));
    let build_context = AppBuildContext {
        pool,
        argon2,
        outbound_registry,
        presence,
        peer,
        compat: Arc::new(XorCompatibility::disabled()),
        client_compat: Arc::new(ClientCompatibility::from_handshake(
            &HandshakeMetadata::default(),
        )),
    };
    build_app(build_context)
        .map_err(|e| anyhow!("failed to build wireframe application: {e}"))
        .context("failed to register routes or middleware")?;
    Ok(())
}

/// Supply the placeholder route used during app validation.
fn routing_placeholder_handler() -> Handler<Envelope> {
    // Wireframe requires a handler per route; transaction middleware owns replies.
    Arc::new(|_: &Envelope| Box::pin(async {}))
}

/// Parse a configured listener address into a socket endpoint.
fn parse_bind_addr(target: &str) -> Result<SocketAddr> {
    target
        .parse()
        .or_else(|_| resolve_hostname(target))
        .with_context(|| format!("invalid bind address '{target}'"))
}

/// Resolve a hostname to a usable listener address.
fn resolve_hostname(target: &str) -> Result<SocketAddr> {
    let mut addrs = target
        .to_socket_addrs()
        .with_context(|| format!("failed to resolve '{target}'"))?;
    addrs
        .next()
        .ok_or_else(|| anyhow!("failed to resolve '{target}'"))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod bdd;
