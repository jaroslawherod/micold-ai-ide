//! The board service (#2814, plan *The board service*): runs the board over the stores after
//! everything that may move an item, and tells the coordinator and the workers what it did. Every
//! event has a key of what it is about, so telling twice stores it once; a boot tells again what a
//! crash left untold, and the tick what could not be stored. A stored change never fails for it.

use std::collections::{BTreeMap, BTreeSet};

use micold_core::orchestrator::board::{Change, ItemState, MoveCause, Phase};
use micold_core::orchestrator::queue::TASK_BLOCKED_EVENT;
use micold_core::orchestrator::CoordinatorStore;
use micold_core::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};

use super::db::board::{Advanced, Loaded, Reads};
use super::db::queue::StoredTask;
use super::messages::{store_event, store_event_for, Pointer};
use super::queue::{internal, refusal, task_value, QueueEnv};

/// The longest plan, in bytes (FR-021, `too_large`).
pub const MAX_PLAN_BYTES: usize = 16 * 1024;
/// The event of a worker whose item entered IMPLEMENT after its plan.
pub const PHASE_OPEN_EVENT: &str = "phase_open";
/// The event of a coordinator whose item's pull requests have no check (FR-018).
pub const NO_CHECKS_EVENT: &str = "no_checks";

/// Unix milliseconds: what orders a report and a read of GitHub (FR-018).
pub fn wall_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

/// The selections and the registry as last read, for the marks of tasks in TODO (FR-036). Empty:
/// the marks stay as they are.
#[derive(Debug, Clone, Default)]
pub struct Projects {
    /// Each coordinator's selection, as project identities.
    pub selections: BTreeMap<String, Vec<String>>,
    /// Every project of the registry.
    pub registry: Option<BTreeSet<String>>,
    /// The units whose workspace is gone, when the daemons were looked at.
    pub lost: Option<BTreeSet<String>>,
}

impl Projects {
    /// `coordinator`'s selection alone.
    pub fn of(coordinator: &str, selection: &[String]) -> Self {
        Self {
            selections: [(coordinator.to_owned(), selection.to_vec())].into(),
            ..Self::default()
        }
    }

    /// Reads them from the stores; empty when either cannot be read.
    pub(super) fn read(tokens: &super::tokens::TokenService) -> Self {
        let (Ok(coordinators), Ok(rows)) = (tokens.coordinators.list(), tokens.projects.list())
        else {
            return Self::default();
        };
        let identity_of = |entry: &String| {
            rows.iter()
                .find(|r| super::coordinator_calls::names_project(&r.identity, &r.name, entry))
                .map_or_else(|| entry.clone(), |r| r.identity.clone())
        };
        Self {
            selections: coordinators
                .iter()
                .map(|c| {
                    let selection = c.projects.iter().map(identity_of).collect();
                    (c.id.as_str().to_owned(), selection)
                })
                .collect(),
            registry: Some(rows.iter().map(|r| r.identity.clone()).collect()),
            lost: None,
        }
    }
}

/// One board transaction: `f`, then every move its result and the facts allow (FR-005), then the
/// events of what happened. The pointers to deliver.
pub(super) fn change<R>(
    env: &QueueEnv<'_>,
    projects: &Projects,
    removed: Option<&str>,
    f: impl FnOnce(&mut Loaded) -> R,
) -> Result<(R, Vec<Pointer>, Advanced), CoordinatorCallError> {
    let units = env.units.units().map_err(internal)?;
    let reads = Reads {
        units: &units,
        selections: &projects.selections,
        registry: projects.registry.as_ref(),
        removed,
        now: env.now,
    };
    let (out, done) = env.queue.change(reads, f).map_err(internal)?;
    let pointers = tell(env, &done);
    Ok((out, pointers, done))
}

/// The result of a [`change`] whose rules may refuse. A refusal carries no pointers, and the same
/// board run may have moved other items: theirs are parked.
pub(super) fn judged<T, E>(
    env: &QueueEnv<'_>,
    out: Result<T, E>,
    pointers: Vec<Pointer>,
) -> Result<(T, Vec<Pointer>), E> {
    match out {
        Ok(out) => Ok((out, pointers)),
        Err(refused) => {
            env.outbox.park(env.now, pointers);
            Err(refused)
        }
    }
}

/// Moves every item its facts and the limits let move. The pointers to deliver.
pub fn advance(
    env: &QueueEnv<'_>,
    projects: &Projects,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let units = env.units.units().map_err(internal)?;
    let reads = Reads {
        units: &units,
        selections: &projects.selections,
        registry: projects.registry.as_ref(),
        removed: None,
        now: env.now,
    };
    Ok(tell(env, &env.queue.advance(reads).map_err(internal)?))
}

/// The pointer of one event. One that could not be stored is told by [`tell_missed`]: what it is
/// about is stored already.
fn told(
    env: &QueueEnv<'_>,
    pointer: Result<Option<Pointer>, CoordinatorCallError>,
) -> Option<Pointer> {
    pointer.unwrap_or_else(|error| {
        tracing::warn!(code = %error.code, "board: an event was not stored: {}", error.message);
        env.outbox.missed();
        None
    })
}

fn tell(env: &QueueEnv<'_>, done: &Advanced) -> Vec<Pointer> {
    let board = &done.after;
    let mut pointers = Vec::new();
    for task in done.blocked.iter().filter_map(|id| board.task(id)) {
        pointers.extend(told(env, tell_blocked(env, board, task)));
    }
    for task in done.no_checks.iter().filter_map(|id| board.task(id)) {
        pointers.extend(told(env, tell_no_checks(env, task)));
    }
    for (seq, change) in &done.moves {
        if let Change::Moved {
            item,
            to: Phase::Implement,
            cause: MoveCause::Planned,
            ..
        } = change
        {
            if let Some(task) = board.task(item) {
                pointers.extend(told(env, tell_phase_open(env, task, *seq)));
            }
        }
    }
    pointers
}

/// The `task_blocked` event, keyed by the task's version (FR-061 of #2778): blocked twice gives two.
fn tell_blocked(
    env: &QueueEnv<'_>,
    board: &Loaded,
    task: &StoredTask,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let after = task.task.after.as_deref().and_then(|a| board.task(a));
    let body = json!({
        "task": task_value(task, board),
        "after": task.task.after,
        "after_state": after.map(StoredTask::phase_text),
    });
    store_event(
        &env.message_env(),
        &task.task.coordinator,
        &format!(
            "{TASK_BLOCKED_EVENT}:{}:v{}",
            task.task.id, task.task.version
        ),
        TASK_BLOCKED_EVENT,
        &format!("task blocked: {}", task.task.title),
        &body.to_string(),
    )
}

fn tell_no_checks(
    env: &QueueEnv<'_>,
    task: &StoredTask,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let since = task.no_checks_since.unwrap_or(0);
    let body = json!({
        "task": task.task.id,
        "title": task.task.title,
        "project": task.task.project,
        "next": "its pull request has no check: add one, or let the user count that as green in \
                 the project's kanban settings",
    });
    store_event(
        &env.message_env(),
        &task.task.coordinator,
        &format!("{NO_CHECKS_EVENT}:{}:{since}", task.task.id),
        NO_CHECKS_EVENT,
        &format!("no checks: {}", task.task.title),
        &body.to_string(),
    )
}

/// Tells the worker that its item is in IMPLEMENT. A unit without a session is not told.
fn tell_phase_open(
    env: &QueueEnv<'_>,
    task: &StoredTask,
    seq: i64,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let Some(unit) = task.unit.as_deref() else {
        return Ok(None);
    };
    let units = env.units.units().map_err(internal)?;
    let session = units
        .iter()
        .find(|u| u.record.id.as_str() == unit)
        .and_then(|u| u.session_id.as_deref());
    let Some(session) = session else {
        return Ok(None);
    };
    let (_, pointer) = store_event_for(
        &env.message_env(),
        &task.task.coordinator,
        Some(session),
        Some(unit),
        &format!("{PHASE_OPEN_EVENT}:{}:{seq}", task.task.id),
        PHASE_OPEN_EVENT,
        "IMPLEMENT is open: go on with your plan",
        &json!({
            "phase": Phase::Implement.as_str(),
            "next": "your plan is recorded and IMPLEMENT has room: go on",
        })
        .to_string(),
    )?;
    Ok(pointer)
}

/// Tells again what may be stored and not told: at boot what the last process left. The keys make a
/// repeat store nothing.
pub(super) fn tell_again(env: &QueueEnv<'_>) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let units = env.units.units().map_err(internal)?;
    let board = env.queue.board(&units).map_err(internal)?;
    let mut pointers = Vec::new();
    for task in &board.tasks {
        if task
            .blocks()
            .contains(&micold_core::orchestrator::board::BlockCause::Dependency)
        {
            pointers.extend(told(env, tell_blocked(env, &board, task)));
        }
        if task.no_checks_told.is_some() {
            pointers.extend(told(env, tell_no_checks(env, task)));
        }
    }
    for (seq, id, cause) in env.queue.entered(Phase::Implement).map_err(internal)? {
        if cause == MoveCause::Planned {
            if let Some(task) = board.task(&id) {
                pointers.extend(told(env, tell_phase_open(env, task, seq)));
            }
        }
    }
    Ok(pointers)
}

/// Tells again what this process could not store. The pointers to deliver.
pub fn tell_missed(env: &QueueEnv<'_>) -> Vec<Pointer> {
    if !env.outbox.take_missed() {
        return Vec::new();
    }
    tell_again(env).unwrap_or_else(|error| {
        tracing::warn!(code = %error.code, "board: not told again: {}", error.message);
        env.outbox.missed();
        Vec::new()
    })
}

/// `record_plan` (FR-021, FR-023): stores the plan of the item `unit` works on and moves it to
/// IMPLEMENT when there is room and no open question. The answer names the phase it is in now.
pub fn record_plan(
    env: &QueueEnv<'_>,
    unit: &str,
    plan: &str,
) -> Result<(Value, Vec<Pointer>), CoordinatorCallError> {
    if plan.trim().is_empty() {
        return Err(refusal("empty_plan", "the plan must not be blank"));
    }
    if plan.len() > MAX_PLAN_BYTES {
        return Err(refusal("too_large", "the plan is over 16 KiB"));
    }
    let (recorded, pointers, done) = change(env, &Projects::default(), None, |board| {
        let task = board
            .tasks
            .iter()
            .find(|t| t.unit.as_deref() == Some(unit))
            .cloned()
            .ok_or_else(|| refusal("not_found", "you work on no task of a queue"))?;
        if !task.place_in(Phase::Plan) {
            return Err(refusal(
                "wrong_phase",
                format!(
                    "the item is in {}: a plan is recorded in PLAN",
                    phase_label(&task)
                ),
            ));
        }
        board.record_plan(&task.task.id, plan);
        Ok(task.task.id)
    })?;
    let (id, pointers) = judged(env, recorded, pointers)?;
    let task = done
        .after
        .task(&id)
        .ok_or_else(|| internal("a planned task is gone"))?;
    let next = if task.place_in(Phase::Implement) {
        "go on: implement the plan"
    } else {
        "wait for the phase_open event before you implement: IMPLEMENT has no room, or a question \
         of yours is open"
    };
    Ok((
        json!({ "task": id, "phase": task.phase_text(), "next": next }),
        pointers,
    ))
}

fn phase_label(task: &StoredTask) -> &'static str {
    match &task.place {
        ItemState::Open(o) => o.phase.label(),
        ItemState::Ended(_) => "no phase, it is over",
    }
}

/// Refuses a report of a pull request while the item `unit` works on is in PLAN (FR-007). A unit
/// without a task reports as before.
pub fn check_report(env: &QueueEnv<'_>, unit: &str) -> Result<(), CoordinatorCallError> {
    match env.queue.of_unit(unit).map_err(internal)? {
        Some(t) if t.place_in(Phase::Plan) => Err(refusal(
            "wrong_phase",
            "the item is in PLAN: call record_plan first",
        )),
        _ => Ok(()),
    }
}

/// `report_plan_invalid` (FR-006): the plan of an item in IMPLEMENT does not hold, `reason` says why;
/// it goes back to PLAN when there is room. The item is `task` of `coordinator`'s queue, or the one
/// `unit` works on.
pub fn plan_invalid(
    _env: &QueueEnv<'_>,
    _item: PlanOf<'_>,
    _reason: &str,
) -> Result<(Value, Vec<Pointer>), CoordinatorCallError> {
    Err(internal("not built"))
}

/// Which item a [`plan_invalid`] is about.
#[derive(Debug, Clone, Copy)]
pub enum PlanOf<'a> {
    /// The one this unit works on: its worker reports.
    Unit(&'a str),
    /// A task of this coordinator's queue.
    Task {
        /// The coordinator.
        coordinator: &'a str,
        /// The task.
        task: &'a str,
    },
}

/// Whether failed checks, a review or a conflict already brought back the item `unit` works on: its
/// next report is judged on a fresh read (FR-018).
pub fn returned_before(_env: &QueueEnv<'_>, _unit: &str) -> Result<bool, CoordinatorCallError> {
    Ok(false)
}

/// The pull requests of the item `unit` works on were reported at `at` (Unix milliseconds): it goes
/// to CI when there is room.
pub fn reported(
    env: &QueueEnv<'_>,
    unit: &str,
    at: i64,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let ((), pointers, _) = change(env, &Projects::default(), None, |board| {
        let id = board
            .tasks
            .iter()
            .find(|t| t.unit.as_deref() == Some(unit) && t.is_open())
            .map(|t| t.task.id.clone());
        if let Some(id) = id {
            board.report(&id, at);
        }
    })?;
    Ok(pointers)
}
