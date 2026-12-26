//! T019 — framing (contracts/protocol.md §3, messages.md §Ordering).
//!
//! A frame exceeding the cap is rejected loudly; control frames arrive in the order they were sent.

use bytes::BytesMut;
use futures_util::{SinkExt, StreamExt};
use micold_core::platform::protocol::codec::{ClientCodec, DaemonCodec, Frame};
use micold_core::platform::protocol::envelope::MAX_FRAME_LENGTH;
use micold_core::platform::protocol::messages::{ClientMsg, DaemonMsg};
use micold_core::sessions::session::SessionId;
use tokio_util::codec::{Decoder, Encoder, Framed};
use uuid::Uuid;

#[tokio::test]
async fn control_frames_arrive_in_the_order_they_were_sent() {
    let (daemon_io, client_io) = tokio::io::duplex(64 * 1024);
    let mut daemon = Framed::new(daemon_io, DaemonCodec::new());
    let mut client = Framed::new(client_io, ClientCodec::new());
    for nonce in 1..=3 {
        let pong = Frame::Control(DaemonMsg::Pong { nonce });
        daemon.send(pong).await.unwrap();
    }
    for nonce in 1..=3 {
        assert_eq!(
            client.next().await.unwrap().unwrap(),
            Frame::Control(DaemonMsg::Pong { nonce })
        );
    }
}

#[test]
fn a_frame_exceeding_the_cap_is_rejected_on_encode() {
    // A control message whose serialized body exceeds MAX_FRAME_LENGTH must fail loudly, not
    // silently truncate (protocol.md §3, Settled Decision 8).
    let mut codec = ClientCodec::new();
    let huge = ClientMsg::SessionInput {
        process: None,
        session: SessionId::from_uuid(Uuid::from_u128(0xabcd)),
        serial: 0,
        bytes: vec![0u8; MAX_FRAME_LENGTH + 1],
    };
    let mut dst = BytesMut::new();
    let err = codec.encode(Frame::Control(huge), &mut dst);
    assert!(err.is_err(), "an over-cap frame must be rejected on encode");
}

#[test]
fn a_length_prefix_claiming_more_than_the_cap_is_rejected_on_decode() {
    // Craft a length prefix well over the cap; the decoder must reject rather than allocate.
    let mut codec = DaemonCodec::new();
    let mut src = BytesMut::new();
    let bogus_len = (MAX_FRAME_LENGTH as u32) + 1;
    src.extend_from_slice(&bogus_len.to_le_bytes());
    src.extend_from_slice(&[0u8; 16]); // a little payload; decoder should error before waiting
    let result = codec.decode(&mut src);
    assert!(
        result.is_err(),
        "a length prefix over the cap must be rejected, not honoured"
    );
}
