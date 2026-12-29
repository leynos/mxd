//! Compile-pass fixture for the trybuild suite in `tests/ui.rs`.
//! It checks named scenario selection with `TokioHarness`, including a
//! genuinely suspending async step over a borrowed mutable world.

use rstest::fixture;
use rstest_bdd_macros::{given, scenario, then, when};

#[derive(Default)]
struct World {
    recorded: Option<u32>,
}

// `rustfmt`'s `fn_single_line` keeps this a one-liner, and the `fixture`
// expansion wraps the body in braces, so the lint is unavoidable here.
#[expect(
    clippy::allow_attributes,
    reason = "rustc compiler does not emit expected lint"
)]
#[allow(unused_braces, reason = "rstest-bdd macro expansion produces braces")]
#[fixture]
fn world() -> World { World::default() }

#[given("a mutable world")]
fn given_world(world: &mut World) { world.recorded = None; }

/// Yields at least once, so the harness must await more than one poll.
#[when("the world suspends and then records a value")]
async fn when_suspends_and_records(world: &mut World) {
    tokio::task::yield_now().await;
    world.recorded = Some(11);
}

#[then("the value is eleven")]
fn then_eleven(world: &World) {
    assert_eq!(
        world.recorded,
        Some(11),
        "the suspending async step must mutate the borrowed world"
    );
}

#[given("a migration UI step")]
fn migration_ui_step() {}

#[scenario(
    path = "../../../../tests/rstest-bdd-ui/tests/ui/mutable_world.feature",
    name = "tokio harness suspends a mutable world",
    harness = rstest_bdd_harness_tokio::TokioHarness,
)]
fn tokio_harness_suspends_mutable_world(_world: World) {}

#[scenario(
    path = "../../../../tests/rstest-bdd-ui/tests/ui/feature.feature",
    name = "named scenario",
    harness = rstest_bdd_harness_tokio::TokioHarness,
)]
fn named_scenario() {}

fn main() {}
