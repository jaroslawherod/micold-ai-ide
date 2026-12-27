//! Take the hold of a task away (#2956 FR-011): it goes on once the room it needs is free.

use micold_core::platform::protocol::messages::CoordinatorCallError;

use crate::coordination::holds::{ordered, OrderedBy, RESUME};
use crate::coordination::messages::Pointer;
use crate::coordination::queue::QueueEnv;

/// Resume `task` for `by`: what it told. One without a hold stays as it is. **Blocking.**
pub fn run(
    env: &QueueEnv<'_>,
    by: &OrderedBy,
    task: &str,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    ordered(env, by, task, &RESUME, |b| b.resume(task, env.now))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::{askers, Board};
    use crate::coordination::operations::{cancel_task, hold_task, Asker};

    #[test]
    fn a_task_goes_on_for_whoever_resumes_it_and_one_that_is_over_is_refused_to_both_alike() {
        let board = Board::new();
        let env = board.coordination.queue_env();
        let (kept, over) = (board.task("c1", "one"), board.task("c1", "two"));
        cancel_task::run(&env, Asker::User, &over).unwrap();
        let mut refusals = Vec::new();
        for by in askers() {
            hold_task::run(&env, &by, &kept).unwrap();
            run(&env, &by, &kept).unwrap();
            run(&env, &by, &kept).expect("one without a hold stays as it is");
            assert!(!env.queue.get(&kept).unwrap().unwrap().on_hold());
            refusals.push(run(&env, &by, &over).unwrap_err());
        }
        assert_eq!(refusals[0].code, "task_finished");
        assert_eq!(refusals[0], refusals[1]);
    }
}
