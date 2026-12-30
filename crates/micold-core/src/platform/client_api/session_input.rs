//! A structured session's input on `/api/ws` (#3001, `specs/3001-web-stop-turn-queue/data-model.md`):
//! the turn in progress, and the messages that wait. A whole state, not a change: `transcript_opened`
//! carries it and `session_input` replaces it. `Debug` prints lengths, never a message's text or a
//! picture's name, so no log line can hold one.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::messages::PromptImage;
use crate::platform::protocol::messages::{
    AttachmentMeta, HandOverTime, HandedSummary, InterruptAsk, QueuedSummary, TurnPhase,
};

/// What a structured session's windows show of its input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionInputView {
    /// The turn in progress, if any.
    pub turn: TurnView,
    /// The daemon holds the queue: none of it is sent until it is released.
    pub hold: bool,
    /// The messages that wait, in delivery order.
    pub queue: Vec<QueuedView>,
    /// The messages sent now that the agent has not received, in the order it receives them. Absent
    /// from a daemon that does not know `send_now`, which is then not offered (#3218).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handed: Option<Vec<HandedView>>,
    /// The daemon knows **Interrupt and send now** (#3218), which is offered only then.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub interrupt_and_send: bool,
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
    /// Hand messages to the agent at its next pause (#3218).
    SendNow(Vec<u64>),
    /// Interrupt `turn` and have the agent answer `entry` next (#3218).
    InterruptAndSend {
        /// The turn the client saw busy.
        turn: u64,
        /// The message.
        entry: u64,
    },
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
    /// It was sent now, and the agent may not have received it (#3218).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unsure: bool,
    /// The agent takes it only between turns: `send_now` refuses it during one (#3218).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub between_turns: bool,
}

/// One message sent now that the agent has not received (#3218): not editable, not removable.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HandedView {
    /// The entry it was in the queue.
    pub id: u64,
    /// Its whole text.
    pub text: String,
    /// Its pictures, in order, without their bytes.
    pub pictures: Vec<QueuedPicture>,
    /// When the agent receives it.
    pub when: HandedWhen,
}

/// When the agent receives a message sent now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HandedWhen {
    /// Next: the open turn is its own.
    Next,
    /// At its next pause between commands, in this turn.
    NextPause,
    /// After this turn.
    TurnEnd,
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
            .field("unsure", &self.unsure)
            .field("between_turns", &self.between_turns)
            .finish()
    }
}

impl fmt::Debug for HandedView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HandedView")
            .field("id", &self.id)
            .field("text_len", &self.text.len())
            .field("pictures", &self.pictures)
            .field("when", &self.when)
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
    pub fn new(
        phase: TurnPhase,
        hold: bool,
        queue: &[QueuedSummary],
        handed: Option<&[HandedSummary]>,
        interrupt_and_send: bool,
    ) -> Self {
        Self {
            turn: phase.into(),
            hold,
            queue: queue.iter().map(QueuedView::from).collect(),
            handed: handed.map(|handed| handed.iter().map(HandedView::from).collect()),
            interrupt_and_send,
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

impl From<&HandedSummary> for HandedView {
    fn from(handed: &HandedSummary) -> Self {
        Self {
            id: handed.id.0,
            text: handed.text.clone(),
            pictures: pictures(&handed.attachments),
            when: match handed.when {
                HandOverTime::Next => HandedWhen::Next,
                HandOverTime::NextPause => HandedWhen::NextPause,
                HandOverTime::TurnEnd => HandedWhen::TurnEnd,
            },
        }
    }
}

/// The pictures of a message, as the view shows them.
pub(crate) fn pictures(attachments: &[AttachmentMeta]) -> Vec<QueuedPicture> {
    attachments
        .iter()
        .map(|picture| QueuedPicture {
            name: picture.name.clone(),
            size: picture.size,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::client_api::messages::ServerBody;
    use crate::platform::protocol::messages::TurnId;
    use crate::platform::protocol::messages::{ImageMedia, QueueEntryId};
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
            unsure: false,
        };
        let phase = TurnPhase::Busy {
            turn: TurnId(3),
            interrupt: InterruptAsk::Overdue,
        };
        SessionInputView::new(phase, true, &[queued], None, false)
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

    /// #3218: what was sent now is a list of its own, there only when the daemon knows it; the two
    /// marks of a waiting message are left out when false.
    #[test]
    fn a_message_sent_now_is_apart_and_says_when_it_is_received() {
        let queued = |id, text: &str, unsure| QueuedSummary {
            id: QueueEntryId(id),
            text: text.into(),
            attachments: Vec::new(),
            unsure,
        };
        for (when, name) in [
            (HandOverTime::Next, "next"),
            (HandOverTime::NextPause, "next_pause"),
            (HandOverTime::TurnEnd, "turn_end"),
        ] {
            let view = SessionInputView::new(
                TurnPhase::Idle,
                true,
                &[queued(1, " /compact", false), queued(2, "b", true)],
                Some(&[HandedSummary {
                    id: QueueEntryId(3),
                    text: "secret plan".into(),
                    attachments: vec![AttachmentMeta {
                        name: "private.png".into(),
                        media: ImageMedia::Png,
                        size: 12,
                    }],
                    when,
                }]),
                false,
            );
            assert_eq!(
                serde_json::to_value(&view).unwrap(),
                json!({
                    "turn": { "phase": "idle" },
                    "hold": true,
                    "queue": [
                        { "id": 1, "text": " /compact", "pictures": [], "between_turns": true },
                        { "id": 2, "text": "b", "pictures": [], "unsure": true },
                    ],
                    "handed": [{
                        "id": 3,
                        "text": "secret plan",
                        "pictures": [{ "name": "private.png", "size": 12 }],
                        "when": name,
                    }],
                })
            );
            let printed = format!("{view:?}");
            assert!(!printed.contains("secret"), "{printed}");
            assert!(!printed.contains("private"), "{printed}");
            assert!(printed.contains("text_len: 11"), "{printed}");
        }
        let none = SessionInputView::new(TurnPhase::Idle, false, &[], Some(&[]), false);
        assert_eq!(serde_json::to_value(none).unwrap()["handed"], json!([]));
    }

    /// #3218: what the daemon can do is passed on, and left out when it cannot.
    #[test]
    fn whether_a_message_can_be_sent_with_an_interrupt_is_passed_on() {
        let view = |can| SessionInputView::new(TurnPhase::Idle, false, &[], Some(&[]), can);
        assert_eq!(
            serde_json::to_value(view(true)).unwrap()["interrupt_and_send"],
            json!(true)
        );
        let without = serde_json::to_value(view(false)).unwrap();
        assert_eq!(without.get("interrupt_and_send"), None);
    }

    #[test]
    fn a_push_names_its_session_and_stream() {
        let push = ServerBody::SessionInput {
            session: "s".into(),
            stream: 4,
            input: SessionInputView::new(TurnPhase::Idle, false, &[], None, false),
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
