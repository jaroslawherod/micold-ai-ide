//! Whether the worker of a task here fixes failed checks and conflicts without asking (#3072): held
//! in memory with the task whose order said so, for its instructions, and dropped when the task ends.
//! Never written to disk: after a restart the orders that are sent again carry it.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use micold_core::coordination::work_order::TaskId;

/// The values held, by task.
#[derive(Default)]
pub struct HeldFixRules(Mutex<HashMap<TaskId, bool>>);

impl HeldFixRules {
    fn locked(&self) -> MutexGuard<'_, HashMap<TaskId, bool>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Hold what the latest order of `task` said, which is nothing when it had no value.
    pub fn hold(&self, task: &TaskId, value: Option<bool>) {
        let mut held = self.locked();
        match value {
            Some(value) => held.insert(task.clone(), value),
            None => held.remove(task),
        };
    }

    /// The value of `task`; none when no order said one.
    pub fn of(&self, task: &TaskId) -> Option<bool> {
        self.locked().get(task).copied()
    }

    /// Drop what `task` held.
    pub fn end(&self, task: &TaskId) {
        self.locked().remove(task);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_later_order_replaces_the_value_and_one_without_it_removes_it() {
        let held = HeldFixRules::default();
        let (task, other) = (TaskId::new("a"), TaskId::new("b"));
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
        let (task, other) = (TaskId::new("a"), TaskId::new("b"));
        held.hold(&task, Some(false));
        held.hold(&other, Some(false));
        held.end(&task);
        assert_eq!((held.of(&task), held.of(&other)), (None, Some(false)));
    }
}
