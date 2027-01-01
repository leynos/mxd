//! Exercise the same physical frames through each receiving adapter.

use std::io::Cursor;

use bytes::BytesMut;
use rstest::rstest;
use tokio_util::codec::Decoder;
use wireframe::codec::FrameCodec;

use super::{TransactionError, TransactionReader, TransactionStreamReader};
use crate::{
    transaction::{FrameHeader, HEADER_LEN, MAX_PAYLOAD_SIZE},
    wireframe::codec::{HotlineCodec, HotlineFrameCodec, HotlineTransaction},
};

fn frame(total_size: u32, data_size: u32, id: u32) -> Vec<u8> {
    let header = FrameHeader {
        flags: 0,
        is_reply: 0,
        ty: 200,
        id,
        error: 0,
        total_size,
        data_size,
    };
    let mut raw = [0; HEADER_LEN];
    header.write_bytes(&mut raw);
    let mut bytes = raw.to_vec();
    bytes.resize(HEADER_LEN + data_size as usize, 42);
    bytes
}

async fn stream(input: &mut Cursor<&[u8]>, limit: usize) -> Result<Vec<u8>, TransactionError> {
    let mut reader = TransactionStreamReader::new(input).with_max_total(limit);
    let mut tx = reader.start_transaction().await?;
    let mut bytes = Vec::new();
    while let Some(fragment) = tx.next_fragment().await? {
        bytes.extend(fragment.payload);
    }
    Ok(bytes)
}

#[rstest]
#[case::empty(frame(0, 0, 1), true)]
#[case::complete(frame(1, 1, 1), true)]
#[case::stalled(frame(1, 0, 1), false)]
#[case::overshoot(frame(1, 2, 1), false)]
#[case::frame_limit(frame(32_769, 32_769, 1), false)]
#[case::total_limit(frame(1_048_577, 1, 1), false)]
#[tokio::test]
async fn first_header(#[case] bytes: Vec<u8>, #[case] accepted: bool) {
    let mut buffered = Cursor::new(bytes.as_slice());
    let mut streaming = buffered.clone();
    let read = TransactionReader::new(&mut buffered)
        .read_transaction()
        .await;
    assert_eq!(read.is_ok(), accepted, "buffered result {read:?}");
    assert_eq!(
        stream(&mut streaming, MAX_PAYLOAD_SIZE).await.is_ok(),
        accepted,
        "streaming outcome"
    );
    let end = if accepted { bytes.len() } else { HEADER_LEN };
    assert_eq!(buffered.position(), end as u64, "buffered read boundary");
    assert_eq!(streaming.position(), end as u64, "streaming read boundary");
    check_codecs(&[], &bytes, accepted);
}

fn check_codecs(prefix: &[u8], bytes: &[u8], accepted: bool) {
    let mut logical = HotlineCodec::new();
    let mut physical = HotlineFrameCodec::new().decoder();
    if !prefix.is_empty() {
        assert!(
            logical
                .decode(&mut BytesMut::from(prefix))
                .expect("valid prefix")
                .is_none(),
            "pending transaction"
        );
        assert!(
            physical
                .decode(&mut BytesMut::from(prefix))
                .expect("valid prefix")
                .is_some(),
            "first envelope"
        );
    }
    let mut input = BytesMut::from(bytes);
    let mut chunk = input.clone();
    let result = logical.decode(&mut input);
    let envelope = physical.decode(&mut chunk);
    let raw = [prefix, bytes].concat();
    let decoded = bincode::borrow_decode_from_slice::<HotlineTransaction, _>(
        &raw,
        bincode::config::standard(),
    );
    assert_eq!(decoded.is_ok(), accepted, "bincode outcome");
    if accepted {
        assert!(matches!(result, Ok(Some(_))), "expected a transaction");
        assert!(matches!(envelope, Ok(Some(_))), "expected an envelope");
    } else {
        assert!(
            result.is_err() && envelope.is_err(),
            "both adapters must refuse the header"
        );
        assert_eq!(
            input.as_ref(),
            bytes,
            "logical adapter consumed refused bytes"
        );
        assert_eq!(
            chunk.as_ref(),
            bytes,
            "frame adapter consumed refused bytes"
        );
        let fresh = frame(0, 0, 3);
        assert!(
            logical
                .decode(&mut BytesMut::from(fresh.as_slice()))
                .expect("fresh input")
                .is_some(),
            "old assembly must be cleared"
        );
    }
}

#[rstest]
#[case::exact(frame(2, 1, 1), true)]
#[case::overshoot(frame(2, 2, 1), false)]
#[case::identity(frame(2, 1, 2), false)]
#[case::stalled(frame(2, 0, 1), false)]
#[tokio::test]
async fn continuation(#[case] next: Vec<u8>, #[case] accepted: bool) {
    let prefix = frame(2, 1, 1);
    check_codecs(&prefix, &next, accepted);
    let bytes = [prefix, next].concat();
    let mut buffered = Cursor::new(bytes.as_slice());
    let mut streaming = buffered.clone();
    let read = TransactionReader::new(&mut buffered)
        .read_transaction()
        .await;
    let streamed = stream(&mut streaming, MAX_PAYLOAD_SIZE).await;
    if accepted {
        assert_eq!(read.expect("buffered").payload, [42, 42], "assembled bytes");
        assert_eq!(streamed.expect("streaming"), [42, 42], "streamed bytes");
    } else {
        assert!(
            read.is_err() && streamed.is_err(),
            "both readers must refuse"
        );
        let end = (2 * HEADER_LEN + 1) as u64;
        assert_eq!(
            buffered.position(),
            end,
            "buffered reader consumed refused body"
        );
        assert_eq!(
            streaming.position(),
            end,
            "streaming reader consumed refused body"
        );
    }
}

#[tokio::test]
async fn configured_limits_apply_before_the_body() {
    let bytes = frame(2, 2, 1);
    let mut input = Cursor::new(bytes.as_slice());
    let result = TransactionReader::new(&mut input)
        .with_max_payload(1)
        .read_transaction()
        .await;
    assert!(
        matches!(result, Err(TransactionError::PayloadTooLarge)),
        "buffered limit"
    );
    assert_eq!(input.position(), HEADER_LEN as u64, "buffered body read");
    input.set_position(0);
    assert!(
        matches!(
            stream(&mut input, 1).await,
            Err(TransactionError::PayloadTooLarge)
        ),
        "streaming limit"
    );
    assert_eq!(input.position(), HEADER_LEN as u64, "streamed body read");
    let mut reader = TransactionStreamReader::new(Cursor::new(frame(1_048_577, 1, 1)))
        .with_max_total(MAX_PAYLOAD_SIZE + 1);
    let mut tx = reader.start_transaction().await.expect("custom total");
    assert_eq!(
        tx.next_fragment()
            .await
            .expect("fragment")
            .expect("first")
            .payload,
        [42],
        "larger streaming total"
    );
}
