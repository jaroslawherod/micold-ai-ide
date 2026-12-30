//! What a coordinator or a worker has to read (`read_inbox`, FR-034).

use micold_core::coordination::message::{self, inbox, MessageState, StatePatch, StoredMessage};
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
        let own = |(m, s): &(StoredMessage, MessageState)| {
            &m.id == id && m.message.to_session.as_ref() == reader && s.withdrawn_at.is_none()
        };
        if !all.iter().any(own) {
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
    if reader.is_none() {
        // What the coordinator was given wakes it no more by itself (#3230 FR-008, FR-012).
        let returned: Vec<String> = all
            .iter()
            .filter(|(m, s)| message::listed(m, s, None))
            .map(|(m, _)| m.id.clone())
            .collect();
        let patch = StatePatch {
            listed_at: Some(env.now),
            ..Default::default()
        };
        env.messages.mark(&returned, &patch).map_err(internal)?;
    }
    Ok(inbox_value(&all, &listed, reader.is_none()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::messages::{store_event, store_worker_event};
    use crate::coordination::operations::fixtures::Board;
    use micold_core::coordination::wake::CoordinatorEvent;

    fn coordinator() -> Caller {
        Caller::Coordinator {
            id: "c1".to_owned(),
            session: "cs".to_owned(),
        }
    }

    #[test]
    fn a_coordinator_gets_every_class_and_each_is_marked_returned() {
        let board = Board::new();
        let queue = board.coordination.queue_env();
        let env = queue.message_env();
        let read = |acks: &[String]| {
            let shown = run(&env, &coordinator(), acks).unwrap();
            shown["events"].as_array().unwrap().len()
        };
        assert_eq!(read(&[]), 0, "an empty inbox is no error");
        for (key, kind) in [
            ("a", CoordinatorEvent::WorkerIdle),
            ("b", CoordinatorEvent::CiFailed),
            ("c", CoordinatorEvent::Compacted),
        ] {
            store_event(&env, "c1", key, kind, "s", "b").unwrap();
        }
        assert_eq!(read(&[]), 3);
        let all = env.messages.list("c1").unwrap();
        assert!(all.iter().all(|(_, s)| s.listed_at == Some(env.now)));
        let withdrawn = StatePatch {
            withdrawn_at: Some(env.now),
            ..Default::default()
        };
        env.messages.patch(&all[0].0.id, &withdrawn).unwrap();
        let ids = [&all[0].0.id, "no such message", &all[1].0.id].map(str::to_owned);
        assert_eq!(read(&ids), 1);
        let all = env.messages.list("c1").unwrap();
        let acked: Vec<bool> = all.iter().map(|(_, s)| s.acked_at.is_some()).collect();
        assert_eq!(
            acked,
            [false, true, false],
            "the withdrawn one stays as it is"
        );
    }

    #[test]
    fn a_coordinator_whose_marks_cannot_be_stored_gets_the_same_messages_next_time() {
        let board = Board::new();
        let queue = board.coordination.queue_env();
        let env = queue.message_env();
        store_event(&env, "c1", "a", CoordinatorEvent::WorkerIdle, "s", "b").unwrap();
        let db = &board.coordination.reservations_db;
        let sql = |s: &str| db.run(sqlx::query(s).execute(db.pool())).unwrap();
        sql("CREATE TRIGGER no_marks BEFORE UPDATE ON message_state \
             BEGIN SELECT RAISE(ABORT, 'no'); END");
        let refused = run(&env, &coordinator(), &[]).unwrap_err();
        assert_eq!(refused.code, "internal");
        sql("DROP TRIGGER no_marks");
        let shown = run(&env, &coordinator(), &[]).unwrap();
        assert_eq!(shown["events"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn a_message_is_acknowledged_by_its_reader_alone() {
        let board = Board::new();
        board.worker("one", "s1");
        let queue = board.coordination.queue_env();
        let env = queue.message_env();
        store_worker_event(&env, "c1", "s1", None, "k", "news", "news", "go").unwrap();
        let id = env.messages.list("c1").unwrap()[0].0.id.clone();
        let acked = |caller: &Caller| {
            run(&env, caller, std::slice::from_ref(&id)).unwrap();
            env.messages.list("c1").unwrap()[0].1.acked_at.is_some()
        };
        let worker = Caller::Worker {
            unit: Box::new(board.unit("s1")),
            session: "s1".to_owned(),
        };
        assert!(!acked(&coordinator()));
        assert!(acked(&worker));
    }
}
