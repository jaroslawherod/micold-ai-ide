//! A structured session's input (feature 941, research R1, R2, R6, R7, data-model *SessionInput*):
//! whether a sent message goes to the CLI now or waits in the session's queue, when the queue's
//! head goes out, and the hold that keeps it back.
//!
//! Render-free and process-free. The daemon keeps one per session, beside the process's
//! [`TurnState`], and calls it under its state lock, so of two windows sending at once one is
//! first. A message is delivered only while no turn is open (P-3): the daemon never relies on the
//! CLI's own queue. Invariant: a held queue is never empty.

use std::collections::VecDeque;
use std::fmt;

use crate::platform::client_api::session_input::{pictures, QueuedView};
use crate::platform::protocol::messages::{HandOverTime, HandedSummary};
pub use crate::platform::protocol::messages::{QueueEntryId, QueuedSummary};
use uuid::Uuid;

use super::attachment::ImageAttachment;
use super::event::StructuredEvent;
use super::saved_queue::SavedMessage;
use super::turn::{HandOver, InterruptOutcome, TurnId, TurnState};
use super::user_message::{is_slash_command, UserMessageRefusal};

/// How many messages received after a send now are remembered, so that a repeated press is no
/// error (#3218 R9).
const RECEIVED_KEPT: usize = 64;

/// A message a window sent: its text and its pictures.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    pub text: String,
    pub images: Vec<ImageAttachment>,
}

impl Message {
    /// No text but whitespace and no picture: nothing to send (FR-004).
    pub fn is_blank(&self) -> bool {
        self.text.trim().is_empty() && self.images.is_empty()
    }

    /// The history's note that the agent got it, with its pictures' names.
    pub fn sent_note(&self) -> StructuredEvent {
        StructuredEvent::UserSent {
            text: self.text.clone(),
            attachments: self.images.iter().map(|i| i.name().to_owned()).collect(),
        }
    }
}

/// What the web client shows of a waiting message.
impl From<&QueuedSummary> for QueuedView {
    fn from(queued: &QueuedSummary) -> Self {
        Self {
            id: queued.id.0,
            text: queued.text.clone(),
            pictures: pictures(&queued.attachments),
            unsure: queued.unsure,
            between_turns: is_slash_command(&queued.text),
        }
    }
}

/// A message waiting in the queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedMessage {
    pub id: QueueEntryId,
    pub message: Message,
    /// The daemon's id of the client that queued it, for logs only.
    pub queued_by: u64,
    /// It was sent now and the agent may have received it (#3218 FR-017): it waits on hold.
    pub unsure: bool,
    /// The number of the hand-over it came back from.
    returned: Option<u64>,
}

/// Where a message sent now stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HandedAt {
    /// The daemon has it.
    Kept,
    /// The CLI was given it as the message of this turn.
    Written(TurnId),
}

/// A message sent now and not received yet (#3218). It keeps the entry id it had in the queue.
#[derive(Debug, Clone, PartialEq, Eq)]
struct HandedMessage {
    id: QueueEntryId,
    message: Message,
    queued_by: u64,
    /// Rises with every hand-over.
    number: u64,
    at: HandedAt,
}

/// A message the caller writes to the CLI off the lock ([`SessionInput::step`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outgoing {
    pub turn: TurnId,
    /// Its name in the CLI's receipts.
    pub uuid: Uuid,
    pub entry: QueuedMessage,
    /// Whether it opened `turn`, or goes into the open turn.
    pub opens: bool,
    /// Whether it was sent now: its note waits until it is received.
    pub handed: bool,
}

impl From<&QueuedMessage> for QueuedSummary {
    fn from(queued: &QueuedMessage) -> Self {
        Self {
            id: queued.id,
            text: queued.message.text.clone(),
            attachments: queued.message.images.iter().map(Into::into).collect(),
            unsure: queued.unsure,
        }
    }
}

/// Where a sent message goes ([`SessionInput::submit`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Submit {
    /// Write it to the CLI now as turn `TurnId`; the caller opens the turn in the same lock section.
    Deliver(TurnId, Message),
    /// It waits at the end of the queue.
    Queued(QueueEntryId),
}

/// Why a queue edit changed nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueueRefusal {
    /// The entry was delivered or removed meanwhile.
    Gone,
    /// The entry has another number of pictures than the edit was made against (#3001 R4).
    PicturesChanged,
    /// The edit would leave the entry with nothing to send.
    Blank,
    /// The edit would make the entry a command the CLI never gets: `/model` or a terminal-only
    /// one, refused as a send of it is (#943 FR-010, FR-018).
    Refused(UserMessageRefusal),
    /// The CLI takes the entry only between turns, and one is open (#3218 FR-008).
    NeedsTurnEnd,
    /// The service keeps the sessions from working (#3218).
    Held,
    /// The turn an interrupt and send names is not open (#3218 FR-014).
    TurnEnded,
}

impl QueueRefusal {
    /// The refusal's name on the wire (`OperationError.detail`, #3001): a client words it itself.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Gone => "gone",
            Self::PicturesChanged => "pictures_changed",
            Self::Blank => UserMessageRefusal::Blank.code(),
            Self::Refused(why) => why.code(),
            Self::NeedsTurnEnd => "needs_turn_end",
            Self::Held => "held",
            Self::TurnEnded => "turn_ended",
        }
    }
}

impl fmt::Display for QueueRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gone => f.write_str("That message was already sent or removed"),
            Self::PicturesChanged => f.write_str("The pictures of that message changed meanwhile"),
            Self::Blank => UserMessageRefusal::Blank.fmt(f),
            Self::Refused(why) => why.fmt(f),
            Self::NeedsTurnEnd => f.write_str("The agent can take this command only between turns"),
            Self::Held => f.write_str("The session is kept from working right now"),
            Self::TurnEnded => f.write_str("The turn had already ended"),
        }
    }
}

/// What a release did ([`SessionInput::release`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Release {
    /// The hold was cleared; the `step` that follows delivers the head when idle.
    Released,
    /// The queue was not on hold.
    NothingHeld,
}

/// One session's queue and its hold (data-model *SessionInput*). Never shared between sessions
/// (FR-031).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionInput {
    queue: VecDeque<QueuedMessage>,
    /// Sent now and not received, in the order of the presses; before the queue (#3218).
    handed: VecDeque<HandedMessage>,
    /// The entries that were received last after a send now.
    received: VecDeque<QueueEntryId>,
    next_hand_over: u64,
    hold: bool,
    /// The hold is there only because a message returned: it ends when the last of those turns out to
    /// be received.
    hold_by_return: bool,
    next_turn: u64,
    next_entry: u64,
    /// Counts the changes of the messages kept (not of the hold): what the daemon compares to
    /// save a queue only when it changed (research R9).
    revision: u64,
}

impl SessionInput {
    /// An empty queue whose turns and entries count from `first`. The daemon gives a number no
    /// earlier run of it reached (#3001 R5), so an id kept over a restart names nothing.
    pub fn starting_at(first: u64) -> Self {
        Self {
            queue: VecDeque::new(),
            handed: VecDeque::new(),
            received: VecDeque::new(),
            next_hand_over: 0,
            hold: false,
            hold_by_return: false,
            next_turn: first,
            next_entry: first,
            revision: 0,
        }
    }

    /// The queue a saved one restores (research R9): `messages` in order, with fresh ids from `first`
    /// ([`Self::starting_at`]), on hold when there are any (Q1). One that may have been received
    /// keeps its mark and its place ahead of those never sent now (#3218).
    pub fn restored(messages: Vec<SavedMessage>, first: u64) -> Self {
        let mut input = Self::starting_at(first);
        for SavedMessage { message, unsure } in messages {
            let id = input.next_entry();
            let returned = unsure.then(|| input.next_hand_over());
            input.queue.push_back(QueuedMessage {
                id,
                message,
                queued_by: 0,
                unsure,
                returned,
            });
        }
        input.hold = !input.queue.is_empty();
        input
    }

    /// What a restart brings back: as after the process's end, every message sent now and not
    /// received waits again, marked (#3218 FR-018).
    pub fn to_save(&self) -> Vec<SavedMessage> {
        let mut after = self.clone();
        after.return_all();
        let saved = |queued: QueuedMessage| SavedMessage {
            message: queued.message,
            unsure: queued.unsure,
        };
        after.queue.into_iter().map(saved).collect()
    }

    /// Rises with every change of the queue's entries: a submit that queued, a delivery of the
    /// head, an edit, a removal, a take, a put back.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// A fresh turn id, above every one given before.
    pub fn next_turn(&mut self) -> TurnId {
        let turn = TurnId(self.next_turn);
        self.next_turn += 1;
        turn
    }

    fn next_hand_over(&mut self) -> u64 {
        let number = self.next_hand_over;
        self.next_hand_over += 1;
        number
    }

    fn next_entry(&mut self) -> QueueEntryId {
        let id = QueueEntryId(self.next_entry);
        self.next_entry += 1;
        id
    }

    /// Where `message`, sent by client `queued_by`, goes, by these rules in order: blank →
    /// `Blank` (FR-004); not running → `NotRunning`; a turn open (`busy`) → queued (FR-018);
    /// idle behind a queue not on hold → queued behind it, and the `step` ending the same lock
    /// section delivers the head (FR-032); a message sent now not received yet → queued behind it
    /// (#3218); otherwise (idle, queue empty or on hold) → delivered now, leaving a held queue held
    /// and unchanged (Q5).
    pub fn submit(
        &mut self,
        message: Message,
        queued_by: u64,
        busy: bool,
        running: bool,
    ) -> Result<Submit, UserMessageRefusal> {
        if message.is_blank() {
            return Err(UserMessageRefusal::Blank);
        }
        if !running {
            return Err(UserMessageRefusal::NotRunning);
        }
        if busy || !self.handed.is_empty() || (!self.queue.is_empty() && !self.hold) {
            return Ok(Submit::Queued(self.push(message, queued_by)));
        }
        Ok(Submit::Deliver(self.next_turn(), message))
    }

    /// What to write to the CLI (#3218): the step that ends every lock section on the queue, the
    /// hold or the turn, which it opens itself. With no turn open, the first message sent now, on
    /// hold or not, or else the queue's head when it is not on hold (FR-019, FR-022). Then, in the
    /// open turn, each message sent now that the CLI takes there. Never sets the hold.
    pub fn step(&mut self, turn: &mut TurnState) -> Vec<Outgoing> {
        let mut out = Vec::new();
        if turn.is_idle() {
            if self.handed.is_empty() && !self.hold {
                if let Some(entry) = self.queue.pop_front() {
                    self.revision += 1;
                    out.push(Outgoing {
                        turn: self.open_turn(turn),
                        uuid: Uuid::new_v4(),
                        entry,
                        opens: true,
                        handed: false,
                    });
                }
                return out;
            }
            // One the CLI still has: its receipt was read, and is reported next.
            if self.handed.front().is_none_or(|h| h.at != HandedAt::Kept) {
                return out;
            }
            let id = self.open_turn(turn);
            out.push(self.write_handed(0, id, true, turn));
        }
        while turn.takes_hand_over() {
            let kept = self.handed.iter().position(|h| h.at == HandedAt::Kept);
            let Some(at) = kept.filter(|&at| !is_slash_command(&self.handed[at].message.text))
            else {
                break;
            };
            let id = self.next_turn();
            out.push(self.write_handed(at, id, false, turn));
        }
        out
    }

    fn open_turn(&mut self, turn: &mut TurnState) -> TurnId {
        let id = self.next_turn();
        turn.accept(id, true).expect("the turn was read idle");
        id
    }

    /// Give the message sent now at `at` to the CLI as `id`'s.
    fn write_handed(
        &mut self,
        at: usize,
        id: TurnId,
        opens: bool,
        turn: &mut TurnState,
    ) -> Outgoing {
        let handed = &mut self.handed[at];
        handed.at = HandedAt::Written(id);
        let uuid = Uuid::new_v4();
        turn.hand_over(HandOver {
            turn: id,
            uuid,
            entry: handed.id,
            note: handed.message.sent_note(),
        });
        Outgoing {
            turn: id,
            uuid,
            entry: QueuedMessage {
                id: handed.id,
                message: handed.message.clone(),
                queued_by: handed.queued_by,
                unsure: false,
                returned: None,
            },
            opens,
            handed: true,
        }
    }

    /// Send the waiting messages `entries` now, in the queue's order (#3218 FR-002 to FR-010).
    /// One that is sent now or received already is done. With a turn open a slash command keeps
    /// waiting: refused when nothing else was asked for. `Gone` when every one is gone. The `step`
    /// that follows writes them.
    pub fn send_now(
        &mut self,
        entries: &[QueueEntryId],
        turn: &TurnState,
    ) -> Result<(), QueueRefusal> {
        let mut done = entries
            .iter()
            .any(|id| self.received.contains(id) || self.handed.iter().any(|h| h.id == *id));
        let mut needs_turn_end = false;
        for queued in std::mem::take(&mut self.queue) {
            if !entries.contains(&queued.id) {
                self.queue.push_back(queued);
            } else if !turn.is_idle() && is_slash_command(&queued.message.text) {
                needs_turn_end = true;
                self.queue.push_back(queued);
            } else {
                done = true;
                self.keep_to_hand_over(queued);
            }
        }
        self.hold &= !self.queue.is_empty();
        match (done, needs_turn_end) {
            (true, _) => Ok(()),
            (false, true) => Err(QueueRefusal::NeedsTurnEnd),
            (false, false) => Err(QueueRefusal::Gone),
        }
    }

    /// **Interrupt and send now** (#3218 FR-011 to FR-015): interrupt turn `named` and have the
    /// agent answer `entry` next. Checked in this order: the service's hold (`held`), the turn,
    /// the entry; a refusal changes nothing. The ask epoch of the interrupt to write, or `None`
    /// when there is none to write.
    pub fn interrupt_and_send(
        &mut self,
        named: TurnId,
        entry: QueueEntryId,
        held: bool,
        turn: &mut TurnState,
    ) -> Result<Option<u32>, QueueRefusal> {
        if held {
            return Err(QueueRefusal::Held);
        }
        if !turn.is_open(named) {
            return Err(QueueRefusal::TurnEnded);
        }
        match self.handed.iter().find(|h| h.id == entry) {
            // The open turn was started for it: the agent receives it next without an interrupt,
            // which would cancel the very turn that answers it (FR-011).
            Some(handed) if handed.at == HandedAt::Written(named) => return Ok(None),
            Some(_) => {}
            None => {
                let at = self.position(entry)?;
                let queued = self.queue.remove(at).expect("found");
                self.keep_to_hand_over(queued);
                self.hold &= !self.queue.is_empty();
            }
        }
        Ok(match turn.ask_interrupt(named) {
            InterruptOutcome::Write { ask } => {
                self.on_interrupt();
                Some(ask)
            }
            InterruptOutcome::AlreadyAsked | InterruptOutcome::NotThisTurn => None,
        })
    }

    /// Put a waiting message behind what was sent now, for the next `step` to write.
    fn keep_to_hand_over(&mut self, queued: QueuedMessage) {
        let number = self.next_hand_over();
        self.handed.push_back(HandedMessage {
            id: queued.id,
            message: queued.message,
            queued_by: queued.queued_by,
            number,
            at: HandedAt::Kept,
        });
        self.revision += 1;
    }

    /// The agent has entry `id`. Also one that came back as not known to be received, unless it
    /// was edited since: that one is another message. Whether anything changed.
    pub fn received(&mut self, id: QueueEntryId) -> bool {
        if let Some(at) = self.handed.iter().position(|h| h.id == id) {
            self.handed.remove(at);
            self.revision += 1;
        } else if self.queue.iter().any(|q| q.id == id && q.unsure) {
            let _ = self.pull(id);
            if self.hold_by_return && !self.queue.iter().any(|q| q.unsure) {
                self.hold = false;
                self.hold_by_return = false;
            }
        } else {
            return false;
        }
        self.received.push_back(id);
        if self.received.len() > RECEIVED_KEPT {
            self.received.pop_front();
        }
        true
    }

    /// Entry `id` was sent now and is not known to be received (#3218 FR-017): it waits again, on
    /// hold and marked, ahead of what was never sent now and in the order of the hand-overs.
    pub fn returned(&mut self, id: QueueEntryId) {
        let at = self.handed.iter().position(|h| h.id == id);
        let Some(handed) = at.and_then(|at| self.handed.remove(at)) else {
            return;
        };
        let before = |q: &QueuedMessage| q.returned.is_none_or(|n| n > handed.number);
        let at = self.queue.iter().position(before);
        self.queue.insert(
            at.unwrap_or(self.queue.len()),
            QueuedMessage {
                id,
                message: handed.message,
                queued_by: handed.queued_by,
                unsure: true,
                returned: Some(handed.number),
            },
        );
        self.hold_by_return |= !self.hold;
        self.hold = true;
        self.revision += 1;
    }

    /// The process that had them is gone: every message sent now and not received waits again.
    fn return_all(&mut self) {
        while let Some(id) = self.handed.front().map(|h| h.id) {
            self.returned(id);
        }
    }

    /// Hold a non-empty queue.
    fn hold_if_queued(&mut self) {
        self.hold = !self.queue.is_empty();
        self.hold_by_return = false;
    }

    /// The user interrupted the turn: a non-empty queue goes on hold (Q2).
    pub fn on_interrupt(&mut self) {
        self.hold |= !self.queue.is_empty();
        self.hold_by_return = false;
    }

    /// Append `message` to the queue under a fresh entry id.
    fn push(&mut self, message: Message, queued_by: u64) -> QueueEntryId {
        let id = self.next_entry();
        self.queue.push_back(QueuedMessage {
            id,
            message,
            queued_by,
            unsure: false,
            returned: None,
        });
        self.revision += 1;
        id
    }

    /// The session's process ended or was stopped: a non-empty queue goes on hold (FR-022).
    pub fn on_process_end(&mut self) {
        self.return_all();
        self.hold_if_queued();
    }

    /// A process started (restart, resume, daemon restart): a non-empty queue stays on hold
    /// until released (Q1).
    pub fn on_process_start(&mut self) {
        self.return_all();
        self.hold_if_queued();
    }

    /// **Send queued** (FR-022): clear the hold once; two releases release once.
    pub fn release(&mut self) -> Release {
        self.hold_by_return = false;
        if std::mem::take(&mut self.hold) {
            Release::Released
        } else {
            Release::NothingHeld
        }
    }

    /// Whether entry `id` still waits.
    pub fn check(&self, id: QueueEntryId) -> Result<(), QueueRefusal> {
        self.position(id).map(drop)
    }

    fn position(&self, id: QueueEntryId) -> Result<usize, QueueRefusal> {
        self.queue
            .iter()
            .position(|queued| queued.id == id)
            .ok_or(QueueRefusal::Gone)
    }

    /// Replace entry `id`'s text and keep only its pictures at the indexes `keep`, in place
    /// (FR-020). `expected` is how many pictures it had when the edit began: pictures only ever
    /// leave an entry, so an equal count is an equal set, and another one is `PicturesChanged`
    /// (#3001 R4); `None` is not checked. `Blank` when nothing would be left to send.
    pub fn edit(
        &mut self,
        id: QueueEntryId,
        text: String,
        keep: &[u32],
        expected: Option<u32>,
    ) -> Result<(), QueueRefusal> {
        let at = self.position(id)?;
        let pictures = self.queue[at].message.images.len();
        if expected.is_some_and(|expected| expected as usize != pictures) {
            return Err(QueueRefusal::PicturesChanged);
        }
        let images: Vec<ImageAttachment> = self.queue[at]
            .message
            .images
            .iter()
            .enumerate()
            .filter(|(index, _)| keep.iter().any(|&k| k as usize == *index))
            .map(|(_, image)| image.clone())
            .collect();
        let edited = Message { text, images };
        if edited.is_blank() {
            return Err(QueueRefusal::Blank);
        }
        self.queue[at].message = edited;
        // An edited message is no longer the one that returned: only the user sends it.
        if std::mem::take(&mut self.queue[at].unsure) {
            self.hold_by_return = false;
        }
        self.revision += 1;
        Ok(())
    }

    /// Take entry `id` out of the queue; the last one leaving clears the hold.
    fn pull(&mut self, id: QueueEntryId) -> Result<QueuedMessage, QueueRefusal> {
        let at = self.position(id)?;
        let pulled = self.queue.remove(at).ok_or(QueueRefusal::Gone)?;
        self.hold &= !self.queue.is_empty();
        self.revision += 1;
        Ok(pulled)
    }

    /// Drop entry `id`: it is never delivered.
    pub fn remove(&mut self, id: QueueEntryId) -> Result<(), QueueRefusal> {
        self.pull(id).map(drop)
    }

    /// Move entry `id` back into a window's composer: it leaves the queue with its text and
    /// pictures.
    pub fn take(&mut self, id: QueueEntryId) -> Result<Message, QueueRefusal> {
        self.pull(id).map(|queued| queued.message)
    }

    /// A delivery of `queued` failed: it goes back to the head, on hold, so it is neither lost nor
    /// sent unseen (edge case *Refusal or delivery failure*).
    pub fn put_back(&mut self, queued: QueuedMessage) {
        self.queue.push_front(queued);
        self.hold = true;
        self.hold_by_return = false;
        self.revision += 1;
    }

    /// Whether the queue is on hold.
    pub fn is_held(&self) -> bool {
        self.hold
    }

    /// How many messages wait.
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// The queued messages, in delivery order.
    pub fn queued(&self) -> impl ExactSizeIterator<Item = &QueuedMessage> {
        self.queue.iter()
    }

    /// The messages sent now, as every window is shown them, each with when the agent receives it.
    pub fn handed_summaries(&self, turn: &TurnState) -> Vec<HandedSummary> {
        let mut behind_command = false;
        self.handed
            .iter()
            .map(|handed| {
                let when = match handed.at {
                    HandedAt::Written(own) if turn.is_open(own) => HandOverTime::Next,
                    HandedAt::Written(_) => HandOverTime::NextPause,
                    HandedAt::Kept => {
                        behind_command |= is_slash_command(&handed.message.text);
                        if behind_command || !turn.receipts() {
                            HandOverTime::TurnEnd
                        } else {
                            HandOverTime::NextPause
                        }
                    }
                };
                HandedSummary {
                    id: handed.id,
                    text: handed.message.text.clone(),
                    attachments: handed.message.images.iter().map(Into::into).collect(),
                    when,
                }
            })
            .collect()
    }

    /// What every window is shown: the queue, in order, and the hold (FR-018, FR-021).
    pub fn snapshot(&self) -> (Vec<QueuedSummary>, bool) {
        (self.queue.iter().map(Into::into).collect(), self.hold)
    }
}

#[cfg(test)]
mod tests {
    use super::super::event::StructuredEvent;
    use super::super::parse_line;
    use super::super::receipt::{Receipt, ReceiptState};
    use super::super::turn::{HandOverEnd, InterruptAsk, Turn};
    use super::*;

    /// The input beside its process's turn, driven as the daemon does.
    struct Session {
        input: SessionInput,
        turn: TurnState,
        /// What the CLI was given and has not reported.
        cli: VecDeque<Outgoing>,
    }

    impl Session {
        /// A turn open and `waiting` behind it.
        fn busy(waiting: &[&str]) -> Self {
            let mut session = Self::idle(&[]);
            let turn = session.input.next_turn();
            session.turn.accept(turn, true).expect("idle");
            for text in waiting {
                session.send(text);
            }
            session
        }

        /// No turn open and `waiting`, on hold.
        fn idle(waiting: &[&str]) -> Self {
            let messages = waiting.iter().map(|text| message(text).into()).collect();
            Self {
                input: SessionInput::restored(messages, 1),
                turn: TurnState::default(),
                cli: VecDeque::new(),
            }
        }

        /// The process has given a receipt before.
        fn with_receipts(mut self) -> Self {
            self.turn.on_receipt(&Receipt {
                uuid: uuid::Uuid::nil(),
                state: ReceiptState::Completed,
            });
            self
        }

        fn send(&mut self, text: &str) {
            let busy = !self.turn.is_idle();
            let sent = self.input.submit(message(text), 1, busy, true);
            assert!(matches!(sent, Ok(Submit::Queued(_))), "{sent:?}");
        }

        fn id(&self, text: &str) -> QueueEntryId {
            let waits = self.input.queued().find(|q| q.message.text == text);
            waits.expect("it waits").id
        }

        fn send_now(&mut self, texts: &[&str]) -> Result<(), QueueRefusal> {
            let ids: Vec<_> = texts.iter().map(|text| self.id(text)).collect();
            self.input.send_now(&ids, &self.turn)
        }

        /// The step: the texts it writes, each with whether it opens a turn.
        fn step(&mut self) -> Vec<(String, bool)> {
            let out = self.input.step(&mut self.turn);
            let said = out
                .iter()
                .map(|o| (o.entry.message.text.clone(), o.opens))
                .collect();
            self.cli.extend(out);
            said
        }

        /// The CLI reports `state` for the oldest message it has.
        fn receipt(&mut self, state: ReceiptState) -> Option<StructuredEvent> {
            let uuid = self.cli.pop_front().expect("the CLI has one").uuid;
            let seen = self.turn.on_receipt(&Receipt { uuid, state });
            self.ended(seen.ended)
        }

        fn ended(&mut self, ended: Option<HandOverEnd>) -> Option<StructuredEvent> {
            match ended? {
                HandOverEnd::Received(entry, note) => {
                    self.input.received(entry);
                    Some(*note)
                }
                HandOverEnd::Returned(entry) => {
                    self.input.returned(entry);
                    None
                }
            }
        }

        /// A line of the CLI, as the stdout reader follows it.
        fn line(&mut self, line: &str) -> Option<StructuredEvent> {
            let event = parse_line(line);
            let ended = self.turn.before_event(&event);
            self.turn.on_event(&event);
            self.ended(ended)
        }

        fn result(&mut self) -> Option<StructuredEvent> {
            self.line(RESULT)
        }

        fn handed(&self) -> Vec<(String, HandOverTime)> {
            let handed = self.input.handed_summaries(&self.turn).into_iter();
            handed.map(|h| (h.text, h.when)).collect()
        }

        /// What waits, each with its mark.
        fn waiting(&self) -> Vec<(&str, bool)> {
            let queue = self.input.queued();
            queue.map(|q| (q.message.text.as_str(), q.unsure)).collect()
        }
    }

    const RESULT: &str = r#"{"type":"result","subtype":"success","is_error":false}"#;
    const ANSWER: &str =
        r#"{"type":"assistant","message":{"content":[{"type":"text","text":"hi"}]}}"#;

    fn message(text: &str) -> Message {
        Message {
            text: text.into(),
            images: Vec::new(),
        }
    }

    fn opens(text: &str) -> Vec<(String, bool)> {
        vec![(text.into(), true)]
    }

    fn joins(texts: &[&str]) -> Vec<(String, bool)> {
        texts.iter().map(|text| ((*text).into(), false)).collect()
    }

    fn sent(text: &str) -> Option<StructuredEvent> {
        Some(StructuredEvent::UserSent {
            text: text.into(),
            attachments: Vec::new(),
        })
    }

    #[test]
    fn a_turn_that_ended_is_named_on_the_wire() {
        assert_eq!(QueueRefusal::TurnEnded.name(), "turn_ended");
    }

    #[test]
    fn a_message_sent_now_is_written_in_the_open_turn_and_received_by_its_receipt() {
        let mut session = Session::busy(&["a", "b", "c"]).with_receipts();
        assert_eq!(session.send_now(&["b"]), Ok(()));
        assert_eq!(session.waiting(), [("a", false), ("c", false)]);
        assert_eq!(session.step(), joins(&["b"]));
        assert_eq!(session.step(), [], "written once");
        assert_eq!(session.handed(), [("b".into(), HandOverTime::NextPause)]);
        assert_eq!(session.receipt(ReceiptState::Started), sent("b"));
        assert_eq!(session.handed(), []);
        session.result();
        assert_eq!(session.step(), opens("a"));
    }

    #[test]
    fn without_a_receipt_nothing_is_written_during_the_turn_and_it_opens_the_next() {
        let mut session = Session::busy(&["a", "b"]);
        session.send_now(&["b"]).expect("sent now");
        assert_eq!(session.step(), []);
        assert_eq!(session.handed(), [("b".into(), HandOverTime::TurnEnd)]);
        session.result();
        assert_eq!(session.step(), opens("b"), "before the waiting one");
        let mut session = Session::busy(&["a"]);
        session.send_now(&["a"]).expect("sent now");
        session = session.with_receipts();
        assert_eq!(
            session.step(),
            joins(&["a"]),
            "the first receipt line lets it go"
        );
    }

    #[test]
    fn nothing_is_written_while_an_interrupt_is_asked() {
        let mut session = Session::busy(&["a"]).with_receipts();
        let Turn::InTurn { turn, .. } = session.turn.now() else {
            panic!("a turn is open");
        };
        session.turn.ask_interrupt(turn);
        session.send_now(&["a"]).expect("sent now");
        assert_eq!(session.step(), []);
        session.result();
        assert_eq!(session.step(), opens("a"));
    }

    #[test]
    fn a_slash_command_waits_for_the_turns_end() {
        let mut session = Session::busy(&["a", " /compact", "b"]).with_receipts();
        assert_eq!(
            session.send_now(&[" /compact"]),
            Err(QueueRefusal::NeedsTurnEnd)
        );
        assert_eq!(session.send_now(&["b", " /compact", "a"]), Ok(()));
        assert_eq!(session.step(), joins(&["a", "b"]), "in the queue's order");
        assert_eq!(session.waiting(), [(" /compact", false)]);
        // With no turn open it is a message as any other.
        let mut session = Session::idle(&["/compact", "a"]).with_receipts();
        assert_eq!(session.send_now(&["/compact"]), Ok(()));
        assert_eq!(session.step(), opens("/compact"));
        assert!(session.input.is_held(), "the rest stays on hold");
    }

    #[test]
    fn sent_now_on_hold_the_first_opens_a_turn_and_the_others_follow_it() {
        let mut session = Session::idle(&["a", "b", "c"]).with_receipts();
        assert_eq!(session.send_now(&["c", "b", "a"]), Ok(()));
        assert!(!session.input.is_held(), "an empty queue is not on hold");
        let mut written = opens("a");
        written.extend(joins(&["b", "c"]));
        assert_eq!(session.step(), written);
        assert_eq!(
            session.handed(),
            [
                ("a".into(), HandOverTime::Next),
                ("b".into(), HandOverTime::NextPause),
                ("c".into(), HandOverTime::NextPause)
            ]
        );
    }

    #[test]
    fn a_result_with_messages_left_opens_the_first_ones_turn_at_once() {
        let mut session = Session::busy(&["a", "b", "c"]).with_receipts();
        session.send_now(&["a", "b"]).expect("sent now");
        session.step();
        session.result();
        assert!(!session.turn.is_idle(), "the CLI goes on by itself");
        assert_eq!(session.step(), [], "nothing waiting goes out beside it");
        assert_eq!(session.handed()[0], ("a".into(), HandOverTime::Next));
        session.send("d");
        assert_eq!(session.receipt(ReceiptState::Started), sent("a"));
        assert_eq!(session.receipt(ReceiptState::Started), sent("b"));
        session.result();
        assert!(session.turn.is_idle(), "one turn for both");
        assert_eq!(session.step(), opens("c"));
    }

    impl Session {
        fn open(&self) -> TurnId {
            self.turn.open_turn().expect("a turn is open")
        }

        fn interrupt_and_send(&mut self, text: &str) -> Result<Option<u32>, QueueRefusal> {
            let (named, id) = (self.open(), self.id(text));
            self.input
                .interrupt_and_send(named, id, false, &mut self.turn)
        }

        /// Whether an interrupt is asked for the open turn.
        fn interrupted(&self) -> bool {
            !matches!(
                self.turn.now(),
                Turn::InTurn {
                    interrupt: InterruptAsk::None,
                    ..
                } | Turn::Idle
            )
        }

        /// What a refusal must leave as it was.
        fn state(&self) -> (Turn, bool, Vec<QueueEntryId>, Vec<(String, HandOverTime)>) {
            let queued = self.input.queued().map(|q| q.id).collect();
            (self.turn.now(), self.input.is_held(), queued, self.handed())
        }
    }

    #[test]
    fn interrupt_and_send_checks_the_hold_then_the_turn_then_the_entry() {
        let mut session = Session::busy(&["a", "b"]).with_receipts();
        let (open, a) = (session.open(), session.id("a"));
        let ended = session.input.next_turn();
        let gone = QueueEntryId(99);
        let before = session.state();
        for (named, entry, held, refusal) in [
            (ended, gone, true, QueueRefusal::Held),
            (ended, gone, false, QueueRefusal::TurnEnded),
            (ended, a, false, QueueRefusal::TurnEnded),
            (open, gone, false, QueueRefusal::Gone),
        ] {
            let said = session
                .input
                .interrupt_and_send(named, entry, held, &mut session.turn);
            assert_eq!(said, Err(refusal));
            assert_eq!(session.state(), before, "{named:?} {entry:?} {held}");
        }
    }

    #[test]
    fn a_waiting_message_is_sent_after_the_interrupted_turn_and_the_others_are_held() {
        for text in ["b", "/compact"] {
            let mut session = Session::busy(&["a", text, "c"]).with_receipts();
            assert_eq!(session.interrupt_and_send(text), Ok(Some(1)));
            assert!(session.interrupted());
            assert!(session.input.is_held());
            assert_eq!(session.waiting(), [("a", false), ("c", false)]);
            assert_eq!(
                session.handed().iter().map(|h| &h.0).collect::<Vec<_>>(),
                [text]
            );
            assert_eq!(session.step(), [], "not into the turn being interrupted");
            session.result();
            assert_eq!(session.step(), opens(text));
            assert_eq!(session.step(), [], "the others wait for Send queued");
        }
    }

    #[test]
    fn it_goes_behind_what_was_sent_now_before() {
        let mut session = Session::busy(&["a", "b"]).with_receipts();
        session.input.on_process_start();
        session.send_now(&["a"]).expect("sent now");
        assert_eq!(session.interrupt_and_send("b"), Ok(Some(1)));
        let handed: Vec<_> = session.handed().into_iter().map(|h| h.0).collect();
        assert_eq!(handed, ["a", "b"]);
    }

    #[test]
    fn a_message_already_handed_over_needs_only_the_interrupt() {
        let mut session = Session::busy(&["a", "b"]).with_receipts();
        let a = session.id("a");
        session.send_now(&["a"]).expect("sent now");
        assert_eq!(session.step(), joins(&["a"]));
        let open = session.open();
        let said = session
            .input
            .interrupt_and_send(open, a, false, &mut session.turn);
        assert_eq!(said, Ok(Some(1)));
        assert!(session.interrupted());
        assert_eq!(session.waiting(), [("b", false)]);
        assert!(session.input.is_held());
        assert_eq!(session.handed().len(), 1, "once");
    }

    #[test]
    fn an_interrupt_already_asked_only_moves_the_message() {
        let mut session = Session::busy(&["a", "b", "c"]).with_receipts();
        assert_eq!(session.interrupt_and_send("a"), Ok(Some(1)));
        session.input.release();
        assert_eq!(session.interrupt_and_send("b"), Ok(None));
        assert!(!session.input.is_held(), "released since the interrupt");
        let handed: Vec<_> = session.handed().into_iter().map(|h| h.0).collect();
        assert_eq!(handed, ["a", "b"]);
        assert_eq!(session.waiting(), [("c", false)]);
    }

    #[test]
    fn a_received_message_is_gone_and_nothing_is_interrupted() {
        let mut session = Session::busy(&["a"]).with_receipts();
        let a = session.id("a");
        session.send_now(&["a"]).expect("sent now");
        session.step();
        session.receipt(ReceiptState::Started);
        let open = session.open();
        let said = session
            .input
            .interrupt_and_send(open, a, false, &mut session.turn);
        assert_eq!(said, Err(QueueRefusal::Gone));
        assert!(!session.interrupted());
    }

    #[test]
    fn a_repeat_is_done_already_and_a_gone_entry_is_refused() {
        let mut session = Session::busy(&["a", "b"]).with_receipts();
        let (a, b) = (session.id("a"), session.id("b"));
        assert_eq!(session.input.send_now(&[a], &session.turn), Ok(()));
        assert_eq!(session.input.send_now(&[a], &session.turn), Ok(()));
        assert_eq!(session.step(), joins(&["a"]));
        session.receipt(ReceiptState::Started);
        assert_eq!(session.input.send_now(&[a], &session.turn), Ok(()));
        assert_eq!(session.step(), [], "received once");
        session.input.remove(b).expect("it waits");
        assert_eq!(
            session.input.send_now(&[b], &session.turn),
            Err(QueueRefusal::Gone)
        );
        assert_eq!(session.input.send_now(&[b, a], &session.turn), Ok(()));
    }

    #[test]
    fn pictures_are_handed_over_unchanged() {
        let picture = super::super::attachment::admit(&[], "a.png", b"\x89PNG\r\n\x1a\n-".to_vec())
            .expect("a picture");
        let only = Message {
            text: String::new(),
            images: vec![picture],
        };
        let mut session = Session::busy(&[]).with_receipts();
        session
            .input
            .submit(only.clone(), 1, true, true)
            .expect("queued");
        assert_eq!(session.send_now(&[""]), Ok(()));
        session.step();
        assert_eq!(session.cli[0].entry.message, only);
        assert_eq!(
            session.receipt(ReceiptState::Started),
            Some(StructuredEvent::UserSent {
                text: String::new(),
                attachments: vec!["a.png".into()]
            })
        );
    }

    #[test]
    fn a_turn_opener_is_received_by_the_answer_only_while_no_receipt_was_seen() {
        for line in [ANSWER, RESULT] {
            let mut session = Session::idle(&["a", "b"]);
            session.send_now(&["a"]).expect("sent now");
            session.step();
            assert_eq!(session.handed(), [("a".into(), HandOverTime::Next)]);
            assert_eq!(session.line(r#"{"type":"system","subtype":"x"}"#), None);
            assert_eq!(session.line(line), sent("a"));
            assert_eq!(session.handed(), []);
        }
        let mut session = Session::idle(&["a", "b"]).with_receipts();
        session.send_now(&["a"]).expect("sent now");
        session.step();
        assert_eq!(session.line(ANSWER), None, "its receipt has to come");
        session.result();
        assert!(session.turn.is_idle());
        assert_eq!(session.waiting(), [("a", true), ("b", false)]);
        assert!(session.input.is_held());
    }

    #[test]
    fn messages_that_were_not_received_come_back_on_hold_in_their_order() {
        let mut session = Session::busy(&["a", "b", "c", "d"]).with_receipts();
        session.send_now(&["b", "c"]).expect("sent now");
        session.step();
        session.receipt(ReceiptState::Cancelled);
        assert_eq!(session.waiting()[0], ("b", true));
        session.receipt(ReceiptState::Cancelled);
        assert_eq!(
            session.waiting(),
            [("b", true), ("c", true), ("a", false), ("d", false)]
        );
        assert!(session.input.is_held());

        let mut session = Session::busy(&["a", "b", "c"]).with_receipts();
        session.send_now(&["b"]).expect("sent now");
        session.step();
        session.send_now(&["c"]).expect("sent now");
        let (b, c) = (session.input.handed[0].id, session.input.handed[1].id);
        let saved = session.input.to_save().into_iter();
        let saved: Vec<_> = saved.map(|m| (m.message.text, m.unsure)).collect();
        let expected = [("b", true), ("c", true), ("a", false)];
        assert_eq!(saved, expected.map(|(text, unsure)| (text.into(), unsure)));
        let mut restarted = session.input.clone();
        restarted.on_process_start();
        session.input.on_process_end();
        assert_eq!(
            restarted, session.input,
            "a start without an end returns them too"
        );
        assert_eq!(session.waiting(), [("b", true), ("c", true), ("a", false)]);
        // The old process's last output: `b` was received after all, `c` was edited meanwhile.
        session.input.edit(c, "c2".into(), &[], None).expect("edit");
        assert!(session.input.received(b));
        assert!(!session.input.received(c));
        assert_eq!(session.waiting(), [("c2", false), ("a", false)]);
    }

    #[test]
    fn a_message_whose_write_failed_comes_back_and_can_be_sent_now_again() {
        let mut session = Session::busy(&["a", "b"]).with_receipts();
        session.send_now(&["a"]).expect("sent now");
        session.step();
        let failed = session.cli.pop_front().expect("written").uuid;
        let ended = session.turn.write_failed(failed);
        assert_eq!(session.ended(ended), None, "no note in the history");
        assert_eq!(session.waiting(), [("a", true), ("b", false)]);
        assert!(session.input.is_held());
        assert!(!session.turn.is_idle(), "the turn is another message's");
        assert_eq!(session.turn.write_failed(failed), None, "told twice");
        assert_eq!(session.send_now(&["a"]), Ok(()));
        assert_eq!(session.step(), joins(&["a"]));
        assert_eq!(session.receipt(ReceiptState::Started), sent("a"));
    }

    /// Between a press and its step, and between a receipt and its report, no turn is open.
    #[test]
    fn a_message_sent_behind_one_sent_now_waits_also_with_no_turn_open() {
        let mut session = Session::idle(&["a"]).with_receipts();
        session.send_now(&["a"]).expect("sent now");
        assert!(session.turn.is_idle());
        session.send("b");
        assert_eq!(session.step(), opens("a"));
        assert_eq!(session.waiting(), [("b", false)]);
    }

    #[test]
    fn a_cancelled_turn_opener_gives_its_turn_to_the_next_or_closes_it() {
        let mut session = Session::idle(&["a", "b", "c"]).with_receipts();
        session.send_now(&["a", "b"]).expect("sent now");
        session.step();
        session.receipt(ReceiptState::Cancelled);
        assert_eq!(session.handed(), [("b".into(), HandOverTime::Next)]);
        session.receipt(ReceiptState::Cancelled);
        assert!(session.turn.is_idle());
        assert_eq!(session.step(), [], "on hold");
    }

    /// Another message's turn that ended is none of the hand-over's: the CLI ran one it began
    /// itself (#2995) while it held the message (S-6), and starts it now.
    #[test]
    fn a_message_started_after_a_turn_of_the_clis_own_is_received_after_all() {
        let mut session = Session::idle(&["a", "b"]).with_receipts();
        session.send_now(&["a"]).expect("sent now");
        session.step();
        session.result();
        assert_eq!(session.waiting(), [("a", true), ("b", false)]);
        assert_eq!(session.receipt(ReceiptState::Started), sent("a"));
        assert_eq!(session.waiting(), [("b", false)]);
        assert!(!session.turn.is_idle(), "the agent answers it");
        assert_eq!(session.step(), [], "b is on hold");
        session.result();
        assert!(session.turn.is_idle());
    }

    /// Nobody stopped the session, and nothing is uncertain any more.
    #[test]
    fn a_hold_made_by_a_return_ends_when_the_message_was_received_after_all() {
        for stopped in [false, true] {
            let mut session = Session::idle(&["a"]).with_receipts();
            session.send_now(&["a"]).expect("sent now");
            session.step();
            session.send("b");
            session.result();
            assert!(session.input.is_held());
            if stopped {
                session.input.on_interrupt();
            }
            session.receipt(ReceiptState::Started);
            assert_eq!(session.input.is_held(), stopped, "a stop keeps its hold");
            session.result();
            let next = if stopped { vec![] } else { opens("b") };
            assert_eq!(session.step(), next);
        }
    }

    /// Its text is new, so only the user sends it.
    #[test]
    fn an_edited_message_that_returned_stays_on_hold_when_another_was_received() {
        let mut session = Session::idle(&["a", "b"]).with_receipts();
        session.send_now(&["a", "b"]).expect("sent now");
        session.step();
        session.result();
        session.result();
        assert_eq!(session.waiting(), [("a", true), ("b", true)]);
        let b = session.id("b");
        session.input.edit(b, "b2".into(), &[], None).expect("edit");
        session.receipt(ReceiptState::Started);
        assert_eq!(session.waiting(), [("b2", false)]);
        assert!(session.input.is_held());
    }

    #[test]
    fn a_command_sent_now_with_others_keeps_its_place_until_the_turns_end() {
        let mut session = Session::idle(&["a", "/compact", "b"]).with_receipts();
        session
            .send_now(&["a", "/compact", "b"])
            .expect("no turn is open");
        assert_eq!(session.step(), opens("a"));
        let later = |text: &str| (text.to_owned(), HandOverTime::TurnEnd);
        assert_eq!(session.handed()[1..], [later("/compact"), later("b")]);
        session.receipt(ReceiptState::Started);
        session.result();
        let mut written = opens("/compact");
        written.extend(joins(&["b"]));
        assert_eq!(session.step(), written);
    }
}
