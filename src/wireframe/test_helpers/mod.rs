//! Shared test utilities for wireframe adapter tests.
//!
//! These helpers keep handshake and transaction-related test plumbing in one
//! place so unit and behaviour suites reuse the same encoding logic.
//!
//! This module is only available when running tests or when the `test-support`
//! feature is enabled.

#![expect(clippy::big_endian_bytes, reason = "network protocol uses big-endian")]

use std::time::Duration;

use diesel_async::pooled_connection::{AsyncDieselConnectionManager, bb8::Pool};
use tokio::io::AsyncReadExt;

use crate::{
    db::{DbConnection, DbPool},
    field_id::FieldId,
    protocol::{HANDSHAKE_LEN, REPLY_LEN},
    transaction::{FrameHeader, HEADER_LEN, TransactionError, encode_params},
    transaction_type::TransactionType,
};

#[cfg(test)]
pub mod tracing;

/// Create a lightweight database pool for tests that don't require real
/// database connections.
///
/// The pool is configured with an invalid connection string and will not
/// attempt to connect. This is suitable for tests that only need a `DbPool`
/// type without actually executing queries.
#[must_use]
pub fn dummy_pool() -> DbPool {
    let manager =
        AsyncDieselConnectionManager::<DbConnection>::new("postgres://example.invalid/mxd-test");
    Pool::builder()
        .max_size(1)
        .min_idle(Some(0))
        .idle_timeout(None::<Duration>)
        .max_lifetime(None::<Duration>)
        .test_on_check_out(false)
        .build_unchecked(manager)
}

/// Build a Hotline preamble buffer for tests.
#[must_use]
pub fn preamble_bytes(
    protocol: [u8; 4],
    sub_protocol: [u8; 4],
    version: u16,
    sub_version: u16,
) -> [u8; HANDSHAKE_LEN] {
    let mut buf = [0u8; HANDSHAKE_LEN];
    buf[0..4].copy_from_slice(&protocol);
    buf[4..8].copy_from_slice(&sub_protocol);
    buf[8..10].copy_from_slice(&version.to_be_bytes());
    buf[10..12].copy_from_slice(&sub_version.to_be_bytes());
    buf
}

/// Receive a single Hotline handshake reply from the stream.
///
/// # Errors
///
/// Returns an error if the stream cannot supply the full reply buffer.
pub async fn recv_reply(
    stream: &mut tokio::net::TcpStream,
) -> Result<[u8; REPLY_LEN], std::io::Error> {
    let mut buf = [0u8; REPLY_LEN];
    stream.read_exact(&mut buf).await?;
    Ok(buf)
}

/// Build a transaction frame buffer from a header and payload.
///
/// The returned buffer contains the serialized 20-byte header followed by the
/// payload bytes.
#[must_use]
pub fn transaction_bytes(header: &FrameHeader, payload: &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(HEADER_LEN + payload.len());
    let mut hdr_buf = [0u8; HEADER_LEN];
    header.write_bytes(&mut hdr_buf);
    buf.extend_from_slice(&hdr_buf);
    buf.extend_from_slice(payload);
    buf
}

/// XOR each byte with `0xFF`, matching the legacy Hotline text obfuscation.
///
/// # Examples
/// ```
/// # use mxd::wireframe::test_helpers::xor_bytes;
/// assert_eq!(xor_bytes(b"\x00\xff"), vec![0xff, 0x00]);
/// ```
#[must_use]
pub fn xor_bytes(data: &[u8]) -> Vec<u8> { data.iter().map(|byte| byte ^ 0xff).collect() }

/// Build a transaction frame buffer from typed parameters.
///
/// # Errors
///
/// Returns an error if parameter encoding fails or the payload size exceeds
/// the protocol limits.
///
/// # Examples
/// ```ignore
/// # use mxd::field_id::FieldId;
/// # use mxd::transaction_type::TransactionType;
/// # use mxd::wireframe::test_helpers::build_frame;
/// let frame = build_frame(
///     TransactionType::Login,
///     1,
///     &[(FieldId::Login, b"alice"), (FieldId::Password, b"secret")],
/// )
/// .expect("frame");
/// assert!(!frame.is_empty());
/// ```
pub fn build_frame(
    ty: TransactionType,
    id: u32,
    params: &[(FieldId, &[u8])],
) -> Result<Vec<u8>, TransactionError> {
    let payload = if params.is_empty() {
        Vec::new()
    } else {
        encode_params(params)?
    };
    let payload_size =
        u32::try_from(payload.len()).map_err(|_| TransactionError::PayloadTooLarge)?;
    let header = FrameHeader {
        flags: 0,
        is_reply: 0,
        ty: ty.into(),
        id,
        error: 0,
        total_size: payload_size,
        data_size: payload_size,
    };
    Ok(transaction_bytes(&header, &payload))
}

/// Collect UTF-8 strings for a field from decoded parameters without
/// allocating new buffers.
///
/// # Errors
///
/// Returns an error if any parameter value is not valid UTF-8.
///
/// # Examples
/// ```ignore
/// # use mxd::field_id::FieldId;
/// # use mxd::wireframe::test_helpers::collect_strings;
/// let params = vec![(FieldId::FileName, b"alpha.txt".to_vec())];
/// let names = collect_strings(&params, FieldId::FileName).expect("strings");
/// assert_eq!(names, vec!["alpha.txt"]);
/// ```
pub fn collect_strings(
    params: &[(FieldId, Vec<u8>)],
    field_id: FieldId,
) -> Result<Vec<&str>, std::str::Utf8Error> {
    params
        .iter()
        .filter(|(id, _)| id == &field_id)
        .map(|(_, data)| std::str::from_utf8(data))
        .collect()
}

/// Build fragmented transaction frames from a header and payload.
///
/// Each fragment contains a copy of the header with `data_size` adjusted to
/// reflect the chunk size. The first fragment receives the initial portion of
/// the payload, and subsequent fragments receive the remaining chunks.
///
/// # Arguments
///
/// * `header` - Base header (`total_size` should match payload length)
///
/// Errors returned by wireframe test helper builders.
#[derive(Debug)]
pub enum FragmentError {
    /// Calculated slice bounds exceeded the payload length.
    SliceOutOfBounds,
    /// Fragment length could not be represented as `u32`.
    Length(std::num::TryFromIntError),
}

impl From<std::num::TryFromIntError> for FragmentError {
    fn from(err: std::num::TryFromIntError) -> Self { Self::Length(err) }
}

impl std::fmt::Display for FragmentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SliceOutOfBounds => write!(f, "payload slice bounds exceeded payload length"),
            Self::Length(err) => write!(f, "fragment length overflow: {err}"),
        }
    }
}

impl std::error::Error for FragmentError {}

/// * `payload` - Complete payload to fragment
/// * `fragment_size` - Maximum data bytes per fragment
///
/// # Errors
///
/// Returns an error if any chunk length exceeds `u32::MAX` or if calculated
/// slice bounds fall outside the payload.
pub fn fragmented_transaction_bytes(
    header: &FrameHeader,
    payload: &[u8],
    fragment_size: usize,
) -> Result<Vec<Vec<u8>>, FragmentError> {
    debug_assert_eq!(
        header.total_size as usize,
        payload.len(),
        "header.total_size must match payload.len()"
    );

    let mut fragments = Vec::new();
    let mut offset = 0usize;

    while offset < payload.len() {
        let end = (offset + fragment_size).min(payload.len());
        let chunk = payload
            .get(offset..end)
            .ok_or(FragmentError::SliceOutOfBounds)?;

        let mut frag_header = header.clone();
        frag_header.data_size = u32::try_from(chunk.len())?;

        fragments.push(transaction_bytes(&frag_header, chunk));
        offset = end;
    }

    // Handle empty payload case
    if fragments.is_empty() {
        let mut frag_header = header.clone();
        frag_header.data_size = 0;
        fragments.push(transaction_bytes(&frag_header, &[]));
    }

    Ok(fragments)
}

/// Build fragmented transaction frames where the continuation header has a
/// mismatched field.
///
/// Creates a two-fragment transaction where the second frame has a different
/// transaction ID than the first, which should be rejected by the decoder.
///
/// # Errors
///
/// Returns an error if any chunk length exceeds `u32::MAX`.
pub fn mismatched_continuation_bytes() -> Result<Vec<u8>, FragmentError> {
    let total_size = 2000u32;
    let first_chunk = 1000usize;

    let payload = vec![0u8; total_size as usize];

    // First fragment
    let first_header = FrameHeader {
        flags: 0,
        is_reply: 0,
        ty: 107,
        id: 1,
        error: 0,
        total_size,
        data_size: u32::try_from(first_chunk)?,
    };

    // Second fragment with mismatched ID
    let second_header = FrameHeader {
        flags: 0,
        is_reply: 0,
        ty: 107,
        id: 999, // Different ID — this should trigger header mismatch
        error: 0,
        total_size,
        data_size: u32::try_from(total_size as usize - first_chunk)?,
    };

    let first_slice = payload
        .get(..first_chunk)
        .ok_or(FragmentError::SliceOutOfBounds)?;
    let second_slice = payload
        .get(first_chunk..)
        .ok_or(FragmentError::SliceOutOfBounds)?;

    let mut bytes = transaction_bytes(&first_header, first_slice);
    bytes.extend(transaction_bytes(&second_header, second_slice));

    Ok(bytes)
}

#[cfg(test)]
mod tests {
    //! Unit tests for wireframe test helpers.

    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::login(
        TransactionType::Login,
        42,
        vec![(FieldId::Login, b"alice".to_vec()), (FieldId::Password, b"secret".to_vec())],
    )]
    #[case::file_list(TransactionType::GetFileNameList, 7, Vec::new())]
    fn build_frame_sets_header_and_payload(
        #[case] ty: TransactionType,
        #[case] id: u32,
        #[case] params: Vec<(FieldId, Vec<u8>)>,
    ) {
        let params_ref: Vec<(FieldId, &[u8])> = params
            .iter()
            .map(|(field_id, data)| (*field_id, data.as_slice()))
            .collect();
        let frame = build_frame(ty, id, &params_ref).expect("frame");
        let header = FrameHeader::from_bytes(
            frame[..HEADER_LEN]
                .try_into()
                .expect("header slice should be exact size"),
        );
        let payload = &frame[HEADER_LEN..];

        assert_eq!(
            header.flags, 0,
            "build frame sets header and payload: header.flags"
        );
        assert_eq!(
            header.is_reply, 0,
            "build frame sets header and payload: header.is_reply"
        );
        assert_eq!(
            header.ty,
            u16::from(ty),
            "build frame sets header and payload: header.ty"
        );
        assert_eq!(
            header.id, id,
            "build frame sets header and payload: header.id"
        );
        assert_eq!(
            header.error, 0,
            "build frame sets header and payload: header.error"
        );
        assert_eq!(
            header.total_size as usize,
            payload.len(),
            "build frame sets header and payload: header.total_size as usize"
        );
        assert_eq!(
            header.data_size as usize,
            payload.len(),
            "build frame sets header and payload: header.data_size as usize"
        );

        let expected_payload = if params_ref.is_empty() {
            Vec::new()
        } else {
            encode_params(&params_ref).expect("payload")
        };
        assert_eq!(
            payload,
            expected_payload.as_slice(),
            "build frame sets header and payload: payload"
        );
    }

    #[rstest]
    fn build_frame_rejects_oversized_payload() {
        let oversized = vec![0u8; usize::from(u16::MAX) + 1];
        let params = vec![(FieldId::Login, oversized.as_slice())];

        let err = build_frame(TransactionType::Login, 1, &params)
            .expect_err("oversized payload should fail");

        assert!(
            matches!(err, TransactionError::PayloadTooLarge),
            "build frame rejects oversized payload"
        );
    }
}
