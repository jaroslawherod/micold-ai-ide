//! Cancel a task in TODO (FR-065). What comes after it is BLOCKED.

use micold_core::coordination::board::{Ending, MoveCause};
use micold_core::platform::protocol::messages::CoordinatorCallError;

use super::Asker;
use crate::coordination::board::{change, judged, Projects};
use crate::coordination::messages::Pointer;
use crate::coordination::queue::QueueEnv;

/// Cancel `task` for `asker`: what it told. A task whose worker is starting ends with that start
/// (`worker_calls::cancel`).
pub fn run(
    env: &QueueEnv<'_>,
    asker: Asker<'_>,
    task: &str,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let (cancelled, pointers, _) = change(env, &Projects::default(), None, |board| {
        asker.queued(board.task(task))?;
        board.end(task, Ending::Cancelled, MoveCause::Cancelled);
        Ok(())
    })?;
    judged(env, cancelled, pointers).map(|((), pointers)| pointers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::Board;

    #[test]
    fn a_task_in_todo_is_cancelled_once_and_a_started_one_never() {
        let board = Board::new();
        let env = board.coordination.queue_env();
        let (started, _) = board.worker("one", "s1");
        for asker in [Asker::User, Asker::Coordinator("c1")] {
            let task = board.task("c1", "two");
            run(&env, asker, &task).unwrap();
            assert_eq!(board.shown(&task)["phase"], "cancelled");
            assert_eq!(run(&env, asker, &task).unwrap_err().code, "task_finished");
            assert_eq!(run(&env, asker, &started).unwrap_err().code, "task_running");
        }
    }
}
