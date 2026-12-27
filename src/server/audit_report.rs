//! Report a failed database capability audit at the boundary that owns it.
//!
//! The audit itself is silent: it returns [`crate::db::SqliteAuditError`] and
//! leaves reporting to the entry point. That split is what makes the audit
//! testable for silence and the event attributable to the boundary that emitted
//! it, but it also means every entry point would otherwise repeat the same four
//! lines. This module is that repetition in one place, so the event's level,
//! message and fields are defined once.
//!
//! The event deliberately carries only the bounded capability label. The probe
//! messages are fixed strings and the row validators never echo queried rows,
//! so no database output can reach a log through this path.
//!
//! # Examples
//!
//! A start-up path reports and then returns the error it was given:
//!
//! ```ignore
//! #[cfg(feature = "sqlite")]
//! if let Err(error) = crate::db::audit_sqlite_features(&mut conn).await {
//!     return Err(crate::server::audit_report::report_sqlite_audit_failure(error)
//!         .context("SQLite capability audit failed"));
//! }
//! ```

#[cfg(feature = "sqlite")]
use anyhow::Error;
#[cfg(feature = "sqlite")]
use tracing::warn;

#[cfg(feature = "sqlite")]
use crate::db::SqliteAuditError;

/// Context attached to a `SQLite` audit failure by every entry point.
///
/// The three call sites previously repeated this string literally; naming it
/// once lets the subprocess tests assert the same text the binary prints, and
/// stops a reworded call site from silently evading a test that searches for
/// it.
#[cfg(feature = "sqlite")]
pub const SQLITE_AUDIT_CONTEXT: &str = "SQLite capability audit failed";

/// Emit the structured warning for a failed audit and return it as an error.
///
/// The event's `capability` field is the audit's own bounded label, so the
/// failure is machine-filterable without parsing the message. The error is
/// converted rather than wrapped so the caller can attach its own context and
/// keep one `anyhow` chain per failure.
///
/// # Examples
///
/// ```ignore
/// let report = report_sqlite_audit_failure(error);
/// assert_eq!(format!("{report:#}"), "sqlite version probe failed: …");
/// ```
#[cfg(feature = "sqlite")]
#[must_use = "the returned error must be propagated"]
pub fn report_sqlite_audit_failure(error: SqliteAuditError) -> Error {
    warn!(
        capability = error.capability_label(),
        %error,
        "{}",
        SQLITE_AUDIT_CONTEXT
    );
    Error::new(error)
}

#[cfg(test)]
mod tests {
    //! Tests for the boundary reporting helper.

    use rstest::rstest;

    use super::*;
    use crate::wireframe::test_helpers::tracing::{RecordingSubscriber, capture_single_event};

    /// Build a failed audit for `capability` without opening a database.
    ///
    /// The helper's contract is about the event, not about how the error
    /// arose, so the error is built with the same constructor the audit uses.
    fn failure(capability: crate::db::TestCapability) -> SqliteAuditError {
        crate::db::probe_failure_for_tests(capability)
    }

    /// The helper emits exactly one `WARN` event, with the bounded label.
    ///
    /// Each capability is covered so a boundary that hard-coded one label
    /// would fail; the message and level are pinned because an operator's
    /// alerting keys on both.
    #[rstest]
    #[case::version(crate::db::TestCapability::Version, "version")]
    #[case::json1(crate::db::TestCapability::Json1JsonEach, "json1_json_each")]
    #[case::recursive_cte(crate::db::TestCapability::RecursiveCte, "recursive_cte")]
    fn emits_a_warn_event_naming_the_capability(
        #[case] capability: crate::db::TestCapability,
        #[case] expected_label: &str,
    ) {
        let event = capture_single_event(|| {
            drop(report_sqlite_audit_failure(failure(capability)));
        });

        assert_eq!(
            event.level(),
            tracing::Level::WARN,
            "emits a warn event naming the capability: event.level()"
        );
        assert_eq!(
            event.field("capability"),
            Some(expected_label),
            "emits a warn event naming the capability"
        );
        assert_eq!(
            event.message(),
            Some(SQLITE_AUDIT_CONTEXT),
            "emits a warn event naming the capability: event.message()"
        );
    }

    /// The returned error still displays the audit's message.
    ///
    /// Reporting must not swallow or reword the failure: the operator sees the
    /// error chain as well as the event.
    #[test]
    fn returns_the_original_error() {
        let error = failure(crate::db::TestCapability::Json1JsonEach);
        let subscriber = RecordingSubscriber::default();
        let dispatch = tracing::Dispatch::new(subscriber.clone());

        let reported =
            tracing::dispatcher::with_default(&dispatch, || report_sqlite_audit_failure(error));

        assert!(
            format!("{reported:#}").contains("SQLite JSON1 json_each probe failed"),
            "the reported error must keep the audit's message: {reported:#}"
        );
    }
}
