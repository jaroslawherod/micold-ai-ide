//! Whether the worker of a task here fixes failed checks and conflicts without asking (#3072): held
//! in memory with the task whose order said so, for its instructions, and dropped when the task ends.
//! Never written to disk: after a restart the orders that are sent again carry it.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The values held, by task (`K` is its id: platform code imports no domain). The text of the
/// project's implementation rules (#3160) is held the same way, as `V`.
pub struct HeldFixRules<K, V = bool>(Mutex<HashMap<K, V>>);

impl<K, V> Default for HeldFixRules<K, V> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<K: Clone + Eq + std::hash::Hash, V: Clone> HeldFixRules<K, V> {
    fn locked(&self) -> MutexGuard<'_, HashMap<K, V>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Hold what the latest order of `task` said, which is nothing when it had no value.
    pub fn hold(&self, task: &K, value: Option<V>) {
        let mut held = self.locked();
        match value {
            Some(value) => held.insert(task.clone(), value),
            None => held.remove(task),
        };
    }

    /// The value of `task`; none when no order said one.
    pub fn of(&self, task: &K) -> Option<V> {
        self.locked().get(task).cloned()
    }

    /// Drop what `task` held.
    pub fn end(&self, task: &K) {
        self.locked().remove(task);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_later_order_replaces_the_value_and_one_without_it_removes_it() {
        let held = HeldFixRules::default();
        let (task, other) = ("a", "b");
        held.hold(&task, Some(false));
        assert_eq!((held.of(&task), held.of(&other)), (Some(false), None));
        held.hold(&task, Some(true));
        assert_eq!(held.of(&task), Some(true));
        held.hold(&task, None);
        assert_eq!(held.of(&task), None);
    }

    #[test]
    fn the_end_of_a_task_drops_its_value_only() {
        let held = HeldFixRules::default();
        let (task, other) = ("a", "b");
        held.hold(&task, Some(false));
        held.hold(&other, Some(false));
        held.end(&task);
        assert_eq!((held.of(&task), held.of(&other)), (None, Some(false)));
    }
}
