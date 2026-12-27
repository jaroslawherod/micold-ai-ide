//! The link directory (FR-007, research R9): what the client API asks of the daemons, behind a
//! trait so a later scale-out (FR-046) replaces only the implementation. [`InProcess`] answers from
//! this orchestrator's own links: the list is `list::gather`, a session's content a one-shot
//! `ReadStructuredEvents` conversation on the owning daemon's link.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use futures_util::future::{BoxFuture, FutureExt};
use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::fleet::record::{DaemonRecord, Health};
use micold_core::fleet::registry::Forgotten;
use micold_core::fleet::store::UnitStore;
use micold_core::platform::client_api::attach::prompt_image;
use micold_core::platform::client_api::commands::CommandTracker;
use micold_core::platform::client_api::content::Transcriber;
use micold_core::platform::client_api::messages::{
    AgentRow, Branch, BranchSource, ChangeBase, ChangeBaseUnknown, ChangedFile, ChangedFileStatus,
    ChecksState, ClientPermissionMode, ContentEntry, Daemon, DaemonDetail, DaemonStatus, DiffLine,
    DiffLineKind, ErrorCode, FileDiff, GithubIssue, Hunk, InterruptedTask, IssueStatus, JiraTicket,
    Location, LocationReview, LocationStatus, NewSessionKind, PendingConfirmation, PlanUsage,
    PlanWindow, PrHead, ProcessState, Project, PullRequest, PullRequestState, ReviewComment,
    ReviewDecision, ReviewEdit, ReviewMark, ServerBody, ServerMessage, Session, SessionKind,
    SessionState, Settings, SettingsChange, Snapshot, StartupRun, StartupRunOutcome,
    StartupRunReason, StartupRunReasonKind, StartupState, TerminalPosition,
};
use micold_core::platform::client_api::models::ModelTracker;
use micold_core::platform::client_api::permission::PermissionChoice;
use micold_core::platform::client_api::session_input::{TakenMessage, WholeInput};
use micold_core::sessions::agent_run::{AgentRun, AgentRunState};
use micold_core::sessions::plan_usage::UsageReading;
use micold_core::trackers::issue_types::LabelTypeEntry;
use micold_core::workspaces::project_identity::ProjectIdentity;
use micold_core::workspaces::unsaved::{UnsavedWork, Why};

use crate::workspaces::projects_store::{ProjectRow, Reconcile};
use micold_core::coordination::work_order::{
    build_work_order, OrderRequest, TaskId, WorkOrder, WorkspaceAccess, CAP_PERMISSION_AUTO,
    CAP_WORKSPACE_ACCESS, CAP_WORKSPACE_PROVISION, CAP_WORK_ORDER,
};
use micold_core::platform::protocol::messages::{
    ActivitySignal, CatalogSnapshot, ClientMsg, DaemonMsg, DaemonSettings, ErrorKind, HeldToken,
    HoldAnswer, ListRows, OperationResult, ProjectSnapshot, PromptId, QueueEntryId, SecretText,
    SessionProcess, SessionSummary, StartupScriptForm, StructuredReadRefusal, TerminalLogCursor,
    TurnId, WireLifecycle, WorktreeSnapshot, WorktreeStatus,
};
use micold_core::platform::protocol::routing::{ListKind, MissingReason, WireDaemonId};
use micold_core::platform::protocol::version::QUEUE_EDIT_CHECK_PROTOCOL_VERSION;
use micold_core::sessions::prompt_template::{render_text, WorktreeFacts};
use micold_core::sessions::session::ModeRefusal;
use micold_core::sessions::session::{AiCli, SessionId, ShellInstanceId};
use micold_core::sessions::structured::attachment::ImageAttachment;
use micold_core::sessions::structured::effort::{EffortChoice, EffortLevel};
use micold_core::sessions::structured::model::{ModelChoice, ModelName};
use micold_core::workspaces::project_registry::{
    ProjectEntry, ProjectJira, ProjectTokenChoice, ProjectTracker, TrackerKind,
};
use micold_core::workspaces::worktree::{BranchOrigin, CreateMode};
use tokio::sync::mpsc;

use micold_core::access::scoped_credential::SecretToken;

use super::link_start::{root_name, unit_key};
use super::list::{self, Conversation, CLAUDE_CHECK_DEADLINE, LIST_DEADLINE};
use crate::access::project_access::{foreign_repositories, project_of_location};
use crate::review::review_relay;
use crate::trackers::github_api::Issues;
/// How often the daemons of live units are checked for a running watch (#2286 M9).
const UNIT_WATCH_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

/// The daemons that run a live, unparked unit: the ones whose sessions the unit ladder must read.
fn watched_daemons(units: &[micold_core::coordination::unit::StoredUnit]) -> BTreeSet<String> {
    units
        .iter()
        .filter(|u| {
            u.record.state == micold_core::coordination::unit::UnitState::Running && !u.is_parked()
        })
        .map(|u| u.daemon.clone())
        .collect()
}

use crate::platform::runtime::Shared;
use crate::sessions::terminal::{InputSerial, Relay, TerminalHandle};
use crate::sessions::transcript::{self, TranscriptHandle};
use crate::workspaces::setup::{self, SetupHandle};
use micold_core::platform::mcp::peer::{CREATE_DEADLINE, WORKTREE_DEADLINE};
use micold_daemon::platform::mcp::tools::lifecycle_name;

/// The first protocol version whose `SessionCreate` carries `first_prompt` (#2061 M6c3).
const FIRST_PROMPT_PROTOCOL_VERSION: u32 = 102;
use micold_core::coordination::coordinator::SessionPicks;
use micold_core::coordination::work_order::CAP_SESSION_PICKS;
use micold_core::platform::protocol::version::MODEL_AT_CREATE_PROTOCOL_VERSION;

/// A request the directory could not answer, as the client sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    /// The typed code.
    pub code: ErrorCode,
    /// The daemon's refusal kind, snake_case, for `refused` (#2061).
    pub reason: Option<String>,
    /// For logs.
    pub message: String,
    /// The daemon's refusal detail, when it sent one (the session an area holds, #2460).
    pub detail: Option<String>,
}

impl ApiError {
    /// `code` with `message`.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            reason: None,
            message: message.into(),
            detail: None,
        }
    }

    /// `refused` for `reason`, with `message` (#2061).
    pub fn refused(reason: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::Refused,
            reason: Some(reason.into()),
            message: message.into(),
            detail: None,
        }
    }

    /// The error message answering request `id`.
    pub fn to_message(&self, id: u64) -> ServerMessage {
        match &self.reason {
            Some(reason) => ServerMessage::refused(id, reason.clone(), self.message.clone()),
            None => ServerMessage::error(Some(id), self.code, self.message.clone()),
        }
    }
}

/// What the directory answers to a request it does not serve.
/// The refusal of a per-daemon GitHub token request for a daemon that takes work orders (#2126
/// M6, FR-013): the client names the orchestrator's GitHub tokens section.
pub const GITHUB_TOKENS_MOVED: &str = "github_tokens_moved";

fn unsupported() -> ApiError {
    ApiError::refused("unsupported", "this request is not served here")
}

/// The answer to `open_terminal`: the `terminal_opened` body, and the stream it opened.
pub type OpenedTerminal = (ServerBody, TerminalHandle);

/// The answer to `open_transcript` and the handle that keeps its relay running.
pub type OpenedTranscript = (ServerBody, TranscriptHandle);

/// The answer to `open_setup` and the handle that keeps its relay running (#2061 M6a2).
pub type OpenedSetup = (ServerBody, SetupHandle);

/// What a web client changes about a daemon's stored GitHub token (#2061 M5d2).
#[derive(Clone, Copy)]
pub enum GithubTokensChange<'a> {
    /// Nothing: read the state.
    Read,
    /// Turn the opt-in on or off.
    Enable(bool),
    /// Store the token, or remove it for `None`.
    Token(Option<&'a SecretText>),
}

/// A daemon's stored GitHub token as the web sees it: never the token (#2061 M5d2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GithubTokensState {
    /// The opt-in is on.
    pub enabled: bool,
    /// A token is stored.
    pub saved: bool,
}

/// What a create asks beyond where it goes and what runs (#2061 M3a, M6c3; #2206).
#[derive(Debug, Clone, Copy, Default)]
pub struct CreateOptions<'a> {
    /// Run the provider's CLI as a structured session; `None` resolves it (#2225: structured for
    /// Claude Code).
    pub structured: Option<bool>,
    /// The session's first input.
    pub prompt: Option<&'a str>,
    /// The structured session's permission mode; absent is Default until the client chooses (#2206).
    pub permission_mode: Option<ClientPermissionMode>,
    /// The structured Claude Code session's model, stored before its first launch (#1737 M2);
    /// absent is the CLI's default.
    pub model: Option<&'a str>,
    /// What a coordinator's worker starts on (#2811), in place of `model`. Unlike it, never a
    /// reason to refuse: dropped where the session or its daemon takes none (FR-003a, FR-004a).
    pub picks: Option<&'a SessionPicks>,
}

/// What the client API asks of the daemons.
pub trait LinkDirectory: Send + Sync {
    /// Whether `daemon`'s link has a bandwidth cap, so its senders wait their turn.
    fn outbound_capped(&self, _daemon: &str) -> bool {
        false
    }
    /// When the next frame bound for `daemon` may be taken, so its link stays within its bandwidth
    /// cap toward it (#1742, FR-005); none when it may be taken now.
    fn outbound_ready_at(&self, _daemon: &str) -> Option<std::time::Instant> {
        None
    }
    /// Every daemon, project, location and session, in the stable order (epoch and seq 0).
    fn list(&self) -> BoxFuture<'_, Snapshot>;
    /// One structured session's content; with `raw`, also the entries left out by default
    /// (#2061 T266).
    fn read_session<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        session: &'a str,
        raw: bool,
    ) -> BoxFuture<'a, Result<Vec<ContentEntry>, ApiError>>;
    /// The orchestrator's GitHub token store (#2126); `None` where there is none (a test double,
    /// a JSON-store orchestrator), and its requests are refused.
    fn github_token_store(&self) -> Option<Arc<crate::trackers::tokens::TokenService>> {
        None
    }
    /// Whether `daemon` announced `issue-tracker/1` (#2341); `None` when this directory does not
    /// know the daemon (a test double, a daemon that never linked).
    fn follows_issue_tracker(&self, _daemon: &str) -> Option<bool> {
        None
    }
    /// Resolves when a daemon linked or left, or a daemon's catalogue changed, since the last
    /// call (the feed lists at once).
    fn changed(&self) -> BoxFuture<'_, ()>;
    /// The feed polls: `list` may start watches (BUG-2213).
    fn start_watching(&self) {}
    /// Nobody subscribes to the feed any more: end the watches `list` started (BUG-2213).
    fn stop_watching(&self) {}
    /// The agent confirmations the daemons wait on the user for (#2284); empty where nothing
    /// watches them.
    fn confirmations(&self) -> Vec<PendingConfirmation> {
        Vec::new()
    }
    /// Answer `daemon`'s confirmation `prompt` (#2284): `allow` performs the operation.
    fn answer_confirmation<'a>(
        &'a self,
        daemon: &'a str,
        prompt: u64,
        allow: bool,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = (daemon, prompt, allow);
        async { Err(unsupported()) }.boxed()
    }
    /// The AI CLIs `daemon` can start, as provider ids (#2061).
    fn list_providers<'a>(
        &'a self,
        daemon: &'a str,
    ) -> BoxFuture<'a, Result<Vec<String>, ApiError>> {
        let _ = daemon;
        async { Err(unsupported()) }.boxed()
    }
    /// Create and start a session of `kind` in `location`; its id (#2061, FR-001).
    fn create_session<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        kind: &'a NewSessionKind,
        options: CreateOptions<'a>,
    ) -> BoxFuture<'a, Result<String, ApiError>> {
        let _ = (daemon, project, location, kind, options);
        async { Err(unsupported()) }.boxed()
    }
    /// Kill a session and delete its record; `Ok` for an unknown one too (#2061).
    fn end_session<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = (daemon, session);
        async { Err(unsupported()) }.boxed()
    }
    /// Start a session no process hosts again, resuming its conversation (#2823), as Start does; one
    /// that runs is left as it is. Its lifecycle afterwards, by the name an agent reads: not
    /// `running` when it failed to start or another session of its worktree runs.
    fn start_session<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<&'static str, ApiError>> {
        let _ = (daemon, session);
        async { Err(unsupported()) }.boxed()
    }
    /// Stop a session's process and keep its record, conversation and worktree (#2814 FR-030):
    /// [`Self::restart_session`] starts it again.
    fn stop_session<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = (daemon, session);
        async { Err(unsupported()) }.boxed()
    }
    /// Restart a session with a configuration refresh (#2630, FR-007): its location's task gets
    /// its order again with what the project maps now, a live session is stopped, and it starts
    /// again resuming its conversation.
    fn restart_session<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = (daemon, session);
        async { Err(unsupported()) }.boxed()
    }
    /// Set (`Some`) or clear (`None` or blank) a session's display name (#2061, FR-013).
    fn rename_session<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        name: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = (daemon, session, name);
        async { Err(unsupported()) }.boxed()
    }
    /// Clear a session's "lost to OOM" marker (#2383, FR-011).
    fn dismiss_lost_to_oom<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = (daemon, session);
        async { Err(unsupported()) }.boxed()
    }
    /// Open a terminal session's output stream from `from`; its unsolicited messages go to `sink`
    /// until the handle drops (#2061, FR-012).
    fn open_terminal<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        from: Option<TerminalPosition>,
        sink: mpsc::Sender<ServerMessage>,
    ) -> BoxFuture<'a, Result<OpenedTerminal, ApiError>> {
        let _ = (daemon, session, from, sink);
        async { Err(unsupported()) }.boxed()
    }
    /// Follow a structured session's transcript; its later entries go to `sink` until the handle
    /// drops (#2061 M3a, contracts/structured-ws.md). With `raw`, also the entries left out by
    /// default (#2061 T266).
    fn open_transcript<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        session: &'a str,
        raw: bool,
        sink: mpsc::Sender<ServerMessage>,
    ) -> BoxFuture<'a, Result<OpenedTranscript, ApiError>> {
        let _ = (daemon, project, session, raw, sink);
        async { Err(unsupported()) }.boxed()
    }
    /// Deliver a prompt to a structured session (#2061 M3a).
    fn send_prompt<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        text: &'a str,
        images: Vec<ImageAttachment>,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = (daemon, session, text, images);
        async { Err(unsupported()) }.boxed()
    }
    /// Answer a structured session's pending permission prompt (#2061 M3c).
    fn answer_permission<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        prompt: u64,
        choice: PermissionChoice,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = (daemon, session, prompt, choice);
        async { Err(unsupported()) }.boxed()
    }
    /// Stop turn `turn` of a structured session; `Ok` once the daemon read it, also when that turn
    /// is over (#3001).
    fn stop_turn<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        turn: u64,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = (daemon, session, turn);
        async { Err(unsupported()) }.boxed()
    }
    /// [`Self::stop_session`] for a structured session only: a terminal one is `not_structured`
    /// (#3001).
    fn halt_session<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = (daemon, session);
        async { Err(unsupported()) }.boxed()
    }
    /// Change a structured session's waiting messages; the message [`QueueChange::Take`] took
    /// (#3001).
    fn change_queue<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        change: QueueChange,
    ) -> BoxFuture<'a, Result<Option<TakenMessage>, ApiError>> {
        let _ = (daemon, session, change);
        async { Err(unsupported()) }.boxed()
    }
    /// The whole input of a pending permission prompt (#3001).
    fn permission_input<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        prompt: u64,
    ) -> BoxFuture<'a, Result<WholeInput, ApiError>> {
        let _ = (daemon, session, prompt);
        async { Err(unsupported()) }.boxed()
    }
    /// Switch a structured session's permission mode (#2206, FR-003).
    fn set_permission_mode<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        mode: ClientPermissionMode,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = (daemon, session, mode);
        async { Err(unsupported()) }.boxed()
    }
    /// Set a session's reasoning effort: a level name, or `None` for the agent's default (#2061
    /// M3c).
    fn set_effort<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        effort: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = (daemon, session, effort);
        async { Err(unsupported()) }.boxed()
    }
    /// Set a session's model: a model name, or `None` for the CLI's default (#2344, FR-004).
    fn set_model<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        model: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = (daemon, session, model);
        async { Err(unsupported()) }.boxed()
    }
    /// Report `session` as in view of a window with keyboard focus, for as long as the handle
    /// lives (#2061 M5g1). The daemon is told in the background: a daemon that is offline is
    /// refused, one that goes away ends the report.
    fn report_view(
        &self,
        daemon: &str,
        session: &str,
    ) -> Result<crate::sessions::view::ViewHandle, ApiError> {
        let _ = (daemon, session);
        Err(unsupported())
    }
    /// Add the git repository root `path` on `daemon` as a project (#2061 M4a).
    fn add_project<'a>(
        &'a self,
        daemon: &'a str,
        path: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = (daemon, path);
        async { Err(unsupported()) }.boxed()
    }
    /// Clone GitHub repository `repo` on `daemon` and add it as a project; answers the project's
    /// id as soon as it is registered, before the clone ends (#2081).
    fn add_project_url<'a>(
        &'a self,
        daemon: &'a str,
        repo: &'a micold_core::trackers::github_url::RepoIdentity,
    ) -> BoxFuture<'a, Result<String, ApiError>> {
        let _ = (daemon, repo);
        async { Err(unsupported()) }.boxed()
    }
    /// The token `token` changed: `Some(value)` replaced it, `None` removed it (#2126 M5b,
    /// FR-010). Every daemon holding it for work in hand is told, so the next git command of that
    /// work uses the new value or fails naming the token.
    fn token_changed<'a>(
        &'a self,
        token: &'a str,
        value: Option<SecretToken>,
    ) -> BoxFuture<'a, ()> {
        let _ = (token, value);
        async {}.boxed()
    }
    /// The settings of project `identity` (the registry's id) changed, its token mapping among
    /// them (#2614): work in hand there is handed the token the project maps now.
    fn project_changed<'a>(&'a self, identity: &'a str) -> BoxFuture<'a, ()> {
        let _ = identity;
        async {}.boxed()
    }
    /// The upstream credentials mapped to project `identity` changed, nothing else (#2630, FR-006):
    /// work in hand there is handed them; its git token stays, being still the one mapped.
    fn project_upstreams_changed<'a>(&'a self, identity: &'a str) -> BoxFuture<'a, ()> {
        let _ = identity;
        async {}.boxed()
    }
    /// The upstream credential `name` changed: `Some(value)` replaced its value, `None` removed it
    /// (#2175 M16, FR-042). Every daemon holding it for work in hand is told.
    fn upstream_changed<'a>(
        &'a self,
        name: &'a str,
        value: Option<SecretToken>,
    ) -> BoxFuture<'a, ()> {
        let _ = (name, value);
        async {}.boxed()
    }
    /// Each daemon with what the registry holds of it (#2061 M5g3a).
    fn list_daemon_details(&self) -> BoxFuture<'_, Result<Vec<DaemonDetail>, ApiError>> {
        async { Err(unsupported()) }.boxed()
    }
    /// The enrollment service (#1729), where this orchestrator has a CA; the Owner's enrollment
    /// requests are refused `unsupported` without it.
    fn enrollment_service(&self) -> Option<Arc<micold_core::access::enroll::EnrollmentService>> {
        None
    }
    /// The provisioning service (#1957), where provisioning is enabled.
    fn provisioning(&self) -> Option<Arc<super::provisioning::ProvisioningService>> {
        None
    }
    /// Ask `daemon` about a coordinator's state area (#2460, contracts/link-protocol.md); refused
    /// `daemon_too_old` for a daemon that did not announce `coordinator-area/1`. A test double
    /// holds no areas.
    fn coordinator_area<'a>(
        &'a self,
        _daemon: &'a str,
        _ask: crate::coordination::coordinator_runtime::AreaAsk,
    ) -> BoxFuture<'a, Result<OperationResult, ApiError>> {
        async {
            Err(ApiError::refused(
                "unsupported",
                "no daemon holds a state area here",
            ))
        }
        .boxed()
    }
    /// Lay out a several-repository workspace root on `daemon` and start the session there
    /// (#2778 M2); refused `daemon_too_old` for a daemon that did not announce
    /// `workspace-provision/1`. A test double has no daemon to ask.
    fn provision_workspace<'a>(
        &'a self,
        _daemon: &'a str,
        _ask: super::link_start::WorkspaceAsk,
    ) -> BoxFuture<'a, Result<OperationResult, ApiError>> {
        async { Err(unsupported()) }.boxed()
    }
    /// What is saved nowhere but on `daemon` (#2915 FR-018), within 8 seconds: in `repositories`
    /// (label, project id), which must all be there, and in every other clone that it has. `saved`
    /// are commits known to be saved. Whatever goes wrong is an answer that it is unknown. A test
    /// double has no daemon to ask.
    fn check_unsaved_work<'a>(
        &'a self,
        _daemon: &'a str,
        _repositories: Vec<(String, String)>,
        _saved: Vec<String>,
    ) -> BoxFuture<'a, UnsavedWork> {
        async { UnsavedWork::unknown(Why::NotSupported) }.boxed()
    }
    /// Ask the worker's `daemon` to run no turn and to begin none (#2996 R5): `None` for one that
    /// did not announce `worker-hold/1`. A test double has no daemon to ask.
    fn hold_worker<'a>(
        &'a self,
        _daemon: &'a str,
    ) -> BoxFuture<'a, Result<Option<HoldAnswer>, ApiError>> {
        async { Ok(None) }.boxed()
    }
    /// Tell the worker's `daemon`, which holds, that its sessions may go on in this pod (#2996 R5).
    fn resume_worker<'a>(&'a self, _daemon: &'a str) -> BoxFuture<'a, Result<(), ApiError>> {
        async { Ok(()) }.boxed()
    }
    /// Restore a coordinator's state area on `daemon` from its backup (#2460 M5, FR-024): the
    /// bundle in parts on one conversation, the last part's answer handed back. Refused
    /// `daemon_too_old` for a daemon that did not announce `coordinator-area-restore/1`, and
    /// `bundle_invalid` when the daemon could not verify it. A test double holds no areas.
    fn restore_coordinator_area<'a>(
        &'a self,
        _daemon: &'a str,
        _restore: crate::coordination::coordinator_hooks::AreaRestore,
    ) -> BoxFuture<'a, Result<OperationResult, ApiError>> {
        async {
            Err(ApiError::refused(
                "unsupported",
                "no daemon holds a state area here",
            ))
        }
        .boxed()
    }
    /// The time the enrollment rules read, Unix seconds.
    fn enrollment_now(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }
    /// Drop an offline daemon from the registry; an online one is refused `daemon_online`
    /// (#2061 M5g3a).
    /// Remove the registry's placements on `daemon`, which is removed or revoked. A directory
    /// without a registry has none.
    fn unplace<'a>(&'a self, _daemon: &'a str) -> BoxFuture<'a, ()> {
        async {}.boxed()
    }

    fn forget_daemon<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = daemon;
        async { Err(unsupported()) }.boxed()
    }
    /// End a daemon's link so it dials again; nothing for an offline daemon (#2061 M5g3a).
    fn reconnect_daemon<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = daemon;
        async { Err(unsupported()) }.boxed()
    }
    /// The owner has seen `daemon`'s one-time upgrade notice: forget it (#2175, FR-046).
    fn dismiss_env_notice<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = daemon;
        async { Err(unsupported()) }.boxed()
    }
    /// Ask `daemon` to run its Claude sign-in check now and return the report it answers with
    /// (#1952, FR-011).
    fn refresh_claude_state<'a>(
        &'a self,
        daemon: &'a str,
    ) -> BoxFuture<'a, Result<micold_core::sessions::claude_state::ClaudeStateReport, ApiError>>
    {
        let _ = daemon;
        async { Err(unsupported()) }.boxed()
    }
    /// `daemon`'s daemon-wide environment allowlist (`session.env_allowlist`) and whether it may
    /// change it, after replacing it with `change` when given (#2175, FR-045).
    fn daemon_env_allowlist<'a>(
        &'a self,
        daemon: &'a str,
        change: Option<&'a [String]>,
    ) -> BoxFuture<'a, Result<(bool, Vec<String>), ApiError>> {
        let _ = (daemon, change);
        async { Err(unsupported()) }.boxed()
    }
    /// Remove `project` from its daemon's list; no file is touched (#2061 M4a).
    fn forget_project<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = (daemon, project);
        async { Err(unsupported()) }.boxed()
    }
    /// The branches a worktree of `project` can be created on (#2061 M4a).
    fn list_branches<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
    ) -> BoxFuture<'a, Result<Vec<Branch>, ApiError>> {
        let _ = (daemon, project);
        async { Err(unsupported()) }.boxed()
    }
    /// `project`'s open GitHub issues, or the hits for `search`: the issues, GitHub's count and
    /// whether every open issue is held (#2061 M4c1).
    fn list_issues<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        search: Option<&'a str>,
    ) -> BoxFuture<'a, Result<IssueListing, ApiError>> {
        let _ = (daemon, project, search);
        async { Err(unsupported()) }.boxed()
    }
    /// `project`'s open Jira tickets, or the hits for `search`: the tickets, how many are held
    /// and whether every open ticket is held (#2061 M4c3).
    fn list_tickets<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        search: Option<&'a str>,
    ) -> BoxFuture<'a, Result<TicketListing, ApiError>> {
        let _ = (daemon, project, search);
        async { Err(unsupported()) }.boxed()
    }
    /// `daemon`'s settings, by the web's names (#2061 M5c).
    fn get_settings<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, Result<Settings, ApiError>> {
        let _ = daemon;
        async { Err(unsupported()) }.boxed()
    }
    /// The plan usage `daemon` holds now, when plan usage is on and a reading is current (#2061
    /// M6c2).
    fn get_plan_usage<'a>(
        &'a self,
        daemon: &'a str,
    ) -> BoxFuture<'a, Result<Option<PlanUsage>, ApiError>> {
        let _ = daemon;
        async { Err(unsupported()) }.boxed()
    }
    /// `daemon`'s default prompt template rendered for the worktree at `location`, with the
    /// title of its issue when the client holds it; `None` when it renders nothing (#2061 M6c3).
    fn render_prompt_template<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        issue_title: Option<&'a str>,
        issue_body: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<String>, ApiError>> {
        let _ = (daemon, project, location, issue_title, issue_body);
        async { Err(unsupported()) }.boxed()
    }
    /// Change the named settings of `daemon`; its settings after the change (#2061 M5c).
    fn update_settings<'a>(
        &'a self,
        daemon: &'a str,
        change: &'a SettingsChange,
    ) -> BoxFuture<'a, Result<Settings, ApiError>> {
        let _ = (daemon, change);
        async { Err(unsupported()) }.boxed()
    }
    /// `daemon`'s start script as its configuration resolved it and how its last run went (#2061
    /// M6a3).
    fn get_startup<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, Result<StartupState, ApiError>> {
        let _ = daemon;
        async { Err(unsupported()) }.boxed()
    }
    /// `daemon`'s start script as a client edits it and whether it may change it, after replacing
    /// it when `change` is `Some` (`Some(None)` removes it) (#2061 M6a3b).
    fn startup_script<'a>(
        &'a self,
        daemon: &'a str,
        change: Option<Option<&'a StartupScriptForm>>,
    ) -> BoxFuture<'a, Result<(bool, Option<StartupScriptForm>), ApiError>> {
        let _ = (daemon, change);
        async { Err(unsupported()) }.boxed()
    }
    /// Whether `project`'s Jira token is stored on its daemon's machine (#2061 M5c2). `token`:
    /// `None` only reads; `Some(None)` removes the token; `Some(Some(t))` stores `t`.
    fn jira_token<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        token: Option<Option<&'a SecretText>>,
    ) -> BoxFuture<'a, Result<bool, ApiError>> {
        let _ = (daemon, project, token);
        async { Err(unsupported()) }.boxed()
    }
    /// `daemon`'s "GitHub tokens" opt-in and whether it stores a token, after `change` (#2061
    /// M5d2). The token goes to the daemon and nowhere else.
    fn github_tokens<'a>(
        &'a self,
        daemon: &'a str,
        change: GithubTokensChange<'a>,
    ) -> BoxFuture<'a, Result<GithubTokensState, ApiError>> {
        let _ = (daemon, change);
        async { Err(unsupported()) }.boxed()
    }
    /// The GitHub tokens `daemon` holds for its work now, never a value (#2126 M6, FR-017).
    fn held_tokens<'a>(
        &'a self,
        daemon: &'a str,
    ) -> BoxFuture<'a, Result<Vec<HeldToken>, ApiError>> {
        let _ = daemon;
        async { Err(unsupported()) }.boxed()
    }
    /// The tasks a restart of their daemon interrupted (#2126 M9, FR-023).
    fn interrupted_tasks<'a>(&'a self) -> BoxFuture<'a, Result<Vec<InterruptedTask>, ApiError>> {
        async { Ok(Vec::new()) }.boxed()
    }
    /// Send an interrupted task's order again to `daemon` with a fresh token (#2126 M9).
    fn restart_task<'a>(
        &'a self,
        daemon: &'a str,
        task: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = (daemon, task);
        async { Err(unsupported()) }.boxed()
    }
    /// `daemon`'s label mapping, after replacing it with `entries` when given (#2061 M5c2).
    fn label_mapping<'a>(
        &'a self,
        daemon: &'a str,
        entries: Option<&'a [LabelTypeEntry]>,
    ) -> BoxFuture<'a, Result<Vec<LabelTypeEntry>, ApiError>> {
        let _ = (daemon, entries);
        async { Err(unsupported()) }.boxed()
    }
    /// The pull request, check and issue status of `project`'s worktrees (#2061 M4c1).
    fn review_status<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
    ) -> BoxFuture<'a, Result<ReviewListing, ApiError>> {
        let _ = (daemon, project);
        async { Err(unsupported()) }.boxed()
    }
    /// The changed files of `location` against its base (#2098).
    fn list_changes<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
    ) -> BoxFuture<'a, Result<ChangeListing, ApiError>> {
        let _ = (daemon, project, location);
        async { Err(unsupported()) }.boxed()
    }
    /// One file's diff in `location` (#2098).
    fn file_diff<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        file: &'a FileDiffRequest,
    ) -> BoxFuture<'a, Result<FileDiff, ApiError>> {
        let _ = (daemon, project, location, file);
        async { Err(unsupported()) }.boxed()
    }
    /// The changed files of `project`'s pull request `pr` (#2061 M5e5).
    fn list_pr_changes<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        pr: u64,
    ) -> BoxFuture<'a, Result<PrChangeListing, ApiError>> {
        let _ = (daemon, project, pr);
        async { Err(unsupported()) }.boxed()
    }
    /// One file's diff in `project`'s pull request, read for `location`'s branch, with the head
    /// it was read at (#2061 M5e6b).
    fn pr_file_diff<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        file: &'a PrFileRequest,
    ) -> BoxFuture<'a, Result<(FileDiff, PrHead), ApiError>> {
        let _ = (daemon, project, location, file);
        async { Err(unsupported()) }.boxed()
    }
    /// The review comments of `location` and whether a send is in progress (#2061 M5e2).
    fn get_review<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
    ) -> BoxFuture<'a, Result<ReviewEntry, ApiError>> {
        let _ = (daemon, project, location);
        async { Err(unsupported()) }.boxed()
    }
    /// Apply `edit` to `location`'s review comments; the entry read after it (#2061 M5e2).
    fn edit_review<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        edit: &'a ReviewEdit,
    ) -> BoxFuture<'a, Result<ReviewEntry, ApiError>> {
        let _ = (daemon, project, location, edit);
        async { Err(unsupported()) }.boxed()
    }
    /// Mark `path` of `location`'s working tree, or of pull request `pr`, reviewed on its change
    /// now, or unmark it; the entry read after it (#2061 M5e3, M5e5).
    fn set_reviewed<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        file: ReviewedFile<'a>,
    ) -> BoxFuture<'a, Result<ReviewEntry, ApiError>> {
        let _ = (daemon, project, location, file);
        async { Err(unsupported()) }.boxed()
    }
    /// Type `location`'s drafts, of the working tree or of pull request `pr`, into its session;
    /// the entry read after (#2061 M5e3, M5e6b).
    fn send_review<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        pr: Option<u64>,
    ) -> BoxFuture<'a, Result<ReviewEntry, ApiError>> {
        let _ = (daemon, project, location, pr);
        async { Err(unsupported()) }.boxed()
    }
    /// Create a worktree of `project` on `branch`; the new location's id (#2061 M4a).
    fn create_worktree<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        branch: &'a str,
        from: &'a BranchSource,
    ) -> BoxFuture<'a, Result<String, ApiError>> {
        let _ = (daemon, project, branch, from);
        async { Err(unsupported()) }.boxed()
    }
    /// Delete the worktree at `location` of `project` with its branch, stopping its sessions
    /// (#2778 M2: a start that failed deletes what it made).
    fn remove_worktree<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = (daemon, project, location);
        async { Err(unsupported()) }.boxed()
    }
    /// `project`'s setup command, after replacing it when `change` is given: `Some(None)` clears
    /// it (#2061 M6a2).
    fn project_setup<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        change: Option<Option<&'a str>>,
    ) -> BoxFuture<'a, Result<Option<String>, ApiError>> {
        let _ = (daemon, project, change);
        async { Err(unsupported()) }.boxed()
    }
    /// Run `project`'s setup command at `location`, or end the run there when `stop` (#2061
    /// M6a2).
    fn drive_setup<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        stop: bool,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        let _ = (daemon, project, location, stop);
        async { Err(unsupported()) }.boxed()
    }
    /// Follow `location`'s latest setup run; its later changes and output go to `sink` until the
    /// handle drops (#2061 M6a2).
    fn open_setup<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        sink: mpsc::Sender<ServerMessage>,
    ) -> BoxFuture<'a, Result<OpenedSetup, ApiError>> {
        let _ = (daemon, project, location, sink);
        async { Err(unsupported()) }.boxed()
    }
}

/// The answer to `list_issues`: the issues, GitHub's count, and whether every open issue is held.
pub type IssueListing = (Vec<GithubIssue>, u64, bool);

/// The answer to `list_tickets`: the tickets, how many are held, and whether every open ticket is.
pub type TicketListing = (Vec<JiraTicket>, u64, bool);

/// The answer to the review requests: the comments, whether a send is in progress, the marks.
pub type ReviewEntry = (Vec<ReviewComment>, bool, Vec<ReviewMark>);

/// The answer to `list_pr_changes`: the files, every file's count, and those left out (#2061 M5e5).
pub type PrChangeListing = (Vec<ChangedFile>, u32, u32);

/// The file a `set_reviewed` marks or unmarks (#2061 M5e3, M5e5).
#[derive(Debug, Clone, Copy)]
pub struct ReviewedFile<'a> {
    /// The file, relative to the location.
    pub path: &'a str,
    /// Mark (`true`) or unmark.
    pub reviewed: bool,
    /// The pull request whose file it is; `None` for the working tree.
    pub pr: Option<u64>,
}

/// What a review request changes before the entry is read back (#2061 M5e2, M5e3).
#[derive(Clone, Copy)]
enum ReviewAction<'a> {
    /// Nothing: a plain read.
    Read,
    /// One edit of the comments.
    Edit(&'a ReviewEdit),
    /// Mark or unmark a file of the working tree or a pull request on its change now.
    SetReviewed(ReviewedFile<'a>),
    /// Type the drafts of the working tree, or of a pull request, into the session.
    Send(Option<u64>),
}

/// The answer to `review_status`: the rows, and whether pull requests and issues were read.
pub type ReviewListing = (Vec<LocationReview>, bool, bool);

/// The answer to `list_changes`: the header and the rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeListing {
    /// The checked-out branch; `None` when detached.
    pub branch: Option<String>,
    /// What the files are compared with.
    pub base: ChangeBase,
    /// Commits ahead of the base's branch.
    pub ahead: Option<u32>,
    /// Commits behind the base's branch.
    pub behind: Option<u32>,
    /// The changed files.
    pub files: Vec<ChangedFile>,
    /// Every changed file.
    pub total: u32,
    /// `total` minus the rows sent.
    pub omitted: u32,
}

/// What `file_diff` asks about one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiffRequest {
    /// The file's path, relative to the location.
    pub path: String,
    /// The old path of a rename.
    pub from: Option<String>,
    /// Send a diff over the size limits too.
    pub force_large: bool,
}

/// What `pr_file_diff` asks about one file of a pull request (#2061 M5e6b).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrFileRequest {
    /// The pull request's number.
    pub pr: u64,
    /// The file's path, relative to the repository.
    pub path: String,
    /// Send a diff over the size limits too.
    pub force_large: bool,
}

/// How long a daemon has for a GitHub or Jira read; it is awaited on the socket loop, as a create is.
const GITHUB_DEADLINE: std::time::Duration = std::time::Duration::from_secs(30);
/// How long a daemon has to say what is unsaved on it (#2915 research R9).
const UNSAVED_DEADLINE: std::time::Duration = std::time::Duration::from_secs(8);
/// How long a worker's daemon has to say whether it holds (#2996); it only looks at its sessions.
const HOLD_DEADLINE: std::time::Duration = std::time::Duration::from_secs(5);
/// How long a state-area request may take: a first start creates a repository and a session.
const COORDINATOR_AREA_DEADLINE: std::time::Duration = std::time::Duration::from_secs(60);

/// How long a session's start is followed before it is answered `starting`: well inside the 20 s a
/// daemon waits for the answer to a coordinator's call.
const START_WAIT: std::time::Duration = std::time::Duration::from_secs(10);
/// How often its state is read meanwhile.
const START_POLL: std::time::Duration = std::time::Duration::from_millis(200);

/// How long a review read waits, in all, on GitHub for its pull request marks' currency (#2061
/// M5e5): past it the marks not yet read have no `current`, and the comments still answer.
const PR_MARKS_DEADLINE: std::time::Duration = std::time::Duration::from_secs(10);

/// How [`InProcess::hold_location`] treats the task book and an order with nothing to hand over.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hold {
    /// A session starts: the task is booked, unless the project has nothing to hand over.
    Begin,
    /// A restarted daemon is handed a task its row already lists: the book is left alone.
    Restore,
    /// The project's settings changed under a running task (#2614): the book is left alone and the
    /// order is sent even with nothing to hand over, so the task stops serving what the project no
    /// longer maps.
    Change,
}

/// What [`InProcess::rehold_locations`] sent: the project paths ordered, and the conversations
/// that keep the orders' tasks alive until they are dropped.
#[derive(Default)]
pub(crate) struct Reheld {
    pub(crate) ordered: Vec<String>,
    open: Vec<Conversation>,
}

/// A project as an order names it: its identity and the path on its daemon.
struct Placed<'a> {
    identity: &'a ProjectIdentity,
    path: &'a std::path::Path,
}

impl<'a> Placed<'a> {
    fn of(found: &'a ProjectSnapshot) -> Self {
        Self {
            identity: &found.identity,
            path: &found.path,
        }
    }
}

/// How long a worktree order cut by a link loss waits for its daemon to come back as a new
/// process before the cut is the answer (#2126 M9, FR-023).
const RESTART_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// The correlation id of the one operation a conversation sends.
const REQ: u64 = 1;

/// A provider's id on the wire: its variant name, snake_case (`claude_code`).
pub fn provider_id(cli: AiCli) -> String {
    snake(&format!("{cli:?}"))
}

/// A daemon refusal kind, snake_case (`not_found`), as `error.reason` carries it.
fn refusal_reason(kind: ErrorKind) -> String {
    snake(&format!("{kind:?}"))
}

/// A refused prompt's reason (BUG-2216): the daemon's own name for why (`detail`), so the client
/// can say it, else the refusal's kind.
fn prompt_refusal(kind: ErrorKind, detail: Option<String>) -> String {
    match detail.as_deref() {
        Some("not_running") => "session_not_running".into(),
        Some("not_started") => "session_not_started".into(),
        Some("start_blocked") => "start_blocked".into(),
        Some("turn_in_progress") => "turn_in_progress".into(),
        Some("blank") => "blank_prompt".into(),
        Some("app_handled") => "app_handled".into(),
        Some("needs_terminal") => "needs_terminal".into(),
        _ => refusal_reason(kind),
    }
}

/// A refused queue change's reason (#3001): the daemon's own name for why (`detail`), which a
/// daemon before protocol 134 does not send.
fn queue_refusal(kind: ErrorKind, detail: Option<String>) -> String {
    match detail.as_deref() {
        Some("gone") => "queue_gone".into(),
        Some("pictures_changed") => "queue_pictures_changed".into(),
        _ => prompt_refusal(kind, detail),
    }
}

/// How long a change of the queue may take: a take's answer carries the message's pictures.
fn queue_deadline(change: &QueueChange) -> std::time::Duration {
    match change {
        QueueChange::Take(_) => CREATE_DEADLINE,
        QueueChange::Edit { .. } | QueueChange::Remove(_) | QueueChange::Release => LIST_DEADLINE,
    }
}

/// `error` of a request that was sent: without the daemon's own reason the link ended before the
/// answer, so what became of the request is not known. It must not read as a refusal (FR-019).
fn unanswered(error: ApiError) -> ApiError {
    match (error.code, &error.reason) {
        (ErrorCode::Refused, None) => ApiError {
            code: ErrorCode::DaemonUnreachable,
            ..error
        },
        _ => error,
    }
}

/// One change of a session's waiting messages (#3001).
#[derive(Clone, PartialEq, Eq)]
pub enum QueueChange {
    /// Replace a message's text and keep the pictures at the indexes `keep`, unless it has not
    /// `pictures` of them any more.
    Edit {
        /// The message.
        entry: u64,
        /// Its new text.
        text: String,
        /// The pictures that stay.
        keep: Vec<u32>,
        /// How many it had when the edit began.
        pictures: u32,
    },
    /// Remove a message.
    Remove(u64),
    /// Take a message back into the prompt.
    Take(u64),
    /// Send the messages of a queue on hold.
    Release,
}

fn snake(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// Run a setup store call off the runtime (the store blocks); a failure is the orchestrator's own.
async fn kept_setup<T: Send + 'static>(
    call: impl FnOnce() -> Result<T, micold_core::fleet::store::StoreError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(call)
        .await
        .map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?
        .map_err(|e| {
            ApiError::new(
                ErrorCode::Internal,
                format!("the setup command store failed: {e}"),
            )
        })
}

/// The summary of session `session` in `catalog`, with its project.
fn find_session<'c>(
    catalog: &'c CatalogSnapshot,
    session: &str,
) -> Option<(&'c ProjectSnapshot, &'c SessionSummary)> {
    catalog.projects.iter().find_map(|p| {
        p.sessions
            .iter()
            .find(|s| s.id.to_string() == session)
            .map(|s| (p, s))
    })
}

fn no_session(session: &str) -> ApiError {
    ApiError::new(ErrorCode::NotFound, format!("no session {session}"))
}

/// [`find_session`], refusing a terminal session `not_structured`.
fn structured_session<'c>(
    catalog: &'c CatalogSnapshot,
    session: &str,
) -> Result<(&'c ProjectSnapshot, &'c SessionSummary), ApiError> {
    let found = find_session(catalog, session).ok_or_else(|| no_session(session))?;
    if found.1.kind.is_terminal() {
        return Err(ApiError::refused(
            "not_structured",
            "a terminal session takes no prompt or permission answer; open_terminal streams its input",
        ));
    }
    Ok(found)
}

/// Whether a process hosts the session, or is being started for it: its CLI already has its
/// environment, the location's token included.
fn summary_is_hosted(lifecycle: &WireLifecycle) -> bool {
    matches!(
        lifecycle,
        WireLifecycle::Running | WireLifecycle::Starting | WireLifecycle::Restarting { .. }
    )
}

/// One project's setup lock (#2061 M6a2b).
type SetupLock = Arc<tokio::sync::Mutex<()>>;

/// A session's shared input serial, held while a relay of it is open.
type InputLane = std::sync::Weak<std::sync::Mutex<u64>>;

/// The directory of this orchestrator's own links.
pub struct InProcess {
    shared: Arc<Shared>,
    /// The last list, so a daemon that goes offline keeps its rows, marked unreachable (FR-014a).
    last: Mutex<Snapshot>,
    /// Each session's input serial while a relay of it is open (Edge *Concurrency*).
    serials: Mutex<std::collections::HashMap<(String, SessionId, u64), InputLane>>,
    /// The GitHub token store (#2126).
    tokens: Option<Arc<crate::trackers::tokens::TokenService>>,
    /// The GitHub API the reads go to (#2126, FR-018).
    github_api: String,
    /// Where the orchestrator reads a project's Jira tickets with its token (#2341).
    jira: crate::trackers::jira_api::JiraReader,
    /// Each project's setup command, by daemon and project id (#2061 M6a2), when there is no
    /// store to keep it in (`tokens` is `None`): the daemon holds it in memory only, so it is sent
    /// again before a run or a worktree's creation.
    setup_commands: Mutex<std::collections::HashMap<(String, String), String>>,
    /// One lock per daemon and project, held while its setup command is changed, sent to the
    /// daemon or forgotten with the project, so those never interleave.
    setup_locks: Mutex<std::collections::HashMap<(String, String), SetupLock>>,
    /// One watch per online daemon, the feed's source of rows (BUG-2213).
    watches: super::watch::Watches,
    /// Where a structured session the orchestrator started is recorded as a unit (#2450); `None`
    /// without a store, which records nothing.
    units: Option<Arc<dyn micold_core::fleet::store::UnitStore>>,
    /// Who the audit log says a token was handed over for (#2816, FR-016).
    actor: String,
    /// The project a start is for, whose token and author its orders carry (#2816, research R5).
    working_for: Option<String>,
}

impl InProcess {
    /// The directory over `shared`.
    pub fn new(shared: Arc<Shared>) -> Self {
        Self {
            watches: super::watch::Watches::new(Arc::clone(&shared)),
            shared,
            last: Mutex::default(),
            serials: Mutex::default(),
            tokens: None,
            github_api: micold_daemon::trackers::github_http::base_url(),
            jira: crate::trackers::jira_api::JiraReader::default(),
            setup_commands: Mutex::default(),
            setup_locks: Mutex::default(),
            units: None,
            actor: "orchestrator".to_owned(),
            working_for: None,
        }
    }

    /// This directory, for a start on project `identity`: no unit says so before it is recorded.
    pub fn working_for(mut self, identity: String) -> Self {
        self.working_for = Some(identity);
        self
    }

    /// This directory, handing tokens over for `actor`: a start a coordinator asked for.
    pub fn acting_as(mut self, actor: String) -> Self {
        self.actor = actor;
        self
    }

    /// This directory, recording a started structured session in `units` (#2450).
    pub fn with_units(
        mut self,
        units: Option<Arc<dyn micold_core::fleet::store::UnitStore>>,
    ) -> Self {
        self.units = units;
        self
    }

    /// Keep a watch on every daemon that runs a live unit, with or without a subscribed client: the
    /// unit ladder reads the daemon's session summaries through the watches, so without this an
    /// unattended orchestrator would never see a unit crash or give up (#2286 M9). Runs until
    /// dropped; the store is read every [`UNIT_WATCH_EVERY`].
    pub async fn keep_units_watched(self: Arc<Self>) {
        let Some(units) = self.units.clone() else {
            return;
        };
        loop {
            let store = Arc::clone(&units);
            let daemons = tokio::task::spawn_blocking(move || {
                store
                    .units()
                    .map(|rows| watched_daemons(&rows))
                    .unwrap_or_default()
            })
            .await
            .unwrap_or_default();
            for daemon in daemons {
                if let Ok(daemon) = WireDaemonId::new(daemon) {
                    self.watches.ensure(&daemon);
                    self.read_held(&daemon).await;
                }
            }
            tokio::time::sleep(UNIT_WATCH_EVERY).await;
        }
    }

    /// The unit ladder reads again what `daemon`'s watch holds: a stuck session pushes no frame, so
    /// its silence is only seen on this clock (#2286 M9).
    async fn read_held(&self, daemon: &WireDaemonId) {
        let held = self.watches.held_summaries(daemon);
        if held.is_empty() {
            return;
        }
        let (shared, name) = (Arc::clone(&self.shared), daemon.to_string());
        let acted = tokio::task::spawn_blocking(move || {
            held.iter()
                .map(|summary| (summary.id, shared.observe_unit(&name, summary)))
                .collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();
        for (session, action) in acted {
            super::watch::act_on(&self.shared, daemon.as_str(), session, &action);
        }
    }

    /// Record the unit of a session the daemon accepted (#2450, FR-003). Nothing is recorded when
    /// the worktree already has a live unit (the session is that unit's). The session exists, so a
    /// store failure or a lost race on the live-unit index is logged, never returned.
    async fn record_unit(&self, daemon: &str, project: &str, dir: &str, session: &str) {
        let Some(units) = self.units.clone() else {
            return;
        };
        let worktree = if dir.is_empty() { "." } else { dir }.to_owned();
        let (project, daemon, session) =
            (project.to_owned(), daemon.to_owned(), session.to_owned());
        let tokens = self.tokens.clone();
        let recorded = tokio::task::spawn_blocking(move || {
            // A unit started on a coordinator's dedicated daemon is that coordinator's (#2460 R8).
            let owner = tokens.and_then(|tokens| {
                tokens
                    .coordinator_runtime
                    .dedicated_on(&daemon)
                    .unwrap_or_else(|error| {
                        tracing::warn!(%error, "the owner of a unit's daemon was not read");
                        None
                    })
            });
            let mut new = micold_core::coordination::unit::NewUnit::new(
                project.as_str(),
                worktree.as_str(),
                daemon,
            )?
            // The unit ladder matches a daemon's session summary to its unit by this id (#2286 M9).
            .with_session(session);
            if let Some(owner) = owner {
                new = new.for_coordinator(micold_core::coordination::unit::CoordinatorId::new(
                    owner.coordinator,
                ));
            }
            if units.live_unit(&project, &worktree)?.is_some() {
                return Ok(());
            }
            units.start_unit(new).map(|_| ())
        })
        .await;
        match recorded {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                tracing::warn!(%error, "the unit of a started session was not recorded")
            }
            Err(error) => tracing::warn!(%error, "recording a unit panicked"),
        }
    }

    /// This directory, serving the GitHub token store `tokens` (#2126).
    pub fn with_tokens(
        mut self,
        tokens: Option<Arc<crate::trackers::tokens::TokenService>>,
    ) -> Self {
        self.tokens = tokens;
        self
    }

    /// This directory, reading GitHub at `base` (#2126, FR-018).
    pub fn with_github_api(mut self, base: String) -> Self {
        self.github_api = base;
        self
    }

    /// This directory, reading a project's Jira tickets through `jira` (#2341).
    pub fn with_jira(mut self, jira: crate::trackers::jira_api::JiraReader) -> Self {
        self.jira = jira;
        self
    }

    /// Whether `daemon` announced `task-token/1`: it holds a token per task and clones by order
    /// (#2126 M5b). One that did not gets no token and no clone order (FR-025).
    fn takes_task_tokens(&self, daemon: &str) -> bool {
        self.announced(
            daemon,
            micold_core::coordination::work_order::CAP_TASK_TOKEN,
        )
    }

    /// Whether this orchestrator hands `daemon` its tokens per task (#2126 M6, FR-013): it has the
    /// token store and the daemon takes work orders and holds task tokens. Only then is the
    /// daemon's own token retired and migrated.
    fn hands_tokens_to(&self, daemon: &str) -> bool {
        self.tokens.is_some() && self.takes_work_orders(daemon) && self.takes_task_tokens(daemon)
    }

    /// Whether `daemon` announced `work-order/1` (#2126 M5a, FR-025).
    fn takes_work_orders(&self, daemon: &str) -> bool {
        self.announced(daemon, CAP_WORK_ORDER)
    }

    /// Whether `daemon` announced `capability` on its link.
    fn announced(&self, daemon: &str, capability: &str) -> bool {
        self.shared
            .registry()
            .list()
            .into_iter()
            .find(|r| r.id.to_string() == daemon)
            .is_some_and(|r| r.capabilities.iter().any(|c| c == capability))
    }

    /// Whether `daemon` is older than the first prompt on `SessionCreate` (protocol 102): it would
    /// read the frame without that trailing field and type nothing, so a prompt is refused for it
    /// rather than dropped (#2061 M6c3).
    fn predates_first_prompt(&self, daemon: &str) -> bool {
        self.predates(daemon, FIRST_PROMPT_PROTOCOL_VERSION)
    }

    /// `picks` as `daemon` takes them: one that did not announce `session-picks/1` gets none, and its
    /// session starts on the CLI's defaults (#2811 FR-003a).
    fn sendable(&self, daemon: &str, picks: SessionPicks) -> SessionPicks {
        if picks.is_default() || self.announced(daemon, CAP_SESSION_PICKS) {
            return picks;
        }
        tracing::info!(
            "the daemon is too old to take a session's model and effort; it starts on the defaults"
        );
        SessionPicks::default()
    }

    /// Whether `daemon` announced a protocol version before `version`.
    fn predates(&self, daemon: &str, version: u32) -> bool {
        self.shared
            .registry()
            .list()
            .into_iter()
            .find(|r| r.id.to_string() == daemon)
            .is_some_and(|r| r.protocol_version < version)
    }

    /// `order` as `daemon` may read it: the project's tracker only for a daemon that announced
    /// `issue-tracker/1` (#2341, contracts/work-order.md); any other keeps its own switches.
    fn for_daemon(&self, daemon: &str, order: WorkOrder) -> WorkOrder {
        if self.announced(
            daemon,
            micold_core::coordination::work_order::CAP_ISSUE_TRACKER,
        ) {
            order
        } else {
            order.without_tracker()
        }
    }

    /// The work order for `request` on the project `identity` (#2126 M5a, FR-007): built from
    /// the registry with the token the project uses; with no token store (a JSON-registry
    /// orchestrator) from the identity alone, with no token.
    async fn work_order(
        &self,
        daemon: &str,
        identity: &ProjectIdentity,
        request: OrderRequest,
    ) -> Result<WorkOrder, ApiError> {
        let order = self.build_order(daemon, identity, request).await?;
        Ok(self.for_daemon(daemon, order))
    }

    async fn build_order(
        &self,
        daemon: &str,
        identity: &ProjectIdentity,
        request: OrderRequest,
    ) -> Result<WorkOrder, ApiError> {
        let internal =
            |e: &dyn std::fmt::Display| ApiError::new(ErrorCode::Internal, e.to_string());
        let refused = |r: micold_core::coordination::work_order::OrderRefusal| {
            ApiError::refused(r.code(), r.to_string())
        };
        let identity = identity.clone();
        let Some(tokens) = self.tokens.clone() else {
            return build_work_order(
                &ProjectEntry::new(identity),
                &ProjectTokenChoice::None,
                request,
            )
            .map(|built| built.order)
            .map_err(refused);
        };
        // #2126 M5b (FR-008, FR-011): a daemon that takes task tokens gets the project's token in
        // the order, for the worktree's git (its submodules too); an older one gets none and its
        // own credentials apply until M6 retires them.
        if self.takes_task_tokens(daemon) {
            // The capability gap is refused before any token is handed over (as for a location).
            self.require_relay(daemon, identity.as_str()).await?;
            let task = request.task_id.clone();
            let actor = self.actor.clone();
            let access = self.working_for.clone();
            let handed = tokio::task::spawn_blocking(move || {
                let access = access.as_deref().unwrap_or(identity.as_str());
                tokens.work_order_handed(&actor, &identity, access, request)
            })
            .await
            .map_err(|e| internal(&e))?
            .map_err(|e| internal(&e))?
            .map_err(refused)?;
            if let Some((id, name)) = &handed.token {
                self.shared
                    .handovers()
                    .record(daemon, task.clone(), id.as_str(), name);
            }
            let order = self.with_upstreams(daemon, handed.order).await?;
            self.note_upstreams(daemon, task, &order);
            return Ok(order);
        }
        let task = request.task_id.clone();
        let order = tokio::task::spawn_blocking(move || tokens.work_order(&identity, request))
            .await
            .map_err(|e| internal(&e))?
            .map_err(|e| internal(&e))?
            .map(|built| built.order)
            .map_err(refused)?;
        let order = self.with_upstreams(daemon, order).await?;
        self.note_upstreams(daemon, task, &order);
        Ok(order)
    }

    /// Whether `daemon` relays upstream credentials (`mcp-relay/1`); one that does not, with
    /// credentials mapped to project `identity`, is refused `upstream_unsupported` rather than
    /// started without them (#2175 M16, FR-039).
    async fn require_relay(&self, daemon: &str, identity: &str) -> Result<bool, ApiError> {
        let Some(tokens) = self.tokens.clone() else {
            return Ok(false);
        };
        if self.announced(daemon, micold_core::coordination::work_order::CAP_MCP_RELAY) {
            return Ok(true);
        }
        let identity = identity.to_owned();
        let internal =
            |e: &dyn std::fmt::Display| ApiError::new(ErrorCode::Internal, e.to_string());
        let mapped = tokio::task::spawn_blocking(move || tokens.upstreams.mapped_names(&identity))
            .await
            .map_err(|e| internal(&e))?
            .map_err(|e| internal(&e))?;
        if mapped.is_empty() {
            return Ok(false);
        }
        Err(ApiError::refused(
            "upstream_unsupported",
            format!(
                "per-project upstream credentials need a newer daemon: {daemon} \
                 does not relay them"
            ),
        ))
    }

    /// `order` with the upstream credentials mapped to its project (#2175 M16, FR-039), for a
    /// daemon that announced `mcp-relay/1` ([`Self::require_relay`]). The caller notes the
    /// hand-over ([`Self::note_upstreams`]) once the order is sent, so a change of a credential
    /// reaches the work (FR-042).
    async fn with_upstreams(&self, daemon: &str, order: WorkOrder) -> Result<WorkOrder, ApiError> {
        let Some(tokens) = self.tokens.clone() else {
            return Ok(order);
        };
        if !self.require_relay(daemon, &order.project_identity).await? {
            return Ok(order);
        }
        let internal =
            |e: &dyn std::fmt::Display| ApiError::new(ErrorCode::Internal, e.to_string());
        let identity = order.project_identity.clone();
        let grants = tokio::task::spawn_blocking(move || {
            tokens.upstreams.grants_for("orchestrator", &identity)
        })
        .await
        .map_err(|e| internal(&e))?
        .map_err(|e| internal(&e))?;
        Ok(order.with_upstreams(grants))
    }

    /// Note that `task` on `daemon` was handed the upstream credentials in `order`.
    fn note_upstreams(&self, daemon: &str, task: TaskId, order: &WorkOrder) {
        self.shared.handovers().record_upstreams(
            daemon,
            task,
            order
                .upstreams
                .iter()
                .map(|g| g.credential.name.as_str().to_owned()),
        );
    }

    /// The id of `daemon` when the registry lists it.
    fn known(&self, daemon: &str) -> Result<WireDaemonId, ApiError> {
        let unknown = || ApiError::new(ErrorCode::NotFound, format!("no daemon {daemon}"));
        let id = WireDaemonId::new(daemon).map_err(|_| unknown())?;
        let listed = self.shared.registry().list().iter().any(|r| r.id == id);
        if listed {
            Ok(id)
        } else {
            Err(unknown())
        }
    }

    /// The id of `daemon` when it is listed online.
    fn online(&self, daemon: &str) -> Result<WireDaemonId, ApiError> {
        let unknown = || ApiError::new(ErrorCode::NotFound, format!("no daemon {daemon}"));
        let id = WireDaemonId::new(daemon).map_err(|_| unknown())?;
        let health = self
            .shared
            .registry()
            .list()
            .into_iter()
            .find(|r| r.id == id)
            .map(|r| r.health)
            .ok_or_else(unknown)?;
        if health != Health::Online {
            return Err(missing(MissingReason::Offline));
        }
        Ok(id)
    }

    /// The input serial `session`'s open relays share; a first relay starts it at `expected`, the
    /// daemon's next, and a later one never moves it back. A restarted session (new `epoch`) gets
    /// a lane of its own, so its daemon-side serial starting over is not taken for lost input.
    fn input_serial(
        &self,
        daemon: &str,
        session: SessionId,
        epoch: u64,
        expected: u64,
    ) -> InputSerial {
        let mut serials = self
            .serials
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        serials.retain(|_, lane| lane.strong_count() > 0);
        let key = (daemon.to_owned(), session, epoch);
        if let Some(lane) = serials.get(&key).and_then(std::sync::Weak::upgrade) {
            let mut next = lane
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *next = (*next).max(expected);
            drop(next);
            return lane;
        }
        let lane = Arc::new(std::sync::Mutex::new(expected));
        serials.insert(key, Arc::downgrade(&lane));
        lane
    }

    /// A conversation with online `daemon` and the catalogue its `Welcome` carried.
    async fn welcome(&self, daemon: &str) -> Result<(Conversation, CatalogSnapshot), ApiError> {
        let id = self.online(daemon)?;
        let mut conversation = Conversation::open(&self.shared, &id).map_err(missing)?;
        let catalog = within(LIST_DEADLINE, conversation.welcome()).await?;
        Ok((conversation, catalog))
    }

    async fn providers(&self, daemon: &str) -> Result<Vec<String>, ApiError> {
        let (mut conversation, _) = self.welcome(daemon).await?;
        conversation
            .send(&ClientMsg::AiCliAvailabilityRequest {
                req: REQ,
                cwd: None,
            })
            .map_err(missing)?;
        let available = within(
            LIST_DEADLINE,
            answer(&mut conversation, |msg| match msg {
                DaemonMsg::AiCliAvailability {
                    req: REQ,
                    available,
                    ..
                } => Some(available),
                _ => None,
            }),
        )
        .await?;
        Ok(available.into_iter().map(provider_id).collect())
    }

    async fn create(
        &self,
        daemon: &str,
        project: &str,
        location: &str,
        kind: &NewSessionKind,
        options: CreateOptions<'_>,
    ) -> Result<String, ApiError> {
        let CreateOptions {
            structured,
            prompt,
            permission_mode,
            model,
            picks,
        } = options;
        if structured == Some(true) && *kind == NewSessionKind::Terminal {
            return Err(ApiError::refused(
                "not_structured",
                micold_core::sessions::session::KindRefusal::PlainShell.to_string(),
            ));
        }
        // #1957 FR-007a: a provisioned daemon the orchestrator refused for its version gets no session.
        if let Some(service) = self.provisioning() {
            if let Some(why) = service.refuse_session(daemon).await {
                return Err(ApiError::refused("version_mismatch", why));
            }
        }
        let provider = match kind {
            NewSessionKind::Terminal => AiCli::default(),
            NewSessionKind::Provider(name) => AiCli::ALL
                .into_iter()
                .find(|cli| provider_id(*cli) == *name)
                .ok_or_else(|| {
                    ApiError::refused("unknown_provider", format!("no provider {name}"))
                })?,
        };
        // #2225 FR-001, FR-003, FR-005: the core resolves the kind; omitted is structured for
        // Claude Code.
        let resolved = match kind {
            NewSessionKind::Terminal => Ok(micold_core::sessions::session::SessionKind::Terminal),
            NewSessionKind::Provider(_) => {
                micold_core::sessions::session::resolve_new_kind(Some(provider), structured)
            }
        };
        // A refused explicit `true` still counts as asking for structured below, so a mode on it
        // is refused with the mode sentence first (#2206 FR-007).
        let structured = resolved.as_ref().map_or(true, |k| {
            *k == micold_core::sessions::session::SessionKind::Structured
        });
        // #2206 FR-007: only a structured session has a permission mode; the sentence is 942
        // FR-018's.
        if permission_mode.is_some()
            && (!structured || *kind == NewSessionKind::Terminal || provider != AiCli::ClaudeCode)
        {
            return Err(ApiError::refused(
                "not_structured",
                ModeRefusal::NotStructured.to_string(),
            ));
        }
        // #1737 M2: a model is a structured Claude Code session's; a bad name is refused as
        // `set_model` refuses it.
        let model = match model.map(ModelName::parse).transpose() {
            Ok(name) => name.map_or(ModelChoice::Default, ModelChoice::Named),
            Err(e) => return Err(ApiError::refused("invalid_model", e.to_string())),
        };
        if !model.is_default()
            && (!structured || *kind == NewSessionKind::Terminal || provider != AiCli::ClaudeCode)
        {
            return Err(ApiError::refused(
                "not_structured",
                "a model can be chosen only for a structured Claude Code session",
            ));
        }
        resolved.map_err(|refusal| ApiError::refused("not_structured", refusal.to_string()))?;
        self.check_auto_capability(daemon, permission_mode)?;
        if !model.is_default() && self.predates(daemon, MODEL_AT_CREATE_PROTOCOL_VERSION) {
            return Err(ApiError::refused(
                "daemon_outdated",
                "this daemon is too old to start a session on a chosen model; update it, or pick the model after the session starts",
            ));
        }
        let picks = picks
            .filter(|_| {
                structured && *kind != NewSessionKind::Terminal && provider == AiCli::ClaudeCode
            })
            .map(|picks| self.sendable(daemon, picks.clone()));
        let (model, effort) = match picks {
            Some(picks) => (picks.model, picks.effort),
            None => (model, EffortChoice::Default),
        };
        let first_prompt = prompt
            .filter(|p| *kind != NewSessionKind::Terminal && !p.trim().is_empty())
            .map(str::to_owned);
        if first_prompt.is_some() && self.predates_first_prompt(daemon) {
            return Err(ApiError::refused(
                "daemon_outdated",
                "this daemon is too old to type a first prompt; update it, or create the session without one",
            ));
        }
        let (mut conversation, catalog) = self.welcome(daemon).await?;
        let (found, dir, _) = find_location(&catalog, project, location)?;
        // #2126 M6 (FR-008, FR-011): the session's git asks its location's task for the project's
        // token. Everything that can refuse the create is checked above, before the order (review
        // A F1); the daemon ends the task when its location has no session left, a failed create
        // included, and `EndTask` below only says so again (review A F2).
        let task = self
            .hold_location(
                &mut conversation,
                daemon,
                project,
                &Placed::of(found),
                dir,
                Hold::Begin,
            )
            .await?;
        let request = ClientMsg::SessionCreate {
            req: REQ,
            project: found.path.clone(),
            worktree_dir: dir.to_owned(),
            provider,
            // The web client's "New session" is an explicit request (FR-015): it adds a session
            // beside one already at the location instead of being refused as `occupied`.
            allow_additional_session: true,
            kind: if structured {
                micold_core::sessions::session::SessionKind::Structured
            } else {
                micold_core::sessions::session::SessionKind::Terminal
            },
            // #2206 FR-005: an explicit mode is kept; a structured Claude session that named none
            // starts in Auto when its daemon announces `permission-auto/1`, else in Default.
            permission_mode: permission_mode.map(Into::into).unwrap_or_else(|| {
                if structured
                    && provider == AiCli::ClaudeCode
                    && self.announced(daemon, CAP_PERMISSION_AUTO)
                {
                    micold_core::sessions::session::PermissionMode::Auto
                } else {
                    micold_core::sessions::session::PermissionMode::default()
                }
            }),
            // A plain terminal runs a shell, not the CLI the prompt is for (#2061 M6c3).
            first_prompt,
            model,
            effort,
        };
        let created = Self::operation(&mut conversation, &request, CREATE_DEADLINE).await;
        let Ok(OperationResult::SessionCreated { session: created }) = created else {
            if let Some(task) = task {
                self.end_task(&mut conversation, daemon, task.clone());
                if !found
                    .sessions
                    .iter()
                    .any(|s| s.worktree_dir.as_deref().unwrap_or("") == dir)
                {
                    self.forget_vacant(daemon, &task);
                }
            }
            return Err(created
                .err()
                .unwrap_or_else(|| ApiError::new(ErrorCode::Internal, "no session created")));
        };
        if *kind == NewSessionKind::Terminal {
            // Research R3: no message creates a shell-primary session, so the provider's CLI the
            // create started is killed and a login shell opened in its place.
            let instance = ShellInstanceId(1);
            for msg in [
                ClientMsg::SessionKill { session: created },
                ClientMsg::SessionOpenShell {
                    session: created,
                    instance,
                },
            ] {
                conversation.send(&msg).map_err(missing)?;
            }
            within(
                LIST_DEADLINE,
                answer(&mut conversation, |msg| match msg {
                    DaemonMsg::CatalogChanged { catalog } => {
                        find_session(&catalog, &created.to_string())
                            .filter(|(_, s)| s.live_shells.contains(&instance))
                            .map(|_| Ok(()))
                    }
                    DaemonMsg::ShellOpenFailed {
                        session, reason, ..
                    } if session == created => Some(Err(ApiError::refused(
                        "shell_open_failed",
                        format!("{reason:?}"),
                    ))),
                    _ => None,
                }),
            )
            .await??;
        }
        if structured && *kind != NewSessionKind::Terminal {
            self.record_unit(daemon, found.identity.as_str(), dir, &created.to_string())
                .await;
        }
        Ok(created.to_string())
    }

    async fn end(&self, daemon: &str, session: &str) -> Result<(), ApiError> {
        let Ok(uuid) = uuid::Uuid::parse_str(session) else {
            return Ok(());
        };
        let session = SessionId(uuid);
        let (mut conversation, catalog) = self.welcome(daemon).await?;
        for msg in [
            ClientMsg::SessionKill { session },
            ClientMsg::SessionDelete { req: REQ, session },
        ] {
            conversation.send(&msg).map_err(missing)?;
        }
        // #2126 M6 (FR-009): the daemon ends the location's task once the location has no session
        // left, by whatever route the last one goes (review A F2); `EndTask` after the delete says
        // so again and never ends a task a session still uses, so no catalogue snapshot is read.
        let location = find_session(&catalog, &session.to_string()).map(|(p, s)| {
            let dir = s.worktree_dir.as_deref().unwrap_or("");
            // The location has no other session: the daemon ends its task, so the book and the
            // hand-over note let it go (FR-009, FR-023).
            let vacant = !p
                .sessions
                .iter()
                .any(|o| o.id != s.id && o.worktree_dir.as_deref().unwrap_or("") == dir);
            (
                TaskId::for_location(&location_id(&project_id(p), Some(dir))),
                vacant,
            )
        });
        let ended = within(
            LIST_DEADLINE,
            answer(&mut conversation, |msg| match msg {
                DaemonMsg::OperationOk { req: REQ, .. }
                | DaemonMsg::OperationError {
                    req: REQ,
                    kind: ErrorKind::NotFound,
                    ..
                } => Some(Ok(())),
                DaemonMsg::OperationError {
                    req: REQ,
                    kind,
                    message,
                    ..
                } => Some(Err(ApiError::refused(refusal_reason(kind), message))),
                _ => None,
            }),
        )
        .await?;
        if let Some((task, vacant)) =
            location.filter(|_| ended.is_ok() && self.takes_task_tokens(daemon))
        {
            self.end_task(&mut conversation, daemon, task.clone());
            if vacant {
                self.forget_vacant(daemon, &task);
            }
        }
        ended
    }

    /// Hand project `found`'s token to the sessions of its location `dir` (#2126 M6, FR-008): a
    /// daemon that takes task tokens holds it for the location's task, the same for every session
    /// there; the hand-over is noted so a change of the token reaches it (FR-010). `None` for an
    /// older daemon, an orchestrator with no token store or a project with neither a token nor an
    /// upstream credential mapped and no git author (review A F4). An order without a token, or with
    /// nothing at all, is held without pointing git at its socket (review A F1, M17), so the
    /// session's git keeps the user's own credentials.
    /// `hold` says what the task book and an empty order do ([`Hold`]).
    async fn hold_location(
        &self,
        conversation: &mut Conversation,
        daemon: &str,
        project: &str,
        found: &Placed<'_>,
        dir: &str,
        hold: Hold,
    ) -> Result<Option<TaskId>, ApiError> {
        let track = hold == Hold::Begin;
        let Some(tokens) = self
            .tokens
            .clone()
            .filter(|_| self.takes_task_tokens(daemon))
        else {
            return Ok(None);
        };
        // The capability gap is refused before any token is handed over (review A F5).
        self.require_relay(daemon, found.identity.as_str()).await?;
        // Held from reading the token to noting the hand-over: a replacement waits for this order,
        // so its update lands after the old value, and finds the note (#2780).
        let _no_change = self.shared.token_changes.read().await;
        let task = TaskId::for_location(&location_id(project, Some(dir)));
        let (identity, asked, dir_name) = (found.identity.clone(), task.clone(), dir.to_owned());
        let actor = self.actor.clone();
        let (on, given) = (daemon.to_owned(), self.working_for.clone());
        let location = location_id(project, Some(dir));
        let handed = tokio::task::spawn_blocking(move || {
            let access = match given {
                Some(access) => access,
                None => project_of_location(&tokens, &on, &identity, &location, &dir_name)
                    .map_err(|e| crate::trackers::tokens::TokenFailure::Store(e.to_string()))?,
            };
            tokens.location_order(&actor, &identity, &access, asked, &dir_name)
        })
        .await
        .map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?
        .map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?
        .map_err(|refusal| ApiError::refused(refusal.code(), refusal.to_string()))?;
        // #2175 M17: the session's location task also carries the project's upstream credentials,
        // so a session started from the client gets its relay entries (FR-039, FR-040); until now
        // only a worktree order did, and no session ran in one.
        let order = self.with_upstreams(daemon, handed.order).await?;
        let order = self.for_daemon(daemon, order);
        // An order that carries only the project's git author, or its tracker, books a task: the
        // sessions commit as it (#2248) and follow its tracker (#2341).
        let empty = hold != Hold::Change
            && handed.token.is_none()
            && order.upstreams.is_empty()
            && order.git_identity.is_none()
            && order.tracker.is_none();
        let upstreamed = order.clone();
        let order = ClientMsg::WorkOrder {
            req: REQ,
            project: found.path.to_path_buf(),
            order: Box::new(order),
        };
        // One that carries nothing is sent all the same, or the daemon would go on with the author
        // of an earlier order that the project no longer has (#2816). It hands over nothing, so no
        // task is booked and a daemon that refuses it refuses no session.
        if empty {
            if let Err(error) = Self::operation(conversation, &order, LIST_DEADLINE).await {
                tracing::warn!(daemon, project, ?error, "the empty order was not taken");
            }
            return Ok(None);
        }
        if track {
            self.shared
                .tasks()
                .begin(daemon, &task, project, found.identity, found.path, dir);
        }
        if let Err(e) = Self::operation(conversation, &order, LIST_DEADLINE).await {
            if track {
                self.shared.tasks().end(daemon, &task);
            }
            return Err(e);
        }
        if track {
            self.shared.tasks().running(daemon, &task);
        }
        // Noted once the daemon has the order, so a refused one leaves no hand-over behind.
        if let Some((id, name)) = &handed.token {
            self.shared
                .handovers()
                .record(daemon, task.clone(), id.as_str(), name);
        } else if hold == Hold::Change {
            // The project maps no token now: the daemon serves none, so a replacement of the old
            // one has nothing to reach.
            self.shared.handovers().forget_task(daemon, &task);
        }
        self.note_upstreams(daemon, task.clone(), &upstreamed);
        Ok(Some(task))
    }

    /// Tell `daemon` that `task` may be over (FR-009). A location's task ends on the daemon only
    /// when no session is left there, so its hand-over is kept: a session still there must hear of
    /// a change of the token (FR-010); the next hold of the location replaces the note. Any other
    /// task's hand-over is forgotten.
    fn end_task(&self, conversation: &mut Conversation, daemon: &str, task: TaskId) {
        let _ = conversation.send(&ClientMsg::EndTask {
            task_id: task.clone(),
        });
        if !task.is_location() {
            self.shared.handovers().forget_task(daemon, &task);
        }
    }

    /// A location's task ended on the daemon, its last session being gone: the book and the
    /// hand-over note let it go (#2126 M9; the note was kept past `EndTask` for a session still
    /// there).
    fn forget_vacant(&self, daemon: &str, task: &TaskId) {
        self.shared.tasks().end(daemon, task);
        self.shared.handovers().forget_task(daemon, task);
    }

    /// Research R7: a session's name is its location's display name, set with `WorktreeRename`;
    /// clearing it names the location by its directory again, which is no override. A session at
    /// the project root has no location of its own and is refused `not_renamable`.
    async fn rename(
        &self,
        daemon: &str,
        session: &str,
        name: Option<&str>,
    ) -> Result<(), ApiError> {
        let (mut conversation, catalog) = self.welcome(daemon).await?;
        let (project, summary) = find_session(&catalog, session)
            .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("no session {session}")))?;
        let Some(dir) = summary.worktree_dir.clone() else {
            return Err(ApiError::refused(
                "not_renamable",
                "a session at the project root has no location of its own to name",
            ));
        };
        let display_name = name
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map_or_else(|| dir.clone(), str::to_owned);
        let request = ClientMsg::WorktreeRename {
            req: REQ,
            project: project.path.clone(),
            dir_name: dir,
            display_name,
        };
        Self::operation(&mut conversation, &request, LIST_DEADLINE).await?;
        Ok(())
    }

    /// Restart a session with a configuration refresh (#2630, FR-007, research R3): its location's
    /// task gets its order again with what the project maps now (`Hold::Change` when the book lists
    /// the task, else `Hold::Begin`), unless a work order holds the worktree (FR-005: that order
    /// carries its upstreams); a refused or failed hold fails the request before anything is
    /// stopped. Then a live session is stopped and started again with `SessionRestart`, which binds
    /// afresh and resumes the conversation (FR-008).
    async fn restart(&self, daemon: &str, session: &str) -> Result<(), ApiError> {
        let (mut conversation, catalog) = self.welcome(daemon).await?;
        let (project, summary) =
            find_session(&catalog, session).ok_or_else(|| no_session(session))?;
        let dir = summary.worktree_dir.as_deref().unwrap_or("");
        let identity = project.identity.as_str();
        let tasks = self.shared.tasks();
        if !self.hold_if_workspace(daemon, project, summary).await?
            && tasks.work_order_at(daemon, identity, dir).is_none()
        {
            let id = project_id(project);
            let task = TaskId::for_location(&location_id(&id, Some(dir)));
            let booked = tasks
                .held_of(identity)
                .iter()
                .any(|r| r.daemon == daemon && r.task == task);
            let hold = if booked { Hold::Change } else { Hold::Begin };
            self.hold_location(
                &mut conversation,
                daemon,
                &id,
                &Placed::of(project),
                dir,
                hold,
            )
            .await?;
        }
        let id = summary.id;
        if summary_is_hosted(&summary.lifecycle) {
            conversation
                .send(&ClientMsg::SessionStop { session: id })
                .map_err(missing)?;
        }
        conversation
            .send(&ClientMsg::SessionRestart {
                session: id,
                allow_additional_session: true,
            })
            .map_err(missing)?;
        // `ok` promises the daemon read it.
        read_so_far(&mut conversation).await
    }

    /// [`LinkDirectory::start_session`]. The start is fire-and-forget on the wire, so the outcome
    /// is read from the daemon's catalogue, where a start in flight shows `Starting`.
    async fn start_again(&self, daemon: &str, session: &str) -> Result<&'static str, ApiError> {
        let (mut conversation, catalog) = self.welcome(daemon).await?;
        let (project, summary) =
            find_session(&catalog, session).ok_or_else(|| no_session(session))?;
        if summary_is_hosted(&summary.lifecycle) {
            return Ok(lifecycle_name(&summary.lifecycle));
        }
        self.hold_before_resume(&mut conversation, daemon, project, summary)
            .await?;
        conversation
            .send(&ClientMsg::SessionStart {
                session: summary.id,
                allow_additional_session: false,
            })
            .map_err(missing)?;
        read_so_far(&mut conversation).await?;
        let deadline = tokio::time::Instant::now() + START_WAIT;
        loop {
            let (_, catalog) = self.welcome(daemon).await?;
            let (_, now) = find_session(&catalog, session).ok_or_else(|| no_session(session))?;
            if now.lifecycle != WireLifecycle::Starting || tokio::time::Instant::now() >= deadline {
                return Ok(lifecycle_name(&now.lifecycle));
            }
            tokio::time::sleep(START_POLL).await;
        }
    }

    /// BUG-2222: the daemon holds a location's token in memory only, so after a restart the
    /// session `summary` of `project` would resume with no GitHub credential. Hand it over again,
    /// as a create does, before its CLI starts; a running session already has it.
    async fn hold_before_resume(
        &self,
        conversation: &mut Conversation,
        daemon: &str,
        project: &ProjectSnapshot,
        summary: &SessionSummary,
    ) -> Result<(), ApiError> {
        if summary_is_hosted(&summary.lifecycle) {
            return Ok(());
        }
        if self.hold_if_workspace(daemon, project, summary).await? {
            return Ok(());
        }
        let dir = summary.worktree_dir.as_deref().unwrap_or("");
        let (id, placed) = (project_id(project), Placed::of(project));
        self.hold_location(conversation, daemon, &id, &placed, dir, Hold::Begin)
            .await?;
        Ok(())
    }

    /// Hand `summary`'s session its access again when it is a unit's over several repositories
    /// (#2816); its root is no project's location. Whether it is one.
    async fn hold_if_workspace(
        &self,
        daemon: &str,
        project: &ProjectSnapshot,
        summary: &SessionSummary,
    ) -> Result<bool, ApiError> {
        if project.area.is_none() {
            return Ok(false);
        }
        let Some((units, rows)) = self.units_and_projects().await else {
            return Ok(false);
        };
        let session = summary.id.to_string();
        let unit = units.iter().find(|unit| {
            unit.daemon == daemon
                && unit.workspace.is_some()
                && unit.session_id.as_deref() == Some(&session)
        });
        let Some(unit) = unit.filter(|_| self.announced(daemon, CAP_WORKSPACE_ACCESS)) else {
            return Ok(false);
        };
        self.hold_workspace(unit, &rows).await?;
        Ok(true)
    }

    /// Stop a session's process; its record, conversation and worktree stay (#2814 FR-031).
    async fn stop(&self, daemon: &str, session: &str) -> Result<(), ApiError> {
        self.tell(daemon, session, false, |session| ClientMsg::SessionStop {
            session,
        })
        .await
    }

    /// Send the message `request` builds for session `session`, which the daemon does not answer,
    /// and wait until it read it. With `structured_only`, a terminal session is refused
    /// `not_structured` without asking.
    async fn tell(
        &self,
        daemon: &str,
        session: &str,
        structured_only: bool,
        request: impl FnOnce(SessionId) -> ClientMsg,
    ) -> Result<(), ApiError> {
        let (mut conversation, id) = self.session_on(daemon, session, structured_only).await?;
        conversation.send(&request(id)).map_err(missing)?;
        // Leaving drops the link: wait until the daemon has read it.
        conversation
            .send(&ClientMsg::Ping { nonce: 1 })
            .map_err(missing)?;
        within(
            LIST_DEADLINE,
            answer(&mut conversation, |m| {
                matches!(m, DaemonMsg::Pong { .. }).then_some(())
            }),
        )
        .await
    }

    /// Clear a session's "lost to OOM" marker on its daemon (#2383, FR-011). The daemon answers by
    /// pushing the catalog, so the request is fire-and-forget once the session is known.
    async fn dismiss_oom(&self, daemon: &str, session: &str) -> Result<(), ApiError> {
        let (mut conversation, catalog) = self.welcome(daemon).await?;
        let (_, summary) = find_session(&catalog, session)
            .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("no session {session}")))?;
        conversation
            .send(&ClientMsg::SessionDismissLostToOom {
                session: summary.id,
            })
            .map_err(missing)?;
        // Leaving drops the link: wait until the daemon has read the request.
        let _ = conversation.send(&ClientMsg::Ping { nonce: 1 });
        let _ = within(
            LIST_DEADLINE,
            answer(&mut conversation, |m| {
                matches!(m, DaemonMsg::Pong { .. }).then_some(())
            }),
        )
        .await;
        Ok(())
    }

    async fn terminal(
        &self,
        daemon: &str,
        session: &str,
        from: Option<TerminalPosition>,
        sink: mpsc::Sender<ServerMessage>,
    ) -> Result<OpenedTerminal, ApiError> {
        let (mut conversation, catalog) = self.welcome(daemon).await?;
        let (_, summary) = find_session(&catalog, session)
            .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("no session {session}")))?;
        if !summary.kind.is_terminal() {
            return Err(ApiError::refused(
                "not_a_terminal",
                "a structured session has no terminal",
            ));
        }
        let (id, serial) = (summary.id, summary.input_serial);
        let process = summary
            .live_shells
            .first()
            .map_or(SessionProcess::Primary, |i| SessionProcess::Shell(*i));
        conversation
            .send(&ClientMsg::TerminalLogOpen {
                session: id,
                process,
                from: from.map(|f| TerminalLogCursor {
                    epoch: f.epoch,
                    pos: f.pos,
                }),
            })
            .map_err(missing)?;
        let (epoch, start, opened) = within(
            LIST_DEADLINE,
            answer(&mut conversation, |msg| match msg {
                DaemonMsg::TerminalLogOpened {
                    session: s,
                    epoch,
                    start,
                    pos,
                } if s == id => Some(Ok((
                    epoch,
                    start,
                    ServerBody::TerminalOpened {
                        session: session.to_owned(),
                        epoch,
                        start,
                        pos,
                    },
                ))),
                DaemonMsg::SessionRequestRefused {
                    session: s, reason, ..
                } if s == id => Some(Err(ApiError::refused("session_ended", reason))),
                _ => None,
            }),
        )
        .await??;
        let handle = Relay {
            conversation,
            session: id,
            process,
            serial: self.input_serial(daemon, id, epoch, serial),
            sink,
            // Where the daemon's stream to the relay starts: `from`, or the oldest retained output.
            epoch: from.as_ref().map_or(epoch, |f| f.epoch),
            next: from.as_ref().map_or(start, |f| f.pos),
        }
        .spawn();
        Ok((opened, handle))
    }

    async fn transcript(
        &self,
        daemon: &str,
        project: &str,
        session: &str,
        raw: bool,
        sink: mpsc::Sender<ServerMessage>,
    ) -> Result<OpenedTranscript, ApiError> {
        let not_found = || ApiError::new(ErrorCode::NotFound, format!("no session {session}"));
        // The daemon replays its pending permission requests and its sessions' input before the
        // welcome; what is seen before the history is answered is kept, and later is the relay's.
        let mut seen = Vec::new();
        let id = self.online(daemon)?;
        let mut conversation = Conversation::open(&self.shared, &id).map_err(missing)?;
        let catalog = within(
            LIST_DEADLINE,
            conversation.welcome_keeping(|msg| seen.push(msg)),
        )
        .await?;
        let (found, summary) = find_session(&catalog, session)
            .filter(|(p, _)| project_id(p) == project)
            .ok_or_else(not_found)?;
        if summary.kind.is_terminal() {
            return Err(terminal());
        }
        let id = summary.id;
        conversation
            .send(&ClientMsg::ReadStructuredEvents {
                project: found.path.clone(),
                session: id,
                follow: true,
            })
            .map_err(missing)?;
        let history = within(
            LIST_DEADLINE,
            answer(&mut conversation, |msg| match msg {
                DaemonMsg::StructuredEvents {
                    session: s, events, ..
                } if s == id => Some(Ok(events)),
                msg @ (DaemonMsg::PermissionRequested { .. }
                | DaemonMsg::PermissionResolved { .. }
                | DaemonMsg::StructuredInput { .. }) => {
                    seen.push(msg);
                    None
                }
                DaemonMsg::StructuredEventsRefused { session: s, reason } if s == id => {
                    Some(Err(match reason {
                        StructuredReadRefusal::TerminalSession => terminal(),
                        StructuredReadRefusal::NotFound => not_found(),
                    }))
                }
                _ => None,
            }),
        )
        .await??;
        let mut cursor = transcript::Cursor::new(raw);
        let entries = cursor.next(&history).unwrap_or_default();
        // The session's own command list as the opening history gives it; the relay pushes a
        // later one (#2351 research R4).
        let mut commands = CommandTracker::default();
        let (commands_seq, commands_list) = commands.observe(&history).unzip();
        let mut models = ModelTracker::default();
        let model_state = models.observe(&history).unwrap_or_default();
        let mut prompts = transcript::Pending::default();
        for msg in &seen {
            prompts.apply(id, msg);
        }
        let input = seen
            .iter()
            .rev()
            .find_map(|msg| transcript::input_of(id, msg));
        let stream = transcript::next_stream();
        let handle = transcript::Relay {
            conversation,
            session: id,
            stream,
            cursor,
            commands,
            models,
            sink,
        }
        .spawn();
        let opened = ServerBody::TranscriptOpened {
            session: session.to_owned(),
            entries,
            prompts: prompts.into_prompts(),
            raw,
            commands: commands_list,
            commands_seq,
            models: model_state.models,
            resolved_model: model_state.resolved,
            stream,
            input,
        };
        Ok((opened, handle))
    }

    async fn prompt(
        &self,
        daemon: &str,
        session: &str,
        text: &str,
        images: Vec<ImageAttachment>,
    ) -> Result<(), ApiError> {
        // A session nothing hosts is resumed first (BUG-2216): allow for its start.
        let (mut conversation, catalog) = self.welcome(daemon).await?;
        let (found, summary) = structured_session(&catalog, session)?;
        self.hold_before_resume(&mut conversation, daemon, found, summary)
            .await?;
        let request = ClientMsg::SessionUserMessage {
            req: REQ,
            session: summary.id,
            text: text.to_owned(),
            images,
        };
        Self::operation_with(&mut conversation, &request, CREATE_DEADLINE, prompt_refusal).await?;
        Ok(())
    }

    async fn permission(
        &self,
        daemon: &str,
        session: &str,
        prompt: u64,
        choice: PermissionChoice,
    ) -> Result<(), ApiError> {
        // An approved plan is answered once the CLI took the mode change: allow for its wait.
        self.operate(daemon, session, true, CREATE_DEADLINE, |session| {
            ClientMsg::PermissionDecision {
                req: REQ,
                session,
                id: PromptId(prompt),
                choice: choice.into(),
            }
        })
        .await
    }

    /// Refuse `daemon_needs_upgrade` when `mode` is Auto and `daemon` did not announce
    /// `permission-auto/1`: it would read the wire's `Auto` wrongly (#2206 FR-011).
    fn check_auto_capability(
        &self,
        daemon: &str,
        mode: Option<ClientPermissionMode>,
    ) -> Result<(), ApiError> {
        if mode == Some(ClientPermissionMode::Auto) && !self.announced(daemon, CAP_PERMISSION_AUTO)
        {
            return Err(ApiError::refused(
                "daemon_needs_upgrade",
                "this daemon is too old to run sessions in Auto mode; update it, or choose another mode",
            ));
        }
        Ok(())
    }

    /// Switch session `session`'s permission mode (#2206, FR-003): a running session's CLI is
    /// asked, so the answer is allowed as long as a create's. A terminal session is refused by the
    /// daemon with the sentence of [`ModeRefusal::NotStructured`].
    async fn permission_mode(
        &self,
        daemon: &str,
        session: &str,
        mode: ClientPermissionMode,
    ) -> Result<(), ApiError> {
        self.check_auto_capability(daemon, Some(mode))?;
        self.operate(daemon, session, false, CREATE_DEADLINE, |session| {
            ClientMsg::SetPermissionMode {
                req: REQ,
                session,
                mode: mode.into(),
            }
        })
        .await
    }

    async fn effort(
        &self,
        daemon: &str,
        session: &str,
        effort: Option<&str>,
    ) -> Result<(), ApiError> {
        let effort = match effort.map(EffortLevel::parse).transpose() {
            Ok(level) => level.map_or(EffortChoice::Default, EffortChoice::Level),
            Err(e) => return Err(ApiError::refused("invalid_effort", e.to_string())),
        };
        // An idle session's CLI is asked first: allow for its answer. A terminal session's choice
        // goes to the daemon too, which keeps it for the next launch and answers it refused.
        self.operate(daemon, session, false, CREATE_DEADLINE, |session| {
            ClientMsg::SetSessionEffort {
                req: REQ,
                session,
                effort,
            }
        })
        .await
    }

    async fn model(
        &self,
        daemon: &str,
        session: &str,
        model: Option<&str>,
    ) -> Result<(), ApiError> {
        let model = match model.map(ModelName::parse).transpose() {
            Ok(name) => name.map_or(ModelChoice::Default, ModelChoice::Named),
            Err(e) => return Err(ApiError::refused("invalid_model", e.to_string())),
        };
        // As `effort`: an idle session's CLI is asked first, a busy one's choice waits for the
        // turn's end, and a terminal session's choice is kept and answered refused (#2344 FR-004).
        self.operate(daemon, session, false, CREATE_DEADLINE, |session| {
            ClientMsg::SetSessionModel {
                req: REQ,
                session,
                model,
            }
        })
        .await
    }

    /// Send the one operation `request` builds for session `session` and wait up to `deadline`
    /// for its `OperationOk`; an `OperationError` is `refused` with the daemon's reason. With
    /// `structured_only`, a terminal session is refused `not_structured` without asking.
    async fn operate(
        &self,
        daemon: &str,
        session: &str,
        structured_only: bool,
        deadline: std::time::Duration,
        request: impl FnOnce(SessionId) -> ClientMsg,
    ) -> Result<(), ApiError> {
        let (mut conversation, id) = self.session_on(daemon, session, structured_only).await?;
        Self::operation(&mut conversation, &request(id), deadline).await?;
        Ok(())
    }

    /// A conversation with `daemon`, which has session `session`. With `structured_only`, a
    /// terminal session is refused `not_structured`.
    async fn session_on(
        &self,
        daemon: &str,
        session: &str,
        structured_only: bool,
    ) -> Result<(Conversation, SessionId), ApiError> {
        let (conversation, catalog) = self.welcome(daemon).await?;
        let (_, summary) = if structured_only {
            structured_session(&catalog, session)?
        } else {
            find_session(&catalog, session).ok_or_else(|| no_session(session))?
        };
        let id = summary.id;
        Ok((conversation, id))
    }

    /// One change of a structured session's waiting messages; the message a take took (#3001).
    async fn queue_change(
        &self,
        daemon: &str,
        session: &str,
        change: QueueChange,
    ) -> Result<Option<TakenMessage>, ApiError> {
        // An older daemon ignores the number and would keep pictures the user never saw.
        let with_pictures = matches!(&change, QueueChange::Edit { pictures, .. } if *pictures > 0);
        if with_pictures && self.predates(daemon, QUEUE_EDIT_CHECK_PROTOCOL_VERSION) {
            return Err(ApiError::refused(
                "queue_edit_outdated",
                "the daemon is too old to edit a message with pictures",
            ));
        }
        let deadline = queue_deadline(&change);
        let (mut conversation, session) = self.session_on(daemon, session, true).await?;
        let request = match change {
            QueueChange::Edit {
                entry,
                text,
                keep,
                pictures,
            } => ClientMsg::QueueEdit {
                req: REQ,
                session,
                entry: QueueEntryId(entry),
                text,
                keep,
                pictures: Some(pictures),
            },
            QueueChange::Remove(entry) => ClientMsg::QueueRemove {
                req: REQ,
                session,
                entry: QueueEntryId(entry),
            },
            QueueChange::Take(entry) => ClientMsg::QueueTake {
                req: REQ,
                session,
                entry: QueueEntryId(entry),
            },
            QueueChange::Release => ClientMsg::QueueRelease { req: REQ, session },
        };
        let done = Self::operation_with(&mut conversation, &request, deadline, queue_refusal).await;
        let done = done.map_err(unanswered)?;
        Ok(match done {
            OperationResult::Taken { text, images } => Some(TakenMessage {
                text,
                images: images.iter().map(prompt_image).collect(),
            }),
            _ => None,
        })
    }

    /// The whole input of pending prompt `prompt`; `prompt_closed` once it is answered or
    /// withdrawn (#3001).
    async fn whole_input(
        &self,
        daemon: &str,
        session: &str,
        prompt: u64,
    ) -> Result<WholeInput, ApiError> {
        let (mut conversation, catalog) = self.welcome(daemon).await?;
        let (_, summary) = structured_session(&catalog, session)?;
        conversation
            .send(&ClientMsg::PermissionInput {
                req: REQ,
                session: summary.id,
                id: PromptId(prompt),
            })
            .map_err(missing)?;
        within(
            LIST_DEADLINE,
            answer(&mut conversation, |msg| match msg {
                DaemonMsg::PermissionInputText { req: REQ, text } => Some(Ok(WholeInput { text })),
                DaemonMsg::OperationError {
                    req: REQ, message, ..
                } => Some(Err(ApiError::refused("prompt_closed", message))),
                _ => None,
            }),
        )
        .await?
    }

    /// Send `request` on `conversation` and wait up to `deadline` for its `OperationOk`; an
    /// `OperationError` is `refused` with the daemon's reason.
    async fn operation(
        conversation: &mut Conversation,
        request: &ClientMsg,
        deadline: std::time::Duration,
    ) -> Result<OperationResult, ApiError> {
        Self::operation_with(conversation, request, deadline, |kind, _| {
            refusal_reason(kind)
        })
        .await
    }

    /// [`Self::operation`], naming a refusal with `reason` (its kind and its `detail`).
    async fn operation_with(
        conversation: &mut Conversation,
        request: &ClientMsg,
        deadline: std::time::Duration,
        reason: fn(ErrorKind, Option<String>) -> String,
    ) -> Result<OperationResult, ApiError> {
        conversation.send(request).map_err(missing)?;
        within(
            deadline,
            answer(conversation, |msg| match msg {
                DaemonMsg::OperationOk { req: REQ, result } => Some(Ok(result)),
                DaemonMsg::OperationError {
                    req: REQ,
                    kind,
                    message,
                    detail,
                } => Some(Err(ApiError {
                    detail: detail.clone(),
                    ..ApiError::refused(reason(kind, detail), message)
                })),
                _ => None,
            }),
        )
        .await?
    }

    /// A conversation with `daemon` and the path of its project `project`.
    async fn project(
        &self,
        daemon: &str,
        project: &str,
    ) -> Result<(Conversation, std::path::PathBuf), ApiError> {
        let (conversation, catalog) = self.welcome(daemon).await?;
        let path = find_project(&catalog, project)?.path.clone();
        Ok((conversation, path))
    }

    /// The open-project gate (FR-001a): the daemon's git must call `path` a repository
    /// root, because `ProjectAdd` itself takes any folder.
    async fn add(&self, daemon: &str, path: &str) -> Result<(), ApiError> {
        // Stored as given, so one repository typed two ways would be two projects: take only an
        // absolute path with no `..`, rebuilt from its parts (no `.`, no trailing separator).
        let typed = std::path::Path::new(path);
        if !typed.is_absolute()
            || typed
                .components()
                .any(|c| c == std::path::Component::ParentDir)
        {
            return Err(ApiError::refused(
                "invalid_path",
                format!("{path} is not an absolute path without `..`"),
            ));
        }
        let path: std::path::PathBuf = typed.components().collect();
        let (mut conversation, _) = self.welcome(daemon).await?;
        let not_a_repository = || {
            ApiError::refused(
                "not_a_repository",
                format!("{} is not a git repository root", path.display()),
            )
        };
        let query = ClientMsg::RepoRootQuery {
            req: REQ,
            path: path.clone(),
        };
        // `git rev-parse` and the worktree scan `ProjectAdd` runs are slow on a cold or network
        // mount: allow for them as for a session's create.
        match Self::operation(&mut conversation, &query, CREATE_DEADLINE).await? {
            OperationResult::RepoRoot {
                is_repo_root: true, ..
            } => {}
            _ => return Err(not_a_repository()),
        }
        let add = ClientMsg::ProjectAdd {
            req: REQ,
            path: path.clone(),
        };
        Self::operation(&mut conversation, &add, CREATE_DEADLINE).await?;
        self.place(daemon, |p| p.path == path, Reconcile::AddOnly)
            .await;
        Ok(())
    }

    /// Make the registry follow `daemon`'s whole catalog under `mode` (#2277, FR-004): on
    /// connect. `false` when the daemon did not answer, so the caller may try again.
    pub(crate) async fn reconcile_registry(&self, daemon: &str, mode: Reconcile) -> bool {
        self.place(daemon, |_| true, mode).await
    }

    /// Place the projects of `daemon`'s catalog that `which` picks in the registry (#2277,
    /// FR-001), once the daemon accepted them; under [`Reconcile::Full`] its other placements go.
    /// A store that cannot be written is logged: the next reconcile on connect places them.
    /// `false` when the daemon did not answer.
    async fn place(
        &self,
        daemon: &str,
        which: impl Fn(&ProjectSnapshot) -> bool,
        mode: Reconcile,
    ) -> bool {
        let Some(store) = self.shared.token_store().cloned() else {
            return true;
        };
        let listed = match self.welcome(daemon).await {
            Ok((_, catalog)) => catalog
                .projects
                .iter()
                // A coordinator's state area is no project of the registry (#2460 FR-018); under
                // `Full`, a placement it got before goes.
                .filter(|p| which(p) && p.area.is_none())
                .map(|p| (p.identity.as_str().to_owned(), placement_path(p)))
                .collect::<Vec<_>>(),
            Err(err) => {
                tracing::debug!(daemon, error = %err.message, "the registry was not reconciled");
                return false;
            }
        };
        let id = daemon.to_owned();
        let placed =
            tokio::task::spawn_blocking(move || store.projects.reconcile(&id, &listed, mode)).await;
        if !matches!(placed, Ok(Ok(()))) {
            tracing::warn!(
                daemon,
                "the registry was not reconciled with the daemon's projects"
            );
        }
        true
    }

    /// Hand `daemon`, which restarted, the tokens of the location tasks it held (#2614). Since #2479
    /// the daemon resumes the sessions it restores on its own once their project is listed, and
    /// holds a location's token in memory only: a resumed session would start with no GitHub
    /// credential. The orders go before the project is listed (a work order adopts its project in
    /// the daemon's memory), so a session is never resumed ahead of its token. The task book is
    /// left as the restart made it: the task stays listed interrupted. Returns the project paths
    /// ordered (a task row's or a carried one's), which [`Self::relist_placed`] lists even though the orders adopted them.
    ///
    /// The daemon ends a location's task when the conversation that ordered it closes with no
    /// session there, as a create that never followed: the conversations stay open in the result
    /// until the caller drops it, which it does once the project is listed and its sessions are
    /// restored (a session in the catalog keeps the task).
    pub(crate) async fn rehold_locations(&self, daemon: &str) -> Reheld {
        let rows: Vec<_> = self
            .shared
            .tasks()
            .interrupted(Some(daemon))
            .into_iter()
            .filter(|row| row.task.is_location())
            .map(|row| (row.project, row.identity, row.path, row.dir))
            .collect();
        let carried = self.carried_locations(daemon, &rows).await;
        let rows = rows
            .into_iter()
            .map(|row| (row, true))
            .chain(carried.into_iter().map(|row| (row, false)));
        let mut held = Reheld::default();
        for ((project, identity, path, dir), ordered) in rows {
            let found = Placed {
                identity: &identity,
                path: &path,
            };
            // A carried location is told once: the registry lists its project anyway, so a link
            // that stays cut is no reason to wait for it as for a task the book holds.
            let tries = if ordered { HOLD_TRIES } else { 1 };
            let sent = past_a_cut_link(tries, || async {
                let (mut conversation, _) = self.welcome(daemon).await?;
                self.hold_location(
                    &mut conversation,
                    daemon,
                    &project,
                    &found,
                    &dir,
                    Hold::Restore,
                )
                .await?;
                Ok(conversation)
            })
            .await;
            match sent {
                Ok(conversation) => {
                    // A carried location's project is adopted by the order as a row's is, so it is
                    // `ordered` too: the daemon lists it then, which is not a project of its own,
                    // and `relist_placed` must still restore its sessions.
                    held.ordered.push(path.to_string_lossy().into_owned());
                    held.open.push(conversation);
                }
                Err(err) => {
                    tracing::warn!(daemon, project, error = %err.message, "a location's token was not handed to the restarted daemon");
                }
            }
        }
        held
    }

    /// BUG-2657-T036: the own checkout of each project the registry places on `daemon` that
    /// `known` does not name. A session carried over from the sidecar stack (or any session record
    /// on the daemon's volume the task book never saw) has no row, yet the daemon resumes it once
    /// its project is listed, so it needs the project's token like a session with a row. A project
    /// with nothing to hand over sends no order ([`Self::hold_location`]), and a location left
    /// with no session ends with the conversation.
    async fn carried_locations(
        &self,
        daemon: &str,
        known: &[(String, ProjectIdentity, std::path::PathBuf, String)],
    ) -> Vec<(String, ProjectIdentity, std::path::PathBuf, String)> {
        let Some(store) = self.shared.token_store().cloned() else {
            return Vec::new();
        };
        let Ok(Ok(rows)) = tokio::task::spawn_blocking(move || store.projects.list()).await else {
            return Vec::new();
        };
        // A daemon that lists a project of its own (a coordinator's state area is none) is left as
        // it is ([`Self::relist_placed`]): its
        // placements are not adopted by orders, which would list them.
        let placed: Vec<std::path::PathBuf> = rows
            .iter()
            .flat_map(|row| &row.placements)
            .filter(|(on, _)| on == daemon)
            .map(|(_, path)| std::path::PathBuf::from(path))
            .collect();
        let Ok((_, catalog)) = self.welcome(daemon).await else {
            return Vec::new();
        };
        let own = |p: &ProjectSnapshot| {
            p.area.is_none()
                && !placed.contains(&p.path)
                && !known.iter().any(|(_, _, k, _)| *k == p.path)
        };
        if catalog.projects.iter().any(own) {
            return Vec::new();
        }
        let mut found = Vec::new();
        for row in rows {
            let Ok(identity) = ProjectIdentity::new(row.identity) else {
                continue;
            };
            let project = format!("{daemon}:{identity}");
            for (placed_on, path) in row.placements {
                let path = std::path::PathBuf::from(path);
                if placed_on == daemon
                    && !known
                        .iter()
                        .any(|(p, _, k, dir)| *p == project && dir.is_empty() && *k == path)
                {
                    found.push((project.clone(), identity.clone(), path, String::new()));
                }
            }
        }
        found
    }

    /// Project `identity`'s settings changed (#2614): each location task of it (running, pending or
    /// interrupted with resumed sessions) gets its
    /// order again, so the daemon serves the token the project maps now (a different one, none, or
    /// one where none was) to the sessions already there: they keep the task's socket and ask it
    /// on their next git command. A task is told on its own conversation, kept until the daemon
    /// answers; a session started with no task (the project mapped nothing then) has no socket to
    /// serve and takes it on its next start. `upstreams_only`: only the project's upstream mapping
    /// changed, so a daemon refusing it `upstream_unsupported` keeps serving the git token it holds,
    /// which is still the one the project maps (#2630 review A F1).
    async fn rehold_project(&self, identity: &str, upstreams_only: bool) {
        self.hold_workspaces(None, Some(identity)).await;
        let mut held = self.shared.tasks().held_of(identity);
        // Work of this project on another project's repository is booked with that repository.
        if let Some((_, rows)) = self.units_and_projects().await {
            for repository in foreign_repositories(&rows, identity) {
                held.extend(self.shared.tasks().held_of(repository.as_str()));
            }
        }
        for row in held {
            let found = Placed {
                identity: &row.identity,
                path: &row.path,
            };
            let sent = async {
                let (mut conversation, _) = self.welcome(&row.daemon).await?;
                self.hold_location(
                    &mut conversation,
                    &row.daemon,
                    &row.project,
                    &found,
                    &row.dir,
                    Hold::Change,
                )
                .await
            }
            .await;
            if let Err(err) = sent {
                if upstreams_only && err.reason.as_deref() == Some("upstream_unsupported") {
                    tracing::warn!(daemon = %row.daemon, project = %row.project, error = %err.message, "a running location was not handed its project's new upstreams; it keeps its git token");
                    continue;
                }
                tracing::warn!(daemon = %row.daemon, project = %row.project, error = %err.message, "a running location was not handed its project's new token");
                // The new order was refused (an ambiguous choice, an upstream the daemon cannot
                // take): the old token must not go on being served, nor the note point at it.
                let task = TaskId::for_location(&location_id(&row.project, Some(&row.dir)));
                if let Some(name) = self.shared.handovers().take_token(&row.daemon, &task) {
                    let revoke = ClientMsg::TokenRevoke {
                        token_name: name,
                        task_ids: vec![task],
                    };
                    self.tell_daemon(&row.daemon, &revoke).await;
                }
            }
        }
    }

    /// Give `daemon` the projects at `paths` (the registry's placements on it) when its catalog
    /// lists none but those `ordered` (adopted by a work order) and coordinators' state areas, which
    /// their sessions list and no placement names (BUG-2829): a stateless daemon after a restart
    /// (#2126 M9, FR-023). A path that is no longer a repository is skipped; the others are still
    /// added. The `ordered` ones are added too, which restores their sessions.
    pub(crate) async fn relist_placed(
        &self,
        daemon: &str,
        paths: &[String],
        ordered: &[String],
    ) -> Result<(), ApiError> {
        let (_, catalog) = self.welcome(daemon).await?;
        let own = |p: &ProjectSnapshot| {
            p.area.is_none() && !ordered.iter().any(|o| std::path::Path::new(o) == p.path)
        };
        if catalog.projects.iter().any(own) {
            return Ok(());
        }
        let extra = ordered.iter().filter(|o| !paths.contains(o));
        for path in paths.iter().chain(extra) {
            if let Err(err) = self.add(daemon, path).await {
                if link_was_cut(&err) || err.code == ErrorCode::Timeout {
                    return Err(err);
                }
                tracing::warn!(daemon, path, error = %err.message, "a placed project was not listed again");
            }
        }
        Ok(())
    }

    /// Add by URL (#2081): the daemon registers the project `cloning` and answers at once.
    async fn add_url(
        &self,
        daemon: &str,
        repo: &micold_core::trackers::github_url::RepoIdentity,
    ) -> Result<String, ApiError> {
        let (mut conversation, _) = self.welcome(daemon).await?;
        let url = repo.clone_url();
        // #2126 M5b (FR-011): a daemon that takes task tokens clones by an order carrying the
        // project's token, chosen here from the URL's owner and repository. With no token to
        // hand over, or an older daemon, the request is the old one and the daemon's own
        // credentials apply until M6 retires them.
        let add = match self.clone_order(daemon, repo, &url).await? {
            Some(order) => ClientMsg::WorkOrder {
                req: REQ,
                project: std::path::PathBuf::new(),
                order: Box::new(order),
            },
            None => ClientMsg::ProjectAddUrl { req: REQ, url },
        };
        match Self::operation(&mut conversation, &add, CREATE_DEADLINE).await? {
            OperationResult::ProjectAdded {
                daemon: holder,
                identity,
            } => {
                self.place(daemon, |p| p.identity == identity, Reconcile::AddOnly)
                    .await;
                Ok(format!("{holder}:{identity}"))
            }
            _ => Err(ApiError::new(ErrorCode::Internal, "no project added")),
        }
    }

    /// The clone order for `repo` on `daemon`, when there is a token to hand over to a daemon
    /// that takes it; an ambiguous choice is refused `github_token_ambiguous` (FR-006). The
    /// hand-over is noted so a change of the token reaches the clone (FR-010).
    async fn clone_order(
        &self,
        daemon: &str,
        repo: &micold_core::trackers::github_url::RepoIdentity,
        url: &str,
    ) -> Result<Option<WorkOrder>, ApiError> {
        let Some(tokens) = self
            .tokens
            .clone()
            .filter(|_| self.takes_task_tokens(daemon))
        else {
            return Ok(None);
        };
        let identity = micold_daemon::workspaces::project_clone::identity_of(repo);
        let (task, url) = (TaskId::generate(), url.to_owned());
        let asked = task.clone();
        let handed = tokio::task::spawn_blocking(move || {
            tokens.clone_order("orchestrator", &identity, asked, &url)
        })
        .await
        .map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?
        .map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?
        .map_err(|refusal| ApiError::refused(refusal.code(), refusal.to_string()))?;
        let Some((id, name)) = handed.token else {
            return Ok(None);
        };
        self.shared
            .handovers()
            .record_until_clone_ends(daemon, task, id.as_str(), &name);
        Ok(Some(self.for_daemon(daemon, handed.order)))
    }

    /// Tell each daemon that holds token `token` for work in hand that it changed (FR-010).
    async fn tell_holders(&self, token: &str, value: Option<SecretToken>) {
        // Exclusive only while the change is sent: the daemons' answers are awaited after, so a
        // slow daemon holds no location order back for long (#2780).
        let changing = self.shared.token_changes.write().await;
        let mut sent = Vec::new();
        for (daemon, name, tasks) in self.shared.handovers().holders(token) {
            let msg = match &value {
                Some(value) => ClientMsg::TokenUpdate {
                    token_name: name,
                    value: value.clone(),
                    task_ids: tasks,
                },
                None => ClientMsg::TokenRevoke {
                    token_name: name,
                    task_ids: tasks,
                },
            };
            sent.extend(self.send_to_daemon(&daemon, &msg).await);
        }
        if value.is_none() {
            self.shared.handovers().forget_token(token);
        }
        drop(changing);
        for conversation in sent {
            Self::read_by_daemon(conversation).await;
        }
        // A session over several repositories has several tokens, which no note holds.
        self.hold_workspaces(None, None).await;
    }

    /// Send `msg` to `daemon` and wait until it has read it (it answers a later ping).
    async fn tell_daemon(&self, daemon: &str, msg: &ClientMsg) {
        if let Some(conversation) = self.send_to_daemon(daemon, msg).await {
            Self::read_by_daemon(conversation).await;
        }
    }

    /// Send `msg` and a ping after it to `daemon`: the conversation to await the answer on.
    async fn send_to_daemon(&self, daemon: &str, msg: &ClientMsg) -> Option<Conversation> {
        let Ok((mut conversation, _)) = self.welcome(daemon).await else {
            return None;
        };
        conversation.send(msg).ok()?;
        let _ = conversation.send(&ClientMsg::Ping { nonce: 1 });
        Some(conversation)
    }

    /// Wait until the daemon has read what was sent on `conversation` (it answers the ping).
    async fn read_by_daemon(mut conversation: Conversation) {
        let _ = within(
            LIST_DEADLINE,
            answer(&mut conversation, |m| {
                matches!(m, DaemonMsg::Pong { .. }).then_some(())
            }),
        )
        .await;
    }

    /// Tell each daemon that holds upstream credential `name` for work in hand that it changed
    /// (#2175 M16, FR-042).
    async fn tell_upstream_holders(&self, name: &str, value: Option<SecretToken>) {
        let changing = self.shared.token_changes.write().await;
        let mut sent = Vec::new();
        for (daemon, tasks) in self.shared.handovers().upstream_holders(name) {
            let msg = match &value {
                Some(value) => ClientMsg::UpstreamUpdate {
                    upstream_name: name.to_owned(),
                    value: value.clone(),
                    task_ids: tasks,
                },
                None => ClientMsg::UpstreamRevoke {
                    upstream_name: name.to_owned(),
                    task_ids: tasks,
                },
            };
            sent.extend(self.send_to_daemon(&daemon, &msg).await);
        }
        if value.is_none() {
            self.shared.handovers().forget_upstream(name);
        }
        drop(changing);
        for conversation in sent {
            Self::read_by_daemon(conversation).await;
        }
    }

    async fn forget(&self, daemon: &str, project: &str) -> Result<(), ApiError> {
        let lock = self.setup_lock(daemon, project);
        let _one_at_a_time = lock.lock().await;
        let (mut conversation, catalog) = self.welcome(daemon).await?;
        let found = find_project(&catalog, project)?;
        let (identity, path) = (found.identity.as_str().to_owned(), found.path.clone());
        let placed = placement_path(found);
        // Its setup command goes first: adding it again never runs one nobody saved for it, and a
        // store that cannot forget it refuses the whole forget, which the user can try again. A
        // lost answer to the removal follows the user's intent: the command is not put back, as
        // the daemon may have removed the project (#2061 D18).
        self.keep_setup(daemon, project, None).await?;
        let remove = ClientMsg::ProjectRemove { req: REQ, path };
        Self::operation(&mut conversation, &remove, LIST_DEADLINE).await?;
        self.drop_setup_lock(daemon, project);
        // #2277 (FR-002, data-model.md *Commit before ack*): the placement goes, committed before
        // the forget is answered, so a relink at once does not list the project again. A store
        // that fails is logged; the next full reconcile drops it.
        if let Some(store) = self.shared.token_store().cloned() {
            let id = daemon.to_owned();
            let dropped = tokio::task::spawn_blocking(move || {
                store.projects.drop_placement(&identity, &id, &placed)
            })
            .await;
            if !matches!(dropped, Ok(Ok(_))) {
                tracing::warn!(daemon, "a forgotten project's placement was not dropped");
            }
        }
        Ok(())
    }

    async fn branches(&self, daemon: &str, project: &str) -> Result<Vec<Branch>, ApiError> {
        let (mut conversation, path) = self.project(daemon, project).await?;
        let list = ClientMsg::BranchList {
            req: REQ,
            project: path,
        };
        let OperationResult::BranchList { candidates } =
            Self::operation(&mut conversation, &list, LIST_DEADLINE).await?
        else {
            return Err(ApiError::new(ErrorCode::Internal, "no branch list"));
        };
        Ok(candidates
            .into_iter()
            .map(|c| Branch {
                blocked: !c.is_available(),
                remote: match c.origin {
                    BranchOrigin::Local => None,
                    BranchOrigin::Remote { remote } => Some(remote),
                },
                name: c.name,
            })
            .collect())
    }

    /// A GitHub or Jira read: its result, or a refusal whose reason is the daemon's code (#2061
    /// M4c1, M4c3).
    async fn github(
        conversation: &mut Conversation,
        request: &ClientMsg,
    ) -> Result<OperationResult, ApiError> {
        Self::operation_with(conversation, request, GITHUB_DEADLINE, |kind, detail| {
            detail
                .filter(|_| kind == ErrorKind::Refused)
                .unwrap_or_else(|| refusal_reason(kind))
        })
        .await
    }

    /// One of the five GitHub reads (#2126, FR-018). With the token store the orchestrator
    /// answers it itself from GitHub, with the project's token and the catalog and settings of
    /// the conversation's `Welcome`; the daemon is not asked, whatever its version. Without the
    /// store (a JSON-registry orchestrator) the daemon answers it with its own `gh`, as before.
    async fn github_read(
        &self,
        conversation: &mut Conversation,
        ask: &ClientMsg,
    ) -> Result<OperationResult, ApiError> {
        self.github_read_issues(conversation, ask, Issues::DaemonSwitch)
            .await
    }

    /// [`Self::github_read`] with its issues from `issues` (#2341).
    async fn github_read_issues(
        &self,
        conversation: &mut Conversation,
        ask: &ClientMsg,
        issues: Issues,
    ) -> Result<OperationResult, ApiError> {
        let Some(tokens) = self.tokens.clone() else {
            return Self::github(conversation, ask).await;
        };
        let Some((catalog, settings)) = conversation.welcomed().cloned() else {
            return Err(ApiError::new(ErrorCode::Internal, "no Welcome read"));
        };
        let (base, ask) = (self.github_api.clone(), ask.clone());
        let read = tokio::task::spawn_blocking(move || {
            crate::trackers::github_api::answer(&base, &tokens, &catalog, &settings, &issues, &ask)
        });
        match tokio::time::timeout(GITHUB_DEADLINE, read).await {
            Ok(Ok(Ok(answer))) => Ok(answer),
            Ok(Ok(Err(refusal))) => Err(ApiError::refused(refusal.code, refusal.message)),
            Ok(Err(e)) => Err(ApiError::new(ErrorCode::Internal, e.to_string())),
            Err(_) => Err(ApiError::new(
                ErrorCode::Timeout,
                "GitHub did not answer in time",
            )),
        }
    }

    async fn issues(
        &self,
        daemon: &str,
        project: &str,
        search: Option<&str>,
    ) -> Result<IssueListing, ApiError> {
        let (mut conversation, catalog) = self.welcome(daemon).await?;
        let found = find_project(&catalog, project)?;
        let from = match self.effective_tracker(&found.identity).await? {
            EffectiveTracker::Daemon => Issues::DaemonSwitch,
            EffectiveTracker::Registry { tracker, .. } => match tracker.kind {
                TrackerKind::GithubIssues => Issues::Tracker(tracker.github.repository),
                TrackerKind::Jira => return Err(tracker_refusal(TrackerKind::Jira)),
                TrackerKind::None => return Err(tracker_refusal(TrackerKind::None)),
            },
        };
        let list = ClientMsg::IssueList {
            req: REQ,
            project: found.path.clone(),
            search: search.map(str::to_owned),
        };
        let OperationResult::Issues {
            issues,
            total_open,
            complete,
        } = self
            .github_read_issues(&mut conversation, &list, from)
            .await?
        else {
            return Err(ApiError::new(ErrorCode::Internal, "no issue list"));
        };
        let issues = issues
            .into_iter()
            .map(|i| GithubIssue {
                number: i.number,
                title: i.title,
                labels: i.labels,
                updated_at: i.updated_at,
                author: i.author,
                body: i.body,
            })
            .collect();
        Ok((issues, total_open, complete))
    }

    async fn tickets(
        &self,
        daemon: &str,
        project: &str,
        search: Option<&str>,
    ) -> Result<TicketListing, ApiError> {
        let (mut conversation, catalog) = self.welcome(daemon).await?;
        let found = find_project(&catalog, project)?;
        let path = found.path.clone();
        let mut jira_set = false;
        let read = match self.effective_tracker(&found.identity).await? {
            EffectiveTracker::Daemon => None,
            EffectiveTracker::Registry { tracker, jira } => match tracker.kind {
                TrackerKind::GithubIssues => {
                    return Err(tracker_refusal(TrackerKind::GithubIssues))
                }
                TrackerKind::None => return Err(tracker_refusal(TrackerKind::None)),
                // With no token held, relayed to a daemon that does not follow the tracker
                // (contracts/client-api.md).
                TrackerKind::Jira => {
                    jira_set = true;
                    self.jira_read(&found.identity, jira, search).await?
                }
            },
        };
        let read = match read {
            Some(read) => read,
            None => {
                // With no token held and a serving daemon that follows the registry's tracker,
                // there is nothing to relay: its own Jira switch no longer decides (#2341, FR-010).
                if jira_set
                    && self.announced(
                        daemon,
                        micold_core::coordination::work_order::CAP_ISSUE_TRACKER,
                    )
                {
                    return Err(ApiError::refused(
                        "no_token",
                        "no Jira API token is saved for this project",
                    ));
                }
                if self.takes_work_orders(daemon) {
                    self.push_jira(&mut conversation, &found.identity, &path)
                        .await?;
                }
                let list = ClientMsg::TicketList {
                    req: REQ,
                    project: path,
                    search: search.map(str::to_owned),
                };
                Self::github(&mut conversation, &list).await?
            }
        };
        let OperationResult::Tickets {
            tickets,
            total_open,
            complete,
        } = read
        else {
            return Err(ApiError::new(ErrorCode::Internal, "no ticket list"));
        };
        let tickets = tickets
            .into_iter()
            .map(|t| JiraTicket {
                key: t.key,
                number: t.number,
                title: t.title,
                labels: t.labels,
                updated_at: t.updated_at,
                author: t.author,
                type_name: t.type_name,
            })
            .collect();
        Ok((tickets, total_open, complete))
    }

    /// The registry's row of `identity`; `None` with no store or no row.
    async fn registry_row(
        &self,
        identity: &ProjectIdentity,
    ) -> Result<Option<crate::workspaces::projects_store::ProjectRow>, ApiError> {
        let Some(tokens) = self.tokens.clone() else {
            return Ok(None);
        };
        let wanted = identity.as_str().to_owned();
        Ok(tokio::task::spawn_blocking(move || tokens.projects.list())
            .await
            .map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?
            .map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?
            .into_iter()
            .find(|row| row.identity == wanted))
    }

    /// The tracker a read of project `identity` follows (#2341, FR-010): the registry's, read once
    /// per request, else the serving daemon's switches.
    async fn effective_tracker(
        &self,
        identity: &ProjectIdentity,
    ) -> Result<EffectiveTracker, ApiError> {
        Ok(match self.registry_row(identity).await? {
            Some(crate::workspaces::projects_store::ProjectRow {
                tracker: Some(tracker),
                jira,
                ..
            }) => EffectiveTracker::Registry { tracker, jira },
            _ => EffectiveTracker::Daemon,
        })
    }

    /// Project `identity`'s tickets read by the orchestrator with the Jira API token it holds
    /// (#2341, FR-005), from its Jira settings `jira`; `None` when it holds no token.
    async fn jira_read(
        &self,
        identity: &ProjectIdentity,
        jira: Option<ProjectJira>,
        search: Option<&str>,
    ) -> Result<Option<OperationResult>, ApiError> {
        let Some(tokens) = self.tokens.clone() else {
            return Ok(None);
        };
        let (reader, identity) = (self.jira.clone(), identity.as_str().to_owned());
        let search = search.map(str::to_owned);
        let read = tokio::task::spawn_blocking(move || {
            let token = tokens.jira_tokens.read(&identity)?;
            Some(crate::trackers::jira_api::answer(
                &reader,
                jira.as_ref(),
                &token,
                search.as_deref(),
            ))
        });
        match tokio::time::timeout(GITHUB_DEADLINE, read).await {
            Ok(Ok(None)) => Ok(None),
            Ok(Ok(Some(Ok(answer)))) => Ok(Some(answer)),
            Ok(Ok(Some(Err(refusal)))) => Err(ApiError::refused(refusal.code, refusal.message)),
            Ok(Err(e)) => Err(ApiError::new(ErrorCode::Internal, e.to_string())),
            Err(_) => Err(ApiError::new(
                ErrorCode::Timeout,
                "Jira did not answer in time",
            )),
        }
    }

    /// Give `daemon` the Jira settings the registry holds for `identity` (`path` there) before a
    /// read that needs them (#2279): they otherwise reach it only with a work order, and a ticket
    /// list is asked before any order exists. Each part is sent only when it differs from the
    /// `Welcome`'s, as an order does; a project with no (or invalid) registry settings, or a daemon taking no orders, keeps its own.
    async fn push_jira(
        &self,
        conversation: &mut Conversation,
        identity: &ProjectIdentity,
        path: &std::path::Path,
    ) -> Result<(), ApiError> {
        use micold_core::platform::settings::{
            JiraBaseUrlChange, JiraChange, JiraConnectionChange,
        };
        let Some((_, held)) = conversation.welcomed().cloned() else {
            return Err(ApiError::new(ErrorCode::Internal, "no Welcome read"));
        };
        let row = self.registry_row(identity).await?;
        let Some(jira) = row.and_then(|row| row.jira) else {
            return Ok(());
        };
        // Settings that fail their check are an order's to refuse: a read leaves the daemon's own.
        let Ok((connection, base_url)) = jira.check() else {
            return Ok(());
        };
        let key = micold_core::trackers::jira::connection_key(path);
        let connection_change =
            (held.jira_connections.get(&key) != connection.as_ref()).then(|| {
                JiraConnectionChange {
                    project: key.clone(),
                    change: connection.map_or(JiraChange::Remove, JiraChange::Upsert),
                }
            });
        let base_url_change = (held.jira_base_urls.get(&key) != base_url.as_ref()).then(|| {
            Box::new(JiraBaseUrlChange {
                project: key,
                url: base_url,
            })
        });
        if connection_change.is_none() && base_url_change.is_none() {
            return Ok(());
        }
        let set = ClientMsg::SettingsSet {
            req: REQ,
            env_include_enabled: None,
            env_include_script_path: None,
            env_include_timeout_secs: None,
            default_prompt_template: None,
            save_terminal_history: None,
            pr_status_enabled: None,
            worktree_guard_enabled: None,
            jira_enabled: None,
            jira_connection: connection_change,
            github_issues_enabled: None,
            jira_base_url: base_url_change,
        };
        Self::operation(conversation, &set, LIST_DEADLINE).await?;
        Ok(())
    }

    /// Whether `project`'s Jira token is stored, after setting it when `token` is `Some` (#2061
    /// M5c2). The token goes to the daemon and nowhere else.
    async fn token(
        &self,
        daemon: &str,
        project: &str,
        token: Option<Option<&SecretText>>,
    ) -> Result<bool, ApiError> {
        let (mut conversation, project) = self.project(daemon, project).await?;
        let ask = match token {
            None => ClientMsg::JiraTokenState { req: REQ, project },
            Some(token) => ClientMsg::JiraTokenSet {
                req: REQ,
                project,
                token: token.cloned(),
            },
        };
        match Self::github(&mut conversation, &ask).await? {
            OperationResult::JiraToken { saved } => Ok(saved),
            _ => Err(ApiError::new(ErrorCode::Internal, "no Jira token state")),
        }
    }

    /// The daemon's "GitHub tokens" state, after `change` (#2061 M5d2).
    async fn github_tokens_of(
        &self,
        daemon: &str,
        change: GithubTokensChange<'_>,
    ) -> Result<GithubTokensState, ApiError> {
        // #2126 M6 (FR-013, FR-025): a daemon that is handed the orchestrator's tokens per task has
        // its own token retired, and these requests change nothing. An older daemon, one with no
        // task sockets and any daemon of an orchestrator with no token store keep it (review A F5,
        // F6): nothing would be handed to them instead.
        if self.hands_tokens_to(daemon) {
            return Err(ApiError::refused(
                GITHUB_TOKENS_MOVED,
                "this daemon's GitHub tokens are set in the orchestrator's GitHub tokens section",
            ));
        }
        let (mut conversation, _) = self.welcome(daemon).await?;
        let ask = match change {
            GithubTokensChange::Read => ClientMsg::GithubTokensState { req: REQ },
            GithubTokensChange::Enable(enabled) => {
                ClientMsg::GithubTokensEnable { req: REQ, enabled }
            }
            GithubTokensChange::Token(token) => ClientMsg::GithubTokenSet {
                req: REQ,
                token: token.cloned(),
            },
        };
        match Self::github(&mut conversation, &ask).await? {
            OperationResult::GithubTokens { enabled, saved } => {
                Ok(GithubTokensState { enabled, saved })
            }
            _ => Err(ApiError::new(ErrorCode::Internal, "no GitHub tokens state")),
        }
    }

    /// The user restarts `task`, which a restart of `daemon` interrupted (#2126 M9, FR-023): a
    /// structured session starts at its location with a fresh token (#2309, FR-003), of the
    /// daemon's own default provider (a terminal session cannot continue a Claude conversation).
    /// The sessions it held are gone with the daemon's process, and the daemon ends a location's
    /// task once no session is there, so the order alone would be dropped as soon as its
    /// conversation closed: the session is what keeps the token held.
    ///
    /// The restarted row is ended at once and `create` begins the one live task of the location
    /// (`hold_location`), so a worktree order's generated id leaves no pending orphan beside it;
    /// a failed restart puts the row back, interrupted, for another try (research D6).
    async fn restart_task_of(&self, daemon: &str, task: &str) -> Result<(), ApiError> {
        let id = TaskId::new(task);
        let row = self.shared.tasks().restart(daemon, &id).ok_or_else(|| {
            ApiError::new(
                ErrorCode::NotFound,
                format!("no interrupted task {task} on {daemon}"),
            )
        })?;
        self.shared.tasks().end(daemon, &id);
        let started = async {
            // The daemon keeps no projects between runs: the orchestrator placed them again when
            // the link came back, so the catalog names the project.
            let (mut conversation, _) = self.welcome(daemon).await?;
            let provider = match conversation.welcomed() {
                Some((_, settings)) => provider_id(settings.default_ai_cli),
                None => {
                    tracing::warn!(
                        daemon,
                        "no settings read for a restart: the default provider"
                    );
                    provider_id(AiCli::default())
                }
            };
            self.send_setup(&mut conversation, daemon, &row.project, &row.path)
                .await?;
            drop(conversation);
            self.create(
                daemon,
                &row.project,
                &format!("{}#{}", row.project, row.dir),
                &NewSessionKind::Provider(provider),
                CreateOptions::default(),
            )
            .await
        }
        .await;
        match started {
            Ok(_) => {
                // A generated id is not the location's task: its note would stay for good. The
                // location's own id is the task `create` just held, with the live note.
                if !id.is_location() {
                    self.shared.handovers().forget_task(daemon, &id);
                }
                Ok(())
            }
            Err(e) => {
                self.shared.tasks().restore_interrupted(&row);
                Err(e)
            }
        }
    }

    /// The tokens `daemon` holds now (#2126 M6, FR-017); `unsupported` for a daemon that did not
    /// announce `held-tokens/1` or keeps its own token (`hands_tokens_to`), so the client shows
    /// the per-daemon block there.
    async fn held_tokens_of(&self, daemon: &str) -> Result<Vec<HeldToken>, ApiError> {
        if !self.hands_tokens_to(daemon)
            || !self.announced(
                daemon,
                micold_core::coordination::work_order::CAP_HELD_TOKENS,
            )
        {
            return Err(unsupported());
        }
        let (mut conversation, _) = self.welcome(daemon).await?;
        match Self::github(&mut conversation, &ClientMsg::HeldTokensList { req: REQ }).await? {
            OperationResult::HeldTokens { tokens } => Ok(tokens),
            _ => Err(ApiError::new(ErrorCode::Internal, "no held tokens")),
        }
    }

    /// Run [`InProcess::migrate`] once per link of each online daemon (#2126 M6, FR-024): a
    /// daemon that goes offline is run again when it links next, so a cut migration resumes.
    /// Runs until dropped.
    pub async fn migrate_linked(self: Arc<Self>) {
        self.on_each_link(|this, daemon| async move {
            if let Err(error) = this.migrate(&daemon).await {
                tracing::warn!(daemon, error = %error.message, "migration not finished");
            }
        })
        .await;
    }

    /// Send each linked daemon the coordinator area removals waiting for it, once per link
    /// (#2460, FR-020). Runs until dropped.
    pub async fn remove_areas_linked(self: Arc<Self>) {
        self.on_each_link(|this, daemon| async move {
            if let Some(tokens) = this.tokens.clone() {
                crate::coordination::coordinator_runtime::remove_pending_on(
                    &*this, tokens, &daemon,
                )
                .await;
            }
        })
        .await;
    }

    /// Run `run` once per link of each online daemon: a daemon that goes offline, or relinks as an
    /// upgrade restart does, is run again on its next link. Runs until dropped.
    async fn on_each_link<F, Fut>(self: Arc<Self>, run: F)
    where
        F: Fn(Arc<Self>, String) -> Fut,
        Fut: std::future::Future<Output = ()> + Send + 'static,
    {
        // The link each online daemon was last run on: a daemon that relinks gets another run
        // even when no poll saw it offline.
        let mut tried = std::collections::BTreeMap::new();
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(1));
        loop {
            tick.tick().await;
            let online: Vec<(String, Option<_>)> = {
                let registry = self.shared.registry();
                registry
                    .list()
                    .into_iter()
                    .filter(|r| r.health == Health::Online)
                    .map(|r| (r.id.to_string(), registry.confirmed_link(&r.id)))
                    .collect()
            };
            tried.retain(|daemon: &String, _| online.iter().any(|(id, _)| id == daemon));
            for (daemon, link) in online {
                if tried.insert(daemon.clone(), link) != Some(link) {
                    tokio::spawn(run(Arc::clone(&self), daemon));
                }
            }
        }
    }

    /// Run migration step 1 with `daemon` (#2126 M6, FR-012, FR-024, contracts/migration.md):
    /// ask for its upload, import it, acknowledge, record its completion confirmed and tell it to
    /// delete its token file. A cut at any step leaves the daemon's files and marker; the next
    /// run sends the same id and is answered from the record. Does nothing without the token store
    /// or for a daemon that did not announce `migration/1`, `work-order/1` and `task-token/1` (one
    /// that holds no task token could never be handed its token back: review A F5). An import that fails
    /// is reported to the daemon, which keeps its files.
    ///
    /// Then step 2 (#2126 M8) with a daemon that also announced `migration/2`: the same exchange in
    /// format 2, bringing each project's Jira settings into the registry; the daemon deletes
    /// nothing for it.
    pub async fn migrate(&self, daemon: &str) -> Result<(), ApiError> {
        let Some(tokens) = self.tokens.clone() else {
            return Ok(());
        };
        if !self.hands_tokens_to(daemon)
            || !self.announced(daemon, micold_core::fleet::migration::CAP_MIGRATION_1)
        {
            return Ok(());
        }
        self.migration_step(&tokens, daemon, None).await?;
        if self.announced(daemon, micold_core::fleet::migration::CAP_MIGRATION_2) {
            let format = Some(micold_core::fleet::migration::FORMAT_2);
            self.migration_step(&tokens, daemon, format).await?;
        }
        Ok(())
    }

    /// One step of [`Self::migrate`]: `format` `None` is step 1, `Some(2)` step 2.
    async fn migration_step(
        &self,
        tokens: &Arc<crate::trackers::tokens::TokenService>,
        daemon: &str,
        format: Option<u32>,
    ) -> Result<(), ApiError> {
        let internal =
            |e: &dyn std::fmt::Display| ApiError::new(ErrorCode::Internal, e.to_string());
        let (mut conversation, _) = self.welcome(daemon).await?;
        let start = ClientMsg::MigrationStart { req: REQ, format };
        let upload = match Self::github(&mut conversation, &start).await? {
            OperationResult::MigrationUpload { upload } => upload,
            _ => return Ok(()),
        };
        let migration_id = upload.migration_id.clone();
        let imported = {
            let (tokens, daemon) = (Arc::clone(tokens), daemon.to_owned());
            tokio::task::spawn_blocking(move || tokens.import_migration(&daemon, &upload))
                .await
                .map_err(|e| internal(&e))?
        };
        let ack = match imported {
            Ok(ack) => ack,
            Err(failure) => {
                tracing::warn!(daemon, %migration_id, error = %failure, "migration import failed");
                let failed = ClientMsg::MigrationFailed {
                    req: REQ,
                    migration_id,
                    code: "import_failed".to_owned(),
                };
                Self::github(&mut conversation, &failed).await?;
                return Err(ApiError::new(ErrorCode::Internal, failure.to_string()));
            }
        };
        match Self::github(
            &mut conversation,
            &ClientMsg::MigrationAck { req: REQ, ack },
        )
        .await?
        {
            OperationResult::MigrationComplete { migration_id: done } if done == migration_id => {}
            _ => return Err(ApiError::new(ErrorCode::Internal, "no migration complete")),
        }
        {
            let (tokens, daemon, id) =
                (Arc::clone(tokens), daemon.to_owned(), migration_id.clone());
            tokio::task::spawn_blocking(move || tokens.confirm_migration(&daemon, &id))
                .await
                .map_err(|e| internal(&e))?
                .map_err(|e| ApiError::new(ErrorCode::Internal, e.to_string()))?;
        }
        let confirmed = ClientMsg::MigrationConfirmed {
            req: REQ,
            migration_id,
        };
        Self::github(&mut conversation, &confirmed).await?;
        Ok(())
    }

    /// The daemon's label mapping, after replacing it when `entries` is `Some` (#2061 M5c2).
    async fn mapping(
        &self,
        daemon: &str,
        entries: Option<&[LabelTypeEntry]>,
    ) -> Result<Vec<LabelTypeEntry>, ApiError> {
        let (mut conversation, _) = self.welcome(daemon).await?;
        let ask = match entries {
            None => ClientMsg::LabelMappingGet { req: REQ },
            Some(entries) => ClientMsg::LabelMappingSet {
                req: REQ,
                entries: entries.to_vec(),
            },
        };
        match Self::github(&mut conversation, &ask).await? {
            OperationResult::LabelMapping { entries } => Ok(entries),
            _ => Err(ApiError::new(ErrorCode::Internal, "no label mapping")),
        }
    }

    /// The daemon's start script, after replacing it when `change` is `Some` (#2061 M6a3b).
    async fn startup_script_of(
        &self,
        daemon: &str,
        change: Option<Option<&StartupScriptForm>>,
    ) -> Result<(bool, Option<StartupScriptForm>), ApiError> {
        // An offline daemon is unreachable; an older one would not decode the request, so it is
        // refused before any conversation is opened.
        self.online(daemon)?;
        if !self.announced(daemon, micold_daemon::platform::startup_edit::CAPABILITY) {
            return Err(ApiError::refused(
                "unsupported",
                "this daemon is too old to edit its start script",
            ));
        }
        let (mut conversation, _) = self.welcome(daemon).await?;
        let ask = match change {
            None => ClientMsg::StartupScriptGet { req: REQ },
            Some(script) => ClientMsg::StartupScriptSet {
                req: REQ,
                script: script.cloned(),
            },
        };
        match Self::github(&mut conversation, &ask).await? {
            OperationResult::StartupScript { editable, script } => Ok((editable, script)),
            _ => Err(ApiError::new(ErrorCode::Internal, "no start script")),
        }
    }

    /// One state-area request to online `daemon` (#2460): refused before any conversation when
    /// the daemon would not decode it. The daemon's `Busy` is `occupied` (M2's binding), its
    /// `NotFound` is `area_missing`.
    async fn coordinator_area_of(
        &self,
        daemon: &str,
        mut ask: crate::coordination::coordinator_runtime::AreaAsk,
    ) -> Result<OperationResult, ApiError> {
        self.online(daemon)?;
        if !self.announced(
            daemon,
            micold_core::coordination::work_order::CAP_COORDINATOR_AREA,
        ) {
            return Err(ApiError::refused(
                "daemon_too_old",
                "this daemon is too old to hold a coordinator's state area",
            ));
        }
        if let crate::coordination::coordinator_runtime::AreaAsk::Start { picks, .. } = &mut ask {
            *picks = self.sendable(daemon, std::mem::take(picks));
        }
        let (mut conversation, _) = self.welcome(daemon).await?;
        Self::operation_with(
            &mut conversation,
            &ask.into_message(REQ),
            COORDINATOR_AREA_DEADLINE,
            |kind, _| match kind {
                ErrorKind::Busy => "occupied".into(),
                ErrorKind::NotFound => "area_missing".into(),
                other => refusal_reason(other),
            },
        )
        .await
    }

    /// [`LinkDirectory::provision_workspace`]: refused before any conversation when the daemon
    /// would not decode the request; the daemon's `Refused` reasons (`harness_missing`,
    /// `provision_failed`) and `Busy` (`occupied`) come back as their own codes.
    async fn provision_workspace_of(
        &self,
        daemon: &str,
        mut ask: super::link_start::WorkspaceAsk,
    ) -> Result<OperationResult, ApiError> {
        self.online(daemon)?;
        if ![CAP_WORKSPACE_PROVISION, CAP_WORKSPACE_ACCESS]
            .iter()
            .all(|needed| self.announced(daemon, needed))
        {
            return Err(ApiError::refused(
                "daemon_too_old",
                "this daemon is too old to lay out a workspace of several repositories",
            ));
        }
        ask.picks = self.sendable(daemon, std::mem::take(&mut ask.picks));
        let (mut conversation, catalog) = self.welcome(daemon).await?;
        // Held until the daemon has them, as for a location (#2780).
        let _no_change = self.shared.token_changes.read().await;
        let access = match &self.working_for {
            Some(project) => {
                let labels = ask
                    .worktrees
                    .iter()
                    .map(|(label, _)| label.clone())
                    .collect();
                let access = self.workspace_access(project, &ask.unit, labels).await?;
                let handed = access.as_ref().map(token_names).unwrap_or_default();
                self.audit_handed(project, handed).await;
                access
            }
            None => None,
        };
        for (_, at) in &mut ask.worktrees {
            *at = worktree_path(at, |project| {
                let listed = catalog.projects.iter().find(|p| project_id(p) == project);
                listed.map(|p| p.path.clone())
            })?;
        }
        Self::operation_with(
            &mut conversation,
            &ask.into_message(REQ, access),
            COORDINATOR_AREA_DEADLINE,
            |kind, _| match kind {
                ErrorKind::Busy => "occupied".into(),
                other => refusal_reason(other),
            },
        )
        .await
    }

    /// The answer of `daemon` to one message about its hold; `None` when it knows none.
    async fn of_hold(
        &self,
        daemon: &str,
        request: ClientMsg,
    ) -> Result<Option<OperationResult>, ApiError> {
        self.online(daemon)?;
        if !self.announced(
            daemon,
            micold_core::coordination::work_order::CAP_WORKER_HOLD,
        ) {
            return Ok(None);
        }
        let (mut conversation, _) = self.welcome(daemon).await?;
        let answer = Self::operation(&mut conversation, &request, HOLD_DEADLINE).await;
        answer.map(Some)
    }

    /// [`LinkDirectory::check_unsaved_work`], without its bound.
    async fn check_unsaved_work_of(
        &self,
        daemon: &str,
        repositories: Vec<(String, String)>,
        saved: Vec<String>,
    ) -> UnsavedWork {
        if self.online(daemon).is_err() {
            return UnsavedWork::unknown(Why::Offline);
        }
        if !self.announced(
            daemon,
            micold_core::coordination::work_order::CAP_UNSAVED_WORK,
        ) {
            return UnsavedWork::unknown(Why::NotSupported);
        }
        let asked = async {
            let (mut conversation, catalog) = self.welcome(daemon).await?;
            for (_, project) in &repositories {
                find_project(&catalog, project)?;
            }
            // One without a remote too: it may have been removed. The daemon answers for a folder
            // that is no repository that it could not be read.
            let clones = catalog.projects.iter().filter(|p| p.area.is_none());
            let labelled = clones.map(|p| {
                let id = project_id(p);
                let label = repositories.iter().find(|(_, project)| *project == id);
                let label =
                    label.map_or_else(|| p.display_name.clone(), |(label, _)| label.clone());
                (label, p.path.to_string_lossy().into_owned())
            });
            let repositories: Vec<_> = labelled.collect();
            if repositories.is_empty() {
                // It listed nothing yet, or lost its list: that says nothing of what is there.
                return Ok(OperationResult::UnsavedWork(UnsavedWork::unknown(
                    Why::GitFailed,
                )));
            }
            let request = ClientMsg::CheckUnsavedWork {
                req: REQ,
                repositories,
                saved,
            };
            let reason = |kind, _| refusal_reason(kind);
            Self::operation_with(&mut conversation, &request, UNSAVED_DEADLINE, reason).await
        };
        match asked.await {
            Ok(OperationResult::UnsavedWork(work)) => work,
            Ok(_) => UnsavedWork::unknown(Why::GitFailed),
            Err(error) => {
                tracing::warn!(daemon, ?error, "the unsaved work was not read");
                UnsavedWork::unknown(match self.online(daemon) {
                    Ok(_) => Why::GitFailed,
                    Err(_) => Why::Offline,
                })
            }
        }
    }

    /// The access of unit `unit`'s session over the repositories `labels` of project `identity`;
    /// `None` without a token store.
    async fn workspace_access(
        &self,
        identity: &str,
        unit: &str,
        labels: Vec<String>,
    ) -> Result<Option<WorkspaceAccess>, ApiError> {
        let Some(tokens) = self.tokens.clone() else {
            return Ok(None);
        };
        let task = TaskId::for_location(&format!("workspace-{unit}"));
        let identity = identity.to_owned();
        let internal =
            |e: &dyn std::fmt::Display| ApiError::new(ErrorCode::Internal, e.to_string());
        tokio::task::spawn_blocking(move || tokens.workspace_access(&identity, &labels, task))
            .await
            .map_err(|e| internal(&e))?
            .map(Some)
            .map_err(|e| internal(&e))
    }

    /// Audit that the tokens `names` of project `identity` were handed over (FR-016).
    async fn audit_handed(&self, identity: &str, names: Vec<String>) {
        let Some(tokens) = self.tokens.clone().filter(|_| !names.is_empty()) else {
            return;
        };
        let (actor, identity) = (self.actor.clone(), identity.to_owned());
        let written = tokio::task::spawn_blocking(move || {
            for name in &names {
                tokens.audit(&actor, crate::workspaces::projects::HANDED, name, &identity);
            }
        });
        if let Err(error) = written.await {
            tracing::warn!(%error, "a hand-over was not audited");
        }
    }

    /// The stored units and the registry's rows.
    async fn units_and_projects(&self) -> Option<(Vec<StoredUnit>, Vec<ProjectRow>)> {
        let tokens = self.tokens.clone()?;
        let read = move || {
            let units = tokens.units.units();
            units.and_then(|units| Ok((units, tokens.projects.list()?)))
        };
        let read = tokio::task::spawn_blocking(read).await.ok()?;
        read.inspect_err(|error| tracing::warn!(%error, "the units were not read"))
            .ok()
    }

    /// Hand the sessions over several repositories their access again (#2816, FR-013): those on
    /// `daemon`, which restarted, or those of `project`, whose settings changed, or all, when a
    /// token changed. What a session holds is derived from its unit (research R5), whose work may be
    /// over while the session goes on; a daemon that no longer has the session says so and holds
    /// nothing.
    pub(crate) async fn hold_workspaces(&self, daemon: Option<&str>, project: Option<&str>) {
        let Some((units, rows)) = self.units_and_projects().await else {
            return;
        };
        for unit in last_of_each_root(units) {
            let wanted = daemon.is_none_or(|d| d == unit.daemon)
                && project.is_none_or(|p| p == unit.record.project);
            if !wanted || !self.announced(&unit.daemon, CAP_WORKSPACE_ACCESS) {
                continue;
            }
            let held = past_a_cut_link(HOLD_TRIES, || self.hold_workspace(&unit, &rows)).await;
            let Err(error) = held else { continue };
            if error.reason.as_deref() == Some(GONE) {
                tracing::debug!(daemon = %unit.daemon, project = %unit.record.project, "a session over several repositories is gone");
                continue;
            }
            tracing::warn!(daemon = %unit.daemon, project = %unit.record.project, error = %error.message, "a session over several repositories was not handed its access");
        }
    }

    /// Send `unit`'s `WorkspaceHold`; a unit over one repository has none.
    async fn hold_workspace(&self, unit: &StoredUnit, rows: &[ProjectRow]) -> Result<(), ApiError> {
        let session = unit.session_id.as_deref().and_then(|s| s.parse().ok());
        let (Some(workspace), Some(session)) = (&unit.workspace, session) else {
            return Ok(());
        };
        let project = &unit.record.project;
        let name = root_name(&unit_key(project, &unit.record.worktree));
        let (mut conversation, catalog) = self.welcome(&unit.daemon).await?;
        let _no_change = self.shared.token_changes.read().await;
        let labels = workspace.sources.iter().map(|(label, _)| label.clone());
        let Some(access) = self
            .workspace_access(project, &name, labels.collect())
            .await?
        else {
            return Ok(());
        };
        // A daemon that restarted lists no project yet; the registry knows where it keeps them.
        let path_of = |id: &str| {
            let listed = catalog.projects.iter().find(|p| project_id(p) == id);
            let placed = || {
                let identity = id.strip_prefix(&format!("{}:", unit.daemon))?;
                let row = rows.iter().find(|row| row.identity == identity)?;
                let on = row.placements.iter().find(|(on, _)| *on == unit.daemon)?;
                Some(std::path::PathBuf::from(&on.1))
            };
            listed.map(|p| p.path.clone()).or_else(placed)
        };
        let mut worktrees = workspace.sources.clone();
        for (_, at) in &mut worktrees {
            *at = worktree_path(at, path_of)?;
        }
        let handed = token_names(&access);
        let hold = ClientMsg::WorkspaceHold {
            req: REQ,
            unit: name,
            session: SessionId::from_uuid(session),
            worktrees,
            harness: workspace.harness.clone().unwrap_or_default(),
            access,
        };
        let held = Self::operation(&mut conversation, &hold, COORDINATOR_AREA_DEADLINE).await;
        let gone = |error: &ApiError| error.reason.as_deref() == Some(GONE);
        // A daemon that did not answer may hold them.
        if !held.as_ref().is_err_and(gone) {
            self.audit_handed(project, handed).await;
        }
        held.map(drop)
    }

    /// [`LinkDirectory::restore_coordinator_area`]: each part is a request of its own on one
    /// conversation, so no frame holds the link past its deadline (review A M4 F1); an answer other
    /// than the part's acknowledgement ends it.
    async fn restore_area_of(
        &self,
        daemon: &str,
        restore: crate::coordination::coordinator_hooks::AreaRestore,
    ) -> Result<OperationResult, ApiError> {
        self.online(daemon)?;
        if !self.announced(
            daemon,
            micold_core::coordination::work_order::CAP_COORDINATOR_AREA_RESTORE,
        ) {
            return Err(ApiError::refused(
                "daemon_too_old",
                "this daemon is too old to restore a coordinator's state area",
            ));
        }
        let (mut conversation, _) = self.welcome(daemon).await?;
        let mut last = None;
        for part in restore.into_messages(
            REQ,
            micold_daemon::fleet::orchestrator_link::area_backup::PART,
        ) {
            let answer = Self::operation_with(
                &mut conversation,
                &part,
                COORDINATOR_AREA_DEADLINE,
                |kind, _| match kind {
                    ErrorKind::InvalidInput => "bundle_invalid".into(),
                    other => refusal_reason(other),
                },
            )
            .await?;
            if matches!(answer, OperationResult::CoordinatorAreaRestored { .. }) {
                return Ok(answer);
            }
            last = Some(answer);
        }
        Err(ApiError::new(
            ErrorCode::Internal,
            format!("the daemon did not restore the area: {last:?}"),
        ))
    }

    /// Run `daemon`'s Claude sign-in check now and return its report (#1952, FR-011). A daemon
    /// that does not announce `claude-state/1` is refused: it would not decode the request.
    async fn claude_state_of(
        &self,
        daemon: &str,
    ) -> Result<micold_core::sessions::claude_state::ClaudeStateReport, ApiError> {
        let id = self.online(daemon)?;
        if !self.announced(
            daemon,
            micold_core::coordination::work_order::CAP_CLAUDE_STATE,
        ) {
            return Err(ApiError::refused(
                "unsupported",
                "this daemon is too old to report its Claude state",
            ));
        }
        let mut conversation = Conversation::open(&self.shared, &id).map_err(missing)?;
        within(CLAUDE_CHECK_DEADLINE, conversation.refresh_claude_state()).await
    }

    /// Forget `daemon`'s upgrade notice, in the store when there is one (#2175, FR-046).
    async fn dismiss_notice(&self, daemon: &str) -> Result<(), ApiError> {
        let (shared, daemon) = (Arc::clone(&self.shared), daemon.to_owned());
        kept_setup(move || shared.dismiss_env_notice(&daemon)).await
    }

    /// The daemon-wide environment allowlist of `daemon`, after replacing it when `change` is
    /// `Some` (#2175, FR-045).
    async fn env_allowlist_of(
        &self,
        daemon: &str,
        change: Option<&[String]>,
    ) -> Result<(bool, Vec<String>), ApiError> {
        // The refusal is the project allowlist's, before any daemon is asked.
        if let Some(names) = change {
            micold_core::sessions::session_env::normalize_allowlist(names).map_err(|refusal| {
                let code = match refusal {
                    micold_core::sessions::session_env::NameRefusal::Reserved(_) => {
                        ErrorCode::EnvReserved
                    }
                    micold_core::sessions::session_env::NameRefusal::Invalid(_) => {
                        ErrorCode::EnvNameInvalid
                    }
                };
                ApiError::new(code, refusal.to_string())
            })?;
        }
        self.online(daemon)?;
        if !self.announced(
            daemon,
            micold_core::coordination::work_order::CAP_SESSION_ENV,
        ) {
            return Err(ApiError::refused(
                "unsupported",
                "this daemon is too old to edit its environment allowlist",
            ));
        }
        let (mut conversation, _) = self.welcome(daemon).await?;
        let ask = match change {
            None => ClientMsg::EnvAllowlistGet { req: REQ },
            Some(names) => ClientMsg::EnvAllowlistSet {
                req: REQ,
                names: names.to_vec(),
            },
        };
        match Self::github(&mut conversation, &ask).await? {
            OperationResult::EnvAllowlist { editable, names } => Ok((editable, names)),
            _ => Err(ApiError::new(
                ErrorCode::Internal,
                "no environment allowlist",
            )),
        }
    }

    /// The settings of online `daemon`, from a `Welcome` of its own.
    async fn settings(&self, daemon: &str) -> Result<Settings, ApiError> {
        let id = self.online(daemon)?;
        let mut conversation = Conversation::open(&self.shared, &id).map_err(missing)?;
        let settings = within(LIST_DEADLINE, conversation.welcome_settings()).await?;
        Ok(web_settings(&settings))
    }

    /// The default prompt template of online `daemon`, from a `Welcome` of its own, rendered for
    /// the worktree `location` names: the facts its directory name and branch carry, as the
    /// daemon's MCP tools read them, and `issue_title` (#2061 M6c3, 1161 FR-011, FR-014). The
    /// project root names no worktree: its facts are empty but the title.
    async fn prefill(
        &self,
        daemon: &str,
        project: &str,
        location: &str,
        issue_title: Option<&str>,
        issue_body: Option<&str>,
    ) -> Result<Option<String>, ApiError> {
        let (conversation, catalog) = self.welcome(daemon).await?;
        let (found, dir, worktree) = find_location(&catalog, project, location)?;
        let identity = found.identity.as_str().to_owned();
        let branch = worktree
            .and_then(|w| w.branch.as_deref())
            .unwrap_or_default();
        let mut facts = match worktree {
            Some(_) => WorktreeFacts::for_worktree(dir, branch),
            None => WorktreeFacts::default(),
        };
        facts.issue_title = issue_title.unwrap_or_default().to_owned();
        facts.issue_body = issue_body.unwrap_or_default().to_owned();
        // #2277 (FR-017): the project's own default prompt replaces the daemon-wide one when set.
        let own = self.project_prompt(identity).await;
        let template = own.as_deref().unwrap_or_else(|| {
            conversation
                .welcomed()
                .map(|(_, settings)| settings.default_prompt_template.as_str())
                .unwrap_or_default()
        });
        Ok(render_text(template, &facts))
    }

    /// The default prompt stored for project `identity` in the registry (#2277, FR-017): `None`
    /// when none is set, there is no store, or the store fails (logged), so the daemon-wide
    /// template applies.
    async fn project_prompt(&self, identity: String) -> Option<String> {
        let store = self.shared.token_store().cloned()?;
        let rows = tokio::task::spawn_blocking(move || store.projects.list()).await;
        match rows {
            Ok(Ok(rows)) => rows
                .into_iter()
                .find(|row| row.identity == identity)
                .and_then(|row| row.default_prompt),
            _ => {
                tracing::warn!("a project's default prompt was not read; the daemon's applies");
                None
            }
        }
    }

    /// The plan usage of online `daemon`, from a `Welcome` of its own: the windows still current,
    /// none while plan usage is off (#2061 M6c2).
    async fn plan_usage(&self, daemon: &str) -> Result<Option<PlanUsage>, ApiError> {
        let id = self.online(daemon)?;
        let mut conversation = Conversation::open(&self.shared, &id).map_err(missing)?;
        let (reading, settings) = within(LIST_DEADLINE, conversation.welcome_plan_usage()).await?;
        Ok(web_plan_usage(
            reading.filter(|_| settings.plan_usage_enabled),
            settings.plan_usage_warn_percent,
            micold_daemon::platform::state::unix_secs(),
        ))
    }

    /// The start script of online `daemon`, from its `config` section (#2061 M6a3).
    async fn startup(&self, daemon: &str) -> Result<StartupState, ApiError> {
        let (mut conversation, _) = self.welcome(daemon).await?;
        conversation
            .send(&ClientMsg::ConfigRequest { req: REQ })
            .map_err(missing)?;
        let status = within(
            LIST_DEADLINE,
            answer(&mut conversation, |msg| match msg {
                DaemonMsg::Config { req: REQ, status } => Some(status),
                _ => None,
            }),
        )
        .await?;
        Ok(startup_state(status.as_ref()))
    }

    /// One `SettingsSet` with the named changes, then the settings a fresh `Welcome` carries.
    async fn update(&self, daemon: &str, change: &SettingsChange) -> Result<Settings, ApiError> {
        if *change == SettingsChange::default() {
            return self.settings(daemon).await;
        }
        // A template that does not parse is refused before the daemon stores it (1161 FR-005): one
        // parser, `PromptTemplate::parse`, decides; empty clears it and always parses.
        if let Some(Err(e)) = change
            .default_prompt_template
            .as_deref()
            .map(micold_core::sessions::prompt_template::PromptTemplate::parse)
        {
            use micold_core::sessions::prompt_template::TemplateError;
            let reason = match e {
                TemplateError::Unknown(_) => "unknown_placeholder",
                TemplateError::Unbalanced => "unbalanced_brace",
            };
            return Err(ApiError::refused(reason, e.to_string()));
        }
        let (mut conversation, _) = self.welcome(daemon).await?;
        let set = ClientMsg::SettingsSet {
            req: REQ,
            env_include_enabled: change.env_include_enabled,
            env_include_script_path: change.env_include_script_path.clone(),
            env_include_timeout_secs: change.env_include_timeout_secs,
            default_prompt_template: change.default_prompt_template.clone(),
            save_terminal_history: change.save_terminal_history,
            pr_status_enabled: change.pull_requests,
            worktree_guard_enabled: change.worktree_guard,
            jira_enabled: change.jira,
            jira_connection: None,
            github_issues_enabled: change.github_issues,
            jira_base_url: None,
        };
        Self::operation(&mut conversation, &set, LIST_DEADLINE).await?;
        drop(conversation);
        self.settings(daemon).await
    }

    async fn reviews(&self, daemon: &str, project: &str) -> Result<ReviewListing, ApiError> {
        use micold_core::platform::protocol::messages as wire;
        let (mut conversation, catalog) = self.welcome(daemon).await?;
        let found = find_project(&catalog, project)?;
        // Issue rows only for *GitHub issues* (#2341); pull request rows whatever the tracker.
        let from = match self.effective_tracker(&found.identity).await? {
            EffectiveTracker::Daemon => Issues::DaemonSwitch,
            EffectiveTracker::Registry { tracker, .. } => match tracker.kind {
                TrackerKind::GithubIssues => Issues::Tracker(tracker.github.repository),
                TrackerKind::Jira | TrackerKind::None => Issues::Off,
            },
        };
        let ask = ClientMsg::ReviewStatus {
            req: REQ,
            project: found.path.clone(),
        };
        let OperationResult::ReviewStatus {
            rows,
            pull_requests,
            issues,
        } = self
            .github_read_issues(&mut conversation, &ask, from)
            .await?
        else {
            return Err(ApiError::new(ErrorCode::Internal, "no review status"));
        };
        let pull_request = |pr: wire::PullRequestRow| PullRequest {
            number: pr.number,
            title: pr.title,
            url: pr.url,
            state: match pr.state {
                wire::PullRequestState::Open => PullRequestState::Open,
                wire::PullRequestState::Draft => PullRequestState::Draft,
                wire::PullRequestState::Merged => PullRequestState::Merged,
                wire::PullRequestState::Closed => PullRequestState::Closed,
            },
            checks: match pr.checks {
                wire::ChecksState::None => ChecksState::None,
                wire::ChecksState::Pending => ChecksState::Pending,
                wire::ChecksState::Passing => ChecksState::Passing,
                wire::ChecksState::Failing => ChecksState::Failing,
            },
            review: match pr.review {
                wire::ReviewDecision::None => ReviewDecision::None,
                wire::ReviewDecision::Approved => ReviewDecision::Approved,
                wire::ReviewDecision::ChangesRequested => ReviewDecision::ChangesRequested,
                wire::ReviewDecision::ReviewRequired => ReviewDecision::ReviewRequired,
            },
            conflict: pr.conflict,
        };
        let rows = rows
            .into_iter()
            .map(|row| LocationReview {
                location: location_id(project, Some(&row.dir_name)),
                branch: row.branch,
                pull_request: row.pull_request.map(pull_request),
                issue: row.issue.map(|i| IssueStatus {
                    number: i.number,
                    open: i.open,
                }),
            })
            .collect();
        Ok((rows, pull_requests, issues))
    }

    /// The conversation and the worktree directory of `location` (`project#dir`, empty = root),
    /// refused `not_found` for a location the daemon's catalog does not list (#2098).
    async fn changes_location(
        &self,
        daemon: &str,
        project: &str,
        location: &str,
    ) -> Result<(Conversation, std::path::PathBuf, Option<String>), ApiError> {
        let (conversation, catalog) = self.welcome(daemon).await?;
        let (found, dir, _) = find_location(&catalog, project, location)?;
        let worktree = (!dir.is_empty()).then(|| dir.to_owned());
        Ok((conversation, found.path.clone(), worktree))
    }

    async fn changes(
        &self,
        daemon: &str,
        project: &str,
        location: &str,
    ) -> Result<ChangeListing, ApiError> {
        use micold_core::platform::protocol::messages as wire;
        let (mut conversation, path, worktree) =
            self.changes_location(daemon, project, location).await?;
        let ask = ClientMsg::ChangeList {
            req: REQ,
            project: path,
            worktree,
        };
        let OperationResult::ChangeList {
            branch,
            base,
            ahead,
            behind,
            files,
            total,
            omitted,
        } = Self::github(&mut conversation, &ask).await?
        else {
            return Err(ApiError::new(ErrorCode::Internal, "no change list"));
        };
        let base = match base {
            wire::ChangeBase::MergeBase { branch } => ChangeBase::MergeBase { branch },
            wire::ChangeBase::Unknown { reason } => ChangeBase::Unknown {
                reason: match reason {
                    wire::ChangeBaseUnknown::NoDefaultBranch => ChangeBaseUnknown::NoDefaultBranch,
                    wire::ChangeBaseUnknown::NoCommonHistory => ChangeBaseUnknown::NoCommonHistory,
                },
            },
            wire::ChangeBase::Head => ChangeBase::Head,
        };
        let files = files.into_iter().map(web_file).collect();
        Ok(ChangeListing {
            branch,
            base,
            ahead,
            behind,
            files,
            total,
            omitted,
        })
    }

    /// The files of `project`'s pull request `pr`, from the daemon's `PrChanges` (#2061 M5e5).
    async fn pr_changes(
        &self,
        daemon: &str,
        project: &str,
        pr: u64,
    ) -> Result<PrChangeListing, ApiError> {
        if pr == 0 {
            return Err(ApiError::refused("invalid_input", "pull request 0"));
        }
        let (mut conversation, path) = self.project(daemon, project).await?;
        let (files, total, omitted, _) = self.pr_read(&mut conversation, &path, pr).await?;
        Ok((files.into_iter().map(web_file).collect(), total, omitted))
    }

    /// Pull request `pr`'s change ids, with whether they cover every file of it (#2061 M5e5).
    async fn pr_ids(
        &self,
        conversation: &mut Conversation,
        project: &std::path::Path,
        pr: u64,
    ) -> Result<review_relay::PrIds, ApiError> {
        let (_, _, omitted, ids) = self.pr_read(conversation, project, pr).await?;
        Ok(review_relay::PrIds {
            ids,
            complete: omitted == 0,
        })
    }

    /// The daemon's `PrChanges` answer for pull request `pr`: files, total, omitted, ids.
    async fn pr_read(
        &self,
        conversation: &mut Conversation,
        project: &std::path::Path,
        pr: u64,
    ) -> Result<
        (
            Vec<micold_core::platform::protocol::messages::ChangedFile>,
            u32,
            u32,
            review_relay::ChangeIds,
        ),
        ApiError,
    > {
        let ask = ClientMsg::PrChanges {
            req: REQ,
            project: project.to_path_buf(),
            number: pr,
        };
        let OperationResult::PrChanges {
            files,
            total,
            omitted,
            ids,
        } = self.github_read(conversation, &ask).await?
        else {
            return Err(ApiError::new(ErrorCode::Internal, "no pull request files"));
        };
        let ids = ids.into_iter().map(|f| (f.path, f.change)).collect();
        Ok((files, total, omitted, ids))
    }

    /// A location's review entry, after `action` (#2061 M5e2, M5e3). The action and the read
    /// share one conversation, so the answer is what the daemon holds after it.
    async fn review(
        &self,
        daemon: &str,
        project: &str,
        location: &str,
        action: ReviewAction<'_>,
    ) -> Result<ReviewEntry, ApiError> {
        let (mut conversation, path, worktree) =
            self.changes_location(daemon, project, location).await?;
        let worktree_dir = worktree.clone().unwrap_or_default();
        let edit = |edit| ClientMsg::ReviewEdit {
            req: REQ,
            project: path.clone(),
            worktree_dir: worktree_dir.clone(),
            edit,
        };
        let mut ids = None;
        let mut pr_ids = BTreeMap::new();
        let ask = match action {
            ReviewAction::Read => None,
            ReviewAction::Edit(e) => Some(edit(review_relay::wire_edit(e)?)),
            ReviewAction::SetReviewed(file) => {
                // A malformed path or pull request is refused before any read, and so is a pull
                // request's mark on the project root, which has none (the daemon's W18).
                let unmark = review_relay::set_reviewed(file.path, file.pr, None)?;
                if file.pr.is_some() && file.reviewed && worktree.is_none() {
                    return Err(ApiError::refused(
                        "invalid_input",
                        "the project root has no pull request to mark files of",
                    ));
                }
                let change = if file.reviewed {
                    let read = match file.pr {
                        None => review_relay::PrIds {
                            ids: Self::change_ids(&mut conversation, &path, &worktree).await?,
                            complete: true,
                        },
                        Some(pr) => self.pr_ids(&mut conversation, &path, pr).await?,
                    };
                    let change = match read.ids.get(file.path) {
                        Some(change) => *change,
                        // Past the daemon's cap the file may be changed but has no id here.
                        None if !read.complete => {
                            return Err(ApiError::refused(
                                "not_listed",
                                format!("{} is past the pull request's listed files", file.path),
                            ))
                        }
                        None => {
                            return Err(ApiError::refused(
                                "not_changed",
                                format!("{} has no change to mark", file.path),
                            ))
                        }
                    };
                    match file.pr {
                        None => ids = Some(read.ids),
                        Some(pr) => {
                            pr_ids.insert(pr, read);
                        }
                    }
                    Some(change)
                } else {
                    None
                };
                Some(edit(match change {
                    Some(change) => review_relay::set_reviewed(file.path, file.pr, Some(change))?,
                    None => unmark,
                }))
            }
            ReviewAction::Send(pr) => {
                let pr = match pr {
                    None => None,
                    Some(number) => Some(
                        self.pr_head(&mut conversation, &path, &worktree, number)
                            .await?,
                    ),
                };
                Some(ClientMsg::ReviewSend {
                    req: REQ,
                    project: path.clone(),
                    worktree_dir: worktree_dir.clone(),
                    outdated: Vec::new(),
                    pr,
                })
            }
        };
        let acted = ask.is_some();
        if let Some(ask) = ask {
            Self::operation(&mut conversation, &ask, CREATE_DEADLINE).await?;
        }
        let ask = ClientMsg::ReviewRead {
            req: REQ,
            project: path.clone(),
            worktree_dir,
        };
        // After a stored change a failed read is not a refusal: the change stands.
        let stored = |e: ApiError| {
            ApiError::new(
                ErrorCode::Internal,
                format!("the change was stored but the review could not be read back: {e:?}"),
            )
        };
        let read = Self::operation(&mut conversation, &ask, CREATE_DEADLINE).await;
        let read = match read {
            Err(e) if acted => return Err(stored(e)),
            other => other?,
        };
        let OperationResult::Review {
            comments,
            sending,
            marks,
        } = read
        else {
            return Err(ApiError::new(ErrorCode::Internal, "no review entry"));
        };
        let ids = match ids {
            None if marks
                .iter()
                .any(|m| m.scope == micold_core::review::comment::Scope::WorkingTree) =>
            {
                // Unreadable change ids (a removed worktree, a git error) leave the marks'
                // currency unknown; the comments still read.
                match Self::change_ids(&mut conversation, &path, &worktree).await {
                    Ok(ids) => Some(ids),
                    Err(e) => {
                        tracing::warn!(?e, "review marks: change ids unreadable");
                        None
                    }
                }
            }
            ids => ids,
        };
        // One `PrChanges` read per pull request with a mark, within PR_MARKS_DEADLINE in all; an
        // unreadable one (GitHub refuses, status turned off, too slow) leaves its marks' currency
        // unknown (#2061 M5e5). A refusal is an answer, so the next read goes on; any other
        // failure stops them, as a late answer would be taken for the next one's.
        let prs: BTreeSet<u64> = marks
            .iter()
            .filter_map(|m| match m.scope {
                micold_core::review::comment::Scope::PullRequest(n) => Some(n),
                micold_core::review::comment::Scope::WorkingTree => None,
            })
            .filter(|n| !pr_ids.contains_key(n))
            .collect();
        let reads = async {
            for pr in prs {
                match self.pr_ids(&mut conversation, &path, pr).await {
                    Ok(read) => {
                        pr_ids.insert(pr, read);
                    }
                    Err(e) => {
                        tracing::warn!(?e, pr, "review marks: pull request ids unreadable");
                        if e.code != ErrorCode::Refused {
                            break;
                        }
                    }
                }
            }
        };
        if tokio::time::timeout(PR_MARKS_DEADLINE, reads)
            .await
            .is_err()
        {
            tracing::warn!("review marks: pull request ids not read in time");
        }
        Ok((
            comments.iter().map(review_relay::web_comment).collect(),
            sending,
            marks
                .iter()
                .map(|m| review_relay::web_mark(m, ids.as_ref(), &pr_ids))
                .collect(),
        ))
    }

    /// The daemon's `PrHead` for pull request `number` of the worktree's branch, as a send names
    /// it (#2061 M5e6b). The project root has no branch to ask about.
    async fn pr_head(
        &self,
        conversation: &mut Conversation,
        project: &std::path::Path,
        worktree: &Option<String>,
        number: u64,
    ) -> Result<micold_core::platform::protocol::messages::PrSend, ApiError> {
        if number == 0 {
            return Err(ApiError::refused("invalid_input", "pull request 0"));
        }
        let Some(worktree) = worktree else {
            return Err(ApiError::refused(
                "invalid_input",
                "the project root has no pull request",
            ));
        };
        let ask = ClientMsg::PrHead {
            req: REQ,
            project: project.to_path_buf(),
            worktree: worktree.clone(),
            number,
        };
        match self.github_read(conversation, &ask).await? {
            OperationResult::PrHead { pr } => Ok(pr),
            _ => Err(ApiError::new(ErrorCode::Internal, "no pull request head")),
        }
    }

    /// One file's diff of a pull request and its head, from the daemon's `PrFileDiff` (#2061
    /// M5e6b).
    async fn pr_diff(
        &self,
        daemon: &str,
        project: &str,
        location: &str,
        file: &PrFileRequest,
    ) -> Result<(FileDiff, PrHead), ApiError> {
        if file.pr == 0 {
            return Err(ApiError::refused("invalid_input", "pull request 0"));
        }
        let (mut conversation, path, worktree) =
            self.changes_location(daemon, project, location).await?;
        let Some(worktree) = worktree else {
            return Err(ApiError::refused(
                "invalid_input",
                "the project root has no pull request",
            ));
        };
        let ask = ClientMsg::PrFileDiff {
            req: REQ,
            project: path,
            worktree,
            number: file.pr,
            path: file.path.clone(),
            force_large: file.force_large,
        };
        let OperationResult::PrFileDiff { diff, pr } =
            self.github_read(&mut conversation, &ask).await?
        else {
            return Err(ApiError::new(
                ErrorCode::Internal,
                "no pull request file diff",
            ));
        };
        let state = match pr.state {
            micold_core::review::pull_request::BranchPrState::Open => PullRequestState::Open,
            micold_core::review::pull_request::BranchPrState::Draft => PullRequestState::Draft,
            micold_core::review::pull_request::BranchPrState::Merged => PullRequestState::Merged,
            micold_core::review::pull_request::BranchPrState::Closed => PullRequestState::Closed,
        };
        let head = PrHead {
            number: pr.number,
            title: pr.title,
            head_branch: pr.head_branch,
            state,
            head_commit: pr.current_head,
        };
        Ok((web_diff(diff), head))
    }

    /// The change id of every changed file of the location, by path (#2061 M5e3).
    async fn change_ids(
        conversation: &mut Conversation,
        project: &std::path::Path,
        worktree: &Option<String>,
    ) -> Result<review_relay::ChangeIds, ApiError> {
        let ask = ClientMsg::ChangeIds {
            req: REQ,
            project: project.to_path_buf(),
            worktree: worktree.clone(),
        };
        match Self::operation(conversation, &ask, CREATE_DEADLINE).await? {
            OperationResult::ChangeIds { ids } => {
                Ok(ids.into_iter().map(|f| (f.path, f.change)).collect())
            }
            _ => Err(ApiError::new(ErrorCode::Internal, "no change ids")),
        }
    }

    async fn diff(
        &self,
        daemon: &str,
        project: &str,
        location: &str,
        file: &FileDiffRequest,
    ) -> Result<FileDiff, ApiError> {
        let (mut conversation, path, worktree) =
            self.changes_location(daemon, project, location).await?;
        let ask = ClientMsg::ChangeDiff {
            req: REQ,
            project: path,
            worktree,
            path: file.path.clone(),
            from: file.from.clone(),
            force_large: file.force_large,
        };
        let OperationResult::ChangeDiff { diff } = Self::github(&mut conversation, &ask).await?
        else {
            return Err(ApiError::new(ErrorCode::Internal, "no file diff"));
        };
        Ok(web_diff(diff))
    }

    /// The directory is named from the branch (`naming::dir_name_from_branch`),
    /// so the new location's id is known before the feed shows it.
    async fn worktree(
        &self,
        daemon: &str,
        project: &str,
        branch: &str,
        from: &BranchSource,
    ) -> Result<String, ApiError> {
        let branch = branch.trim();
        let dir_name = micold_core::workspaces::naming::dir_name_from_branch(branch);
        if branch.is_empty() || dir_name.is_empty() {
            return Err(ApiError::refused(
                "invalid_branch",
                format!("no worktree can be named from the branch {branch:?}"),
            ));
        }
        let (mut conversation, catalog) = self.welcome(daemon).await?;
        let found = catalog
            .projects
            .iter()
            .find(|p| project_id(p) == project)
            .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("no project {project}")))?;
        self.send_setup(&mut conversation, daemon, project, &found.path)
            .await?;
        let mode = match from {
            BranchSource::New => CreateMode::NewBranch,
            BranchSource::Local => CreateMode::ReuseLocal,
            BranchSource::Remote(remote) => CreateMode::TrackRemote {
                remote: remote.clone(),
            },
        };
        // #2126 M5a (FR-019, FR-025): a daemon that takes work orders gets one built from the
        // registry; an older daemon is driven the old way.
        let (path, identity) = (found.path.clone(), found.identity.clone());
        let mut task = None;
        let mut sent = 0;
        let created = loop {
            let create = if self.takes_work_orders(daemon) {
                let request = OrderRequest {
                    task_id: task.clone().unwrap_or_else(TaskId::generate),
                    branch: branch.to_owned(),
                    mode: mode.clone(),
                    issue: None,
                    session: None,
                };
                let order = self.work_order(daemon, &identity, request).await?;
                if task.is_none() {
                    self.shared.tasks().begin(
                        daemon,
                        &order.task_id,
                        project,
                        &identity,
                        &path,
                        &dir_name,
                    );
                }
                task = Some(order.task_id.clone());
                ClientMsg::WorkOrder {
                    req: REQ,
                    project: path.clone(),
                    order: Box::new(order),
                }
            } else {
                ClientMsg::WorktreeCreate {
                    req: REQ,
                    project: path.clone(),
                    branch: branch.to_owned(),
                    dir_name: dir_name.clone(),
                    mode: mode.clone(),
                    session: None,
                }
            };
            let created = Self::operation(&mut conversation, &create, WORKTREE_DEADLINE).await;
            let cut = created.as_ref().is_err_and(link_was_cut);
            let Some(asked) = task.as_ref().filter(|_| cut && sent == 0) else {
                break created;
            };
            // #2126 M9 (FR-023): the link was cut before the daemon answered. The order is
            // idempotent: when the daemon comes back as a new process, the order is sent again
            // once, with a fresh token; any other end of the link is the answer.
            sent += 1;
            let Some(back) = self.await_restart(daemon, asked).await else {
                break created;
            };
            conversation = back;
            self.send_setup(&mut conversation, daemon, project, &path)
                .await?;
        };
        // The order is over: tell the daemon so, whatever came of it, in case it kept the task
        // (a lost answer, a failure it did not end), and forget the hand-over (FR-009).
        if let Some(task) = &task {
            let _ = conversation.send(&ClientMsg::EndTask {
                task_id: task.clone(),
            });
            self.shared.handovers().forget_task(daemon, task);
            self.shared.tasks().end(daemon, task);
        }
        let OperationResult::WorktreeCreated { dir_name, .. } = created? else {
            return Err(ApiError::new(ErrorCode::Internal, "no worktree created"));
        };
        Ok(location_id(project, Some(&dir_name)))
    }

    /// Delete the worktree `location` of `project` and its branch, stopping its sessions.
    async fn delete_worktree_at(
        &self,
        daemon: &str,
        project: &str,
        location: &str,
    ) -> Result<(), ApiError> {
        let dir_name = location
            .strip_prefix(project)
            .and_then(|rest| rest.strip_prefix('#'))
            .filter(|dir| !dir.is_empty())
            .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("no location {location}")))?
            .to_owned();
        let (mut conversation, catalog) = self.welcome(daemon).await?;
        let found = catalog
            .projects
            .iter()
            .find(|p| project_id(p) == project)
            .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("no project {project}")))?;
        let request = ClientMsg::WorktreeDelete {
            req: REQ,
            project: found.path.clone(),
            dir_name,
            stop_sessions: true,
            delete_branch: true,
        };
        Self::operation(&mut conversation, &request, WORKTREE_DEADLINE).await?;
        Ok(())
    }

    /// Wait up to [`RESTART_WAIT`] for `daemon` to come back as a new process while `task`'s
    /// order was pending, and open a conversation with it; `None` when it does not (#2126 M9).
    async fn await_restart(&self, daemon: &str, task: &TaskId) -> Option<Conversation> {
        let deadline = tokio::time::Instant::now() + RESTART_WAIT;
        while tokio::time::Instant::now() < deadline {
            if self.shared.tasks().take_resend(daemon, task) {
                return self.welcome(daemon).await.ok().map(|(c, _)| c);
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        None
    }

    /// The setup command kept for `project`: in the orchestrator's store when it has one (#2061
    /// M6a2b T219, so it outlives a restart of either side), else in memory.
    async fn held_setup(&self, daemon: &str, project: &str) -> Result<Option<String>, ApiError> {
        let Some(store) = self.tokens.clone() else {
            return Ok(self
                .setup_commands
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(&(daemon.to_owned(), project.to_owned()))
                .cloned());
        };
        let (daemon, project) = (daemon.to_owned(), project.to_owned());
        kept_setup(move || store.setups.get(&daemon, &project)).await
    }

    /// Keep `command` for `project`, or forget it when `None`, where [`Self::held_setup`] reads it.
    async fn keep_setup(
        &self,
        daemon: &str,
        project: &str,
        command: Option<&str>,
    ) -> Result<(), ApiError> {
        let Some(store) = self.tokens.clone() else {
            let mut held = self
                .setup_commands
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let key = (daemon.to_owned(), project.to_owned());
            match command {
                Some(command) => held.insert(key, command.to_owned()),
                None => held.remove(&key),
            };
            return Ok(());
        };
        let (daemon, project) = (daemon.to_owned(), project.to_owned());
        let command = command.map(str::to_owned);
        kept_setup(move || store.setups.set(&daemon, &project, command.as_deref())).await
    }

    /// The lock of `project`'s setup command on `daemon`.
    fn setup_lock(&self, daemon: &str, project: &str) -> SetupLock {
        Arc::clone(
            self.setup_locks
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .entry((daemon.to_owned(), project.to_owned()))
                .or_default(),
        )
    }

    /// Drop the lock of a forgotten project: the next use makes a new one.
    fn drop_setup_lock(&self, daemon: &str, project: &str) {
        self.setup_locks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&(daemon.to_owned(), project.to_owned()));
    }

    /// Remove the registry's placements on `daemon`; a failure is logged, and a revoked daemon's
    /// are swept at the next start.
    async fn unplace_daemon(&self, daemon: &str) {
        let Some(store) = self.shared.token_store().cloned() else {
            return;
        };
        let id = daemon.to_owned();
        let dropped = tokio::task::spawn_blocking(move || store.projects.drop_daemon(&id)).await;
        if !matches!(dropped, Ok(Ok(_))) {
            tracing::warn!(daemon, "a removed daemon's placements were not removed");
        }
    }

    /// Forget the setup commands kept for a forgotten daemon's projects, each under its project's
    /// lock, and drop those locks; a failure is logged.
    async fn forget_setups(&self, daemon: &str) {
        let locks: Vec<SetupLock> = self
            .setup_locks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .filter(|((d, _), _)| d == daemon)
            .map(|(_, lock)| Arc::clone(lock))
            .collect();
        let mut held = Vec::new();
        for lock in &locks {
            held.push(lock.lock().await);
        }
        self.setup_locks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|(d, _), _| d != daemon);
        self.setup_commands
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|(d, _), _| d != daemon);
        self.shared.tasks().forget_daemon(daemon);
        self.shared.handovers().forget_daemon(daemon);
        let Some(store) = self.tokens.clone() else {
            return;
        };
        let owned = daemon.to_owned();
        if let Err(e) = kept_setup(move || store.setups.forget_daemon(&owned)).await {
            tracing::warn!(daemon, error = %e.message, "a forgotten daemon's setup commands were not forgotten");
        }
        drop(held);
    }

    /// Give the daemon the command kept for `project`, so a run or a new worktree finds it after
    /// the daemon restarted. Keeping none sends nothing: the daemon's own command stands (it may
    /// have been set elsewhere); only an explicit `set_project_setup` clears it.
    async fn send_setup(
        &self,
        conversation: &mut Conversation,
        daemon: &str,
        project: &str,
        path: &std::path::Path,
    ) -> Result<(), ApiError> {
        let lock = self.setup_lock(daemon, project);
        let _one_at_a_time = lock.lock().await;
        // An unreadable store sends nothing: the daemon's own command stands, and a worktree is
        // still created.
        let held = self.held_setup(daemon, project).await.unwrap_or_else(|e| {
            tracing::warn!(daemon, project, error = %e.message, "the kept setup command was not read");
            None
        });
        let Some(command) =
            held.and_then(|text| micold_core::workspaces::setup::SetupCommand::parse(&text))
        else {
            return Ok(());
        };
        let set = ClientMsg::ProjectSetupSet {
            req: REQ,
            project: path.to_path_buf(),
            command: Some(command),
        };
        Self::operation(conversation, &set, LIST_DEADLINE).await?;
        Ok(())
    }

    async fn setup_of(
        &self,
        daemon: &str,
        project: &str,
        change: Option<Option<&str>>,
    ) -> Result<Option<String>, ApiError> {
        let Some(command) = change else {
            return self.held_setup(daemon, project).await;
        };
        let command = command.and_then(micold_core::workspaces::setup::SetupCommand::parse);
        // One change, send or forget of this project at a time, and the project looked up under
        // the lock, so a forget in flight is not undone.
        let lock = self.setup_lock(daemon, project);
        let _one_at_a_time = lock.lock().await;
        let (mut conversation, path) = self.project(daemon, project).await?;
        let kept = command.as_ref().map(|c| c.as_str().to_owned());
        let set = ClientMsg::ProjectSetupSet {
            req: REQ,
            project: path,
            command,
        };
        match kept.as_deref() {
            // A command is kept first: a timeout or a lost link leaves it kept, and the next run or
            // worktree sends it again.
            Some(text) => {
                self.keep_setup(daemon, project, Some(text)).await?;
                Self::operation(&mut conversation, &set, LIST_DEADLINE).await?;
            }
            // A clear follows the user's intent, whether or not the daemon's answer arrives: the
            // kept command is cleared either way, so nothing the user cleared is sent again
            // (#2061 D18). A refused clear is reported after the store is cleared.
            None => {
                let sent = Self::operation(&mut conversation, &set, LIST_DEADLINE).await;
                self.keep_setup(daemon, project, None).await?;
                sent?;
            }
        }
        Ok(kept)
    }

    async fn drive_setup_at(
        &self,
        daemon: &str,
        project: &str,
        location: &str,
        stop: bool,
    ) -> Result<(), ApiError> {
        let location = setup::location_of(project, location)
            .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("no location {location}")))?;
        let (mut conversation, path) = self.project(daemon, project).await?;
        let request = if stop {
            ClientMsg::SetupStop {
                req: REQ,
                project: path,
                location,
            }
        } else {
            self.send_setup(&mut conversation, daemon, project, &path)
                .await?;
            ClientMsg::SetupRun {
                req: REQ,
                project: path,
                location,
            }
        };
        Self::operation(&mut conversation, &request, LIST_DEADLINE).await?;
        Ok(())
    }

    async fn setup_follow(
        &self,
        daemon: &str,
        project: &str,
        location: &str,
        sink: mpsc::Sender<ServerMessage>,
    ) -> Result<OpenedSetup, ApiError> {
        let name = location;
        let location = setup::location_of(project, location)
            .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("no location {location}")))?;
        let (mut conversation, path) = self.project(daemon, project).await?;
        conversation
            .send(&ClientMsg::SetupOutputWatch {
                project: path.clone(),
                location: location.clone(),
                from_line: 0,
            })
            .map_err(missing)?;
        let opening = within(
            LIST_DEADLINE,
            setup::opening(&mut conversation, &path, &location),
        )
        .await?;
        let handle = setup::Relay {
            conversation,
            project: path,
            location,
            name: name.to_owned(),
            sink,
        }
        .spawn();
        let opened = ServerBody::SetupOpened {
            location: name.to_owned(),
            run: opening.run,
            first_line: opening.first_line,
            lines: opening.lines,
            dropped: opening.dropped,
        };
        Ok((opened, handle))
    }

    async fn read(
        &self,
        daemon: &str,
        project: &str,
        session: &str,
        raw: bool,
    ) -> Result<Vec<ContentEntry>, ApiError> {
        let not_found = || {
            ApiError::new(
                ErrorCode::NotFound,
                format!("no session {daemon}/{project}/{session}"),
            )
        };
        let id = WireDaemonId::new(daemon).map_err(|_| not_found())?;
        let health = self
            .shared
            .registry()
            .list()
            .into_iter()
            .find(|r| r.id == id)
            .map(|r| r.health)
            .ok_or_else(not_found)?;
        if health != Health::Online {
            return Err(missing(MissingReason::Offline));
        }
        let rows = tokio::time::timeout(
            LIST_DEADLINE,
            list::ask(&self.shared, &id, ListKind::Projects),
        )
        .await
        .unwrap_or(Err(MissingReason::Timeout))
        .map_err(missing)?;
        let ListRows::Projects(projects) = rows else {
            return Err(not_found());
        };
        let found = projects
            .into_iter()
            .find(|p| project_id(p) == project)
            .ok_or_else(not_found)?;
        let summary = found
            .sessions
            .iter()
            .find(|s| s.id.to_string() == session)
            .ok_or_else(not_found)?;
        if summary.kind.is_terminal() {
            return Err(terminal());
        }
        let request = ClientMsg::ReadStructuredEvents {
            project: found.path.clone(),
            session: summary.id,
            follow: false,
        };
        let answer = list::converse(&self.shared, &id, Some(request), |msg| match msg {
            DaemonMsg::StructuredEvents { events, .. } => Some(Ok(events)),
            DaemonMsg::StructuredEventsRefused { reason, .. } => Some(Err(reason)),
            _ => None,
        });
        match tokio::time::timeout(LIST_DEADLINE, answer).await {
            Err(_) => Err(missing(MissingReason::Timeout)),
            Ok(Err(reason)) => Err(missing(reason)),
            Ok(Ok(Err(StructuredReadRefusal::TerminalSession))) => Err(terminal()),
            Ok(Ok(Err(StructuredReadRefusal::NotFound))) => Err(not_found()),
            Ok(Ok(Ok(events))) => Ok(Transcriber::default().entries(&events, raw)),
        }
    }
}

impl LinkDirectory for InProcess {
    fn outbound_capped(&self, _daemon: &str) -> bool {
        self.shared.hub().link_capped()
    }

    fn outbound_ready_at(&self, daemon: &str) -> Option<std::time::Instant> {
        let daemon = micold_core::platform::protocol::routing::WireDaemonId::new(daemon).ok()?;
        self.shared.hub().outbound_ready_at(&daemon)
    }

    fn follows_issue_tracker(&self, daemon: &str) -> Option<bool> {
        self.shared
            .registry()
            .list()
            .into_iter()
            .find(|r| r.id.to_string() == daemon)
            .map(|r| micold_core::coordination::work_order::takes_issue_tracker(&r.capabilities))
    }

    fn github_token_store(&self) -> Option<Arc<crate::trackers::tokens::TokenService>> {
        self.tokens.clone()
    }

    fn enrollment_service(&self) -> Option<Arc<micold_core::access::enroll::EnrollmentService>> {
        self.shared.enrollment().cloned()
    }

    fn provisioning(&self) -> Option<Arc<super::provisioning::ProvisioningService>> {
        self.shared.provisioning().cloned()
    }

    fn coordinator_area<'a>(
        &'a self,
        daemon: &'a str,
        ask: crate::coordination::coordinator_runtime::AreaAsk,
    ) -> BoxFuture<'a, Result<OperationResult, ApiError>> {
        self.coordinator_area_of(daemon, ask).boxed()
    }

    fn provision_workspace<'a>(
        &'a self,
        daemon: &'a str,
        ask: super::link_start::WorkspaceAsk,
    ) -> BoxFuture<'a, Result<OperationResult, ApiError>> {
        self.provision_workspace_of(daemon, ask).boxed()
    }

    fn hold_worker<'a>(
        &'a self,
        daemon: &'a str,
    ) -> BoxFuture<'a, Result<Option<HoldAnswer>, ApiError>> {
        async move {
            let answer = self
                .of_hold(daemon, ClientMsg::WorkerHold { req: REQ })
                .await?;
            Ok(answer.and_then(|answer| match answer {
                OperationResult::WorkerHold(answer) => Some(answer),
                _ => None,
            }))
        }
        .boxed()
    }

    fn resume_worker<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, Result<(), ApiError>> {
        let go = ClientMsg::WorkerResume { req: REQ, go: true };
        async move { self.of_hold(daemon, go).await.map(|_| ()) }.boxed()
    }

    fn check_unsaved_work<'a>(
        &'a self,
        daemon: &'a str,
        repositories: Vec<(String, String)>,
        saved: Vec<String>,
    ) -> BoxFuture<'a, UnsavedWork> {
        let asked = self.check_unsaved_work_of(daemon, repositories, saved);
        async move {
            let answer = tokio::time::timeout(UNSAVED_DEADLINE, asked).await;
            answer.unwrap_or_else(|_| UnsavedWork::unknown(Why::TimedOut))
        }
        .boxed()
    }

    fn restore_coordinator_area<'a>(
        &'a self,
        daemon: &'a str,
        restore: crate::coordination::coordinator_hooks::AreaRestore,
    ) -> BoxFuture<'a, Result<OperationResult, ApiError>> {
        self.restore_area_of(daemon, restore).boxed()
    }

    fn enrollment_now(&self) -> u64 {
        self.shared.wall_secs()
    }

    fn list_daemon_details(&self) -> BoxFuture<'_, Result<Vec<DaemonDetail>, ApiError>> {
        async move {
            // The notices are in the store: read them off the runtime's thread.
            let shared = Arc::clone(&self.shared);
            let mut notices = tokio::task::spawn_blocking(move || shared.env_notices())
                .await
                .unwrap_or_default();
            let mut memory = self.shared.memories();
            let mut claude = self.shared.claude_states();
            let details: Vec<DaemonDetail> = self
                .shared
                .registry()
                .list()
                .iter()
                .map(|record| {
                    let mut detail = detail_of(record);
                    detail.env_notice = notices.remove(&detail.id).unwrap_or_default();
                    detail.memory = memory.remove(&detail.id);
                    // An older daemon never reports: absent, which a client shows as unknown.
                    let reports = detail
                        .capabilities
                        .iter()
                        .any(|c| c == micold_core::coordination::work_order::CAP_CLAUDE_STATE);
                    detail.claude_state = claude.remove(&detail.id).filter(|_| reports);
                    detail
                })
                .collect();
            crate::access::enroll_api::with_certs(
                self.enrollment_service(),
                details,
                self.enrollment_now(),
            )
            .await
        }
        .boxed()
    }

    fn unplace<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, ()> {
        self.unplace_daemon(daemon).boxed()
    }

    fn forget_daemon<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, Result<(), ApiError>> {
        async move {
            let id = self.known(daemon)?;
            match self.shared.update(|registry| registry.forget(&id)) {
                Forgotten::Removed => {
                    // Its parked routes end now, not at the resume window (#1730).
                    self.shared.hub().end_link(&id);
                    self.shared.facts().clear(id.as_str());
                    self.forget_setups(daemon).await;
                    self.unplace_daemon(daemon).await;
                    if let Err(e) = self.dismiss_notice(daemon).await {
                        tracing::warn!(daemon, error = %e.message, "a forgotten daemon's environment notice was not forgotten");
                    }
                    Ok(())
                }
                Forgotten::Unknown => Err(ApiError::new(
                    ErrorCode::NotFound,
                    format!("no daemon {daemon}"),
                )),
                Forgotten::Online => Err(ApiError::refused(
                    "daemon_online",
                    "a linked daemon is not forgotten: stop it or wait until it is offline",
                )),
            }
        }
        .boxed()
    }

    fn dismiss_env_notice<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, Result<(), ApiError>> {
        async move {
            self.known(daemon)?;
            self.dismiss_notice(daemon).await
        }
        .boxed()
    }

    fn daemon_env_allowlist<'a>(
        &'a self,
        daemon: &'a str,
        change: Option<&'a [String]>,
    ) -> BoxFuture<'a, Result<(bool, Vec<String>), ApiError>> {
        self.env_allowlist_of(daemon, change).boxed()
    }

    fn reconnect_daemon<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, Result<(), ApiError>> {
        async move {
            let id = self.known(daemon)?;
            // An offline daemon has no link to end: it dials by itself. A daemon just confirmed
            // but not yet registered with the hub has none to reset either; that window is
            // accepted (the answer is `ok`, the user presses Reconnect again), as the request
            // never promises a link existed.
            let _ = self.shared.hub().reset_link(&id);
            Ok(())
        }
        .boxed()
    }

    fn list(&self) -> BoxFuture<'_, Snapshot> {
        async move {
            let records = self.shared.registry().list();
            let merged =
                list::gather_watched(&self.shared, ListKind::Projects, Some(&self.watches)).await;
            let answered = match merged.rows {
                ListRows::Projects(rows) => rows,
                _ => Vec::new(),
            };
            // `None` when the store did not answer: the rows of the last list stay.
            let provisioned = match self.shared.provisioning() {
                Some(service) => service.rows().await.ok(),
                None => Some(Vec::new()),
            };
            // #2778 FR-001: the coordinators, read off the runtime's threads; `None` keeps the last.
            let coordinators = match LinkDirectory::github_token_store(self) {
                Some(tokens) => {
                    tokio::task::spawn_blocking(move || tokens.coordinator_views().ok())
                        .await
                        .ok()
                        .flatten()
                }
                None => Some(Vec::new()),
            };
            // #2992 FR-012: the default models of Settings; `None` keeps the last.
            let default_models = match LinkDirectory::github_token_store(self) {
                Some(tokens) => tokio::task::spawn_blocking(move || tokens.default_models().ok())
                    .await
                    .ok()
                    .flatten(),
                None => None,
            };
            // #2778 SC-014: each registry project's repositories; `None` keeps the last.
            let project_repositories = match LinkDirectory::github_token_store(self) {
                Some(tokens) => {
                    tokio::task::spawn_blocking(move || tokens.project_repository_views().ok())
                        .await
                        .ok()
                        .flatten()
                }
                None => Some(Vec::new()),
            };
            // #2778 M3 FR-032: the coordinators' questions; `None` keeps the last.
            let questions = match LinkDirectory::github_token_store(self) {
                Some(tokens) => {
                    tokio::task::spawn_blocking(move || tokens.question_views(None, None).ok())
                        .await
                        .ok()
                        .flatten()
                }
                None => Some(Vec::new()),
            };
            // #2778 M4 FR-020: the coordinators' children; `None` keeps the last.
            let children = match LinkDirectory::github_token_store(self) {
                Some(tokens) => tokio::task::spawn_blocking(move || tokens.child_views(None).ok())
                    .await
                    .ok()
                    .flatten(),
                None => Some(Vec::new()),
            };
            // #2778 M5 FR-064: the coordinators' queues; `None` keeps the last.
            let tasks = match LinkDirectory::github_token_store(self) {
                Some(tokens) => tokio::task::spawn_blocking(move || tokens.task_views(None).ok())
                    .await
                    .ok()
                    .flatten(),
                None => Some(Vec::new()),
            };
            // #2778 M6 FR-071: the coordinators' PR monitors; `None` keeps the last.
            let prs = match LinkDirectory::github_token_store(self) {
                Some(tokens) => tokio::task::spawn_blocking(move || tokens.pr_views(None).ok())
                    .await
                    .ok()
                    .flatten(),
                None => Some(Vec::new()),
            };
            // #2814: the boards of the registry's projects; `None` keeps the last.
            let boards = match LinkDirectory::github_token_store(self) {
                Some(tokens) => tokio::task::spawn_blocking(move || tokens.board_views().ok())
                    .await
                    .ok()
                    .flatten(),
                None => Some(Vec::new()),
            };
            // #2996: the projects whose workers' settings were changed; `None` keeps the last.
            let settings = match LinkDirectory::github_token_store(self) {
                Some(tokens) => tokio::task::spawn_blocking(move || tokens.settings_marks().ok())
                    .await
                    .ok()
                    .flatten(),
                None => Some(Vec::new()),
            };
            let mut last = self
                .last
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let mut next = snapshot_of(&records, &answered, &last);
            next.provisioned = provisioned.unwrap_or_else(|| last.provisioned.clone());
            next.coordinators = coordinators.unwrap_or_else(|| last.coordinators.clone());
            next.default_models = default_models
                .map(|pair| (&pair).into())
                .or_else(|| last.default_models.clone());
            next.project_repositories =
                project_repositories.unwrap_or_else(|| last.project_repositories.clone());
            next.questions = questions.unwrap_or_else(|| last.questions.clone());
            next.children = children.unwrap_or_else(|| last.children.clone());
            next.tasks = tasks.unwrap_or_else(|| last.tasks.clone());
            next.prs = prs.unwrap_or_else(|| last.prs.clone());
            next.project_boards = boards.unwrap_or_else(|| last.project_boards.clone());
            next.worker_settings = settings.unwrap_or_else(|| last.worker_settings.clone());
            let prompting = crate::coordination::messages::prompting_sessions(&answered);
            crate::coordination::messages::mark_prompting(&mut next.children, |s| {
                prompting.contains(s)
            });
            *last = next;
            last.clone()
        }
        .boxed()
    }

    fn read_session<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        session: &'a str,
        raw: bool,
    ) -> BoxFuture<'a, Result<Vec<ContentEntry>, ApiError>> {
        self.read(daemon, project, session, raw).boxed()
    }

    fn changed(&self) -> BoxFuture<'_, ()> {
        async move {
            tokio::select! {
                () = self.shared.changed() => {}
                () = self.watches.changed() => {}
                () = async {
                    match self.shared.provisioning() {
                        Some(service) => service.changed().await,
                        None => std::future::pending().await,
                    }
                } => {}
                () = async {
                    match LinkDirectory::github_token_store(self) {
                        Some(tokens) => tokens.coordinator_runtime.changes().notified().await,
                        None => std::future::pending().await,
                    }
                } => {}
            }
        }
        .boxed()
    }

    fn start_watching(&self) {
        self.watches.start();
    }

    fn stop_watching(&self) {
        self.watches.stop();
    }

    fn list_providers<'a>(
        &'a self,
        daemon: &'a str,
    ) -> BoxFuture<'a, Result<Vec<String>, ApiError>> {
        self.providers(daemon).boxed()
    }

    fn create_session<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        kind: &'a NewSessionKind,
        options: CreateOptions<'a>,
    ) -> BoxFuture<'a, Result<String, ApiError>> {
        self.create(daemon, project, location, kind, options)
            .boxed()
    }

    fn end_session<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.end(daemon, session).boxed()
    }

    fn start_session<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<&'static str, ApiError>> {
        self.start_again(daemon, session).boxed()
    }

    fn stop_session<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.stop(daemon, session).boxed()
    }

    fn restart_session<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.restart(daemon, session).boxed()
    }

    fn confirmations(&self) -> Vec<PendingConfirmation> {
        self.watches.confirmations()
    }

    fn answer_confirmation<'a>(
        &'a self,
        daemon: &'a str,
        prompt: u64,
        allow: bool,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        async move {
            let (mut conversation, _) = self.welcome(daemon).await?;
            // The daemon decides on the first answer and ignores one for a prompt that is gone.
            conversation
                .send(&ClientMsg::ConfirmationAnswer { id: prompt, allow })
                .map_err(missing)?;
            // Leaving drops the link: wait until the daemon has read the answer.
            let _ = conversation.send(&ClientMsg::Ping { nonce: 1 });
            let _ = within(
                LIST_DEADLINE,
                answer(&mut conversation, |m| {
                    matches!(m, DaemonMsg::Pong { .. }).then_some(())
                }),
            )
            .await;
            Ok(())
        }
        .boxed()
    }

    fn rename_session<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        name: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.rename(daemon, session, name).boxed()
    }

    fn dismiss_lost_to_oom<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.dismiss_oom(daemon, session).boxed()
    }

    fn open_terminal<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        from: Option<TerminalPosition>,
        sink: mpsc::Sender<ServerMessage>,
    ) -> BoxFuture<'a, Result<OpenedTerminal, ApiError>> {
        self.terminal(daemon, session, from, sink).boxed()
    }

    fn open_transcript<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        session: &'a str,
        raw: bool,
        sink: mpsc::Sender<ServerMessage>,
    ) -> BoxFuture<'a, Result<OpenedTranscript, ApiError>> {
        self.transcript(daemon, project, session, raw, sink).boxed()
    }

    fn send_prompt<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        text: &'a str,
        images: Vec<ImageAttachment>,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.prompt(daemon, session, text, images).boxed()
    }

    fn answer_permission<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        prompt: u64,
        choice: PermissionChoice,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.permission(daemon, session, prompt, choice).boxed()
    }

    fn stop_turn<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        turn: u64,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.tell(daemon, session, true, move |session| {
            ClientMsg::TurnInterrupt {
                session,
                turn: TurnId(turn),
            }
        })
        .boxed()
    }

    fn halt_session<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.tell(daemon, session, true, |session| ClientMsg::SessionStop {
            session,
        })
        .boxed()
    }

    fn change_queue<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        change: QueueChange,
    ) -> BoxFuture<'a, Result<Option<TakenMessage>, ApiError>> {
        self.queue_change(daemon, session, change).boxed()
    }

    fn permission_input<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        prompt: u64,
    ) -> BoxFuture<'a, Result<WholeInput, ApiError>> {
        self.whole_input(daemon, session, prompt).boxed()
    }

    fn set_permission_mode<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        mode: ClientPermissionMode,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.permission_mode(daemon, session, mode).boxed()
    }

    fn set_effort<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        effort: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.effort(daemon, session, effort).boxed()
    }

    fn set_model<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        model: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.model(daemon, session, model).boxed()
    }

    fn report_view(
        &self,
        daemon: &str,
        session: &str,
    ) -> Result<crate::sessions::view::ViewHandle, ApiError> {
        let id = self.online(daemon)?;
        let Ok(parsed) = session.parse() else {
            return Err(ApiError::new(
                ErrorCode::NotFound,
                format!("no session {session}"),
            ));
        };
        let conversation = Conversation::open_as(
            &self.shared,
            &id,
            micold_core::platform::protocol::messages::VIEW_RELAY_BUILD,
        )
        .map_err(missing)?;
        Ok(crate::sessions::view::spawn(
            conversation,
            SessionId(parsed),
        ))
    }

    fn add_project<'a>(
        &'a self,
        daemon: &'a str,
        path: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.add(daemon, path).boxed()
    }

    fn add_project_url<'a>(
        &'a self,
        daemon: &'a str,
        repo: &'a micold_core::trackers::github_url::RepoIdentity,
    ) -> BoxFuture<'a, Result<String, ApiError>> {
        self.add_url(daemon, repo).boxed()
    }

    fn token_changed<'a>(
        &'a self,
        token: &'a str,
        value: Option<SecretToken>,
    ) -> BoxFuture<'a, ()> {
        self.tell_holders(token, value).boxed()
    }

    fn upstream_changed<'a>(
        &'a self,
        name: &'a str,
        value: Option<SecretToken>,
    ) -> BoxFuture<'a, ()> {
        self.tell_upstream_holders(name, value).boxed()
    }

    fn project_changed<'a>(&'a self, identity: &'a str) -> BoxFuture<'a, ()> {
        self.rehold_project(identity, false).boxed()
    }

    fn project_upstreams_changed<'a>(&'a self, identity: &'a str) -> BoxFuture<'a, ()> {
        self.rehold_project(identity, true).boxed()
    }

    fn forget_project<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.forget(daemon, project).boxed()
    }

    fn list_branches<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
    ) -> BoxFuture<'a, Result<Vec<Branch>, ApiError>> {
        self.branches(daemon, project).boxed()
    }

    fn create_worktree<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        branch: &'a str,
        from: &'a BranchSource,
    ) -> BoxFuture<'a, Result<String, ApiError>> {
        self.worktree(daemon, project, branch, from).boxed()
    }

    fn remove_worktree<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.delete_worktree_at(daemon, project, location).boxed()
    }

    fn project_setup<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        change: Option<Option<&'a str>>,
    ) -> BoxFuture<'a, Result<Option<String>, ApiError>> {
        self.setup_of(daemon, project, change).boxed()
    }

    fn drive_setup<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        stop: bool,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.drive_setup_at(daemon, project, location, stop).boxed()
    }

    fn open_setup<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        sink: mpsc::Sender<ServerMessage>,
    ) -> BoxFuture<'a, Result<OpenedSetup, ApiError>> {
        self.setup_follow(daemon, project, location, sink).boxed()
    }

    fn list_issues<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        search: Option<&'a str>,
    ) -> BoxFuture<'a, Result<IssueListing, ApiError>> {
        self.issues(daemon, project, search).boxed()
    }

    fn review_status<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
    ) -> BoxFuture<'a, Result<ReviewListing, ApiError>> {
        self.reviews(daemon, project).boxed()
    }

    fn list_changes<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
    ) -> BoxFuture<'a, Result<ChangeListing, ApiError>> {
        self.changes(daemon, project, location).boxed()
    }

    fn get_review<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
    ) -> BoxFuture<'a, Result<ReviewEntry, ApiError>> {
        self.review(daemon, project, location, ReviewAction::Read)
            .boxed()
    }

    fn edit_review<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        edit: &'a ReviewEdit,
    ) -> BoxFuture<'a, Result<ReviewEntry, ApiError>> {
        self.review(daemon, project, location, ReviewAction::Edit(edit))
            .boxed()
    }

    fn set_reviewed<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        file: ReviewedFile<'a>,
    ) -> BoxFuture<'a, Result<ReviewEntry, ApiError>> {
        self.review(daemon, project, location, ReviewAction::SetReviewed(file))
            .boxed()
    }

    fn list_pr_changes<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        pr: u64,
    ) -> BoxFuture<'a, Result<PrChangeListing, ApiError>> {
        self.pr_changes(daemon, project, pr).boxed()
    }

    fn send_review<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        pr: Option<u64>,
    ) -> BoxFuture<'a, Result<ReviewEntry, ApiError>> {
        self.review(daemon, project, location, ReviewAction::Send(pr))
            .boxed()
    }

    fn file_diff<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        file: &'a FileDiffRequest,
    ) -> BoxFuture<'a, Result<FileDiff, ApiError>> {
        self.diff(daemon, project, location, file).boxed()
    }

    fn pr_file_diff<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        file: &'a PrFileRequest,
    ) -> BoxFuture<'a, Result<(FileDiff, PrHead), ApiError>> {
        self.pr_diff(daemon, project, location, file).boxed()
    }

    fn get_settings<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, Result<Settings, ApiError>> {
        self.settings(daemon).boxed()
    }

    fn get_plan_usage<'a>(
        &'a self,
        daemon: &'a str,
    ) -> BoxFuture<'a, Result<Option<PlanUsage>, ApiError>> {
        self.plan_usage(daemon).boxed()
    }

    fn refresh_claude_state<'a>(
        &'a self,
        daemon: &'a str,
    ) -> BoxFuture<'a, Result<micold_core::sessions::claude_state::ClaudeStateReport, ApiError>>
    {
        self.claude_state_of(daemon).boxed()
    }

    fn render_prompt_template<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        issue_title: Option<&'a str>,
        issue_body: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<String>, ApiError>> {
        self.prefill(daemon, project, location, issue_title, issue_body)
            .boxed()
    }

    fn update_settings<'a>(
        &'a self,
        daemon: &'a str,
        change: &'a SettingsChange,
    ) -> BoxFuture<'a, Result<Settings, ApiError>> {
        self.update(daemon, change).boxed()
    }

    fn get_startup<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, Result<StartupState, ApiError>> {
        self.startup(daemon).boxed()
    }

    fn startup_script<'a>(
        &'a self,
        daemon: &'a str,
        change: Option<Option<&'a StartupScriptForm>>,
    ) -> BoxFuture<'a, Result<(bool, Option<StartupScriptForm>), ApiError>> {
        self.startup_script_of(daemon, change).boxed()
    }

    fn jira_token<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        token: Option<Option<&'a SecretText>>,
    ) -> BoxFuture<'a, Result<bool, ApiError>> {
        self.token(daemon, project, token).boxed()
    }

    fn held_tokens<'a>(
        &'a self,
        daemon: &'a str,
    ) -> BoxFuture<'a, Result<Vec<HeldToken>, ApiError>> {
        self.held_tokens_of(daemon).boxed()
    }

    fn interrupted_tasks<'a>(&'a self) -> BoxFuture<'a, Result<Vec<InterruptedTask>, ApiError>> {
        let rows = self.shared.tasks().interrupted(None);
        async move {
            Ok(rows
                .into_iter()
                .map(|r| InterruptedTask {
                    daemon: r.daemon,
                    task: r.task.to_string(),
                    project: r.project,
                    dir: r.dir,
                })
                .collect())
        }
        .boxed()
    }

    fn restart_task<'a>(
        &'a self,
        daemon: &'a str,
        task: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.restart_task_of(daemon, task).boxed()
    }

    fn github_tokens<'a>(
        &'a self,
        daemon: &'a str,
        change: GithubTokensChange<'a>,
    ) -> BoxFuture<'a, Result<GithubTokensState, ApiError>> {
        self.github_tokens_of(daemon, change).boxed()
    }

    fn label_mapping<'a>(
        &'a self,
        daemon: &'a str,
        entries: Option<&'a [LabelTypeEntry]>,
    ) -> BoxFuture<'a, Result<Vec<LabelTypeEntry>, ApiError>> {
        self.mapping(daemon, entries).boxed()
    }

    fn list_tickets<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        search: Option<&'a str>,
    ) -> BoxFuture<'a, Result<TicketListing, ApiError>> {
        self.tickets(daemon, project, search).boxed()
    }
}

/// The web's plan usage: the windows of `reading` still current at `now`, with the headline the
/// usage indicator picks; `None` once none is (#2061 M6c2).
fn web_plan_usage(reading: Option<UsageReading>, warn_percent: u8, now: i64) -> Option<PlanUsage> {
    let current = reading?.current(now)?;
    Some(PlanUsage {
        headline: current.headline,
        warn_percent,
        obtained_at: current.obtained_at,
        windows: current
            .windows
            .iter()
            .map(|w| PlanWindow {
                key: w.key.clone(),
                name: w.name(),
                used_tenths: w.used_tenths,
                resets_at: w.resets_at,
            })
            .collect(),
    })
}

/// The tracker a read of a project follows (#2341).
enum EffectiveTracker {
    /// None set in the registry (or no registry): the serving daemon's switches, as before.
    Daemon,
    /// The registry's setting, with the project's Jira settings.
    Registry {
        tracker: ProjectTracker,
        jira: Option<ProjectJira>,
    },
}

/// The refusal of a read the project's tracker `kind` does not serve (contracts/client-api.md):
/// `tracker_none` for *None*, else `tracker_other`.
fn tracker_refusal(kind: TrackerKind) -> ApiError {
    match kind {
        TrackerKind::None => {
            ApiError::refused("tracker_none", "the project's Issue tracker is set to None")
        }
        _ => ApiError::refused(
            "tracker_other",
            "the project's Issue tracker is another tracker",
        ),
    }
}

/// The project `project` names in `catalog`; `not_found` when there is none.
fn find_project<'c>(
    catalog: &'c CatalogSnapshot,
    project: &str,
) -> Result<&'c ProjectSnapshot, ApiError> {
    catalog
        .projects
        .iter()
        .find(|p| project_id(p) == project)
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("no project {project}")))
}

/// The project `project` names in `catalog` and the location `location` names in it: its worktree
/// directory (`""` for the project root) and that worktree's row. `not_found` for either unknown.
fn find_location<'c>(
    catalog: &'c CatalogSnapshot,
    project: &str,
    location: &str,
) -> Result<(&'c ProjectSnapshot, &'c str, Option<&'c WorktreeSnapshot>), ApiError> {
    let found = find_project(catalog, project)?;
    let not_found = || ApiError::new(ErrorCode::NotFound, format!("no location {location}"));
    let dir = location
        .strip_prefix(&format!("{project}#"))
        .ok_or_else(not_found)?;
    if dir.is_empty() {
        return Ok((found, "", None));
    }
    let worktree = found
        .worktrees
        .iter()
        .find(|w| w.dir_name == dir)
        .ok_or_else(not_found)?;
    Ok((found, worktree.dir_name.as_str(), Some(worktree)))
}

/// A daemon's settings by the web's names (contracts/settings-ws.md).
fn web_settings(settings: &DaemonSettings) -> Settings {
    Settings {
        pull_requests: settings.pr_status_enabled,
        github_issues: settings.github_issues_enabled,
        jira: settings.jira_enabled,
        worktree_guard: settings.worktree_guard_enabled,
        save_terminal_history: settings.save_terminal_history,
        default_provider: provider_id(settings.default_ai_cli),
        default_prompt_template: settings.default_prompt_template.clone(),
        env_include_enabled: settings.env_include_enabled,
        env_include_script_path: settings.env_include_script_path.clone(),
        env_include_timeout_secs: settings.env_include_timeout_secs,
    }
}

/// The start script of a daemon's `config` section by the web's names (contracts/settings-ws.md
/// *M6a3*): the daemon's own resolved `startup:` line, the last run, and the output of a run that
/// went wrong only.
fn startup_state(
    status: Option<&micold_core::platform::protocol::messages::ConfigStatus>,
) -> StartupState {
    use micold_core::platform::protocol::messages::{StartupOutcome, StartupReason};
    let Some(status) = status else {
        return StartupState {
            configured: false,
            policy: None,
            restart_needed: false,
            last: None,
        };
    };
    let policy = status
        .resolved
        .lines()
        .find_map(|line| line.strip_prefix("startup: "))
        .map(str::to_owned);
    let last = status.startup.as_ref().map(|report| {
        let wrong = matches!(
            report.outcome,
            StartupOutcome::Warned | StartupOutcome::Failed
        );
        let (kind, detail) = match &report.reason {
            None => (None, None),
            Some(StartupReason::Exit(code)) => {
                (Some(StartupRunReasonKind::Exit), Some(code.to_string()))
            }
            Some(StartupReason::Signal(n)) => {
                (Some(StartupRunReasonKind::Signal), Some(n.to_string()))
            }
            Some(StartupReason::Timeout) => (Some(StartupRunReasonKind::Timeout), None),
            Some(StartupReason::Spawn(e)) => (Some(StartupRunReasonKind::Spawn), Some(e.clone())),
            Some(StartupReason::FileMissing(f)) => {
                (Some(StartupRunReasonKind::FileMissing), Some(f.clone()))
            }
        };
        StartupRun {
            outcome: match report.outcome {
                StartupOutcome::Ok => StartupRunOutcome::Ok,
                StartupOutcome::Skipped => StartupRunOutcome::Skipped,
                StartupOutcome::Warned => StartupRunOutcome::Warned,
                StartupOutcome::Failed => StartupRunOutcome::Failed,
            },
            reason: kind.map(|kind| StartupRunReason { kind, detail }),
            finished_at: report.finished_at_secs,
            output: if wrong {
                report.tail.clone()
            } else {
                Vec::new()
            },
        }
    });
    StartupState {
        configured: policy.is_some() || last.is_some(),
        policy,
        restart_needed: status.restart_needed,
        last,
    }
}

/// `fut` within `deadline`, a timeout and a lost conversation as the client sees them.
async fn within<T>(
    deadline: std::time::Duration,
    fut: impl std::future::Future<Output = Result<T, MissingReason>>,
) -> Result<T, ApiError> {
    tokio::time::timeout(deadline, fut)
        .await
        .unwrap_or(Err(MissingReason::Timeout))
        .map_err(missing)
}

/// The first of the conversation's messages that `take` takes.
async fn answer<T>(
    conversation: &mut Conversation,
    mut take: impl FnMut(DaemonMsg) -> Option<T>,
) -> Result<T, MissingReason> {
    loop {
        if let Some(found) = take(conversation.recv().await?) {
            return Ok(found);
        }
    }
}

/// Wait until the daemon has read what `conversation` sent: leaving drops the link. A closed link
/// or no answer in time is an error.
async fn read_so_far(conversation: &mut Conversation) -> Result<(), ApiError> {
    conversation
        .send(&ClientMsg::Ping { nonce: 1 })
        .map_err(missing)?;
    within(
        LIST_DEADLINE,
        answer(conversation, |m| {
            matches!(m, DaemonMsg::Pong { .. }).then_some(())
        }),
    )
    .await
}

fn terminal() -> ApiError {
    ApiError::new(
        ErrorCode::TerminalNotSupported,
        "a terminal session has no structured content; open_terminal streams its output",
    )
}

/// The reason of a daemon that no longer has the session a hold is for.
const GONE: &str = "not_found";

/// The names of the tokens in `access`.
fn token_names(access: &WorkspaceAccess) -> Vec<String> {
    let tokens = access
        .grants
        .iter()
        .filter_map(|grant| grant.token.as_ref());
    tokens.map(|token| token.name.clone()).collect()
}

/// How often a hold is sent to a daemon whose link is cut or that does not answer in time.
const HOLD_TRIES: u32 = 5;

/// The units over several repositories, one for each root on a daemon: the one that runs, else the
/// last one started (`units` has the oldest first). A root has one session, and a hold for an
/// earlier one there would only be refused.
fn last_of_each_root(units: Vec<StoredUnit>) -> Vec<StoredUnit> {
    let mut last: Vec<StoredUnit> = Vec::new();
    for unit in units {
        if unit.workspace.is_none() || unit.session_id.is_none() {
            continue;
        }
        let root = |u: &StoredUnit| {
            let name = root_name(&unit_key(&u.record.project, &u.record.worktree));
            (u.daemon.clone(), name)
        };
        match last.iter_mut().find(|known| root(known) == root(&unit)) {
            Some(known) if known.record.state == UnitState::Running => {}
            Some(known) => *known = unit,
            None => last.push(unit),
        }
    }
    last
}

/// What `once` gives, tried up to `tries` times, a second apart, while the daemon's link ends or it
/// does not answer in time; a refusal is final.
async fn past_a_cut_link<T, F>(tries: u32, once: impl Fn() -> F) -> Result<T, ApiError>
where
    F: std::future::Future<Output = Result<T, ApiError>>,
{
    let mut left = tries;
    loop {
        left -= 1;
        match once().await {
            Err(err) if left > 0 && (link_was_cut(&err) || err.code == ErrorCode::Timeout) => {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
            done => return done,
        }
    }
}

/// Whether `error` says the link to the daemon ended before it answered (offline, or ended with
/// `DaemonOffline`), not that the daemon refused: a refusal carries a `reason`.
fn link_was_cut(error: &ApiError) -> bool {
    error.code == ErrorCode::DaemonUnreachable
        || (error.reason.is_none() && error.message.contains("DaemonOffline"))
}

/// Why a daemon gave nothing, as the client sees it.
fn missing(reason: MissingReason) -> ApiError {
    let text = reason.to_string();
    let code = match reason {
        MissingReason::Offline => ErrorCode::DaemonUnreachable,
        MissingReason::Timeout => ErrorCode::Timeout,
        MissingReason::NeedsUpdate => ErrorCode::Refused,
        MissingReason::Error(e) if e.contains("ProjectBusy") => ErrorCode::ProjectBusy,
        MissingReason::Error(_) => ErrorCode::Refused,
    };
    ApiError::new(code, text)
}

/// The path a registry placement names for `project`: as the daemon lists it.
pub(crate) fn placement_path(project: &ProjectSnapshot) -> String {
    project.path.display().to_string()
}

/// A project's id on the wire: unique across daemons.
pub fn project_id(project: &ProjectSnapshot) -> String {
    format!("{}:{}", project.daemon, project.identity)
}

/// A location's id: the project's, then `#` and the worktree's directory (none for the root).
fn location_id(project: &str, worktree: Option<&str>) -> String {
    format!("{project}#{}", worktree.unwrap_or(""))
}

/// The path on its daemon of the worktree `location` names; `path_of` gives its project's by id.
fn worktree_path(
    location: &str,
    path_of: impl Fn(&str) -> Option<std::path::PathBuf>,
) -> Result<String, ApiError> {
    let found = location.rsplit_once('#').and_then(|(project, dir)| {
        Some(micold_daemon::coordination::work_orders::location_cwd(
            &path_of(project)?,
            dir,
        ))
    });
    found
        .map(|path| path.to_string_lossy().into_owned())
        .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("no location {location}")))
}

fn location_status(status: WorktreeStatus) -> LocationStatus {
    match status {
        WorktreeStatus::Clean => LocationStatus::Clean,
        WorktreeStatus::Missing => LocationStatus::Missing,
        WorktreeStatus::Locked => LocationStatus::Locked,
        WorktreeStatus::Prunable => LocationStatus::Prunable,
    }
}

/// A record as the details list shows it.
fn detail_of(record: &DaemonRecord) -> DaemonDetail {
    DaemonDetail {
        id: record.id.to_string(),
        name: record.name.clone(),
        status: status(record.health),
        kind: record.kind.as_str().to_owned(),
        protocol_version: record.protocol_version,
        last_seen: record.last_seen,
        capabilities: record.capabilities.iter().cloned().collect(),
        cert: None,
        env_notice: Vec::new(),
        memory: None,
        claude_state: None,
    }
}

fn status(health: Health) -> DaemonStatus {
    match health {
        Health::Online => DaemonStatus::Online,
        Health::Offline => DaemonStatus::Offline,
        Health::NeedsUpdate => DaemonStatus::NeedsUpdate,
    }
}

/// What a session is doing, from its lifecycle and activity.
fn state(summary: &SessionSummary) -> SessionState {
    match (&summary.lifecycle, &summary.activity) {
        (WireLifecycle::Failed { .. }, _) => SessionState::Error,
        (WireLifecycle::Idle, _) | (_, ActivitySignal::Ended { .. }) => SessionState::Stopped,
        (_, ActivitySignal::Working) => SessionState::Working,
        (_, ActivitySignal::AwaitingInput) => SessionState::Waiting,
        _ => SessionState::Idle,
    }
}

/// Whether the process of a session with `lifecycle` runs; [`state`] shows most of these as idle.
fn process(lifecycle: &WireLifecycle) -> ProcessState {
    match lifecycle {
        WireLifecycle::Starting
        | WireLifecycle::Restarting { .. }
        | WireLifecycle::WaitingForMemory => ProcessState::Starting,
        WireLifecycle::InterruptedResumable => ProcessState::Down,
        // `state` says it of these.
        WireLifecycle::Running | WireLifecycle::Idle | WireLifecycle::Failed { .. } => {
            ProcessState::Up
        }
    }
}

/// The snapshot of `records` with the projects the online daemons `answered`. A daemon that gave
/// no rows keeps the ones it had in `previous`, its sessions marked unreachable (FR-014a).
pub fn snapshot_of(
    records: &[DaemonRecord],
    answered: &[ProjectSnapshot],
    previous: &Snapshot,
) -> Snapshot {
    let mut records: Vec<&DaemonRecord> = records.iter().collect();
    records.sort_by(|a, b| a.id.cmp(&b.id));
    let mut out = Snapshot::default();
    for record in records {
        let daemon_id = record.id.to_string();
        out.daemons.push(Daemon {
            id: daemon_id.clone(),
            name: record.name.clone(),
            status: status(record.health),
        });
        let mine: Vec<&ProjectSnapshot> =
            answered.iter().filter(|p| p.daemon == record.id).collect();
        if mine.is_empty() || record.health != Health::Online {
            keep_previous(&mut out, previous, &daemon_id);
            continue;
        }
        for project in mine {
            add_project(&mut out, project, &daemon_id);
        }
    }
    out
}

fn add_project(out: &mut Snapshot, project: &ProjectSnapshot, daemon_id: &str) {
    let id = project_id(project);
    out.projects.push(Project {
        id: id.clone(),
        daemon_id: daemon_id.to_owned(),
        name: project.display_name.clone(),
        clone: project.clone.as_ref().map(Into::into),
        identity: project.identity.as_str().to_owned(),
        coordinator: project.area.as_ref().map(|a| a.coordinator.clone()),
    });
    out.locations.push(Location {
        id: location_id(&id, None),
        project_id: id.clone(),
        name: project.display_name.clone(),
        branch: String::new(),
        is_default: true,
        status: LocationStatus::Clean,
        parent_id: None,
    });
    // A parent is named only when this project lists it, and never as the root (FR-022).
    let listed: BTreeSet<&str> = project
        .worktrees
        .iter()
        .map(|w| w.dir_name.as_str())
        .filter(|d| !d.is_empty())
        .collect();
    for worktree in &project.worktrees {
        let parent_id = worktree
            .parent_dir
            .as_deref()
            .filter(|d| listed.contains(d))
            .map(|d| location_id(&id, Some(d)));
        out.locations.push(Location {
            id: location_id(&id, Some(&worktree.dir_name)),
            project_id: id.clone(),
            name: worktree.display_name.clone(),
            branch: worktree.branch.clone().unwrap_or_default(),
            is_default: false,
            status: location_status(worktree.status),
            parent_id,
        });
    }
    for session in &project.sessions {
        out.sessions.push(Session {
            id: session.id.to_string(),
            location_id: location_id(&id, session.worktree_dir.as_deref()),
            // No label yet is no name: the client shows its own translated "Untitled session".
            name: match &session.title {
                micold_core::sessions::session::SessionLabel::Pending => String::new(),
                label => label.display().to_owned(),
            },
            kind: if session.kind.is_terminal() {
                SessionKind::Terminal
            } else {
                SessionKind::Structured
            },
            state: state(session),
            display_name: renamed(project, session.worktree_dir.as_deref()),
            exit_status: None,
            permission_mode: (!session.kind.is_terminal()).then(|| session.permission_mode.into()),
            auto_unavailable: session.auto_unavailable && !session.kind.is_terminal(),
            lost_to_oom: session.lost_to_oom,
            waiting_for_memory: session.lifecycle == WireLifecycle::WaitingForMemory,
            effort: match &session.effort {
                EffortChoice::Default => None,
                EffortChoice::Level(level) => Some(level.as_str().to_owned()),
            },
            model: match &session.model {
                ModelChoice::Default => None,
                ModelChoice::Named(name) => Some(name.as_str().to_owned()),
            },
            provider: (!session.kind.is_terminal()).then(|| provider_id(session.provider)),
            reachable: true,
            attention: session.unread,
            agents: agent_rows(&session.agents),
            env_received: session.env_received.clone(),
            binding_notice: session.binding_notice.as_ref().map(Into::into),
            reported_model: session.reported_model.clone(),
            start_failure: match &session.lifecycle {
                WireLifecycle::Failed { reason, .. } => Some(reason.clone()),
                _ => None,
            },
            process: process(&session.lifecycle),
            interrupted_at: session.interrupted_at,
            paused_on_user: session.paused_on_user,
        });
    }
}

/// A session's subagent runs as its row shows them (#2061 M3d).
fn agent_rows(runs: &[AgentRun]) -> Vec<AgentRow> {
    runs.iter()
        .map(|run| AgentRow {
            id: run.agent_id.clone(),
            agent_type: run.agent_type.clone(),
            running: matches!(run.state, AgentRunState::Running),
        })
        .collect()
}

/// The display name set on the location `dir` (R7): `None` when it is still named by its directory.
fn renamed(project: &ProjectSnapshot, dir: Option<&str>) -> Option<String> {
    let dir = dir?;
    project
        .worktrees
        .iter()
        .find(|w| w.dir_name == dir && w.display_name != dir)
        .map(|w| w.display_name.clone())
}

/// The rows `daemon_id` had in `previous`, its sessions unreachable.
fn keep_previous(out: &mut Snapshot, previous: &Snapshot, daemon_id: &str) {
    let projects: Vec<_> = previous
        .projects
        .iter()
        .filter(|p| p.daemon_id == daemon_id)
        .cloned()
        .collect();
    let locations: Vec<_> = previous
        .locations
        .iter()
        .filter(|l| projects.iter().any(|p| p.id == l.project_id))
        .cloned()
        .collect();
    out.sessions.extend(
        previous
            .sessions
            .iter()
            .filter(|s| locations.iter().any(|l| l.id == s.location_id))
            .map(|s| Session {
                reachable: false,
                ..s.clone()
            }),
    );
    out.projects.extend(projects);
    out.locations.extend(locations);
}

/// The web's file diff for the daemon's.
fn web_diff(diff: micold_core::platform::protocol::messages::ChangeFileDiff) -> FileDiff {
    use micold_core::platform::protocol::messages::{ChangeFileDiff, ChangeLineKind};
    match diff {
        ChangeFileDiff::Text { hunks } => FileDiff::Text {
            hunks: hunks
                .into_iter()
                .map(|h| Hunk {
                    old_start: h.old_start,
                    old_len: h.old_len,
                    new_start: h.new_start,
                    new_len: h.new_len,
                    section: h.section,
                    lines: h
                        .lines
                        .into_iter()
                        .map(|l| DiffLine {
                            kind: match l.kind {
                                ChangeLineKind::Context => DiffLineKind::Context,
                                ChangeLineKind::Added => DiffLineKind::Added,
                                ChangeLineKind::Removed => DiffLineKind::Removed,
                            },
                            old: l.old,
                            new: l.new,
                            text: l.text,
                        })
                        .collect(),
                    old_no_newline: h.old_no_newline,
                    new_no_newline: h.new_no_newline,
                })
                .collect(),
        },
        ChangeFileDiff::Binary => FileDiff::Binary,
        ChangeFileDiff::NotUtf8 => FileDiff::NotUtf8,
        ChangeFileDiff::ModeOnly => FileDiff::ModeOnly,
        ChangeFileDiff::TooLarge { added, removed } => FileDiff::TooLarge { added, removed },
    }
}

/// The web's row for one of the daemon's changed files (#2098, #2061 M5e5).
fn web_file(f: micold_core::platform::protocol::messages::ChangedFile) -> ChangedFile {
    use micold_core::platform::protocol::messages::ChangeStatus;
    ChangedFile {
        path: f.path,
        from: f.from,
        status: match f.status {
            ChangeStatus::Added => ChangedFileStatus::Added,
            ChangeStatus::Modified => ChangedFileStatus::Modified,
            ChangeStatus::Deleted => ChangedFileStatus::Deleted,
            ChangeStatus::Renamed => ChangedFileStatus::Renamed,
            ChangeStatus::ModeOnly => ChangedFileStatus::ModeOnly,
        },
        untracked: f.untracked,
        added: f.added,
        removed: f.removed,
        binary: f.binary,
        large: f.large,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use micold_core::sessions::plan_usage::LimitWindow;

    /// A worktree of [`project_with`] as the daemon sends it: `parent` and `parent_dir` as Hop 1
    /// of contracts/location-parent.md gives them.
    fn worktree(
        dir: &str,
        parent: Option<(&str, bool)>,
        parent_dir: Option<&str>,
    ) -> WorktreeSnapshot {
        WorktreeSnapshot {
            daemon: WireDaemonId::local(),
            dir_name: dir.into(),
            branch: Some(dir.into()),
            display_name: dir.into(),
            status: WorktreeStatus::Clean,
            path: format!("/repo/.claude/worktrees/{dir}").into(),
            included: false,
            parent: parent.map(
                |(name, removed)| micold_core::workspaces::worktree::ParentLabel {
                    name: name.into(),
                    removed,
                },
            ),
            parent_dir: parent_dir.map(Into::into),
        }
    }

    fn project_with(worktrees: Vec<WorktreeSnapshot>) -> ProjectSnapshot {
        ProjectSnapshot {
            daemon: WireDaemonId::local(),
            identity: ProjectIdentity::default(),
            path: "/repo".into(),
            display_name: "repo".into(),
            is_git_repo: true,
            available: true,
            worktrees,
            sessions: vec![],
            github_repo: None,
            clone: None,
            area: None,
        }
    }

    /// #2614, #2816: a hold is sent again while the link is cut or the daemon does not answer.
    #[tokio::test(start_paused = true)]
    async fn a_hold_is_tried_again_past_a_cut_link_and_never_past_a_refusal() {
        let cut = || missing(MissingReason::Offline);
        let late = || missing(MissingReason::Timeout);
        let refused = || ApiError::refused("not_found", "no such session");
        for (tries, answers, asked, held) in [
            (5, vec![cut(), late()], 3, true),
            (5, vec![cut(), refused()], 2, false),
            (2, vec![cut(), cut(), cut()], 2, false),
            (1, vec![late()], 1, false),
        ] {
            let left = std::cell::RefCell::new(answers.into_iter());
            let count = std::cell::Cell::new(0);
            let done = past_a_cut_link(tries, || {
                count.set(count.get() + 1);
                let answer = left.borrow_mut().next().map_or(Ok(()), Err);
                async { answer }
            })
            .await;
            assert_eq!((count.get(), done.is_ok()), (asked, held), "{tries}");
        }
    }

    /// #2205: a session whose start failed carries the daemon's reason to the client, beside
    /// `state: error`; a running one carries none.
    #[test]
    fn a_failed_start_carries_its_reason_to_the_client() {
        use micold_core::platform::protocol::messages::{ActivitySignal, SessionSummary};
        use micold_core::sessions::session::SessionLabel;
        let summary = |n: u128, lifecycle: WireLifecycle| SessionSummary {
            daemon: Default::default(),
            id: SessionId::from_uuid(uuid::Uuid::from_u128(n)),
            worktree_dir: None,
            title: SessionLabel::Pending,
            lifecycle,
            activity: ActivitySignal::Unknown,
            provider: AiCli::ClaudeCode,
            kind: Default::default(),
            permission_mode: Default::default(),
            model: Default::default(),
            effort: Default::default(),
            env_received: Vec::new(),
            binding_notice: None,
            lost_to_oom: false,
            context_tokens: None,
            last_activity_at: None,
            compactions: 0,
            reported_model: None,
            input_serial: 0,
            live_shells: Vec::new(),
            attention_seq: 0,
            unread: false,
            origin: None,
            agents: Vec::new(),
            main: false,
            paused_on_user: false,
            hook_activity: None,
            interrupted_at: None,
            state_since: None,
            auto_unavailable: false,
        };
        let reason = "Claude Code isn't in micold-daemon:dev.";
        let mut project = project_with(vec![]);
        project.sessions = vec![
            summary(
                1,
                WireLifecycle::Failed {
                    reason: reason.into(),
                    attempts: 0,
                },
            ),
            summary(2, WireLifecycle::Running),
            summary(3, WireLifecycle::WaitingForMemory),
            summary(4, WireLifecycle::Starting),
            summary(5, WireLifecycle::Restarting { attempts: 1 }),
            summary(6, WireLifecycle::InterruptedResumable),
        ];
        let mut out = Snapshot::default();
        add_project(&mut out, &project, "d1");
        assert_eq!(out.sessions[0].state, SessionState::Error);
        assert_eq!(out.sessions[0].start_failure.as_deref(), Some(reason));
        assert_eq!(out.sessions[1].start_failure, None);
        // #2383: only a session parked for memory carries the waiting badge.
        assert!(!out.sessions[0].waiting_for_memory);
        assert!(!out.sessions[1].waiting_for_memory);
        assert!(out.sessions[2].waiting_for_memory);
        // #2814 FR-032: these look idle to the client, and no process answers.
        let process: Vec<ProcessState> = out.sessions[1..].iter().map(|s| s.process).collect();
        use ProcessState::{Down, Starting, Up};
        assert_eq!(process, [Up, Starting, Starting, Starting, Down]);
        let wire = serde_json::to_value(&out.sessions[5]).unwrap();
        assert!(wire.get("process").is_none(), "{wire}");
    }

    /// #2778 D18: a coordinator's state area reaches the client tagged with its coordinator, so
    /// the client hides it from its project tree; a user project carries no tag.
    #[test]
    fn a_state_area_project_carries_its_coordinator_to_the_client() {
        let mut area = project_with(vec![]);
        area.area = Some(micold_core::workspaces::project::CoordinatorAreaTag {
            coordinator: "c1".into(),
            name: "Ops".into(),
        });
        let mut out = Snapshot::default();
        add_project(&mut out, &area, "d1");
        add_project(&mut out, &project_with(vec![]), "d1");
        assert_eq!(out.projects[0].coordinator.as_deref(), Some("c1"));
        assert_eq!(out.projects[1].coordinator, None);
    }

    /// #2174 T038 (FR-022, contracts/location-parent.md Hop 2): one location per Hop 1 row; only a
    /// live parent the same project lists becomes `parent_id`, and the root never has one.
    #[test]
    fn add_project_sets_parent_id_only_to_a_listed_live_parent() {
        let project = project_with(vec![
            worktree("feature-auth", None, None),
            // Created from worktree `feature-auth`, which exists.
            worktree(
                "fix-login",
                Some(("feature-auth", false)),
                Some("feature-auth"),
            ),
            // Created from the project root.
            worktree("from-root", Some(("default", false)), None),
            // Its parent worktree was removed.
            worktree("orphan", Some(("gone", true)), None),
            // No link recorded, or an older daemon that sends no `parent_dir`.
            worktree("by-hand", None, None),
            // A live parent this project does not list.
            worktree("stray", Some(("hidden", false)), Some("hidden")),
            // An empty directory would name the root's id: the root is never a parent id.
            worktree("blank", Some(("x", false)), Some("")),
        ]);
        let mut out = Snapshot::default();
        add_project(&mut out, &project, "d1");
        let id = project_id(&project);
        let parent_of = |dir: Option<&str>| {
            let wanted = location_id(&id, dir);
            out.locations
                .iter()
                .find(|l| l.id == wanted)
                .unwrap_or_else(|| panic!("no location {wanted}"))
                .parent_id
                .clone()
        };
        let auth = location_id(&id, Some("feature-auth"));
        assert_eq!(parent_of(Some("fix-login")), Some(auth));
        for dir in [
            None,
            Some("feature-auth"),
            Some("from-root"),
            Some("orphan"),
            Some("by-hand"),
            Some("stray"),
            Some("blank"),
        ] {
            assert_eq!(parent_of(dir), None, "{dir:?}");
        }
        let root = out
            .locations
            .iter()
            .find(|l| l.is_default)
            .expect("the root");
        assert_eq!(root.parent_id, None);
    }

    /// #2061 M6c2 (T255): a window past its reset is dropped before the headline is picked, so the
    /// headline's index counts the windows that stay; a reading with none left is no usage.
    #[test]
    fn plan_usage_keeps_the_current_windows_and_remaps_the_headline() {
        let window = |key: &str, used_tenths, resets_at| LimitWindow {
            key: key.into(),
            used_tenths,
            resets_at,
        };
        let reading = UsageReading {
            windows: vec![
                window("five_hour", 990, Some(50)),
                window("seven_day", 420, Some(500)),
                window("seven_day_opus", 610, None),
            ],
            obtained_at: 10,
        };
        let usage = web_plan_usage(Some(reading.clone()), 80, 100).expect("windows remain");
        let keys: Vec<_> = usage.windows.iter().map(|w| w.key.as_str()).collect();
        assert_eq!(keys, ["seven_day", "seven_day_opus"]);
        assert_eq!(usage.headline, 1, "the highest of those that stay");
        assert_eq!((usage.warn_percent, usage.obtained_at), (80, 10));
        assert_eq!(usage.windows[0].name, "Weekly");

        assert_eq!(
            web_plan_usage(Some(reading), 80, 600).map(|u| u.windows.len()),
            Some(1)
        );
        let expired = UsageReading {
            windows: vec![window("five_hour", 990, Some(50))],
            obtained_at: 10,
        };
        assert_eq!(web_plan_usage(Some(expired), 80, 100), None);
        assert_eq!(web_plan_usage(None, 80, 100), None);
    }

    #[test]
    fn agent_runs_become_rows_with_their_type_and_whether_they_run() {
        let run = |id: &str, state| AgentRun {
            agent_id: id.into(),
            agent_type: Some("Explore".into()),
            transcript: None,
            state,
            provider: AiCli::ClaudeCode,
        };
        let rows = agent_rows(&[
            run("a1", AgentRunState::Running),
            run("a2", AgentRunState::Stopped),
        ]);
        let got: Vec<_> = rows.iter().map(|r| (r.id.as_str(), r.running)).collect();
        assert_eq!(got, [("a1", true), ("a2", false)]);
        assert_eq!(rows[0].agent_type.as_deref(), Some("Explore"));
    }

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
        ) -> BoxFuture<'a, Result<Vec<ContentEntry>, ApiError>> {
            async { Ok(Vec::new()) }.boxed()
        }
        fn changed(&self) -> BoxFuture<'_, ()> {
            futures_util::future::pending().boxed()
        }
    }

    fn assert_unsupported<T: std::fmt::Debug>(got: Result<T, ApiError>) {
        let err = got.expect_err("a directory without the request refuses it");
        assert_eq!(err.code, ErrorCode::Refused);
        assert_eq!(err.reason.as_deref(), Some("unsupported"));
    }

    #[tokio::test]
    async fn project_requests_a_directory_does_not_serve_are_refused_as_unsupported() {
        let d = ListOnly;
        assert_unsupported(d.add_project("d", "/repo").await);
        assert_unsupported(d.forget_project("d", "p").await);
        assert_unsupported(d.list_branches("d", "p").await);
        assert_unsupported(d.list_tickets("d", "p", None).await);
        assert_unsupported(d.jira_token("d", "p", None).await);
        assert_unsupported(d.label_mapping("d", None).await);
        assert_unsupported(d.get_review("d", "p", "p#").await);
        assert_unsupported(
            d.edit_review("d", "p", "p#", &ReviewEdit::ClearSent { pr: None })
                .await,
        );
        assert_unsupported(d.github_tokens("d", GithubTokensChange::Read).await);
        assert_unsupported(
            d.create_worktree("d", "p", "feat", &BranchSource::New)
                .await,
        );
        assert_unsupported(d.project_setup("d", "p", None).await);
        assert_unsupported(d.drive_setup("d", "p", "p#", false).await);
        assert!(d.confirmations().is_empty());
        assert_unsupported(d.answer_confirmation("d", 1, true).await);
    }

    /// A directory over no daemon and no store, for the setup lock tests.
    fn bare() -> (InProcess, crate::platform::save::SaveWorker) {
        use micold_core::fleet::store::MemoryRegistryStore;
        let store = Arc::new(MemoryRegistryStore::default());
        let (saving, saves) = crate::platform::save::SaveWorker::start(store).unwrap();
        let shared = Shared::new(
            Arc::new(crate::platform::runtime::SystemClock),
            micold_core::fleet::registry::Registry::default(),
            saves,
            Arc::new(micold_core::platform::metrics::Metrics::default()),
        );
        (InProcess::new(Arc::new(shared)), saving)
    }

    /// #2061 M6a2b review A r4: a forgotten daemon's project locks are dropped (the map no longer
    /// grows with every project ever seen), and the forget waits for a change in flight.
    #[tokio::test]
    async fn forgetting_a_daemon_drops_its_setup_locks_after_the_one_in_flight() {
        let (directory, _saving) = bare();
        let held = directory.setup_lock("d1", "p1");
        directory.setup_lock("d1", "p2");
        directory.setup_lock("d2", "p1");
        let guard = held.lock().await;
        let directory = Arc::new(directory);
        let forgetting = tokio::spawn({
            let directory = Arc::clone(&directory);
            async move { directory.forget_setups("d1").await }
        });
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        assert!(!forgetting.is_finished(), "waits for the project's lock");
        drop(guard);
        forgetting.await.unwrap();
        let left: Vec<_> = directory
            .setup_locks
            .lock()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        assert_eq!(left, [("d2".to_owned(), "p1".to_owned())]);
    }

    #[tokio::test]
    async fn a_forgotten_project_drops_its_setup_lock() {
        let (directory, _saving) = bare();
        directory.setup_lock("d1", "p1");
        directory.setup_lock("d1", "p2");
        directory.drop_setup_lock("d1", "p1");
        let left: Vec<_> = directory
            .setup_locks
            .lock()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        assert_eq!(left, [("d1".to_owned(), "p2".to_owned())]);
    }

    /// A unit store that counts `start_unit` and can fail; it never has a live unit.
    #[derive(Default)]
    struct StubUnits {
        started: std::sync::atomic::AtomicUsize,
        fail: Option<micold_core::coordination::unit::UnitError>,
        seen: Mutex<Vec<(String, String, String)>>,
    }

    impl micold_core::fleet::store::UnitStore for StubUnits {
        fn ensure_coordinator(
            &self,
        ) -> Result<
            micold_core::coordination::unit::CoordinatorId,
            micold_core::coordination::unit::UnitError,
        > {
            unreachable!("the hook starts through start_unit")
        }
        fn start_unit(
            &self,
            new: micold_core::coordination::unit::NewUnit,
        ) -> Result<
            micold_core::coordination::unit::StoredUnit,
            micold_core::coordination::unit::UnitError,
        > {
            self.started
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.seen.lock().unwrap().push((
                new.project().to_owned(),
                new.worktree().to_owned(),
                new.daemon().to_owned(),
            ));
            Err(self
                .fail
                .clone()
                .unwrap_or(micold_core::coordination::unit::UnitError::NotFound))
        }
        fn live_unit(
            &self,
            _: &str,
            _: &str,
        ) -> Result<
            Option<micold_core::coordination::unit::StoredUnit>,
            micold_core::coordination::unit::UnitError,
        > {
            Ok(None)
        }
        fn units(
            &self,
        ) -> Result<
            Vec<micold_core::coordination::unit::StoredUnit>,
            micold_core::coordination::unit::UnitError,
        > {
            Ok(Vec::new())
        }
        fn set_state(
            &self,
            _: &micold_core::coordination::unit::UnitId,
            _: micold_core::coordination::unit::UnitState,
        ) -> Result<(), micold_core::coordination::unit::UnitError> {
            Ok(())
        }
        fn set_pr(
            &self,
            _: &micold_core::coordination::unit::UnitId,
            _: u64,
        ) -> Result<(), micold_core::coordination::unit::UnitError> {
            Ok(())
        }
        fn raise_attempt(
            &self,
            _: &micold_core::coordination::unit::UnitId,
        ) -> Result<u32, micold_core::coordination::unit::UnitError> {
            Ok(2)
        }
    }

    /// #2450: a store that fails, or a lost race on the live-unit index, after the daemon accepted
    /// the start is logged and ignored: `record_unit` returns, and it tried to start once.
    #[tokio::test]
    async fn a_failing_store_or_a_lost_race_does_not_fail_the_recording() {
        for fail in [
            micold_core::coordination::unit::UnitError::LiveUnitExists,
            micold_core::coordination::unit::UnitError::Store(
                micold_core::fleet::store::StoreError::Refused {
                    reason: "down".to_owned(),
                },
            ),
        ] {
            let (directory, _saving) = bare();
            let stub = Arc::new(StubUnits {
                fail: Some(fail),
                ..StubUnits::default()
            });
            let directory = directory.with_units(Some(stub.clone()));
            directory
                .record_unit("d1", "remote:github.com/acme/tool", "", "s1")
                .await;
            assert_eq!(stub.started.load(std::sync::atomic::Ordering::SeqCst), 1);
            assert_eq!(
                stub.seen.lock().unwrap()[0],
                (
                    "remote:github.com/acme/tool".to_owned(),
                    ".".to_owned(),
                    "d1".to_owned()
                ),
                "the project root is keyed ."
            );
        }
    }

    /// #2286 M9: the unit of a started session carries the session's id (the unit ladder matches a
    /// daemon's session summary to its unit by it), and only a live, unparked unit's daemon is watched.
    #[tokio::test]
    async fn a_recorded_unit_carries_its_session_and_only_live_units_are_watched() {
        use micold_core::coordination::unit::UnitState;
        use micold_core::fleet::store::{MemoryUnitStore, UnitStore};
        let (directory, _saving) = bare();
        let store = Arc::new(MemoryUnitStore::default());
        let directory = directory.with_units(Some(store.clone()));
        directory.record_unit("d1", "p", "w1", "s1").await;
        directory.record_unit("d2", "p", "w2", "s2").await;
        directory.record_unit("d3", "p", "w3", "s3").await;
        let rows = store.units().unwrap();
        let session_of = |worktree: &str| {
            rows.iter()
                .find(|u| u.record.worktree == worktree)
                .and_then(|u| u.session_id.clone())
        };
        assert_eq!(session_of("w1").as_deref(), Some("s1"));
        assert_eq!(session_of("w2").as_deref(), Some("s2"));
        let failed = rows.iter().find(|u| u.record.worktree == "w3").unwrap();
        store
            .set_state(&failed.record.id, UnitState::Failed)
            .unwrap();
        let watched = watched_daemons(&store.units().unwrap());
        assert_eq!(
            watched.into_iter().collect::<Vec<_>>(),
            ["d1".to_owned(), "d2".to_owned()],
            "a failed unit's daemon is not kept watched for it"
        );
    }

    /// #2450 FR-004: a live unit on the worktree means the session is that unit's: no new row.
    #[tokio::test]
    async fn a_session_beside_a_live_unit_records_nothing() {
        use micold_core::coordination::unit::NewUnit;
        use micold_core::fleet::store::{MemoryUnitStore, UnitStore};
        let (directory, _saving) = bare();
        let store = Arc::new(MemoryUnitStore::default());
        let live = store
            .start_unit(NewUnit::new("p", "w1", "d").unwrap())
            .unwrap();
        let directory = directory.with_units(Some(store.clone()));
        directory.record_unit("d1", "p", "w1", "s1").await;
        assert_eq!(store.units().unwrap(), [live]);
        // Another worktree of the project has no live unit: it is recorded.
        directory.record_unit("d1", "p", "w2", "s2").await;
        assert_eq!(store.units().unwrap().len(), 2);
    }
}
