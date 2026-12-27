//! The running workers of a coordinator (`list_sessions`).

use micold_core::coordination::unit::{CoordinatorId, UnitState};
use micold_core::platform::client_api::messages::Snapshot;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::Value;

use super::workers::{unit_row, Workers};
use crate::coordination::coordinator_calls::internal;

/// A row for each running worker of `id`, with its session as `snapshot` has it.
pub fn run(
    workers: Workers<'_>,
    snapshot: &Snapshot,
    id: &CoordinatorId,
) -> Result<Vec<Value>, CoordinatorCallError> {
    let units = workers.units.units().map_err(internal)?;
    Ok(units
        .iter()
        .filter(|u| &u.record.coordinator == id && u.record.state == UnitState::Running)
        .map(|u| unit_row(snapshot, workers.projects, u))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::{listed, Board};

    #[test]
    fn a_coordinator_lists_its_own_running_workers_alone() {
        let board = Board::new();
        board.worker("one", "s1");
        let of = |id: &str| {
            let id = CoordinatorId::new(id);
            board.workers(|workers| run(workers, &listed("s1"), &id).unwrap())
        };
        assert_eq!(of("c1")[0]["ref"], "Shop / one");
        assert_eq!(of("c1")[0]["running"], true);
        assert!(of("c2").is_empty());
    }
}
