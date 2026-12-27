//! Put a task on hold (#2956 FR-001): its worker stops, and only an order takes the hold away.

use micold_core::platform::protocol::messages::CoordinatorCallError;

use crate::coordination::holds::{ordered, OrderedBy, HOLD};
use crate::coordination::messages::Pointer;
use crate::coordination::queue::QueueEnv;

/// Put `task` on hold for `by`: what it told. A held one stays as it is. **Blocking.**
pub fn run(
    env: &QueueEnv<'_>,
    by: &OrderedBy,
    task: &str,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    ordered(env, by, task, &HOLD, |b| b.hold(task, by, None, env.now))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::holds::{guard, Named};
    use crate::coordination::operations::fixtures::{askers, Board};
    use crate::coordination::operations::resume_task;

    #[test]
    fn whoever_puts_a_task_on_hold_nothing_starts_its_worker() {
        for by in askers() {
            let board = Board::new();
            let env = board.coordination.queue_env();
            let (task, unit) = board.worker("one", "s1");
            run(&env, &by, &task).unwrap();
            let refused = guard(env.queue, env.units, Named::Unit(&unit)).unwrap_err();
            assert_eq!(refused.code, "on_hold");
            run(&env, &by, &task).expect("a held one stays as it is");
            resume_task::run(&env, &by, &task).unwrap();
            assert!(!env.queue.get(&task).unwrap().unwrap().on_hold());
        }
    }
}
