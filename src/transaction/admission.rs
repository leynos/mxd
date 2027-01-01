//! Physical frame checks shared by stream readers and transport adapters.
//! A continuation always follows an admitted first header, so its immutable
//! fields carry the original total limit, including a custom streaming limit.

use super::{FrameHeader, MAX_FRAME_DATA, TransactionError};

#[derive(Debug, Clone, Copy)]
pub(crate) enum Refusal {
    Flags,
    Total,
    Frame,
    Overshoot,
    Stalled,
    Identity(&'static str),
    Remaining,
}

impl From<Refusal> for TransactionError {
    fn from(reason: Refusal) -> Self {
        match reason {
            Refusal::Flags => Self::InvalidFlags,
            Refusal::Total | Refusal::Frame => Self::PayloadTooLarge,
            Refusal::Identity(_) => Self::HeaderMismatch,
            Refusal::Overshoot | Refusal::Stalled | Refusal::Remaining => Self::SizeMismatch,
        }
    }
}

pub(crate) const fn first(header: &FrameHeader, max_total: usize) -> Result<(), Refusal> {
    if header.flags != 0 {
        return Err(Refusal::Flags);
    }
    if header.total_size as usize > max_total {
        return Err(Refusal::Total);
    }
    if header.data_size as usize > MAX_FRAME_DATA {
        return Err(Refusal::Frame);
    }
    if header.data_size > header.total_size {
        return Err(Refusal::Overshoot);
    }
    if header.data_size == 0 && header.total_size > 0 {
        return Err(Refusal::Stalled);
    }
    Ok(())
}

pub(crate) fn continuation(
    first: &FrameHeader,
    next: &FrameHeader,
    remaining: usize,
) -> Result<(), Refusal> {
    validate_fragment_consistency(first, next).map_err(Refusal::Identity)?;
    if next.data_size == 0 {
        return Err(Refusal::Stalled);
    }
    if next.data_size as usize > MAX_FRAME_DATA {
        return Err(Refusal::Frame);
    }
    if next.data_size as usize > remaining {
        return Err(Refusal::Remaining);
    }
    Ok(())
}

/// Validate that a continuation fragment has consistent header fields.
///
/// # Errors
///
/// Returns a descriptive error string if header fields mutated between fragments.
pub(crate) const fn validate_fragment_consistency(
    first: &FrameHeader,
    next: &FrameHeader,
) -> Result<(), &'static str> {
    if next.flags != first.flags {
        return Err("header mismatch: 'flags' changed between fragments");
    }
    if next.is_reply != first.is_reply {
        return Err("header mismatch: 'is_reply' changed between fragments");
    }
    if next.ty != first.ty {
        return Err("header mismatch: 'type' changed between fragments");
    }
    if next.id != first.id {
        return Err("header mismatch: 'id' changed between fragments");
    }
    if next.error != first.error {
        return Err("header mismatch: 'error' changed between fragments");
    }
    if next.total_size != first.total_size {
        return Err("header mismatch: 'total_size' changed between fragments");
    }
    Ok(())
}
