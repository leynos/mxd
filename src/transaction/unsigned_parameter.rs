//! Decode the two permitted widths of unsigned Hotline parameters.

use super::{FieldId, TransactionError};

/// Decode a two- or four-byte network integer for the selected field.
pub(super) fn parse_protocol_u32(bytes: &[u8], field: FieldId) -> Result<u32, TransactionError> {
    match bytes.len() {
        2 => parse_protocol_u16(bytes, field).map(u32::from),
        4 => parse_protocol_u32_exact(bytes, field),
        _ => Err(TransactionError::InvalidParamValue(field)),
    }
}

/// Decode exactly two bytes using the protocol's big-endian order.
#[expect(clippy::big_endian_bytes, reason = "network protocol uses big-endian")]
fn parse_protocol_u16(bytes: &[u8], field: FieldId) -> Result<u16, TransactionError> {
    let arr: [u8; 2] = bytes
        .try_into()
        .map_err(|_| TransactionError::InvalidParamValue(field))?;
    Ok(u16::from_be_bytes(arr))
}

/// Decode exactly four bytes using the protocol's big-endian order.
#[expect(clippy::big_endian_bytes, reason = "network protocol uses big-endian")]
fn parse_protocol_u32_exact(bytes: &[u8], field: FieldId) -> Result<u32, TransactionError> {
    let arr: [u8; 4] = bytes
        .try_into()
        .map_err(|_| TransactionError::InvalidParamValue(field))?;
    Ok(u32::from_be_bytes(arr))
}
