//! A coordinator's task queue (#2778 M5, FR-060..FR-069): the pure rules the queue service runs.
//! No function here picks a task to start: the coordinator decides with `start_task` (FR-062); the
//! position is a priority hint it reads (data-model.md, `queue_tasks`).

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use super::board::StartRefusal;
use super::board::{host_room, start_check, Board, Item, Phase, StartState};

/// The most unfinished tasks a queue holds (FR-060); the next enqueue is `queue_full`.
pub const MAX_UNFINISHED_TASKS: usize = 200;
/// The longest brief, in bytes (FR-067, `too_large`).
pub const MAX_BRIEF_BYTES: usize = 16 * 1024;
/// The longest title, in bytes.
pub const MAX_TITLE_BYTES: usize = 200;

/// A task's state (FR-060).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    /// Waiting for the coordinator's `start_task`.
    Queued,
    /// Its unit runs.
    Running,
    /// Its unit closed with a succeeded `done`.
    Done,
    /// Its unit failed, or closed without a succeeded `done`.
    Failed,
    /// Cancelled by the user or the coordinator, or by the coordinator's removal.
    Cancelled,
    /// Cannot start until its cause is gone ([`BlockedCause`]).
    Blocked,
}

impl TaskState {
    /// The stored text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Blocked => "blocked",
        }
    }

    /// The state `text` names.
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "queued" => Self::Queued,
            "running" => Self::Running,
            "done" => Self::Done,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            "blocked" => Self::Blocked,
            _ => return None,
        })
    }

    /// `done`, `failed` or `cancelled`: the task never changes again.
    pub fn is_finished(self) -> bool {
        matches!(self, Self::Done | Self::Failed | Self::Cancelled)
    }
}

/// Why a task is `blocked` (FR-061, FR-062).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BlockedCause {
    /// The task it waits for ended `failed` or `cancelled`.
    Dependency,
    /// Its project left the coordinator's selection.
    ProjectUnselected,
    /// Its project left the registry.
    ProjectRemoved,
}

impl BlockedCause {
    /// The stored text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dependency => "dependency",
            Self::ProjectUnselected => "project_unselected",
            Self::ProjectRemoved => "project_removed",
        }
    }

    /// The cause `text` names.
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "dependency" => Self::Dependency,
            "project_unselected" => Self::ProjectUnselected,
            "project_removed" => Self::ProjectRemoved,
            _ => return None,
        })
    }
}

/// One task as the rules read it (no brief: no rule reads it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    /// Its id.
    pub id: String,
    /// The coordinator whose queue it is in.
    pub coordinator: String,
    /// The project's registry identity.
    pub project: String,
    /// Its title.
    pub title: String,
    /// Its state.
    pub state: TaskState,
    /// Why it is `blocked`.
    pub cause: Option<BlockedCause>,
    /// The task it waits for.
    pub after: Option<String>,
    /// Its place in the queue (the priority hint).
    pub position: u32,
    /// +1 at every state or cause change.
    pub version: u64,
}

/// The refusal of a task in a state an edit does not apply to (`set_task_after`, cancel).
pub fn state_refusal(state: TaskState) -> Option<StartRefusal> {
    match state {
        TaskState::Running => Some(StartRefusal::TaskRunning),
        s if s.is_finished() => Some(StartRefusal::TaskFinished),
        _ => None,
    }
}

/// Why an `after` edge is refused (FR-061).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeRefusal {
    /// The task it names is missing or in another queue.
    UnknownTask,
    /// The edge would close a cycle.
    DependencyCycle,
}

impl EdgeRefusal {
    /// The typed refusal code.
    pub fn code(self) -> &'static str {
        match self {
            Self::UnknownTask => "unknown_task",
            Self::DependencyCycle => "dependency_cycle",
        }
    }
}

/// Whether `task` (in `tasks`, one queue; absent for a task not yet enqueued) may wait for `after`.
pub fn edge_check(tasks: &[Task], task: Option<&str>, after: &str) -> Result<(), EdgeRefusal> {
    if !tasks.iter().any(|t| t.id == after) {
        return Err(EdgeRefusal::UnknownTask);
    }
    let Some(task) = task else {
        return Ok(());
    };
    let mut cursor = Some(after);
    let mut steps = 0;
    while let Some(id) = cursor {
        if id == task || steps > tasks.len() {
            return Err(EdgeRefusal::DependencyCycle);
        }
        steps += 1;
        cursor = tasks
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| t.after.as_deref());
    }
    Ok(())
}

/// Why an enqueue is refused (FR-067).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnqueueRefusal {
    /// The project is outside the selection.
    ProjectNotAssigned(String),
    /// The brief is blank.
    EmptyBrief,
    /// The brief or title is too long.
    TooLarge,
    /// The queue holds [`MAX_UNFINISHED_TASKS`] unfinished tasks.
    QueueFull,
    /// The `after` edge is refused.
    Edge(EdgeRefusal),
}

impl EnqueueRefusal {
    /// The typed refusal code.
    pub fn code(&self) -> &'static str {
        match self {
            Self::ProjectNotAssigned(_) => "project_not_assigned",
            Self::EmptyBrief => "empty_brief",
            Self::TooLarge => "too_large",
            Self::QueueFull => "queue_full",
            Self::Edge(e) => e.code(),
        }
    }
}

/// What an enqueue carries.
#[derive(Debug, Clone, Copy)]
pub struct Enqueue<'a> {
    /// The project's registry identity.
    pub project: &'a str,
    /// The title.
    pub title: &'a str,
    /// The worker's first prompt.
    pub brief: &'a str,
    /// The task it waits for.
    pub after: Option<&'a str>,
}

/// Whether `new` may join `tasks` (the queue) under `selection` (FR-060, FR-061, FR-067).
pub fn enqueue_check(
    new: Enqueue<'_>,
    tasks: &[Task],
    selection: &[String],
) -> Result<(), EnqueueRefusal> {
    if !selection.iter().any(|p| p == new.project) {
        return Err(EnqueueRefusal::ProjectNotAssigned(new.project.to_owned()));
    }
    if new.brief.trim().is_empty() {
        return Err(EnqueueRefusal::EmptyBrief);
    }
    if new.brief.len() > MAX_BRIEF_BYTES || new.title.len() > MAX_TITLE_BYTES {
        return Err(EnqueueRefusal::TooLarge);
    }
    if tasks.iter().filter(|t| !t.state.is_finished()).count() >= MAX_UNFINISHED_TASKS {
        return Err(EnqueueRefusal::QueueFull);
    }
    if let Some(after) = new.after {
        edge_check(tasks, None, after).map_err(EnqueueRefusal::Edge)?;
    }
    Ok(())
}

/// A startable task as a `capacity_free` event and `list_queue` name it (no daemon, no brief).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskSummary {
    /// Its id.
    pub id: String,
    /// Its title.
    pub title: String,
    /// The project's registry identity.
    pub project: String,
    /// The phase it would enter.
    pub target: Phase,
}

/// The tasks of each `running` coordinator it could start now (#2814 FR-016), in queue order, each
/// with the phase it would enter: those [`start_check`] admits on `board`. The board does not know
/// a selection that was not read yet; such a task is refused at its start. A task that runs first is
/// not named: the runtime starts it (#2956). Coordinators with none are left out.
pub fn capacity_free_for(
    running_coordinators: &[String],
    board: &Board,
    tasks: &[(&Task, bool)],
) -> Vec<(String, Vec<TaskSummary>)> {
    running_coordinators
        .iter()
        .filter_map(|c| {
            let mut startable: Vec<(u32, TaskSummary)> = tasks
                .iter()
                .filter(|(t, _)| &t.coordinator == c && !runs_first(board, &t.id))
                .filter_map(|(t, fast_path)| {
                    let target = start_phase(*fast_path);
                    let selection = std::slice::from_ref(&t.project);
                    let target = start_check(board, c, &t.id, selection, target).ok()?;
                    let summary = TaskSummary {
                        id: t.id.clone(),
                        title: t.title.clone(),
                        project: t.project.clone(),
                        target,
                    };
                    Some((t.position, summary))
                })
                .collect();
            startable.sort_by_key(|(position, _)| *position);
            let list: Vec<TaskSummary> = startable.into_iter().map(|(_, t)| t).collect();
            (!list.is_empty()).then(|| (c.clone(), list))
        })
        .collect()
}

/// A task as the [`look`] at what can be started reads it (#2915 research R7).
#[derive(Debug, Clone, Copy)]
pub struct Looked<'a> {
    /// The task.
    pub task: &'a Task,
    /// Whether it skips PLAN.
    pub fast_path: bool,
    /// Whether its last start failed: only its coordinator starts it again.
    pub failed: bool,
    /// Whether [`auto_start_target`] says that it starts by itself (#2910): nobody has to be told.
    pub auto: bool,
    /// Whether its coordinator was told that it can be started, and it could be since.
    pub told: bool,
}

/// What a [`look`] came to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Announced {
    /// Told tasks that cannot be started now, and those of a withdrawn offer: they are told again
    /// once they can.
    pub forgotten: Vec<String>,
    /// The coordinators to tell, each with every task that it can start now.
    pub told: Vec<(String, Vec<TaskSummary>)>,
    /// Tasks of a list that an offer [`covered`]: nothing is sent, and they count as told.
    pub covered: Vec<String>,
    /// What becomes of the offers.
    pub offers: Judged,
}

/// Whether a worker gets room, as far as a look can tell (#3230 research R10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Room {
    /// It does.
    Free,
    /// It does not, and that is known.
    Full,
    /// Nobody can say: nothing was read, or what was read cannot be trusted yet.
    Unknown,
}

/// Whether a task can be started, the room for its worker aside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Startable {
    /// [`start_check`] admits it.
    Yes,
    /// Only room is missing: a full phase, or room kept for a first task.
    NoRoom,
    /// It cannot, for another reason: nothing that frees room would change that.
    Not,
}

/// Whether `t` is one that its coordinator can be offered.
pub fn startable(board: &Board, t: &Looked<'_>) -> Startable {
    let task = t.task;
    if t.failed || t.auto || runs_first(board, &task.id) {
        return Startable::Not;
    }
    let selection = std::slice::from_ref(&task.project);
    let target = start_phase(t.fast_path);
    match start_check(board, &task.coordinator, &task.id, selection, target) {
        Ok(_) => Startable::Yes,
        Err(StartRefusal::NoCapacity { .. } | StartRefusal::KeptForFirst { .. }) => {
            Startable::NoRoom
        }
        Err(_) => Startable::Not,
    }
}

/// One task of a `capacity_free` that still counts (#3230 research R9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferRow {
    /// The message that offered it.
    pub message: String,
    /// Whose offer it is.
    pub coordinator: String,
    /// The task.
    pub task: String,
    /// The phase it would enter.
    pub phase: Phase,
    /// Whether the last look before the acknowledgement knew that the offer could be started.
    pub held: bool,
    /// Whether the message is acknowledged.
    pub acked: bool,
    /// Whether the message is withdrawn.
    pub withdrawn: bool,
}

/// A `capacity_free` that is neither acknowledged nor withdrawn, with the tasks in its body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenOffer {
    /// The message.
    pub message: String,
    /// Whose it is.
    pub coordinator: String,
    /// The ids of the tasks it names.
    pub tasks: Vec<String>,
}

/// What a look finds out about the offers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Judged {
    /// Open offers of which nothing can be started: withdrawn.
    pub withdrawn: Vec<String>,
    /// The rows, as (message, task), that go: the task cannot be started for another reason than
    /// room, or would enter another phase now.
    pub spent: Vec<(String, String)>,
    /// The open offers whose `held` changes, with its new value.
    pub held: Vec<(String, bool)>,
}

/// Judges the offers by the tasks as they are now (#3230 research R9, R10). `open` are judged by
/// the tasks in their body, as their rows may be gone. `room`: whether a worker for this task gets
/// room.
pub fn judge(
    board: &Board,
    tasks: &[Looked<'_>],
    open: &[OpenOffer],
    rows: &[OfferRow],
    room: &dyn Fn(&Task) -> Room,
) -> Judged {
    let find = |id: &str| tasks.iter().find(|t| t.task.id == id);
    let mut judged = Judged {
        spent: rows
            .iter()
            .filter(|row| {
                find(&row.task).is_none_or(|t| {
                    start_phase(t.fast_path) != row.phase || startable(board, t) == Startable::Not
                })
            })
            .map(|row| (row.message.clone(), row.task.clone()))
            .collect(),
        ..Judged::default()
    };
    for offer in open {
        let rooms: Vec<Room> = offer
            .tasks
            .iter()
            .filter_map(|id| find(id))
            .filter(|t| startable(board, t) == Startable::Yes)
            .map(|t| room(t.task))
            .collect();
        if rooms.iter().all(|r| *r == Room::Full) {
            judged.withdrawn.push(offer.message.clone());
            continue;
        }
        let held = rooms.contains(&Room::Free);
        if rows
            .iter()
            .any(|row| row.message == offer.message && row.held != held)
        {
            judged.held.push((offer.message.clone(), held));
        }
    }
    judged
}

/// Whether one offer of `coordinator` already named every task of `list` with its phase, and was
/// acknowledged while it could be started (#3230 FR-015). Two offers do not cover one list together.
pub fn covered(rows: &[OfferRow], coordinator: &str, list: &[TaskSummary]) -> bool {
    let counts =
        |row: &&OfferRow| row.coordinator == coordinator && row.held && row.acked && !row.withdrawn;
    rows.iter().filter(counts).any(|offer| {
        list.iter().all(|task| {
            rows.iter().filter(counts).any(|row| {
                row.message == offer.message && row.task == task.id && row.phase == task.target
            })
        })
    })
}

/// The look at what can be started where every worker gets a pod of its own (#2915 research R7,
/// FR-014): it compares states, so nothing that made room has to say so. `room` is whether a worker
/// gets a place now; nothing is told unless it is [`Room::Free`]. `open` and `rows` are the offers
/// that still count (#3230): an open one that is not withdrawn holds back the next.
pub fn look(
    running_coordinators: &[String],
    board: &Board,
    tasks: &[Looked<'_>],
    room: Room,
    open: &[OpenOffer],
    rows: &[OfferRow],
) -> Announced {
    let offers = judge(board, tasks, open, rows, &|_| room);
    let is_withdrawn = |offer: &OpenOffer| offers.withdrawn.contains(&offer.message);
    let withdrawn_tasks: BTreeSet<&str> = open
        .iter()
        .filter(|o| is_withdrawn(o))
        .flat_map(|o| o.tasks.iter().map(String::as_str))
        .collect();
    let unread: BTreeSet<&str> = open
        .iter()
        .filter(|o| !is_withdrawn(o))
        .map(|o| o.coordinator.as_str())
        .collect();
    let rows: Vec<OfferRow> = rows
        .iter()
        .filter(|row| {
            !offers
                .spent
                .iter()
                .any(|(m, t)| *m == row.message && *t == row.task)
        })
        .cloned()
        .collect();

    let could: Vec<(&Task, bool)> = tasks
        .iter()
        .filter(|t| room == Room::Free && !t.failed && !t.auto)
        .map(|t| (t.task, t.fast_path))
        .collect();
    let mut told_now = capacity_free_for(running_coordinators, board, &could);
    let told: BTreeSet<&str> = tasks
        .iter()
        .filter(|t| t.told)
        .map(|t| t.task.id.as_str())
        .collect();
    // What can be started as far as known: with unknown room, a full phase says nothing.
    let stays: BTreeSet<&str> = tasks
        .iter()
        .filter(|t| match (room, startable(board, t)) {
            (Room::Full, _) | (_, Startable::Not) => false,
            (Room::Free, found) => found == Startable::Yes,
            (Room::Unknown, _) => true,
        })
        .map(|t| t.task.id.as_str())
        .collect();
    let forgotten = told
        .iter()
        .filter(|id| !stays.contains(**id))
        .chain(withdrawn_tasks.iter().filter(|id| told.contains(**id)))
        .map(|id| (*id).to_owned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    told_now.retain(|(coordinator, list)| {
        !unread.contains(coordinator.as_str())
            && list
                .iter()
                .any(|t| !told.contains(t.id.as_str()) || withdrawn_tasks.contains(t.id.as_str()))
    });
    let (repeated, told_now): (Vec<_>, Vec<_>) = told_now
        .into_iter()
        .partition(|(coordinator, list)| covered(&rows, coordinator, list));
    Announced {
        forgotten,
        told: told_now,
        covered: repeated
            .into_iter()
            .flat_map(|(_, list)| list.into_iter().map(|t| t.id))
            .collect(),
        offers,
    }
}

/// A queued task the auto-start selector may pick (#2910), with what only the daemon knows.
#[derive(Debug, Clone, Copy)]
pub struct Candidate<'a> {
    /// The task.
    pub task: &'a Task,
    /// Whether it skips PLAN (the fast-path label).
    pub fast_path: bool,
    /// When it was enqueued, Unix seconds: breaks ties of position.
    pub created_at: i64,
    /// Whether an earlier auto-start failed and the coordinator has not acted since: auto-start
    /// passes over it.
    pub passed_over: bool,
    /// Whether its coordinator's tasks start by themselves in its project (#3247).
    pub auto_start: bool,
    /// The most items of the project waiting in PLAN for IMPLEMENT below which it starts by itself
    /// (#3247).
    pub max_waiting_in_plan: u32,
}

/// The task auto-start picks (#2910).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoStart {
    /// The coordinator whose queue holds it.
    pub coordinator: String,
    /// The task.
    pub task: String,
    /// Its project.
    pub project: String,
    /// The phase it enters.
    pub target: Phase,
}

/// Items of `project` with a slot in PLAN that are ready for IMPLEMENT and wait for a place there.
pub fn waiting_in_plan(board: &Board, project: &str) -> u32 {
    let waiting = board
        .items
        .iter()
        .filter(|i| i.project == project)
        .filter_map(Item::open)
        .filter(|o| o.phase == Phase::Plan && o.holds_slot())
        .filter(|o| o.want.is_some_and(|w| w.to == Phase::Implement))
        .count();
    u32::try_from(waiting).unwrap_or(u32::MAX)
}

/// The phase that `c` enters when auto-start starts it, or `None` when it does not: its project has
/// `auto_start`, its coordinator is one of `running_coordinators`, it is not passed over, does not run first (then
/// [`first_start_pick`] takes it), [`start_check`]
/// admits it, and fewer than `max_waiting_in_plan` items of the project wait in PLAN for IMPLEMENT
/// (a fast-path task skips that count).
pub fn auto_start_target(
    running_coordinators: &[String],
    board: &Board,
    c: &Candidate<'_>,
) -> Option<Phase> {
    let t = c.task;
    let rules = board.limits.get(&t.project).cloned().unwrap_or_default();
    if c.passed_over
        || runs_first(board, &t.id)
        || !rules.auto_start
        || !running_coordinators.contains(&t.coordinator)
    {
        return None;
    }
    if !c.fast_path && waiting_in_plan(board, &t.project) >= rules.max_waiting_in_plan {
        return None;
    }
    let selection = std::slice::from_ref(&t.project);
    start_check(
        board,
        &t.coordinator,
        &t.id,
        selection,
        start_phase(c.fast_path),
    )
    .ok()
}

/// The one task auto-start starts next: the first by `(position, created_at)` among the queued
/// tasks that have an [`auto_start_target`]. `None` when nothing may start.
pub fn auto_start_pick(
    running_coordinators: &[String],
    board: &Board,
    candidates: &[Candidate<'_>],
) -> Option<AutoStart> {
    candidates
        .iter()
        .filter_map(|c| {
            let target = auto_start_target(running_coordinators, board, c)?;
            Some(((c.task.position, c.created_at), c.task, target))
        })
        .min_by_key(|(key, _, _)| *key)
        .map(|(_, t, target)| AutoStart {
            coordinator: t.coordinator.clone(),
            task: t.id.clone(),
            project: t.project.clone(),
            target,
        })
}

fn runs_first(board: &Board, task: &str) -> bool {
    board.item(task).is_some_and(|i| i.first.is_some())
}

/// The first task the runtime starts next (#2956 FR-016): the one marked last of those in TODO that
/// [`start_check`] admits and that have host room, whose coordinator is one of `running_coordinators`,
/// whose last start did not fail and for which no try is pending. Neither auto-start nor `max_waiting_in_plan` is asked.
pub fn first_start_pick(running_coordinators: &[String], board: &Board) -> Option<AutoStart> {
    let marked = board.items.iter().filter_map(|i| Some((i.first?.order, i)));
    marked
        .filter(|(_, i)| i.start == StartState::Ready)
        .filter(|(_, i)| running_coordinators.contains(&i.coordinator))
        .filter(|(_, i)| host_room(board, i))
        .filter_map(|(order, i)| {
            let selection = std::slice::from_ref(&i.project);
            let target = start_phase(i.fast_path);
            let target = start_check(board, &i.coordinator, &i.id, selection, target).ok()?;
            let start = AutoStart {
                coordinator: i.coordinator.clone(),
                task: i.id.clone(),
                project: i.project.clone(),
                target,
            };
            Some((order, start))
        })
        .max_by_key(|(order, _)| *order)
        .map(|(_, start)| start)
}

/// The phase a task starts in: a fast-path one skips PLAN (FR-024).
pub fn start_phase(fast_path: bool) -> Phase {
    if fast_path {
        Phase::Implement
    } else {
        Phase::Plan
    }
}

/// The new positions after moving `task` to `position` (0-based; past the end means last) among
/// the unfinished tasks of one queue (FR-065): `(id, position)` for each task whose place changed.
pub fn reorder(tasks: &[Task], task: &str, position: usize) -> Option<Vec<(String, u32)>> {
    let mut order: Vec<&Task> = tasks.iter().filter(|t| !t.state.is_finished()).collect();
    order.sort_by_key(|t| t.position);
    let from = order.iter().position(|t| t.id == task)?;
    let moved = order.remove(from);
    let to = position.min(order.len());
    order.insert(to, moved);
    Some(
        order
            .into_iter()
            .enumerate()
            .filter_map(|(i, t)| {
                let i = u32::try_from(i).unwrap_or(u32::MAX);
                (t.position != i).then(|| (t.id.clone(), i))
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::board::{
        BlockCause, FirstMark, ItemState, Limits, MoveCause, Open, Slot, Want,
    };

    fn task(id: &str, state: TaskState) -> Task {
        Task {
            id: id.to_owned(),
            coordinator: "c1".to_owned(),
            project: "a".to_owned(),
            title: format!("title {id}"),
            state,
            cause: None,
            after: None,
            position: 0,
            version: 1,
        }
    }

    fn after(mut t: Task, a: &str) -> Task {
        t.after = Some(a.to_owned());
        t
    }

    fn at(mut t: Task, position: u32) -> Task {
        t.position = position;
        t
    }

    fn sel(projects: &[&str]) -> Vec<String> {
        projects.iter().map(|p| (*p).to_owned()).collect()
    }

    #[test]
    fn capacity_free_for_only_running_coordinators_tasks_with_room_in_queue_order() {
        let mut other = at(task("o", TaskState::Queued), 0);
        other.coordinator = "c2".to_owned();
        let tasks = [
            at(task("third", TaskState::Queued), 2),
            at(task("first", TaskState::Queued), 0),
            at(after(task("waits", TaskState::Queued), "first"), 1),
            at(task("run", TaskState::Running), 3),
            other,
        ];
        let item = |t: &Task| Item {
            after: t.after.clone(),
            position: t.position,
            ..Item::new(
                &t.id,
                &t.coordinator,
                &t.project,
                ItemState::Open(Open {
                    phase: match t.state {
                        TaskState::Running => Phase::Plan,
                        _ => Phase::Todo,
                    },
                    since: 0,
                    slot: Slot::Taken,
                    want: None,
                    blocks: Default::default(),
                }),
            )
        };
        let mut board = Board {
            items: tasks.iter().map(item).collect(),
            global_cap: 8,
            ..Board::default()
        };
        let named = |fast: bool| tasks.iter().map(move |t| (t, fast)).collect::<Vec<_>>();
        let got = capacity_free_for(&sel(&["c1"]), &board, &named(false));
        assert_eq!(got.len(), 1, "c2 is not running");
        let ids: Vec<_> = got[0].1.iter().map(|t| (t.id.as_str(), t.target)).collect();
        assert_eq!(ids, [("first", Phase::Plan), ("third", Phase::Plan)]);
        assert!(capacity_free_for(&[], &board, &named(false)).is_empty());
        let full = Limits {
            plan: 1,
            ..Limits::default()
        };
        board.limits.insert("a".to_owned(), full);
        assert!(
            capacity_free_for(&sel(&["c1"]), &board, &named(false)).is_empty(),
            "PLAN is full: no event"
        );
        let fast = capacity_free_for(&sel(&["c1"]), &board, &named(true));
        assert_eq!(fast[0].1[0].target, Phase::Implement, "it skips PLAN");
    }

    fn auto_board(tasks: &[Task], plan_waiting: usize, rules: Limits) -> Board {
        let mut board = Board {
            items: tasks.iter().map(todo_item).collect(),
            global_cap: 8,
            ..Board::default()
        };
        for n in 0..plan_waiting {
            let mut waiting = todo_item(&at(
                task(&format!("w{n}"), TaskState::Running),
                50 + n as u32,
            ));
            if let ItemState::Open(o) = &mut waiting.state {
                o.phase = Phase::Plan;
                o.want = Some(Want {
                    to: Phase::Implement,
                    cause: MoveCause::Planned,
                    since: 0,
                });
            }
            board.items.push(waiting);
        }
        board.limits.insert("a".to_owned(), rules);
        board
    }

    fn todo_item(t: &Task) -> Item {
        Item {
            after: t.after.clone(),
            position: t.position,
            ..Item::new(
                &t.id,
                &t.coordinator,
                &t.project,
                ItemState::Open(Open {
                    phase: Phase::Todo,
                    since: 0,
                    slot: Slot::Taken,
                    want: None,
                    blocks: Default::default(),
                }),
            )
        }
    }

    fn on_rules() -> Limits {
        Limits {
            auto_start: true,
            ..Limits::default()
        }
    }

    fn pick(board: &Board, tasks: &[Task], held: &[&str]) -> Option<String> {
        let c: Vec<Candidate<'_>> = tasks
            .iter()
            .enumerate()
            .map(|(i, t)| Candidate {
                task: t,
                fast_path: false,
                created_at: i64::try_from(i).unwrap(),
                passed_over: held.contains(&t.id.as_str()),
                auto_start: false,
                max_waiting_in_plan: 1,
            })
            .collect();
        auto_start_pick(&sel(&["c1"]), board, &c).map(|p| p.task)
    }

    /// The candidates for `tasks`, each with the pace `pace` gives for its coordinator.
    fn paced<'a>(
        tasks: &'a [Task],
        pace: impl Fn(&Task) -> (bool, u32),
        fast_path: bool,
    ) -> Vec<Candidate<'a>> {
        tasks
            .iter()
            .map(|t| Candidate {
                task: t,
                fast_path,
                created_at: 0,
                passed_over: false,
                auto_start: pace(t).0,
                max_waiting_in_plan: pace(t).1,
            })
            .collect()
    }

    fn of_c2(mut t: Task) -> Task {
        t.coordinator = "c2".to_owned();
        t
    }

    /// FR-023: the board has no say; each candidate brings its coordinator's value.
    #[test]
    fn auto_start_is_per_candidate() {
        let tasks = [
            at(task("off", TaskState::Queued), 0),
            of_c2(at(task("on", TaskState::Queued), 1)),
        ];
        let board = auto_board(&tasks, 0, Limits::default());
        let running = sel(&["c1", "c2"]);
        let c = paced(&tasks, |t| (t.coordinator == "c2", 1), false);
        let got = auto_start_pick(&running, &board, &c).map(|p| p.task);
        assert_eq!(got.as_deref(), Some("on"));
        assert_eq!(auto_start_target(&running, &board, &c[0]), None);
        assert_eq!(
            auto_start_target(&running, &board, &c[1]),
            Some(Phase::Plan)
        );
    }

    /// FR-024: the items of every coordinator wait for the same room, and each candidate compares
    /// their count with its own value. A fast-path task is not held by it.
    #[test]
    fn the_plan_wait_is_counted_over_all_coordinators_and_compared_per_candidate() {
        let tasks = [
            at(task("one", TaskState::Queued), 0),
            of_c2(at(task("three", TaskState::Queued), 1)),
        ];
        let board = auto_board(&tasks, 2, Limits::default());
        assert_eq!(waiting_in_plan(&board, "a"), 2, "both belong to c1");
        let running = sel(&["c1", "c2"]);
        let pace = |t: &Task| (true, if t.coordinator == "c2" { 3 } else { 1 });
        let c = paced(&tasks, pace, false);
        let got = auto_start_pick(&running, &board, &c).map(|p| p.task);
        assert_eq!(got.as_deref(), Some("three"));
        let fast = paced(&tasks, pace, true);
        assert_eq!(
            auto_start_target(&running, &board, &fast[0]),
            Some(Phase::Implement)
        );
    }

    #[test]
    fn auto_start_picks_by_position_then_enqueue_time() {
        let tasks = [
            at(task("late", TaskState::Queued), 1),
            at(task("first", TaskState::Queued), 0),
        ];
        let board = auto_board(&tasks, 0, on_rules());
        assert_eq!(pick(&board, &tasks, &[]).as_deref(), Some("first"));
        let tie = [
            at(task("b", TaskState::Queued), 0),
            at(task("a", TaskState::Queued), 0),
        ];
        let board = auto_board(&tie, 0, on_rules());
        assert_eq!(
            pick(&board, &tie, &[]).as_deref(),
            Some("b"),
            "enqueued first"
        );
    }

    #[test]
    fn auto_start_is_off_by_default_and_skips_other_coordinators() {
        let tasks = [task("t", TaskState::Queued)];
        let board = auto_board(&tasks, 0, Limits::default());
        assert_eq!(pick(&board, &tasks, &[]), None);
        let board = auto_board(&tasks, 0, on_rules());
        let c = [Candidate {
            task: &tasks[0],
            fast_path: false,
            created_at: 0,
            passed_over: false,
            auto_start: false,
            max_waiting_in_plan: 1,
        }];
        assert_eq!(auto_start_pick(&sel(&["c2"]), &board, &c), None);
        assert_eq!(auto_start_pick(&[], &board, &c), None);
    }

    #[test]
    fn auto_start_skips_held_waiting_and_blocked_tasks() {
        let tasks = [
            at(task("held", TaskState::Queued), 0),
            at(after(task("waits", TaskState::Queued), "held"), 1),
            at(task("ok", TaskState::Queued), 2),
        ];
        let board = auto_board(&tasks, 0, on_rules());
        assert_eq!(pick(&board, &tasks, &["held"]).as_deref(), Some("ok"));
        let mut blocked = auto_board(&tasks, 0, on_rules());
        if let ItemState::Open(o) = &mut blocked.items[0].state {
            o.blocks.insert(BlockCause::Dependency);
        }
        assert_eq!(pick(&blocked, &tasks, &[]).as_deref(), Some("ok"));
    }

    #[test]
    fn auto_start_respects_the_phase_limit_and_the_global_cap() {
        let tasks = [task("t", TaskState::Queued)];
        let full = Limits {
            plan: 1,
            ..on_rules()
        };
        let board = auto_board(
            &tasks,
            1,
            Limits {
                max_waiting_in_plan: 5,
                ..full
            },
        );
        assert_eq!(pick(&board, &tasks, &[]), None, "PLAN is full");
        let mut capped = auto_board(&tasks, 0, on_rules());
        capped.global_cap = 0;
        assert_eq!(pick(&capped, &tasks, &[]), None, "global cap");
    }

    #[test]
    fn auto_start_waits_while_the_plan_wait_cap_is_reached() {
        let tasks = [task("t", TaskState::Queued)];
        let rules = |n| Limits {
            max_waiting_in_plan: n,
            ..on_rules()
        };
        assert_eq!(waiting_in_plan(&auto_board(&tasks, 1, rules(1)), "a"), 1);
        assert_eq!(pick(&auto_board(&tasks, 1, rules(1)), &tasks, &[]), None);
        assert_eq!(
            pick(&auto_board(&tasks, 1, rules(3)), &tasks, &[]).as_deref(),
            Some("t")
        );
        assert_eq!(pick(&auto_board(&tasks, 3, rules(3)), &tasks, &[]), None);
    }

    #[test]
    fn auto_start_of_a_fast_path_task_skips_the_wait_cap_and_enters_implement() {
        let tasks = [task("t", TaskState::Queued)];
        let board = auto_board(
            &tasks,
            1,
            Limits {
                max_waiting_in_plan: 1,
                ..on_rules()
            },
        );
        let c = [Candidate {
            task: &tasks[0],
            fast_path: true,
            created_at: 0,
            passed_over: false,
            auto_start: false,
            max_waiting_in_plan: 1,
        }];
        let got = auto_start_pick(&sel(&["c1"]), &board, &c).expect("a pick");
        assert_eq!((got.task.as_str(), got.target), ("t", Phase::Implement));
    }

    #[test]
    fn edge_check_refuses_unknown_and_cycles() {
        let tasks = vec![
            task("a", TaskState::Queued),
            after(task("b", TaskState::Queued), "a"),
            after(task("c", TaskState::Queued), "b"),
        ];
        assert_eq!(edge_check(&tasks, None, "a"), Ok(()));
        assert_eq!(
            edge_check(&tasks, None, "zz"),
            Err(EdgeRefusal::UnknownTask)
        );
        assert_eq!(
            edge_check(&tasks, Some("a"), "c"),
            Err(EdgeRefusal::DependencyCycle)
        );
        assert_eq!(
            edge_check(&tasks, Some("a"), "a"),
            Err(EdgeRefusal::DependencyCycle)
        );
        assert_eq!(edge_check(&tasks, Some("c"), "a"), Ok(()));
    }

    #[test]
    fn enqueue_check_refuses_each_code() {
        let ok = Enqueue {
            project: "a",
            title: "t",
            brief: "do it",
            after: None,
        };
        let a = sel(&["a"]);
        assert_eq!(enqueue_check(ok, &[], &a), Ok(()));
        let code =
            |e: Enqueue<'_>, tasks: &[Task]| enqueue_check(e, tasks, &a).map_err(|r| r.code());
        assert_eq!(
            code(Enqueue { project: "b", ..ok }, &[]),
            Err("project_not_assigned")
        );
        assert_eq!(code(Enqueue { brief: "  ", ..ok }, &[]), Err("empty_brief"));
        let big = "x".repeat(MAX_BRIEF_BYTES + 1);
        assert_eq!(code(Enqueue { brief: &big, ..ok }, &[]), Err("too_large"));
        assert_eq!(
            code(
                Enqueue {
                    after: Some("nope"),
                    ..ok
                },
                &[]
            ),
            Err("unknown_task")
        );
        let full: Vec<Task> = (0..MAX_UNFINISHED_TASKS)
            .map(|i| task(&i.to_string(), TaskState::Queued))
            .collect();
        assert_eq!(code(ok, &full), Err("queue_full"));
        let finished: Vec<Task> = (0..MAX_UNFINISHED_TASKS)
            .map(|i| task(&i.to_string(), TaskState::Done))
            .collect();
        assert_eq!(code(ok, &finished), Ok(()));
    }

    #[test]
    fn reorder_moves_one_task_and_past_the_end_is_last() {
        let tasks = vec![
            at(task("a", TaskState::Queued), 0),
            at(task("b", TaskState::Queued), 1),
            at(task("c", TaskState::Running), 2),
            at(task("d", TaskState::Done), 9),
        ];
        assert_eq!(
            reorder(&tasks, "c", 0),
            Some(vec![
                ("c".to_owned(), 0),
                ("a".to_owned(), 1),
                ("b".to_owned(), 2)
            ])
        );
        assert_eq!(
            reorder(&tasks, "a", 99),
            Some(vec![
                ("b".to_owned(), 0),
                ("c".to_owned(), 1),
                ("a".to_owned(), 2)
            ])
        );
        assert_eq!(reorder(&tasks, "a", 0), Some(vec![]));
        assert_eq!(
            reorder(&tasks, "d", 0),
            None,
            "a finished task has no place"
        );
    }

    // Tasks that run first (#2956 FR-016).

    fn first_board(marks: &[(&str, u64)]) -> (Vec<Task>, Board) {
        let named = |(i, (id, _)): (usize, &(&str, u64))| {
            at(task(id, TaskState::Queued), u32::try_from(i).unwrap())
        };
        let tasks: Vec<Task> = marks.iter().enumerate().map(named).collect();
        let mut board = auto_board(&tasks, 0, on_rules());
        for (item, (_, order)) in board.items.iter_mut().zip(marks) {
            item.first = (*order > 0).then_some(FirstMark { order: *order });
        }
        (tasks, board)
    }

    fn first_pick(board: &Board) -> Option<String> {
        first_start_pick(&sel(&["c1"]), board).map(|p| p.task)
    }

    #[test]
    fn the_first_task_marked_last_starts_without_auto_start_and_without_the_cap() {
        let (_, mut board) = first_board(&[("a", 0), ("b", 1), ("c", 2)]);
        let rules = Limits {
            auto_start: false,
            max_waiting_in_plan: 0,
            ..Limits::default()
        };
        board.limits.insert("a".to_owned(), rules);
        assert_eq!(first_pick(&board).as_deref(), Some("c"));
        assert_eq!(
            first_start_pick(&[], &board),
            None,
            "its coordinator stopped"
        );
        for start in [StartState::Failed, StartState::NoSpace { next_try: 9 }] {
            board.items[2].start = start;
            assert_eq!(first_pick(&board).as_deref(), Some("b"));
        }
        board.items[1].hold();
        assert_eq!(first_pick(&board), None);
    }

    /// FR-016: a first task whose machine is full, or that has no machine, does not stop one that has room.
    #[test]
    fn a_first_task_without_host_room_does_not_hold_up_another() {
        use crate::coordination::board::{HostNeed, Pool, PoolRoom, Rooms};
        let (_, mut board) = first_board(&[("a", 1), ("b", 2), ("c", 3)]);
        let machine = |name: &str| Pool::Machine(name.to_owned());
        let on = |name: &str| HostNeed::OneOf([machine(name)].into());
        let room = |free| PoolRoom {
            free,
            ..PoolRoom::default()
        };
        let mut rooms = Rooms {
            running: ["c1".to_owned()].into(),
            pools: [(machine("d1"), room(0)), (machine("d2"), room(1))].into(),
            ..Rooms::default()
        };
        rooms.needs.insert("a".to_owned(), on("d2"));
        rooms.needs.insert("b".to_owned(), HostNeed::Unreachable);
        rooms.needs.insert("c".to_owned(), on("d1"));
        board.rooms = Some(rooms.clone());
        assert_eq!(first_pick(&board).as_deref(), Some("a"));
        rooms.pools.insert(machine("d2"), room(0));
        board.rooms = Some(rooms);
        assert_eq!(first_pick(&board), None, "no start is tried");
    }

    #[test]
    fn a_first_task_is_neither_announced_nor_auto_started_and_the_others_wait_behind_it() {
        let (tasks, mut board) = first_board(&[("a", 0), ("b", 1)]);
        let named = |board: &Board| {
            let tasks: Vec<_> = tasks.iter().map(|t| (t, false)).collect();
            let free = capacity_free_for(&sel(&["c1"]), board, &tasks).into_iter();
            free.flat_map(|(_, l)| l).map(|t| t.id).collect::<Vec<_>>()
        };
        assert_eq!(named(&board), ["a"]);
        assert_eq!(pick(&board, &tasks, &[]).as_deref(), Some("a"));
        let one = Limits {
            plan: 1,
            ..on_rules()
        };
        board.limits.insert("a".to_owned(), one);
        assert_eq!(named(&board), [""; 0], "the only place is kept");
        assert_eq!(pick(&board, &tasks, &[]), None);
        board.items[1].start = StartState::Failed;
        assert_eq!(named(&board), ["a"]);
        board.items[0].hold();
        assert_eq!(named(&board), [""; 0], "nothing names a held task");
    }
}
