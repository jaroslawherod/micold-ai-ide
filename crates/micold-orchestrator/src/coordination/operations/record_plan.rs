//! A worker records its plan (`record_plan`, #2814 FR-021): it goes on when there is room.

use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::Value;

use crate::coordination::board;
use crate::coordination::holds::worker_may_act;
use crate::coordination::messages::Pointer;
use crate::coordination::queue::QueueEnv;

/// Record `plan` of the worker `unit`: where its item is now, and what that told. Refused while its
/// task is on hold.
pub fn run(
    env: &QueueEnv<'_>,
    unit: &str,
    plan: &str,
) -> Result<(Value, Vec<Pointer>), CoordinatorCallError> {
    worker_may_act(env.queue, unit)?;
    board::record_plan(env, unit, plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::{askers, Board};
    use crate::coordination::operations::hold_task;

    #[test]
    fn a_plan_moves_the_item_on_and_one_of_a_worker_on_hold_is_refused() {
        let board = Board::new();
        let env = board.coordination.queue_env();
        let ((_, one), (task, two)) = (board.worker("one", "s1"), board.worker("two", "s2"));
        assert_eq!(run(&env, &one, "do it").unwrap().0["phase"], "implement");
        hold_task::run(&env, &askers()[0], &task).unwrap();
        assert_eq!(run(&env, &two, "do it").unwrap_err().code, "on_hold");
    }
}
