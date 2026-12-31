//! A coordinator's queue, and the board of each of its projects (FR-065).

use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};

use crate::coordination::queue::{board_value, loaded, task_value, QueueEnv};

/// The tasks of `coordinator` in order, and the boards of `selection`.
pub fn run(
    env: &QueueEnv<'_>,
    coordinator: &str,
    selection: &[String],
) -> Result<Value, CoordinatorCallError> {
    let loaded = loaded(env)?;
    let mine = loaded
        .tasks
        .iter()
        .filter(|t| t.task.coordinator == coordinator);
    let rows: Vec<Value> = mine.map(|t| task_value(t, &loaded)).collect();
    let boards: Vec<Value> = selection
        .iter()
        .map(|project| board_value(coordinator, project, &loaded))
        .collect();
    Ok(json!({ "tasks": rows, "boards": boards }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::Board;

    #[test]
    fn a_coordinator_reads_its_own_tasks_in_order_and_the_boards_it_selects() {
        let board = Board::new();
        let mine = [board.task("c1", "one"), board.task("c1", "two")];
        board.task("c2", "theirs");
        let read = run(&board.coordination.queue_env(), "c1", &["p".to_owned()]).unwrap();
        let ids: Vec<&Value> = read["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| &t["id"])
            .collect();
        assert_eq!(ids, [&mine[0], &mine[1]]);
        assert_eq!(read["boards"].as_array().unwrap().len(), 1);
    }
}
