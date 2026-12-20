//! `CoordinatorCall` (#2778 M2, research R3 and R4, FR-010, FR-013, FR-014): the authorization
//! of a coordinator's project-qualified tool call before the orchestrator forwards it. Only a
//! coordinator's session may make one; a creation names a project of its selection, read when the
//! call is handled; any other call names one of its own units by `project / worktree`.

use micold_core::mcp::peer::split_project_ref;
use micold_core::orchestrator::placement::{Candidate, PlacedRepository};
use micold_core::orchestrator::{
    CoordinatorId, CoordinatorRecord, CoordinatorStore, NewUnit, StoredUnit, UnitStore,
};
use micold_core::protocol::messages::CoordinatorCallError;

use super::db::reservations::SqlReservationStore;
use super::start_flow::{start_unit, StartOps};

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

fn coordinator_of<'a>(
    caller: &'a CallerRole,
    tool: &str,
) -> Result<&'a CoordinatorId, CallRefusal> {
    match caller {
        CallerRole::Coordinator(id) => Ok(id),
        CallerRole::Worker => Err(match tool {
            "create_worktree" => CallRefusal::Role("worker_create_worktree"),
            "create_session" => CallRefusal::Role("worker_create_session"),
            _ => CallRefusal::NotFound,
        }),
    }
}

/// Authorize a `create_worktree` naming `project`: the caller's coordinator record.
pub fn authorize_create(
    coordinators: &dyn CoordinatorStore,
    caller: &CallerRole,
    project: &str,
) -> Result<CoordinatorRecord, CallRefusal> {
    let id = coordinator_of(caller, "create_worktree")?;
    let record = coordinators
        .get(id)
        .map_err(store_error)?
        .ok_or(CallRefusal::NotFound)?;
    if !record.projects.iter().any(|p| p == project) {
        return Err(CallRefusal::ProjectNotAssigned(project.to_owned()));
    }
    Ok(record)
}

/// Resolve `reference` (`project / worktree`) of `tool` to one of the caller's own live units.
pub fn resolve_unit(
    units: &dyn UnitStore,
    caller: &CallerRole,
    tool: &str,
    reference: &str,
) -> Result<StoredUnit, CallRefusal> {
    let id = coordinator_of(caller, tool)?;
    let (project, worktree) = split_project_ref(reference).ok_or(CallRefusal::NotFound)?;
    let unit = units
        .live_unit(project, worktree)
        .map_err(store_error)?
        .ok_or(CallRefusal::NotFound)?;
    if &unit.record.coordinator != id {
        return Err(CallRefusal::NotFound);
    }
    Ok(unit)
}

/// What a call is served over; the link side supplies the daemons' view, tests supply doubles.
pub struct CallEnv<'a> {
    pub coordinators: &'a dyn CoordinatorStore,
    pub units: &'a dyn UnitStore,
    pub reservations: &'a SqlReservationStore,
    pub ops: &'a dyn StartOps,
    pub candidates: &'a [Candidate],
    /// The repositories of a project, by the name the call gave.
    pub repositories: &'a dyn Fn(&str) -> Vec<PlacedRepository>,
    pub now: i64,
}

fn refusal(code: &str, message: impl Into<String>) -> CoordinatorCallError {
    CoordinatorCallError {
        code: code.to_owned(),
        message: message.into(),
    }
}

impl From<CallRefusal> for CoordinatorCallError {
    fn from(r: CallRefusal) -> Self {
        let message = match &r {
            CallRefusal::ProjectNotAssigned(p) => {
                format!("project {p} is not in your selection; ask the user to add it")
            }
            CallRefusal::NotFound => "no such unit".to_owned(),
            CallRefusal::Role(_) => "a worker cannot make this call".to_owned(),
            CallRefusal::Store(e) => e.clone(),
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
    let (project, branch) = (field("project")?, field("branch")?);
    let record = authorize_create(env.coordinators, caller, project)?;
    let repositories = (env.repositories)(project);
    if repositories.is_empty() {
        return Err(CallRefusal::NotFound.into());
    }
    let started = start_unit(
        env.reservations,
        env.ops,
        env.candidates,
        &repositories,
        &format!("{project} / {branch}"),
        branch,
        env.now,
    )
    .map_err(|e| refusal(e.code(), e.cause()))?;
    let new = NewUnit::new(project, branch, started.daemon.clone())
        .map_err(|e| refusal("internal", e.to_string()))?
        .for_coordinator(record.id);
    if let Err(error) = env.units.start_unit(new) {
        for path in started.worktrees.iter().rev() {
            env.ops.remove_worktree(&started.daemon, path);
        }
        return Err(refusal("internal", error.to_string()));
    }
    Ok(serde_json::json!({ "ref": format!("{project} / {branch}") }).to_string())
}

/// The coordinator whose runtime row holds `session`, or a worker.
fn role_of(tokens: &super::tokens::TokenService, session: &str) -> CallerRole {
    let row = tokens
        .coordinator_runtime
        .dedicated_live()
        .ok()
        .and_then(|rows| {
            rows.into_iter()
                .find(|r| r.session.as_deref() == Some(session))
        });
    match row {
        Some(row) => tokens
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
    shared: &std::sync::Arc<super::Shared>,
    session: String,
    tool: String,
    args: String,
) -> Result<String, CoordinatorCallError> {
    use super::directory::{InProcess, LinkDirectory};
    use micold_core::orchestrator::Health;
    use micold_core::project_identity::ProjectIdentity;
    let Some(tokens) = shared.token_store().map(std::sync::Arc::clone) else {
        return Err(refusal("internal", "the orchestrator keeps no store"));
    };
    let caller = role_of(&tokens, &session);
    if tool != "create_worktree" {
        return Err(match caller {
            CallerRole::Worker => CallRefusal::NotFound.into(),
            CallerRole::Coordinator(_) => refusal("not_found", format!("{tool} is not served yet")),
        });
    }
    let directory: std::sync::Arc<dyn LinkDirectory> =
        std::sync::Arc::new(InProcess::new(std::sync::Arc::clone(shared)));
    let projects = directory.list().await.projects;
    let rows = tokens.projects.list().map_err(store_error)?;
    let candidates: Vec<Candidate> = shared
        .registry()
        .list()
        .into_iter()
        .map(|d| Candidate {
            daemon: d.id.as_str().to_owned(),
            healthy: d.health == Health::Online,
            current_version: d.protocol_version == micold_core::protocol::version::PROTOCOL_VERSION,
            headroom: true,
            load: 0,
            placements: rows
                .iter()
                .flat_map(|r| r.repositories.iter())
                .filter(|repo| {
                    repo.url
                        .as_deref()
                        .and_then(ProjectIdentity::from_remote_url)
                        .is_some_and(|i| d.project_identities.contains(&i))
                })
                .map(|repo| repo.id.clone())
                .collect(),
            clonable: Default::default(),
        })
        .collect();
    let repositories = move |project: &str| -> Vec<PlacedRepository> {
        rows.iter()
            .find(|r| r.identity == project || r.name == project)
            .map(|r| {
                r.repositories
                    .iter()
                    .map(|repo| PlacedRepository {
                        id: repo.id.clone(),
                        label: repo.label.clone(),
                        url: repo.url.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let now = i64::try_from(shared.wall_secs()).unwrap_or(i64::MAX);
    let (shared, handle) = (
        std::sync::Arc::clone(shared),
        tokio::runtime::Handle::current(),
    );
    tokio::task::spawn_blocking(move || {
        let reservations = SqlReservationStore::new(
            std::sync::Arc::clone(&tokens.reservations_db),
            Default::default(),
        );
        let ops = super::link_start::LinkStartOps::new(
            std::sync::Arc::new(InProcess::new(shared)),
            handle,
            projects,
            "claude",
            None,
        );
        let env = CallEnv {
            coordinators: &*tokens.coordinators,
            units: &*tokens.units,
            reservations: &reservations,
            ops: &ops,
            candidates: &candidates,
            repositories: &repositories,
            now,
        };
        create_worktree(&env, &caller, &args)
    })
    .await
    .map_err(|e| refusal("internal", e.to_string()))?
}
