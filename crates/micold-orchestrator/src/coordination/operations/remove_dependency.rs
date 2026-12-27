//! Take away what a BLOCKED task comes after (`remove_task_dependency`, #2814 FR-017, FR-053).

use micold_core::coordination::board::BlockCause;
use micold_core::platform::protocol::messages::CoordinatorCallError;

use super::Asker;
use crate::coordination::board::{change, judged, Projects};
use crate::coordination::messages::Pointer;
use crate::coordination::queue::{refusal, QueueEnv};

/// Let `task` come after none: what it told. Only a user asks it.
pub fn run(env: &QueueEnv<'_>, task: &str) -> Result<Vec<Pointer>, CoordinatorCallError> {
    // The edge and the mark it made go in one transaction: a reader never sees one without the
    // other.
    let (removed, pointers, _) = change(env, &Projects::default(), None, |b| {
        let t = Asker::User.named(b.task(task))?;
        if !t.blocks().contains(&BlockCause::Dependency) {
            return Err(refusal(
                "not_blocked",
                "the task is not blocked by the task it comes after",
            ));
        }
        b.set_after(task, None);
        Ok(())
    })?;
    judged(env, removed, pointers).map(|((), pointers)| pointers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::Board;
    use crate::coordination::operations::{cancel_task, set_task_after};

    #[test]
    fn only_a_task_that_its_edge_blocks_loses_the_edge() {
        let board = Board::new();
        let env = board.coordination.queue_env();
        let (a, b) = (board.task("c1", "one"), board.task("c1", "two"));
        set_task_after::run(&env, "c1", &["p".to_owned()], &b, Some(&a)).unwrap();
        assert_eq!(
            run(&env, &b).unwrap_err().code,
            "not_blocked",
            "it only waits"
        );
        cancel_task::run(&env, Asker::User, &a).unwrap();
        run(&env, &b).unwrap();
        assert_eq!(run(&env, &b).unwrap_err().code, "not_blocked");
        assert_eq!(run(&env, "none").unwrap_err().code, "not_found");
    }
}
