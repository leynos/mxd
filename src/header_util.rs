//! Helpers for working with frame headers.
//!
//! Provides utility functions for building reply [`crate::transaction::FrameHeader`] values that
//! mirror a request. These helpers keep the framing logic centralized and
//! consistent across commands.

use crate::transaction::{FrameHeader, Transaction, TransactionError};

/// Convert a logical byte length to its wire representation.
///
/// # Errors
/// Returns [`TransactionError::PayloadTooLarge`] beyond the 32-bit wire range.
///
/// # Examples
/// ```
/// assert_eq!(
///     mxd::header_util::payload_size(42).ok(),
///     Some(42),
///     "wire size"
/// );
/// ```
pub fn payload_size(len: usize) -> Result<u32, TransactionError> {
    u32::try_from(len).map_err(|_| TransactionError::PayloadTooLarge)
}

/// Build a reply with a previously checked length.
///
/// # Examples
/// ```
/// use mxd::{header_util::reply_header, transaction::FrameHeader};
/// let request = FrameHeader {
///     flags: 0,
///     is_reply: 0,
///     ty: 107,
///     id: 9,
///     error: 0,
///     total_size: 0,
///     data_size: 0,
/// };
/// assert_eq!(reply_header(&request, 0, 0).id, 9, "preserve correlation");
/// ```
#[must_use]
pub const fn reply_header(req: &FrameHeader, payload_error: u32, payload_len: u32) -> FrameHeader {
    FrameHeader {
        flags: 0,
        is_reply: 1,
        ty: req.ty,
        id: req.id,
        error: payload_error,
        total_size: payload_len,
        data_size: payload_len,
    }
}

/// Correlate a buffered reply with its request after checking the actual bytes.
pub(crate) fn checked_reply(
    req: &FrameHeader,
    error: u32,
    payload: Vec<u8>,
) -> Result<Transaction, TransactionError> {
    Ok(Transaction {
        header: reply_header(req, error, payload_size(payload.len())?),
        payload,
    })
}

#[cfg(kani)]
mod kani;

#[cfg(test)]
mod tests {
    //! Scalar limits require no corresponding allocation.

    use super::*;

    #[rstest::rstest]
    #[case(0)]
    #[case(u32::MAX)]
    fn accepts_wire_lengths(#[case] size: u32) {
        let request = FrameHeader {
            flags: 0,
            is_reply: 0,
            ty: 107,
            id: 77,
            error: 0,
            total_size: 0,
            data_size: 0,
        };
        let checked = payload_size(size as usize).expect("wire value fits");
        let reply = reply_header(&request, 9, checked);
        assert_eq!(
            (reply.total_size, reply.data_size),
            (size, size),
            "both sizes match"
        );
        assert_eq!(
            (reply.id, reply.ty, reply.error, reply.is_reply),
            (77, 107, 9, 1),
            "reply identity"
        );
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn rejects_first_unrepresentable_size() {
        assert!(
            matches!(
                payload_size(u32::MAX as usize + 1),
                Err(TransactionError::PayloadTooLarge)
            ),
            "wire length must not wrap or saturate"
        );
    }
}
