//! The operations under way, at most one per daemon.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use micold_core::platform::cancel::CancelToken;

struct Slot {
    cancel: CancelToken,
    /// Held by a reinstatement's try. Kept in the slot, so whoever finds it held learns by whom
    /// in the same look (#3323).
    for_try: bool,
}

#[derive(Default)]
pub(super) struct Slots(Mutex<HashMap<String, Slot>>);

impl Slots {
    fn held(&self) -> MutexGuard<'_, HashMap<String, Slot>> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Takes the slot of `id`, or says whether a try holds it.
    fn take(&self, id: &str, for_try: bool) -> Result<CancelToken, bool> {
        let mut held = self.held();
        if let Some(slot) = held.get(id) {
            return Err(slot.for_try);
        }
        let cancel = CancelToken::new();
        let slot = Slot {
            cancel: cancel.clone(),
            for_try,
        };
        held.insert(id.to_owned(), slot);
        Ok(cancel)
    }

    /// Takes the slot of `id`; `None` when it is held.
    pub(super) fn reserve(&self, id: &str) -> Option<CancelToken> {
        self.take(id, false).ok()
    }

    /// [`Self::reserve`] for a reinstatement's try.
    pub(super) fn reserve_for_try(&self, id: &str) -> Option<CancelToken> {
        self.take(id, true).ok()
    }

    /// [`Self::reserve`], waiting for a reinstatement's try to give the slot back: it is no
    /// operation of the owner's, so neither they nor a link outcome are turned away for it. Any
    /// other holder (an operation of the owner's, while the daemon waits for its next try) is still
    /// answered at once.
    pub(super) async fn reserve_past_try(&self, id: &str) -> Option<CancelToken> {
        loop {
            match self.take(id, false) {
                Ok(cancel) => return Some(cancel),
                Err(false) => return None,
                Err(true) => tokio::time::sleep(Duration::from_millis(5)).await,
            }
        }
    }

    pub(super) fn release(&self, id: &str) {
        self.held().remove(id);
    }

    /// Cancels what holds the slot of `id`; `false` when nothing does.
    pub(super) fn cancel(&self, id: &str) -> bool {
        self.held()
            .get(id)
            .map(|slot| slot.cancel.cancel())
            .is_some()
    }

    pub(super) fn is_held(&self, id: &str) -> bool {
        self.held().contains_key(id)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    use super::*;

    /// #3323: whenever the slot is found held by a try, the caller gets it after the try, also when
    /// the try ends while the caller looks.
    #[tokio::test]
    async fn a_try_that_ends_at_any_moment_turns_nobody_away() {
        let slots = Slots::default();
        let done = AtomicBool::new(false);
        let mut turned_away = 0;
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    if slots.reserve_for_try("d1").is_some() {
                        slots.release("d1");
                    }
                    std::hint::spin_loop();
                }
            });
            let until = Instant::now() + Duration::from_secs(1);
            while Instant::now() < until && turned_away == 0 {
                // A try holds the slot or nothing does: there is no other holder to be busy with.
                match futures_util::FutureExt::now_or_never(slots.reserve_past_try("d1")) {
                    Some(Some(_)) => slots.release("d1"),
                    Some(None) => turned_away += 1,
                    // It waits for the try.
                    None => {}
                }
            }
            done.store(true, Ordering::Relaxed);
        });
        assert_eq!(turned_away, 0);
    }
}
