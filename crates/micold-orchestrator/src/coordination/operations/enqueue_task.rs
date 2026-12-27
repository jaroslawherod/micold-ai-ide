//! Put a task into a coordinator's queue (FR-060). It starts nothing; one that comes after a task
//! that ended without being done is BLOCKED at once (FR-061).

use micold_core::coordination::queue::{Enqueue, EnqueueRefusal};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::Value;

use crate::coordination::board::{advance, Projects};
use crate::coordination::messages::Pointer;
use crate::coordination::queue::{internal, one_value, refusal, QueueEnv};

/// The task to put into the queue.
pub struct NewTask<'a> {
    /// The project as the coordinator named it.
    pub named: &'a str,
    /// Its identity.
    pub project: &'a str,
    pub title: &'a str,
    pub brief: &'a str,
    pub after: Option<&'a str>,
    /// The label of a repository of the project, and the number (FR-020).
    pub issue: Option<(&'a str, u64)>,
}

/// Enqueue `new` for `coordinator`, whose projects are `selection`: the task, and what it told.
pub fn run(
    env: &QueueEnv<'_>,
    coordinator: &str,
    selection: &[String],
    new: &NewTask<'_>,
) -> Result<(Value, Vec<Pointer>), CoordinatorCallError> {
    let enqueue = Enqueue {
        project: new.project,
        title: new.title,
        brief: new.brief,
        after: new.after,
    };
    let made = env
        .queue
        .enqueue_for_issue(coordinator, enqueue, new.issue, selection, env.now)
        .map_err(internal)?
        .map_err(|refused| refusal(refused.code(), why(&refused, new.named)))?;
    let pointers = advance(env, &Projects::of(coordinator, selection))?;
    Ok((one_value(env, &made.task.id)?, pointers))
}

fn why(refused: &EnqueueRefusal, named: &str) -> String {
    match refused {
        EnqueueRefusal::ProjectNotAssigned(p) => {
            format!("project {named} ({p}) is not in your selection; ask the user to add it")
        }
        EnqueueRefusal::EmptyBrief => "brief must not be blank".to_owned(),
        EnqueueRefusal::TooLarge => {
            "the brief is over 16 KiB or the title over 200 bytes".to_owned()
        }
        EnqueueRefusal::QueueFull => "the queue holds 200 unfinished tasks".to_owned(),
        EnqueueRefusal::Edge(_) => super::set_task_after::NO_EDGE.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::Board;

    #[test]
    fn a_task_waits_in_todo_and_one_of_a_project_not_selected_is_refused() {
        let board = Board::new();
        let task = board.task("c1", "one");
        assert_eq!(board.shown(&task)["phase"], "todo");

        let env = board.coordination.queue_env();
        let new = |project, brief| NewTask {
            named: "Shop",
            project,
            title: "two",
            brief,
            after: None,
            issue: None,
        };
        for (project, brief, code) in [
            ("q", "go", "project_not_assigned"),
            ("p", " ", "empty_brief"),
        ] {
            let refused = run(&env, "c1", &["p".to_owned()], &new(project, brief)).unwrap_err();
            assert_eq!(refused.code, code);
        }
    }
}
