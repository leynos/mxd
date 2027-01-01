//! Unit tests for wireframe outbound messaging.

use std::sync::Arc;

use rstest::{fixture, rstest};
use tokio::runtime::Runtime;
use wireframe::{
    push::{PushHandle, PushPriority, PushQueues},
    session::{ConnectionId, SessionRegistry},
};

use super::*;
use crate::{
    field_id::FieldId,
    presence::{PresenceRegistry, PresenceSnapshot},
    transaction::{FrameHeader, decode_params},
    wireframe::codec::HotlineFrame,
};

pub(super) fn sessions() -> Arc<SessionRegistry<HotlineFrame>> {
    Arc::new(SessionRegistry::default())
}

pub(super) fn queues() -> (PushQueues<HotlineFrame>, PushHandle<HotlineFrame>) {
    PushQueues::<HotlineFrame>::builder()
        .high_capacity(1)
        .low_capacity(1)
        .build()
        .expect("push queues")
}

#[fixture]
pub(super) fn reply() -> Transaction {
    Transaction {
        header: FrameHeader {
            flags: 0,
            is_reply: 1,
            ty: 1,
            id: 7,
            error: 0,
            total_size: 0,
            data_size: 0,
        },
        payload: Vec::new(),
    }
}

#[rstest]
fn push_to_current_requires_handle(reply: Transaction) {
    let sessions = sessions();
    let connection = Arc::new(WireframeOutboundConnection::new(
        OutboundConnectionId::new(1),
        Arc::clone(&sessions),
        Arc::new(PresenceRegistry::default()),
    ));
    let messaging = WireframeOutboundMessaging::new(connection.id(), sessions);
    let rt = Runtime::new().expect("runtime");

    let err = rt
        .block_on(messaging.push(OutboundTarget::Current, reply, OutboundPriority::High))
        .expect_err("missing handle");

    assert_eq!(
        err,
        OutboundError::TargetUnavailable,
        "pushing without a registered handle must report the target unavailable"
    );
}

#[rstest]
fn push_to_current_enqueues_frame(reply: Transaction) {
    let sessions = sessions();
    let id = OutboundConnectionId::new(1);
    let connection = Arc::new(WireframeOutboundConnection::new(
        id,
        Arc::clone(&sessions),
        Arc::new(PresenceRegistry::default()),
    ));
    let messaging = WireframeOutboundMessaging::new(connection.id(), Arc::clone(&sessions));
    let rt = Runtime::new().expect("runtime");

    let (mut queues, handle) = queues();
    connection.register_handle(&handle);

    rt.block_on(messaging.push(
        OutboundTarget::Current,
        reply.clone(),
        OutboundPriority::High,
    ))
    .expect("push ok");

    let (priority, frame) = rt
        .block_on(async { queues.recv().await })
        .expect("frame queued");
    assert_eq!(
        priority,
        PushPriority::High,
        "high-priority push must be queued on the high-priority lane"
    );
    let HotlineFrame::OutboundTransaction(bytes) = frame else {
        panic!("expected an outbound transaction frame, got {frame:?}");
    };
    let parsed = crate::transaction::parse_transaction(&bytes).expect("parse reply");
    assert_eq!(
        parsed, reply,
        "queued frame must preserve the outbound transaction"
    );
}

#[rstest]
fn dropping_connection_broadcasts_notify_delete_user() {
    let rt = Runtime::new().expect("runtime");
    let sessions = sessions();
    let presence = Arc::new(PresenceRegistry::default());

    let departing_id = OutboundConnectionId::new(1);
    let departing = Arc::new(WireframeOutboundConnection::new(
        departing_id,
        Arc::clone(&sessions),
        Arc::clone(&presence),
    ));
    let remaining_id = OutboundConnectionId::new(2);
    let remaining = Arc::new(WireframeOutboundConnection::new(
        remaining_id,
        Arc::clone(&sessions),
        Arc::clone(&presence),
    ));

    let (mut queues, handle) = queues();
    assert!(
        sessions.insert(ConnectionId::new(remaining_id.as_u64()), &handle),
        "the remaining connection handle should register in the session registry"
    );

    let departing_presence = presence
        .upsert(PresenceSnapshot {
            connection_id: departing_id,
            user_id: 7,
            display_name: "alice".to_owned(),
            icon_id: 0,
            status_flags: 0,
        })
        .expect("insert departing presence");
    presence
        .upsert(PresenceSnapshot {
            connection_id: remaining_id,
            user_id: 8,
            display_name: "bob".to_owned(),
            icon_id: 0,
            status_flags: 0,
        })
        .expect("insert remaining presence");

    rt.block_on(async {
        drop(departing);
        tokio::task::yield_now().await;
        let (_, frame) = queues.recv().await.expect("queued disconnect notification");
        let HotlineFrame::OutboundTransaction(bytes) = frame else {
            panic!("expected an outbound transaction frame, got {frame:?}");
        };
        let parsed = crate::transaction::parse_transaction(&bytes).expect("parse transaction");
        assert_eq!(
            parsed.header.ty, 302,
            "disconnect notification must be a notify-delete-user transaction"
        );
        let params = decode_params(&parsed.payload).expect("decode params");
        let user_id = params
            .iter()
            .find(|(field_id, _)| *field_id == FieldId::UserId)
            .map(|(_, field)| i32::from_be_bytes(field.as_slice().try_into().expect("user id")))
            .expect("user id field");
        assert_eq!(
            user_id, departing_presence.snapshot.user_id,
            "disconnect notification must name the departing user"
        );
    });

    drop(remaining);
}

#[rstest]
fn broadcast_without_handles_reports_target_unavailable(reply: Transaction) {
    let rt = Runtime::new().expect("runtime");
    let messaging = WireframeOutboundMessaging::new(OutboundConnectionId::new(1), sessions());
    let error = rt
        .block_on(messaging.broadcast(reply, OutboundPriority::High))
        .expect_err("empty registry");
    assert_eq!(
        error,
        OutboundError::TargetUnavailable,
        "broadcast without live connections must report the target unavailable"
    );
}

#[rstest]
fn broadcast_full_lane_reports_queue_full_and_delivers_to_healthy_peer(reply: Transaction) {
    let rt = Runtime::new().expect("runtime");
    let sessions = sessions();
    let (mut full_queues, full_handle) = queues();
    let (mut healthy_queues, healthy_handle) = queues();
    let full_id = OutboundConnectionId::new(1);
    let healthy_id = OutboundConnectionId::new(2);
    assert!(
        sessions.insert(ConnectionId::new(full_id.as_u64()), &full_handle),
        "full lane handle should register"
    );
    assert!(
        sessions.insert(ConnectionId::new(healthy_id.as_u64()), &healthy_handle),
        "healthy lane handle should register"
    );
    let filler = HotlineFrame::OutboundTransaction(reply.to_bytes());
    rt.block_on(async {
        full_handle
            .push_high_priority(filler.clone())
            .await
            .expect("fill the full lane");
        let messaging = WireframeOutboundMessaging::new(healthy_id, Arc::clone(&sessions));
        let error = messaging
            .broadcast(reply.clone(), OutboundPriority::High)
            .await
            .expect_err("full lane must report an error");
        assert_eq!(
            error,
            OutboundError::QueueFull,
            "a full peer lane must map to QueueFull"
        );
        let (_, delivered) = healthy_queues
            .recv()
            .await
            .expect("healthy peer must still receive the broadcast");
        assert_eq!(
            delivered,
            HotlineFrame::OutboundTransaction(reply.to_bytes()),
            "broadcast must not short-circuit before healthy peers"
        );
        let (_, queued_filler) = full_queues.recv().await.expect("the filler stays queued");
        assert_eq!(
            queued_filler, filler,
            "the refused frame must not be queued"
        );
    });
}

#[rstest]
fn broadcast_closed_lane_reports_closed(reply: Transaction) {
    let rt = Runtime::new().expect("runtime");
    let sessions = sessions();
    let (queues, handle) = queues();
    let id = OutboundConnectionId::new(3);
    assert!(
        sessions.insert(ConnectionId::new(id.as_u64()), &handle),
        "closed lane handle should register"
    );
    drop(queues);
    let messaging = WireframeOutboundMessaging::new(id, sessions);
    let error = rt
        .block_on(messaging.broadcast(reply, OutboundPriority::High))
        .expect_err("closed lane must fail");
    assert_eq!(
        error,
        OutboundError::QueueClosed,
        "a closed peer lane must map to QueueClosed"
    );
}

#[rstest]
fn broadcast_rate_limited_lane_reports_rate_limited(reply: Transaction) {
    let rt = Runtime::new().expect("runtime");
    let sessions = sessions();
    let (mut queues, handle) = PushQueues::<HotlineFrame>::builder()
        .high_capacity(4)
        .low_capacity(4)
        .rate(Some(1))
        .build()
        .expect("rate-limited queues");
    let id = OutboundConnectionId::new(4);
    assert!(
        sessions.insert(ConnectionId::new(id.as_u64()), &handle),
        "rate-limited handle should register"
    );
    let messaging = WireframeOutboundMessaging::new(id, sessions);
    rt.block_on(async {
        messaging
            .broadcast(reply.clone(), OutboundPriority::High)
            .await
            .expect("first broadcast spends the only permit");
        let error = messaging
            .broadcast(reply.clone(), OutboundPriority::High)
            .await
            .expect_err("exhausted permit must refuse the second broadcast");
        assert_eq!(
            error,
            OutboundError::RateLimited,
            "an exhausted push budget must map to RateLimited"
        );
        let (_, first) = queues.recv().await.expect("first broadcast queued");
        assert_eq!(
            first,
            HotlineFrame::OutboundTransaction(reply.to_bytes()),
            "the refused broadcast must not be queued"
        );
    });
}

#[rstest]
fn broadcast_oversized_frame_reports_frame_too_large(reply: Transaction) {
    let rt = Runtime::new().expect("runtime");
    let sessions = sessions();
    let (_queues, handle) = PushQueues::<HotlineFrame>::builder()
        .high_capacity(1)
        .low_capacity(1)
        .unlimited()
        .max_frame_len(4, |frame: &HotlineFrame| frame.payload().len())
        .build()
        .expect("frame-limited queues");
    let id = OutboundConnectionId::new(5);
    assert!(
        sessions.insert(ConnectionId::new(id.as_u64()), &handle),
        "frame-limited handle should register"
    );
    let messaging = WireframeOutboundMessaging::new(id, sessions);
    let error = rt
        .block_on(messaging.broadcast(reply.clone(), OutboundPriority::High))
        .expect_err("oversized frame must fail");
    assert_eq!(
        error,
        OutboundError::FrameTooLarge {
            size: reply.to_bytes().len(),
            max: 4,
        },
        "an oversized broadcast must map to FrameTooLarge"
    );
}
