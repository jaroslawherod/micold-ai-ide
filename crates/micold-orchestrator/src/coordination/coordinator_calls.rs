//! `CoordinatorCall` (#2778 M2, research R3 and R4, FR-010, FR-013, FR-014): the authorization
//! of a coordinator's project-qualified tool call before the orchestrator forwards it. Only a
//! coordinator's session may make one; a creation names a project of its selection, read when the
//! call is handled; any other call names one of its own units by `project / worktree`.

use micold_core::access::worker_access::{ProjectAccess, RepositoryAccess};
use micold_core::coordination::board::Pool;
use micold_core::coordination::coordinator::{
    CoordinatorRecord, NamedPicks, SessionPicks, WorkerSession,
};
use micold_core::coordination::placement::{
    choose_daemon, could_take, Candidate, HostSessions, PlacedRepository,
};
use micold_core::coordination::unit::{
    CoordinatorId, NewUnit, StoredUnit, UnitState, UnitWorkspace,
};
use micold_core::fleet::daemon_instance::worker_settings::{choice, NotTheProjects};
use micold_core::fleet::daemon_instance::WorkerSettingsSpec;
use micold_core::fleet::store::{CoordinatorStore, UnitStore};
use micold_core::platform::mcp::peer::split_project_ref;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use micold_core::sessions::structured::model::ModelChoice;

use super::start_flow::{start_unit, StartOps, StartRefusal, INTERNAL_CAUSE, NO_HOST_ROOM};
use crate::access::project_access;
use crate::coordination::reservations_store::SqlReservationStore;
use crate::workspaces::projects_store::ProjectRow;

/// Who made the call, as the daemon's tool server identified the caller session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallerRole {
    Coordinator(CoordinatorId),
    Worker,
}

/// Why a call was refused; each maps to an MCP refusal row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallRefusal {
    /// A worker made a coordinator call: the role row's code.
    Role(&'static str),
    /// The ref is not one of the caller's units, or the caller is unknown.
    NotFound,
    /// The project is not in the selection (its name).
    ProjectNotAssigned(String),
    Store(String),
}

impl CallRefusal {
    /// The MCP refusal code.
    pub fn code(&self) -> &'static str {
        match self {
            CallRefusal::Role(code) => code,
            CallRefusal::NotFound => "not_found",
            CallRefusal::ProjectNotAssigned(_) => "project_not_assigned",
            CallRefusal::Store(_) => "internal",
        }
    }
}

fn store_error(error: impl std::fmt::Display) -> CallRefusal {
    CallRefusal::Store(error.to_string())
}

/// The refusal for an internal failure: the detail goes to the log, the coordinator reads a fixed
/// message that can name no daemon (FR-013).
pub(super) fn internal(error: impl std::fmt::Display) -> CoordinatorCallError {
    tracing::warn!(%error, "coordinator call failed");
    refusal("internal", INTERNAL_CAUSE)
}

/// A project as a call names it: its stable identity, which units are stored under, and the name
/// the coordinator reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectKey {
    pub identity: String,
    pub name: String,
}

/// Whether a selection entry (an identity, a name or an identity's label) selects the project.
fn selects(entry: &str, key: &ProjectKey) -> bool {
    names_project(&key.identity, &key.name, entry)
}

fn coordinator_of<'a>(
    caller: &'a CallerRole,
    tool: &str,
) -> Result<&'a CoordinatorId, CallRefusal> {
    match caller {
        CallerRole::Coordinator(id) => Ok(id),
        CallerRole::Worker => Err(match tool {
            "create_worktree" => CallRefusal::Role("worker_create_worktree"),
            "create_session" => CallRefusal::Role("worker_create_session"),
            tool if micold_core::platform::mcp::tools::ISSUE_TOOLS.contains(&tool) => {
                CallRefusal::Role("worker_issues")
            }
            _ => CallRefusal::NotFound,
        }),
    }
}

/// Authorize a `create_worktree` naming `project`: the caller's coordinator record.
pub fn authorize_create(
    coordinators: &dyn CoordinatorStore,
    caller: &CallerRole,
    project: &ProjectKey,
) -> Result<CoordinatorRecord, CallRefusal> {
    authorize(coordinators, caller, "create_worktree", project)
}

/// Authorize a call of `tool` naming `project`: the caller's coordinator record. The one selection
/// rule is [`selects`], also `neighbourhood`'s.
pub(crate) fn authorize(
    coordinators: &dyn CoordinatorStore,
    caller: &CallerRole,
    tool: &str,
    project: &ProjectKey,
) -> Result<CoordinatorRecord, CallRefusal> {
    let id = coordinator_of(caller, tool)?;
    let record = coordinators
        .get(id)
        .map_err(store_error)?
        .ok_or(CallRefusal::NotFound)?;
    if !record.projects.iter().any(|entry| selects(entry, project)) {
        return Err(CallRefusal::ProjectNotAssigned(project.name.clone()));
    }
    Ok(record)
}

/// Resolve `reference` (`project / worktree`) of `tool` to one of the caller's own live units.
pub fn resolve_unit(
    units: &dyn UnitStore,
    caller: &CallerRole,
    tool: &str,
    reference: &str,
    project_of: &dyn Fn(&str) -> Option<ProjectKey>,
) -> Result<StoredUnit, CallRefusal> {
    let id = coordinator_of(caller, tool)?;
    let (project, worktree) = split_project_ref(reference).ok_or(CallRefusal::NotFound)?;
    // Units are stored under the project's identity, whatever spelling started them.
    let identity = project_of(project).map_or_else(|| project.to_owned(), |k| k.identity);
    let unit = units
        .live_unit(&identity, worktree)
        .map_err(store_error)?
        .ok_or(CallRefusal::NotFound)?;
    if &unit.record.coordinator != id {
        return Err(CallRefusal::NotFound);
    }
    Ok(unit)
}

/// The latest unit of coordinator `id` that `reference` (`project / worktree`) named before it
/// ended (#2823).
fn ended_unit(
    units: &dyn UnitStore,
    id: &CoordinatorId,
    reference: &str,
    project_of: &dyn Fn(&str) -> Option<ProjectKey>,
) -> Result<StoredUnit, CoordinatorCallError> {
    let (project, worktree) = split_project_ref(reference).ok_or(CallRefusal::NotFound)?;
    let identity = project_of(project).map_or_else(|| project.to_owned(), |k| k.identity);
    units
        .units()
        .map_err(internal)?
        .into_iter()
        .rfind(|u| {
            &u.record.coordinator == id
                && u.record.project == identity
                && u.record.worktree == worktree
        })
        .ok_or_else(|| CallRefusal::NotFound.into())
}

/// What a call is served over; the link side supplies the daemons' view, tests supply doubles.
pub struct CallEnv<'a> {
    pub coordinators: &'a dyn CoordinatorStore,
    pub units: &'a dyn UnitStore,
    pub reservations: &'a SqlReservationStore,
    pub ops: &'a dyn StartOps,
    pub candidates: &'a [Candidate],
    /// The project a call's name stands for; none for a name no project has.
    pub project: &'a dyn Fn(&str) -> Option<ProjectKey>,
    /// The repositories of a project, by the name the call gave.
    pub repositories: &'a dyn Fn(&str) -> Vec<PlacedRepository>,
    /// The label of a project's harness repository at this moment (FR-097).
    pub harness: &'a dyn Fn(&str) -> Option<String>,
    /// What a worker on the project the call named would have (#2816); asked once the call is
    /// authorized and before anything is created.
    pub access: &'a dyn Fn(&str) -> Result<ProjectAccess, CoordinatorCallError>,
    /// Where a workspace's warnings are recorded (FR-095); none records nothing.
    pub warnings: Option<&'a crate::workspaces::workspace_warnings::WorkspaceWarnings>,
    /// The workers' default model of Settings (#2992).
    pub worker_model: ModelChoice,
    pub now: i64,
}

fn refusal(code: &str, message: impl Into<String>) -> CoordinatorCallError {
    CoordinatorCallError::new(code, message)
}

impl From<CallRefusal> for CoordinatorCallError {
    fn from(r: CallRefusal) -> Self {
        let message = match &r {
            CallRefusal::ProjectNotAssigned(p) => {
                format!("project {p} is not in your selection; ask the user to add it")
            }
            CallRefusal::NotFound => "no such unit".to_owned(),
            CallRefusal::Role(_) => "a worker cannot make this call".to_owned(),
            CallRefusal::Store(e) => {
                tracing::warn!(error = %e, "coordinator call failed");
                INTERNAL_CAUSE.to_owned()
            }
        };
        refusal(r.code(), message)
    }
}

/// `create_worktree {project, branch}` (contracts/mcp-tools.md): authorize, place, create the
/// workspace of every repository, record the unit; the result is `{"ref": "project / branch"}`.
/// Blocking: the start flow drives the link; call it from `spawn_blocking`.
pub fn create_worktree(
    env: &CallEnv<'_>,
    caller: &CallerRole,
    args: &str,
) -> Result<String, CoordinatorCallError> {
    create_worktree_unit(env, caller, args).map(|(answer, _)| answer)
}

/// How the worker of a call with `args` starts (#2811 FR-004): what it names, else the workers'
/// default of `record`, else the model `default` of Settings (#2992 FR-005); but on what is
/// `confirmed` for the project, where that has a value (#2996 FR-020). A value outside the tool's
/// schema is `invalid_argument`.
fn worker_session(
    args: &serde_json::Value,
    record: &CoordinatorRecord,
    default: &ModelChoice,
    confirmed: Result<Option<WorkerSettingsSpec>, CoordinatorCallError>,
) -> Result<WorkerSession, CoordinatorCallError> {
    let (named, structured) = named_picks(args)?;
    let confirmed = match confirmed {
        // A terminal session's start asks nothing of them.
        Err(_) if structured == Some(false) => None,
        confirmed => confirmed?,
    };
    let workers = record.choices.workers.clone().or_model(default);
    choice(named, structured, confirmed.as_ref(), &workers).map_err(project_value)
}

fn project_value(refused: NotTheProjects) -> CoordinatorCallError {
    let NotTheProjects {
        setting,
        value,
        named,
    } = refused;
    refusal(
        "project_value",
        format!(
            "a user confirmed the {setting} {value} for the workers of this project, so nothing was \
             started on {named}: leave {setting} out, or propose another one for the project with \
             propose_worker_setting"
        ),
    )
}

/// Refuse a `create_session` that names another model or effort than the project of its worker has
/// (#2996 FR-020). It gives a prompt to a session that is there and keeps what it has, so
/// `structured` changes nothing. A call that is not in order is left to the tool.
async fn keeps_project_value(
    coordination: &std::sync::Arc<crate::coordination::service::CoordinationService>,
    rows: &[ProjectRow],
    caller: &CallerRole,
    args: &str,
) -> Result<(), CoordinatorCallError> {
    let Ok(args) = args_of(args) else {
        return Ok(());
    };
    let Ok((named, _)) = named_picks(&args) else {
        return Ok(());
    };
    if named == NamedPicks::default() {
        return Ok(());
    }
    let Ok(reference) = text_arg(&args, "ref") else {
        return Ok(());
    };
    let keys: Vec<ProjectKey> = rows
        .iter()
        .map(|row| ProjectKey {
            identity: row.identity.clone(),
            name: display_name(&row.identity, &row.name),
        })
        .collect();
    let (reference, caller) = (reference.to_owned(), caller.clone());
    let unit = super::worker_diagnostics::blocking(coordination, move |coordination| {
        let project_of = |named: &str| {
            let mut keys = keys.iter();
            let key = keys.find(|key| names_project(&key.identity, &key.name, named));
            key.cloned()
        };
        let tool = "create_session";
        Ok(resolve_unit(&*coordination.units, &caller, tool, &reference, &project_of).ok())
    });
    let Some(unit) = unit.await? else {
        return Ok(());
    };
    let confirmed =
        super::worker_settings::for_start(coordination, Some(&unit.record.project)).await?;
    let kept = choice(named, None, confirmed.as_ref(), &SessionPicks::default());
    kept.map(drop).map_err(project_value)
}

/// The model, the effort and `structured` that a call's `args` name.
fn named_picks(
    args: &serde_json::Value,
) -> Result<(NamedPicks, Option<bool>), CoordinatorCallError> {
    let Some(args) = args.as_object() else {
        return Ok(Default::default());
    };
    let given = micold_core::platform::mcp::tools::session_parameters(args)
        .map_err(|e| refusal("invalid_argument", e.message))?;
    let named = NamedPicks {
        model: given.model,
        effort: given.effort,
    };
    Ok((named, given.structured))
}

/// [`create_worktree`] with the id of the unit it recorded, which `start_task` links its task to.
fn create_worktree_unit(
    env: &CallEnv<'_>,
    caller: &CallerRole,
    args: &str,
) -> Result<(String, String), CoordinatorCallError> {
    let args: serde_json::Value =
        serde_json::from_str(args).map_err(|e| refusal("invalid_argument", e.to_string()))?;
    let field = |name: &str| {
        args.get(name)
            .and_then(serde_json::Value::as_str)
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| {
                refusal(
                    "invalid_argument",
                    format!("{name} must be one non-empty string"),
                )
            })
    };
    let (called, branch) = (field("project")?, field("branch")?);
    // One spelling of the project from here on: the reservation key, the unit record and the ref
    // are the same whichever way the call named it.
    let key = (env.project)(called).unwrap_or_else(|| ProjectKey {
        identity: called.to_owned(),
        name: called.to_owned(),
    });
    let record = authorize_create(env.coordinators, caller, &key)?;
    env.ops.prepare_session(&worker_session(
        &args,
        &record,
        &env.worker_model,
        Ok(None),
    )?);
    let repositories = (env.repositories)(called);
    if repositories.is_empty() {
        return Err(CallRefusal::NotFound.into());
    }
    let access = (env.access)(called)?;
    project_access::admit(&access)?;
    let candidates = project_access::offered(env.candidates, access.author);
    let mut labels: Vec<_> = repositories.iter().map(|r| r.label.clone()).collect();
    labels.sort();
    let unit_key = crate::fleet::link_start::unit_key(&key.identity, branch);
    // FR-097: the harness is read once; the workspace is laid out and recorded with this one.
    let harness = (env.harness)(called);
    if labels.len() > 1 {
        env.ops
            .prepare_workspace(&unit_key, &labels, harness.as_deref());
    }
    let started = start_unit(
        env.reservations,
        env.ops,
        &candidates,
        &repositories,
        &unit_key,
        branch,
        env.now,
    )
    .map_err(|e| {
        if let StartRefusal::Store(detail) = &e {
            tracing::warn!(error = %detail, "start refused");
        }
        refusal(e.code(), e.cause())
    })?;
    let new = NewUnit::new(&key.identity, branch, started.daemon.clone())
        .map_err(internal)?
        .for_coordinator(record.id)
        .with_session(started.session.clone());
    let new = if repositories.len() > 1 {
        // The plan's warnings are shown in the project's settings (FR-095).
        if let (Some(store), Some(plan)) = (env.warnings, env.ops.take_workspace_plan()) {
            if let Err(error) = store.record(&key.identity, &plan.warnings, env.now) {
                tracing::warn!(%error, "workspace warnings not recorded");
            }
        }
        new.with_workspace(UnitWorkspace {
            sources: labels
                .iter()
                .cloned()
                .zip(started.worktrees.iter().cloned())
                .collect(),
            harness,
            repositories: labels,
        })
    } else {
        new
    };
    let unit = match env.units.start_unit(new) {
        Ok(unit) => unit,
        Err(error) => {
            // No unit row will own the session: stop it before its worktrees go.
            env.ops.stop_session(&started.daemon, &started.session);
            for path in started.worktrees.iter().rev() {
                env.ops.remove_worktree(&started.daemon, path);
            }
            return Err(internal(error));
        }
    };
    Ok((
        serde_json::json!({ "ref": format!("{} / {branch}", key.name) }).to_string(),
        unit.record.id.as_str().to_owned(),
    ))
}

/// The name a coordinator reads for a project: its name, else its identity's label.
pub(crate) fn display_name(identity: &str, name: &str) -> String {
    if name.is_empty() {
        micold_core::workspaces::repository::identity_label(identity)
    } else {
        name.to_owned()
    }
}

/// Fill each candidate's `headroom` and `load` (FR-012, SC-006): from the daemon's last fresh
/// facts (its start gate's cap, memory and load), the running units placed on it and the
/// reservations held on it, so concurrent starts see each other.
pub fn apply_room(
    candidates: &mut [Candidate],
    facts: &std::collections::BTreeMap<String, micold_core::fleet::facts::DaemonFacts>,
    units: &dyn UnitStore,
    reservations: &SqlReservationStore,
    now: i64,
) -> Result<(), String> {
    let running = units.units().map_err(|e| e.to_string())?;
    for candidate in candidates {
        let (recorded, held) = taken_on(&candidate.daemon, &running, reservations, now)?;
        let room = micold_core::coordination::placement::room(
            facts.get(&candidate.daemon),
            recorded,
            held,
        );
        (candidate.headroom, candidate.load) = (room.headroom, room.load);
    }
    Ok(())
}

/// The running units on `daemon` that have a process, and the reservations held on it.
fn taken_on(
    daemon: &str,
    running: &[StoredUnit],
    reservations: &SqlReservationStore,
    now: i64,
) -> Result<(u64, u32), String> {
    let recorded = running
        .iter()
        .filter(|u| u.record.state == UnitState::Running && u.daemon == daemon)
        // A parked worker has no process, until its resume is claimed (#2814 FR-031).
        .filter(|u| !u.is_parked() || u.parking.resume_started_at.is_some())
        .count() as u64;
    let held = reservations.held(daemon, now).map_err(|e| e.to_string())?;
    Ok((recorded, held))
}

/// The sessions and limits of the hosts that could take work over `repositories` (#2937).
fn host_sessions(
    candidates: &[Candidate],
    repositories: &[PlacedRepository],
    facts: &std::collections::BTreeMap<String, micold_core::fleet::facts::DaemonFacts>,
    units: &dyn UnitStore,
    reservations: &SqlReservationStore,
    now: i64,
) -> Result<HostSessions, String> {
    let running = units.units().map_err(|e| e.to_string())?;
    let mut hosts = HostSessions::default();
    for candidate in candidates.iter().filter(|c| could_take(c, repositories)) {
        let (recorded, held) = taken_on(&candidate.daemon, &running, reservations, now)?;
        hosts.add(facts.get(&candidate.daemon), recorded, held);
    }
    Ok(hosts)
}

/// `refused`, with the limit that the hosts hit when it is for want of room on all of them.
fn name_limit(mut refused: CoordinatorCallError, hosts: &HostSessions) -> CoordinatorCallError {
    if refused.message == NO_HOST_ROOM {
        if let Some(why) = hosts.why() {
            refused.message = format!("{NO_HOST_ROOM}: {why}");
        }
    }
    refused
}

/// Takes the machines whose next place is kept for a first task out of `candidates` (#2956 FR-017). The
/// title of that task when there was room but for it.
fn leave_kept(
    candidates: &mut [Candidate],
    kept: &std::collections::BTreeMap<Pool, String>,
) -> Option<String> {
    let mut first = None;
    for candidate in candidates.iter_mut().filter(|c| c.headroom) {
        if let Some(title) = kept.get(&Pool::Machine(candidate.daemon.clone())) {
            candidate.headroom = false;
            first = Some(title.clone());
        }
    }
    first
}

/// `refused` for want of room is about the room that the task `first` keeps, when there is one.
fn or_kept(
    refused: CoordinatorCallError,
    first: Option<&str>,
    of_task: bool,
) -> CoordinatorCallError {
    match first {
        Some(title) if refused.code == "no_capacity" => super::queue::kept_refusal(title, of_task),
        _ => refused,
    }
}

/// The daemons' facts that are not stale, by daemon id: what a start's room is read from.
pub(super) fn fresh_facts(
    shared: &crate::platform::runtime::Shared,
) -> std::collections::BTreeMap<String, micold_core::fleet::facts::DaemonFacts> {
    shared
        .facts()
        .views(&shared.registry(), shared.now())
        .into_iter()
        .filter(|v| {
            v.age
                .is_some_and(|age| age <= micold_core::fleet::facts::FACTS_STALE)
        })
        .filter_map(|v| Some((v.daemon.as_str().to_owned(), v.facts?)))
        .collect()
}

/// The daemons that answer and speak the current protocol.
pub(super) fn online_daemons(shared: &crate::platform::runtime::Shared) -> Vec<String> {
    use micold_core::fleet::record::Health;
    let current = micold_core::platform::protocol::version::PROTOCOL_VERSION;
    let daemons = shared.registry().list().into_iter();
    daemons
        .filter(|d| d.health == Health::Online && d.protocol_version == current)
        .map(|d| d.id.as_str().to_owned())
        .collect()
}

/// Whether the daemon `only` (#2814 FR-031), or with `None` some online daemon of the current
/// protocol, has room for one more worker: the start gate `start_task` meets (FR-062). **Blocking.**
pub(crate) fn room_on(
    shared: &crate::platform::runtime::Shared,
    coordination: &crate::coordination::service::CoordinationService,
    only: Option<&str>,
) -> bool {
    let mut candidates: Vec<Candidate> = online_daemons(shared)
        .into_iter()
        .filter(|d| only.is_none_or(|only| d == only))
        .map(|daemon| Candidate {
            daemon,
            healthy: true,
            current_version: true,
            headroom: true,
            load: 0,
            placements: Default::default(),
            clonable: Default::default(),
            git_author: Some(false),
        })
        .collect();
    let reservations = SqlReservationStore::new(
        std::sync::Arc::clone(&coordination.reservations_db),
        Default::default(),
    );
    let facts = fresh_facts(shared);
    let room = apply_room(
        &mut candidates,
        &facts,
        &*coordination.units,
        &reservations,
        coordination.now(),
    );
    room.is_ok() && candidates.iter().any(|c| c.headroom)
}

/// The id a repository is placed by: its own, or, with no URL, its project's identity, which is
/// what `project_holding` finds its placement by (R16).
fn placed_id(identity: &str, repo: &micold_core::workspaces::repository::Repository) -> String {
    if repo.url.is_none() {
        identity.to_owned()
    } else {
        repo.id.clone()
    }
}

/// Whether a call's `project` names the project of `identity` and `name`: by either, or by the
/// label the client shows (the identity's last segment).
pub(crate) fn names_project(identity: &str, name: &str, project: &str) -> bool {
    identity == project
        || name == project
        || micold_core::workspaces::repository::identity_label(identity) == project
}

/// The coordinator whose runtime row holds `session`, or a worker.
pub(crate) fn role_of(
    coordination: &crate::coordination::service::CoordinationService,
    session: &str,
) -> CallerRole {
    let row = coordination
        .coordinator_runtime
        .live()
        .ok()
        .and_then(|rows| {
            rows.into_iter()
                .find(|r| r.session.as_deref() == Some(session))
        });
    match row {
        Some(row) => coordination
            .coordinators
            .list()
            .ok()
            .and_then(|all| all.into_iter().find(|c| c.id.as_str() == row.coordinator))
            .map_or(CallerRole::Worker, |c| CallerRole::Coordinator(c.id)),
        None => CallerRole::Worker,
    }
}

/// Serve a `CoordinatorCall` from `caller`'s `session` (research R3, R4): the answer the link
/// sends back as `CoordinatorAnswer`.
pub async fn answer(
    shared: &std::sync::Arc<crate::platform::runtime::Shared>,
    session: String,
    tool: String,
    args: String,
) -> Result<String, CoordinatorCallError> {
    use crate::fleet::directory::{InProcess, LinkDirectory};
    let Some(services) = shared.services().map(std::sync::Arc::clone) else {
        return Err(refusal("internal", "the orchestrator keeps no store"));
    };
    let directory: std::sync::Arc<dyn LinkDirectory> = std::sync::Arc::new(
        InProcess::new(std::sync::Arc::clone(shared))
            .with_services(Some(std::sync::Arc::clone(&services))),
    );
    let coordination = std::sync::Arc::clone(&services.coordination);
    // The store blocks: never on the async runtime.
    let store = std::sync::Arc::clone(&coordination);
    let who = session.clone();
    // A token an agent puts in a message, a plan or a brief is kept nowhere (#2816, FR-017).
    let (caller, rows, args) = tokio::task::spawn_blocking(move || {
        let args = store.tokens().files.mask().apply(&args).into_owned();
        (role_of(&store, &who), store.projects().rows.list(), args)
    })
    .await
    .map_err(internal)?;
    let rows = rows.map_err(store_error)?;
    if let CallerRole::Coordinator(id) = &caller {
        // A worker whose start is under way has no session and no unit yet (#2915).
        let store = std::sync::Arc::clone(&coordination);
        let (named, id) = (rows.clone(), id.as_str().to_owned());
        let (asked, given) = (tool.clone(), args.clone());
        let dir = std::sync::Arc::clone(&directory);
        let handle = tokio::runtime::Handle::current();
        let served = tokio::task::spawn_blocking(move || {
            let served = super::worker_calls::serve_starting(&store, &named, &id, &asked, &given);
            served.map(|served| {
                served.map(|(answer, pointers)| {
                    store.messages_changed();
                    let left = deliver_pointers(&store, &*dir, &handle, &pointers);
                    store.outbox.park(store.now(), left);
                    answer
                })
            })
        })
        .await
        .map_err(internal)??;
        if let Some(answer) = served {
            return Ok(answer);
        }
    }
    if super::messages::MESSAGE_TOOLS.contains(&tool.as_str())
        || tool == super::messages::PARENT_INPUT
    {
        let now = i64::try_from(shared.wall_secs()).unwrap_or(i64::MAX);
        let closing = tool == "close_unit";
        // Found before the call: once its unit is over, its row may be gone at any moment.
        let in_pod = match (&caller, coordination.worker_service().cloned()) {
            (CallerRole::Coordinator(id), Some(pods)) if closing => {
                let id = id.as_str();
                let row =
                    super::worker_calls::worker_named(&coordination, &rows, id, &args).await?;
                row.map(|row| (pods, row))
            }
            _ => None,
        };
        let args = match &in_pod {
            Some((_, row)) => super::worker_calls::naming_unit(args, row),
            None => args,
        };
        let served = serve_messages(
            std::sync::Arc::clone(&coordination),
            std::sync::Arc::clone(&directory),
            caller,
            session,
            tool,
            args,
            now,
        )
        .await;
        if closing && served.is_ok() {
            // A closed unit frees a slot (FR-063): its task settles, `capacity_free` goes out.
            capacity_changed_in_background(std::sync::Arc::clone(&coordination), directory);
        }
        let (Ok(answer), Some((pods, row))) = (&served, in_pod) else {
            return served;
        };
        let pod = super::worker_calls::outcome(&pods, &coordination, &row.unit).await?;
        let mut answer: serde_json::Value = serde_json::from_str(answer).map_err(internal)?;
        answer["pod"] = pod["state"].clone();
        for field in ["unsaved", "lost"] {
            if let Some(said) = pod.get(field) {
                answer[field] = said.clone();
            }
        }
        return Ok(answer.to_string());
    }
    if super::pr_watch::PR_TOOLS.contains(&tool.as_str()) {
        let now = i64::try_from(shared.wall_secs()).unwrap_or(i64::MAX);
        return serve_prs(
            coordination,
            directory,
            caller,
            session,
            rows,
            tool,
            args,
            now,
        )
        .await;
    }
    if super::queue::QUEUE_TOOLS.contains(&tool.as_str()) {
        return serve_queue(shared, coordination, directory, caller, rows, tool, args).await;
    }
    if micold_core::platform::mcp::tools::ISSUE_TOOLS.contains(&tool.as_str()) {
        let base = micold_daemon::trackers::github_http::base_url();
        return tokio::task::spawn_blocking(move || {
            crate::trackers::issues::serve(&coordination, &base, &session, &tool, &args)
        })
        .await
        .map_err(internal)?;
    }
    if tool == "report_plan_invalid" {
        return serve_plan_invalid(coordination, directory, caller, session, args).await;
    }
    if tool == "record_plan" {
        return serve_plan(coordination, directory, caller, session, args).await;
    }
    if tool == "start_capacity" {
        let candidates = candidates_for(shared, &rows, &project_arg(&args));
        let facts = fresh_facts(shared);
        let room = match coordination.worker_service() {
            Some(pods) => Some(super::worker_calls::Room::read(pods, &coordination).await),
            None => None,
        };
        let shared = std::sync::Arc::clone(shared);
        return tokio::task::spawn_blocking(move || {
            let own = room.as_ref().map(|room| (&*shared, room));
            project_capacity(
                &coordination,
                &rows,
                candidates,
                &facts,
                &caller,
                &args,
                own,
            )
        })
        .await
        .map_err(internal)?;
    }
    if super::worker_diagnostics::TOOLS.contains(&tool.as_str()) {
        let served = super::worker_diagnostics::answer(
            shared,
            coordination,
            directory,
            caller,
            rows,
            &tool,
            &args,
        );
        return served.await;
    }
    if super::worker_proposals::TOOLS.contains(&tool.as_str()) {
        let served = super::worker_proposals::answer(
            coordination,
            directory,
            caller,
            session,
            rows,
            &tool,
            &args,
        );
        return served.await;
    }
    if tool == "delete_worktree" {
        if let (CallerRole::Coordinator(id), Some(pods)) = (&caller, coordination.worker_service())
        {
            let id = id.as_str();
            let row = super::worker_calls::worker_named(&coordination, &rows, id, &args).await?;
            if let Some(row) = row {
                let answer = super::worker_calls::delete(pods, &coordination, row).await?;
                capacity_changed_in_background(std::sync::Arc::clone(&coordination), directory);
                return Ok(answer.to_string());
            }
        }
    }
    if tool == "create_session" {
        keeps_project_value(&coordination, &rows, &caller, &args).await?;
    }
    if tool != "create_worktree" {
        let projects: Vec<ProjectFacts> = rows
            .iter()
            .map(|r| ProjectFacts {
                name: display_name(&r.identity, &r.name),
                identity: r.identity.clone(),
                repositories: r
                    .repositories
                    .iter()
                    .map(|repo| (repo.label.clone(), repo.url.clone()))
                    .collect(),
            })
            .collect();
        let handle = tokio::runtime::Handle::current();
        return tokio::task::spawn_blocking(move || {
            let env = ToolEnv {
                coordinators: &*coordination.coordinators,
                units: &*coordination.units,
                directory: &*directory,
                projects: &projects,
                messages: Some(&*coordination.messages),
                lost: coordination.lost(),
                queue: Some(&coordination.queue),
            };
            let served = serve_tool(&env, &handle, &caller, &tool, &args);
            if tool == "delete_worktree" && served.is_ok() {
                super::queue::capacity_changed(&coordination, &*directory, &handle, false, true);
            }
            served
        })
        .await
        .map_err(internal)?;
    }
    if let Some(pods) = coordination.worker_service().cloned() {
        return start_own_worktree(shared, &pods, coordination, rows, caller, args).await;
    }
    start_worktree(shared, coordination, directory, rows, caller, args, None)
        .await
        .map(|(answer, _)| answer)
}

/// `create_worktree` where every worker gets a pod of its own (#2915): judged and accepted, and
/// answered before anything of it runs.
async fn start_own_worktree(
    shared: &std::sync::Arc<crate::platform::runtime::Shared>,
    pods: &std::sync::Arc<super::worker_pods::WorkerPods>,
    coordination: std::sync::Arc<crate::coordination::service::CoordinationService>,
    rows: Vec<ProjectRow>,
    caller: CallerRole,
    args: String,
) -> Result<String, CoordinatorCallError> {
    use super::worker_calls::{accept, judge, Start, Until};
    let until = Until::of_start();
    let called = project_arg(&args);
    let identity = row_of(&rows, &called).map(|row| &*row.identity);
    let (template, confirmed) = tokio::join!(
        pods.template(),
        super::worker_settings::for_start(&coordination, identity)
    );
    let (shared, store) = (
        std::sync::Arc::clone(shared),
        std::sync::Arc::clone(&coordination),
    );
    let (start, name) = tokio::task::spawn_blocking(move || {
        let args = args_of(&args)?;
        let (called, branch) = (text_arg(&args, "project")?, text_arg(&args, "branch")?);
        if !micold_core::workspaces::naming::is_valid_branch(branch) {
            return Err(refusal("invalid_argument", "branch is not a branch name"));
        }
        let row = row_of(&rows, called);
        let key = row.map_or_else(
            || ProjectKey {
                identity: called.to_owned(),
                name: called.to_owned(),
            },
            |r| ProjectKey {
                identity: r.identity.clone(),
                name: display_name(&r.identity, &r.name),
            },
        );
        let record = authorize_create(&*store.coordinators, &caller, &key)?;
        let row = row.ok_or(CallRefusal::NotFound)?;
        let default = store.default_models_for_start().worker;
        let session = worker_session(&args, &record, &default, confirmed)?;
        let coordinator = record.id.as_str().to_owned();
        judge(&shared, &store, &rows, row, &coordinator, template, until)?;
        let start = Start {
            coordinator,
            project: key.identity,
            branch: branch.to_owned(),
            task: None,
            session,
            until,
        };
        Ok::<_, CoordinatorCallError>((start, key.name))
    })
    .await
    .map_err(internal)??;
    let at = format!("{name} / {}", start.branch);
    accept(pods, &coordination, start).await?;
    Ok(serde_json::json!({ "ref": at, "state": "starting" }).to_string())
}

/// Run [`super::queue::capacity_changed`] off the caller's path (no bump: a settled task bumps).
fn capacity_changed_in_background(
    coordination: std::sync::Arc<crate::coordination::service::CoordinationService>,
    directory: std::sync::Arc<dyn crate::fleet::directory::LinkDirectory>,
) {
    let handle = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || {
        super::queue::capacity_changed(&coordination, &*directory, &handle, false, true);
    });
}

/// The `project` of a call's arguments; empty when it names none.
fn project_arg(args: &str) -> String {
    serde_json::from_str::<serde_json::Value>(args)
        .ok()
        .and_then(|v| v.get("project").and_then(|p| p.as_str().map(str::to_owned)))
        .unwrap_or_default()
}

/// Every daemon as a candidate for work on the project `named` (its room is [`apply_room`]'s).
pub(super) fn candidates_for(
    shared: &crate::platform::runtime::Shared,
    rows: &[ProjectRow],
    named: &str,
) -> Vec<Candidate> {
    use micold_core::fleet::record::Health;
    use micold_core::workspaces::project_identity::ProjectIdentity;
    // The last report of the link counts, stale or not: an author does not go out of date (R3). A
    // daemon with no report yet (its link, or the orchestrator, is new) is not in it.
    let authors: std::collections::BTreeMap<String, bool> = shared
        .facts()
        .views(&shared.registry(), shared.now())
        .into_iter()
        .filter_map(|v| Some((v.daemon.as_str().to_owned(), v.facts?.git_author)))
        .collect();
    shared
        .registry()
        .list()
        .into_iter()
        .map(|d| Candidate {
            daemon: d.id.as_str().to_owned(),
            healthy: d.health == Health::Online,
            current_version: d.protocol_version
                == micold_core::platform::protocol::version::PROTOCOL_VERSION,
            // The room is filled in below, where the store can be read off the runtime.
            headroom: true,
            load: 0,
            // A repository is placed where its URL's identity is held; one with no URL (a migrated
            // project) where its project has a placement (R16).
            placements: rows
                .iter()
                .filter(|r| names_project(&r.identity, &r.name, named))
                .flat_map(|r| r.repositories.iter().map(move |repo| (r, repo)))
                .filter(|(r, repo)| match repo.url.as_deref() {
                    Some(url) => ProjectIdentity::from_remote_url(url)
                        .is_some_and(|i| d.project_identities.contains(&i)),
                    None => r
                        .placements
                        .iter()
                        .any(|(daemon, _)| daemon == d.id.as_str()),
                })
                .map(|(r, repo)| placed_id(&r.identity, repo))
                .collect(),
            clonable: Default::default(),
            git_author: authors.get(d.id.as_str()).copied(),
        })
        .collect()
}

/// The repositories of `row` as placement needs them.
pub(super) fn placed_of(row: &ProjectRow) -> Vec<PlacedRepository> {
    row.repositories
        .iter()
        .map(|repo| PlacedRepository {
            id: placed_id(&row.identity, repo),
            label: repo.label.clone(),
            url: repo.url.clone(),
        })
        .collect()
}

/// The row of the project a call `named`.
pub(super) fn row_of<'a>(rows: &'a [ProjectRow], named: &str) -> Option<&'a ProjectRow> {
    rows.iter()
        .find(|r| names_project(&r.identity, &r.name, named))
}

/// `start_capacity` with a project (#2816, FR-011): whether `start_task` would start work on it now,
/// by the same decisions in the same order, and what the project has. `own` is the room for pods where
/// every worker gets one of its own. Starts nothing. **Blocking.**
fn project_capacity(
    coordination: &crate::coordination::service::CoordinationService,
    rows: &[ProjectRow],
    mut candidates: Vec<Candidate>,
    facts: &std::collections::BTreeMap<String, micold_core::fleet::facts::DaemonFacts>,
    caller: &CallerRole,
    args: &str,
    own: Option<(
        &crate::platform::runtime::Shared,
        &super::worker_calls::Room,
    )>,
) -> Result<String, CoordinatorCallError> {
    use micold_core::coordination::board::{full_for, Phase};
    let CallerRole::Coordinator(coordinator) = caller else {
        return Err(CallRefusal::Role("worker_queue").into());
    };
    let named = project_arg(args);
    let row = row_of(rows, &named);
    let key = row.map_or_else(
        || ProjectKey {
            identity: named.clone(),
            name: named.clone(),
        },
        |r| ProjectKey {
            identity: r.identity.clone(),
            name: display_name(&r.identity, &r.name),
        },
    );
    authorize_create(&*coordination.coordinators, caller, &key)?;
    let row = row.ok_or(CallRefusal::NotFound)?;
    let answer = |refused: Option<&CoordinatorCallError>, access: &ProjectAccess| {
        let mut answer = serde_json::json!({
            "admit": refused.is_none(),
            "reason": refused.map(|r| r.code.clone()),
        });
        if let Some(refused) = refused {
            answer["message"] = refused.message.clone().into();
        }
        answer["access"] = access_value(access);
        if let Some((_, room)) = own {
            room.shown(&mut answer);
        }
        Ok(answer.to_string())
    };
    let repositories = project_access::repositories(coordination.tokens(), rows, row)?;
    // A task that skips PLAN needs a place in IMPLEMENT instead; which one it is, is the task's.
    let full = || {
        let board = coordination
            .queue
            .board(&coordination.units.units().map_err(internal)?)
            .map_err(internal)?;
        match full_for(&board.board, &row.identity, Phase::Plan) {
            Some(full) => Err(refusal("no_capacity", full.text())),
            None => Ok(()),
        }
    };
    if let Some((shared, room)) = own {
        let id = coordinator.as_str();
        let (access, judged) = room.judge(shared, coordination, row, id, repositories, full);
        return answer(judged.as_ref().err(), &access);
    }
    let now = coordination.now();
    let reservations = SqlReservationStore::new(
        std::sync::Arc::clone(&coordination.reservations_db),
        Default::default(),
    );
    apply_room(
        &mut candidates,
        facts,
        &*coordination.units,
        &reservations,
        now,
    )
    .map_err(internal)?;
    let kept = super::queue::kept_host_room(&coordination.queue_env(), None)?;
    let first = leave_kept(&mut candidates, &kept);
    let placed = placed_of(row);
    let hosts = host_sessions(
        &candidates,
        &placed,
        facts,
        &*coordination.units,
        &reservations,
        now,
    )
    .map_err(internal)?;
    let access = project_access::project(row, repositories, &candidates, &placed);
    let judged = project_access::admit(&access)
        .and_then(|()| full())
        .and_then(|()| {
            let offered = project_access::offered(&candidates, access.author);
            choose_daemon(&offered, &placed).map(drop).map_err(|none| {
                let none = StartRefusal::from(none);
                or_kept(refusal(none.code(), none.cause()), first.as_deref(), false)
            })
        });
    let judged = judged.map_err(|refused| name_limit(refused, &hosts));
    let mut answered: serde_json::Value =
        serde_json::from_str(&answer(judged.as_ref().err(), &access)?).map_err(internal)?;
    if hosts.limit > 0 {
        answered["sessions"] = serde_json::json!({ "limit": hosts.limit, "taken": hosts.taken });
    }
    Ok(answered.to_string())
}

/// What a coordinator reads of a project's access: states, reasons and token names.
fn access_value(access: &ProjectAccess) -> serde_json::Value {
    let repositories: Vec<serde_json::Value> = access
        .repositories
        .iter()
        .map(|r| {
            let mut one = serde_json::json!({ "repository": r.label, "token": r.token });
            if let Some(gap) = &r.gap {
                one["reason"] = serde_json::json!(gap.reason);
                if !gap.names.is_empty() {
                    one["names"] = serde_json::json!(gap.names);
                }
            }
            one
        })
        .collect();
    serde_json::json!({ "repositories": repositories, "author": access.author.state() })
}

/// `create_worktree`'s start (contracts/mcp-tools.md) over `rows`, the registry's projects: place
/// on a candidate daemon, create the workspace, record the unit. The answer and the unit's id.
/// `claimed` is the queued task it is for and the repositories' access, which the claim asked for.
async fn start_worktree(
    shared: &std::sync::Arc<crate::platform::runtime::Shared>,
    coordination: std::sync::Arc<crate::coordination::service::CoordinationService>,
    directory: std::sync::Arc<dyn crate::fleet::directory::LinkDirectory>,
    rows: Vec<ProjectRow>,
    caller: CallerRole,
    args: String,
    claimed: Option<(String, Vec<RepositoryAccess>)>,
) -> Result<(String, String), CoordinatorCallError> {
    use crate::fleet::directory::InProcess;
    // Repository ids are per project: only the named project's decide where a daemon is placed.
    let candidates = candidates_for(shared, &rows, &project_arg(&args));
    let projects = directory.list().await.projects;
    let keys: Vec<ProjectKey> = rows
        .iter()
        .map(|r| ProjectKey {
            identity: r.identity.clone(),
            name: display_name(&r.identity, &r.name),
        })
        .collect();
    let facts = fresh_facts(shared);
    let rows_names: Vec<(String, String)> = rows
        .iter()
        .map(|r| (r.identity.clone(), r.name.clone()))
        .collect();
    let rows_harness: Vec<(String, String, Option<String>)> = rows
        .iter()
        .map(|r| {
            (
                r.identity.clone(),
                r.name.clone(),
                r.repositories
                    .iter()
                    .find(|repo| repo.harness)
                    .map(|repo| repo.label.clone()),
            )
        })
        .collect();
    let project_key = move |project: &str| -> Option<ProjectKey> {
        let at = rows_names
            .iter()
            .position(|(identity, name)| names_project(identity, name, project))?;
        keys.get(at).cloned()
    };
    let harness_rows = rows_harness;
    let harness = move |project: &str| -> Option<String> {
        harness_rows
            .iter()
            .find(|(identity, name, _)| names_project(identity, name, project))
            .and_then(|(_, _, label)| label.clone())
    };
    let now = i64::try_from(shared.wall_secs()).unwrap_or(i64::MAX);
    let (shared, handle) = (
        std::sync::Arc::clone(shared),
        tokio::runtime::Handle::current(),
    );
    tokio::task::spawn_blocking(move || {
        let reservations = SqlReservationStore::new(
            std::sync::Arc::clone(&coordination.reservations_db),
            Default::default(),
        );
        // Its token and author are handed over by this directory, in the coordinator's name (#2816).
        let services = shared.services().cloned();
        let mut directory = InProcess::new(shared).with_services(services);
        if let CallerRole::Coordinator(id) = &caller {
            directory = directory.acting_as(format!("coordinator:{}", id.as_str()));
        }
        if let Some(row) = row_of(&rows, &project_arg(&args)) {
            directory = directory.working_for(row.identity.clone());
        }
        let ops = crate::fleet::link_start::LinkStartOps::new(
            std::sync::Arc::new(directory),
            handle,
            projects,
            crate::fleet::directory::provider_id(micold_core::sessions::session::AiCli::ClaudeCode),
            None,
        );
        let warnings = crate::workspaces::workspace_warnings::WorkspaceWarnings::new(
            std::sync::Arc::clone(&coordination.reservations_db),
            Default::default(),
        );
        let mut candidates = candidates;
        if let Err(error) = apply_room(
            &mut candidates,
            &facts,
            &*coordination.units,
            &reservations,
            now,
        ) {
            return Err(internal(error));
        }
        let placed = row_of(&rows, &project_arg(&args))
            .map(placed_of)
            .unwrap_or_default();
        let hosts = host_sessions(
            &candidates,
            &placed,
            &facts,
            &*coordination.units,
            &reservations,
            now,
        )
        .map_err(internal)?;
        let task = claimed.as_ref().map(|(task, _)| task.as_str());
        let kept = super::queue::kept_host_room(&coordination.queue_env(), task)?;
        let first = leave_kept(&mut candidates, &kept);
        let repositories =
            |project: &str| row_of(&rows, project).map(placed_of).unwrap_or_default();
        let access = |project: &str| {
            let row = row_of(&rows, project).ok_or(CallRefusal::NotFound)?;
            let checked = match &claimed {
                Some((_, checked)) => checked.clone(),
                None => project_access::repositories(coordination.tokens(), &rows, row)?,
            };
            let placed = placed_of(row);
            Ok(project_access::project(row, checked, &candidates, &placed))
        };
        let env = CallEnv {
            coordinators: &*coordination.coordinators,
            units: &*coordination.units,
            reservations: &reservations,
            ops: &ops,
            candidates: &candidates,
            project: &project_key,
            repositories: &repositories,
            harness: &harness,
            access: &access,
            warnings: Some(&warnings),
            worker_model: coordination.default_models_for_start().worker,
            now,
        };
        create_worktree_unit(&env, &caller, &args).map_err(|refused| {
            or_kept(
                name_limit(refused, &hosts),
                first.as_deref(),
                task.is_some(),
            )
        })
    })
    .await
    .map_err(internal)?
}

/// Serve a queue tool (#2778 M5, contracts/mcp-tools.md *Queue tools*) for a coordinator; a
/// worker is refused `worker_queue`. `start_task` checks what the project gives its worker (#2816),
/// claims the task, runs `create_worktree`'s start
/// on the task's project and branch, links the unit and types the brief as its first prompt; a
/// refused start puts the task back to `queued` with the start's cause (`no_capacity`).
async fn serve_queue(
    shared: &std::sync::Arc<crate::platform::runtime::Shared>,
    coordination: std::sync::Arc<crate::coordination::service::CoordinationService>,
    directory: std::sync::Arc<dyn crate::fleet::directory::LinkDirectory>,
    caller: CallerRole,
    rows: Vec<crate::workspaces::projects_store::ProjectRow>,
    tool: String,
    args: String,
) -> Result<String, CoordinatorCallError> {
    use super::queue::{admit, link_start, serve, QueueEnv};
    let CallerRole::Coordinator(id) = caller.clone() else {
        return Err(CallRefusal::Role("worker_queue").into());
    };
    let identity_of = {
        let rows: Vec<(String, String)> = rows
            .iter()
            .map(|r| (r.identity.clone(), r.name.clone()))
            .collect();
        move |named: &str| -> Option<String> {
            rows.iter()
                .find(|(identity, name)| names_project(identity, name, named))
                .map(|(identity, _)| identity.clone())
        }
    };
    let now = coordination.now();
    let handle = tokio::runtime::Handle::current();
    let blocking_tokens = std::sync::Arc::clone(&coordination);
    let blocking_directory = std::sync::Arc::clone(&directory);
    let (tool_name, call_args) = (tool.clone(), args.clone());
    let repository_rows = rows.clone();
    let queue_shared = std::sync::Arc::clone(shared);
    let pods = coordination.worker_service().cloned();
    let until = super::worker_calls::Until::of_start();
    let (template, confirmed) = match (&pods, tool.as_str()) {
        (Some(pods), "start_task") => {
            let task = args_of(&args).ok();
            let task = task.and_then(|args| text_arg(&args, "task").ok().map(str::to_owned));
            let project = super::worker_diagnostics::blocking(&coordination, move |coordination| {
                let task = coordination.queue.get(&task.unwrap_or_default());
                Ok(task.map_err(internal)?.map(|stored| stored.task.project))
            });
            let project = project.await?;
            let row = project.and_then(|project| row_of(&rows, &project));
            let identity = row.map(|row| &*row.identity);
            let (template, confirmed) = tokio::join!(
                pods.template(),
                super::worker_settings::for_start(&coordination, identity)
            );
            (Some(template), confirmed)
        }
        _ => (None, Ok(None)),
    };
    let unread = confirmed.as_ref().err().cloned();
    // The rules and the claim; `Some(task)` when a start must follow.
    let first = tokio::task::spawn_blocking(move || {
        let coordination = blocking_tokens;
        let record = coordination
            .coordinators
            .get(&id)
            .map_err(store_error)?
            .ok_or(CallRefusal::NotFound)?;
        let selection: Vec<String> = record
            .projects
            .iter()
            .map(|entry| identity_of(entry).unwrap_or_else(|| entry.clone()))
            .collect();
        let env = QueueEnv {
            now,
            ..coordination.queue_env()
        };
        let coordinator = id.as_str();
        if tool_name == "start_task" {
            let task = serde_json::from_str::<serde_json::Value>(&call_args)
                .ok()
                .and_then(|v| v.get("task").and_then(|t| t.as_str().map(str::to_owned)))
                .filter(|t| !t.trim().is_empty())
                .ok_or_else(|| refusal("invalid_argument", "task must be one non-empty string"))?;
            // Read before the claim: it decides the phase whose place is taken (FR-024).
            let fast_path = super::queue::reads_fast_path(&coordination, &task);
            let mut checked = Vec::new();
            let mut judge = |project: &str| {
                let row = row_of(&repository_rows, project).ok_or(CallRefusal::NotFound)?;
                if let Some(template) = template {
                    unread.clone().map_or(Ok(()), Err)?;
                    return super::worker_calls::judge(
                        &queue_shared,
                        &coordination,
                        &repository_rows,
                        row,
                        coordinator,
                        template,
                        until,
                    );
                }
                checked =
                    project_access::repositories(coordination.tokens(), &repository_rows, row)?;
                let candidates = candidates_for(&queue_shared, &repository_rows, project);
                let placed = placed_of(row);
                project_access::admit(&project_access::project(
                    row,
                    checked.clone(),
                    &candidates,
                    &placed,
                ))
            };
            let claimed = admit(&env, coordinator, &selection, &task, fast_path, &mut judge);
            if template.is_some()
                && claimed
                    .as_ref()
                    .is_err_and(|r| matches!(&*r.code, "no_capacity" | "kept_for_first"))
            {
                super::worker_calls::untold(&coordination, &task)?;
            }
            coordination.messages_changed();
            // The default as it is now, not as it was when the task was queued (US3.3).
            let default = coordination.default_models_for_start().worker;
            let workers = record.choices.workers.or_model(&default);
            return claimed.map(|t| (None, Some((t, checked, workers))));
        }
        let served = serve(
            &env,
            coordinator,
            &selection,
            &identity_of,
            &|identity| {
                super::pr_watch::project_repos(&repository_rows, identity)
                    .map_or_else(Vec::new, |p| p.labels)
            },
            &tool_name,
            &call_args,
        );
        if matches!(&*tool_name, "hold_task" | "run_task_first") {
            coordination.release_starts();
        }
        coordination.messages_changed();
        let (mut value, pointers) = served?;
        if tool_name == "list_queue" {
            let snapshot = handle.block_on(blocking_directory.list());
            super::worker_state::add_workers(&env, coordinator, &snapshot, &mut value)?;
        }
        deliver_or_park(&coordination, &*blocking_directory, &handle, &pointers);
        Ok((Some(value.to_string()), None))
    })
    .await
    .map_err(internal)??;
    let (task, checked, workers) = match first {
        (Some(answer), _) => return Ok(answer),
        (None, Some(started)) => started,
        (None, None) => return Err(internal("start_task claimed nothing")),
    };
    let branch = super::queue::attempt_branch(&task.task.id, task.attempt);
    if let Some(pods) = pods {
        let name = row_of(&rows, &task.task.project).map_or_else(
            || task.task.project.clone(),
            |r| display_name(&r.identity, &r.name),
        );
        let at = format!("{name} / {branch}");
        let (id, project) = (task.task.id, task.task.project);
        let start = super::worker_calls::Start {
            coordinator: task.task.coordinator,
            project,
            branch,
            task: Some(id.clone()),
            session: choice(NamedPicks::default(), None, confirmed?.as_ref(), &workers)
                .map_err(project_value)?,
            until,
        };
        super::worker_calls::accept(&pods, &coordination, start).await?;
        return Ok(serde_json::json!({ "task": id, "unit": at, "state": "starting" }).to_string());
    }
    let start_args =
        serde_json::json!({ "project": task.task.project, "branch": branch }).to_string();
    let started = start_worktree(
        shared,
        std::sync::Arc::clone(&coordination),
        std::sync::Arc::clone(&directory),
        rows,
        caller,
        start_args,
        Some((task.task.id.clone(), checked)),
    )
    .await;
    let handle = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || {
        let id = task.task.id.as_str();
        let env = QueueEnv {
            now,
            ..coordination.queue_env()
        };
        // FR-062: a refused start, or one whose unit cannot be linked, leaves the task `queued`;
        // the cause names no daemon.
        let (started, unit_id) = match started {
            Ok((answer, unit)) => (Some(answer), Ok(unit)),
            Err(refused) => (None, Err(refused)),
        };
        let linked = link_start(&env, id, unit_id);
        coordination.messages_changed();
        let unit_id = linked?;
        let started = started.unwrap_or_default();
        let unit = coordination
            .units
            .units()
            .map_err(internal)?
            .into_iter()
            .find(|u| u.record.id.as_str() == unit_id);
        // The brief is the worker's first prompt (FR-062).
        let snapshot = handle.block_on(directory.list());
        let placed = unit.and_then(|unit| {
            let (session, _, _) = session_place(&snapshot, &unit, &Default::default()).ok()?;
            Some((unit, session))
        });
        if let Some((unit, session)) = placed {
            if unit.parking.brief_due {
                // It was put on hold while it started: the look at the sessions stops it, and it reads
                // its brief once the task was resumed and has room (#2956 FR-031).
            } else if let Err(error) = handle.block_on(directory.send_prompt(
                &unit.daemon,
                &session,
                &first_prompt(
                    &task,
                    coordination.queue.plan(id).ok().flatten().map(|(p, _)| p),
                ),
                Vec::new(),
            )) {
                tracing::warn!(task = id, error = %error.message, "queue: the brief was not typed");
            }
        } else {
            tracing::warn!(
                task = id,
                "queue: the started session is not in the snapshot"
            );
        }
        let unit_ref = serde_json::from_str::<serde_json::Value>(&started)
            .ok()
            .and_then(|v| v.get("ref").cloned())
            .unwrap_or(serde_json::Value::Null);
        Ok(serde_json::json!({ "task": id, "unit": unit_ref }).to_string())
    })
    .await
    .map_err(internal)?
}

/// The most starts one auto-start pass makes.
const AUTO_START_PASS: usize = 50;

/// Refusals that leave a task in TODO for the next tick; any other one is a failed start (#2910).
const NO_ROOM: &[&str] = &[
    "no_capacity",
    "kept_for_first",
    "task_waiting",
    "task_blocked",
    "task_running",
    "task_finished",
    "unknown_task",
    "project_not_assigned",
];

/// Auto-start (#2910): start the next startable queued task of a running coordinator while the
/// board has room, one at a time (the board is read again after each start), by calling
/// `start_task` itself, so the rules, the project's access and the start are those of the
/// coordinator's own call. Stops at the first pick that cannot start. A start that fails for a
/// cause other than no room is told once and held until the coordinator acts. Only called while a
/// daemon has room, or where a worker gets a pod of its own: the places are read here then.
///
/// `first`: the tasks marked to run first instead, with auto-start on or off (#2956 FR-016).
pub(super) async fn start_tick(
    first: bool,
    shared: &std::sync::Arc<crate::platform::runtime::Shared>,
    coordination: &std::sync::Arc<crate::coordination::service::CoordinationService>,
    directory: &std::sync::Arc<dyn crate::fleet::directory::LinkDirectory>,
) {
    for _ in 0..AUTO_START_PASS {
        let store = std::sync::Arc::clone(coordination);
        let picked = tokio::task::spawn_blocking(move || {
            let env = super::queue::QueueEnv {
                now: store.now(),
                ..store.queue_env()
            };
            let running = super::queue::running_coordinators(&store)?;
            let pick = if first {
                super::queue::first_start_next(&env, &running)?
            } else {
                super::queue::auto_start_next(&env, &running)?
            };
            Ok::<_, CoordinatorCallError>((
                pick,
                store.projects().rows.list().map_err(store_error)?,
            ))
        })
        .await;
        let (pick, rows) = match picked {
            Ok(Ok((Some(pick), rows))) => (pick, rows),
            Ok(Ok((None, _))) => return,
            Ok(Err(refused)) => {
                tracing::debug!(code = %refused.code, "auto-start: nothing picked");
                return;
            }
            Err(error) => {
                tracing::warn!(%error, "auto-start: the pick panicked");
                return;
            }
        };
        // Before the claim: a start that is refused a place moves its task there and back.
        if let Some(pods) = coordination.worker_service() {
            if !super::announce::room_to_start(pods, coordination).await {
                return;
            }
        }
        let started = serve_queue(
            shared,
            std::sync::Arc::clone(coordination),
            std::sync::Arc::clone(directory),
            CallerRole::Coordinator(CoordinatorId::new(pick.coordinator.as_str())),
            rows,
            "start_task".to_owned(),
            serde_json::json!({ "task": pick.task }).to_string(),
        )
        .await;
        let no_room = started
            .as_ref()
            .is_err_and(|e| NO_ROOM.contains(&e.code.as_str()));
        if no_room {
            return;
        }
        let failed = started.is_err();
        let (store, dir, handle) = (
            std::sync::Arc::clone(coordination),
            std::sync::Arc::clone(directory),
            tokio::runtime::Handle::current(),
        );
        let _ = tokio::task::spawn_blocking(move || {
            let env = super::queue::QueueEnv {
                now: store.now(),
                ..store.queue_env()
            };
            let Some(task) = store.queue.get(&pick.task).ok().flatten() else {
                return;
            };
            let unit = started
                .as_ref()
                .ok()
                .and_then(|a| serde_json::from_str::<serde_json::Value>(a).ok())
                .and_then(|v| v["unit"].as_str().map(str::to_owned))
                .unwrap_or_default();
            let told =
                super::queue::tell_auto_start(&env, &task, started.as_ref().map(|_| unit.as_str()));
            store.messages_changed();
            match told {
                Ok(pointers) => {
                    let left = deliver_pointers(&store, &*dir, &handle, &pointers);
                    store.outbox.park(store.now(), left);
                }
                Err(error) => tracing::warn!(code = %error.code, "auto-start: not told"),
            }
        })
        .await;
        if failed {
            return;
        }
    }
}

/// The first prompt of a task's worker: the brief, and what its phase asks of it (#2814).
/// A later start hears why the last one was sent back, and its plan (FR-045).
pub(super) fn first_prompt(task: &super::queue_store::StoredTask, plan: Option<String>) -> String {
    let mut brief = task.brief.clone();
    if task.attempt > 1 {
        if let Some(note) = &task.reject_note {
            brief.push_str(&format!("\n\nThe user sent the last attempt back: {note}"));
        }
        if let Some(plan) = plan {
            brief.push_str(&format!("\n\nThe plan of the last attempt:\n{plan}"));
        }
    }
    if !task.place_in(micold_core::coordination::board::Phase::Plan) {
        return brief;
    }
    format!(
        "{}\n\n(Your task is in PLAN: read and explore, then call the MCP tool `record_plan` with \
         your plan before you change code. It answers whether you may go on; a `phase_open` event \
         in your inbox tells you when you had to wait.)",
        brief
    )
}

/// Serve a messaging tool (#2778 M3) for `session`: a coordinator by its runtime row, a worker
/// by the unit it runs as; then type the due pointers into their readers' sessions.
async fn serve_messages(
    coordination: std::sync::Arc<crate::coordination::service::CoordinationService>,
    directory: std::sync::Arc<dyn crate::fleet::directory::LinkDirectory>,
    caller: CallerRole,
    session: String,
    tool: String,
    args: String,
    now: i64,
) -> Result<String, CoordinatorCallError> {
    use super::messages::{serve, Caller, MessageEnv};
    let handle = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || {
        let who = caller_of(&coordination, caller, session)?;
        let env = MessageEnv {
            messages: &*coordination.messages,
            units: &*coordination.units,
            now,
        };
        if matches!(tool.as_str(), "report_done" | "ask_coordinator") {
            worker_may_act(&coordination, &who)?;
        }
        // Before the answer: a worker on hold reads it when its task goes on (#2956).
        let later = if tool == "answer_question" {
            asker_waits(&coordination, &env, &who, &args)?
        } else {
            None
        };
        if let (Caller::Worker { unit, .. }, "report_done") = (&who, tool.as_str()) {
            let names_pr = args_of(&args)
                .is_ok_and(|a| a["prs"].as_array().is_some_and(|prs| !prs.is_empty()));
            if names_pr {
                super::board::check_report(&coordination.queue_env(), unit.record.id.as_str())?;
            }
        }
        let served = serve(&env, &who, &tool, &args);
        coordination.messages_changed();
        let (mut value, pointers) = served?;
        let delivery = deliver_or_park(&coordination, &*directory, &handle, &pointers);
        mark_delivery(&mut value, &tool, delivery);
        if let Some(code) = later {
            super::holds::read_later(&mut value, code);
        }
        if let (Caller::Worker { unit, .. }, "report_done") = (&who, tool.as_str()) {
            // FR-070: a done's PRs register their monitors and link the unit; never a failure.
            let stored = micold_core::coordination::message::MessageStore::list(
                &*coordination.messages,
                unit.record.coordinator.as_str(),
            )
            .ok();
            let prs = stored
                .and_then(|all| {
                    all.into_iter()
                        .find(|(m, _)| Some(m.id.as_str()) == value["id"].as_str())
                        .map(|(m, _)| m.message.prs)
                })
                .unwrap_or_default();
            if !prs.is_empty() {
                let env = super::pr_watch::PrEnv {
                    prs: &coordination.prs,
                    messages: &*coordination.messages,
                    units: &*coordination.units,
                    now,
                };
                value["prs"] =
                    serde_json::Value::Array(super::pr_watch::link_done(&env, unit, &prs));
                let told =
                    super::pr_watch::reported_fresh(&coordination, &env, unit.record.id.as_str());
                // The `done` and its links are stored also when the report is refused.
                coordination.prs_wake.notify_one();
                coordination.messages_changed();
                deliver_or_park(&coordination, &*directory, &handle, &told?);
            }
        }
        if matches!(tool.as_str(), "report_done" | "answer_question") {
            super::queue::board_changed(&coordination, &*directory, &handle, false);
        }
        Ok(value.to_string())
    })
    .await
    .map_err(internal)?
}

/// Refuses the call of a worker whose task is on hold (#2956).
fn worker_may_act(
    coordination: &crate::coordination::service::CoordinationService,
    who: &super::messages::Caller,
) -> Result<(), CoordinatorCallError> {
    match who {
        super::messages::Caller::Worker { unit, .. } => {
            super::holds::worker_may_act(&coordination.queue, unit.record.id.as_str())
        }
        super::messages::Caller::Coordinator { .. } => Ok(()),
    }
}

/// How the task of the worker whose question `args` answers waits, when it does.
fn asker_waits(
    coordination: &crate::coordination::service::CoordinationService,
    env: &super::messages::MessageEnv<'_>,
    who: &super::messages::Caller,
    args: &str,
) -> Result<Option<&'static str>, CoordinatorCallError> {
    let super::messages::Caller::Coordinator { id, .. } = who else {
        return Ok(None);
    };
    let args = args_of(args)?;
    let Some(request) = args.get("request_id").and_then(serde_json::Value::as_str) else {
        return Ok(None);
    };
    let (question, _) = super::messages::find_question(env, id, request)?;
    let Some(unit) = question.message.unit.as_deref() else {
        return Ok(None);
    };
    match super::holds::guard(
        &coordination.queue,
        env.units,
        super::holds::Named::Unit(unit),
    ) {
        Ok(()) => Ok(None),
        Err(refused) => super::holds::waits_code(&refused).map(Some).ok_or(refused),
    }
}

/// The messaging caller `caller`'s `session` is: a coordinator, or a worker by its unit.
fn caller_of(
    coordination: &crate::coordination::service::CoordinationService,
    caller: CallerRole,
    session: String,
) -> Result<super::messages::Caller, CoordinatorCallError> {
    use super::messages::Caller;
    Ok(match caller {
        CallerRole::Coordinator(id) => Caller::Coordinator {
            id: id.as_str().to_owned(),
            session,
        },
        CallerRole::Worker => {
            let unit = coordination
                .units
                .units()
                .map_err(internal)?
                .into_iter()
                .rev()
                .find(|u| u.session_id.as_deref() == Some(session.as_str()))
                .ok_or_else(|| {
                    refusal(
                        "not_found",
                        "this session is not a coordinator's worker: it has no coordinator to message",
                    )
                })?;
            Caller::Worker {
                unit: Box::new(unit),
                session,
            }
        }
    })
}

/// Serve a PR tool (#2778 M6, contracts/mcp-tools.md *PR tools*): `report_pr` from a worker, the
/// rest from a coordinator. A registration wakes the poller.
#[allow(clippy::too_many_arguments)]
async fn serve_prs(
    coordination: std::sync::Arc<crate::coordination::service::CoordinationService>,
    directory: std::sync::Arc<dyn crate::fleet::directory::LinkDirectory>,
    caller: CallerRole,
    session: String,
    rows: Vec<crate::workspaces::projects_store::ProjectRow>,
    tool: String,
    args: String,
    now: i64,
) -> Result<String, CoordinatorCallError> {
    use super::pr_watch::{serve, PrEnv, ProjectRepos};
    let handle = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || {
        let who = caller_of(&coordination, caller, session)?;
        let project_of =
            |named: &str| -> Option<ProjectRepos> { super::pr_watch::project_repos(&rows, named) };
        let selection: Vec<String> = match &who {
            super::messages::Caller::Coordinator { id, .. } => coordination
                .coordinators
                .get(&micold_core::coordination::unit::CoordinatorId::new(id))
                .map_err(store_error)?
                .ok_or(CallRefusal::NotFound)?
                .projects
                .iter()
                .map(|p| project_of(p).map_or_else(|| p.clone(), |r| r.identity))
                .collect(),
            super::messages::Caller::Worker { .. } => vec![],
        };
        let env = PrEnv {
            prs: &coordination.prs,
            messages: &*coordination.messages,
            units: &*coordination.units,
            now,
        };
        let queue = coordination.queue_env();
        // The item the pull request belongs to: the worker's own, or the one `watch_pr` names.
        let unit = match (&who, tool.as_str()) {
            (super::messages::Caller::Worker { unit, .. }, "report_pr") => {
                worker_may_act(&coordination, &who)?;
                super::board::check_report(&queue, unit.record.id.as_str())?;
                Some(unit.record.id.as_str().to_owned())
            }
            (super::messages::Caller::Coordinator { id, .. }, "watch_pr") => {
                let unit = watched_unit(&queue, id, &args)?;
                if let Some(unit) = &unit {
                    super::pr_watch::check_watched(
                        unit,
                        &selection,
                        &project_of,
                        &args_of(&args)?,
                    )?;
                }
                unit.map(|unit| unit.record.id.as_str().to_owned())
            }
            _ => None,
        };
        let (mut value, registered) = serve(&env, &who, &selection, &project_of, &tool, &args)?;
        if let (Some(unit), super::messages::Caller::Coordinator { id, .. }, true) =
            (&unit, &who, registered)
        {
            let of = |name: &str| value[name].as_str().unwrap_or_default().to_owned();
            let number = value["number"].as_u64().unwrap_or_default();
            env.prs
                .register(
                    id,
                    &of("project"),
                    &of("repository"),
                    number,
                    Some(unit),
                    now,
                )
                .map_err(internal)?;
        }
        if let (Some(unit), true) = (&unit, registered) {
            let pointers = super::pr_watch::reported_fresh(&coordination, &env, unit)?;
            deliver_or_park(&coordination, &*directory, &handle, &pointers);
            if tool == "report_pr" {
                // The report is stored: without its board the answer is only shorter.
                let item = super::board::report_answer(&queue, unit).unwrap_or_else(|error| {
                    tracing::warn!(code = %error.code, "report_pr: the board was not read");
                    None
                });
                if let Some(serde_json::Value::Object(item)) = item {
                    for (key, field) in item {
                        value[key.as_str()] = field;
                    }
                }
            }
        }
        if registered {
            coordination.prs_wake.notify_one();
            coordination.messages_changed();
        }
        Ok(value.to_string())
    })
    .await
    .map_err(internal)?
}

/// The unit of the item `watch_pr`'s `task` names (#2814): one of the coordinator's, past PLAN.
fn watched_unit(
    queue: &super::queue::QueueEnv<'_>,
    coordinator: &str,
    args: &str,
) -> Result<Option<micold_core::coordination::unit::StoredUnit>, CoordinatorCallError> {
    let args = args_of(args)?;
    let Some(task) = args.get("task").and_then(serde_json::Value::as_str) else {
        return Ok(None);
    };
    let task = queue
        .queue
        .get(task)
        .map_err(internal)?
        .filter(|t| t.task.coordinator == coordinator)
        .ok_or_else(|| refusal("unknown_task", "no such task in your queue"))?;
    let unit = task
        .unit
        .clone()
        .filter(|_| task.is_open())
        .ok_or_else(|| {
            refusal(
                "wrong_phase",
                "the task has no worker: start it with start_task first",
            )
        })?;
    super::board::check_report(queue, &unit)?;
    let units = queue.units.units().map_err(internal)?;
    units
        .into_iter()
        .find(|u| u.record.id.as_str() == unit)
        .map(Some)
        .ok_or_else(|| refusal("wrong_phase", "the task's worker is gone: close its unit"))
}

/// Serve `record_plan` (#2814 FR-021) of a worker: the plan is stored, the item moves when it may,
/// and its comment is posted off the caller's path.
async fn serve_plan(
    coordination: std::sync::Arc<crate::coordination::service::CoordinationService>,
    directory: std::sync::Arc<dyn crate::fleet::directory::LinkDirectory>,
    caller: CallerRole,
    session: String,
    args: String,
) -> Result<String, CoordinatorCallError> {
    let handle = tokio::runtime::Handle::current();
    let posting = std::sync::Arc::clone(&coordination);
    let answer = tokio::task::spawn_blocking(move || {
        let super::messages::Caller::Worker { unit, .. } =
            caller_of(&coordination, caller, session)?
        else {
            return Err(refusal(
                "coordinator_record_plan",
                "a coordinator has no plan to record; its workers do",
            ));
        };
        super::holds::worker_may_act(&coordination.queue, unit.record.id.as_str())?;
        let args = args_of(&args)?;
        let plan = args
            .get("plan")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        let (value, pointers) =
            super::board::record_plan(&coordination.queue_env(), unit.record.id.as_str(), plan)?;
        coordination.messages_changed();
        deliver_or_park(&coordination, &*directory, &handle, &pointers);
        Ok(value.to_string())
    })
    .await
    .map_err(internal)??;
    tokio::task::spawn_blocking(move || super::queue::post_plans(&posting));
    Ok(answer)
}

/// Serve `report_plan_invalid` (#2814 FR-006) of a worker about its own item, or of a coordinator
/// about a task of its queue.
async fn serve_plan_invalid(
    coordination: std::sync::Arc<crate::coordination::service::CoordinationService>,
    directory: std::sync::Arc<dyn crate::fleet::directory::LinkDirectory>,
    caller: CallerRole,
    session: String,
    args: String,
) -> Result<String, CoordinatorCallError> {
    use super::board::PlanOf;
    let handle = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || {
        let who = caller_of(&coordination, caller, session)?;
        worker_may_act(&coordination, &who)?;
        let args = args_of(&args)?;
        let item = match &who {
            super::messages::Caller::Worker { unit, .. } => PlanOf::Unit(unit.record.id.as_str()),
            super::messages::Caller::Coordinator { id, .. } => PlanOf::Task {
                coordinator: id,
                task: text_arg(&args, "task")?,
            },
        };
        let reason = text_arg(&args, "reason")?;
        let (value, pointers) =
            super::board::plan_invalid(&coordination.queue_env(), item, reason)?;
        coordination.messages_changed();
        deliver_or_park(&coordination, &*directory, &handle, &pointers);
        Ok(value.to_string())
    })
    .await
    .map_err(internal)?
}

/// How an answer reached its reader, as `answer_question` tells the coordinator.
pub const DELIVERED: &str = "typed";
/// The reader's session took nothing now; the runtime types it again on its next tick.
pub const DELIVERY_QUEUED: &str = "queued";
/// An earlier pointer to the reader is still outstanding, so none was typed for this answer.
pub const DELIVERY_OUTSTANDING: &str = "outstanding";

/// Adds how the answer reached its reader to the result of `answer_question`.
pub fn mark_delivery(value: &mut serde_json::Value, tool: &str, delivery: &str) {
    if tool == "answer_question" {
        value["delivery"] = delivery.into();
    }
}

/// [`deliver_pointers`], then parks the pointers that were not typed so the next tick of the
/// capacity watch types them again: a worker that was idle or not placed when its answer came
/// still gets it (#2899), and no pointer that nobody typed keeps the next one from its reader (#2995).
/// Says how it went. **Blocking.**
pub fn deliver_or_park(
    coordination: &crate::coordination::service::CoordinationService,
    directory: &dyn crate::fleet::directory::LinkDirectory,
    handle: &tokio::runtime::Handle,
    pointers: &[super::messages::Pointer],
) -> &'static str {
    if pointers.is_empty() {
        return DELIVERY_OUTSTANDING;
    }
    let left = deliver_pointers(coordination, directory, handle, pointers);
    if left.is_empty() {
        return DELIVERED;
    }
    coordination.outbox.park(coordination.now(), left);
    DELIVERY_QUEUED
}

/// Type each pointer into its reader's session (data-model.md, *Pointer rule*): a worker's
/// session, or the coordinator's from its runtime row, on whichever daemon the snapshot places
/// it. A failed delivery is logged; the message stays stored for the reader's next `read_inbox`. The
/// pointers that were not typed: their session is not placed now, or took none. **Blocking.**
pub(crate) fn deliver_pointers(
    coordination: &crate::coordination::service::CoordinationService,
    directory: &dyn crate::fleet::directory::LinkDirectory,
    handle: &tokio::runtime::Handle,
    pointers: &[super::messages::Pointer],
) -> Vec<super::messages::Pointer> {
    let mut left = Vec::new();
    if pointers.is_empty() {
        return left;
    }
    let snapshot = handle.block_on(directory.list());
    let live = coordination.coordinator_runtime.live().unwrap_or_default();
    let parked: Vec<String> = coordination
        .units
        .units()
        .unwrap_or_default()
        .into_iter()
        .filter(StoredUnit::is_parked)
        .filter_map(|u| u.session_id)
        .collect();
    for pointer in pointers {
        // Typing would start a parked session; its resume types what is unread (#2814 FR-032).
        if pointer.session.as_ref().is_some_and(|s| parked.contains(s)) {
            continue;
        }
        // One on hold that was not stopped yet is told by its resume too (#2956).
        if let Some(session) = pointer.session.as_deref() {
            match coordination
                .queue
                .held_worker(super::holds::Named::Session(session))
            {
                Ok(None) => {}
                Ok(Some(_)) => continue,
                Err(error) => {
                    tracing::warn!(%error, "a pointer waits: its task was not read");
                    left.push(pointer.clone());
                    continue;
                }
            }
        }
        let session = pointer.session.clone().or_else(|| {
            live.iter()
                .find(|r| r.coordinator == pointer.coordinator)
                .and_then(|r| r.session.clone())
        });
        let Some(session) = session else {
            tracing::debug!(coordinator = %pointer.coordinator, "no live session for a pointer");
            left.push(pointer.clone());
            continue;
        };
        let Some(daemon) = daemon_of_session(&snapshot, &session) else {
            tracing::debug!(coordinator = %pointer.coordinator, "a pointer's session is not placed");
            left.push(pointer.clone());
            continue;
        };
        if let Err(error) =
            handle.block_on(directory.send_prompt(&daemon, &session, &pointer.text, Vec::new()))
        {
            tracing::warn!(coordinator = %pointer.coordinator, error = %error.message, "pointer not delivered");
            left.push(pointer.clone());
        }
    }
    left
}

/// The daemon whose snapshot rows hold `session`.
fn daemon_of_session(
    snapshot: &micold_core::platform::client_api::messages::Snapshot,
    session: &str,
) -> Option<String> {
    let session = snapshot.sessions.iter().find(|s| s.id == session)?;
    let location = snapshot
        .locations
        .iter()
        .find(|l| l.id == session.location_id)?;
    snapshot
        .projects
        .iter()
        .find(|p| p.id == location.project_id)
        .map(|p| p.daemon_id.clone())
}

/// A project as `neighbourhood` lists it: no daemon, no path (FR-085).
pub struct ProjectFacts {
    pub name: String,
    pub identity: String,
    /// Each repository's label and URL.
    pub repositories: Vec<(String, Option<String>)>,
}

/// What the tools after `create_worktree` are served over.
pub struct ToolEnv<'a> {
    pub coordinators: &'a dyn CoordinatorStore,
    pub units: &'a dyn UnitStore,
    pub directory: &'a dyn crate::fleet::directory::LinkDirectory,
    pub projects: &'a [ProjectFacts],
    /// The messages, so a deleted worker's questions close `asker gone` (FR-036); `None` in
    /// tests that do not message.
    pub messages: Option<&'a dyn micold_core::coordination::message::MessageStore>,
    /// The sessions of `running` units the exit watch found lost (#2823): of a unit that reported
    /// done, which stays `running` for `close_unit`.
    pub lost: std::collections::BTreeSet<String>,
    /// The board: nobody starts, or puts input into, the worker of a task on hold (#2956). `None` in
    /// tests without one.
    pub queue: Option<&'a crate::coordination::queue_store::SqlQueueStore>,
}

/// The refusal for a unit whose session is not there to call (#2823): it ended, or for now its
/// machine does not answer.
fn no_session(ended: bool) -> CoordinatorCallError {
    if ended {
        refusal(
            "unit_ended",
            "this worker ended: its session is gone and does not come back",
        )
    } else {
        refusal(
            "unit_unreachable",
            "this worker's machine does not answer now; when it stays away the worker ends as stopped",
        )
    }
}

/// The event of a worker with what its coordinator typed while its task was on hold (#2956).
const SESSION_INPUT_EVENT: &str = "session_input";

/// Keeps `text`, which the coordinator typed for `unit`, whose task waits as `code` says: it reads it
/// when the task goes on.
fn keep_input(
    env: &ToolEnv<'_>,
    messages: &dyn micold_core::coordination::message::MessageStore,
    unit: &StoredUnit,
    text: &str,
    code: &str,
) -> Result<String, CoordinatorCallError> {
    let Some(session) = unit.session_id.as_deref() else {
        return Err(no_session(false));
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    let menv = super::messages::MessageEnv {
        messages,
        units: env.units,
        now,
    };
    // Its pointer is typed by the resume.
    super::messages::store_event_for(
        &menv,
        unit.record.coordinator.as_str(),
        Some(session),
        Some(unit.record.id.as_str()),
        &uuid::Uuid::new_v4().to_string(),
        SESSION_INPUT_EVENT,
        "your coordinator wrote while your task was on hold",
        text,
    )?;
    let mut value = serde_json::json!({
        "ref": unit_ref(env.projects, unit),
        "session": session,
    });
    super::holds::read_later(&mut value, code);
    Ok(value.to_string())
}

/// Refused while the task of `unit` is on hold or waits for room after it.
fn awake(env: &ToolEnv<'_>, unit: &StoredUnit) -> Result<(), CoordinatorCallError> {
    let named = super::holds::Named::Unit(unit.record.id.as_str());
    match env.queue {
        Some(queue) => super::holds::guard(queue, env.units, named),
        None => Ok(()),
    }
}

/// `unit`, refused when it ended: its session may still be listed, but nothing may prompt or start
/// it (#2823).
fn running(unit: StoredUnit) -> Result<StoredUnit, CoordinatorCallError> {
    if unit.record.state == UnitState::Running {
        Ok(unit)
    } else {
        Err(no_session(true))
    }
}

pub(super) fn args_of(args: &str) -> Result<serde_json::Value, CoordinatorCallError> {
    serde_json::from_str(args).map_err(|e| refusal("invalid_argument", e.to_string()))
}

pub(super) fn text_arg<'a>(
    args: &'a serde_json::Value,
    name: &str,
) -> Result<&'a str, CoordinatorCallError> {
    args.get(name)
        .and_then(serde_json::Value::as_str)
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| {
            refusal(
                "invalid_argument",
                format!("{name} must be one non-empty string"),
            )
        })
}

fn api(error: crate::fleet::directory::ApiError) -> CoordinatorCallError {
    internal(error.message)
}

/// The refusals whose sentence is fixed text, or repeats only what the caller typed: it can name no
/// daemon, path or token.
const FIXED_REFUSALS: [&str; 7] = [
    "app_handled",
    "blank_prompt",
    "daemon_outdated",
    "needs_terminal",
    "not_structured",
    "session_not_running",
    "turn_in_progress",
];

/// A session operation's refusal as the coordinator reads it: the reason the web client is given
/// for the same request (#3000), with its sentence only when that is one of [`FIXED_REFUSALS`]
/// (FR-013); any other sentence goes to the log. A failure of a disk, of git or of the
/// orchestrator itself is not a refusal and stays `internal`, as every other failure does.
fn session_refusal(error: crate::fleet::directory::ApiError) -> CoordinatorCallError {
    use micold_core::platform::client_api::messages::ErrorCode;
    let reason = match (error.reason.as_deref(), error.code) {
        (_, ErrorCode::DaemonUnreachable | ErrorCode::Timeout) => return no_session(false),
        (Some("io_failed" | "git_failed" | "internal"), _) => return api(error),
        (Some("not_found"), _) | (None, ErrorCode::NotFound) => {
            return refusal("not_found", "no such session")
        }
        (Some(reason), _) => reason,
        (None, _) => return api(error),
    };
    if FIXED_REFUSALS.contains(&reason) {
        return refusal(reason, error.message);
    }
    tracing::warn!(reason, error = %error.message, "a session operation was refused");
    refusal(
        reason,
        "the session did not take this; the orchestrator's log says why",
    )
}

/// The session of `unit` and where it is: `(project id, location id)` from the snapshot, so a
/// result never names a daemon. A session that is not there is [`no_session`], `ended` when the
/// unit is or its session is in `lost`.
fn session_place(
    snapshot: &micold_core::platform::client_api::messages::Snapshot,
    unit: &StoredUnit,
    lost: &std::collections::BTreeSet<String>,
) -> Result<(String, String, String), CoordinatorCallError> {
    let session_id = unit.session_id.clone().ok_or(CallRefusal::NotFound)?;
    let session = snapshot
        .sessions
        .iter()
        .find(|s| s.id == session_id)
        .ok_or_else(|| {
            no_session(unit.record.state != UnitState::Running || lost.contains(&session_id))
        })?;
    let project = snapshot
        .locations
        .iter()
        .find(|l| l.id == session.location_id)
        .map(|l| l.project_id.clone())
        .ok_or(CallRefusal::NotFound)?;
    Ok((session_id, project, session.location_id.clone()))
}

/// The project of `project` (a call's spelling) among `projects`.
fn key_in(projects: &[ProjectFacts], project: &str) -> Option<ProjectKey> {
    projects
        .iter()
        .find(|p| names_project(&p.identity, &p.name, project))
        .map(|p| ProjectKey {
            identity: p.identity.clone(),
            name: p.name.clone(),
        })
}

/// `project / worktree` of `unit`, the project by the name the coordinator reads.
fn unit_ref(projects: &[ProjectFacts], unit: &StoredUnit) -> String {
    let name = projects
        .iter()
        .find(|p| p.identity == unit.record.project)
        .map_or(unit.record.project.as_str(), |p| p.name.as_str());
    format!("{name} / {}", unit.record.worktree)
}

fn unit_row(
    snapshot: &micold_core::platform::client_api::messages::Snapshot,
    projects: &[ProjectFacts],
    unit: &StoredUnit,
) -> serde_json::Value {
    let session = unit
        .session_id
        .as_deref()
        .and_then(|id| snapshot.sessions.iter().find(|s| s.id == id));
    serde_json::json!({
        "ref": unit_ref(projects, unit),
        "state": unit.record.state.as_str(),
        "session": unit.session_id,
        "running": session.is_some_and(|s| s.exit_status.is_none()),
        "model": session.and_then(|s| s.model.clone()),
    })
}

/// Serve `create_session`, `start_session`, `get_session`, `list_sessions`, `read_session_output`,
/// `send_session_input`, `delete_worktree` and `neighbourhood` for the caller's own units, over
/// the same authorization as `create_worktree` (contracts/mcp-tools.md).
pub fn serve_tool(
    env: &ToolEnv<'_>,
    handle: &tokio::runtime::Handle,
    caller: &CallerRole,
    tool: &str,
    args: &str,
) -> Result<String, CoordinatorCallError> {
    let args = args_of(args)?;
    let id = coordinator_of(caller, tool)?.clone();
    // The tool schemas name the target `session` (a session id or a unit ref); `ref` is the unit
    // ref `list_sessions` returns. Either spelling reaches the same unit (#2815).
    let ref_of = |args: &serde_json::Value| -> Result<StoredUnit, CoordinatorCallError> {
        let target = match text_arg(args, "ref") {
            Ok(value) => value,
            Err(_) => text_arg(args, "session").map_err(|_| {
                refusal(
                    "invalid_argument",
                    "session must be one non-empty string: a session id or a unit ref from list_sessions",
                )
            })?,
        };
        if split_project_ref(target).is_none() {
            let units = env.units.units().map_err(internal)?;
            return units
                .into_iter()
                .find(|u| u.session_id.as_deref() == Some(target) && u.record.coordinator == id)
                .ok_or_else(|| CallRefusal::NotFound.into());
        }
        let project_of = |project: &str| key_in(env.projects, project);
        match resolve_unit(env.units, caller, tool, target, &project_of) {
            // The unit ended (#2823): the caller reads that, not that there was none. A delete
            // stays with live units: the worktree may be another unit's by now.
            Err(CallRefusal::NotFound) if tool != "delete_worktree" => {
                ended_unit(env.units, &id, target, &project_of)
            }
            found => Ok(found?),
        }
    };
    let result = match tool {
        "neighbourhood" => {
            let record = env
                .coordinators
                .get(&id)
                .map_err(store_error)?
                .ok_or(CallRefusal::NotFound)?;
            let projects: Vec<_> = env
                .projects
                .iter()
                .filter(|p| {
                    let key = ProjectKey {
                        identity: p.identity.clone(),
                        name: p.name.clone(),
                    };
                    record.projects.iter().any(|n| selects(n, &key))
                })
                .map(|p| {
                    serde_json::json!({
                        "project": p.name,
                        "repositories": p.repositories.iter()
                            .map(|(label, url)| serde_json::json!({"label": label, "url": url}))
                            .collect::<Vec<_>>(),
                    })
                })
                .collect();
            serde_json::json!({"role": "coordinator", "name": record.name, "project": null, "projects": projects})
        }
        "list_sessions" => {
            let snapshot = handle.block_on(env.directory.list());
            let rows: Vec<_> = env
                .units
                .units()
                .map_err(internal)?
                .iter()
                .filter(|u| u.record.coordinator == id && u.record.state == UnitState::Running)
                .map(|u| unit_row(&snapshot, env.projects, u))
                .collect();
            serde_json::json!({ "sessions": rows })
        }
        "get_session" => {
            let unit = ref_of(&args)?;
            unit_row(&handle.block_on(env.directory.list()), env.projects, &unit)
        }
        "read_session_output" => {
            let unit = ref_of(&args)?;
            let lines = args
                .get("lines")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(50);
            let lines = usize::try_from(lines.clamp(1, 500)).unwrap_or(50);
            let snapshot = handle.block_on(env.directory.list());
            let (session, project, _) = session_place(&snapshot, &unit, &env.lost)?;
            let entries = handle
                .block_on(
                    env.directory
                        .read_session(&unit.daemon, &project, &session, false),
                )
                .map_err(api)?;
            let from = entries.len().saturating_sub(lines);
            serde_json::json!({ "output": &entries[from..] })
        }
        // A worker interrupted by a restart of its machine goes on in its conversation; one that
        // runs is left as it is, and one that ended is not brought back (#2823).
        "start_session" => {
            let unit = running(ref_of(&args)?)?;
            awake(env, &unit)?;
            let snapshot = handle.block_on(env.directory.list());
            let (session, _, _) = session_place(&snapshot, &unit, &env.lost)?;
            let lifecycle = handle
                .block_on(env.directory.start_session(&unit.daemon, &session))
                .map_err(session_refusal)?;
            serde_json::json!({ "lifecycle": lifecycle })
        }
        "send_session_input" | "create_session" => {
            let unit = running(ref_of(&args)?)?;
            let waits = awake(env, &unit);
            let text = text_arg(
                &args,
                if tool == "create_session" {
                    "prompt"
                } else {
                    "text"
                },
            )?;
            if let Err(refused) = waits {
                let code = super::holds::waits_code(&refused);
                return match (code, env.messages) {
                    (Some(code), Some(messages)) if tool == "send_session_input" => {
                        keep_input(env, messages, &unit, text, code)
                    }
                    _ => Err(refused),
                };
            }
            let snapshot = handle.block_on(env.directory.list());
            let (session, _, _) = session_place(&snapshot, &unit, &env.lost)?;
            let (daemon, directory) = (&unit.daemon, env.directory);
            let named = if tool == "create_session" {
                named_picks(&args)?.0
            } else {
                NamedPicks::default()
            };
            let (model, effort) = SessionPicks {
                model: named.model.clone().unwrap_or_default(),
                effort: named.effort.clone().unwrap_or_default(),
            }
            .to_stored();
            if named.model.is_some() {
                handle
                    .block_on(directory.set_model(daemon, &session, model.as_deref()))
                    .map_err(api)?;
            }
            if named.effort.is_some() {
                handle
                    .block_on(directory.set_effort(daemon, &session, effort.as_deref()))
                    .map_err(api)?;
            }
            handle
                .block_on(
                    env.directory
                        .send_prompt(&unit.daemon, &session, text, Vec::new()),
                )
                .map_err(session_refusal)?;
            serde_json::json!({
                "ref": unit_ref(env.projects, &unit),
                "session": session,
            })
        }
        "delete_worktree" => {
            let unit = ref_of(&args)?;
            let snapshot = handle.block_on(env.directory.list());
            let (session, project, location) = session_place(&snapshot, &unit, &env.lost)?;
            handle
                .block_on(env.directory.end_session(&unit.daemon, &session))
                .map_err(session_refusal)?;
            let mut locations = vec![(project, location)];
            if let Some(workspace) = &unit.workspace {
                locations = workspace
                    .sources
                    .iter()
                    .filter_map(|(_, path)| {
                        snapshot
                            .locations
                            .iter()
                            .find(|l| &l.id == path)
                            .map(|l| (l.project_id.clone(), l.id.clone()))
                    })
                    .collect();
            }
            for (project, location) in locations {
                handle
                    .block_on(
                        env.directory
                            .remove_worktree(&unit.daemon, &project, &location),
                    )
                    .map_err(api)?;
            }
            match env.messages {
                // A unit that reported done stays `running` for `close_unit` (FR-026).
                Some(messages) => {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
                    let env = super::messages::MessageEnv {
                        messages,
                        units: env.units,
                        now,
                    };
                    super::messages::session_ended(&env, &unit, UnitState::Stopped)?;
                }
                None => env
                    .units
                    .set_state(&unit.record.id, UnitState::Stopped)
                    .map_err(internal)?,
            }
            serde_json::json!({
                "ref": unit_ref(env.projects, &unit),
                "deleted": true,
            })
        }
        _ => return Err(CallRefusal::NotFound.into()),
    };
    Ok(result.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #3000: what a daemon or the orchestrator says about a session reaches the coordinator only
    /// where the sentence is fixed; the rest can name a daemon, a path or a token (FR-013).
    #[test]
    fn a_session_refusal_names_no_daemon_path_or_token() {
        use crate::fleet::directory::ApiError;
        use micold_core::platform::client_api::messages::ErrorCode;
        let secret = "gpu-box-7 /home/ada/work 0f3c-token";
        for reason in [
            "upstream_unsupported",
            "session_not_started",
            "start_blocked",
            "github_token_ambiguous",
            "invalid_branch",
            "refused",
        ] {
            let told = session_refusal(ApiError::refused(reason, secret));
            assert_eq!(told.code, reason);
            assert!(!told.message.contains("gpu-box-7"), "{}", told.message);
        }
        for error in [
            ApiError::new(ErrorCode::NotFound, format!("no daemon {secret}")),
            ApiError::refused("not_found", secret),
        ] {
            let told = session_refusal(error);
            assert_eq!(
                (told.code.as_str(), told.message.as_str()),
                ("not_found", "no such session")
            );
        }
        for code in [ErrorCode::DaemonUnreachable, ErrorCode::Timeout] {
            let told = session_refusal(ApiError::new(code, secret));
            assert_eq!(told.code, "unit_unreachable");
        }
        let told = session_refusal(ApiError::refused("io_failed", secret));
        assert_eq!(told.code, "internal");
        assert!(!told.message.contains("gpu-box-7"), "{}", told.message);
        let fixed = session_refusal(ApiError::refused("turn_in_progress", "still answering"));
        assert_eq!(fixed.message, "still answering");
    }

    /// #2956 FR-017: what is short because of a first task says so, and what is just full does not.
    #[test]
    fn a_kept_place_of_a_machine_is_no_candidate_and_its_refusal_names_the_first_task() {
        let at = |daemon: &str, headroom| Candidate {
            daemon: daemon.to_owned(),
            healthy: true,
            current_version: true,
            headroom,
            load: 0,
            placements: Default::default(),
            clonable: Default::default(),
            git_author: Some(true),
        };
        let kept = |machine: &str| {
            let machine = Pool::Machine(machine.to_owned());
            std::collections::BTreeMap::from([(machine, "Fix the checks".to_owned())])
        };
        let mut both = [at("d1", true), at("d2", true)];
        let first = leave_kept(&mut both, &kept("d1"));
        assert_eq!(both.map(|c| c.headroom), [false, true]);
        let refused = |first: Option<&str>| {
            let full = CoordinatorCallError::new("no_capacity", "full");
            or_kept(full, first, true)
        };
        let named = refused(first.as_deref());
        assert_eq!(named.code, "kept_for_first");
        assert!(named.message.contains("Fix the checks"));
        assert!(NO_ROOM.contains(&named.code.as_str()));
        let first = leave_kept(&mut [at("d1", false)], &kept("d1"));
        assert_eq!(refused(first.as_deref()).code, "no_capacity");
    }

    #[test]
    fn a_call_names_a_project_by_identity_name_or_the_label_the_client_shows() {
        let identity = "local:local:/srv/seed/Demo";
        assert!(names_project(identity, "", identity));
        assert!(names_project(identity, "shop", "shop"));
        assert!(names_project(identity, "", "demo"));
        assert!(!names_project(identity, "", "other"));
    }

    #[test]
    fn one_rule_selects_a_project_for_a_create_and_for_the_neighbourhood() {
        let key = ProjectKey {
            identity: "remote:github.com/o/api".into(),
            name: "shop".into(),
        };
        for entry in ["remote:github.com/o/api", "shop", "api"] {
            assert!(selects(entry, &key), "{entry}");
        }
        assert!(!selects("other", &key));
    }

    #[test]
    fn an_answer_that_could_not_be_typed_is_parked_for_the_next_tick() {
        use micold_core::coordination::message::MessageStore;
        let dir = tempfile::tempdir().unwrap();
        let coordination = alone(dir.path());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let pointer = super::super::messages::Pointer {
            coordinator: "c".into(),
            session: Some("s1".into()),
            text: "1 messages, call `read_inbox`".into(),
        };
        let message = micold_core::coordination::message::NewMessage {
            coordinator: "c".into(),
            kind: micold_core::coordination::message::MessageKind::Answer,
            from_session: "coord".into(),
            to_session: Some("s1".into()),
            unit: None,
            request_id: "r1".into(),
            reply_to: None,
            subject: String::new(),
            body: "go".into(),
            options: vec![],
            outcome: None,
            prs: vec![],
            event_type: None,
        };
        let id = match coordination.messages.insert(message, 1).unwrap() {
            micold_core::coordination::message::Insert::New(stored) => stored.id,
            _ => unreachable!(),
        };
        let pending = micold_core::coordination::message::StatePatch {
            pointer_pending: Some(true),
            ..Default::default()
        };
        coordination.messages.patch(&id, &pending).unwrap();
        let told = std::thread::scope(|s| {
            s.spawn(|| {
                deliver_or_park(
                    &coordination,
                    &ListOnly,
                    rt.handle(),
                    std::slice::from_ref(&pointer),
                )
            })
            .join()
            .unwrap()
        });
        assert_eq!(told, DELIVERY_QUEUED);
        let parked = coordination
            .outbox
            .take_parked(&*coordination.messages, coordination.now());
        assert_eq!(
            parked.len(),
            1,
            "the undelivered pointer waits for the next tick"
        );
        assert_eq!(
            deliver_or_park(&coordination, &ListOnly, rt.handle(), &[]),
            DELIVERY_OUTSTANDING
        );
        let mut value = serde_json::json!({});
        mark_delivery(&mut value, "report_done", told);
        assert!(value.get("delivery").is_none());
        mark_delivery(&mut value, "answer_question", told);
        assert_eq!(value["delivery"], DELIVERY_QUEUED);
    }

    #[test]
    fn a_directory_error_reaches_the_coordinator_without_its_detail() {
        let error = api(crate::fleet::directory::ApiError::new(
            micold_core::platform::client_api::messages::ErrorCode::Internal,
            "host local-1 is gone",
        ));
        assert!(!error.message.contains("local-1"), "{}", error.message);
    }

    #[test]
    fn a_repository_with_no_url_is_placed_by_its_projects_identity() {
        let repo = |url: Option<&str>| micold_core::workspaces::repository::Repository {
            id: "r1".into(),
            label: "demo".into(),
            url: url.map(str::to_owned),
            default_branch: None,
            harness: true,
        };
        assert_eq!(placed_id("local:x", &repo(None)), "local:x");
        assert_eq!(placed_id("local:x", &repo(Some("https://h/o/r"))), "r1");
    }

    use futures_util::future::{BoxFuture, FutureExt};
    use micold_core::coordination::coordinator::NewCoordinator;
    use micold_core::coordination::unit::{CoordinatorId, NewUnit};

    use crate::coordination::service::alone;
    use crate::fleet::directory::{ApiError, LinkDirectory};
    use crate::workspaces::projects_store::ProjectRow;
    use micold_core::platform::client_api::messages::Snapshot;

    /// A directory that serves only the required methods.
    struct ListOnly;

    impl LinkDirectory for ListOnly {
        fn list(&self) -> BoxFuture<'_, Snapshot> {
            async { Snapshot::default() }.boxed()
        }
        fn read_session<'a>(
            &'a self,
            _: &'a str,
            _: &'a str,
            _: &'a str,
            _: bool,
        ) -> BoxFuture<
            'a,
            Result<Vec<micold_core::platform::client_api::messages::ContentEntry>, ApiError>,
        > {
            async { Ok(Vec::new()) }.boxed()
        }
        fn changed(&self) -> BoxFuture<'_, ()> {
            futures_util::future::pending().boxed()
        }
    }

    /// A coordinator that selects `p` and `q`, with one task of project `p` whose worker has its
    /// plan recorded. The coordination, the coordinator's id and the task.
    fn board_with_a_planned_task(
        dir: &std::path::Path,
    ) -> (
        std::sync::Arc<crate::coordination::service::CoordinationService>,
        String,
        String,
    ) {
        let coordination = alone(dir);
        let new = NewCoordinator::new("me", vec!["p".into(), "q".into()]).unwrap();
        let id = coordination.coordinators.create(new, "t").unwrap().id;
        let env = coordination.queue_env();
        let args = serde_json::json!({"project": "p", "title": "one", "brief": "go"});
        let (made, _) = super::super::queue::serve(
            &env,
            id.as_str(),
            &["p".to_owned(), "q".to_owned()],
            &|p| Some(p.to_owned()),
            &|_| vec!["p".to_owned()],
            "enqueue_task",
            &args.to_string(),
        )
        .unwrap();
        let task = made["id"].as_str().unwrap().to_owned();
        let selection = ["p".to_owned(), "q".to_owned()];
        super::super::queue::claim(&env, id.as_str(), &selection, &task, false).unwrap();
        let unit = NewUnit::new("p", super::super::queue::task_branch(&task), "d1")
            .unwrap()
            .for_coordinator(CoordinatorId::new(id.as_str()))
            .with_session("s1");
        let unit = coordination.units.start_unit(unit).unwrap();
        coordination
            .queue
            .link_unit(&task, unit.record.id.as_str())
            .unwrap();
        super::super::board::record_plan(&env, unit.record.id.as_str(), "first this").unwrap();
        (coordination, id.as_str().to_owned(), task)
    }

    fn watch(
        coordination: &std::sync::Arc<crate::coordination::service::CoordinationService>,
        coordinator: &str,
        args: serde_json::Value,
    ) -> Result<String, CoordinatorCallError> {
        let row = |identity: &str| ProjectRow {
            identity: identity.to_owned(),
            ..ProjectRow::default()
        };
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(serve_prs(
            std::sync::Arc::clone(coordination),
            std::sync::Arc::new(ListOnly),
            CallerRole::Coordinator(CoordinatorId::new(coordinator)),
            "session".to_owned(),
            vec![row("p"), row("q")],
            "watch_pr".to_owned(),
            args.to_string(),
            1_000,
        ))
    }

    #[test]
    fn watching_a_pull_request_of_another_project_than_the_tasks_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (coordination, coordinator, task) = board_with_a_planned_task(dir.path());
        let named =
            |project: &str| serde_json::json!({"task": task, "project": project, "number": 5});
        let refused = watch(&coordination, &coordinator, named("q")).unwrap_err();
        assert_eq!(refused.code, "not_in_unit");
        assert!(
            coordination.prs.open().unwrap().is_empty(),
            "nothing registered"
        );
        watch(&coordination, &coordinator, named("p")).expect("its own project is watched");
        assert_eq!(coordination.prs.open().unwrap().len(), 1);
    }
}
