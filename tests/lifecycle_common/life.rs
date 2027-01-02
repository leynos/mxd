//! Helpers used only by the lifecycle-life integration target.
//!
//! Keeping these out of the shared module avoids dead-code warnings in the
//! other lifecycle targets while the helpers remain documented and reusable.

use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow};
use mxd::{
    field_id::FieldId,
    server::{
        outbound::{OutboundMessaging, OutboundPriority, OutboundTarget},
        wireframe::test_support::{LifecycleOptions, TeardownObserver},
    },
    transaction_type::TransactionType,
    wireframe::context::ConnectionState,
};
use test_util::AnyError;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream as AsyncTcpStream,
    sync::Notify,
    time::timeout,
};

use crate::lifecycle_common::{WAIT_BUDGET, decode_reply_code, handshake_bytes, make_transaction};

/// Send a handshake preamble and validate the reply code on an async stream.
///
/// # Errors
///
/// Returns an error on I/O failure, timeout or non-zero reply code.
pub async fn handshake_async(
    stream: &mut AsyncTcpStream,
    sub_version: u16,
) -> Result<(), AnyError> {
    stream.write_all(&handshake_bytes(sub_version)).await?;
    let mut reply = [0u8; mxd::protocol::REPLY_LEN];
    timeout(WAIT_BUDGET, stream.read_exact(&mut reply))
        .await
        .context("handshake reply timed out")??;
    let code = decode_reply_code(reply)?;
    if code != 0 {
        return Err(anyhow!("handshake failed with code {code}"));
    }
    Ok(())
}

/// Build lifecycle options whose setup transform pauses on `release` after
/// signalling `reached`.
#[must_use]
pub fn setup_options_with_gate(
    options: LifecycleOptions,
    reached: Arc<Notify>,
    release: Arc<Notify>,
) -> LifecycleOptions {
    let mut gated = options;
    gated.setup_transform = Some(Arc::new(move |state| {
        let gate_reached = Arc::clone(&reached);
        let gate_release = Arc::clone(&release);
        Box::pin(async move {
            gate_reached.notify_one();
            gate_release.notified().await;
            state
        })
    }));
    gated
}

/// Outcome and elapsed time of one push attempted during setup.
pub type QueueOutcome = (Result<(), String>, Duration);

/// Record the outcome and elapsed time of two pushes attempted during setup.
pub async fn record_setup_queue_results(
    state: &ConnectionState,
    sink: &std::sync::Mutex<Vec<QueueOutcome>>,
) {
    let messaging = state
        .messaging()
        .cloned()
        .expect("valid state has messaging");
    let first = make_transaction(
        TransactionType::Other(301),
        71,
        &[(FieldId::Name, b"one".to_vec())],
    );
    let second = make_transaction(
        TransactionType::Other(301),
        72,
        &[(FieldId::Name, b"two".to_vec())],
    );
    let first_start = Instant::now();
    let first_result = match first {
        Ok(tx) => messaging
            .push(OutboundTarget::Current, tx, OutboundPriority::High)
            .await
            .map_err(|err| format!("first: {err}")),
        Err(err) => Err(format!("first tx: {err}")),
    };
    sink.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((first_result, first_start.elapsed()));
    let start = Instant::now();
    let second_result = match second {
        Ok(tx) => timeout(
            Duration::from_millis(100),
            messaging.push(OutboundTarget::Current, tx, OutboundPriority::High),
        )
        .await
        .map_or_else(
            |_| Err("second push blocked".to_owned()),
            |result| result.map_err(|err| format!("second: {err}")),
        ),
        Err(err) => Err(format!("second tx: {err}")),
    };
    sink.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((second_result, start.elapsed()));
}

/// Build a teardown observer that signals `reached` and waits for `release`.
#[must_use]
pub fn gated_teardown_hook(
    reached: Arc<Notify>,
    release: Arc<Notify>,
    seen: Arc<AtomicUsize>,
) -> TeardownObserver {
    Arc::new(move |_id| {
        let callback_reached = Arc::clone(&reached);
        let callback_release = Arc::clone(&release);
        let callback_seen = Arc::clone(&seen);
        Box::pin(async move {
            callback_seen.fetch_add(1, Ordering::SeqCst);
            callback_reached.notify_one();
            callback_release.notified().await;
        })
    })
}
