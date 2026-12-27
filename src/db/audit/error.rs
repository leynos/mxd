//! The failure a capability audit reports, and the capabilities it probes.
//!
//! An audit failure has to say *which* capability was missing. Returning a
//! bare driver error threw that away: a caller could recover the capability
//! only by parsing the message, and a test could assert it only by matching
//! text. [`SqliteAuditError`] carries the capability as data and delegates its
//! display text to the driver error, so the message an operator sees is
//! unchanged while the capability stays inspectable.
//!
//! Reporting is deliberately not part of this type. Emitting the structured
//! warning belongs to the entry-point boundary that decides how to abort, not
//! to the audit, which stays a read-only probe. A boundary pairs
//! [`SqliteAuditError::capability_label`] with its own event; the audit owns
//! only the verdict.

use std::{error::Error, fmt};

use diesel::result::Error as DieselError;

/// The fixed set of capabilities the audit probes.
///
/// The variants double as low-cardinality telemetry labels. Keep the set
/// closed: a capability derived from runtime input would make the emitted
/// labels unbounded. The displayed names are the ones an operator sees in the
/// startup error, so they name the user-facing feature rather than the probe.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Capability {
    /// The linked library reports a supported version.
    Version,
    /// The JSON1 `json_each` table-valued function answers usefully.
    Json1JsonEach,
    /// A recursive common table expression answers usefully.
    RecursiveCte,
}

impl Capability {
    /// Describe the capability as it appears in an operator-facing message.
    pub(crate) const fn describe(self) -> &'static str {
        match self {
            Self::Version => "sqlite version",
            Self::Json1JsonEach => "SQLite JSON1 json_each",
            Self::RecursiveCte => "SQLite recursive CTE",
        }
    }

    /// Name the capability as a stable, low-cardinality telemetry label.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Version => "version",
            Self::Json1JsonEach => "json1_json_each",
            Self::RecursiveCte => "recursive_cte",
        }
    }

    /// Resolve a telemetry label back to its capability.
    ///
    /// Only the out-of-process test seam needs this direction: it lets an
    /// integration test name a capability from outside the binary. The match
    /// covers every label [`Self::label`] can produce; the catch-all exists so
    /// a mistyped or future label is reported as unknown rather than silently
    /// mapped onto a real capability.
    #[cfg(feature = "test-support")]
    pub(crate) fn from_label(label: &str) -> Option<Self> {
        match label {
            "version" => Some(Self::Version),
            "json1_json_each" => Some(Self::Json1JsonEach),
            "recursive_cte" => Some(Self::RecursiveCte),
            _ => None,
        }
    }
}

/// Build the driver error reported when a capability check fails.
///
/// The message names the capability so that the error text an operator reads
/// still identifies the fault even when the boundary reports only the error.
pub(crate) fn probe_failure(capability: Capability, detail: &str) -> DieselError {
    DieselError::QueryBuilderError(Box::new(std::io::Error::other(format!(
        "{} probe failed: {detail}",
        capability.describe()
    ))))
}

/// A capability the audit requires, paired with the failure that proved it
/// missing.
///
/// The display text is the underlying driver error's, so existing operator
/// messages and their error chains are unchanged. Use
/// [`Self::capability_label`] to identify the failing capability without
/// inspecting that text.
///
/// # Examples
///
/// A boundary turns a failure into a structured warning and the error it
/// returns:
///
/// ```ignore
/// if let Err(error) = audit_sqlite_features(&mut conn).await {
///     tracing::warn!(
///         capability = error.capability_label(),
///         %error,
///         "SQLite capability audit failed"
///     );
///     return Err(error).context("SQLite capability audit failed");
/// }
/// ```
#[derive(Debug)]
pub struct SqliteAuditError {
    /// Identifies the SQLite capability whose probe failed.
    capability: Capability,
    /// Preserves the database error that explains the failed probe.
    error: DieselError,
}

impl SqliteAuditError {
    /// Pair a capability with the failure that proved it missing.
    pub(crate) const fn new(capability: Capability, error: DieselError) -> Self {
        Self { capability, error }
    }

    /// Return the stable telemetry label of the capability that failed.
    ///
    /// The label is one of `version`, `json1_json_each` or `recursive_cte`.
    /// It is bounded and safe to use as a log or metric field.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// let error = audit_sqlite_features(&mut conn).await.unwrap_err();
    /// assert_eq!(error.capability_label(), "version");
    /// ```
    #[must_use]
    pub const fn capability_label(&self) -> &'static str { self.capability.label() }
}

impl fmt::Display for SqliteAuditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { fmt::Display::fmt(&self.error, f) }
}

impl Error for SqliteAuditError {
    /// Skip the wrapped driver error and expose *its* source instead.
    ///
    /// The display text is already that error's, so reporting it as the source
    /// as well would print the same message twice in an `anyhow` chain. This
    /// keeps the chain the depth it had when the audit returned a driver error
    /// directly.
    fn source(&self) -> Option<&(dyn Error + 'static)> { self.error.source() }
}

/// Build a capability's failure error, for boundary tests that need one.
///
/// A boundary reports an error it did not construct, so its test needs a way
/// to obtain one without a database. This is the same constructor the audit
/// uses, so a change to the message shape reaches those tests too.
#[cfg(test)]
pub(crate) fn probe_failure_for_tests(capability: Capability) -> SqliteAuditError {
    SqliteAuditError::new(
        capability,
        probe_failure(capability, "injected probe failure"),
    )
}
