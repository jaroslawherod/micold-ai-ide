//! A terminal stream on `/api/ws` (#2061, FR-012, contracts/terminal-ws.md): one socket's open
//! terminal, relayed from a conversation of the orchestrator's own with the owning daemon. The
//! daemon's `TerminalLog*` messages become `terminal_*` messages (base64, at most [`CHUNK`] bytes
//! each); typed input and resizes go the other way. Output the socket has not taken is held up to
//! [`UNSENT_CAP`] bytes; past it the held output is dropped for one `terminal_gap`, so a slow
//! socket never holds the daemon's link.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use base64::Engine;
use micold_core::client_api::messages::{ServerBody, ServerMessage};
use micold_core::protocol::messages::{ClientMsg, DaemonMsg, SessionProcess};
use micold_core::session::SessionId;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::list::Conversation;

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
                permit = self.sink.reserve(), if !outbox.is_empty() => {
                    let Ok(permit) = permit else { return };
                    if let Some(message) = outbox.pop() {
                        permit.send(message);
                    }
                }
            }
        }
    }

    /// Hold what `msg` says of this terminal; the `terminal_ended` when it ends the stream.
    fn daemon(&self, msg: DaemonMsg, outbox: &mut Outbox, name: &str) -> Option<ServerBody> {
        match msg {
            DaemonMsg::TerminalLogBytes {
                session,
                epoch,
                pos,
                bytes,
            } if session == self.session => outbox.output(epoch, pos, &bytes),
            DaemonMsg::TerminalLogGap {
                session,
                epoch,
                from,
                to,
            } if session == self.session => outbox.gap(epoch, from, to),
            DaemonMsg::TerminalLogReset {
                session,
                epoch,
                pos,
            } if session == self.session => outbox.push(ServerBody::TerminalReset {
                session: name.to_owned(),
                epoch,
                pos,
            }),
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
mod tests {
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
