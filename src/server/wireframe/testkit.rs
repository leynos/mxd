//! Exercise the server codec, assembly state and byte budgets on Wireframe 0.3.0.

use std::{num::NonZeroUsize, sync::Arc, time::Duration};

use anyhow::{Context, Result, ensure};
use bytes::BytesMut;
use rstest::rstest;
use tokio_util::codec::Decoder;
use wireframe::{
    app::{Envelope, Packet},
    codec::FrameCodec,
    correlation::CorrelatableFrame,
    message::Message,
    message_assembler::{
        CorrelationId,
        EnvelopeId,
        EnvelopeRouting,
        FirstFrameInput,
        FrameHeader as Part,
        MessageAssembler,
        MessageAssemblyState,
    },
    testkit::{
        MessageAssemblyErrorExpectation,
        MessageAssemblySnapshot,
        SlowIoConfig,
        SlowIoPacing,
        assert_message_assembly_buffered_count,
        assert_message_assembly_completed,
        assert_message_assembly_error,
        assert_message_assembly_incomplete,
        assert_message_assembly_total_buffered_bytes,
        drive_with_partial_codec_frames,
        drive_with_slow_codec_frames,
    },
};

use super::{
    HotlineApp,
    HotlineFrameCodec,
    HotlineMessageAssembler,
    budgets::explicit_memory_budgets,
};
use crate::{
    transaction::{
        FrameHeader,
        HEADER_LEN,
        IO_TIMEOUT,
        MAX_FRAME_DATA,
        MAX_PAYLOAD_SIZE,
        Transaction,
    },
    wireframe::{
        message_assembly::{first_frame_payload, message_key_for},
        route_ids::route_id_for,
        test_helpers::fragmented_transaction_bytes,
    },
};

fn request(len: usize) -> Result<Transaction> {
    let size = u32::try_from(len)?;
    Ok(Transaction {
        header: FrameHeader {
            flags: 0,
            is_reply: 0,
            ty: 200,
            id: 44,
            error: 0,
            total_size: size,
            data_size: size,
        },
        payload: vec![42; len],
    })
}

#[rstest]
#[case::split(17, false)]
#[case::coalesced(65_536, false)]
#[case::paced(4096, true)]
#[tokio::test]
async fn route_fragmented_request(#[case] width: usize, #[case] paced: bool) -> Result<()> {
    let tx = request(MAX_FRAME_DATA + 1)?;
    let route = route_id_for(tx.header.ty);
    let envelope = Envelope::new(route, Some(44), tx.to_bytes());
    let (sender, mut receiver) = tokio::sync::mpsc::channel(2);
    let app = HotlineApp::default()
        .fragmentation(None)
        .memory_budgets(explicit_memory_budgets())
        .with_message_assembler(HotlineMessageAssembler::new())
        .route(
            route,
            Arc::new(move |packet: &Envelope| {
                let _ = sender.try_send((
                    packet.id(),
                    packet.correlation_id(),
                    packet.payload_bytes().to_vec(),
                ));
                Box::pin(async {})
            }),
        )
        .map_err(|error| anyhow::anyhow!("register test route: {error}"))?;
    let codec = HotlineFrameCodec::new();
    let size = NonZeroUsize::new(width).context("zero chunk width")?;
    let messages = vec![envelope.to_bytes()?];
    if paced {
        let pacing = SlowIoPacing::new(size, Duration::from_millis(1));
        let config = SlowIoConfig::new().with_writer_pacing(pacing);
        drive_with_slow_codec_frames(app, &codec, messages, config).await?;
    } else {
        drive_with_partial_codec_frames(app, &codec, messages, size).await?;
    }
    let (id, correlation, bytes) = receiver.try_recv()?;
    ensure!(
        id == route && correlation == Some(44),
        "lost routing metadata"
    );
    ensure!(bytes == tx.to_bytes(), "logical transaction changed");
    ensure!(receiver.try_recv().is_err(), "unexpected second dispatch");
    Ok(())
}

fn assembly_state() -> Result<MessageAssemblyState> {
    let budgets = explicit_memory_budgets();
    let max = NonZeroUsize::new(budgets.bytes_per_message().as_usize()).context("empty budget")?;
    Ok(MessageAssemblyState::with_budgets(
        max,
        IO_TIMEOUT,
        NonZeroUsize::new(budgets.bytes_per_connection().as_usize()),
        NonZeroUsize::new(budgets.bytes_in_flight().as_usize()),
    ))
}

fn routing() -> EnvelopeRouting {
    EnvelopeRouting {
        envelope_id: EnvelopeId(route_id_for(200)),
        correlation_id: Some(CorrelationId(44)),
    }
}

fn check_completed(snapshot: MessageAssemblySnapshot<'_>, tx: &Transaction) -> Result<()> {
    assert_message_assembly_completed(snapshot, &tx.payload)?;
    let message = snapshot.last_completed().context("missing message")?;
    ensure!(message.routing() == routing(), "assembly lost correlation");
    ensure!(
        [message.metadata(), message.body()].concat() == tx.to_bytes(),
        "incorrect logical bytes"
    );
    assert_message_assembly_buffered_count(snapshot, 0)?;
    assert_message_assembly_total_buffered_bytes(snapshot, 0)?;
    Ok(())
}

fn check_assembly_step(
    state: &mut MessageAssemblyState,
    frame: &[u8],
    tx: &Transaction,
    incomplete_index: Option<usize>,
) -> Result<()> {
    let (packet, _) = Envelope::from_bytes(frame)?;
    ensure!(
        packet.correlation_id() == Some(44) && packet.id() == route_id_for(200),
        "wrong envelope"
    );
    let payload = packet.payload_bytes();
    let parsed = HotlineMessageAssembler::new().parse_frame_header(payload)?;
    let data = payload.get(parsed.header_len()..).context("missing data")?;
    let result = match parsed.header() {
        Part::First(header) => {
            let (meta, body) = data
                .split_at_checked(HEADER_LEN)
                .context("missing metadata")?;
            state.accept_first_frame(FirstFrameInput::new(
                header,
                routing(),
                meta.to_vec(),
                body,
            )?)
        }
        Part::Continuation(header) => state.accept_continuation_frame(header, data),
    };
    let snapshot = MessageAssemblySnapshot::new(
        Some(&result),
        &[],
        &[],
        state.buffered_count(),
        state.total_buffered_bytes(),
    );
    if let Some(index) = incomplete_index {
        assert_message_assembly_incomplete(snapshot)?;
        assert_message_assembly_buffered_count(snapshot, 1)?;
        assert_message_assembly_total_buffered_bytes(
            snapshot,
            HEADER_LEN + index * MAX_FRAME_DATA,
        )?;
    } else {
        check_completed(snapshot, tx)?;
    }
    Ok(())
}

#[test]
fn exact_budget_tracks_only_retained_bytes() -> Result<()> {
    let tx = request(MAX_PAYLOAD_SIZE)?;
    let mut state = assembly_state()?;
    let mut decoder = HotlineFrameCodec::new().decoder();
    let frames = fragmented_transaction_bytes(&tx.header, &tx.payload, MAX_FRAME_DATA)?;
    let mut input = BytesMut::from(frames.concat().as_slice());
    for index in 1..=frames.len() {
        let frame = decoder
            .decode(&mut input)?
            .context("missing physical frame")?;
        let incomplete = (index < frames.len()).then_some(index);
        check_assembly_step(&mut state, &frame, &tx, incomplete)?;
    }
    ensure!(input.is_empty() && !frames.is_empty(), "frame consumption");
    Ok(())
}

#[test]
fn over_budget_refused_independently_at_each_boundary() -> Result<()> {
    let mut header = request(MAX_PAYLOAD_SIZE + 1)?.header;
    header.data_size = 1;
    let mut raw = [0; HEADER_LEN];
    header.write_bytes(&mut raw);
    let mut input = BytesMut::from(raw.as_slice());
    input.extend_from_slice(b"x");
    let result = HotlineFrameCodec::new().decoder().decode(&mut input);
    ensure!(
        matches!(result,Err(error) if error.kind()==std::io::ErrorKind::InvalidData),
        "codec accepted excess"
    );
    let key = message_key_for(&header);
    let payload = first_frame_payload(key, &header, b"x")?;
    let parsed = HotlineMessageAssembler::new().parse_frame_header(&payload)?;
    let Part::First(first) = parsed.header() else {
        anyhow::bail!("missing first header")
    };
    let data = payload.get(parsed.header_len()..).context("missing data")?;
    let (meta, body) = data
        .split_at_checked(HEADER_LEN)
        .context("missing metadata")?;
    let mut state = assembly_state()?;
    let outcome =
        state.accept_first_frame(FirstFrameInput::new(first, routing(), meta.to_vec(), body)?);
    let snapshot = MessageAssemblySnapshot::new(
        Some(&outcome),
        &[],
        &[],
        state.buffered_count(),
        state.total_buffered_bytes(),
    );
    assert_message_assembly_error(
        snapshot,
        MessageAssemblyErrorExpectation::MessageTooLarge { key },
    )?;
    assert_message_assembly_buffered_count(snapshot, 0)?;
    assert_message_assembly_total_buffered_bytes(snapshot, 0)?;
    Ok(())
}
