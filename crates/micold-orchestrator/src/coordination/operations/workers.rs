//! What the operations on a coordinator's running workers share: which worker a call names, where
//! its session is, and what a refusal of its daemon may say.

use std::collections::BTreeSet;

use micold_core::coordination::unit::{CoordinatorId, StoredUnit, UnitState};
use micold_core::fleet::store::UnitStore;
use micold_core::platform::client_api::messages::{ErrorCode, Snapshot};
use micold_core::platform::mcp::peer::split_project_ref;
use micold_core::platform::protocol::messages::CoordinatorCallError;

use crate::coordination::coordinator_calls::{
    internal, key_of, names_project, resolve_unit, CallRefusal, CallerRole, ProjectKey,
};
use crate::coordination::holds::{guard, Named};
use crate::coordination::queue::refusal;
use crate::coordination::queue_store::SqlQueueStore;
use crate::fleet::directory::ApiError;
use crate::workspaces::projects_store::ProjectRow;

/// The workers of every coordinator, as an operation on one of them reads them.
#[derive(Clone, Copy)]
pub struct Workers<'a> {
    pub units: &'a dyn UnitStore,
    pub projects: &'a [ProjectFacts],
    /// The sessions of `running` units the exit watch found lost (#2823).
    pub lost: &'a BTreeSet<String>,
    /// The board: nobody starts, or puts input into, the worker of a task on hold (#2956).
    pub queue: Option<&'a SqlQueueStore>,
}

impl Workers<'_> {
    /// The live unit that `target`, a session id or a unit ref, names of coordinator `id`.
    pub fn live(
        &self,
        id: &CoordinatorId,
        target: &str,
    ) -> Result<StoredUnit, CoordinatorCallError> {
        Ok(self.of_ref(id, target)?)
    }

    /// As [`Self::live`], or one that ended (#2823): the caller reads that, not that there was
    /// none.
    pub fn named(
        &self,
        id: &CoordinatorId,
        target: &str,
    ) -> Result<StoredUnit, CoordinatorCallError> {
        match self.of_ref(id, target) {
            Err(CallRefusal::NotFound) if split_project_ref(target).is_some() => {
                ended_unit(self.units, id, target, &|project| {
                    key_in(self.projects, project)
                })
            }
            found => Ok(found?),
        }
    }

    fn of_ref(&self, id: &CoordinatorId, target: &str) -> Result<StoredUnit, CallRefusal> {
        if split_project_ref(target).is_none() {
            let units = self.units.units();
            return units
                .map_err(|e| CallRefusal::Store(e.to_string()))?
                .into_iter()
                .find(|u| u.session_id.as_deref() == Some(target) && &u.record.coordinator == id)
                .ok_or(CallRefusal::NotFound);
        }
        let caller = CallerRole::Coordinator(id.clone());
        let project_of = |project: &str| key_in(self.projects, project);
        resolve_unit(self.units, &caller, "", target, &project_of)
    }

    /// Refused while the task of `unit` is on hold or waits for room after it.
    pub(super) fn awake(&self, unit: &StoredUnit) -> Result<(), CoordinatorCallError> {
        let named = Named::Unit(unit.record.id.as_str());
        self.queue
            .map_or(Ok(()), |queue| guard(queue, self.units, named))
    }
}

/// A project as `neighbourhood` lists it: no daemon, no path (FR-085).
pub struct ProjectFacts {
    pub name: String,
    pub identity: String,
    /// Each repository's label and URL.
    pub repositories: Vec<(String, Option<String>)>,
}

impl ProjectFacts {
    pub(crate) fn of(row: &ProjectRow) -> Self {
        let ProjectKey { identity, name } = key_of(row);
        let repositories = row.repositories.iter();
        Self {
            name,
            identity,
            repositories: repositories
                .map(|repo| (repo.label.clone(), repo.url.clone()))
                .collect(),
        }
    }

    pub(super) fn key(&self) -> ProjectKey {
        ProjectKey {
            identity: self.identity.clone(),
            name: self.name.clone(),
        }
    }
}

/// The refusal for a unit whose session is not there to call (#2823): it ended, or for now its
/// machine does not answer.
pub(crate) fn no_session(ended: bool) -> CoordinatorCallError {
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

/// `unit`, refused when it ended: its session may still be listed, but nothing may prompt or start
/// it (#2823).
pub(crate) fn running(unit: StoredUnit) -> Result<StoredUnit, CoordinatorCallError> {
    if unit.record.state == UnitState::Running {
        Ok(unit)
    } else {
        Err(no_session(true))
    }
}

/// The refusals whose sentence is fixed text, or repeats only what the caller typed: it can name no
/// daemon, path or token.
pub(crate) const FIXED_REFUSALS: [&str; 7] = [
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
pub(crate) fn session_refusal(error: ApiError) -> CoordinatorCallError {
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

pub(crate) fn api(error: ApiError) -> CoordinatorCallError {
    internal(error.message)
}

/// The session of `unit` and where it is: `(project id, location id)` from the snapshot, so a
/// result never names a daemon. A session that is not there is [`no_session`], `ended` when the
/// unit is or its session is in `lost`.
pub(crate) fn session_place(
    snapshot: &Snapshot,
    unit: &StoredUnit,
    lost: &BTreeSet<String>,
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
pub(crate) fn key_in(projects: &[ProjectFacts], project: &str) -> Option<ProjectKey> {
    projects
        .iter()
        .find(|p| names_project(&p.identity, &p.name, project))
        .map(ProjectFacts::key)
}

/// `project / worktree` of `unit`, the project by the name the coordinator reads.
pub(crate) fn unit_ref(projects: &[ProjectFacts], unit: &StoredUnit) -> String {
    let name = projects
        .iter()
        .find(|p| p.identity == unit.record.project)
        .map_or(unit.record.project.as_str(), |p| p.name.as_str());
    format!("{name} / {}", unit.record.worktree)
}

pub(crate) fn unit_row(
    snapshot: &Snapshot,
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

/// The latest unit of coordinator `id` that `reference` (`project / worktree`) named before it
/// ended (#2823).
pub(crate) fn ended_unit(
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

#[cfg(test)]
mod tests {
    use super::*;

    /// #3000: what a daemon or the orchestrator says about a session reaches the coordinator only
    /// where the sentence is fixed; the rest can name a daemon, a path or a token (FR-013).
    #[test]
    fn a_session_refusal_names_no_daemon_path_or_token() {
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

    #[test]
    fn a_directory_error_reaches_the_coordinator_without_its_detail() {
        let error = api(crate::fleet::directory::ApiError::new(
            micold_core::platform::client_api::messages::ErrorCode::Internal,
            "host local-1 is gone",
        ));
        assert!(!error.message.contains("local-1"), "{}", error.message);
    }
}
