//! Bounded telemetry for the Wireframe adapter.
//!
//! The adapter emits counters through the `metrics` facade using only fixed
//! label vocabularies, so neither connection identifiers nor error payloads
//! can grow metric cardinality. Like Wireframe's own counters, these metrics
//! are no-ops until the embedding process installs a `metrics` recorder.

use std::sync::OnceLock;

use crate::server::outbound::OutboundError;

/// Counter name for outbound pushes refused by the Wireframe adapter.
///
/// The single `error` label is one of the fixed [`OutboundError`] variant
/// names: `QueueFull`, `RateLimited`, `FrameTooLarge`, `QueueClosed`,
/// `TargetUnavailable`, or one of the other fixed variants in that enum.
pub(crate) const OUTBOUND_PUSH_REFUSALS_TOTAL: &str = "mxd_outbound_push_refusals_total";

/// Counter name for routing requests rejected by fail-closed state checks.
///
/// The single `error_category` label is the fixed routing category recorded
/// on the warning event.
pub(crate) const ROUTE_FAIL_CLOSED_TOTAL: &str = "mxd_route_fail_closed_total";

fn describe() {
    static DESCRIBED: OnceLock<()> = OnceLock::new();
    let () = *DESCRIBED.get_or_init(|| {
        metrics::describe_counter!(
            OUTBOUND_PUSH_REFUSALS_TOTAL,
            concat!(
                "Outbound pushes refused by the Wireframe adapter, ",
                "labelled by fixed OutboundError variant."
            )
        );
        metrics::describe_counter!(
            ROUTE_FAIL_CLOSED_TOTAL,
            "Routing requests that failed closed, labelled by fixed error_category."
        );
    });
}

/// Return the fixed label for an [`OutboundError`] variant.
pub(crate) const fn outbound_error_label(error: &OutboundError) -> &'static str {
    match error {
        OutboundError::ReplyAlreadySent => "ReplyAlreadySent",
        OutboundError::ReplyMissing => "ReplyMissing",
        OutboundError::TargetUnavailable => "TargetUnavailable",
        OutboundError::MessagingUnavailable => "MessagingUnavailable",
        OutboundError::QueueFull => "QueueFull",
        OutboundError::QueueClosed => "QueueClosed",
        OutboundError::RateLimited => "RateLimited",
        OutboundError::FrameTooLarge { .. } => "FrameTooLarge",
    }
}

/// Increment the bounded outbound push-refusal counter.
pub(crate) fn record_outbound_push_refusal(error: &OutboundError) {
    describe();
    metrics::counter!(
        OUTBOUND_PUSH_REFUSALS_TOTAL,
        "error" => outbound_error_label(error)
    )
    .increment(1);
}

/// Increment the bounded fail-closed routing counter.
pub(crate) fn record_route_fail_closed(error_category: &'static str) {
    describe();
    metrics::counter!(ROUTE_FAIL_CLOSED_TOTAL, "error_category" => error_category).increment(1);
}
