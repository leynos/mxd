//! Wireframe handshake hooks for Hotline connections.
//!
//! This module wires the Hotline handshake semantics into the Wireframe runtime
//! by registering preamble callbacks that emit the standard 8-byte reply and
//! enforce the protocol's idle timeout. The callbacks perform only bounded
//! stream I/O: the accepted preamble remains in Wireframe's connection context
//! for later setup, so no task-local or global hand-off is used.

use std::{io, time::Duration};

use bincode::error::DecodeError;
use futures_util::{FutureExt, future::BoxFuture};
use tokio::net::TcpStream;
use tracing::warn;
use wireframe::{
    app::Packet,
    codec::FrameCodec,
    serializer::Serializer,
    server::{AppFactory, ServerState, WireframeServer},
};

use super::preamble::HotlinePreamble;
use crate::protocol::{
    HANDSHAKE_ERR_INVALID,
    HANDSHAKE_ERR_TIMEOUT,
    HANDSHAKE_ERR_UNSUPPORTED_VERSION,
    HANDSHAKE_INVALID_PROTOCOL_TOKEN,
    HANDSHAKE_OK,
    HANDSHAKE_UNSUPPORTED_VERSION_TOKEN,
    write_handshake_reply,
};

/// Attach Hotline handshake behaviour to a [`WireframeServer`].
///
/// The returned server writes the Hotline reply on success, returns Hotline
/// error codes on decode failures, and times out idle sockets after `timeout`.
/// Tests may call this with a shorter duration, while production code should
/// use [`crate::protocol::HANDSHAKE_TIMEOUT`].
#[must_use]
pub fn install<F, S, Ser, Ctx, E, Codec>(
    server: WireframeServer<F, HotlinePreamble, S, Ser, Ctx, E, Codec>,
    timeout: Duration,
) -> WireframeServer<F, HotlinePreamble, S, Ser, Ctx, E, Codec>
where
    F: AppFactory<Ser, Ctx, E, Codec>,
    S: ServerState,
    Ser: Serializer + Send + Sync,
    Ctx: Send + 'static,
    E: Packet,
    Codec: FrameCodec,
{
    server
        .on_preamble_decode_success(success_handler())
        .on_preamble_decode_failure(failure_handler())
        .preamble_timeout(timeout)
}

fn success_handler()
-> impl for<'a> Fn(&'a HotlinePreamble, &'a mut TcpStream) -> BoxFuture<'a, io::Result<()>>
+ Send
+ Sync
+ 'static {
    move |_preamble, stream| {
        async move {
            // A failed peer-address lookup, like any write error below, rejects
            // the connection before application setup runs.
            if let Err(error) = stream.peer_addr() {
                warn!(%error, "failed to retrieve peer address during handshake");
                return Err(error);
            }
            write_handshake_reply(stream, HANDSHAKE_OK).await
        }
        .boxed()
    }
}

fn failure_handler()
-> impl for<'a> Fn(&'a DecodeError, &'a mut TcpStream) -> BoxFuture<'a, io::Result<()>>
+ Send
+ Sync
+ 'static {
    move |err, stream| {
        async move {
            if let Some(code) = error_code_for_decode(err) {
                write_handshake_reply(stream, code).await?;
            }
            Ok(())
        }
        .boxed()
    }
}

fn error_code_for_decode(err: &DecodeError) -> Option<u32> {
    match err {
        DecodeError::OtherString(text) => error_code_from_str(text),
        DecodeError::Other(text) => error_code_from_str(text),
        DecodeError::Io { inner, .. } if inner.kind() == io::ErrorKind::TimedOut => {
            Some(HANDSHAKE_ERR_TIMEOUT)
        }
        _ => None,
    }
}

fn is_invalid_protocol(text: &str) -> bool { text.starts_with(HANDSHAKE_INVALID_PROTOCOL_TOKEN) }

fn is_unsupported_version(text: &str) -> bool {
    text.starts_with(HANDSHAKE_UNSUPPORTED_VERSION_TOKEN)
}

fn error_code_from_str(text: &str) -> Option<u32> {
    if is_invalid_protocol(text) {
        Some(HANDSHAKE_ERR_INVALID)
    } else if is_unsupported_version(text) {
        Some(HANDSHAKE_ERR_UNSUPPORTED_VERSION)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    //! Tests for this module.
    use std::time::Duration;

    use rstest::rstest;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
        sync::oneshot,
        time::timeout,
    };
    use wireframe::{
        app::{Envelope, WireframeApp},
        codec::FrameCodec,
        serializer::BincodeSerializer,
        server::{ServerError, WireframeServer},
    };

    use super::HotlinePreamble;
    use crate::{
        protocol::{
            HANDSHAKE_ERR_INVALID,
            HANDSHAKE_ERR_TIMEOUT,
            HANDSHAKE_ERR_UNSUPPORTED_VERSION,
            HANDSHAKE_OK,
            HANDSHAKE_TIMEOUT,
            PROTOCOL_ID,
            VERSION,
        },
        wireframe::{
            codec::HotlineFrameCodec,
            test_helpers::{preamble_bytes, recv_reply},
        },
    };

    type HotlineApp = WireframeApp<BincodeSerializer, (), Envelope, HotlineFrameCodec>;
    type HotlineFactory =
        wireframe::server::PrebuiltAppFactory<BincodeSerializer, (), Envelope, HotlineFrameCodec>;
    type UnboundHotlineServer = WireframeServer<
        HotlineFactory,
        HotlinePreamble,
        wireframe::server::Unbound,
        BincodeSerializer,
        (),
        Envelope,
        HotlineFrameCodec,
    >;

    /// Build an unbound Hotline server with the installed handshake hooks.
    fn build_unbound(app: HotlineApp, timeout: Duration) -> UnboundHotlineServer {
        let server = WireframeServer::from_app(app).with_preamble::<HotlinePreamble>();
        super::install(server, timeout)
    }

    /// Start a handshake server on the caller's runtime.
    ///
    /// The server runs as a spawned task rather than being driven to
    /// completion here, so callers stay on the runtime they called from and
    /// the task keeps serving while they await a reply.
    pub(super) fn start_server(timeout: Duration) -> (std::net::SocketAddr, oneshot::Sender<()>) {
        let server = build_unbound(HotlineApp::default(), timeout);
        let bind_addr = match "127.0.0.1:0".parse() {
            Ok(addr) => addr,
            Err(err) => panic!("parse socket addr: {err}"),
        };
        let server = match server.bind(bind_addr) {
            Ok(server) => server,
            Err(err) => panic!("bind: {err}"),
        };
        let Some(addr) = server.local_addr() else {
            panic!("failed to obtain server.local_addr() when setting up handshake");
        };
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        tokio::spawn(async move {
            let _ = server
                .run_with_shutdown(async {
                    let _ = shutdown_rx.await;
                })
                .await;
        });
        (addr, shutdown_tx)
    }

    #[rstest]
    #[tokio::test]
    async fn replies_success() {
        let (addr, shutdown) = start_server(HANDSHAKE_TIMEOUT);
        let mut stream = TcpStream::connect(addr).await.expect("connect");
        let bytes = preamble_bytes(*PROTOCOL_ID, *b"CHAT", VERSION, 7);
        stream.write_all(&bytes).await.expect("write handshake");

        let reply = recv_reply(&mut stream).await.expect("handshake reply");
        assert_eq!(
            &reply[0..4],
            PROTOCOL_ID,
            "handshake reply must carry the Hotline protocol id"
        );
        assert_eq!(
            u32::from_be_bytes(
                reply[4..8]
                    .try_into()
                    .expect("convert reply slice to array (ok)")
            ),
            HANDSHAKE_OK,
            "valid handshake must be acknowledged with HANDSHAKE_OK"
        );
        let _ = shutdown.send(());
    }

    #[rstest]
    #[case(*b"WRNG", HANDSHAKE_ERR_INVALID)]
    #[case(*PROTOCOL_ID, HANDSHAKE_ERR_UNSUPPORTED_VERSION)]
    #[tokio::test]
    async fn replies_handshake_errors(#[case] protocol: [u8; 4], #[case] expected: u32) {
        let (addr, shutdown) = start_server(HANDSHAKE_TIMEOUT);
        let mut stream = TcpStream::connect(addr).await.expect("connect");
        let version = if expected == HANDSHAKE_ERR_UNSUPPORTED_VERSION {
            VERSION + 1
        } else {
            VERSION
        };
        let bytes = preamble_bytes(protocol, *b"CHAT", version, 0);
        stream.write_all(&bytes).await.expect("write handshake");

        let reply = recv_reply(&mut stream).await.expect("handshake reply");
        assert_eq!(
            u32::from_be_bytes(
                reply[4..8]
                    .try_into()
                    .expect("convert reply slice to array (error path)")
            ),
            expected,
            "handshake error reply must carry the expected error code"
        );
        let _ = shutdown.send(());
    }

    #[rstest]
    #[tokio::test]
    async fn replies_timeout_for_idle_socket() {
        let (addr, shutdown) = start_server(Duration::from_millis(100));
        let mut stream = TcpStream::connect(addr).await.expect("connect");

        let reply = timeout(Duration::from_secs(1), recv_reply(&mut stream))
            .await
            .expect("reply timed out in test")
            .expect("handshake reply");
        assert_eq!(
            u32::from_be_bytes(
                reply[4..8]
                    .try_into()
                    .expect("convert reply slice to array (timeout)")
            ),
            HANDSHAKE_ERR_TIMEOUT,
            "idle handshake must time out with HANDSHAKE_ERR_TIMEOUT"
        );
        let _ = shutdown.send(());
    }

    #[rstest]
    #[tokio::test]
    async fn prep_failure_never_signals_ready() {
        use wireframe::push::PushQueuesBuilder;

        let (ready_tx, ready_rx) = oneshot::channel();
        let app = HotlineApp::default().with_push_queues(
            PushQueuesBuilder::<<HotlineFrameCodec as FrameCodec>::Frame>::default()
                .high_capacity(0)
                .low_capacity(1),
        );
        let server = build_unbound(app, HANDSHAKE_TIMEOUT).ready_signal(ready_tx);
        let bound = server
            .bind("127.0.0.1:0".parse().expect("loopback"))
            .expect("bind");
        match bound.spawn().await {
            Ok(_) => panic!("invalid push config must fail preparation"),
            Err(error) => assert!(
                matches!(error, ServerError::Prepare(_)),
                "expected Prepare error, got {error:?}"
            ),
        }
        assert!(
            ready_rx.await.is_err(),
            "readiness must not fire when preparation fails"
        );
    }

    #[rstest]
    #[tokio::test]
    async fn failed_success_callback_rejects_connection_without_setup() {
        use std::io;

        let setup_count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let observed = std::sync::Arc::clone(&setup_count);
        let app = HotlineApp::default().on_connection_setup(move |_view| {
            let observed = std::sync::Arc::clone(&observed);
            async move {
                observed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        });
        let app = match app {
            Ok(app) => app,
            Err(err) => panic!("setup install: {err}"),
        };
        let server = WireframeServer::from_app(app).with_preamble::<HotlinePreamble>();
        // Install the production hooks first, then replace the success callback
        // with one that fails. Alpha2 keeps a single success slot and the last
        // registration wins, so this is the callback the connection observes.
        let server = super::install(server, HANDSHAKE_TIMEOUT).on_preamble_decode_success(
            |_p: &HotlinePreamble, _stream: &mut TcpStream| {
                use futures_util::FutureExt;
                async { Err::<(), io::Error>(io::Error::other("reject after success")) }.boxed()
            },
        );
        let bound = server
            .bind("127.0.0.1:0".parse().expect("loopback"))
            .expect("bind");
        let addr = bound.local_addr().expect("local addr");
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        tokio::spawn(async move {
            let _ = bound
                .run_with_shutdown(async {
                    let _ = shutdown_rx.await;
                })
                .await;
        });

        let mut stream = TcpStream::connect(addr).await.expect("connect");
        let bytes = preamble_bytes(*PROTOCOL_ID, *b"CHAT", VERSION, 0);
        stream.write_all(&bytes).await.expect("write handshake");
        let mut buf = [0u8; 1];
        let outcome = tokio::time::timeout(Duration::from_secs(1), stream.read(&mut buf))
            .await
            .expect("connection must be rejected promptly after a failed success callback");
        assert!(
            matches!(outcome, Ok(0) | Err(_)),
            "rejected connection must close or reset the socket, got {outcome:?}"
        );
        assert_eq!(
            setup_count.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "failed success callback must not create connection state"
        );
        let _ = shutdown_tx.send(());
    }
}

#[cfg(test)]
#[path = "handshake_bdd.rs"]
mod bdd;
