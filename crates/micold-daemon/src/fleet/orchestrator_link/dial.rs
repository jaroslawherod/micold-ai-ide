//! One dial attempt (contracts/dial.md, steps 2 to 5), over any stream: the preamble, the verdict,
//! `Hello`/`Welcome`, then the steady state. Every failure is an `io::Error` the task turns into
//! a retry; nothing here panics on a partial or hostile frame.

use std::collections::HashMap;
use std::io;
use std::sync::Arc;

use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use micold_core::fleet::announce::CertFrame;
use micold_core::fleet::announce::{
    encode_announcement, LinkAnnouncement, LinkVerdict, RefuseReason, MAX_PREAMBLE_FRAME,
};
use micold_core::fleet::connect::{hello_message, Credentials};
use micold_core::fleet::dial::jittered;
use micold_core::fleet::resume::{BacklogBound, ConnResume, ACK_EVERY, ACK_INTERVAL};
use micold_core::platform::protocol::codec::{raw_frame_codec, ClientCodec, Frame};
use micold_core::platform::protocol::keepalive::{CHECK_INTERVAL, LIVENESS_DEADLINE};
use micold_core::platform::protocol::messages::{ClientMsg, DaemonMsg};
use micold_core::platform::protocol::routing::{
    control_body, control_payload, decode_routed_payload, ConnectionId, RoutedBody,
};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;
use tokio::time::{timeout, Instant};
use tokio_util::codec::{Framed, LengthDelimitedCodec};

use super::renew::LinkCert;
use super::virtual_conn::VirtualConn;
use crate::platform::server::daemon_build;
use crate::platform::state::DaemonState;

/// How a dial attempt that reached the orchestrator ended before the steady state.
pub enum Handshake<S> {
    /// `Welcome` was read: the link is up.
    Linked(Framed<S, ClientCodec>),
    /// The orchestrator refused the announcement.
    Refused {
        /// Why.
        reason: RefuseReason,
        /// The orchestrator's sentence.
        message: String,
    },
    /// The orchestrator accepted the announcement and refused `Hello`.
    HelloRefused(String),
}

fn preamble_codec() -> LengthDelimitedCodec {
    LengthDelimitedCodec::builder()
        .length_field_type::<u32>()
        .little_endian()
        .max_frame_length(MAX_PREAMBLE_FRAME)
        .new_codec()
}

fn invalid(why: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.to_string())
}

fn timed_out(what: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        format!("{what} not within {LIVENESS_DEADLINE:?}"),
    )
}

/// Announce, read the verdict, send `Hello`, read the answer. Each step has the liveness deadline.
pub async fn attempt<S>(stream: S, announcement: &LinkAnnouncement) -> io::Result<Handshake<S>>
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    attempt_with(stream, announcement, None).await
}

/// [`attempt`], answering the orchestrator's certificate challenge with `cert` (#1729 R12). A
/// challenge from an orchestrator of another CA than the pinned one ends the attempt (FR-017).
pub async fn attempt_with<S>(
    stream: S,
    announcement: &LinkAnnouncement,
    cert: Option<&LinkCert>,
) -> io::Result<Handshake<S>>
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    attempt_on(stream, announcement, cert, false).await
}

/// [`attempt_with`]; over TLS (`tls`, #1730) the certificate was already proven to an
/// orchestrator of the pinned CA in the TLS handshake, so an orchestrator without enrollment may
/// accept it unchallenged.
pub async fn attempt_on<S>(
    stream: S,
    announcement: &LinkAnnouncement,
    cert: Option<&LinkCert>,
    tls: bool,
) -> io::Result<Handshake<S>>
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    attempt_peer(stream, announcement, cert, tls)
        .await
        .map(|(handshake, _)| handshake)
}

/// [`attempt_on`], also saying whether the orchestrator's verdict listed `mcp-peer/1` (#1727).
pub async fn attempt_peer<S>(
    stream: S,
    announcement: &LinkAnnouncement,
    cert: Option<&LinkCert>,
    tls: bool,
) -> io::Result<(Handshake<S>, bool)>
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    attempt_caps(stream, announcement, cert, tls)
        .await
        .map(|(handshake, listed)| {
            (
                handshake,
                listed.contains(micold_core::coordination::work_order::CAP_MCP_PEER),
            )
        })
}

/// [`attempt_on`], also giving the capabilities the orchestrator's verdict listed (#2452): empty
/// for a refusal.
pub async fn attempt_caps<S>(
    stream: S,
    announcement: &LinkAnnouncement,
    cert: Option<&LinkCert>,
    tls: bool,
) -> io::Result<(Handshake<S>, std::collections::BTreeSet<String>)>
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    let mut framed = Framed::new(stream, preamble_codec());
    let body = Bytes::from(encode_announcement(announcement));
    timeout(LIVENESS_DEADLINE, framed.send(body))
        .await
        .map_err(|_| timed_out("the announcement was not written"))??;
    let mut frame = timeout(LIVENESS_DEADLINE, framed.next())
        .await
        .map_err(|_| timed_out("no verdict"))?
        .ok_or_else(|| io::Error::from(io::ErrorKind::UnexpectedEof))??;
    let challenged = matches!(
        serde_json::from_slice(&frame),
        Ok(CertFrame::CertChallenge(_))
    );
    if let Ok(CertFrame::CertChallenge(challenge)) = serde_json::from_slice(&frame) {
        let cert = cert.ok_or_else(|| invalid("a certificate challenge, and no certificate"))?;
        let proof =
            serde_json::to_vec(&CertFrame::CertProof(cert.proof(&challenge)?)).map_err(invalid)?;
        timeout(LIVENESS_DEADLINE, framed.send(Bytes::from(proof)))
            .await
            .map_err(|_| timed_out("the certificate proof was not written"))??;
        frame = timeout(LIVENESS_DEADLINE, framed.next())
            .await
            .map_err(|_| timed_out("no verdict"))?
            .ok_or_else(|| io::Error::from(io::ErrorKind::UnexpectedEof))??;
    }
    let listed = match serde_json::from_slice::<LinkVerdict>(&frame).map_err(invalid)? {
        LinkVerdict::Accepted { capabilities } if challenged || tls || cert.is_none() => {
            capabilities.into_iter().collect()
        }
        // An orchestrator of the pinned CA always challenges a certificate (FR-017).
        LinkVerdict::Accepted { .. } => {
            return Err(invalid(
                "the orchestrator did not challenge the certificate",
            ))
        }
        // A refusal needs no challenge: a version mismatch is answered before any.
        LinkVerdict::Refused {
            reason, message, ..
        } => {
            return Ok((
                Handshake::Refused { reason, message },
                std::collections::BTreeSet::new(),
            ))
        }
    };

    // From here the frames are the wire protocol's.
    let mut framed = framed.map_codec(|_| ClientCodec::new());
    let hello = hello_message(&daemon_build(), &Credentials::default());
    timeout(LIVENESS_DEADLINE, framed.send(Frame::Control(hello)))
        .await
        .map_err(|_| timed_out("Hello was not written"))?
        .map_err(io::Error::from)?;
    let answer = timeout(LIVENESS_DEADLINE, framed.next())
        .await
        .map_err(|_| timed_out("no Welcome"))?
        .ok_or_else(|| io::Error::from(io::ErrorKind::UnexpectedEof))?
        .map_err(io::Error::from)?;
    match answer {
        Frame::Control(DaemonMsg::Welcome { .. }) => Ok((Handshake::Linked(framed), listed)),
        Frame::Control(DaemonMsg::Refused { reason }) => Ok((
            Handshake::HelloRefused(format!("{reason:?}")),
            std::collections::BTreeSet::new(),
        )),
        other => Err(invalid(format!(
            "expected Welcome or Refused, got {other:?}"
        ))),
    }
}

/// How many frames from virtual connections may wait for the link's writer.
const OUTBOUND_QUEUE: usize = 256;

/// The virtual connections of a link, by conn. They outlive a lost link (#1730): the link task
/// keeps them parked for the next link to resume.
pub type Conns = HashMap<u64, VirtualConn>;

/// The steady state: answer each `LinkPing` with a `LinkPong` of its nonce; any frame resets the
/// deadline, and one the loop reaches more than [`CHECK_INTERVAL`] late starts over, so a stall of
/// this process is not read as the orchestrator's silence. Routed frames (#1726) are the orchestrator's clients: each `conn` is a virtual client
/// connection served by `state` ([`super::virtual_conn`]); with no `state` they are ignored.
/// Returns when the link ends: the end of the stream is `Ok`, silence past the deadline or a
/// transport error is an `Err`. Either way the link is lost; its conns stay in `conns`, parked
/// (#1730): the orchestrator's `LinkResume` on the next link attaches those it still holds and
/// closes the rest. Inbound frames are acknowledged with `LinkAck` every [`ACK_INTERVAL`] or
/// [`ACK_EVERY`] frames; the orchestrator's acknowledgements trim the conns' backlogs.
///
/// Reading and writing are separate tasks: a loop that wrote while the orchestrator wrote back
/// would stop reading, and two full socket buffers would hold both sides for ever.
pub async fn steady<S>(
    framed: Framed<S, ClientCodec>,
    state: Option<Arc<DaemonState>>,
    conns: &mut Conns,
    bound: BacklogBound,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    steady_link(framed, state, conns, bound, None).await
}

/// [`steady`], renewing `cert` over the link when it is due (#1729 FR-011): a `RenewRequest` with
/// a fresh key's CSR two thirds into the lifetime; a refused or unanswered one is retried after a
/// backoff that doubles up to five minutes. A renewal never ends the link.
pub async fn steady_with<S>(
    framed: Framed<S, ClientCodec>,
    state: Option<Arc<DaemonState>>,
    cert: Option<Arc<LinkCert>>,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    steady_link(
        framed,
        state,
        &mut Conns::new(),
        BacklogBound::default(),
        cert,
    )
    .await
}

/// [`steady`] and [`steady_with`] in one: resumable conns (#1730) and renewal of `cert` (#1729).
pub async fn steady_link<S>(
    framed: Framed<S, ClientCodec>,
    state: Option<Arc<DaemonState>>,
    conns: &mut Conns,
    bound: BacklogBound,
    cert: Option<Arc<LinkCert>>,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    steady_peer(framed, state, conns, bound, cert, None, Pushes::default()).await
}

/// What a daemon pushes to its orchestrator on one link, as the verdict allowed: `None` for what
/// the orchestrator did not list (#2452, #2460 M4).
#[derive(Debug, Clone, Copy, Default)]
pub struct Pushes {
    /// Its facts, on this timing, when the verdict listed `daemon-facts/1`.
    pub facts: Option<super::facts::FactsTiming>,
    /// Its areas' backups, on this timing, when it listed `coordinator-area-backup/1`.
    pub backup: Option<super::area_backup::BackupTiming>,
    /// Its token use, when it listed `token-use/1` (#3141).
    pub token_use: bool,
    /// The steps of its tasks, when it listed `task-steps/1` (#3061).
    pub task_steps: bool,
}

/// [`steady_link`], with a peer gateway for daemon `peer` installed in the state for as long as
/// the link stands (#1727, FR-009): `None` when the orchestrator did not list `mcp-peer/1`.
pub async fn steady_peer<S>(
    framed: Framed<S, ClientCodec>,
    state: Option<Arc<DaemonState>>,
    conns: &mut Conns,
    bound: BacklogBound,
    cert: Option<Arc<LinkCert>>,
    peer: Option<micold_core::platform::protocol::routing::WireDaemonId>,
    pushes: Pushes,
) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    // Raw frames: routed ones are relayed as bytes, never decoded as messages.
    let (sink, mut stream) = framed.map_codec(|_| raw_frame_codec()).split();
    let (out_tx, out_rx) = mpsc::channel::<Bytes>(OUTBOUND_QUEUE);
    let (backup_tx, backup_rx) = mpsc::channel::<Bytes>(1);
    let mut writing = AbortOnDrop(tokio::spawn(write_out(sink, out_rx, backup_rx)));
    let gateway = match (&state, peer) {
        (Some(state), Some(own)) => {
            let gateway = crate::platform::mcp::peer::LinkGateway::new(own, out_tx.clone());
            state.set_peer_gateway(Some(gateway.clone()));
            Some(gateway)
        }
        _ => None,
    };
    let _cleared = ClearGateway(state.clone().zip(gateway.clone()));
    // Only when the verdict listed `daemon-facts/1`: an older orchestrator cannot decode the frame.
    let Pushes {
        facts,
        backup,
        token_use,
        task_steps,
    } = pushes;
    let mut reporter = facts
        .zip(state.clone())
        .map(|(timing, state)| super::facts::Reporter::new(timing, state));
    // Only when the verdict listed `token-use/1` (#3141): the batches go on the backup queue too,
    // so every other frame goes before them.
    let outbox = state
        .as_ref()
        .filter(|_| token_use)
        .and_then(|state| state.token_use())
        .map(|token_use| Arc::clone(token_use.outbox()));
    let (answers, answered) = mpsc::unbounded_channel();
    let _token_use = outbox.map(|outbox| {
        AbortOnDrop(tokio::spawn(super::token_use::send(
            outbox,
            answered,
            backup_tx.clone(),
            control_frame,
        )))
    });
    // Only when the verdict listed `task-steps/1` (#3061).
    let _task_steps = state.clone().filter(|_| task_steps).map(|state| {
        let out = out_tx.clone();
        AbortOnDrop(tokio::spawn(super::task_steps::send(
            state,
            out,
            control_frame,
        )))
    });
    // Only when the verdict listed `coordinator-area-backup/1` (#2460 M4): the areas' bundles go
    // in parts on their own queue, written only when no other frame waits, until the link ends.
    let _backup = backup.zip(state.clone()).map(|(timing, state)| {
        AbortOnDrop(tokio::spawn(super::area_backup::send(
            state,
            timing,
            backup_tx,
            control_frame,
        )))
    });
    let mut deadline = Instant::now() + LIVENESS_DEADLINE;
    // The key of the renewal in flight, and when to try (again).
    let mut pending: Option<rcgen::KeyPair> = None;
    let mut renew_at = cert
        .as_ref()
        .map_or(Instant::now(), |cert| at_unix(cert.renewal_due()));
    let mut acks = tokio::time::interval(ACK_INTERVAL);
    acks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut unacked = 0_u64;
    let result = loop {
        tokio::select! {
            frame = stream.next() => match frame {
                None => break Ok(()),
                Some(Err(e)) => break Err(e),
                Some(Ok(payload)) => {
                    deadline = Instant::now() + LIVENESS_DEADLINE;
                    // Any frame from the orchestrator renews the leases of the tokens it handed
                    // over (#2126 M5b, D6): with the link down they run out.
                    if let Some(state) = &state {
                        state.task_tokens().renew();
                    }
                    match link_control(&payload) {
                        Err(e) => break Err(e),
                        Ok(Some(DaemonMsg::LinkPing { nonce })) => {
                            // A full queue drops the pong: the frames filling it are proof of life.
                            let _ = out_tx.try_send(control_frame(&ClientMsg::LinkPong { nonce }));
                        }
                        Ok(Some(DaemonMsg::RenewReply { certificate_pem, .. })) => {
                            if let (Some(cert), Some(key)) = (&cert, pending.take()) {
                                renew_at = renewed(cert, &key, Ok(certificate_pem));
                            }
                        }
                        Ok(Some(DaemonMsg::RenewRefused { error })) => {
                            if let (Some(cert), Some(key)) = (&cert, pending.take()) {
                                renew_at = renewed(cert, &key, Err(error));
                            }
                        }
                        Ok(Some(DaemonMsg::LinkAck { conn, seq })) => {
                            if let Some(c) = conns.get(&conn.0) {
                                c.acked(seq);
                            }
                        }
                        Ok(Some(DaemonMsg::TokenUseStored { n, stored })) => {
                            // Nothing waits for it on a link that sends none.
                            let _ = answers.send((n, stored));
                        }
                        Ok(Some(DaemonMsg::LinkResume { conns: held })) => resume(conns, &held, &out_tx),
                        Ok(Some(DaemonMsg::PeerAnswer { req, result })) => {
                            if let Some(gateway) = &gateway {
                                gateway.answered(req, result);
                            }
                        }
                        Ok(Some(DaemonMsg::CoordinatorAnswer { req, result })) => {
                            if let Some(gateway) = &gateway {
                                gateway.coordinator_answered(req, result);
                            }
                        }
                        Ok(Some(_)) => {}
                        Ok(None) => {
                            if let Some(state) = &state {
                                route_inbound(state, conns, &out_tx, &payload, bound).await;
                                unacked += 1;
                                if unacked >= ACK_EVERY {
                                    unacked = 0;
                                    send_acks(conns, &out_tx);
                                }
                            }
                        }
                    }
                }
            },
            () = async {
                match reporter.as_mut() {
                    Some(reporter) => reporter.tick().await,
                    None => std::future::pending().await,
                }
            } => {
                if let Some(reporter) = reporter.as_mut() {
                    if let Some(facts) = reporter.due() {
                        // A full queue drops this one and leaves it due: the next tick retries.
                        if out_tx
                            .try_send(control_frame(&ClientMsg::DaemonFacts { facts: facts.clone() }))
                            .is_ok()
                        {
                            reporter.sent(&facts);
                        }
                    }
                }
            }
            _ = acks.tick() => {
                unacked = 0;
                send_acks(conns, &out_tx);
            }
            written = &mut writing.0 => {
                break match written {
                    Ok(result) => result,
                    Err(e) => Err(io::Error::other(e)),
                };
            }
            () = tokio::time::sleep_until(renew_at), if cert.is_some() => {
                let Some(cert) = &cert else { continue };
                // An unanswered request is dropped (its reply, if late, finds no key and is
                // ignored) and counts as a failed attempt: only now does the backoff advance.
                if pending.take().is_some() {
                    cert.next_backoff();
                }
                // A reply is waited for at least twice the liveness deadline before the request
                // is sent again, so a slow renewal is never answered against the wrong key.
                renew_at = Instant::now()
                    + jittered(cert.peek_backoff(), super::jitter_unit())
                        .max(2 * LIVENESS_DEADLINE);
                match LinkCert::new_request() {
                    Ok((key, csr_pem)) => {
                        let request = control_payload(&ClientMsg::RenewRequest { csr_pem });
                        if let Ok(request) = request {
                            if out_tx.try_send(Bytes::from(request)).is_ok() {
                                pending = Some(key);
                            }
                        }
                    }
                    Err(e) => tracing::warn!(error = %e, "certificate renewal request not built"),
                }
            }
            () = tokio::time::sleep_until(deadline) => {
                if Instant::now() < deadline + CHECK_INTERVAL {
                    break Err(timed_out("no frame"));
                }
                // Fired late: this process was not running (or not reading), so it watched no
                // silence, and the orchestrator gets one more deadline to be heard (#3383).
                deadline = Instant::now() + LIVENESS_DEADLINE;
            }
        }
    };
    result
}

/// Clears the state's peer gateway when the link ends, and ends the calls waiting on it.
struct ClearGateway(
    Option<(
        Arc<DaemonState>,
        Arc<crate::platform::mcp::peer::LinkGateway>,
    )>,
);

impl Drop for ClearGateway {
    fn drop(&mut self) {
        if let Some((state, gateway)) = &self.0 {
            state.set_peer_gateway(None);
            gateway.link_ended();
        }
    }
}

/// Attach each parked conn the orchestrator still holds to this link, replaying after its
/// `last_seq`; close the others (the orchestrator restarted, or ended them).
fn resume(conns: &mut Conns, held: &[ConnResume], out_tx: &mpsc::Sender<Bytes>) {
    let held: HashMap<u64, u64> = held.iter().map(|c| (c.conn.0, c.last_seq)).collect();
    conns.retain(|conn, c| match held.get(conn) {
        Some(last_seq) => {
            c.attach(out_tx.clone(), *last_seq);
            true
        }
        None => false,
    });
}

/// Acknowledge every conn's inbound frames received since its last acknowledgement. A full queue
/// leaves the rest owed: the next round sends them.
fn send_acks(conns: &mut Conns, out_tx: &mpsc::Sender<Bytes>) {
    for (conn, c) in conns.iter_mut() {
        if let Some(seq) = c.pending_ack() {
            let ack = ClientMsg::LinkAck {
                conn: ConnectionId(*conn),
                seq,
            };
            if out_tx.try_send(control_frame(&ack)).is_err() {
                return;
            }
            c.ack_sent(seq);
        }
    }
}

/// Aborts its task when dropped, including when the future owning it is cancelled (the link task
/// is aborted when it is stopped).
struct AbortOnDrop<T>(tokio::task::JoinHandle<T>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Take a renewal's answer; when to renew next: at the new certificate's due time, or after the
/// backoff when it was refused or did not check out.
fn renewed(cert: &LinkCert, key: &rcgen::KeyPair, answer: Result<String, String>) -> Instant {
    let taken = answer.and_then(|pem| cert.accept(key, &pem).map_err(|e| e.to_string()));
    match taken {
        Ok(()) => {
            tracing::info!(
                not_after = cert.not_after(),
                "orchestrator link certificate renewed"
            );
            at_unix(cert.renewal_due())
        }
        Err(why) => {
            let wait = jittered(cert.next_backoff(), super::jitter_unit());
            tracing::warn!(why, ?wait, "orchestrator link certificate not renewed");
            Instant::now() + wait
        }
    }
}

/// The instant of the Unix time `secs` (now when it has passed).
fn at_unix(secs: u64) -> Instant {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    Instant::now() + std::time::Duration::from_secs(secs.saturating_sub(now))
}

/// The link-level message `payload` carries, when it is a plain control frame; `None` for a
/// routed frame. A control frame that is not a daemon message is an error, as the typed codec
/// made it.
fn link_control(payload: &[u8]) -> io::Result<Option<DaemonMsg>> {
    let Some(body) = control_body(payload) else {
        return Ok(None);
    };
    serde_json::from_slice::<DaemonMsg>(body)
        .map(Some)
        .map_err(invalid)
}

fn control_frame(msg: &ClientMsg) -> Bytes {
    Bytes::from(control_payload(msg).expect("a link message encodes"))
}

/// Deliver one routed frame to its virtual connection, opening it on the first. A conn that has
/// ended is forgotten: the orchestrator is told by the empty frame its reader sends.
async fn route_inbound(
    state: &Arc<DaemonState>,
    conns: &mut Conns,
    out_tx: &mpsc::Sender<Bytes>,
    payload: &[u8],
    bound: BacklogBound,
) {
    let Ok(routed) = decode_routed_payload(payload) else {
        return;
    };
    let RoutedBody::Opaque(inner) = routed.body else {
        return;
    };
    let conn = routed.header.conn.0;
    if inner.is_empty() {
        conns.remove(&conn);
        return;
    }
    conns.retain(|_, c| !c.is_done());
    let virtual_conn = conns
        .entry(conn)
        .or_insert_with(|| VirtualConn::open(Arc::clone(state), conn, Some(out_tx.clone()), bound));
    if !virtual_conn
        .deliver(routed.header.seq.0, Bytes::copy_from_slice(inner))
        .await
    {
        // Gone: forget it. Its reader has told the orchestrator.
        conns.remove(&conn);
    }
}

/// The link's one writer: every frame of `out` in order, and a frame of `backup` (an area bundle's
/// part, #2460 M4) only when none of `out` waits, so a pong, an ack or a routed frame never waits
/// behind more than one part. Ends when `out` closes, or with the first frame not written in time.
async fn write_out<K>(
    mut sink: K,
    mut out: mpsc::Receiver<Bytes>,
    mut backup: mpsc::Receiver<Bytes>,
) -> io::Result<()>
where
    K: futures_util::Sink<Bytes, Error = io::Error> + Unpin,
{
    loop {
        let payload = tokio::select! {
            biased;
            next = out.recv() => match next {
                Some(payload) => payload,
                None => return Ok(()),
            },
            Some(part) = backup.recv() => part,
        };
        send_bounded(&mut sink, payload).await?;
    }
}

/// Send one frame, giving up after the deadline: a peer that stops reading must not stall the task.
async fn send_bounded<K>(sink: &mut K, payload: Bytes) -> io::Result<()>
where
    K: futures_util::Sink<Bytes, Error = io::Error> + Unpin,
{
    timeout(LIVENESS_DEADLINE, sink.send(payload))
        .await
        .map_err(|_| timed_out("a frame was not written"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Review A M4 F1: with frames waiting on the link's queue, an area bundle's part waits for
    /// them, so a pong never queues behind the parts of a large bundle.
    #[tokio::test]
    async fn a_backup_part_is_written_only_when_no_other_frame_waits() {
        let (out_tx, out_rx) = mpsc::channel(8);
        let (backup_tx, backup_rx) = mpsc::channel(1);
        let (written_tx, mut written) = mpsc::channel::<Bytes>(8);
        let sink = tokio_util::sync::PollSender::new(written_tx).sink_map_err(io::Error::other);
        backup_tx.send(Bytes::from_static(b"part")).await.unwrap();
        out_tx.send(Bytes::from_static(b"pong")).await.unwrap();
        out_tx.send(Bytes::from_static(b"ack")).await.unwrap();
        let writer = AbortOnDrop(tokio::spawn(write_out(sink, out_rx, backup_rx)));
        let mut got = Vec::new();
        for _ in 0..3 {
            got.push(written.recv().await.unwrap());
        }
        assert_eq!(got, [&b"pong"[..], b"ack", b"part"]);
        drop((out_tx, backup_tx, writer));
    }

    /// #3383: silence that passed while the daemon was not running says nothing about the
    /// orchestrator, so the link gets one more deadline; silence it watched still ends it.
    #[tokio::test(start_paused = true)]
    async fn a_daemon_that_was_stalled_gives_the_link_one_more_deadline() {
        let (near, _far) = tokio::io::duplex(1024);
        let framed = Framed::new(near, ClientCodec::new());
        let link = tokio::spawn(async move {
            steady(framed, None, &mut Conns::new(), BacklogBound::default()).await
        });
        tokio::time::sleep(Duration::from_millis(1)).await;
        // The clock jumps past the deadline, as after the process was not scheduled.
        tokio::time::advance(LIVENESS_DEADLINE + 2 * CHECK_INTERVAL).await;
        tokio::time::sleep(Duration::from_millis(1)).await;
        assert!(!link.is_finished(), "the link is dropped for a stall");

        let ended = timeout(LIVENESS_DEADLINE + CHECK_INTERVAL, link)
            .await
            .expect("an orchestrator that stays silent is dropped")
            .unwrap();
        assert_eq!(ended.unwrap_err().kind(), io::ErrorKind::TimedOut);
    }
}
