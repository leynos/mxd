//! Runtime-drop cleanup coverage for connection-owned registrations.
//!
//! Alpha2 cannot await asynchronous teardown when a connection future is
//! dropped by runtime shutdown. This suite drives a real production server on
//! a separate runtime, then drops that runtime while a client is online to
//! prove the connection-owned RAII state releases every registry entry.

use std::{
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener as StdTcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, anyhow};
use lifecycle_common::*;
use mxd::{
    PresenceRegistry,
    server::wireframe::{HotlineServer, test_support::LifecycleOptions},
    wireframe::{codec::HotlineFrame, protocol::ConnectionCompatBridge},
};
#[path = "lifecycle_common/mod.rs"]
mod lifecycle_common;
use test_util::AnyError;
use tokio::{sync::oneshot, time::timeout};
use wireframe::session::SessionRegistry;
use wireframe_testing::spawn_wireframe_server_on;

struct DropControl {
    addr_rx: oneshot::Receiver<SocketAddr>,
    trigger_tx: mpsc::Sender<()>,
    done_rx: oneshot::Receiver<()>,
    thread: JoinHandle<Result<(), AnyError>>,
}

struct RegistrySnapshot {
    sessions: Arc<SessionRegistry<HotlineFrame>>,
    bridge: Arc<ConnectionCompatBridge>,
    presence: Arc<PresenceRegistry>,
    setups: Arc<std::sync::Mutex<Vec<mxd::server::wireframe::test_support::ConnectionSetupRecord>>>,
    teardown_count: Arc<AtomicUsize>,
}

fn spawn_dropping_runtime(server: HotlineServer) -> DropControl {
    let (addr_tx, addr_rx) = oneshot::channel();
    let (trigger_tx, trigger_rx) = mpsc::channel::<()>();
    let (done_tx, done_rx) = oneshot::channel();
    let thread = std::thread::spawn(move || -> Result<(), AnyError> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        let listener = StdTcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
        let addr = listener.local_addr()?;
        let running = runtime.block_on(spawn_wireframe_server_on(server, listener))?;
        addr_tx
            .send(addr)
            .map_err(|_| anyhow!("server address receiver dropped"))?;
        trigger_rx
            .recv()
            .map_err(|_| anyhow!("runtime drop trigger dropped"))?;
        // Drop the runtime while the server handle is still alive, so the
        // connection future is dropped instead of drained through shutdown.
        drop(runtime);
        drop(running);
        done_tx
            .send(())
            .map_err(|()| anyhow!("runtime drop completion receiver dropped"))?;
        Ok(())
    });
    DropControl {
        addr_rx,
        trigger_tx,
        done_rx,
        thread,
    }
}

fn log_in_and_wait_for_presence(
    client: &mut TcpStream,
    presence: &PresenceRegistry,
    sessions: &SessionRegistry<HotlineFrame>,
) -> Result<(), AnyError> {
    client.write_all(&handshake_bytes(0))?;
    if recv_handshake_reply(client)? != HANDSHAKE_OK {
        return Err(anyhow!("handshake must succeed before login"));
    }
    let login = login_transaction(b"alice", b"secret", Some(HOTLINE19_VERSION), 94)?;
    client.write_all(&login.to_bytes())?;
    let header = read_header_from_stream(client)?;
    let _ = read_payload_from_stream(client, header.data_size as usize)?;
    let deadline = Instant::now() + WAIT_BUDGET;
    while Instant::now() < deadline {
        if !presence.online_snapshots().is_empty() && !sessions.active_ids().is_empty() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Err(anyhow!("session and presence registration timed out"))
}

fn assert_registrations_removed(client: &mut TcpStream, registries: &RegistrySnapshot) {
    let mut probe = [0u8; 1];
    assert_transport_closed(
        client.read(&mut probe),
        "runtime drop must close the client transport",
    );
    assert!(
        registries.sessions.active_ids().is_empty(),
        "runtime drop must remove the connection session handle"
    );
    assert!(
        registries.bridge.is_empty(),
        "runtime drop must remove the compatibility bridge entry"
    );
    assert!(
        registries.presence.online_snapshots().is_empty(),
        "runtime drop must remove the presence snapshot"
    );
    assert_eq!(
        registries.teardown_count.load(Ordering::SeqCst),
        0,
        "dropped connection must skip asynchronous teardown"
    );
}

#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn runtime_drop_releases_owned_registrations_without_teardown() -> Result<(), AnyError> {
    let fixture = Fixture::new().await?;
    let teardown_count = Arc::new(AtomicUsize::new(0));
    let hook_count = Arc::clone(&teardown_count);
    let options = LifecycleOptions {
        teardown_observer: Some(Arc::new(move |_id| {
            let count = Arc::clone(&hook_count);
            Box::pin(async move {
                count.fetch_add(1, Ordering::SeqCst);
            })
        })),
        ..LifecycleOptions::default()
    };
    let observed = fixture.observed(options)?;
    let registries = RegistrySnapshot {
        sessions: observed.sessions(),
        bridge: observed.compat_bridge(),
        presence: observed.presence(),
        setups: observed.setups_handle(),
        teardown_count,
    };

    let mut control = spawn_dropping_runtime(observed.into_server());
    let addr = timeout(WAIT_BUDGET, &mut control.addr_rx)
        .await
        .context("server address wait timed out")?
        .map_err(|_| anyhow!("server address channel closed"))?;
    let mut client = connect(addr)?;
    log_in_and_wait_for_presence(&mut client, &registries.presence, &registries.sessions)?;
    assert!(
        !registries.bridge.is_empty(),
        "setup must register the compatibility bridge entry"
    );
    let setup_len = registries
        .setups
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .len();
    assert_eq!(setup_len, 1, "one connection setup must complete");
    assert_eq!(
        registries.teardown_count.load(Ordering::SeqCst),
        0,
        "teardown must not run while the connection is live"
    );

    control
        .trigger_tx
        .send(())
        .map_err(|_| anyhow!("runtime drop trigger receiver dropped"))?;
    timeout(WAIT_BUDGET, &mut control.done_rx)
        .await
        .context("runtime drop timed out")?
        .map_err(|_| anyhow!("runtime drop completion channel closed"))?;
    control
        .thread
        .join()
        .map_err(|_| anyhow!("server runtime thread panicked"))??;

    assert_registrations_removed(&mut client, &registries);
    Ok(())
}
