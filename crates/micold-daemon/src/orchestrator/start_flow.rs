//! The one start path of a unit (#2778 M2, FR-012, FR-016, research R5): over the daemons
//! [`choose_daemon`] orders, reserve headroom, create the workspace (one worktree per repository,
//! in label order, all or nothing), start the session and confirm; a failure on one daemon
//! deletes what it made, releases the reservation and tries the next. The link side (worktree,
//! removal, session start on a daemon) is [`StartOps`], so the flow is tested without daemons.
//! No refusal names a daemon (FR-013).

use micold_core::orchestrator::placement::{
    choose_daemon, Candidate, NoCandidate, PlacedRepository,
};
use micold_core::orchestrator::StoreError;

use super::db::reservations::{Reserve, SqlReservationStore};

/// What the flow asks a daemon to do.
pub trait StartOps {
    /// Create the worktree of `repository` on branch `branch` on `daemon`: its path.
    fn create_worktree(
        &self,
        daemon: &str,
        repository: &PlacedRepository,
        branch: &str,
    ) -> Result<String, String>;
    /// Delete a worktree made by this start.
    fn remove_worktree(&self, daemon: &str, path: &str);
    /// Start the session over the workspace's worktrees: its session id.
    fn start_session(&self, daemon: &str, worktrees: &[String]) -> Result<String, String>;
    /// Before a start over several repositories: the unit's key, the repositories' labels in
    /// label order (the order of the worktrees `start_session` gets) and the harness label, so
    /// the session starts at a workspace root (FR-090). Ops with no link keep the default.
    fn prepare_workspace(&self, _unit: &str, _labels: &[String], _harness: Option<&str>) {}
    /// The plan of the workspace the last start laid out, taken once (FR-095, FR-096).
    fn take_workspace_plan(&self) -> Option<micold_core::orchestrator::workspace::WorkspacePlan> {
        None
    }
}

/// A started unit; `daemon` stays on the orchestrator side (the unit record's placement).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    pub daemon: String,
    pub session: String,
    /// The worktree of each repository, in label order.
    pub worktrees: Vec<String>,
}

/// Why a start was refused; the cause names a repository, never a daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartRefusal {
    /// `no_capacity`: no daemon could start it; the cause names the repository when one is
    /// unreachable or failed on every candidate.
    NoCapacity {
        repository: Option<String>,
    },
    /// Another start for the same unit holds the reservation.
    InFlight,
    Store(String),
}

impl From<StoreError> for StartRefusal {
    fn from(error: StoreError) -> Self {
        StartRefusal::Store(error.to_string())
    }
}

impl StartRefusal {
    /// The MCP refusal code.
    pub fn code(&self) -> &'static str {
        match self {
            StartRefusal::NoCapacity { .. } | StartRefusal::InFlight => "no_capacity",
            StartRefusal::Store(_) => "internal",
        }
    }

    /// The cause shown to the caller.
    pub fn cause(&self) -> String {
        match self {
            StartRefusal::NoCapacity {
                repository: Some(r),
            } => format!("repository {r} cannot be reached by any host with room"),
            StartRefusal::NoCapacity { repository: None } => {
                "no host has room for another session".to_owned()
            }
            StartRefusal::InFlight => "a start of this unit is already in flight".to_owned(),
            StartRefusal::Store(e) => format!("store: {e}"),
        }
    }
}

/// Start `unit_key` on branch `branch` over `repositories` (sorted here by label), placing it on
/// the first of `candidates` that starts it.
pub fn start_unit(
    reservations: &SqlReservationStore,
    ops: &dyn StartOps,
    candidates: &[Candidate],
    repositories: &[PlacedRepository],
    unit_key: &str,
    branch: &str,
    now: i64,
) -> Result<Started, StartRefusal> {
    let order = choose_daemon(candidates, repositories).map_err(|e| match e {
        NoCandidate::Unreachable(label) => StartRefusal::NoCapacity {
            repository: Some(label),
        },
        NoCandidate::NoCapacity => StartRefusal::NoCapacity { repository: None },
    })?;
    let mut repositories: Vec<&PlacedRepository> = repositories.iter().collect();
    repositories.sort_by(|a, b| a.label.cmp(&b.label));
    let mut failed_repository = None;
    for daemon in order {
        let reservation = match reservations.reserve(&daemon, unit_key, now)? {
            Reserve::Held(id) => id,
            Reserve::InFlight => return Err(StartRefusal::InFlight),
        };
        let mut made = Vec::new();
        let mut failed = false;
        for repository in &repositories {
            match ops.create_worktree(&daemon, repository, branch) {
                Ok(path) => made.push(path),
                Err(error) => {
                    tracing::info!(repository = %repository.label, %error, "worktree not created; next candidate");
                    failed_repository = Some(repository.label.clone());
                    failed = true;
                    break;
                }
            }
        }
        if !failed {
            match ops.start_session(&daemon, &made) {
                Ok(session) => {
                    reservations.release(&reservation)?;
                    return Ok(Started {
                        daemon,
                        session,
                        worktrees: made,
                    });
                }
                Err(error) => {
                    tracing::info!(%error, "session not started; next candidate");
                    failed_repository = None;
                }
            }
        }
        for path in made.iter().rev() {
            ops.remove_worktree(&daemon, path);
        }
        reservations.release(&reservation)?;
    }
    Err(StartRefusal::NoCapacity {
        repository: failed_repository,
    })
}
