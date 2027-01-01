//! Auto-start (#2910): what starts next, the start by the same operation as a coordinator's own, and
//! what its coordinator is told.

use std::sync::Arc;

use micold_core::coordination::message::{clipped, MAX_BODY_BYTES};
use micold_core::coordination::queue::{
    auto_start_pick, first_start_pick, AutoStart, Candidate, TaskState,
};
use micold_core::coordination::unit::CoordinatorId;
use micold_core::coordination::wake::CoordinatorEvent;
use micold_core::platform::protocol::hashing::sha256_hex;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::json;
use tokio::runtime::Handle;

use super::start_task;
use crate::coordination::announce::room_to_start;
use crate::coordination::coordinator_calls::{deliver_pointers, store_error};
use crate::coordination::daemons::SendPrompt;
use crate::coordination::messages::{store_event, Pointer};
use crate::coordination::queue::{candidate, internal, loaded, running_coordinators, QueueEnv};
use crate::coordination::queue_store::StoredTask;
use crate::coordination::service::CoordinationService;
use crate::platform::runtime::Shared;
use micold_core::platform::client_api::flow_refusal::FlowRefusal;

/// The task auto-start starts next among the queues of `running` coordinators, or `None` (#2910).
pub fn auto_start_next(
    env: &QueueEnv<'_>,
    running: &[String],
) -> Result<Option<AutoStart>, CoordinatorCallError> {
    let loaded = loaded(env)?;
    let candidates: Vec<Candidate<'_>> = loaded
        .tasks
        .iter()
        .filter(|t| t.task.state == TaskState::Queued)
        .map(candidate)
        .collect();
    Ok(auto_start_pick(running, &loaded.board, &candidates))
}

/// The first task that the runtime starts next (#2956 FR-016), with auto-start on or off.
pub fn first_start_next(
    env: &QueueEnv<'_>,
    running: &[String],
) -> Result<Option<AutoStart>, CoordinatorCallError> {
    Ok(first_start_pick(running, &loaded(env)?.board))
}

/// Tell the coordinator once per start of `task` that the runtime started it (`started` has the unit),
/// by auto-start or as a first task, or could not (`started` has the cause), and pass over a failed one
/// until the coordinator starts it, or a person marks it first again (#2910 FR-008, #2956 FR-016). One
/// whose flow check did not finish is not passed over: the next tick tries it again (#3284). The
/// pointers to deliver.
pub fn tell_auto_start(
    env: &QueueEnv<'_>,
    task: &StoredTask,
    started: Result<&str, &CoordinatorCallError>,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let mut why = String::new();
    let (kind, subject, mut body) = match started {
        Ok(unit) => (
            CoordinatorEvent::AutoStarted,
            format!("auto-started: {}", task.task.title),
            json!({ "task": task.task.id, "title": task.task.title,
                    "project": task.task.project, "unit": unit }),
        ),
        Err(refused) => {
            let unfinished = refused.code == "flow_unreadable"
                && task
                    .flow_refusal
                    .as_ref()
                    .is_some_and(FlowRefusal::unfinished_check);
            if !unfinished {
                env.queue.set_held(&task.task.id, true).map_err(internal)?;
            }
            // Another mistake in the project's flow is another reason: it is told too (#3060). The
            // same one at another commit is not: the mistakes stand below the line that names it.
            if unfinished {
                why = ":unfinished".to_owned();
            } else if matches!(&*refused.code, "flow_mistakes" | "flow_unreadable") {
                let reason = refused.message.split_once('\n');
                let reason = reason.map_or(&*refused.message, |(_, mistakes)| mistakes);
                why = format!(":{}", &sha256_hex(reason.as_bytes())[..16]);
            }
            // The body stays a whole JSON document, however many mistakes there are. One event's
            // body is the same at each try, and the card says what the check did last.
            let cause = if unfinished {
                UNFINISHED_CHECK
            } else {
                clipped(&refused.message, MAX_BODY_BYTES / 2)
            };
            (
                CoordinatorEvent::AutoStartFailed,
                format!("auto-start failed: {}", task.task.title),
                json!({ "task": task.task.id, "title": task.task.title,
                        "project": task.task.project, "code": refused.code,
                        "cause": cause }),
            )
        }
    };
    let mut key = format!("{}:{}:a{}", kind.as_str(), task.task.id, task.attempt);
    if task.first.is_some() {
        body["first"] = json!(true);
        // Marked again it is tried again, in the same attempt.
        key.push_str(&format!(":{}", task.orders));
    }
    if let Ok(unit) = started {
        // A task that was not ready is started again in the same attempt (#3060 FR-013).
        key.push_str(&format!(":{unit}"));
    }
    key.push_str(&why);
    Ok(store_event(
        &env.message_env(),
        &task.task.coordinator,
        &key,
        kind,
        &subject,
        &body.to_string(),
    )?
    .into_iter()
    .collect())
}

/// The cause told for a start whose flow check did not finish; its time limit and way of ending may
/// differ from one try to the next.
const UNFINISHED_CHECK: &str =
    "the check of the project's flow did not finish, so the task stays in \
                                TODO and is tried again; the task says what happened";

/// The most starts one auto-start pass makes.
const AUTO_START_PASS: usize = 50;

/// Refusals that leave a task in TODO for the next tick; any other one is a failed start (#2910).
const NO_ROOM: &[&str] = &[
    "no_capacity",
    "kept_for_first",
    "task_waiting",
    "task_blocked",
    "task_running",
    "task_finished",
    "unknown_task",
    "project_not_assigned",
];

/// Auto-start (#2910): start the next startable queued task of a running coordinator while the
/// board has room, one at a time (the board is read again after each start), by calling
/// `start_task` itself, so the rules, the project's access and the start are those of the
/// coordinator's own call. Stops at the first pick that cannot start. A start that fails for a
/// cause other than no room is told once and held until the coordinator acts. Only called while a
/// daemon has room, or where a worker gets a pod of its own: the places are read here then.
///
/// `first`: the tasks marked to run first instead, with auto-start on or off (#2956 FR-016).
pub(crate) async fn start_tick(
    first: bool,
    shared: &Arc<Shared>,
    coordination: &Arc<CoordinationService>,
    directory: &Arc<dyn SendPrompt>,
) {
    for _ in 0..AUTO_START_PASS {
        let store = Arc::clone(coordination);
        let picked = tokio::task::spawn_blocking(move || {
            let env = QueueEnv {
                now: store.now(),
                ..store.queue_env()
            };
            let running = running_coordinators(&store)?;
            let pick = if first {
                first_start_next(&env, &running)?
            } else {
                auto_start_next(&env, &running)?
            };
            Ok::<_, CoordinatorCallError>((
                pick,
                store.projects().rows.list().map_err(store_error)?,
            ))
        })
        .await;
        let (pick, rows) = match picked {
            Ok(Ok((Some(pick), rows))) => (pick, rows),
            Ok(Ok((None, _))) => return,
            Ok(Err(refused)) => {
                tracing::debug!(code = %refused.code, "auto-start: nothing picked");
                return;
            }
            Err(error) => {
                tracing::warn!(%error, "auto-start: the pick panicked");
                return;
            }
        };
        // Before the claim: a start that is refused a place moves its task there and back.
        if let Some(pods) = coordination.worker_service() {
            if !room_to_start(pods, coordination).await {
                return;
            }
        }
        let started = start_task::run(
            shared,
            Arc::clone(coordination),
            Arc::clone(directory),
            CoordinatorId::new(pick.coordinator.as_str()),
            rows,
            pick.task.clone(),
            start_task::StartedBy::Runtime,
        )
        .await;
        let no_room = started
            .as_ref()
            .is_err_and(|e| NO_ROOM.contains(&e.code.as_str()));
        if no_room {
            return;
        }
        let failed = started.is_err();
        let (store, dir, handle) = (
            Arc::clone(coordination),
            Arc::clone(directory),
            Handle::current(),
        );
        let _ = tokio::task::spawn_blocking(move || {
            let env = QueueEnv {
                now: store.now(),
                ..store.queue_env()
            };
            let Some(task) = store.queue.get(&pick.task).ok().flatten() else {
                return;
            };
            let unit = started.as_ref().ok().and_then(|s| s["unit"].as_str());
            let unit = unit.unwrap_or_default();
            let told = tell_auto_start(&env, &task, started.as_ref().map(|_| unit));
            store.messages_changed();
            match told {
                Ok(pointers) => {
                    let left = deliver_pointers(&store, &*dir, &handle, &pointers);
                    store.outbox.park(store.now(), left);
                }
                Err(error) => tracing::warn!(code = %error.code, "auto-start: not told"),
            }
        })
        .await;
        if failed {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::Board;
    use crate::coordination::operations::start_task::{admit, link_start};
    use crate::coordination::operations::{fixtures::askers, run_task_first};
    use crate::coordination::queue::refusal;
    use micold_core::platform::client_api::flow_refusal::FlowUnread;

    #[test]
    fn a_failed_start_is_told_once_and_not_picked_again_until_its_coordinator_acts() {
        let board = Board::new();
        let task = board.task("c1", "one");
        let env = board.coordination.queue_env();
        run_task_first::run(&env, &askers()[0], &task, &[]).unwrap();
        let running = ["c1".to_owned()];
        let next = || {
            first_start_next(&env, &running)
                .unwrap()
                .map(|pick| pick.task)
        };
        assert_eq!(next().as_deref(), Some(&*task));
        let failed = link_start(&env, &task, Err(refusal("start_failed", "no"))).unwrap_err();
        let stored = env.queue.get(&task).unwrap().unwrap();
        for _ in 0..2 {
            tell_auto_start(&env, &stored, Err(&failed)).unwrap();
        }
        assert_eq!(next(), None);
        let told = env.messages.list("c1").unwrap().into_iter();
        let kinds = told.filter(|(m, _)| {
            m.message.event_type.as_deref() == Some(CoordinatorEvent::AutoStartFailed.as_str())
        });
        assert_eq!(kinds.count(), 1);
    }

    /// A check of the flow that did not finish says nothing about the project (#3284): the task keeps
    /// its mark, is picked again, and its coordinator hears once.
    #[test]
    fn a_check_that_did_not_finish_leaves_a_first_task_to_be_started_again() {
        let board = Board::new();
        let task = board.task("c1", "one");
        let env = board.coordination.queue_env();
        run_task_first::run(&env, &askers()[0], &task, &[]).unwrap();
        let running = ["c1".to_owned()];
        for limit in ["3.0", "1.2"] {
            let refused = admit(&env, "c1", &["p".to_owned()], &task, false, &mut |_| {
                Err(FlowRefusal::Unreadable {
                    reason: FlowUnread::CheckFailed,
                    detail: format!("the check took longer than {limit} s"),
                }
                .into())
            })
            .unwrap_err();
            let stored = env.queue.get(&task).unwrap().unwrap();
            assert!(!stored.held && stored.first.is_some());
            tell_auto_start(&env, &stored, Err(&refused)).unwrap();
            let next = first_start_next(&env, &running).unwrap();
            assert_eq!(next.map(|pick| pick.task).as_deref(), Some(&*task));
        }
        let told = env.messages.list("c1").unwrap().into_iter();
        let kinds = told.filter(|(m, _)| {
            m.message.event_type.as_deref() == Some(CoordinatorEvent::AutoStartFailed.as_str())
        });
        assert_eq!(kinds.count(), 1);
    }

    #[test]
    fn a_start_that_waits_for_room_is_no_failed_one() {
        for code in ["no_capacity", "kept_for_first"] {
            assert!(NO_ROOM.contains(&code));
        }
    }
}
