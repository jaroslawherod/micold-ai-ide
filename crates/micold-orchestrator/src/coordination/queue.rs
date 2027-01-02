//! The queue service (#2778 M5, FR-060..FR-069, research R18): the coordinator's queue tools, the
//! user's reorder and cancel, settling tasks whose unit ended, and the `capacity_free` and
//! `task_blocked` events. No scheduler: nothing here starts a task; `start_task` claims one here
//! and the caller runs the start flow (`coordinator_calls.rs`). Runs over the stores, so the rules
//! are tested without daemons.

use std::collections::{BTreeMap, BTreeSet};

use micold_core::coordination::board::{
    kept_pools, wait_cause, BlockCause, Checks, DecisionKind, Ending, Gate, ItemState, Occupancy,
    Phase, Pool, Ready, Slot, WaitCause,
};
use micold_core::coordination::coordinator::CoordinatorRecord;
use micold_core::coordination::message::{pointer_text, MessageKind, MessageStore};
use micold_core::coordination::queue::{
    capacity_free_for, covered, judge, Candidate, Looked, Room, StartRefusal, Task,
};
use micold_core::coordination::settings::InForce;
use micold_core::coordination::task_flow::ContextIssue;
use micold_core::coordination::task_steps::StepsView;
use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::coordination::wake::CoordinatorEvent;
use micold_core::coordination::worker_pod::WorkerRecord;
use micold_core::coordination::worker_pod::{Ended, WorkerState};
use micold_core::fleet::store::UnitStore;
use micold_core::platform::client_api::flow_refusal::FlowUnread;
use micold_core::platform::client_api::messages::{
    OverriddenBy, RefusedReport, SettingCoordinator, SettingInForce, TaskSettingRow,
    TaskSettingsRow, TaskStepsRow,
};
use micold_core::platform::protocol::messages::{CoordinatorCallError, TaskFlowRef};
use micold_daemon::trackers::github_http::HttpGh;
use serde_json::{json, Value};

use super::announce::{offer, open_offers};
use super::beside_store::{Beside, LastStart};
use super::board::{advance, advance_seen, change, change_beside, judged, Projects};
use super::flow_source::{Repository, Unread};
use super::holds::OrderedBy;
use super::messages::{MessageEnv, Pointer};
use super::operations::enqueue_task::{self, NewTask};
use super::operations::record_steps;
use super::operations::start_task::unclaim;
use super::operations::{
    cancel_task, clear_task_first, hold_task, list_queue, remove_dependency, reorder_task,
    resume_task, run_task_first, set_task_after, Asker,
};
use super::task_steps_store::version;
use crate::coordination::board_store::{Capacity, Loaded};
use crate::coordination::coordinator_runtime_store::RuntimeRow;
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
    /// Set for a start the runtime makes: it leaves a task whose coordinator's start is in flight.
    pub yields_to: Option<&'a super::operations::start_task::CoordinatorStarts>,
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
pub(super) fn refused_start(refused: StartRefusal, board: &Loaded) -> CoordinatorCallError {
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
            position: None,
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
    // One of an earlier part is not of what the task does now (FR-039).
    let earlier = |d: &StoredDecision| {
        let mut heads = d.decision.heads.iter();
        t.is_open()
            && !d.decision.heads.is_empty()
            && heads.all(|h| {
                let key = format!("{}#{}", h.repository, h.number);
                t.evidence.in_earlier_part(&key)
            })
    };
    let over = |d: &&StoredDecision| {
        d.void.is_none()
            && !(d.decision.kind == DecisionKind::Auto && !d.merged_any())
            && !earlier(d)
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
    let mut row = json!({
        "id": t.task.id,
        "title": t.task.title,
        "project": t.task.project,
        "phase": t.phase_text(),
        "phase_since": t.since,
        "holds_slot": t.holds_slot(),
        "slot_released": t.released(),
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
        "auto_fix": super::auto_fix::auto_fix_value(t, loaded),
        "settings": task_values(t, loaded),
        "refused_reports": refused_reports(t, loaded),
    });
    if let Some(given) = &t.handoff {
        row["handoff"] = json!(given.report);
    }
    row
}

/// Which of the `live` coordinators of `project` go before its values.
fn overridden_by(
    project: &str,
    live: &[(CoordinatorRecord, Option<RuntimeRow>)],
    loaded: &Loaded,
) -> OverriddenBy {
    let own_approval = live.iter().filter(|(c, _)| {
        let own = loaded.settings.get(c.id.as_str());
        own.is_some_and(|own| own.approval.is_some()) && c.projects.iter().any(|p| p == project)
    });
    OverriddenBy {
        approval: own_approval
            .map(|(c, _)| SettingCoordinator {
                id: c.id.to_string(),
                name: c.name.clone(),
            })
            .collect(),
    }
}

/// `value` as the clients and the agents read it, with its source.
pub(super) fn in_force<T>(value: InForce<T>) -> SettingInForce<T> {
    SettingInForce {
        in_force: value.value,
        source: value.source,
    }
}

/// The values in force for `t` and their sources, as an agent reads them (#3247); none once it
/// ended.
fn task_values(t: &StoredTask, loaded: &Loaded) -> Option<Value> {
    t.is_open()
        .then(|| json!({ "approval": in_force(loaded.approval_of(t)) }))
}

/// What the controls of the settings of `t` show (#3247, FR-018); none once it ended.
fn task_settings(t: &StoredTask, loaded: &Loaded) -> Option<TaskSettingsRow> {
    if !t.is_open() {
        return None;
    }
    let approval = match loaded.approval_shown(&t.task.id) {
        Some(shown) => TaskSettingRow {
            choice: shown.choice,
            in_force: shown.in_force.value,
            source: shown.in_force.source.clone(),
            default: in_force(shown.default.clone()),
        },
        // Not computed with the board: it has no choice of its own.
        None => {
            let value = in_force(loaded.approval_of(t));
            TaskSettingRow {
                choice: None,
                in_force: value.in_force,
                source: value.source.clone(),
                default: value,
            }
        }
    };
    Some(TaskSettingsRow { approval })
}

/// The reports of `t` that were not accepted and stand (#3061).
fn refused_reports(t: &StoredTask, loaded: &Loaded) -> Vec<RefusedReport> {
    let of = loaded.refusals(&t.task.id).into_iter();
    of.map(|((repository, number), refusal)| RefusedReport {
        repository: repository.clone(),
        number: *number,
        commit: refusal.commit.clone(),
        missing: refusal.missing.clone(),
    })
    .collect()
}

/// How far `t` is with its flow, by the stored `short` (#3061 FR-018); `None` when it never started.
pub fn steps_row(
    t: &StoredTask,
    short: &mut BTreeMap<String, TaskStepsRow>,
) -> Option<TaskStepsRow> {
    t.started_at?;
    Some(short.remove(&t.task.id).unwrap_or_default())
}

/// Whether the task waits for room to come back to an earlier phase (FR-014).
fn returning(t: &StoredTask) -> bool {
    matches!(&t.place, ItemState::Open(o) if o.want.is_some_and(|w| w.cause.is_return()))
}

/// The board of `project` as `list_queue` returns it: the slots held, the limit and the items
/// without a slot of every phase, of every coordinator's items; the rules and the global cap.
pub(super) fn board_value(coordinator: &str, project: &str, loaded: &Loaded) -> Value {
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
                    "released": with(phase, Slot::Released),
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
        "require_approval": !loaded.approval_off().contains(project),
        "settings": { "approval": in_force(loaded.approval.in_force(coordinator, project)) },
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
        awaits_report: task.is_some_and(|t| board.awaits_report(&t.task.id)),
        refused: task.map(|t| super::board::refused_words(&board, &t.task.id)),
        task: task.map(|t| t.task.id.clone()),
        failure: health.as_ref().and_then(|h| h.of_cut_off().cloned()),
        started_again: health.is_some() && starts.is_some_and(|starts| starts > 1),
        last_end: health.and_then(|h| h.measurements.last_end),
    })
}

pub(super) fn tasks_of(stored: &[StoredTask]) -> Vec<Task> {
    stored.iter().map(|t| t.task.clone()).collect()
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
    let asker = Asker::Coordinator(coordinator);
    let by = || OrderedBy::Coordinator {
        coordinator: coordinator.to_owned(),
    };
    let after = || str_arg(&args, "after").filter(|a| !a.is_empty());
    let task = || required(&args, "task");
    match tool {
        "enqueue_task" => {
            let named = required(&args, "project")?;
            let project = identity_of(named).unwrap_or_else(|| named.to_owned());
            let issue = issue_arg(&args, &repositories_of(&project))?;
            let new = NewTask {
                named,
                project: &project,
                title: required(&args, "title")?,
                brief: str_arg(&args, "brief").unwrap_or_default(),
                after: after(),
                issue: issue.as_ref().map(|(label, number)| (&**label, *number)),
            };
            enqueue_task::run(env, coordinator, selection, &new)
        }
        "list_queue" => Ok((list_queue::run(env, coordinator, selection)?, vec![])),
        "reorder_task" => {
            let (task, position) = (task()?, args.get("position").and_then(Value::as_u64));
            let position = position
                .ok_or_else(|| refusal("invalid_argument", "position must be 0 or more"))?;
            let at = usize::try_from(position).unwrap_or(usize::MAX);
            reorder_task::run(env, asker, task, at)?;
            Ok((json!({ "task": task, "position": position }), vec![]))
        }
        "cancel_task" => {
            let task = task()?;
            let pointers = cancel_task::run(env, asker, task)?;
            Ok((json!({ "task": task, "phase": "cancelled" }), pointers))
        }
        "hold_task" | "resume_task" | "clear_task_first" => {
            let task = task()?;
            let pointers = match tool {
                "hold_task" => hold_task::run(env, &by(), task)?,
                "resume_task" => resume_task::run(env, &by(), task)?,
                _ => clear_task_first::run(env, &by(), task)?,
            };
            Ok((one_value(env, task)?, pointers))
        }
        "run_task_first" => {
            let task = task()?;
            let hold = args.get("hold").filter(|h| !h.is_null()).cloned();
            let hold: Option<Vec<String>> = hold
                .map(serde_json::from_value)
                .transpose()
                .map_err(|_| refusal("invalid_argument", "hold must be a list of task ids"))?;
            run_task_first::with_room(env, coordinator, task, hold.as_deref())
        }
        "set_task_after" => set_task_after::run(env, coordinator, selection, task()?, after()),
        _ => Err(refusal("not_found", "no such tool")),
    }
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

/// Which start of `task` the branch `branch` is of: the attempt, and which start of that attempt, from 1.
pub(super) fn start_of(branch: &str, task: &str) -> Option<(u32, u32)> {
    let own = branch.strip_prefix(&*task_branch(task))?;
    let (attempt, again) = match own.split_once("-r") {
        Some((attempt, again)) => (attempt, Some(again)),
        None => (own, None),
    };
    let attempt = match attempt.strip_prefix('-') {
        Some(attempt) => attempt.parse().ok()?,
        None => attempt.is_empty().then_some(1)?,
    };
    Some((attempt, again.map_or(Some(1), |n| n.parse().ok())?))
}

/// The branch of the next start of `task`: that of its attempt, or with a number behind it when a worker
/// that found the task not ready has had it (#3060 FR-013), whose worktree may be there still.
pub fn next_branch(task: &StoredTask, units: &[StoredUnit]) -> String {
    let branch = attempt_branch(&task.task.id, task.attempt);
    let had = units
        .iter()
        .filter(|u| u.record.project == task.task.project && u.record.state == UnitState::Done);
    let last = had
        .filter_map(|u| start_of(&u.record.worktree, &task.task.id))
        .filter(|(attempt, _)| *attempt == task.attempt)
        .map(|(_, again)| again)
        .max();
    last.map_or_else(|| branch.clone(), |last| format!("{branch}-r{}", last + 1))
}

/// Whether the closed `unit` worked on an earlier start of `task`: on an attempt that was sent back, or
/// on one for which the task was not ready.
pub(super) fn had_earlier(task: &StoredTask, unit: &StoredUnit) -> bool {
    let record = &unit.record;
    record.state == UnitState::Done
        && record.project == task.task.project
        && task.unit.as_deref() != Some(record.id.as_str())
        && start_of(&record.worktree, &task.task.id).is_some_and(|(n, _)| n <= task.attempt)
}

/// Settle every item (FR-063): one whose unit ended ends, its dependents are BLOCKED when it is not
/// done, and what waited for its place moves. The pointers to deliver.
pub fn settle(env: &QueueEnv<'_>) -> Result<Vec<Pointer>, CoordinatorCallError> {
    advance(env, &Projects::default())
}

/// Takes back the offers of room made to `running` of which no task can be started any more (#3230
/// FR-017), where no worker has a pod of its own, and marks each such coordinator as refused for
/// capacity again. Room for a task is `slot_free` and a host that takes its project; while a daemon
/// may still link, missing room is unknown and withdraws nothing. The pointers to type, and whether
/// an offer was withdrawn.
pub fn withdraw_offers(
    env: &QueueEnv<'_>,
    running: &[String],
    slot_free: bool,
) -> Result<(Vec<Pointer>, bool), CoordinatorCallError> {
    let mut open = Vec::new();
    for coordinator in running {
        open.extend(open_offers(env, coordinator)?);
    }
    let mut rows = env.queue.offers().rows().map_err(internal)?;
    rows.retain(|row| running.contains(&row.coordinator));
    if open.is_empty() && rows.is_empty() {
        return Ok((Vec::new(), false));
    }
    let loaded = loaded(env)?;
    let units = env.units.units().map_err(internal)?;
    let tasks: Vec<Looked<'_>> = loaded
        .tasks
        .iter()
        .map(|t| Looked {
            task: &t.task,
            fast_path: t.fast_path,
            failed: t.held,
            auto: false,
            told: t.told_at.is_some(),
        })
        .collect();
    let late = env.queue.may_still_link(env.now);
    let room = |task: &Task| {
        let takes = || env.queue.host_room_for(&task.project, &units);
        if slot_free && takes().unwrap_or(true) {
            Room::Free
        } else if late {
            Room::Unknown
        } else {
            Room::Full
        }
    };
    let judged = judge(&loaded.board, &tasks, &open, &rows, &room);
    for offer in &open {
        if judged.withdrawn.contains(&offer.message) {
            env.queue
                .mark_capacity_refused(&offer.coordinator, env.now)
                .map_err(internal)?;
        }
    }
    let withdrew = !judged.withdrawn.is_empty();
    let beside = Beside {
        offers: judged,
        ..Beside::default()
    };
    if beside.is_empty() {
        return Ok((Vec::new(), false));
    }
    Ok((keep(env, &beside)?, withdrew))
}

/// [`withdraw_offers`], and the offer anew to each coordinator whose last one is withdrawn, once one
/// of its tasks can be started again: a release from hold is no transition of capacity. Only where
/// no worker has a pod of its own.
pub fn judge_offers(
    env: &QueueEnv<'_>,
    running: &[String],
    slot_free: bool,
) -> Result<(Vec<Pointer>, bool), CoordinatorCallError> {
    let (mut pointers, withdrew) = withdraw_offers(env, running, slot_free)?;
    let mut gone = Vec::new();
    for coordinator in running {
        let all = env.messages.list(coordinator).map_err(internal)?;
        let last = all
            .iter()
            .filter(|(m, _)| {
                m.message.event_type.as_deref() == Some(CoordinatorEvent::CapacityFree.as_str())
            })
            .max_by_key(|(m, _)| m.seq);
        if last.is_some_and(|(_, state)| state.withdrawn_at.is_some()) {
            gone.push(coordinator.clone());
        }
    }
    if !gone.is_empty() {
        pointers.extend(emit_capacity_free(env, &gone, slot_free)?);
    }
    Ok((pointers, withdrew))
}

/// Stores `beside` with the board, and the pointers that come of it.
fn keep(env: &QueueEnv<'_>, beside: &Beside) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let stored = change_beside(env, &Projects::default(), None, beside, None, |_| ())?;
    Ok(stored.map(|((), pointers)| pointers).unwrap_or_default())
}

/// Send `capacity_free` to each of `running` (the coordinators whose runtime is `running`, FR-068)
/// with a startable task (FR-062), only while `slot_free` (some daemon passes the start gate
/// `start_task` meets): keyed by the capacity version as that coordinator counts it, and not while an
/// earlier one of it is unacknowledged, and only to one refused for capacity (#2883). Names no daemon.
/// First [`withdraw_offers`]; a list that an acknowledged offer covered is not sent again (#3230).
pub fn emit_capacity_free(
    env: &QueueEnv<'_>,
    running: &[String],
    slot_free: bool,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let (mut pointers, _) = withdraw_offers(env, running, slot_free)?;
    if !slot_free {
        return Ok(pointers);
    }
    let loaded = loaded(env)?;
    // One that waits for its coordinator, as it was not ready or its start failed, waits for no place.
    let tasks: Vec<(&Task, bool)> = loaded
        .tasks
        .iter()
        .filter(|t| !t.held)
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
    let offers = env.queue.offers().rows().map_err(internal)?;
    for (coordinator, list) in capacity_free_for(&waiting, &loaded.board, &tasks) {
        // Room on a host that cannot take the project is none: the start would be refused again, and
        // two such coordinators would wake each other without end (#2937).
        let room = |t: &micold_core::coordination::queue::TaskSummary| {
            env.queue.host_room_for(&t.project, &units).unwrap_or(true)
        };
        if !list.iter().any(room) {
            continue;
        }
        if covered(&offers, &coordinator, &list) {
            continue;
        }
        let version = capacity.of(&coordinator);
        let mut key = format!(
            "{}:{coordinator}:v{version}",
            CoordinatorEvent::CapacityFree.as_str()
        );
        let messages = env.messages.list(&coordinator).map_err(internal)?;
        // A withdrawn one counts as never sent, so its version is used anew.
        let again = format!("{key}:w");
        let withdrawn = messages.iter().filter(|(m, s)| {
            s.withdrawn_at.is_some()
                && (m.message.request_id == key || m.message.request_id.starts_with(&again))
        });
        match withdrawn.count() {
            0 => {}
            n => key = format!("{again}{n}"),
        }
        // Not told: one is still unread, or this version was used, and it stays marked.
        let untold = messages.iter().any(|(m, s)| {
            m.message.request_id == key
                || m.message.event_type.as_deref() == Some(CoordinatorEvent::CapacityFree.as_str())
                    && s.acked_at.is_none()
                    && s.withdrawn_at.is_none()
        });
        if untold {
            continue;
        }
        pointers.extend(keep(env, &offer(&coordinator, &key, &list))?);
        env.queue
            .clear_capacity_refused(&coordinator)
            .map_err(internal)?;
    }
    Ok(pointers)
}

/// `t` as the auto-start selector reads it.
pub(super) fn candidate(t: &StoredTask) -> Candidate<'_> {
    Candidate {
        task: &t.task,
        fast_path: t.fast_path,
        created_at: t.created_at,
        passed_over: t.held,
    }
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
    let units = env.units.units().map_err(internal)?;
    for t in env.queue.list(None).map_err(internal)? {
        if starting.contains(&t.task.id) {
            continue;
        }
        if !t.is_open() || t.place_in(Phase::Todo) || t.unit.is_some() {
            continue;
        }
        let is_its = |u: &&StoredUnit| {
            u.record.state == UnitState::Running
                && u.record.project == t.task.project
                && start_of(&u.record.worktree, &t.task.id).is_some_and(|(n, _)| n == t.attempt)
        };
        match units.iter().find(is_its) {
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

/// The pointers a stopped process may not have typed: one for each worker that runs and has one
/// outstanding. A reader that did get it reads its inbox once more. A coordinator's line is marked only
/// after it was typed, so the first look finds the one that is still due (#3230).
fn untyped(env: &QueueEnv<'_>) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let units = env.units.units().map_err(internal)?;
    let running: BTreeSet<&str> = units
        .iter()
        .filter(|u| u.record.state == UnitState::Running)
        .filter_map(|u| u.session_id.as_deref())
        .collect();
    let all = env.messages.list_all().map_err(internal)?;
    let readers: BTreeSet<(&str, &str)> = all
        .iter()
        .filter_map(|(m, _)| {
            let session = m.message.to_session.as_deref()?;
            Some((m.message.coordinator.as_str(), session))
        })
        .filter(|(_, session)| running.contains(session))
        .collect();
    Ok(readers
        .into_iter()
        .filter_map(|(coordinator, session)| {
            let theirs = all
                .iter()
                .filter(|(m, _)| m.message.coordinator == coordinator);
            let count = super::outbox::outstanding(theirs, Some(session)).len();
            (count > 0).then(|| Pointer {
                coordinator: coordinator.to_owned(),
                session: Some(session.to_owned()),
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
    directory: &dyn super::daemons::SendPrompt,
    handle: &tokio::runtime::Handle,
    bump: bool,
    slot_free: bool,
) {
    let env = coordination.queue_env();
    let run = || -> Result<Vec<Pointer>, CoordinatorCallError> {
        if bump {
            env.queue.bump_capacity().map_err(internal)?;
        }
        let pointers = advance(&env, &Projects::read(coordination))?;
        // Where workers get pods, only the look of `announce` judges and makes offers.
        let free = if own_pods(coordination) {
            Ok(Vec::new())
        } else {
            running_coordinators(coordination)
                .and_then(|running| emit_capacity_free(&env, &running, slot_free))
        };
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
    directory: &dyn super::daemons::SendPrompt,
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
    directory: &dyn super::daemons::BoardHost,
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
        flow_of: &|task| coordination.flows.handed(task),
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
    let hand_offs = &coordination.hand_offs;
    match super::hand_offs::look(&env, hand_offs, &coordination.hand_off_looks) {
        Ok(true) => coordination.messages_changed(),
        Ok(false) => {}
        Err(error) => {
            tracing::warn!(code = %error.code, "hand-offs not looked at: {}", error.message);
        }
    }
}

/// Types the parked pointers of workers whose session is placed; the others wait for the next tick.
/// **Blocking.**
fn deliver_parked(
    coordination: &crate::coordination::service::CoordinationService,
    directory: &dyn super::daemons::SendPrompt,
    handle: &tokio::runtime::Handle,
) {
    let (due, given_up) = coordination
        .outbox
        .take_due(&*coordination.messages, coordination.now());
    let (since, pointers): (Vec<i64>, Vec<Pointer>) = due.into_iter().unzip();
    let left =
        super::coordinator_calls::deliver_pointers(coordination, directory, handle, &pointers);
    for (since, pointer) in since.into_iter().zip(pointers) {
        if left.contains(&pointer) {
            coordination.outbox.park(since, [pointer]);
        }
    }
    tell_undelivered(coordination, directory, handle, &given_up);
}

/// Tells each coordinator, once per answer, that the runtime gave up typing the pointer of an answer
/// its worker has not read (#2899). Errors are logged: the answer stays in the worker's inbox, and
/// `get_session` shows it as `undelivered`.
fn tell_undelivered(
    coordination: &crate::coordination::service::CoordinationService,
    directory: &dyn super::daemons::SendPrompt,
    handle: &tokio::runtime::Handle,
    given_up: &[Pointer],
) {
    if given_up.is_empty() {
        return;
    }
    let env = coordination.queue_env();
    let run = || -> Result<Vec<Pointer>, CoordinatorCallError> {
        let mut told = Vec::new();
        for pointer in given_up {
            if is_handed_off(env.queue, pointer)? {
                continue;
            }
            let all = env.messages.list(&pointer.coordinator).map_err(internal)?;
            let unread = all.iter().filter(|(m, s)| {
                m.message.kind == MessageKind::Answer
                    && m.message.to_session == pointer.session
                    && s.acked_at.is_none()
            });
            for (answer, _) in unread {
                let question = all
                    .iter()
                    .find(|(m, _)| Some(&m.id) == answer.message.reply_to.as_ref());
                let Some((question, _)) = question else {
                    continue;
                };
                let body = json!({
                    "request_id": question.message.request_id,
                    "unit": answer.message.unit,
                    "delivery": "undelivered",
                    "next": "the worker was not told of your answer; it stays in its inbox. \
                             Look at it with get_session, and nudge it with send_session_input",
                });
                let (_, pointer) = super::messages::store_event_about(
                    &env.message_env(),
                    &pointer.coordinator,
                    answer.message.unit.as_deref(),
                    &format!("answer_undelivered:{}", answer.id),
                    CoordinatorEvent::AnswerUndelivered,
                    &format!("answer not delivered: {}", question.message.subject),
                    &body.to_string(),
                )?;
                told.extend(pointer);
            }
        }
        Ok(told)
    };
    match run() {
        Ok(pointers) => {
            if !pointers.is_empty() {
                coordination.messages_changed();
            }
            super::coordinator_calls::deliver_or_park(coordination, directory, handle, &pointers);
        }
        Err(error) => {
            tracing::warn!(code = %error.code, "an undelivered answer was not told: {}", error.message);
        }
    }
}

/// Whether the hand-off of the worker that `pointer` is for is over: what it did not read is told when that
/// is settled (#3060 SC-007).
fn is_handed_off(queue: &SqlQueueStore, pointer: &Pointer) -> Result<bool, CoordinatorCallError> {
    let Some(session) = pointer.session.as_deref() else {
        return Ok(false);
    };
    let finished = queue.finished_worker(super::holds::Named::Session(session));
    let state = finished.map_err(internal)?.and_then(|(_, state)| state);
    Ok(state.is_some_and(|state| !state.is_open()))
}

/// Types the parked pointers every `every`, until `directory` gives none: beside the capacity watch,
/// whose tick also waits for worker starts and daemons (#2899).
pub(crate) async fn retry_parked(
    coordination: std::sync::Arc<crate::coordination::service::CoordinationService>,
    every: std::time::Duration,
    directory: impl Fn() -> Option<std::sync::Arc<dyn super::daemons::SendPrompt>>,
) {
    let mut ticks = tokio::time::interval(every);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticks.tick().await;
        let Some(directory) = directory() else {
            return;
        };
        let store = std::sync::Arc::clone(&coordination);
        let handle = tokio::runtime::Handle::current();
        let typed = tokio::task::spawn_blocking(move || {
            super::go_on::look(&store.queue_env(), &store.go_ons, &|| {
                handle.block_on(directory.list())
            });
            deliver_parked(&store, &*directory, &handle);
        });
        if let Err(error) = typed.await {
            tracing::warn!(%error, "retrying the parked pointers panicked");
        }
    }
}

/// The board's part of the capacity watch: moves it on, types what was parked, starts a run that
/// posts the plans that are due, and sends `capacity_free` to the coordinators for which the
/// capacity version is not `seen`. The version to pass next. **Blocking.**
pub(crate) fn board_tick(
    coordination: &std::sync::Arc<crate::coordination::service::CoordinationService>,
    directory: &dyn super::daemons::BoardHost,
    handle: &tokio::runtime::Handle,
    seen: Option<Capacity>,
    slot_free: bool,
    room: &dyn Fn(&str) -> bool,
    came_up: &dyn Fn(&str),
) -> Option<Capacity> {
    board_changed(coordination, directory, handle, true);
    sessions_looked_at(coordination, directory, handle, room, came_up);
    deliver_parked(coordination, directory, handle);
    // GitHub may take minutes to answer, and the watch waits for this tick.
    let posting = std::sync::Arc::clone(coordination);
    handle.spawn_blocking(move || post_plans(&posting));
    let merging = std::sync::Arc::clone(coordination);
    handle.spawn_blocking(move || super::merge_gate::run_tokens(&merging));
    let settling = std::sync::Arc::clone(coordination);
    handle.spawn_blocking(move || super::hand_offs::settle(&settling));
    // What no longer holds is taken back at every look, not only when something changed.
    if !own_pods(coordination) {
        let env = coordination.queue_env();
        let taken = running_coordinators(coordination)
            .and_then(|running| judge_offers(&env, &running, slot_free));
        match taken {
            Ok((pointers, withdrew)) => {
                if withdrew || !pointers.is_empty() {
                    coordination.messages_changed();
                }
                super::coordinator_calls::deliver_or_park(
                    coordination,
                    directory,
                    handle,
                    &pointers,
                );
            }
            Err(error) => {
                tracing::warn!(code = %error.code, "queue: offers not judged: {}", error.message);
            }
        }
    }
    let Ok(now) = coordination.queue.capacity() else {
        return seen;
    };
    let Some(before) = &seen else {
        return Some(now);
    };
    if *before == now {
        return seen;
    }
    if own_pods(coordination) {
        return Some(now);
    }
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
    let base = coordination.github_api();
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

/// What a start read of the issue of its task (#3060).
pub(crate) struct IssueRead {
    /// The issue has the label that skips PLAN (#2814 FR-024).
    pub fast_path: bool,
    /// The issue, by the repository's name on GitHub.
    pub issue: Option<ContextIssue>,
    /// Its labels; none for a task without an issue.
    pub labels: Result<Vec<String>, Unread>,
}

/// The one read of the labels of the issue of `task`: the same answer decides whether it skips PLAN and
/// goes with its flow. A start whose labels cannot be read is refused by its judge, after the board had
/// its say. **Blocking**, not past `until`.
pub(crate) fn reads_fast_path(
    coordination: &crate::coordination::service::CoordinationService,
    task: &str,
    until: std::time::Instant,
) -> IssueRead {
    let mut read = IssueRead {
        fast_path: false,
        issue: None,
        labels: Ok(Vec::new()),
    };
    let unread = |detail: String| {
        Err(Unread {
            reason: FlowUnread::LabelsUnread,
            detail,
        })
    };
    let Ok(loaded) = coordination.queue.board(&[]) else {
        read.labels = unread("the board could not be read".to_owned());
        return read;
    };
    // The board refuses a task that is not there.
    let Some(t) = loaded.task(task) else {
        return read;
    };
    let Some((repository, number)) = t.issue.as_ref() else {
        return read;
    };
    let of = format!("the labels of issue #{number} of {repository}");
    // It is refused for that, and asks GitHub nothing; it may be back in TODO a moment later.
    if !t.place_in(Phase::Todo) {
        read.labels = unread(format!("{of}: the task was not in TODO"));
        return read;
    }
    let rows = coordination.projects().rows.list().unwrap_or_default();
    // The same number in another repository is another issue.
    let repositories = rows.iter().find(|row| row.identity == t.task.project);
    let mut repositories = repositories
        .iter()
        .flat_map(|row| &row.repositories)
        .peekable();
    if repositories.peek().is_some() && !repositories.any(|one| one.label == *repository) {
        read.labels = unread(format!(
            "{of}: the project has no repository {repository} any more"
        ));
        return read;
    }
    let source = super::pr_watch::source_in(coordination, &rows, &t.task.project, repository);
    let (Some(repo), Some(token)) = (source.repo, source.token) else {
        let why = "the repository is not on github.com, or no saved token reads it";
        read.labels = unread(format!("{of}: {why}"));
        return read;
    };
    let gh = HttpGh::new(&coordination.github_api(), token).until(until);
    let github = Repository {
        repo: &repo,
        gh: &gh,
    };
    read.labels = github.labels(*number).map_err(|why| Unread {
        reason: FlowUnread::LabelsUnread,
        ..why
    });
    if let Err(why) = &read.labels {
        tracing::info!(task, why = %why.detail, "labels not read");
    }
    let label = loaded.board.limits.get(&t.task.project);
    let label = label.map(|limits| &limits.fast_path_label);
    read.fast_path = read
        .labels
        .iter()
        .flatten()
        .any(|l| label.is_some_and(|label| l.eq_ignore_ascii_case(label)));
    read.issue = Some(ContextIssue {
        repository: format!("{}/{}", repo.owner(), repo.name()),
        number: *number,
    });
    read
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
            Phase::Handoff => TaskPhase::Handoff,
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
        holds_slot: t.holds_slot(),
        slot_released: t.released(),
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
        flow_refusal: t.flow_refusal.clone().map(Box::new),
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
        auto_fix: loaded.auto_fix_of(t),
        go_ahead: super::auto_fix::go_ahead_row(t).map(Box::new),
        settings: task_settings(t, loaded).map(Box::new),
        handoff: t.handoff.as_ref().map(|h| Box::new(h.report.clone())),
        handoff_missing: t.handoff.is_none()
            && t.place == ItemState::Ended(Ending::Done)
            && t.evidence.0.values().any(|e| e.handed),
        steps: None,
        refused_reports: refused_reports(t, loaded),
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

impl crate::coordination::service::CoordinationService {
    pub(crate) fn queue_env(&self) -> QueueEnv<'_> {
        QueueEnv {
            queue: &self.queue,
            messages: &*self.messages,
            units: &*self.units,
            outbox: &self.outbox,
            now: self.now(),
            yields_to: None,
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
        // A removed coordinator's tasks stay: its projects' boards show them (#3031).
        let (loaded, sessions) = self.board_read()?;
        let pods = self.worker_pods.list().map_err(internal)?;
        let mut short = self.steps.short().map_err(internal)?;
        Ok(loaded
            .tasks
            .iter()
            .filter(|t| coordinator.is_none_or(|only| t.task.coordinator == only))
            .filter(|t| known.contains(&t.task.coordinator))
            .map(|t| {
                let mut row = with_pod(task_row(t, &loaded, &sessions), &pods);
                row.steps = steps_row(t, &mut short).map(Box::new);
                row
            })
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
        let mut short = self.steps.short().map_err(internal)?;
        loaded
            .task(task)
            .map(|t| {
                let mut row = with_pod(task_row(t, &loaded, &sessions), &pods);
                row.steps = steps_row(t, &mut short).map(Box::new);
                row
            })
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
        let chosen = self.projects().rows.approval_set().map_err(internal)?;
        let loaded = self.queue.board(&[]).map_err(internal)?;
        let live = self.live_coordinators().map_err(internal)?;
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
                    older_done: 0,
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
                    require_approval: !loaded.approval_off().contains(&row.identity),
                    require_approval_set: chosen.contains(&row.identity),
                    auto_start_default: loaded.auto_start_default,
                    overridden_by: overridden_by(&row.identity, &live, &loaded),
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

    /// Which steps of `task` ran (`get_task_steps`, #3061), with what changes when they do.
    /// **Blocking.**
    pub fn task_steps(&self, task: &str) -> Result<(String, StepsView), CoordinatorCallError> {
        let stored = self.steps.get(task).map_err(internal)?;
        let stored = stored
            .ok_or_else(|| refusal("not_found", "no such task, or its steps are not known"))?;
        Ok((version(stored.told), stored.view.for_client()))
    }

    /// `daemon` tells which steps of a task ran (#3061); wakes the feed when that is news. **Blocking.**
    pub fn steps_told(&self, daemon: &str, flow: &TaskFlowRef, steps: &str) {
        match record_steps::run(&self.queue_env(), &self.steps, daemon, flow, steps) {
            Ok(true) => self.messages_changed(),
            Ok(false) => {}
            Err(error) => {
                let task = flow.task.as_str();
                tracing::warn!(daemon, task, %error, "the steps of a task were not stored");
            }
        }
    }

    /// The user moves a task (`reorder_queue_task`, FR-065): starts nothing; wakes the feed.
    /// **Blocking.**
    pub fn reorder_as_user(
        &self,
        task: &str,
        position: u32,
    ) -> Result<micold_core::platform::client_api::messages::TaskRow, CoordinatorCallError> {
        let at = usize::try_from(position).unwrap_or(usize::MAX);
        let moved = reorder_task::run(&self.queue_env(), Asker::User, task, at);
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
        let cancelled = match self.worker_pods.starting(task).map_err(internal)? {
            Some(worker) => super::worker_calls::cancel(self, worker, Ended::Closed, true),
            None => cancel_task::run(&self.queue_env(), Asker::User, task),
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
        self.changed_by_user(task, remove_dependency::run(&self.queue_env(), task))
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

    /// Refuses feedback on a task that has no worker to take it (#3178). **Blocking.**
    pub fn feedback_session(&self, task: &str) -> Result<String, CoordinatorCallError> {
        super::board::feedback_worker(&self.queue_env(), task).map(|(_, _, session)| session)
    }

    /// The user's feedback on the changes of `task`, which keeps its phase (#3178). **Blocking.**
    pub fn feedback_as_user(
        &self,
        by: (String, String),
        task: &str,
        text: &str,
    ) -> Result<
        (
            micold_core::platform::client_api::messages::TaskRow,
            Option<Pointer>,
        ),
        CoordinatorCallError,
    > {
        let told = super::board::tell_feedback(&self.queue_env(), task, &by.1, text);
        if told.is_ok() {
            self.audit(&by.0, "item.feedback", task, "");
        }
        self.changed_by_user(task, told.map(|p| p.into_iter().collect()))
    }

    /// A user's `WithdrawApproval` of `task` (#3158); `user` is the user's id. The caller checked the
    /// role. **Blocking.**
    pub fn withdraw_as_user(
        &self,
        user: &str,
        task: &str,
    ) -> Result<
        (
            micold_core::platform::client_api::messages::TaskRow,
            Option<Pointer>,
        ),
        CoordinatorCallError,
    > {
        let audit = |actor: &str, action: &str, item: &str, detail: &str| {
            self.audit(actor, action, item, detail);
        };
        let withdrawn = super::merge_gate::withdraw(&self.queue_env(), &audit, task, user);
        self.changed_by_user(task, withdrawn)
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

    use std::sync::Arc;

    use futures_util::future::{BoxFuture, FutureExt};
    use micold_core::coordination::coordinator::{CoordinatorChoices, NewCoordinator};
    use micold_core::coordination::queue::TaskState;
    use micold_core::coordination::unit::{CoordinatorId, NewUnit};
    use micold_core::fleet::store::CoordinatorStore as _;
    use micold_core::platform::client_api::messages::{
        CoordinatorChoicesWire, DefaultModelRole, NewSessionKind, Snapshot,
    };

    use super::*;
    use crate::coordination::daemons::{
        Answer, HandFlow, LayOutWorkspace, ListSessions, OpenSession, RestartSession, SendPrompt,
        StopSession,
    };
    use crate::coordination::operations::start_task::claim;
    use crate::coordination::service::alone;
    use crate::coordination::service::CoordinationService;
    use crate::coordination::task_flows_store::{FixedFlow, HandedFlow};
    use crate::fleet::directory::{ApiError, CreateOptions};
    use crate::fleet::link_start::WorkspaceAsk;
    use micold_core::platform::protocol::messages::OperationResult;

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

    /// The rows that one round of the periodic reads asks of the database.
    fn round(coordination: &CoordinationService) -> usize {
        let before = coordination.queue.rows_fetched();
        let units = coordination.units.units().unwrap();
        coordination.queue.board(&units).unwrap();
        coordination.queue.list(None).unwrap();
        coordination.prs.open().unwrap();
        coordination.prs.links().unwrap();
        coordination.coordinator_runtime.live().unwrap();
        coordination.queue.rows_fetched() - before
    }

    /// #3513: what did not change is not read again, however many tasks are finished.
    #[test]
    fn an_unchanged_board_is_read_without_its_rows() {
        let dir = tempfile::tempdir().unwrap();
        let coordination = alone(dir.path());
        let mut cold = Vec::new();
        for finished in [10, 190] {
            for i in 0..finished {
                let task = enqueue(&coordination, &format!("task {finished} {i}"));
                let args = json!({ "task": task }).to_string();
                serve(
                    &coordination.queue_env(),
                    "c1",
                    &["p".to_owned()],
                    &|p| Some(p.to_owned()),
                    &|_| vec!["repo".to_owned()],
                    "cancel_task",
                    &args,
                )
                .unwrap();
            }
            cold.push(round(&coordination));
            assert_eq!(round(&coordination), 0, "after {finished} more tasks");
        }
        // The counter does count: a change is read, and it alone.
        assert!(cold[1] > 0 && cold[1] < 10, "after a change: {cold:?}");
        assert_eq!(coordination.queue.list(None).unwrap().len(), 200);
    }

    fn cancel(coordination: &CoordinationService, task: &str) {
        let args = json!({ "task": task }).to_string();
        serve(
            &coordination.queue_env(),
            "c1",
            &["p".to_owned()],
            &|p| Some(p.to_owned()),
            &|_| vec!["repo".to_owned()],
            "cancel_task",
            &args,
        )
        .unwrap();
    }

    /// #3513: after a change the rows that changed are read, not those of the finished tasks.
    #[test]
    fn a_change_reads_no_more_when_more_tasks_are_finished() {
        let dir = tempfile::tempdir().unwrap();
        let coordination = alone(dir.path());
        let mut after_change = Vec::new();
        for finished in [10, 190] {
            for i in 0..finished {
                let task = enqueue(&coordination, &format!("task {finished} {i}"));
                cancel(&coordination, &task);
            }
            round(&coordination);
            let task = enqueue(&coordination, "one more");
            after_change.push(round(&coordination));
            cancel(&coordination, &task);
            after_change.push(round(&coordination));
        }
        assert_eq!(after_change[..2], after_change[2..], "{after_change:?}");
    }

    /// #3513: what is kept is what the database holds, after rows came, changed and went.
    #[test]
    fn a_kept_board_equals_one_read_anew() {
        let dir = tempfile::tempdir().unwrap();
        let coordination = alone(dir.path());
        let same = || {
            let units = coordination.units.units().unwrap();
            let kept = coordination.queue.board(&units).unwrap();
            let anew = coordination.queue.board_unkept(&units).unwrap();
            assert_eq!(format!("{:?}", kept.tasks), format!("{:?}", anew.tasks));
            assert_eq!(format!("{:?}", kept.board), format!("{:?}", anew.board));
        };
        let tasks: Vec<String> = (0..5)
            .map(|i| enqueue(&coordination, &format!("{i}")))
            .collect();
        same();
        cancel(&coordination, &tasks[1]);
        same();
        enqueue(&coordination, "late");
        same();
        cancel(&coordination, &tasks[3]);
        same();
    }

    /// #3513: a change is read by the very next look.
    #[test]
    fn a_changed_task_is_read_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let coordination = alone(dir.path());
        enqueue(&coordination, "one");
        assert_eq!(coordination.queue.list(None).unwrap().len(), 1);
        enqueue(&coordination, "two");
        assert_eq!(coordination.queue.list(None).unwrap().len(), 2);
        assert_eq!(coordination.queue.board(&[]).unwrap().tasks.len(), 2);
    }

    /// #3060 FR-013: the branches of a task's starts, and what is none.
    #[test]
    fn a_branch_names_the_attempt_and_which_start_of_it() {
        for (branch, start) in [
            ("task-ab12", Some((1, 1))),
            ("task-ab12-r2", Some((1, 2))),
            ("task-ab12-3", Some((3, 1))),
            ("task-ab12-3-r12", Some((3, 12))),
            ("task-ab12-review", None),
            ("task-ab123", None),
            ("task-ab12-", None),
            ("ab12", None),
        ] {
            assert_eq!(start_of(branch, "ab12-34"), start, "{branch}");
        }
        assert_eq!(
            start_of(&attempt_branch("ab12-34", 2), "ab12-34"),
            Some((2, 1))
        );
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
        assert!(coordination.outbox.parked().is_empty());
        assert_eq!(coordination.outbox.asked(), [coordinator.coordinator]);
    }

    #[test]
    fn a_refused_change_parks_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let coordination = alone(dir.path());
        let task = enqueue(&coordination, "one");
        let refused = coordination.changed_by_user(&task, Err(refusal("not_blocked", "no")));
        assert_eq!(refused.unwrap_err().code, "not_blocked");
        assert!(coordination.outbox.parked().is_empty());
        assert!(coordination.outbox.asked().is_empty());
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
        // The event waits its minute (#3230), so it hands over no pointer now.
        assert_eq!(first, None);
        let all = coordination.messages.list("c1").unwrap();
        let kinds: Vec<_> = all.iter().map(|(m, _)| &m.message.event_type).collect();
        assert_eq!(kinds.len(), 1, "the blocked dependent's event: {kinds:?}");
    }

    /// One workspace, on the branch of `worktree`, and no session in it. Keeps what a session made
    /// there was asked to run on.
    struct OneWorkspace {
        worktree: String,
        on: std::sync::Mutex<Vec<Option<String>>>,
    }

    impl ListSessions for OneWorkspace {
        fn list(&self) -> BoxFuture<'_, Snapshot> {
            let rows = json!({"epoch": 1, "seq": 1, "sessions": [],
                "daemons": [{"id": "d1", "name": "one", "status": "online"}],
                "projects": [{"id": "d1:p", "daemon_id": "d1", "name": "p", "identity": "p"}],
                "locations": [{"id": "l1", "project_id": "d1:p", "name": "one",
                    "branch": self.worktree, "is_default": false, "status": "clean"}]});
            async move { serde_json::from_value(rows).unwrap() }.boxed()
        }
    }

    impl SendPrompt for OneWorkspace {
        fn send_prompt<'a>(&'a self, _: &'a str, _: &'a str, _: &'a str) -> Answer<'a, ()> {
            async { Ok(()) }.boxed()
        }
    }

    impl StopSession for OneWorkspace {
        fn stop_session<'a>(&'a self, _: &'a str, _: &'a str) -> Answer<'a, ()> {
            unreachable!("there is no session")
        }
    }

    impl RestartSession for OneWorkspace {
        fn restart_session<'a>(&'a self, _: &'a str, _: &'a str) -> Answer<'a, ()> {
            unreachable!("there is no session")
        }
    }

    impl HandFlow for OneWorkspace {
        fn put_task_flow<'a>(&'a self, _: &'a str, _: &'a HandedFlow) -> Answer<'a, ()> {
            async { Ok(()) }.boxed()
        }
    }

    impl LayOutWorkspace for OneWorkspace {
        fn provision_workspace<'a>(
            &'a self,
            _: &'a str,
            _: WorkspaceAsk,
        ) -> Answer<'a, OperationResult> {
            unreachable!("its unit is over one repository")
        }
    }

    impl OpenSession for OneWorkspace {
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
                FixedFlow::of_a_test(),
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

    /// What `retry_parked` types into the session `s1` until it typed once.
    fn retried(board: &crate::coordination::operations::fixtures::Board) -> Vec<String> {
        use crate::coordination::operations::fixtures::Typist;
        let typist = Arc::new(Typist::new("s1"));
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let directory = Arc::clone(&typist);
            let retry = retry_parked(
                Arc::clone(&board.coordination),
                std::time::Duration::from_millis(10),
                move || Some(Arc::clone(&directory) as Arc<dyn SendPrompt>),
            );
            let typed = async {
                while typist.typed().is_empty() {
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            };
            tokio::select! {
                () = retry => {}
                () = typed => {}
                () = tokio::time::sleep(std::time::Duration::from_secs(5)) => {}
            }
        });
        typist.typed()
    }

    #[test]
    fn a_parked_pointer_is_retried_without_waiting_for_the_capacity_watch() {
        use crate::coordination::operations::answer_question;
        use crate::coordination::operations::fixtures::{ask, Board};
        let board = Board::new();
        board.worker("one", "s1");
        ask(&board, "s1", "r1").unwrap();
        let env = board.coordination.queue_env();
        let (_, pointer) = answer_question::by_coordinator(&env, "c1", "cs", "r1", "yes").unwrap();
        board.coordination.outbox.park(env.now, pointer);
        let typed = retried(&board);
        assert_eq!(typed.len(), 1, "{typed:?}");
    }

    #[test]
    fn a_go_on_event_without_a_line_gets_one_beside_the_capacity_watch() {
        use crate::coordination::board::{advance, record_plan, Projects};
        use crate::coordination::messages::store_worker_event;
        use crate::coordination::operations::fixtures::Board;
        use micold_core::coordination::board::Limits;
        use micold_core::coordination::kanban::KanbanDefaults;
        let board = Board::new();
        let places = |implement| {
            let limits = Limits {
                implement,
                ..Limits::default()
            };
            board.coordination.queue.set_kanban(KanbanDefaults {
                limits,
                ..KanbanDefaults::default()
            });
        };
        places(1);
        let ((_, first), (task, unit)) = (board.worker("one", "s0"), board.worker("two", "s1"));
        let env = board.coordination.queue_env();
        record_plan(&env, &first, "p").unwrap();
        record_plan(&env, &unit, "p").unwrap();
        // An earlier line is outstanding, so the event makes none.
        let messages = env.message_env();
        let to = ("s1", Some(unit.as_str()));
        store_worker_event(&messages, "c1", to.0, to.1, "k", "note", "s", "{}").unwrap();
        places(2);
        assert!(advance(&env, &Projects::default()).unwrap().is_empty());
        assert_eq!(board.shown(&task)["phase"], "implement");
        let typed = retried(&board);
        assert_eq!(typed.len(), 1, "{typed:?}");
        assert!(typed[0].contains("read_inbox"), "{typed:?}");
    }

    #[test]
    fn an_answer_that_is_given_up_on_is_told_to_the_coordinator_once() {
        let [told] = &told_of_an_answer_given_up_on(None)[..] else {
            panic!("once")
        };
        assert!(told.contains("r1"), "{told}");
    }

    /// #3060 SC-007: what the worker of a finished task did not read is told when its hand-off is settled, so
    /// it is not told here too; before that, as ever.
    #[test]
    fn an_answer_unread_at_the_end_of_a_hand_off_is_not_told_twice() {
        for over in ["ended", "given_up"] {
            assert!(
                told_of_an_answer_given_up_on(Some(over)).is_empty(),
                "{over}"
            );
        }
        assert_eq!(told_of_an_answer_given_up_on(Some("running")).len(), 1);
    }

    /// What the coordinator is told of an answer whose pointer was not typed for ten minutes. With
    /// `hand_off` the worker's task is Done and its hand-off is there.
    fn told_of_an_answer_given_up_on(hand_off: Option<&str>) -> Vec<String> {
        use crate::coordination::operations::answer_question;
        use crate::coordination::operations::fixtures::{ask, Board, Typist};
        let board = Board::new();
        board.worker("one", "s1");
        ask(&board, "s1", "r1").unwrap();
        let env = board.coordination.queue_env();
        let (_, pointer) = answer_question::by_coordinator(&env, "c1", "cs", "r1", "yes").unwrap();
        // Parked for as long as a worker's pointer waits.
        let since = board.coordination.now() - 600;
        board.coordination.outbox.park(since, pointer);
        if let Some(state) = hand_off {
            let db = &board.coordination.queue.db;
            let done = "UPDATE queue_tasks SET phase = 'done'".to_owned();
            let over = format!(
                "INSERT INTO task_hand_offs (tenant_id, task_id, state, tries, due_since, told) \
                 SELECT tenant_id, id, '{state}', 1, 1, 0 FROM queue_tasks"
            );
            for sql in [done, over] {
                db.run(async { sqlx::query(&sql).execute(db.pool()).await.map(|_| ()) })
                    .unwrap();
            }
        }
        let typist = Typist::new("elsewhere");
        let runtime = tokio::runtime::Runtime::new().unwrap();
        deliver_parked(&board.coordination, &typist, runtime.handle());
        deliver_parked(&board.coordination, &typist, runtime.handle());
        let all = env.messages.list("c1").unwrap().into_iter();
        let told = all.filter(|(m, _)| {
            m.message.event_type.as_deref() == Some(CoordinatorEvent::AnswerUndelivered.as_str())
        });
        told.map(|(m, _)| m.message.body).collect()
    }
}
