//! What the coordinator's operations ask of the daemons, one interface per thing asked (#3007).
//!
//! An operation takes the interfaces it uses and no other, so its test stands in for nothing else.
//! `fleet/directory/for_coordination.rs` answers them over the daemon link. The names that join
//! several of them, at the end, are for what holds the daemons for longer than one operation.

use std::sync::Arc;

use futures_util::future::BoxFuture;
use micold_core::platform::client_api::messages::{
    Branch, ContentEntry, DaemonDetail, NewSessionKind, Snapshot,
};
use micold_core::platform::protocol::messages::{HoldAnswer, OperationResult, TaskFlowRef};
use micold_core::trackers::github_url::RepoIdentity;
use micold_core::workspaces::unsaved::UnsavedWork;

use super::coordinator_hooks::AreaRestore;
use super::coordinator_runtime::AreaAsk;
use super::task_flows_store::HandedFlow;
use crate::fleet::directory::{ApiError, CreateOptions};
use crate::fleet::link_start::WorkspaceAsk;
use crate::fleet::provisioning::ProvisioningService;

/// What a daemon answered, or why it did not.
pub type Answer<'a, T> = BoxFuture<'a, Result<T, ApiError>>;

/// The sessions, and where they are, as the daemons last said.
pub trait ListSessions: Send + Sync {
    fn list(&self) -> BoxFuture<'_, Snapshot>;
}

/// Type a text into a session, which starts one that nothing hosts.
pub trait SendPrompt: ListSessions {
    fn send_prompt<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        text: &'a str,
    ) -> Answer<'a, ()>;
}

/// What a session wrote.
pub trait ReadSession: ListSessions {
    fn read_session<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        session: &'a str,
    ) -> Answer<'a, Vec<ContentEntry>>;
}

/// Choose what a session runs on; `None` is the default.
pub trait PickModel: Send + Sync {
    fn set_model<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        model: Option<&'a str>,
    ) -> Answer<'a, ()>;

    fn set_effort<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        effort: Option<&'a str>,
    ) -> Answer<'a, ()>;
}

/// Start a session's process again in its conversation, unless it runs. The lifecycle it is in.
pub trait StartSession: ListSessions {
    fn start_session<'a>(&'a self, daemon: &'a str, session: &'a str) -> Answer<'a, &'static str>;
}

/// Stop a session's process and keep its record.
pub trait StopSession: Send + Sync {
    fn stop_session<'a>(&'a self, daemon: &'a str, session: &'a str) -> Answer<'a, ()>;
}

/// Restart a session with what its project maps now.
pub trait RestartSession: Send + Sync {
    fn restart_session<'a>(&'a self, daemon: &'a str, session: &'a str) -> Answer<'a, ()>;
}

/// Kill a session and delete its record; one that is not there is ended.
pub trait EndSession: Send + Sync {
    fn end_session<'a>(&'a self, daemon: &'a str, session: &'a str) -> Answer<'a, ()>;
}

/// Give a daemon the flow of a task (#3060), before a session that runs by it starts there; refused
/// `daemon_too_old`, naming the release needed, for a daemon that did not announce `task-flow/1`.
pub trait HandFlow: Send + Sync {
    fn put_task_flow<'a>(&'a self, daemon: &'a str, flow: &'a HandedFlow) -> Answer<'a, ()>;
}

/// What a daemon says when it is asked which steps of a flow ran (#3061).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepsAnswer {
    /// They: a `StepsReport`, JSON.
    Steps(String),
    /// It cannot tell them, now or ever.
    CannotTell,
    /// It did not announce `task-steps/1`, so it was not asked.
    TooOld,
}

/// Ask the daemon of a worker which steps of its task's flow ran (#3061 FR-010). It answers within 3 s,
/// or that is an error.
pub trait ReadSteps: Send + Sync {
    fn read_steps<'a>(&'a self, daemon: &'a str, flow: &'a TaskFlowRef) -> Answer<'a, StepsAnswer>;
}

/// Create and start a session. Its id.
pub trait OpenSession: Send + Sync {
    fn create_session<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        kind: &'a NewSessionKind,
        options: CreateOptions<'a>,
    ) -> Answer<'a, String>;
}

/// Make a worktree on a new branch. Its location's id.
pub trait MakeWorktree: Send + Sync {
    fn create_worktree<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        branch: &'a str,
    ) -> Answer<'a, String>;
}

/// Remove a worktree.
pub trait RemoveWorktree: Send + Sync {
    fn remove_worktree<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
    ) -> Answer<'a, ()>;
}

/// Lay out a several-repository workspace root and start the session there (#2778 M2); refused
/// `daemon_too_old` for a daemon that did not announce `workspace-provision/1`.
pub trait LayOutWorkspace: Send + Sync {
    fn provision_workspace<'a>(
        &'a self,
        daemon: &'a str,
        ask: WorkspaceAsk,
    ) -> Answer<'a, OperationResult>;
}

/// A coordinator's state area (#2460, contracts/link-protocol.md).
pub trait StateAreas: Send + Sync {
    /// Refused `daemon_too_old` for a daemon that did not announce `coordinator-area/1`.
    fn coordinator_area<'a>(&'a self, daemon: &'a str, ask: AreaAsk)
        -> Answer<'a, OperationResult>;

    /// Restore an area from its backup (#2460 M5, FR-024): the bundle in parts on one
    /// conversation, the last part's answer handed back. Refused `daemon_too_old` for a daemon that
    /// did not announce `coordinator-area-restore/1`, and `bundle_invalid` when the daemon could not
    /// verify it.
    fn restore_coordinator_area<'a>(
        &'a self,
        daemon: &'a str,
        restore: AreaRestore,
    ) -> Answer<'a, OperationResult>;
}

/// The daemon of a worker's own pod.
pub trait WorkerDaemon: Send + Sync {
    /// Clone a repository. The id of its project.
    fn add_project_url<'a>(&'a self, daemon: &'a str, repo: &'a RepoIdentity)
        -> Answer<'a, String>;

    fn list_branches<'a>(&'a self, daemon: &'a str, project: &'a str) -> Answer<'a, Vec<Branch>>;

    /// What is saved nowhere but on `daemon` (#2915 FR-018), within 8 seconds: in `repositories`
    /// (label, project id), which must all be there, and in every other clone that it has. `saved`
    /// are commits known to be saved. Whatever goes wrong is an answer that it is unknown.
    fn check_unsaved_work<'a>(
        &'a self,
        daemon: &'a str,
        repositories: Vec<(String, String)>,
        saved: Vec<String>,
    ) -> BoxFuture<'a, UnsavedWork>;

    /// Before the instance of `daemon` is deleted: its token use is asked for (#3141 FR-003).
    fn drain_token_use<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, ()>;

    /// Ask it to run no turn and to begin none (#2996 R5): `None` for one that did not announce
    /// `worker-hold/1`.
    fn hold_worker<'a>(&'a self, daemon: &'a str) -> Answer<'a, Option<HoldAnswer>>;

    /// Tell it, which holds, that its sessions may go on in this pod (#2996 R5).
    fn resume_worker<'a>(&'a self, daemon: &'a str) -> Answer<'a, ()>;
}

/// The daemons with what is known of each.
pub trait ListDaemons: Send + Sync {
    fn list_daemon_details(&self) -> Answer<'_, Vec<DaemonDetail>>;
}

/// The provisioning service (#1957), where provisioning is enabled.
pub trait Provisioning: Send + Sync {
    fn provisioning(&self) -> Option<Arc<ProvisioningService>>;
}

/// A name for several interfaces at once, which whatever has them all has too.
macro_rules! joined {
    ($(#[$doc:meta])* $name:ident: $($part:path),+) => {
        $(#[$doc])*
        pub trait $name: $($part +)+ {}
        impl<T: ?Sized $(+ $part)+> $name for T {}
    };
}

joined!(
    /// What starting a worker's worktrees and session asks, and undoing it.
    StartHost: HandFlow, MakeWorktree, RemoveWorktree, LayOutWorkspace, OpenSession, EndSession
);
joined!(
    /// What the board's look at its workers' sessions asks.
    BoardHost: SendPrompt, StopSession, RestartSession, HandFlow, LayOutWorkspace, OpenSession
);
joined!(
    /// What running a coordinator asks.
    CoordinatorHost: ListSessions, StateAreas
);
joined!(
    /// What the pods of the coordinators and of their workers ask.
    PodHost: CoordinatorHost, SendPrompt, StopSession, RestartSession, RemoveWorktree, WorkerDaemon,
        ListDaemons
);
joined!(
    /// What a coordinator's tools ask about its workers.
    ToolHost: SendPrompt, ReadSession, PickModel, StartSession, EndSession, RemoveWorktree
);
joined!(
    /// What a report of a pull request asks (#3061).
    ReportHost: SendPrompt, ReadSteps
);
joined!(
    /// All of them: held by what serves every operation, never asked for by one.
    Daemons: ToolHost, BoardHost, PodHost, StartHost, Provisioning, ReportHost
);
