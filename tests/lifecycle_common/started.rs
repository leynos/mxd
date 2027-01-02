//! Started production server fixture and registry-observation helpers.
//!
//! This module is declared only by lifecycle integration targets that start a
//! production server and wait for its setup or cleanup state.

use std::{
    net::{Ipv4Addr, SocketAddr, TcpListener as StdTcpListener},
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Result, anyhow};
use mxd::{
    PresenceRegistry,
    server::wireframe::test_support::{ConnectionSetupRecord, LifecycleOptions},
    wireframe::codec::HotlineFrame,
};
use test_util::AnyError;
use wireframe_testing::spawn_wireframe_server_on;

use crate::lifecycle_common::{Fixture, WAIT_BUDGET};

/// Poll `predicate` until it is true or the bounded `WAIT_BUDGET` expires.
///
/// # Errors
///
/// Returns an error when the condition is not met before the deadline.
pub async fn poll_until<F>(mut predicate: F) -> Result<(), AnyError>
where
    F: FnMut() -> bool,
{
    let deadline = Instant::now() + WAIT_BUDGET;
    while Instant::now() < deadline {
        if predicate() {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    Err(anyhow!("condition not met within {WAIT_BUDGET:?}"))
}

/// Running production test server and the shared registries it exposes.
///
/// Ownership stays with this wrapper: [`Started::shutdown`] must be awaited
/// on every test path so the harness can reach a bounded outcome.
pub struct Started {
    /// Bound loopback address of the server.
    pub addr: SocketAddr,
    /// Running Wireframe test harness handle.
    pub server: wireframe_testing::RunningWireframeServer,
    /// Shared Wireframe session registry.
    pub sessions: Arc<wireframe::session::SessionRegistry<HotlineFrame>>,
    /// Shared compatibility bridge used by `before_send`.
    pub bridge: Arc<mxd::wireframe::protocol::ConnectionCompatBridge>,
    /// Shared presence registry.
    pub presence: Arc<PresenceRegistry>,
    /// Recorded connection setup facts.
    pub setups: Arc<std::sync::Mutex<Vec<ConnectionSetupRecord>>>,
}

impl Started {
    /// Start the production server on a reserved loopback listener.
    ///
    /// # Errors
    ///
    /// Returns an error when the application cannot be built, the listener
    /// cannot be bound or the server cannot start.
    pub async fn start(fixture: &Fixture, options: LifecycleOptions) -> Result<Self, AnyError> {
        let observed = fixture.observed(options)?;
        let sessions = observed.sessions();
        let bridge = observed.compat_bridge();
        let presence = observed.presence();
        let setups = observed.setups_handle();
        let listener = StdTcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
        let addr = listener.local_addr()?;
        let server = spawn_wireframe_server_on(observed.into_server(), listener).await?;
        Ok(Self {
            addr,
            server,
            sessions,
            bridge,
            presence,
            setups,
        })
    }

    /// Return a snapshot of recorded connection setup facts.
    #[must_use]
    pub fn setup_records(&self) -> Vec<ConnectionSetupRecord> {
        self.setups
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Shut the server down within its bounded shutdown budget.
    ///
    /// # Errors
    ///
    /// Returns an error when the harness shutdown fails.
    pub async fn shutdown(&mut self) -> Result<(), AnyError> { Ok(self.server.shutdown().await?) }
}

/// Wait until at least `count` setup records have been observed.
///
/// # Errors
///
/// Returns an error when the bounded wait expires first.
pub async fn wait_for_setups_count(started: &Started, count: usize) -> Result<(), AnyError> {
    poll_until(|| started.setup_records().len() >= count).await
}

/// Wait until session, compatibility bridge and presence registries are empty.
///
/// # Errors
///
/// Returns an error when the bounded wait expires first.
pub async fn wait_for_empty_registries(started: &Started) -> Result<(), AnyError> {
    poll_until(|| {
        started.sessions.active_ids().is_empty()
            && started.bridge.is_empty()
            && started.presence.online_snapshots().is_empty()
    })
    .await
}
