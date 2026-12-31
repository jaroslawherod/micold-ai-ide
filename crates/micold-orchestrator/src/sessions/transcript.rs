//! A structured session's transcript on `/api/ws` (#2061 M3a, contracts/structured-ws.md): one
//! socket's followed transcript, relayed from a conversation of the orchestrator's own with the
//! owning daemon (`ReadStructuredEvents { follow: true }`). Each `StructuredEvents` becomes a
//! `transcript_entries` numbered on from the entries already sent, then a `transcript_commands` when
//! it changed the session's command list (#2351). A daemon that resends its
//! snapshot (a lagging follower), a socket that does not take its messages, or a lost daemon ends
//! the relay with one `transcript_reset`: the client opens the transcript again. The session's
//! permission requests and resolutions are relayed as `permission_requested` and
//! `permission_resolved` (#2061 M3c), and every change of its turn, hold or queue as a
//! `session_input` that carries the number of the open it belongs to (#3001).

use micold_core::platform::client_api::commands::CommandTracker;
use micold_core::platform::client_api::content::Transcriber;
use micold_core::platform::client_api::models::ModelTracker;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

use micold_core::platform::client_api::messages::{ContentEntry, ServerBody, ServerMessage};
use micold_core::platform::client_api::permission::PermissionPrompt;
use micold_core::platform::client_api::session_input::SessionInputView;
use micold_core::platform::protocol::messages::DaemonMsg;
use micold_core::sessions::session::SessionId;
use micold_core::sessions::structured::SequencedEvent;
use tokio::sync::mpsc;
use tokio::sync::mpsc::error::SendTimeoutError;
use tokio::task::JoinHandle;

use crate::fleet::list::Conversation;

/// How long a relay waits for room on its socket (shared with the socket's terminals, and not
/// drained while the socket serves a request) before it gives up for a `transcript_reset`.
const SEND_PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);

/// The next open's number ([`next_stream`]).
static STREAMS: AtomicU64 = AtomicU64::new(1);

/// A number for one opened transcript, unique in this process (#3001 R2): an earlier relay of the
/// same socket may still have a push queued when the transcript is opened again, and a whole state
/// that comes late would stay on screen.
pub fn next_stream() -> u64 {
    STREAMS.fetch_add(1, Ordering::Relaxed)
}

/// `session`'s input, when `msg` tells it.
pub fn input_of(session: SessionId, msg: &DaemonMsg) -> Option<SessionInputView> {
    match msg {
        DaemonMsg::StructuredInput {
            session: s,
            phase,
            hold,
            queue,
            handed,
            interrupt_and_send,
        } if *s == session => Some(SessionInputView::new(
            *phase,
            *hold,
            queue,
            handed.as_deref(),
            *interrupt_and_send,
        )),
        _ => None,
    }
}

/// A socket's open transcript: its relay runs until this is dropped.
#[derive(Debug)]
pub struct TranscriptHandle(JoinHandle<()>);

impl Drop for TranscriptHandle {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Where a transcript's relay stands: the last daemon event seq it saw and the entries it sent,
/// and whether it sends the entries left out by default (#2061 T266).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    last_event: Option<u64>,
    sent: u64,
    raw: bool,
    transcriber: Transcriber,
}

impl Cursor {
    /// A cursor at the start; `raw` as `open_transcript` asked.
    pub fn new(raw: bool) -> Self {
        Self {
            raw,
            ..Self::default()
        }
    }

    /// The entries of `events`, numbered on from those already sent; `None` when `events` does not
    /// follow on from the last event seen: the daemon resent its snapshot, perhaps past evicted
    /// events, so only a fresh open shows the transcript whole.
    pub fn next(&mut self, events: &[SequencedEvent]) -> Option<Vec<ContentEntry>> {
        if let (Some(first), Some(last)) = (events.first(), self.last_event) {
            if first.seq != last + 1 {
                return None;
            }
        }
        if let Some(last) = events.last() {
            self.last_event = Some(last.seq);
        }
        let mut out = self.transcriber.entries(events, self.raw);
        for entry in &mut out {
            entry.seq += self.sent;
        }
        self.sent += out.len() as u64;
        Some(out)
    }
}

/// One session's pending permission prompts, by id, from the requests and resolutions seen.
#[derive(Debug, Default)]
pub struct Pending(BTreeMap<u64, PermissionPrompt>);

impl Pending {
    /// Take `msg` into account when it is a request or resolution of `session`.
    pub fn apply(&mut self, session: SessionId, msg: &DaemonMsg) {
        match msg {
            DaemonMsg::PermissionRequested { request } if request.session == session => {
                self.0.insert(request.id.0, PermissionPrompt::from(request));
            }
            DaemonMsg::PermissionResolved { session: s, id, .. } if *s == session => {
                self.0.remove(&id.0);
            }
            _ => {}
        }
    }

    /// The prompts still pending, oldest first.
    pub fn into_prompts(self) -> Vec<PermissionPrompt> {
        self.0.into_values().collect()
    }
}

/// The push a daemon's permission message of `session` becomes on the socket, named `name`.
fn permission_push(session: SessionId, name: &str, msg: DaemonMsg) -> Option<ServerBody> {
    match msg {
        DaemonMsg::PermissionRequested { request } if request.session == session => {
            Some(ServerBody::PermissionRequested {
                session: name.to_owned(),
                prompt: PermissionPrompt::from(&request),
            })
        }
        DaemonMsg::PermissionResolved {
            session: s,
            id,
            tool_use_id,
            resolution,
        } if s == session => Some(ServerBody::PermissionResolved {
            session: name.to_owned(),
            prompt: id.0,
            tool_use_id,
            resolution: resolution.into(),
        }),
        _ => None,
    }
}

/// The relay of one followed transcript.
pub(crate) struct Relay {
    /// The conversation the follow was sent on.
    pub conversation: Conversation,
    /// The session on the daemon.
    pub session: SessionId,
    /// The open's number, on its `session_input` pushes.
    pub stream: u64,
    /// Where the opening history left it.
    pub cursor: Cursor,
    /// The session's command list as the opening history left it (#2351).
    pub commands: CommandTracker,
    /// The session's model list and resolved model as the opening history left them (#1737).
    pub models: ModelTracker,
    /// The socket's unsolicited messages.
    pub sink: mpsc::Sender<ServerMessage>,
}

impl Relay {
    /// Relay until the handle drops or the stream resets.
    pub(crate) fn spawn(self) -> TranscriptHandle {
        TranscriptHandle(tokio::spawn(self.run()))
    }

    async fn run(mut self) {
        let name = self.session.0.to_string();
        loop {
            let bodies = match self.conversation.recv().await {
                Ok(DaemonMsg::StructuredEvents {
                    session, events, ..
                }) if session == self.session => {
                    let Some(entries) = self.cursor.next(&events) else {
                        break;
                    };
                    let raw = self.cursor.raw;
                    let entries = (!entries.is_empty()).then(|| ServerBody::TranscriptEntries {
                        session: name.clone(),
                        entries,
                        raw,
                    });
                    let commands = self.commands.observe(&events).map(|(seq, commands)| {
                        ServerBody::TranscriptCommands {
                            session: name.clone(),
                            seq,
                            commands,
                            raw,
                        }
                    });
                    let models =
                        self.models
                            .observe(&events)
                            .map(|state| ServerBody::TranscriptModels {
                                session: name.clone(),
                                models: state.models,
                                resolved_model: state.resolved,
                                raw,
                            });
                    entries.into_iter().chain(commands).chain(models).collect()
                }
                // The daemon's follow ended.
                Ok(DaemonMsg::StructuredEventsRefused { session, .. })
                    if session == self.session =>
                {
                    break
                }
                Ok(other) => {
                    let input =
                        input_of(self.session, &other).map(|input| ServerBody::SessionInput {
                            session: name.clone(),
                            stream: self.stream,
                            input,
                        });
                    match input.or_else(|| permission_push(self.session, &name, other)) {
                        Some(body) => vec![body],
                        None => continue,
                    }
                }
                Err(_) => break,
            };
            for body in bodies {
                let message = ServerMessage { id: None, body };
                match self.sink.send_timeout(message, SEND_PATIENCE).await {
                    Ok(()) => {}
                    // Out of the loop as well: the reset below.
                    Err(SendTimeoutError::Timeout(_)) => return self.reset(name).await,
                    Err(SendTimeoutError::Closed(_)) => return,
                }
            }
        }
        self.reset(name).await;
    }

    /// End the relay with one `transcript_reset`: the client opens the transcript again.
    async fn reset(self, name: String) {
        let reset = ServerMessage {
            id: None,
            body: ServerBody::TranscriptReset {
                session: name,
                raw: self.cursor.raw,
            },
        };
        let _ = self.sink.send(reset).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use micold_core::sessions::structured::StructuredEvent;

    fn event(seq: u64) -> SequencedEvent {
        SequencedEvent {
            seq,
            event: StructuredEvent::Unreadable {
                text: format!("line {seq}"),
            },
        }
    }

    #[test]
    fn entries_are_numbered_on_and_a_resent_snapshot_is_refused() {
        let mut cursor = Cursor::default();
        let first = cursor.next(&[event(1), event(2)]).expect("the history");
        assert_eq!(first.iter().map(|e| e.seq).collect::<Vec<_>>(), [1, 2]);
        let more = cursor.next(&[event(3)]).expect("a live event");
        assert_eq!(more.iter().map(|e| e.seq).collect::<Vec<_>>(), [3]);
        assert_eq!(cursor.next(&[]), Some(Vec::new()));
        assert_eq!(
            cursor.next(&[event(2), event(3)]),
            None,
            "a resent snapshot"
        );
        assert_eq!(
            cursor.next(&[event(9)]),
            None,
            "a snapshot past evicted events"
        );
    }
}
