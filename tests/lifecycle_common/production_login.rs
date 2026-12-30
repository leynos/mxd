//! Login and presence helpers for the production lifecycle target.
//!
//! These helpers cover the plaintext/XOR login exchange and the 301
//! notification that follows the second presence entry.

use std::io::Write;

use anyhow::{Result, anyhow};
use mxd::{field_id::FieldId, transaction::decode_params};
use test_util::AnyError;

use crate::{
    lifecycle_common::{
        HOTLINE19_VERSION,
        login_transaction,
        read_header_from_stream,
        read_payload_from_stream,
    },
    lifecycle_production::{TEST_VERSION, field_value, xor_login_transaction},
    lifecycle_started::Started,
};

/// Perform plaintext and XOR logins and check negotiated reply fields.
#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
#[expect(
    clippy::big_endian_bytes,
    reason = "Hotline protocol fields use network byte order"
)]
pub fn perform_logins(
    plain: &mut std::net::TcpStream,
    xored: &mut std::net::TcpStream,
    started: &Started,
) -> Result<i32, AnyError> {
    let plain_login = login_transaction(b"alice", b"secret", Some(HOTLINE19_VERSION), 11)?;
    plain.write_all(&plain_login.to_bytes())?;
    let plain_header = read_header_from_stream(plain)?;
    let plain_payload = read_payload_from_stream(plain, plain_header.data_size as usize)?;
    let plain_fields = decode_params(&plain_payload)?;
    assert_eq!(plain_header.error, 0, "plain login must succeed");
    assert_eq!(
        field_value(&plain_fields, FieldId::ServerName),
        Some(b"mxd".as_slice()),
        "Hotline19 reply must contain plaintext ServerName"
    );
    assert_eq!(
        field_value(&plain_fields, FieldId::BannerId),
        Some([0u8; 4].as_slice()),
        "Hotline19 reply must contain BannerId"
    );

    let xored_login = xor_login_transaction(b"bob", b"secret", TEST_VERSION, 12)?;
    xored.write_all(&xored_login.to_bytes())?;
    let xored_header = read_header_from_stream(xored)?;
    let xored_payload = read_payload_from_stream(xored, xored_header.data_size as usize)?;
    let xored_fields = decode_params(&xored_payload)?;
    assert_eq!(xored_header.error, 0, "xor login must succeed");
    assert!(
        field_value(&xored_fields, FieldId::ServerName).is_none(),
        "SynHX reply must omit ServerName"
    );
    assert!(
        field_value(&xored_fields, FieldId::BannerId).is_none(),
        "SynHX reply must omit BannerId"
    );
    assert_eq!(
        field_value(&xored_fields, FieldId::Version),
        Some(TEST_VERSION.to_be_bytes().as_slice()),
        "numeric fields must not be XOR-transformed"
    );

    check_presence_and_notify(plain, started)
}

/// Verify both logins entered presence and the plain client gets the 301.
#[expect(clippy::panic_in_result_fn, reason = "test assertions")]
pub fn check_presence_and_notify(
    plain: &mut std::net::TcpStream,
    started: &Started,
) -> Result<i32, AnyError> {
    let snapshots = started.presence.online_snapshots();
    assert_eq!(snapshots.len(), 2, "both logins must enter presence");
    let plain_presence = snapshots
        .iter()
        .find(|snapshot| snapshot.display_name == "alice")
        .ok_or_else(|| anyhow!("alice presence missing"))?;
    let xored_presence = snapshots
        .iter()
        .find(|snapshot| snapshot.display_name == "bob")
        .ok_or_else(|| anyhow!("bob presence missing"))?;
    assert_ne!(
        plain_presence.user_id, xored_presence.user_id,
        "distinct DB users must receive distinct presence identifiers"
    );
    let notify_h = read_header_from_stream(plain)?;
    let notify_payload = read_payload_from_stream(plain, notify_h.data_size as usize)?;
    let notify_fields = decode_params(&notify_payload)?;
    assert_eq!(
        notify_h.ty, 301,
        "second login must send 301 notify-change-user"
    );
    assert_eq!(
        field_value(&notify_fields, FieldId::Name),
        Some(b"bob".as_slice()),
        "301 Name must be plaintext for the plain receiver"
    );
    let notify_user_id = field_value(&notify_fields, FieldId::UserId)
        .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
        .map(decode_user_id);
    assert_eq!(
        notify_user_id,
        Some(xored_presence.user_id),
        "301 UserId must match the joining presence entry"
    );
    Ok(xored_presence.user_id)
}

#[expect(
    clippy::big_endian_bytes,
    reason = "Hotline protocol fields use network byte order"
)]
fn decode_user_id(bytes: [u8; 4]) -> i32 { i32::from_be_bytes(bytes) }
