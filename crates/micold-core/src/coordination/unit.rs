//! The unit record (#2450): what the orchestrator keeps of each unit of work, one row per unit,
//! with the daemon it runs on kept apart from the serializable record (FR-009).

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::fleet::store::StoreError;

/// A unit's id.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UnitId(String);

impl UnitId {
    /// The id `text` names.
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for UnitId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A coordinator's id; `implicit` until real coordinators exist.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CoordinatorId(String);

/// The id of the one implicit coordinator each tenant has.
pub const IMPLICIT_COORDINATOR: &str = "implicit";

impl CoordinatorId {
    /// The id `text` names.
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// The tenant's implicit coordinator.
    pub fn implicit() -> Self {
        Self::new(IMPLICIT_COORDINATOR)
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for CoordinatorId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Where a unit stands. Only the set and a store update are fixed here; later work drives the
/// transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UnitState {
    /// Created and live: at most one per worktree.
    Running,
    /// Ended on request.
    Stopped,
    /// Ended with its work finished.
    Done,
    /// Ended by a failure.
    Failed,
}

impl UnitState {
    /// The stored text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Stopped => "stopped",
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }

    /// The state `text` names, or `None`.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "running" => Some(Self::Running),
            "stopped" => Some(Self::Stopped),
            "done" => Some(Self::Done),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

/// A unit as every wire or tool output may show it: no daemon (FR-009).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitRecord {
    /// The unit's id.
    pub id: UnitId,
    /// The project's daemon-independent identity.
    pub project: String,
    /// The worktree directory; `.` for the project root.
    pub worktree: String,
    /// The coordinator the unit belongs to.
    pub coordinator: CoordinatorId,
    /// Starts at 1, raised by one.
    pub attempt: u32,
    /// Where the unit stands.
    pub state: UnitState,
    /// The pull request, once known; at least 1.
    pub pr: Option<u64>,
}

/// A stored unit: the record plus the daemon it runs on. Deliberately not serializable, so the
/// placement cannot reach a wire form by a derive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredUnit {
    /// The record.
    pub record: UnitRecord,
    /// The daemon the unit runs on (placement only).
    pub daemon: String,
    /// The session the unit runs as, once started (#2778 M2, FR-097).
    pub session_id: Option<String>,
    /// The workspace the unit was started in; `None` for a one-repository project (FR-090).
    pub workspace: Option<UnitWorkspace>,
    /// Whether the board stopped its session (#2814 FR-030).
    pub parking: Parking,
}

impl StoredUnit {
    /// Whether the board parked it: its session is stopped on purpose, no exit and no failure
    /// (#2814 FR-031).
    pub fn is_parked(&self) -> bool {
        self.parking.at.is_some()
    }

    /// Whether the end of its session is no exit of its worker: the board parked it, or a user runs
    /// the session of a finished item (#2947).
    pub fn is_resting(&self) -> bool {
        self.is_parked() || self.parking.by_hand
    }
}

/// The board stopped the session of a unit whose item needs none, and may be starting it again
/// (#2814 FR-030 to FR-032). All of it is empty for a unit that runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Parking {
    /// Unix seconds since when it is parked, until its session is live again.
    pub at: Option<i64>,
    /// When a run claimed to resume or replace the session.
    pub resume_started_at: Option<i64>,
    /// The resumes that were not live in time.
    pub resume_failures: u32,
    /// Its session is new and has not got the brief yet.
    pub brief_due: bool,
    /// It was started again by a user and has not been told to go on yet (#2884).
    pub go_on_due: bool,
    /// Its session was seen without a process while the unit was failed or stopped (#2885).
    pub seen_down: bool,
    /// Its item is over and it was parked, and its session is still to be stopped (#2886).
    pub stop_due: bool,
    /// Its item is DONE and a user started its parked session: it is not parked, and the runtime does
    /// not stop it (#2947).
    pub by_hand: bool,
}

/// The workspace a unit was started in, read once at start and kept (FR-097): a harness switched
/// later applies only to new workers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitWorkspace {
    /// The repositories' labels, in label order; each is a directory under the workspace root.
    pub repositories: Vec<String>,
    /// The harness repository's label at start.
    pub harness: Option<String>,
    /// Each label's worktree directory on the daemon (source map).
    pub sources: Vec<(String, String)>,
}

/// What a new unit needs: a project, a worktree, the daemon it starts on and the coordinator it
/// belongs to (the implicit one unless [`NewUnit::for_coordinator`] names another, #2460 R8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewUnit {
    project: String,
    worktree: String,
    daemon: String,
    coordinator: Option<CoordinatorId>,
    session_id: Option<String>,
    workspace: Option<UnitWorkspace>,
}

impl NewUnit {
    /// A new unit; an empty project or worktree is refused (FR-010).
    pub fn new(
        project: impl Into<String>,
        worktree: impl Into<String>,
        daemon: impl Into<String>,
    ) -> Result<Self, UnitError> {
        let (project, worktree) = (project.into(), worktree.into());
        if project.trim().is_empty() {
            return Err(UnitError::Invalid("the project is empty"));
        }
        if worktree.trim().is_empty() {
            return Err(UnitError::Invalid("the worktree is empty"));
        }
        Ok(Self {
            project,
            worktree,
            daemon: daemon.into(),
            coordinator: None,
            session_id: None,
            workspace: None,
        })
    }

    /// This unit with the session it started as (FR-097).
    #[must_use]
    pub fn with_session(mut self, session_id: impl Into<String>) -> Self {
        self.session_id = Some(session_id.into());
        self
    }

    /// This unit with the workspace it was started in, read once and kept (FR-097).
    #[must_use]
    pub fn with_workspace(mut self, workspace: UnitWorkspace) -> Self {
        self.workspace = Some(workspace);
        self
    }

    /// The session it started as.
    pub fn session_id(&self) -> Option<&str> {
        self.session_id.as_deref()
    }

    /// The workspace it was started in.
    pub fn workspace(&self) -> Option<&UnitWorkspace> {
        self.workspace.as_ref()
    }

    /// This unit, attributed to `coordinator` (#2460 R8: started on its dedicated daemon).
    #[must_use]
    pub fn for_coordinator(mut self, coordinator: CoordinatorId) -> Self {
        self.coordinator = Some(coordinator);
        self
    }

    /// The coordinator it belongs to: the implicit one unless another was named.
    pub fn coordinator(&self) -> CoordinatorId {
        self.coordinator
            .clone()
            .unwrap_or_else(CoordinatorId::implicit)
    }

    /// The project.
    pub fn project(&self) -> &str {
        &self.project
    }

    /// The worktree.
    pub fn worktree(&self) -> &str {
        &self.worktree
    }

    /// The daemon it starts on.
    pub fn daemon(&self) -> &str {
        &self.daemon
    }
}

/// Why a unit store call failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitError {
    /// The input breaks a rule (empty name, PR below 1).
    Invalid(&'static str),
    /// The worktree already has a live unit.
    LiveUnitExists,
    /// No such unit.
    NotFound,
    /// The store failed.
    Store(StoreError),
}

impl fmt::Display for UnitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(why) => write!(f, "invalid unit: {why}"),
            Self::LiveUnitExists => f.write_str("the worktree already has a live unit"),
            Self::NotFound => f.write_str("no such unit"),
            Self::Store(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for UnitError {}

impl From<StoreError> for UnitError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_unit_refuses_an_empty_project_or_worktree() {
        assert_eq!(
            NewUnit::new("", "w", "d1"),
            Err(UnitError::Invalid("the project is empty"))
        );
        assert_eq!(
            NewUnit::new(" ", "w", "d1"),
            Err(UnitError::Invalid("the project is empty"))
        );
        assert_eq!(
            NewUnit::new("p", " ", "d1"),
            Err(UnitError::Invalid("the worktree is empty"))
        );
        assert!(NewUnit::new("p", "w", "d1").is_ok());
    }

    #[test]
    fn a_state_reads_back_from_its_text_and_an_unknown_one_does_not() {
        for state in [
            UnitState::Running,
            UnitState::Stopped,
            UnitState::Done,
            UnitState::Failed,
        ] {
            assert_eq!(UnitState::parse(state.as_str()), Some(state));
        }
        assert_eq!(UnitState::parse("wat"), None);
    }

    #[test]
    fn the_serialized_record_names_no_daemon() {
        let record = UnitRecord {
            id: UnitId::new("u1"),
            project: "remote:github.com/acme/tool".to_owned(),
            worktree: "w1".to_owned(),
            coordinator: CoordinatorId::new("implicit"),
            attempt: 1,
            state: UnitState::Running,
            pr: None,
        };
        let json = serde_json::to_string(&record).unwrap();
        assert!(!json.contains("daemon"), "{json}");
        assert!(json.contains(r#""state":"running""#), "{json}");
        let back: UnitRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(back, record);
    }
}
