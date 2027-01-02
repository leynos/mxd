//! Shared real-socket lifecycle fixture helpers for production graph tests.
//!
//! The helpers in this module are compiled into every lifecycle integration
//! target, so they cover only the fixture, wire primitives and database setup
//! shared by all targets. Helpers needed by a single target live in sibling
//! modules that only that target declares.

use std::{
    io::Read,
    net::{SocketAddr, TcpStream},
    sync::Arc,
    time::Duration,
};

use anyhow::{Context, Result, anyhow};
use argon2::Argon2;
use mxd::{
    PresenceRegistry,
    db::{DbPool, create_user, get_user_by_name},
    field_id::FieldId,
    models::NewUser,
    server::wireframe::test_support::{
        LifecycleOptions,
        ObservedHotlineServer,
        build_observed_server_with_options,
    },
    transaction::{FrameHeader, Transaction, encode_params},
    transaction_type::TransactionType,
    users::hash_password,
    wireframe::test_helpers::preamble_bytes,
};
use test_util::{
    AnyError,
    DatabaseUrl,
    build_test_db_async,
    setup_files_db,
    setup_login_db,
    with_db,
};

/// Successful handshake reply code.
pub const HANDSHAKE_OK: u32 = 0;
/// Bounded wait budget used by lifecycle socket helpers.
pub const WAIT_BUDGET: Duration = Duration::from_secs(8);
/// Hotline 1.9 client version used by login transactions.
pub const HOTLINE19_VERSION: u16 = 190;

/// Seed the shared login database with the standard test user and `bob`.
///
/// # Errors
///
/// Returns an error when the fixture database setup or user creation fails.
pub fn setup_shared_db(db: DatabaseUrl) -> Result<(), AnyError> {
    setup_login_db(db.clone())?;
    setup_files_db(db.clone())?;
    with_db(db, |conn| {
        Box::pin(async move {
            if get_user_by_name(conn, "bob").await?.is_none() {
                let hashed = hash_password(&Argon2::default(), "secret")?;
                let new_user = NewUser {
                    username: "bob",
                    password: &hashed,
                };
                create_user(conn, &new_user).await?;
            }
            Ok(())
        })
    })
}

/// Database and shared-domain fixture for a production lifecycle test.
pub struct Fixture {
    _db: Option<test_util::TestDb>,
    /// Shared presence registry observed by the production graph.
    pub presence: Arc<PresenceRegistry>,
    /// Database pool shared by fixture setup helpers.
    pub(crate) pool: DbPool,
}

impl Fixture {
    /// Create a fresh fixture database and presence registry.
    ///
    /// # Errors
    ///
    /// Returns an error when the fixture database cannot be prepared.
    pub async fn new() -> Result<Self, AnyError> {
        let db = build_test_db_async(setup_shared_db).await?;
        let presence = Arc::new(PresenceRegistry::default());
        let pool = db.as_ref().map_or_else(
            mxd::wireframe::test_helpers::dummy_pool,
            test_util::TestDb::pool,
        );
        Ok(Self {
            _db: db,
            presence,
            pool,
        })
    }

    /// Build the observed production server with the supplied lifecycle
    /// options.
    ///
    /// # Errors
    ///
    /// Returns an error when the production application graph cannot be built.
    /// The returned server is owned by the caller, who must shut down the
    /// started harness on every path.
    pub fn observed(&self, options: LifecycleOptions) -> Result<ObservedHotlineServer, AnyError> {
        let argon2 = Arc::new(Argon2::default());
        let server = build_observed_server_with_options(
            self.pool.clone(),
            argon2,
            Arc::clone(&self.presence),
            options,
        )?;
        Ok(server)
    }
}

/// Build the 12-byte Hotline preamble with `sub_version`.
#[must_use]
pub fn preamble(sub_version: u16) -> [u8; mxd::protocol::HANDSHAKE_LEN] {
    preamble_bytes(
        *mxd::protocol::PROTOCOL_ID,
        *b"CHAT",
        mxd::protocol::VERSION,
        sub_version,
    )
}

/// Build the wire bytes for a Hotline handshake preamble.
#[must_use]
pub fn handshake_bytes(sub_version: u16) -> Vec<u8> { preamble(sub_version).to_vec() }

/// Decode the reply code from a raw handshake reply.
///
/// # Errors
///
/// Returns an error when the four-byte code slice cannot be extracted.
#[expect(
    clippy::big_endian_bytes,
    reason = "TRTP handshake replies use network byte order"
)]
pub fn decode_reply_code(reply: [u8; mxd::protocol::REPLY_LEN]) -> Result<u32, AnyError> {
    let raw: [u8; 4] = reply[4..8].try_into().context("reply code")?;
    Ok(u32::from_be_bytes(raw))
}

/// Read and validate one Hotline handshake reply from `stream`.
///
/// # Errors
///
/// Returns an error on I/O failure, protocol-id mismatch or malformed reply.
pub fn recv_handshake_reply(stream: &mut TcpStream) -> Result<u32, AnyError> {
    let mut reply = [0u8; mxd::protocol::REPLY_LEN];
    stream.read_exact(&mut reply)?;
    if &reply[0..4] != mxd::protocol::PROTOCOL_ID.as_slice() {
        return Err(anyhow!("handshake reply protocol mismatch"));
    }
    decode_reply_code(reply)
}

/// Connect a blocking client to `addr` with bounded read and write timeouts.
///
/// # Errors
///
/// Returns an error when the connection or timeout configuration fails.
pub fn connect(addr: SocketAddr) -> Result<TcpStream, AnyError> {
    let stream = TcpStream::connect(addr)?;
    stream.set_read_timeout(Some(WAIT_BUDGET))?;
    stream.set_write_timeout(Some(WAIT_BUDGET))?;
    Ok(stream)
}

/// Build Hotline login parameters from username, password and optional
/// client version.
#[expect(
    clippy::big_endian_bytes,
    reason = "Hotline protocol fields use network byte order"
)]
pub fn login_params<'a>(
    username: &'a [u8],
    password: &'a [u8],
    version: Option<u16>,
) -> Vec<(FieldId, Vec<u8>)> {
    let mut params = vec![
        (FieldId::Login, username.to_vec()),
        (FieldId::Password, password.to_vec()),
    ];
    if let Some(client_version) = version {
        params.push((FieldId::Version, client_version.to_be_bytes().to_vec()));
    }
    params
}

/// Encode one Hotline transaction from `params`.
///
/// # Errors
///
/// Returns an error when parameter encoding or conversion to `u32` fails.
pub fn make_transaction(
    ty: TransactionType,
    id: u32,
    params: &[(FieldId, Vec<u8>)],
) -> Result<Transaction, AnyError> {
    let refs: Vec<(FieldId, &[u8])> = params
        .iter()
        .map(|(field, value)| (*field, value.as_slice()))
        .collect();
    let payload = encode_params(&refs)?;
    let size = u32::try_from(payload.len())?;
    let header = FrameHeader {
        flags: 0,
        is_reply: 0,
        ty: ty.into(),
        id,
        error: 0,
        total_size: size,
        data_size: size,
    };
    Ok(Transaction { header, payload })
}

/// Build a plaintext login transaction with the requested version field.
///
/// # Errors
///
/// Returns an error when the transaction cannot be encoded.
pub fn login_transaction(
    username: &[u8],
    password: &[u8],
    version: Option<u16>,
    id: u32,
) -> Result<Transaction, AnyError> {
    let params = login_params(username, password, version);
    make_transaction(TransactionType::Login, id, &params)
}

/// Read one Hotline transaction header from `stream`.
///
/// # Errors
///
/// Returns an error when fewer than `HEADER_LEN` bytes can be read.
pub fn read_header_from_stream(stream: &mut TcpStream) -> Result<FrameHeader, AnyError> {
    let mut buf = [0u8; mxd::transaction::HEADER_LEN];
    stream.read_exact(&mut buf)?;
    Ok(FrameHeader::from_bytes(&buf))
}

/// Read a transaction payload of `size` bytes from `stream`.
///
/// # Errors
///
/// Returns an error when fewer than `size` bytes can be read.
pub fn read_payload_from_stream(stream: &mut TcpStream, size: usize) -> Result<Vec<u8>, AnyError> {
    let mut payload = vec![0u8; size];
    if size > 0 {
        stream.read_exact(&mut payload)?;
    }
    Ok(payload)
}

/// Assert that a blocking read observed transport closure, not a timeout.
///
/// Accepts EOF or an explicit connection-closure error and panics if the read
/// returns data or times out.
pub fn assert_transport_closed(result: Result<usize, std::io::Error>, context: &str) {
    match result {
        Ok(0) => {}
        Ok(bytes) => panic!("{context}: expected EOF, read {bytes} bytes"),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::ConnectionReset
                    | std::io::ErrorKind::BrokenPipe
                    | std::io::ErrorKind::UnexpectedEof
                    | std::io::ErrorKind::ConnectionAborted
                    | std::io::ErrorKind::NotConnected
            ) => {}
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
            ) =>
        {
            panic!("{context}: timed out waiting for transport closure: {error}")
        }
        Err(error) => panic!("{context}: unexpected read error: {error}"),
    }
}
