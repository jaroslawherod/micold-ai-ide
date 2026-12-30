//! Start a task of a queue (`start_task`, FR-062), for a coordinator that asks and for auto-start:
//! judge the task, what its project gives a worker (#2816) and the project's flow (#3060), take its place
//! on the board and fix the flow with it, start its worker, then link the unit and type the brief; a
//! start that is refused puts the task back into TODO.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::coordination::board::{start_check, MoveCause, Phase};
use micold_core::coordination::coordinator::NamedPicks;
use micold_core::coordination::queue::{start_phase, StartRefusal};
use micold_core::coordination::task_flow::{ContextRepository, TaskContext, FORMAT};
use micold_core::coordination::unit::CoordinatorId;
use micold_core::fleet::daemon_instance::worker_settings::choice;
use micold_core::fleet::daemon_instance::WorkerSettingsSpec;
use micold_core::fleet::store::{StoreError, UnitStore as _};
use micold_core::fleet::worker_file::WorkerFile;
use micold_core::platform::client_api::flow_refusal::{FlowRefusal, FlowUnread};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use micold_core::sessions::session_env::{is_basic, BASICS, PLUGIN_SEED_DIR};
use micold_core::trackers::github::GithubRepo;
use micold_daemon::trackers::github_http::HttpGh;
use serde_json::{json, Value};
use tokio::runtime::Handle;

use super::create_session::project_value;
use super::create_worktree;
use super::workers::session_place;
use crate::access::project_access;
use crate::coordination::board::{change, Projects};
use crate::coordination::coordinator_calls::{display_name, selection_of, CallRefusal, CallerRole};
use crate::coordination::daemons::SendPrompt;
use crate::coordination::flow_program::{Checked, FlowProgram, TIME_LIMIT};
use crate::coordination::flow_source::{at_once, Keeping, Repository, Unread};
use crate::coordination::placing::{candidates_for, placed_of, row_of};
use crate::coordination::pr_watch::source_in;
use crate::coordination::queue::{
    internal, loaded, next_branch, reads_fast_path, refused_start, start_refusal, IssueRead,
    QueueEnv,
};
use crate::coordination::queue_store::StoredTask;
use crate::coordination::service::CoordinationService;
use crate::coordination::task_flows_store::FixedFlow;
use crate::coordination::worker_calls::{accept, judge, untold, Start, Until};
use crate::coordination::{coordinator_calls, worker_diagnostics, worker_settings};
use crate::platform::runtime::Shared;
use crate::workspaces::projects_store::ProjectRow;

/// How long GitHub may take for the issue's labels and the project's flow together (#3060, R4).
const FLOW_LIMIT: Duration = Duration::from_secs(10);
/// What a pod's start keeps of its bound for its place in the cluster, and before that for the check of
/// the flow: a slow GitHub refuses a start for itself, and never reads as a cluster without room.
const FOR_THE_PLACE: Duration = Duration::from_secs(2);
const FOR_THE_CHECK: Duration = Duration::from_secs(1);
/// The variables that a step's command gets from the flow itself (contracts/flow-files.md).
const OF_THE_FLOW: &[&str] = &[
    "MICOLD_FLOW_TASK",
    "MICOLD_FLOW_ISSUE",
    "MICOLD_FLOW_COLUMN",
    "MICOLD_FLOW_BASE",
    "MICOLD_FLOW_HEAD",
    "MICOLD_FLOW_STEP",
    "MICOLD_FLOW_REPOS",
];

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
    let mut spent = Spent::new();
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
                pods.template_and_variables(),
                worker_settings::for_start(&coordination, identity)
            );
            (Some(template), confirmed)
        }
        None => (None, Ok(None)),
    };
    let unread = confirmed.as_ref().err().cloned();
    let settings = confirmed.as_ref().ok().cloned().flatten();
    // A pod's start is answered within its own bound (#2915); on a machine only GitHub's counts.
    let bounds = if template.is_some() {
        Bounds::of_pod(until)
    } else {
        Bounds {
            github: Instant::now() + FLOW_LIMIT,
            check: None,
        }
    };
    let caller = CallerRole::Coordinator(id.clone());
    let (store, judging) = (Arc::clone(&coordination), Arc::clone(shared));
    let named = rows.clone();
    spent.done("cluster");
    let (task, branch, checked, workers) = tokio::task::spawn_blocking(move || {
        let (record, selection) = selection_of(&store, &id, &named)?;
        let env = QueueEnv {
            now,
            ..store.queue_env()
        };
        let coordinator = id.as_str();
        // Read before the claim: it decides the phase whose place is taken (FR-024).
        let issue = reads_fast_path(&store, &task, bounds.github);
        spent.done("labels");
        let mut checked = Vec::new();
        let mut judge_project = |project: &str| {
            let row = row_of(&named, project).ok_or(CallRefusal::NotFound);
            let row = row.map_err(CoordinatorCallError::from)?;
            // What a worker on a machine has is known there alone: the daemon's own allowlist counts.
            let mut variables = None;
            let mut bounds = bounds;
            let mut branches = BTreeMap::new();
            if let Some((template, of_template)) = &template {
                unread.clone().map_or(Ok(()), Err)?;
                let judged = judge(&judging, &store, &named, row, coordinator, *template, until);
                spent.done("access");
                branches = judged?;
                variables = Some(variables_of(row, of_template, settings.as_ref()));
            } else {
                let (base, asked) = (store.github_api(), Instant::now());
                let answered = project_access::repositories(&base, store.tokens(), &named, row);
                spent.done("access");
                checked = answered?;
                let candidates = candidates_for(&judging, &named, project);
                let placed = placed_of(row);
                let access = project_access::project(row, checked.clone(), &candidates, &placed);
                project_access::admit(&access)?;
                // That look has a bound of its own.
                bounds.github += asked.elapsed();
            }
            let of = (&named[..], row);
            Ok(fixed_flow(
                &store,
                of,
                &task,
                &issue,
                variables.as_deref(),
                (&branches, bounds),
                &mut spent,
            )?)
        };
        let claimed = admit(
            &env,
            coordinator,
            &selection,
            &task,
            issue.fast_path,
            &mut judge_project,
        );
        if let Err(refused) = &claimed {
            tracing::warn!(task, code = %refused.code, spent = %spent.laps, "start refused");
        }
        if template.is_some() && claimed.as_ref().is_err_and(for_want_of_room) {
            untold(&store, &task)?;
        }
        store.messages_changed();
        // The default as it is now, not as it was when the task was queued (US3.3).
        let default = store.default_models_for_start().worker;
        let workers = record.choices.workers.or_model(&default);
        let task = claimed?;
        let branch = match store.units.units() {
            Ok(units) => next_branch(&task, &units),
            Err(error) => {
                unclaim(&env, &task.task.id)?;
                return Err(internal(error));
            }
        };
        Ok((task, branch, checked, workers))
    })
    .await
    .map_err(coordinator_calls::internal)??;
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
            let prompt = prompt_of(coordination, task).unwrap_or_else(|error| {
                tracing::warn!(task = id, %error, "queue: the plan and the flow were not read");
                first_prompt(task, None, false)
            });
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

/// Where the time of a start went, for the log of a refused one (#3228).
struct Spent {
    since: Instant,
    laps: String,
}

impl Spent {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            laps: String::new(),
        }
    }

    /// `phase` ends now.
    fn done(&mut self, phase: &str) {
        let took = self.since.elapsed().as_millis();
        self.since = Instant::now();
        let comma = if self.laps.is_empty() { "" } else { ", " };
        self.laps.push_str(&format!("{comma}{phase} {took} ms"));
    }
}

/// Until when a start may read its flow and check it.
#[derive(Debug, Clone, Copy)]
struct Bounds {
    /// GitHub has answered.
    github: Instant,
    /// The check is over, when anything but its own limit bounds it.
    check: Option<Instant>,
}

impl Bounds {
    /// Those of a start in a pod, which is answered by `until`.
    fn of_pod(until: Until) -> Self {
        Self {
            github: until.less(FOR_THE_PLACE + FOR_THE_CHECK),
            check: Some(until.less(FOR_THE_PLACE)),
        }
    }
}

/// The names of the variables that a worker of `row` in a pod has (#3060, FR-021), values never:
/// the basics, what the template sets and its daemon passes on (`session_env::build`), what the image
/// sets of that kind, what a user confirmed for the project's workers, and those of the flow.
fn variables_of(
    row: &ProjectRow,
    of_template: &[String],
    settings: Option<&WorkerSettingsSpec>,
) -> Vec<String> {
    let let_through = of_template
        .iter()
        .filter(|name| is_basic(name) || row.env_allowlist.contains(name));
    let own = BASICS.iter().chain([&PLUGIN_SEED_DIR]).chain(OF_THE_FLOW);
    let own = own.map(|&n| n.to_owned());
    own.chain(let_through.cloned())
        .chain(WorkerFile::of(settings).env.into_keys())
        .collect()
}

/// The flow that `task` of the project `row`, one of `rows`, gets if it starts now, and the facts that go
/// with it (#3060, FR-014, FR-015): the files of the harness repository's default branch, checked.
/// `variables`: the names a worker has, when they are known. `branches`: the default branches that
/// GitHub named to this start already. **Blocking**, not past `bounds`.
fn fixed_flow(
    coordination: &CoordinationService,
    (rows, row): (&[ProjectRow], &ProjectRow),
    task: &str,
    issue: &IssueRead,
    variables: Option<&[String]>,
    (branches, bounds): (&BTreeMap<String, String>, Bounds),
    spent: &mut Spent,
) -> Result<FixedFlow, FlowRefusal> {
    let unreadable = |why: Unread| FlowRefusal::Unreadable {
        reason: why.reason,
        detail: why.detail,
    };
    let labels = issue.labels.clone().map_err(unreadable)?;
    let base = coordination.github_api();
    let of_github = |label: &str| -> Result<(GithubRepo, HttpGh), Unread> {
        let source = source_in(coordination, rows, &row.identity, label);
        let repo = source.repo.ok_or_else(|| Unread {
            reason: FlowUnread::NotOnGithub,
            detail: format!(
                "repository {label} is not on github.com, and only there Micold reads a project's \
                 flow files and default branches"
            ),
        })?;
        let token = source.token.ok_or_else(|| Unread {
            reason: FlowUnread::Refused,
            detail: format!("no saved token reads repository {label}"),
        })?;
        Ok((repo, HttpGh::new(&base, token).until(bounds.github)))
    };
    let repositories = at_once(&row.repositories, |one| {
        // The row's own branch may be that of the repository which was the harness before.
        let known = one.default_branch.as_ref().filter(|b| !b.trim().is_empty());
        let base = match known.or_else(|| branches.get(&one.label)) {
            Some(base) => base.clone(),
            None => {
                let (repo, gh) = of_github(&one.label)?;
                let github = Repository {
                    repo: &repo,
                    gh: &gh,
                };
                github.default_branch()?
            }
        };
        Ok(ContextRepository {
            label: one.label.clone(),
            base,
            harness: one.harness,
        })
    });
    spent.done("default branches");
    let repositories = repositories.map_err(unreadable)?;
    let project = display_name(&row.identity, &row.name);
    let harness = repositories.iter().find(|one| one.harness).ok_or_else(|| {
        unreadable(Unread {
            reason: FlowUnread::NotFound,
            detail: format!("project {project} has no harness repository"),
        })
    })?;
    let (repo, gh) = of_github(&harness.label).map_err(unreadable)?;
    let kept = Keeping {
        gh: &gh,
        kept: &coordination.flow_objects,
    };
    let github = Repository {
        repo: &repo,
        gh: &kept,
    };
    let files = github.files(&harness.base);
    spent.done("files");
    let files = files.map_err(unreadable)?;
    let left = |end: Instant| end.saturating_duration_since(Instant::now());
    let within = bounds.check.map_or(TIME_LIMIT, left);
    let checked = FlowProgram::installed().combine(&files, variables, &project, within);
    spent.done("check");
    let (bundle, flow) = match checked {
        Ok(Checked::Flow(bundle, flow)) => (bundle, flow),
        Ok(Checked::Mistakes(mistakes)) => {
            return Err(FlowRefusal::of_mistakes(files.commit, mistakes))
        }
        Err(detail) => {
            return Err(unreadable(Unread {
                reason: FlowUnread::CheckFailed,
                detail,
            }))
        }
    };
    Ok(FixedFlow {
        harness: harness.label.clone(),
        commit: files.commit,
        framework: flow.framework,
        release: flow.release,
        bundle,
        context: TaskContext {
            format: FORMAT,
            task: task.to_owned(),
            // The claim counts it.
            start: 0,
            issue: issue.issue.clone(),
            labels,
            fast_path: issue.fast_path,
            repositories,
        },
    })
}

/// Why a judge refuses a start: what the coordinator reads, and what of the project's flow the card keeps.
#[derive(Debug, Clone, PartialEq)]
pub struct Refused {
    /// The answer.
    pub error: CoordinatorCallError,
    /// What is wrong with the flow, when that is why.
    pub flow: Option<Box<FlowRefusal>>,
}

impl From<CoordinatorCallError> for Refused {
    fn from(error: CoordinatorCallError) -> Self {
        Self { error, flow: None }
    }
}

impl From<FlowRefusal> for Refused {
    fn from(refused: FlowRefusal) -> Self {
        Self {
            error: CoordinatorCallError::new(refused.code(), refused.message()),
            flow: Some(Box::new(refused)),
        }
    }
}

/// `start_task`'s first half (FR-062, #2814 FR-004): the rules and the free place are judged and
/// the place is taken in one transaction, into PLAN, or into IMPLEMENT for a `fast_path` task, and
/// `flow` is stored as the task's own with it (#3060, FR-015). A task whose project left the selection
/// is BLOCKED for it. Whether it skips PLAN is kept when it is refused: `capacity_free` then names the
/// phase it waits for (FR-016). What other items' moves are to tell is parked.
pub fn claim(
    env: &QueueEnv<'_>,
    coordinator: &str,
    selection: &[String],
    task: &str,
    fast_path: bool,
    flow: FixedFlow,
) -> Result<StoredTask, CoordinatorCallError> {
    take(env, coordinator, selection, task, fast_path, Some(flow))?
        .ok_or_else(|| start_refusal(&StartRefusal::UnknownTask))
}

/// [`claim`], or without a `flow` only its refusal: `None` when the rules would let the task start, which
/// is then as it was, since nobody judged its project yet.
fn take(
    env: &QueueEnv<'_>,
    coordinator: &str,
    selection: &[String],
    task: &str,
    fast_path: bool,
    flow: Option<FixedFlow>,
) -> Result<Option<StoredTask>, CoordinatorCallError> {
    let judged = flow.is_some();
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
        let Some(flow) = flow else {
            return Ok(());
        };
        let cause = if fast_path {
            MoveCause::FastPath
        } else {
            MoveCause::Started
        };
        board.enter(task, target, cause, env.now);
        board.fix_flow(task, flow);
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
        Ok(()) if judged => env
            .queue
            .clear_capacity_refused(coordinator)
            .map_err(internal)?,
        _ => {}
    }
    claimed.map_err(|refused| refused_start(refused, &done.after))?;
    Ok(done.after.task(task).filter(|_| judged).cloned())
}

/// `start_task`'s way in (#2816, FR-008, FR-010): the queue's rules, then `judge` on the task's
/// project, then [`claim`] with the flow it fixed. `judge` may take as long as GitHub does, so no place
/// is held meanwhile and `claim` judges the rules again. What the project misses, and what is wrong with
/// its flow, is kept on the task until a later start; only a refusal for a full board comes after it.
pub fn admit(
    env: &QueueEnv<'_>,
    coordinator: &str,
    selection: &[String],
    task: &str,
    fast_path: bool,
    judge: &mut dyn FnMut(&str) -> Result<FixedFlow, Refused>,
) -> Result<StoredTask, CoordinatorCallError> {
    let mut board = loaded(env)?;
    board.reselected(task, selection);
    let target = start_phase(fast_path);
    let refused = match start_check(&board.board, coordinator, task, selection, target) {
        Ok(_) | Err(StartRefusal::NoCapacity { .. } | StartRefusal::KeptForFirst { .. }) => false,
        Err(_) => true,
    };
    let mine = |t: &&StoredTask| t.task.coordinator == coordinator;
    let project = board.task(task).filter(mine).map(|t| &t.task.project);
    let access = |refused: Option<&CoordinatorCallError>| {
        let access = refused.and_then(|r| r.access.as_ref());
        env.queue.set_start_refusal(task, access).map_err(internal)
    };
    let mut flow_refused = false;
    let mut start = || {
        if refused {
            if project.is_some() {
                access(None)?;
            }
            // The rules refuse it as the board stands: `take` says why, and blocks what is to be blocked.
            // When it does not, the board moved in between, and the task is judged as any other (#3060, R5).
            take(env, coordinator, selection, task, fast_path, None)?;
        }
        let project = project.ok_or_else(|| start_refusal(&StartRefusal::UnknownTask))?;
        match judge(project) {
            Ok(flow) => {
                access(None)?;
                env.queue.set_flow_refusal(task, None).map_err(internal)?;
                claim(env, coordinator, selection, task, fast_path, flow)
            }
            Err(Refused { error, flow }) => {
                access(Some(&error))?;
                if let Some(flow) = flow {
                    flow_refused = true;
                    // Its files do not change by trying again: auto-start and a mark that it runs first
                    // leave it until its coordinator acts (FR-013's rule, FR-022).
                    let kept = env.queue.set_flow_refusal(task, Some(&flow));
                    kept.map_err(internal)?;
                    env.queue.set_held(task, true).map_err(internal)?;
                }
                Err(error)
            }
        }
    };
    let mut started = start();
    // The coordinator acted on its task: auto-start may try it again (#2910). Only now, or it could take
    // a held task while this start is still judged, and this one would be refused as already started.
    if project.is_some() && !flow_refused {
        env.queue.set_held(task, false).map_err(internal)?;
        // The claim read the task before this.
        if let Ok(started) = &mut started {
            started.held = false;
        }
    }
    started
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

/// The first prompt of `task`'s worker, with what is stored of its last plan and of its flow.
pub(crate) fn prompt_of(
    coordination: &CoordinationService,
    task: &StoredTask,
) -> Result<String, StoreError> {
    let plan = coordination.queue.plan(&task.task.id)?;
    let by_flow = coordination.flows.leads(&task.task.id)?;
    Ok(first_prompt(task, plan.map(|(plan, _)| plan), by_flow))
}

/// The brief, and what its phase asks of the worker (#2814), unless its flow says that (#3060 FR-018).
/// A later start hears why the last one was sent back, and its plan (FR-045).
fn first_prompt(task: &StoredTask, plan: Option<String>, by_flow: bool) -> String {
    let mut brief = task.brief.clone();
    if task.attempt > 1 {
        if let Some(note) = &task.reject_note {
            brief.push_str(&format!("\n\nThe user sent the last attempt back: {note}"));
        }
        if let Some(plan) = plan {
            brief.push_str(&format!("\n\nThe plan of the last attempt:\n{plan}"));
        }
    }
    if by_flow || !task.place_in(Phase::Plan) {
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
    use crate::coordination::operations::auto_start::first_start_next;
    use crate::coordination::operations::fixtures::{askers, Board};
    use crate::coordination::operations::run_task_first;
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
            let started = admit(&env, coordinator, &selected(), &task, false, &mut |_| {
                Ok(FixedFlow::of_a_test())
            });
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
        let mut judge = |_: &str| Err(missing().into());
        let refused = admit(&env, "c1", &selected(), &task, false, &mut judge);
        assert_eq!(refused.map(drop), Err(missing()));
        assert_eq!(board.shown(&task)["phase"], "todo");
        claim(
            &env,
            "c1",
            &selected(),
            &task,
            false,
            FixedFlow::of_a_test(),
        )
        .unwrap();
        let failed = link_start(&env, &task, Err(refusal("start_failed", "no")));
        assert_eq!(failed.unwrap_err().code, "start_failed");
        assert_eq!(board.shown(&task)["phase"], "todo");
    }

    /// Research R5: a start that the queue's rules let through although they refused it a moment ago was
    /// judged by nobody, so it takes no place and gets no flow; the caller judges it then.
    #[test]
    fn a_task_that_nobody_judged_is_not_started() {
        let board = Board::new();
        let task = board.task("c1", "one");
        let env = board.coordination.queue_env();
        let taken = |flow| take(&env, "c1", &selected(), &task, false, flow);
        assert_eq!(taken(None).unwrap().map(|t| t.task.id), None);
        assert_eq!(board.shown(&task)["phase"], "todo");
        assert!(taken(Some(FixedFlow::of_a_test())).unwrap().is_some());
        assert_eq!(taken(None).unwrap_err().code, "task_running");
    }

    /// FR-020, FR-022: what is wrong with the flow stays on the task, which nobody starts by himself then,
    /// until a judge lets it pass.
    #[test]
    fn a_flow_that_refuses_a_start_is_kept_until_one_is_let_through() {
        let board = Board::new();
        let task = board.task("c1", "one");
        let env = board.coordination.queue_env();
        let unread = FlowRefusal::Unreadable {
            reason: FlowUnread::NoAnswer,
            detail: "the branch main of github.com/o/r: no answer".to_owned(),
        };
        let start = |judge: &mut dyn FnMut(&str) -> Result<FixedFlow, Refused>| {
            admit(&env, "c1", &selected(), &task, false, judge)
        };
        let kept = || {
            let stored = env.queue.get(&task).unwrap().unwrap();
            (stored.flow_refusal, stored.held)
        };
        let refused = start(&mut |_| Err(unread.clone().into())).unwrap_err();
        assert_eq!(refused.code, "flow_unreadable");
        assert_eq!(kept(), (Some(unread.clone()), true));
        // One that never came to the flow says nothing about it.
        start(&mut |_| Err(refusal("project_access", "no token").into())).unwrap_err();
        assert_eq!(kept(), (Some(unread), false));
        start(&mut |_| Ok(FixedFlow::of_a_test())).unwrap();
        assert_eq!(kept(), (None, false));
    }

    #[test]
    fn a_held_task_is_not_auto_started_while_its_coordinator_starts_it() {
        let board = Board::new();
        let task = board.task("c1", "one");
        let env = board.coordination.queue_env();
        run_task_first::run(&env, &askers()[0], &task, &[]).unwrap();
        let next = || first_start_next(&env, &["c1".to_owned()]).unwrap();
        env.queue.set_held(&task, true).unwrap();
        let refused = admit(&env, "c1", &selected(), &task, false, &mut |_| {
            assert_eq!(next(), None);
            Err(refusal("project_access", "no token").into())
        });
        assert_eq!(refused.unwrap_err().code, "project_access");
        assert!(next().is_some(), "it may be tried again");
    }

    /// A start in a pod keeps time for the check and for its place, however long GitHub takes.
    #[test]
    fn a_slow_github_leaves_a_pod_its_check_and_its_place() {
        let until = Until::of_start();
        let bounds = Bounds::of_pod(until);
        let check = bounds.check.unwrap();
        assert_eq!(check - bounds.github, FOR_THE_CHECK);
        assert_eq!(until.less(Duration::ZERO) - check, FOR_THE_PLACE);
        // GitHub answers in time for the 5 s of SC-008.
        assert!(bounds.github - Instant::now() > Duration::from_secs(4));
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
