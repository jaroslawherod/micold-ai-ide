//! Work orders (#2126, FR-007, FR-019, FR-025; contracts/work-order.md): what the orchestrator
//! sends a daemon to do git work for one project of its registry, and the capability names both
//! sides announce. Pure types and the builder; the daemon executes an order as the worktree create
//! it already knows ([`WorkOrder::worktree_create`]).
//!
//! An order carries the project's token only to a daemon that announced [`CAP_TASK_TOKEN`] (M5b,
//! FR-008): [`HandedToken`] wraps the value in a redacting `SecretToken`. The builder decides which
//! token an order uses ([`BuiltOrder::token`]); the orchestrator reads its value and calls
//! [`WorkOrder::with_token`], only when the daemon has the work for it.
//!
//! The wire hash (`SCHEMA_HASH`) covers `protocol/messages.rs`, not this file: a change to
//! [`WorkOrder`]'s fields must bump `PROTOCOL_VERSION` by hand, as `SessionLabel`'s did.

use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::access::scoped_credential::SecretToken;
use crate::platform::protocol::messages::{ClientMsg, SessionDefinition};
use crate::trackers::github::GithubRepo;
use crate::trackers::github_token_store::TokenId;
use crate::workspaces::project_registry::{
    GitIdentity, ProjectEntry, ProjectTokenChoice, ProjectTracker, TrackerKind,
};
use crate::workspaces::worktree::CreateMode;

/// The daemon's capability: it executes [`ClientMsg::WorkOrder`] (announced in its
/// `LinkAnnouncement.capabilities`).
pub const CAP_WORK_ORDER: &str = "work-order/1";

/// The daemon's capability: it holds a [`HandedToken`] per task, executes [`WorkOrderKind::Clone`]
/// and takes `TokenUpdate`, `TokenRevoke` and `EndTask` (#2126 M5b). A daemon with only
/// [`CAP_WORK_ORDER`] gets orders with no token and no clone order.
pub const CAP_TASK_TOKEN: &str = "task-token/1";

/// The daemon's capability: it answers [`ClientMsg::HeldTokensList`] (#2126 M6, FR-017).
pub const CAP_HELD_TOKENS: &str = "held-tokens/1";

/// The daemon's capability: it starts a session and a setup script with an explicit environment
/// and applies the allowlist of an order (#2175). Without it the client says the allowlist is not
/// applied.
pub const CAP_SESSION_ENV: &str = "session-env/1";
/// The daemon reports its Claude sign-in state and answers `ClientMsg::ClaudeStateRefresh` (#1952).
pub const CAP_CLAUDE_STATE: &str = "claude-state/1";

/// The daemon's capability: it holds upstream credentials per task, runs the credential relay and
/// takes `UpstreamUpdate` and `UpstreamRevoke` (#2175, FR-043). Without it the orchestrator hands
/// over no `upstreams` and the client says per-project upstream credentials need a newer daemon.
pub const CAP_MCP_RELAY: &str = "mcp-relay/1";

/// The daemon's capability: it keeps the upstream credentials of its projects from a
/// [`WorkOrderKind::Upstreams`] order and gives them to sessions that start with no location order (#2679).
pub const CAP_PROJECT_UPSTREAMS: &str = "project-upstreams/1";

/// The daemon's capability: it reads `PermissionMode::Auto` on the wire and launches a structured
/// session with `--permission-mode auto` (#2206, FR-011). The orchestrator sends no `Auto` to a
/// daemon without it; an explicit Auto create or switch is refused with `daemon_needs_upgrade`.
pub const CAP_PERMISSION_AUTO: &str = "permission-auto/1";

/// The daemon's capability: it reads [`WorkOrder::tracker`], holds it with the task and follows it
/// in its MCP issue tools and prompt facts (#2341, FR-010). The orchestrator hands a tracker to
/// no daemon without it, and lists such a daemon as lagging.
pub const CAP_ISSUE_TRACKER: &str = "issue-tracker/1";

/// How long a daemon serves a handed token without hearing from its orchestrator (research D6).
pub const LEASE_SECS: u64 = 60;

/// The orchestrator's capability: it takes a daemon's migration upload (carried in
/// `LinkVerdict::Accepted { capabilities }`; the upload itself is M6).
pub const CAP_MIGRATION: &str = "migration/1";

/// Step 2 of the migration (#2126 M8, contracts/migration.md): the daemon uploads its projects'
/// Jira settings in format 2; the orchestrator announces it beside step 1.
pub const CAP_MIGRATION_2: &str = "migration/2";

/// MCP tools across the daemons of one project (#1727): a daemon announcing it answers
/// `PeerServe`; an orchestrator listing it in its verdict takes `PeerCall`.
pub const CAP_MCP_PEER: &str = "mcp-peer/1";

/// A daemon announcing it pushes its `DaemonFacts` (#2452); an orchestrator listing it in its
/// verdict keeps them. A daemon sends the frame only to an orchestrator that listed it, since an
/// older one cannot decode it.
pub const CAP_DAEMON_FACTS: &str = "daemon-facts/1";

/// A coordinator's state area on the daemon (#2460 M1, contracts/link-protocol.md): a daemon
/// announcing it takes `CoordinatorSessionStart`, `CoordinatorLedgerWrite` and
/// `CoordinatorAreaRemove`; the orchestrator sends none of them to any other.
pub const CAP_COORDINATOR_AREA: &str = "coordinator-area/1";

/// A coordinator's state area backed up to the orchestrator (#2460 M4, FR-022): a daemon
/// announcing it sends `CoordinatorAreaBundle`, an orchestrator listing it in its verdict keeps
/// them. A daemon sends the frame only to an orchestrator that listed it.
pub const CAP_COORDINATOR_AREA_BACKUP: &str = "coordinator-area-backup/1";

/// A coordinator's state area restored from the orchestrator's backup (#2460 M5, FR-024): a
/// daemon announcing it takes `CoordinatorAreaRestore`; the orchestrator sends it to no other, so
/// an M4 daemon is never asked. Daemon-announced only: not in [`ORCHESTRATOR_CAPABILITIES`].
pub const CAP_COORDINATOR_AREA_RESTORE: &str = "coordinator-area-restore/1";

/// The files of a coordinator's state area listed, read and written for the user (#3160): the
/// orchestrator sends `CoordinatorAreaFiles` only to a daemon that announced it.
/// Daemon-announced only: not in [`ORCHESTRATOR_CAPABILITIES`].
pub const CAP_COORDINATOR_AREA_FILES: &str = "coordinator-area-files/1";

/// A coordinator's tool calls forwarded to the orchestrator (#2778 M2): an orchestrator listing it
/// in its verdict takes `CoordinatorCall`; a daemon sends the frame only to one that listed it.
pub const CAP_COORDINATOR_CALL: &str = "coordinator-call/1";

/// A daemon that lays out a several-repository workspace root and starts a session there (#2778
/// M2): the orchestrator sends `WorkspaceProvision` only to one that announced it.
/// Daemon-announced only: not in [`ORCHESTRATOR_CAPABILITIES`].
pub const CAP_WORKSPACE_PROVISION: &str = "workspace-provision/1";

/// A daemon that tells what in a repository is saved nowhere else (#2915): the orchestrator sends
/// `CheckUnsavedWork` only to one that announced it, and keeps the pod of one that did not.
/// Daemon-announced only: not in [`ORCHESTRATOR_CAPABILITIES`].
pub const CAP_UNSAVED_WORK: &str = "unsaved-work/1";

/// A daemon that holds the tokens and the author of a session over several repositories (#2816):
/// the orchestrator sends `WorkspaceHold` only to one that announced it. Daemon-announced only: not
/// in [`ORCHESTRATOR_CAPABILITIES`].
pub const CAP_WORKSPACE_ACCESS: &str = "workspace-access/1";

/// A daemon that stores the model and effort of a session it is asked to create before its first
/// launch (#2811): the orchestrator sends them only to one that announced it. Daemon-announced
/// only: not in [`ORCHESTRATOR_CAPABILITIES`].
pub const CAP_SESSION_PICKS: &str = "session-picks/1";

/// A worker's daemon that keeps its sessions from working while the orchestrator decides about its
/// pod (#2996): the orchestrator sends `WorkerHold` and `WorkerResume` only to one that announced
/// it. One that lists it in its verdict answers a daemon that holds; under any other a daemon does
/// not hold, since nobody would release it.
pub const CAP_WORKER_HOLD: &str = "worker-hold/1";

/// An orchestrator listing it in its verdict stores token use (#3141): a daemon sends
/// `ClientMsg::TokenUse` only on a link whose verdict listed it.
pub const CAP_TOKEN_USE: &str = "token-use/1";

/// A daemon that hands over what it has not sent before its instance is deleted (#3141): the
/// orchestrator sends `ClientMsg::TokenUseDrain` only to one that announced it. Daemon-announced
/// only: not in [`ORCHESTRATOR_CAPABILITIES`].
pub const CAP_TOKEN_USE_DRAIN: &str = "token-use-drain/1";

/// A daemon that keeps the flow of a task and runs its worker by it (#3060): the orchestrator sends
/// `PutTaskFlow` only to one that announced it, and starts no task on another. Daemon-announced only:
/// not in [`ORCHESTRATOR_CAPABILITIES`].
pub const CAP_TASK_FLOW: &str = "task-flow/1";

/// The steps of a task's flow (#3061): a daemon sends `ClientMsg::TaskSteps` only on a link whose
/// verdict listed it, and the orchestrator sends `ClientMsg::ReadTaskSteps` only to a daemon that
/// announced it.
pub const CAP_TASK_STEPS: &str = "task-steps/1";

/// A daemon that hands waiting messages to a busy agent at its next pause (#3218): the orchestrator
/// sends `SendNow` only to one that announced it. Daemon-announced only: not in
/// [`ORCHESTRATOR_CAPABILITIES`].
pub const CAP_SEND_NOW: &str = "send-now/1";

/// A daemon that renders an entry's draft comments without sending them, and marks them sent
/// afterwards (#3178): the orchestrator sends `ReviewRender` and `ReviewMarkSent` only to one that
/// announced it. Daemon-announced only: not in [`ORCHESTRATOR_CAPABILITIES`].
pub const CAP_REVIEW_RENDER: &str = "review-render/1";

/// A daemon that interrupts a turn and sends a message now (#3218): the orchestrator sends
/// `InterruptAndSend` only to one that announced it. Daemon-announced only: not in
/// [`ORCHESTRATOR_CAPABILITIES`].
pub const CAP_INTERRUPT_AND_SEND: &str = "send-now/2";

/// The capabilities an orchestrator of this build announces in its verdict.
pub const ORCHESTRATOR_CAPABILITIES: &[&str] = &[
    CAP_COORDINATOR_CALL,
    CAP_MIGRATION,
    CAP_MIGRATION_2,
    CAP_MCP_PEER,
    CAP_DAEMON_FACTS,
    CAP_COORDINATOR_AREA_BACKUP,
    CAP_WORKER_HOLD,
    CAP_TOKEN_USE,
    CAP_TASK_STEPS,
];

/// Whether `capabilities` list [`CAP_COORDINATOR_AREA_BACKUP`] (#2460 M4).
pub fn takes_area_backup<'a>(capabilities: impl IntoIterator<Item = &'a String>) -> bool {
    capabilities
        .into_iter()
        .any(|c| c == CAP_COORDINATOR_AREA_BACKUP)
}

/// Whether `capabilities` list [`CAP_DAEMON_FACTS`]: a verdict that does has an orchestrator that
/// keeps facts, an announcement that does has a daemon that sends them (#2452).
pub fn takes_daemon_facts<'a>(capabilities: impl IntoIterator<Item = &'a String>) -> bool {
    capabilities.into_iter().any(|c| c == CAP_DAEMON_FACTS)
}

/// Whether a daemon that announced `capabilities` takes work orders; a daemon that did not gets
/// none and is driven the old way (FR-025).
pub fn takes_work_orders<'a>(capabilities: impl IntoIterator<Item = &'a String>) -> bool {
    capabilities.into_iter().any(|c| c == CAP_WORK_ORDER)
}

/// Whether a daemon that announced `capabilities` runs the credential relay (FR-043).
pub fn takes_mcp_relay<'a>(capabilities: impl IntoIterator<Item = &'a String>) -> bool {
    capabilities.into_iter().any(|c| c == CAP_MCP_RELAY)
}

/// Whether a daemon that announced `capabilities` holds per-task tokens and takes clone orders.
pub fn takes_task_tokens<'a>(capabilities: impl IntoIterator<Item = &'a String>) -> bool {
    capabilities.into_iter().any(|c| c == CAP_TASK_TOKEN)
}

/// Whether a daemon that announced `capabilities` follows the project's issue tracker (#2341).
pub fn takes_issue_tracker<'a>(capabilities: impl IntoIterator<Item = &'a String>) -> bool {
    capabilities.into_iter().any(|c| c == CAP_ISSUE_TRACKER)
}

/// A task's id: the session's id, or a generated one for a task with no session.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TaskId(String);

impl TaskId {
    /// A fresh id.
    pub fn generate() -> Self {
        Self(uuid::Uuid::new_v4().to_string())
    }

    /// Wrap a known id (a session id).
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The task of the sessions in the location the client API names `location` (#2126 M6): the
    /// same id for every session there and after an orchestrator restart, so a second session
    /// joins the task in hand and the last one to end can end it by name.
    pub fn for_location(location: &str) -> Self {
        Self(format!("location:{location}"))
    }

    /// Whether this is a location's task ([`Self::for_location`]): the daemon ends it when its
    /// location has no session left (#2126 M6, review A F2).
    pub fn is_location(&self) -> bool {
        self.0.starts_with("location:")
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TaskId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What an order asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkOrderKind {
    /// A worktree on `branch`, with no session.
    Worktree,
    /// A worktree on `branch` and a session in it.
    Session,
    /// Clone `repository_url` into the daemon's clone root (add by URL, #2126 M5b): the only kind
    /// that carries no branch, and the one whose token is used for the clone's git child alone.
    Clone,
    /// Hold the project's token for the sessions of a location that exists (#2126 M6): `dir_name`
    /// names its worktree, empty for the project's checkout; no branch and no git work. The task
    /// lives until `EndTask`, which the orchestrator sends when the last session there ends.
    Location,
    /// Keep every upstream mapped to the project, ahead of any session start (#2679): `upstreams`
    /// is the whole set, replacing the one sent before (empty clears it), and `task_id` is the
    /// orchestrator's id of the project (`<daemon>:<identity>`), which names its locations' tasks.
    /// No task is held until a session starts in a location with none. Sent only to a daemon that
    /// announced [`CAP_PROJECT_UPSTREAMS`]; answered with `Ack`.
    Upstreams,
}

/// A project's token for one task (FR-008): its name (never secret), the value and how long the
/// daemon serves it without hearing from the orchestrator. Its `Debug` prints `<redacted>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandedToken {
    /// The token's name in the orchestrator's store, for audit rows and error messages.
    pub name: String,
    /// The value.
    pub value: SecretToken,
    /// The lease, in seconds ([`LEASE_SECS`]).
    pub lease_secs: u64,
}

impl HandedToken {
    /// A token handed for [`LEASE_SECS`].
    pub fn new(name: impl Into<String>, value: SecretToken) -> Self {
        Self {
            name: name.into(),
            value,
            lease_secs: LEASE_SECS,
        }
    }
}

/// The token of one repository of a task over several (#2816, FR-002).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepositoryGrant {
    /// The repository, `host/owner/name`.
    pub repository: String,
    /// Its token; `None` when none can be used for it.
    #[serde(default)]
    pub token: Option<HandedToken>,
}

/// The access of a session over several repositories (#2816): one task, one token per repository,
/// and the project's author.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceAccess {
    /// The session's task.
    pub task_id: TaskId,
    /// The project's git author.
    #[serde(default)]
    pub git_identity: Option<GitIdentity>,
    /// One token per repository.
    pub grants: Vec<RepositoryGrant>,
    /// See [`WorkOrder::auto_fix`]. Always written: the binary wire is positional.
    #[serde(default)]
    pub auto_fix: Option<bool>,
    /// See [`WorkOrder::rules`]. Always written, as `auto_fix`.
    #[serde(default)]
    pub rules: Option<String>,
}

/// The issue a worktree is created for (FR-019): the daemon does only git work with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderIssue {
    /// The issue's number or key.
    pub reference: String,
    /// Its title.
    #[serde(default)]
    pub title: String,
}

/// One order for one project's work on one daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkOrder {
    /// The task this order starts.
    pub task_id: TaskId,
    /// What to do.
    pub kind: WorkOrderKind,
    /// The registry identity of the project (FR-023).
    pub project_identity: String,
    /// The repository URL, when the registry has one.
    #[serde(default)]
    pub repository_url: Option<String>,
    /// The branch of the new worktree; empty for a clone.
    #[serde(default)]
    pub branch: String,
    /// The worktree directory name; empty for a clone.
    #[serde(default)]
    pub dir_name: String,
    /// How to obtain the branch, as [`ClientMsg::WorktreeCreate`]'s `mode`.
    #[serde(default)]
    pub mode: CreateMode,
    /// The issue the work is for, if any.
    #[serde(default)]
    pub issue: Option<OrderIssue>,
    /// The project's git author.
    #[serde(default)]
    pub git_identity: Option<GitIdentity>,
    /// The session to start, for [`WorkOrderKind::Session`].
    #[serde(default)]
    pub session: Option<SessionDefinition>,
    /// The project's token for this task, only for a daemon that announced [`CAP_TASK_TOKEN`]
    /// and has work for the project (FR-008).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<HandedToken>,
    /// The names of the daemon's variables this project's session and setup script also get
    /// (#2175, FR-044): names only, never values, so an order cannot inject a value.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_allowlist: Vec<String>,
    /// The upstream credentials mapped to this project, only for a daemon that announced
    /// [`CAP_MCP_RELAY`] (#2175, FR-039): the daemon relays calls with them and the session never
    /// holds a value.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub upstreams: Vec<crate::access::upstream_credentials::UpstreamGrant>,
    /// The project's Jira settings, once the registry holds them (#2126 M8, FR-023): the daemon
    /// applies them to the project before the work. Absent, it keeps its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jira: Option<crate::workspaces::project_registry::ProjectJira>,
    /// The project's issue tracker (#2341, FR-010), only for a daemon that announced
    /// [`CAP_ISSUE_TRACKER`] and a project whose registry tracker is set: the daemon holds it with
    /// the task, in memory. Absent, the daemon follows its own switches. An older reader ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracker: Option<OrderTracker>,
    /// The work belongs to another project than the repository's own (#2816): the token and the
    /// author are that project's, and no default for the sessions here that come with no order.
    #[serde(default)]
    pub for_another_project: bool,
    /// Whether the worker of the queued task here fixes failed checks and conflicts without asking
    /// (#3072), for its instructions; only on the order of a location with such a task. The daemon
    /// holds it with the task, in memory. Absent, the instructions are those of yes. An older reader
    /// ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_fix: Option<bool>,
    /// The implementation rules of the project of the queued task here (#3160), for its worker's
    /// instructions; only on the order of a location with such a task whose project has rules. The
    /// daemon holds them with the task, in memory. An older reader ignores them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<String>,
}

/// The part of a project's tracker setting a daemon follows (#2341): which tracker, and for GitHub
/// issues the repository to read when it is not the project's remote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderTracker {
    /// The chosen tracker.
    pub kind: TrackerKind,
    /// The repository to read issues from; `None` = the project remote's.
    #[serde(default)]
    pub github_repository: Option<GithubRepo>,
}

impl From<&ProjectTracker> for OrderTracker {
    fn from(tracker: &ProjectTracker) -> Self {
        Self {
            kind: tracker.kind,
            github_repository: tracker.github.repository.clone(),
        }
    }
}

impl WorkOrder {
    /// This order without its tracker, for a daemon that did not announce [`CAP_ISSUE_TRACKER`].
    #[must_use]
    pub fn without_tracker(mut self) -> Self {
        self.tracker = None;
        self
    }

    /// This order carrying `token`.
    #[must_use]
    pub fn with_token(mut self, token: HandedToken) -> Self {
        self.token = Some(token);
        self
    }

    /// A [`WorkOrderKind::Upstreams`] order.
    pub fn upstreams_ahead(
        project_id: &str,
        identity: &str,
        upstreams: Vec<crate::access::upstream_credentials::UpstreamGrant>,
    ) -> Self {
        Self {
            task_id: TaskId::new(project_id),
            rules: None,
            kind: WorkOrderKind::Upstreams,
            project_identity: identity.to_owned(),
            repository_url: None,
            branch: String::new(),
            dir_name: String::new(),
            mode: CreateMode::default(),
            issue: None,
            git_identity: None,
            session: None,
            token: None,
            env_allowlist: Vec::new(),
            upstreams,
            jira: None,
            tracker: None,
            for_another_project: false,
            auto_fix: None,
        }
    }

    /// This order with the upstream credentials the daemon relays for the session (#2175 M16,
    /// FR-039).
    #[must_use]
    pub fn with_upstreams(
        mut self,
        upstreams: Vec<crate::access::upstream_credentials::UpstreamGrant>,
    ) -> Self {
        self.upstreams = upstreams;
        self
    }

    /// The URL of a [`WorkOrderKind::Clone`] order, or why the order is refused.
    pub fn clone_url(&self) -> Result<&str, String> {
        match (self.kind, self.repository_url.as_deref()) {
            (WorkOrderKind::Clone, Some(url)) if !url.trim().is_empty() => Ok(url),
            _ => Err("work order refused: a clone order names its repository URL".to_owned()),
        }
    }

    /// The worktree directory of a [`WorkOrderKind::Location`] order (empty for the project's
    /// checkout), or why the order is refused: one plain directory name, never a path out of the
    /// worktree root.
    pub fn location_dir(&self) -> Result<&str, String> {
        let dir = self.dir_name.as_str();
        let plain = !dir.contains(['/', '\\', '\0']) && dir != "." && dir != "..";
        if self.kind == WorkOrderKind::Location && plain && self.session.is_none() {
            Ok(dir)
        } else {
            Err(format!(
                "work order refused: {dir:?} is not a location's directory name"
            ))
        }
    }

    /// The worktree create the daemon runs for this order on the project at `project`, or why
    /// the order is refused: its `dir_name` must be the one [`dir_name_from_branch`] gives for
    /// its branch (so no order names a directory outside the worktree root), and its `kind` must
    /// agree with whether it carries a session.
    ///
    /// [`dir_name_from_branch`]: crate::workspaces::naming::dir_name_from_branch
    pub fn worktree_create(&self, req: u64, project: PathBuf) -> Result<ClientMsg, String> {
        let branch = self.branch.trim();
        let expected = crate::workspaces::naming::dir_name_from_branch(branch);
        if branch.is_empty()
            || expected.is_empty()
            || self.dir_name != expected
            || self.dir_name.contains(['/', '\\'])
            || self.dir_name.contains("..")
        {
            return Err(format!(
                "work order refused: directory name {:?} does not match branch {:?}",
                self.dir_name, self.branch
            ));
        }
        let session = match (self.kind, &self.session) {
            (WorkOrderKind::Session, Some(session)) => Some(session.clone()),
            (WorkOrderKind::Worktree, None) => None,
            _ => {
                return Err(
                    "work order refused: its kind does not match whether it carries a session"
                        .to_owned(),
                );
            }
        };
        Ok(ClientMsg::WorktreeCreate {
            req,
            project,
            branch: branch.to_owned(),
            dir_name: self.dir_name.clone(),
            mode: self.mode.clone(),
            session,
        })
    }
}

/// What the order asks the daemon for, before the registry fills in the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderRequest {
    /// The task's id.
    pub task_id: TaskId,
    /// The branch; trimmed, non-empty.
    pub branch: String,
    /// How to obtain the branch.
    pub mode: CreateMode,
    /// The issue, if the work is for one.
    pub issue: Option<OrderIssue>,
    /// The session to start with the worktree, if any.
    pub session: Option<SessionDefinition>,
}

/// An order and the token it would hand over (M5b fills the value in).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltOrder {
    /// The order.
    pub order: WorkOrder,
    /// The token the project uses, when one is chosen.
    pub token: Option<TokenId>,
}

/// Why no order was built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderRefusal {
    /// Two or more tokens could serve the project and none is mapped: no work starts with a
    /// guessed token (FR-006).
    TokenAmbiguous(Vec<TokenId>),
    /// No worktree can be named from the branch.
    InvalidBranch(String),
}

impl OrderRefusal {
    /// The client's error code.
    pub fn code(&self) -> &'static str {
        match self {
            Self::TokenAmbiguous(_) => "github_token_ambiguous",
            Self::InvalidBranch(_) => "invalid_branch",
        }
    }
}

impl fmt::Display for OrderRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TokenAmbiguous(ids) => {
                let ids: Vec<&str> = ids.iter().map(TokenId::as_str).collect();
                write!(
                    f,
                    "more than one token could serve this project ({}); map one to it",
                    ids.join(", ")
                )
            }
            Self::InvalidBranch(branch) => {
                write!(f, "no worktree can be named from the branch {branch:?}")
            }
        }
    }
}

/// The order for `request` on `entry` whose token choice is `choice`. Only a
/// [`Mapped`](ProjectTokenChoice::Mapped) or [`ByOwner`](ProjectTokenChoice::ByOwner) choice names
/// a token; `None` builds an order with no token; `Ambiguous` builds none.
pub fn build_work_order(
    entry: &ProjectEntry,
    choice: &ProjectTokenChoice,
    request: OrderRequest,
) -> Result<BuiltOrder, OrderRefusal> {
    let token = chosen(choice)?;
    let branch = request.branch.trim();
    let dir_name = crate::workspaces::naming::dir_name_from_branch(branch);
    if branch.is_empty() || dir_name.is_empty() {
        return Err(OrderRefusal::InvalidBranch(request.branch));
    }
    let kind = if request.session.is_some() {
        WorkOrderKind::Session
    } else {
        WorkOrderKind::Worktree
    };
    Ok(BuiltOrder {
        order: WorkOrder {
            rules: None,
            task_id: request.task_id,
            kind,
            project_identity: entry.key().to_owned(),
            repository_url: entry.repository_url.clone(),
            branch: branch.to_owned(),
            dir_name,
            mode: request.mode,
            issue: request.issue,
            git_identity: entry.git_identity.clone(),
            session: request.session,
            token: None,
            env_allowlist: entry.env_allowlist.clone(),
            upstreams: Vec::new(),
            jira: entry.jira.clone(),
            tracker: entry.tracker.as_ref().map(OrderTracker::from),
            for_another_project: false,
            auto_fix: None,
        },
        token,
    })
}

/// The order that clones `url` for project `entry` with the token `choice` names (#2126 M5b):
/// like [`build_work_order`], an ambiguous choice builds none, and the value is the caller's to add.
pub fn build_clone_order(
    entry: &ProjectEntry,
    choice: &ProjectTokenChoice,
    task_id: TaskId,
    url: &str,
) -> Result<BuiltOrder, OrderRefusal> {
    let token = chosen(choice)?;
    let mut order = bare_order(entry, task_id, WorkOrderKind::Clone);
    order.repository_url = Some(url.to_owned());
    Ok(BuiltOrder { order, token })
}

/// The order that holds project `entry`'s token for the sessions in its location `dir_name`
/// (empty for the checkout), with the token `choice` names (#2126 M6, FR-008): like
/// [`build_work_order`], an ambiguous choice builds none, and the value is the caller's to add.
pub fn build_location_order(
    entry: &ProjectEntry,
    choice: &ProjectTokenChoice,
    task_id: TaskId,
    dir_name: &str,
) -> Result<BuiltOrder, OrderRefusal> {
    let token = chosen(choice)?;
    let mut order = bare_order(entry, task_id, WorkOrderKind::Location);
    order.dir_name = dir_name.to_owned();
    order.env_allowlist = entry.env_allowlist.clone();
    Ok(BuiltOrder { order, token })
}

/// The token a choice names: only `Mapped` and `ByOwner` name one, `Ambiguous` builds no order.
fn chosen(choice: &ProjectTokenChoice) -> Result<Option<TokenId>, OrderRefusal> {
    match choice {
        ProjectTokenChoice::Mapped(id) | ProjectTokenChoice::ByOwner(id) => Ok(Some(id.clone())),
        ProjectTokenChoice::None => Ok(None),
        ProjectTokenChoice::Ambiguous(ids) => Err(OrderRefusal::TokenAmbiguous(ids.clone())),
    }
}

/// An order of `kind` for `entry` with no branch, directory, session or token.
fn bare_order(entry: &ProjectEntry, task_id: TaskId, kind: WorkOrderKind) -> WorkOrder {
    WorkOrder {
        rules: None,
        task_id,
        kind,
        project_identity: entry.key().to_owned(),
        repository_url: entry.repository_url.clone(),
        branch: String::new(),
        dir_name: String::new(),
        mode: CreateMode::default(),
        issue: None,
        git_identity: entry.git_identity.clone(),
        session: None,
        token: None,
        env_allowlist: Vec::new(),
        upstreams: Vec::new(),
        jira: entry.jira.clone(),
        tracker: entry.tracker.as_ref().map(OrderTracker::from),
        for_another_project: false,
        auto_fix: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupt_and_send_is_a_capability_only_a_daemon_announces() {
        assert_eq!(CAP_INTERRUPT_AND_SEND, "send-now/2");
        assert!(!ORCHESTRATOR_CAPABILITIES.contains(&CAP_INTERRUPT_AND_SEND));
    }
    use crate::sessions::session::AiCli;
    use crate::workspaces::project_identity::ProjectIdentity;

    /// #2126 M6: a session in a location that exists holds the project's token by a `location`
    /// order whose task id is the location's, the same for every session there.
    #[test]
    fn a_location_order_names_the_location_and_its_token() {
        let id = TokenId::parse("0123456789abcdef0123456789abcdef").unwrap();
        let task = TaskId::for_location("d1:remote:github.com/acme/app#fix-1");
        assert_eq!(
            task,
            TaskId::for_location("d1:remote:github.com/acme/app#fix-1")
        );
        let built = build_location_order(
            &entry(),
            &ProjectTokenChoice::Mapped(id.clone()),
            task.clone(),
            "fix-1",
        )
        .unwrap();
        assert_eq!(built.token, Some(id));
        assert_eq!(built.order.kind, WorkOrderKind::Location);
        assert_eq!(built.order.task_id, task);
        assert_eq!(built.order.location_dir(), Ok("fix-1"));
        assert!(built.order.worktree_create(1, PathBuf::from("/p")).is_err());
        let checkout = build_location_order(&entry(), &ProjectTokenChoice::None, task, "").unwrap();
        assert_eq!(
            (checkout.token, checkout.order.location_dir()),
            (None, Ok(""))
        );
    }

    /// Merge of #2175 into M6: a location's order carries its project's allowlist, as a session
    /// order does, so a session started in a location gets the same names.
    #[test]
    fn a_location_order_carries_the_projects_allowlist() {
        let mut project = entry();
        project.env_allowlist = vec!["AWS_PROFILE".to_owned()];
        let task = TaskId::for_location("d1:remote:github.com/acme/app#fix-1");
        let built =
            build_location_order(&project, &ProjectTokenChoice::None, task, "fix-1").unwrap();
        assert_eq!(built.order.env_allowlist, project.env_allowlist);
    }

    /// #2126 M8 (FR-023): every order for a project carries its Jira settings once the registry
    /// holds them, and none before, so the daemon keeps its own until then.
    #[test]
    fn every_order_carries_the_projects_jira_settings() {
        let mut project = entry();
        let task = || TaskId::new("t");
        let none = ProjectTokenChoice::None;
        let orders = |p: &ProjectEntry| {
            [
                build_work_order(p, &none, request(None)).unwrap().order,
                build_clone_order(p, &none, task(), "https://x/y")
                    .unwrap()
                    .order,
                build_location_order(p, &none, task(), "").unwrap().order,
            ]
        };
        for order in orders(&project) {
            assert_eq!(order.jira, None, "{:?}", order.kind);
            assert!(!serde_json::to_string(&order).unwrap().contains("jira"));
        }
        project.jira = Some(crate::workspaces::project_registry::ProjectJira {
            connection: None,
            base_url: Some("https://jira.acme.test".to_owned()),
        });
        for order in orders(&project) {
            assert_eq!(order.jira, project.jira, "{:?}", order.kind);
        }
    }

    #[test]
    fn a_location_order_is_refused_for_an_ambiguous_token_or_a_path() {
        let ids = vec![TokenId::generate(), TokenId::generate()];
        let task = TaskId::new("t");
        assert!(matches!(
            build_location_order(
                &entry(),
                &ProjectTokenChoice::Ambiguous(ids),
                task.clone(),
                ""
            ),
            Err(OrderRefusal::TokenAmbiguous(_))
        ));
        for dir in ["../x", "a/b", "..", ".", "a\\b"] {
            let order =
                build_location_order(&entry(), &ProjectTokenChoice::None, task.clone(), dir)
                    .unwrap()
                    .order;
            assert!(order.location_dir().is_err(), "{dir}");
        }
        let mut worktree = build_location_order(&entry(), &ProjectTokenChoice::None, task, "w")
            .unwrap()
            .order;
        worktree.kind = WorkOrderKind::Worktree;
        assert!(worktree.location_dir().is_err());
    }

    fn entry() -> ProjectEntry {
        let mut e = ProjectEntry::new(ProjectIdentity::new("remote:github.com/acme/app").unwrap());
        e.repository_url = Some("https://github.com/acme/app.git".into());
        e
    }

    fn request(session: Option<SessionDefinition>) -> OrderRequest {
        OrderRequest {
            task_id: TaskId::new("t1"),
            branch: " feature/42-login ".into(),
            mode: CreateMode::NewBranch,
            issue: Some(OrderIssue {
                reference: "42".into(),
                title: "Login".into(),
            }),
            session,
        }
    }

    fn token(id: &str) -> TokenId {
        TokenId::parse(id).unwrap()
    }

    #[test]
    fn mapped_and_by_owner_name_their_token() {
        let id = token("00000000-0000-4000-8000-000000000001");
        for choice in [
            ProjectTokenChoice::Mapped(id.clone()),
            ProjectTokenChoice::ByOwner(id.clone()),
        ] {
            let built = build_work_order(&entry(), &choice, request(None)).unwrap();
            assert_eq!(built.token, Some(id.clone()));
        }
    }

    #[test]
    fn no_choice_builds_an_order_without_a_token() {
        let built = build_work_order(&entry(), &ProjectTokenChoice::None, request(None)).unwrap();
        assert_eq!(built.token, None);
        assert_eq!(built.order.kind, WorkOrderKind::Worktree);
        assert_eq!(built.order.project_identity, "remote:github.com/acme/app");
        assert_eq!(built.order.branch, "feature/42-login");
        assert_eq!(built.order.issue.as_ref().unwrap().reference, "42");
    }

    #[test]
    fn an_ambiguous_choice_builds_no_order() {
        let ids = vec![
            token("00000000-0000-4000-8000-000000000001"),
            token("00000000-0000-4000-8000-000000000002"),
        ];
        let refused = build_work_order(
            &entry(),
            &ProjectTokenChoice::Ambiguous(ids.clone()),
            request(None),
        )
        .unwrap_err();
        assert_eq!(refused, OrderRefusal::TokenAmbiguous(ids));
        assert_eq!(refused.code(), "github_token_ambiguous");
    }

    #[test]
    fn a_blank_branch_is_refused() {
        let mut r = request(None);
        r.branch = "  ".into();
        let refused = build_work_order(&entry(), &ProjectTokenChoice::None, r).unwrap_err();
        assert_eq!(refused.code(), "invalid_branch");
    }

    #[test]
    fn the_order_carries_no_token_on_the_wire() {
        let id = token("00000000-0000-4000-8000-000000000001");
        let built =
            build_work_order(&entry(), &ProjectTokenChoice::Mapped(id), request(None)).unwrap();
        let wire = serde_json::to_string(&built.order).unwrap();
        assert!(!wire.contains("token"), "{wire}");
    }

    #[test]
    fn a_session_order_becomes_a_worktree_create_with_its_session() {
        let definition = SessionDefinition::new(AiCli::default(), Some("fix #42".into()));
        let built = build_work_order(
            &entry(),
            &ProjectTokenChoice::None,
            request(Some(definition.clone())),
        )
        .unwrap();
        assert_eq!(built.order.kind, WorkOrderKind::Session);
        let ClientMsg::WorktreeCreate {
            req,
            project,
            branch,
            dir_name,
            mode,
            session,
        } = built.order.worktree_create(7, PathBuf::from("/p")).unwrap()
        else {
            panic!("not a worktree create");
        };
        assert_eq!(req, 7);
        assert_eq!(project, PathBuf::from("/p"));
        assert_eq!(branch, "feature/42-login");
        assert_eq!(
            dir_name,
            crate::workspaces::naming::dir_name_from_branch("feature/42-login")
        );
        assert_eq!(mode, CreateMode::NewBranch);
        assert_eq!(session, Some(definition));
    }

    #[test]
    fn an_order_naming_another_directory_or_a_wrong_kind_is_refused() {
        let built = build_work_order(&entry(), &ProjectTokenChoice::None, request(None)).unwrap();
        for bad in ["../escape", "a/b", "a\\b", "", "other"] {
            let mut order = built.order.clone();
            order.dir_name = bad.to_owned();
            assert!(
                order.worktree_create(1, PathBuf::from("/p")).is_err(),
                "{bad}"
            );
        }
        let mut order = built.order.clone();
        order.kind = WorkOrderKind::Session;
        assert!(order.worktree_create(1, PathBuf::from("/p")).is_err());
        order.kind = WorkOrderKind::Worktree;
        order.session = Some(SessionDefinition::new(AiCli::default(), None));
        assert!(order.worktree_create(1, PathBuf::from("/p")).is_err());
    }

    #[test]
    fn an_order_round_trips_and_an_old_frame_decodes() {
        let built = build_work_order(&entry(), &ProjectTokenChoice::None, request(None)).unwrap();
        let wire = serde_json::to_string(&built.order).unwrap();
        assert_eq!(
            serde_json::from_str::<WorkOrder>(&wire).unwrap(),
            built.order
        );
        let minimal = r#"{"task_id":"t","kind":"worktree","project_identity":"path:/p",
            "branch":"b","dir_name":"b"}"#;
        let order: WorkOrder = serde_json::from_str(minimal).unwrap();
        assert_eq!(order.issue, None);
        assert_eq!(order.session, None);
    }

    #[test]
    fn only_work_order_capability_takes_orders() {
        let old: Vec<String> = vec!["sessions".into()];
        let new: Vec<String> = vec!["sessions".into(), CAP_WORK_ORDER.into()];
        assert!(!takes_work_orders(&old));
        assert!(takes_work_orders(&new));
    }

    #[test]
    fn a_clone_order_names_its_url_carries_no_branch_and_hands_a_redacted_token() {
        let id = token("00000000-0000-4000-8000-000000000001");
        let built = build_clone_order(
            &entry(),
            &ProjectTokenChoice::ByOwner(id.clone()),
            TaskId::new("c1"),
            "https://github.com/acme/app.git",
        )
        .unwrap();
        assert_eq!(built.token, Some(id));
        let order = built
            .order
            .with_token(HandedToken::new("org", SecretToken::new("ghp_VALUE")));
        assert_eq!(order.kind, WorkOrderKind::Clone);
        assert_eq!(order.clone_url(), Ok("https://github.com/acme/app.git"));
        assert!(order.branch.is_empty() && order.dir_name.is_empty());
        // The value never prints; it travels only through the codec.
        assert!(!format!("{order:?}").contains("ghp_VALUE"), "{order:?}");
        let wire = serde_json::to_string(&order).unwrap();
        assert!(wire.contains("ghp_VALUE"), "the daemon needs it");
        let back: WorkOrder = serde_json::from_str(&wire).unwrap();
        assert_eq!(back, order);
        // A worktree is not what a clone order asks for.
        assert!(order.worktree_create(1, PathBuf::from("/p")).is_err());
    }

    /// #2452: the orchestrator lists the facts capability and reads it from a set.
    #[test]
    fn the_facts_capability_is_listed_and_read() {
        assert_eq!(CAP_DAEMON_FACTS, "daemon-facts/1");
        assert!(ORCHESTRATOR_CAPABILITIES.contains(&CAP_DAEMON_FACTS));
        let with = vec![CAP_WORK_ORDER.to_owned(), CAP_DAEMON_FACTS.to_owned()];
        let without = vec![CAP_WORK_ORDER.to_owned()];
        assert!(takes_daemon_facts(&with));
        assert!(!takes_daemon_facts(&without));
        assert!(!takes_daemon_facts(&Vec::<String>::new()));
    }

    #[test]
    fn the_orchestrator_announces_the_peer_capability() {
        assert!(ORCHESTRATOR_CAPABILITIES.contains(&"mcp-peer/1"));
        assert_eq!(CAP_MCP_PEER, "mcp-peer/1");
        assert_eq!(CAP_TOKEN_USE, "token-use/1");
        assert!(ORCHESTRATOR_CAPABILITIES.contains(&CAP_TOKEN_USE));
        assert_eq!(CAP_TOKEN_USE_DRAIN, "token-use-drain/1");
        assert!(!ORCHESTRATOR_CAPABILITIES.contains(&CAP_TOKEN_USE_DRAIN));
        assert_eq!(CAP_COORDINATOR_AREA, "coordinator-area/1");
        assert_eq!(CAP_COORDINATOR_CALL, "coordinator-call/1");
        assert_eq!(CAP_WORKSPACE_PROVISION, "workspace-provision/1");
        assert!(!ORCHESTRATOR_CAPABILITIES.contains(&CAP_WORKSPACE_PROVISION));
        assert_eq!(CAP_UNSAVED_WORK, "unsaved-work/1");
        assert!(!ORCHESTRATOR_CAPABILITIES.contains(&CAP_UNSAVED_WORK));
        assert_eq!(CAP_WORKER_HOLD, "worker-hold/1");
        assert_eq!(CAP_TASK_FLOW, "task-flow/1");
        assert_eq!(CAP_TASK_STEPS, "task-steps/1");
        assert!(ORCHESTRATOR_CAPABILITIES.contains(&CAP_TASK_STEPS));
        assert_eq!(CAP_REVIEW_RENDER, "review-render/1");
        assert!(!ORCHESTRATOR_CAPABILITIES.contains(&CAP_TASK_FLOW));
        assert!(ORCHESTRATOR_CAPABILITIES.contains(&CAP_WORKER_HOLD));
        assert!(ORCHESTRATOR_CAPABILITIES.contains(&CAP_COORDINATOR_CALL));
        assert_eq!(CAP_COORDINATOR_AREA_BACKUP, "coordinator-area-backup/1");
        assert!(ORCHESTRATOR_CAPABILITIES.contains(&CAP_COORDINATOR_AREA_BACKUP));
        let with = vec![CAP_COORDINATOR_AREA_BACKUP.to_owned()];
        assert!(takes_area_backup(&with));
        assert!(!takes_area_backup(&vec![CAP_DAEMON_FACTS.to_owned()]));
    }

    #[test]
    fn an_order_with_no_token_leaves_the_field_off_the_wire_and_an_ambiguous_clone_builds_none() {
        let built = build_work_order(&entry(), &ProjectTokenChoice::None, request(None)).unwrap();
        assert!(!serde_json::to_string(&built.order)
            .unwrap()
            .contains("token"));
        let ids = vec![
            token("00000000-0000-4000-8000-000000000001"),
            token("00000000-0000-4000-8000-000000000002"),
        ];
        let refused = build_clone_order(
            &entry(),
            &ProjectTokenChoice::Ambiguous(ids.clone()),
            TaskId::new("c2"),
            "https://github.com/acme/app.git",
        )
        .unwrap_err();
        assert_eq!(refused, OrderRefusal::TokenAmbiguous(ids));
        let mut order = built.order;
        order.kind = WorkOrderKind::Clone;
        order.repository_url = None;
        assert!(order.clone_url().is_err(), "a clone order names its URL");
    }

    #[test]
    fn only_a_daemon_announcing_task_tokens_takes_them() {
        let old = vec![CAP_WORK_ORDER.to_owned()];
        let new = vec![CAP_WORK_ORDER.to_owned(), CAP_TASK_TOKEN.to_owned()];
        assert!(!takes_task_tokens(&old) && takes_task_tokens(&new));
    }
}
