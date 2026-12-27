//! What a coordinator or a worker has to read (`read_inbox`, FR-034).

use micold_core::coordination::message::{inbox, StatePatch};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::Value;

use crate::coordination::messages::{inbox_value, internal, Caller, MessageEnv};

/// Acknowledge `acks`, those of them that are `caller`'s own, then list what it did not
/// acknowledge.
pub fn run(
    env: &MessageEnv<'_>,
    caller: &Caller,
    acks: &[String],
) -> Result<Value, CoordinatorCallError> {
    let (coordinator, reader) = match caller {
        Caller::Coordinator { id, .. } => (id.as_str(), None),
        Caller::Worker { unit, session } => (unit.record.coordinator.as_str(), Some(session)),
    };
    let all = env.messages.list(coordinator).map_err(internal)?;
    for id in acks {
        let own = |m: &micold_core::coordination::message::StoredMessage| {
            &m.id == id && m.message.to_session.as_ref() == reader
        };
        if !all.iter().any(|(m, _)| own(m)) {
            continue;
        }
        let patch = StatePatch {
            acked_at: Some(env.now),
            pointer_pending: Some(false),
            ..Default::default()
        };
        env.messages.patch(id, &patch).map_err(internal)?;
    }
    let all = env.messages.list(coordinator).map_err(internal)?;
    let listed = inbox(&all, reader.map(String::as_str));
    Ok(inbox_value(&all, &listed, reader.is_none()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::messages::store_event_for;
    use crate::coordination::operations::fixtures::Board;

    #[test]
    fn a_message_is_acknowledged_by_its_reader_alone() {
        let board = Board::new();
        board.worker("one", "s1");
        let queue = board.coordination.queue_env();
        let env = queue.message_env();
        store_event_for(&env, "c1", Some("s1"), None, "k", "news", "news", "go").unwrap();
        let id = env.messages.list("c1").unwrap()[0].0.id.clone();
        let acked = |caller: &Caller| {
            run(&env, caller, std::slice::from_ref(&id)).unwrap();
            env.messages.list("c1").unwrap()[0].1.acked_at.is_some()
        };
        let coordinator = Caller::Coordinator {
            id: "c1".to_owned(),
            session: "cs".to_owned(),
        };
        let worker = Caller::Worker {
            unit: Box::new(board.unit("s1")),
            session: "s1".to_owned(),
        };
        assert!(!acked(&coordinator));
        assert!(acked(&worker));
    }
}
