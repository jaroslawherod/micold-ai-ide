//! `CoordinatorCall` (#2778 M2, research R3 and R4, FR-010, FR-013, FR-014): the authorization
//! of a coordinator's project-qualified tool call before the orchestrator forwards it. Only a
//! coordinator's session may make one; a creation names a project of its selection, read when the
//! call is handled; any other call names one of its own units by `project / worktree`.

use micold_core::mcp::peer::split_project_ref;
use micold_core::orchestrator::{
    CoordinatorId, CoordinatorRecord, CoordinatorStore, StoredUnit, UnitStore,
};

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
