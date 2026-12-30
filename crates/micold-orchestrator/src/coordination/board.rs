//! The board service (#2814, plan *The board service*): runs the board over the stores after
//! everything that may move an item, and tells the coordinator and the workers what it did. Every
//! event has a key of what it is about, so telling twice stores it once; a boot tells again what a
//! crash left untold, and the tick what could not be stored. A stored change never fails for it.

use std::collections::{BTreeMap, BTreeSet};

use micold_core::coordination::board::{
    BlockCause, Change, DecidedPr, DecisionKind, Gate, Given, ItemState, Judged, MoveCause, Phase,
    PrFacts, PrResult, PrTrouble, Trouble, WaitCause,
};
use micold_core::coordination::message::MAX_BODY_BYTES;
use micold_core::coordination::pr_monitor::PrState;
use micold_core::coordination::task_steps::lines;
use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::coordination::worker_pod::WorkerRecord;
use micold_core::fleet::store::CoordinatorStore;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};

use super::beside_store::Beside;
use super::holds::{room_words, Told};
use super::messages::{ask_bounces, pointers_of, store_event, store_event_for, Pointer};
use super::queue::{internal, refusal, task_value, waiting, QueueEnv};
use super::worker_pods::cause_text;
use crate::coordination::board_store::{
    bounce_request, bounce_requests, AcceptedPr, Advanced, DaemonLooks, Loaded, PrReport, Reads,
};
use crate::coordination::queue_store::StoredTask;
use crate::coordination::task_steps_store::{pr_text, PrKey, StandingRefusal};
use micold_core::coordination::message::clipped;

/// The longest plan, in bytes (FR-021, `too_large`).
pub const MAX_PLAN_BYTES: usize = 16 * 1024;
/// The longest reason why a plan does not hold, in bytes.
const MAX_REASON_BYTES: usize = 4 * 1024;
/// The event of a worker whose item entered IMPLEMENT after its plan.
pub const PHASE_OPEN_EVENT: &str = "phase_open";
/// The event of a worker whose item came back to it (FR-033).
pub const RETURNED_EVENT: &str = "returned";
/// What the user wrote about the item's changes, asking for no other phase (#3178).
pub const FEEDBACK_EVENT: &str = "feedback";
/// The one event of a worker whose task goes on after a hold (#2956 FR-012).
pub const RESUMED_EVENT: &str = "resumed";
/// The `cause` of a [`RESUMED_EVENT`] when nothing happened during the hold.
const GOES_ON: &str = "goes_on";
/// What a worker by a flow does with a cause (#3060 FR-018): the program knows the steps, so they do not
/// stand here too.
const TELL_THE_FLOW: &str =
    "tell micold-flow, as your instructions say, then ask it for the next step";
/// The `cause` of a [`RETURNED_EVENT`] about a conflict of a report, and the refusal of one.
const NOT_RESOLVED: &str = "conflict_not_resolved";
/// The same about failed checks.
const STILL_FAILED: &str = "checks_still_failed";
/// The event of a coordinator whose item is BLOCKED (FR-036).
pub const ITEM_BLOCKED_EVENT: &str = "item_blocked";
/// The event type that tells a coordinator a worker it was told of runs again (#3095).
pub const ITEM_UNBLOCKED_EVENT: &str = "item_unblocked";
/// The event of a coordinator whose item's pull requests have no check (FR-018).
pub const NO_CHECKS_EVENT: &str = "no_checks";
/// The event of a coordinator whose item waits long in REVIEW/SHIP (FR-046).
pub const REVIEW_WAITING_EVENT: &str = "review_waiting";
/// The event of a coordinator about whose item was decided (FR-041).
pub const ITEM_DECIDED_EVENT: &str = "item_decided";
/// The event of a coordinator whose item was merged past the approval (FR-047).
pub const UNAPPROVED_EVENT: &str = "merged_without_approval";
/// The event of a coordinator whose user need not answer about failed checks any more (BUG-2936).
pub const QUESTION_CLOSED_EVENT: &str = "bounce_question_closed";

/// How long what is over is told again, in seconds: the keys keep a repeat from being stored twice.
const RETELL_SECS: i64 = 24 * 3600;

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
    /// The units whose worker was dead and runs again (#2904).
    pub back: Option<BTreeSet<String>>,
    /// The daemons as last looked at (#2904).
    pub daemons: Option<DaemonLooks>,
    /// The room of the daemons was looked at just now, for this run alone.
    pub fresh: bool,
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
    pub(crate) fn read(coordination: &crate::coordination::service::CoordinationService) -> Self {
        let (Ok(coordinators), Ok(rows)) = (
            coordination.coordinators.list(),
            coordination.projects().rows.list(),
        ) else {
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
            daemons: coordination.daemon_looks(),
            ..Self::default()
        }
    }
}

/// One board transaction: `f`, then every move its result and the facts allow (FR-005), then the
/// events of what happened. The pointers to deliver.
pub(crate) fn change<R>(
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
        lost: projects.lost.as_ref(),
        back: projects.back.as_ref(),
        daemons: projects.daemons.as_ref(),
        fresh: projects.fresh,
        now: env.now,
    };
    let (out, done) = env.queue.change(reads, f).map_err(internal)?;
    let pointers = tell(env, &done);
    Ok((out, pointers, done))
}

/// [`change`] that stores `beside` in the same transaction (#2915, plan *Design* 3); `unit` is the
/// one it inserts. `None`, and nothing stored or told, when a row is in another state by now.
pub(super) fn change_beside<R>(
    env: &QueueEnv<'_>,
    projects: &Projects,
    removed: Option<&str>,
    beside: &Beside,
    unit: Option<StoredUnit>,
    f: impl FnOnce(&mut Loaded) -> R,
) -> Result<Option<(R, Vec<Pointer>)>, CoordinatorCallError> {
    let mut units = env.units.units().map_err(internal)?;
    units.extend(unit);
    let stopped = units
        .iter_mut()
        .filter(|u| beside.stop.as_deref() == Some(u.record.id.as_str()));
    for unit in stopped.filter(|u| u.record.state == UnitState::Running) {
        unit.record.state = UnitState::Stopped;
    }
    let reads = Reads {
        units: &units,
        selections: &projects.selections,
        registry: projects.registry.as_ref(),
        removed,
        lost: projects.lost.as_ref(),
        back: projects.back.as_ref(),
        daemons: projects.daemons.as_ref(),
        fresh: projects.fresh,
        now: env.now,
    };
    let Some((out, done, _)) = env
        .queue
        .change_beside(reads, beside, f)
        .map_err(internal)?
    else {
        return Ok(None);
    };
    Ok(Some((out, tell(env, &done))))
}

/// The result of a [`change`] whose rules may refuse. A refusal carries no pointers, and the same
/// board run may have moved other items: theirs are parked.
pub(crate) fn judged<T, E>(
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
    advance_seen(env, projects).map(|(pointers, _)| pointers)
}

/// [`advance`], and whether anything on the board changed: also a move that tells nobody is news for
/// the clients.
pub(crate) fn advance_seen(
    env: &QueueEnv<'_>,
    projects: &Projects,
) -> Result<(Vec<Pointer>, bool), CoordinatorCallError> {
    let units = env.units.units().map_err(internal)?;
    let reads = Reads {
        units: &units,
        selections: &projects.selections,
        registry: projects.registry.as_ref(),
        removed: None,
        lost: projects.lost.as_ref(),
        back: projects.back.as_ref(),
        daemons: projects.daemons.as_ref(),
        fresh: projects.fresh,
        now: env.now,
    };
    let done = env.queue.advance(reads).map_err(internal)?;
    Ok((tell(env, &done), done.changed))
}

/// The pointer of one event. One told before with other words, as an item changed since, is told. One that could not be stored is told by [`tell_missed`]: what it is
/// about is stored already.
fn told(
    env: &QueueEnv<'_>,
    pointer: Result<Option<Pointer>, CoordinatorCallError>,
) -> Option<Pointer> {
    pointer.unwrap_or_else(|error| {
        if error.code == "request_mismatch" {
            return None;
        }
        tracing::warn!(code = %error.code, "board: an event was not stored: {}", error.message);
        env.outbox.missed();
        None
    })
}

fn tell(env: &QueueEnv<'_>, done: &Advanced) -> Vec<Pointer> {
    let board = &done.after;
    let mut pointers = pointers_of(&env.message_env(), &done.messages)
        .unwrap_or_else(|error| told(env, Err(error)).into_iter().collect());
    for (id, cause) in &done.blocked {
        if let Some(task) = board.task(id) {
            pointers.extend(told(env, tell_mark(env, board, task, *cause)));
        }
    }
    for task in done.no_checks.iter().filter_map(|id| board.task(id)) {
        pointers.extend(told(env, tell_no_checks(env, task)));
    }
    for task in done.overdue.iter().filter_map(|id| board.task(id)) {
        pointers.extend(told(env, tell_overdue(env, board, task)));
    }
    for task in done.unapproved.iter().filter_map(|id| board.task(id)) {
        pointers.extend(told(env, tell_unapproved(env, board, task)));
    }
    for id in &done.decided {
        pointers.extend(told(env, tell_decided(env, board, id)));
    }
    for request in &done.questions_closed {
        pointers.extend(told(env, tell_question_closed(env, board, request)));
    }
    for (seq, change) in &done.moves {
        if let Change::Moved { item, cause, .. } = change {
            if let Some(task) = board.task(item) {
                pointers.extend(told(env, tell_move(env, board, task, *seq, *cause)));
            }
        }
    }
    for id in &done.let_go {
        pointers.extend(tell_entered(env, board, Some(id)));
    }
    let conflicts = done.conflicts.iter().filter_map(|id| board.task(id));
    for task in conflicts.filter(|t| !t.on_hold()) {
        pointers.extend(told(env, tell_conflict(env, board, task)));
    }
    for task in board.tasks.iter().filter(|t| t.follow.parts > 0) {
        pointers.extend(told(env, tell_part(env, board, task)));
    }
    for task in &board.tasks {
        let id = &task.task.id;
        if let (Some(cause), Some(at)) = (still_cause(board.judged(id)), task.reported_at) {
            let note = task.hold_note.as_ref();
            if task.on_hold() || note.is_some_and(|n| n.covers_report(at)) {
                continue;
            }
            let mut left = board.trouble_left(id);
            if done.conflicts.contains(id) {
                without_told(&mut left, task);
            }
            let key = format!("{RETURNED_EVENT}:{id}:still:{at}");
            pointers.extend(told(
                env,
                tell_returned(env, board, task, &key, cause, &given(left)),
            ));
        }
    }
    pointers
}

/// The cause of the message about a report that shows only what its worker knows.
fn still_cause(judged: Judged) -> Option<&'static str> {
    match judged {
        Judged::StillFailed => Some(STILL_FAILED),
        Judged::StillConflicts => Some(NOT_RESOLVED),
        Judged::Accepted | Judged::Unread => None,
    }
}

/// `trouble` that the worker is to fix, about which nobody was asked.
fn given(trouble: Trouble) -> Given {
    Given {
        trouble,
        cleared: true,
        by: None,
    }
}

/// Takes the conflicts that the worker of `task` hears of in a message of their own out of `left`.
fn without_told(left: &mut Trouble, task: &StoredTask) {
    let Some(told) = &task.trouble.told else {
        return;
    };
    for (pr, of) in &told.trouble.0 {
        if let Some(t) = left.0.get_mut(pr).filter(|t| t.head == of.head) {
            t.conflict = false;
        }
    }
    left.0.retain(|_, t| t.conflict || t.checks_key.is_some());
}

/// Tells the worker of `task` of the last conflict that came during its work (#3072 FR-009): its item
/// stays where it is.
fn tell_conflict(
    env: &QueueEnv<'_>,
    board: &Loaded,
    task: &StoredTask,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let Some(told) = &task.trouble.told else {
        return Ok(None);
    };
    let key = format!("{RETURNED_EVENT}:{}:conflict:{}", task.task.id, told.n);
    let cause = MoveCause::Conflict.as_str();
    tell_returned(env, board, task, &key, cause, &given(told.trouble.clone()))
}

/// Tells the worker of `task` that a part of it merged and that the task goes on (#2814 FR-039), once
/// it works on it again. A resume tells of a part that merged while the task was on hold.
fn tell_part(
    env: &QueueEnv<'_>,
    board: &Loaded,
    task: &StoredTask,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let works = task.place_in(Phase::Plan) || task.place_in(Phase::Implement);
    // The message after a resume goes first: it may tell of the part.
    let resuming = task
        .hold_note
        .as_ref()
        .is_some_and(|n| n.untold().is_some());
    if !works || task.on_hold() || task.follow.merged.is_empty() || resuming {
        return Ok(None);
    }
    // With the time: a task that starts anew counts its parts anew.
    let (parts, at) = (task.follow.parts, task.follow.part_at);
    let key = format!("{RETURNED_EVENT}:{}:part:{parts}:{at}", task.task.id);
    let cause = MoveCause::PartMerged.as_str();
    tell_returned(env, board, task, &key, cause, &given(Trouble::default()))
}

/// Whether the message after the resume of `task` is still to tell of its last part: one that merged
/// since the hold.
fn held_for(task: &StoredTask) -> bool {
    let note = task.hold_note.as_ref().filter(|n| n.untold().is_some());
    !task.follow.merged.is_empty() && note.is_some_and(|n| task.follow.part_at >= n.held_at)
}

/// What a move into its phase tells the worker of `task`. Nothing while the user is asked about its
/// failed checks: the worker hears of them with the answer (FR-035). Nothing either once the worker
/// reported again: what brought the item back is over, and its checks may be green (BUG-2936).
fn tell_move(
    env: &QueueEnv<'_>,
    board: &Loaded,
    task: &StoredTask,
    seq: i64,
    cause: MoveCause,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    // One message after the resume tells all of it (#2956 FR-012).
    let note = task.hold_note.as_ref();
    if task.on_hold() || note.is_some_and(|n| n.covers_move(seq)) {
        return Ok(None);
    }
    if cause == MoveCause::Planned {
        return tell_phase_open(env, task, seq);
    }
    // The hand-off types its own prompt into the worker's session (#3060).
    if task.place_in(Phase::Handoff) {
        return Ok(None);
    }
    // Told by `tell_part`, once for its part, also without a move.
    if cause == MoveCause::PartMerged {
        return Ok(None);
    }
    let works = task.place_in(Phase::Plan) || task.place_in(Phase::Implement);
    if !cause.is_return() || !works || task.blocks().contains(&BlockCause::BounceLimit) {
        return Ok(None);
    }
    if task.place_in(Phase::Implement) && task.reported_at.is_some() {
        return Ok(None);
    }
    let key = format!("{RETURNED_EVENT}:{}:{seq}", task.task.id);
    let cause = cause.as_str();
    let trouble = trouble_of(board, task, cause);
    tell_returned(env, board, task, &key, cause, &trouble)
}

/// The trouble that the return of `task` because of `cause` gives its worker.
fn trouble_of(board: &Loaded, task: &StoredTask, cause: &str) -> Given {
    match &task.trouble.returned {
        Some(given) => given.clone(),
        // It came back before the trouble was kept (#3072).
        None if matches!(cause, "checks_failed" | "conflict") => {
            given(board.trouble_left(&task.task.id))
        }
        None => given(Trouble::default()),
    }
}

/// The conflicts that the worker of `task` was given to resolve and that are still there at the same
/// commit.
fn conflicts_left(board: &Loaded, task: &StoredTask) -> Trouble {
    let left = board.trouble_left(&task.task.id);
    let given = task.trouble.returned.iter().filter(|g| g.cleared);
    let given = given.flat_map(|g| &g.trouble.0);
    let same = given.filter(|(pr, t)| {
        let now = left.0.get(*pr);
        t.conflict && now.is_some_and(|now| now.conflict && now.head == t.head)
    });
    let conflict = |t: &PrTrouble| PrTrouble {
        head: t.head.clone(),
        conflict: true,
        base: t.base.clone(),
        ..PrTrouble::default()
    };
    Trouble(same.map(|(pr, t)| (pr.clone(), conflict(t))).collect())
}

/// The last moves into PLAN and IMPLEMENT, told again; those of `only` when it is given.
fn tell_entered(env: &QueueEnv<'_>, board: &Loaded, only: Option<&str>) -> Vec<Pointer> {
    let mut pointers = Vec::new();
    for phase in [Phase::Plan, Phase::Implement] {
        let entered = env.queue.entered(phase).unwrap_or_else(|error| {
            tracing::warn!(%error, "board: moves not read");
            env.outbox.missed();
            Vec::new()
        });
        for (seq, id, cause) in entered {
            if only.is_some_and(|only| only != id) {
                continue;
            }
            if let Some(task) = board.task(&id) {
                pointers.extend(told(env, tell_move(env, board, task, seq, cause)));
            }
        }
    }
    pointers
}

/// The `returned` event (FR-033): what brought the item back, for its worker, with the trouble it is
/// `given`.
fn tell_returned(
    env: &QueueEnv<'_>,
    board: &Loaded,
    task: &StoredTask,
    key: &str,
    cause: &str,
    given: &Given,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let Some((unit, session)) = worker_of(env, task)? else {
        return Ok(None);
    };
    let (_, pointer) = store_event_for(
        &env.message_env(),
        &task.task.coordinator,
        Some(&session),
        Some(&unit),
        key,
        RETURNED_EVENT,
        &format!("your item is back: {}", cause.replace('_', " ")),
        &with_note(returned_body(env, board, task, cause, given)?),
    )?;
    Ok(pointer)
}

/// What a worker is told of why its item is where it is, what is wrong with its pull requests
/// (`given`), and what is next.
fn returned_body(
    env: &QueueEnv<'_>,
    board: &Loaded,
    task: &StoredTask,
    cause: &str,
    given: &Given,
) -> Result<Value, CoordinatorCallError> {
    let trouble = &given.trouble;
    let reports = board.reports(&task.task.id);
    let mut prs: Vec<Value> = Vec::new();
    if cause == MoveCause::PartMerged.as_str() {
        let merged = task.follow.merged.iter();
        prs.extend(merged.map(|pr| json!({ "pr": pr, "merged": true })));
    }
    for (pr, t) in &trouble.0 {
        let report = reports.iter().find(|r| r.failure.pr == *pr);
        prs.push(pr_value(pr, t, given.cleared, report));
    }
    for r in reports {
        let told = r.review.is_some() || r.behind && cause == "behind";
        if told && !trouble.0.contains_key(&r.failure.pr) {
            let sound = PrTrouble {
                head: r.failure.head.clone(),
                base: r.base.clone(),
                ..PrTrouble::default()
            };
            prs.push(pr_value(&r.failure.pr, &sound, true, Some(r)));
        }
    }
    let note = Some(cause)
        .filter(|c| *c == "changes_requested")
        .and_then(|_| board.decisions(&task.task.id).last())
        // The one that brought it back now: an older note was about another commit.
        .filter(|d| d.decision.kind == DecisionKind::Changes && d.finished_at == Some(task.since))
        .and_then(|d| d.note.clone());
    let by_flow = env.queue.flows().leads(&task.task.id).map_err(internal)?;
    Ok(json!({
        "task": task.task.id,
        "cause": cause,
        "phase": task.phase_text(),
        "prs": prs,
        "reason": task.plan_invalid,
        "next": next_step(cause, note.is_some(), given, by_flow),
        "changes_needed": task
            .handoff
            .as_ref()
            .filter(|_| cause == MoveCause::WorkLeft.as_str())
            .map(|given| &given.report.changes_needed),
        "note": note,
        "go_ahead": given.by.as_ref().map(|_| json!({ "by": "user" })),
        "rule": board.fix_rule(task),
        "bounces": task.bounces,
        "max_ci_bounces": board.limits_of(task).max_ci_bounces,
    }))
}

/// What is next for a worker by a flow that hears of `cause`: what the event has for it, and the program. What
/// its step cannot know, and what else is wrong with its pull requests, goes into that step.
fn next_by_flow(cause: &str, note: bool, trouble: &Trouble) -> String {
    let next = match cause {
        "changes_requested" if note => format!("the note says what to change: {TELL_THE_FLOW}"),
        "plan_invalid" => format!(
            "when you reported this yourself and told micold-flow then, only acknowledge this, and \
             hand in your new plan if it was refused before; else read the reason, and \
             {TELL_THE_FLOW}"
        ),
        "checks_failed" | STILL_FAILED => {
            format!("{TELL_THE_FLOW}; a check without a name here is on the pull request's page")
        }
        "planned" => format!("your plan is recorded and IMPLEMENT has room: {TELL_THE_FLOW}"),
        // It can come while the worker still fixes something else.
        "conflict" | NOT_RESOLVED => {
            format!("when you are in a step, finish it first; then {TELL_THE_FLOW}")
        }
        GOES_ON => "go on with it: ask micold-flow for the next step".to_owned(),
        "part_merged" => format!(
            "the pull requests named here are merged and the task goes on: bring the workspace up to \
             its base branch, then {TELL_THE_FLOW}"
        ),
        _ => TELL_THE_FLOW.to_owned(),
    };
    let checks = trouble.0.values().any(|t| t.checks_key.is_some());
    let mut also = Vec::new();
    if checks && !matches!(cause, "checks_failed" | STILL_FAILED) {
        also.push("fix what failed".to_owned());
    }
    // Its step does not know the branch that the pull request goes into.
    also.extend(resolve_conflict(trouble));
    if also.is_empty() {
        return next;
    }
    format!("{next}. In that step {}", also.join(", and "))
}

/// One pull request of a [`returned_body`]: its trouble, whether that is `cleared` for its worker to
/// fix, and the review of its `report`.
fn pr_value(pr: &str, trouble: &PrTrouble, cleared: bool, report: Option<&PrReport>) -> Value {
    let review = report.and_then(|r| r.review.as_ref());
    json!({
        "pr": pr,
        "head": trouble.head,
        "base": trouble.base,
        "checks": trouble.checks,
        "review": review.and_then(|v| v.url.clone()),
        "conflict": trouble.conflict,
        "cleared": cleared,
        "behind": report.is_some_and(|r| r.behind),
    })
}

/// What the worker does now: the step of `cause`, and one for each kind of trouble in `given`. It leaves
/// alone what the user did not clear.
fn next_step(cause: &str, note: bool, given: &Given, by_flow: bool) -> String {
    if !given.cleared {
        let sound = self::given(Trouble::default());
        let prs: Vec<&str> = given.trouble.0.keys().map(String::as_str).collect();
        return format!(
            "{}. Do not fix the failed checks or the conflict of {}: the user is asked about them \
             after your report",
            next_step(cause, note, &sound, by_flow),
            prs.join(", ")
        );
    }
    let trouble = &given.trouble;
    if by_flow {
        return next_by_flow(cause, note, trouble);
    }
    let checks = trouble.0.values().any(|t| t.checks_key.is_some());
    let conflict = resolve_conflict(trouble);
    let (first, ends) = match cause {
        "plan_invalid" => {
            return "read the reason, then call record_plan with a new plan".to_owned();
        }
        "planned" => ("your plan is recorded and IMPLEMENT has room: go on", false),
        "work_left" => (
            "make the changes your handoff named, on a new branch from the base branch, open a \
             new pull request",
            true,
        ),
        GOES_ON => ("go on with it", false),
        "part_merged" => {
            return "the pull requests named here are merged and the task goes on: bring the \
                    workspace up to its base branch, open the next pull request and report it with \
                    report_pr, with more_follows when more follow after it"
                .to_owned();
        }
        "changes_requested" if note => ("do what the note asks", true),
        "checks_failed" | STILL_FAILED if checks => ("", true),
        "checks_failed" | STILL_FAILED => ("fix what failed", true),
        "conflict" | NOT_RESOLVED if conflict.is_some() => ("", true),
        "conflict" | NOT_RESOLVED | "behind" => ("bring the branch up to date with its base", true),
        _ => ("do what the review asks", true),
    };
    if !ends && trouble.is_empty() {
        return first.to_owned();
    }
    let mut steps = vec![first.to_owned()];
    steps.extend(checks.then(|| "fix what failed".to_owned()));
    steps.extend(conflict);
    steps.retain(|s| !s.is_empty());
    let unnamed = if checks || matches!(cause, "checks_failed" | STILL_FAILED) {
        "; a check without a name here is on the pull request's page"
    } else {
        ""
    };
    format!(
        "{}, push, then call report_pr again{unnamed}",
        steps.join(", and ")
    )
}

/// How the conflicts of `trouble` are resolved; none without one. Pull requests into different
/// branches are named with theirs.
fn resolve_conflict(trouble: &Trouble) -> Option<String> {
    let mut bases: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for (pr, t) in trouble.0.iter().filter(|(_, t)| t.conflict) {
        let base = t.base.as_ref().map(|b| format!("origin/{b}"));
        let base = base.unwrap_or_else(|| "its base branch".to_owned());
        bases.entry(base).or_default().push(pr);
    }
    let from = match bases.len() {
        0 => return None,
        1 => bases.into_keys().collect(),
        _ => {
            let named = bases
                .iter()
                .map(|(b, prs)| format!("{b} ({})", prs.join(", ")));
            named.collect::<Vec<_>>().join(" and ")
        }
    };
    Some(format!(
        "merge {from} into your branch (no rebase, no force push), resolve the conflict"
    ))
}

/// Tells `session`, the worker of `task`, of the hold that is over and of all that happened meanwhile, in
/// one message (#2956 FR-012); nothing when it was told, or never on hold. Its pointer when none is
/// outstanding.
pub(super) fn tell_resumed(
    env: &QueueEnv<'_>,
    board: &Loaded,
    task: &StoredTask,
    session: &str,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let Some(note) = task.hold_note.as_ref().filter(|n| n.untold().is_some()) else {
        return Ok(None);
    };
    let id = &task.task.id;
    let mut last = None;
    for phase in [Phase::Plan, Phase::Implement] {
        let entered = env.queue.entered(phase).map_err(internal)?;
        let mine = entered.into_iter().filter(|(_, of, _)| of == id);
        last = last.max(mine.map(|(seq, _, cause)| (seq, cause)).next_back());
    }
    let still = still_cause(board.judged(id));
    let cause = match (still, last) {
        _ if held_for(task) => MoveCause::PartMerged.as_str(),
        (Some(still), _) => still,
        (None, Some((_, cause)))
            if task.since >= note.held_at && (cause == MoveCause::Planned || cause.is_return()) =>
        {
            cause.as_str()
        }
        _ => GOES_ON,
    };
    // A conflict that came with the resume or during the hold has no message of its own.
    let (cause, trouble) = match cause {
        GOES_ON | "planned" => {
            let left = conflicts_left(board, task);
            let cause = Some(cause).filter(|c| *c != GOES_ON || left.is_empty());
            (cause.unwrap_or(MoveCause::Conflict.as_str()), given(left))
        }
        _ if still.is_some() => (cause, given(board.trouble_left(id))),
        _ => (cause, trouble_of(board, task, cause)),
    };
    let mut body = returned_body(env, board, task, cause, &trouble)?;
    let what = if note.cut_off {
        "the turn that ran then was cut off, so what it ran did not finish: look at the workspace \
         first. "
    } else {
        ""
    };
    let next = body["next"].as_str().unwrap_or_default();
    body["next"] = json!(format!("your task was on hold; {what}{next}"));
    body["held"] = json!({
        "since": note.held_at,
        "until": note.resumed_at,
        "by": note.by.role(),
    });
    body["cut_off"] = json!(note.cut_off);
    let stored = store_event_for(
        &env.message_env(),
        &task.task.coordinator,
        Some(session),
        task.unit.as_deref(),
        &format!("{RESUMED_EVENT}:{id}:{}", note.held_at),
        RESUMED_EVENT,
        &format!("your task goes on: {}", cause.replace('_', " ")),
        &with_note(body),
    );
    let pointer = match stored {
        Ok((_, pointer)) => pointer,
        // Stored just before the last process ended, with other facts of its pull requests.
        Err(refused) if refused.code == "request_mismatch" => None,
        Err(refused) => return Err(refused),
    };
    let told = Told {
        seq: last.map_or(0, |(seq, _)| seq),
        report: task.reported_at.filter(|_| still.is_some()),
    };
    if cause == MoveCause::PartMerged.as_str() {
        env.queue.part_told(id).map_err(internal)?;
    }
    env.queue
        .resume_told(id, note.held_at, told)
        .map_err(internal)?;
    // One that a crash left untold before the hold.
    let earlier = match tell_conflict(env, board, task) {
        Err(refused) if refused.code == "request_mismatch" => None,
        earlier => earlier?,
    };
    Ok(pointer.or(earlier))
}

/// `body` as text, its `note` cut where the whole is too long for a message: cutting the text would
/// leave no JSON.
fn with_note(mut body: Value) -> String {
    loop {
        let text = body.to_string();
        let over = text.len().saturating_sub(MAX_BODY_BYTES);
        let note = match body["note"].as_str() {
            Some(note) if over > 0 => note,
            _ => return text,
        };
        let kept = clipped(note, note.len().saturating_sub(over + 3));
        body["note"] = if kept.is_empty() {
            Value::Null
        } else {
            json!(format!("{}…", kept.trim_end_matches('…')))
        };
    }
}

/// The unit of `task` and its session; none for a unit without one.
fn worker_of(
    env: &QueueEnv<'_>,
    task: &StoredTask,
) -> Result<Option<(String, String)>, CoordinatorCallError> {
    let Some(unit) = task.unit.as_deref() else {
        return Ok(None);
    };
    let units = env.units.units().map_err(internal)?;
    Ok(units
        .into_iter()
        .find(|u| u.record.id.as_str() == unit)
        .and_then(|u| Some((unit.to_owned(), u.session_id?))))
}

/// The unit and session of the worker that feedback on `task` goes to (#3178): refused for one that
/// is on hold, ended or has no worker.
pub(super) fn feedback_worker(
    env: &QueueEnv<'_>,
    task: &str,
) -> Result<(String, String, String), CoordinatorCallError> {
    let units = env.units.units().map_err(internal)?;
    let board = env.queue.board(&units).map_err(internal)?;
    let found = board
        .task(task)
        .ok_or_else(|| refusal("not_found", "no such task"))?;
    if found.on_hold() {
        return Err(refusal("on_hold", "the task is on hold: resume it first"));
    }
    let worker = if found.is_open() {
        worker_of(env, found)?
    } else {
        None
    };
    let (unit, session) =
        worker.ok_or_else(|| refusal("no_worker", "the task has no worker to tell"))?;
    Ok((found.task.coordinator.clone(), unit, session))
}

/// The `feedback` event (#3178): the user's words about the changes, for the worker of `task`. A
/// parked worker is resumed for it.
pub(super) fn tell_feedback(
    env: &QueueEnv<'_>,
    task: &str,
    by: &str,
    text: &str,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let (coordinator, unit, session) = feedback_worker(env, task)?;
    let (_, pointer) = store_event_for(
        &env.message_env(),
        &coordinator,
        Some(&session),
        Some(&unit),
        &uuid::Uuid::new_v4().to_string(),
        FEEDBACK_EVENT,
        &format!("feedback on your changes from {by}"),
        text,
    )?;
    Ok(pointer)
}

/// Whether the coordinator was told that the worker of `task` is lost, when its mark was set.
fn told_lost(env: &QueueEnv<'_>, task: &StoredTask) -> Result<bool, CoordinatorCallError> {
    let Some(unit) = &task.unit else {
        return Ok(false);
    };
    let key = super::worker_pods::lost_key(unit);
    let messages = env.messages.list(&task.task.coordinator);
    let messages = messages.map_err(internal)?;
    Ok(messages.iter().any(|(m, _)| m.message.request_id == key))
}

/// What a new mark tells: the user is asked about the failed checks, the coordinator hears of the
/// rest (`item_blocked`), once per mark. A question of the worker is in its inbox already.
fn tell_mark(
    env: &QueueEnv<'_>,
    board: &Loaded,
    task: &StoredTask,
    cause: BlockCause,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let next = match cause {
        BlockCause::BounceLimit => return ask_about_bounces(env, task),
        // The last two are told with the change that sets them, as `worker_unreachable` (#2915) and
        // `worker_waiting_for_room` (#2996).
        BlockCause::Question
        | BlockCause::ProjectUnselected
        | BlockCause::ProjectRemoved
        | BlockCause::Unreachable
        | BlockCause::WaitingForRoom => return Ok(None),
        BlockCause::WorkspaceLost if told_lost(env, task)? => return Ok(None),
        BlockCause::Dependency => {
            "the task it comes after ended without being done: change or clear the edge with \
             set_task_after, or cancel it"
        }
        BlockCause::WorkspaceLost => {
            "its workspace is gone: close its unit with close_unit, which ends the task, and \
             enqueue the rest of its work again"
        }
        BlockCause::WorkerFailed | BlockCause::WorkerStopped => {
            "its worker does not go on: tell the user, who can start its session again, or close its \
             unit with close_unit, which ends the task, and enqueue the rest of its work again"
        }
        BlockCause::PrClosed => {
            "its pull request was closed unmerged: have it opened again, or name another one of the \
             same repository with watch_pr and `task`, or close the unit"
        }
        BlockCause::GoAhead => {
            "tell the user: the question is on this coordinator's page in the Micold client, under \
             Needs you; only the user answers it, you cannot"
        }
    };
    let after = task.task.after.as_deref().and_then(|a| board.task(a));
    // A worker that did not come back on its files says why (#2968 FR-009).
    let gave_up = |row: &&WorkerRecord| {
        row.gave_up() && Some(&row.unit) == task.unit.as_ref() && cause == BlockCause::WorkerFailed
    };
    let why = board.workers.iter().find(gave_up).map(cause_text);
    let body = json!({
        "task": task_value(task, board),
        "cause": cause.as_str(),
        "why": why,
        "after": task.task.after,
        "after_state": after.map(StoredTask::phase_text),
        "next": next,
    });
    let since = board.blocked_since(&task.task.id, cause);
    // Within one second another edge may block it again.
    let what = task.task.after.as_deref();
    let what = what.filter(|_| cause == BlockCause::Dependency);
    store_event(
        &env.message_env(),
        &task.task.coordinator,
        &format!(
            "{ITEM_BLOCKED_EVENT}:{}:{}:{}:{since}",
            task.task.id,
            cause.as_str(),
            what.unwrap_or_default()
        ),
        ITEM_BLOCKED_EVENT,
        &format!("item blocked: {}", task.task.title),
        &body.to_string(),
    )
}

/// A mark of a worker that does not go on, which went as the worker runs again.
pub(super) struct Unmarked {
    pub(super) task: String,
    pub(super) cause: BlockCause,
    /// Since when it held, Unix seconds.
    pub(super) since: i64,
}

/// Tells the coordinator, once per mark, that the worker of `mark` runs again (#3095).
pub(super) fn tell_unblocked(
    env: &QueueEnv<'_>,
    board: &Loaded,
    mark: &Unmarked,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let Some(task) = board.task(&mark.task) else {
        return Ok(None);
    };
    let left = task.blocks();
    let still_blocked: Vec<&str> = left.iter().map(|cause| cause.as_str()).collect();
    let body = json!({
        "task": task_value(task, board),
        "cause": mark.cause.as_str(),
        "still_blocked": still_blocked,
        "next": "its worker runs again: there is nothing to do, and do not close its unit",
    });
    store_event(
        &env.message_env(),
        &task.task.coordinator,
        &format!(
            "{ITEM_UNBLOCKED_EVENT}:{}:{}:{}",
            mark.task,
            mark.cause.as_str(),
            mark.since
        ),
        ITEM_UNBLOCKED_EVENT,
        &format!("item unblocked: {}", task.task.title),
        &body.to_string(),
    )
}

/// Asks the user, once per time the limit is reached, whether the worker goes on after checks that
/// failed as often as the project allows (FR-035). The answer reaches the worker.
fn ask_about_bounces(
    env: &QueueEnv<'_>,
    task: &StoredTask,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let entered = env.queue.entered(Phase::Implement).map_err(internal)?;
    let last = entered.iter().rev().find(|(_, id, _)| *id == task.task.id);
    let (Some((seq, _, _)), Some((unit, session))) = (last, worker_of(env, task)?) else {
        return Ok(None);
    };
    let mut body = format!("Task {}\n", task.task.id);
    for failure in &task.failure_log {
        let checks: Vec<String> = failure
            .checks
            .iter()
            .map(|c| match &c.url {
                Some(url) => format!("{} ({url})", c.name),
                None => c.name.clone(),
            })
            .collect();
        let checks = if checks.is_empty() {
            "see the pull request".to_owned()
        } else {
            checks.join(", ")
        };
        body.push_str(&format!(
            "\n{} at {}: {checks}",
            failure.pr,
            failure.head.get(..7).unwrap_or(&failure.head)
        ));
    }
    ask_bounces(
        &env.message_env(),
        &task.task.coordinator,
        &session,
        &unit,
        &bounce_request(&task.task.id, *seq),
        &format!(
            "Checks failed {} times: should the worker go on with \"{}\"?",
            task.bounces, task.task.title
        ),
        &body,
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

/// The item waits longer in REVIEW/SHIP than its project allows, once per stay (FR-046).
fn tell_overdue(
    env: &QueueEnv<'_>,
    board: &Loaded,
    task: &StoredTask,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let id = &task.task.id;
    let at = task.review_reminded_at.unwrap_or(0);
    let on_github = matches!(board.gate(id), Gate::GithubReview | Gate::GithubRule);
    let body = json!({
        "task": id,
        "title": task.task.title,
        "project": task.task.project,
        "seconds": task.review.seconds(env.now),
        "waits_for": if on_github { "github" } else { "decision" },
        "next": if on_github {
            "tell the user: the pull request waits for a review or another rule on GitHub"
        } else {
            "tell the user: the owner has to decide about it in Micold"
        },
    });
    store_event(
        &env.message_env(),
        &task.task.coordinator,
        &format!("{REVIEW_WAITING_EVENT}:{id}:{at}"),
        REVIEW_WAITING_EVENT,
        &format!("waits for a review: {}", task.task.title),
        &body.to_string(),
    )
}

/// A pull request of the item was merged by something else than the runtime (FR-047).
fn tell_unapproved(
    env: &QueueEnv<'_>,
    board: &Loaded,
    task: &StoredTask,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let id = &task.task.id;
    let merged = board.pulls(id);
    let merged = merged.iter().filter(|p| p.state == PrState::Merged);
    let body = json!({
        "task": id,
        "title": task.task.title,
        "prs": merged.map(PrFacts::key).collect::<Vec<_>>(),
        "next": "it was merged on GitHub without the owner's approval in Micold: tell the user",
    });
    store_event(
        &env.message_env(),
        &task.task.coordinator,
        &format!("{UNAPPROVED_EVENT}:{id}"),
        UNAPPROVED_EVENT,
        &format!("merged without approval: {}", task.task.title),
        &body.to_string(),
    )
}

/// The decision `id` is over: carried out, or void (`item_decided`). The runtime's own is told only
/// when it merged something.
fn tell_decided(
    env: &QueueEnv<'_>,
    board: &Loaded,
    id: &str,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let Some(d) = board.all_decisions().iter().find(|d| d.decision.id == id) else {
        return Ok(None);
    };
    let merged = |h: &&DecidedPr| h.result == Some(PrResult::Merged);
    let any_merged = d.decision.heads.iter().any(|h| merged(&h));
    let (Some(task), true) = (
        board.task(&d.task),
        any_merged || d.decision.kind != DecisionKind::Auto,
    ) else {
        return Ok(None);
    };
    let outcome = match d.void {
        Some((_, cause)) => format!("void: {}", cause.as_str()),
        None if d.decision.kind.merges() => "merged".to_owned(),
        None => "done".to_owned(),
    };
    let key = |h: &DecidedPr| format!("{}#{}", h.repository, h.number);
    let body = json!({
        "task": d.task,
        "title": task.task.title,
        "decision": d.decision.kind.as_str(),
        "note": d.note,
        "outcome": outcome,
        "merged": d.decision.heads.iter().filter(merged).map(key).collect::<Vec<_>>(),
        "phase": task.phase_text(),
    });
    store_event(
        &env.message_env(),
        &task.task.coordinator,
        &format!("{ITEM_DECIDED_EVENT}:{id}"),
        ITEM_DECIDED_EVENT,
        &format!("decided: {}: {}", d.decision.kind.as_str(), task.task.title),
        &with_note(body),
    )
}

/// The question `request` to the user about failed checks closed without an answer: the item went on
/// by itself, or is over (BUG-2936). The coordinator told the user to answer it.
fn tell_question_closed(
    env: &QueueEnv<'_>,
    board: &Loaded,
    request: &str,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let of = |t: &&StoredTask| request.starts_with(&bounce_requests(&t.task.id));
    let Some(task) = board.tasks.iter().find(of) else {
        return Ok(None);
    };
    let body = json!({
        "task": task.task.id,
        "title": task.task.title,
        "request_id": request,
        "next": "the question to the user about its failed checks closed without an answer, because \
                 its checks are green now or the task is over (list_queue says which): tell the \
                 user that nothing waits for them there",
    });
    store_event(
        &env.message_env(),
        &task.task.coordinator,
        &format!("{QUESTION_CLOSED_EVENT}:{request}"),
        QUESTION_CLOSED_EVENT,
        &format!("question closed, no answer needed: {}", task.task.title),
        &body.to_string(),
    )
}

/// Tells the worker that its item is in IMPLEMENT. A unit without a session is not told.
fn tell_phase_open(
    env: &QueueEnv<'_>,
    task: &StoredTask,
    seq: i64,
) -> Result<Option<Pointer>, CoordinatorCallError> {
    let Some((unit, session)) = worker_of(env, task)? else {
        return Ok(None);
    };
    let (_, pointer) = store_event_for(
        &env.message_env(),
        &task.task.coordinator,
        Some(&session),
        Some(&unit),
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
pub(crate) fn tell_again(env: &QueueEnv<'_>) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let units = env.units.units().map_err(internal)?;
    let board = env.queue.board(&units).map_err(internal)?;
    let mut pointers = Vec::new();
    // What a task on hold has is told once it goes on.
    for task in board.tasks.iter().filter(|t| !t.on_hold()) {
        for cause in task.blocks() {
            pointers.extend(told(env, tell_mark(env, &board, task, cause)));
        }
        if task.no_checks_told.is_some() {
            pointers.extend(told(env, tell_no_checks(env, task)));
        }
        if task.is_open() && task.review_reminded_at.is_some() {
            pointers.extend(told(env, tell_overdue(env, &board, task)));
        }
    }
    // What was over long ago was told long ago.
    let lately = |at: i64| at >= env.now - RETELL_SECS;
    for task in &board.tasks {
        if task.merged_without_approval && lately(task.updated_at) {
            pointers.extend(told(env, tell_unapproved(env, &board, task)));
        }
    }
    for d in board.all_decisions() {
        let over = d.void.map(|(at, _)| at).or(d.finished_at);
        if over.is_some_and(lately) {
            pointers.extend(told(env, tell_decided(env, &board, &d.decision.id)));
        }
    }
    let closed = env.queue.bounce_questions_closed(env.now - RETELL_SECS);
    for request in closed.map_err(internal)? {
        pointers.extend(told(env, tell_question_closed(env, &board, &request)));
    }
    pointers.extend(tell_entered(env, &board, None));
    let at_work = |t: &&StoredTask| t.place_in(Phase::Implement) && !t.on_hold();
    for task in board.tasks.iter().filter(at_work) {
        // One that was reported since is judged with the read of that report.
        if board.judged(&task.task.id) != Judged::Unread {
            pointers.extend(told(env, tell_conflict(env, &board, task)));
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
    for (seq, change) in &done.moves {
        if matches!(change, Change::Moved { item, to: Phase::Implement, .. } if *item == id) {
            env.outbox.note_at_once(&id, *seq);
        }
    }
    let task = done
        .after
        .task(&id)
        .ok_or_else(|| internal("a planned task is gone"))?;
    let row = task_value(task, &done.after);
    let answer = json!({
        "task": id,
        "phase": row["phase"],
        "waiting": row["waiting"],
        "blocks": row["blocks"],
        "on_hold": row["on_hold"],
        "next": plan_next(task, waiting(task, &done.after).as_ref()),
    });
    Ok((answer, pointers))
}

/// The next step of the worker that recorded the plan of `task`, which waits for `cause` (#2903 FR-006).
fn plan_next(task: &StoredTask, cause: Option<&WaitCause>) -> String {
    if task.place_in(Phase::Implement) {
        return "go on: implement the plan".to_owned();
    }
    if task.on_hold() {
        return "the task is still in PLAN and on hold: end your turn; you are told when it goes on"
            .to_owned();
    }
    let blocks = task.blocks();
    if !blocks.is_empty() {
        let why = blocked_words(blocks);
        return format!("the task is still in PLAN and is blocked: {why}");
    }
    if let Some(WaitCause::Phase {
        phase: Phase::Implement,
        position: Some(position),
    }) = cause
    {
        return format!(
            "the task is still in PLAN: it waits for a place in IMPLEMENT, at position {position}. \
             End your turn; a `phase_open` event in your inbox tells you when to go on"
        );
    }
    format!(
        "the task is still in PLAN: it waits for {}. End your turn; you are told when to go on",
        room_words(cause)
    )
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

/// `report_plan_invalid` (FR-006): the plan of an item in IMPLEMENT does not hold, `reason` says why;
/// it goes back to PLAN when there is room.
pub fn plan_invalid(
    env: &QueueEnv<'_>,
    item: PlanOf<'_>,
    reason: &str,
) -> Result<(Value, Vec<Pointer>), CoordinatorCallError> {
    if reason.trim().is_empty() {
        return Err(refusal("invalid_argument", "reason must not be blank"));
    }
    if reason.len() > MAX_REASON_BYTES {
        return Err(refusal("invalid_argument", "the reason is over 4 KiB"));
    }
    let (dropped, pointers, done) = change(env, &Projects::default(), None, |board| {
        let task = board
            .tasks
            .iter()
            .find(|t| match item {
                PlanOf::Unit(unit) => t.unit.as_deref() == Some(unit),
                PlanOf::Task { coordinator, task } => {
                    t.task.id == task && t.task.coordinator == coordinator
                }
            })
            .cloned()
            .ok_or_else(|| match item {
                PlanOf::Unit(_) => refusal("not_found", "you work on no task of a queue"),
                PlanOf::Task { .. } => refusal("unknown_task", "no such task in your queue"),
            })?;
        if !task.place_in(Phase::Implement) {
            return Err(refusal(
                "wrong_phase",
                format!(
                    "the item is in {}: only a plan in IMPLEMENT goes back to PLAN",
                    phase_label(&task)
                ),
            ));
        }
        board.drop_plan(&task.task.id, reason);
        Ok(task.task.id)
    })?;
    let (id, pointers) = judged(env, dropped, pointers)?;
    let task = done
        .after
        .task(&id)
        .ok_or_else(|| internal("a planned task is gone"))?;
    let next = if task.place_in(Phase::Plan) {
        "the item is in PLAN: its worker records a new plan with record_plan"
    } else {
        "the item waits for room in PLAN; its worker hears of it when it is there"
    };
    Ok((
        json!({ "task": id, "phase": task.phase_text(), "next": next }),
        pointers,
    ))
}

/// Whether failed checks, a review or a conflict already brought back the item `unit` works on: its
/// next report is judged on a fresh read (FR-018).
pub fn returned_before(env: &QueueEnv<'_>, unit: &str) -> Result<bool, CoordinatorCallError> {
    let task = env.queue.of_unit(unit).map_err(internal)?;
    Ok(task.is_some_and(|t| t.is_open() && t.evidence.returned()))
}

/// The refusal of a report that shows only `trouble`, which its worker knows. It ends with `rule`.
fn still_wrong(trouble: &Trouble, rule: &str) -> CoordinatorCallError {
    let at = |pr: &str, t: &PrTrouble| format!("{pr} at {}", t.head.get(..7).unwrap_or(&t.head));
    let failed = trouble.0.iter().filter(|(_, t)| t.checks_key.is_some());
    let failed: Vec<String> = failed
        .map(|(pr, t)| {
            let checks: Vec<&str> = t.checks.iter().map(|c| c.name.as_str()).collect();
            if checks.is_empty() {
                at(pr, t)
            } else {
                format!("{}: {}", at(pr, t), checks.join(", "))
            }
        })
        .collect();
    let conflicts = trouble.0.iter().filter(|(_, t)| t.conflict);
    let conflicts: Vec<String> = conflicts.map(|(pr, t)| at(pr, t)).collect();
    let resolve = resolve_conflict(trouble).map(|how| {
        format!(
            "({}): {how}, push, then call report_pr again",
            conflicts.join("; ")
        )
    });
    let later = "after a push that GitHub does not show yet, report again in a minute";
    if failed.is_empty() {
        let resolve = resolve.unwrap_or_default();
        return refusal(
            NOT_RESOLVED,
            format!("the pull request still conflicts with its base {resolve}; {later}. {rule}"),
        );
    }
    let also = resolve.map_or_else(String::new, |how| {
        format!(". It also conflicts with its base {how}")
    });
    refusal(
        STILL_FAILED,
        format!(
            "the checks that brought the item back still fail ({}): push a fix, or run them again, \
             and report again; {later}{also}. {rule}",
            failed.join("; ")
        ),
    )
}

/// What `report_pr` answers about the item `unit` works on, read after the report was judged: where it
/// is, what holds it and what its worker does now (BUG-2936). The read made for the report may have
/// ended the item; then it is that end. None for a unit without an item.
pub fn report_answer(
    env: &QueueEnv<'_>,
    unit: &str,
) -> Result<Option<Value>, CoordinatorCallError> {
    let units = env.units.units().map_err(internal)?;
    let board = env.queue.board(&units).map_err(internal)?;
    let of_unit = |t: &&StoredTask| t.unit.as_deref() == Some(unit);
    let mine = board.tasks.iter().filter(of_unit);
    // The open one first, else the one that ended last.
    let task = mine.max_by_key(|t| (t.is_open(), t.updated_at));
    Ok(task.map(|task| {
        let row = task_value(task, &board);
        json!({
            "phase": row["phase"],
            "blocks": row["blocks"],
            "waiting": row["waiting"],
            "next": report_next(task, &board),
            "rule": board.fix_rule(task),
        })
    }))
}

/// The open item `unit` works on as its worker reads it (#2903 FR-007): the phase and the wait of
/// `list_queue`. None for a unit without an open item.
pub fn task_state(env: &QueueEnv<'_>, unit: &str) -> Result<Option<Value>, CoordinatorCallError> {
    let units = env.units.units().map_err(internal)?;
    let board = env.queue.board(&units).map_err(internal)?;
    let of_unit = |t: &&StoredTask| t.is_open() && t.unit.as_deref() == Some(unit);
    Ok(board.tasks.iter().find(of_unit).map(|task| {
        let row = task_value(task, &board);
        json!({ "id": row["id"], "phase": row["phase"], "waiting": row["waiting"] })
    }))
}

/// The next step of the worker that reported the pull requests of `task`.
fn report_next(task: &StoredTask, board: &Loaded) -> String {
    if !task.is_open() {
        return format!(
            "the item is over ({}): push nothing more for it. Call report_done if you did not yet, \
             then end your turn",
            task.phase_text()
        );
    }
    let blocks = task.blocks();
    if task.place_in(Phase::Handoff) && blocks.is_empty() {
        return "end your turn: the runtime asks you for the hand-off in your session".to_owned();
    }
    let refused = refused_words(board, &task.task.id);
    if task.place_in(Phase::Implement) && !refused.is_empty() {
        let marks = match blocks.is_empty() {
            true => String::new(),
            false => format!(". The item is blocked too: {}", blocked_words(blocks)),
        };
        return format!(
            "the report is kept, and the item stays in IMPLEMENT: {refused}. It goes to CI by itself once \
             each of these is accepted or closed: run the steps, push, and report it again{marks}"
        );
    }
    if blocks.is_empty() {
        let now = match task.place_in(Phase::Implement) {
            true => "the item goes to CI by itself when its pull request is read and CI has room",
            false => "the runtime watches the pull request",
        };
        return format!(
            "{now}: end your turn; a `returned` event in your inbox says when there is something \
             to do"
        );
    }
    format!("the item is blocked: {}", blocked_words(blocks))
}

/// The refused reports of the task `id` that stand, each with its commit and the steps that miss for it (#3061);
/// empty without one.
pub(super) fn refused_words(board: &Loaded, id: &str) -> String {
    let of = board.refusals(id).into_iter();
    of.map(|(pr, refusal)| refusal_words(pr, refusal))
        .collect::<Vec<_>>()
        .join(". ")
}

/// The same of one of them.
pub(super) fn refusal_words(pr: &PrKey, refusal: &StandingRefusal) -> String {
    let commit = refusal.commit.get(..12).unwrap_or(&refusal.commit);
    let missing = lines(&refusal.missing).into_iter();
    let missing: Vec<String> = missing
        .map(|line| line.trim_start_matches("- ").to_owned())
        .collect();
    format!(
        "{} was not accepted, steps have not passed for its commit {commit}: {}",
        pr_text(pr),
        missing.join("; ")
    )
}

/// What a worker does about each of `blocks`.
fn blocked_words(blocks: BTreeSet<BlockCause>) -> String {
    let why: Vec<&str> = blocks.into_iter().map(blocked_next).collect();
    why.join("; ")
}

/// What a worker that just reported does about the mark `cause`.
fn blocked_next(cause: BlockCause) -> &'static str {
    match cause {
        BlockCause::BounceLimit => {
            "its checks failed as often as the project allows, and the user is asked whether you go \
             on. Green checks of this report move it to CI by themselves, without an answer. End \
             your turn; the answer comes to your inbox"
        }
        BlockCause::Question => {
            "your question to the coordinator is open. End your turn; the answer comes to your inbox"
        }
        BlockCause::Dependency => {
            "the task it comes after ended without being done. The coordinator is told and decides; \
             end your turn"
        }
        BlockCause::PrClosed => {
            "a pull request of it was closed unmerged. Open it again, or report the one that \
             replaces it"
        }
        BlockCause::Unreachable | BlockCause::WaitingForRoom => {
            "you could not be reached for a while. The mark goes by itself now that you are back; \
             end your turn"
        }
        BlockCause::GoAhead => {
            "its checks fail or it conflicts, and the user is asked whether you fix it. End your \
             turn; a `returned` event in your inbox says when to go on"
        }
        BlockCause::WorkerFailed | BlockCause::WorkerStopped | BlockCause::WorkspaceLost => {
            "its worker or its workspace is recorded as lost. The coordinator is told and decides; \
             end your turn"
        }
        BlockCause::ProjectUnselected | BlockCause::ProjectRemoved => {
            "its project is not among the coordinator's projects any more. The user decides; end \
             your turn"
        }
    }
}

/// The pull requests of the item `unit` works on were reported at `at` (Unix milliseconds): it goes
/// to CI when there is room. Refused `checks_still_failed` or `conflict_not_resolved` when what was read
/// since shows nothing new (FR-018).
pub fn reported(
    env: &QueueEnv<'_>,
    unit: &str,
    at: i64,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    reported_with(env, unit, at, &[])
}

/// [`reported`] that also keeps that the steps of the task allowed `accepted` (#3061): the same look judges
/// with them, so a refusal that they end does not hold it.
pub fn reported_with(
    env: &QueueEnv<'_>,
    unit: &str,
    at: i64,
    accepted: &[AcceptedPr],
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let (reported, pointers, _) = change(env, &Projects::default(), None, |board| {
        let mut open = board.tasks.iter().filter(|t| t.is_open());
        let task = open.find(|t| t.unit.as_deref() == Some(unit));
        let task = task.map(|t| (t.task.id.clone(), board.fix_rule(t)));
        task.map_or(Ok(()), |(id, rule)| {
            let reported = board.report(&id, at);
            reported.map_err(|trouble| still_wrong(&trouble, rule))?;
            board.accept(&id, accepted);
            Ok(())
        })
    })?;
    judged(env, reported, pointers).map(|((), pointers)| pointers)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #3060 FR-018: whatever brought the task of a worker by a flow back, the program says how it goes on.
    #[test]
    fn a_worker_by_a_flow_is_sent_to_the_program_and_told_no_step() {
        let causes = [
            "checks_failed",
            STILL_FAILED,
            "changes_requested",
            "conflict",
            NOT_RESOLVED,
            "behind",
            "plan_invalid",
            "planned",
            GOES_ON,
        ];
        for (cause, note) in causes.into_iter().flat_map(|c| [(c, false), (c, true)]) {
            let next = next_step(cause, note, &given(Trouble::default()), true);
            assert!(next.contains("micold-flow"), "{cause}: {next}");
            for step in ["report_pr", "record_plan", "push"] {
                assert!(!next.contains(step), "{cause}: {next}");
            }
            assert_eq!(
                next.contains("note"),
                note && cause == "changes_requested",
                "{cause}: {next}"
            );
        }
    }

    /// #3060 with #3072: one event can tell of failed checks and of a conflict. The program has a step for its
    /// cause, and the worker is told of the other one; of neither when the user did not clear them.
    #[test]
    fn a_worker_by_a_flow_is_told_of_the_trouble_beside_the_cause() {
        let trouble = PrTrouble {
            checks_key: Some("k".into()),
            conflict: true,
            base: Some("main".into()),
            ..PrTrouble::default()
        };
        let trouble = Trouble([("a#1".to_owned(), trouble)].into());
        let cleared = given(trouble.clone());
        let (fix, merge) = ("fix what failed", "merge origin/main into your branch");
        for (cause, fixes, merges) in [
            ("checks_failed", false, true),
            ("conflict", true, true),
            ("changes_requested", true, true),
        ] {
            let next = next_step(cause, false, &cleared, true);
            assert!(next.contains(TELL_THE_FLOW), "{cause}: {next}");
            assert_eq!(
                (next.contains(fix), next.contains(merge)),
                (fixes, merges),
                "{cause}: {next}"
            );
        }
        let held = Given {
            cleared: false,
            ..given(trouble)
        };
        let next = next_step("changes_requested", false, &held, true);
        assert!(next.contains(TELL_THE_FLOW), "{next}");
        assert!(!next.contains(fix) && !next.contains(merge), "{next}");
        assert!(next.contains("Do not fix the failed checks"), "{next}");
    }

    /// #2903 FR-006: a wait in PLAN that is not for a place in IMPLEMENT is named, without a position.
    #[test]
    fn a_plan_that_waits_for_something_else_is_told_for_what() {
        let board = crate::coordination::operations::fixtures::Board::new();
        let (task, _) = board.worker("one", "s1");
        let task = board.coordination.queue.get(&task).unwrap().unwrap();
        let plan = WaitCause::Phase {
            phase: Phase::Plan,
            position: None,
        };
        for (cause, words) in [
            (Some(WaitCause::Machine), "room on its machine"),
            (Some(WaitCause::Dependency), "the task it comes after"),
            (Some(WaitCause::OnHoldDependency), "the task it comes after"),
            (Some(plan), "a place in PLAN"),
            (None, "the room it needs"),
        ] {
            let next = plan_next(&task, cause.as_ref());
            let says = format!("still in PLAN: it waits for {words}. End your turn; you are told");
            assert!(next.contains(&says), "{cause:?}: {next}");
            assert!(!next.contains("position"), "{cause:?}: {next}");
        }
    }
}
