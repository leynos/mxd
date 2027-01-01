//! Kani harnesses for Hotline transaction framing invariants.

use super::{for_each_fragment_range, validate_header};
use crate::transaction::{MAX_FRAME_DATA, MAX_PAYLOAD_SIZE, kani_support::any_frame_header};

// Independent protocol literals from docs/protocol.md. Keeping these separate
// from production constants prevents a shared drift from validating itself.
const ORACLE_MAX_PAYLOAD_SIZE: usize = 1_048_576;
const ORACLE_MAX_FRAME_DATA: usize = 32 * 1024;
const ORACLE_MAX_TOTAL_U32: u32 = ORACLE_MAX_PAYLOAD_SIZE as u32;
const ORACLE_MAX_DATA_U32: u32 = ORACLE_MAX_FRAME_DATA as u32;

// Each assertion sits in statement position inside a block. Kani 0.68's
// `assert!` expands to a statement with a trailing semicolon, which newer rustc
// flags when the macro is the whole expression of a `const`; the block avoids
// that without a lint allowance. See
// https://github.com/leynos/rust-prover-tools/issues/285.
const _: () = {
    assert!(
        MAX_PAYLOAD_SIZE <= u32::MAX as usize,
        "Max payload size must fit in the 32-bit header total size field"
    );
    assert!(
        MAX_FRAME_DATA <= u32::MAX as usize,
        "Max frame data size must fit in the 32-bit header data size field"
    );
    assert!(
        MAX_PAYLOAD_SIZE == ORACLE_MAX_PAYLOAD_SIZE,
        "MAX_PAYLOAD_SIZE must match the independent protocol oracle"
    );
    assert!(
        MAX_FRAME_DATA == ORACLE_MAX_FRAME_DATA,
        "MAX_FRAME_DATA must match the independent protocol oracle"
    );
};
const KANI_MAX_FRAGMENTS: usize = 2;
const KANI_MAX_PAYLOAD: usize = ORACLE_MAX_FRAME_DATA * KANI_MAX_FRAGMENTS;

#[kani::proof]
fn kani_validate_header_matches_predicate() {
    let header = any_frame_header();

    let max_total_plus = ORACLE_MAX_TOTAL_U32.saturating_add(1);
    let max_data_plus = ORACLE_MAX_DATA_U32.saturating_add(1);
    kani::assume(header.total_size <= max_total_plus);
    kani::assume(header.data_size <= max_data_plus);

    let expected_ok = header.flags == 0
        && header.total_size <= ORACLE_MAX_TOTAL_U32
        && header.data_size <= ORACLE_MAX_DATA_U32
        && header.data_size <= header.total_size
        && !(header.data_size == 0 && header.total_size > 0);

    kani::assert(
        validate_header(&header).is_ok() == expected_ok,
        "header validation matches the independent protocol predicate",
    );
}

#[kani::proof]
#[kani::unwind(3)]
fn kani_fragment_ranges_cover_payload() {
    let max_total = MAX_PAYLOAD_SIZE.min(KANI_MAX_PAYLOAD);
    let payload_len: u32 = kani::any();
    kani::assume(payload_len as usize <= max_total);

    let payload_len = payload_len as usize;
    let mut expected_offset = 0usize;
    let mut sum = 0usize;
    let mut count = 0usize;
    let result = for_each_fragment_range(payload_len, |offset, len| {
        let expected_len = (payload_len - expected_offset).min(ORACLE_MAX_FRAME_DATA);
        kani::assert(offset == expected_offset, "fragment offsets are contiguous");
        kani::assert(len == expected_len, "fragment length matches chunking");
        kani::assert(len > 0, "fragment has non-zero length");
        kani::assert(
            len <= ORACLE_MAX_FRAME_DATA,
            "fragment length within max frame",
        );
        kani::assert(offset + len <= payload_len, "fragment within payload");
        expected_offset += len;
        sum += len;
        count += 1;
        Ok::<(), ()>(())
    });
    kani::assert(result.is_ok(), "fragment ranges iteration succeeds");

    kani::assert(sum == payload_len, "fragments cover payload exactly");
    kani::assert(
        count <= KANI_MAX_FRAGMENTS,
        "fragment count stays within unwind bound",
    );
    if payload_len == 0 {
        kani::assert(count == 0, "zero payload yields zero fragments");
    } else {
        kani::assert(count > 0, "non-zero payload yields fragments");
    }
}
