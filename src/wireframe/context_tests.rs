//! Unit tests for connection setup state, fail-closed handling and cleanup.
//!
//! These tests exercise [`ConnectionStateFactory::build`], lifecycle tracing,
//! and at-most-once teardown directly against the in-process session,
//! compatibility and presence registries. They complement the real-socket
//! lifecycle suites under `tests/wireframe_production_lifecycle*.rs` and the
//! push-policy unit tests under `src/wireframe/outbound_tests.rs`.

use std::net::SocketAddr;

use rstest::rstest;
use tracing::Level;
use wireframe::{
    push::{PushHandle, PushQueues},
    session::ConnectionId,
};

use super::*;
use crate::{
    presence::PresenceSnapshot,
    protocol::{PROTOCOL_ID, VERSION},
    wireframe::{
        codec::HotlineFrame,
        test_helpers::{
            dummy_pool,
            preamble_bytes,
            tracing::{RecordedEvent, RecordingSubscriber},
        },
    },
};

pub(super) const RECIPIENT_ID: u64 = 99_001;

pub(super) fn factory() -> ConnectionStateFactory {
    ConnectionStateFactory::new(
        dummy_pool(),
        Arc::new(argon2::Argon2::default()),
        Arc::new(PresenceRegistry::default()),
        ConnectionRegistries::new(Arc::default(), Arc::default()),
    )
}

pub(super) fn preamble_view() -> HotlinePreamble {
    HotlinePreamble::try_from(preamble_bytes(*PROTOCOL_ID, *b"CHAT", VERSION, 7))
        .expect("valid preamble")
}

pub(super) fn peer(addr: &str) -> SocketAddr { addr.parse().expect("valid addr") }

pub(super) fn full_view(id: u64, addr: &str) -> ConnectionView<'static> {
    ConnectionView::detached()
        .with_connection_id(ConnectionId::new(id))
        .with_peer_addr(Some(peer(addr)))
        .with_preamble(preamble_view())
}

fn view_missing(
    id: Option<u64>,
    addr: Option<&str>,
    with_preamble: bool,
) -> ConnectionView<'static> {
    let mut view = ConnectionView::detached();
    if let Some(value) = id {
        view = view.with_connection_id(ConnectionId::new(value));
    }
    if let Some(addr) = addr {
        view = view.with_peer_addr(Some(peer(addr)));
    }
    if with_preamble {
        view = view.with_preamble(preamble_view());
    }
    view
}

pub(super) fn capture_events<T>(action: impl FnOnce() -> T) -> (T, Vec<RecordedEvent>) {
    let subscriber = RecordingSubscriber::default();
    let dispatch = tracing::Dispatch::new(subscriber.clone());
    let result = tracing::dispatcher::with_default(&dispatch, action);
    (result, subscriber.take_events())
}

fn only_event_matching<'a>(
    events: &'a [RecordedEvent],
    predicate: impl Fn(&RecordedEvent) -> bool,
    description: &str,
) -> &'a RecordedEvent {
    let matching: Vec<_> = events.iter().filter(|event| predicate(event)).collect();
    assert_eq!(matching.len(), 1, "expected exactly one {description}");
    matching[0]
}

pub(super) fn only_event(events: &[RecordedEvent], level: Level) -> &RecordedEvent {
    only_event_matching(
        events,
        |event| event.level() == level,
        &format!("{level} event"),
    )
}

pub(super) fn event_with_message<'a>(
    events: &'a [RecordedEvent],
    message: &str,
) -> &'a RecordedEvent {
    only_event_matching(
        events,
        |event| event.message() == Some(message),
        &format!("{message:?} event"),
    )
}

pub(super) fn register_presence(
    factory: &ConnectionStateFactory,
    id: OutboundConnectionId,
    name: &str,
) -> i32 {
    let upserted = factory
        .presence
        .upsert(PresenceSnapshot {
            connection_id: id,
            user_id: 0,
            display_name: name.to_owned(),
            icon_id: 0,
            status_flags: 0,
        })
        .expect("presence snapshot");
    upserted.snapshot.user_id
}

pub(super) fn register_recipient(
    factory: &ConnectionStateFactory,
) -> (PushQueues<HotlineFrame>, PushHandle<HotlineFrame>, i32) {
    let (queues, handle) = PushQueues::<HotlineFrame>::builder()
        .high_capacity(1)
        .low_capacity(1)
        .build()
        .expect("recipient queues");
    assert!(
        factory
            .sessions
            .insert(ConnectionId::new(RECIPIENT_ID), &handle),
        "recipient handle registers"
    );
    let bob_id = register_presence(factory, OutboundConnectionId::new(RECIPIENT_ID), "bob");
    (queues, handle, bob_id)
}

pub(super) async fn disconnect_types(queues: &mut PushQueues<HotlineFrame>) -> Vec<u16> {
    let mut types = Vec::new();
    while let Ok(Some((_, frame))) =
        tokio::time::timeout(std::time::Duration::from_millis(20), queues.recv()).await
    {
        let HotlineFrame::OutboundTransaction(bytes) = frame else {
            panic!("unexpected frame");
        };
        let parsed = crate::transaction::parse_transaction(&bytes).expect("parse 302");
        types.push(parsed.header.ty);
    }
    types
}

#[rstest]
fn valid_setup_state_registers_compat_and_starts_unauthenticated() {
    let factory = factory();
    let peer: SocketAddr = "127.0.0.1:9000".parse().expect("valid addr");
    let (state, events) = capture_events(|| factory.build(&full_view(4, "127.0.0.1:9000")));
    assert!(state.is_valid(), "valid inputs must produce valid state");
    let context = state.context().expect("valid context");
    assert_eq!(context.peer, peer, "state must retain the real peer");
    assert_eq!(state.handshake().sub_version, 7, "metadata must match");
    assert!(
        factory.compat_bridge.lookup(ConnectionId::new(4)).is_some(),
        "valid setup must register the compatibility bridge entry"
    );
    let established = event_with_message(&events, "hotline connection established");
    assert_eq!(established.level(), Level::INFO, "setup logs at info level");
    assert_eq!(established.field("connection_id"), Some("4"), "setup id");
    assert_eq!(established.field("outcome"), Some("ready"), "setup outcome");
    assert!(
        established.field("peer").is_none(),
        "setup log must not include the peer address"
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let session = state.session().lock().await;
        assert!(
            session.user_id.is_none(),
            "connection starts unauthenticated"
        );
    });
}

#[rstest]
#[case((Some(5), Some("127.0.0.1:9001"), false, "missing_preamble", Some("5")))]
#[case((Some(7), None, true, "missing_peer_addr", Some("7")))]
#[case((None, Some("127.0.0.1:9003"), true, "missing_connection_id", None))]
fn missing_setup_inputs_fail_closed_without_registration(
    #[case] case: (Option<u64>, Option<&str>, bool, &str, Option<&str>),
) {
    let (id, addr, with_preamble, expected_reason, expected_id) = case;
    let factory = factory();
    let view = view_missing(id, addr, with_preamble);
    let (state, events) = capture_events(|| factory.build(&view));
    assert!(!state.is_valid(), "missing input must fail closed");
    assert!(state.context().is_none(), "invalid state has no context");
    assert!(state.outbound().is_none(), "invalid state has no outbound");
    let warning = only_event(&events, Level::WARN);
    assert_eq!(
        warning.message(),
        Some("connection setup failed closed"),
        "fail-closed message"
    );
    assert_eq!(
        warning.field("reason"),
        Some(expected_reason),
        "fail-closed reason must be a fixed category"
    );
    assert_eq!(
        warning.field("connection_id"),
        expected_id,
        "fail-closed id"
    );
    assert!(
        warning.field("peer").is_none() && warning.field("error").is_none(),
        "fail-closed warning must not record peer addresses or raw errors"
    );
    assert!(
        !events
            .iter()
            .any(|event| event.message() == Some("hotline connection established")),
        "failed setup must not log successful establishment"
    );
    if let Some(value) = id {
        assert!(
            factory
                .compat_bridge
                .lookup(ConnectionId::new(value))
                .is_none(),
            "invalid setup must not register a bridge entry"
        );
    }
}

fn registered_connection(
    factory: &ConnectionStateFactory,
    id: u64,
    addr: &str,
) -> (ConnectionState, i32) {
    let (state, build_events) = capture_events(|| factory.build(&full_view(id, addr)));
    assert!(
        build_events
            .iter()
            .any(|event| event.message() == Some("hotline connection established")),
        "setup must log establishment"
    );
    let (_queues, handle) = PushQueues::<HotlineFrame>::builder()
        .high_capacity(1)
        .low_capacity(1)
        .build()
        .expect("push queues");
    assert!(
        state
            .outbound()
            .expect("valid state has outbound")
            .register_handle(&handle),
        "valid state must accept the published handle"
    );
    let alice_id = register_presence(factory, state.outbound_id(), "alice");
    assert!(
        factory
            .compat_bridge
            .lookup(ConnectionId::new(id))
            .is_some(),
        "valid setup must register the compatibility bridge entry"
    );
    (state, alice_id)
}

struct TeardownExpectation<'a> {
    id: u64,
    alice_id: i32,
    outcome: &'a str,
}

fn assert_teardown_released(
    factory: &ConnectionStateFactory,
    expectation: &TeardownExpectation<'_>,
    teardown_events: &[RecordedEvent],
) {
    let key = ConnectionId::new(expectation.id);
    let teardown = only_event(teardown_events, Level::INFO);
    assert_eq!(
        teardown.message(),
        Some("hotline connection teardown"),
        "teardown message"
    );
    assert_eq!(
        teardown.field("connection_id"),
        Some(expectation.id.to_string().as_str()),
        "teardown connection id"
    );
    assert_eq!(
        teardown.field("outcome"),
        Some(expectation.outcome),
        "teardown outcome must record how cleanup happened"
    );
    assert!(
        factory.compat_bridge.lookup(key).is_none(),
        "cleanup or drop must release the bridge registration"
    );
    assert!(
        factory.sessions.get(&key).is_none(),
        "cleanup or drop must release the session handle"
    );
    assert!(
        factory
            .presence
            .snapshot_for_user_id(expectation.alice_id)
            .is_none(),
        "cleanup or drop must release presence state"
    );
}

#[rstest]
#[case(9, "127.0.0.1:9004", true, "cleaned")]
#[case(6, "127.0.0.1:9002", false, "dropped")]
fn cleanup_and_drop_release_registrations_at_most_once(
    #[case] id: u64,
    #[case] addr: &str,
    #[case] use_cleanup: bool,
    #[case] expected_outcome: &str,
) {
    let factory = factory();
    let (mut state, alice_id) = registered_connection(&factory, id, addr);
    let ((), teardown_events) = capture_events(|| {
        if use_cleanup {
            state.cleanup();
            state.cleanup();
            drop(state);
        } else {
            drop(state);
        }
    });
    let expectation = TeardownExpectation {
        id,
        alice_id,
        outcome: expected_outcome,
    };
    assert_teardown_released(&factory, &expectation, &teardown_events);
}

#[cfg(test)]
#[path = "context_cleanup_tests.rs"]
mod cleanup_tests;
