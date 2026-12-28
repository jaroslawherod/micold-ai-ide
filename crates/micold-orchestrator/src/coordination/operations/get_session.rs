//! One worker of a coordinator, also one that ended (`get_session`).

use micold_core::coordination::message::{MessageKind, MessageStore};
use micold_core::coordination::unit::{CoordinatorId, StoredUnit};
use micold_core::platform::client_api::messages::Snapshot;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};

use super::workers::{unit_row, Workers};
use crate::coordination::holds::Named;
use crate::coordination::messages::internal;
use crate::coordination::outbox::{outstanding, Outbox};
use crate::coordination::queue_store::SqlQueueStore;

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

/// How far each answer to the worker of `unit` got, oldest first (#2899): `read` when the worker
/// acknowledged it, `parked` while its session is parked or on hold, `queued` while its pointer
/// waits to be typed again, `typed` when a pointer reached the session, `undelivered` when the
/// runtime gave up: the answer stays in the worker's inbox.
pub fn answers(
    messages: &dyn MessageStore,
    outbox: &Outbox,
    queue: Option<&SqlQueueStore>,
    unit: &StoredUnit,
) -> Result<Value, CoordinatorCallError> {
    let coordinator = unit.record.coordinator.as_str();
    let all = messages.list(coordinator).map_err(internal)?;
    let held = match (queue, unit.session_id.as_deref()) {
        (Some(queue), Some(session)) => queue
            .held_worker(Named::Session(session))
            .map_err(internal)?
            .is_some(),
        _ => false,
    };
    let rows = all.iter().filter_map(|(answer, state)| {
        let of_unit = answer.message.unit.as_deref() == Some(unit.record.id.as_str());
        // One with no reader came after the worker's done: it is the coordinator's notice.
        let session = answer.message.to_session.as_deref()?;
        if answer.message.kind != MessageKind::Answer || !of_unit {
            return None;
        }
        let delivery = if state.acked_at.is_some() {
            "read"
        } else if unit.is_parked() || held {
            "parked"
        } else if outbox.holds(coordinator, session) {
            "queued"
        } else if outstanding(&all, Some(session)).is_empty() {
            "undelivered"
        } else {
            "typed"
        };
        let question = all
            .iter()
            .find(|(m, _)| Some(&m.id) == answer.message.reply_to.as_ref());
        let request_id = question.map(|(q, _)| q.message.request_id.as_str());
        Some(json!({ "request_id": request_id, "delivery": delivery }))
    });
    Ok(Value::Array(rows.collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::{ask, listed, Board};
    use crate::coordination::operations::{answer_question, close_unit};
    use micold_core::coordination::message::{MessageKind, StatePatch};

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

    #[test]
    fn a_worker_says_how_far_each_answer_to_it_got() {
        let board = Board::new();
        board.worker("one", "s1");
        ask(&board, "s1", "r1").unwrap();
        let env = board.coordination.queue_env();
        let (_, pointer) = answer_question::by_coordinator(&env, "c1", "cs", "r1", "yes").unwrap();
        let unit = board.unit("s1");
        let outbox = &board.coordination.outbox;
        let delivery = |unit: &_| {
            let queue = Some(env.queue);
            let listed = answers(env.messages, outbox, queue, unit).unwrap();
            assert_eq!(listed[0]["request_id"], "r1");
            listed[0]["delivery"].as_str().unwrap().to_owned()
        };
        assert_eq!(delivery(&unit), "typed");
        outbox.park(env.now, pointer);
        assert_eq!(delivery(&unit), "queued");
        outbox.take_parked(env.messages, env.now);
        let all = env.messages.list("c1").unwrap();
        let answer = all
            .iter()
            .find(|(m, _)| m.message.kind == MessageKind::Answer);
        let id = answer.unwrap().0.id.clone();
        let dropped = StatePatch {
            pointer_pending: Some(false),
            ..Default::default()
        };
        env.messages.patch(&id, &dropped).unwrap();
        assert_eq!(delivery(&unit), "undelivered");
        let queue = &board.coordination.queue;
        queue.park_unit(&unit.record.id, env.now).unwrap();
        let unit = board.unit("s1");
        assert_eq!(delivery(&unit), "parked");
        let read = StatePatch {
            acked_at: Some(env.now),
            ..Default::default()
        };
        env.messages.patch(&id, &read).unwrap();
        assert_eq!(delivery(&unit), "read");
    }
}
