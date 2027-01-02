//! Compile-pass fixture for the trybuild suite in `tests/ui.rs`.
//! It proves the production protocol-limit assertion block accepts matching
//! limits, and doubles as the control for the two compile-fail fixtures that
//! include the same source with a drifted constant.

const MAX_PAYLOAD_SIZE: usize = 1_048_576;
const MAX_FRAME_DATA: usize = 32 * 1024;
const ORACLE_MAX_PAYLOAD_SIZE: usize = 1_048_576;
const ORACLE_MAX_FRAME_DATA: usize = 32 * 1024;

include!("../../../../src/transaction/oracle_assertions.rs");

fn main() {}
