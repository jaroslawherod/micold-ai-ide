//! A terminal stream on `/api/ws` (#2061, FR-012, contracts/terminal-ws.md): one socket's open
//! terminal, relayed from a conversation of the orchestrator's own with the owning daemon. The
//! daemon's `TerminalLog*` messages become `terminal_*` messages (base64, at most [`CHUNK`] bytes
//! each); typed input and resizes go the other way. Output the socket has not taken is held up to
//! [`UNSENT_CAP`] bytes; past it the held output is dropped for one `terminal_gap`, so a slow
//! socket never holds the daemon's link. When the relay itself falls behind the daemon and the hub
//! ends its conversation as `slow-consumer`, it opens another from the position it reached, so
//! what was dropped comes back as output or as a `terminal_gap`, never as silence (#2192).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use base64::Engine;
use micold_core::platform::client_api::messages::{ServerBody, ServerMessage};
use micold_core::platform::protocol::messages::{
    ClientMsg, DaemonMsg, RefusedRequest, SessionProcess, TerminalLogCursor,
};
use micold_core::sessions::session::SessionId;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use micold_core::platform::protocol::routing::MissingReason;

use crate::fleet::list::Conversation;

/// The most decoded bytes one `terminal_output` carries.
pub const CHUNK: usize = 64 * 1024;
/// The most output bytes held for a socket that has not taken them.
pub const UNSENT_CAP: usize = 1024 * 1024;
/// The most inputs and resizes held for a relay that has not passed them on. Past it the socket's
/// terminal is closed with `busy` rather than input queued without bound, or one input dropped from
/// the middle of what the process reads (M1b review A F3).
pub const CONTROL_QUEUE: usize = 256;

/// What a socket asks of an open terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Control {
    /// Bytes typed or pasted.
    Input(Vec<u8>),
    /// The client's terminal size.
    Resize {
        /// Columns.
        cols: u16,
        /// Rows.
        rows: u16,
    },
}

/// What became of a [`Control`] handed to a relay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    /// The relay took it.
    Taken,
    /// [`CONTROL_QUEUE`] are already waiting.
    Full,
    /// The relay is gone.
    Gone,
}

/// A socket's open terminal: its relay runs until this is dropped.
pub struct TerminalHandle {
    control: mpsc::Sender<Control>,
    ended: Arc<AtomicBool>,
    task: JoinHandle<()>,
}

impl TerminalHandle {
    /// A handle over a relay `task` that reads `control` and sets `ended`.
    pub fn new(
        control: mpsc::Sender<Control>,
        ended: Arc<AtomicBool>,
        task: JoinHandle<()>,
    ) -> Self {
        Self {
            control,
            ended,
            task,
        }
    }

    /// Whether the session's process ended, or its daemon's conversation failed (FR-007): input
    /// is refused then.
    pub fn is_ended(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }

    /// Wait until the relay has taken everything handed to it, so what it sent toward the daemon
    /// is counted against the link's bandwidth before the socket judges its next frame (#1742,
    /// FR-005). A moment at most: the relay sends without waiting.
    pub async fn drained(&self) {
        for _ in 0..100 {
            if self.control.capacity() == self.control.max_capacity() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
    }

    /// Hand `control` to the relay, without waiting: the socket's loop serves its other streams.
    pub fn send(&self, control: Control) -> Sent {
        match self.control.try_send(control) {
            Ok(()) => Sent::Taken,
            Err(mpsc::error::TrySendError::Full(_)) => Sent::Full,
            Err(mpsc::error::TrySendError::Closed(_)) => Sent::Gone,
        }
    }
}

impl Drop for TerminalHandle {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// The messages one terminal holds for its socket, output capped at [`UNSENT_CAP`] bytes.
#[derive(Debug)]
pub struct Outbox {
    session: String,
    queue: VecDeque<(ServerMessage, usize)>,
    unsent: usize,
}

impl Outbox {
    /// An empty outbox for `session`.
    pub fn new(session: impl Into<String>) -> Self {
        Self {
            session: session.into(),
            queue: VecDeque::new(),
            unsent: 0,
        }
    }

    /// Whether nothing is held.
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Output bytes held.
    pub fn unsent(&self) -> usize {
        self.unsent
    }

    /// The oldest held message.
    pub fn pop(&mut self) -> Option<ServerMessage> {
        let (message, bytes) = self.queue.pop_front()?;
        self.unsent -= bytes;
        Some(message)
    }

    /// Hold a message that carries no output (`terminal_reset`, `terminal_ended`).
    pub fn push(&mut self, body: ServerBody) {
        self.queue.push_back((ServerMessage { id: None, body }, 0));
    }

    /// Hold `terminal_gap {from, to}`.
    pub fn gap(&mut self, epoch: u64, from: u64, to: u64) {
        self.push(ServerBody::TerminalGap {
            session: self.session.clone(),
            epoch,
            from,
            to,
        });
    }

    /// Hold `bytes`, which start at `pos`, in chunks of [`CHUNK`]. Past [`UNSENT_CAP`] the held
    /// output of this epoch and `bytes` are dropped for one gap over what they covered.
    pub fn output(&mut self, epoch: u64, pos: u64, bytes: &[u8]) {
        if self.unsent + bytes.len() > UNSENT_CAP {
            let mut from = pos;
            while let Some((message, held)) = self.queue.back() {
                let start = match message.body {
                    ServerBody::TerminalOutput { pos, .. } => pos,
                    ServerBody::TerminalGap { from, .. } => from,
                    _ => break,
                };
                from = start;
                self.unsent -= held;
                self.queue.pop_back();
            }
            self.gap(epoch, from, pos + bytes.len() as u64);
            return;
        }
        let mut at = pos;
        for chunk in bytes.chunks(CHUNK) {
            let body = ServerBody::TerminalOutput {
                session: self.session.clone(),
                epoch,
                pos: at,
                data: base64::engine::general_purpose::STANDARD.encode(chunk),
            };
            self.queue
                .push_back((ServerMessage { id: None, body }, chunk.len()));
            self.unsent += chunk.len();
            at += chunk.len() as u64;
        }
    }
}

/// A session's next input serial, shared by its relays on this orchestrator.
pub(crate) type InputSerial = Arc<std::sync::Mutex<u64>>;

/// Where a relay reads, writes and reports.
pub(crate) struct Relay {
    /// The conversation the log was opened on.
    pub conversation: Conversation,
    /// The session on the daemon.
    pub session: SessionId,
    /// Which of its processes is streamed and driven.
    pub process: SessionProcess,
    /// The next input serial the daemon expects, shared by every relay of this session so two
    /// sockets typing into it never reuse a serial (Edge *Concurrency*).
    pub serial: InputSerial,
    /// The socket's unsolicited messages.
    pub sink: mpsc::Sender<ServerMessage>,
    /// The epoch of the log the socket reads.
    pub epoch: u64,
    /// The position after the last output the daemon sent this relay (read, gapped or reset).
    pub next: u64,
}

impl Relay {
    /// Relay until the socket's handle drops: daemon output to `sink`, `control` to the daemon.
    pub(crate) fn spawn(self) -> TerminalHandle {
        let (control, controls) = mpsc::channel(CONTROL_QUEUE);
        let ended = Arc::new(AtomicBool::new(false));
        let task = tokio::spawn(self.run(controls, Arc::clone(&ended)));
        TerminalHandle::new(control, ended, task)
    }

    async fn run(mut self, mut controls: mpsc::Receiver<Control>, ended: Arc<AtomicBool>) {
        let name = self.session.0.to_string();
        let mut outbox = Outbox::new(name.clone());
        let mut reading = true;
        // Its own handle, so the branches that read the daemon may change the relay.
        let sink = self.sink.clone();
        loop {
            tokio::select! {
                msg = self.conversation.recv(), if reading => match msg {
                    Ok(msg) => {
                        if let Some(done) = self.daemon(msg, &mut outbox, &name) {
                            ended.store(true, Ordering::Release);
                            outbox.push(done);
                            reading = false;
                        }
                    }
                    // The relay fell behind and the hub dropped what followed: read on from where
                    // it got to, on a conversation of its own again (#2192).
                    Err(_) if self.conversation.too_slow() && self.resume().is_ok() => {}
                    // The daemon's conversation failed (its link went): nothing more reaches
                    // the process, so input is refused from here (M1b review A F1).
                    Err(_) => {
                        ended.store(true, Ordering::Release);
                        reading = false;
                    }
                },
                control = controls.recv() => {
                    let Some(control) = control else { return };
                    match control {
                        Control::Input(bytes) => {
                            // Taken and sent under the lock, so serials reach the daemon in order.
                            let mut next = self
                                .serial
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            let _ = self.conversation.send(&ClientMsg::SessionInput {
                                session: self.session,
                                serial: *next,
                                bytes,
                                process: Some(self.process),
                            });
                            *next += 1;
                        }
                        Control::Resize { cols, rows } => {
                            let _ = self.conversation.send(&ClientMsg::SessionResize {
                                session: self.session,
                                cols,
                                rows,
                                process: Some(self.process),
                            });
                        }
                    }
                }
                permit = sink.reserve(), if !outbox.is_empty() => {
                    let Ok(permit) = permit else { return };
                    if let Some(message) = outbox.pop() {
                        permit.send(message);
                    }
                }
            }
        }
    }

    /// Open the log again on a new conversation, from [`Self::next`] of [`Self::epoch`]: the
    /// daemon replays what is still retained, a `TerminalLogGap` over what is not, or a reset.
    fn resume(&mut self) -> Result<(), MissingReason> {
        let mut conversation = self.conversation.reopen()?;
        conversation.send(&ClientMsg::TerminalLogOpen {
            session: self.session,
            process: self.process,
            from: Some(TerminalLogCursor {
                epoch: self.epoch,
                pos: self.next,
            }),
        })?;
        tracing::debug!(session = %self.session.0, pos = self.next, "terminal relay resumed");
        self.conversation = conversation;
        Ok(())
    }

    /// Hold what `msg` says of this terminal; the `terminal_ended` when it ends the stream.
    fn daemon(&mut self, msg: DaemonMsg, outbox: &mut Outbox, name: &str) -> Option<ServerBody> {
        match msg {
            DaemonMsg::TerminalLogBytes {
                session,
                epoch,
                pos,
                bytes,
            } if session == self.session => {
                (self.epoch, self.next) = (epoch, pos + bytes.len() as u64);
                outbox.output(epoch, pos, &bytes);
            }
            DaemonMsg::TerminalLogGap {
                session,
                epoch,
                from,
                to,
            } if session == self.session => {
                (self.epoch, self.next) = (epoch, to);
                outbox.gap(epoch, from, to);
            }
            DaemonMsg::TerminalLogReset {
                session,
                epoch,
                pos,
            } if session == self.session => {
                (self.epoch, self.next) = (epoch, pos);
                outbox.push(ServerBody::TerminalReset {
                    session: name.to_owned(),
                    epoch,
                    pos,
                });
            }
            // A resume found no running process: the stream is over.
            DaemonMsg::SessionRequestRefused {
                session,
                request: RefusedRequest::TerminalLog,
                ..
            } if session == self.session => {
                return Some(ServerBody::TerminalEnded {
                    session: name.to_owned(),
                    exit_status: None,
                })
            }
            // The link resumed past an overflowed backlog (#1730 FR-008).
            DaemonMsg::StreamGap { frames, bytes } => outbox.push(ServerBody::StreamGap {
                stream: name.to_owned(),
                frames,
                bytes,
            }),
            DaemonMsg::TerminalLogEnded {
                session,
                exit_status,
                ..
            } if session == self.session => {
                return Some(ServerBody::TerminalEnded {
                    session: name.to_owned(),
                    exit_status,
                })
            }
            _ => {}
        }
        None
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn output_pos(message: &ServerMessage) -> Option<(u64, usize)> {
        match &message.body {
            ServerBody::TerminalOutput { pos, data, .. } => Some((
                *pos,
                base64::engine::general_purpose::STANDARD
                    .decode(data)
                    .unwrap()
                    .len(),
            )),
            _ => None,
        }
    }

    /// T062 (M1b review A F3): past [`CONTROL_QUEUE`] waiting controls a send answers `Full`; a
    /// gone relay answers `Gone`.
    #[tokio::test]
    async fn controls_past_the_queue_are_refused_full() {
        let (control, controls) = mpsc::channel(CONTROL_QUEUE);
        let handle = TerminalHandle::new(
            control,
            Arc::new(AtomicBool::new(false)),
            tokio::spawn(std::future::pending()),
        );
        for _ in 0..CONTROL_QUEUE {
            assert_eq!(handle.send(Control::Input(b"x".to_vec())), Sent::Taken);
        }
        assert_eq!(handle.send(Control::Input(b"x".to_vec())), Sent::Full);
        drop(controls);
        assert_eq!(handle.send(Control::Input(b"x".to_vec())), Sent::Gone);
    }

    #[test]
    fn output_is_chunked_at_64_kib_with_contiguous_positions() {
        let mut outbox = Outbox::new("s");
        outbox.output(1, 10, &vec![b'x'; CHUNK * 2 + 5]);
        let chunks: Vec<_> = std::iter::from_fn(|| outbox.pop())
            .map(|m| output_pos(&m).unwrap())
            .collect();
        assert_eq!(
            chunks,
            [
                (10, CHUNK),
                (10 + CHUNK as u64, CHUNK),
                (10 + 2 * CHUNK as u64, 5)
            ]
        );
        assert_eq!(outbox.unsent(), 0);
    }

    /// An orchestrator's shared state over no store, and its save worker.
    pub(crate) fn shared() -> (
        Arc<crate::platform::runtime::Shared>,
        crate::platform::save::SaveWorker,
    ) {
        let store = Arc::new(micold_core::fleet::store::MemoryRegistryStore::default());
        let (saving, saves) = crate::platform::save::SaveWorker::start(store).unwrap();
        let shared = crate::platform::runtime::Shared::new(
            Arc::new(crate::platform::runtime::SystemClock),
            micold_core::fleet::registry::Registry::default(),
            saves,
            Arc::default(),
        );
        (Arc::new(shared), saving)
    }

    /// The next message a conversation sends the daemon's link, with the link conn it is on.
    async fn to_daemon(link: &mut mpsc::Receiver<bytes::Bytes>) -> (u64, ClientMsg) {
        use micold_core::platform::protocol::routing::{
            control_body, decode_routed_payload, RoutedBody,
        };
        loop {
            let frame = link.recv().await.expect("the link stays registered");
            let Ok(routed) = decode_routed_payload(&frame) else {
                continue;
            };
            let RoutedBody::Opaque(inner) = routed.body else {
                continue;
            };
            if let Some(Ok(msg)) = control_body(inner).map(serde_json::from_slice::<ClientMsg>) {
                return (routed.header.conn.0, msg);
            }
        }
    }

    /// A daemon message as the inner payload of a link frame.
    fn inner(msg: &DaemonMsg) -> Vec<u8> {
        micold_core::platform::protocol::routing::control_payload(msg).unwrap()
    }

    const BURST: u64 = 200;
    const SIZE: u64 = 10;

    /// A relay the hub has ended as `slow-consumer`, once it has opened the log again.
    struct Resumed {
        shared: Arc<crate::platform::runtime::Shared>,
        _saving: crate::platform::save::SaveWorker,
        daemon: micold_core::platform::protocol::routing::WireDaemonId,
        session: SessionId,
        socket: mpsc::Receiver<ServerMessage>,
        relay: TerminalHandle,
        /// The link conn of the new conversation.
        conn: u64,
        /// Where it asked the log from.
        from: TerminalLogCursor,
    }

    fn bytes(session: SessionId, pos: u64, len: u64) -> DaemonMsg {
        DaemonMsg::TerminalLogBytes {
            session,
            epoch: 1,
            pos,
            bytes: vec![b'a'; len as usize],
        }
    }

    /// The daemon outruns a relay: on this one thread nothing reads while it sends [`BURST`]
    /// frames, so more live frames arrive than the hub lets wait for a route, and it ends the
    /// relay's conversation as `slow-consumer`. Returns once the relay asked for the log again.
    async fn flooded_until_resumed() -> Resumed {
        let (shared, _saving) = shared();
        let daemon = micold_core::platform::protocol::routing::WireDaemonId::new("d1").unwrap();
        let (link, mut link_rx) = mpsc::channel(4096);
        shared.hub().register_link(&daemon, link);
        let conversation = Conversation::open(&shared, &daemon).unwrap();
        let (first, hello) = to_daemon(&mut link_rx).await;
        assert!(matches!(hello, ClientMsg::Hello { .. }), "{hello:?}");
        let session = SessionId(uuid::Uuid::new_v4());
        let (sink, socket) = mpsc::channel(4096);
        let relay = Relay {
            conversation,
            session,
            process: SessionProcess::Primary,
            serial: InputSerial::default(),
            sink,
            epoch: 1,
            next: 0,
        }
        .spawn();
        for i in 0..BURST {
            let frame = inner(&bytes(session, i * SIZE, SIZE));
            shared
                .hub()
                .from_daemon(&daemon, first, i + 1, None, &frame);
        }
        let reopened = async {
            loop {
                if let (conn, msg @ ClientMsg::TerminalLogOpen { .. }) =
                    to_daemon(&mut link_rx).await
                {
                    return (conn, msg);
                }
            }
        };
        let (conn, open) = tokio::time::timeout(std::time::Duration::from_secs(10), reopened)
            .await
            .expect("the relay opens the log again after the hub ended it as too slow");
        assert_ne!(conn, first);
        let ClientMsg::TerminalLogOpen {
            session: s,
            from: Some(from),
            ..
        } = open
        else {
            panic!("{open:?}")
        };
        assert_eq!(s, session);
        Resumed {
            shared,
            _saving,
            daemon,
            session,
            socket,
            relay,
            conn,
            from,
        }
    }

    async fn next_message(socket: &mut mpsc::Receiver<ServerMessage>) -> ServerMessage {
        tokio::time::timeout(std::time::Duration::from_secs(10), socket.recv())
            .await
            .expect("a message reaches the socket")
            .expect("the relay runs")
    }

    /// #2192: the relay falls behind the daemon and the hub ends its conversation as
    /// `slow-consumer`. It opens the log again from the position it reached, so the output the hub
    /// dropped still reaches the socket, contiguous, instead of the stream going silent.
    #[tokio::test]
    async fn a_relay_ended_as_too_slow_resumes_from_where_it_got_to() {
        let mut resumed = flooded_until_resumed().await;
        let from = resumed.from;
        assert_eq!(from.epoch, 1);
        assert!(from.pos < BURST * SIZE, "the hub dropped some: {from:?}");
        // The daemon replays the rest on the new conn.
        let replay = inner(&bytes(resumed.session, from.pos, BURST * SIZE - from.pos));
        resumed
            .shared
            .hub()
            .from_daemon(&resumed.daemon, resumed.conn, 1, None, &replay);
        let mut next = 0;
        while next < BURST * SIZE {
            let message = next_message(&mut resumed.socket).await;
            let (pos, len) = output_pos(&message).unwrap_or_else(|| panic!("{message:?}"));
            assert_eq!(pos, next, "contiguous: {message:?}");
            next += len as u64;
        }
    }

    /// #2192 review: a resume the daemon refuses (the process has no PTY any more) ends the stream
    /// with `terminal_ended`, and input is refused from then on.
    #[tokio::test]
    async fn a_refused_resume_ends_the_stream() {
        let mut resumed = flooded_until_resumed().await;
        let refused = inner(&DaemonMsg::SessionRequestRefused {
            session: resumed.session,
            request: RefusedRequest::TerminalLog,
            reason: "no running process".into(),
        });
        resumed
            .shared
            .hub()
            .from_daemon(&resumed.daemon, resumed.conn, 1, None, &refused);
        loop {
            let message = next_message(&mut resumed.socket).await;
            if output_pos(&message).is_some() {
                continue;
            }
            assert!(
                matches!(
                    message.body,
                    ServerBody::TerminalEnded {
                        exit_status: None,
                        ..
                    }
                ),
                "{message:?}"
            );
            break;
        }
        assert!(resumed.relay.is_ended());
    }

    /// T014: more than 1 MiB unsent becomes one `terminal_gap` over what was dropped.
    #[test]
    fn more_than_a_mib_unsent_becomes_a_gap() {
        let mut outbox = Outbox::new("s");
        outbox.push(ServerBody::TerminalReset {
            session: "s".into(),
            epoch: 2,
            pos: 0,
        });
        // A bounded fill, so a slip at the boundary fails an assertion instead of looping
        // (tdd/verification.md finding 6): exactly the cap is held, one byte more is not.
        let mut pos = 0;
        for _ in 0..UNSENT_CAP / CHUNK {
            outbox.output(2, pos, &[b'a'; CHUNK]);
            pos += CHUNK as u64;
        }
        assert_eq!(outbox.unsent(), UNSENT_CAP, "exactly the cap is held");
        outbox.output(2, pos, &[b'b'; CHUNK]);
        assert_eq!(outbox.unsent(), 0);
        assert!(matches!(
            outbox.pop().unwrap().body,
            ServerBody::TerminalReset { .. }
        ));
        assert_eq!(
            outbox.pop().unwrap().body,
            ServerBody::TerminalGap {
                session: "s".into(),
                epoch: 2,
                from: 0,
                to: pos + CHUNK as u64
            }
        );
        assert!(outbox.pop().is_none());
        outbox.output(2, pos + CHUNK as u64, b"c");
        assert_eq!(
            output_pos(&outbox.pop().unwrap()),
            Some((pos + CHUNK as u64, 1))
        );
    }
}
