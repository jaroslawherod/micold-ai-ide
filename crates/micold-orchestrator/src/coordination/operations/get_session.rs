//! One worker of a coordinator, also one that ended (`get_session`).

use micold_core::coordination::unit::CoordinatorId;
use micold_core::platform::client_api::messages::Snapshot;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::Value;

use super::workers::{unit_row, Workers};

/// The row of the worker of `id` that `target` names.
pub fn run(
    workers: Workers<'_>,
    snapshot: &Snapshot,
    id: &CoordinatorId,
    target: &str,
) -> Result<Value, CoordinatorCallError> {
    let unit = workers.named(id, target)?;
    Ok(unit_row(snapshot, workers.projects, &unit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::close_unit;
    use crate::coordination::operations::fixtures::{listed, Board};

    #[test]
    fn a_worker_is_read_by_its_session_or_its_ref_also_when_it_ended() {
        let board = Board::new();
        board.worker("one", "s1");
        let get = |id: &str, target: &str| {
            let id = CoordinatorId::new(id);
            board.workers(|workers| run(workers, &listed("s1"), &id, target))
        };
        assert_eq!(get("c1", "s1").unwrap()["state"], "running");
        close_unit::run(&board.coordination.queue_env().message_env(), "c1", "s1").unwrap();
        assert_eq!(get("c1", "Shop / one").unwrap()["state"], "done");
        assert_eq!(get("c2", "Shop / one").unwrap_err().code, "not_found");
    }
}
