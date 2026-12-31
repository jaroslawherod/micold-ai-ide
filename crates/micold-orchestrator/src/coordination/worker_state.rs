//! What a worker does now, as `list_queue` (#2995 FR-037) and its diagnostics (#2996) show it: the
//! one place that says so.

use micold_core::coordination::board::BlockCause;
use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::coordination::worker_pod::{WorkerCause, WorkerRecord, WorkerState};
use micold_core::coordination::worker_resize::Resize;
use micold_core::platform::client_api::messages::{ComingBack, Session, Snapshot, WithoutPod};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};

use super::board_sessions::{seen, Seen};
use super::queue::{internal, QueueEnv};
use super::queue_store::StoredTask;
use super::worker_calls::without_pod;
use super::worker_pods::cause_text;

/// What is known of the worker of an open item.
#[derive(Debug, Clone, Copy)]
struct Facts {
    /// Its item has the mark `workspace_lost`.
    lost: bool,
    /// Its unit; `None` while its pod starts, and after a start that ended without a worker.
    unit: Option<UnitState>,
    parked: bool,
    /// The state of the pod it has of its own.
    pod: Option<WorkerState>,
    /// That pod was given back (#2968): how far it is on its way back.
    away: Option<Option<ComingBack>>,
    /// How far the change of that pod to another size is (#2996).
    resize: Resize,
    session: Seen,
    /// A question of it is unanswered.
    asks: bool,
    /// It stands at a prompt for the user.
    paused: bool,
}

/// The first that holds of `f`.
fn state(f: &Facts) -> &'static str {
    let ended = matches!(f.unit, Some(UnitState::Stopped | UnitState::Failed));
    let away = matches!(
        f.resize,
        Resize::Held | Resize::Suspending | Resize::Starting
    );
    if f.lost {
        "lost"
    } else if let Some(back) = f.away {
        match back {
            None => "stopped",
            Some(ComingBack::WaitingForRoom) => "waiting_for_room",
            Some(ComingBack::Starting) => "starting",
        }
    } else if f.unit.is_none() {
        match f.pod {
            None | Some(WorkerState::Starting) => "starting",
            Some(_) => "stopped",
        }
    } else if ended || f.parked {
        "stopped"
    } else if f.resize == Resize::WaitingForRoom {
        "waiting_for_room"
    } else if away && f.pod == Some(WorkerState::Running) {
        "starting"
    } else if f.session == Seen::Down {
        "stopped"
    } else if f.pod == Some(WorkerState::Unreachable) || f.session == Seen::Unknown {
        "unreachable"
    } else if f.session == Seen::Starting {
        "starting"
    } else if f.asks || f.paused {
        "waiting"
    } else if f.session == (Seen::Live { idle: false }) {
        "working"
    } else {
        "idle"
    }
}

/// `worker` of the open task `t`; `None` without a unit or a starting pod.
fn worker_of(
    t: &StoredTask,
    units: &[StoredUnit],
    pods: &[WorkerRecord],
    snapshot: &Snapshot,
    asks: &dyn Fn(&str) -> bool,
) -> Option<Value> {
    let id = t.unit.as_deref();
    let unit = id.and_then(|id| units.iter().find(|u| u.record.id.as_str() == id));
    let pod = pods.iter().find(|p| match unit {
        Some(unit) => p.unit == unit.record.id.as_str(),
        None => p.state == WorkerState::Starting && p.task.as_ref() == Some(&t.task.id),
    });
    if unit.is_none() && pod.is_none() {
        return None;
    }
    let lost = t.blocks().contains(&BlockCause::WorkspaceLost);
    Some(does(lost, unit, pod, snapshot, asks))
}

/// The status of the worker of `unit` in `pod`, whose workspace is `lost`; one of both is there.
fn does(
    lost: bool,
    unit: Option<&StoredUnit>,
    pod: Option<&WorkerRecord>,
    snapshot: &Snapshot,
    asks: &dyn Fn(&str) -> bool,
) -> Value {
    let id = unit.map(|unit| unit.record.id.as_str());
    let session: Option<&Session> = unit
        .and_then(|u| u.session_id.as_deref())
        .and_then(|id| snapshot.sessions.iter().find(|s| s.id == id));
    let away = pod.and_then(|row| Some((row, without_pod(row)?)));
    let facts = Facts {
        lost,
        away: away.as_ref().map(|(_, away)| away.coming_back),
        unit: unit.map(|u| u.record.state),
        parked: unit.is_some_and(StoredUnit::is_parked),
        pod: pod.map(|p| p.state),
        resize: pod.map_or(Resize::None, |p| p.resize),
        session: unit.map_or(Seen::Starting, |u| seen(snapshot, u, session)),
        asks: id.is_some_and(asks),
        paused: session.is_some_and(|s| s.paused_on_user),
    };
    let interrupted_at = session.and_then(|s| s.interrupted_at);
    let mut worker = json!({
        "state": state(&facts),
        "parked": facts.parked,
        "interrupted": interrupted_at.is_some(),
        "interrupted_at": interrupted_at,
    });
    // It is on its way back at its last size, which a user chose (#3079).
    if pod.is_some_and(|row| row.choosing().is_some()) {
        worker["last_size"] = json!(true);
    }
    if let Some((row, away)) = &away {
        tell_away(&mut worker, row, away);
    }
    worker
}

/// Adds to `worker` that the pod of `row` was given back (#2968 FR-012): it takes no place, and what
/// is known of its files.
fn tell_away(worker: &mut Value, row: &WorkerRecord, away: &WithoutPod) {
    worker["pod"] = json!("kept files, no place");
    let unsaved = row.unsaved.as_deref();
    worker["unsaved"] = unsaved
        .and_then(|left| serde_json::from_str(left).ok())
        .unwrap_or(Value::Null);
    let waits = away.coming_back == Some(ComingBack::WaitingForRoom);
    worker["waits"] = json!(waits.then_some("for room"));
    let cause = row.cause.is_some().then(|| cause_text(row));
    worker["cause"] = json!(cause);
}

/// The status of one worker of `coordinator`, as [`add_workers`] shows it. **Blocking.**
pub(super) fn of_unit(
    env: &QueueEnv<'_>,
    coordinator: &str,
    snapshot: &Snapshot,
    unit: Option<&StoredUnit>,
    pod: Option<&WorkerRecord>,
) -> Result<Value, CoordinatorCallError> {
    let messages = env.messages.list(coordinator).map_err(internal)?;
    let board = env.queue.board(&env.units.units().map_err(internal)?);
    let board = board.map_err(internal)?;
    let task = unit.and_then(|unit| {
        let id = unit.record.id.as_str();
        board.tasks.iter().find(|t| t.unit.as_deref() == Some(id))
    });
    let blocked = task.is_some_and(|t| t.blocks().contains(&BlockCause::WorkspaceLost));
    let cause = pod.and_then(|pod| pod.cause.as_deref());
    let lost = blocked || cause == Some(WorkerCause::Lost.key());
    let asks = |unit: &str| super::messages::asks(&messages, unit);
    Ok(does(lost, unit, pod, snapshot, &asks))
}

/// Adds `worker` to each task of `listed`, the answer of `list_queue` to `coordinator`: `null` for one
/// that is over or has no worker. **Blocking.**
pub(super) fn add_workers(
    env: &QueueEnv<'_>,
    coordinator: &str,
    snapshot: &Snapshot,
    listed: &mut Value,
) -> Result<(), CoordinatorCallError> {
    let units = env.units.units().map_err(internal)?;
    let pods = env.queue.worker_rows().map_err(internal)?;
    let messages = env.messages.list(coordinator).map_err(internal)?;
    let board = env.queue.board(&units).map_err(internal)?;
    let asks = |unit: &str| super::messages::asks(&messages, unit);
    for row in listed["tasks"].as_array_mut().into_iter().flatten() {
        let task = row["id"].as_str().and_then(|id| board.task(id));
        let task = task.filter(|t| t.is_open());
        let worker = task.and_then(|t| worker_of(t, &units, &pods, snapshot, &asks));
        row["worker"] = worker.unwrap_or(Value::Null);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table of BUG-2995: each state, and what goes before what.
    #[test]
    fn the_first_state_that_holds_is_shown() {
        let of = |change: &dyn Fn(&mut Facts)| {
            let mut facts = Facts {
                lost: false,
                unit: Some(UnitState::Running),
                parked: false,
                pod: Some(WorkerState::Running),
                away: None,
                resize: Resize::None,
                session: Seen::Live { idle: true },
                asks: false,
                paused: false,
            };
            change(&mut facts);
            state(&facts)
        };
        let working = Seen::Live { idle: false };
        let gone = Some(WorkerState::Unreachable);
        assert_eq!(of(&|_| {}), "idle");
        assert_eq!(of(&|f| f.pod = None), "idle", "on a shared daemon");
        assert_eq!(of(&|f| f.session = working), "working");
        assert_eq!(of(&|f| (f.asks, f.session) = (true, working)), "waiting");
        assert_eq!(of(&|f| f.paused = true), "waiting");
        assert_eq!(
            of(&|f| (f.asks, f.session) = (true, Seen::Starting)),
            "starting"
        );
        let start = |pod| of(&|f| (f.unit, f.pod, f.session) = (None, pod, Seen::Starting));
        assert_eq!(start(Some(WorkerState::Starting)), "starting", "no session");
        assert_eq!(start(Some(WorkerState::Releasing)), "stopped", "it failed");
        assert_eq!(
            of(&|f| (f.asks, f.session) = (true, Seen::Unknown)),
            "unreachable"
        );
        assert_eq!(of(&|f| f.pod = gone), "unreachable");
        assert_eq!(of(&|f| (f.pod, f.session) = (gone, Seen::Down)), "stopped");
        assert_eq!(
            of(&|f| (f.parked, f.session) = (true, Seen::Unknown)),
            "stopped"
        );
        // #2996: its pod changes its size.
        for (resize, says) in [
            (Resize::Holding, "stopped"),
            (Resize::Held, "starting"),
            (Resize::Suspending, "starting"),
            (Resize::Starting, "starting"),
        ] {
            let down = of(&|f| (f.resize, f.session) = (resize, Seen::Down));
            assert_eq!(down, says, "{resize:?}");
            let parked = of(&|f| (f.resize, f.parked) = (resize, true));
            assert_eq!(parked, "stopped");
            assert_eq!(of(&|f| (f.resize, f.pod) = (resize, gone)), "unreachable");
        }
        let waits = |f: &mut Facts| (f.resize, f.pod) = (Resize::WaitingForRoom, gone);
        assert_eq!(of(&waits), "waiting_for_room");
        // #2968: without a pod it cannot be out of reach.
        for (back, says) in [
            (None, "stopped"),
            (Some(ComingBack::WaitingForRoom), "waiting_for_room"),
            (Some(ComingBack::Starting), "starting"),
        ] {
            assert_eq!(
                of(&|f| (f.away, f.session) = (Some(back), Seen::Unknown)),
                says
            );
        }
        for ended in [UnitState::Failed, UnitState::Stopped] {
            assert_eq!(
                of(&|f| (f.unit, f.session) = (Some(ended), working)),
                "stopped"
            );
            assert_eq!(of(&|f| (f.unit, f.lost) = (Some(ended), true)), "lost");
        }
    }
}
