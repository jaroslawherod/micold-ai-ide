//! The one start path of a unit (#2778 M2, FR-012, FR-016, research R5): over the daemons
//! [`choose_daemon`] orders, reserve headroom, create the workspace (one worktree per repository,
//! in label order, all or nothing), start the session and confirm; a failure on one daemon
//! deletes what it made, releases the reservation and tries the next. The link side (worktree,
//! removal, session start on a daemon) is [`StartOps`], so the flow is tested without daemons.
//! No refusal names a daemon (FR-013).

use micold_core::coordination::coordinator::WorkerSession;
use micold_core::coordination::placement::{
    choose_daemon, Candidate, NoCandidate, PlacedRepository,
};
use micold_core::fleet::store::StoreError;
use micold_core::platform::client_api::messages::ErrorCode;

use crate::coordination::reservations_store::{Reserve, SqlReservationStore};
use crate::fleet::directory::ApiError;

/// What the flow asks a daemon to do.
pub trait StartOps {
    /// Give `daemon` the flow the session runs by (#3060), before anything is made there. Ops of a
    /// worker with no task keep the default.
    fn hand_flow(&self, _daemon: &str) -> Result<(), ApiError> {
        Ok(())
    }
    /// Create the worktree of `repository` on branch `branch` on `daemon`: its path.
    fn create_worktree(
        &self,
        daemon: &str,
        repository: &PlacedRepository,
        branch: &str,
    ) -> Result<String, String>;
    /// Delete a worktree made by this start.
    fn remove_worktree(&self, daemon: &str, path: &str);
    /// End a session this start made, when the unit could not be recorded after it.
    fn stop_session(&self, daemon: &str, session: &str);
    /// Start the session over the workspace's worktrees: its session id.
    fn start_session(&self, daemon: &str, worktrees: &[String]) -> Result<String, String>;
    /// Before every start: how its session starts (#2811 FR-004).
    fn prepare_session(&self, session: &WorkerSession);
    /// Before a start over several repositories: the unit's key, the repositories' labels in
    /// label order (the order of the worktrees `start_session` gets) and the harness label, so
    /// the session starts at a workspace root (FR-090). Ops with no link keep the default.
    fn prepare_workspace(&self, _unit: &str, _labels: &[String], _harness: Option<&str>) {}
    /// The plan of the workspace the last start laid out, taken once (FR-095, FR-096).
    fn take_workspace_plan(
        &self,
    ) -> Option<micold_core::workspaces::multi_repository::WorkspacePlan> {
        None
    }
}

/// The cause when every host that could take the work is full.
pub const NO_HOST_ROOM: &str = "no host has room for another session";

/// The code of a daemon that does not know what is asked of it.
pub const DAEMON_TOO_OLD: &str = "daemon_too_old";

/// The code of a start whose flow no daemon took, for a reason that does not pass by itself.
pub const FLOW_REFUSED: &str = "flow_refused";

/// What a caller reads of an internal failure; the detail goes to the log (FR-013).
pub const INTERNAL_CAUSE: &str = "the orchestrator could not complete the call";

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
    /// `daemon_too_old`: no daemon that could take the work runs flows; the cause names the release
    /// it needs (#3060).
    TooOld(String),
    /// `flow_refused`: every daemon that could take the work refused the task's flow; the cause is what
    /// the last of them said (#3060).
    FlowRefused(String),
    /// Another start for the same unit holds the reservation.
    InFlight,
    Store(String),
}

impl From<NoCandidate> for StartRefusal {
    fn from(none: NoCandidate) -> Self {
        StartRefusal::NoCapacity {
            repository: match none {
                NoCandidate::Unreachable(label) => Some(label),
                NoCandidate::NoCapacity => None,
            },
        }
    }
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
            StartRefusal::TooOld(_) => DAEMON_TOO_OLD,
            StartRefusal::FlowRefused(_) => FLOW_REFUSED,
            StartRefusal::Store(_) => "internal",
        }
    }

    /// The cause shown to the caller.
    pub fn cause(&self) -> String {
        match self {
            StartRefusal::NoCapacity {
                repository: Some(r),
            } => format!("repository {r} cannot be reached by any host with room"),
            StartRefusal::NoCapacity { repository: None } => NO_HOST_ROOM.to_owned(),
            StartRefusal::TooOld(cause) | StartRefusal::FlowRefused(cause) => cause.clone(),
            StartRefusal::InFlight => "a start of this unit is already in flight".to_owned(),
            // The detail is logged where the refusal is made; a store message may carry anything.
            StartRefusal::Store(_) => INTERNAL_CAUSE.to_owned(),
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
    let order = choose_daemon(candidates, repositories)?;
    let mut repositories: Vec<&PlacedRepository> = repositories.iter().collect();
    repositories.sort_by(|a, b| a.label.cmp(&b.label));
    let mut failed_repository = None;
    // Why no daemon runs the flow, and whether one may the next time.
    let (mut flow_refused, mut may_run_it) = (None, false);
    for daemon in order {
        let reservation = match reservations.reserve(&daemon, unit_key, now)? {
            Reserve::Held(id) => id,
            Reserve::InFlight => return Err(StartRefusal::InFlight),
        };
        if let Err(error) = ops.hand_flow(&daemon) {
            tracing::info!(error = %error.message, "the flow was not taken; next candidate");
            if error.reason.as_deref() == Some(DAEMON_TOO_OLD) {
                // What a daemon that runs flows says is worth more.
                flow_refused.get_or_insert(StartRefusal::TooOld(error.message));
            } else if error.code == ErrorCode::Refused {
                flow_refused = Some(StartRefusal::FlowRefused(error.message));
            } else {
                may_run_it = true;
            }
            release(reservations, &reservation);
            continue;
        }
        may_run_it = true;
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
                    // The session and its worktrees exist: a store error here must not report a
                    // failed start. The reservation expires on its own.
                    release(reservations, &reservation);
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
        release(reservations, &reservation);
    }
    Err(match flow_refused {
        Some(refusal) if !may_run_it => refusal,
        _ => StartRefusal::NoCapacity {
            repository: failed_repository,
        },
    })
}

/// Release `id`, logging a store error: the reservation expires after
/// [`crate::coordination::reservations_store::RESERVATION_SECS`] anyway.
fn release(reservations: &SqlReservationStore, id: &str) {
    if let Err(error) = reservations.release(id) {
        tracing::warn!(%error, "placement reservation not released; it expires on its own");
    }
}
