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

struct RegistrationIds {
    key: ConnectionId,
    alice_id: i32,
    bob_id: i32,
}

impl RegistrationIds {
    fn from_build(key: ConnectionId, alice_id: i32, bob_id: i32) -> Self {
        Self {
            key,
            alice_id,
            bob_id,
        }
    }
}

fn assert_registrations(
    factory: &ConnectionStateFactory,
    ids: &RegistrationIds,
    expect_live: bool,
) {
    let satisfied = [
        factory.compat_bridge.lookup(ids.key).is_some() == expect_live,
        factory.sessions.get(&ids.key).is_some() == expect_live,
        factory
            .presence
            .snapshot_for_user_id(ids.alice_id)
            .is_some()
            == expect_live,
    ];
    let state = if expect_live { "live" } else { "released" };
    assert!(
        satisfied.into_iter().all(|ok| ok),
        "registration for {:?} user {} must be {state}",
        ids.key,
        ids.alice_id
    );
}

fn assert_recipient_live(factory: &ConnectionStateFactory, ids: &RegistrationIds) {
    let recipient_key = ConnectionId::new(RECIPIENT_ID);
    assert!(
        factory.sessions.get(&recipient_key).is_some(),
        "recipient session handle must remain live"
    );
    assert!(
        factory.presence.snapshot_for_user_id(ids.bob_id).is_some(),
        "recipient presence snapshot for user {} must remain live: {:?}",
        ids.bob_id,
        factory.presence.online_snapshots()
    );
}

fn assert_steps_live(
    factory: &ConnectionStateFactory,
    steps: &[LifecycleStep],
    ids: &RegistrationIds,
) {
    for step in steps {
        if matches!(step, LifecycleStep::Fail) {
            assert_registrations(factory, ids, true);
            assert_recipient_live(factory, ids);
        }
    }
}

struct TeardownTrace<'a> {
    events: &'a [crate::wireframe::test_helpers::tracing::RecordedEvent],
    id: u64,
    through_cleanup: bool,
}

impl TeardownTrace<'_> {
    const fn expected_outcome(&self) -> &'static str {
        if self.through_cleanup {
            "cleaned"
        } else {
            "dropped"
        }
    }

    fn teardown_event(&self) -> &crate::wireframe::test_helpers::tracing::RecordedEvent {
        let teardowns: Vec<_> = self
            .events
            .iter()
            .filter(|event| event.message() == Some("hotline connection teardown"))
            .collect();
        assert_eq!(teardowns.len(), 1, "one teardown log");
        teardowns[0]
    }
}

fn assert_teardown_traced(trace: &TeardownTrace<'_>) {
    let teardown = trace.teardown_event();
    assert_eq!(teardown.level(), Level::INFO, "teardown level");
    assert_eq!(
        teardown.field("connection_id"),
        Some(trace.id.to_string().as_str()),
        "teardown id"
    );
    assert_eq!(
        teardown.field("outcome"),
        Some(trace.expected_outcome()),
        "teardown outcome"
    );
    let setups = trace
        .events
        .iter()
        .filter(|event| event.message() == Some("hotline connection established"))
        .count();
    assert_eq!(setups, 1, "only the built connection logs setup");
}

struct CleanupCase {
    id: u64,
    through_cleanup: bool,
    panicking: bool,
}

fn exercise_cleanup_accounting(steps: &[LifecycleStep], case: &CleanupCase) {
    let subscriber = RecordingSubscriber::default();
    let dispatch = tracing::Dispatch::new(subscriber.clone());
    let key = ConnectionId::new(case.id);
    tracing::dispatcher::with_default(&dispatch, || {
        let factory = factory();
        let (mut recipient, _recipient_handle, bob_id) = register_recipient(&factory);
        let state = factory.build(&full_view(case.id, "127.0.0.1:9010"));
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
        let ids = RegistrationIds::from_build(key, alice_id, bob_id);
        assert_steps_live(&factory, steps, &ids);
        terminate_with(state, case.through_cleanup, case.panicking);
        assert_registrations(&factory, &ids, false);
        assert_recipient_live(&factory, &ids);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let types = runtime.block_on(disconnect_types(&mut recipient));
        assert_eq!(types, vec![302], "exactly one disconnect notification");
        assert_recipient_live(&factory, &ids);
    });
    let trace = TeardownTrace {
        events: &subscriber.take_events(),
        id: case.id,
        through_cleanup: case.through_cleanup,
    };
    assert_teardown_traced(&trace);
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
        let case = CleanupCase {
            id,
            through_cleanup,
            panicking,
        };
        exercise_cleanup_accounting(&steps, &case);
    }
}
