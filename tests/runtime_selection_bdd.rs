//! Behaviour-driven tests for runtime selection.
//!
//! Verifies `active_runtime()` and `NetworkRuntime` parsing against the
//! `runtime_selection.feature` scenarios for both legacy-enabled and
//! legacy-disabled builds.

use std::cell::RefCell;

use mxd::server::{NetworkRuntime, active_runtime};
use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then};

struct RuntimeWorld {
    runtime: RefCell<Option<NetworkRuntime>>,
}

impl RuntimeWorld {
    const fn new() -> Self {
        Self {
            runtime: RefCell::new(None),
        }
    }

    fn compute(&self) { self.runtime.borrow_mut().replace(active_runtime()); }

    fn runtime(&self) -> NetworkRuntime { self.runtime.borrow().expect("runtime not computed") }
}

#[fixture]
fn world() -> RuntimeWorld {
    let world = RuntimeWorld::new();
    debug_assert!(world.runtime.borrow().is_none(), "world starts empty");
    world
}

#[given("the runtime selection is computed")]
fn given_runtime(world: &RuntimeWorld) { world.compute(); }

#[then("the active runtime is \"{runtime}\"")]
fn then_runtime(world: &RuntimeWorld, runtime: NetworkRuntime) {
    assert_eq!(world.runtime(), runtime, "then runtime: world.runtime()");
}

#[cfg(feature = "legacy-networking")]
#[tokio::test(flavor = "current_thread")]
#[scenario(path = "tests/features/runtime_selection.feature", index = 0)]
async fn legacy_runtime_enabled(#[from(world)] world: RuntimeWorld) {
    given_runtime(&world);
    then_runtime(&world, NetworkRuntime::Legacy);
}

#[cfg(not(feature = "legacy-networking"))]
#[tokio::test(flavor = "current_thread")]
#[scenario(path = "tests/features/runtime_selection.feature", index = 1)]
async fn legacy_runtime_disabled(#[from(world)] world: RuntimeWorld) {
    given_runtime(&world);
    then_runtime(&world, NetworkRuntime::Wireframe);
}
