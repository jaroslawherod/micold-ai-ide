//! A coordinator closes a worker it is done with (`close_unit`, FR-026): its place is free.

use micold_core::coordination::unit::UnitState;
use micold_core::platform::protocol::messages::CoordinatorCallError;

use crate::coordination::messages::{internal, not_found, MessageEnv};

/// Close the unit of coordinator `id` that `session` names, by its session or by its own id: that is
/// all that `list_queue` and `item_blocked` name of a worker that stopped, and closing it is how its
/// item ends (#2814 FR-036).
pub fn run(env: &MessageEnv<'_>, id: &str, session: &str) -> Result<(), CoordinatorCallError> {
    let mut units = env.units.units().map_err(internal)?.into_iter();
    let unit = units
        .find(|u| {
            u.record.coordinator.as_str() == id
                && (u.session_id.as_deref() == Some(session) || u.record.id.as_str() == session)
        })
        .ok_or_else(|| not_found("unit of this coordinator"))?;
    env.units
        .set_state(&unit.record.id, UnitState::Done)
        .map_err(internal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::Board;

    #[test]
    fn a_coordinator_closes_its_own_unit_by_its_session_or_its_id() {
        let board = Board::new();
        let (_, first) = board.worker("one", "s1");
        board.worker("two", "s2");
        let queue = board.coordination.queue_env();
        let env = queue.message_env();
        assert_eq!(run(&env, "c2", "s2").unwrap_err().code, "not_found");
        run(&env, "c1", &first).unwrap();
        run(&env, "c1", "s2").unwrap();
        for session in ["s1", "s2"] {
            assert_eq!(board.unit(session).record.state, UnitState::Done);
        }
    }
}
