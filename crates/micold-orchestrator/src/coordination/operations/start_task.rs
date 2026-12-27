//! Start a task of a queue (`start_task`, FR-062), for a coordinator that asks and for auto-start:
//! judge the task and what its project gives a worker (#2816), take its place on the board, start its
//! worker, then link the unit and type the brief; a start that is refused puts the task back into TODO.

use std::sync::Arc;

use micold_core::coordination::board::{start_check, MoveCause, Phase};
use micold_core::coordination::coordinator::NamedPicks;
use micold_core::coordination::queue::{start_phase, StartRefusal};
use micold_core::coordination::unit::CoordinatorId;
use micold_core::fleet::daemon_instance::worker_settings::choice;
use micold_core::fleet::store::UnitStore as _;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};
use tokio::runtime::Handle;

use super::create_session::project_value;
use super::create_worktree;
use super::workers::session_place;
use crate::access::project_access;
use crate::coordination::board::{change, Projects};
use crate::coordination::coordinator_calls::{display_name, selection_of, CallRefusal, CallerRole};
use crate::coordination::daemons::SendPrompt;
use crate::coordination::placing::{candidates_for, placed_of, row_of};
use crate::coordination::queue::{
    attempt_branch, internal, loaded, reads_fast_path, refused_start, start_refusal, QueueEnv,
};
use crate::coordination::queue_store::StoredTask;
use crate::coordination::service::CoordinationService;
use crate::coordination::worker_calls::{accept, judge, untold, Start, Until};
use crate::coordination::{coordinator_calls, worker_diagnostics, worker_settings};
use crate::platform::runtime::Shared;
use crate::workspaces::projects_store::ProjectRow;

/// Start `task` of the queue of coordinator `id` over `rows`, the registry's projects: the task, and
/// its unit by the ref a coordinator reads. A worker with a pod of its own is answered while it
/// starts, with `state`.
pub(crate) async fn run(
    shared: &Arc<Shared>,
    coordination: Arc<CoordinationService>,
    daemons: Arc<dyn SendPrompt>,
    id: CoordinatorId,
    rows: Vec<ProjectRow>,
    task: String,
) -> Result<Value, CoordinatorCallError> {
    let now = coordination.now();
    let pods = coordination.worker_service().cloned();
    let until = Until::of_start();
    let (template, confirmed) = match &pods {
        Some(pods) => {
            let task = task.clone();
            let project = worker_diagnostics::blocking(&coordination, move |coordination| {
                let task = coordination
                    .queue
                    .get(&task)
                    .map_err(coordinator_calls::internal)?;
                Ok(task.map(|stored| stored.task.project))
            });
            let project = project.await?;
            let row = project.and_then(|project| row_of(&rows, &project));
            let identity = row.map(|row| &*row.identity);
            let (template, confirmed) = tokio::join!(
                pods.template(),
                worker_settings::for_start(&coordination, identity)
            );
            (Some(template), confirmed)
        }
        None => (None, Ok(None)),
    };
    let unread = confirmed.as_ref().err().cloned();
    let caller = CallerRole::Coordinator(id.clone());
    let (store, judging) = (Arc::clone(&coordination), Arc::clone(shared));
    let named = rows.clone();
    let (task, checked, workers) = tokio::task::spawn_blocking(move || {
        let (record, selection) = selection_of(&store, &id, &named)?;
        let env = QueueEnv {
            now,
            ..store.queue_env()
        };
        let coordinator = id.as_str();
        // Read before the claim: it decides the phase whose place is taken (FR-024).
        let fast_path = reads_fast_path(&store, &task);
        let mut checked = Vec::new();
        let mut judge_project = |project: &str| {
            let row = row_of(&named, project).ok_or(CallRefusal::NotFound)?;
            if let Some(template) = template {
                unread.clone().map_or(Ok(()), Err)?;
                return judge(&judging, &store, &named, row, coordinator, template, until);
            }
            checked = project_access::repositories(store.tokens(), &named, row)?;
            let candidates = candidates_for(&judging, &named, project);
            let placed = placed_of(row);
            let access = project_access::project(row, checked.clone(), &candidates, &placed);
            project_access::admit(&access)
        };
        let claimed = admit(
            &env,
            coordinator,
            &selection,
            &task,
            fast_path,
            &mut judge_project,
        );
        if template.is_some() && claimed.as_ref().is_err_and(for_want_of_room) {
            untold(&store, &task)?;
        }
        store.messages_changed();
        // The default as it is now, not as it was when the task was queued (US3.3).
        let default = store.default_models_for_start().worker;
        let workers = record.choices.workers.or_model(&default);
        claimed.map(|task| (task, checked, workers))
    })
    .await
    .map_err(coordinator_calls::internal)??;
    let branch = attempt_branch(&task.task.id, task.attempt);
    let Some(pods) = pods else {
        let started = create_worktree::on_a_daemon(
            shared,
            Arc::clone(&coordination),
            &*daemons,
            rows,
            caller,
            json!({ "project": task.task.project, "branch": branch }).to_string(),
            Some((task.task.id.clone(), checked)),
        );
        let started = started.await;
        let handle = Handle::current();
        return tokio::task::spawn_blocking(move || {
            started_on_a_daemon(&coordination, &*daemons, &handle, &task, started, now)
        })
        .await
        .map_err(coordinator_calls::internal)?;
    };
    let name = row_of(&rows, &task.task.project).map_or_else(
        || task.task.project.clone(),
        |r| display_name(&r.identity, &r.name),
    );
    let at = format!("{name} / {branch}");
    let id = task.task.id;
    let start = Start {
        coordinator: task.task.coordinator,
        project: task.task.project,
        branch,
        task: Some(id.clone()),
        session: choice(NamedPicks::default(), None, confirmed?.as_ref(), &workers)
            .map_err(project_value)?,
        until,
    };
    accept(&pods, &coordination, start).await?;
    Ok(json!({ "task": id, "unit": at, "state": "starting" }))
}

/// Links the unit that the start of `task` answered with, its answer and its id, and types the brief,
/// which is the worker's first prompt (FR-062). **Blocking.**
fn started_on_a_daemon(
    coordination: &CoordinationService,
    daemons: &dyn SendPrompt,
    handle: &Handle,
    task: &StoredTask,
    started: Result<(String, String), CoordinatorCallError>,
    now: i64,
) -> Result<Value, CoordinatorCallError> {
    let id = task.task.id.as_str();
    let env = QueueEnv {
        now,
        ..coordination.queue_env()
    };
    // FR-062: a refused start, or one whose unit cannot be linked, leaves the task `queued`;
    // the cause names no daemon.
    let (answer, unit) = match started {
        Ok((answer, unit)) => (answer, Ok(unit)),
        Err(refused) => (String::new(), Err(refused)),
    };
    let linked = link_start(&env, id, unit);
    coordination.messages_changed();
    let unit = linked?;
    let units = coordination.units.units();
    let mut units = units.map_err(coordinator_calls::internal)?.into_iter();
    let unit = units.find(|u| u.record.id.as_str() == unit);
    let snapshot = handle.block_on(daemons.list());
    let placed = unit.and_then(|unit| {
        let (session, _, _) = session_place(&snapshot, &unit, &Default::default()).ok()?;
        Some((unit, session))
    });
    match placed {
        // It was put on hold while it started: the look at the sessions stops it, and it reads its
        // brief once the task was resumed and has room (#2956 FR-031).
        Some((unit, _)) if unit.parking.brief_due => {}
        Some((unit, session)) => {
            let plan = coordination.queue.plan(id).ok().flatten();
            let prompt = first_prompt(task, plan.map(|(plan, _)| plan));
            let typed = daemons.send_prompt(&unit.daemon, &session, &prompt);
            if let Err(error) = handle.block_on(typed) {
                tracing::warn!(task = id, error = %error.message, "queue: the brief was not typed");
            }
        }
        None => tracing::warn!(
            task = id,
            "queue: the started session is not in the snapshot"
        ),
    }
    let answer: Value = serde_json::from_str(&answer).unwrap_or_default();
    Ok(json!({ "task": id, "unit": answer["ref"] }))
}

/// Whether a start was refused because its room is taken, or kept for a first task.
fn for_want_of_room(refused: &CoordinatorCallError) -> bool {
    matches!(&*refused.code, "no_capacity" | "kept_for_first")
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
pub(crate) fn unclaim(env: &QueueEnv<'_>, task: &str) -> Result<(), CoordinatorCallError> {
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
    let no_room = started.as_ref().is_err_and(for_want_of_room);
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

/// The first prompt of a task's worker: the brief, and what its phase asks of it (#2814).
/// A later start hears why the last one was sent back, and its plan (FR-045).
pub(crate) fn first_prompt(task: &StoredTask, plan: Option<String>) -> String {
    let mut brief = task.brief.clone();
    if task.attempt > 1 {
        if let Some(note) = &task.reject_note {
            brief.push_str(&format!("\n\nThe user sent the last attempt back: {note}"));
        }
        if let Some(plan) = plan {
            brief.push_str(&format!("\n\nThe plan of the last attempt:\n{plan}"));
        }
    }
    if !task.place_in(Phase::Plan) {
        return brief;
    }
    format!(
        "{}\n\n(Your task is in PLAN: read and explore, then call the MCP tool `record_plan` with \
         your plan before you change code. It answers whether you may go on; a `phase_open` event \
         in your inbox tells you when you had to wait.)",
        brief
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::operations::fixtures::Board;
    use crate::coordination::queue::refusal;

    fn selected() -> [String; 1] {
        ["p".to_owned()]
    }

    #[test]
    fn a_task_of_ones_own_queue_takes_a_place_in_plan_once() {
        let board = Board::new();
        let task = board.task("c1", "one");
        let env = board.coordination.queue_env();
        let start = |coordinator| {
            let started = admit(
                &env,
                coordinator,
                &selected(),
                &task,
                false,
                &mut |_| Ok(()),
            );
            started.map(drop).map_err(|refused| refused.code)
        };
        assert_eq!(start("c2"), Err("unknown_task".to_owned()));
        assert_eq!(start("c1"), Ok(()));
        assert_eq!(board.shown(&task)["phase"], "plan");
        assert_eq!(start("c1"), Err("task_running".to_owned()));
    }

    #[test]
    fn a_task_whose_project_or_start_is_refused_stays_in_todo() {
        let board = Board::new();
        let task = board.task("c1", "one");
        let env = board.coordination.queue_env();
        let missing = || refusal("project_access", "no token");
        let mut judge = |_: &str| Err(missing());
        let refused = admit(&env, "c1", &selected(), &task, false, &mut judge);
        assert_eq!(refused.map(drop), Err(missing()));
        assert_eq!(board.shown(&task)["phase"], "todo");
        claim(&env, "c1", &selected(), &task, false).unwrap();
        let failed = link_start(&env, &task, Err(refusal("start_failed", "no")));
        assert_eq!(failed.unwrap_err().code, "start_failed");
        assert_eq!(board.shown(&task)["phase"], "todo");
    }

    #[test]
    fn a_started_task_is_linked_to_its_unit_and_its_brief_is_typed() {
        use crate::coordination::operations::fixtures::Typist;
        let board = Board::new();
        let (task, unit) = board.worker("one", "s1");
        let env = board.coordination.queue_env();
        let stored = env.queue.get(&task).unwrap().unwrap();
        let (runtime, host) = (tokio::runtime::Runtime::new().unwrap(), Typist::new("s1"));
        let started = Ok((json!({ "ref": "Shop / one" }).to_string(), unit));
        let coordination = &board.coordination;
        let answer = started_on_a_daemon(
            coordination,
            &host,
            runtime.handle(),
            &stored,
            started,
            1_000,
        );
        assert_eq!(answer.unwrap()["unit"], "Shop / one");
        assert!(host.typed()[0].starts_with("s1: go"), "{:?}", host.typed());
    }
}
