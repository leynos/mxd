//! Kani harnesses for XOR compatibility invariants.

use super::{xor_bytes, xor_params};
use crate::field_id::FieldId;

const MAX_TEXT_LEN: usize = 8;
const MAX_NUMERIC_LEN: usize = 4;

fn assert_text_complement(encoded: &[u8], original: &[u8]) {
    for index in 0..MAX_TEXT_LEN {
        if index < original.len() {
            kani::assert(
                encoded[index] == (original[index] ^ 0xff),
                "text byte is complemented, not merely round-tripped",
            );
        }
    }
}

#[kani::proof]
#[kani::unwind(9)]
fn kani_xor_bytes_matches_complement_and_round_trip() {
    let input: [u8; MAX_TEXT_LEN] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= MAX_TEXT_LEN);
    let original = &input[..len];

    let encoded = xor_bytes(original);
    let decoded = xor_bytes(&encoded);

    kani::assert(encoded.len() == len, "XOR byte output keeps input length");
    for index in 0..MAX_TEXT_LEN {
        if index < len {
            kani::assert(
                encoded[index] == (input[index] ^ 0xff),
                "XOR byte output is the exact complement",
            );
            kani::assert(
                decoded[index] == input[index],
                "XOR byte transform is involutive for every length",
            );
        }
    }
}

#[kani::proof]
#[kani::unwind(10)]
fn kani_xor_payload_transforms_data_field_four_bytes() {
    let bytes: [u8; 4] = kani::any();
    let original_params = vec![(FieldId::Data, bytes.to_vec())];
    let encoded_params = xor_params(&original_params);
    let decoded_params = xor_params(&encoded_params);

    kani::assert(
        encoded_params.len() == 1,
        "XOR transformation preserves the field count",
    );
    kani::assert(
        encoded_params[0].0 == FieldId::Data,
        "XOR transformation preserves the field identifier",
    );
    assert_text_complement(&encoded_params[0].1, &original_params[0].1);
    kani::assert(
        decoded_params == original_params,
        "XOR compatibility round-trips a four-byte text field",
    );
}

#[kani::proof]
#[kani::unwind(10)]
fn kani_xor_payload_preserves_name_field() {
    let data_bytes: [u8; MAX_NUMERIC_LEN] = kani::any();
    let display_name_bytes: [u8; MAX_NUMERIC_LEN] = kani::any();

    let original_params = vec![
        (FieldId::Data, data_bytes.to_vec()),
        (FieldId::Name, display_name_bytes.to_vec()),
    ];
    let encoded_params = xor_params(&original_params);
    let decoded_params = xor_params(&encoded_params);

    kani::assert(
        encoded_params.len() == original_params.len(),
        "XOR transformation preserves the field count",
    );
    for index in 0..original_params.len() {
        kani::assert(
            encoded_params[index].0 == original_params[index].0,
            "XOR transformation preserves field identifiers and order",
        );
    }
    assert_text_complement(&encoded_params[0].1, &original_params[0].1);
    kani::assert(
        encoded_params[1].1.as_slice() == original_params[1].1.as_slice(),
        "Name field bytes are excluded from XOR compatibility encoding",
    );
    kani::assert(
        decoded_params == original_params,
        "XOR compatibility round-trips Data and preserves Name",
    );
}

#[kani::proof]
#[kani::unwind(10)]
fn kani_xor_payload_preserves_numeric_field() {
    let data_bytes: [u8; MAX_NUMERIC_LEN] = kani::any();
    let numeric_bytes: [u8; MAX_NUMERIC_LEN] = kani::any();

    let original_params = vec![
        (FieldId::Data, data_bytes.to_vec()),
        (FieldId::NewsArticleId, numeric_bytes.to_vec()),
    ];
    let encoded_params = xor_params(&original_params);
    let decoded_params = xor_params(&encoded_params);

    kani::assert(
        encoded_params.len() == original_params.len(),
        "XOR transformation preserves the field count",
    );
    for index in 0..original_params.len() {
        kani::assert(
            encoded_params[index].0 == original_params[index].0,
            "XOR transformation preserves field identifiers and order",
        );
    }
    assert_text_complement(&encoded_params[0].1, &original_params[0].1);
    kani::assert(
        encoded_params[1].1.as_slice() == numeric_bytes.as_slice(),
        "non-text numeric field bytes are unchanged by XOR compatibility encoding",
    );
    kani::assert(
        decoded_params == original_params,
        "XOR compatibility round-trips Data and preserves numeric fields",
    );
}
