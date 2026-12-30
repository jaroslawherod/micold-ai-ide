//! What this process still has to tell after a board change (#2814): events it could not store, and
//! pointers whose caller had nowhere to give them. The tick of the capacity watch works it off, so
//! neither fails the change that was stored.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use micold_core::coordination::message::{MessageState, MessageStore, StatePatch, StoredMessage};

use super::messages::Pointer;

/// How long a worker's parked pointer waits for its session to be placed, in seconds. Its message
/// stays in the reader's inbox after that.
const PARKED_SECS: i64 = 600;

/// What is left to tell.
#[derive(Debug, Default)]
pub struct Outbox {
    untold: AtomicBool,
    /// The pointers of workers.
    parked: Mutex<Vec<(i64, Pointer)>>,
    /// The coordinators that a line may be due for: `coordinator_wakes::watch` judges each on its next
    /// tick (#3230). No line is kept, as its count would be out of date.
    asked: Mutex<BTreeSet<String>>,
    /// The moves into IMPLEMENT, by task and number, that the plan's own call made: the worker did not
    /// wait, and `go_on` leaves them alone (#2903).
    at_once: Mutex<BTreeSet<(String, i64)>>,
}

impl Outbox {
    /// Some event was not stored: [`super::board::tell_missed`] tells it again.
    pub fn missed(&self) {
        self.untold.store(true, Ordering::Release);
    }

    /// The move `seq` of `task` was made by the call that recorded its plan.
    pub(crate) fn note_at_once(&self, task: &str, seq: i64) {
        let mut noted = self.at_once.lock().unwrap_or_else(PoisonError::into_inner);
        noted.insert((task.to_owned(), seq));
    }

    /// The noted moves.
    pub(crate) fn moved_at_once(&self) -> BTreeSet<(String, i64)> {
        let noted = self.at_once.lock().unwrap_or_else(PoisonError::into_inner);
        noted.clone()
    }

    /// Forgets the noted moves `over`.
    pub(crate) fn forget_at_once<'a>(&self, over: impl Iterator<Item = &'a (String, i64)>) {
        let mut noted = self.at_once.lock().unwrap_or_else(PoisonError::into_inner);
        for note in over {
            noted.remove(note);
        }
    }

    /// The parked pointers, as they are, for a test that checks what a change kept.
    #[cfg(test)]
    pub(crate) fn parked(&self) -> Vec<Pointer> {
        let parked = self.parked.lock().unwrap_or_else(PoisonError::into_inner);
        parked.iter().map(|(_, p)| p.clone()).collect()
    }

    /// The coordinators that were asked for and not taken yet.
    #[cfg(test)]
    pub(crate) fn asked(&self) -> Vec<String> {
        let asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.iter().cloned().collect()
    }

    /// Notes that a line may be due for `coordinator`.
    pub(crate) fn ask(&self, coordinator: &str) {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.insert(coordinator.to_owned());
    }

    /// Takes the coordinators that were asked for.
    pub(crate) fn take_asked(&self) -> BTreeSet<String> {
        std::mem::take(&mut *self.asked.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Whether some event was not stored since the last call.
    pub(crate) fn take_missed(&self) -> bool {
        self.untold.swap(false, Ordering::AcqRel)
    }

    /// Keeps `pointers` for the next tick. `since` is when they were made, in Unix seconds. Of a
    /// coordinator's only its coordinator is noted ([`Self::ask`]).
    pub fn park(&self, since: i64, pointers: impl IntoIterator<Item = Pointer>) {
        let mut parked = self.parked.lock().unwrap_or_else(PoisonError::into_inner);
        for pointer in pointers {
            if pointer.session.is_none() {
                self.ask(&pointer.coordinator);
                continue;
            }
            let same =
                |p: &Pointer| p.coordinator == pointer.coordinator && p.session == pointer.session;
            if !parked.iter().any(|(_, p)| same(p)) {
                parked.push((since, pointer));
            }
        }
    }

    /// Whether a pointer for the worker's `session` is parked.
    pub(crate) fn holds(&self, coordinator: &str, session: &str) -> bool {
        let parked = self.parked.lock().unwrap_or_else(PoisonError::into_inner);
        parked
            .iter()
            .any(|(_, p)| p.coordinator == coordinator && p.session.as_deref() == Some(session))
    }

    /// Takes the parked pointers whose reader still has one outstanding, each with its `since`. A
    /// worker's that waited too long is dropped and no longer outstanding, so the reader's next message types
    /// a new one.
    pub fn take_parked(&self, messages: &dyn MessageStore, now: i64) -> Vec<(i64, Pointer)> {
        self.take_due(messages, now).0
    }

    /// [`Self::take_parked`], and the pointers it gave up on just now.
    pub(crate) fn take_due(
        &self,
        messages: &dyn MessageStore,
        now: i64,
    ) -> (Vec<(i64, Pointer)>, Vec<Pointer>) {
        let mut given_up = Vec::new();
        let parked =
            std::mem::take(&mut *self.parked.lock().unwrap_or_else(PoisonError::into_inner));
        let kept = parked
            .into_iter()
            .filter(|(since, p)| {
                // A store that cannot be read keeps the pointer: typing one too many is harmless.
                let Ok(all) = messages.list(&p.coordinator) else {
                    return true;
                };
                let outstanding = outstanding(&all, p.session.as_deref());
                if now - since < PARKED_SECS {
                    return !outstanding.is_empty();
                }
                let dropped = StatePatch {
                    pointer_pending: Some(false),
                    ..Default::default()
                };
                for id in outstanding {
                    if let Err(error) = messages.patch(id, &dropped) {
                        tracing::warn!(%error, "a dropped pointer stays outstanding");
                    }
                }
                given_up.push(p.clone());
                false
            })
            .collect();
        (kept, given_up)
    }
}

/// The unread messages of the reader `session` (`None`: the coordinator) that have a pointer
/// outstanding.
pub(crate) fn outstanding<'a>(
    all: impl IntoIterator<Item = &'a (StoredMessage, MessageState)>,
    session: Option<&str>,
) -> Vec<&'a str> {
    all.into_iter()
        .filter(|(m, s)| {
            m.message.to_session.as_deref() == session && s.pointer_pending && s.acked_at.is_none()
        })
        .map(|(m, _)| m.id.as_str())
        .collect()
}
