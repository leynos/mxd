//! Tests cover `HotlineFrameCodec` wrapping, framing metadata, and logical
//! message-budget invariants.

use bytes::{Bytes, BytesMut};
use rstest::rstest;
use tokio_util::codec::{Decoder as _, Encoder as _};
use wireframe::{
    app::{Envelope, Packet},
    codec::FrameCodec,
    correlation::CorrelatableFrame,
    message::Message,
};

use super::{HotlineFrame, HotlineFrameCodec};
use crate::{
    field_id::FieldId,
    transaction::{FrameHeader, HEADER_LEN, MAX_PAYLOAD_SIZE, Transaction, parse_transaction},
    wireframe::{
        codec::{HotlineCodec, HotlineTransaction},
        test_helpers::fragmented_transaction_bytes,
    },
};

fn outbound_transaction(header: &FrameHeader, payload: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(HEADER_LEN + payload.len());
    let mut header_bytes = [0u8; HEADER_LEN];
    header.write_bytes(&mut header_bytes);
    bytes.extend_from_slice(&header_bytes);
    bytes.extend_from_slice(payload);
    bytes
}

fn outbound_reply_header() -> FrameHeader {
    FrameHeader {
        flags: 0,
        is_reply: 1,
        ty: 107,
        id: 9,
        error: 0,
        total_size: 3,
        data_size: 3,
    }
}

/// Build a transaction that `parse_transaction` accepts, so the encoder
/// rejection tests fail if a non-outbound frame is allowed to reach encoding.
fn valid_outbound_transaction() -> Vec<u8> {
    let tx = HotlineTransaction::request_from_params(107, 9, &[(FieldId::Login, b"alice")])
        .expect("fixture request transaction must build");
    Transaction::from(tx).to_bytes()
}

#[rstest]
fn wrap_payload_extracts_outbound_transaction_from_serialized_envelope() {
    let codec = HotlineFrameCodec::new();
    let transaction = outbound_transaction(&outbound_reply_header(), b"abc");
    let envelope = Envelope::new(7, Some(9), transaction.clone());
    let serialized = envelope.to_bytes().expect("serialize envelope");

    let frame = codec.wrap_payload(Bytes::from(serialized));

    assert!(
        matches!(frame, HotlineFrame::OutboundTransaction(ref bytes) if bytes == &transaction),
        "wrapped frame should carry the raw transaction, got {frame:?}"
    );
}

#[rstest]
fn wrap_payload_marks_non_envelope_bytes_invalid() {
    let codec = HotlineFrameCodec::new();
    let frame = codec.wrap_payload(Bytes::from_static(b"not-an-envelope"));

    assert!(
        matches!(frame, HotlineFrame::Invalid(ref bytes) if bytes == b"not-an-envelope"),
        "invalid payload should be retained for fail-closed encoding, got {frame:?}"
    );
}

#[rstest]
fn frame_payload_returns_the_bytes_for_each_frame_shape() {
    let cases = [
        (HotlineFrame::InboundEnvelope(vec![1, 2]), vec![1, 2]),
        (HotlineFrame::OutboundTransaction(vec![3, 4]), vec![3, 4]),
        (HotlineFrame::Invalid(vec![5, 6]), vec![5, 6]),
    ];

    for (frame, expected) in cases {
        assert_eq!(
            HotlineFrameCodec::frame_payload(&frame),
            expected.as_slice(),
            "frame payload should expose the frame bytes for accounting"
        );
    }
}

#[rstest]
#[case::invalid_with_well_formed_transaction(HotlineFrame::Invalid(valid_outbound_transaction()))]
#[case::inbound_envelope(HotlineFrame::InboundEnvelope(valid_outbound_transaction()))]
fn encoder_rejects_frames_that_are_not_outbound_transactions(#[case] frame: HotlineFrame) {
    let mut encoder = HotlineFrameCodec::new().encoder();
    let mut dst = BytesMut::new();

    let err = encoder
        .encode(frame, &mut dst)
        .expect_err("non-outbound frames must fail closed in the encoder");

    assert_eq!(
        err.kind(),
        std::io::ErrorKind::InvalidData,
        "fail-closed encoder rejection must be invalid-data, got {err}"
    );
    assert!(
        dst.is_empty(),
        "a rejected frame must not write bytes to the encoder buffer, got {} byte(s)",
        dst.len()
    );
}

#[rstest]
fn encoder_writes_the_same_bytes_as_the_hotline_codec_for_an_outbound_transaction() {
    let transaction = valid_outbound_transaction();
    let parsed = parse_transaction(&transaction).expect("fixture transaction must parse");
    let expected_tx =
        HotlineTransaction::try_from(parsed).expect("fixture transaction must convert");
    let mut expected = BytesMut::new();
    HotlineCodec::new()
        .encode(expected_tx, &mut expected)
        .expect("fixture transaction must encode through HotlineCodec");

    let mut encoder = HotlineFrameCodec::new().encoder();
    let mut dst = BytesMut::new();
    encoder
        .encode(HotlineFrame::OutboundTransaction(transaction), &mut dst)
        .expect("outbound transaction must encode");

    assert_eq!(
        dst, expected,
        "HotlineFrameEncoder must defer to HotlineCodec framing unchanged"
    );
}

#[test]
fn max_frame_length_matches_logical_message_budget() {
    let codec = HotlineFrameCodec::new();

    assert_eq!(
        codec.max_frame_length(),
        HEADER_LEN + MAX_PAYLOAD_SIZE,
        "max frame length must match the logical Hotline message budget"
    );
}

#[test]
fn decoder_emits_first_then_continuation_payloads_for_fragmented_request() {
    let header = FrameHeader {
        flags: 0,
        is_reply: 0,
        ty: 107,
        id: 44,
        error: 0,
        total_size: 6,
        data_size: 6,
    };
    let fragments = fragmented_transaction_bytes(&header, b"abcdef", 4).expect("fragments");
    let mut bytes = BytesMut::new();
    let mut decoder = HotlineFrameCodec::new().decoder();

    bytes.extend_from_slice(&fragments[0]);
    let first = decoder
        .decode(&mut bytes)
        .expect("decode first frame")
        .expect("first frame payload");
    let HotlineFrame::InboundEnvelope(first_bytes) = first else {
        panic!("decoder must produce an inbound envelope");
    };
    let (first_env, _) = Envelope::from_bytes(&first_bytes).expect("decode first envelope");
    assert_eq!(
        first_env.id(),
        crate::wireframe::route_ids::route_id_for(107),
        "first envelope must carry the mapped route id"
    );
    assert_eq!(
        first_env.correlation_id(),
        Some(44),
        "first envelope must carry the transaction id as correlation"
    );
    assert_eq!(
        first_env.payload_bytes().first(),
        Some(&0),
        "first fragment must carry the first-frame tag"
    );

    bytes.extend_from_slice(&fragments[1]);
    let second = decoder
        .decode(&mut bytes)
        .expect("decode continuation")
        .expect("continuation payload");
    let HotlineFrame::InboundEnvelope(second_bytes) = second else {
        panic!("decoder must produce an inbound envelope");
    };
    let (second_env, _) = Envelope::from_bytes(&second_bytes).expect("decode second envelope");
    assert_eq!(
        second_env.id(),
        crate::wireframe::route_ids::route_id_for(107),
        "continuation envelope must carry the mapped route id"
    );
    assert_eq!(
        second_env.correlation_id(),
        Some(44),
        "continuation envelope must carry the transaction id as correlation"
    );
    assert_eq!(
        second_env.payload_bytes().first(),
        Some(&1),
        "continuation tag"
    );
}

fn tracker_with_pending_series() -> (super::InboundSeriesTracker, FrameHeader, FrameHeader) {
    let first_header = FrameHeader {
        flags: 0,
        is_reply: 0,
        ty: 107,
        id: 55,
        error: 0,
        total_size: 4,
        data_size: 2,
    };
    let mut tracker = super::InboundSeriesTracker::new();
    if let Err(err) = tracker.start(&first_header, &[0u8; 2]) {
        panic!("first fragment starts a tracked series: {err}");
    }

    let zero_header = FrameHeader {
        flags: 0,
        is_reply: 0,
        ty: 107,
        id: 55,
        error: 0,
        total_size: 4,
        data_size: 0,
    };

    (tracker, first_header, zero_header)
}

#[test]
fn decoder_rejects_zero_byte_continuation_fragment() {
    let (mut tracker, _, zero_header) = tracker_with_pending_series();
    let err = tracker
        .continue_series(&zero_header, &[])
        .expect_err("zero-byte continuation must be rejected");
    assert_eq!(
        err.kind(),
        std::io::ErrorKind::InvalidData,
        "zero-byte continuation must be an invalid-data error"
    );
    assert!(
        err.to_string().contains("no progress"),
        "unexpected error message: {err}"
    );
}

#[test]
fn continue_series_clears_active_state_on_zero_progress_fragment() {
    let (mut tracker, _, zero_header) = tracker_with_pending_series();
    let err = tracker
        .continue_series(&zero_header, b"")
        .expect_err("zero-progress continuation must be rejected");
    assert_eq!(
        err.kind(),
        std::io::ErrorKind::InvalidData,
        "zero-byte continuation must be an invalid-data error"
    );
    assert!(
        err.to_string().contains("no progress"),
        "unexpected error message: {err}"
    );
    assert!(
        !tracker.has_active_series(),
        "zero-progress continuation must clear the active series"
    );
}

#[test]
fn continuation_progress_does_not_extend_the_first_frame_deadline() {
    let first_header = FrameHeader {
        flags: 0,
        is_reply: 0,
        ty: 107,
        id: 57,
        error: 0,
        total_size: 6,
        data_size: 2,
    };
    let mut tracker = super::InboundSeriesTracker::new();
    tracker
        .start(&first_header, b"ab")
        .expect("first fragment starts a tracked series");
    let initial_deadline = tracker
        .state
        .as_ref()
        .map(|series| series.deadline)
        .expect("active series has a deadline");

    let middle_header = FrameHeader {
        data_size: 2,
        ..first_header.clone()
    };
    tracker
        .continue_series(&middle_header, b"cd")
        .expect("middle fragment progresses the series");
    let advanced_deadline = tracker
        .state
        .as_ref()
        .map(|series| series.deadline)
        .expect("series remains active after a non-final fragment");

    assert_eq!(
        advanced_deadline, initial_deadline,
        "continuation progress must not refresh the fixed first-frame deadline"
    );
}
