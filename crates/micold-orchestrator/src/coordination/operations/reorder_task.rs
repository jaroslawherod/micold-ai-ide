//! Move a task in TODO to another position of its queue (FR-065). Starts nothing.

use micold_core::coordination::queue::{reorder, StartRefusal};
use micold_core::platform::protocol::messages::CoordinatorCallError;

use super::Asker;
use crate::coordination::queue::{internal, start_refusal, tasks_of, QueueEnv};

/// Move `task` to `position` for `asker`; past the end is the end.
pub fn run(
    env: &QueueEnv<'_>,
    asker: Asker<'_>,
    task: &str,
    position: usize,
) -> Result<(), CoordinatorCallError> {
    let stored = env.queue.get(task).map_err(internal)?;
    let coordinator = &asker.queued(stored.as_ref())?.task.coordinator;
    let queue = env.queue.list(Some(coordinator)).map_err(internal)?;
    let moves = reorder(&tasks_of(&queue), task, position)
        .ok_or_else(|| start_refusal(&StartRefusal::UnknownTask))?;
    env.queue.set_held(task, false).map_err(internal)?;
    env.queue.set_positions(&moves).map_err(internal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::Board;

    #[test]
    fn a_task_in_todo_moves_in_its_own_queue_and_a_started_one_does_not() {
        let board = Board::new();
        let (first, second) = (board.task("c1", "one"), board.task("c1", "two"));
        let env = board.coordination.queue_env();
        run(&env, Asker::User, &second, 0).unwrap();
        let order = env.queue.list(Some("c1")).unwrap();
        assert_eq!(order[0].task.id, second);
        run(&env, Asker::Coordinator("c1"), &second, 99).unwrap();
        assert_eq!(env.queue.list(Some("c1")).unwrap()[0].task.id, first);

        let (started, _) = board.worker("three", "s1");
        for asker in [Asker::User, Asker::Coordinator("c1")] {
            let refused = run(&env, asker, &started, 0).unwrap_err();
            assert_eq!(refused.code, "task_running");
        }
    }
}
