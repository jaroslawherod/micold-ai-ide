//! A structured session's input on `/api/ws` (#3001, `specs/3001-web-stop-turn-queue/data-model.md`):
//! the turn in progress, and the messages that wait. A whole state, not a change: `transcript_opened`
//! carries it and `session_input` replaces it. `Debug` prints lengths, never a message's text or a
//! picture's name, so no log line can hold one.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::messages::PromptImage;
use crate::platform::protocol::messages::{InterruptAsk, QueuedSummary, TurnPhase};

/// What a structured session's windows show of its input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionInputView {
    /// The turn in progress, if any.
    pub turn: TurnView,
    /// The daemon holds the queue: none of it is sent until it is released.
    pub hold: bool,
    /// The messages that wait, in delivery order.
    pub queue: Vec<QueuedView>,
}

/// One change of a session's waiting messages (#3001).
#[derive(Clone, PartialEq, Eq)]
pub enum QueueChange {
    /// Replace a message's text and keep the pictures at the indexes `keep`, unless it has not
    /// `pictures` of them any more.
    Edit {
        /// The message.
        entry: u64,
        /// Its new text.
        text: String,
        /// The pictures that stay.
        keep: Vec<u32>,
        /// How many it had when the edit began.
        pictures: u32,
    },
    /// Remove a message.
    Remove(u64),
    /// Take a message back into the prompt.
    Take(u64),
    /// Send the messages of a queue on hold.
    Release,
}

/// Where a session's turn stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub enum TurnView {
    /// The agent is not running.
    NotRunning,
    /// The agent runs and answers nothing.
    Idle,
    /// The agent answers a message.
    Busy {
        /// The turn, as `stop_turn` names it.
        turn: u64,
        /// Whether a stop was asked for it.
        stop: StopView,
    },
}

/// Where a stop of a turn stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StopView {
    /// None was asked.
    None,
    /// Asked; the turn has not ended yet.
    Asked,
    /// Asked, and the turn did not end in time.
    Overdue,
}

/// One message that waits.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QueuedView {
    /// The entry, as the queue requests name it.
    pub id: u64,
    /// Its whole text.
    pub text: String,
    /// Its pictures, in order, without their bytes.
    pub pictures: Vec<QueuedPicture>,
}

/// A picture of a message that waits.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QueuedPicture {
    /// Its file name.
    pub name: String,
    /// Its size in bytes.
    pub size: u64,
}

/// A waiting message taken back into the prompt: its text and pictures, no longer in the queue.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TakenMessage {
    /// Its whole text.
    pub text: String,
    /// Its pictures, in order, as `send_prompt` takes them.
    pub images: Vec<PromptImage>,
}

/// The whole input of a permission request that waits, its JSON as text.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WholeInput {
    /// The input.
    pub text: String,
}

impl fmt::Debug for TakenMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Not `PromptImage`'s own `Debug`: it prints the picture's name.
        let images: Vec<_> = self
            .images
            .iter()
            .map(|image| QueuedPicture {
                name: image.name.clone(),
                size: image.data.len() as u64,
            })
            .collect();
        f.debug_struct("TakenMessage")
            .field("text_len", &self.text.len())
            .field("images", &images)
            .finish()
    }
}

impl fmt::Debug for WholeInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WholeInput")
            .field("text_len", &self.text.len())
            .finish()
    }
}

impl fmt::Debug for QueuedView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QueuedView")
            .field("id", &self.id)
            .field("text_len", &self.text.len())
            .field("pictures", &self.pictures)
            .finish()
    }
}

impl fmt::Debug for QueuedPicture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QueuedPicture")
            .field("name_len", &self.name.len())
            .field("size", &self.size)
            .finish()
    }
}

impl SessionInputView {
    /// The view of a daemon's `StructuredInput`.
    pub fn new(phase: TurnPhase, hold: bool, queue: &[QueuedSummary]) -> Self {
        Self {
            turn: phase.into(),
            hold,
            queue: queue.iter().map(QueuedView::from).collect(),
        }
    }
}

impl From<TurnPhase> for TurnView {
    fn from(phase: TurnPhase) -> Self {
        match phase {
            TurnPhase::NotRunning => Self::NotRunning,
            TurnPhase::Idle => Self::Idle,
            TurnPhase::Busy { turn, interrupt } => Self::Busy {
                turn: turn.0,
                stop: match interrupt {
                    InterruptAsk::None => StopView::None,
                    InterruptAsk::Asked => StopView::Asked,
                    InterruptAsk::Overdue => StopView::Overdue,
                },
            },
        }
    }
}

impl From<&QueuedSummary> for QueuedView {
    fn from(queued: &QueuedSummary) -> Self {
        Self {
            id: queued.id.0,
            text: queued.text.clone(),
            pictures: queued
                .attachments
                .iter()
                .map(|picture| QueuedPicture {
                    name: picture.name.clone(),
                    size: picture.size,
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::client_api::messages::ServerBody;
    use crate::platform::protocol::messages::TurnId;
    use crate::platform::protocol::messages::{AttachmentMeta, ImageMedia, QueueEntryId};
    use serde_json::json;

    fn waiting() -> SessionInputView {
        let queued = QueuedSummary {
            id: QueueEntryId(7),
            text: "secret plan".into(),
            attachments: vec![AttachmentMeta {
                name: "private.png".into(),
                media: ImageMedia::Png,
                size: 12,
            }],
        };
        let phase = TurnPhase::Busy {
            turn: TurnId(3),
            interrupt: InterruptAsk::Overdue,
        };
        SessionInputView::new(phase, true, &[queued])
    }

    #[test]
    fn the_input_is_the_turn_the_hold_and_the_queue_without_bytes() {
        assert_eq!(
            serde_json::to_value(waiting()).unwrap(),
            json!({
                "turn": { "phase": "busy", "turn": 3, "stop": "overdue" },
                "hold": true,
                "queue": [{
                    "id": 7,
                    "text": "secret plan",
                    "pictures": [{ "name": "private.png", "size": 12 }],
                }],
            })
        );
        for (phase, name) in [
            (TurnPhase::NotRunning, "not_running"),
            (TurnPhase::Idle, "idle"),
        ] {
            assert_eq!(
                serde_json::to_value(TurnView::from(phase)).unwrap(),
                json!({ "phase": name })
            );
        }
    }

    #[test]
    fn a_push_names_its_session_and_stream() {
        let push = ServerBody::SessionInput {
            session: "s".into(),
            stream: 4,
            input: SessionInputView::new(TurnPhase::Idle, false, &[]),
        };
        assert_eq!(
            serde_json::to_value(push).unwrap(),
            json!({
                "type": "session_input",
                "session": "s",
                "stream": 4,
                "input": { "turn": { "phase": "idle" }, "hold": false, "queue": [] },
            })
        );
    }

    #[test]
    fn debug_never_prints_a_message_or_a_picture_name() {
        let push = ServerBody::SessionInput {
            session: "s".into(),
            stream: 4,
            input: waiting(),
        };
        let printed = format!("{push:?}");
        assert!(!printed.contains("secret"), "{printed}");
        assert!(!printed.contains("private"), "{printed}");
        assert!(printed.contains("text_len: 11"), "{printed}");
    }
}
