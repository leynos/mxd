//! Test-only failure injection for the `SQLite` capability probes.
//!
//! The three probes are pure `SQLite` expressions that read no table, so no
//! database state can make them fail on demand: even a file full of arbitrary
//! bytes answers `sqlite_version()` and `json_each`. Without an injection
//! point the audit's failure path could not be exercised at all, and a
//! regression that reduced [`super::audit_sqlite_features`] to a no-op would
//! leave every test passing.
//!
//! There are two channels, because there are two kinds of test.
//!
//! An *in-process* test installs a thread-local override, and there are two
//! kinds of those. An *abort* injection stops the probe run before any query
//! executes; it is what an entry point above the audit needs, since those
//! callers only have to know that an audit failure aborts them, not which probe
//! failed. A *result* injection instead substitutes what a fetch helper would
//! have returned — a version string, or the rows of one of the two probes — so
//! the validator downstream of that fetch still runs. An abort injection cannot
//! show that: it returns from `run_sqlite_probes` before the first fetch,
//! leaving every validator unexercised through the public audit. If a validator
//! call were deleted, the abort-injected tests and the direct validator tests
//! would both still pass. The version case needs its own result injection
//! because the version fetch is the only way to feed the floor comparison a
//! string the linked library would never report.
//!
//! An *out-of-process* test cannot install a thread-local in the binary it
//! runs, so it uses the environment channel instead: [`FAIL_NEXT_AUDIT_ENV`]
//! names a capability, and the binary arranged to read it fails its next audit.
//! That channel exists only when the `test-support` feature is compiled in, so
//! it cannot be a production backdoor. The integration tests build the binary
//! with that feature; neither shipped release binary enables it.
//!
//! Every thread-local override is per-thread rather than process-wide, so that
//! tests running concurrently cannot observe it. Abort injections are read once
//! at the top of `run_sqlite_probes`, before the first `await`; result
//! injections are read at the top of their own fetch helper, also before that
//! helper awaits. Both reads therefore stay on the thread that installed them,
//! provided the test runs on a current-thread runtime, which is what
//! `#[tokio::test]` creates by default. A result injection used from a
//! multi-threaded runtime could be read on a different polling thread after the
//! preceding probe had awaited.

#[cfg(test)]
use std::cell::{Cell, RefCell};

use super::{
    SqliteAuditError,
    error::{Capability, probe_failure},
};

/// Environment variable naming a capability to fail the next audit with.
///
/// Read only when the `test-support` feature is compiled in. The value is a
/// capability label; anything else, or an absent variable, injects nothing, so
/// a stray value cannot turn a passing binary into a failing one.
#[cfg(feature = "test-support")]
pub const FAIL_NEXT_AUDIT_ENV: &str = "MXD_TEST_FAIL_NEXT_SQLITE_AUDIT";

/// Read the environment channel, if the `test-support` feature is compiled in.
#[cfg(feature = "test-support")]
#[expect(
    clippy::disallowed_methods,
    reason = "test-support subprocess adapter for injected audit failures"
)]
fn injected_capability_from_env() -> Option<Capability> {
    let raw = std::env::var(FAIL_NEXT_AUDIT_ENV).ok()?;
    Capability::from_label(raw.trim())
}

/// The environment channel does not exist without `test-support`.
#[cfg(not(feature = "test-support"))]
const fn injected_capability_from_env() -> Option<Capability> { None }

/// Report the abort a test asked for, from either channel.
///
/// The environment channel is consulted first, because an out-of-process test
/// cannot install a thread-local and an in-process test never sets the
/// variable. The thread-local is then read exactly once per audit, so a result
/// injection configured for the same run is untouched by this call.
pub(super) fn injected_failure() -> Option<SqliteAuditError> {
    let capability = injected_capability_from_env().or_else(thread_local_failure)?;
    Some(SqliteAuditError::new(
        capability,
        probe_failure(capability, "injected probe failure"),
    ))
}

#[cfg(test)]
thread_local! {
    static INJECTED_FAILURE: Cell<Option<Capability>> = const { Cell::new(None) };
    static INJECTED_VERSION: RefCell<Option<String>> = const { RefCell::new(None) };
    static INJECTED_JSON_EACH: RefCell<Option<Vec<(i32, String)>>> = const { RefCell::new(None) };
    static INJECTED_RECURSIVE_CTE: RefCell<Option<Vec<i32>>> = const { RefCell::new(None) };
}

/// Take the thread-local abort a test asked for, if it asked for one.
#[cfg(test)]
fn thread_local_failure() -> Option<Capability> { INJECTED_FAILURE.with(Cell::get) }

/// Only an in-process test can install a thread-local, so other builds have none.
#[cfg(not(test))]
const fn thread_local_failure() -> Option<Capability> { None }

/// Clear every injected override when the test that set it ends.
///
/// Resetting on drop rather than at the end of the test body means a failing
/// assertion cannot leak an override into a later test on the same thread. One
/// guard type covers all four overrides because a test installs at most one
/// of them and clearing an override that was never set is a no-op.
#[cfg(test)]
#[must_use = "hold the guard for as long as the override should be injected"]
pub(crate) struct InjectionGuard;

#[cfg(test)]
impl Drop for InjectionGuard {
    fn drop(&mut self) {
        INJECTED_FAILURE.with(|cell| cell.set(None));
        INJECTED_VERSION.with(|cell| cell.borrow_mut().take());
        INJECTED_JSON_EACH.with(|cell| cell.borrow_mut().take());
        INJECTED_RECURSIVE_CTE.with(|cell| cell.borrow_mut().take());
    }
}

/// Take the version string a test asked the version fetch to report instead.
///
/// Taking rather than copying makes the override single-use, so it cannot
/// silently apply to a second audit run the same test makes.
#[cfg(test)]
pub(super) fn injected_sqlite_version() -> Option<String> {
    INJECTED_VERSION.with(|cell| cell.borrow_mut().take())
}

/// Take the JSON1 rows a test asked the fetch helper to report instead.
///
/// Taking rather than copying makes the override single-use, so it cannot
/// silently apply to a second audit run the same test makes.
#[cfg(test)]
pub(super) fn injected_json_each_rows() -> Option<Vec<(i32, String)>> {
    INJECTED_JSON_EACH.with(|cell| cell.borrow_mut().take())
}

/// Take the recursive CTE rows a test asked the fetch helper to report instead.
///
/// Taking rather than copying makes the override single-use, so it cannot
/// silently apply to a second audit run the same test makes.
#[cfg(test)]
pub(super) fn injected_recursive_cte_rows() -> Option<Vec<i32>> {
    INJECTED_RECURSIVE_CTE.with(|cell| cell.borrow_mut().take())
}

/// Fail the next capability audit, as the version probe.
///
/// Entry points above the audit only need to know that an audit failure aborts
/// them, not which probe failed, so this hides the capability type from callers
/// in other modules. The failure lifts when the returned guard drops.
#[cfg(test)]
pub(crate) fn fail_next_audit() -> InjectionGuard {
    INJECTED_FAILURE.with(|cell| cell.set(Some(Capability::Version)));
    InjectionGuard
}

/// Fail the next capability audit, naming `capability` in the reported error.
///
/// `pub(crate)` rather than `pub(super)` so `src/db/mod.rs` can re-export it
/// for an entry point's own tests without making it part of any public API.
#[cfg(test)]
pub(crate) fn inject_failure(capability: Capability) -> InjectionGuard {
    INJECTED_FAILURE.with(|cell| cell.set(Some(capability)));
    InjectionGuard
}

/// Make the version fetch report `version` without querying.
#[cfg(test)]
pub(super) fn inject_sqlite_version(version: &str) -> InjectionGuard {
    INJECTED_VERSION.with(|cell| *cell.borrow_mut() = Some(version.to_owned()));
    InjectionGuard
}

/// Make the JSON1 fetch helper report `rows` without querying.
#[cfg(test)]
pub(super) fn inject_json_each_rows(rows: Vec<(i32, String)>) -> InjectionGuard {
    INJECTED_JSON_EACH.with(|cell| *cell.borrow_mut() = Some(rows));
    InjectionGuard
}

/// Make the recursive CTE fetch helper report `rows` without querying.
#[cfg(test)]
pub(super) fn inject_recursive_cte_rows(rows: Vec<i32>) -> InjectionGuard {
    INJECTED_RECURSIVE_CTE.with(|cell| *cell.borrow_mut() = Some(rows));
    InjectionGuard
}

#[cfg(all(test, feature = "test-support"))]
mod contract {
    //! Prove the label-to-capability mapping is total and exact.
    //!
    //! The environment channel is the one seam reachable from a build that is
    //! not itself a test, so a label that does not round-trip would make an
    //! integration test silently inject nothing, and a mistyped label would be
    //! coerced onto the wrong capability. Both directions are pinned here.

    use rstest::rstest;

    use super::super::error::Capability;

    #[rstest]
    #[case(Capability::Version)]
    #[case(Capability::Json1JsonEach)]
    #[case(Capability::RecursiveCte)]
    fn every_label_round_trips(#[case] capability: Capability) {
        assert_eq!(
            Capability::from_label(capability.label()),
            Some(capability),
            "{} must resolve back to {capability:?}",
            capability.label()
        );
    }

    /// An unknown or differently-cased label must not be coerced.
    #[rstest]
    #[case("")]
    #[case("Version")]
    #[case("json1")]
    #[case("recursive-cte")]
    fn unknown_labels_resolve_to_none(#[case] label: &str) {
        assert_eq!(
            Capability::from_label(label),
            None,
            "unknown labels resolve to none: Capability::from_label(label)"
        );
    }
}
