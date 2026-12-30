//! Helpers used only by the production lifecycle integration target.
//!
//! The production target exercises the two-client compatibility scenario and
//! needs XOR login construction, field lookup and failure-code constants that
//! none of the sibling targets use.

use std::time::Duration;

use mxd::{
    field_id::FieldId,
    transaction::Transaction,
    transaction_type::TransactionType,
    wireframe::test_helpers::xor_bytes,
};
use test_util::AnyError;

use crate::lifecycle_common::{login_params, make_transaction};

/// Reply code for an invalid preamble.
pub const HANDSHAKE_ERR_INVALID: u32 = 1;
/// Reply code for an unsupported protocol version.
pub const HANDSHAKE_ERR_UNSUPPORTED: u32 = 2;
/// Reply code for a handshake timeout.
pub const HANDSHAKE_ERR_TIMEOUT: u32 = 3;
/// Short handshake timeout used by stalled-preamble tests.
pub const SHORT_HANDSHAKE: Duration = Duration::from_millis(150);
/// Hotline test client version that asks for version-specific reply fields.
pub const TEST_VERSION: u16 = 151;

/// Build a login transaction with XOR-encoded credentials and a version field.
///
/// # Errors
///
/// Returns an error when the transaction cannot be encoded.
pub fn xor_login_transaction(
    username: &[u8],
    password: &[u8],
    version: u16,
    id: u32,
) -> Result<Transaction, AnyError> {
    let xored_user = xor_bytes(username);
    let xored_pass = xor_bytes(password);
    let params = login_params(&xored_user, &xored_pass, Some(version));
    make_transaction(TransactionType::Login, id, &params)
}

/// Find the first value for `wanted` in a decoded parameter list.
#[must_use]
pub fn field_value(fields: &[(FieldId, Vec<u8>)], wanted: FieldId) -> Option<&[u8]> {
    fields
        .iter()
        .find(|(field, _)| *field == wanted)
        .map(|(_, value)| value.as_slice())
}
