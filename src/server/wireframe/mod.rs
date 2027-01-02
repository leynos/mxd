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
//! 4. Builds one immutable Wireframe application from the shared dependencies
//! 5. Binds and starts the server, announcing readiness only after it succeeds
//! 6. Drains gracefully on Ctrl+C
//!
//! [`HotlineFrameCodec`]: crate::wireframe::codec::HotlineFrameCodec

#![expect(
    clippy::print_stdout,
    reason = "intentional console output for server status"
)]

mod builder;

use std::{
    io::{self, Write},
    net::{SocketAddr, ToSocketAddrs},
    sync::Arc,
    time::Duration,
};

use anyhow::{Context, Result, anyhow};
pub(crate) use builder::ApplicationBuilder;
use thiserror::Error;
use tracing::warn;

use super::{AppConfig, ResolvedCli, load_cli};
use crate::{db::establish_pool, presence::PresenceRegistry, server::admin};

/// Maximum graceful drain time when the server receives a stop signal.
const SHUTDOWN_DRAIN_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Error)]
pub(crate) enum AppFactoryError {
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
    if let Some(resolved_command) = command {
        admin::run_command(resolved_command, &config).await
    } else {
        run_daemon(config).await
    }
}

async fn run_daemon(config: AppConfig) -> Result<()> {
    let bootstrap = WireframeBootstrap::prepare(config)?;
    bootstrap.run().await
}

#[derive(Clone, Debug)]
struct WireframeBootstrap {
    bind_addr: SocketAddr,
    config: Arc<AppConfig>,
}

impl WireframeBootstrap {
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
    /// capability audit fails, if application preparation fails, or if
    /// binding or serving fails.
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
        let presence = Arc::new(PresenceRegistry::default());
        let builder = ApplicationBuilder {
            pool,
            argon2,
            presence,
        };
        let server = builder.build_server()?;
        let (bound, _) = ApplicationBuilder::bind(server, bind_addr)?;
        let (addr, shutdown, ready_rx) = ApplicationBuilder::spawn_bound(bound).await?;
        if ready_rx.await.is_err() {
            shutdown.stop_with_drain(SHUTDOWN_DRAIN_TIMEOUT);
            if let Err(error) = shutdown.drained().await {
                warn!(%error, "wireframe server failed to drain after readiness failure");
            }
            return Err(anyhow!(
                "wireframe server exited before signalling readiness"
            ));
        }

        announce_listening(addr);

        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                shutdown.stop_with_drain(SHUTDOWN_DRAIN_TIMEOUT);
                shutdown.drained().await.context("wireframe server terminated")?;
            }
            result = shutdown.drained() => {
                result.context("wireframe server terminated")?;
            }
        }
        Ok(())
    }
}

fn announce_listening(addr: SocketAddr) {
    println!("mxd-wireframe-server listening on {addr}");
    // Explicit flush ensures the message reaches piped stdout immediately,
    // which is critical for test harness readiness detection.
    if let Err(error) = io::stdout().flush() {
        warn!(%error, "failed to flush stdout");
    }
}

fn parse_bind_addr(target: &str) -> Result<SocketAddr> {
    target
        .parse()
        .or_else(|_| resolve_hostname(target))
        .with_context(|| format!("invalid bind address '{target}'"))
}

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

#[cfg(feature = "test-support")]
pub use builder::HotlineServer;

#[cfg(feature = "test-support")]
pub mod test_support;
