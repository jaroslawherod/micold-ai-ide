//! Set or clear the task that another one comes after (FR-061).

use micold_core::coordination::queue::edge_check;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::Value;

use super::Asker;
use crate::coordination::board::{change, judged, Projects};
use crate::coordination::messages::Pointer;
use crate::coordination::queue::{one_value, refusal, tasks_of, QueueEnv};
use crate::coordination::queue_store::StoredTask;

/// What is said of an edge that cannot be.
pub(super) const NO_EDGE: &str =
    "after must name a task of your queue that does not wait for this one";

/// Let `task` of `coordinator` come after `after`, or after none: the task, and what it told.
pub fn run(
    env: &QueueEnv<'_>,
    coordinator: &str,
    selection: &[String],
    task: &str,
    after: Option<&str>,
) -> Result<(Value, Vec<Pointer>), CoordinatorCallError> {
    let projects = Projects::of(coordinator, selection);
    // Judged under the lock of the board: two edges set at once could make a cycle.
    let (set, pointers, _) = change(env, &projects, None, |b| {
        Asker::Coordinator(coordinator).open(b.task(task))?;
        if let Some(a) = after {
            let mine = b.tasks.iter().filter(|t| t.task.coordinator == coordinator);
            let mine: Vec<StoredTask> = mine.cloned().collect();
            edge_check(&tasks_of(&mine), Some(task), a).map_err(|e| refusal(e.code(), NO_EDGE))?;
        }
        b.set_after(task, after);
        Ok::<_, CoordinatorCallError>(())
    })?;
    let ((), pointers) = judged(env, set, pointers)?;
    Ok((one_value(env, task)?, pointers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::Board;

    #[test]
    fn an_edge_to_a_task_of_the_queue_is_set_and_one_that_makes_a_circle_is_not() {
        let board = Board::new();
        let env = board.coordination.queue_env();
        let (a, b) = (board.task("c1", "one"), board.task("c1", "two"));
        let set = |task: &str, after| run(&env, "c1", &["p".to_owned()], task, after);
        assert_eq!(set(&b, Some(&a)).unwrap().0["after"], *a);
        assert_eq!(set(&a, Some(&b)).unwrap_err().message, NO_EDGE);
        assert_eq!(set(&b, None).unwrap().0["after"], Value::Null);
    }
}
