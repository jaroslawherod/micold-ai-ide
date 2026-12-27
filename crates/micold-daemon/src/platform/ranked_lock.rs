//! The order in which the daemon's state locks may be taken, checked in debug builds (#3006).
//!
//! Each [`RankedMutex`] has a [`Rank`]. A thread takes locks in rising order only: it may take one
//! whose rank is above every rank it holds. A lock out of order, which could deadlock against a
//! thread doing it the other way round, panics in a debug build, so every test that runs the
//! code checks the order. `docs/development/daemon-state-locks.md` says what each lock holds.

use std::cell::RefCell;
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::sync::{Mutex, MutexGuard};

/// A lock's place in the order: the lower level is taken first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rank {
    pub level: u8,
    pub name: &'static str,
    /// Whether a panic inside a section ends every later use of the lock: its data is the
    /// daemon's session state, which must not be served half-updated.
    fail_fast: bool,
}

/// The ranks of the daemon state's locks, in the order they may be taken.
pub mod ranks {
    use super::Rank;

    const fn rank(level: u8, name: &'static str) -> Rank {
        Rank {
            level,
            name,
            fail_fast: true,
        }
    }

    /// A rank whose lock is taken as it is after a panic: every section leaves its data usable.
    const fn recovering(level: u8, name: &'static str) -> Rank {
        Rank {
            level,
            name,
            fail_fast: false,
        }
    }

    /// One change of a setting at a time.
    pub const SETTING_CHANGE: Rank = recovering(1, "setting change");
    /// One plan-usage offer at a time.
    pub const PLAN_USAGE_OFFER: Rank = recovering(2, "plan usage offer");
    /// The tasks of work orders and what their sessions were given.
    pub const TASK_CREDENTIALS: Rank = recovering(10, "task credentials");
    /// The output of the worktrees' setup commands.
    pub const SETUP: Rank = rank(15, "setup runs");
    /// The catalog and the connected clients.
    pub const CORE: Rank = rank(20, "core");
    /// The live sessions.
    pub const SESSIONS: Rank = rank(30, "sessions");
    /// The map of the sessions' start gates.
    pub const SESSION_GATES: Rank = rank(35, "session gates");
    /// Held and queued input.
    pub const INPUT_QUEUES: Rank = rank(40, "input queues");
    /// Pending permission requests.
    pub const PROMPTS: Rank = rank(50, "permission prompts");
    /// The discovered worktrees and their gates.
    pub const WORKTREES: Rank = rank(60, "worktrees");
}

thread_local! {
    static HELD: RefCell<Vec<Rank>> = const { RefCell::new(Vec::new()) };
}

/// A [`Mutex`] with a place in the lock order.
#[derive(Debug)]
pub struct RankedMutex<T> {
    rank: Rank,
    mutex: Mutex<T>,
}

impl<T> RankedMutex<T> {
    pub fn new(rank: Rank, value: T) -> Self {
        Self {
            rank,
            mutex: Mutex::new(value),
        }
    }

    /// Lock. A lock poisoned by a panic elsewhere panics here too, unless its rank recovers.
    ///
    /// # Panics
    ///
    /// When the lock is poisoned and its rank does not recover, and, in a debug build, when this thread already holds a lock of this rank or a later one.
    #[track_caller]
    pub fn lock(&self) -> RankedGuard<'_, T> {
        let held = Held::enter(self.rank);
        let guard = match self.mutex.lock() {
            Ok(guard) => guard,
            Err(poisoned) if !self.rank.fail_fast => poisoned.into_inner(),
            Err(_) => panic!("{} mutex poisoned", self.rank.name),
        };
        RankedGuard { guard, _held: held }
    }
}

/// This thread's mark that it holds a rank, removed on drop.
#[derive(Debug)]
struct Held {
    rank: Rank,
    /// The mark belongs to the thread that made it.
    _thread: PhantomData<*const ()>,
}

impl Held {
    #[track_caller]
    fn enter(rank: Rank) -> Self {
        if cfg!(debug_assertions) {
            HELD.with(|held| {
                let mut held = held.borrow_mut();
                if let Some(above) = held.iter().find(|h| h.level >= rank.level) {
                    let above = above.name;
                    drop(held);
                    panic!(
                        "lock order: \"{}\" taken while \"{above}\" is held",
                        rank.name
                    );
                }
                held.push(rank);
            });
        }
        Self {
            rank,
            _thread: PhantomData,
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if cfg!(debug_assertions) {
            HELD.with(|held| {
                let mut held = held.borrow_mut();
                if let Some(at) = held.iter().rposition(|h| *h == self.rank) {
                    held.remove(at);
                }
            });
        }
    }
}

/// The lock held; dereferences to the data.
#[derive(Debug)]
pub struct RankedGuard<'a, T> {
    // The mutex is released before the mark goes.
    guard: MutexGuard<'a, T>,
    _held: Held,
}

impl<T> Deref for RankedGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.guard
    }
}

impl<T> DerefMut for RankedGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.guard
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rising_order_is_allowed_and_released_ranks_free_the_way() {
        let core = RankedMutex::new(ranks::CORE, 1);
        let sessions = RankedMutex::new(ranks::SESSIONS, 2);
        {
            let a = core.lock();
            let b = sessions.lock();
            assert_eq!(*a + *b, 3);
        }
        // Released in the other order than taken: still nothing held.
        let a = core.lock();
        let b = sessions.lock();
        drop(a);
        drop(b);
        let _again = core.lock();
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "\"core\" taken while \"sessions\" is held")]
    fn taking_an_earlier_lock_under_a_later_one_panics() {
        let core = RankedMutex::new(ranks::CORE, ());
        let sessions = RankedMutex::new(ranks::SESSIONS, ());
        let _later = sessions.lock();
        let _earlier = core.lock();
    }

    #[test]
    fn a_panic_in_a_section_ends_the_state_locks_and_not_the_recovering_ones() {
        fn poison<T: Send>(lock: &RankedMutex<T>) {
            let panicked = std::thread::scope(|s| {
                s.spawn(|| {
                    let _held = lock.lock();
                    panic!("inside the section");
                })
                .join()
            });
            assert!(panicked.is_err());
        }

        let recovering = RankedMutex::new(ranks::TASK_CREDENTIALS, ());
        poison(&recovering);
        let _still_usable = recovering.lock();

        let core = RankedMutex::new(ranks::CORE, ());
        poison(&core);
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(core.lock()))).is_err()
        );
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "\"core\" taken while \"core\" is held")]
    fn taking_the_same_lock_again_panics_instead_of_deadlocking() {
        let core = RankedMutex::new(ranks::CORE, ());
        let _first = core.lock();
        let _second = core.lock();
    }
}
