//! Unit tests covering routing error paths and state scaffolding.

use std::{net::SocketAddr, sync::Arc};

use rstest::rstest;

use super::super::{
    error_reply,
    error_transaction,
    handle_command_parse_error,
    handle_parse_error,
};
use crate::{
    handler::Session,
    presence::PresenceRegistry,
    server::outbound::{NoopOutboundMessaging, OutboundConnectionId},
    transaction::{FrameHeader, HEADER_LEN, Transaction},
    wireframe::{
        compat::XorCompatibility,
        compat_policy::ClientCompatibility,
        connection::HandshakeMetadata,
        router::{RouteContext, WireframeRouter},
        test_helpers::{dummy_pool, transaction_bytes},
    },
};

/// Error code indicating a permission failure.
const ERR_PERMISSION: u32 = 1;
/// Error code for internal failures (mirrors the route module constant).
const ERR_INTERNAL: u32 = 3;
/// Error code returned for unknown transaction types (per spec: `ERR_INTERNAL`).
const ERR_UNKNOWN_TYPE: u32 = 3;

/// Parameterized test covering error reply scenarios.
///
/// Each case verifies that `error_reply` correctly constructs a reply with:
/// - `is_reply` set to 1
/// - The original transaction type preserved
/// - The original transaction ID preserved
/// - The specified error code applied
/// - An empty payload
#[rstest]
#[case::creates_valid_transaction(107, 12345, 1)]
#[case::preserves_transaction_id(200, 99999, ERR_INTERNAL)]
#[case::invalid_frame_returns_internal_error(0, 0, ERR_INTERNAL)]
#[case::unknown_type_returns_internal_error(65535, 1, ERR_INTERNAL)]
#[case::permission_error_preserves_type(200, 2, ERR_PERMISSION)]
#[case::preserves_id_for_unknown_type(65535, 12345, ERR_INTERNAL)]
fn error_reply_preserves_header_fields(#[case] ty: u16, #[case] id: u32, #[case] error_code: u32) {
    let header = FrameHeader {
        flags: 0,
        is_reply: 0,
        ty,
        id,
        error: 0,
        total_size: 0,
        data_size: 0,
    };

    let reply =
        error_reply(&header, error_code).expect("error_reply should succeed for valid header");

    assert_eq!(
        reply.header().is_reply,
        1,
        "error reply preserves header fields: reply.header().is_reply"
    );
    assert_eq!(
        reply.header().ty,
        ty,
        "error reply preserves header fields: reply.header().ty"
    );
    assert_eq!(
        reply.header().id,
        id,
        "error reply preserves header fields: reply.header().id"
    );
    assert_eq!(
        reply.header().error,
        error_code,
        "error reply preserves header fields: reply.header().error"
    );
    assert_eq!(
        reply.payload(),
        Vec::<u8>::new(),
        "error reply preserves header fields: reply.payload()"
    );
}

/// Tests that malformed input returns an error with `ERR_INTERNAL`.
#[rstest]
fn handle_parse_error_returns_internal_error() {
    let peer = "127.0.0.1:5555".parse().expect("valid peer");
    let result = handle_parse_error(peer, &[], "simulated parse error");

    // Should produce a valid transaction header + empty payload.
    assert!(
        result.len() >= HEADER_LEN,
        "response too short to contain header"
    );

    let reply_header = FrameHeader::from_bytes(
        result[..HEADER_LEN]
            .try_into()
            .expect("header slice should be exact size"),
    );
    assert_eq!(
        reply_header.is_reply, 1,
        "handle parse error returns internal error: reply_header.is_reply"
    );
    assert_eq!(
        reply_header.error, ERR_INTERNAL,
        "handle parse error returns internal error: reply_header.error"
    );
    assert_eq!(
        reply_header.data_size, 0,
        "handle parse error returns internal error: reply_header.data_size"
    );
}

/// Tests that command parse errors preserve the original header fields.
#[rstest]
fn handle_command_parse_error_preserves_id() {
    let peer = "127.0.0.1:5556".parse().expect("valid peer");
    let header = FrameHeader {
        flags: 0,
        is_reply: 0,
        ty: 200,
        id: 54321,
        error: 0,
        total_size: 0,
        data_size: 0,
    };

    let result = handle_command_parse_error(peer, &header, "simulated command error");

    let reply_header = FrameHeader::from_bytes(
        result[..HEADER_LEN]
            .try_into()
            .expect("header slice should be exact size"),
    );
    assert_eq!(
        reply_header.is_reply, 1,
        "handle command parse error preserves id: reply_header.is_reply"
    );
    assert_eq!(
        reply_header.ty, 200,
        "handle command parse error preserves id: reply_header.ty"
    );
    assert_eq!(
        reply_header.id, 54321,
        "handle command parse error preserves id: reply_header.id"
    );
    assert_eq!(
        reply_header.error, ERR_INTERNAL,
        "handle command parse error preserves id: reply_header.error"
    );
}

/// Tests that `transaction_to_bytes` correctly serializes a transaction.
#[rstest]
fn transaction_to_bytes_roundtrip() {
    let tx = Transaction {
        header: FrameHeader {
            flags: 0,
            is_reply: 1,
            ty: 107,
            id: 999,
            error: 0,
            total_size: 5,
            data_size: 5,
        },
        payload: b"hello".to_vec(),
    };

    let bytes = super::super::transaction_to_bytes(&tx);

    assert_eq!(
        bytes.len(),
        HEADER_LEN + 5,
        "transaction to bytes roundtrip: bytes.len()"
    );
    let parsed_header = FrameHeader::from_bytes(
        bytes[..HEADER_LEN]
            .try_into()
            .expect("header slice should be exact size"),
    );
    assert_eq!(
        parsed_header.id, 999,
        "transaction to bytes roundtrip: parsed_header.id"
    );
    assert_eq!(
        parsed_header.ty, 107,
        "transaction to bytes roundtrip: parsed_header.ty"
    );
    assert_eq!(
        &bytes[HEADER_LEN..],
        b"hello",
        "transaction to bytes roundtrip"
    );
}

/// Tests that `error_transaction` produces correct header values.
#[rstest]
fn error_transaction_sets_reply_flag() {
    let header = FrameHeader {
        flags: 0,
        is_reply: 0,
        ty: 370,
        id: 42,
        error: 0,
        total_size: 100,
        data_size: 100,
    };

    let err_tx = error_transaction(&header, ERR_INTERNAL);

    assert_eq!(
        err_tx.header.is_reply, 1,
        "error transaction sets reply flag: err_tx.header.is_reply"
    );
    assert_eq!(
        err_tx.header.ty, 370,
        "error transaction sets reply flag: err_tx.header.ty"
    );
    assert_eq!(
        err_tx.header.id, 42,
        "error transaction sets reply flag: err_tx.header.id"
    );
    assert_eq!(
        err_tx.header.error, ERR_INTERNAL,
        "error transaction sets reply flag: err_tx.header.error"
    );
    assert_eq!(
        err_tx.payload,
        Vec::<u8>::new(),
        "error transaction sets reply flag: err_tx.payload"
    );
}

fn test_router() -> WireframeRouter {
    WireframeRouter::new(
        Arc::new(XorCompatibility::disabled()),
        Arc::new(ClientCompatibility::from_handshake(
            &HandshakeMetadata::default(),
        )),
    )
}

/// Tests that truncated input returns error.
#[rstest]
#[tokio::test]
async fn process_transaction_bytes_truncated_input() {
    let pool = dummy_pool();
    let mut session = Session::default();
    let peer = "127.0.0.1:12345".parse().expect("valid address");
    let messaging = NoopOutboundMessaging;
    let presence = PresenceRegistry::default();
    let router = test_router();

    // Send only 10 bytes (less than HEADER_LEN = 20).
    let truncated = vec![0u8; 10];
    let result = router
        .route(
            &truncated,
            RouteContext {
                peer,
                pool,
                session: &mut session,
                messaging: &messaging,
                presence: &presence,
                presence_connection_id: OutboundConnectionId::new(1),
            },
        )
        .await;

    // Should return an error transaction.
    assert!(
        result.len() >= HEADER_LEN,
        "process transaction bytes truncated input: expected result.len() >= HEADER_LEN"
    );
    let reply_header = FrameHeader::from_bytes(
        result[..HEADER_LEN]
            .try_into()
            .expect("header slice should be exact size"),
    );
    assert_eq!(
        reply_header.error, ERR_INTERNAL,
        "process transaction bytes truncated input: reply_header.error"
    );
}

/// Route one transaction and return the reply's header.
///
/// # Parameters
///
/// * `header` - Header of the transaction to route.
/// * `payload` - Payload bytes to accompany it.
///
/// # Errors
///
/// Returns an error if the fixed peer address does not parse, or if the reply
/// is shorter than a header. Arranging a test can fail, and a helper is not a
/// test: the failure belongs to the caller, which is the test, rather than to
/// a panic here that would name this function instead of the case.
async fn assert_error_reply(header: FrameHeader, payload: &[u8]) -> anyhow::Result<FrameHeader> {
    let pool = dummy_pool();
    let mut session = Session::default();
    let peer: SocketAddr = "127.0.0.1:12345".parse()?;
    let messaging = NoopOutboundMessaging;
    let presence = PresenceRegistry::default();
    let router = test_router();

    let frame = transaction_bytes(&header, payload);

    let result = router
        .route(
            &frame,
            RouteContext {
                peer,
                pool,
                session: &mut session,
                messaging: &messaging,
                presence: &presence,
                presence_connection_id: OutboundConnectionId::new(1),
            },
        )
        .await;

    let reply_header: &[u8; HEADER_LEN] = result
        .get(..HEADER_LEN)
        .ok_or_else(|| anyhow::anyhow!("reply shorter than a header: {} bytes", result.len()))?
        .try_into()?;
    Ok(FrameHeader::from_bytes(reply_header))
}

/// Tests that payload length mismatches preserve the original transaction ID.
#[rstest]
#[tokio::test]
async fn process_transaction_bytes_preserves_id_on_payload_mismatch() -> anyhow::Result<()> {
    let header = FrameHeader {
        flags: 0,
        is_reply: 0,
        ty: 200,
        id: 4242,
        error: 0,
        total_size: 4,
        data_size: 4,
    };
    let reply_header = assert_error_reply(header, &[]).await?;
    assert_eq!(
        reply_header.id, 4242,
        "process transaction bytes preserves id on payload mismatch: reply_header.id"
    );
    assert_eq!(
        reply_header.ty, 200,
        "process transaction bytes preserves id on payload mismatch: reply_header.ty"
    );
    assert_eq!(
        reply_header.error, ERR_INTERNAL,
        "process transaction bytes preserves id on payload mismatch: reply_header.error"
    );
    Ok(())
}

/// Tests that unknown transaction type returns error code 3.
#[rstest]
#[tokio::test]
async fn process_transaction_bytes_unknown_type() -> anyhow::Result<()> {
    // Create a transaction with unknown type (65535).
    let header = FrameHeader {
        flags: 0,
        is_reply: 0,
        ty: 65535,
        id: 123,
        error: 0,
        total_size: 0,
        data_size: 0,
    };
    let reply_header = assert_error_reply(header, &[]).await?;
    assert_eq!(
        reply_header.is_reply, 1,
        "process transaction bytes unknown type: reply_header.is_reply"
    );
    assert_eq!(reply_header.id, 123, "transaction ID should be preserved");
    assert_eq!(
        reply_header.error, ERR_UNKNOWN_TYPE,
        "process transaction bytes unknown type: reply_header.error"
    );
    Ok(())
}
