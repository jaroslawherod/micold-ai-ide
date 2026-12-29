//! Type a text of a coordinator into a worker's session (`send_session_input`). A worker whose task
//! is on hold reads it when the task goes on (#2956).

use micold_core::coordination::message::MessageStore;
use micold_core::coordination::unit::{CoordinatorId, StoredUnit};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};
use tokio::runtime::Handle;

use super::workers::{no_session, running, session_place, session_refusal, unit_ref, Workers};
use crate::coordination::board_sessions::guard_done;
use crate::coordination::daemons::SendPrompt;
use crate::coordination::holds::{read_later, waits_code};
use crate::coordination::messages::{store_event_for, MessageEnv};

/// Send `text` to the worker of `id` that `target` names; `messages` keeps it for one on hold.
/// **Blocking.**
#[allow(clippy::too_many_arguments)]
pub fn run(
    host: &dyn SendPrompt,
    handle: &Handle,
    workers: Workers<'_>,
    messages: Option<&dyn MessageStore>,
    id: &CoordinatorId,
    target: &str,
    text: &str,
    now: i64,
) -> Result<Value, CoordinatorCallError> {
    let unit = running(workers.named(id, target)?)?;
    if let Some(queue) = workers.queue {
        guard_done(queue, workers.units, unit.record.id.as_str())?;
    }
    if let Err(refused) = workers.awake(&unit) {
        let (Some(code), Some(messages)) = (waits_code(&refused), messages) else {
            return Err(refused);
        };
        return keep_input(workers, messages, &unit, text, code, now);
    }
    let snapshot = handle.block_on(host.list());
    let (session, _, _) = session_place(&snapshot, &unit, workers.lost)?;
    handle
        .block_on(host.send_prompt(&unit.daemon, &session, text))
        .map_err(session_refusal)?;
    Ok(json!({ "ref": unit_ref(workers.projects, &unit), "session": session }))
}

/// The event of a worker with what its coordinator typed while its task was on hold (#2956).
const SESSION_INPUT_EVENT: &str = "session_input";

/// Keeps `text`, which the coordinator typed for `unit`, whose task waits as `code` says: it reads it
/// when the task goes on.
fn keep_input(
    workers: Workers<'_>,
    messages: &dyn MessageStore,
    unit: &StoredUnit,
    text: &str,
    code: &str,
    now: i64,
) -> Result<Value, CoordinatorCallError> {
    let Some(session) = unit.session_id.as_deref() else {
        return Err(no_session(false));
    };
    let menv = MessageEnv {
        messages,
        units: workers.units,
        now,
    };
    // Its pointer is typed by the resume.
    store_event_for(
        &menv,
        unit.record.coordinator.as_str(),
        Some(session),
        Some(unit.record.id.as_str()),
        &uuid::Uuid::new_v4().to_string(),
        SESSION_INPUT_EVENT,
        "your coordinator wrote while your task was on hold",
        text,
    )?;
    let mut value = json!({
        "ref": unit_ref(workers.projects, unit),
        "session": session,
    });
    read_later(&mut value, code);
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::{askers, Board, Typist};
    use crate::coordination::operations::hold_task;

    #[test]
    fn a_worker_reads_the_text_now_or_when_its_task_goes_on() {
        let board = Board::new();
        let (task, _) = board.worker("one", "s1");
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (host, id) = (Typist::new("s1"), CoordinatorId::new("c1"));
        let env = board.coordination.queue_env();
        let send = |text| {
            let messages = Some(env.messages);
            board.workers(|w| run(&host, runtime.handle(), w, messages, &id, "s1", text, 1_000))
        };
        assert_eq!(send("go").unwrap()["session"], "s1");
        hold_task::run(&env, &askers()[1], &task).unwrap();
        assert_eq!(send("later").unwrap()["on_hold"], true);
        assert_eq!(host.typed(), ["s1: go"]);
        let kept = env.messages.list("c1").unwrap();
        assert!(kept.iter().any(|(m, _)| m.message.body == "later"));
    }
}
