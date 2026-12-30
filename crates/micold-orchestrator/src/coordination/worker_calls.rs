//! A coordinator's calls about workers in pods of their own (#2915, plan *Design* 2 and 3): a start
//! is judged, takes its place and is answered at once; the driver ([`super::worker_pods`]) does the
//! rest. A start that is under way is cancelled here.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::access::worker_access::{ProjectAccess, RepositoryAccess};
use micold_core::coordination::last_size;
use micold_core::coordination::board::Pool;
use micold_core::coordination::board::{Ending, MoveCause, Phase, StartRefusal};
use micold_core::coordination::child_state::ChildState;
use micold_core::coordination::coordinator::WorkerSession;
use micold_core::coordination::coordinator_pod::TemplateSeen;
use micold_core::coordination::placement::Candidate;
use micold_core::coordination::places::{Asks, Book, Refused};
use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::coordination::worker_place::PodAt;
use micold_core::coordination::worker_pod::{
    Accepted, Ended, WorkerCause, WorkerRecord, WorkerState,
};
use micold_core::fleet::store::UnitStore as _;
use micold_core::platform::client_api::messages::{
    ChildRow, ComingBack, WithoutPod, WorkerPodState, WorkerPodView,
};
use micold_core::platform::mcp::peer::split_project_ref;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use micold_core::workspaces::project_identity::ProjectIdentity;
use serde_json::json;

use super::beside_store::Beside;
use super::board::{change_beside, Projects};
use super::coordinator_calls::{display_name, names_project};
use super::messages::Pointer;
use super::placing::placed_of;
use super::queue::{internal, refusal, start_refusal};
use super::worker_pods::{clone_source, give_back, start_failed, WorkerPods};
use super::worker_pods_store::{Inserted, PodWrite};
use crate::access::project_access;
use crate::coordination::service::CoordinationService;
use crate::platform::runtime::Shared;
use crate::workspaces::projects_store::ProjectRow;

/// How long GitHub may take to answer for a start.
const ACCESS_LIMIT: Duration = Duration::from_secs(5);
/// How long all that a start waits for may take together. The rest of the 10 s in which it is
/// answered (FR-007, FR-012) is for the store, and for giving back what it claimed.
const START_LIMIT: Duration = Duration::from_secs(8);
/// How long `close_unit` and `delete_worktree` wait for what becomes of the pod: the call is
/// answered within 10 s (FR-033).
const OUTCOME_LIMIT: Duration = Duration::from_secs(8);
/// How often they look.
const OUTCOME_LOOK: Duration = Duration::from_millis(100);
/// How often a cancel judges a row that a start changes under it.
const CANCEL_TRIES: usize = 10;

/// The tools that need the session of the worker they name.
const SESSION_TOOLS: &[&str] = &[
    "create_session",
    "start_session",
    "get_session",
    "read_session_output",
    "send_session_input",
];

/// Until when a start may wait: one bound over the template, GitHub, the place and the cluster, each
/// of which has its own too.
#[derive(Debug, Clone, Copy)]
pub(super) struct Until(Instant);

impl Until {
    /// The bound of a call that begins now.
    pub(super) fn of_start() -> Self {
        Self(Instant::now() + START_LIMIT)
    }

    /// `limit`, or what is left when that is less.
    pub(super) fn at_most(self, limit: Duration) -> Duration {
        limit.min(self.0.saturating_duration_since(Instant::now()))
    }

    /// The end of what leaves `reserved` of the bound to what comes after it.
    pub(super) fn less(self, reserved: Duration) -> Instant {
        self.0.checked_sub(reserved).unwrap_or(self.0)
    }
}

/// Neither the template nor the cluster says how much room there is.
pub(super) fn unreadable() -> CoordinatorCallError {
    refusal(
        "no_capacity",
        "how much room there is for workers could not be read: try again later",
    )
}

/// Whether work on `row` may start in a pod of its own for `coordinator` (plan *Design* 2, 1 and
/// 2); the default branches that GitHub named meanwhile. **Blocking**, as long as GitHub takes, but
/// not past `until`.
pub(super) fn judge(
    shared: &Shared,
    coordination: &CoordinationService,
    rows: &[ProjectRow],
    row: &ProjectRow,
    coordinator: &str,
    template: TemplateSeen,
    until: Until,
) -> Result<BTreeMap<String, String>, CoordinatorCallError> {
    one_of_its_own(row)?;
    let branches = project_access::Branches::default();
    let repositories: Vec<RepositoryAccess> = project_access::repositories_within(
        &coordination.github_api(),
        coordination.tokens(),
        rows,
        row,
        until.at_most(ACCESS_LIMIT),
        &branches,
    )?;
    startable(
        row,
        &access(shared, coordination, row, coordinator, repositories),
        template,
    )?;
    let named = branches.lock().unwrap_or_else(|e| e.into_inner()).clone();
    Ok(named)
}

/// Refuses `row` unless its one repository is the project's own: a pod is made for work on one
/// repository, not for a workspace over several (#2816) yet.
fn one_of_its_own(row: &ProjectRow) -> Result<(), CoordinatorCallError> {
    let project = display_name(&row.identity, &row.name);
    let of_url = |url: &String| ProjectIdentity::from_remote_url(url);
    let why = match &row.repositories[..] {
        [_, _, ..] => format!(
            "project {project} has several repositories; a worker in a pod of its own cannot work \
             over several repositories yet"
        ),
        [one]
            if one
                .url
                .as_ref()
                .and_then(of_url)
                .is_some_and(|of_url| of_url.as_str() != row.identity) =>
        {
            format!(
                "repository {} is not the one project {project} was made for; a worker in a pod of \
                 its own cannot work on it yet",
                one.label
            )
        }
        _ => return Ok(()),
    };
    Err(refusal("several_repositories", why))
}

/// What `row` has for work in a pod of its own for `coordinator`: its `repositories`, and an author.
fn access(
    shared: &Shared,
    coordination: &CoordinationService,
    row: &ProjectRow,
    coordinator: &str,
    repositories: Vec<RepositoryAccess>,
) -> ProjectAccess {
    let placed = placed_of(row);
    // Its daemon is made from the same template as the coordinator's, so it has the same author.
    let like = Candidate {
        daemon: String::new(),
        healthy: true,
        current_version: true,
        headroom: true,
        load: 0,
        placements: placed.iter().map(|r| r.id.clone()).collect(),
        clonable: Default::default(),
        git_author: author_beside(shared, coordination, coordinator),
    };
    project_access::project(row, repositories, &[like], &placed)
}

/// Whether a worker on `row` can be made from the template, with what `access` has.
fn startable(
    row: &ProjectRow,
    access: &ProjectAccess,
    template: TemplateSeen,
) -> Result<(), CoordinatorCallError> {
    project_access::admit(access)?;
    let placed = placed_of(row);
    if let Some(without) = placed.iter().find(|r| clone_source(row, r).is_none()) {
        return Err(refusal(
            "no_repository_url",
            format!(
                "repository {} has no URL that a new worker can clone: the project needs a \
                 github.com URL for it",
                without.label
            ),
        ));
    }
    match template {
        TemplateSeen::Ready => Ok(()),
        TemplateSeen::NotRead => Err(unreadable()),
        TemplateSeen::Missing => Err(refusal(
            "no_template",
            "the template that workers' pods are made from is missing or not usable: the owner \
             of the installation has to repair it",
        )),
        TemplateSeen::Keep => Err(refusal(
            "retention_keep",
            "the template keeps the volumes of removed pods, which workers' pods cannot have: the \
             owner of the installation has to change it",
        )),
    }
}

/// Whether the daemon that `coordinator` runs on has a git author; `None` when it is not known.
fn author_beside(
    shared: &Shared,
    coordination: &CoordinationService,
    coordinator: &str,
) -> Option<bool> {
    let row = coordination.coordinator_runtime.get(coordinator).ok()??;
    let daemon = row.instance?;
    let views = shared.facts().views(&shared.registry(), shared.now());
    let view = views.into_iter().find(|v| v.daemon.as_str() == daemon)?;
    Some(view.facts?.git_author)
}

/// A start that was judged.
pub(super) struct Start {
    /// The coordinator.
    pub(super) coordinator: String,
    /// The project's identity.
    pub(super) project: String,
    /// The branch, which names the worktree too.
    pub(super) branch: String,
    /// The claimed task, for `start_task`.
    pub(super) task: Option<String>,
    /// How its session starts (#2811).
    pub(super) session: WorkerSession,
    /// Until when its call may wait.
    pub(super) until: Until,
}

/// Take a place for `start` and answer; what it claimed is given back when there is none (plan
/// *Design* 2, 4 and 5).
pub(super) async fn accept(
    pods: &Arc<WorkerPods>,
    coordination: &Arc<CoordinationService>,
    start: Start,
) -> Result<(), CoordinatorCallError> {
    let (task, until) = (start.task.clone(), start.until);
    let row = WorkerRecord::accepted(
        Accepted {
            unit: uuid::Uuid::new_v4().to_string(),
            coordinator: start.coordinator,
            project: start.project,
            worktree: start.branch.clone(),
            branch: start.branch,
            has_prompt: start.task.is_some(),
            task: start.task,
            start_id: uuid::Uuid::new_v4().to_string(),
            session: start.session,
        },
        coordination.now(),
    );
    let (refused, back) = match pods.place(row, until).await {
        Ok(Inserted::Done) => return Ok(()),
        Ok(Inserted::NoPlace(why)) => (no_place(why, task.is_some()), Back::NoRoom),
        Ok(Inserted::KeptForFirst(title)) => {
            let of_task = task.is_some();
            (super::queue::kept_refusal(&title, of_task), Back::NoRoom)
        }
        Ok(Inserted::UnknownProject) => (
            refusal("not_found", "the project is not registered any more"),
            Back::Failed,
        ),
        Ok(Inserted::CoordinatorRemoved) => (
            refusal(
                "removed",
                "this coordinator is being removed: it starts no work, and none stays queued",
            ),
            Back::Cancelled,
        ),
        Err(error) if error.code == "no_capacity" => (error, Back::NoRoom),
        Err(error) => (error, Back::Failed),
    };
    if let Some(task) = task {
        // Without it the task would hold its slot, and nobody be told of it, until a restart.
        pods.until_stored(move |coordination| undo(coordination, &task, back))
            .await;
    }
    Err(refused)
}

/// Where the task of a start without a place goes.
#[derive(Clone, Copy)]
enum Back {
    NoRoom,
    Failed,
    Cancelled,
}

fn undo(
    coordination: &CoordinationService,
    task: &str,
    back: Back,
) -> Result<(), CoordinatorCallError> {
    if coordination
        .worker_pods
        .starting(task)
        .map_err(internal)?
        .is_some()
    {
        // Moved back and started again before this was stored. The row of an earlier attempt, whose
        // pod is not gone yet, says nothing of this one.
        return Ok(());
    }
    let env = coordination.queue_env();
    let now = env.now;
    give_back(&env, task, |board| {
        let started = board
            .task(task)
            .is_some_and(|t| t.is_open() && t.unit.is_none());
        let queued = board.task(task).is_some_and(|t| t.place_in(Phase::Todo));
        match back {
            Back::Cancelled if started => {
                board.end(task, Ending::Cancelled, MoveCause::CoordinatorRemoved);
            }
            Back::NoRoom if started && !queued => {
                board.enter(task, Phase::Todo, MoveCause::NoRoom, now);
            }
            Back::Failed if started && !queued => {
                board.enter(task, Phase::Todo, MoveCause::StartFailed, now);
            }
            _ => {}
        }
    })
}

/// A start of `task` was refused for want of room before it was claimed: its coordinator is told
/// when there is some. **Blocking.**
pub(super) fn untold(
    coordination: &CoordinationService,
    task: &str,
) -> Result<(), CoordinatorCallError> {
    give_back(&coordination.queue_env(), task, |_| ())
}

/// The places as a coordinator's question about a project reads them.
pub(crate) struct Room {
    template: TemplateSeen,
    /// `None` when they could not be read.
    book: Option<Book>,
}

impl Room {
    /// What there is now.
    pub(super) async fn read(pods: &WorkerPods, coordination: &Arc<CoordinationService>) -> Self {
        let template = pods.template().await;
        let cluster = pods.cluster().await;
        let store = Arc::clone(coordination);
        let book = match cluster {
            Ok(cluster) => {
                tokio::task::spawn_blocking(move || store.worker_pods.book(&cluster).ok())
                    .await
                    .ok()
                    .flatten()
            }
            Err(_) => None,
        };
        Self { template, book }
    }

    /// `answer` to `start_capacity` with the places in it.
    pub(super) fn shown(&self, answer: &mut serde_json::Value) {
        let Some(book) = &self.book else { return };
        answer["places"] = serde_json::json!({ "limit": book.limit, "taken": book.taken() });
        if book.hold() {
            answer["hold"] = HOLD.into();
        }
    }

    /// Whether `start_task` would start work on `row` for `coordinator` now, judged as that does,
    /// with what the project has. **Blocking.**
    pub(super) fn judge(
        &self,
        shared: &Shared,
        coordination: &CoordinationService,
        row: &ProjectRow,
        coordinator: &str,
        repositories: Vec<RepositoryAccess>,
        full: impl FnOnce() -> Result<(), CoordinatorCallError>,
    ) -> (ProjectAccess, Result<(), CoordinatorCallError>) {
        let access = access(shared, coordination, row, coordinator, repositories);
        let judged = one_of_its_own(row)
            .and_then(|()| startable(row, &access, self.template))
            .and_then(|()| full())
            .and_then(|()| {
                let kept = super::queue::kept_host_room(&coordination.queue_env(), None)?;
                if let Some(title) = kept.get(&Pool::Pods) {
                    return Err(super::queue::kept_refusal(title, false));
                }
                let book = self.book.as_ref().ok_or_else(unreadable)?;
                book.judge(Asks::Worker { first: false })
                    .map_err(|why| no_place(why, false))
            });
        (access, judged)
    }
}

/// Why no worker starts although there are places.
const HOLD: &str = "a coordinator is waiting for room";

fn no_place(why: Refused, of_task: bool) -> CoordinatorCallError {
    let why = match why {
        Refused::Full { limit } => {
            format!("all {limit} places for daemons are taken (maxInstances of the DaemonTemplate)")
        }
        Refused::Hold => HOLD.to_owned(),
        Refused::ComesBack => "the free places are kept for workers that come back".to_owned(),
    };
    let next = if of_task {
        "you are told when to try again"
    } else {
        "try again later"
    };
    refusal("no_capacity", format!("{why}: {next}"))
}

/// Whether `target` names a row: by `project / worktree` or by its unit's id.
fn names<'a>(rows: &'a [ProjectRow], target: &'a str) -> impl Fn(&WorkerRecord) -> bool + 'a {
    let place = place_of(rows, target);
    move |row| match place {
        Some(place) => (row.project.as_str(), row.worktree.as_str()) == place,
        None => row.unit == target,
    }
}

/// Whether `target` names a unit: as [`names`] says, or by its session.
pub(super) fn names_unit<'a>(
    rows: &'a [ProjectRow],
    target: &'a str,
) -> impl Fn(&StoredUnit) -> bool + 'a {
    let place = place_of(rows, target);
    move |unit| match place {
        Some(place) => (&*unit.record.project, &*unit.record.worktree) == place,
        None => unit.record.id.as_str() == target || unit.session_id.as_deref() == Some(target),
    }
}

/// The project's id and the worktree that `target`, a `project / worktree`, names.
fn place_of<'a>(rows: &'a [ProjectRow], target: &'a str) -> Option<(&'a str, &'a str)> {
    split_project_ref(target).map(|(project, worktree)| {
        let identity = rows
            .iter()
            .find(|r| names_project(&r.identity, &r.name, project))
            .map_or(project, |r| r.identity.as_str());
        (identity, worktree)
    })
}

/// The worker of `coordinator` whose start is under way and that `target` names: by
/// `project / worktree` or by its unit's id. **Blocking.**
pub(super) fn starting(
    coordination: &CoordinationService,
    rows: &[ProjectRow],
    coordinator: &str,
    target: &str,
) -> Result<Option<WorkerRecord>, CoordinatorCallError> {
    let is_it = names(rows, target);
    let all = coordination.worker_pods.list().map_err(internal)?;
    Ok(all.into_iter().find(|row| {
        row.state == WorkerState::Starting && row.coordinator == coordinator && is_it(row)
    }))
}

/// The worker in a pod that `coordinator` names with `target`, whatever its state: by
/// `project / worktree`, by its unit's id or by its session. Of two the one that is not over.
/// **Blocking.**
pub(super) fn named(
    coordination: &CoordinationService,
    rows: &[ProjectRow],
    coordinator: &str,
    target: &str,
) -> Result<Option<WorkerRecord>, CoordinatorCallError> {
    let units = coordination.units.units().map_err(internal)?;
    let by_session = units
        .iter()
        .find(|u| u.session_id.as_deref() == Some(target))
        .map(|u| u.record.id.as_str());
    let is_it = names(rows, by_session.unwrap_or(target));
    let mut all = coordination.worker_pods.list().map_err(internal)?;
    all.retain(|row| row.coordinator == coordinator && is_it(row));
    all.sort_by_key(|row| (row.over.is_some(), std::cmp::Reverse(row.created_at)));
    Ok(all.into_iter().next())
}

/// `tool` of `coordinator` when it names a worker whose start is under way: `close_unit`,
/// `delete_worktree` and `cancel_task` end the start, and what needs its session is refused.
/// `None` when it is about something else. **Blocking.**
pub(super) fn serve_starting(
    coordination: &CoordinationService,
    rows: &[ProjectRow],
    coordinator: &str,
    tool: &str,
    args: &str,
) -> Result<Option<(String, Vec<Pointer>)>, CoordinatorCallError> {
    let ends = matches!(tool, "close_unit" | "delete_worktree" | "cancel_task");
    if !ends && !SESSION_TOOLS.contains(&tool) {
        return Ok(None);
    }
    let args: serde_json::Value = serde_json::from_str(args).unwrap_or_default();
    let text = |name: &str| args.get(name).and_then(serde_json::Value::as_str);
    let found = if tool == "cancel_task" {
        let of_task = |task| coordination.worker_pods.starting(task).map_err(internal);
        text("task")
            .map(of_task)
            .transpose()?
            .flatten()
            .filter(|row| row.coordinator == coordinator)
    } else {
        let target = text("ref").or_else(|| text("session"));
        target
            .map(|target| starting(coordination, rows, coordinator, target))
            .transpose()?
            .flatten()
    };
    let Some(row) = found else {
        return Ok(None);
    };
    let at = super::worker_pods::ref_of(coordination, &row);
    if !ends {
        return Err(refusal(
            "starting",
            format!(
                "the worker of {at} is starting: a worker_started event tells you when it runs"
            ),
        ));
    }
    let end = if tool == "delete_worktree" {
        Ended::Deleted
    } else {
        Ended::Closed
    };
    let task = row.task.clone();
    let pointers = cancel(coordination, row, end, false)?;
    let answer = if tool == "cancel_task" {
        serde_json::json!({ "task": task, "state": "cancelled" })
    } else {
        serde_json::json!({ "ref": at, "state": "cancelled" })
    };
    Ok(Some((answer.to_string(), pointers)))
}

/// End the start of `row` (FR-011): its row, its item and, when a user asked, its message change
/// together; the driver takes its pod away. The pointers to type. **Blocking.**
pub(super) fn cancel(
    coordination: &CoordinationService,
    mut row: WorkerRecord,
    end: Ended,
    by_user: bool,
) -> Result<Vec<Pointer>, CoordinatorCallError> {
    let env = coordination.queue_env();
    for _ in 0..CANCEL_TRIES {
        let ended = Some(&row)
            .filter(|row| row.state == WorkerState::Starting)
            .and_then(|row| row.ended(end.clone(), env.now));
        let Some(ended) = ended else {
            break;
        };
        let mut beside = Beside {
            pods: vec![PodWrite::put(&row, ended.clone())],
            ..Beside::default()
        };
        if by_user {
            let message = start_failed(coordination, &ended, "cancelled by the user");
            beside.messages.push(message);
        }
        let task = row.task.clone();
        let stored = change_beside(&env, &Projects::default(), None, &beside, None, |board| {
            let open = |task: &str| {
                board
                    .task(task)
                    .is_some_and(|t| t.is_open() && t.unit.is_none())
            };
            if let Some(task) = task.as_deref().filter(|task| open(task)) {
                board.end(task, Ending::Cancelled, MoveCause::StartCancelled);
            }
        })?;
        if let Some(((), pointers)) = stored {
            if let Some(pods) = coordination.worker_service() {
                if let Some(instance) = &ended.instance {
                    pods.cancel_start(instance);
                }
                pods.drive(&ended.unit);
            }
            return Ok(pointers);
        }
        // The start went on meanwhile: judge the row as it is now.
        match coordination.worker_pods.get(&row.unit).map_err(internal)? {
            Some(now) => row = now,
            None => break,
        }
    }
    Err(start_refusal(&StartRefusal::TaskRunning))
}

/// The worker that `args` name as `ref` or as `session` ([`named`]), off the runtime.
pub(super) async fn worker_named(
    coordination: &Arc<CoordinationService>,
    rows: &[ProjectRow],
    coordinator: &str,
    args: &str,
) -> Result<Option<WorkerRecord>, CoordinatorCallError> {
    let (coordination, rows) = (Arc::clone(coordination), rows.to_vec());
    let args: serde_json::Value = serde_json::from_str(args).unwrap_or_default();
    let text = |name: &str| args.get(name).and_then(serde_json::Value::as_str);
    let Some(target) = text("ref").or_else(|| text("session")).map(str::to_owned) else {
        return Ok(None);
    };
    let coordinator = coordinator.to_owned();
    tokio::task::spawn_blocking(move || named(&coordination, &rows, &coordinator, &target))
        .await
        .map_err(internal)?
}

/// `args` of `close_unit` with the unit of `row` where they name it by `project / worktree`, as
/// `start_task` answers and `worker_started` tells it.
pub(super) fn naming_unit(args: String, row: &WorkerRecord) -> String {
    let named: serde_json::Value = serde_json::from_str(&args).unwrap_or_default();
    let by_ref = named["session"].as_str().and_then(split_project_ref);
    if by_ref.is_none() {
        return args;
    }
    serde_json::json!({ "session": row.unit }).to_string()
}

/// `delete_worktree` of the worker of `row` (FR-033): its session ends at once and its work is
/// checked; the worktree goes with the pod, or stays with it.
pub(super) async fn delete(
    pods: &Arc<WorkerPods>,
    coordination: &Arc<CoordinationService>,
    row: WorkerRecord,
) -> Result<serde_json::Value, CoordinatorCallError> {
    let unit = row.unit.clone();
    let store = Arc::clone(coordination);
    let at = tokio::task::spawn_blocking(move || {
        delete_row(&store, &row)?;
        Ok::<_, CoordinatorCallError>(super::worker_pods::ref_of(&store, &row))
    })
    .await
    .map_err(internal)??;
    let mut answer = outcome(pods, coordination, &unit).await?;
    answer["ref"] = at.into();
    Ok(answer)
}

fn delete_row(
    coordination: &CoordinationService,
    row: &WorkerRecord,
) -> Result<(), CoordinatorCallError> {
    let env = coordination.queue_env();
    let mut row = Some(row.clone());
    for _ in 0..CANCEL_TRIES {
        // One that is released already, or gone, is as good as deleted.
        let Some(now) = row else { return Ok(()) };
        let Some(ended) = now.ended(Ended::Deleted, env.now) else {
            return Ok(());
        };
        let beside = Beside {
            pods: vec![PodWrite::put(&now, ended)],
            ..Beside::default()
        };
        let stored = change_beside(&env, &Projects::default(), None, &beside, None, |_| ())?;
        if stored.is_some() {
            return stop_deleted(coordination, &now.unit);
        }
        row = coordination.worker_pods.get(&now.unit).map_err(internal)?;
    }
    Err(refusal(
        "busy",
        "the worker's pod is changing: try again in a moment",
    ))
}

/// The unit of a worker whose worktree was deleted ends, as one does whose worktree is removed.
/// **Blocking.**
pub(super) fn stop_deleted(
    coordination: &CoordinationService,
    unit: &str,
) -> Result<(), CoordinatorCallError> {
    let units = coordination.units.units().map_err(internal)?;
    let live = |u: &&StoredUnit| {
        u.record.id.as_str() == unit
            && !matches!(u.record.state, UnitState::Done | UnitState::Stopped)
    };
    if let Some(unit) = units.iter().find(live) {
        let env = coordination.queue_env();
        super::messages::session_ended(&env.message_env(), unit, UnitState::Stopped)?;
    }
    Ok(())
}

/// What becomes of the pod of `unit`, which is over, as far as it shows in time: `released`, `kept`
/// with what is unsaved, or `checking`.
pub(super) async fn outcome(
    pods: &Arc<WorkerPods>,
    coordination: &Arc<CoordinationService>,
    unit: &str,
) -> Result<serde_json::Value, CoordinatorCallError> {
    let until = tokio::time::Instant::now() + OUTCOME_LIMIT;
    pods.drive(unit);
    loop {
        let (store, id) = (Arc::clone(coordination), unit.to_owned());
        let row = tokio::task::spawn_blocking(move || store.worker_pods.get(&id))
            .await
            .map_err(internal)?
            .map_err(internal)?;
        match row {
            None => return Ok(json!({ "state": "released" })),
            Some(row) if row.state == WorkerState::Releasing => return Ok(released(&row)),
            Some(WorkerRecord {
                state: WorkerState::Kept,
                unsaved: Some(left),
                ..
            }) => {
                let left: serde_json::Value = serde_json::from_str(&left).unwrap_or_default();
                return Ok(json!({ "state": "kept", "unsaved": left }));
            }
            Some(_) if tokio::time::Instant::now() >= until => {
                return Ok(json!({ "state": "checking" }))
            }
            Some(_) => tokio::time::sleep(OUTCOME_LOOK).await,
        }
    }
}

/// What is told of the pod of `row`, which is on its way out: also that its work went with its
/// volume, which no message tells of a unit that is over.
fn released(row: &WorkerRecord) -> serde_json::Value {
    let mut answer = json!({ "state": "released" });
    if row.cause.as_deref() == Some(WorkerCause::Lost.key()) {
        answer["lost"] = json!("its workspace is gone: its work that was not pushed is lost");
    }
    answer
}

/// The pod of `row` as the client sees it.
pub(super) fn pod_view(row: &WorkerRecord) -> WorkerPodView {
    let state = match row.state {
        WorkerState::Starting => WorkerPodState::Starting,
        WorkerState::Running => WorkerPodState::Running,
        WorkerState::Unreachable => WorkerPodState::Unreachable,
        WorkerState::Checking => WorkerPodState::Checking,
        WorkerState::Kept => WorkerPodState::Kept,
        WorkerState::Releasing => WorkerPodState::Releasing,
    };
    let starting = row.state == WorkerState::Starting;
    let kept = row.state == WorkerState::Kept;
    let unreachable = row.state == WorkerState::Unreachable;
    // Of a unit that is over too: its row says that the work is gone (FR-024).
    let lost = row.cause.as_deref() == Some(WorkerCause::Lost.key());
    let not_resumed = row.cause.as_deref() == Some(WorkerCause::NotResumed.key());
    let without_pod = without_pod(row);
    let away = without_pod.is_some();
    let says = starting || unreachable || lost || not_resumed || away;
    let unsaved = row.unsaved.as_deref().filter(|_| kept || away);
    WorkerPodView {
        state,
        attempt: (starting && row.attempts > 0).then_some(row.attempts + 1),
        cause: row.cause.clone().filter(|_| says),
        cause_detail: row.cause_detail.clone().filter(|_| says),
        unsaved: unsaved.and_then(|text| serde_json::from_str(text).ok()),
        can_discard: kept || unreachable,
        without_pod,
        last_size: last_size::view(row),
    }
}

/// What is shown of a worker whose pod is given back or comes back; one that is on its way out, or
/// may be thrown away with its files, has none of it.
pub(super) fn without_pod(row: &WorkerRecord) -> Option<WithoutPod> {
    if !row.is_without_pod() || row.state == WorkerState::Releasing {
        return None;
    }
    let waits_for_room = || {
        let cause = row.cause.as_deref().and_then(WorkerCause::parse);
        row.pod != PodAt::Resuming || cause.is_some_and(WorkerCause::is_wait)
    };
    Some(WithoutPod {
        since: row.away_since.unwrap_or(row.updated_at),
        last_active: row.active_at.or(row.over_at),
        checked_at: row.checked_at,
        coming_back: row.wanted_since.map(|_| {
            if waits_for_room() {
                ComingBack::WaitingForRoom
            } else {
                ComingBack::Starting
            }
        }),
    })
}

/// The child that will be the worker of `row`, whose start is under way.
pub(super) fn starting_child(row: &WorkerRecord) -> ChildRow {
    ChildRow {
        unit: row.unit.clone(),
        coordinator: row.coordinator.clone(),
        session: None,
        project: row.project.clone(),
        workspace: vec![micold_core::workspaces::repository::identity_label(
            &row.project,
        )],
        state: ChildState::Working,
        last_activity: 0,
        prs: Vec::new(),
        ready_to_close: false,
        question: None,
        pod: Some(pod_view(row)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FR-024, FR-033: the answer of a close or a deletion does not call lost work saved.
    #[test]
    fn a_release_after_a_loss_says_that_the_work_is_lost() {
        let start = Accepted {
            unit: "u1".into(),
            coordinator: "c1".into(),
            project: "remote:github.com/acme/a".into(),
            branch: "feat/one".into(),
            worktree: "/w".into(),
            task: None,
            start_id: "s1".into(),
            has_prompt: false,
            session: Default::default(),
        };
        let row = WorkerRecord {
            state: WorkerState::Releasing,
            ..WorkerRecord::accepted(start, 1)
        };
        assert_eq!(released(&row), json!({ "state": "released" }));
        let lost = WorkerRecord {
            cause: Some(WorkerCause::Lost.key().to_owned()),
            ..row
        };
        let said = released(&lost);
        assert_eq!(said["state"], "released");
        assert!(said["lost"].as_str().unwrap().contains("not pushed"));
    }

    /// Review A round 2, FR-012: a wait has its own limit while there is time, and none of them
    /// goes past the bound of the call.
    #[test]
    fn the_waits_of_a_start_end_within_its_bound() {
        let second = Duration::from_secs(1);
        assert_eq!(Until::of_start().at_most(second), second);
        assert!(Until::of_start().at_most(second * 60) <= START_LIMIT);
        assert_eq!(Until(Instant::now()).at_most(second), Duration::ZERO);
        let until = Until::of_start();
        assert_eq!(until.0 - until.less(second), second);
    }
}
