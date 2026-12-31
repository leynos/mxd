//! Real-socket lifecycle tests for the production Wireframe application.
//!
//! This target exercises the unmodified production builder and observed-hook
//! setup through the shared fixtures in `tests/lifecycle_common`. It covers two
//! overlapping clients sharing one prepared graph, invalid and unsupported
//! preamble rejection, stalled and aborted preambles, receiver-specific XOR
//! replies, and clean teardown; the sibling `_life` target covers failure,
//! shutdown, and teardown scenarios, while `_abort` covers runtime-drop cleanup
//! without asynchronous teardown.

use std::{
    io::{Read, Write},
    time::Duration,
};

use anyhow::Result;
use lifecycle_common::*;
use lifecycle_production::*;
use lifecycle_production_login::perform_logins;
use lifecycle_production_scenario::*;
use lifecycle_started::*;
use mxd::{
    commands::ERR_INTERNAL_SERVER,
    field_id::FieldId,
    server::wireframe::test_support::LifecycleOptions,
    transaction::decode_params,
    transaction_type::TransactionType,
    wireframe::{
        compat::XorCompatibility,
        test_helpers::{preamble_bytes, xor_bytes},
    },
};
#[path = "lifecycle_common/mod.rs"]
mod lifecycle_common;
#[path = "lifecycle_common/production.rs"]
mod lifecycle_production;
#[path = "lifecycle_common/production_login.rs"]
mod lifecycle_production_login;
#[path = "lifecycle_common/production_scenario.rs"]
mod lifecycle_production_scenario;
#[path = "lifecycle_common/started.rs"]
mod lifecycle_started;
use test_util::AnyError;
use wireframe_testing::ShutdownOutcome;

#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_clients_exercise_shared_graph_and_receiver_compatibility() -> Result<(), AnyError> {
    let mut ctx = connect_and_login_clients().await?;
    check_client_info_reply(&mut ctx)?;
    check_directed_push(&mut ctx).await?;
    check_broadcast(&mut ctx).await?;
    drop(ctx.xored);
    check_disconnect_notification(
        &mut ctx.plain,
        ctx.started.presence.as_ref(),
        ctx.xored_user_id,
    )
    .await?;

    let unknown = make_transaction(TransactionType::Other(900), 501, &[])?;
    ctx.plain.write_all(&unknown.to_bytes())?;
    let reply_header = read_header_from_stream(&mut ctx.plain)?;
    let _ = read_payload_from_stream(&mut ctx.plain, reply_header.data_size as usize)?;
    assert_eq!(
        reply_header.error, ERR_INTERNAL_SERVER,
        "remaining client must continue serving after peer disconnect"
    );

    drop(ctx.plain);
    wait_for_empty_registries(&ctx.started).await?;
    ctx.started.shutdown().await?;
    assert_eq!(
        ctx.started.server.shutdown_outcome(),
        Some(ShutdownOutcome::Completed),
        "server shutdown must complete cleanly"
    );
    Ok(())
}

#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invalid_and_unsupported_preambles_are_rejected_before_setup() -> Result<(), AnyError> {
    let fixture = Fixture::new().await?;
    let mut started = Started::start(&fixture, LifecycleOptions::default()).await?;
    let addr = started.addr;

    let mut invalid = connect(addr)?;
    invalid.write_all(&preamble_bytes(*b"NOPE", *b"CHAT", TEST_VERSION, 0))?;
    assert_eq!(
        recv_handshake_reply(&mut invalid)?,
        HANDSHAKE_ERR_INVALID,
        "invalid protocol id must fail preamble validation"
    );

    let mut unsupported = connect(addr)?;
    unsupported.write_all(&preamble_bytes(
        *mxd::protocol::PROTOCOL_ID,
        *b"CHAT",
        mxd::protocol::VERSION + 1,
        0,
    ))?;
    assert_eq!(
        recv_handshake_reply(&mut unsupported)?,
        HANDSHAKE_ERR_UNSUPPORTED,
        "unsupported protocol version must be rejected"
    );

    assert!(
        started.setup_records().is_empty(),
        "rejected preambles must not invoke app setup"
    );
    assert!(
        started.sessions.active_ids().is_empty(),
        "no sessions must remain"
    );
    started.shutdown().await?;
    Ok(())
}

#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stalled_and_aborted_preambles_never_create_setup_state() -> Result<(), AnyError> {
    let fixture = Fixture::new().await?;
    let options = LifecycleOptions {
        handshake_timeout: Some(SHORT_HANDSHAKE),
        ..LifecycleOptions::default()
    };
    let mut started = Started::start(&fixture, options).await?;
    let addr = started.addr;

    let mut stalled = connect(addr)?;
    assert_eq!(
        recv_handshake_reply(&mut stalled)?,
        HANDSHAKE_ERR_TIMEOUT,
        "stalled preamble must produce timeout reply"
    );
    let mut closed = [0u8; 1];
    assert_transport_closed(
        stalled.read(&mut closed),
        "stalled preamble connection must close",
    );

    let mut aborted = connect(addr)?;
    aborted.write_all(&preamble(0)[..5])?;
    drop(aborted);
    tokio::time::sleep(Duration::from_millis(50)).await;

    assert!(
        started.setup_records().is_empty(),
        "failed and aborted preambles must never run app setup"
    );
    assert!(
        started.sessions.active_ids().is_empty(),
        "no sessions must remain"
    );
    assert!(
        started.bridge.is_empty(),
        "no compatibility entries must remain"
    );
    started.shutdown().await?;
    Ok(())
}

#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn receiver_specific_reply_xor_transforms_text_reply_for_xor_client() -> Result<(), AnyError>
{
    let fixture = Fixture::new().await?;
    let mut started = Started::start(&fixture, LifecycleOptions::default()).await?;
    let mut client = connect(started.addr)?;
    client.write_all(&handshake_bytes(2))?;
    assert_eq!(
        recv_handshake_reply(&mut client)?,
        HANDSHAKE_OK,
        "XOR handshake must succeed"
    );
    let login = xor_login_transaction(b"alice", b"secret", TEST_VERSION, 14)?;
    client.write_all(&login.to_bytes())?;
    let login_header = read_header_from_stream(&mut client)?;
    let _ = read_payload_from_stream(&mut client, login_header.data_size as usize)?;
    assert_eq!(login_header.error, 0, "SynHX login must succeed");

    let request = make_transaction(TransactionType::GetFileNameList, 15, &[])?;
    client.write_all(&request.to_bytes())?;
    let reply_header = read_header_from_stream(&mut client)?;
    let payload = read_payload_from_stream(&mut client, reply_header.data_size as usize)?;
    assert_eq!(
        reply_header.error, 0,
        "file list request must succeed for the XOR client"
    );
    let fields = decode_params(&payload)?;
    assert_eq!(
        fields,
        vec![
            (FieldId::FileName, xor_bytes(b"fileA.txt")),
            (FieldId::FileName, xor_bytes(b"fileC.txt")),
        ],
        "reply text fields must be XOR-encoded exactly once for the XOR receiver"
    );
    let decoded = XorCompatibility::enabled().decode_payload(&payload)?;
    let decoded_fields = decode_params(&decoded)?;
    assert_eq!(
        decoded_fields,
        vec![
            (FieldId::FileName, b"fileA.txt".to_vec()),
            (FieldId::FileName, b"fileC.txt".to_vec()),
        ],
        "one decode restores the original file names"
    );
    drop(client);
    wait_for_empty_registries(&started).await?;
    started.shutdown().await?;
    Ok(())
}

#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unmodified_production_builder_serves_two_clients_and_cleans_up() -> Result<(), AnyError> {
    let fixture = Fixture::new().await?;
    fixture.grant_bob_file_visibility().await?;
    let mut started = ProductionServer::start(&fixture).await?;
    let mut plain = connect(started.addr)?;
    plain.write_all(&handshake_bytes(0))?;
    assert_eq!(
        recv_handshake_reply(&mut plain)?,
        HANDSHAKE_OK,
        "plain client handshake through the production builder must succeed"
    );
    let mut xored = connect(started.addr)?;
    xored.write_all(&handshake_bytes(2))?;
    assert_eq!(
        recv_handshake_reply(&mut xored)?,
        HANDSHAKE_OK,
        "XOR client handshake through the production builder must succeed"
    );

    let xored_user_id = perform_logins(&mut plain, &mut xored, fixture.presence.as_ref())?;
    check_client_info_reply_for(&mut xored, xored_user_id)?;
    check_file_list_reply(&mut plain, false, 16)?;
    check_file_list_reply(&mut xored, true, 17)?;

    drop(xored);
    check_disconnect_notification(&mut plain, fixture.presence.as_ref(), xored_user_id).await?;

    let unknown = make_transaction(TransactionType::Other(900), 503, &[])?;
    plain.write_all(&unknown.to_bytes())?;
    let reply_header = read_header_from_stream(&mut plain)?;
    let _ = read_payload_from_stream(&mut plain, reply_header.data_size as usize)?;
    assert_eq!(
        reply_header.error, ERR_INTERNAL_SERVER,
        "remaining client must stay usable after production teardown of its peer"
    );

    drop(plain);
    poll_until(|| fixture.presence.online_snapshots().is_empty()).await?;
    started.shutdown().await?;
    assert_eq!(
        started.server.shutdown_outcome(),
        Some(ShutdownOutcome::Completed),
        "production server shutdown must complete cleanly"
    );
    Ok(())
}
