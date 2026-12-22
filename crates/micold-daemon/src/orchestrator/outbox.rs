//! What this process still has to tell after a board change (#2814): events it could not store, and
//! pointers whose caller had nowhere to give them. The tick of the capacity watch works it off, so
//! neither fails the change that was stored.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use micold_core::orchestrator::message::MessageStore;

use super::messages::Pointer;

/// How long a parked pointer waits for its session to be placed, in seconds. Its message stays in
/// the reader's inbox after that.
const PARKED_SECS: i64 = 600;

/// What is left to tell.
#[derive(Debug, Default)]
pub struct Outbox {
    untold: AtomicBool,
    parked: Mutex<Vec<(i64, Pointer)>>,
}

impl Outbox {
    /// Some event was not stored: [`super::board::tell_missed`] tells it again.
    pub fn missed(&self) {
        self.untold.store(true, Ordering::Release);
    }

    /// Whether some event was not stored since the last call.
    pub(super) fn take_missed(&self) -> bool {
        self.untold.swap(false, Ordering::AcqRel)
    }

    /// Keeps `pointers` for the next tick. `since` is when they were made, in Unix seconds.
    pub fn park(&self, since: i64, pointers: impl IntoIterator<Item = Pointer>) {
        let mut parked = self.parked.lock().unwrap_or_else(PoisonError::into_inner);
        for pointer in pointers {
            let same =
                |p: &Pointer| p.coordinator == pointer.coordinator && p.session == pointer.session;
            if !parked.iter().any(|(_, p)| same(p)) {
                parked.push((since, pointer));
            }
        }
    }

    /// Takes the parked pointers whose reader still has one outstanding, each with its `since`.
    pub fn take_parked(&self, messages: &dyn MessageStore, now: i64) -> Vec<(i64, Pointer)> {
        let parked =
            std::mem::take(&mut *self.parked.lock().unwrap_or_else(PoisonError::into_inner));
        parked
            .into_iter()
            .filter(|(since, _)| now - since < PARKED_SECS)
            .filter(|(_, p)| {
                // A store that cannot be read keeps the pointer: typing one too many is harmless.
                messages.list(&p.coordinator).map_or(true, |all| {
                    all.iter().any(|(m, s)| {
                        m.message.to_session == p.session
                            && s.pointer_pending
                            && s.acked_at.is_none()
                    })
                })
            })
            .collect()
    }
}
