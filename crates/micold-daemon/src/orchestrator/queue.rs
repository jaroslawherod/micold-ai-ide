//! The queue service (#2778 M5, FR-060..FR-069, research R18): the coordinator's queue tools, the
//! user's reorder and cancel, settling tasks whose unit ended, and the `capacity_free` and
//! `task_blocked` events. No scheduler: nothing here starts a task; `start_task` claims one here
//! and the caller runs the start flow (`coordinator_calls.rs`). Runs over the stores, so the rules
//! are tested without daemons.

use micold_core::orchestrator::message::{MessageKind, MessageStore};
use micold_core::orchestrator::queue::{
    blocked_by, capacity_free_for, edge_check, reorder, start_check, state_refusal,
    task_final_state, unblocked, BlockedCause, Enqueue, StartRefusal, Task, TaskState, UnitEnd,
    CAPACITY_FREE_EVENT, TASK_BLOCKED_EVENT,
};
use micold_core::orchestrator::{UnitState, UnitStore};
use micold_core::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};

use super::db::queue::{SqlQueueStore, StoredTask};
use super::messages::{store_event, MessageEnv, Pointer};

/// The queue tools a coordinator has (contracts/mcp-tools.md, *Queue tools*); a worker has none.
pub const QUEUE_TOOLS: &[&str] = &[
    "enqueue_task",
    "list_queue",
    "start_task",
    "reorder_task",
    "set_task_after",
    "cancel_task",
];

/// What the service runs over.
pub struct QueueEnv<'a> {
    pub queue: &'a SqlQueueStore,
    pub messages: &'a dyn MessageStore,
    pub units: &'a dyn UnitStore,
    pub now: i64,
}

impl QueueEnv<'_> {
    fn message_env(&self) -> MessageEnv<'_> {
        MessageEnv {
            messages: self.messages,
            units: self.units,
            now: self.now,
        }
    }
}

fn refusal(code: &str, message: impl Into<String>) -> CoordinatorCallError {
    CoordinatorCallError {
        code: code.to_owned(),
        message: message.into(),
    }
}

fn internal(error: impl std::fmt::Display) -> CoordinatorCallError {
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
    };
    refusal(refused.code(), message)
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

/// A task as `list_queue` returns it: no brief, no daemon (FR-062, FR-085).
pub fn task_value(t: &StoredTask) -> Value {
    json!({
        "id": t.task.id,
        "title": t.task.title,
        "project": t.task.project,
        "state": t.task.state.as_str(),
        "cause": t.task.cause.map(BlockedCause::as_str),
        "after": t.task.after,
        "position": t.task.position,
        "unit": t.unit,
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

/// Cancel `task` of `coordinator`'s queue (FR-065): `queued` or `blocked` only.
pub fn cancel(
    env: &QueueEnv<'_>,
    coordinator: &str,
    task: &str,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let stored = env.queue.list(Some(coordinator)).map_err(internal)?;
    let t = find(&stored, task)?;
    if let Some(refused) = state_refusal(t.task.state) {
        return Err(start_refusal(&refused));
    }
    if !env
        .queue
        .transition(task, t.task.state, TaskState::Cancelled, None, env.now)
        .map_err(internal)?
    {
        return Err(start_refusal(&StartRefusal::TaskRunning));
    }
    block_dependents(env, coordinator, task, TaskState::Cancelled)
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
    env.queue.set_positions(&moves).map_err(internal)
}

/// The `task_blocked` events of the dependents `finished` blocks, each keyed by the dependent's
/// new version (FR-061): blocked twice gives two events.
fn block_dependents(
    env: &QueueEnv<'_>,
    coordinator: &str,
    finished: &str,
    state: TaskState,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let stored = env.queue.list(Some(coordinator)).map_err(internal)?;
    let mut pointers = Vec::new();
    for id in blocked_by(&tasks_of(&stored), finished, state) {
        let cause = Some(BlockedCause::Dependency);
        if env
            .queue
            .transition(&id, TaskState::Queued, TaskState::Blocked, cause, env.now)
            .map_err(internal)?
        {
            let Some(t) = env.queue.get(&id).map_err(internal)? else {
                continue;
            };
            let body =
                json!({ "task": task_value(&t), "after": finished, "after_state": state.as_str() });
            pointers.extend(store_event(
                &env.message_env(),
                coordinator,
                &format!("{TASK_BLOCKED_EVENT}:{id}:v{}", t.task.version),
                TASK_BLOCKED_EVENT,
                &format!("task blocked: {}", t.task.title),
                &body.to_string(),
            )?);
        }
    }
    Ok(pointers)
}

/// A task given an edge to `after` waits for a task that already ended `failed` or `cancelled`:
/// it blocks now, with its `task_blocked` event, as it would have when `after` ended (FR-061).
fn block_if_after_ended(
    env: &QueueEnv<'_>,
    coordinator: &str,
    after: Option<&str>,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let Some(after) = after else {
        return Ok(Vec::new());
    };
    let ended = env
        .queue
        .get(after)
        .map_err(internal)?
        .map(|t| t.task.state)
        .filter(|s| matches!(s, TaskState::Failed | TaskState::Cancelled));
    match ended {
        Some(state) => block_dependents(env, coordinator, after, state),
        None => Ok(Vec::new()),
    }
}

/// Serve a queue tool other than `start_task` for `coordinator`, whose selection (identities) is
/// `selection`; `identity_of` maps a project as a call names it to its identity.
pub fn serve(
    env: &QueueEnv<'_>,
    coordinator: &str,
    selection: &[String],
    identity_of: &dyn Fn(&str) -> Option<String>,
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
            match env
                .queue
                .enqueue(coordinator, new, selection, env.now)
                .map_err(internal)?
            {
                // Not a capacity transition: the coordinator decides when to start it.
                Ok(t) => {
                    let pointers = block_if_after_ended(env, coordinator, new.after)?;
                    let t = env.queue.get(&t.task.id).map_err(internal)?.unwrap_or(t);
                    Ok((task_value(&t), pointers))
                }
                Err(refused) => {
                    let message = match &refused {
                        micold_core::orchestrator::queue::EnqueueRefusal::ProjectNotAssigned(p) => {
                            format!("project {named} ({p}) is not in your selection; ask the user to add it")
                        }
                        micold_core::orchestrator::queue::EnqueueRefusal::EmptyBrief => {
                            "brief must not be blank".to_owned()
                        }
                        micold_core::orchestrator::queue::EnqueueRefusal::TooLarge => {
                            "the brief is over 16 KiB or the title over 200 bytes".to_owned()
                        }
                        micold_core::orchestrator::queue::EnqueueRefusal::QueueFull => {
                            "the queue holds 200 unfinished tasks".to_owned()
                        }
                        micold_core::orchestrator::queue::EnqueueRefusal::Edge(_) => {
                            "after must name a task of your queue that does not wait for this one"
                                .to_owned()
                        }
                    };
                    Err(refusal(refused.code(), message))
                }
            }
        }
        "list_queue" => {
            let stored = env.queue.list(Some(coordinator)).map_err(internal)?;
            let rows: Vec<Value> = stored.iter().map(task_value).collect();
            Ok((json!({ "tasks": rows }), vec![]))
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
            Ok((json!({ "task": task, "state": "cancelled" }), pointers))
        }
        "set_task_after" => {
            let task = required(&args, "task")?;
            let after = str_arg(&args, "after").filter(|a| !a.is_empty());
            let stored = env.queue.list(Some(coordinator)).map_err(internal)?;
            let t = find(&stored, task)?;
            if let Some(refused) = state_refusal(t.task.state) {
                return Err(start_refusal(&refused));
            }
            let mut tasks = tasks_of(&stored);
            if let Some(a) = after {
                edge_check(&tasks, Some(task), a).map_err(|e| {
                    refusal(
                        e.code(),
                        "after must name a task of your queue that does not wait for this one",
                    )
                })?;
            }
            env.queue.set_after(task, after).map_err(internal)?;
            if let Some(mine) = tasks.iter_mut().find(|x| x.id == task) {
                mine.after = after.map(str::to_owned);
            }
            let mine = tasks.iter().find(|x| x.id == task).cloned();
            if mine.is_some_and(|m| unblocked(&m, &tasks, selection)) {
                env.queue
                    .transition(task, TaskState::Blocked, TaskState::Queued, None, env.now)
                    .map_err(internal)?;
            }
            let pointers = block_if_after_ended(env, coordinator, after)?;
            let t = env.queue.get(task).map_err(internal)?;
            Ok((t.as_ref().map_or(Value::Null, task_value), pointers))
        }
        _ => Err(refusal("not_found", "no such tool")),
    }
}

/// `start_task`'s first half (FR-062): the rules against the queue and `selection`, then the
/// claim. A task whose project left the selection becomes `blocked(project_unselected)`.
pub fn claim(
    env: &QueueEnv<'_>,
    coordinator: &str,
    selection: &[String],
    task: &str,
) -> Result<StoredTask, CoordinatorCallError> {
    let stored = env.queue.list(Some(coordinator)).map_err(internal)?;
    if let Err(refused) = start_check(task, &tasks_of(&stored), selection) {
        if matches!(refused, StartRefusal::ProjectNotAssigned { .. }) {
            env.queue
                .transition(
                    task,
                    TaskState::Queued,
                    TaskState::Blocked,
                    Some(BlockedCause::ProjectUnselected),
                    env.now,
                )
                .map_err(internal)?;
        }
        return Err(start_refusal(&refused));
    }
    if !env.queue.claim(task, env.now).map_err(internal)? {
        return Err(start_refusal(&StartRefusal::TaskRunning));
    }
    env.queue
        .get(task)
        .map_err(internal)?
        .ok_or_else(|| start_refusal(&StartRefusal::UnknownTask))
}

/// `start_task`'s second half (FR-062): link the unit the start answered with (`started`, its id).
/// A refused start, or one whose unit cannot be linked, puts the task back to `queued`, so a task is
/// never left `running` with no unit. The linked unit's id.
pub fn link_start(
    env: &QueueEnv<'_>,
    task: &str,
    started: Result<String, CoordinatorCallError>,
) -> Result<String, CoordinatorCallError> {
    let linked = started.and_then(|unit| match env.queue.link_unit(task, &unit) {
        Ok(true) => Ok(unit),
        Ok(false) => Err(internal("the started unit could not be linked to its task")),
        Err(error) => Err(internal(error)),
    });
    if linked.is_err() {
        if let Err(error) = env.queue.unclaim(task) {
            tracing::warn!(%error, task, "queue: a failed start not unclaimed");
        }
    }
    linked
}

/// The branch a task's worker starts on; with the project, the unit key a boot step finds.
pub fn task_branch(task: &str) -> String {
    format!("task-{}", task.split('-').next().unwrap_or(task))
}

/// Settle every `running` task whose unit is no longer running (FR-063), block the dependents of
/// those that did not succeed, and, when any settled, record one capacity transition. The pointers
/// to deliver.
pub fn settle(env: &QueueEnv<'_>) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let units = env.units.units().map_err(internal)?;
    let mut pointers = Vec::new();
    let mut ended = false;
    for t in env.queue.list(None).map_err(internal)? {
        if t.task.state != TaskState::Running {
            continue;
        }
        let Some(unit) = t
            .unit
            .as_deref()
            .and_then(|u| units.iter().find(|x| x.record.id.as_str() == u))
        else {
            continue;
        };
        let end = match unit.record.state {
            UnitState::Running => continue,
            UnitState::Done => UnitEnd::Closed,
            UnitState::Failed => UnitEnd::Failed,
            _ => UnitEnd::Stopped,
        };
        let latest = env
            .messages
            .list(&t.task.coordinator)
            .map_err(internal)?
            .into_iter()
            .filter(|(m, _)| {
                m.message.kind == MessageKind::Done
                    && m.message.unit.as_deref() == Some(unit.record.id.as_str())
            })
            .max_by_key(|(m, _)| m.seq)
            .and_then(|(m, _)| m.message.outcome);
        let state = task_final_state(end, latest);
        if env
            .queue
            .transition(&t.task.id, TaskState::Running, state, None, env.now)
            .map_err(internal)?
        {
            ended = true;
            pointers.extend(block_dependents(
                env,
                &t.task.coordinator,
                &t.task.id,
                state,
            )?);
        }
    }
    if ended {
        env.queue.bump_capacity().map_err(internal)?;
    }
    Ok(pointers)
}

/// Send `capacity_free` to each of `running` (the coordinators whose runtime is `running`, FR-068)
/// with a startable task (FR-062), only while `slot_free` (some daemon passes the start gate
/// `start_task` meets): keyed by the tenant's capacity version, and not while an earlier one of that
/// coordinator is unacknowledged. Names no daemon.
pub fn emit_capacity_free(
    env: &QueueEnv<'_>,
    running: &[String],
    slot_free: bool,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    if !slot_free {
        return Ok(Vec::new());
    }
    let tasks = tasks_of(&env.queue.list(None).map_err(internal)?);
    let version = env.queue.capacity_version().map_err(internal)?;
    let mut pointers = Vec::new();
    for (coordinator, list) in capacity_free_for(running, &tasks) {
        let undelivered = env
            .messages
            .list(&coordinator)
            .map_err(internal)?
            .iter()
            .any(|(m, s)| {
                m.message.event_type.as_deref() == Some(CAPACITY_FREE_EVENT) && s.acked_at.is_none()
            });
        if undelivered {
            continue;
        }
        let body = json!({ "tasks": list }).to_string();
        pointers.extend(store_event(
            &env.message_env(),
            &coordinator,
            &format!("{CAPACITY_FREE_EVENT}:{coordinator}:v{version}"),
            CAPACITY_FREE_EVENT,
            "capacity free: you can start a queued task",
            &body,
        )?);
    }
    Ok(pointers)
}

/// Boot (data-model.md, *Boot*): each `running` task with no unit is linked to the live unit of its
/// key or put back to `queued`. Starts nothing.
pub fn boot(env: &QueueEnv<'_>) -> Result<(), CoordinatorCallError> {
    for t in env.queue.list(None).map_err(internal)? {
        if t.task.state != TaskState::Running || t.unit.is_some() {
            continue;
        }
        match env
            .units
            .live_unit(&t.task.project, &task_branch(&t.task.id))
            .map_err(internal)?
        {
            Some(unit) => env
                .queue
                .link_unit(&t.task.id, unit.record.id.as_str())
                .map(|_| ()),
            None => env.queue.unclaim(&t.task.id).map(|_| ()),
        }
        .map_err(internal)?;
    }
    Ok(())
}

/// A removed coordinator's queue (FR-068): its `queued` and `blocked` tasks are cancelled; its
/// running units end through [`super::messages::close_coordinator`] and settle as done or failed.
pub fn close_coordinator(
    env: &QueueEnv<'_>,
    coordinator: &str,
) -> Result<(), CoordinatorCallError> {
    for t in env.queue.list(Some(coordinator)).map_err(internal)? {
        if matches!(t.task.state, TaskState::Queued | TaskState::Blocked) {
            env.queue
                .transition(
                    &t.task.id,
                    t.task.state,
                    TaskState::Cancelled,
                    None,
                    env.now,
                )
                .map_err(internal)?;
        }
    }
    Ok(())
}

/// Tasks `blocked(project_unselected)` whose project is selected again go back to `queued`
/// (FR-062, US10 s11); `selection` maps a coordinator to its identities.
pub fn reselect(
    env: &QueueEnv<'_>,
    coordinator: &str,
    selection: &[String],
) -> Result<bool, CoordinatorCallError> {
    let stored = env.queue.list(Some(coordinator)).map_err(internal)?;
    let tasks = tasks_of(&stored);
    let mut any = false;
    for t in &tasks {
        if t.cause == Some(BlockedCause::ProjectUnselected) && unblocked(t, &tasks, selection) {
            any |= env
                .queue
                .transition(&t.id, TaskState::Blocked, TaskState::Queued, None, env.now)
                .map_err(internal)?;
        }
    }
    Ok(any)
}

/// The coordinators whose runtime is `running` (FR-068): the only ones `capacity_free` reaches.
pub(super) fn running_coordinators(
    tokens: &super::tokens::TokenService,
) -> Result<Vec<String>, CoordinatorCallError> {
    Ok(tokens
        .coordinator_runtime
        .live()
        .map_err(internal)?
        .into_iter()
        .filter(|r| r.state == micold_core::orchestrator::coordinator_pod::PodState::Running)
        .map(|r| r.coordinator)
        .collect())
}

/// A capacity transition may have happened (a unit ended, a coordinator runs again, a daemon
/// came or went; research R18): settle the tasks whose unit ended, record a transition when
/// `bump`, send `capacity_free` to the running coordinators with a startable task and type the
/// pointers. `slot_free`: whether some daemon has room for a worker (a unit that just ended frees
/// one). Errors are logged: the next transition retries. **Blocking.**
pub(super) fn capacity_changed(
    tokens: &super::tokens::TokenService,
    directory: &dyn super::directory::LinkDirectory,
    handle: &tokio::runtime::Handle,
    bump: bool,
    slot_free: bool,
) {
    let env = QueueEnv {
        queue: &tokens.queue,
        messages: &*tokens.messages,
        units: &*tokens.units,
        now: tokens.now(),
    };
    let run = || -> Result<Vec<Pointer>, CoordinatorCallError> {
        if bump {
            env.queue.bump_capacity().map_err(internal)?;
        }
        let mut pointers = settle(&env)?;
        pointers.extend(emit_capacity_free(
            &env,
            &running_coordinators(tokens)?,
            slot_free,
        )?);
        Ok(pointers)
    };
    match run() {
        Ok(pointers) => {
            tokens.messages_changed();
            super::coordinator_calls::deliver_pointers(tokens, directory, handle, &pointers);
        }
        Err(error) => {
            tracing::warn!(code = %error.code, "queue: capacity change not handled: {}", error.message);
        }
    }
}

/// A task as the client sees it (contracts/client-api.md, FR-064): no brief, no daemon.
pub fn task_row(t: &StoredTask) -> micold_core::client_api::messages::TaskRow {
    use micold_core::client_api::messages::{TaskRow, TaskRowState};
    TaskRow {
        id: t.task.id.clone(),
        coordinator: t.task.coordinator.clone(),
        title: t.task.title.clone(),
        project: t.task.project.clone(),
        state: match t.task.state {
            TaskState::Queued => TaskRowState::Queued,
            TaskState::Running => TaskRowState::Running,
            TaskState::Done => TaskRowState::Done,
            TaskState::Failed => TaskRowState::Failed,
            TaskState::Cancelled => TaskRowState::Cancelled,
            TaskState::Blocked => TaskRowState::Blocked,
        },
        cause: t.task.cause.map(|c| c.as_str().to_owned()),
        after: t.task.after.clone(),
        position: t.task.position,
        unit: t.unit.clone(),
    }
}

/// A user's request names a task by id alone: `not_found` when no queue holds it.
fn users_task(
    tokens: &super::tokens::TokenService,
    task: &str,
) -> Result<StoredTask, CoordinatorCallError> {
    tokens
        .queue
        .get(task)
        .map_err(internal)?
        .ok_or_else(|| refusal("not_found", "no such task"))
}

impl super::tokens::TokenService {
    fn queue_env(&self) -> QueueEnv<'_> {
        QueueEnv {
            queue: &self.queue,
            messages: &*self.messages,
            units: &*self.units,
            now: self.now(),
        }
    }

    /// The tasks of `coordinator`, or of every coordinator, each queue in position order (#2778
    /// M5, `list_queue`, the feed's `tasks`). **Blocking.**
    pub fn task_views(
        &self,
        coordinator: Option<&str>,
    ) -> Result<Vec<micold_core::client_api::messages::TaskRow>, CoordinatorCallError> {
        use micold_core::orchestrator::CoordinatorStore;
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
        Ok(self
            .queue
            .list(coordinator)
            .map_err(internal)?
            .iter()
            .filter(|t| known.contains(&t.task.coordinator))
            .map(task_row)
            .collect())
    }

    /// The user moves a task (`reorder_queue_task`, FR-065): starts nothing; wakes the feed.
    /// **Blocking.**
    pub fn reorder_as_user(
        &self,
        task: &str,
        position: u32,
    ) -> Result<micold_core::client_api::messages::TaskRow, CoordinatorCallError> {
        let t = users_task(self, task)?;
        let moved = move_task(
            &self.queue_env(),
            &t.task.coordinator,
            task,
            usize::try_from(position).unwrap_or(usize::MAX),
        );
        self.messages_changed();
        moved?;
        Ok(task_row(&users_task(self, task)?))
    }

    /// The user cancels a task (`cancel_queue_task`, FR-065); its dependents block, and their
    /// `task_blocked` events reach the coordinator. Wakes the feed. **Blocking.**
    pub fn cancel_as_user(
        &self,
        task: &str,
    ) -> Result<(micold_core::client_api::messages::TaskRow, Option<Pointer>), CoordinatorCallError>
    {
        let t = users_task(self, task)?;
        let cancelled = cancel(&self.queue_env(), &t.task.coordinator, task);
        self.messages_changed();
        let mut pointers = cancelled?;
        Ok((task_row(&users_task(self, task)?), pointers.pop()))
    }
}
