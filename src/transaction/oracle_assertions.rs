// Compile-time assertions tying the Hotline protocol limits to the
// independent oracle literals.
//
// This file is included rather than compiled as a module: `src/transaction/mod.rs`
// includes it in every ordinary build, and the trybuild fixtures under
// `tests/rstest-bdd-ui/tests/ui/` include the same source, so the contract they
// exercise is the production assertion text and cannot drift from it.
//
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
