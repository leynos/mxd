//! Helpers for the production two-client lifecycle integration target.
//!
//! The main test stays readable by delegating setup, login, reply, push,
//! broadcast and disconnect checks to these focused helpers.

use std::io::Write;

use anyhow::{Result, anyhow};
use mxd::{
    PresenceRegistry,
    field_id::FieldId,
    server::{
        outbound::{OutboundConnectionId, OutboundMessaging, OutboundPriority, OutboundTarget},
        wireframe::test_support::{ConnectionSetupRecord, LifecycleOptions},
    },
    transaction::decode_params,
    transaction_type::TransactionType,
    wireframe::{compat::XorCompatibility, test_helpers::xor_bytes},
};
use test_util::AnyError;

use crate::{
    lifecycle_common::{
        Fixture,
        HANDSHAKE_OK,
        connect,
        handshake_bytes,
        make_transaction,
        read_header_from_stream,
        read_payload_from_stream,
        recv_handshake_reply,
    },
    lifecycle_production::field_value,
    lifecycle_started::{Started, poll_until, wait_for_setups_count},
};

/// State shared by the two-client lifecycle checks.
pub struct TwoClientContext {
    _fixture: Fixture,
    /// Running harness and registries.
    pub started: Started,
    /// Blocking plaintext client stream.
    pub plain: std::net::TcpStream,
    /// Blocking XOR client stream.
    pub xored: std::net::TcpStream,
    /// Recorded setup facts for the plain client.
    pub plain_record: ConnectionSetupRecord,
    /// Recorded setup facts for the XOR client.
    pub xored_record: ConnectionSetupRecord,
    /// Presence user id of the XOR client.
    pub xored_user_id: i32,
}

/// Connect both clients, complete setup and verify distinct identities.
pub async fn connect_and_login_clients() -> Result<TwoClientContext, AnyError> {
    let fixture = Fixture::new().await?;
    let started = Started::start(&fixture, LifecycleOptions::default()).await?;
    let addr = started.addr;

    let mut plain = connect(addr)?;
    plain.write_all(&handshake_bytes(0))?;
    assert_eq!(
        recv_handshake_reply(&mut plain)?,
        HANDSHAKE_OK,
        "plain client handshake must succeed"
    );
    let plain_peer = plain.local_addr()?;
    let mut xored = connect(addr)?;
    xored.write_all(&handshake_bytes(2))?;
    assert_eq!(
        recv_handshake_reply(&mut xored)?,
        HANDSHAKE_OK,
        "XOR client handshake must succeed"
    );
    let xored_peer = xored.local_addr()?;

    wait_for_setups_count(&started, 2).await?;
    let records = started.setup_records();
    let plain_record = records
        .iter()
        .find(|record| record.peer_addr == Some(plain_peer))
        .cloned()
        .ok_or_else(|| anyhow!("plain client setup missing"))?;
    let xored_record = records
        .iter()
        .find(|record| record.peer_addr == Some(xored_peer))
        .cloned()
        .ok_or_else(|| anyhow!("xored client setup missing"))?;
    assert!(plain_record.is_valid, "plain setup record must be valid");
    assert!(xored_record.is_valid, "xored setup record must be valid");
    assert_eq!(
        plain_record.sub_version,
        Some(0),
        "plain client must negotiate the Hotline sub-version"
    );
    assert_eq!(
        xored_record.sub_version,
        Some(2),
        "XOR client must negotiate the SynHX sub-version"
    );
    assert_ne!(
        plain_record.connection_id, xored_record.connection_id,
        "connections must receive distinct published identifiers"
    );
    let xored_user_id = crate::lifecycle_production_login::perform_logins(
        &mut plain,
        &mut xored,
        started.presence.as_ref(),
    )?;
    Ok(TwoClientContext {
        _fixture: fixture,
        started,
        plain,
        xored,
        plain_record,
        xored_record,
        xored_user_id,
    })
}

/// Verify 303 client info keeps the display name plaintext.
#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
#[expect(
    clippy::big_endian_bytes,
    reason = "Hotline protocol fields use network byte order"
)]
pub fn check_client_info_reply(ctx: &mut TwoClientContext) -> Result<(), AnyError> {
    check_client_info_reply_for(&mut ctx.xored, ctx.xored_user_id)
}

/// Verify a 303 client-info reply keeps the display name plaintext.
#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
pub fn check_client_info_reply_for(
    stream: &mut std::net::TcpStream,
    user_id: i32,
) -> Result<(), AnyError> {
    let info_request = make_transaction(
        TransactionType::GetClientInfoText,
        13,
        &[(FieldId::UserId, user_id.to_be_bytes().to_vec())],
    )?;
    stream.write_all(&info_request.to_bytes())?;
    let info_header = read_header_from_stream(stream)?;
    let info_payload = read_payload_from_stream(stream, info_header.data_size as usize)?;
    let info_fields = decode_params(&info_payload)?;
    assert_eq!(info_header.error, 0, "client-info request must succeed");
    assert_eq!(
        field_value(&info_fields, FieldId::Name),
        Some(b"bob".as_slice()),
        "303 display names must stay plaintext for SynHX receivers"
    );
    assert_eq!(
        field_value(&info_fields, FieldId::Data),
        Some(b"".as_slice()),
        "303 Data field must remain present and plaintext"
    );
    Ok(())
}

/// Request the file list and verify text fields for one receiver.
#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
pub fn check_file_list_reply(
    stream: &mut std::net::TcpStream,
    is_xored: bool,
    id: u32,
) -> Result<(), AnyError> {
    let request = make_transaction(TransactionType::GetFileNameList, id, &[])?;
    stream.write_all(&request.to_bytes())?;
    let reply_header = read_header_from_stream(stream)?;
    let payload = read_payload_from_stream(stream, reply_header.data_size as usize)?;
    assert_eq!(
        reply_header.error, 0,
        "file list request must succeed for the receiver"
    );
    let fields = decode_params(&payload)?;
    let xored_a = xor_bytes(b"fileA.txt");
    let xored_c = xor_bytes(b"fileC.txt");
    let expected_files: [(&[u8], &[u8]); 2] = if is_xored {
        [
            (b"fileA.txt", xored_a.as_slice()),
            (b"fileC.txt", xored_c.as_slice()),
        ]
    } else {
        [(b"fileA.txt", b"fileA.txt"), (b"fileC.txt", b"fileC.txt")]
    };
    let expected_fields = expected_files
        .iter()
        .map(|(_, wire)| (FieldId::FileName, (*wire).to_vec()))
        .collect::<Vec<_>>();
    assert_eq!(
        fields, expected_fields,
        "file list text fields must be receiver-specific and transformed once"
    );
    if is_xored {
        let decoded = XorCompatibility::enabled().decode_payload(&payload)?;
        let decoded_fields = decode_params(&decoded)?;
        let original = expected_files
            .iter()
            .map(|(plain, _)| (FieldId::FileName, (*plain).to_vec()))
            .collect::<Vec<_>>();
        assert_eq!(
            decoded_fields, original,
            "one XOR decode must restore the original file names"
        );
    }
    Ok(())
}

/// Definition of one directed push check.
pub struct PushCheck<'a> {
    /// TCP stream that should receive the push.
    pub stream: &'a mut std::net::TcpStream,
    /// Target connection identifier.
    pub connection_id: OutboundConnectionId,
    /// Whether this receiver negotiated XOR compatibility.
    pub is_xored: bool,
}

/// Push one transaction to each receiver and verify receiver-specific XOR.
pub async fn check_directed_push(ctx: &mut TwoClientContext) -> Result<(), AnyError> {
    let pushed_text = b"Bob-On-Wire";
    let push_tx = make_transaction(
        TransactionType::Other(301),
        41,
        &[(FieldId::Data, pushed_text.to_vec())],
    )?;
    let xored_connection_id = ctx
        .xored_record
        .connection_id
        .ok_or_else(|| anyhow!("missing xored connection id"))?;
    let messaging = mxd::wireframe::outbound::WireframeOutboundMessaging::new(
        OutboundConnectionId::new(xored_connection_id.as_u64()),
        ctx.started.sessions.clone(),
    );
    let plain_id = OutboundConnectionId::new(
        ctx.plain_record
            .connection_id
            .ok_or_else(|| anyhow!("missing plain connection id"))?
            .as_u64(),
    );
    send_and_check_push(
        &messaging,
        &push_tx,
        pushed_text,
        PushCheck {
            stream: &mut ctx.plain,
            connection_id: plain_id,
            is_xored: false,
        },
    )
    .await?;
    let xored_id = OutboundConnectionId::new(xored_connection_id.as_u64());
    send_and_check_push(
        &messaging,
        &push_tx,
        pushed_text,
        PushCheck {
            stream: &mut ctx.xored,
            connection_id: xored_id,
            is_xored: true,
        },
    )
    .await
}

/// Send one push and check the receiver wire bytes.
pub async fn send_and_check_push(
    messaging: &mxd::wireframe::outbound::WireframeOutboundMessaging,
    push_tx: &mxd::transaction::Transaction,
    pushed_text: &[u8],
    check: PushCheck<'_>,
) -> Result<(), AnyError> {
    messaging
        .push(
            OutboundTarget::Connection(check.connection_id),
            push_tx.clone(),
            OutboundPriority::High,
        )
        .await?;
    let push_header = read_header_from_stream(check.stream)?;
    let payload = read_payload_from_stream(check.stream, push_header.data_size as usize)?;
    let fields = decode_params(&payload)?;
    if check.is_xored {
        assert_eq!(
            field_value(&fields, FieldId::Data),
            Some(xor_bytes(pushed_text).as_slice()),
            "XOR receiver must observe XOR-encoded push text"
        );
        let decoded = XorCompatibility::enabled().decode_payload(&payload)?;
        let transformed_fields = decode_params(&decoded)?;
        assert_eq!(
            field_value(&transformed_fields, FieldId::Data),
            Some(pushed_text),
            "XOR codec must restore original text"
        );
    } else {
        assert_eq!(
            field_value(&fields, FieldId::Data),
            Some(pushed_text),
            "plain receiver must observe plaintext push text"
        );
    }
    Ok(())
}

/// Broadcast to both receivers and verify each receiver's wire bytes.
pub async fn check_broadcast(ctx: &mut TwoClientContext) -> Result<(), AnyError> {
    let broadcast_tx = make_transaction(
        TransactionType::Other(301),
        42,
        &[(FieldId::Data, b"Broadcast".to_vec())],
    )?;
    let source_connection_id = ctx
        .xored_record
        .connection_id
        .ok_or_else(|| anyhow!("missing source connection id"))?;
    let messaging = mxd::wireframe::outbound::WireframeOutboundMessaging::new(
        OutboundConnectionId::new(source_connection_id.as_u64()),
        ctx.started.sessions.clone(),
    );
    messaging
        .broadcast(broadcast_tx, OutboundPriority::Low)
        .await?;
    check_broadcast_receiver(&mut ctx.plain, false)?;
    check_broadcast_receiver(&mut ctx.xored, true)
}

/// Decode one broadcast frame and verify its receiver-specific bytes.
#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
pub fn check_broadcast_receiver(
    stream: &mut std::net::TcpStream,
    is_xored: bool,
) -> Result<(), AnyError> {
    let header = read_header_from_stream(stream)?;
    let payload = read_payload_from_stream(stream, header.data_size as usize)?;
    let fields = decode_params(&payload)?;
    let expected: &[u8] = b"Broadcast";
    let value = field_value(&fields, FieldId::Data).ok_or_else(|| anyhow!("missing Data field"))?;
    if is_xored {
        assert_eq!(
            value,
            xor_bytes(expected).as_slice(),
            "XOR broadcast must be XOR encoded"
        );
    } else {
        assert_eq!(value, expected, "plain broadcast must be plaintext");
    }
    Ok(())
}

/// Drop the XOR client and verify the plain receiver gets 302.
pub async fn check_disconnect_notification(
    plain: &mut std::net::TcpStream,
    presence: &PresenceRegistry,
    xored_user_id: i32,
) -> Result<(), AnyError> {
    let delete_h = read_header_from_stream(plain)?;
    let delete_payload = read_payload_from_stream(plain, delete_h.data_size as usize)?;
    let delete_fields = decode_params(&delete_payload)?;
    assert_eq!(delete_h.ty, 302, "disconnect must send 302 notification");
    let delete_user_id = field_value(&delete_fields, FieldId::UserId)
        .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
        .map(decode_user_id);
    assert_eq!(
        delete_user_id,
        Some(xored_user_id),
        "302 UserId must identify the departed presence entry"
    );
    poll_until(|| presence.online_snapshots().len() == 1).await?;
    Ok(())
}

#[expect(
    clippy::big_endian_bytes,
    reason = "Hotline protocol fields use network byte order"
)]
fn decode_user_id(bytes: [u8; 4]) -> i32 { i32::from_be_bytes(bytes) }
