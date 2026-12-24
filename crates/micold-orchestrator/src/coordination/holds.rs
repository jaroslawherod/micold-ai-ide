//! Tasks on hold and tasks that run first (#2956): what is stored of an order and who gave it.

use micold_core::coordination::board::{FirstMark, Item, StartState};
use serde::{Deserialize, Serialize};

use super::beside_store::LastStart;
use super::board_store::Loaded;
use super::queue_store::StoredTask;

/// Who put a task on hold, resumed it or marked it first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum OrderedBy {
    /// A user.
    User {
        /// Their id.
        user: String,
        /// The name shown.
        name: String,
    },
    /// The task's coordinator, for the user it talks to.
    Coordinator {
        /// Its id.
        coordinator: String,
    },
}

/// The hold of a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hold {
    /// Since when, Unix seconds.
    pub at: i64,
    /// Who gave it.
    pub by: OrderedBy,
    /// The task that was run first with it.
    pub for_task: Option<String>,
}

/// The mark of a task that runs first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct First {
    /// The highest goes before the others.
    pub order: u64,
    /// Since when, Unix seconds.
    pub at: i64,
    /// Who gave it.
    pub by: OrderedBy,
}

/// What the worker is told about a hold once its task goes on (research R7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoldNote {
    /// Since when it was on hold, Unix seconds.
    pub held_at: i64,
    /// Who gave the hold.
    pub by: OrderedBy,
    /// When it was resumed, Unix seconds.
    pub resumed_at: Option<i64>,
    /// Whether the hold cut off a turn.
    pub cut_off: bool,
}

impl Loaded {
    /// Puts the open task `id` on hold: its slot is free, its mark is gone. Whether anything
    /// changed; a held task stays as it is.
    pub fn hold(&mut self, id: &str, by: &OrderedBy, for_task: Option<&str>, now: i64) -> bool {
        if !self.item_mut(id).is_some_and(Item::hold) {
            return false;
        }
        self.ordered(id, |t| {
            t.first = None;
            t.hold = Some(Hold {
                at: now,
                by: by.clone(),
                for_task: for_task.map(str::to_owned),
            });
            if t.unit.is_some() {
                // One that was held again before its worker was told of the first hold.
                let cut_off = t.hold_note.as_ref().is_some_and(|n| n.cut_off);
                t.hold_note = Some(HoldNote {
                    held_at: now,
                    by: by.clone(),
                    resumed_at: None,
                    cut_off,
                });
            }
        });
        true
    }

    /// Takes the hold of `id` away. Whether it had one.
    pub fn resume(&mut self, id: &str, now: i64) -> bool {
        if !self.item_mut(id).is_some_and(|i| i.resume(now)) {
            return false;
        }
        self.ordered(id, |t| {
            t.hold = None;
            if let Some(note) = &mut t.hold_note {
                note.resumed_at = Some(now);
            }
        });
        true
    }

    /// Makes the open task `id` the one marked first last, resumed when it was on hold and with a
    /// failed start forgotten.
    pub fn run_first(&mut self, id: &str, by: &OrderedBy, now: i64) {
        self.resume(id, now);
        let marks = self.tasks.iter().filter_map(|t| t.first.as_ref());
        let order = marks.map(|f| f.order).max().unwrap_or(0) + 1;
        let Some(item) = self.item_mut(id).filter(|i| i.open().is_some()) else {
            return;
        };
        item.first = Some(FirstMark { order });
        if item.start == StartState::Failed {
            item.start = StartState::Ready;
        }
        self.ordered(id, |t| {
            t.first = Some(First {
                order,
                at: now,
                by: by.clone(),
            });
            t.held = false;
            if t.last_start == Some(LastStart::Failed) {
                (t.last_start, t.start_cause) = (None, None);
            }
        });
    }

    /// Takes the first mark of `id` away. Whether it had one.
    pub fn clear_first(&mut self, id: &str) -> bool {
        let had = self.item_mut(id).and_then(|i| i.first.take()).is_some();
        if had {
            self.ordered(id, |t| t.first = None);
        }
        had
    }

    /// Changes the stored task `id` for one order of a person.
    fn ordered(&mut self, id: &str, change: impl FnOnce(&mut StoredTask)) {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.task.id == id) {
            t.orders += 1;
            change(t);
        }
    }
}
