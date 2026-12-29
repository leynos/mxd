//! Ensure intentionally manual scenario bindings keep complete feature coverage.
//!
//! Most suites discover their scenarios through `scenarios!`, which needs no
//! hand-written binding. The suites below use `#[scenario]` explicitly for a
//! deliberate reason (index selection, feature-gated runtime selection, or an
//! owning handshake world), so this guard checks that each manually bound
//! feature still has exactly one binding per scenario.

use rstest::rstest;

fn scenario_titles(source: &str) -> Vec<&str> {
    source
        .lines()
        .filter_map(|line| line.trim().strip_prefix("Scenario:"))
        .map(str::trim)
        .collect()
}

fn index_bindings(source: &str) -> Vec<&str> {
    source
        .lines()
        .filter_map(|line| line.trim().strip_prefix("#[scenario("))
        .filter_map(|rest| rest.split("index = ").nth(1))
        .filter_map(|rest| rest.split(')').next())
        .map(str::trim)
        .collect()
}

fn named_bindings(source: &str) -> Vec<&str> {
    source
        .lines()
        .filter_map(|line| line.trim().strip_prefix("name = \""))
        .filter_map(|name| name.split('"').next())
        .collect()
}

#[rstest]
#[case::handshake_hooks(
    include_str!("features/wireframe_handshake_hooks.feature"),
    include_str!("../src/wireframe/handshake_bdd.rs")
)]
#[case::preamble(
    include_str!("features/wireframe_handshake.feature"),
    include_str!("../src/wireframe/preamble.rs")
)]
#[case::server_bootstrap(
    include_str!("features/wireframe_server.feature"),
    include_str!("../src/server/wireframe/bdd.rs")
)]
#[case::runtime_selection(
    include_str!("features/runtime_selection.feature"),
    include_str!("runtime_selection_bdd.rs")
)]
fn indexed_manual_bindings_cover_every_scenario(#[case] feature: &str, #[case] bindings: &str) {
    let mut declared = scenario_titles(feature);
    assert!(!declared.is_empty(), "the feature must declare scenarios");
    declared.sort_unstable();
    let mut bound = index_bindings(bindings);
    bound.sort_unstable();
    let expected: Vec<_> = (0..declared.len()).map(|index| index.to_string()).collect();
    let mut expected_refs: Vec<&str> = expected.iter().map(String::as_str).collect();
    expected_refs.sort_unstable();
    assert_eq!(
        bound, expected_refs,
        "indexed manual bindings must cover every scenario exactly once"
    );
}

#[rstest]
#[case::migration(
    include_str!("features/rstest_bdd_migration.feature"),
    include_str!("rstest_bdd_migration.rs")
)]
fn named_manual_bindings_cover_every_scenario(#[case] feature: &str, #[case] bindings: &str) {
    let mut declared = scenario_titles(feature);
    assert!(!declared.is_empty(), "the feature must declare scenarios");
    declared.sort_unstable();
    let mut bound = named_bindings(bindings);
    bound.sort_unstable();
    assert_eq!(
        bound, declared,
        "named manual bindings must cover every scenario exactly once"
    );
}
