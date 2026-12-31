//! Property tests for at-most-once connection cleanup and teardown tracing.
//!
//! These tests exercise `ConnectionState` teardown after generated pre-cleanup
//! histories: normal cleanup, drop and panic-unwinding paths release session,
//! compatibility and presence registrations exactly once, deliver one
//! disconnect notification to a live peer, and emit one teardown info event.
//! They complement the example-based cases and fail-closed tracing checks in
//! `src/wireframe/context_tests.rs` and the real-socket lifecycle suites.

use std::panic::{AssertUnwindSafe, catch_unwind};

use proptest::prelude::*;
use tracing::Level;
use wireframe::{push::PushQueues, session::ConnectionId};

use super::{
    RECIPIENT_ID,
    disconnect_types,
    factory,
    full_view,
    register_presence,
    register_recipient,
};
use crate::wireframe::{
    codec::HotlineFrame,
    context::{ConnectionState, ConnectionStateFactory},
    test_helpers::tracing::RecordingSubscriber,
};

#[derive(Debug, Clone)]
enum LifecycleStep {
    Cleanup,
    Drop,
    Fail,
}

fn lifecycle_steps_strategy() -> impl Strategy<Value = Vec<LifecycleStep>> {
    prop::collection::vec(
        prop_oneof![
            Just(LifecycleStep::Cleanup),
            Just(LifecycleStep::Drop),
            Just(LifecycleStep::Fail),
        ],
        1..=8,
    )
}

fn terminate_with(state: ConnectionState, through_cleanup: bool, panicking: bool) {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let mut value = state;
        if through_cleanup {
            value.cleanup();
            value.cleanup();
        }
        assert!(!panicking, "simulated handler panic");
        drop(value);
    }));
    assert_eq!(result.is_err(), panicking, "panic simulation result");
}

fn assert_registrations_live(factory: &ConnectionStateFactory, key: ConnectionId, user_id: i32) {
    for live in [
        factory.compat_bridge.lookup(key).is_some(),
        factory.sessions.get(&key).is_some(),
        factory.presence.snapshot_for_user_id(user_id).is_some(),
    ] {
        assert!(
            live,
            "registration for {key:?} user {user_id} must remain live"
        );
    }
}

fn assert_recipient_live(factory: &ConnectionStateFactory, user_id: i32) {
    let key = ConnectionId::new(RECIPIENT_ID);
    assert!(
        factory.sessions.get(&key).is_some(),
        "recipient session handle must remain live"
    );
    assert!(
        factory.presence.snapshot_for_user_id(user_id).is_some(),
        "recipient presence snapshot for user {user_id} must remain live: {:?}",
        factory.presence.online_snapshots()
    );
}

fn assert_registrations_released(
    factory: &ConnectionStateFactory,
    key: ConnectionId,
    user_id: i32,
) {
    for released in [
        factory.compat_bridge.lookup(key).is_none(),
        factory.sessions.get(&key).is_none(),
        factory.presence.snapshot_for_user_id(user_id).is_none(),
    ] {
        assert!(
            released,
            "registration for {key:?} user {user_id} must be released"
        );
    }
}

struct RegistrationIds {
    key: ConnectionId,
    alice_id: i32,
    bob_id: i32,
}

fn assert_steps_live(
    factory: &ConnectionStateFactory,
    steps: &[LifecycleStep],
    ids: &RegistrationIds,
) {
    for step in steps {
        if matches!(step, LifecycleStep::Fail) {
            assert_registrations_live(factory, ids.key, ids.alice_id);
            assert_recipient_live(factory, ids.bob_id);
        }
    }
}

fn expected_teardown_outcome(through_cleanup: bool) -> &'static str {
    if through_cleanup {
        "cleaned"
    } else {
        "dropped"
    }
}

fn assert_teardown_traced(
    events: &[crate::wireframe::test_helpers::tracing::RecordedEvent],
    id: u64,
    through_cleanup: bool,
) {
    let teardowns: Vec<_> = events
        .iter()
        .filter(|event| event.message() == Some("hotline connection teardown"))
        .collect();
    assert_eq!(teardowns.len(), 1, "one teardown log");
    assert_eq!(teardowns[0].level(), Level::INFO, "teardown level");
    assert_eq!(
        teardowns[0].field("connection_id"),
        Some(id.to_string().as_str()),
        "teardown id"
    );
    assert_eq!(
        teardowns[0].field("outcome"),
        Some(expected_teardown_outcome(through_cleanup)),
        "teardown outcome"
    );
    let setups = events
        .iter()
        .filter(|event| event.message() == Some("hotline connection established"))
        .count();
    assert_eq!(setups, 1, "only the built connection logs setup");
}

fn exercise_cleanup_accounting(
    steps: &[LifecycleStep],
    id: u64,
    through_cleanup: bool,
    panicking: bool,
) {
    let subscriber = RecordingSubscriber::default();
    let dispatch = tracing::Dispatch::new(subscriber.clone());
    let key = ConnectionId::new(id);
    tracing::dispatcher::with_default(&dispatch, || {
        let factory = factory();
        let (mut recipient, _recipient_handle, bob_id) = register_recipient(&factory);
        let state = factory.build(&full_view(id, "127.0.0.1:9010"));
        let alice_id = register_presence(&factory, state.outbound_id(), "alice");
        let (_queues, handle) = PushQueues::<HotlineFrame>::builder()
            .high_capacity(1)
            .low_capacity(1)
            .build()
            .expect("connection queues");
        assert!(
            state
                .outbound()
                .expect("valid outbound")
                .register_handle(&handle),
            "handle registers"
        );
        let ids = RegistrationIds {
            key,
            alice_id,
            bob_id,
        };
        assert_steps_live(&factory, steps, &ids);
        terminate_with(state, through_cleanup, panicking);
        assert_registrations_released(&factory, key, alice_id);
        assert_recipient_live(&factory, bob_id);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let types = runtime.block_on(disconnect_types(&mut recipient));
        assert_eq!(types, vec![302], "exactly one disconnect notification");
        assert_recipient_live(&factory, bob_id);
    });
    assert_teardown_traced(&subscriber.take_events(), id, through_cleanup);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn cleanup_after_any_sequence_emits_one_teardown_per_build(
        steps in lifecycle_steps_strategy(),
        id in 10_u64..10_000,
        through_cleanup in any::<bool>(),
        panicking in any::<bool>(),
    ) {
        exercise_cleanup_accounting(&steps, id, through_cleanup, panicking);
    }
}
