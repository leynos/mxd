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
            } else {
                log_unmapped_decode_failure(unmapped_decode_category(err));
            }
            Ok(())
        }
        .boxed()
    }
}

/// Return the fixed diagnostic category for an unmapped handshake decode error.
const fn unmapped_decode_category(_err: &DecodeError) -> &'static str { "unmapped_decode_error" }

/// Log an unmapped preamble decode failure without exposing raw error text.
fn log_unmapped_decode_failure(category: &'static str) {
    warn!(
        error_category = category,
        "handshake preamble decode failed without a Hotline error code"
    );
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
#[path = "handshake_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "handshake_bdd.rs"]
mod bdd;
