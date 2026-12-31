//! Property tests for at-most-once connection cleanup and teardown tracing.
//!
//! These tests generate cleanup, drop and fail steps and execute them in
//! order against the live `ConnectionState`. Cleanup is idempotent and
//! non-terminal; drop and panic-unwinding are terminal. After each step the
//! test asserts whether session, compatibility and presence registrations stay
//! live or are released, and that the live recipient has received one
//! disconnect notification once and only once; a teardown info event is
//! asserted after the sequence. They complement the example-based cases and
//! fail-closed tracing checks in `src/wireframe/context_tests.rs` and the
//! real-socket lifecycle suites.

use std::{
    cell::RefCell,
    panic::{AssertUnwindSafe, catch_unwind},
};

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

fn drop_state(state: ConnectionState) { drop(state); }

fn panic_unwind_state(state: ConnectionState) {
    let result = catch_unwind(AssertUnwindSafe(move || {
        let _held = state;
        panic!("simulated handler panic");
    }));
    assert!(result.is_err(), "panic-unwind path must unwind");
}

fn run_drop_step(state: ConnectionState, unwind_panic: bool) {
    if unwind_panic {
        panic_unwind_state(state);
    } else {
        drop_state(state);
    }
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

struct RecipientChannel {
    queues: PushQueues<HotlineFrame>,
    runtime: tokio::runtime::Runtime,
    notifications: Vec<u16>,
    released: bool,
}

impl RecipientChannel {
    fn new(queues: PushQueues<HotlineFrame>) -> Self {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        Self {
            queues,
            runtime,
            notifications: Vec::new(),
            released: false,
        }
    }

    const fn mark_released(&mut self) { self.released = true; }

    fn drain(&mut self, label: &str) {
        let types = self.runtime.block_on(disconnect_types(&mut self.queues));
        self.notifications.extend(types);
        let expected = if self.released { vec![302] } else { Vec::new() };
        assert_eq!(
            self.notifications, expected,
            "recipient notification count by {label}"
        );
    }
}

struct StepContext<'a> {
    factory: &'a ConnectionStateFactory,
    steps: &'a [LifecycleStep],
    ids: &'a RegistrationIds,
    panic_unwind_on_drop: bool,
    recipient: &'a RefCell<RecipientChannel>,
}

fn check_step(context: &StepContext<'_>, expect_live: bool, label: &str) {
    assert_registrations(context.factory, context.ids, expect_live);
    assert_recipient_live(context.factory, context.ids);
    let mut recipient = context.recipient.borrow_mut();
    if !expect_live {
        recipient.mark_released();
    }
    recipient.drain(label);
}

fn execute_steps(state: ConnectionState, context: &StepContext<'_>) {
    let mut state = Some(state);
    let mut released = false;
    for (index, step) in context.steps.iter().enumerate() {
        let label = format!("step {index} {step:?}");
        match step {
            LifecycleStep::Cleanup => {
                if let Some(current) = state.as_mut() {
                    current.cleanup();
                }
                released = true;
                check_step(context, false, &label);
            }
            LifecycleStep::Fail => {
                check_step(context, !released, &label);
            }
            LifecycleStep::Drop => {
                let value = state.take().unwrap_or_else(ConnectionState::invalid);
                run_drop_step(value, context.panic_unwind_on_drop);
                check_step(context, false, &label);
                return;
            }
        }
    }
    drop(state);
    check_step(context, false, "after step sequence");
}

struct TeardownTrace<'a> {
    events: &'a [crate::wireframe::test_helpers::tracing::RecordedEvent],
    id: u64,
    expected_outcome: &'static str,
}

impl TeardownTrace<'_> {
    const fn expected_outcome(&self) -> &'static str { self.expected_outcome }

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
    panic_unwind_on_drop: bool,
}

fn cleanup_outcome(steps: &[LifecycleStep]) -> &'static str {
    match steps
        .iter()
        .find(|step| !matches!(step, LifecycleStep::Fail))
    {
        Some(LifecycleStep::Cleanup) => "cleaned",
        _ => "dropped",
    }
}

fn exercise_cleanup_accounting(steps: &[LifecycleStep], case: &CleanupCase) {
    let subscriber = RecordingSubscriber::default();
    let dispatch = tracing::Dispatch::new(subscriber.clone());
    let key = ConnectionId::new(case.id);
    tracing::dispatcher::with_default(&dispatch, || {
        let factory = factory();
        let (recipient_queues, _recipient_handle, bob_id) = register_recipient(&factory);
        let recipient = RefCell::new(RecipientChannel::new(recipient_queues));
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
        let context = StepContext {
            factory: &factory,
            steps,
            ids: &ids,
            panic_unwind_on_drop: case.panic_unwind_on_drop,
            recipient: &recipient,
        };
        execute_steps(state, &context);
        recipient.borrow_mut().drain("after execution");
        assert_eq!(
            recipient.borrow().notifications,
            vec![302],
            "final disconnect notification count"
        );
    });
    let trace = TeardownTrace {
        events: &subscriber.take_events(),
        id: case.id,
        expected_outcome: cleanup_outcome(steps),
    };
    assert_teardown_traced(&trace);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn cleanup_after_any_sequence_emits_one_teardown_per_build(
        steps in lifecycle_steps_strategy(),
        id in 10_u64..10_000,
        panic_unwind_on_drop in any::<bool>(),
    ) {
        let case = CleanupCase {
            id,
            panic_unwind_on_drop,
        };
        exercise_cleanup_accounting(&steps, &case);
    }
}
