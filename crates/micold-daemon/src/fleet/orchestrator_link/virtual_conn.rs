//! A virtual client connection (#1726, research R1): one routed `conn` of the orchestrator link,
//! served by the daemon's own [`crate::platform::server::serve_connection`] over an in-memory duplex. What
//! the orchestrator sends for the conn is written to the duplex as the frames a socket client
//! would send; what the server writes is read back frame by frame and wrapped into opaque routed
//! frames for the link. Every behaviour a socket client has (handshake, takeover, streams) is the
//! one implementation.

use std::sync::Arc;

use bytes::Bytes;
use futures_util::StreamExt;
use micold_core::fleet::resume::{Accept, BacklogBound, ConnPosition, Receiver};
use micold_core::platform::protocol::codec::raw_frame_codec;
use micold_core::platform::protocol::envelope::{Encoding, EnvelopeHeader, Kind};
use micold_core::platform::protocol::messages::DaemonMsg;
use micold_core::platform::protocol::routing::{
    control_payload, encode_opaque_payload, message_req, ConnectionId, RoutedHeader, Sequence,
};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;
use tokio_util::codec::FramedRead;

use super::resend::{GapNotice, Gapped, Resender, Stamp};
use crate::platform::state::DaemonState;

/// How many inbound frames may wait for the server of one conn before the conn is ended.
const INBOUND_QUEUE: usize = 1024;

/// The in-memory pipe's buffer.
const DUPLEX_BYTES: usize = 64 * 1024;

/// The tag of the one answer that carries a `req` and is not final.
const NON_FINAL: &str = "OperationProgress";

/// The `req` an outbound control frame answers, if it is a final answer. Grid frames and every
/// message with no `req` give `None`.
pub fn answer_req(payload: &[u8]) -> Option<u64> {
    let (header, body) = EnvelopeHeader::parse(payload).ok()?;
    if header.kind != Kind::Control || header.encoding != Encoding::Json {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    if value.as_object()?.contains_key(NON_FINAL) {
        return None;
    }
    message_req(&value)
}

/// One virtual connection. Dropping it ends it: the server sees the client leave.
///
/// Its outbound frames are numbered and kept by a [`Resender`] (#1730 FR-007) until the
/// orchestrator acknowledges them, so a lost link parks the conn instead of ending it: the server
/// keeps running and writing, and a relink replays what the orchestrator lacks.
pub struct VirtualConn {
    inbound: mpsc::Sender<Bytes>,
    resender: Resender,
    /// The inbound direction's position: duplicates of a replay are dropped.
    receiver: Receiver,
    /// The last inbound seq acknowledged to the orchestrator.
    acked: u64,
}

impl VirtualConn {
    /// Start serving `conn`; frames it writes go to `outbound`, when attached, as opaque routed
    /// payloads, ending with one empty-inner payload when the conn ends. `bound` limits what is
    /// kept unacknowledged.
    pub fn open(
        state: Arc<DaemonState>,
        conn: u64,
        outbound: Option<mpsc::Sender<Bytes>>,
        bound: BacklogBound,
    ) -> Self {
        let (server_io, link_io) = tokio::io::duplex(DUPLEX_BYTES);
        let (read_half, mut write_half) = tokio::io::split(link_io);
        let (inbound, mut inbound_rx) = mpsc::channel::<Bytes>(INBOUND_QUEUE);
        let (frames_tx, frames_rx) = mpsc::channel::<Bytes>(INBOUND_QUEUE);

        // Not aborted when the conn ends: the server must see the pipe close and release the
        // client (attachments, presence) as it does for a socket that closes.
        tokio::spawn(async move {
            if let Err(e) = crate::platform::server::serve_connection_from(
                state,
                server_io,
                crate::platform::server::Origin::Link,
            )
            .await
            {
                tracing::debug!(conn, error = %e, "virtual connection ended with an error");
            }
        });
        // Inner frame payloads in, length-prefixed as a socket client would write them.
        // Ends when `inbound` is dropped with the conn, and then shuts the pipe down: never abort
        // this task, for the duplex closes only when the write half is shut down (the read half
        // lives on in the reader task) and the server would then never see the client leave.
        tokio::spawn(async move {
            while let Some(frame) = inbound_rx.recv().await {
                let len = u32::try_from(frame.len()).unwrap_or(u32::MAX).to_le_bytes();
                if write_half.write_all(&len).await.is_err()
                    || write_half.write_all(&frame).await.is_err()
                {
                    break;
                }
            }
            let _ = write_half.shutdown().await;
        });
        // Frames out, to the resender; an empty frame marks the end, and the resender is finished
        // once it has kept it.
        tokio::spawn(async move {
            let mut frames = FramedRead::new(read_half, raw_frame_codec());
            while let Some(Ok(frame)) = frames.next().await {
                if frames_tx.send(frame.freeze()).await.is_err() {
                    return;
                }
            }
            let _ = frames_tx.send(Bytes::new()).await;
        });
        let stamp: Stamp = Box::new(move |seq, frame: &Bytes| {
            let header = RoutedHeader {
                target: None,
                conn: ConnectionId(conn),
                seq: Sequence(seq),
                req: answer_req(frame),
            };
            Bytes::from(encode_opaque_payload(&header, frame))
        });
        let gap: GapNotice = Box::new(move |seq, lost| {
            let header = RoutedHeader {
                target: None,
                conn: ConnectionId(conn),
                seq: Sequence(seq),
                req: None,
            };
            let notice = DaemonMsg::StreamGap {
                frames: lost.frames,
                bytes: lost.bytes,
            };
            let inner = control_payload(&notice).ok()?;
            let notice = Bytes::from(encode_opaque_payload(&header, &inner));
            Some(Gapped::Notice(notice))
        });
        Self {
            inbound,
            resender: Resender::spawn(frames_rx, outbound, bound, stamp, gap),
            receiver: Receiver::default(),
            acked: 0,
        }
    }

    /// Hand the server one inner frame payload of inbound `seq`, waiting while its queue is full:
    /// the link stops reading until the server catches up, which is the back-pressure a socket
    /// gives a client. A frame already delivered (a replay's duplicate) is dropped. `false` when
    /// the conn ended: the caller drops it.
    pub async fn deliver(&mut self, seq: u64, frame: Bytes) -> bool {
        if self.receiver.accept(seq) == Accept::Duplicate {
            return true;
        }
        self.inbound.send(frame).await.is_ok()
    }

    /// Whether the server side has gone.
    pub fn is_closed(&self) -> bool {
        self.inbound.is_closed()
    }

    /// Whether the server has ended and the orchestrator has acknowledged everything up to its end
    /// frame: nothing is left to resume.
    pub fn is_done(&self) -> bool {
        let (oldest, next) = self.resender.position();
        self.resender.finished() && oldest == next
    }

    /// Resume on a new link whose orchestrator last received `last_seq`.
    pub fn attach(&self, sink: mpsc::Sender<Bytes>, last_seq: u64) {
        self.resender.attach(sink, last_seq);
    }

    /// The orchestrator has every outbound frame up to `seq`.
    pub fn acked(&self, seq: u64) {
        self.resender.ack(seq);
    }

    /// The inbound seq to acknowledge, when it moved since the last acknowledgement sent.
    pub fn pending_ack(&self) -> Option<u64> {
        let last = self.receiver.last_seq();
        (last > self.acked).then_some(last)
    }

    /// An acknowledgement of `seq` was sent.
    pub fn ack_sent(&mut self, seq: u64) {
        self.acked = self.acked.max(seq);
    }

    /// What the preamble announces of this conn.
    pub fn position(&self, conn: u64) -> ConnPosition {
        let (oldest_seq, next_seq) = self.resender.position();
        ConnPosition {
            conn: ConnectionId(conn),
            oldest_seq,
            next_seq,
            inbound_last: self.receiver.last_seq(),
            ended: self.resender.finished(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control(json: &str) -> Vec<u8> {
        let mut out = vec![0, 0, 0, 0];
        out.extend_from_slice(json.as_bytes());
        out
    }

    #[test]
    fn a_final_answer_names_its_request() {
        assert_eq!(
            answer_req(&control(r#"{"OperationOk":{"req":7,"result":"Ack"}}"#)),
            Some(7)
        );
        assert_eq!(
            answer_req(&control(r#"{"OperationError":{"req":3,"kind":"Busy"}}"#)),
            Some(3)
        );
    }

    #[test]
    fn progress_and_pushes_name_none() {
        assert_eq!(
            answer_req(&control(r#"{"OperationProgress":{"req":7,"stage":"x"}}"#)),
            None
        );
        assert_eq!(answer_req(&control(r#"{"Pong":{"nonce":7}}"#)), None);
        assert_eq!(answer_req(&control(r#""Goodbye""#)), None);
        // A grid frame is never decoded.
        assert_eq!(answer_req(&[0, 1, 0, 0, 1, 2, 3]), None);
    }
}
