//! Telemetry tests for refused Wireframe outbound pushes.
//!
//! Each refusal must emit a warning with only a fixed error variant and a
//! numeric target, increment the bounded refusal counter once, and never log
//! the message payload.

use rstest::rstest;
use tokio::runtime::Runtime;
use wireframe::{
    push::{PushHandle, PushQueues},
    session::ConnectionId,
};

use super::{
    OutboundConnectionId,
    OutboundError,
    OutboundMessaging,
    OutboundPriority,
    OutboundTarget,
    WireframeOutboundMessaging,
    tests::{queues, reply, sessions},
};
use crate::{
    transaction::{FrameHeader, Transaction},
    wireframe::{
        codec::HotlineFrame,
        telemetry::OUTBOUND_PUSH_REFUSALS_TOTAL,
        test_helpers::{
            metrics::RecordingMetrics,
            tracing::{RecordedEvent, RecordingSubscriber},
        },
    },
};

const PUSH_REFUSAL_MESSAGE: &str = "outbound push refused";
const BROADCAST_REFUSAL_MESSAGE: &str = "outbound broadcast refused: no active connections";
const PAYLOAD_MARKER: &str = "secret-payload-marker";

fn refusal_frame() -> Transaction {
    Transaction {
        header: FrameHeader {
            flags: 0,
            is_reply: 1,
            ty: 302,
            id: 99,
            error: 0,
            total_size: 0,
            data_size: 0,
        },
        payload: PAYLOAD_MARKER.as_bytes().to_vec(),
    }
}

fn assert_no_payload_logged(events: &[RecordedEvent]) {
    assert!(
        !events.iter().any(|event| {
            event.field("payload").is_some()
                || event
                    .message()
                    .is_some_and(|message| message.contains(PAYLOAD_MARKER))
        }),
        "refused push logs must not include message payloads"
    );
}

fn assert_refusal_diagnostic(
    events: &[RecordedEvent],
    expected_message: &str,
    expected_error: &str,
    expected_target: Option<u64>,
) {
    let diagnostics: Vec<&RecordedEvent> = events
        .iter()
        .filter(|event| event.message() == Some(expected_message))
        .collect();
    assert_eq!(
        diagnostics.len(),
        1,
        "one refused push must emit exactly one warning"
    );
    let diagnostic = diagnostics[0];
    assert_eq!(
        diagnostic.level(),
        tracing::Level::WARN,
        "refused pushes must be logged at warning level"
    );
    assert_eq!(
        diagnostic.field("error"),
        Some(expected_error),
        "refusal must record the fixed error variant"
    );
    let expected_names = if expected_target.is_some() {
        vec!["error", "target"]
    } else {
        vec!["error"]
    };
    assert_eq!(
        diagnostic.field_names(),
        expected_names,
        "refusal warning must not include payload or unbounded fields"
    );
    if let Some(target) = expected_target {
        let target = target.to_string();
        assert_eq!(
            diagnostic.field("target"),
            Some(target.as_str()),
            "refusal target must be the numeric connection identifier"
        );
    }
    assert_no_payload_logged(events);
}

fn assert_refusal_metric(metrics: &RecordingMetrics, expected_error: &str) {
    assert_eq!(
        metrics.counter_value(OUTBOUND_PUSH_REFUSALS_TOTAL, &[("error", expected_error)]),
        1,
        "refusal counter must increment once for {expected_error}"
    );
    let mxd_entries: Vec<(String, u64)> = metrics
        .counter_entries()
        .into_iter()
        .filter(|(key, _)| key.starts_with(OUTBOUND_PUSH_REFUSALS_TOTAL))
        .collect();
    assert_eq!(
        mxd_entries,
        vec![(
            format!("{OUTBOUND_PUSH_REFUSALS_TOTAL}{{error={expected_error}}}"),
            1,
        )],
        "refusal counter must use only the fixed error label"
    );
}

fn capture_outcome<T>(
    rt: &Runtime,
    future: impl std::future::Future<Output = T>,
) -> (T, Vec<RecordedEvent>, RecordingMetrics) {
    let subscriber = RecordingSubscriber::default();
    let metrics = RecordingMetrics::new();
    let dispatch = tracing::Dispatch::new(subscriber.clone());
    let outcome =
        metrics.scope(|| tracing::dispatcher::with_default(&dispatch, || rt.block_on(future)));
    (outcome, subscriber.take_events(), metrics)
}

enum MissingTargetCall {
    PushCurrent,
    Broadcast,
}

impl MissingTargetCall {
    async fn call(
        self,
        messaging: &WireframeOutboundMessaging,
        reply: Transaction,
    ) -> Result<(), OutboundError> {
        match self {
            Self::PushCurrent => {
                messaging
                    .push(OutboundTarget::Current, reply, OutboundPriority::High)
                    .await
            }
            Self::Broadcast => messaging.broadcast(reply, OutboundPriority::High).await,
        }
    }
}

#[rstest]
#[case::broadcast(MissingTargetCall::Broadcast, Some(BROADCAST_REFUSAL_MESSAGE))]
#[case::push_current(MissingTargetCall::PushCurrent, None)]
fn missing_target_telemetry(
    reply: Transaction,
    #[case] call: MissingTargetCall,
    #[case] expected_message: Option<&str>,
) {
    let rt = Runtime::new().expect("runtime");
    let messaging = WireframeOutboundMessaging::new(OutboundConnectionId::new(1), sessions());
    let (result, events, metrics) = capture_outcome(&rt, call.call(&messaging, reply));
    let error = result.expect_err("missing target must be refused");
    assert_eq!(
        error,
        OutboundError::TargetUnavailable,
        "a missing target must report the target unavailable"
    );
    if let Some(message) = expected_message {
        assert_refusal_diagnostic(&events, message, "TargetUnavailable", None);
    } else {
        assert!(
            events.is_empty(),
            "awaited pushes are logged by the retrying caller, not the adapter"
        );
    }
    assert_refusal_metric(&metrics, "TargetUnavailable");
}

#[rstest]
fn awaited_push_refusal_is_counted_once(reply: Transaction) {
    let rt = Runtime::new().expect("runtime");
    let sessions = sessions();
    let (queues, handle) = queues();
    drop(queues);
    let id = OutboundConnectionId::new(17);
    assert!(
        sessions.insert(ConnectionId::new(id.as_u64()), &handle),
        "closed handle should register"
    );
    let messaging = WireframeOutboundMessaging::new(id, sessions);
    let (result, events, metrics) = capture_outcome(
        &rt,
        messaging.push(OutboundTarget::Current, reply, OutboundPriority::Low),
    );
    let error = result.expect_err("closed lane must refuse the awaited push");
    assert_eq!(
        error,
        OutboundError::QueueClosed,
        "a closed lane must map to QueueClosed"
    );
    assert!(
        events.is_empty(),
        "awaited push refusals are logged by the caller with retry context"
    );
    assert_refusal_metric(&metrics, "QueueClosed");
}

fn refusal_queues(case: &str) -> (Option<PushQueues<HotlineFrame>>, PushHandle<HotlineFrame>) {
    match case {
        "QueueFull" => {
            let (queues, handle) = queues();
            (Some(queues), handle)
        }
        "QueueClosed" => {
            let (queues, handle) = queues();
            drop(queues);
            (None, handle)
        }
        "RateLimited" => {
            let (queues, handle) = PushQueues::<HotlineFrame>::builder()
                .high_capacity(4)
                .low_capacity(4)
                .rate(Some(1))
                .build()
                .expect("rate-limited queues");
            (Some(queues), handle)
        }
        "FrameTooLarge" => {
            let (queues, handle) = PushQueues::<HotlineFrame>::builder()
                .high_capacity(1)
                .low_capacity(1)
                .unlimited()
                .max_frame_len(4, |frame: &HotlineFrame| frame.payload().len())
                .build()
                .expect("frame-limited queues");
            (Some(queues), handle)
        }
        other => panic!("unhandled case {other}"),
    }
}

async fn drive_refusal(
    messaging: &WireframeOutboundMessaging,
    handle: &PushHandle<HotlineFrame>,
    case: &str,
) -> Result<(), OutboundError> {
    match case {
        "QueueFull" => handle
            .push_high_priority(HotlineFrame::OutboundTransaction(
                refusal_frame().to_bytes(),
            ))
            .await
            .expect("fill the refusing lane"),
        "RateLimited" => messaging
            .broadcast(refusal_frame(), OutboundPriority::High)
            .await
            .expect("first broadcast spends the only permit"),
        _ => {}
    }
    messaging
        .broadcast(refusal_frame(), OutboundPriority::High)
        .await
}

fn expected_refusal_error(case: &str) -> OutboundError {
    match case {
        "QueueFull" => OutboundError::QueueFull,
        "QueueClosed" => OutboundError::QueueClosed,
        "RateLimited" => OutboundError::RateLimited,
        "FrameTooLarge" => OutboundError::FrameTooLarge {
            size: refusal_frame().to_bytes().len(),
            max: 4,
        },
        other => panic!("unhandled case {other}"),
    }
}

#[rstest]
#[case::queue_full("QueueFull")]
#[case::closed("QueueClosed")]
#[case::rate_limited("RateLimited")]
#[case::frame_too_large("FrameTooLarge")]
fn broadcast_refusals_warn_and_count_each_fixed_variant(#[case] expected_error: &str) {
    let rt = Runtime::new().expect("runtime");
    let sessions = sessions();
    let (queues, handle) = refusal_queues(expected_error);
    let target = OutboundConnectionId::new(41);
    assert!(
        sessions.insert(ConnectionId::new(target.as_u64()), &handle),
        "refusing handle should register"
    );
    let messaging = WireframeOutboundMessaging::new(target, sessions);
    let (result, events, metrics) =
        capture_outcome(&rt, drive_refusal(&messaging, &handle, expected_error));
    drop(queues);
    let error = result.expect_err("refusing broadcast must fail");
    assert_eq!(
        error,
        expected_refusal_error(expected_error),
        "refusal reason {expected_error} must map to its OutboundError variant"
    );
    assert_refusal_diagnostic(
        &events,
        PUSH_REFUSAL_MESSAGE,
        expected_error,
        Some(target.as_u64()),
    );
    assert_refusal_metric(&metrics, expected_error);
}
