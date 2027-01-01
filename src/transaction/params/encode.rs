//! Check a complete parameter block before allocating its wire representation.

use TransactionError::PayloadTooLarge;

use super::{FieldId, TransactionError};

fn field_end(start: usize, bytes: usize, limit: usize) -> Result<usize, TransactionError> {
    start
        .checked_add(4)
        .and_then(|n| n.checked_add(bytes))
        .filter(|&n| n <= limit)
        .ok_or(PayloadTooLarge)
}

#[expect(clippy::big_endian_bytes, reason = "network protocol uses big-endian")]
pub(super) fn with_limit<T: AsRef<[u8]>>(
    params: &[(FieldId, T)],
    limit: usize,
) -> Result<Vec<u8>, TransactionError> {
    let count = u16::try_from(params.len()).map_err(|_| PayloadTooLarge)?;
    let mut total = size_of::<u16>();
    if total > limit {
        return Err(PayloadTooLarge);
    }
    // Retain the exact slice we checked. AsRef need not return the same
    // slice on a subsequent call.
    let mut fields = Vec::with_capacity(params.len());
    for (id, value) in params {
        let bytes = value.as_ref();
        let len = u16::try_from(bytes.len()).map_err(|_| PayloadTooLarge)?;
        total = field_end(total, bytes.len(), limit)?;
        fields.push((u16::from(*id), len, bytes));
    }
    let mut output = Vec::new();
    output
        .try_reserve_exact(total)
        .map_err(|_| PayloadTooLarge)?;
    output.extend_from_slice(&count.to_be_bytes());
    for (id, len, bytes) in fields {
        output.extend_from_slice(&id.to_be_bytes());
        output.extend_from_slice(&len.to_be_bytes());
        output.extend_from_slice(bytes);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    //! Exercise wire limits independently of the buffered transaction ceiling.

    use std::cell::Cell;

    use rstest::rstest;

    use super::*;
    use crate::transaction::{MAX_PAYLOAD_SIZE, encode_params};

    #[rstest]
    #[case(usize::MAX, 0)]
    #[case(usize::MAX - 4, 1)]
    #[case(usize::MAX - 5, 1)]
    #[case(2, usize::MAX)]
    fn checked_size_matches_wide_sum(#[case] start: usize, #[case] bytes: usize) {
        let wide = start as u128 + 4 + bytes as u128;
        assert_eq!(
            field_end(start, bytes, usize::MAX).ok(),
            usize::try_from(wide).ok(),
            "overflows must be rejected"
        );
    }

    #[rstest]
    #[case(65535, true)]
    #[case(65536, false)]
    fn independent_wire_limits(#[case] n: usize, #[case] accepted: bool) {
        let fields = vec![(FieldId::FileName, b""); n];
        assert_eq!(encode_params(&fields).is_ok(), accepted, "field count {n}");
        assert_eq!(
            encode_params(&[(FieldId::FileName, vec![0u8; n])]).is_ok(),
            accepted,
            "value length {n}"
        );
    }

    #[rstest]
    #[case(MAX_PAYLOAD_SIZE - 1)]
    #[case(MAX_PAYLOAD_SIZE)]
    #[case(MAX_PAYLOAD_SIZE + 1)]
    fn constructor_checks_whole_block(#[case] length: usize) {
        let mut fields = vec![(FieldId::FileName, vec![1u8; 65535]); 15];
        let tail = length - 2 - 15 * (65535 + 4) - 4;
        fields.push((FieldId::FileName, vec![2; tail]));
        let generic = encode_params(&fields).expect("all fields fit the wire");
        assert_eq!(generic.len(), length, "fixture wire length");
        let request =
            crate::wireframe::codec::HotlineTransaction::request_from_params(200, 1, &fields);
        if length > MAX_PAYLOAD_SIZE {
            assert!(
                matches!(request, Err(PayloadTooLarge)),
                "over-budget request must fail"
            );
        } else {
            assert_eq!(
                request.expect("request fits").payload(),
                generic,
                "request bytes"
            );
        }
    }

    struct Once(Cell<bool>);
    impl AsRef<[u8]> for Once {
        fn as_ref(&self) -> &[u8] {
            assert!(!self.0.replace(true), "read each value once");
            b"a"
        }
    }

    #[test]
    fn refusal_stops_before_later_borrows() {
        let fields = [
            (FieldId::FileName, Once(Cell::new(false))),
            (FieldId::FileName, Once(Cell::new(false))),
        ];
        assert!(
            matches!(with_limit(&fields, 6), Err(PayloadTooLarge)),
            "first field needs seven bytes"
        );
        assert!(
            !fields.last().expect("two fields").1.0.get(),
            "later field untouched"
        );
        assert_eq!(
            with_limit(&[(FieldId::FileName, Once(Cell::new(false)))], 7).expect("exact fit"),
            [0, 1, 0, 200, 0, 1, 97],
            "literal wire bytes"
        );
    }

    #[test]
    fn count_and_repeated_fields_are_charged() {
        let fields = [(FieldId::FileName, b"a"), (FieldId::FileName, b"b")];
        assert_eq!(
            with_limit(&fields, 12).expect("exact fit"),
            [0, 2, 0, 200, 0, 1, 97, 0, 200, 0, 1, 98],
            "field order"
        );
        assert!(
            matches!(with_limit::<&[u8]>(&[], 1), Err(PayloadTooLarge)),
            "count needs two bytes"
        );
        assert_eq!(
            with_limit::<&[u8]>(&[], 2).expect("count fits"),
            [0, 0],
            "present empty count"
        );
    }
}
