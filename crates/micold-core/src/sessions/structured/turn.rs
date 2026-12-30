//! A structured session's turn (research R1, R4, data-model *TurnState*, FR-008, FR-016).
//!
//! One user message at a time: an accepted message opens a turn with its [`TurnId`], the CLI's
//! `result` closes it, and a process that ends mid-turn closes it with a daemon note. An interrupt
//! names the turn it is for, so one pressed as a turn ended never reaches the next. The daemon keeps
//! one per live process and checks and sets it under its state lock.

pub use crate::platform::protocol::messages::{InterruptAsk, TurnId};

use std::collections::VecDeque;

use uuid::Uuid;

use super::event::{Delta, StructuredEvent};
use super::receipt::{Receipt, ReceiptState};
use super::user_message::UserMessageRefusal;
use crate::platform::protocol::messages::QueueEntryId;

/// Whether the CLI is answering a user message.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Turn {
    /// Waiting for a user message. A new process starts here.
    #[default]
    Idle,
    /// A user message was written; its `result` has not arrived. `asks` counts the interrupts
    /// written in this turn: the ask epoch an overdue timer names.
    InTurn {
        turn: TurnId,
        interrupt: InterruptAsk,
        asks: u32,
    },
}

/// What to do with an interrupt for a turn ([`TurnState::ask_interrupt`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterruptOutcome {
    /// Write the interrupt request; `ask` is its epoch, for the overdue timer.
    Write { ask: u32 },
    /// One was written for this turn and has not gone overdue: nothing to do (FR-016).
    AlreadyAsked,
    /// The turn named is not the open one (it ended, or none is open): nothing to do.
    NotThisTurn,
}

/// A turn the CLI's `result` closed ([`TurnState::on_event`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurnEnded {
    pub turn: TurnId,
    /// Whether an interrupt was asked for during it.
    pub interrupted: bool,
}

/// A message sent now that was given to the CLI, which has not reported it received (#3218).
#[derive(Debug, Clone, PartialEq)]
pub struct HandOver {
    /// The turn it opens, or opens when the open one ends without it.
    pub turn: TurnId,
    /// Its name in the CLI's receipts.
    pub uuid: Uuid,
    pub entry: QueueEntryId,
    /// The history's note of it, as it was written.
    pub note: StructuredEvent,
}

/// What became of a [`HandOver`].
#[derive(Debug, Clone, PartialEq)]
pub enum HandOverEnd {
    /// The agent has it: its note belongs in the history now.
    Received(QueueEntryId, Box<StructuredEvent>),
    /// It cannot be told that the agent has it.
    Returned(QueueEntryId),
}

/// What a receipt did ([`TurnState::on_receipt`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReceiptSeen {
    /// It is the process's first: messages sent now can be written during a turn from here on.
    pub first: bool,
    pub ended: Option<HandOverEnd>,
    /// Another turn is open than before it, or none.
    pub turn_changed: bool,
}

/// A process's turn, the last turn that ended in it (research R4: a late interrupt reads it), and
/// the messages sent now that the CLI has and did not report (#3218).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TurnState {
    now: Turn,
    last_ended: Option<TurnId>,
    written: VecDeque<HandOver>,
    /// Returned at a `result` that came before their `started`: when the CLI ran a turn it began
    /// itself (#2995), it still has them.
    overtaken: Vec<HandOver>,
    receipts: bool,
}

/// Whether `event` is part of the agent's answer to a message.
fn is_answer(event: &StructuredEvent) -> bool {
    match event {
        StructuredEvent::Assistant { .. } => true,
        StructuredEvent::StreamDelta { delta, .. } => {
            !matches!(delta.as_ref(), Some(Delta::Other { .. }) | None)
        }
        _ => false,
    }
}

impl TurnState {
    /// The turn as it stands.
    pub fn now(&self) -> Turn {
        self.now
    }

    /// Whether no turn is open.
    pub fn is_idle(&self) -> bool {
        self.now == Turn::Idle
    }

    /// The last turn a `result` closed in this process.
    pub fn last_ended(&self) -> Option<TurnId> {
        self.last_ended
    }

    /// Open `turn` for the next user message, or say why not (FR-008). A blank message is
    /// `SessionInput::submit`'s refusal, not this one: a message of pictures only is not blank.
    pub fn accept(&mut self, turn: TurnId, running: bool) -> Result<(), UserMessageRefusal> {
        if !running {
            return Err(UserMessageRefusal::NotRunning);
        }
        if !self.is_idle() {
            return Err(UserMessageRefusal::TurnInProgress);
        }
        self.now = Turn::InTurn {
            turn,
            interrupt: InterruptAsk::None,
            asks: 0,
        };
        Ok(())
    }

    /// An accepted message could not be written: the turn it opened never started. A message sent
    /// now that the CLI has takes its place.
    pub fn abandon(&mut self) {
        self.now = Turn::Idle;
        self.open_next_written();
    }

    /// Whether this process's CLI reports what it received (#3218 research R2).
    pub fn receipts(&self) -> bool {
        self.receipts
    }

    /// The open turn.
    pub fn open_turn(&self) -> Option<TurnId> {
        match self.now {
            Turn::InTurn { turn, .. } => Some(turn),
            Turn::Idle => None,
        }
    }

    /// Whether `turn` is the open one.
    pub fn is_open(&self, turn: TurnId) -> bool {
        self.open_turn() == Some(turn)
    }

    /// Whether a message sent now may be written in the open turn: the CLI reports what it
    /// received, and no interrupt is asked that would leave it without an answer (#3218 R4).
    pub fn takes_hand_over(&self) -> bool {
        self.receipts
            && matches!(
                self.now,
                Turn::InTurn {
                    interrupt: InterruptAsk::None,
                    ..
                }
            )
    }

    /// `message` is being given to the CLI, in the lock section that decided it.
    pub fn hand_over(&mut self, message: HandOver) {
        self.written.push_back(message);
    }

    /// Follow a receipt (#3218 R1): `started` receives the message it names, `cancelled` returns
    /// it. One for no hand-over only tells that this CLI gives them.
    pub fn on_receipt(&mut self, receipt: &Receipt) -> ReceiptSeen {
        let first = !std::mem::replace(&mut self.receipts, true);
        let before = self.open_turn();
        let named = self.written.iter().position(|w| w.uuid == receipt.uuid);
        let received = |h: HandOver| HandOverEnd::Received(h.entry, Box::new(h.note));
        let ended = match (receipt.state, named) {
            (ReceiptState::Started, Some(at)) => self.written.remove(at).map(received),
            (ReceiptState::Started, None) => self.start_overtaken(receipt.uuid).map(received),
            (ReceiptState::Cancelled, Some(at)) => self.return_at(at),
            _ => None,
        };
        ReceiptSeen {
            first,
            ended,
            turn_changed: self.open_turn() != before,
        }
    }

    /// The CLI starts hand-over `uuid` after a `result` returned it: its turn is open again.
    fn start_overtaken(&mut self, uuid: Uuid) -> Option<HandOver> {
        let at = self.overtaken.iter().position(|w| w.uuid == uuid)?;
        let started = self.overtaken.remove(at);
        if self.is_idle() {
            self.open(started.turn);
        }
        Some(started)
    }

    /// The write of hand-over `uuid` failed. `None` when it is not one the CLI may still have.
    pub fn write_failed(&mut self, uuid: Uuid) -> Option<HandOverEnd> {
        let at = self.written.iter().position(|w| w.uuid == uuid)?;
        self.return_at(at)
    }

    /// Take a hand-over back. A turn that was open for it goes to the next one, else closes.
    fn return_at(&mut self, at: usize) -> Option<HandOverEnd> {
        let returned = self.written.remove(at)?;
        if self.is_open(returned.turn) {
            self.now = Turn::Idle;
            self.open_next_written();
        }
        Some(HandOverEnd::Returned(returned.entry))
    }

    /// The CLI goes on with what it was given: the first hand-over left opens its turn (R5).
    fn open_next_written(&mut self) {
        if let Some(next) = self.written.front() {
            self.open(next.turn);
        }
    }

    fn open(&mut self, turn: TurnId) {
        self.now = Turn::InTurn {
            turn,
            interrupt: InterruptAsk::None,
            asks: 0,
        };
    }

    /// What `event` says of the hand-over that opened the turn, before [`Self::on_event`] follows
    /// it. From a CLI that has given no receipt, its answer or its `result` receives the message;
    /// from one that gives them, a `result` without `started` returns it, until a late `started`.
    pub fn before_event(&mut self, event: &StructuredEvent) -> Option<HandOverEnd> {
        let result = matches!(event, StructuredEvent::Result { .. });
        if !result && (self.receipts || !is_answer(event)) {
            return None;
        }
        let at = self.written.iter().position(|w| self.is_open(w.turn))?;
        let opener = self.written.remove(at)?;
        Some(if self.receipts {
            let entry = opener.entry;
            self.overtaken.push(opener);
            HandOverEnd::Returned(entry)
        } else {
            HandOverEnd::Received(opener.entry, Box::new(opener.note))
        })
    }

    /// An interrupt for `turn` (FR-016): write one when `turn` is open and not already asked (an
    /// overdue ask is asked again, FR-015).
    pub fn ask_interrupt(&mut self, turn: TurnId) -> InterruptOutcome {
        match &mut self.now {
            Turn::InTurn {
                turn: open,
                interrupt,
                asks,
            } if *open == turn => match interrupt {
                InterruptAsk::Asked => InterruptOutcome::AlreadyAsked,
                InterruptAsk::None | InterruptAsk::Overdue => {
                    *interrupt = InterruptAsk::Asked;
                    *asks += 1;
                    InterruptOutcome::Write { ask: *asks }
                }
            },
            _ => InterruptOutcome::NotThisTurn,
        }
    }

    /// The deadline of ask `ask` of `turn` passed: `Asked` becomes `Overdue` when that ask is still
    /// the turn's last, so an earlier ask's timer never marks a later one. Whether it changed.
    pub fn overdue(&mut self, turn: TurnId, ask: u32) -> bool {
        match &mut self.now {
            Turn::InTurn {
                turn: open,
                interrupt: interrupt @ InterruptAsk::Asked,
                asks,
            } if *open == turn && *asks == ask => {
                *interrupt = InterruptAsk::Overdue;
                true
            }
            _ => false,
        }
    }

    /// Follow an event the CLI wrote: a `result` ends the open turn, and says which. With messages
    /// sent now left in the CLI, the first one's turn is open from the same moment (#3218 R5).
    pub fn on_event(&mut self, event: &StructuredEvent) -> Option<TurnEnded> {
        if !matches!(event, StructuredEvent::Result { .. }) {
            return None;
        }
        let ended = std::mem::take(&mut self.now);
        self.open_next_written();
        match ended {
            Turn::InTurn {
                turn, interrupt, ..
            } => {
                self.last_ended = Some(turn);
                Some(TurnEnded {
                    turn,
                    interrupted: interrupt != InterruptAsk::None,
                })
            }
            Turn::Idle => None,
        }
    }

    /// The process ended or is restarting: the turn is over. Returns the note to append to the
    /// history when a turn was in progress (FR-014's daemon note), or when the session was idle
    /// and the daemon did not ask for the exit (`requested` false): background work dies with the
    /// process, and the note is how the client learns it (#2232 FR-001).
    pub fn on_exit(&mut self, requested: bool) -> Option<StructuredEvent> {
        self.written.clear();
        self.overtaken.clear();
        let was_in_turn = std::mem::take(&mut self.now) != Turn::Idle;
        (was_in_turn || !requested).then_some(StructuredEvent::TurnEndedWithoutResult)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T1: TurnId = TurnId(1);
    const T2: TurnId = TurnId(2);

    fn result_event() -> StructuredEvent {
        StructuredEvent::Result {
            subtype: "success".into(),
            is_error: false,
            duration_ms: None,
            num_turns: None,
            total_cost_usd: None,
            usage: None,
            result: None,
            session_id: None,
            raw: r#"{"type":"result"}"#.into(),
        }
    }

    fn open(turn: TurnId) -> TurnState {
        let mut state = TurnState::default();
        state.accept(turn, true).expect("idle accepts");
        state
    }

    fn interrupt_of(state: &TurnState) -> Option<InterruptAsk> {
        match state.now() {
            Turn::InTurn { interrupt, .. } => Some(interrupt),
            Turn::Idle => None,
        }
    }

    #[test]
    fn a_message_to_a_stopped_session_is_refused() {
        let mut turn = TurnState::default();
        assert_eq!(turn.accept(T1, false), Err(UserMessageRefusal::NotRunning));
        assert!(turn.is_idle());
    }

    #[test]
    fn a_message_mid_turn_is_refused_and_the_turn_goes_on() {
        let mut turn = open(T1);
        assert_eq!(
            turn.accept(T2, true),
            Err(UserMessageRefusal::TurnInProgress)
        );
        assert_eq!(
            turn.now(),
            Turn::InTurn {
                turn: T1,
                interrupt: InterruptAsk::None,
                asks: 0
            }
        );
    }

    #[test]
    fn blank_text_is_no_longer_the_turns_refusal() {
        // A message of pictures only has no text; `SessionInput::submit` refuses blank drafts.
        let mut turn = TurnState::default();
        assert_eq!(turn.accept(T1, true), Ok(()));
    }

    #[test]
    fn an_accepted_message_opens_a_turn_and_its_result_closes_it() {
        let mut turn = TurnState::default();
        assert_eq!(turn.accept(T1, true), Ok(()));
        assert_eq!(
            turn.now(),
            Turn::InTurn {
                turn: T1,
                interrupt: InterruptAsk::None,
                asks: 0
            }
        );
        assert_eq!(
            turn.on_event(&StructuredEvent::Unrecognised { raw: "{}".into() }),
            None
        );
        assert!(!turn.is_idle(), "only a result ends the turn");
        assert_eq!(
            turn.on_event(&result_event()),
            Some(TurnEnded {
                turn: T1,
                interrupted: false
            })
        );
        assert!(turn.is_idle());
        assert_eq!(turn.last_ended(), Some(T1));
        assert_eq!(turn.accept(T2, true), Ok(()));
    }

    #[test]
    fn a_result_with_no_open_turn_ends_nothing() {
        let mut turn = TurnState::default();
        assert_eq!(turn.on_event(&result_event()), None);
        assert_eq!(turn.last_ended(), None);
    }

    #[test]
    fn an_interrupt_of_the_open_turn_is_written_once() {
        let mut turn = open(T1);
        assert_eq!(turn.ask_interrupt(T1), InterruptOutcome::Write { ask: 1 });
        assert_eq!(interrupt_of(&turn), Some(InterruptAsk::Asked));
        assert_eq!(turn.ask_interrupt(T1), InterruptOutcome::AlreadyAsked);
        assert_eq!(
            turn.on_event(&result_event()),
            Some(TurnEnded {
                turn: T1,
                interrupted: true
            })
        );
    }

    #[test]
    fn an_overdue_interrupt_is_asked_again() {
        let mut turn = open(T1);
        assert_eq!(turn.ask_interrupt(T1), InterruptOutcome::Write { ask: 1 });
        assert!(turn.overdue(T1, 1));
        assert_eq!(interrupt_of(&turn), Some(InterruptAsk::Overdue));
        assert_eq!(turn.ask_interrupt(T1), InterruptOutcome::Write { ask: 2 });
        assert_eq!(interrupt_of(&turn), Some(InterruptAsk::Asked));
    }

    #[test]
    fn an_earlier_asks_timer_never_marks_a_later_ask() {
        let mut turn = open(T1);
        turn.ask_interrupt(T1);
        assert!(turn.overdue(T1, 1));
        turn.ask_interrupt(T1);
        assert!(!turn.overdue(T1, 1), "ask 1's timer fires late");
        assert_eq!(interrupt_of(&turn), Some(InterruptAsk::Asked));
        assert!(!turn.overdue(T2, 2), "another turn's timer");
        assert!(turn.overdue(T1, 2));
    }

    #[test]
    fn overdue_needs_an_ask() {
        let mut turn = open(T1);
        assert!(!turn.overdue(T1, 0));
        assert_eq!(interrupt_of(&turn), Some(InterruptAsk::None));
        let mut idle = TurnState::default();
        assert!(!idle.overdue(T1, 1));
    }

    #[test]
    fn an_interrupt_for_another_turn_or_an_idle_session_changes_nothing() {
        let mut turn = open(T2);
        assert_eq!(turn.ask_interrupt(T1), InterruptOutcome::NotThisTurn);
        assert_eq!(interrupt_of(&turn), Some(InterruptAsk::None));
        let mut idle = TurnState::default();
        assert_eq!(idle.ask_interrupt(T1), InterruptOutcome::NotThisTurn);
        assert!(idle.is_idle());
    }

    #[test]
    fn abandon_closes_an_unwritten_turn_without_ending_one() {
        let mut turn = open(T1);
        turn.abandon();
        assert!(turn.is_idle());
        assert_eq!(turn.last_ended(), None);
    }

    #[test]
    fn an_exit_mid_turn_ends_it_with_a_note_requested_or_not() {
        for requested in [false, true] {
            let mut turn = open(T1);
            assert_eq!(
                turn.on_exit(requested),
                Some(StructuredEvent::TurnEndedWithoutResult)
            );
            assert!(turn.is_idle());
        }
    }

    #[test]
    fn an_idle_exit_adds_a_note_unless_the_daemon_asked_for_it() {
        let mut turn = TurnState::default();
        assert_eq!(
            turn.on_exit(false),
            Some(StructuredEvent::TurnEndedWithoutResult)
        );
        assert_eq!(turn.on_exit(true), None);
        assert!(turn.is_idle());
    }
}
