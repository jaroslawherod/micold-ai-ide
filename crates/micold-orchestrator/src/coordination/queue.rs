//! The queue service (#2778 M5, FR-060..FR-069, research R18): the coordinator's queue tools, the
//! user's reorder and cancel, settling tasks whose unit ended, and the `capacity_free` and
//! `task_blocked` events. No scheduler: nothing here starts a task; `start_task` claims one here
//! and the caller runs the start flow (`coordinator_calls.rs`). Runs over the stores, so the rules
//! are tested without daemons.

use std::collections::{BTreeMap, BTreeSet};

use micold_core::coordination::board::{
    kept_pools, start_check, wait_cause, BlockCause, Checks, DecisionKind, Ending, Gate, ItemState,
    MoveCause, Occupancy, Phase, Pool, Ready, Slot, WaitCause,
};
use micold_core::coordination::message::{pointer_text, MessageStore};
use micold_core::coordination::queue::{
    auto_start_pick, capacity_free_for, edge_check, first_start_pick, reorder, start_phase,
    state_refusal, AutoStart, Candidate, Enqueue, StartRefusal, Task, TaskState,
    CAPACITY_FREE_EVENT,
};
use micold_core::coordination::unit::UnitState;
use micold_core::coordination::worker_pod::WorkerRecord;
use micold_core::coordination::worker_pod::{Ended, WorkerState};
use micold_core::fleet::store::UnitStore;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};

use super::beside_store::LastStart;
use super::board::{advance, advance_seen, change, judged, Projects};
use super::messages::{store_event, MessageEnv, Pointer};
use crate::coordination::board_store::{Capacity, Loaded};
use crate::coordination::decisions_store::StoredDecision;
use crate::coordination::queue_store::{SqlQueueStore, StoredTask};

/// The queue tools a coordinator has (contracts/mcp-tools.md, *Queue tools*); a worker has none.
pub const QUEUE_TOOLS: &[&str] = &[
    "enqueue_task",
    "list_queue",
    "start_task",
    "reorder_task",
    "set_task_after",
    "cancel_task",
    "hold_task",
    "resume_task",
    "run_task_first",
    "clear_task_first",
];

/// What the service runs over.
pub struct QueueEnv<'a> {
    pub queue: &'a SqlQueueStore,
    pub messages: &'a dyn MessageStore,
    pub units: &'a dyn UnitStore,
    pub outbox: &'a super::outbox::Outbox,
    pub now: i64,
}

impl QueueEnv<'_> {
    pub(crate) fn message_env(&self) -> MessageEnv<'_> {
        MessageEnv {
            messages: self.messages,
            units: self.units,
            now: self.now,
        }
    }
}

pub(crate) fn refusal(code: &str, message: impl Into<String>) -> CoordinatorCallError {
    CoordinatorCallError::new(code, message)
}

pub(crate) fn internal(error: impl std::fmt::Display) -> CoordinatorCallError {
    tracing::warn!(%error, "queue store failed");
    refusal(
        "internal",
        "the orchestrator could not read or write its queue",
    )
}

/// The caller-facing refusal of a `start_task`, a cancel or an edit (FR-061, FR-062).
pub fn start_refusal(refused: &StartRefusal) -> CoordinatorCallError {
    let message = match refused {
        StartRefusal::UnknownTask => "no such task in your queue".to_owned(),
        StartRefusal::TaskRunning => "the task already started".to_owned(),
        StartRefusal::TaskFinished => "the task is finished".to_owned(),
        StartRefusal::TaskBlocked => {
            "the task is blocked: change its edge with set_task_after or cancel it".to_owned()
        }
        StartRefusal::TaskWaiting { after } => format!("the task waits for task {after}"),
        StartRefusal::ProjectNotAssigned { project } => {
            format!("project {project} is not in your selection; ask the user to add it")
        }
        StartRefusal::NoCapacity { full } => format!(
            "{}: the task stays in TODO; a capacity_free event says when there is room",
            full.text()
        ),
        StartRefusal::OnHold => "the user put this task on hold: only resume_task, on the user's \
                                 request, takes that away"
            .to_owned(),
        StartRefusal::KeptForFirst { first } => kept_for_first(first),
    };
    refusal(refused.code(), message)
}

/// What a refusal says of the room that `first`, a task's title or id, keeps (#2956 FR-017).
pub(crate) fn kept_for_first(first: &str) -> String {
    format!("this room is kept for \"{first}\", which runs first: the task stays in TODO")
}

/// [`start_refusal`] of a start judged on `board`, which knows the titles.
fn refused_start(refused: StartRefusal, board: &Loaded) -> CoordinatorCallError {
    let named = match refused {
        StartRefusal::KeptForFirst { first } => StartRefusal::KeptForFirst {
            first: board
                .task(&first)
                .map_or(first.clone(), |t| t.task.title.clone()),
        },
        other => other,
    };
    start_refusal(&named)
}

fn str_arg<'a>(args: &'a Value, name: &str) -> Option<&'a str> {
    args.get(name).and_then(Value::as_str)
}

fn required<'a>(args: &'a Value, name: &str) -> Result<&'a str, CoordinatorCallError> {
    str_arg(args, name)
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| {
            refusal(
                "invalid_argument",
                format!("{name} must be one non-empty string"),
            )
        })
}

/// What the board of `loaded` says `t` waits for (FR-051).
pub(super) fn waiting(t: &StoredTask, loaded: &Loaded) -> Option<WaitCause> {
    let blocked = !t.blocks().is_empty();
    if t.machine_wait && !blocked && loaded.wants_session(&t.task.id) {
        return Some(WaitCause::Machine);
    }
    let checks = loaded
        .checks
        .get(&t.task.id)
        .copied()
        .unwrap_or(Checks::NotReported);
    let cause = wait_cause(&loaded.board, loaded.board.item(&t.task.id)?, checks);
    cause.or_else(|| review_cause(&loaded.gate(&t.task.id)))
}

/// What an item in REVIEW/SHIP waits for (FR-046, FR-049): the first thing its merge needs.
fn review_cause(gate: &Gate) -> Option<WaitCause> {
    match gate {
        Gate::Decision => Some(WaitCause::Decision),
        Gate::NoSlot => Some(WaitCause::Phase {
            phase: Phase::ReviewShip,
        }),
        Gate::Dependency => Some(WaitCause::Dependency),
        Gate::Checks => Some(WaitCause::Checks),
        Gate::NoChecks => Some(WaitCause::NoChecks),
        Gate::Unreadable(reason) => Some(WaitCause::GithubUnreadable { reason: *reason }),
        Gate::GithubReview => Some(WaitCause::GithubReview),
        Gate::GithubRule => Some(WaitCause::GithubRule),
        Gate::Refused(_) => Some(WaitCause::MergeRefused),
        Gate::Draft { .. } => Some(WaitCause::Draft),
        Gate::Closed | Gate::Merging | Gate::OnHold | Gate::Blocked | Gate::Merge { .. } => None,
    }
}

/// The decision the client shows of an item: the one that holds, or the last one carried out.
fn decision_row(
    t: &StoredTask,
    loaded: &Loaded,
) -> Option<micold_core::platform::client_api::messages::TaskDecisionRow> {
    let over = |d: &&StoredDecision| {
        d.void.is_none() && !(d.decision.kind == DecisionKind::Auto && !d.merged_any())
    };
    let shown = loaded
        .decision(&t.task.id)
        .or_else(|| loaded.decisions(&t.task.id).filter(over).last())?;
    let failed = |ready: &Option<Ready>| match ready {
        Some(Ready::Failed(reason)) => Some(reason.clone()),
        _ => None,
    };
    let heads = &shown.decision.heads;
    Some(
        micold_core::platform::client_api::messages::TaskDecisionRow {
            kind: shown.decision.kind,
            by: shown.by.as_ref().map(|(_, name)| name.clone()),
            at: shown.decided_at,
            merging: shown.decision.merging,
            error: shown
                .error
                .clone()
                .or_else(|| heads.iter().find_map(|h| h.reason.clone()))
                .or_else(|| heads.iter().find_map(|h| failed(&h.ready))),
        },
    )
}

/// A task as `list_queue` returns it: no brief, no daemon (FR-062, FR-085).
pub fn task_value(t: &StoredTask, loaded: &Loaded) -> Value {
    json!({
        "id": t.task.id,
        "title": t.task.title,
        "project": t.task.project,
        "phase": t.phase_text(),
        "phase_since": t.since,
        "holds_slot": holds_slot(t),
        "blocks": t.blocks().into_iter().map(|c| c.as_str()).collect::<Vec<_>>(),
        "waiting": waiting(t, loaded),
        "issue": t.issue.as_ref().map(|(repository, number)| json!({
            "repository": repository, "number": number,
        })),
        "fast_path": t.fast_path,
        "returning": returning(t),
        "bounces": t.bounces,
        "after": t.task.after,
        "position": t.task.position,
        "unit": t.unit,
        "on_hold": t.hold.as_ref().map(|hold| json!({
            "since": hold.at, "by": hold.by.name(), "for": hold.for_task,
        })),
        "waits_for_room": matches!(&t.place, ItemState::Open(o)
            if matches!(o.slot, Slot::AfterHold { .. })),
        "first": super::holds::first_value(t, loaded),
    })
}

/// Whether the task waits for room to come back to an earlier phase (FR-014).
fn returning(t: &StoredTask) -> bool {
    matches!(&t.place, ItemState::Open(o) if o.want.is_some_and(|w| w.cause.is_return()))
}

/// Whether the task is counted in its phase (FR-010).
fn holds_slot(t: &StoredTask) -> bool {
    match &t.place {
        ItemState::Open(o) => o.holds_slot(),
        ItemState::Ended(_) => false,
    }
}

/// The board of `project` as `list_queue` returns it: the slots held, the limit and the paused
/// items of every phase, of every coordinator's items; the rules and the global cap.
fn board_value(project: &str, loaded: &Loaded) -> Value {
    let held = Occupancy::of(&loaded.board);
    let with = |phase: Phase, slot: Slot| {
        loaded
            .board
            .items
            .iter()
            .filter(|i| i.project == project)
            .filter_map(|i| i.open())
            .filter(|o| o.phase == phase && o.slot == slot)
            .count()
    };
    let phases: serde_json::Map<String, Value> = Phase::ALL
        .into_iter()
        .map(|phase| {
            (
                phase.as_str().to_owned(),
                json!({
                    "n": held.count(project, phase),
                    "limit": loaded.board.limit(project, phase),
                    "paused": with(phase, Slot::Paused),
                    "on_hold": with(phase, Slot::OnHold),
                }),
            )
        })
        .collect();
    let rules = loaded
        .board
        .limits
        .get(project)
        .cloned()
        .unwrap_or_default();
    json!({
        "project": project,
        "phases": phases,
        "rules": {
            "max_ci_bounces": rules.max_ci_bounces,
            "return_overflow": rules.return_overflow,
            "review_reminder_hours": rules.review_reminder_hours,
            "fast_path_label": rules.fast_path_label,
            "no_checks_green": rules.no_checks_green,
            "auto_start": rules.auto_start,
            "max_waiting_in_plan": rules.max_waiting_in_plan,
        },
        "require_approval": !loaded.approval_off.contains(project),
        "global_cap": { "n": held.active(), "limit": loaded.board.global_cap },
    })
}

/// The board as stored.
pub(super) fn loaded(env: &QueueEnv<'_>) -> Result<Loaded, CoordinatorCallError> {
    let units = env.units.units().map_err(internal)?;
    env.queue.board(&units).map_err(internal)
}

/// What an event about `unit` says of it (#2995 FR-038), whose daemon has started `starts` times in its
/// pod; `None` when the board cannot be read.
/// **Blocking.**
pub(crate) fn about(
    coordination: &crate::coordination::service::CoordinationService,
    unit: &micold_core::coordination::unit::StoredUnit,
    starts: Option<u64>,
) -> Option<super::unit_supervision::About> {
    let board = loaded(&coordination.queue_env()).ok()?;
    let id = unit.record.id.as_str();
    let task = board
        .tasks
        .iter()
        .find(|t| t.is_open() && t.unit.as_deref() == Some(id));
    let health = super::worker_evidence::health_of(coordination, id);
    Some(super::unit_supervision::About {
        reference: super::worker_pods::ref_at(
            coordination,
            &unit.record.project,
            &unit.record.worktree,
        ),
        needs_worker: task.is_some_and(|t| board.wants_session(&t.task.id)),
        task: task.map(|t| t.task.id.clone()),
        failure: health.as_ref().and_then(|h| h.of_cut_off().cloned()),
        started_again: health.is_some() && starts.is_some_and(|starts| starts > 1),
        last_end: health.and_then(|h| h.measurements.last_end),
    })
}

fn tasks_of(stored: &[StoredTask]) -> Vec<Task> {
    stored.iter().map(|t| t.task.clone()).collect()
}

fn find<'a>(stored: &'a [StoredTask], id: &str) -> Result<&'a StoredTask, CoordinatorCallError> {
    stored
        .iter()
        .find(|t| t.task.id == id)
        .ok_or_else(|| start_refusal(&StartRefusal::UnknownTask))
}

/// Cancel `task` of `coordinator`'s queue (FR-065): in TODO only.
pub fn cancel(
    env: &QueueEnv<'_>,
    coordinator: &str,
    task: &str,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let (cancelled, pointers, _) = change(env, &Projects::default(), None, |board| {
        let t = board
            .task(task)
            .filter(|t| t.task.coordinator == coordinator)
            .ok_or(StartRefusal::UnknownTask)?;
        if let Some(refused) = state_refusal(t.task.state) {
            return Err(refused);
        }
        board.end(task, Ending::Cancelled, MoveCause::Cancelled);
        Ok(())
    })?;
    judged(env, cancelled, pointers)
        .map(|(_, pointers)| pointers)
        .map_err(|refused| start_refusal(&refused))
}

/// Move `task` to `position` in `coordinator`'s queue (FR-065): starts nothing.
pub fn move_task(
    env: &QueueEnv<'_>,
    coordinator: &str,
    task: &str,
    position: usize,
) -> Result<(), CoordinatorCallError> {
    let stored = env.queue.list(Some(coordinator)).map_err(internal)?;
    let t = find(&stored, task)?;
    if let Some(refused) = state_refusal(t.task.state) {
        return Err(start_refusal(&refused));
    }
    let moves = reorder(&tasks_of(&stored), task, position)
        .ok_or_else(|| start_refusal(&StartRefusal::UnknownTask))?;
    env.queue.set_held(task, false).map_err(internal)?;
    env.queue.set_positions(&moves).map_err(internal)
}

/// Serve a queue tool other than `start_task` for `coordinator`, whose selection (identities) is
/// `selection`; `identity_of` maps a project as a call names it to its identity, and
/// `repositories_of` an identity to its repositories' labels.
#[allow(clippy::too_many_arguments)]
pub fn serve(
    env: &QueueEnv<'_>,
    coordinator: &str,
    selection: &[String],
    identity_of: &dyn Fn(&str) -> Option<String>,
    repositories_of: &dyn Fn(&str) -> Vec<String>,
    tool: &str,
    args: &str,
) -> Result<(Value, Vec<Pointer>), CoordinatorCallError> {
    let args: Value =
        serde_json::from_str(args).map_err(|e| refusal("invalid_argument", e.to_string()))?;
    match tool {
        "enqueue_task" => {
            let named = required(&args, "project")?;
            let project = identity_of(named).unwrap_or_else(|| named.to_owned());
            let new = Enqueue {
                project: &project,
                title: required(&args, "title")?,
                brief: str_arg(&args, "brief").unwrap_or_default(),
                after: str_arg(&args, "after").filter(|a| !a.is_empty()),
            };
            let issue = issue_arg(&args, &repositories_of(&project))?;
            let issue = issue
                .as_ref()
                .map(|(label, number)| (label.as_str(), *number));
            match env
                .queue
                .enqueue_for_issue(coordinator, new, issue, selection, env.now)
                .map_err(internal)?
            {
                // Not a capacity transition: the coordinator decides when to start it. A task
                // after one that ended without being done is BLOCKED at once (FR-061).
                Ok(t) => {
                    let pointers = advance(env, &Projects::of(coordinator, selection))?;
                    Ok((one_value(env, &t.task.id)?, pointers))
                }
                Err(refused) => {
                    let message = match &refused {
                        micold_core::coordination::queue::EnqueueRefusal::ProjectNotAssigned(p) => {
                            format!("project {named} ({p}) is not in your selection; ask the user to add it")
                        }
                        micold_core::coordination::queue::EnqueueRefusal::EmptyBrief => {
                            "brief must not be blank".to_owned()
                        }
                        micold_core::coordination::queue::EnqueueRefusal::TooLarge => {
                            "the brief is over 16 KiB or the title over 200 bytes".to_owned()
                        }
                        micold_core::coordination::queue::EnqueueRefusal::QueueFull => {
                            "the queue holds 200 unfinished tasks".to_owned()
                        }
                        micold_core::coordination::queue::EnqueueRefusal::Edge(_) => {
                            "after must name a task of your queue that does not wait for this one"
                                .to_owned()
                        }
                    };
                    Err(refusal(refused.code(), message))
                }
            }
        }
        "list_queue" => {
            let loaded = loaded(env)?;
            let mine = loaded
                .tasks
                .iter()
                .filter(|t| t.task.coordinator == coordinator);
            let rows: Vec<Value> = mine.map(|t| task_value(t, &loaded)).collect();
            let boards: Vec<Value> = selection
                .iter()
                .map(|project| board_value(project, &loaded))
                .collect();
            Ok((json!({ "tasks": rows, "boards": boards }), vec![]))
        }
        "reorder_task" => {
            let task = required(&args, "task")?;
            let position = args
                .get("position")
                .and_then(Value::as_u64)
                .ok_or_else(|| refusal("invalid_argument", "position must be 0 or more"))?;
            move_task(
                env,
                coordinator,
                task,
                usize::try_from(position).unwrap_or(usize::MAX),
            )?;
            Ok((json!({ "task": task, "position": position }), vec![]))
        }
        "cancel_task" => {
            let task = required(&args, "task")?;
            let pointers = cancel(env, coordinator, task)?;
            Ok((json!({ "task": task, "phase": "cancelled" }), pointers))
        }
        "hold_task" | "resume_task" | "clear_task_first" => {
            let task = required(&args, "task")?;
            own(env, coordinator, task)?;
            let by = super::holds::OrderedBy::Coordinator {
                coordinator: coordinator.to_owned(),
            };
            let pointers = match tool {
                "hold_task" => super::holds::hold(env, &by, task)?,
                "resume_task" => super::holds::resume(env, &by, task)?,
                _ => super::holds::clear_first(env, &by, task)?,
            };
            Ok((one_value(env, task)?, pointers))
        }
        "run_task_first" => {
            let task = required(&args, "task")?;
            own(env, coordinator, task)?;
            let hold: Option<Vec<String>> =
                match args.get("hold").filter(|h| !h.is_null()) {
                    None => None,
                    Some(hold) => Some(serde_json::from_value(hold.clone()).map_err(|_| {
                        refusal("invalid_argument", "hold must be a list of task ids")
                    })?),
                };
            for held in hold.iter().flatten() {
                env.queue
                    .get(held)
                    .map_err(internal)?
                    .filter(|t| t.task.coordinator == coordinator)
                    .ok_or_else(|| start_refusal(&StartRefusal::UnknownTask))?;
            }
            super::holds::run_first_for(env, coordinator, task, hold.as_deref())
        }
        "set_task_after" => {
            let task = required(&args, "task")?;
            let after = str_arg(&args, "after").filter(|a| !a.is_empty());
            let projects = Projects::of(coordinator, selection);
            // Judged under the lock of the board: two edges set at once could make a cycle.
            let (set, pointers, _) = change(env, &projects, None, |b| {
                let mine = b.tasks.iter().filter(|t| t.task.coordinator == coordinator);
                let mine: Vec<StoredTask> = mine.cloned().collect();
                if !find(&mine, task)?.is_open() {
                    return Err(start_refusal(&StartRefusal::TaskFinished));
                }
                if let Some(a) = after {
                    edge_check(&tasks_of(&mine), Some(task), a).map_err(|e| {
                        refusal(
                            e.code(),
                            "after must name a task of your queue that does not wait for this one",
                        )
                    })?;
                }
                b.set_after(task, after);
                Ok(())
            })?;
            let ((), pointers) = judged(env, set, pointers)?;
            Ok((one_value(env, task)?, pointers))
        }
        _ => Err(refusal("not_found", "no such tool")),
    }
}

/// The user removes what the BLOCKED `task` comes after (`remove_task_dependency`, FR-017).
pub fn remove_dependency(
    env: &QueueEnv<'_>,
    task: &str,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    // The edge and the mark it made go in one transaction: a reader never sees one without the other.
    let (removed, pointers, _) = change(env, &Projects::default(), None, |b| {
        let t = b
            .task(task)
            .ok_or_else(|| refusal("not_found", "no such task"))?;
        if !t.blocks().contains(&BlockCause::Dependency) {
            return Err(refusal(
                "not_blocked",
                "the task is not blocked by the task it comes after",
            ));
        }
        b.set_after(task, None);
        Ok(())
    })?;
    let ((), pointers) = judged(env, removed, pointers)?;
    Ok(pointers)
}

/// Refuses a task that is not one of `coordinator`'s, or is over.
fn own(env: &QueueEnv<'_>, coordinator: &str, task: &str) -> Result<(), CoordinatorCallError> {
    let t = env.queue.get(task).map_err(internal)?;
    let refused = match t.filter(|t| t.task.coordinator == coordinator) {
        None => StartRefusal::UnknownTask,
        Some(t) if !t.is_open() => StartRefusal::TaskFinished,
        Some(_) => return Ok(()),
    };
    Err(start_refusal(&refused))
}

pub(super) fn one_value(env: &QueueEnv<'_>, id: &str) -> Result<Value, CoordinatorCallError> {
    let loaded = loaded(env)?;
    Ok(loaded
        .task(id)
        .map_or(Value::Null, |t| task_value(t, &loaded)))
}

/// `enqueue_task`'s `issue` (FR-020): one of the project's repositories, or its only one, and the
/// number.
fn issue_arg(
    args: &Value,
    labels: &[String],
) -> Result<Option<(String, u64)>, CoordinatorCallError> {
    let Some(issue) = args.get("issue").filter(|i| !i.is_null()) else {
        return Ok(None);
    };
    let number = issue
        .get("number")
        .and_then(Value::as_u64)
        .filter(|n| *n >= 1 && i64::try_from(*n).is_ok())
        .ok_or_else(|| refusal("invalid_argument", "issue.number must be 1 or more"))?;
    let label = super::pr_watch::repository_of(labels, str_arg(issue, "repository"))?;
    Ok(Some((label, number)))
}

/// `start_task`'s first half (FR-062, #2814 FR-004): the rules and the free place are judged and
/// the place is taken in one transaction, into PLAN, or into IMPLEMENT for a `fast_path` task. A
/// task whose project left the selection is BLOCKED for it. Whether it skips PLAN is kept when it is
/// refused: `capacity_free` then names the phase it waits for (FR-016). What other items' moves are
/// to tell is parked.
pub fn claim(
    env: &QueueEnv<'_>,
    coordinator: &str,
    selection: &[String],
    task: &str,
    fast_path: bool,
) -> Result<StoredTask, CoordinatorCallError> {
    let projects = Projects::of(coordinator, selection);
    let (claimed, pointers, done) = change(env, &projects, None, |board| {
        let target = start_phase(fast_path);
        board.reselected(task, selection);
        if board
            .task(task)
            .is_some_and(|t| t.task.coordinator == coordinator && t.place_in(Phase::Todo))
        {
            board.set_fast_path(task, fast_path);
        }
        start_check(&board.board, coordinator, task, selection, target)?;
        let cause = if fast_path {
            MoveCause::FastPath
        } else {
            MoveCause::Started
        };
        board.enter(task, target, cause, env.now);
        Ok(())
    })?;
    env.outbox.park(env.now, pointers);
    // Only a refusal for capacity is remembered (#2883): a start that fails for another cause
    // must not be woken by `capacity_free`, or two coordinators wake each other without end.
    match &claimed {
        Err(StartRefusal::NoCapacity { .. } | StartRefusal::KeptForFirst { .. }) => env
            .queue
            .mark_capacity_refused(coordinator, env.now)
            .map_err(internal)?,
        Ok(()) => env
            .queue
            .clear_capacity_refused(coordinator)
            .map_err(internal)?,
        Err(_) => {}
    }
    claimed.map_err(|refused| refused_start(refused, &done.after))?;
    done.after
        .task(task)
        .cloned()
        .ok_or_else(|| start_refusal(&StartRefusal::UnknownTask))
}

/// `start_task`'s way in (#2816, FR-008, FR-010): the queue's rules, then `judge` on the task's
/// project, then [`claim`]. `judge` may take as long as GitHub does, so no place is held meanwhile
/// and `claim` judges the rules again. What the project misses is kept on the task until its next
/// start; only a refusal for a full board comes after it.
pub fn admit(
    env: &QueueEnv<'_>,
    coordinator: &str,
    selection: &[String],
    task: &str,
    fast_path: bool,
    judge: &mut dyn FnMut(&str) -> Result<(), CoordinatorCallError>,
) -> Result<StoredTask, CoordinatorCallError> {
    let mut board = loaded(env)?;
    board.reselected(task, selection);
    let target = start_phase(fast_path);
    let project = match start_check(&board.board, coordinator, task, selection, target) {
        Ok(_) | Err(StartRefusal::NoCapacity { .. } | StartRefusal::KeptForFirst { .. }) => {
            board.task(task).map(|t| t.task.project.clone())
        }
        Err(_) => None,
    };
    let mine = |t: &StoredTask| t.task.coordinator == coordinator;
    // The coordinator acts on its task: auto-start may try it again (#2910).
    if board.task(task).is_some_and(mine) {
        env.queue.set_held(task, false).map_err(internal)?;
    }
    let record = |refused: Option<&CoordinatorCallError>| {
        if board.task(task).is_some_and(mine) {
            let access = refused.and_then(|r| r.access.as_ref());
            env.queue.set_start_refusal(task, access).map_err(internal)
        } else {
            Ok(())
        }
    };
    if let Some(project) = &project {
        let judged = judge(project);
        record(judged.as_ref().err())?;
        judged?;
        return claim(env, coordinator, selection, task, fast_path);
    }
    // The rules refuse it as the board stands: `claim` says why, and blocks what is to be blocked.
    record(None)?;
    let claimed = claim(env, coordinator, selection, task, fast_path)?;
    // The board moved in between. It is judged now, and put back when its project misses something.
    if let Err(refused) = judge(&claimed.task.project) {
        unclaim(env, task)?;
        record(Some(&refused))?;
        return Err(refused);
    }
    Ok(claimed)
}

/// Puts a started task without a unit back into TODO: its start failed.
fn unclaim(env: &QueueEnv<'_>, task: &str) -> Result<(), CoordinatorCallError> {
    let ((), pointers, _) = change(env, &Projects::default(), None, |board| {
        if board
            .task(task)
            .is_some_and(|t| t.is_open() && t.unit.is_none() && !t.place_in(Phase::Todo))
        {
            board.enter(task, Phase::Todo, MoveCause::StartFailed, env.now);
        }
    })?;
    env.outbox.park(env.now, pointers);
    Ok(())
}

/// `start_task`'s second half (FR-062): link the unit the start answered with (`started`, its id).
/// A refused start, or one whose unit cannot be linked, puts the task back into TODO, so a task is
/// never left started with no unit. The linked unit's id.
pub fn link_start(
    env: &QueueEnv<'_>,
    task: &str,
    started: Result<String, CoordinatorCallError>,
) -> Result<String, CoordinatorCallError> {
    // Refused for want of host room after the claim: its coordinator hears when there is some
    // (#2937).
    let no_room = started
        .as_ref()
        .is_err_and(|r| matches!(&*r.code, "no_capacity" | "kept_for_first"));
    let linked = started.and_then(|unit| match env.queue.link_unit(task, &unit) {
        Ok(true) => Ok(unit),
        Ok(false) => Err(internal("the started unit could not be linked to its task")),
        Err(error) => Err(internal(error)),
    });
    if linked.is_err() {
        if no_room {
            if let Some(refused) = env.queue.get(task).map_err(internal)? {
                env.queue
                    .mark_capacity_refused(&refused.task.coordinator, env.now)
                    .map_err(internal)?;
            }
        }
        if let Err(error) = unclaim(env, task) {
            tracing::warn!(error = %error.message, task, "queue: a failed start not undone");
        }
    }
    linked
}

/// The branch a task's worker starts on; with the project, the unit key a boot step finds.
pub fn task_branch(task: &str) -> String {
    format!("task-{}", task.split('-').next().unwrap_or(task))
}

/// The branch of start `attempt` of a task: one sent back to TODO starts on a branch of its own
/// (#2814 research R8).
pub fn attempt_branch(task: &str, attempt: u32) -> String {
    let branch = task_branch(task);
    match attempt {
        0 | 1 => branch,
        _ => format!("{branch}-{attempt}"),
    }
}

/// Settle every item (FR-063): one whose unit ended ends, its dependents are BLOCKED when it is not
/// done, and what waited for its place moves. The pointers to deliver.
pub fn settle(env: &QueueEnv<'_>) -> Result<Vec<Pointer>, CoordinatorCallError> {
    advance(env, &Projects::default())
}

/// Send `capacity_free` to each of `running` (the coordinators whose runtime is `running`, FR-068)
/// with a startable task (FR-062), only while `slot_free` (some daemon passes the start gate
/// `start_task` meets): keyed by the capacity version as that coordinator counts it, and not while an
/// earlier one of it is unacknowledged, and only to one refused for capacity (#2883). Names no daemon.
pub fn emit_capacity_free(
    env: &QueueEnv<'_>,
    running: &[String],
    slot_free: bool,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    if !slot_free {
        return Ok(Vec::new());
    }
    let loaded = loaded(env)?;
    let tasks: Vec<(&Task, bool)> = loaded
        .tasks
        .iter()
        .map(|t| (&t.task, t.fast_path))
        .collect();
    let capacity = env.queue.capacity().map_err(internal)?;
    // Only a coordinator refused for capacity is woken (#2883).
    let refused = env.queue.capacity_refused().map_err(internal)?;
    let waiting: Vec<String> = running
        .iter()
        .filter(|c| refused.contains(c))
        .cloned()
        .collect();
    let units = env.units.units().map_err(internal)?;
    let mut pointers = Vec::new();
    for (coordinator, list) in capacity_free_for(&waiting, &loaded.board, &tasks) {
        // Room on a host that cannot take the project is none: the start would be refused again, and
        // two such coordinators would wake each other without end (#2937).
        let room = |t: &micold_core::coordination::queue::TaskSummary| {
            env.queue.host_room_for(&t.project, &units).unwrap_or(true)
        };
        if !list.iter().any(room) {
            continue;
        }
        let version = capacity.of(&coordinator);
        let key = format!("{CAPACITY_FREE_EVENT}:{coordinator}:v{version}");
        // Not told: one is still unread, or this version was used, and it stays marked.
        let untold = env
            .messages
            .list(&coordinator)
            .map_err(internal)?
            .iter()
            .any(|(m, s)| {
                m.message.request_id == key
                    || m.message.event_type.as_deref() == Some(CAPACITY_FREE_EVENT)
                        && s.acked_at.is_none()
            });
        if untold {
            continue;
        }
        let body = json!({ "tasks": list }).to_string();
        pointers.extend(store_event(
            &env.message_env(),
            &coordinator,
            &key,
            CAPACITY_FREE_EVENT,
            "capacity free: you can start a queued task",
            &body,
        )?);
        env.queue
            .clear_capacity_refused(&coordinator)
            .map_err(internal)?;
    }
    Ok(pointers)
}

/// The event type of a task auto-start started (#2910, FR-008).
pub const AUTO_STARTED_EVENT: &str = "auto_started";
/// The event type of a start auto-start tried and failed (#2910, edge case).
pub const AUTO_START_FAILED_EVENT: &str = "auto_start_failed";

/// `t` as the auto-start selector reads it.
pub(super) fn candidate(t: &StoredTask) -> Candidate<'_> {
    Candidate {
        task: &t.task,
        fast_path: t.fast_path,
        created_at: t.created_at,
        passed_over: t.held,
    }
}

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

/// The pools of host room whose next place a first task keeps from `task`, or from a worker without a
/// queued one, each with the title of that first task (#2956 FR-017). **Blocking.**
pub fn kept_host_room(
    env: &QueueEnv<'_>,
    task: Option<&str>,
) -> Result<BTreeMap<Pool, String>, CoordinatorCallError> {
    if !env.queue.has_first().map_err(internal)? {
        return Ok(BTreeMap::new());
    }
    let loaded = loaded(env)?;
    let title = |id: String| {
        loaded
            .task(&id)
            .map_or(id.clone(), |t| t.task.title.clone())
    };
    let kept = kept_pools(&loaded.board, task).into_iter();
    Ok(kept.map(|(pool, first)| (pool, title(first))).collect())
}

/// The refusal of a worker whose host room is kept for the first task `title`.
pub(super) fn kept_refusal(title: &str, of_task: bool) -> CoordinatorCallError {
    let message = if of_task {
        kept_for_first(title)
    } else {
        format!("this room is kept for \"{title}\", which runs first: try again later")
    };
    refusal("kept_for_first", message)
}

/// Tell the coordinator once per start of `task` that the runtime started it (`started` has the unit),
/// by auto-start or as a first task, or could not (`started` has the cause), and pass over a failed one
/// until the coordinator starts it, or a person marks it first again (#2910 FR-008, #2956 FR-016). The
/// pointers to deliver.
pub fn tell_auto_start(
    env: &QueueEnv<'_>,
    task: &StoredTask,
    started: Result<&str, &CoordinatorCallError>,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let (kind, subject, mut body) = match started {
        Ok(unit) => (
            AUTO_STARTED_EVENT,
            format!("auto-started: {}", task.task.title),
            json!({ "task": task.task.id, "title": task.task.title,
                    "project": task.task.project, "unit": unit }),
        ),
        Err(refused) => {
            env.queue.set_held(&task.task.id, true).map_err(internal)?;
            (
                AUTO_START_FAILED_EVENT,
                format!("auto-start failed: {}", task.task.title),
                json!({ "task": task.task.id, "title": task.task.title,
                        "project": task.task.project, "code": refused.code,
                        "cause": refused.message }),
            )
        }
    };
    let mut key = format!("{kind}:{}:a{}", task.task.id, task.attempt);
    if task.first.is_some() {
        body["first"] = json!(true);
        // Marked again it is tried again, in the same attempt.
        key.push_str(&format!(":{}", task.orders));
    }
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

/// Boot (data-model.md, *Boot*): each started task with no unit is linked to the live unit of its
/// key or put back into TODO, and what a crash left untold is told. Starts nothing.
pub fn boot(env: &QueueEnv<'_>) -> Result<(), CoordinatorCallError> {
    // A worker that is starting has no unit yet either (#2915): its driver goes on with it.
    let starting: BTreeSet<String> = env
        .queue
        .worker_rows()
        .map_err(internal)?
        .into_iter()
        .filter(|row| row.state == WorkerState::Starting)
        .filter_map(|row| row.task)
        .collect();
    for t in env.queue.list(None).map_err(internal)? {
        if starting.contains(&t.task.id) {
            continue;
        }
        if !t.is_open() || t.place_in(Phase::Todo) || t.unit.is_some() {
            continue;
        }
        match env
            .units
            .live_unit(&t.task.project, &attempt_branch(&t.task.id, t.attempt))
            .map_err(internal)?
        {
            Some(unit) => env
                .queue
                .link_unit(&t.task.id, unit.record.id.as_str())
                .map(|_| ())
                .map_err(internal)?,
            None => unclaim(env, &t.task.id)?,
        }
    }
    // No daemon is linked yet: they are typed once their sessions are placed.
    let pointers = super::board::tell_again(env)?;
    env.outbox.park(env.now, pointers);
    env.outbox.park(env.now, untyped(env)?);
    Ok(())
}

/// The pointers a stopped process may not have typed: one for each reader with one outstanding, the
/// coordinators, whatever is left of their items and workers (#2977), and the workers that run. A
/// reader that did get it reads its inbox once more.
fn untyped(env: &QueueEnv<'_>) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let units = env.units.units().map_err(internal)?;
    let running: BTreeSet<&str> = units
        .iter()
        .filter(|u| u.record.state == UnitState::Running)
        .filter_map(|u| u.session_id.as_deref())
        .collect();
    let all = env.messages.list_all().map_err(internal)?;
    let readers: BTreeSet<(&str, Option<&str>)> = all
        .iter()
        .map(|(m, _)| {
            (
                m.message.coordinator.as_str(),
                m.message.to_session.as_deref(),
            )
        })
        .filter(|(_, session)| session.is_none_or(|s| running.contains(s)))
        .collect();
    Ok(readers
        .into_iter()
        .filter_map(|(coordinator, session)| {
            let theirs = all
                .iter()
                .filter(|(m, _)| m.message.coordinator == coordinator);
            let count = super::outbox::outstanding(theirs, session).len();
            (count > 0).then(|| Pointer {
                coordinator: coordinator.to_owned(),
                session: session.map(str::to_owned),
                text: pointer_text(count),
            })
        })
        .collect())
}

/// A removed coordinator's queue (FR-068): its tasks in TODO are cancelled, and its started ones
/// end by their pull requests and their worker's `done`.
pub fn close_coordinator(
    env: &QueueEnv<'_>,
    coordinator: &str,
) -> Result<(), CoordinatorCallError> {
    let ((), pointers, _) = change(env, &Projects::default(), Some(coordinator), |_| ())?;
    env.outbox.park(env.now, pointers);
    Ok(())
}

/// The coordinators whose runtime is `running` (FR-068): the only ones `capacity_free` reaches.
pub(crate) fn running_coordinators(
    coordination: &crate::coordination::service::CoordinationService,
) -> Result<Vec<String>, CoordinatorCallError> {
    Ok(coordination
        .coordinator_runtime
        .live()
        .map_err(internal)?
        .into_iter()
        .filter(|r| r.state == micold_core::coordination::coordinator_pod::PodState::Running)
        .map(|r| r.coordinator)
        .collect())
}

/// Whether every worker gets a pod of its own (#2915): [`super::announce`] is then the only one that
/// says that there is room, and no transition does.
fn own_pods(coordination: &crate::coordination::service::CoordinationService) -> bool {
    coordination.worker_service().is_some()
}

/// A capacity transition may have happened (a unit ended, a coordinator runs again, a daemon
/// came or went; research R18): settle the tasks whose unit ended, record a transition when
/// `bump`, send `capacity_free` to the running coordinators with a startable task and type the
/// pointers. `slot_free`: whether some daemon has room for a worker (a unit that just ended frees
/// one). Errors are logged: the next transition retries. **Blocking.**
pub(crate) fn capacity_changed(
    coordination: &crate::coordination::service::CoordinationService,
    directory: &dyn crate::fleet::directory::LinkDirectory,
    handle: &tokio::runtime::Handle,
    bump: bool,
    slot_free: bool,
) {
    let env = coordination.queue_env();
    let slot_free = slot_free && !own_pods(coordination);
    let run = || -> Result<Vec<Pointer>, CoordinatorCallError> {
        if bump {
            env.queue.bump_capacity().map_err(internal)?;
        }
        let pointers = advance(&env, &Projects::read(coordination))?;
        let free = running_coordinators(coordination)
            .and_then(|running| emit_capacity_free(&env, &running, slot_free));
        judged(&env, free, pointers).map(|(free, mut pointers)| {
            pointers.extend(free);
            pointers
        })
    };
    match run() {
        Ok(pointers) => {
            coordination.messages_changed();
            super::coordinator_calls::deliver_or_park(coordination, directory, handle, &pointers);
        }
        Err(error) => {
            tracing::warn!(code = %error.code, "queue: capacity change not handled: {}", error.message);
        }
    }
}

/// Moves the board on and types what it told, now and what it could not before. `fresh`: the daemons
/// were looked at just before, so room on them is given. Errors are logged: the next run retries. **Blocking.**
pub(crate) fn board_changed(
    coordination: &crate::coordination::service::CoordinationService,
    directory: &dyn crate::fleet::directory::LinkDirectory,
    handle: &tokio::runtime::Handle,
    fresh: bool,
) {
    let env = coordination.queue_env();
    let missed = super::board::tell_missed(&env);
    let projects = Projects {
        fresh,
        ..Projects::read(coordination)
    };
    match judged(&env, advance_seen(&env, &projects), missed) {
        Ok(((moved, changed), mut pointers)) => {
            pointers.extend(moved);
            if changed || !pointers.is_empty() {
                coordination.messages_changed();
            }
            super::coordinator_calls::deliver_or_park(coordination, directory, handle, &pointers);
        }
        Err(error) => {
            tracing::warn!(code = %error.code, "board: not moved on: {}", error.message);
        }
    }
}

/// Parks and brings back the workers whose items moved ([`super::board_sessions`]). Errors are
/// logged: the next tick looks again. **Blocking.**
fn sessions_looked_at(
    coordination: &crate::coordination::service::CoordinationService,
    directory: &dyn crate::fleet::directory::LinkDirectory,
    handle: &tokio::runtime::Handle,
    room: &dyn Fn(&str) -> bool,
    came_up: &dyn Fn(&str),
) {
    let env = super::board_sessions::SessionsEnv {
        queue: coordination.queue_env(),
        directory,
        handle,
        looks: &coordination.looks,
        room,
        worker_model: &|coordinator| coordination.worker_model(coordinator),
        came_up,
    };
    match super::board_sessions::run(&env) {
        Ok((pointers, changed)) => {
            if changed || !pointers.is_empty() {
                coordination.messages_changed();
            }
            super::coordinator_calls::deliver_or_park(coordination, directory, handle, &pointers);
        }
        Err(error) => {
            tracing::warn!(code = %error.code, "board: sessions not looked at: {}", error.message);
        }
    }
}

/// Types the parked pointers whose session is placed; the others wait for the next tick.
/// **Blocking.**
fn deliver_parked(
    coordination: &crate::coordination::service::CoordinationService,
    directory: &dyn crate::fleet::directory::LinkDirectory,
    handle: &tokio::runtime::Handle,
) {
    // A removed coordinator reads nothing any more, and its pointers do not expire. Rows that cannot be
    // read drop none.
    let live = coordination.coordinator_runtime.live().ok();
    let removed = |p: &Pointer| {
        p.session.is_none()
            && live
                .as_ref()
                .is_some_and(|rows| !rows.iter().any(|r| r.coordinator == p.coordinator))
    };
    let (since, pointers): (Vec<i64>, Vec<Pointer>) = coordination
        .outbox
        .take_parked(&*coordination.messages, coordination.now())
        .into_iter()
        .filter(|(_, p)| !removed(p))
        .unzip();
    let left =
        super::coordinator_calls::deliver_pointers(coordination, directory, handle, &pointers);
    for (since, pointer) in since.into_iter().zip(pointers) {
        if left.contains(&pointer) {
            coordination.outbox.park(since, [pointer]);
        }
    }
}

/// The board's part of the capacity watch: moves it on, types what was parked, starts a run that
/// posts the plans that are due, and sends `capacity_free` to the coordinators for which the
/// capacity version is not `seen`. The version to pass next. **Blocking.**
pub(crate) fn board_tick(
    coordination: &std::sync::Arc<crate::coordination::service::CoordinationService>,
    directory: &dyn crate::fleet::directory::LinkDirectory,
    handle: &tokio::runtime::Handle,
    seen: Option<Capacity>,
    slot_free: bool,
    room: &dyn Fn(&str) -> bool,
    came_up: &dyn Fn(&str),
) -> Option<Capacity> {
    board_changed(coordination, directory, handle, true);
    sessions_looked_at(coordination, directory, handle, room, came_up);
    super::coordinator_wakes::look(coordination, directory, handle);
    deliver_parked(coordination, directory, handle);
    // GitHub may take minutes to answer, and the watch waits for this tick.
    let posting = std::sync::Arc::clone(coordination);
    handle.spawn_blocking(move || post_plans(&posting));
    let merging = std::sync::Arc::clone(coordination);
    handle.spawn_blocking(move || super::merge_gate::run_tokens(&merging));
    let Ok(now) = coordination.queue.capacity() else {
        return seen;
    };
    let Some(before) = &seen else {
        return Some(now);
    };
    if *before == now {
        return seen;
    }
    let slot_free = slot_free && !own_pods(coordination);
    let env = coordination.queue_env();
    let told = running_coordinators(coordination).and_then(|running| {
        let news: Vec<String> = running
            .into_iter()
            .filter(|c| before.of(c) != now.of(c))
            .collect();
        emit_capacity_free(&env, &news, slot_free)
    });
    match told {
        Ok(pointers) => {
            if !pointers.is_empty() {
                coordination.messages_changed();
            }
            super::coordinator_calls::deliver_or_park(coordination, directory, handle, &pointers);
            Some(now)
        }
        Err(error) => {
            tracing::warn!(code = %error.code, "queue: capacity_free not sent: {}", error.message);
            seen
        }
    }
}

/// Posts the plans that are due on their issues (#2814 FR-022), unless a run in this process does.
/// **Blocking.**
pub(crate) fn post_plans(coordination: &crate::coordination::service::CoordinationService) {
    use micold_core::coordination::pr_monitor::CiReason;
    let rows = coordination.projects().rows.list().unwrap_or_default();
    let base = micold_daemon::trackers::github_http::base_url();
    let target_of = |due: &crate::coordination::board_store::DuePlan| {
        let source = super::pr_watch::source_in(coordination, &rows, &due.project, &due.repository);
        match (source.repo, source.token) {
            (Some(repo), Some(token)) => Ok(super::plan_comment::Target {
                repo,
                gh: Box::new(micold_daemon::trackers::github_http::HttpGh::new(
                    &base, token,
                )),
            }),
            _ => Err(CiReason::NoToken),
        }
    };
    match super::plan_comment::post_due(
        &coordination.queue,
        &coordination.posting,
        &|| coordination.now(),
        &target_of,
    ) {
        Ok(true) => coordination.messages_changed(),
        Ok(false) => {}
        Err(error) => tracing::warn!(%error, "board: plans not posted"),
    }
}

/// Whether the issue of `task` has the label that skips PLAN (#2814 FR-024). A task without an
/// issue, and one whose labels cannot be read, starts in PLAN. **Blocking.**
pub(crate) fn reads_fast_path(
    coordination: &crate::coordination::service::CoordinationService,
    task: &str,
) -> bool {
    let read = || -> Option<bool> {
        let loaded = coordination.queue.board(&[]).ok()?;
        let t = loaded.task(task).filter(|t| t.place_in(Phase::Todo))?;
        let (repository, number) = t.issue.as_ref()?;
        let label = &loaded.board.limits.get(&t.task.project)?.fast_path_label;
        let rows = coordination.projects().rows.list().ok()?;
        let source = super::pr_watch::source_in(coordination, &rows, &t.task.project, repository);
        let gh = micold_daemon::trackers::github_http::HttpGh::new(
            &micold_daemon::trackers::github_http::base_url(),
            source.token?,
        );
        match crate::trackers::github_writes::labels(&gh, &source.repo?, *number) {
            Ok(labels) => Some(labels.iter().any(|l| l.eq_ignore_ascii_case(label))),
            Err(reason) => {
                tracing::info!(task, reason = reason.as_str(), "labels not read: PLAN");
                None
            }
        }
    };
    read().unwrap_or(false)
}

/// The session of each unit, and whether it is parked.
pub(super) type Sessions = BTreeMap<String, (Option<String>, bool)>;

/// The phase of `t`, or how it ended, as the clients read it.
pub(super) fn phase_row(t: &StoredTask) -> micold_core::platform::client_api::messages::TaskPhase {
    use micold_core::platform::client_api::messages::TaskPhase;
    match &t.place {
        ItemState::Open(o) => match o.phase {
            Phase::Todo => TaskPhase::Todo,
            Phase::Plan => TaskPhase::Plan,
            Phase::Implement => TaskPhase::Implement,
            Phase::Ci => TaskPhase::Ci,
            Phase::ReviewShip => TaskPhase::ReviewShip,
        },
        ItemState::Ended(Ending::Done) => TaskPhase::Done,
        ItemState::Ended(Ending::Failed) => TaskPhase::Failed,
        ItemState::Ended(Ending::Cancelled) => TaskPhase::Cancelled,
        ItemState::Ended(Ending::Rejected) => TaskPhase::Rejected,
    }
}

/// A task as the client sees it (contracts/client-api.md, FR-064): no brief, no daemon.
/// `sessions` holds what it shows of each unit.
pub fn task_row(
    t: &StoredTask,
    loaded: &Loaded,
    sessions: &Sessions,
) -> micold_core::platform::client_api::messages::TaskRow {
    use micold_core::platform::client_api::messages::{
        StartEnd, TaskBlock, TaskIssue, TaskPlanRow, TaskRow,
    };
    let phase = phase_row(t);
    let (session, parked) = t
        .unit
        .as_deref()
        .and_then(|unit| sessions.get(unit).cloned())
        .unwrap_or_default();
    // Until the first look after the hold it is as its unit says (#2956 FR-004).
    let blocks = t.blocks();
    let ends = [
        BlockCause::WorkerFailed,
        BlockCause::WorkerStopped,
        BlockCause::WorkspaceLost,
    ];
    let over = ends.iter().any(|cause| blocks.contains(cause));
    let unstopped = session.is_some() && !parked && !over || loaded.unstopped.contains(&t.task.id);
    TaskRow {
        id: t.task.id.clone(),
        coordinator: t.task.coordinator.clone(),
        title: t.task.title.clone(),
        project: t.task.project.clone(),
        phase,
        phase_since: t.since,
        holds_slot: holds_slot(t),
        blocks: t
            .blocks()
            .into_iter()
            .map(|cause| TaskBlock {
                cause,
                detail: match cause {
                    BlockCause::WaitingForRoom => {
                        let facts = loaded.facts.get(&t.task.id);
                        facts.and_then(|facts| facts.waits_for_room.clone())
                    }
                    _ => None,
                },
            })
            .collect(),
        waiting: waiting(t, loaded),
        issue: t.issue.as_ref().map(|(repository, number)| TaskIssue {
            repository: repository.clone(),
            number: *number,
            url: None,
        }),
        fast_path: t.fast_path,
        returning: returning(t),
        bounces: t.bounces,
        parked,
        plan: loaded.plans.get(&t.task.id).map(|p| TaskPlanRow {
            recorded_at: p.recorded_at,
            posted: p.posted,
            post_error: p.post_error.clone(),
        }),
        after: t.task.after.clone(),
        position: t.task.position,
        unit: t.unit.clone(),
        session,
        decision: decision_row(t, loaded),
        review_overdue: t.is_open() && t.review_reminded_at.is_some(),
        merged_without_approval: t.merged_without_approval,
        start_refusal: t.start_refusal.clone(),
        pod: None,
        start_cause: t
            .last_start
            .filter(|_| t.is_open() && t.place_in(Phase::Todo))
            .map(|end| StartEnd {
                no_room: end == LastStart::NoRoom,
                cause: t.start_cause.clone(),
            }),
        hold: t.hold.as_ref().map(|h| Box::new(h.row(unstopped))),
        waits_since: t.waits_since(),
        first: super::holds::first_row(t, loaded, sessions).map(Box::new),
    }
}

/// [`task_row`] with the pod of its worker, whether that has a unit yet or not (#2915).
fn with_pod(
    mut row: micold_core::platform::client_api::messages::TaskRow,
    pods: &[WorkerRecord],
) -> micold_core::platform::client_api::messages::TaskRow {
    let its = |pod: &&WorkerRecord| match &row.unit {
        Some(unit) => pod.unit == *unit,
        None => pod.state == WorkerState::Starting && pod.task.as_ref() == Some(&row.id),
    };
    let pod = pods.iter().find(its).map(super::worker_calls::pod_view);
    row.pod = pod.map(Box::new);
    row
}

/// A user's request names a task by id alone: `not_found` when no queue holds it.
fn users_task(
    coordination: &crate::coordination::service::CoordinationService,
    task: &str,
) -> Result<StoredTask, CoordinatorCallError> {
    coordination
        .queue
        .get(task)
        .map_err(internal)?
        .ok_or_else(|| refusal("not_found", "no such task"))
}

impl crate::coordination::service::CoordinationService {
    pub(crate) fn queue_env(&self) -> QueueEnv<'_> {
        QueueEnv {
            queue: &self.queue,
            messages: &*self.messages,
            units: &*self.units,
            outbox: &self.outbox,
            now: self.now(),
        }
    }

    /// The tasks of `coordinator`, or of every coordinator, each queue in position order (#2778
    /// M5, `list_queue`, the feed's `tasks`). **Blocking.**
    pub fn task_views(
        &self,
        coordinator: Option<&str>,
    ) -> Result<Vec<micold_core::platform::client_api::messages::TaskRow>, CoordinatorCallError>
    {
        use micold_core::fleet::store::CoordinatorStore;
        let known: Vec<String> = self
            .coordinators
            .list()
            .map_err(internal)?
            .iter()
            .map(|c| c.id.as_str().to_owned())
            .collect();
        if coordinator.is_some_and(|only| !known.iter().any(|k| k == only)) {
            return Err(refusal("not_found", "no such coordinator"));
        }
        // A removed coordinator's rows go with it (contracts/client-api.md, *Feed*).
        let (loaded, sessions) = self.board_read()?;
        let pods = self.worker_pods.list().map_err(internal)?;
        Ok(loaded
            .tasks
            .iter()
            .filter(|t| coordinator.is_none_or(|only| t.task.coordinator == only))
            .filter(|t| known.contains(&t.task.coordinator))
            .map(|t| with_pod(task_row(t, &loaded, &sessions), &pods))
            .collect())
    }

    /// The board and the session of each unit.
    pub(super) fn board_read(&self) -> Result<(Loaded, Sessions), CoordinatorCallError> {
        let units = self.units.units().map_err(internal)?;
        let sessions = units
            .iter()
            .map(|u| {
                let id = u.record.id.as_str().to_owned();
                (id, (u.session_id.clone(), u.is_parked()))
            })
            .collect();
        Ok((self.queue.board(&units).map_err(internal)?, sessions))
    }

    fn task_view(
        &self,
        task: &str,
    ) -> Result<micold_core::platform::client_api::messages::TaskRow, CoordinatorCallError> {
        let (loaded, sessions) = self.board_read()?;
        let pods = self.worker_pods.list().map_err(internal)?;
        loaded
            .task(task)
            .map(|t| with_pod(task_row(t, &loaded, &sessions), &pods))
            .ok_or_else(|| refusal("not_found", "no such task"))
    }

    /// The phase of the open item of each unit. **Blocking.**
    pub(crate) fn unit_phases(&self) -> Result<BTreeMap<String, Phase>, CoordinatorCallError> {
        let tasks = self.queue.list(None).map_err(internal)?;
        Ok(tasks
            .into_iter()
            .filter_map(|t| match t.place {
                ItemState::Open(o) => Some((t.unit?, o.phase)),
                ItemState::Ended(_) => None,
            })
            .collect())
    }

    /// The board of every registry project: what holds in it now (#2814, the feed's
    /// `project_boards`). **Blocking.**
    pub fn board_views(
        &self,
    ) -> Result<Vec<micold_core::platform::client_api::messages::ProjectBoard>, CoordinatorCallError>
    {
        use micold_core::platform::client_api::messages::{BoardLimits, BoardRules, ProjectBoard};
        let rows = self.projects().rows.list().map_err(internal)?;
        let loaded = self.queue.board(&[]).map_err(internal)?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let l = loaded
                    .board
                    .limits
                    .get(&row.identity)
                    .cloned()
                    .unwrap_or_default();
                ProjectBoard {
                    limits: BoardLimits {
                        plan: l.plan,
                        implement: l.implement,
                        ci: l.ci,
                        review_ship: l.review_ship,
                    },
                    rules: BoardRules {
                        max_ci_bounces: l.max_ci_bounces,
                        return_overflow: l.return_overflow,
                        review_reminder_hours: l.review_reminder_hours,
                        fast_path_label: l.fast_path_label,
                        no_checks_green: l.no_checks_green,
                        auto_start: l.auto_start,
                        max_waiting_in_plan: l.max_waiting_in_plan,
                    },
                    own: loaded
                        .overrides
                        .get(&row.identity)
                        .cloned()
                        .unwrap_or_default(),
                    global_cap: loaded.board.global_cap,
                    require_approval: !loaded.approval_off.contains(&row.identity),
                    project: row.identity,
                }
            })
            .collect())
    }

    /// The recorded plan of a task (`get_task_plan`, #2814 FR-021). **Blocking.**
    pub fn task_plan(&self, task: &str) -> Result<(String, i64), CoordinatorCallError> {
        self.queue
            .plan(task)
            .map_err(internal)?
            .ok_or_else(|| refusal("not_found", "no such task, or it has no plan"))
    }

    /// The user moves a task (`reorder_queue_task`, FR-065): starts nothing; wakes the feed.
    /// **Blocking.**
    pub fn reorder_as_user(
        &self,
        task: &str,
        position: u32,
    ) -> Result<micold_core::platform::client_api::messages::TaskRow, CoordinatorCallError> {
        let t = users_task(self, task)?;
        let moved = move_task(
            &self.queue_env(),
            &t.task.coordinator,
            task,
            usize::try_from(position).unwrap_or(usize::MAX),
        );
        self.messages_changed();
        moved?;
        self.task_view(task)
    }

    /// The user cancels a task (`cancel_queue_task`, FR-065); its dependents block, and their
    /// `task_blocked` events reach the coordinator. Wakes the feed. **Blocking.**
    pub fn cancel_as_user(
        &self,
        task: &str,
    ) -> Result<
        (
            micold_core::platform::client_api::messages::TaskRow,
            Option<Pointer>,
        ),
        CoordinatorCallError,
    > {
        let t = users_task(self, task)?;
        let cancelled = match self.worker_pods.starting(task).map_err(internal)? {
            Some(worker) => super::worker_calls::cancel(self, worker, Ended::Closed, true),
            None => cancel(&self.queue_env(), &t.task.coordinator, task),
        };
        self.changed_by_user(task, cancelled)
    }

    /// The user takes away the task that a BLOCKED one comes after (`remove_task_dependency`, #2814
    /// FR-053). Wakes the feed. **Blocking.**
    pub fn remove_dependency_as_user(
        &self,
        task: &str,
    ) -> Result<
        (
            micold_core::platform::client_api::messages::TaskRow,
            Option<Pointer>,
        ),
        CoordinatorCallError,
    > {
        self.changed_by_user(task, remove_dependency(&self.queue_env(), task))
    }

    /// A user's decision about `task` (`DecideTask`, #2814 FR-041); `by` is the user's id and name.
    /// The caller checked the role. **Blocking.**
    pub fn decide_as_user(
        &self,
        by: (String, String),
        task: &str,
        decision: micold_core::platform::client_api::messages::TaskDecision,
        heads: Vec<micold_core::platform::client_api::messages::DecidedHead>,
        note: Option<String>,
    ) -> Result<
        (
            micold_core::platform::client_api::messages::TaskRow,
            Option<Pointer>,
        ),
        CoordinatorCallError,
    > {
        use micold_core::platform::client_api::messages::TaskDecision;
        let asked = super::merge_gate::Asked {
            kind: match decision {
                TaskDecision::Approve => DecisionKind::Approve,
                TaskDecision::RequestChanges => DecisionKind::Changes,
                TaskDecision::RejectClose => DecisionKind::RejectClose,
                TaskDecision::RejectTodo => DecisionKind::RejectTodo,
            },
            by,
            note,
            heads: heads
                .into_iter()
                .map(|h| (h.repository, h.number, h.head))
                .collect(),
        };
        let audit = |actor: &str, action: &str, item: &str, detail: &str| {
            self.audit(actor, action, item, detail);
        };
        let decided = super::merge_gate::decide(&self.queue_env(), &audit, task, asked);
        self.changed_by_user(task, decided)
    }

    /// A user's `RetryMerge` of `task` (#2814 FR-044). **Blocking.**
    pub fn retry_as_user(
        &self,
        task: &str,
    ) -> Result<
        (
            micold_core::platform::client_api::messages::TaskRow,
            Option<Pointer>,
        ),
        CoordinatorCallError,
    > {
        let tried = super::merge_gate::retry(&self.queue_env(), task);
        self.changed_by_user(task, tried.map(|()| Vec::new()))
    }

    /// The answer to a user's change of `task`. Its caller types one pointer; the readers of the
    /// others get theirs from the tick.
    pub(super) fn changed_by_user(
        &self,
        task: &str,
        changed: Result<Vec<Pointer>, CoordinatorCallError>,
    ) -> Result<
        (
            micold_core::platform::client_api::messages::TaskRow,
            Option<Pointer>,
        ),
        CoordinatorCallError,
    > {
        self.messages_changed();
        let mut pointers = changed?;
        let first = pointers.pop();
        self.outbox.park(self.now(), pointers);
        Ok((self.task_view(task)?, first))
    }
}

#[cfg(test)]
mod tests {
    //! The user's changes (`cancel_as_user` and its kin) keep the pointers their caller cannot take
    //! (#2814): one is returned, the others wait in the outbox for the next tick.

    use futures_util::future::{BoxFuture, FutureExt};
    use micold_core::coordination::coordinator::{CoordinatorChoices, NewCoordinator};
    use micold_core::coordination::queue::TaskState;
    use micold_core::coordination::unit::{CoordinatorId, NewUnit};
    use micold_core::fleet::store::CoordinatorStore as _;
    use micold_core::platform::client_api::messages::{
        ContentEntry, CoordinatorChoicesWire, DefaultModelRole, NewSessionKind, Snapshot,
    };

    use super::*;
    use crate::coordination::service::alone;
    use crate::coordination::service::CoordinationService;
    use crate::fleet::directory::{ApiError, CreateOptions, LinkDirectory};

    fn enqueue(coordination: &CoordinationService, title: &str) -> String {
        enqueue_for(coordination, "c1", title)
    }

    fn enqueue_for(coordination: &CoordinationService, coordinator: &str, title: &str) -> String {
        let args = json!({"project": "p", "title": title, "brief": "go"}).to_string();
        let (made, _) = serve(
            &coordination.queue_env(),
            coordinator,
            &["p".to_owned()],
            &|p| Some(p.to_owned()),
            &|_| vec!["repo".to_owned()],
            "enqueue_task",
            &args,
        )
        .unwrap();
        made["id"].as_str().unwrap().to_owned()
    }

    fn pointer(session: Option<&str>) -> Pointer {
        Pointer {
            coordinator: "c1".to_owned(),
            session: session.map(str::to_owned),
            text: "read_inbox".to_owned(),
        }
    }

    #[test]
    fn a_change_returns_its_last_pointer_and_parks_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let coordination = alone(dir.path());
        let task = enqueue(&coordination, "one");
        let (coordinator, worker) = (pointer(None), pointer(Some("s1")));
        let (_, first) = coordination
            .changed_by_user(&task, Ok(vec![coordinator.clone(), worker.clone()]))
            .unwrap();
        assert_eq!(first, Some(worker));
        assert_eq!(coordination.outbox.parked(), [coordinator]);
    }

    #[test]
    fn a_refused_change_parks_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let coordination = alone(dir.path());
        let task = enqueue(&coordination, "one");
        let refused = coordination.changed_by_user(&task, Err(refusal("not_blocked", "no")));
        assert_eq!(refused.unwrap_err().code, "not_blocked");
        assert!(coordination.outbox.parked().is_empty());
    }

    #[test]
    fn a_user_cancel_ends_the_task_and_hands_over_the_pointers_it_made() {
        let dir = tempfile::tempdir().unwrap();
        let coordination = alone(dir.path());
        let (a, b) = (enqueue(&coordination, "one"), enqueue(&coordination, "two"));
        let args = json!({"task": b, "after": a}).to_string();
        serve(
            &coordination.queue_env(),
            "c1",
            &["p".to_owned()],
            &|p| Some(p.to_owned()),
            &|_| vec!["repo".to_owned()],
            "set_task_after",
            &args,
        )
        .unwrap();
        let (row, first) = coordination.cancel_as_user(&a).unwrap();
        assert_eq!(row.id, a);
        let state = coordination.queue.get(&a).unwrap().unwrap().task.state;
        assert_eq!(state, TaskState::Cancelled);
        // Whatever the cancel made is either typed to the user's caller or kept for the tick:
        // never lost.
        let kept = coordination.outbox.parked().len() + usize::from(first.is_some());
        assert!(kept >= 1, "the blocked dependent's event is told");
    }

    /// One workspace, on the branch of `worktree`, and no session in it. Keeps what a session made
    /// there was asked to run on.
    struct OneWorkspace {
        worktree: String,
        on: std::sync::Mutex<Vec<Option<String>>>,
    }

    impl LinkDirectory for OneWorkspace {
        fn list(&self) -> BoxFuture<'_, Snapshot> {
            let rows = json!({"epoch": 1, "seq": 1, "sessions": [],
                "daemons": [{"id": "d1", "name": "one", "status": "online"}],
                "projects": [{"id": "d1:p", "daemon_id": "d1", "name": "p", "identity": "p"}],
                "locations": [{"id": "l1", "project_id": "d1:p", "name": "one",
                    "branch": self.worktree, "is_default": false, "status": "clean"}]});
            async move { serde_json::from_value(rows).unwrap() }.boxed()
        }
        fn read_session<'a>(
            &'a self,
            _: &'a str,
            _: &'a str,
            _: &'a str,
            _: bool,
        ) -> BoxFuture<'a, Result<Vec<ContentEntry>, ApiError>> {
            async { Ok(Vec::new()) }.boxed()
        }
        fn changed(&self) -> BoxFuture<'_, ()> {
            futures_util::future::pending().boxed()
        }
        fn create_session<'a>(
            &'a self,
            _: &'a str,
            _: &'a str,
            _: &'a str,
            _: &'a NewSessionKind,
            options: CreateOptions<'a>,
        ) -> BoxFuture<'a, Result<String, ApiError>> {
            let picks = options.picks.expect("what it runs on");
            self.on.lock().unwrap().push(picks.to_stored().0);
            async { Ok("s-new".to_owned()) }.boxed()
        }
    }

    /// #2992 (FR-005): the tick's look at the sessions hands a replacement the model of the service:
    /// its coordinator's choice for its workers, else the workers' default of Settings.
    #[test]
    fn default_models_reach_a_replacement_through_the_look_at_the_sessions() {
        for (choice, want) in [(None, "haiku"), (Some("sonnet"), "sonnet")] {
            let dir = tempfile::tempdir().unwrap();
            let coordination = alone(dir.path());
            let choices = CoordinatorChoicesWire {
                worker_model: choice.map(str::to_owned),
                ..Default::default()
            };
            let projects = vec!["p".to_owned()];
            let new = NewCoordinator::new("api", projects.clone()).unwrap();
            let new = new.with_choices(CoordinatorChoices::parse(&choices).unwrap());
            let coordinator = coordination.coordinators.create(new, "me").unwrap().id;
            let coordinator = coordinator.as_str();
            coordination
                .set_default_model("me", DefaultModelRole::Worker, "haiku")
                .unwrap();
            let task = enqueue_for(&coordination, coordinator, "one");
            claim(
                &coordination.queue_env(),
                coordinator,
                &projects,
                &task,
                false,
            )
            .unwrap();
            let new = NewUnit::new("p", task_branch(&task), "d1")
                .unwrap()
                .for_coordinator(CoordinatorId::new(coordinator))
                .with_session("s-gone");
            let unit = coordination.units.start_unit(new).unwrap().record.id;
            coordination.queue.link_unit(&task, unit.as_str()).unwrap();
            crate::coordination::board::record_plan(
                &coordination.queue_env(),
                unit.as_str(),
                "this",
            )
            .unwrap();
            // Parked, and its session was not brought back in as many tries as are made.
            assert!(coordination.queue.park_unit(&unit, 1).unwrap());
            for at in 1..=3 {
                assert!(coordination.queue.claim_resume(&unit, at).unwrap());
                assert!(coordination.queue.resume_failed(&unit, at).unwrap());
            }
            let directory = OneWorkspace {
                worktree: task_branch(&task),
                on: Default::default(),
            };
            let runtime = tokio::runtime::Runtime::new().unwrap();
            sessions_looked_at(
                &coordination,
                &directory,
                runtime.handle(),
                &|_| true,
                &|_| {},
            );
            let on = directory.on.lock().unwrap().clone();
            assert_eq!(on, [Some(want.to_owned())], "{choice:?}");
        }
    }
}
