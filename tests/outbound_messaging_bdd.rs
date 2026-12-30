//! Behavioural tests for outbound messaging adapters.

use std::{cell::RefCell, sync::Arc};

use mxd::{
    PresenceRegistry,
    server::outbound::{
        OutboundConnectionId,
        OutboundError,
        OutboundMessaging,
        OutboundPriority,
        OutboundTarget,
    },
    transaction::{FrameHeader, Transaction, parse_transaction},
    wireframe::{
        codec::HotlineFrame,
        outbound::{WireframeOutboundConnection, WireframeOutboundMessaging},
    },
};
use rstest::fixture;
use rstest_bdd::assert_step_ok;
use rstest_bdd_macros::{given, scenarios, then, when};
use wireframe::{
    push::{PushHandle, PushPriority, PushQueues},
    session::SessionRegistry,
};

struct OutboundWorld {
    connection: Arc<WireframeOutboundConnection>,
    messaging: WireframeOutboundMessaging,
    queues: RefCell<Option<PushQueues<HotlineFrame>>>,
    handle: RefCell<Option<PushHandle<HotlineFrame>>>,
    result: RefCell<Option<Result<(), OutboundError>>>,
}

impl OutboundWorld {
    fn new() -> Self {
        let sessions = Arc::new(SessionRegistry::new());
        let id = OutboundConnectionId::new(1);
        let connection = Arc::new(WireframeOutboundConnection::new(
            id,
            Arc::clone(&sessions),
            Arc::new(PresenceRegistry::default()),
        ));
        let messaging = WireframeOutboundMessaging::new(connection.id(), Arc::clone(&sessions));
        Self {
            connection,
            messaging,
            queues: RefCell::new(None),
            handle: RefCell::new(None),
            result: RefCell::new(None),
        }
    }

    const fn message() -> Transaction {
        Transaction {
            header: FrameHeader {
                flags: 0,
                is_reply: 1,
                ty: 500,
                id: 42,
                error: 0,
                total_size: 0,
                data_size: 0,
            },
            payload: Vec::new(),
        }
    }
}

#[fixture]
fn world() -> OutboundWorld {
    let world = OutboundWorld::new();
    assert!(
        world.queues.borrow().is_none(),
        "world starts without queues"
    );
    world
}

#[given("a wireframe outbound messenger with a registered connection")]
fn given_registered(world: &OutboundWorld) {
    let build_result = PushQueues::<HotlineFrame>::builder()
        .high_capacity(1)
        .low_capacity(1)
        .build();
    let (queues, handle) = match build_result {
        Ok(pair) => pair,
        Err(err) => {
            panic!(
                "expected PushQueues builder to succeed for fixture capacities high=1 and low=1, \
                 got configuration error: {err:?}"
            );
        }
    };
    world.connection.register_handle(&handle);
    world.handle.replace(Some(handle));
    world.queues.replace(Some(queues));
}

#[given("a wireframe outbound messenger without a registered connection")]
fn given_unregistered(world: &OutboundWorld) {
    world.handle.borrow_mut().take();
    world.queues.replace(None);
}

#[when("I push a low priority message to the current connection")]
async fn when_push_low(world: &OutboundWorld) {
    let result = world
        .messaging
        .push(
            OutboundTarget::Current,
            OutboundWorld::message(),
            OutboundPriority::Low,
        )
        .await;
    world.result.replace(Some(result));
}

#[then("the outbound push succeeds")]
fn then_push_succeeds(world: &OutboundWorld) {
    let result_ref = world.result.borrow();
    let Some(result) = result_ref.as_ref() else {
        panic!("no push result recorded");
    };
    assert_step_ok!(result.as_ref().map_err(ToString::to_string));
}

#[then("the outbound push fails with \"{message}\"")]
fn then_push_fails(world: &OutboundWorld, message: String) {
    let result_ref = world.result.borrow();
    let Some(result) = result_ref.as_ref() else {
        panic!("no push result recorded");
    };
    let Err(err) = result.as_ref() else {
        panic!("expected error");
    };
    assert_eq!(err.to_string(), message, "unexpected outbound push error");
}

#[then("the low priority queue receives the message")]
async fn then_queue_receives(world: &OutboundWorld) {
    let mut queues = {
        let mut queues_slot = world.queues.borrow_mut();
        let Some(queues) = queues_slot.take() else {
            panic!("queues not initialized");
        };
        queues
    };
    let queued = queues.recv().await;
    world.queues.borrow_mut().replace(queues);
    let Some((priority, frame)) = queued else {
        panic!("expected a queued frame but queue was empty");
    };
    assert_eq!(
        priority,
        PushPriority::Low,
        "low-priority push must be queued on the low-priority lane"
    );
    let HotlineFrame::OutboundTransaction(bytes) = frame else {
        panic!("expected an outbound transaction frame, got {frame:?}");
    };
    let parsed = parse_transaction(&bytes).unwrap_or_else(|err| panic_parse_transaction(&err));
    assert_eq!(
        parsed,
        OutboundWorld::message(),
        "queued frame must preserve the outbound transaction"
    );
}

fn panic_parse_transaction(err: &mxd::transaction::TransactionError) -> Transaction {
    panic!("parse transaction: {err}");
}

scenarios!(
    "tests/features/outbound_messaging.feature",
    harness = rstest_bdd_harness_tokio::TokioHarness,
    fixtures = [world: OutboundWorld]
);
