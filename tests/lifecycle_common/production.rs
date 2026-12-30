//! Helpers used only by the production lifecycle integration target.
//!
//! The production target exercises the two-client compatibility scenario and
//! needs XOR login construction, field lookup and failure-code constants that
//! none of the sibling targets use.

use std::{
    net::{Ipv4Addr, SocketAddr, TcpListener as StdTcpListener},
    time::Duration,
};

use mxd::{
    field_id::FieldId,
    transaction::Transaction,
    transaction_type::TransactionType,
    wireframe::test_helpers::xor_bytes,
};
use test_util::AnyError;

use crate::lifecycle_common::{Fixture, login_params, make_transaction};

/// Reply code for an invalid preamble.
pub const HANDSHAKE_ERR_INVALID: u32 = 1;
/// Reply code for an unsupported protocol version.
pub const HANDSHAKE_ERR_UNSUPPORTED: u32 = 2;
/// Reply code for a handshake timeout.
pub const HANDSHAKE_ERR_TIMEOUT: u32 = 3;
/// Short handshake timeout used by stalled-preamble tests.
pub const SHORT_HANDSHAKE: Duration = Duration::from_millis(150);
/// Hotline test client version that asks for version-specific reply fields.
pub const TEST_VERSION: u16 = 151;

/// Build a login transaction with XOR-encoded credentials and a version field.
///
/// # Errors
///
/// Returns an error when the transaction cannot be encoded.
pub fn xor_login_transaction(
    username: &[u8],
    password: &[u8],
    version: u16,
    id: u32,
) -> Result<Transaction, AnyError> {
    let xored_user = xor_bytes(username);
    let xored_pass = xor_bytes(password);
    let params = login_params(&xored_user, &xored_pass, Some(version));
    make_transaction(TransactionType::Login, id, &params)
}

/// Find the first value for `wanted` in a decoded parameter list.
#[must_use]
pub fn field_value(fields: &[(FieldId, Vec<u8>)], wanted: FieldId) -> Option<&[u8]> {
    fields
        .iter()
        .find(|(field, _)| *field == wanted)
        .map(|(_, value)| value.as_slice())
}

impl Fixture {
    /// Build the unmodified production server from the fixture dependencies.
    ///
    /// # Errors
    ///
    /// Returns an error when the production application graph cannot be built.
    pub fn production(
        &self,
    ) -> Result<mxd::server::wireframe::test_support::HotlineServer, AnyError> {
        let argon2 = std::sync::Arc::new(argon2::Argon2::default());
        let server = mxd::server::wireframe::test_support::build_server(
            self.pool.clone(),
            argon2,
            std::sync::Arc::clone(&self.presence),
        )?;
        Ok(server)
    }

    /// Grant `bob` download visibility for the fixture files so XOR-mode
    /// file-list replies can exercise receiver-specific text fields.
    ///
    /// # Errors
    ///
    /// Returns an error when the pool connection or ACL update fails.
    pub async fn grant_bob_file_visibility(&self) -> Result<(), AnyError> {
        let pool = self.pool.clone();
        let mut conn = pool.get().await?;
        let bob = mxd::db::get_user_by_name(&mut conn, "bob")
            .await?
            .ok_or_else(|| anyhow::anyhow!("bob fixture user missing"))?;
        let permission_id =
            mxd::db::seed_permission(&mut conn, &mxd::db::download_file_permission()).await?;
        let nodes = mxd::db::list_child_file_nodes(&mut conn, None).await?;
        for node in nodes
            .iter()
            .filter(|node| node.name == "fileA.txt" || node.name == "fileC.txt")
        {
            mxd::db::grant_resource_permission(
                &mut conn,
                &mxd::models::NewResourcePermission {
                    resource_type: "file_node",
                    resource_id: node.id,
                    principal_type: "user",
                    principal_id: bob.id,
                    permission_id,
                },
            )
            .await?;
        }
        Ok(())
    }
}

/// Running unmodified production server without test lifecycle hooks.
///
/// This wrapper exposes only the bound address and shutdown outcome, so tests
/// using it observe the production setup and teardown callbacks solely through
/// socket behaviour and shared domain state.
pub struct ProductionServer {
    /// Bound loopback address of the server.
    pub addr: SocketAddr,
    /// Running Wireframe test harness handle.
    pub server: wireframe_testing::RunningWireframeServer,
}

impl ProductionServer {
    /// Start the unmodified production builder on a reserved loopback listener.
    ///
    /// # Errors
    ///
    /// Returns an error when the application graph cannot be built, the
    /// listener cannot be bound, or the server cannot start.
    pub async fn start(fixture: &Fixture) -> Result<Self, AnyError> {
        let unbound = fixture.production()?;
        let listener = StdTcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
        let addr = listener.local_addr()?;
        let server = wireframe_testing::spawn_wireframe_server_on(unbound, listener).await?;
        Ok(Self { addr, server })
    }

    /// Shut the server down within its bounded shutdown budget.
    ///
    /// # Errors
    ///
    /// Returns an error when the harness shutdown fails.
    pub async fn shutdown(&mut self) -> Result<(), AnyError> { Ok(self.server.shutdown().await?) }
}
