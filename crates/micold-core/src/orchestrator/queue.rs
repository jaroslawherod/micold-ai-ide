//! A coordinator's task queue (#2778 M5, FR-060..FR-069): the pure rules the queue service runs.
//! No function here picks a task to start: the coordinator decides with `start_task` (FR-062); the
//! position is a priority hint it reads (data-model.md, `queue_tasks`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::message::Outcome;

/// The most unfinished tasks a queue holds (FR-060); the next enqueue is `queue_full`.
pub const MAX_UNFINISHED_TASKS: usize = 200;
/// The longest brief, in bytes (FR-067, `too_large`).
pub const MAX_BRIEF_BYTES: usize = 16 * 1024;
/// The longest title, in bytes.
pub const MAX_TITLE_BYTES: usize = 200;
/// The event type of a free-capacity notice (FR-062).
pub const CAPACITY_FREE_EVENT: &str = "capacity_free";
/// The event type of a task that became blocked (FR-061).
pub const TASK_BLOCKED_EVENT: &str = "task_blocked";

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

impl Task {
    /// Moves the task to `state` with `cause`; bumps `version` when either changed and says so.
    pub fn transition(&mut self, state: TaskState, cause: Option<BlockedCause>) -> bool {
        if self.state == state && self.cause == cause {
            return false;
        }
        self.state = state;
        self.cause = cause;
        self.version += 1;
        true
    }
}

/// Why `start_task` refuses (FR-061, FR-062).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartRefusal {
    /// No such task in this queue.
    UnknownTask,
    /// It already started.
    TaskRunning,
    /// It is `done`, `failed` or `cancelled`.
    TaskFinished,
    /// It is `blocked`.
    TaskBlocked,
    /// It waits for the named task, which is not `done`.
    TaskWaiting {
        /// The task it waits for.
        after: String,
    },
    /// Its project is outside the selection; the task becomes `blocked(project_unselected)`.
    ProjectNotAssigned {
        /// The project.
        project: String,
    },
}

impl StartRefusal {
    /// The typed refusal code.
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownTask => "unknown_task",
            Self::TaskRunning => "task_running",
            Self::TaskFinished => "task_finished",
            Self::TaskBlocked => "task_blocked",
            Self::TaskWaiting { .. } => "task_waiting",
            Self::ProjectNotAssigned { .. } => "project_not_assigned",
        }
    }
}

/// The refusal of a task in a state an edit does not apply to (`set_task_after`, cancel).
pub fn state_refusal(state: TaskState) -> Option<StartRefusal> {
    match state {
        TaskState::Running => Some(StartRefusal::TaskRunning),
        s if s.is_finished() => Some(StartRefusal::TaskFinished),
        _ => None,
    }
}

/// Whether `task` waits for a task that is not `done`; that task's id.
pub fn waiting_for<'a>(task: &'a Task, tasks: &[Task]) -> Option<&'a str> {
    let after = task.after.as_deref()?;
    let done = tasks
        .iter()
        .any(|t| t.id == after && t.state == TaskState::Done);
    (!done).then_some(after)
}

/// Whether `task` of `tasks` (its queue) may start now, judged against `selection` (FR-062).
pub fn start_check(task: &str, tasks: &[Task], selection: &[String]) -> Result<(), StartRefusal> {
    let Some(t) = tasks.iter().find(|t| t.id == task) else {
        return Err(StartRefusal::UnknownTask);
    };
    match t.state {
        TaskState::Queued => {}
        TaskState::Blocked => return Err(StartRefusal::TaskBlocked),
        other => return Err(state_refusal(other).unwrap_or(StartRefusal::TaskFinished)),
    }
    if let Some(after) = waiting_for(t, tasks) {
        return Err(StartRefusal::TaskWaiting {
            after: after.to_owned(),
        });
    }
    if !selection.iter().any(|p| p == &t.project) {
        return Err(StartRefusal::ProjectNotAssigned {
            project: t.project.clone(),
        });
    }
    Ok(())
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
}

/// The tasks of each `running` coordinator it could start now (FR-062, FR-068): `queued`, not
/// waiting for another task, in queue order. Coordinators with none are left out.
pub fn capacity_free_for(
    running_coordinators: &[String],
    tasks: &[Task],
) -> Vec<(String, Vec<TaskSummary>)> {
    running_coordinators
        .iter()
        .filter_map(|c| {
            let queue: Vec<Task> = tasks
                .iter()
                .filter(|t| &t.coordinator == c)
                .cloned()
                .collect();
            let mut startable: Vec<&Task> = queue
                .iter()
                .filter(|t| t.state == TaskState::Queued && waiting_for(t, &queue).is_none())
                .collect();
            if startable.is_empty() {
                return None;
            }
            startable.sort_by_key(|t| t.position);
            let list = startable
                .into_iter()
                .map(|t| TaskSummary {
                    id: t.id.clone(),
                    title: t.title.clone(),
                    project: t.project.clone(),
                })
                .collect();
            Some((c.clone(), list))
        })
        .collect()
}

/// How a task's unit ended (FR-063).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitEnd {
    /// The coordinator called `close_unit`.
    Closed,
    /// The coordinator was removed and its units ended `done` (FR-068).
    CoordinatorRemoved,
    /// The unit ended `failed` without `close_unit`.
    Failed,
    /// The unit ended `stopped` without `close_unit`.
    Stopped,
}

/// The final state of a running task whose unit ended `end`, `latest_done` its latest `done`
/// outcome (FR-063).
pub fn task_final_state(end: UnitEnd, latest_done: Option<Outcome>) -> TaskState {
    match end {
        UnitEnd::Closed | UnitEnd::CoordinatorRemoved
            if latest_done == Some(Outcome::Succeeded) =>
        {
            TaskState::Done
        }
        _ => TaskState::Failed,
    }
}

/// The dependents a task that just ended `state` blocks (FR-061): the `queued` tasks waiting for it
/// when it ended `failed` or `cancelled`.
pub fn blocked_by(tasks: &[Task], finished: &str, state: TaskState) -> Vec<String> {
    if !matches!(state, TaskState::Failed | TaskState::Cancelled) {
        return Vec::new();
    }
    tasks
        .iter()
        .filter(|t| t.state == TaskState::Queued && t.after.as_deref() == Some(finished))
        .map(|t| t.id.clone())
        .collect()
}

/// Whether a `blocked` task's cause is gone, given its edge and its project's place in `selection`:
/// the state it goes back to (FR-061, FR-062, FR-064).
pub fn unblocked(task: &Task, tasks: &[Task], selection: &[String]) -> bool {
    if task.state != TaskState::Blocked {
        return false;
    }
    match task.cause {
        Some(BlockedCause::Dependency) => !task.after.as_deref().is_some_and(|a| {
            tasks
                .iter()
                .any(|t| t.id == a && matches!(t.state, TaskState::Failed | TaskState::Cancelled))
        }),
        Some(BlockedCause::ProjectUnselected) => selection.iter().any(|p| p == &task.project),
        Some(BlockedCause::ProjectRemoved) | None => false,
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
    fn start_check_refuses_each_case() {
        let tasks = vec![
            task("q", TaskState::Queued),
            task("r", TaskState::Running),
            task("d", TaskState::Done),
            task("f", TaskState::Failed),
            task("x", TaskState::Cancelled),
            task("b", TaskState::Blocked),
            after(task("w", TaskState::Queued), "q"),
            after(task("ok", TaskState::Queued), "d"),
        ];
        let a = sel(&["a"]);
        let cases: &[(&str, Result<(), &str>)] = &[
            ("q", Ok(())),
            ("ok", Ok(())),
            ("missing", Err("unknown_task")),
            ("r", Err("task_running")),
            ("d", Err("task_finished")),
            ("f", Err("task_finished")),
            ("x", Err("task_finished")),
            ("b", Err("task_blocked")),
            ("w", Err("task_waiting")),
        ];
        for (id, want) in cases {
            let got = start_check(id, &tasks, &a).map_err(|e| e.code());
            assert_eq!(&got, want, "{id}");
        }
        assert_eq!(
            start_check("w", &tasks, &a),
            Err(StartRefusal::TaskWaiting {
                after: "q".to_owned()
            })
        );
        assert_eq!(
            start_check("q", &tasks, &sel(&["b"])),
            Err(StartRefusal::ProjectNotAssigned {
                project: "a".to_owned()
            })
        );
    }

    #[test]
    fn capacity_free_for_only_running_coordinators_startable_tasks_in_queue_order() {
        let mut other = at(task("o", TaskState::Queued), 0);
        other.coordinator = "c2".to_owned();
        let tasks = vec![
            at(task("third", TaskState::Queued), 2),
            at(task("first", TaskState::Queued), 0),
            at(after(task("waits", TaskState::Queued), "first"), 1),
            at(task("run", TaskState::Running), 3),
            at(task("blk", TaskState::Blocked), 4),
            other,
        ];
        let got = capacity_free_for(&sel(&["c1"]), &tasks);
        assert_eq!(got.len(), 1, "c2 is not running");
        let ids: Vec<&str> = got[0].1.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["first", "third"]);
        assert!(capacity_free_for(&[], &tasks).is_empty());
        let none = vec![task("run", TaskState::Running)];
        assert!(
            capacity_free_for(&sel(&["c1"]), &none).is_empty(),
            "no startable task: no event"
        );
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
    fn task_final_state_follows_the_latest_done() {
        use Outcome::{Failed, Succeeded};
        let cases = [
            (UnitEnd::Closed, Some(Succeeded), TaskState::Done),
            (UnitEnd::Closed, Some(Failed), TaskState::Failed),
            (UnitEnd::Closed, None, TaskState::Failed),
            (
                UnitEnd::CoordinatorRemoved,
                Some(Succeeded),
                TaskState::Done,
            ),
            (UnitEnd::CoordinatorRemoved, None, TaskState::Failed),
            (UnitEnd::Failed, Some(Succeeded), TaskState::Failed),
            (UnitEnd::Stopped, None, TaskState::Failed),
        ];
        for (end, done, want) in cases {
            assert_eq!(task_final_state(end, done), want, "{end:?} {done:?}");
        }
    }

    #[test]
    fn version_bumps_once_per_transition() {
        let mut t = task("a", TaskState::Queued);
        assert!(!t.transition(TaskState::Queued, None));
        assert_eq!(t.version, 1);
        assert!(t.transition(TaskState::Blocked, Some(BlockedCause::Dependency)));
        assert!(t.transition(TaskState::Blocked, Some(BlockedCause::ProjectUnselected)));
        assert!(t.transition(TaskState::Queued, None));
        assert_eq!(t.version, 4);
    }

    #[test]
    fn blocked_by_and_unblocked() {
        let tasks = vec![
            task("a", TaskState::Failed),
            after(task("b", TaskState::Queued), "a"),
            after(task("c", TaskState::Running), "a"),
        ];
        assert_eq!(blocked_by(&tasks, "a", TaskState::Failed), ["b"]);
        assert!(blocked_by(&tasks, "a", TaskState::Done).is_empty());
        let mut b = tasks[1].clone();
        b.transition(TaskState::Blocked, Some(BlockedCause::Dependency));
        assert!(!unblocked(&b, &tasks, &sel(&["a"])));
        b.after = None;
        assert!(unblocked(&b, &tasks, &sel(&["a"])));
        let mut p = task("p", TaskState::Queued);
        p.transition(TaskState::Blocked, Some(BlockedCause::ProjectUnselected));
        assert!(!unblocked(&p, &tasks, &sel(&["z"])));
        assert!(unblocked(&p, &tasks, &sel(&["a"])));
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
}
