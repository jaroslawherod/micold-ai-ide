//! Take away the mark of a task that it runs first (#2956 FR-015).

use micold_core::platform::protocol::messages::CoordinatorCallError;

use crate::coordination::holds::{ordered, OrderedBy, FIRST_REMOVED};
use crate::coordination::messages::Pointer;
use crate::coordination::queue::QueueEnv;

/// Let `task` take its turn again for `by`: what it told. **Blocking.**
pub fn run(
    env: &QueueEnv<'_>,
    by: &OrderedBy,
    task: &str,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    ordered(env, by, task, &FIRST_REMOVED, |b| b.clear_first(task))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::{askers, Board};
    use crate::coordination::operations::run_task_first;

    #[test]
    fn a_first_task_takes_its_turn_again_for_whoever_asks() {
        for by in askers() {
            let board = Board::new();
            let env = board.coordination.queue_env();
            let task = board.task("c1", "one");
            run_task_first::run(&env, &by, &task, &[]).unwrap();
            assert!(env.queue.has_first().unwrap());
            run(&env, &by, &task).unwrap();
            assert!(!env.queue.has_first().unwrap());
        }
    }
}
