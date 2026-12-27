//! The plan of an item does not hold (`report_plan_invalid`, #2814 FR-006): it goes back to PLAN.

use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::Value;

use crate::coordination::board::{self, PlanOf};
use crate::coordination::holds::worker_may_act;
use crate::coordination::messages::Pointer;
use crate::coordination::queue::QueueEnv;

/// Send the item `of` back for `reason`: where it is now, and what that told. A worker says it of
/// its own item, and not while that is on hold; a coordinator of a task of its queue.
pub fn run(
    env: &QueueEnv<'_>,
    of: PlanOf<'_>,
    reason: &str,
) -> Result<(Value, Vec<Pointer>), CoordinatorCallError> {
    if let PlanOf::Unit(unit) = of {
        worker_may_act(env.queue, unit)?;
    }
    board::plan_invalid(env, of, reason)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::Board;
    use crate::coordination::operations::record_plan;

    #[test]
    fn a_worker_and_its_coordinator_send_an_item_back_and_another_coordinator_does_not() {
        let board = Board::new();
        let env = board.coordination.queue_env();
        let (task, unit) = board.worker("one", "s1");
        let of = |coordinator| PlanOf::Task {
            coordinator,
            task: &task,
        };
        for by in [PlanOf::Unit(&unit), of("c1")] {
            record_plan::run(&env, &unit, "do it").unwrap();
            assert_eq!(
                run(&env, by, "it does not hold").unwrap().0["phase"],
                "plan"
            );
        }
        assert_eq!(run(&env, of("c2"), "no").unwrap_err().code, "unknown_task");
    }
}
