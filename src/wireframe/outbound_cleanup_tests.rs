//! At-most-once cleanup fan-out tests for Wireframe outbound connections.
//!
//! These tests exercise `src/wireframe/outbound.rs` and the RAII cleanup path
//! in `ConnectionState`/`ConnectionRegistration`, which removes the session,
//! compatibility bridge, and presence registrations before delivering a single
//! disconnect notification. They complement the direct queue and push-error
//! cases in `src/wireframe/outbound_tests.rs`.

use std::sync::Arc;

use rstest::rstest;
use tokio::runtime::Runtime;
use wireframe::session::ConnectionId;

use super::{
    tests::{queues, sessions},
    *,
};
use crate::{
    presence::{PresenceRegistry, PresenceSnapshot},
    wireframe::codec::HotlineFrame,
};

fn snapshot(connection_id: OutboundConnectionId, user_id: i32, name: &str) -> PresenceSnapshot {
    PresenceSnapshot {
        connection_id,
        user_id,
        display_name: name.to_owned(),
        icon_id: 0,
        status_flags: 0,
    }
}

fn assert_no_second_notification(
    rt: &Runtime,
    queues: &mut wireframe::push::PushQueues<HotlineFrame>,
) {
    let delivered = rt.block_on(async {
        let (_, frame) = queues.recv().await.expect("one disconnect notification");
        let HotlineFrame::OutboundTransaction(bytes) = frame else {
            panic!("expected an outbound transaction frame, got {frame:?}");
        };
        let parsed = crate::transaction::parse_transaction(&bytes).expect("parse transaction");
        assert_eq!(
            parsed.header.ty, 302,
            "disconnect notification must be a notify-delete-user transaction"
        );
        tokio::time::timeout(std::time::Duration::from_millis(100), queues.recv())
            .await
            .ok()
            .flatten()
    });
    assert!(delivered.is_none(), "no second notification");
}

#[rstest]
fn cleanup_fans_out_disconnect_notification_at_most_once() {
    let rt = Runtime::new().expect("runtime");
    let sessions = sessions();
    let presence = Arc::new(PresenceRegistry::default());
    let departing_id = OutboundConnectionId::new(1);
    let departing = WireframeOutboundConnection::new(
        departing_id,
        Arc::clone(&sessions),
        Arc::clone(&presence),
    );
    let remaining_id = OutboundConnectionId::new(2);
    let (_departing_queues, departing_handle) = queues();
    assert!(
        sessions.insert(ConnectionId::new(departing_id.as_u64()), &departing_handle),
        "departing handle registers"
    );
    assert!(
        sessions
            .get(&ConnectionId::new(departing_id.as_u64()))
            .is_some(),
        "departing session must be present before cleanup"
    );
    let (mut queues, handle) = queues();
    assert!(
        sessions.insert(ConnectionId::new(remaining_id.as_u64()), &handle),
        "remaining handle registers"
    );
    presence
        .upsert(snapshot(departing_id, 7, "alice"))
        .expect("departing presence");
    presence
        .upsert(snapshot(remaining_id, 8, "bob"))
        .expect("remaining presence");

    departing.cleanup();
    departing.cleanup();
    drop(departing);

    let key = ConnectionId::new(departing_id.as_u64());
    assert!(
        sessions.get(&key).is_none(),
        "cleanup removes session entry"
    );
    assert!(
        presence.snapshot_for_user_id(7).is_none(),
        "cleanup removes presence"
    );
    assert_no_second_notification(&rt, &mut queues);
    drop(handle);
}
