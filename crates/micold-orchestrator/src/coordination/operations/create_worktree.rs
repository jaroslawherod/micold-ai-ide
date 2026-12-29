//! Start a worker of its own on a branch of a project (`create_worktree`): judge the project, place
//! it, make its worktrees and its session, record the unit. `start_task` starts its worker by the
//! same steps.

use std::sync::Arc;

use micold_core::access::worker_access::{ProjectAccess, RepositoryAccess};
use micold_core::coordination::coordinator::{CoordinatorRecord, WorkerSession};
use micold_core::coordination::placement::{Candidate, PlacedRepository};
use micold_core::coordination::unit::{NewUnit, UnitWorkspace};
use micold_core::fleet::daemon_instance::worker_settings::choice;
use micold_core::fleet::daemon_instance::WorkerSettingsSpec;
use micold_core::fleet::store::{CoordinatorStore, UnitStore};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use micold_core::sessions::structured::model::ModelChoice;

use super::create_session::{named_picks, project_value};
use crate::access::project_access;
use crate::coordination::coordinator_calls::{
    args_of, authorize_create, internal, key_of, key_or_named, project_arg, text_arg, CallRefusal,
    CallerRole, ProjectKey,
};
use crate::coordination::daemons::ListSessions;
use crate::coordination::placing::{
    apply_room, candidates_for, fresh_facts, host_sessions, leave_kept, name_limit, or_kept,
    placed_of, row_of,
};
use crate::coordination::queue::{kept_host_room, refusal};
use crate::coordination::reservations_store::SqlReservationStore;
use crate::coordination::service::CoordinationService;
use crate::coordination::start_flow::{start_unit, StartOps, StartRefusal};
use crate::coordination::worker_calls::{accept, judge, Start, Until};
use crate::coordination::worker_pods::WorkerPods;
use crate::coordination::worker_settings;
use crate::fleet::directory::InProcess;
use crate::fleet::link_start;
use crate::platform::runtime::Shared;
use crate::workspaces::projects_store::ProjectRow;
use crate::workspaces::workspace_warnings::WorkspaceWarnings;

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
    pub warnings: Option<&'a WorkspaceWarnings>,
    /// The workers' default model of Settings (#2992).
    pub worker_model: ModelChoice,
    pub now: i64,
}

/// `{project, branch}` (contracts/mcp-tools.md): authorize, place, create the
/// workspace of every repository, record the unit; the result is `{"ref": "project / branch"}`.
/// Blocking: the start flow drives the link; call it from `spawn_blocking`.
pub fn run(
    env: &CallEnv<'_>,
    caller: &CallerRole,
    args: &str,
) -> Result<String, CoordinatorCallError> {
    start(env, caller, args).map(|(answer, _)| answer)
}

/// How the worker of a call with `args` starts (#2811 FR-004): what it names, else the workers'
/// default of `record`, else the model `default` of Settings (#2992 FR-005); but on what is
/// `confirmed` for the project, where that has a value (#2996 FR-020). A value outside the tool's
/// schema is `invalid_argument`.
pub(crate) fn worker_session(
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

/// [`run`] with the id of the unit it recorded, which `start_task` links its task to.
pub(crate) fn start(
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
    let key = (env.project)(called).unwrap_or_else(|| key_or_named(None, called));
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
    let unit_key = link_start::unit_key(&key.identity, branch);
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

/// `create_worktree` where every worker gets a pod of its own (#2915): judged and accepted, and
/// answered before anything of it runs.
pub(crate) async fn in_own_pod(
    shared: &Arc<Shared>,
    pods: &Arc<WorkerPods>,
    coordination: Arc<CoordinationService>,
    rows: Vec<ProjectRow>,
    caller: CallerRole,
    args: String,
) -> Result<String, CoordinatorCallError> {
    let until = Until::of_start();
    let called = project_arg(&args);
    let identity = row_of(&rows, &called).map(|row| &*row.identity);
    let (template, confirmed) = tokio::join!(
        pods.template(),
        worker_settings::for_start(&coordination, identity)
    );
    let (shared, store) = (Arc::clone(shared), Arc::clone(&coordination));
    let (start, name) = tokio::task::spawn_blocking(move || {
        let args = args_of(&args)?;
        let (called, branch) = (text_arg(&args, "project")?, text_arg(&args, "branch")?);
        if !micold_core::workspaces::naming::is_valid_branch(branch) {
            return Err(refusal("invalid_argument", "branch is not a branch name"));
        }
        let row = row_of(&rows, called);
        let key = key_or_named(row, called);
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

/// `create_worktree`'s start (contracts/mcp-tools.md) over `rows`, the registry's projects: place
/// on a candidate daemon, create the workspace, record the unit. The answer and the unit's id.
/// `claimed` is the queued task it is for and the repositories' access, which the claim asked for.
pub(crate) async fn on_a_daemon(
    shared: &Arc<Shared>,
    coordination: Arc<CoordinationService>,
    daemons: &dyn ListSessions,
    rows: Vec<ProjectRow>,
    caller: CallerRole,
    args: String,
    claimed: Option<(String, Vec<RepositoryAccess>)>,
) -> Result<(String, String), CoordinatorCallError> {
    // Repository ids are per project: only the named project's decide where a daemon is placed.
    let candidates = candidates_for(shared, &rows, &project_arg(&args));
    let projects = daemons.list().await.projects;
    let facts = fresh_facts(shared);
    let now = i64::try_from(shared.wall_secs()).unwrap_or(i64::MAX);
    let (shared, handle) = (Arc::clone(shared), tokio::runtime::Handle::current());
    tokio::task::spawn_blocking(move || {
        let reservations = SqlReservationStore::new(
            Arc::clone(&coordination.reservations_db),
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
        directory = directory.for_task(claimed.as_ref().map(|(task, _)| task.clone()));
        let ops = link_start::LinkStartOps::new(
            Arc::new(directory),
            handle,
            projects,
            crate::fleet::directory::provider_id(micold_core::sessions::session::AiCli::ClaudeCode),
            None,
        )
        .with_flow(match &claimed {
            Some((task, _)) => coordination.flows.handed(task).map_err(internal)?,
            None => None,
        });
        let warnings = WorkspaceWarnings::new(
            Arc::clone(&coordination.reservations_db),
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
        let kept = kept_host_room(&coordination.queue_env(), task)?;
        let first = leave_kept(&mut candidates, &kept);
        let project_key = |project: &str| row_of(&rows, project).map(key_of);
        let harness = |project: &str| {
            let mut repositories = row_of(&rows, project)?.repositories.iter();
            let harness = repositories.find(|repo| repo.harness);
            harness.map(|repo| repo.label.clone())
        };
        let repositories =
            |project: &str| row_of(&rows, project).map(placed_of).unwrap_or_default();
        let access = |project: &str| {
            let row = row_of(&rows, project).ok_or(CallRefusal::NotFound)?;
            let checked = match &claimed {
                Some((_, checked)) => checked.clone(),
                None => {
                    let base = coordination.github_api();
                    project_access::repositories(&base, coordination.tokens(), &rows, row)?
                }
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
        start(&env, &caller, &args).map_err(|refused| {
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
