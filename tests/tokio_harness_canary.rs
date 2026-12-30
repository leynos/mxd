//! Differential canary for suspending `async fn` steps under `TokioHarness`.
//!
//! Each scenario uses the canonical `TokioHarness` with a borrowed world. The
//! suspending async step awaits a one-shot signal sent by a spawned task that
//! yields first, so the step is not ready on its first poll. A harness that
//! polls an async step only once fails these scenarios; a harness that awaits
//! them runs the steps to completion on the same current-thread runtime and
//! `LocalSet`, keeping borrowed world state shared across steps and tears the
//! world down cleanly. The error scenario separately pins failure propagation
//! and the absence of a pass record after suspension.

use std::{
    cell::{Cell, RefCell},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use rstest::fixture;
use rstest_bdd::{
    panic_message,
    reporting::{self, ScenarioStatus},
};
use rstest_bdd_macros::{given, scenario, scenarios, then, when};

const ERROR_FEATURE: &str = "tests/features/tokio_harness_canary_error.feature";
const ERROR_SCENARIO: &str = "An async step error after suspending stops the scenario";

thread_local! {
    /// Counter installed by a probe test before the `world` fixture creates a
    /// `CanaryWorld`. The fixture captures the handle so the world increments
    /// it on whichever thread rstest's timeout wrapper drops it.
    static DROP_CAPTURE: RefCell<Option<Arc<AtomicU32>>> = const { RefCell::new(None) };
}

/// Installs a fresh drop counter for one probe test and clears it on drop.
struct DropCounter {
    counter: Arc<AtomicU32>,
}

impl DropCounter {
    fn install() -> Self {
        let counter = Arc::new(AtomicU32::new(0));
        DROP_CAPTURE.with(|slot| *slot.borrow_mut() = Some(Arc::clone(&counter)));
        Self { counter }
    }

    fn count(&self) -> u32 { self.counter.load(Ordering::SeqCst) }
}

impl Drop for DropCounter {
    fn drop(&mut self) { DROP_CAPTURE.with(|slot| *slot.borrow_mut() = None); }
}

/// Shared state mutated by synchronous and suspended asynchronous steps.
struct CanaryWorld {
    events: RefCell<Vec<String>>,
    value: RefCell<Option<u32>>,
    completed: Cell<bool>,
    runtime_id: RefCell<Option<tokio::runtime::Id>>,
    drop_counter: Arc<AtomicU32>,
}

impl CanaryWorld {
    fn new() -> Self {
        let drop_counter = DROP_CAPTURE
            .with(|slot| slot.borrow().clone())
            .unwrap_or_else(|| Arc::new(AtomicU32::new(0)));
        Self {
            events: RefCell::new(Vec::new()),
            value: RefCell::new(None),
            completed: Cell::new(false),
            runtime_id: RefCell::new(None),
            drop_counter,
        }
    }

    fn push_event(&self, event: &str) { self.events.borrow_mut().push(event.to_owned()); }
}

impl Drop for CanaryWorld {
    fn drop(&mut self) {
        self.drop_counter.fetch_add(1, Ordering::SeqCst);
        if self.completed.get() && !std::thread::panicking() {
            assert!(
                !self.events.borrow().is_empty(),
                "a completed scenario should have recorded its events before teardown"
            );
        }
    }
}

#[fixture]
fn world() -> CanaryWorld {
    // Each scenario needs its own world so teardown is observed per run.
    CanaryWorld::new()
}

/// The fallible async step overrides this fixture with its returned value.
#[fixture]
fn actual() -> u32 {
    // Replaced by the fallible step's returned value.
    0
}

#[given("a tokio harness world with an empty event log")]
fn given_empty_world(world: &CanaryWorld) {
    assert!(
        world.events.borrow().is_empty(),
        "each scenario must start with an empty event log"
    );
    assert!(
        world.value.borrow().is_none(),
        "each scenario must start without a recorded value"
    );
}

#[when("a synchronous step records \"{event}\"")]
fn when_sync_records(world: &CanaryWorld, event: String) { world.push_event(&event); }

#[when("an async step waits for a controlled signal and records \"{event}\"")]
async fn when_async_signal_records(world: &CanaryWorld, event: String) {
    let runtime_before = tokio::runtime::Handle::current().id();
    // `spawn_local` panics outside the harness's LocalSet, proving the
    // resumed future still runs inside it rather than on a new runtime.
    drop(tokio::task::spawn_local(async {}));
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let sender_task = tokio::spawn(async move {
        tokio::task::yield_now().await;
        let _send_result = sender.send(7_u32);
    });
    let value = match tokio::time::timeout(Duration::from_secs(5), receiver).await {
        Ok(Ok(value)) => value,
        Ok(Err(err)) => panic!("controlled signal was not delivered: {err}"),
        Err(elapsed) => panic!("controlled signal timed out after the suspension: {elapsed}"),
    };
    if let Err(err) = sender_task.await {
        panic!("controlled signal task failed: {err}");
    }
    tokio::time::sleep(Duration::from_millis(1)).await;
    let runtime_after = tokio::runtime::Handle::current().id();
    world.runtime_id.replace(Some(runtime_before));
    assert_eq!(
        runtime_before, runtime_after,
        "a resumed step must stay on the harness runtime"
    );
    world.push_event(&event);
    world.value.replace(Some(value));
}

#[when("a fallible async step suspends and returns {value}")]
async fn when_fallible_returns(world: &CanaryWorld, value: u32) -> Result<u32, String> {
    tokio::task::yield_now().await;
    world.push_event("fallible");
    Ok(value)
}

#[when("a fallible async step suspends and fails")]
async fn when_fallible_fails() -> Result<(), String> {
    tokio::task::yield_now().await;
    Err("canary step failure".to_owned())
}

#[then("the event log records the mixed step order")]
fn then_mixed_order(world: &CanaryWorld) {
    assert_eq!(
        *world.events.borrow(),
        ["sync".to_owned(), "async".to_owned()],
        "sync and async steps must run in feature order"
    );
}

#[then("the controlled signal value is {value}")]
fn then_signal_value(world: &CanaryWorld, value: u32) {
    assert_eq!(
        *world.value.borrow(),
        Some(value),
        "the resumed step must record the controlled signal value"
    );
}

#[then("the harness runtime stayed current and local after suspension")]
fn then_runtime_local(world: &CanaryWorld) {
    let runtime_id = world
        .runtime_id
        .borrow()
        .expect("the suspended step must record its runtime id");
    assert_eq!(
        tokio::runtime::Handle::current().id(),
        runtime_id,
        "the resumed scenario must stay on the harness runtime"
    );
    // A LocalSet must still be active for the synchronous step at the end of
    // the scenario; otherwise this call panics.
    drop(tokio::task::spawn_local(async {}));
    world.completed.set(true);
}

#[then("the fallible value {value} is observed")]
fn then_fallible_value(world: &CanaryWorld, actual: &u32, value: u32) {
    assert_eq!(
        *actual, value,
        "the fallible step must override its fixture with the returned value"
    );
    assert_eq!(
        *world.events.borrow(),
        ["fallible".to_owned()],
        "the fallible step must run its post-suspension mutation"
    );
    world.completed.set(true);
}

#[then("the failure stops the scenario before this step")]
fn then_after_failure() {
    panic!("a failing async step must stop the scenario before later steps");
}

scenarios!(
    "tests/features/tokio_harness_canary.feature",
    harness = rstest_bdd_harness_tokio::TokioHarness,
    fixtures = [world: CanaryWorld, actual: u32]
);

#[scenario(
    path = "tests/features/tokio_harness_canary.feature",
    name = "A suspended async step mutates borrowed world state",
    harness = rstest_bdd_harness_tokio::TokioHarness,
)]
#[ignore = "driven by successful_scenario_tears_down_its_world"]
fn suspended_step_probe(_world: CanaryWorld) {}

#[test]
fn successful_scenario_tears_down_its_world() {
    let drops = DropCounter::install();
    let failure = catch_unwind(AssertUnwindSafe(suspended_step_probe))
        .err()
        .map(|payload| panic_message(payload.as_ref()));
    assert!(
        failure.is_none(),
        "suspended-step scenario failed: {failure:?}"
    );
    assert_eq!(
        drops.count(),
        1,
        "the scenario must drop its world exactly once"
    );
}

#[scenario(
    path = "tests/features/tokio_harness_canary_error.feature",
    name = "An async step error after suspending stops the scenario",
    harness = rstest_bdd_harness_tokio::TokioHarness,
)]
#[ignore = "driven by error_after_suspending_emits_no_pass_record"]
fn error_after_suspending_probe(_world: CanaryWorld) {}

#[test]
fn error_after_suspending_emits_no_pass_record() {
    let drops = DropCounter::install();
    let failure = catch_unwind(AssertUnwindSafe(error_after_suspending_probe))
        .err()
        .map(|payload| panic_message(payload.as_ref()));
    let Some(failure_message) = failure else {
        panic!("the error scenario should fail");
    };
    assert!(
        failure_message.contains("canary step failure"),
        "failure must carry the step error: {failure_message}"
    );
    let records: Vec<_> = reporting::snapshot()
        .into_iter()
        .filter(|record| {
            record.feature_path().ends_with(ERROR_FEATURE)
                && record.scenario_name() == ERROR_SCENARIO
        })
        .collect();
    // A failed scenario is never recorded as passed; the guard records only
    // when the body completes, and an error leaves the record absent rather
    // than `Passed`. Assert no pass record here and never assert a failed
    // status; a matching `Skipped` record would also leave this assertion
    // satisfied, but this scenario never skips.
    assert!(
        records
            .iter()
            .all(|record| !matches!(record.status(), ScenarioStatus::Passed)),
        "a failed scenario must never be recorded as passed"
    );
    assert_eq!(
        drops.count(),
        1,
        "the failed scenario must still drop its world exactly once",
    );
}
