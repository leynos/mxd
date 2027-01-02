//! Compile-fail fixture for the trybuild suite in `tests/ui.rs`.
//! Its `MAX_FRAME_DATA` drifts one byte above the 32 KiB protocol oracle,
//! and the included production assertion block must reject the build with
//! E0080 naming the frame-data limit.

const MAX_PAYLOAD_SIZE: usize = 1_048_576;
const MAX_FRAME_DATA: usize = 32 * 1024 + 1;
const ORACLE_MAX_PAYLOAD_SIZE: usize = 1_048_576;
const ORACLE_MAX_FRAME_DATA: usize = 32 * 1024;

include!("../../../../src/transaction/oracle_assertions.rs");

fn main() {}
