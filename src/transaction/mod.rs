//! Provides asynchronous helpers for framing, encoding, and decoding
//! transactions.
//!
//! Transactions consist of a [`FrameHeader`] followed by an optional payload
//! encoded using [`crate::field_id::FieldId`] identifiers. The framing layer
//! handles Hotline's 20-byte header and multi-fragment payload envelope
//! described in `docs/protocol.md`.

use std::time::Duration;

pub mod errors;
pub mod frame;
#[cfg(kani)]
pub(crate) mod kani_support;
pub mod params;
pub mod reader;
pub mod writer;

pub use errors::TransactionError;
pub use frame::{
    FrameHeader,
    Transaction,
    parse_transaction,
    read_u16,
    read_u32,
    write_u16,
    write_u32,
};
pub use params::{
    decode_params,
    decode_params_map,
    encode_params,
    first_param_i32,
    first_param_string,
    first_param_u32,
    required_param_i32,
    required_param_string,
    required_param_u32,
    validate_payload,
    validate_payload_parts,
};
pub use reader::{
    StreamingTransaction,
    TransactionFragment,
    TransactionReader,
    TransactionStreamReader,
};
pub use writer::TransactionWriter;

/// Length of a transaction frame header in bytes.
pub const HEADER_LEN: usize = 20;
/// Maximum allowed payload size for a buffered transaction.
///
/// Streaming readers and writers may be configured with larger limits when
/// handling file transfers or other large payloads.
pub const MAX_PAYLOAD_SIZE: usize = 1024 * 1024; // 1 MiB
/// Maximum data size per frame when writing.
pub const MAX_FRAME_DATA: usize = 32 * 1024; // 32 KiB
/// Default I/O timeout when reading or writing transactions.
pub const IO_TIMEOUT: Duration = Duration::from_secs(5);

/// Independent Hotline payload limit (1 MiB) from the framing constraints
/// recorded in `docs/design.md`.
///
/// Kept as a literal so it stays independent of [`MAX_PAYLOAD_SIZE`]; the
/// assertion block in `oracle_assertions.rs`, included below, fails every
/// build, not only Kani harnesses, when the production constant drifts from
/// the documented limit.
pub(crate) const ORACLE_MAX_PAYLOAD_SIZE: usize = 1_048_576;
/// Independent Hotline frame limit (32 KiB) from the framing constraints
/// recorded in `docs/design.md`.
///
/// Kept as a literal so it stays independent of [`MAX_FRAME_DATA`] for the
/// same reason as [`ORACLE_MAX_PAYLOAD_SIZE`].
pub(crate) const ORACLE_MAX_FRAME_DATA: usize = 32 * 1024;

include!("oracle_assertions.rs");
