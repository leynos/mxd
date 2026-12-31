//! Failure, teardown, and shutdown lifecycle tests for the production graph.
//!
//! This sibling of `wireframe_production_lifecycle` uses the lifecycle-specific
//! helpers in `tests/lifecycle_common/life.rs` and shared fixtures in the
//! `lifecycle_common` module to exercise failed success callbacks, full setup
//! queues, invalid fail-closed setup, setup preemption, idle-bounded shutdown,
//! handler panics, preparation failure without readiness, and malformed-frame
//! teardown. Runtime-drop cleanup without asynchronous teardown belongs to the
//! sibling `wireframe_production_lifecycle_abort` target.

use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener as StdTcpListener},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result};
use futures_util::FutureExt;
use lifecycle_common::*;
use lifecycle_life::*;
use lifecycle_started::*;
use mxd::{
    commands::ERR_INTERNAL_SERVER,
    server::wireframe::test_support::LifecycleOptions,
    transaction::decode_params,
    transaction_type::TransactionType,
    wireframe::codec::HotlineFrame,
};
#[path = "lifecycle_common/mod.rs"]
mod lifecycle_common;
#[path = "lifecycle_common/life.rs"]
mod lifecycle_life;
#[path = "lifecycle_common/started.rs"]
mod lifecycle_started;
use test_util::AnyError;
use tokio::{io::AsyncReadExt, net::TcpStream as AsyncTcpStream, sync::Notify, time::timeout};
use wireframe::{close::CloseMode, push::PushQueuesBuilder};
use wireframe_testing::{ShutdownOutcome, spawn_wireframe_server_on};
#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_success_callback_and_pipelined_first_request() -> Result<(), AnyError> {
    let fixture = Fixture::new().await?;
    let observed = fixture.observed(LifecycleOptions::default())?;
    let setups = observed.setups_handle();
    let sessions = observed.sessions();
    let server = observed
        .into_server()
        .on_preamble_decode_success(move |_preamble, _stream| {
            async move {
                Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "injected callback failure",
                ))
            }
            .boxed()
        });
    let listener = StdTcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
    let addr = listener.local_addr()?;
    let mut running = spawn_wireframe_server_on(server, listener).await?;

    let mut rejected = connect(addr)?;
    rejected.write_all(&handshake_bytes(0))?;
    let mut reply = [0u8; 1];
    assert_transport_closed(
        rejected.read(&mut reply),
        "failed success callback must close the connection",
    );
    let setup_count = setups
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .len();
    assert_eq!(setup_count, 0, "failed callback must not invoke setup");
    assert!(
        sessions.active_ids().is_empty(),
        "failed callback must not register a session"
    );
    running.shutdown().await?;

    let mut started = Started::start(&fixture, LifecycleOptions::default()).await?;
    let mut client = connect(started.addr)?;
    let login = login_transaction(b"alice", b"secret", Some(HOTLINE19_VERSION), 88)?;
    let mut combined = handshake_bytes(0);
    combined.extend_from_slice(&login.to_bytes());
    client.write_all(&combined)?;
    let mut hdr = [0u8; mxd::protocol::REPLY_LEN];
    client.read_exact(&mut hdr)?;
    let code = decode_reply_code(hdr)?;
    assert_eq!(code, HANDSHAKE_OK, "pipelined handshake must succeed");
    let response_header = read_header_from_stream(&mut client)?;
    let response_payload =
        read_payload_from_stream(&mut client, response_header.data_size as usize)?;
    assert_eq!(response_header.error, 0, "pipelined login must succeed");
    assert!(
        !decode_params(&response_payload)?.is_empty(),
        "pipelined login must carry reply fields"
    );
    client.write_all(&make_transaction(TransactionType::Other(900), 89, &[])?.to_bytes())?;
    let unknown_reply = read_header_from_stream(&mut client)?;
    assert_eq!(
        unknown_reply.error, ERR_INTERNAL_SERVER,
        "pipelined client must stay usable"
    );
    drop(client);
    wait_for_empty_registries(&started).await?;
    started.shutdown().await?;
    Ok(())
}
#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn full_setup_queue_refuses_second_push_immediately() -> Result<(), AnyError> {
    let fixture = Fixture::new().await?;
    let outcomes = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorded = Arc::clone(&outcomes);
    let options = LifecycleOptions {
        push_queues: Some(
            PushQueuesBuilder::<HotlineFrame>::default()
                .high_capacity(1)
                .low_capacity(1)
                .unlimited(),
        ),
        setup_transform: Some(Arc::new(move |state| {
            let sink = Arc::clone(&recorded);
            Box::pin(async move {
                record_setup_queue_results(&state, &sink).await;
                state
            })
        })),
        ..LifecycleOptions::default()
    };
    let mut started = Started::start(&fixture, options).await?;
    let mut client = connect(started.addr)?;
    client.write_all(&handshake_bytes(0))?;
    assert_eq!(
        recv_handshake_reply(&mut client)?,
        HANDSHAKE_OK,
        "full setup queue client handshake must succeed"
    );
    let first = read_header_from_stream(&mut client)?;
    let _ = read_payload_from_stream(&mut client, first.data_size as usize)?;
    let log = outcomes
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    let first_entry = log.first().context("first queue probe missing")?;
    let second_entry = log.get(1).context("second queue probe missing")?;
    assert_eq!(first_entry.0, Ok(()), "first push must fit");
    assert!(second_entry.0.is_err(), "second push must be refused");
    let second_error = second_entry.0.as_ref().err().map(String::as_str);
    assert!(
        second_error
            .is_some_and(|message| message.contains("queue full") || message.contains("Full")),
        "second setup push must report a full queue, got {second_error:?}"
    );
    assert!(
        second_entry.1 < Duration::from_millis(100),
        "push must not wait"
    );
    drop(client);
    wait_for_empty_registries(&started).await?;
    started.shutdown().await?;
    Ok(())
}
#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invalid_setup_state_fails_closed_without_domain_registration() -> Result<(), AnyError> {
    let fixture = Fixture::new().await?;
    let options = LifecycleOptions {
        setup_transform: Some(Arc::new(|state| {
            Box::pin(async move {
                drop(state);
                mxd::wireframe::context::ConnectionState::invalid()
            })
        })),
        ..LifecycleOptions::default()
    };
    let mut started = Started::start(&fixture, options).await?;
    let mut client = connect(started.addr)?;
    client.write_all(&handshake_bytes(0))?;
    assert_eq!(
        recv_handshake_reply(&mut client)?,
        HANDSHAKE_OK,
        "invalid setup client handshake must succeed"
    );
    let login = login_transaction(b"alice", b"secret", Some(HOTLINE19_VERSION), 91)?;
    client.write_all(&login.to_bytes())?;
    let mut byte = [0u8; 1];
    assert_transport_closed(client.read(&mut byte), "invalid setup closes");
    let records = started.setup_records();
    assert_eq!(records.len(), 1, "one invalid setup record");
    assert!(
        !records.first().context("record missing")?.is_valid,
        "invalid"
    );
    assert!(started.sessions.active_ids().is_empty(), "no sessions");
    assert!(started.bridge.is_empty(), "no compat registration");
    assert!(
        started.presence.online_snapshots().is_empty(),
        "no presence"
    );
    drop(client);
    started.shutdown().await?;
    Ok(())
}
#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn setup_preemption_and_idle_bounded_shutdown_release_connections() -> Result<(), AnyError> {
    let fixture = Fixture::new().await?;
    let reached = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let options = setup_options_with_gate(
        LifecycleOptions::default(),
        Arc::clone(&reached),
        Arc::clone(&release),
    );
    let mut started = Started::start(&fixture, options.clone()).await?;
    let client_task = tokio::spawn({
        let addr = started.addr;
        async move {
            let mut stream = AsyncTcpStream::connect(addr).await?;
            handshake_async(&mut stream, 0).await?;
            Ok::<AsyncTcpStream, AnyError>(stream)
        }
    });
    timeout(WAIT_BUDGET, reached.notified())
        .await
        .context("setup gate timed out")?;
    let mut client = timeout(WAIT_BUDGET, client_task)
        .await?
        .context("client task join failed")??;
    poll_until(|| started.sessions.active_ids().len() == 1).await?;
    let active_ids = started.sessions.active_ids();
    let id = *active_ids
        .first()
        .context("published connection id missing")?;
    started
        .sessions
        .get(&id)
        .expect("published connection handle")
        .close(CloseMode::Immediate)
        .await?;
    let mut buf = [0u8; 1];
    let read_result = timeout(WAIT_BUDGET, client.read(&mut buf)).await?;
    assert_transport_closed(read_result, "preempted connection must close");
    wait_for_empty_registries(&started).await?;
    assert!(
        started.setup_records().is_empty(),
        "preempted setup must not complete observation"
    );
    started.shutdown().await?;

    let idle_options = LifecycleOptions::default();
    let mut idle_started = Started::start(&fixture, idle_options).await?;
    let mut idle = connect(idle_started.addr)?;
    idle.write_all(&handshake_bytes(0))?;
    assert_eq!(
        recv_handshake_reply(&mut idle)?,
        HANDSHAKE_OK,
        "idle client handshake must succeed"
    );
    wait_for_setups_count(&idle_started, 1).await?;
    let started_shutdown = Instant::now();
    let shutdown_result = timeout(WAIT_BUDGET, idle_started.server.shutdown()).await?;
    assert!(
        shutdown_result.is_ok() && started_shutdown.elapsed() <= WAIT_BUDGET,
        "bounded shutdown must complete without hanging"
    );
    assert_eq!(
        idle_started.server.shutdown_outcome(),
        Some(ShutdownOutcome::Completed),
        "shutdown outcome must complete"
    );
    let mut probe = [0u8; 1];
    assert_transport_closed(idle.read(&mut probe), "idle client closes");
    Ok(())
}
#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn handler_panic_and_teardown_release_transport_before_cleanup() -> Result<(), AnyError> {
    let fixture = Fixture::new().await?;
    let teardown_reached = Arc::new(Notify::new());
    let teardown_release = Arc::new(Notify::new());
    let teardown_seen = Arc::new(AtomicUsize::new(0));
    let hook = gated_teardown_hook(
        Arc::clone(&teardown_reached),
        Arc::clone(&teardown_release),
        Arc::clone(&teardown_seen),
    );
    let options = LifecycleOptions {
        teardown_observer: Some(hook),
        panic_on_route: true,
        ..LifecycleOptions::default()
    };
    let mut started = Started::start(&fixture, options).await?;
    let mut client = connect(started.addr)?;
    client.write_all(&handshake_bytes(0))?;
    assert_eq!(
        recv_handshake_reply(&mut client)?,
        HANDSHAKE_OK,
        "handler panic client handshake must succeed"
    );
    let login = login_transaction(b"alice", b"secret", Some(HOTLINE19_VERSION), 92)?;
    client.write_all(&login.to_bytes())?;
    poll_until(|| !started.presence.online_snapshots().is_empty()).await?;
    timeout(WAIT_BUDGET, teardown_reached.notified())
        .await
        .context("teardown hook not called")?;
    assert_eq!(teardown_seen.load(Ordering::SeqCst), 1, "teardown once");
    let mut probe = [0u8; 1];
    assert_transport_closed(client.read(&mut probe), "transport released");
    assert!(
        !started.presence.online_snapshots().is_empty(),
        "presence held"
    );
    teardown_release.notify_one();
    wait_for_empty_registries(&started).await?;
    assert_eq!(teardown_seen.load(Ordering::SeqCst), 1, "teardown once");
    drop(client);
    started.shutdown().await?;
    Ok(())
}
#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preparation_failure_never_signals_readiness_for_production_builder() -> Result<(), AnyError>
{
    let fixture = Fixture::new().await?;
    let options = LifecycleOptions {
        push_queues: Some(
            PushQueuesBuilder::<HotlineFrame>::default()
                .high_capacity(0)
                .low_capacity(1),
        ),
        ..LifecycleOptions::default()
    };
    let server = fixture.observed(options)?.into_server();
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let bound = wireframe::server::WireframeServer::ready_signal(server, ready_tx)
        .bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
    let Err(error) = bound.spawn().await else {
        return Err(anyhow::anyhow!("invalid push config must fail preparation"));
    };
    assert!(
        matches!(error, wireframe::server::ServerError::Prepare(_)),
        "preparation failure must surface as ServerError::Prepare, got {error:?}"
    );
    assert!(ready_rx.await.is_err(), "readiness must not fire");
    Ok(())
}
#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn malformed_frame_processing_error_runs_teardown_once_and_clears_state()
-> Result<(), AnyError> {
    let fixture = Fixture::new().await?;
    let teardown_seen = Arc::new(AtomicUsize::new(0));
    let hook_seen = Arc::clone(&teardown_seen);
    let options = LifecycleOptions {
        teardown_observer: Some(Arc::new(move |_id| {
            let seen = Arc::clone(&hook_seen);
            Box::pin(async move {
                seen.fetch_add(1, Ordering::SeqCst);
            })
        })),
        ..LifecycleOptions::default()
    };
    let mut started = Started::start(&fixture, options).await?;
    let mut client = connect(started.addr)?;
    client.write_all(&handshake_bytes(0))?;
    assert_eq!(
        recv_handshake_reply(&mut client)?,
        HANDSHAKE_OK,
        "malformed frame client handshake must succeed"
    );
    let login = login_transaction(b"alice", b"secret", Some(HOTLINE19_VERSION), 93)?;
    client.write_all(&login.to_bytes())?;
    let login_reply = read_header_from_stream(&mut client)?;
    let _ = read_payload_from_stream(&mut client, login_reply.data_size as usize)?;
    poll_until(|| !started.presence.online_snapshots().is_empty()).await?;
    let mut malformed = login.to_bytes();
    *malformed.first_mut().context("malformed frame byte")? = 1;
    client.write_all(&malformed)?;
    let mut probe = [0u8; 1];
    assert_transport_closed(client.read(&mut probe), "malformed frame closes");
    wait_for_empty_registries(&started).await?;
    assert_eq!(teardown_seen.load(Ordering::SeqCst), 1, "teardown once");
    drop(client);
    started.shutdown().await?;
    Ok(())
}
