//! The full client ↔ daemon message surface (contracts/messages.md).
//!
//! Two categories, distinguished by the envelope `kind` byte and by these two enums:
//!
//! - [`ClientMsg`] — client → daemon. Commands are fire-and-forget; requests are correlated by
//!   `req: u64` and resolve to exactly one outcome (FR-020, FR-031).
//! - [`DaemonMsg`] — daemon → client. State projection is pushed unsolicited; operation results are
//!   correlated back by `req`.
//!
//! Grid frames ([`crate::platform::protocol::grid::GridFrame`]) travel on the same stream under `kind = 1` and
//! are intentionally **not** a `DaemonMsg` variant — they are lossy/convergent where control messages
//! are ordered/lossless (messages.md §Ordering guarantees).
//!
//! Both binaries compile against this one definition; the `SCHEMA_HASH` guard (protocol.md §4) makes
//! any wire-visible edit here refuse a mismatched peer.

use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::coordination::runs::{GroupId, Integration, RunGroup};
use crate::coordination::work_order::WorkOrder;
use crate::platform::mcp::policy::CrossSessionAccess;
use crate::platform::memory::MemorySnapshot;
use crate::platform::protocol::grid::{LineId, WireLine, WireStyle};
use crate::platform::protocol::routing::{
    ConnResume, ConnectionId, ListKind, MissingDaemon, StreamEndReason,
};
use crate::platform::settings::DiffLayout;
use crate::platform::settings::{JiraBaseUrlChange, JiraConnectionChange};
use crate::platform::theme::ColorScheme;
use crate::review::comment::{CommentId, Move, Outcome, PrAnchor, ReviewComment, Scope};
use crate::review::marks::{ChangeId, ReviewMark};
use crate::review::pull_request::BranchPrState;
use crate::review::Side;
use crate::sessions::attention::{NotificationKind, NotificationKinds};
use crate::sessions::cli_reason::SpawnEnv;
use crate::sessions::plan_usage::UsageReading;
use crate::sessions::session::{
    AiCli, PermissionMode, SessionId, SessionKind, SessionLabel, SessionLocation, ShellInstanceId,
};
use crate::sessions::structured::permission::RequestKind;
use crate::sessions::structured::SequencedEvent;
use crate::trackers::jira::{JiraBaseUrl, JiraConnection};
use crate::workspaces::attach::{AttachItem, AttachResult, DiscoveryReport};
use crate::workspaces::naming::WorktreeNaming;
use crate::workspaces::setup::{RunId, SetupCommand, SetupRunSummary};
use crate::workspaces::worktree::{BranchCandidate, BranchSituation, CreateMode, CreateStage};

// ---------------------------------------------------------------------------------------------
// Client → Daemon
// ---------------------------------------------------------------------------------------------

/// Which of a session's processes an operation targets (feature 011). A session always has a
/// `Primary` process (its AI CLI or its mode-selected primary shell); `Shell(id)` names one of the
/// additional Regular-terminal instances.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SessionProcess {
    /// The session's primary process.
    Primary,
    /// An additional shell instance, by id.
    Shell(ShellInstanceId),
}

/// One terminal a client can show: a session's process (feature 484). Declared here, beside
/// [`SessionProcess`], because it is wire-visible (`SetViewedTerminals`) and `SCHEMA_HASH` covers
/// this file only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TerminalRef {
    /// The session the terminal belongs to.
    pub session: SessionId,
    /// Which of that session's processes.
    pub process: SessionProcess,
}

/// Where a reader of a terminal output log resumes (#2061): a position in one process's epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalLogCursor {
    /// The epoch of the process the position belongs to.
    pub epoch: u64,
    /// The byte position, from the process start.
    pub pos: u64,
}

/// The handshake secret as it travels on the wire, in a wrapper that will not print it.
///
/// This field used to be a bare `String`, and [`ClientMsg`] derives `Debug` — so one
/// `tracing::debug!(?msg)` anywhere on the receive path would have written the token into the
/// daemon's log verbatim, and a `{err:?}` on a decode failure could have carried it into a bug
/// report. [`crate::platform::protocol::auth::Token`] has had an opaque `Debug` since it was introduced, for
/// exactly that reason; the protection was being dropped at the moment the value crossed onto the
/// wire, which is the moment it reaches the most code (feature 027, T118 / rule P-3).
///
/// `#[serde(transparent)]`: the encoding is byte-for-byte what a `String` produced, in JSON and in
/// postcard alike. This is a `Debug` fix, not a wire change.
///
/// Declared here rather than beside `Token` deliberately. `SCHEMA_HASH` is computed over the text
/// of this file; a wire-visible type defined elsewhere could change its serde representation
/// without moving the hash, and two builds that disagree would then shake hands.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PresentedToken(String);

/// A daemon's start script and how it runs, as a client edits it (#2061 M6a3b): the `[startup]`
/// table without `env_file`, which only the machine's owner sets. Shared with the client API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct StartupScriptForm {
    /// Where the script is.
    pub source: StartupScriptSource,
    /// `startup.shell`; `None` is the daemon's default shell.
    #[serde(default)]
    pub shell: Option<String>,
    /// `startup.timeout_secs`, 1 to 3600; `None` is the daemon's default, 300.
    #[serde(default)]
    pub timeout_secs: Option<u64>,
    /// `startup.on_failure`.
    pub on_failure: StartupOnFailure,
    /// `startup.run`.
    pub run: StartupRunPolicy,
    /// `startup.export_env`.
    pub export_env: bool,
}

/// See [`StartupScriptForm::source`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StartupScriptSource {
    /// The script's text, kept by the daemon as `web-startup.sh` beside its configuration file.
    Inline(String),
    /// An absolute path of a script on the daemon's machine.
    File(String),
}

/// See [`StartupScriptForm::on_failure`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StartupOnFailure {
    /// The daemon refuses to start.
    Refuse,
    /// The daemon serves and reports the failure.
    Warn,
}

/// See [`StartupScriptForm::run`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StartupRunPolicy {
    /// On every start.
    EveryStart,
    /// Once, until what it reads changes.
    OncePerContainer,
}

/// A secret a client hands the daemon to store (a Jira API token, #2061 M5c2), in a wrapper whose
/// `Debug` does not print it, for the reason [`PresentedToken`] gives. `#[serde(transparent)]`:
/// encoded as the `String` it holds.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(transparent)]
pub struct SecretText(String);

impl SecretText {
    /// Wrap a secret.
    pub fn new(secret: impl Into<String>) -> Self {
        Self(secret.into())
    }

    /// The secret itself, for the one place that stores it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretText(<redacted>)")
    }
}

/// The session a new worktree is created with (feature 776, FR-006): whole or absent, never a
/// partial definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionDefinition {
    /// The AI CLI that backs the session.
    pub ai_cli: AiCli,
    /// The session's first input, typed once the CLI is ready. Non-empty after trim; an empty or
    /// blank prompt is `None` (see [`SessionDefinition::new`]).
    #[serde(default)]
    pub prompt: Option<String>,
}

impl SessionDefinition {
    /// A definition whose blank prompt is normalised to `None`.
    pub fn new(ai_cli: AiCli, prompt: Option<String>) -> Self {
        Self {
            ai_cli,
            prompt: prompt.filter(|p| !p.trim().is_empty()),
        }
    }
}

impl PresentedToken {
    /// Wrap a token for presentation.
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into())
    }

    /// The secret itself. Every caller of this is a place to check when auditing P-3.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for PresentedToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Not even a prefix: a partial leak is still a leak when it shrinks the search space.
        f.write_str("PresentedToken(<redacted>)")
    }
}

/// Identifies one client *process* — one window — across every connection it makes.
///
/// The protocol had no such thing until `010` BUG-022: a connection was identified by its
/// `ClientId`, which dies with it, and a client was described by its build string, which is
/// identical for every window of one binary. Between those two there was no way to say "the
/// connection that just attached and the connection that just dropped are the same window", and a
/// window whose keepalive expired therefore displaced *itself* on reconnect and locked itself out
/// of its own project.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ClientInstance {
    /// The client process's OS pid. Human-facing: it is what a banner can name so that two windows
    /// of one build are told apart by something the user can also see in a process list. Not
    /// unique on its own — pids are reused, and two clients dialling one daemon need not share a
    /// host — which is what `nonce` is for.
    pub pid: u32,
    /// A per-process random token. This is what makes the identity *unique*; comparisons are on
    /// the whole struct, never on `pid` alone.
    pub nonce: String,
}

impl ClientInstance {
    /// This process's instance, generated once and stable for the life of the process.
    ///
    /// Stability across reconnects is the entire point: a window that reconnects must present the
    /// same instance it presented before, or the daemon's refusal and displacement frames cannot
    /// be recognised as being about itself.
    pub fn current() -> Self {
        static CURRENT: std::sync::OnceLock<ClientInstance> = std::sync::OnceLock::new();
        CURRENT
            .get_or_init(|| ClientInstance {
                pid: std::process::id(),
                nonce: uuid::Uuid::new_v4().simple().to_string(),
            })
            .clone()
    }
}

/// Who a client is, as the daemon reports it to *other* clients: a build string to show and an
/// instance to compare.
///
/// Both halves are load-bearing and neither substitutes for the other. `build` is what a person
/// reads; `instance` is what a window compares against its own to know whether a displacement or a
/// refusal is about itself (`010` BUG-022) — a comparison `build` cannot make, because two windows
/// of one binary carry the same one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientIdentity {
    /// The client's human-facing build string.
    pub build: String,
    /// The client's process instance.
    pub instance: ClientInstance,
}

/// The `client_build` of the orchestrator's own conversation that relays a web window's view
/// (#2061 M5g1). The daemon counts its report as a window in view, but never sends a reveal or a
/// Session error notice to it: it shows nobody anything.
pub const VIEW_RELAY_BUILD: &str = "orchestrator-view";

impl ClientIdentity {
    /// Whether this is the orchestrator's relay of a web window's view ([`VIEW_RELAY_BUILD`]).
    pub fn is_view_relay(&self) -> bool {
        self.build == VIEW_RELAY_BUILD
    }

    /// Build an identity from its two halves.
    pub fn new(build: impl Into<String>, instance: ClientInstance) -> Self {
        Self {
            build: build.into(),
            instance,
        }
    }

    /// Whether this identity names `instance` — i.e. the same window.
    pub fn is(&self, instance: &ClientInstance) -> bool {
        self.instance == *instance
    }
}

impl fmt::Display for ClientIdentity {
    /// The banner form. Names the window, not only the build: `010` BUG-023 filed the build-only
    /// string as naming nothing, because it is the same for the window reading it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (window {})", self.build, self.instance.pid)
    }
}

/// A message from a client to the daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientMsg {
    // --- Connection ---
    /// Handshake. Both `protocol_version` **and** `schema_hash` must match (Decision 4).
    Hello {
        /// The client's compiled [`crate::platform::protocol::version::PROTOCOL_VERSION`].
        protocol_version: u32,
        /// The client's compiled [`crate::platform::protocol::version::SCHEMA_HASH`].
        schema_hash: [u8; 32],
        /// Human-facing build string for diagnostics.
        client_build: String,
        /// Which *window* this is (`010` BUG-022). Unlike `client_build` it is unique per client
        /// process and stable across the connections that process makes, so the daemon can tell
        /// another window's attach from this one's reconnect — and so a client can recognise a
        /// displacement or a refusal that names itself.
        client_instance: ClientInstance,
        /// The client's compiled [`crate::platform::protocol::version::PACKAGE_VERSION`] — changes on every
        /// release, wire-visible or not, so a same-contract `.deb` upgrade over an already-running
        /// daemon is still detected (FR-022a, BUG-002).
        client_package_version: String,
        /// The shared secret, when the daemon is expected to require one (feature 027, R1).
        ///
        /// `None` for the host-process placement, whose `0700`-guarded socket authenticates by
        /// filesystem permission already. `Some` for the sandbox, whose loopback TCP transport
        /// authenticates nobody — which is why this field and the version bump arrive together.
        auth_token: Option<PresentedToken>,
        /// The client's compiled [`crate::platform::protocol::version::BUILD_FINGERPRINT`] (feature 027, R8).
        client_fingerprint: String,
        /// Whether a fingerprint mismatch is a refusal.
        ///
        /// Set by the **client**, because the client is what knows where the daemon's image came
        /// from: a locally built one shares this client's working tree and has no business
        /// disagreeing, while a released one was built separately and legitimately differs.
        require_fingerprint_match: bool,
    },
    /// Attach to a project. `force = true` is a confirmed takeover, only sent after explicit user
    /// confirmation (FR-023).
    Attach {
        /// Project identity path.
        project: PathBuf,
        /// Whether to displace the current holder.
        force: bool,
    },
    /// Release a project attachment.
    Detach {
        /// Project identity path.
        project: PathBuf,
    },
    /// Clean disconnect. Does **not** stop sessions.
    Goodbye,
    /// The client's resolved light/dark scheme (`006` FR-003a, BUG-007). Sent on every connection
    /// before `Attach` and again whenever it changes; the daemon answers the dynamic-colour queries
    /// (`OSC 10/11/12`) from the last one any client sent, and never acknowledges it
    /// (`contracts/messages.md`, `contracts/protocol.md` §8 of `010`).
    TerminalColorScheme {
        /// The scheme the client's window is drawn in.
        scheme: ColorScheme,
    },
    /// What this window has in view (feature 039, W1.1). Sent once after every `Welcome` and
    /// again whenever the value changes. Not an operation: there is no `req` and no reply, and it
    /// needs no project attachment (W1.5, W1.6).
    WindowView {
        /// The window has keyboard focus.
        focused: bool,
        /// The session the window has in view. `Some` only with `focused: true`.
        in_view: Option<SessionId>,
    },
    /// This window asks to be the one that raises the notification for a session's attention event
    /// (feature 039, W1.3). Answered with [`DaemonMsg::AttentionGranted`] to this connection only,
    /// or not at all when the event was granted already.
    AttentionClaim {
        /// The session that changed.
        session: SessionId,
        /// The `attention_seq` being claimed.
        seq: u64,
    },
    /// A notification for `session` was clicked in this window: ask for the session to be shown
    /// (feature 039, W3). The service forwards it as [`DaemonMsg::RevealSession`] to exactly one
    /// window (W3.1) without checking that the project or session exists (W3.2), and changes
    /// nothing (W3.3). Not an operation: no `req`, no reply, no attachment needed.
    SessionReveal {
        /// The project the session belongs to.
        project: PathBuf,
        /// The session to show.
        session: SessionId,
        /// The Wayland activation token of the click, when the notification service sent one
        /// (W3.4). The service forwards it unread.
        activation: Option<String>,
    },

    // --- Session commands (fire-and-forget) ---
    /// Append input bytes to a session's PTY. `serial` is monotonic per session and exists to
    /// detect loss, never to enable coalescing — input is an append-only log (G2).
    SessionInput {
        /// Target session.
        session: SessionId,
        /// Monotonic per-session serial.
        serial: u64,
        /// The raw VT bytes (the client already translated keys, FR-019).
        bytes: Vec<u8>,
        /// Which of the session's processes receives the bytes; `None` is the attached process
        /// (feature 484).
        #[serde(default)]
        process: Option<SessionProcess>,
    },
    /// Resize a session's PTY / grid.
    SessionResize {
        /// Target session.
        session: SessionId,
        /// New column count.
        cols: u16,
        /// New row count.
        rows: u16,
        /// Resize this process's PTY only; `None` is every process of the session (feature 484). A
        /// structured session's AI process has no PTY and refuses a `Some` (feature 938, FR-019).
        #[serde(default)]
        process: Option<SessionProcess>,
    },
    /// Start (or resume) a session: `Idle | Failed | InterruptedResumable` → `Starting`.
    SessionStart {
        /// Target session.
        session: SessionId,
        /// The caller explicitly asks for another session beside the location's live one (feature
        /// 776, FR-015). Absent means `false`. Carried only until its milestone gives it effect.
        #[serde(default)]
        allow_additional_session: bool,
    },
    /// A user's manual restart of the session's AI CLI: as `SessionStart`, after re-sourcing the
    /// environment-include script for the session's directory (011 FR-007(b), BUG-442). A plain
    /// `SessionStart` (selecting a session, reconnecting) is served the cached environment.
    SessionRestart {
        /// Target session.
        session: SessionId,
        /// The caller explicitly asks for another session beside the location's live one (feature
        /// 776, FR-015). Absent means `false`. Carried only until its milestone gives it effect.
        #[serde(default)]
        allow_additional_session: bool,
    },
    /// Make `id` the main session of its location (feature 776, FR-021): the daemon sets `main` on
    /// it and clears it on the location's other sessions in one persisted write. Fire-and-forget:
    /// the catalog update is the answer. A no-op for an unknown, archived or already-main id.
    SessionSetMain {
        /// The session to make main.
        id: SessionId,
    },
    /// Clear `session`'s "lost to OOM" marker (#2383, FR-011). Fire-and-forget: the catalog update
    /// is the answer. A no-op for an unknown or unflagged session.
    SessionDismissLostToOom {
        /// The session whose marker to clear.
        session: SessionId,
    },
    /// Graceful stop → `Idle`, no restart.
    SessionStop {
        /// Target session.
        session: SessionId,
    },
    /// Force-kill via the escalation ladder.
    SessionKill {
        /// Target session.
        session: SessionId,
    },
    /// Write `0x03` to the PTY master (never a real signal — protocol.md §7).
    SessionInterrupt {
        /// Target session.
        session: SessionId,
    },

    // --- Shell instances (feature 011): a session hosts one primary process (AI CLI or shell) plus
    // any number of additional Regular-terminal shell instances; exactly one is *attached* (viewed +
    // driven) at a time. Input/grid frames stay `SessionId`-addressed and route to the attached one.
    /// Choose which of a session's processes is attached (streamed + receives input).
    SessionAttachProcess {
        /// Target session.
        session: SessionId,
        /// Which process to attach.
        process: SessionProcess,
    },
    /// Open (spawn) an additional shell instance for a session (the client owns the id).
    SessionOpenShell {
        /// Target session.
        session: SessionId,
        /// The new instance's id (client-allocated; unique within the session).
        instance: ShellInstanceId,
    },
    /// Close (kill) a session's shell instance.
    SessionCloseShell {
        /// Target session.
        session: SessionId,
        /// The instance to close.
        instance: ShellInstanceId,
    },
    /// Restart (kill + respawn) a session's shell instance.
    SessionRestartShell {
        /// Target session.
        session: SessionId,
        /// The instance to restart.
        instance: ShellInstanceId,
    },

    // --- View commands ---
    /// Choose which session receives full grid streaming; `None` means none is viewed (FR-016).
    SetViewedSession {
        /// Project identity path.
        project: PathBuf,
        /// The viewed session, or `None`.
        session: Option<SessionId>,
    },
    /// Choose exactly which terminals this client streams for `project` (feature 484): up to six
    /// `(session, process)` pairs, replacing the previous set. The first is the foreground one.
    SetViewedTerminals {
        /// Project identity path.
        project: PathBuf,
        /// The terminals shown, in pane order.
        terminals: Vec<TerminalRef>,
    },
    /// Store the project's pane layout (feature 484): the JSON of the stored form, or `None` to
    /// clear it. Invalid layouts are rejected and the stored one kept.
    SetPaneLayout {
        /// Project identity path.
        project: PathBuf,
        /// The layout JSON.
        layout: Option<String>,
    },
    /// Request scrollback by `LineId` range. Advisory, never an error (protocol.md §6).
    ScrollbackRequest {
        /// Target session.
        session: SessionId,
        /// Correlation id.
        req: u64,
        /// The requested line-id ranges.
        ranges: Vec<Range<LineId>>,
    },

    // --- Mutating requests (correlated) ---
    /// Add a project to the catalog.
    ProjectAdd {
        /// Correlation id.
        req: u64,
        /// Project path.
        path: PathBuf,
    },
    /// Add a project by GitHub URL (#2081): the daemon registers it `cloning`, answers at once
    /// with the project, and clones in the background. Refused `invalid_url` or `no_clone_root`.
    ProjectAddUrl {
        /// Correlation id.
        req: u64,
        /// The repository's URL, as the user gave it.
        url: String,
    },
    /// Record that a project already in the catalog is now the active one, so it is the project
    /// the next launch restores (002 FR-010/FR-011, BUG-003). Refused as `NotFound` when the path
    /// is unknown or its folder is unavailable — the catalog never names such a project as last
    /// active (FR-023).
    ProjectActivate {
        /// Correlation id.
        req: u64,
        /// Project path.
        path: PathBuf,
    },
    /// Remove a project from the catalog.
    ProjectRemove {
        /// Correlation id.
        req: u64,
        /// Project path.
        path: PathBuf,
    },
    /// Rename a project's display name.
    ProjectRename {
        /// Correlation id.
        req: u64,
        /// Project path.
        path: PathBuf,
        /// New display name.
        display_name: String,
    },
    /// Make sure `dest` holds a clone of `url` (feature 686, FR-007): clone it when absent, fetch
    /// when present. `dest` must lie under the daemon's `storage.clone_root`. Answered by
    /// [`DaemonMsg::RepoCloned`] or [`DaemonMsg::RepoCloneFailed`].
    RepoClone {
        /// The remote's URL.
        url: String,
        /// The absolute POSIX path of the clone on the daemon's host.
        dest: String,
    },
    /// Create a worktree under a project.
    WorktreeCreate {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// Branch to create/check out.
        branch: String,
        /// Worktree directory name.
        dir_name: String,
        /// How to obtain the branch: a fresh one, an existing local one, a forced replacement, or
        /// one tracking a remote (feature 016). The daemon re-verifies this against a fresh
        /// pre-flight before acting (FR-009).
        mode: CreateMode,
        /// The session defined at start (feature 776, FR-006): `None` creates the worktree with no
        /// session, as before. An older frame without the field decodes as `None`.
        #[serde(default)]
        session: Option<SessionDefinition>,
    },
    /// Do one project's git work for the orchestrator (#2126, FR-019, contracts/work-order.md):
    /// sent only to a daemon that announced `work-order/1`. The daemon runs it as the
    /// [`ClientMsg::WorktreeCreate`] of [`WorkOrder::worktree_create`] on `project`, and answers
    /// it as that: [`OperationResult::WorktreeCreated`] or an operation error. A
    /// [`WorkOrderKind::Clone`](crate::coordination::work_order::WorkOrderKind::Clone) order is answered as a
    /// `ProjectAddUrl`. It carries a token only for a daemon that announced `task-token/1`.
    WorkOrder {
        /// Correlation id.
        req: u64,
        /// The project's path on this daemon (its placement).
        project: PathBuf,
        /// The order, boxed so this variant stays near the others' size (serde is unchanged).
        order: Box<WorkOrder>,
    },
    /// Replace the value of the token named `token_name` held for the tasks `task_ids` (#2126
    /// M5b, FR-010), before the next helper answer. Sent only to a daemon that announced
    /// `task-token/1`; answered with nothing.
    TokenUpdate {
        /// The token's name.
        token_name: String,
        /// The new value.
        value: crate::access::scoped_credential::SecretToken,
        /// The tasks that hold it on this daemon.
        task_ids: Vec<crate::coordination::work_order::TaskId>,
    },
    /// Drop the token named `token_name` held for `task_ids` (#2126 M5b, FR-010): the helper then
    /// fails naming the token. Sent only to a daemon that announced `task-token/1`.
    TokenRevoke {
        /// The token's name.
        token_name: String,
        /// The tasks that hold it on this daemon.
        task_ids: Vec<crate::coordination::work_order::TaskId>,
    },
    /// Replace the value of the upstream credential named `upstream_name` held for `task_ids`
    /// (#2175 M16), before the next relayed call. Sent only to a daemon that announced
    /// `mcp-relay/1`; answered with nothing.
    UpstreamUpdate {
        /// The upstream's name.
        upstream_name: String,
        /// The new value.
        value: crate::access::scoped_credential::SecretToken,
        /// The tasks that hold it on this daemon.
        task_ids: Vec<crate::coordination::work_order::TaskId>,
    },
    /// Drop the upstream credential named `upstream_name` held for `task_ids` (#2175 M16): the
    /// relay then answers 401 naming it. Sent only to a daemon that announced `mcp-relay/1`.
    UpstreamRevoke {
        /// The upstream's name.
        upstream_name: String,
        /// The tasks that hold it on this daemon.
        task_ids: Vec<crate::coordination::work_order::TaskId>,
    },
    /// The task is over: drop its holding and remove its socket (#2126 M5b, FR-009). Sent only to
    /// a daemon that announced `task-token/1`.
    EndTask {
        /// The task.
        task_id: crate::coordination::work_order::TaskId,
    },
    /// What this daemon holds now (#2126 M6, FR-017, SC-007): the name, project and task of each
    /// handed token, never a value. Answered [`OperationResult::HeldTokens`]. Sent only to a daemon
    /// that announced `held-tokens/1`.
    HeldTokensList {
        /// Correlation id.
        req: u64,
    },
    /// Start, or resume after a cut, step 1 of the migration of this daemon's projects and
    /// per-daemon token (#2126 M6, FR-012, FR-024, contracts/migration.md): answered
    /// [`OperationResult::MigrationUpload`] with the id of its marker, or
    /// [`OperationResult::MigrationDone`] once step 1 is recorded confirmed. Sent only to a daemon
    /// that announced `migration/1`.
    ///
    /// With `format: 2` (#2126 M8, sent only to a daemon that announced `migration/2`) it is step 2:
    /// the upload carries each project's Jira settings and no token, under a marker of its own,
    /// and [`OperationResult::MigrationDone`] answers once step 2 is recorded confirmed.
    MigrationStart {
        /// Correlation id.
        req: u64,
        /// The step's format: absent (an orchestrator of M6 or M7) is step 1.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        format: Option<u32>,
    },
    /// The orchestrator imported the upload: the daemon adopts it without ending a session and
    /// answers [`OperationResult::MigrationComplete`] (step 3).
    MigrationAck {
        /// Correlation id.
        req: u64,
        /// What was imported.
        ack: crate::fleet::migration::MigrationAck,
    },
    /// The orchestrator recorded the migration confirmed (step 4): the daemon deletes its token
    /// file and marker, records step 1 confirmed and answers `OperationOk(Ack)`; `projects.json`
    /// and the per-project settings stay.
    MigrationConfirmed {
        /// Correlation id.
        req: u64,
        /// The upload's id.
        migration_id: String,
    },
    /// The import failed: the daemon keeps every file and its marker, and answers
    /// `OperationOk(Ack)`; the next link retries with the same id.
    MigrationFailed {
        /// Correlation id.
        req: u64,
        /// The upload's id.
        migration_id: String,
        /// Why, as a refusal reason.
        code: String,
    },
    /// The person has been told what [`DaemonMsg::EnvNotice`] says (#2175, FR-046): the daemon
    /// stops sending it, once.
    EnvNoticeAck,
    /// Ask for the daemon's memory state (#2383, FR-012); answered with [`DaemonMsg::Memory`].
    MemoryRequest,
    /// Run the Claude sign-in check now, joining one in flight (#1952, FR-011); answered with
    /// [`DaemonMsg::ClaudeState`].
    ClaudeStateRefresh,
    /// Classify what stands between the user and a new worktree on `branch`, so the client can
    /// offer reuse/overwrite instead of failing (feature 016, FR-001). Read-only — the daemon
    /// mutates nothing while answering this.
    BranchPreflight {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// Branch name the client derived or the user selected.
        branch: String,
        /// Worktree directory name that would be created, for the directory-clash check.
        dir_name: String,
    },
    /// Ask whether `path` is the ROOT of a git repository — the open-project gate (FR-001a) —
    /// answered by the daemon's git rather than the client's (feature 027, research R2 part 2).
    ///
    /// Read-only: the daemon runs `git rev-parse --show-toplevel` and mutates nothing.
    ///
    /// The client asks this only when it has no git view of the daemon's filesystem: a Windows
    /// host cannot mount `C:\Users\u\p` at that path inside a Linux container, so the two sides
    /// see different absolute paths and git's worktree metadata — which stores absolute paths —
    /// would disagree. A remote daemon has no shared filesystem at all. On Linux and macOS the
    /// mount is the identity and the client answers this itself, without a round trip.
    RepoRootQuery {
        /// Correlation id.
        req: u64,
        /// The directory the user chose, **as the daemon will see it**.
        path: PathBuf,
    },
    /// List every local and remote-tracking branch, annotated with why each is unavailable, for
    /// the existing-branch picker (feature 016, FR-011). Reads local ref storage only — the daemon
    /// never contacts a remote for this (FR-020).
    BranchList {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
    },
    /// List the project repository's own remotes and their URLs, in config order (feature 034,
    /// FR-002), so the client can find the GitHub repository behind them. Reads local config
    /// only; the daemon never contacts a remote for this. A non-repository is refused exactly as
    /// [`ClientMsg::BranchList`] refuses it.
    RemoteList {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
    },
    /// The project repository's open GitHub issues, most recently updated first, read with this
    /// machine's own `gh` login (#2061 M4c1, decision D7): the repository's listing, or GitHub's
    /// search for `search`. Answered [`OperationResult::Issues`], or an `OperationError` of kind
    /// `Refused` whose `detail` is the reason's code (`github_disabled`, `no_github_remote`,
    /// `gh_missing`, ...; see `micold_daemon::trackers::github_reads::GithubRefusal`).
    IssueList {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// Search text; `None` lists the open issues.
        search: Option<String>,
    },
    /// The pull request, check and issue status of each of the project's worktrees, read with
    /// this machine's own `gh` login (#2061 M4c1). Answered [`OperationResult::ReviewStatus`], or
    /// refused as [`ClientMsg::IssueList`] is but never `github_disabled`: a part turned off in
    /// Settings (pull requests, issues) is left out of the rows instead.
    ReviewStatus {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
    },
    /// The connected Jira project's open tickets, most recently updated first, or Jira's hits for
    /// `search` (#2061 M4c3, decision D7): read with the connection saved in Settings and the API
    /// token in this machine's token file, which never leaves it. Answered
    /// [`OperationResult::Tickets`], or an `OperationError` of kind `Refused` whose `detail` is the
    /// reason's code (`jira_disabled`, `not_connected`, `no_token`, `credentials_refused`, ...; see
    /// `micold_daemon::trackers::jira_reads::JiraRefusal`).
    TicketList {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// Search text; `None` lists the open tickets.
        search: Option<String>,
    },
    /// Whether a Jira API token for `project` is stored on this machine (#2061 M5c2). Answered
    /// [`OperationResult::JiraToken`]; the token itself never leaves the machine.
    JiraTokenState {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
    },
    /// Store `project`'s Jira API token in this machine's token file (`<data_dir>/jira/<project
    /// id>.token`, mode 0600), or remove it for `None` (#2061 M5c2). Answered
    /// [`OperationResult::JiraToken`]; a blank token is refused `invalid_token`, a failed write
    /// `io_failed`.
    JiraTokenSet {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// The token; `None` removes the stored one.
        token: Option<SecretText>,
    },
    /// Whether this machine uses a stored GitHub token for its git and `gh`, and whether one is
    /// stored (#2061 M5d2). Answered [`OperationResult::GithubTokens`]; the token itself never
    /// leaves the machine.
    GithubTokensState {
        /// Correlation id.
        req: u64,
    },
    /// Turn the "GitHub tokens" opt-in on or off (#2061 M5d2): only while it is on does this
    /// machine's git and `gh` use the stored token. Answered [`OperationResult::GithubTokens`]; a
    /// failed write is refused `io_failed`.
    GithubTokensEnable {
        /// Correlation id.
        req: u64,
        /// The opt-in.
        enabled: bool,
    },
    /// Store this machine's GitHub token (`<data_dir>/github/token`, mode 0600), or remove it for
    /// `None` (#2061 M5d2). Answered [`OperationResult::GithubTokens`]; a blank token is refused
    /// `invalid_token`, a failed write `io_failed`.
    GithubTokenSet {
        /// Correlation id.
        req: u64,
        /// The token; `None` removes the stored one.
        token: Option<SecretText>,
    },
    /// The label-to-type mapping in this machine's settings file (#2061 M5c2). Answered
    /// [`OperationResult::LabelMapping`].
    LabelMappingGet {
        /// Correlation id.
        req: u64,
    },
    /// Replace the label-to-type mapping in this machine's settings file, leaving every other
    /// setting as the file has it (#2061 M5c2). Answered [`OperationResult::LabelMapping`] with the
    /// mapping read back; a blank or repeated label is refused `invalid_mapping`, a failed write
    /// `io_failed`.
    LabelMappingSet {
        /// Correlation id.
        req: u64,
        /// The mapping, in order.
        entries: Vec<crate::trackers::issue_types::LabelTypeEntry>,
    },
    /// The SSH host aliases that the user's machine resolves to github.com or ssh.github.com with
    /// `ssh -G` (#1475), lower-cased. A container daemon has no `~/.ssh/config` to resolve them
    /// with itself, so the client tells it. The daemon adds them to the set it already holds and
    /// treats a remote on one of these hosts as GitHub's: the issue source, an issue-driven
    /// `create_worktree` and the scoped credential's targets. Only compared, never run. Unanswered.
    SshHostAliases {
        /// The aliases of github.com, lower-cased.
        github_hosts: Vec<String>,
    },
    /// Ask what `project` offers to attach: the stored provider sessions the catalog does not
    /// hold (features 582, 552). Read-only; answered with [`DaemonMsg::AttachReport`].
    AttachDiscover {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
    },
    /// Attach `targets` in one action (feature 582): one catalog write and one broadcast for the
    /// whole batch. Answered with [`OperationResult::AttachApplied`].
    AttachApply {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// What to attach.
        targets: Vec<AttachItem>,
    },
    /// Ask, for each merged pull request's branch, whether the local branch holds commits beyond
    /// the pull request's last commit (feature 040, FR-015, FR-017). Read-only and local: the
    /// daemon reads refs and the object store, fetches nothing and writes nothing. At most 50
    /// queries; a longer list is refused. A non-repository is refused exactly as
    /// [`ClientMsg::RemoteList`] refuses it.
    MergedBranchCheck {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// The branches to check, each with its pull request's last commit.
        checks: Vec<MergedBranchQuery>,
    },
    /// Show a worktree the repository already knows about that lives outside the directory this
    /// app creates its own in (016 BUG-002, FR-027). **Mutates nothing but the app's own settings**
    /// — no git command runs, because the worktree is already registered, which is precisely why it
    /// could block a branch. Idempotent.
    WorktreeInclude {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// Absolute path of the worktree to show.
        path: PathBuf,
    },
    /// Stop showing an included worktree (016 BUG-002, FR-030). Removes it from the list and leaves
    /// it exactly as it is on disk. Idempotent.
    WorktreeExclude {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// Absolute path of the worktree to stop showing.
        path: PathBuf,
    },
    /// Delete a worktree. `stop_sessions` MUST be true if sessions are live, else it fails (W2).
    WorktreeDelete {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// Worktree directory name.
        dir_name: String,
        /// Whether to stop live sessions first.
        stop_sessions: bool,
        /// Whether to also delete the worktree's git branch (feature 013, FR-011/FR-012).
        /// `true` is today's (and the spec's) default; `false` keeps the branch.
        delete_branch: bool,
    },
    /// Re-read a project's worktrees from git + the filesystem, on the user's explicit request
    /// (feature 029, FR-003). **Mutates nothing** — neither the repository nor the app's own
    /// settings. Idempotent, and safe to send at any time a project is open.
    ///
    /// Correlated despite mutating nothing, for the reason [`ClientMsg::BranchList`] is and one
    /// more that is load-bearing: the reply is the only thing that ends the refresh control's
    /// busy state (029 FR-007), and an uncorrelated request could not.
    ///
    /// The refreshed listing is **not** in the reply — it arrives as the `CatalogChanged` the
    /// daemon already broadcasts, so a refreshed listing travels the one path every other listing
    /// travels. That is 029 FR-004's implementation, not merely its consequence: a user must not
    /// be able to tell which trigger produced the list, and one path guarantees that where two
    /// kept in agreement would only promise it.
    WorktreeRefresh {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
    },
    /// Rename a worktree's display name.
    WorktreeRename {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// Worktree directory name.
        dir_name: String,
        /// New display name.
        display_name: String,
    },
    /// Create a session bound to a worktree.
    SessionCreate {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// Worktree directory name.
        worktree_dir: String,
        /// Which AI CLI to run (feature 026, FR-004). The **client** resolves default-or-override
        /// and sends the answer, so no launch depends on the two processes agreeing about a file.
        /// The daemon does read `settings.json` — `Catalog::new` loads it at boot — it is simply
        /// not asked to make this choice.
        provider: AiCli,
        /// The caller explicitly asks for another session beside the location's live one (feature
        /// 776, FR-015). Absent means `false`. `true` skips the occupancy check: the session is created beside the existing one.
        #[serde(default)]
        allow_additional_session: bool,
        /// How the session runs its CLI (feature 938, FR-001). Absent means
        /// [`SessionKind::Terminal`]. `Structured` for a CLI without a structured mode is refused
        /// with the `KindRefusal` sentence and writes no record (FR-003).
        #[serde(default)]
        kind: SessionKind,
        /// The structured session's permission mode (#942, FR-013). Absent means
        /// [`PermissionMode::Default`]; an explicit mode here is kept as sent (the orchestrator
        /// names it from a client's choice). The daemon's own creates of a new session with no
        /// kind given (MCP, work-order session definitions) resolve it as structured for Claude
        /// Code and pick Auto themselves, superseding #2206 FR-005 for those (#2225 FR-008); this
        /// field stays a [`SessionKind`] on the wire. Another mode with `kind: Terminal` is
        /// refused with the `ModeRefusal` sentence and writes no record (FR-018).
        #[serde(default)]
        permission_mode: PermissionMode,
        /// The session's first input, typed once its CLI is ready, as a new worktree's session
        /// definition types it (feature 776; #2061 M6c3). Absent or blank types nothing. The
        /// answer does not wait for it, and it is never logged. Always written: postcard is not
        /// self-describing, so a peer's frame must carry it (JSON without it reads as `None`).
        #[serde(default)]
        first_prompt: Option<String>,
        /// The structured session's model, stored before its first launch so the first prompt
        /// runs on it (#1737 M2). Absent is the CLI's default. Sent only to a daemon whose
        /// protocol version is at least `MODEL_AT_CREATE_PROTOCOL_VERSION`; always written, as
        /// postcard is not self-describing.
        #[serde(default)]
        model: crate::sessions::structured::model::ModelChoice,
        /// Its effort, stored with the model (#2811). Sent only to a daemon announcing
        /// `session-picks/1`.
        #[serde(default)]
        effort: crate::sessions::structured::effort::EffortChoice,
    },
    /// A user message for a structured session (feature 938, FR-008; feature 941): written to its
    /// CLI as one stream-json user message, or queued while a turn is open. Answered
    /// `OperationOk(Ack)` once written or queued (the `StructuredInput` that follows says which);
    /// `OperationError` with the `UserMessageRefusal` sentence when there is nothing to send, the
    /// session is not running or is a terminal one, or with the `AttachmentRefusal` sentence when
    /// the pictures pass the limits. Neither the text nor the pictures are ever logged.
    SessionUserMessage {
        /// Correlation id.
        req: u64,
        /// Target session.
        session: SessionId,
        /// The message, delivered unchanged.
        text: String,
        /// The pictures, in the order attached (feature 941, FR-027).
        #[serde(default)]
        images: Vec<ImageAttachment>,
    },
    /// Delete a session record.
    SessionDelete {
        /// Correlation id.
        req: u64,
        /// Target session.
        session: SessionId,
    },
    /// Set service-owned settings: the scrollback limit (FR-012a) and/or the environment-include
    /// setting (FR-012b). Each field is independently optional — `None` leaves that setting
    /// unchanged.
    SettingsSet {
        /// Correlation id.
        req: u64,
        /// New scrollback line cap, or `None` to leave unchanged.
        scrollback_lines: Option<usize>,
        /// New environment-include enabled flag, or `None` to leave unchanged.
        env_include_enabled: Option<bool>,
        /// New environment-include script path, or `None` to leave unchanged.
        env_include_script_path: Option<String>,
        /// New environment-include timeout in seconds, or `None` to leave unchanged.
        env_include_timeout_secs: Option<u64>,
        /// New default AI CLI, or `None` to leave unchanged (feature 026, FR-003).
        default_ai_cli: Option<AiCli>,
        /// New default prompt template, or `None` to leave unchanged (feature 1161, FR-001).
        default_prompt_template: Option<String>,
        /// Load Pi's activity component into new Pi sessions, or `None` to leave unchanged
        /// (feature 029, FR-012e).
        pi_activity_component: Option<bool>,
        /// Save terminal history to disk, or `None` to leave unchanged (feature 041, FR-026).
        save_terminal_history: Option<bool>,
        /// Bind new sessions to the service's tool server, or `None` to leave unchanged
        /// (feature 034, FR-004).
        tool_server_enabled: Option<bool>,
        /// Whether agents may read and type into other sessions, or `None` to leave unchanged
        /// (feature 034, FR-016).
        cross_session_access: Option<CrossSessionAccess>,
        /// Read and show pull request status, or `None` to leave unchanged (feature 040,
        /// FR-029).
        pr_status_enabled: Option<bool>,
        /// Guard new sessions to their own worktree, or `None` to leave unchanged (feature 1210,
        /// FR-008).
        worktree_guard_enabled: Option<bool>,
        /// Turn the Jira integration on or off, or `None` to leave unchanged (feature 533,
        /// FR-002).
        jira_enabled: Option<bool>,
        /// Upsert or remove one project's Jira connection, or `None` to leave them unchanged
        /// (feature 533, FR-006). Per project, so two windows saving different projects never
        /// overwrite each other. Carries no token.
        jira_connection: Option<JiraConnectionChange>,
        /// Turn the GitHub issues integration on or off, or `None` to leave unchanged (feature
        /// 1102, FR-001).
        github_issues_enabled: Option<bool>,
        /// Set or clear one project's Jira base URL, or `None` to leave every project's unchanged
        /// (feature 1122, D4, contracts/wire.md W2). Per project, so two windows saving different
        /// projects never overwrite each other. Boxed so the rarely sent change does not grow
        /// every `ClientMsg` (clippy::large_enum_variant).
        jira_base_url: Option<Box<JiraBaseUrlChange>>,
        /// Raise desktop notifications, or `None` to leave unchanged (feature 039, FR-026).
        desktop_notifications: Option<bool>,
        /// The per-kind switches, all four at once, or `None` to leave them unchanged
        /// (feature 613, W5.4).
        notification_kinds: Option<NotificationKinds>,
        /// The long-task threshold in seconds, or `None` to leave it unchanged (feature 613,
        /// W5.6). The service clamps it into 10–3600 (FR-026).
        long_task_threshold_secs: Option<u64>,
        /// The Changes view's diff layout, or `None` to leave unchanged (feature 482, R12).
        diff_layout: Option<DiffLayout>,
        /// Show Claude plan usage, or `None` to leave unchanged (feature 490, W3).
        plan_usage_enabled: Option<bool>,
        /// The plan-usage warning threshold in percent, or `None` to leave it unchanged (feature
        /// 490, W3). The service clamps it into 50–100 (FR-005).
        plan_usage_warn_percent: Option<u8>,
    },

    // --- Review comments (feature 482, contracts/review-wire.md) ---
    /// Change an entry's review comments (W1–W5). Answered `OperationOk(Ack)` once the change is
    /// stored, and pushed to every attached client as [`DaemonMsg::ReviewChanged`].
    ReviewEdit {
        /// Correlation id.
        req: u64,
        /// The project.
        project: PathBuf,
        /// The worktree directory name; `""` is the Default entry (the project root).
        worktree_dir: String,
        /// What to change.
        edit: ReviewEditOp,
    },
    /// Send the entry's pending comments to its session as one prompt (W6–W10). Answered
    /// `OperationOk(ReviewSent)` once delivered.
    ReviewSend {
        /// Correlation id.
        req: u64,
        /// The project.
        project: PathBuf,
        /// The worktree directory name; `""` is the Default entry.
        worktree_dir: String,
        /// The comments the client judged outdated (R14), used only for the prompt's wording.
        outdated: Vec<CommentId>,
        /// The pull request to send the Drafts of; `None` sends the working tree's (feature 1149,
        /// W20).
        pr: Option<PrSend>,
    },

    // --- Parallel runs (feature 483, contracts/run-group-wire.md) ---
    /// Run one prompt across several agents: one worktree and one session per provider, kept as
    /// one group (W1). Answered `OperationOk(RunGroupCreated)` once the group is recorded; each
    /// run then progresses on its own and is reported by [`DaemonMsg::RunGroupsChanged`] (W2).
    RunGroupCreate {
        /// Correlation id.
        req: u64,
        /// The project.
        project: PathBuf,
        /// Type, optional ticket and name the runs' names are derived from.
        naming: WorktreeNaming,
        /// The prompt every run's session receives once, as its first input.
        prompt: String,
        /// The local branch every run starts from.
        base_branch: String,
        /// One provider per run, in run order; `MIN_RUNS..=MAX_RUNS` of them.
        providers: Vec<AiCli>,
    },
    /// Pick a group's run: integrate its branch into the group's base branch (W3).
    RunGroupPick {
        /// Correlation id.
        req: u64,
        /// The project.
        project: PathBuf,
        /// The group.
        group: GroupId,
        /// The run's number.
        run: u8,
    },
    /// Forget a group, leaving its worktrees, branches and sessions as they are (W4).
    RunGroupDismiss {
        /// Correlation id.
        req: u64,
        /// The project.
        project: PathBuf,
        /// The group.
        group: GroupId,
    },

    // --- AI CLIs ---
    /// Ask which AI CLIs exist **where sessions run** (feature 027, FR-023c).
    ///
    /// The client cannot answer this for itself. Under sandboxed placement it is on the host and
    /// the sessions are in the container, so its own `PATH` describes the wrong machine — and
    /// describes it plausibly, which is worse than describing nothing. The service is the process
    /// that spawns the CLI, so the service is the one that gets to say whether it is there.
    ///
    /// Answered with [`DaemonMsg::AiCliAvailability`]. Asked when the choice is *offered* — the
    /// Settings view opening, the per-session override menu opening — and never per frame: the
    /// answer changes when an image changes, not between renders.
    AiCliAvailabilityRequest {
        /// Correlation id.
        req: u64,
        /// The directory the choice is being made for — a project root or a worktree — or `None`
        /// where no directory is in play (Settings), which the service answers for the user's home
        /// directory (feature 029, BUG-001, FR-003b). The answer follows the environment a session
        /// started there would be spawned with, so a CLI that only the environment-include script
        /// puts on `PATH` is offered exactly where a session would find it.
        cwd: Option<PathBuf>,
    },

    // --- Diagnostics ---
    /// Ask where the daemon writes its log.
    LogLocationRequest {
        /// Correlation id.
        req: u64,
    },
    /// Ask for the daemon's `config` diagnostic section (#1524, contract §5).
    ConfigRequest {
        /// Correlation id.
        req: u64,
    },
    /// Ask for the most recent daemon error entries.
    RecentErrorsRequest {
        /// Correlation id.
        req: u64,
        /// Maximum number of entries.
        limit: u32,
    },
    /// Reload the runtime `EnvFilter` directives (FR-043).
    SetLogLevel {
        /// Correlation id.
        req: u64,
        /// The new `tracing` directives.
        directives: String,
    },

    // --- Agent confirmations (feature 034, FR-014) ---
    /// The user's answer to a [`DaemonMsg::ConfirmationRequested`]. The first answer for a live
    /// `id` decides; a later one, or one for an unknown `id`, is ignored.
    ConfirmationAnswer {
        /// The prompt's id.
        id: u64,
        /// `true` performs the operation; `false` refuses it ("declined by the user").
        allow: bool,
    },

    // --- Permission prompts of a structured session (#942, contracts/wire.md) ---
    /// The user's decision on a pending [`DaemonMsg::PermissionRequested`]. The first decision
    /// wins and is answered `OperationOk` once it reached the CLI; any other is refused with
    /// `OperationError` and changes nothing (FR-010, FR-012). Its message, note and answers are
    /// never logged.
    PermissionDecision {
        /// Correlation id.
        req: u64,
        /// The session the request belongs to.
        session: SessionId,
        /// The request.
        id: PromptId,
        /// What the user chose.
        choice: PromptChoice,
    },
    /// The whole input of a pending request whose preview was cut (research R10). Answered
    /// [`DaemonMsg::PermissionInputText`], or `OperationError` when it is no longer pending.
    PermissionInput {
        /// Correlation id.
        req: u64,
        /// The session the request belongs to.
        session: SessionId,
        /// The request.
        id: PromptId,
    },
    /// Change a structured session's permission mode (#942 FR-017). A running session's CLI is
    /// asked through a `set_permission_mode` control request, and the mode is persisted once it
    /// answers `success`; a session not running is persisted at once and launched in it next.
    /// Answered `OperationOk`, or `OperationError` with the CLI's refusal, "Claude did not answer
    /// the mode change." or the [`crate::sessions::session::ModeRefusal`] of a terminal session.
    SetPermissionMode {
        /// Correlation id.
        req: u64,
        /// The session.
        session: SessionId,
        /// The mode it is to run in.
        mode: crate::sessions::session::PermissionMode,
    },
    /// Choose the model of a session (#943 FR-014–FR-017, contracts/wire.md *SetSessionModel*).
    /// Persisted with the session and launched with next. A running, idle structured session's CLI
    /// is asked first and the choice kept only when it accepts; a busy one is answered at once and
    /// its CLI asked at the turn's end, its answer a `ModelChanged` or `ModelRefused` event. A
    /// terminal session's choice is persisted and answered `OperationError`.
    SetSessionModel {
        /// Correlation id.
        req: u64,
        /// The session.
        session: SessionId,
        /// The model it is to run.
        model: crate::sessions::structured::model::ModelChoice,
    },
    /// Choose the reasoning effort of a Claude Code session (#1554 FR-004–FR-006, FR-010,
    /// FR-012, contracts/wire.md *SetSessionEffort*). Persisted with the session and launched with
    /// next. A running, idle structured session's CLI is asked first and the choice kept only when
    /// it accepts; a stopped one's is stored and answered `OperationOk`. A terminal session's
    /// choice is persisted and answered `OperationError`; another CLI's is refused.
    SetSessionEffort {
        /// Correlation id.
        req: u64,
        /// The session.
        session: SessionId,
        /// The effort it is to run with.
        effort: crate::sessions::structured::effort::EffortChoice,
    },
    /// Switch a Claude Code session between structured and terminal (#943 FR-019–FR-025,
    /// contracts/wire.md *SessionSwitchKind*): its CLI process ends and starts again in kind `to`,
    /// resuming the same conversation under the same session. Answered `OperationOk` once the new
    /// kind's process started (or failed to resume), when the session already is of kind `to`, or
    /// when a switch to `to` is already running; refused for another CLI, a running switch the
    /// other way, a `command` that is not a terminal-only command of a switch to terminal, and,
    /// unless `confirmed`, work in progress (`ErrorKind::NeedsConfirmation`).
    SessionSwitchKind {
        /// Correlation id.
        req: u64,
        /// The session.
        session: SessionId,
        /// The kind it is to run as.
        to: crate::sessions::session::SessionKind,
        /// A terminal-only command typed into the terminal once its CLI is ready (FR-022).
        command: Option<String>,
        /// The user confirmed ending the work in progress (FR-021).
        confirmed: bool,
    },

    // --- Structured session input (feature 941, contracts/wire.md) ---
    /// Interrupt turn `turn` of a structured session (FR-013, FR-016). No answer: an interrupt of
    /// a turn that is not open changes nothing; a terminal or unknown session, nothing.
    TurnInterrupt {
        /// Target session.
        session: SessionId,
        /// The turn the window saw busy.
        turn: TurnId,
    },
    /// Replace queued message `entry`'s text and keep only its pictures at the indexes `keep`, in
    /// place (FR-020). `Ack`, or `Refused` when it was sent or removed meanwhile or would be blank.
    QueueEdit {
        /// Correlation id.
        req: u64,
        /// Target session.
        session: SessionId,
        /// The queued message.
        entry: QueueEntryId,
        /// Its new text.
        text: String,
        /// Which of its pictures stay, by index.
        keep: Vec<u32>,
    },
    /// Remove queued message `entry`: it is never delivered. `Ack`, or `Refused` when gone.
    QueueRemove {
        /// Correlation id.
        req: u64,
        /// Target session.
        session: SessionId,
        /// The queued message.
        entry: QueueEntryId,
    },
    /// Move queued message `entry` back into this window's composer: answered
    /// `OperationResult::Taken` with its text and pictures, or `Refused` when gone.
    QueueTake {
        /// Correlation id.
        req: u64,
        /// Target session.
        session: SessionId,
        /// The queued message.
        entry: QueueEntryId,
    },
    /// **Send queued** (FR-022): release the session's held queue once. `Ack`, also when nothing
    /// was held.
    QueueRelease {
        /// Correlation id.
        req: u64,
        /// Target session.
        session: SessionId,
    },

    // --- Setup (feature 1289, contract C1) ---
    /// Replace this daemon's in-memory setup command for `project` (`None` clears it). `project`
    /// is the path in this daemon's catalog. Never starts a run; a run in progress is unaffected.
    ProjectSetupSet {
        /// Correlation id.
        req: u64,
        /// Project path, as this daemon's catalog holds it.
        project: PathBuf,
        /// The command, or `None` for no setup.
        command: Option<SetupCommand>,
    },
    /// Run the project's current setup command at `location` (FR-022). Refused while a run is in
    /// progress there (FR-023a).
    SetupRun {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// A worktree, or the project folder.
        location: SessionLocation,
    },
    /// End the setup run at `location` and every process it started (FR-023).
    SetupStop {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// A worktree, or the project folder.
        location: SessionLocation,
    },
    /// Receive the setup output of `location`: the backlog from `from_line` at once, then each
    /// later batch, until [`ClientMsg::SetupOutputUnwatch`] or the end of the connection.
    SetupOutputWatch {
        /// Project path.
        project: PathBuf,
        /// A worktree, or the project folder.
        location: SessionLocation,
        /// The first line index wanted.
        from_line: u64,
    },
    /// Stop receiving the setup output of `location`. Idempotent.
    SetupOutputUnwatch {
        /// Project path.
        project: PathBuf,
        /// A worktree, or the project folder.
        location: SessionLocation,
    },

    // --- Keepalive ---
    /// Liveness probe (protocol.md §5 Liveness). Answered with [`DaemonMsg::Pong`].
    Ping {
        /// Opaque echo value.
        nonce: u64,
    },
    /// The answer to the orchestrator's [`DaemonMsg::LinkPing`] (#1724). Only an orchestrator
    /// sends the probe; a daemon that hosts sessions ignores this message.
    LinkPong {
        /// Echo of the [`DaemonMsg::LinkPing`] nonce.
        nonce: u64,
    },
    /// A daemon's headroom, pushed to its orchestrator (#2452). Sent only on a link whose verdict
    /// listed `daemon-facts/1`: an older orchestrator cannot decode it and would end the link.
    DaemonFacts {
        /// The figures the daemon's start gate compares.
        facts: crate::fleet::facts::DaemonFacts,
    },
    /// A daemon's acknowledgement on its orchestrator link (#1730 FR-007): it has every
    /// orchestrator-to-daemon frame of `conn` up to `seq`, so the orchestrator trims its backlog.
    LinkAck {
        /// The routed conn.
        conn: ConnectionId,
        /// The last seq received on it.
        seq: u64,
    },
    /// A linked daemon asks the orchestrator to renew its certificate (#1729 FR-011). Sent only on
    /// a link whose announcement carried the `cert-renew` capability and whose certificate was
    /// verified at connect. Answered [`DaemonMsg::RenewReply`] or [`DaemonMsg::RenewRefused`].
    RenewRequest {
        /// A CSR for the same daemon, PEM; a fresh key or the same one.
        csr_pem: String,
    },
    /// Ask the orchestrator (a routed frame with no `target`) for every linked daemon's projects,
    /// worktrees or sessions (#1726 FR-001). Answered [`DaemonMsg::OrchListed`].
    OrchList {
        /// Correlation id.
        req: u64,
        /// Which rows.
        kind: ListKind,
    },
    /// Read a structured session's saved history once, without attaching, locking or viewing
    /// (#1732 R9), so a read never displaces a window holding the project. Answered by
    /// the history as `live: false` [`DaemonMsg::StructuredEvents`] messages, or by
    /// [`DaemonMsg::StructuredEventsRefused`]. Nothing is pushed afterwards.
    ReadStructuredEvents {
        /// The project the session belongs to.
        project: PathBuf,
        /// The session.
        session: SessionId,
        /// #2061 (contracts/structured-ws.md): after the history, push each later event to this
        /// connection as a `live: true` message until it ends or follows the session again.
        #[serde(default)]
        follow: bool,
    },
    /// Serve a PTY process's output log to this connection (#2061, research R1/R5): the retained
    /// bytes from `from` (from the oldest retained byte when `None`), then every later byte as it
    /// arrives, as [`DaemonMsg::TerminalLogOpened`] then [`DaemonMsg::TerminalLogBytes`]. A `from`
    /// of another epoch is answered with [`DaemonMsg::TerminalLogReset`] and a replay of the
    /// current one; a `from` the ring evicted with [`DaemonMsg::TerminalLogGap`] first. One stream
    /// per session per connection: a second open replaces the first. Not an operation: no `req`.
    TerminalLogOpen {
        /// The session.
        session: SessionId,
        /// Which of its processes.
        process: SessionProcess,
        /// Where the reader resumes; `None` is from the oldest retained byte.
        from: Option<TerminalLogCursor>,
    },
    /// Stop serving a session's output log to this connection (#2061). A no-op when none is open.
    TerminalLogClose {
        /// The session.
        session: SessionId,
    },
    /// The changed files of one location of `project` against its base (#2098 FR-001): a
    /// worktree (`worktree` is its directory name) or the project root (`None`). Read-only.
    /// Answered [`OperationResult::ChangeList`], or an `OperationError` of kind `Refused` whose
    /// `detail` is the reason code (`not_a_repository`, `git_failed`, `worktree_dir_gone`).
    ChangeList {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// The worktree's directory name; `None` for the project root.
        worktree: Option<String>,
    },
    /// One file's unified diff in a location (#2098 FR-004). Answered
    /// [`OperationResult::ChangeDiff`], or `Refused` with `detail` `not_a_repository`,
    /// `git_failed`, `invalid_path` or `worktree_dir_gone`. A diff over the size limits is
    /// answered as [`ChangeFileDiff::TooLarge`] unless `force_large` (FR-005).
    ChangeDiff {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// The worktree's directory name; `None` for the project root.
        worktree: Option<String>,
        /// The file's path, relative to the location, `/`-separated.
        path: String,
        /// The old path of a renamed file.
        from: Option<String>,
        /// Send a diff over the size limits too.
        force_large: bool,
    },
    /// The change id of every changed file of one location (#2061 M5e3): what a reviewed mark is
    /// made on, over the same scope as [`ClientMsg::ChangeList`]. Read-only. Answered
    /// [`OperationResult::ChangeIds`], refused as `ChangeList`.
    ChangeIds {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// The worktree's directory name; `None` for the project root.
        worktree: Option<String>,
    },
    /// Pull request `number` of worktree `worktree`'s branch as a send names it: title, head
    /// branch, state and head commit (#2061 M5e6a), from this machine's own `gh` list of the
    /// branch's pull requests. Read-only. Answered [`OperationResult::PrHead`], or refused as
    /// [`ClientMsg::PrChanges`] is, plus `pr_not_found` (not one of the branch's pull requests).
    PrHead {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// The worktree's directory name.
        worktree: String,
        /// The pull request's number.
        number: u64,
    },
    /// One file's diff in pull request `number` of worktree `worktree`'s branch, with the head
    /// it was read at (#2061 M5e6a). Read-only. Answered [`OperationResult::PrFileDiff`], or
    /// refused as [`ClientMsg::PrHead`] is, plus `not_in_pr`, `pr_moved` (pushed to while read)
    /// and `diff_too_large`. A large file is answered `TooLarge` unless `force_large`.
    PrFileDiff {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// The worktree's directory name.
        worktree: String,
        /// The pull request's number.
        number: u64,
        /// The file, `/`-separated, as `PrChanges` lists it.
        path: String,
        /// Send a diff over the size limits too, as `ChangeDiff`'s.
        force_large: bool,
    },
    /// The files of pull request `number` of the project's GitHub repository and their change
    /// ids (#2061 M5e4), read with this machine's own `gh`. Read-only.
    /// Answered [`OperationResult::PrChanges`], or refused as [`ClientMsg::ReviewStatus`] is, plus
    /// `pr_too_large` (GitHub refuses the diff) and `github_disabled` (pull request status off).
    PrChanges {
        /// Correlation id.
        req: u64,
        /// Project path.
        project: PathBuf,
        /// The pull request's number.
        number: u64,
    },
    /// An entry's review comments and reviewed marks, read without attaching (#2061 M5e).
    /// Answered [`OperationResult::Review`], the entry exactly as [`DaemonMsg::ReviewChanged`]
    /// carries it; an unlisted project or worktree is refused `NotFound` (W2).
    ReviewRead {
        /// Correlation id.
        req: u64,
        /// The project.
        project: PathBuf,
        /// The worktree directory name; `""` is the Default entry (the project root).
        worktree_dir: String,
    },
    /// This daemon's start script as its configuration file has it, and whether this daemon may
    /// change it (#2061 M6a3b). Answered [`OperationResult::StartupScript`].
    StartupScriptGet {
        /// Correlation id.
        req: u64,
    },
    /// Replace the `[startup]` table of the configuration file this daemon started with, every
    /// other key and comment kept, or remove it for `None` (#2061 M6a3b). An inline script goes to
    /// `web-startup.sh` beside the file. Never runs the script: `startup` is restart-only. Answered
    /// [`OperationResult::StartupScript`] read back, or refused `not_editable` (no file, or a
    /// container or pod daemon), `invalid_startup`, `env_file_set` (a removal while the owner set
    /// `env_file`), `config_invalid` (a key outside `startup` would not load) or `io_failed`.
    StartupScriptSet {
        /// Correlation id.
        req: u64,
        /// The new start script; `None` removes it.
        script: Option<StartupScriptForm>,
    },
    /// The daemon-wide environment allowlist, `session.env_allowlist` of the configuration file,
    /// and whether this daemon may change it (#2175, FR-045). Answered
    /// [`OperationResult::EnvAllowlist`]. Sent only to a daemon announcing `session-env/1`.
    EnvAllowlistGet {
        /// Correlation id.
        req: u64,
    },
    /// Replace `session.env_allowlist` of the configuration file this daemon started with, every
    /// other key and comment kept (#2175, FR-045). Names only: a reserved name is refused
    /// `env_reserved`, a malformed one `env_name_invalid`; no file, or a container or pod daemon,
    /// `not_editable`; a file that would not load `config_invalid`; `io_failed` otherwise.
    /// Answered [`OperationResult::EnvAllowlist`] read back. Takes effect for sessions started
    /// after the write (the file watcher applies it), never for one running.
    EnvAllowlistSet {
        /// Correlation id.
        req: u64,
        /// The names; sorted and deduplicated by the daemon.
        names: Vec<String>,
    },
    /// A caller daemon asks the orchestrator to run `call` across the project's daemons (#1727,
    /// contracts/peer.md). Sent only to an orchestrator that listed `mcp-peer/1`. The caller is the
    /// link's daemon, never a field. Answered [`DaemonMsg::PeerAnswer`].
    PeerCall {
        /// Correlation id.
        req: u64,
        /// The project's identity, from the caller's catalogue.
        identity: crate::workspaces::project_identity::ProjectIdentity,
        /// What to do.
        call: crate::platform::mcp::peer::PeerOp,
    },
    /// A coordinator's session on this daemon calls one of the seven coordinator tools; the daemon
    /// forwards it to the orchestrator (#2778 M2, research R3). Sent only to an orchestrator that
    /// listed `coordinator-call/1`. `session` is the caller's session id on the link's daemon,
    /// which the orchestrator authorizes by role; `args` is the tool's JSON arguments. Answered
    /// [`DaemonMsg::CoordinatorAnswer`].
    CoordinatorCall {
        /// Correlation id.
        req: u64,
        /// The calling session's id.
        session: String,
        /// The tool's name (`create_worktree`, `create_session`, ...).
        tool: String,
        /// The tool's arguments as JSON text.
        args: String,
    },
    /// The orchestrator asks a target daemon to serve `call` for another daemon (#1727). Answered
    /// [`DaemonMsg::PeerServed`] or [`DaemonMsg::PeerHidden`].
    PeerServe {
        /// Correlation id.
        req: u64,
        /// The caller's daemon, stamped by the orchestrator (advisory: audit only).
        caller_daemon: crate::platform::protocol::routing::WireDaemonId,
        /// The project's identity.
        identity: crate::workspaces::project_identity::ProjectIdentity,
        /// What to do.
        call: crate::platform::mcp::peer::PeerOp,
    },
    /// The orchestrator starts a coordinator's session in its state area on this daemon (#2460 M1,
    /// contracts/link-protocol.md). Sent only to a daemon announcing `coordinator-area/1`.
    /// Answered [`OperationResult::CoordinatorSessionStarted`], or `OperationError` `NotFound`
    /// (`area_missing`, nothing created) or `Busy` (a live session is in the area).
    CoordinatorSessionStart {
        /// Correlation id.
        req: u64,
        /// The coordinator's id: the state area's directory name.
        coordinator: String,
        /// The coordinator's name, written to `coordinator.toml` and labelling the area's project.
        name: String,
        /// The AI CLI of the session.
        provider: AiCli,
        /// The session's first prompt: the briefing.
        first_prompt: String,
        /// Refuse with `area_missing` instead of creating an area that is not there.
        require_existing_area: bool,
        /// The session's model, stored before its first launch (#2811). Other than Default only to
        /// a daemon announcing `session-picks/1`, as `effort`; both are always written.
        #[serde(default)]
        model: crate::sessions::structured::model::ModelChoice,
        /// The session's effort.
        #[serde(default)]
        effort: crate::sessions::structured::effort::EffortChoice,
    },
    /// The orchestrator asks this daemon to lay out the workspace root of a several-repository
    /// task and start its session there (#2778 M2, FR-090 to FR-097, contracts/link-protocol.md).
    /// Sent only to a daemon announcing `workspace-provision/1`. `worktrees` are the unit's
    /// worktrees on this daemon (label, location); `harness` is the label whose `.claude/` is the
    /// root's. Answered [`OperationResult::WorkspaceProvisioned`], or `OperationError` `Refused`
    /// (`harness_missing`, `provision_failed`).
    WorkspaceProvision {
        /// Correlation id.
        req: u64,
        /// The unit's id: the root's directory name under the daemon's workspaces.
        unit: String,
        /// The root's display name, labelling its project.
        name: String,
        /// The AI CLI of the session.
        provider: AiCli,
        /// The session's first prompt.
        first_prompt: String,
        /// Each worktree's label and location on this daemon.
        worktrees: Vec<(String, String)>,
        /// The harness repository's label, one of `worktrees`.
        harness: String,
        /// The session's tokens and author (#2816), held before it starts. Absent from an
        /// orchestrator before protocol 125: the session then has neither.
        #[serde(default)]
        access: Option<crate::coordination::work_order::WorkspaceAccess>,
        /// The session's model and effort, as [`ClientMsg::CoordinatorSessionStart`]'s (#2811).
        #[serde(default)]
        model: crate::sessions::structured::model::ModelChoice,
        /// The session's effort.
        #[serde(default)]
        effort: crate::sessions::structured::effort::EffortChoice,
    },
    /// The orchestrator hands the access of a unit's workspace session again (#2816, FR-013): after
    /// a restart of the daemon, before the session resumes, and when a token or the author of its
    /// project changes. Sent only to a daemon announcing `workspace-access/1`. The daemon rebuilds
    /// the session's directories and deny rules from `worktrees`. Answered `OperationOk { Ack }`, or
    /// `NotFound` when it has no such unit's session, which holds nothing.
    WorkspaceHold {
        /// Correlation id.
        req: u64,
        /// The unit's id, as in [`ClientMsg::WorkspaceProvision`].
        unit: String,
        /// The unit's session on this daemon.
        session: SessionId,
        /// Each worktree's label and location on this daemon.
        worktrees: Vec<(String, String)>,
        /// The harness repository's label, one of `worktrees`.
        harness: String,
        /// The session's tokens and author.
        access: crate::coordination::work_order::WorkspaceAccess,
    },
    /// The orchestrator asks what in these repositories is saved nowhere but on this daemon (#2915
    /// FR-018, contracts/daemon-and-cluster.md). Sent only to a daemon announcing
    /// `unsaved-work/1`. It changes nothing in a worktree or index. Always answered
    /// [`OperationResult::UnsavedWork`], within 8 seconds.
    CheckUnsavedWork {
        /// Correlation id.
        req: u64,
        /// The label and the project root of each repository.
        repositories: Vec<(String, String)>,
        /// Up to 200 commit ids that are known to be saved: heads of pull requests.
        saved: Vec<String>,
    },
    /// The orchestrator replaces the state area's `ledger.md` and commits it (#2460 M1). Answered
    /// `OperationOk { Ack }`, or `NotFound` when the area is absent.
    CoordinatorLedgerWrite {
        /// Correlation id.
        req: u64,
        /// The coordinator's id.
        coordinator: String,
        /// The whole new `ledger.md`.
        content: String,
    },
    /// The orchestrator removes the coordinator's state area (#2460 M1): its sessions, its
    /// project and its directory. An absent area is a success. Answered `OperationOk { Ack }`.
    CoordinatorAreaRemove {
        /// Correlation id.
        req: u64,
        /// The coordinator's id.
        coordinator: String,
    },
    /// A daemon's backup of a coordinator's state area, pushed to its orchestrator (#2460 M4,
    /// contracts/link-protocol.md). A JSON control frame on the link, sent only when the verdict
    /// listed `coordinator-area-backup/1`; the orchestrator answers nothing, and a daemon that
    /// receives it refuses it.
    CoordinatorAreaBundle {
        /// The coordinator's id.
        coordinator: String,
        /// The commit of the area's branch `state`.
        head: String,
        /// The whole bundle's length in bytes.
        size: u64,
        /// Where this part's bytes start in the whole bundle. A bundle goes in parts of at most
        /// 256 KiB, in order, so no frame holds the link's writer past its deadline; the
        /// orchestrator joins them and keeps the bundle when its `size` bytes are in.
        #[serde(default)]
        offset: u64,
        /// This part of `git bundle create --branches` of the area's repository, base64 in JSON;
        /// absent when `size` is over the 4 MiB cap (the over-cap notice). JSON only: the frame
        /// never goes over postcard.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            with = "crate::sessions::structured::attachment::picture_bytes::option"
        )]
        bundle: Option<Vec<u8>>,
    },
    /// The orchestrator restores a coordinator's state area on this daemon from its backup
    /// (#2460 M5, contracts/link-protocol.md). Sent only to a daemon announcing
    /// `coordinator-area-restore/1`, on the orchestrator's own conversation, in parts of at most
    /// 256 KiB back to back (as `CoordinatorAreaBundle`). A part that leaves bytes missing is
    /// answered `OperationOk { Ack }`; the last is answered
    /// [`OperationResult::CoordinatorAreaRestored`], or `OperationError` `InvalidInput`
    /// (`bundle_invalid`, nothing made). An area that is there already answers `restored: false`
    /// with its head at any part, and is left as it is.
    CoordinatorAreaRestore {
        /// Correlation id.
        req: u64,
        /// The coordinator's id: the state area's directory name.
        coordinator: String,
        /// The coordinator's name, labelling the area's project.
        name: String,
        /// The backup's `state` commit.
        head: String,
        /// The whole bundle's length in bytes.
        size: u64,
        /// Where this part's bytes start in the whole bundle.
        #[serde(default)]
        offset: u64,
        /// This part of the backup's `git bundle`, base64 in JSON.
        #[serde(with = "crate::sessions::structured::attachment::picture_bytes")]
        bundle: Vec<u8>,
    },
    /// The orchestrator's answer to a worker's daemon that holds the resume of its sessions (#2996
    /// research R5): `go`, and what ran resumes and turns may start; else it goes on holding. Sent
    /// only to a daemon announcing `worker-hold/1`, as often as it is not certain that it arrived.
    /// Answered `OperationOk { Ack }`.
    WorkerResume {
        /// Correlation id.
        req: u64,
        /// Whether the sessions may go on in this pod.
        go: bool,
    },
    /// The orchestrator is about to stop a worker's pod for one of another size (#2996 research
    /// R5): from the answer `Held` on no turn runs and none starts, until [`Self::WorkerResume`] or
    /// the end of the process. Sent only to a daemon announcing `worker-hold/1`. Answered
    /// [`OperationResult::WorkerHold`].
    WorkerHold {
        /// Correlation id.
        req: u64,
    },
}

// ---------------------------------------------------------------------------------------------
// Daemon → Client
// ---------------------------------------------------------------------------------------------

/// Why the daemon refused to open or restart a shell instance (feature 010 FR-006c, BUG-592).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShellOpenFailure {
    /// The session's working directory (its worktree) no longer exists on disk.
    WorkingDirMissing,
    /// Any other refusal, carrying the daemon's own description of it.
    Other(String),
}

/// Why a [`ClientMsg::RepoClone`] failed, as the daemon classified git's stderr (feature 686;
/// `workspaces::clone_failure`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CloneFailureWire {
    /// The remote needs a credential the daemon does not have.
    AuthRequired,
    /// The volume is full.
    DiskFull,
    /// The remote could not be reached.
    Unreachable,
    /// Anything else, with git's own words (or the daemon's refusal).
    Other(String),
}

/// A project's clone that is not yet ready (#2081, FR-005). Ready is the absence of this.
/// Externally tagged: postcard cannot decode an internally tagged enum. The client API's
/// `client_api::messages::CloneState` is the `state`-tagged JSON form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CloneStateWire {
    /// The clone is running.
    Cloning {
        /// The repository, `owner/repo`.
        repo: String,
    },
    /// The clone failed; re-adding the URL retries it.
    Failed {
        /// The repository, `owner/repo`.
        repo: String,
        /// Why, as a class only: git's words stay in the daemon's log (FR-014).
        reason: CloneReasonWire,
    },
}

impl CloneStateWire {
    /// The repository, `owner/repo`.
    pub fn repo(&self) -> &str {
        match self {
            Self::Cloning { repo } | Self::Failed { repo, .. } => repo,
        }
    }
}

/// Why a clone by URL failed (#2081, FR-007). No free text: the client translates it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloneReasonWire {
    /// The repository does not exist or the daemon's `gh` login cannot see it.
    NotFoundOrNoAccess,
    /// GitHub could not be reached.
    Unreachable,
    /// The daemon's volume is full.
    DiskFull,
    /// The daemon stopped while cloning.
    Interrupted,
    /// Anything else.
    Other,
}

/// A message from the daemon to a client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DaemonMsg {
    // --- Repository clones (feature 686) ---
    /// The clone at `dest` is in place and current.
    RepoCloned {
        /// The path the request named.
        dest: String,
    },
    /// The clone at `dest` could not be made; nothing is left at `dest`.
    RepoCloneFailed {
        /// The path the request named.
        dest: String,
        /// Why.
        failure: CloneFailureWire,
    },
    // --- Connection ---
    /// Handshake accepted.
    Welcome {
        /// Human-facing daemon build string.
        daemon_build: String,
        /// Full catalog snapshot.
        catalog: CatalogSnapshot,
        /// Current service settings.
        settings: DaemonSettings,
        /// The Claude plan's usage the service holds, or `None` (feature 490, W1).
        plan_usage: Option<UsageReading>,
    },
    /// The Claude plan's usage changed, or was cleared (feature 490, W2). Sent to every client.
    PlanUsageChanged {
        /// The new reading, or `None` once there is none.
        reading: Option<UsageReading>,
    },
    /// The claim for this session's event `seq` is granted to this window: it raises the
    /// notification (feature 039, W1.3). Sent to the claimer only.
    AttentionGranted {
        /// The session that changed.
        session: SessionId,
        /// The granted `attention_seq`.
        seq: u64,
        /// The kind the service decided when it noted event `seq` (feature 613, W5.1). Never
        /// `SessionError`.
        kind: NotificationKind,
    },
    /// Show this session: a notification for it was clicked, in this window or another
    /// (feature 039, W3). Sent to one window only; that window decides whether the session can
    /// still be shown (W3.2).
    RevealSession {
        /// The project the session belongs to.
        project: PathBuf,
        /// The session to show.
        session: SessionId,
        /// The activation token of the click, as the sender wrote it (W3.4).
        activation: Option<String>,
    },
    /// A session not in view ended because of an error: this window raises its **Session error**
    /// notification (feature 613, W5.2). Sent to one window only, once per error ending, and
    /// never answered.
    SessionErrorNotice {
        /// The project the session belongs to.
        project: PathBuf,
        /// The session that ended.
        session: SessionId,
    },
    /// The names of the daemon variables sessions and setup scripts no longer inherit (#2175,
    /// FR-046): names only, never values. Sent to a client that connects while the notice is
    /// pending, and again on every connect until it answers [`ClientMsg::EnvNoticeAck`].
    EnvNotice {
        /// The names, sorted.
        names: Vec<String>,
    },
    /// The memory state of the daemon's cgroup (#2383, FR-012): pushed when a sample differs in
    /// `percent_used`, `events` or availability from the last one pushed, sent once on connect
    /// when the daemon holds a sample, and the answer to [`ClientMsg::MemoryRequest`]. `None` is
    /// "unavailable" (no cgroup files), never a snapshot of zeros (FR-014).
    Memory {
        /// The state, or `None` when this host has no memory figures.
        snapshot: Option<MemorySnapshot>,
    },
    /// The daemon's Claude sign-in state (#1952, FR-005, FR-006): sent once on connect, after
    /// every check, and as the answer to [`ClientMsg::ClaudeStateRefresh`]. State, method and
    /// reason only, never an account field.
    ClaudeState {
        /// The report.
        report: crate::sessions::claude_state::ClaudeStateReport,
    },
    /// Handshake or attach refused.
    Refused {
        /// Why.
        reason: RefusalReason,
    },
    /// Attach accepted; the current session set for the project.
    Attached {
        /// Project identity path.
        project: PathBuf,
        /// Its sessions.
        sessions: Vec<SessionSummary>,
    },
    /// This client lost a project to a takeover. MUST NOT terminate the client (FR-024).
    Displaced {
        /// Project identity path.
        project: PathBuf,
        /// Who took over. Carries the instance as well as the build so the receiver can tell a
        /// real takeover from its own reconnect displacing its own dead connection (BUG-022).
        by: ClientIdentity,
    },
    /// Keepalive reply.
    Pong {
        /// Echo of the [`ClientMsg::Ping`] nonce.
        nonce: u64,
    },
    /// The orchestrator's heartbeat probe on a daemon link (#1724). Answered with
    /// [`ClientMsg::LinkPong`]; a client ignores it.
    LinkPing {
        /// Opaque echo value.
        nonce: u64,
    },
    /// The orchestrator's acknowledgement on a daemon link (#1730 FR-007): it has every
    /// daemon-to-orchestrator frame of `conn` up to `seq`, so the daemon trims its backlog.
    LinkAck {
        /// The routed conn.
        conn: ConnectionId,
        /// The last seq received on it.
        seq: u64,
    },
    /// The orchestrator's answer to a relinking daemon's parked conns (#1730, contracts/resume.md),
    /// the first frame after `Welcome`: per conn it still holds, the last seq it received. The
    /// daemon replays what follows and closes every conn not named.
    LinkResume {
        /// The conns the orchestrator holds.
        conns: Vec<ConnResume>,
    },
    /// Frames of this routed conversation were lost while its daemon's link was down and its
    /// backlog overflowed (#1730 FR-008); the stream goes on after it. `None` counts are unknown.
    StreamGap {
        /// Frames lost.
        frames: Option<u64>,
        /// Bytes lost.
        bytes: Option<u64>,
    },
    /// The renewed certificate for [`ClientMsg::RenewRequest`] (#1729 FR-011).
    RenewReply {
        /// The new certificate, PEM: same daemon id, new serial.
        certificate_pem: String,
        /// Unix seconds it expires.
        not_after: u64,
    },
    /// Why [`ClientMsg::RenewRequest`] was refused (`cert_expired`, `revoked`, ...).
    RenewRefused {
        /// The reason's name.
        error: String,
    },
    /// The answer to [`ClientMsg::OrchList`]: every reachable daemon's rows, and every daemon
    /// whose rows are missing with the reason (#1726 FR-001, FR-002). Rows keep their
    /// daemon-qualified refs and are never merged across daemons.
    OrchListed {
        /// Correlation id.
        req: u64,
        /// The rows.
        rows: ListRows,
        /// The daemons not in `rows`.
        missing: Vec<MissingDaemon>,
        /// No daemon is linked at all (not an error).
        no_daemons: bool,
    },
    /// The orchestrator ended a routed conversation (#1726 FR-004, FR-012). Nothing more arrives on
    /// that conn; the client re-reads and re-attaches when it wants the stream back.
    StreamEnded {
        /// Why.
        reason: StreamEndReason,
    },
    /// A request in flight when its daemon's link dropped: whether it took effect is not known.
    /// Never retried by the orchestrator (#1726 FR-006).
    OutcomeUnknown {
        /// The request.
        req: u64,
    },

    // --- State projection (pushed, unsolicited) ---
    /// Full catalog snapshot — idempotent, self-healing (messages.md §Ordering 4).
    CatalogChanged {
        /// The new snapshot.
        catalog: CatalogSnapshot,
    },
    /// A long-running operation reached a new stage (feature 016, FR-024).
    ///
    /// Pushed between the request and its `OperationOk`/`OperationError`, so the client can name
    /// the step actually being performed instead of a generic "working…". Lossy by nature: a
    /// client that misses one simply shows the next stage, and the terminal reply is what closes
    /// the operation. Only the *stage* travels — the wording is the client's, derived from the
    /// stage and the mode it asked for.
    OperationProgress {
        /// Correlation id of the in-flight request.
        req: u64,
        /// The stage that operation just entered.
        stage: CreateStage,
        /// The operation's most recent live output line, when the stage has been running long
        /// enough to have some (BUG-009, T123). `None` on the frame that announces a stage.
        ///
        /// Rate-limited by the sender, not per line: a submodule fetch emits thousands, and this
        /// is a "still working, here's where" signal rather than a log to be reassembled. Lossy
        /// like the stage itself — a missed line is simply superseded by the next.
        detail: Option<String>,
    },
    /// A single session's summary changed.
    SessionChanged {
        /// Which session.
        session: SessionId,
        /// Its new summary.
        summary: SessionSummary,
    },
    /// Service settings changed.
    SettingsChanged {
        /// The new settings.
        settings: DaemonSettings,
    },
    /// An entry's review comments or reviewed marks changed (features 482, 1271): pushed to every
    /// client attached to `project` after `Attached` and after every change, both lists empty once
    /// they are gone.
    ReviewChanged {
        /// The project.
        project: PathBuf,
        /// The worktree directory name; `""` is the Default entry.
        worktree_dir: String,
        /// Every comment of the entry, pending and sent.
        comments: Vec<ReviewComment>,
        /// A send is in progress for this entry: sending, editing and deleting are unavailable.
        sending: bool,
        /// Every reviewed mark of the entry, of every source, by scope then path (feature 1271,
        /// RM3).
        marks: Vec<ReviewMark>,
    },
    /// A project's run groups changed (feature 483): the whole list, pushed to every client
    /// attached to `project` after `Attached` and after every change. Idempotent.
    RunGroupsChanged {
        /// The project.
        project: PathBuf,
        /// Every group of the project, oldest first.
        groups: Vec<RunGroup>,
    },

    // --- Terminal-originated notifications ---
    /// OSC title change.
    SessionTitleChanged {
        /// Which session.
        session: SessionId,
        /// New title, or `None` to clear.
        title: Option<String>,
    },
    /// Terminal bell.
    SessionBell {
        /// Which session.
        session: SessionId,
    },
    /// The session's process exited.
    SessionExited {
        /// Which session.
        session: SessionId,
        /// How it exited.
        status: ExitStatus,
        /// Whether the daemon is auto-restarting it.
        restarting: bool,
    },
    /// The terminal requested a clipboard write.
    ClipboardStore {
        /// Which session.
        session: SessionId,
        /// The content to store.
        content: String,
    },
    /// A `SessionOpenShell` or `SessionRestartShell` was refused, so the instance does not exist
    /// (FR-006c, BUG-592). Sent to the requesting client only: those requests have no reply
    /// otherwise, and a client that opened the instance optimistically must take it back.
    ShellOpenFailed {
        /// Which session.
        session: SessionId,
        /// The instance that was not opened.
        instance: ShellInstanceId,
        /// Why.
        reason: ShellOpenFailure,
    },

    // --- Scrollback ---
    /// A chunked scrollback response (protocol.md §6).
    ScrollbackResponse {
        /// Which session.
        session: SessionId,
        /// Correlation id echoed from the request.
        req: u64,
        /// Oldest retained line.
        oldest_available: LineId,
        /// Newest retained line.
        newest: LineId,
        /// The returned lines — may be fewer than requested (advisory, not an error).
        lines: Vec<WireLine>,
        /// The interned style palette the `lines`' `StyleRun`s index into (per-response, like a
        /// `GridFrame`'s own palette — the client resolves against it and never across responses).
        styles: Vec<WireStyle>,
        /// The interned hyperlink URIs the `lines`' `CellExtras` index into (per-response).
        hyperlinks: Vec<String>,
        /// Whether more chunks follow.
        more: bool,
    },

    // --- Operation results ---
    /// The answer to [`ClientMsg::AttachDiscover`] (feature 582).
    AttachReport {
        /// Correlation id.
        req: u64,
        /// What the project offers to attach.
        report: DiscoveryReport,
    },
    /// A mutating request succeeded.
    OperationOk {
        /// Correlation id.
        req: u64,
        /// The result payload.
        result: OperationResult,
    },
    /// A mutating request failed specifically and actionably (FR-031/034).
    OperationError {
        /// Correlation id.
        req: u64,
        /// Category.
        kind: ErrorKind,
        /// Human-facing summary.
        message: String,
        /// The underlying diagnostic, preserved verbatim (e.g. git's stderr).
        detail: Option<String>,
    },

    // --- AI CLIs ---
    /// Which AI CLIs the service found in its own environment (feature 027, FR-023c).
    ///
    /// Only the fact the service alone has. It does **not** say which image it is running or
    /// whether it is containerised at all: the client started it and holds both, and a second
    /// copy of a fact the client already owns is a second thing that can disagree. What the client
    /// composes from the two is FR-023b's sentence — naming the CLI, the image, and that the image
    /// must provide it.
    AiCliAvailability {
        /// Correlation id.
        req: u64,
        /// Present, in `AiCli::ALL`'s order. Empty is a real answer, not an error.
        available: Vec<AiCli>,
        /// The state of the environment `available` was walked in (feature 037, FR-012): why a
        /// CLI that is not in the set would not be found. `None` when the service could not
        /// resolve a directory at all, so it has no attempt to report.
        env: Option<SpawnEnv>,
    },

    // --- Agent confirmations (feature 034, FR-014) ---
    /// An agent asked for a destructive operation; every window shows this prompt until one
    /// answers, it expires, or it is withdrawn. Also sent, once per pending prompt, to a window
    /// that completes its handshake while prompts are pending.
    ConfirmationRequested {
        /// The prompt's id, echoed by [`ClientMsg::ConfirmationAnswer`].
        id: u64,
        /// The project both the caller and the target belong to.
        project: PathBuf,
        /// The calling session.
        caller: SessionId,
        /// The calling session's display label.
        caller_label: String,
        /// What the agent asks to do.
        operation: ConfirmOperation,
        /// The target's display name: a worktree's display name or a session's label.
        target_label: String,
        /// Milliseconds left of the phase the prompt is in: the 60 s the agent's call waits, or
        /// the retained period after it (#2349).
        expires_in_ms: u32,
        /// What deleting the worktree would lose; `Some` for a worktree delete only (#1602).
        loss: Option<LossSummary>,
        /// The caller is one of the sessions the operation ends: the dialog says so (#1602).
        self_targeted: bool,
        /// The daemon the target is on, when it is not this one (#1727); `None` for a target on
        /// the caller's own daemon.
        #[serde(default)]
        target_daemon: Option<String>,
        /// The agent's call no longer waits: the answer applies when it asks again, and
        /// `expires_in_ms` is the time left of the 10 minute retained period (#2349). Absent in a
        /// frame from an older daemon, which reads as `false`.
        #[serde(default)]
        retained: bool,
        /// What is written to GitHub, for `CreateIssue` and `CommentOnIssue` (#2816).
        #[serde(default)]
        issue: Option<IssueDraft>,
    },
    /// An accepted operation the daemon ran after replying to the agent failed (#1602, FR-009).
    /// Sent to every window, never replayed and never answered.
    DeferredActionFailed {
        /// The project the operation belonged to.
        project: PathBuf,
        /// The worktree's display name, or the session's label.
        subject: String,
        /// Why it failed.
        reason: String,
    },
    /// The prompt is resolved (answered, expired, abandoned, or its target is gone); every window
    /// closes it.
    ConfirmationWithdrawn {
        /// The prompt's id.
        id: u64,
    },

    // --- Permission prompts of a structured session (#942, contracts/wire.md) ---
    /// A structured session's CLI asks the user (FR-002, FR-005): sent to every client, and once
    /// per pending request to a client completing its handshake. Each is later resolved exactly
    /// once by [`DaemonMsg::PermissionResolved`], unless the daemon stops first.
    PermissionRequested {
        /// What is asked.
        request: PermissionRequest,
    },
    /// A permission request ended; every client closes it.
    PermissionResolved {
        /// The session it belonged to.
        session: SessionId,
        /// The request.
        id: PromptId,
        /// The tool call it belonged to.
        tool_use_id: Option<String>,
        /// How it ended.
        resolution: Resolution,
    },
    /// The answer to [`ClientMsg::PermissionInput`]: the request's whole input JSON.
    PermissionInputText {
        /// Correlation id.
        req: u64,
        /// The input's JSON text.
        text: String,
    },

    // --- Diagnostics ---
    /// Where the daemon logs.
    LogLocation {
        /// Correlation id.
        req: u64,
        /// The log file path, if it logs to a file.
        path: Option<PathBuf>,
        /// The active sink.
        sink: LogSink,
    },
    /// The daemon's `config` section; `None` when it runs without a configuration file.
    Config {
        /// Correlation id.
        req: u64,
        /// The status.
        status: Option<ConfigStatus>,
    },
    /// Pushed to every client when the configuration file was applied or rejected (#1524), so
    /// Settings shows a rejected file without a refresh.
    ConfigChanged {
        /// The new status.
        status: Option<ConfigStatus>,
    },
    /// Recent daemon error entries.
    RecentErrors {
        /// Correlation id.
        req: u64,
        /// The entries.
        entries: Vec<LogEntry>,
    },
    // --- Structured sessions (feature 938) ---
    /// Events of a structured session, to a client viewing its `Primary` (contracts/wire.md,
    /// FR-016, FR-017). First its history as `live: false` (the first carrying `omitted`), then
    /// each new event as its own `live: true` message. Seqs strictly increase; none is sent twice
    /// to one view.
    StructuredEvents {
        /// The session.
        session: SessionId,
        /// How many of the session's earliest events the history no longer holds.
        omitted: u64,
        /// The events, oldest first.
        events: Vec<SequencedEvent>,
        /// `false` for history, `true` for an event as the CLI wrote it.
        live: bool,
    },
    /// The answer to a [`ClientMsg::ReadStructuredEvents`] the daemon cannot serve (#1732 R9).
    StructuredEventsRefused {
        /// The session asked for.
        session: SessionId,
        /// Why.
        reason: StructuredReadRefusal,
    },
    /// A terminal-only request addressed to a structured session's AI process, refused (feature
    /// 938, FR-019, contracts/wire.md). Sent to the requesting client only; the shell instances
    /// of the same session still serve these requests.
    SessionRequestRefused {
        /// The session the request addressed.
        session: SessionId,
        /// Which request was refused.
        request: RefusedRequest,
        /// Why, for the user.
        reason: String,
    },
    /// A structured session's input as every window shows it (feature 941, FR-009, FR-018,
    /// FR-021, FR-022): sent to every client whenever its turn phase, hold or queue changes, in
    /// the order the daemon made the changes, and after the handshake. Never carries picture bytes.
    StructuredInput {
        /// The session.
        session: SessionId,
        /// Whether a turn is open.
        phase: TurnPhase,
        /// The queue is on hold until **Send queued**.
        hold: bool,
        /// The queued messages, in delivery order.
        queue: Vec<QueuedSummary>,
    },
    // --- Setup (feature 1289, contract C2) ---
    /// A location's setup run changed state, to every client; and one per location with a record
    /// right after `Attached`. `run: None` when the record went away.
    SetupChanged {
        /// Project path.
        project: PathBuf,
        /// A worktree, or the project folder.
        location: SessionLocation,
        /// The run, or `None` for no record.
        run: Option<SetupRunSummary>,
    },
    /// A batch of a location's setup output, to its watchers only: at most every 250 ms while
    /// lines arrive, and once more when the run ends, ending with the reason line (SC-004).
    SetupOutput {
        /// Project path.
        project: PathBuf,
        /// A worktree, or the project folder.
        location: SessionLocation,
        /// The run the lines belong to.
        run: RunId,
        /// The index of `lines[0]`; a gap from what the client holds means lines were dropped.
        first_line: u64,
        /// The lines, oldest first.
        lines: Vec<String>,
        /// How many of the run's earliest lines the daemon no longer keeps.
        dropped: u64,
    },
    /// The answer to [`ClientMsg::TerminalLogOpen`] (#2061): the log's epoch, its oldest retained
    /// position, and `pos`, where the bytes that follow start.
    TerminalLogOpened {
        /// The session.
        session: SessionId,
        /// The epoch of the process the log belongs to (research R4).
        epoch: u64,
        /// The oldest retained position.
        start: u64,
        /// The position of the first byte the stream sends next.
        pos: u64,
    },
    /// Output of an open log stream (#2061): `bytes` start at `pos`; consecutive messages of one
    /// session are contiguous unless a gap or reset sits between them.
    TerminalLogBytes {
        /// The session.
        session: SessionId,
        /// The epoch the positions belong to.
        epoch: u64,
        /// The position of `bytes[0]`.
        pos: u64,
        /// The raw PTY output.
        bytes: Vec<u8>,
    },
    /// Output in `from..to` is no longer retained and is skipped (#2061, FR-012).
    TerminalLogGap {
        /// The session.
        session: SessionId,
        /// The epoch the positions belong to.
        epoch: u64,
        /// The first skipped position.
        from: u64,
        /// The position after the last skipped byte.
        to: u64,
    },
    /// The reader's position belongs to another epoch (the process restarted): it clears what it
    /// shows, and the stream continues from `pos` of `epoch` (#2061, research R4).
    TerminalLogReset {
        /// The session.
        session: SessionId,
        /// The current epoch.
        epoch: u64,
        /// Where the stream continues.
        pos: u64,
    },
    /// The process's output is complete: its PTY reached end-of-file, after `pos` (#2061, FR-007).
    /// The stream ends with it.
    TerminalLogEnded {
        /// The session.
        session: SessionId,
        /// The epoch of the process that ended.
        epoch: u64,
        /// The position after its last byte.
        pos: u64,
        /// Its exit code, when it exited with one and was reaped in time.
        exit_status: Option<i32>,
    },
    /// The answer to [`ClientMsg::PeerCall`] (#1727).
    PeerAnswer {
        /// Correlation id.
        req: u64,
        /// The reply or the error the agent sees.
        result:
            Result<crate::platform::mcp::peer::PeerReply, crate::platform::mcp::peer::PeerError>,
    },
    /// The answer to [`ClientMsg::CoordinatorCall`] (#2778 M2): the tool's JSON result, or the
    /// refusal the agent sees. It names no daemon (FR-013).
    CoordinatorAnswer {
        /// Correlation id.
        req: u64,
        /// The result as JSON text, or the refusal.
        result: Result<String, CoordinatorCallError>,
    },
    /// A target daemon's answer to [`ClientMsg::PeerServe`] (#1727).
    PeerServed {
        /// Correlation id.
        req: u64,
        /// The reply or the error.
        result:
            Result<crate::platform::mcp::peer::PeerReply, crate::platform::mcp::peer::PeerError>,
    },
    /// A target daemon's refusal to serve peers: its `[mcp] hide_from_other_daemons` is on (#1727).
    PeerHidden {
        /// Correlation id.
        req: u64,
    },
}

/// The refusal of a coordinator call as the agent sees it (#2778 M2): a code of the MCP errors
/// table (`project_not_assigned`, `no_capacity`, `not_found`, ...) and its cause.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoordinatorCallError {
    /// The refusal code.
    pub code: String,
    /// The cause; it names a repository or project, never a daemon.
    pub message: String,
    /// What the project misses (#2816), for an `access_missing`.
    #[serde(default)]
    pub access: Option<crate::access::worker_access::AccessRefusal>,
}

impl CoordinatorCallError {
    /// A refusal under `code` that says why in `message`.
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            access: None,
        }
    }
}

// --- Structured session input (feature 941): the wire types. Defined here so the schema hash
// covers them; their rules live in `structured::{turn, input, attachment}`, which re-export them.

/// A turn's id: per session, increasing across processes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TurnId(pub u64);

/// Where an interrupt of the open turn stands (FR-015).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum InterruptAsk {
    /// No interrupt was asked for.
    #[default]
    None,
    /// An interrupt request was written; the turn has not ended yet.
    Asked,
    /// The CLI did not end the turn within the deadline of the last ask.
    Overdue,
}

/// A queued message's id: unique within its session for the daemon run (restored entries get new
/// ones), so an edit from one window never hits another entry (research R7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct QueueEntryId(pub u64);

/// What every window is shown of a queued message: its whole text and its pictures' names and
/// sizes, never their bytes (research R7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueuedSummary {
    /// The entry.
    pub id: QueueEntryId,
    /// Its whole text; the window cuts it to one line.
    pub text: String,
    /// Its pictures, in order.
    pub attachments: Vec<AttachmentMeta>,
}

/// A picture format the CLI accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ImageMedia {
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
    /// GIF.
    Gif,
    /// WebP.
    Webp,
}

/// What windows other than the sender see of a picture: no bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentMeta {
    /// The file name.
    pub name: String,
    /// Its format.
    pub media: ImageMedia,
    /// Its size in bytes.
    pub size: u64,
}

/// A picture of a draft or a queued message: the file's name (no directory), its format and its
/// bytes, base64 in the JSON control frames. Built by `structured::attachment::admit`, which
/// checks the limits; its `Debug` never shows the bytes.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageAttachment {
    pub(crate) name: String,
    pub(crate) media: ImageMedia,
    #[serde(with = "crate::sessions::structured::attachment::picture_bytes")]
    pub(crate) bytes: Vec<u8>,
}

/// A structured session's turn as windows see it (feature 941, contracts/wire.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TurnPhase {
    /// The session's CLI is not running.
    NotRunning,
    /// Running, no turn open.
    Idle,
    /// Turn `turn` is open; `interrupt` says whether an interrupt was asked for it.
    Busy {
        /// The open turn.
        turn: TurnId,
        /// Where an interrupt of it stands (FR-015).
        interrupt: InterruptAsk,
    },
}

/// A terminal-only request a structured session's AI process cannot serve (feature 938, FR-019).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefusedRequest {
    /// `SessionInput`: raw terminal bytes.
    Input,
    /// `SessionResize`: a terminal grid size.
    Resize,
    /// `ScrollbackRequest`: terminal scrollback.
    Scrollback,
    /// `SessionInterrupt`: Ctrl-C to a PTY.
    Interrupt,
    /// `TerminalLogOpen`: the process has no running PTY to read (#2061).
    TerminalLog,
}

// ---------------------------------------------------------------------------------------------
// Supporting types
// ---------------------------------------------------------------------------------------------

/// The destructive operation a [`DaemonMsg::ConfirmationRequested`] asks the user to allow
/// (feature 034, FR-014). Names the operation only: `SendInput` deliberately carries no text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConfirmOperation {
    /// Delete a worktree.
    DeleteWorktree {
        /// Its live sessions are stopped first.
        stop_sessions: bool,
        /// Its branch is deleted too.
        delete_branch: bool,
    },
    /// Delete (archive) a session.
    DeleteSession,
    /// Stop another session.
    StopSession,
    /// Interrupt another session.
    InterruptSession,
    /// Type into another session (FR-016 "Confirm each send").
    SendInput,
    /// File a GitHub issue (#2816); the prompt's `issue` holds what is sent.
    CreateIssue,
    /// Comment on a GitHub issue (#2816); the prompt's `issue` holds what is sent.
    CommentOnIssue,
    /// Give a worktree without a live parent this one (spec 1857 FR-018, protocol 128).
    AdoptWorktree {
        /// The worktree's directory name: agents can set the display name, and two may be equal.
        dir_name: String,
        /// The parent it gets.
        parent: AdoptParent,
    },
}

/// The parent an adoption's prompt names. The project root is a case of its own, so no worktree
/// named `default` is taken for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdoptParent {
    /// The project root.
    ProjectRoot,
    /// A worktree.
    Worktree {
        /// Its directory name.
        dir_name: String,
        /// Its display name.
        display_name: String,
    },
}

/// What a coordinator wants to write to GitHub issues, in full, as the user is asked about it
/// (#2816, FR-007).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueDraft {
    /// `owner/name`.
    pub repository: String,
    /// The issue a comment is for; none for a new issue.
    pub number: Option<u64>,
    /// The issue's title.
    pub title: String,
    /// The issue's or the comment's text.
    pub body: String,
}

/// The texts stay out of every log line and panic message (038 FR-025).
impl fmt::Debug for IssueDraft {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IssueDraft")
            .field("repository", &self.repository)
            .field("number", &self.number)
            .finish_non_exhaustive()
    }
}

/// What deleting a worktree would lose, read when the prompt opens (#1602). Each list is bounded;
/// `*_more` counts what was left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LossSummary {
    /// Changed and untracked files.
    pub files: Vec<String>,
    /// Files beyond `files`.
    pub files_more: u32,
    /// Commits on no remote-tracking branch.
    pub commits: Vec<LossCommit>,
    /// Commits beyond `commits`.
    pub commits_more: u32,
    /// Git could not be read; the lists may be incomplete.
    pub unreadable: bool,
}

/// One unpushed commit in a [`LossSummary`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LossCommit {
    /// Abbreviated hash.
    pub short_hash: String,
    /// First line of the message.
    pub subject: String,
}

/// Why a handshake or attach was refused (contracts/messages.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefusalReason {
    /// Version or schema-hash mismatch. Names **both** sides so the client can render an actionable
    /// diagnostic and offer a restart (FR-021/022).
    VersionMismatch {
        /// Client protocol version.
        client: u32,
        /// Daemon protocol version.
        daemon: u32,
        /// Client schema hash.
        client_hash: [u8; 32],
        /// Daemon schema hash.
        daemon_hash: [u8; 32],
        /// Daemon build string.
        daemon_build: String,
    },
    /// Same wire contract, different package version — a `.deb` upgrade over an already-running
    /// daemon that a `VersionMismatch` would not catch (FR-022a, BUG-002). Names both builds so the
    /// client can render a distinct, lower-severity diagnostic and offer the same restart action,
    /// without implying that sessions are put at risk (the contract still matches).
    BuildMismatch {
        /// Client build string.
        client_build: String,
        /// Daemon build string.
        daemon_build: String,
    },
    /// The project already has an attached client.
    ProjectBusy {
        /// Project identity path.
        project: PathBuf,
        /// The current holder's identity — instance included, so a client refused by a
        /// connection of its *own* that the daemon has not yet reaped can say so (BUG-022).
        holder: ClientIdentity,
        /// How long it has been held.
        since_secs: u64,
    },
    /// A generic refusal with a specific reason.
    NotPermitted {
        /// The detail.
        detail: String,
    },
    /// The handshake presented no token, or the wrong one (feature 027, R1).
    ///
    /// Carries nothing about *how* wrong the token was — no length, no prefix, no distinction
    /// between absent and incorrect. A refusal that described the difference would be an oracle for
    /// recovering the token one guess at a time.
    AuthRejected,
    /// The daemon was built from a different working tree than the client, and the client said that
    /// was a refusal because the image is a local build (feature 027, FR-024d, research R8).
    ///
    /// Names the image so the remedy can point at something the user can act on: the three
    /// constants the handshake already compares all match here, which is exactly why this exists.
    StaleDevImage {
        /// The client's fingerprint.
        client_fingerprint: String,
        /// The daemon's fingerprint.
        daemon_fingerprint: String,
        /// The image reference the daemon is running from, when the client knows it.
        image: String,
    },
}

/// A permission request's identity (#942): daemon-wide, never reused within a daemon run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PromptId(pub u64);

/// A permission request every client is shown (#942, data-model *PermissionRequest*).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionRequest {
    pub id: PromptId,
    pub session: SessionId,
    /// The tool call it belongs to: the transcript card it is shown under.
    pub tool_use_id: Option<String>,
    pub tool_name: String,
    /// The input's JSON text, at most `PREVIEW_BYTES`, cut at a char boundary.
    pub input_preview: String,
    /// The whole input's JSON size; more than `input_preview.len()` means it was cut.
    pub input_bytes: u64,
    pub kind: RequestKind,
    /// The rule Always allow would add, as a sentence; `None` when Always allow is not offered.
    pub always_allow: Option<String>,
}

/// The user's answer to a permission request (#942, data-model *PromptChoice*).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PromptChoice {
    /// A tool request: run it.
    Allow,
    /// A tool request: run it, and this session's later identical requests too.
    AlwaysAllow,
    /// A tool request: do not run it; Claude is told `message` or a standard one.
    Deny { message: Option<String> },
    /// A plan approval: leave plan mode, for Accept edits or Default.
    ApprovePlan { accept_edits: bool },
    /// A plan approval: stay in plan mode; Claude is told `note` or a standard one.
    KeepPlanning { note: Option<String> },
    /// A question request: one answer per question, in order.
    Answer { answers: Vec<QuestionAnswer> },
    /// A question request: answer none.
    DeclineQuestion,
}

/// The answer to one question: chosen option labels, or a free answer, or both on a multi-select.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionAnswer {
    pub labels: Vec<String>,
    pub other: Option<String>,
}

/// How a permission request ended (#942, data-model *Resolution*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Resolution {
    Allowed,
    AllowedAlways,
    Denied,
    /// The plan was approved and the session left plan mode for `mode`.
    PlanApproved {
        mode: PermissionMode,
    },
    KeptPlanning,
    Answered,
    Declined,
    /// Nobody answered before the request could no longer be answered.
    Withdrawn {
        reason: WithdrawReason,
    },
}

/// Why a permission request was withdrawn (FR-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WithdrawReason {
    TurnEnded,
    ProcessEnded,
    SessionStopped,
    SessionRemoved,
    /// The CLI's tool call hung up before an answer.
    AgentHungUp,
}

/// The rows of an [`DaemonMsg::OrchListed`] answer, one kind per answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ListRows {
    /// Projects.
    Projects(Vec<ProjectSnapshot>),
    /// Worktrees.
    Worktrees(Vec<WorktreeSnapshot>),
    /// Sessions.
    Sessions(Vec<SessionSummary>),
}

impl ListRows {
    /// No rows of `kind`.
    pub fn empty(kind: ListKind) -> Self {
        match kind {
            ListKind::Projects => ListRows::Projects(Vec::new()),
            ListKind::Worktrees => ListRows::Worktrees(Vec::new()),
            ListKind::Sessions => ListRows::Sessions(Vec::new()),
        }
    }

    /// Which kind these rows are.
    pub fn kind(&self) -> ListKind {
        match self {
            ListRows::Projects(_) => ListKind::Projects,
            ListRows::Worktrees(_) => ListKind::Worktrees,
            ListRows::Sessions(_) => ListKind::Sessions,
        }
    }

    /// How many rows.
    pub fn len(&self) -> usize {
        match self {
            ListRows::Projects(rows) => rows.len(),
            ListRows::Worktrees(rows) => rows.len(),
            ListRows::Sessions(rows) => rows.len(),
        }
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Append `other`'s rows when it is the same kind; `false` (nothing appended) otherwise.
    pub fn extend(&mut self, other: ListRows) -> bool {
        match (self, other) {
            (ListRows::Projects(a), ListRows::Projects(b)) => a.extend(b),
            (ListRows::Worktrees(a), ListRows::Worktrees(b)) => a.extend(b),
            (ListRows::Sessions(a), ListRows::Sessions(b)) => a.extend(b),
            _ => return false,
        }
        true
    }
}

/// The projected summary of a single session, sent for **every** session so the client can render
/// the activity indicator in the session list (FR-016d).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSummary {
    /// The daemon that owns this session (#1723). No serde default: a peer that predates the field
    /// is refused at the handshake.
    pub daemon: crate::platform::protocol::routing::WireDaemonId,
    /// Stable identity.
    pub id: SessionId,
    /// Hosting worktree directory name, or `None` for a session hosted directly by the project
    /// root (the "Default" location, feature 010-root-dir-session — mirrors the durable
    /// `StoredSession.worktree_dir: Option<String>`).
    pub worktree_dir: Option<String>,
    /// Sidebar label.
    pub title: SessionLabel,
    /// Lifecycle state (the wire form — includes `InterruptedResumable` and `Failed{..}`).
    pub lifecycle: WireLifecycle,
    /// Derived activity signal.
    pub activity: ActivitySignal,
    /// Which AI CLI this session runs (feature 026, FR-016), carried outward the way
    /// `worktree_dir` and `title` already are so the client can label rows without a second
    /// request.
    ///
    /// **Not** the way `mode` does — `mode` does not travel at all, and citing it as the precedent
    /// sends a reader looking for a field that is not there.
    pub provider: AiCli,
    /// The input serial the service expects next for this session — its
    /// [`InputReceiver`](crate::sessions::input::InputReceiver) high-water mark (FR-028a, BUG-006).
    ///
    /// Authoritative, and runtime-only: the receiver lives with the live session, so a client that
    /// did not start this session cannot infer it. A client MUST adopt this value when it has no
    /// counter of its own for the session, or its first keystroke is stamped `0`, classified
    /// [`Stale`](crate::sessions::input::InputOutcome::Stale), and silently dropped — along with every one
    /// after it. Sessions the service is not hosting have no receiver and report `0`.
    pub input_serial: u64,
    /// Which of this session's Regular-terminal shell instances the service currently hosts
    /// (`012` FR-008, BUG-003).
    ///
    /// Runtime-only and overlaid from the live registry, exactly like `activity` and
    /// `input_serial`: `LiveSession.procs` is keyed by [`SessionProcess::Shell`], so the service
    /// already knows, and the durable catalog cannot. The **client** allocates instance ids and
    /// owns the set of instances; this reports which of them are alive, and never introduces one.
    ///
    /// Absence is meaningful in one direction only. An id here means that instance's process
    /// exists; an id missing means the service is not hosting it, which is a spawn still in flight
    /// as well as a shell that exited — so a client MUST NOT read a first absence as death. It is
    /// still the only signal that can distinguish an exited shell from a quiet one, which no
    /// amount of watching for frames can do.
    pub live_shells: Vec<ShellInstanceId>,
    /// How many attention events the session has had (feature 039, W1.3): changes into
    /// [`ActivitySignal::AwaitingInput`] while no window had the session in view.
    ///
    /// Durable, unlike the three fields above: the service stores it with the session, so it
    /// never decreases while the catalog is intact.
    pub attention_seq: u64,
    /// Whether the session has had an attention event since a window last reported it in view
    /// (feature 039, W2). Durable, as `attention_seq` is, and the same for every window (FR-024).
    pub unread: bool,
    /// The session that started this one, and whether it is still in the catalog (feature 551,
    /// FR-013). `None` for a session the user started and for every payload written before protocol
    /// 41. Carried by every message that carries a summary, so every window derives one tree.
    #[serde(default)]
    pub origin: Option<crate::sessions::origin::SessionOrigin>,
    /// The agent runs the AI CLI reported against this session (feature 552, FR-004, FR-011), for
    /// the session tree (#551) to nest. Durable; empty for a session no signal named a run of, and
    /// for a frame from before protocol 47.
    #[serde(default)]
    pub agents: Vec<AgentRunSummary>,
    /// Whether this is its location's main session (feature 776, FR-020): the stored marker,
    /// which a catalog written before the feature does not carry. A reader that finds none
    /// derives the main as the first un-archived session of the location
    /// (`occupancy::main_session`). Absent on an older frame means `false`.
    #[serde(default)]
    pub main: bool,
    /// Whether the session stopped mid-turn to ask for a permission or an answer and has not
    /// carried on (feature 905, W1): the turn clock is paused on the user. Live only, like
    /// `activity`: the catalog stores `false`. Absent on an older frame means `false`.
    #[serde(default)]
    pub paused_on_user: bool,
    /// The todo list and prompt the session's hooks reported (feature 813, W1), for its
    /// location's Overview card. Live only, like `activity`: the catalog stores `None`. Absent on
    /// an older frame means `None`. Never logged (FR-020).
    #[serde(default)]
    pub hook_activity: Option<crate::sessions::hook_activity::HookActivity>,
    /// How the session runs its CLI (feature 938, FR-020). Absent on an older frame means
    /// [`SessionKind::Terminal`].
    #[serde(default)]
    pub kind: SessionKind,
    /// The session's permission mode (#942, FR-015): durable, from the record. Absent on an older
    /// frame means [`PermissionMode::Default`].
    #[serde(default)]
    pub permission_mode: PermissionMode,
    /// The CLI fell back from Auto to Default when the session launched (#2206, FR-009): durable,
    /// from the record; cleared by the next user mode change. Absent on an older frame means
    /// `false`. Always written: postcard is not self-describing. Never true for a terminal session.
    #[serde(default)]
    pub auto_unavailable: bool,
    /// The session's model choice (#943, FR-013, FR-017): durable, from the record. Absent on an
    /// older frame means [`ModelChoice::Default`](crate::sessions::structured::model::ModelChoice::Default).
    #[serde(default)]
    pub model: crate::sessions::structured::model::ModelChoice,
    /// The session's effort choice (#1554, FR-001, FR-010): durable, from the record. Absent on
    /// an older frame means
    /// [`EffortChoice::Default`](crate::sessions::structured::effort::EffortChoice::Default).
    #[serde(default)]
    pub effort: crate::sessions::structured::effort::EffortChoice,
    /// The names of the allowlisted daemon variables this session received (#2175, FR-047): names
    /// only, never values, and not a name the daemon lacks. Live only. Absent on an older frame
    /// means none.
    #[serde(default)]
    pub env_received: Vec<String>,
    /// Why the last start of this session left out some or all of its MCP servers (#2630,
    /// FR-010): names and files only, never a credential value. Live only; `None` after a fully
    /// bound start. Absent on an older frame means none.
    #[serde(default)]
    pub binding_notice: Option<crate::platform::mcp::binding::BindingNotice>,
    /// The previous run of the session ended in an OOM kill and the user has not dismissed the
    /// marker (#2383, FR-011): durable, from the record. Absent on an older frame means `false`.
    #[serde(default)]
    pub lost_to_oom: bool,
    /// Tokens in the session's context now, read from the CLI's transcript usage (#2286 M9): the
    /// input of the orchestrator's `context_full` rule. Live only; `None` when unknown. Absent on
    /// an older frame means `None`.
    #[serde(default)]
    pub context_tokens: Option<u64>,
    /// Unix seconds of the session's last output or tool event (#2286 M9): the input of the
    /// orchestrator's stuck rule. Live only; `None` for a session this daemon is not hosting.
    /// Absent on an older frame means `None`.
    #[serde(default)]
    pub last_activity_at: Option<i64>,
    /// How many times the CLI compacted this session's context since it started (#2891): counted
    /// from the CLI's `compact_boundary` events, live only. The orchestrator tells the
    /// coordinator when it rises. Absent on an older frame means `0`.
    #[serde(default)]
    pub compactions: u32,
    /// When a new process of the session found the turn of the one before it still open, in Unix
    /// seconds (BUG-2995); `None` once a turn began since. Absent on an older frame, which reads
    /// as not interrupted.
    #[serde(default)]
    pub interrupted_at: Option<i64>,
    /// Since when the session shows its `activity` and `paused_on_user`, in Unix seconds
    /// (BUG-2995). Live only, as they are; unlike `last_activity_at` no input moves it. `None`
    /// from an older daemon.
    #[serde(default)]
    pub state_since: Option<i64>,
    /// The model the structured session's CLI last reported (#2811): live only; `None` before it
    /// has, and for a terminal session. Absent on an older frame means `None`.
    #[serde(default)]
    pub reported_model: Option<String>,
}

/// One token a daemon holds for a task (#2126 M6, FR-017): what the held-tokens view shows. Never a
/// value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct HeldToken {
    /// The token's name.
    pub name: String,
    /// The identity of the project the work is for.
    pub project: String,
    /// The task's id.
    pub task: String,
}

/// One agent run on a [`SessionSummary`] — the stored form, unchanged (feature 552).
pub type AgentRunSummary = crate::sessions::agent_run::AgentRun;

/// What a window reports having in view: the fields of [`ClientMsg::WindowView`], as the client
/// remembers its last report and the service keeps one per connection (feature 039, W1.1, W1.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowView {
    /// The window has keyboard focus.
    pub focused: bool,
    /// The session the window has in view. `Some` only with `focused: true`.
    pub in_view: Option<SessionId>,
}

/// The wire form of a session's lifecycle (data-model §SessionLifecycle state machine).
///
/// Distinct from [`crate::sessions::session::SessionLifecycle`] because the wire must express two states the
/// in-process domain enum does not yet carry — `InterruptedResumable` (FR-006a) and a `Failed`
/// variant with a persisted reason + attempt count (S3). T073 wires the domain↔wire mapping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireLifecycle {
    /// Identity exists, no process.
    Idle,
    /// Spawn requested, process not yet confirmed up.
    Starting,
    /// Process alive.
    Running,
    /// Unexpected exit; a retry is in progress.
    Restarting {
        /// Consecutive failed (re)starts so far.
        attempts: u8,
    },
    /// Retries exhausted or spawn failed — persisted, manually restartable (S3).
    Failed {
        /// Why it gave up.
        reason: String,
        /// How many attempts were made.
        attempts: u8,
    },
    /// The daemon restarted and found a durable record of a running session. Never auto-relaunched
    /// (FR-006a/b).
    InterruptedResumable,
    /// Queued by the resume sweep until the memory gate lets it start (#2383, FR-010). A new last
    /// variant: the indexes of the others are unchanged.
    WaitingForMemory,
}

/// Derived activity signal (data-model §ActivitySignal). `Unknown` MUST NEVER be rendered as
/// `AwaitingInput` (A1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActivitySignal {
    /// No signal yet, or hooks unconfigured. Ambient, never a notification.
    Unknown,
    /// Actively working. Ambient.
    Working,
    /// Blocked awaiting the user. Notification-grade.
    AwaitingInput,
    /// The session ended.
    Ended {
        /// Why it ended.
        reason: String,
    },
}

/// A full catalog snapshot (data-model §Catalog). Idempotent by construction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CatalogSnapshot {
    /// Persistence schema version.
    pub schema_version: u32,
    /// The last-active project, if any.
    pub last_active: Option<PathBuf>,
    /// The projects.
    pub projects: Vec<ProjectSnapshot>,
    /// Every session directory whose environment-include resolution by the service failed, sorted
    /// by directory (011 FR-022, BUG-454). Runtime-only: the service projects it from its
    /// per-directory cache at send time and never writes it to the catalog file, so it holds the
    /// script's captured output only in memory (FR-013).
    ///
    /// Left out of the encoding when empty, and read back empty when absent. That keeps a frame
    /// with nothing to report as it was; it does not make an older peer compatible, which the
    /// handshake refuses on `PROTOCOL_VERSION` and `SCHEMA_HASH` anyway.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_include_failures: Vec<EnvIncludeFailure>,
}

/// One session directory whose environment-include resolution failed (011 FR-022, BUG-454): the
/// directory the script was sourced in, and the outcome of that attempt — never `Success` or
/// `Disabled`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvIncludeFailure {
    /// The directory the script was sourced in.
    pub dir: PathBuf,
    /// The failed attempt's outcome: its category and captured output.
    pub outcome: crate::workspaces::env_include::EnvIncludeOutcome,
}

impl SessionSummary {
    /// The daemon-qualified ref of this session (#1723).
    pub fn qualified(&self) -> crate::platform::protocol::routing::SessionRef {
        crate::platform::protocol::routing::SessionRef {
            daemon: self.daemon.clone(),
            id: self.id,
        }
    }
}

impl WorktreeSnapshot {
    /// The daemon-qualified ref of this worktree, within `project` (#1723).
    pub fn qualified(&self, project: &Path) -> crate::platform::protocol::routing::WorktreeRef {
        crate::platform::protocol::routing::WorktreeRef {
            daemon: self.daemon.clone(),
            project: project.to_path_buf(),
            dir_name: self.dir_name.clone(),
        }
    }
}

impl ProjectSnapshot {
    /// The daemon-qualified ref of this project (#1723).
    pub fn qualified(&self) -> crate::platform::protocol::routing::ProjectRef {
        crate::platform::protocol::routing::ProjectRef {
            daemon: self.daemon.clone(),
            path: self.path.clone(),
        }
    }
}

/// A project within a [`CatalogSnapshot`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSnapshot {
    /// The daemon that owns this project (#1723). No serde default, as on [`SessionSummary`].
    pub daemon: crate::platform::protocol::routing::WireDaemonId,
    /// Which project this is across daemons (#1723, FR-008): equal identities are the same project.
    pub identity: crate::workspaces::project_identity::ProjectIdentity,
    /// Identity path (lexically canonicalised).
    pub path: PathBuf,
    /// Display name.
    pub display_name: String,
    /// Whether the path is a git repository.
    pub is_git_repo: bool,
    /// Whether the project is currently reachable on disk (derived, never persisted).
    pub available: bool,
    /// Its worktrees.
    pub worktrees: Vec<WorktreeSnapshot>,
    /// Its sessions.
    pub sessions: Vec<SessionSummary>,
    /// The GitHub repository the owning daemon reads for this project (#2126, FR-018): its
    /// `origin`, else another remote, on github.com with SSH aliases resolved, as the daemon's own
    /// GitHub reads choose it. `None` when it has none, and from a daemon that predates the field;
    /// a reader then falls back to the identity's remote.
    #[serde(default)]
    pub github_repo: Option<crate::trackers::github::GithubRepo>,
    /// Its clone by URL while not ready (#2081). Before `pane_layout`, which postcard
    /// can only omit as the last field; `None` once ready or for any other project.
    #[serde(default)]
    pub clone: Option<CloneStateWire>,
    /// The coordinator whose state area this project is (#2460 M1); `None` for any other
    /// project. Before `pane_layout`, which postcard can only omit as the last field.
    #[serde(default)]
    pub area: Option<crate::workspaces::project::CoordinatorAreaTag>,
    /// Its stored terminal-pane layout, as JSON (feature 484).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane_layout: Option<String>,
}

/// A worktree within a [`ProjectSnapshot`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeSnapshot {
    /// The daemon that owns this worktree (#1723). No serde default, as on [`SessionSummary`].
    pub daemon: crate::platform::protocol::routing::WireDaemonId,
    /// The identity a session binds to.
    pub dir_name: String,
    /// Its branch, if known.
    pub branch: Option<String>,
    /// Its display name.
    pub display_name: String,
    /// Its status.
    pub status: WorktreeStatus,
    /// Where it is on disk (016 BUG-002, FR-029). Carried for every worktree so one type answers
    /// for all of them, and load-bearing for the [included](Self::included) ones: a folder name
    /// says nothing about where a worktree the app did not create actually lives.
    pub path: PathBuf,
    /// Shown because the user asked for it, not because of where it lives (016 BUG-002, FR-027).
    pub included: bool,
    /// Its parent, when it has one (spec 1857, FR-010): the sidebar's parent label and filter.
    pub parent: Option<crate::workspaces::worktree::ParentLabel>,
    /// Its parent's directory while that parent is a live worktree (#2174, FR-022): what the
    /// orchestrator turns into the client's `Location.parent_id`. Absent for the project root, a
    /// removed parent and no link. Always written: postcard is not self-describing and this is
    /// not the last field of a frame; JSON without it, from a daemon older than protocol 104,
    /// reads as `None`.
    #[serde(default)]
    pub parent_dir: Option<String>,
}

/// Worktree status (data-model §Worktree).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorktreeStatus {
    /// Present and healthy.
    Clean,
    /// The directory is gone.
    Missing,
    /// Git-locked.
    Locked,
    /// Prunable per git.
    Prunable,
}

/// The service-owned settings mirrored to clients (FR-012a, FR-012b).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonSettings {
    /// The scrollback retention limit, in lines.
    pub scrollback_lines: usize,
    /// Whether the environment-include script is sourced for spawned sessions (FR-012b).
    pub env_include_enabled: bool,
    /// The configured environment-include script path.
    pub env_include_script_path: String,
    /// The environment-include sourcing timeout, in seconds.
    pub env_include_timeout_secs: u64,
    /// Which AI CLI a new session runs when nothing is chosen for it (feature 026, FR-003).
    ///
    /// Service-owned, alongside the scrollback limit rather than beside `theme`. `settings.json`
    /// has two writers and the split is by field: the daemon's `set_scrollback` and
    /// `set_env_include` each persist their whole `Settings` struct from the copy loaded at boot,
    /// so a client-written field is reverted by the next unrelated settings change. That is
    /// already true of `theme`; this preference must not inherit it.
    pub default_ai_cli: AiCli,
    /// Template for a new worktree's first prompt (feature 1161, FR-001). Service-owned like the
    /// default CLI, because the MCP tools render it in the service. Empty means none.
    pub default_prompt_template: String,
    /// Whether a Pi session is started with this application's activity component loaded
    /// (feature 029, FR-012e). Service-owned like the default CLI, because the spawn reads it.
    pub pi_activity_component: bool,
    /// Whether the service saves terminal history to disk (feature 041, FR-026). Service-owned:
    /// it writes the files and deletes them when this is turned off.
    pub save_terminal_history: bool,
    /// Whether new sessions are bound to the service's tool server (feature 034, FR-004).
    /// Service-owned for the same reason: the spawn reads it, and running sessions keep theirs.
    pub tool_server_enabled: bool,
    /// Whether agents may read and type into other sessions of their project (feature 034,
    /// FR-016). Service-owned because the tool server reads it on every request.
    pub cross_session_access: CrossSessionAccess,
    /// Whether pull request status is read from GitHub and shown on worktree rows (feature 040,
    /// FR-029, FR-030). Service-owned so that every window follows one switch.
    pub pr_status_enabled: bool,
    /// Whether new sessions are guarded to their own worktree (feature 1210, FR-008).
    /// Service-owned: the spawn reads it, and running sessions keep the state they launched with.
    pub worktree_guard_enabled: bool,
    /// Whether the Jira integration is on (feature 533, FR-002). Service-owned so that every
    /// window follows one switch (FR-022); the service stores it and never reads it (FR-021).
    pub jira_enabled: bool,
    /// Each project's Jira connection, by project path (feature 533, FR-006, FR-022). Never holds
    /// a token. Strict on the wire (the codec is not self-describing, so entries cannot be skipped):
    /// the service drops entries that do not parse when it reads its file, so none is ever sent
    /// that this build would refuse, bar a development daemon's loopback `http` site reaching a
    /// release client, which is dev-only (research R10).
    pub jira_connections: std::collections::BTreeMap<String, JiraConnection>,
    /// Whether the GitHub issues integration is on (feature 1102, FR-001). Service-owned so every
    /// window follows one switch (FR-008).
    pub github_issues_enabled: bool,
    /// Each project's Jira base URL, keyed as `jira_connections` is (feature 1122, D4,
    /// contracts/wire.md W1). Strict on the wire: the service drops an entry that no longer parses
    /// when it reads its file, so it never sends one.
    pub jira_base_urls: std::collections::BTreeMap<String, JiraBaseUrl>,
    /// Whether a session that comes to await input while not in view raises a desktop
    /// notification (feature 039, FR-026, FR-027). Service-owned so that every window follows one
    /// switch, and because the service is what grants a claim.
    pub desktop_notifications: bool,
    /// Which kinds of event notify while `desktop_notifications` is on (feature 613, W5.3).
    pub notification_kinds: NotificationKinds,
    /// How long, in seconds, a turn must last to be **Long task finished** (feature 613, W5.6).
    pub long_task_threshold_secs: u64,
    /// The Changes view's diff layout (feature 482, R12). Service-owned so every window and the
    /// next start keep the last choice.
    pub diff_layout: DiffLayout,
    /// Whether the Claude plan's usage is read and shown (feature 490, FR-001, W3).
    pub plan_usage_enabled: bool,
    /// The plan-usage warning threshold, a whole percent from 50 to 100 (feature 490, FR-005).
    pub plan_usage_warn_percent: u8,
}

/// The pull request a `ReviewSend` is for (feature 1149, W20): what the batch says about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrSend {
    /// The pull request's number.
    pub number: u64,
    /// Its title, any text.
    pub title: String,
    /// Its head branch.
    pub head_branch: String,
    /// Open, draft, merged or closed.
    pub state: BranchPrState,
    /// The head commit the list shows now.
    pub current_head: String,
}

/// One change to an entry's review comments (feature 482, contracts/review-wire.md W1–W4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReviewEditOp {
    /// Add a pending comment on lines `start..=end` of `side` of `path` (W1).
    Add {
        /// The file, relative to the entry root, `/`-separated.
        path: String,
        /// Which version the lines are numbered in.
        side: Side,
        /// The first line (1-based).
        start: u32,
        /// The last line (inclusive).
        end: u32,
        /// Those lines' text, one entry per line.
        quote: Vec<String>,
        /// What the user wrote.
        text: String,
        /// The pull request whose diff the lines are on; `None` for the working tree (feature
        /// 1149, W18).
        pr: Option<PrAnchor>,
    },
    /// Replace a pending comment's text.
    SetText {
        /// The comment.
        id: CommentId,
        /// Its new text.
        text: String,
    },
    /// Delete a pending comment.
    Delete {
        /// The comment.
        id: CommentId,
    },
    /// Remove every sent comment of the entry in `scope` (W4, W19).
    ClearSent {
        /// The comments to act on.
        scope: Scope,
    },
    /// Remove every pending comment in `scope` not inside an open send (W4, W19).
    DiscardPending {
        /// The comments to act on.
        scope: Scope,
    },
    /// Mark a Sent comment Applied or Answered by hand (feature 946, W14); `note` is required
    /// for `Answered`.
    Mark {
        /// The comment.
        id: CommentId,
        /// Applied or answered.
        outcome: Outcome,
        /// The user's note; trimmed, `\n` line breaks.
        note: String,
    },
    /// Move comments whose code moved (feature 946, W15); a move whose `from` no longer holds is
    /// skipped, not refused.
    Reanchor {
        /// The moves.
        moves: Vec<Move>,
    },
    /// Mark `path` in `scope` reviewed on `change`, replacing an earlier mark, or unmark it with
    /// `None` (feature 1271, RM1). Changes no comment (RM6).
    SetReviewed {
        /// The source: the working tree or a pull request `n > 0`.
        scope: Scope,
        /// The file, relative to the entry root, `/`-separated.
        path: String,
        /// The file's change the mark is made on; `None` removes the mark.
        change: Option<ChangeId>,
    },
}

/// One question of [`ClientMsg::MergedBranchCheck`]: does local `branch` hold anything beyond
/// `head`, the last commit of its merged pull request (feature 040, FR-015)? A branch name and a
/// commit id, never a title or an address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergedBranchQuery {
    /// The local branch, as the worktree listing shows it.
    pub branch: String,
    /// The pull request's last commit: 40 or 64 hexadecimal characters. Anything else is
    /// answered [`BranchContainment::Unknown`] without git being run.
    pub head: String,
}

/// Whether a local branch holds commits beyond its merged pull request (feature 040, FR-015,
/// FR-017). A removal is suggested for `Contained` only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BranchContainment {
    /// The branch's tip is the pull request's last commit or an ancestor of it.
    Contained,
    /// The branch has commits the pull request did not merge.
    Beyond,
    /// The repository cannot tell: the branch does not exist locally, the pull request's last
    /// commit was never fetched, or git failed.
    Unknown,
}

/// The result payload of a successful mutating request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OperationResult {
    /// No payload — the operation simply succeeded.
    Ack,
    /// `ProjectAddUrl` registered the project, or found it present (#2081).
    ProjectAdded {
        /// The daemon holding it.
        daemon: crate::platform::protocol::routing::WireDaemonId,
        /// Its identity: `remote:github.com/<owner>/<repo>` from the start of its clone.
        identity: crate::workspaces::project_identity::ProjectIdentity,
    },
    /// A session was created.
    SessionCreated {
        /// The new session's identity.
        session: SessionId,
    },
    /// A worktree was created.
    WorktreeCreated {
        /// The new worktree's directory name.
        dir_name: String,
        /// The session created with it (feature 776), when a definition was sent.
        #[serde(default)]
        session: Option<SessionId>,
    },
    /// A worktree was deleted (feature 013, FR-011/FR-015). git has released the worktree and its
    /// sessions are archived by this point; `branch_delete_failed` and `leftovers` report the two
    /// separate, non-fatal parts that can still come up short.
    WorktreeDeleted {
        /// `true` when branch deletion was requested but git could not delete it (e.g. it holds
        /// commits unreachable from elsewhere). Always `false` when the branch was kept.
        branch_delete_failed: bool,
        /// Paths of the worktree directory that could not be removed — empty on the ordinary
        /// path. Non-empty means the directory survives and will reappear as an unregistered
        /// orphan, so the client must say which paths blocked it and why (usually another uid).
        leftovers: Vec<crate::workspaces::worktree::Leftover>,
    },
    /// The classification of a branch name (feature 016, FR-001).
    BranchPreflight {
        /// What stands between the user and a new worktree on that name.
        situation: BranchSituation,
    },
    /// The repository's branches for the picker (feature 016, FR-011).
    BranchList {
        /// Every branch, ordered and annotated with any block reason.
        candidates: Vec<BranchCandidate>,
    },
    /// What each target of a [`ClientMsg::AttachApply`] came to (feature 582).
    AttachApplied {
        /// One result per requested target, in request order.
        results: Vec<AttachResult>,
    },
    /// The repository's own remotes (feature 034, FR-002).
    RemoteList {
        /// Every remote with a URL, in config order, URLs as written.
        remotes: Vec<crate::workspaces::git::GitRemote>,
    },
    /// The answers to [`ClientMsg::MergedBranchCheck`] (feature 040, FR-015).
    MergedBranchCheck {
        /// One answer per query, in the order of the queries.
        answers: Vec<BranchContainment>,
    },
    /// An entry's review comments were delivered to `session` (feature 482, W8).
    ReviewSent {
        /// The session that received the prompt.
        session: SessionId,
        /// Whether the send started that session (no session was running).
        started: bool,
    },
    /// A worktree is now shown (016 BUG-002, FR-027). Carries it as discovery sees it, so the
    /// client renders the daemon's answer rather than deriving a second one.
    WorktreeIncluded {
        /// The worktree, exactly as the catalog now lists it.
        worktree: WorktreeSnapshot,
    },
    /// A worktree is no longer shown (016 BUG-002, FR-030). Nothing on disk changed.
    WorktreeExcluded {
        /// The path that is no longer shown.
        path: PathBuf,
    },
    /// A run group was recorded (feature 483, W1); its runs progress on their own.
    RunGroupCreated {
        /// The new group.
        group: GroupId,
    },
    /// A group's run was picked and integrated into the base branch (feature 483, W3).
    RunPicked {
        /// The group.
        group: GroupId,
        /// The picked run's number.
        run: u8,
        /// What the pick did to the base branch.
        integration: Integration,
    },
    /// The answer to [`ClientMsg::RepoRootQuery`] (feature 027, research R2 part 2).
    ///
    /// Carries the path back so a client that has moved on since asking — the user cancelled, or
    /// chose a different folder — can tell that this answer is about something else.
    RepoRoot {
        /// The directory that was asked about.
        path: PathBuf,
        /// Whether the daemon's git calls it a repository root.
        is_repo_root: bool,
    },
    /// The answer to [`ClientMsg::IssueList`] (#2061 M4c1).
    Issues {
        /// Most recently updated first.
        issues: Vec<IssueRow>,
        /// GitHub's count of open issues ; for a search, how many hits are held (not a GitHub total).
        total_open: u64,
        /// Every open issue is held.
        complete: bool,
    },
    /// The answer to [`ClientMsg::ReviewStatus`] (#2061 M4c1): one row per worktree with a branch.
    ReviewStatus {
        /// The rows, in the snapshot's worktree order.
        rows: Vec<WorktreeReview>,
        /// Pull requests were read: `false` while pull request status is off in Settings, so a
        /// row without one says nothing.
        pull_requests: bool,
        /// Issue states were read: `false` while GitHub issues are off in Settings.
        issues: bool,
    },
    /// The answer to [`ClientMsg::TicketList`] (#2061 M4c3).
    Tickets {
        /// Most recently updated first.
        tickets: Vec<TicketRow>,
        /// How many tickets are held: Jira gives no total.
        total_open: u64,
        /// Every open ticket is held (never for a search).
        complete: bool,
    },
    /// The answer to [`ClientMsg::JiraTokenState`] and [`ClientMsg::JiraTokenSet`] (#2061 M5c2).
    JiraToken {
        /// A token is stored for the project.
        saved: bool,
    },
    /// The answer to [`ClientMsg::GithubTokensState`], [`ClientMsg::GithubTokensEnable`] and
    /// [`ClientMsg::GithubTokenSet`] (#2061 M5d2). Never carries the token.
    GithubTokens {
        /// The opt-in is on.
        enabled: bool,
        /// A token is stored.
        saved: bool,
    },
    /// The answer to [`ClientMsg::HeldTokensList`] (#2126 M6, FR-017): in task order, never a
    /// value.
    HeldTokens {
        /// The held tokens.
        tokens: Vec<HeldToken>,
    },
    /// The answer to [`ClientMsg::MigrationStart`]: the daemon's projects and token (#2126 M6).
    MigrationUpload {
        /// The upload; its token is redacted when printed.
        upload: crate::fleet::migration::MigrationUpload,
    },
    /// The answer to [`ClientMsg::MigrationAck`]: the daemon adopted the import (step 3).
    MigrationComplete {
        /// The upload's id.
        migration_id: String,
    },
    /// The answer to [`ClientMsg::MigrationStart`] when step 1 is recorded confirmed: nothing
    /// is uploaded again.
    MigrationDone,
    /// The answer to [`ClientMsg::LabelMappingGet`] and [`ClientMsg::LabelMappingSet`] (#2061
    /// M5c2).
    LabelMapping {
        /// The mapping, in order.
        entries: Vec<crate::trackers::issue_types::LabelTypeEntry>,
    },
    /// A queued message moved back into the asking window's composer (feature 941,
    /// [`ClientMsg::QueueTake`]): its text and pictures, to that window only.
    Taken {
        /// Its text.
        text: String,
        /// Its pictures, in order.
        images: Vec<ImageAttachment>,
    },
    /// The answer to [`ClientMsg::ChangeList`] (#2098): the header and the rows from one read.
    ChangeList {
        /// The checked-out branch; `None` when detached.
        branch: Option<String>,
        /// What the files are compared with.
        base: ChangeBase,
        /// Commits ahead of the base's branch; only with [`ChangeBase::MergeBase`].
        ahead: Option<u32>,
        /// Commits behind the base's branch; only with [`ChangeBase::MergeBase`].
        behind: Option<u32>,
        /// The changed files, sorted by path, at most [`CHANGE_LIST_CAP`].
        files: Vec<ChangedFile>,
        /// Every changed file.
        total: u32,
        /// `total` minus `files.len()`.
        omitted: u32,
    },
    /// The answer to [`ClientMsg::ChangeDiff`] (#2098).
    ChangeDiff {
        /// The file's diff.
        diff: ChangeFileDiff,
    },
    /// The answer to [`ClientMsg::ChangeIds`] (#2061 M5e3): sorted by path; a file whose id
    /// could not be read is left out.
    ChangeIds {
        /// The changed files' ids.
        ids: Vec<FileChangeId>,
    },
    /// The answer to [`ClientMsg::PrHead`] (#2061 M5e6a).
    PrHead {
        /// The pull request, its head commit in `current_head`.
        pr: PrSend,
    },
    /// The answer to [`ClientMsg::PrFileDiff`] (#2061 M5e6a).
    PrFileDiff {
        /// The file's diff.
        diff: ChangeFileDiff,
        /// The pull request as read just before the diff: a comment on these lines is anchored
        /// on its head branch and `current_head`.
        pr: PrSend,
    },
    /// The answer to [`ClientMsg::PrChanges`] (#2061 M5e4).
    PrChanges {
        /// The pull request's files, sorted by path, at most [`CHANGE_LIST_CAP`].
        files: Vec<ChangedFile>,
        /// Every file of the pull request.
        total: u32,
        /// `total` minus `files.len()`.
        omitted: u32,
        /// The change id of every file with a patch, sorted by path: what a pull request's
        /// reviewed mark is made on.
        ids: Vec<FileChangeId>,
    },
    /// The answer to [`ClientMsg::ReviewRead`] (#2061 M5e): the lists of a
    /// [`DaemonMsg::ReviewChanged`], empty for an entry with nothing.
    Review {
        /// Every comment of the entry, pending and sent.
        comments: Vec<ReviewComment>,
        /// A send is in progress for this entry.
        sending: bool,
        /// Every reviewed mark of the entry.
        marks: Vec<ReviewMark>,
    },
    /// The answer to [`ClientMsg::StartupScriptGet`] and [`ClientMsg::StartupScriptSet`] (#2061
    /// M6a3b).
    StartupScript {
        /// This daemon may change its start script: it started with a configuration file and is
        /// not a container or pod daemon.
        editable: bool,
        /// The start script, `None` when the file has no `[startup]` table.
        script: Option<StartupScriptForm>,
    },
    /// The answer to [`ClientMsg::EnvAllowlistGet`] and [`ClientMsg::EnvAllowlistSet`] (#2175,
    /// FR-045).
    EnvAllowlist {
        /// This daemon may change it: it started with a configuration file and is not a container
        /// or pod daemon.
        editable: bool,
        /// The names, sorted.
        names: Vec<String>,
    },
    /// A coordinator's session started in its state area (#2460 M1).
    CoordinatorSessionStarted {
        /// The new session.
        session: SessionId,
        /// The area was created by this start; `false` when it was there and reused (FR-017).
        area_created: bool,
    },
    /// A workspace root laid out and its session started (#2778 M2): `plan` is what the harness
    /// precedence gave (deny rules, skills, warnings).
    WorkspaceProvisioned {
        /// The session started at the root.
        session: SessionId,
        /// The workspace's plan.
        plan: crate::workspaces::multi_repository::WorkspacePlan,
    },
    /// The answer to [`ClientMsg::CheckUnsavedWork`] (#2915).
    UnsavedWork(crate::workspaces::unsaved::UnsavedWork),
    /// The answer to the last part of [`ClientMsg::CoordinatorAreaRestore`] (#2460 M5).
    CoordinatorAreaRestored {
        /// The area was made from the bundle; `false` when one was there and left as it is.
        restored: bool,
        /// The area's `state` commit now.
        head: String,
    },
    /// The answer to [`ClientMsg::WorkerHold`] (#2996).
    WorkerHold(HoldAnswer),
}

/// Whether a worker's daemon keeps its sessions from working now (#2996).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HoldAnswer {
    /// No turn runs and none starts.
    Held,
    /// A turn runs, or a session starts: nothing is held. It is asked again.
    Busy,
}

/// One changed file's change id (#2061 M5e3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileChangeId {
    /// The file, relative to the location, `/`-separated.
    pub path: String,
    /// Its change id now.
    pub change: ChangeId,
}

/// The most files a [`OperationResult::ChangeList`] carries (#2098 FR-004a).
pub const CHANGE_LIST_CAP: usize = 1000;

/// What a change list is compared with (#2098).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeBase {
    /// The merge-base of `HEAD` and the default branch `branch`.
    MergeBase {
        /// The default branch as git names it.
        branch: String,
    },
    /// No base: the list is against `HEAD` as far as it can be.
    Unknown {
        /// Why.
        reason: ChangeBaseUnknown,
    },
    /// `HEAD`: the project root, or a repository with no commit.
    Head,
}

/// Why a worktree has no base (#2098).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeBaseUnknown {
    /// No `origin/HEAD`, `main` or `master`.
    NoDefaultBranch,
    /// `HEAD` and the default branch share no commit.
    NoCommonHistory,
}

/// How a file changed (#2098).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeStatus {
    /// New (an untracked file too, with `untracked` set).
    Added,
    /// Content changed.
    Modified,
    /// Gone.
    Deleted,
    /// Moved from [`ChangedFile::from`].
    Renamed,
    /// Only the file mode changed.
    ModeOnly,
}

/// One changed file of a [`OperationResult::ChangeList`] (#2098).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFile {
    /// The path now, relative and `/`-separated.
    pub path: String,
    /// The old path of a rename.
    pub from: Option<String>,
    /// How it changed.
    pub status: ChangeStatus,
    /// Not tracked by git.
    pub untracked: bool,
    /// Lines added; 0 for a binary file.
    pub added: u32,
    /// Lines removed; 0 for a binary file.
    pub removed: u32,
    /// Binary or not UTF-8.
    pub binary: bool,
    /// Over the size limits: its diff needs `force_large`.
    pub large: bool,
}

/// One file's diff (#2098).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeFileDiff {
    /// A text diff; no hunks when the file is unchanged.
    Text {
        /// The unified hunks.
        hunks: Vec<ChangeHunk>,
    },
    /// A binary file.
    Binary,
    /// A file that is not UTF-8.
    NotUtf8,
    /// Only the mode changed.
    ModeOnly,
    /// Over the size limits and not asked for.
    TooLarge {
        /// Lines added.
        added: u32,
        /// Lines removed.
        removed: u32,
    },
}

/// One hunk of a unified diff (#2098).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeHunk {
    /// The first old line (0 when the old side is empty).
    pub old_start: u32,
    /// Old lines covered.
    pub old_len: u32,
    /// The first new line (0 when the new side is empty).
    pub new_start: u32,
    /// New lines covered.
    pub new_len: u32,
    /// The text after the second `@@`.
    pub section: String,
    /// The lines, in order.
    pub lines: Vec<ChangeLine>,
    /// The old side's last line has no newline.
    pub old_no_newline: bool,
    /// The new side's last line has no newline.
    pub new_no_newline: bool,
}

/// One line of a hunk (#2098), without its line ending.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeLine {
    /// Context, added or removed.
    pub kind: ChangeLineKind,
    /// The old line number; `None` for an added line.
    pub old: Option<u32>,
    /// The new line number; `None` for a removed line.
    pub new: Option<u32>,
    /// The text.
    pub text: String,
}

/// Which side a [`ChangeLine`] belongs to (#2098).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeLineKind {
    /// In both versions.
    Context,
    /// Only in the new version.
    Added,
    /// Only in the old version.
    Removed,
}

/// One open GitHub issue (#2061 M4c1).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueRow {
    /// Its number in the repository.
    pub number: u64,
    /// Its title.
    pub title: String,
    /// Its label names.
    pub labels: Vec<String>,
    /// When it was last updated, as GitHub writes it (RFC 3339).
    pub updated_at: String,
    /// Who opened it; empty when unknown.
    pub author: String,
    /// Its whole body as plain text, for the default prompt's `{issue_body}` (#2198); empty when
    /// there is none. An older daemon omits it, and the schema hash then refuses the link.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub body: String,
}

/// The body is user text: it stays out of every log line and panic message (038 FR-025).
impl fmt::Debug for IssueRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IssueRow")
            .field("number", &self.number)
            .field("title", &self.title)
            .field("labels", &self.labels)
            .field("updated_at", &self.updated_at)
            .field("author", &"<redacted>")
            .field("body", &"<redacted>")
            .finish()
    }
}

/// The state of a worktree's pull request (#2061 M4c1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PullRequestState {
    /// Open and ready for review.
    Open,
    /// Open, marked as a draft.
    Draft,
    /// Merged.
    Merged,
    /// Closed without merging.
    Closed,
}

/// The combined result of a pull request's checks (#2061 M4c1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChecksState {
    /// No checks, or the pull request is merged or closed.
    None,
    /// No check failed, at least one is queued or running.
    Pending,
    /// Every check passed.
    Passing,
    /// At least one check failed.
    Failing,
}

/// GitHub's review decision on a pull request (#2061 M4c1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReviewDecision {
    /// No decision.
    None,
    /// Approved.
    Approved,
    /// Changes were requested.
    ChangesRequested,
    /// A review is required and has not been given.
    ReviewRequired,
}

/// The pull request a worktree's branch is shown with (#2061 M4c1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestRow {
    /// Its number.
    pub number: u64,
    /// Its title.
    pub title: String,
    /// Its address on GitHub.
    pub url: String,
    /// Open, draft, merged or closed.
    pub state: PullRequestState,
    /// Its checks.
    pub checks: ChecksState,
    /// Its review decision.
    pub review: ReviewDecision,
    /// GitHub reports a merge conflict.
    pub conflict: bool,
}

/// The issue a worktree's directory names (#2061 M4c1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueState {
    /// Its number.
    pub number: u64,
    /// Still open.
    pub open: bool,
}

/// One open Jira ticket (#2061 M4c3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketRow {
    /// Its key, `<PROJECT>-<number>`.
    pub key: String,
    /// The number in its key.
    pub number: u64,
    /// Its summary.
    pub title: String,
    /// Its labels.
    pub labels: Vec<String>,
    /// When it was last updated, as Jira writes it.
    pub updated_at: String,
    /// Who reported it.
    pub author: String,
    /// Its issue type's name (`Bug`, `Story`, ...), when Jira named one.
    pub type_name: Option<String>,
}

/// One worktree's review status (#2061 M4c1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeReview {
    /// The worktree's directory name.
    pub dir_name: String,
    /// Its branch.
    pub branch: String,
    /// The pull request its branch is shown with; `None` for none.
    pub pull_request: Option<PullRequestRow>,
    /// The issue its directory names, when it names one and it could be read.
    pub issue: Option<IssueState>,
}

/// Why a [`ClientMsg::ReadStructuredEvents`] was refused (#1732 R9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StructuredReadRefusal {
    /// No such session in that project.
    NotFound,
    /// The session is a terminal session: it has no events.
    TerminalSession,
}

/// The category of a failed mutating request (contracts/messages.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorKind {
    /// The target does not exist.
    NotFound,
    /// The target already exists.
    AlreadyExists,
    /// The request was malformed.
    InvalidInput,
    /// The target is busy (e.g. a live session blocks a delete).
    Busy,
    /// A git invocation failed; `detail` carries git's stderr **verbatim** (FR-034).
    GitFailed,
    /// A filesystem operation failed.
    IoFailed,
    /// The operation was refused by policy.
    Refused,
    /// An unexpected internal error.
    Internal,
    /// The operation ends work in progress and needs the user's confirmation first; the message
    /// says what would end (#943 FR-021).
    NeedsConfirmation,
    /// The URL is not a GitHub repository URL (#2081, FR-002).
    InvalidUrl,
    /// The daemon has no clone root configured, so it cannot clone by URL (#2081).
    NoCloneRoot,
    /// The project's clone is not ready yet, or failed (#2081, FR-006).
    NotReady,
}

/// Where the daemon writes its log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogSink {
    /// Standard error.
    Stderr,
    /// systemd journal.
    Journald,
    /// A rotating file.
    File,
}

/// The daemon's configuration file as it is in force (#1524, data-model *ConfigStatus*): never a
/// secret's content, only its path and whether it is readable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigStatus {
    /// The file the daemon loaded.
    pub path: PathBuf,
    /// The file's `schema`.
    pub schema: u32,
    /// `daemon.kind`.
    pub kind: String,
    /// SHA-256 (hex) of the configuration and every secret it names, as last applied. The
    /// application compares it with the hash of what it delivered.
    pub applied_hash: String,
    /// Every resolved value, as `micold-daemon config check` prints it.
    pub resolved: String,
    /// A restart-only key changed since this process started.
    pub restart_needed: bool,
    /// The restart-only keys that changed, as `daemon.log`.
    pub changed_restart_keys: Vec<String>,
    /// Why the last change was not applied (the previous configuration is still in force).
    pub last_error: Option<String>,
    /// How this start's start script went (#1533); `None` when the file has no `[startup]` table.
    pub startup: Option<StartupReport>,
    /// What each GitHub token reaches (#1535, contract §5).
    #[serde(default)]
    pub tokens: Vec<TokenReach>,
    /// Every configured `[[ai.cli]]` `token_file` whose recorded `expires_at` falls within
    /// `crate::platform::daemon_config::ai_cli::TOKEN_FILE_EXPIRY_WARNING_WINDOW` of now (#1532,
    /// T065a) — a sign-in that will go stale without the CLI's own refresh.
    #[serde(default)]
    pub ai_cli_tokens: Vec<AiCliTokenExpiry>,
    /// Every configured `[[ai.cli]]` `sign_in_file` whose access-token expiry (`expiresAt`) could
    /// be read, soonest or not (#1532, T100, FR-040): the diagnostic shows each delivered sign-in's
    /// expiry, so a sign-in that was relayed stale is visible.
    #[serde(default)]
    pub ai_cli_sign_ins: Vec<AiCliTokenExpiry>,
}

/// One configured `[[ai.cli]]` entry whose `token_file` is about to expire (#1532, T065a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiCliTokenExpiry {
    /// The CLI's id, as `daemon_config::CliId`'s TOML spelling (e.g. `"claude_code"`).
    pub cli: String,
    /// Unix seconds when the token expires, read from `token_file`'s `expires_at=` line.
    pub expires_at_secs: u64,
}

/// How a run of the start script ended (#1533).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StartupOutcome {
    /// It ran and exited 0.
    Ok,
    /// `run = "once_per_container"` and nothing it reads changed since the last success.
    Skipped,
    /// It failed and `on_failure = "warn"`: the daemon serves.
    Warned,
    /// It failed and `on_failure = "refuse"`.
    Failed,
}

/// Why a run of the start script counts as a failure (#1533).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StartupReason {
    /// The script ended with this non-zero status.
    Exit(i32),
    /// A signal ended it.
    Signal(i32),
    /// `timeout_secs` ran out.
    Timeout,
    /// The shell could not be started.
    Spawn(String),
    /// `script_file` or `env_file` could not be read.
    FileMissing(String),
}

/// The start script's result as the daemon wrote it to `startup-result.json` and the application
/// shows it (#1533, data-model *Startup result*).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupReport {
    pub outcome: StartupOutcome,
    /// `None` for `Ok` and `Skipped`.
    pub reason: Option<StartupReason>,
    /// The end of the script's output: at most 200 lines of at most 4096 bytes, lossy UTF-8, no NUL.
    pub tail: Vec<String>,
    /// Unix seconds when the run ended; the application rejects a report older than its spawn.
    pub finished_at_secs: u64,
}

/// The repositories one configured GitHub token reaches: names only, never the token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenReach {
    /// The token's name in the file.
    pub name: String,
    /// `owner/repo` or `owner/*` patterns; empty = every repository the token reaches.
    pub repos: Vec<String>,
}

/// A single log entry surfaced to the diagnostics UI. MUST NOT contain terminal content or user
/// input (FR-047) — it references sessions by identity and state only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    /// Wall-clock seconds since the Unix epoch.
    pub timestamp_secs: u64,
    /// Level (`ERROR`, `WARN`, …).
    pub level: String,
    /// The `tracing` target.
    pub target: String,
    /// The (redacted) message.
    pub message: String,
}

/// How a process exited (a serializable stand-in for `std::process::ExitStatus`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExitStatus {
    /// The exit code, if it exited normally.
    pub code: Option<i32>,
    /// The terminating signal, if it was killed by one (Unix).
    pub signal: Option<i32>,
}

#[cfg(test)]
mod attention_wire_tests {
    //! Feature 039, contract W1 (versions 21 and 23): the view report, the attention sequence, the
    //! claim and the grant travel.

    use super::*;

    fn session() -> SessionId {
        SessionId::from_uuid(uuid::Uuid::from_u128(0x039))
    }

    fn through_json<T: Serialize + serde::de::DeserializeOwned>(value: &T) -> T {
        let json = serde_json::to_string(value).expect("the message encodes");
        serde_json::from_str(&json).expect("the message decodes")
    }

    #[test]
    fn a_view_report_encodes_and_decodes() {
        for report in [
            ClientMsg::WindowView {
                focused: true,
                in_view: Some(session()),
            },
            ClientMsg::WindowView {
                focused: true,
                in_view: None,
            },
            ClientMsg::WindowView {
                focused: false,
                in_view: None,
            },
        ] {
            assert_eq!(
                through_json(&report),
                report,
                "a view report is read as it was written"
            );
        }
    }

    #[test]
    fn a_claim_and_its_grant_encode_and_decode() {
        // U13. A sequence no default produces, so a field that never encoded cannot read back as it.
        const SEQ: u64 = 5;
        let claim = ClientMsg::AttentionClaim {
            session: session(),
            seq: SEQ,
        };
        let grant = DaemonMsg::AttentionGranted {
            session: session(),
            seq: SEQ,
            kind: NotificationKind::LongTaskFinished,
        };
        assert_eq!(
            through_json(&claim),
            claim,
            "a claim is read as it was written"
        );
        assert_eq!(
            through_json(&grant),
            grant,
            "a grant is read as it was written"
        );
    }

    #[test]
    fn a_reveal_and_its_forward_encode_and_decode() {
        // U15 (W3). A path and a session no default produces.
        let asked = ClientMsg::SessionReveal {
            project: PathBuf::from("/repo"),
            session: session(),
            activation: None,
        };
        let forwarded = DaemonMsg::RevealSession {
            project: PathBuf::from("/repo"),
            session: session(),
            activation: None,
        };
        assert_eq!(
            through_json(&asked),
            asked,
            "a reveal is read as it was written"
        );
        assert_eq!(
            through_json(&forwarded),
            forwarded,
            "a forwarded reveal is read as it was written"
        );
    }

    #[test]
    fn the_activation_token_of_a_reveal_encodes_and_decodes_on_both_messages() {
        // U16 (W3.4, version 26). A token no default produces, with and without one.
        const TOKEN: &str = "wayland-token-7f3a";
        for activation in [Some(TOKEN.to_string()), None] {
            let asked = ClientMsg::SessionReveal {
                project: PathBuf::from("/repo"),
                session: session(),
                activation: activation.clone(),
            };
            let forwarded = DaemonMsg::RevealSession {
                project: PathBuf::from("/repo"),
                session: session(),
                activation,
            };
            assert_eq!(through_json(&asked), asked, "a reveal keeps its token");
            assert_eq!(
                through_json(&forwarded),
                forwarded,
                "a forwarded reveal keeps its token"
            );
        }
    }

    #[test]
    fn a_session_summary_carries_its_attention_sequence() {
        // A count no default produces, so a field that never encoded cannot read back as it.
        const COUNTED: u64 = 7;
        let summary = SessionSummary {
            daemon: Default::default(),
            id: session(),
            worktree_dir: None,
            title: SessionLabel::Pending,
            lifecycle: WireLifecycle::Running,
            activity: ActivitySignal::AwaitingInput,
            provider: AiCli::ClaudeCode,
            kind: Default::default(),
            permission_mode: Default::default(),
            model: Default::default(),
            effort: Default::default(),
            auto_unavailable: false,
            env_received: Vec::new(),
            binding_notice: None,
            lost_to_oom: false,
            context_tokens: None,
            last_activity_at: None,
            compactions: 0,
            reported_model: None,
            input_serial: 0,
            live_shells: Vec::new(),
            attention_seq: COUNTED,
            unread: false,
            origin: None,
            agents: Vec::new(),
            main: false,
            paused_on_user: false,
            hook_activity: None,
            interrupted_at: None,
            state_since: None,
        };

        assert_eq!(
            through_json(&summary).attention_seq,
            COUNTED,
            "the count of attention events reaches the window"
        );
    }

    #[test]
    fn a_session_summary_carries_unread() {
        let summary = SessionSummary {
            daemon: Default::default(),
            id: session(),
            worktree_dir: None,
            title: SessionLabel::Pending,
            lifecycle: WireLifecycle::Running,
            activity: ActivitySignal::AwaitingInput,
            provider: AiCli::ClaudeCode,
            kind: Default::default(),
            permission_mode: Default::default(),
            model: Default::default(),
            effort: Default::default(),
            auto_unavailable: false,
            env_received: Vec::new(),
            binding_notice: None,
            lost_to_oom: false,
            context_tokens: None,
            last_activity_at: None,
            compactions: 0,
            reported_model: None,
            input_serial: 0,
            live_shells: Vec::new(),
            attention_seq: 1,
            // `true` is the value no default produces, so a field that never encoded cannot read
            // back as it.
            unread: true,
            origin: None,
            agents: Vec::new(),
            main: false,
            paused_on_user: false,
            hook_activity: None,
            interrupted_at: None,
            state_since: None,
        };

        assert!(
            through_json(&summary).unread,
            "unread state reaches the window"
        );
    }
}

#[cfg(test)]
mod desktop_notifications_wire_tests {
    //! Feature 039, contract W4: the **Desktop notifications** setting travels both ways.

    use super::*;

    fn through_json<T: Serialize + serde::de::DeserializeOwned>(value: &T) -> T {
        let json = serde_json::to_string(value).expect("the message encodes");
        serde_json::from_str(&json).expect("the message decodes")
    }

    fn settings(desktop_notifications: bool) -> DaemonSettings {
        DaemonSettings {
            jira_enabled: false,
            jira_connections: Default::default(),
            github_issues_enabled: true,
            jira_base_urls: Default::default(),
            plan_usage_enabled: true,
            plan_usage_warn_percent: 80,
            scrollback_lines: 10_000,
            env_include_enabled: true,
            env_include_script_path: String::new(),
            env_include_timeout_secs: 10,
            default_ai_cli: AiCli::ClaudeCode,
            default_prompt_template: String::new(),
            pi_activity_component: true,
            save_terminal_history: true,
            tool_server_enabled: true,
            cross_session_access: CrossSessionAccess::Auto,
            pr_status_enabled: false,
            worktree_guard_enabled: true,
            desktop_notifications,
            notification_kinds: NotificationKinds::default(),
            long_task_threshold_secs: 60,
            diff_layout: Default::default(),
        }
    }

    /// U17: the service's settings carry the switch, on and off.
    #[test]
    fn the_service_settings_carry_desktop_notifications() {
        for on in [true, false] {
            let pushed = DaemonMsg::SettingsChanged {
                settings: settings(on),
            };
            match through_json(&pushed) {
                DaemonMsg::SettingsChanged { settings } => assert_eq!(
                    settings.desktop_notifications, on,
                    "the switch reaches the window as the service holds it"
                ),
                other => panic!("expected SettingsChanged, got {other:?}"),
            }
        }
    }

    /// U17: `SettingsSet` carries the choice, and `None` for "leave it".
    #[test]
    fn a_settings_change_carries_desktop_notifications_or_leaves_it() {
        for chosen in [Some(false), Some(true), None] {
            let asked = ClientMsg::SettingsSet {
                plan_usage_enabled: None,
                plan_usage_warn_percent: None,
                req: 1,
                scrollback_lines: None,
                env_include_enabled: None,
                env_include_script_path: None,
                env_include_timeout_secs: None,
                default_ai_cli: None,
                default_prompt_template: None,
                pi_activity_component: None,
                save_terminal_history: None,
                tool_server_enabled: None,
                cross_session_access: None,
                pr_status_enabled: None,
                worktree_guard_enabled: None,
                jira_enabled: None,
                jira_connection: None,
                github_issues_enabled: None,
                jira_base_url: None,
                desktop_notifications: chosen,
                notification_kinds: None,
                long_task_threshold_secs: None,
                diff_layout: None,
            };
            match through_json(&asked) {
                ClientMsg::SettingsSet {
                    desktop_notifications,
                    ..
                } => assert_eq!(
                    desktop_notifications, chosen,
                    "the service reads the choice as the window sent it"
                ),
                other => panic!("expected SettingsSet, got {other:?}"),
            }
        }
    }
}

#[cfg(test)]
mod setup_wire_tests {
    //! Feature 1289, contracts C1–C2 (version 70): the setup messages travel as written (A15).

    use super::*;
    use crate::platform::protocol::version::PROTOCOL_VERSION;
    use crate::workspaces::setup::{
        Failure, RunId, SetupCommand, SetupRun, SetupRunSummary, SetupState,
    };

    fn through_json<T: Serialize + serde::de::DeserializeOwned>(value: &T) -> T {
        let json = serde_json::to_string(value).expect("the message encodes");
        serde_json::from_str(&json).expect("the message decodes")
    }

    fn command() -> SetupCommand {
        SetupCommand::parse("mise trust && mise install").expect("a command")
    }

    fn worktree() -> SessionLocation {
        SessionLocation::Worktree("feat-x".into())
    }

    #[test]
    fn the_client_setup_messages_encode_and_decode() {
        for msg in [
            ClientMsg::ProjectSetupSet {
                req: 3,
                project: PathBuf::from("/repo"),
                command: Some(command()),
            },
            ClientMsg::ProjectSetupSet {
                req: 4,
                project: PathBuf::from("/repo"),
                command: None,
            },
            ClientMsg::SetupRun {
                req: 5,
                project: PathBuf::from("/repo"),
                location: worktree(),
            },
            ClientMsg::SetupStop {
                req: 6,
                project: PathBuf::from("/repo"),
                location: SessionLocation::Default,
            },
            ClientMsg::SetupOutputWatch {
                project: PathBuf::from("/repo"),
                location: worktree(),
                from_line: 17,
            },
            ClientMsg::SetupOutputUnwatch {
                project: PathBuf::from("/repo"),
                location: SessionLocation::Default,
            },
        ] {
            assert_eq!(
                through_json(&msg),
                msg,
                "a setup request is read as written"
            );
        }
    }

    #[test]
    fn the_daemon_setup_messages_encode_and_decode() {
        let failed = SetupRun::start(RunId(9), command(), 100)
            .finish(SetupState::Failed(Failure::Exit(3)), 107)
            .expect("a running run ends");
        for msg in [
            DaemonMsg::SetupChanged {
                project: PathBuf::from("/repo"),
                location: worktree(),
                run: None,
            },
            DaemonMsg::SetupChanged {
                project: PathBuf::from("/repo"),
                location: SessionLocation::Default,
                run: Some(SetupRunSummary {
                    run: failed,
                    output_lines: 12,
                }),
            },
            DaemonMsg::SetupOutput {
                project: PathBuf::from("/repo"),
                location: worktree(),
                run: RunId(9),
                first_line: 4,
                lines: vec!["hi".into(), "Exited with status 3.".into()],
                dropped: 4,
            },
        ] {
            assert_eq!(through_json(&msg), msg, "a setup push is read as written");
        }
    }

    #[test]
    fn the_setup_messages_bump_the_protocol_to_70() {
        // #1475 took 71 after it.
        const { assert!(PROTOCOL_VERSION >= 70) };
    }
}

#[cfg(test)]
mod terminal_log_wire_tests {
    //! #2061 T004: the terminal output log messages travel as written (version 85).

    use super::*;

    fn session() -> SessionId {
        SessionId::from_uuid(uuid::Uuid::from_u128(0x2061))
    }

    fn through_json<T: Serialize + serde::de::DeserializeOwned>(value: &T) -> T {
        let json = serde_json::to_string(value).expect("the message encodes");
        serde_json::from_str(&json).expect("the message decodes")
    }

    #[test]
    fn the_client_log_messages_encode_and_decode() {
        for msg in [
            ClientMsg::TerminalLogOpen {
                session: session(),
                process: SessionProcess::Primary,
                from: None,
            },
            ClientMsg::TerminalLogOpen {
                session: session(),
                process: SessionProcess::Shell(ShellInstanceId(2)),
                from: Some(TerminalLogCursor {
                    epoch: 3,
                    pos: 1200,
                }),
            },
            ClientMsg::TerminalLogClose { session: session() },
        ] {
            assert_eq!(through_json(&msg), msg);
        }
    }

    #[test]
    fn the_daemon_log_messages_encode_and_decode() {
        for msg in [
            DaemonMsg::TerminalLogOpened {
                session: session(),
                epoch: 3,
                start: 0,
                pos: 1200,
            },
            DaemonMsg::TerminalLogBytes {
                session: session(),
                epoch: 3,
                pos: 1200,
                bytes: b"hello\r\n".to_vec(),
            },
            DaemonMsg::TerminalLogGap {
                session: session(),
                epoch: 3,
                from: 1200,
                to: 5000,
            },
            DaemonMsg::TerminalLogReset {
                session: session(),
                epoch: 4,
                pos: 0,
            },
            DaemonMsg::TerminalLogEnded {
                session: session(),
                epoch: 4,
                pos: 9,
                exit_status: Some(0),
            },
        ] {
            assert_eq!(through_json(&msg), msg);
        }
    }
}

#[cfg(test)]
mod clone_state_tests {
    use super::*;

    #[test]
    fn a_clone_state_survives_both_wires_and_carries_no_free_text() {
        for state in [
            CloneStateWire::Cloning { repo: "o/r".into() },
            CloneStateWire::Failed {
                repo: "o/r".into(),
                reason: CloneReasonWire::NotFoundOrNoAccess,
            },
        ] {
            let bytes = postcard::to_stdvec(&state).unwrap();
            assert_eq!(
                postcard::from_bytes::<CloneStateWire>(&bytes).unwrap(),
                state
            );
            let json = serde_json::to_string(&state).unwrap();
            assert_eq!(
                serde_json::from_str::<CloneStateWire>(&json).unwrap(),
                state
            );
            assert_eq!(state.repo(), "o/r");
        }
        for (reason, text) in [
            (
                CloneReasonWire::NotFoundOrNoAccess,
                "not_found_or_no_access",
            ),
            (CloneReasonWire::Unreachable, "unreachable"),
            (CloneReasonWire::DiskFull, "disk_full"),
            (CloneReasonWire::Interrupted, "interrupted"),
            (CloneReasonWire::Other, "other"),
        ] {
            assert_eq!(serde_json::to_value(reason).unwrap(), text);
        }
    }
}

#[cfg(test)]
mod confirmation_retained_tests {
    use super::*;

    fn prompt(retained: bool) -> DaemonMsg {
        DaemonMsg::ConfirmationRequested {
            id: 7,
            project: PathBuf::from("/a"),
            caller: SessionId::from_uuid(uuid::Uuid::from_u128(0x2349)),
            caller_label: "planner".into(),
            operation: ConfirmOperation::StopSession,
            target_label: "reviewer".into(),
            expires_in_ms: 600_000,
            loss: None,
            self_targeted: false,
            retained,
            target_daemon: None,
            issue: None,
        }
    }

    /// #2349 US3: a retained prompt keeps its flag on the wire.
    #[test]
    fn a_retained_prompt_round_trips() {
        let msg = prompt(true);
        let json = serde_json::to_string(&msg).unwrap();
        assert_eq!(serde_json::from_str::<DaemonMsg>(&json).unwrap(), msg);
    }

    /// #2349 R8: a frame from a daemon that predates the flag reads as not retained.
    #[test]
    fn a_frame_without_the_flag_reads_as_not_retained() {
        let mut value = serde_json::to_value(prompt(true)).unwrap();
        let body = value
            .as_object_mut()
            .and_then(|o| o.values_mut().next())
            .and_then(|v| v.as_object_mut())
            .expect("an externally tagged variant");
        assert!(body.remove("retained").is_some());
        assert_eq!(
            serde_json::from_value::<DaemonMsg>(value).unwrap(),
            prompt(false)
        );
    }
}

#[cfg(test)]
mod coordinator_area_tests {
    //! The state-area link messages (#2460 M1, contracts/link-protocol.md) survive both wires.
    use super::*;

    fn both_wires<T>(value: &T)
    where
        T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        let bytes = postcard::to_stdvec(value).unwrap();
        assert_eq!(&postcard::from_bytes::<T>(&bytes).unwrap(), value);
        let json = serde_json::to_string(value).unwrap();
        assert_eq!(&serde_json::from_str::<T>(&json).unwrap(), value);
    }

    #[test]
    fn the_three_requests_survive_both_wires() {
        for msg in [
            ClientMsg::CoordinatorSessionStart {
                req: 7,
                coordinator: "c1".into(),
                name: "Release".into(),
                provider: crate::sessions::session::AiCli::ClaudeCode,
                first_prompt: "You are the coordinator Release.".into(),
                require_existing_area: true,
                model: crate::sessions::structured::model::ModelChoice::Named(
                    crate::sessions::structured::model::ModelName::parse("opus").unwrap(),
                ),
                effort: crate::sessions::structured::effort::EffortChoice::Level(
                    crate::sessions::structured::effort::EffortLevel::parse("high").unwrap(),
                ),
            },
            ClientMsg::CoordinatorLedgerWrite {
                req: 8,
                coordinator: "c1".into(),
                content: "# Ledger\n".into(),
            },
            ClientMsg::CoordinatorAreaRemove {
                req: 9,
                coordinator: "c1".into(),
            },
        ] {
            both_wires(&msg);
        }
    }

    #[test]
    fn the_workspace_provision_messages_survive_both_wires() {
        both_wires(&ClientMsg::WorkspaceProvision {
            req: 3,
            unit: "u1".into(),
            name: "Task".into(),
            provider: crate::sessions::session::AiCli::ClaudeCode,
            first_prompt: "go".into(),
            worktrees: vec![("api".into(), "/w/api".into())],
            harness: "api".into(),
            access: None,
            model: Default::default(),
            effort: Default::default(),
        });
        let access = crate::coordination::work_order::WorkspaceAccess {
            task_id: crate::coordination::work_order::TaskId::for_location("d:/w"),
            git_identity: None,
            grants: vec![
                crate::coordination::work_order::RepositoryGrant {
                    repository: "github.com/octo/api".into(),
                    token: Some(crate::coordination::work_order::HandedToken::new(
                        "api",
                        crate::access::scoped_credential::SecretToken::new("ghp_wire"),
                    )),
                },
                crate::coordination::work_order::RepositoryGrant {
                    repository: "gitlab.com/octo/web".into(),
                    token: None,
                },
            ],
        };
        let hold = ClientMsg::WorkspaceHold {
            req: 4,
            unit: "u1".into(),
            session: crate::sessions::session::SessionId::new(),
            worktrees: vec![("api".into(), "/w/api".into())],
            harness: "api".into(),
            access: access.clone(),
        };
        both_wires(&hold);
        assert!(!format!("{hold:?}").contains("ghp_wire"), "{hold:?}");
        both_wires(&ClientMsg::WorkspaceProvision {
            req: 5,
            unit: "u1".into(),
            name: "Task".into(),
            provider: crate::sessions::session::AiCli::ClaudeCode,
            first_prompt: "go".into(),
            worktrees: vec![("api".into(), "/w/api".into())],
            harness: "api".into(),
            access: Some(access),
            model: crate::sessions::structured::model::ModelChoice::Named(
                crate::sessions::structured::model::ModelName::parse("haiku").unwrap(),
            ),
            effort: crate::sessions::structured::effort::EffortChoice::Level(
                crate::sessions::structured::effort::EffortLevel::parse("low").unwrap(),
            ),
        });
        both_wires(&OperationResult::WorkspaceProvisioned {
            session: crate::sessions::session::SessionId::new(),
            plan: crate::workspaces::multi_repository::WorkspacePlan {
                harness: Some("api".into()),
                deny: vec!["Read(./web/secrets/**)".into()],
                skills: vec![("s".into(), "api".into())],
                warnings: vec![crate::workspaces::multi_repository::Warning::Ignored {
                    repository: "web".into(),
                    item: "hooks".into(),
                }],
            },
        });
    }

    #[test]
    fn the_messages_of_a_held_worker_survive_both_wires_and_carry_no_setting() {
        both_wires(&ClientMsg::WorkerResume { req: 4, go: true });
        both_wires(&ClientMsg::WorkerHold { req: 5 });
        for answer in [HoldAnswer::Held, HoldAnswer::Busy] {
            both_wires(&OperationResult::WorkerHold(answer));
        }
        let hold = serde_json::to_value(ClientMsg::WorkerHold { req: 5 }).unwrap();
        assert_eq!(hold, serde_json::json!({"WorkerHold": {"req": 5}}));
    }

    #[test]
    fn the_unsaved_work_messages_survive_both_wires() {
        use crate::workspaces::unsaved::{
            FileState, RepositoryUnsaved, UnsavedFile, UnsavedWork, Why,
        };
        both_wires(&ClientMsg::CheckUnsavedWork {
            req: 4,
            repositories: vec![("api".into(), "/data/api".into())],
            saved: vec!["a".repeat(40)],
        });
        for work in [
            UnsavedWork::unknown(Why::TimedOut),
            UnsavedWork::read(vec![RepositoryUnsaved::bounded(
                "api",
                vec![UnsavedFile {
                    path: "a.rs".into(),
                    state: FileState::Changed,
                }],
                vec![LossCommit {
                    short_hash: "abc1234".into(),
                    subject: "fix".into(),
                }],
                1,
                vec!["WIP on main".into()],
            )]),
        ] {
            both_wires(&OperationResult::UnsavedWork(work));
        }
    }

    #[test]
    fn the_session_started_answer_survives_both_wires() {
        both_wires(&OperationResult::CoordinatorSessionStarted {
            session: crate::sessions::session::SessionId::new(),
            area_created: true,
        });
    }

    #[test]
    fn a_project_snapshot_carries_its_area_tag() {
        let tag = crate::workspaces::project::CoordinatorAreaTag {
            coordinator: "c1".into(),
            name: "Release".into(),
        };
        both_wires(&tag);
        let json = serde_json::to_value(&tag).unwrap();
        assert_eq!(json["coordinator"], "c1");
        assert_eq!(json["name"], "Release");
    }
}

#[cfg(test)]
mod daemon_facts_wire_tests {
    //! #2452: the facts frame travels as a link-control message.

    use super::*;
    use crate::fleet::facts::{DaemonFacts, MemoryFigures};

    #[test]
    fn a_facts_frame_encodes_and_decodes() {
        let msg = ClientMsg::DaemonFacts {
            facts: DaemonFacts {
                memory: Some(MemoryFigures {
                    limit_mib: 6144,
                    available_mib: 4000,
                }),
                live_workers: 2,
                live_coordinators: 1,
                worker_cap: Some(3),
                memory_floor_mib: Some(1536),
                load_limit: 4.0,
                load1: Some(0.5),
                cores: 4,
                git_author: false,
                measured: Default::default(),
            },
        };
        let json = serde_json::to_string(&msg).unwrap();
        assert!(
            json.contains("DaemonFacts") || json.contains("daemon_facts"),
            "{json}"
        );
        assert_eq!(serde_json::from_str::<ClientMsg>(&json).unwrap(), msg);
    }
}

#[cfg(test)]
mod coordinator_area_bundle_tests {
    //! #2460 M4 (contracts/link-protocol.md, *Milestone 4*): the area backup frame, a JSON control
    //! frame on the link, in its bytes form and its over-cap form.
    use super::*;

    #[test]
    fn a_bundle_frame_carries_its_bytes_as_base64() {
        let msg = ClientMsg::CoordinatorAreaBundle {
            coordinator: "c1".into(),
            head: "0123456789abcdef0123456789abcdef01234567".into(),
            size: 4,
            offset: 0,
            bundle: Some(vec![1, 2, 3, 4]),
        };
        let json = serde_json::to_value(&msg).unwrap();
        assert_eq!(
            json["CoordinatorAreaBundle"]["bundle"], "AQIDBA==",
            "{json}"
        );
        assert_eq!(serde_json::from_value::<ClientMsg>(json).unwrap(), msg);
    }

    #[test]
    fn an_over_cap_notice_has_no_bundle_field_and_reads_back_as_none() {
        let msg = ClientMsg::CoordinatorAreaBundle {
            coordinator: "c1".into(),
            head: "0123456789abcdef0123456789abcdef01234567".into(),
            size: 5 * 1024 * 1024,
            offset: 0,
            bundle: None,
        };
        let json = serde_json::to_value(&msg).unwrap();
        let fields = json["CoordinatorAreaBundle"].as_object().unwrap();
        assert!(!fields.contains_key("bundle"), "{json}");
        assert_eq!(fields["size"], 5 * 1024 * 1024);
        assert_eq!(serde_json::from_value::<ClientMsg>(json).unwrap(), msg);
    }

    #[test]
    fn a_later_part_carries_its_offset_and_a_frame_without_one_starts_at_zero() {
        let msg = ClientMsg::CoordinatorAreaBundle {
            coordinator: "c1".into(),
            head: "0123456789abcdef0123456789abcdef01234567".into(),
            size: 6,
            offset: 4,
            bundle: Some(vec![5, 6]),
        };
        let json = serde_json::to_value(&msg).unwrap();
        assert_eq!(json["CoordinatorAreaBundle"]["offset"], 4, "{json}");
        assert_eq!(serde_json::from_value::<ClientMsg>(json).unwrap(), msg);
        let old = serde_json::json!({"CoordinatorAreaBundle": {"coordinator": "c1", "head": "h", "size": 1, "bundle": "AQ=="}});
        assert!(matches!(
            serde_json::from_value::<ClientMsg>(old).unwrap(),
            ClientMsg::CoordinatorAreaBundle { offset: 0, .. }
        ));
    }
}

#[cfg(test)]
mod coordinator_area_restore_tests {
    //! #2460 M5 (contracts/link-protocol.md, *Milestone 5*): the restore request, sent in parts on
    //! the orchestrator's conversation, and its answer.
    use super::*;

    fn part(offset: u64, bytes: Vec<u8>) -> ClientMsg {
        ClientMsg::CoordinatorAreaRestore {
            req: 4,
            coordinator: "c1".into(),
            name: "Release".into(),
            head: "0123456789abcdef0123456789abcdef01234567".into(),
            size: 6,
            offset,
            bundle: bytes,
        }
    }

    #[test]
    fn a_restore_part_survives_both_wires_with_its_bytes_as_base64_in_json() {
        let first = part(0, vec![1, 2, 3, 4]);
        let bytes = postcard::to_stdvec(&first).unwrap();
        assert_eq!(postcard::from_bytes::<ClientMsg>(&bytes).unwrap(), first);
        let json = serde_json::to_value(&first).unwrap();
        assert_eq!(
            json["CoordinatorAreaRestore"]["bundle"], "AQIDBA==",
            "{json}"
        );
        assert_eq!(serde_json::from_value::<ClientMsg>(json).unwrap(), first);
        let later = part(4, vec![5, 6]);
        let json = serde_json::to_value(&later).unwrap();
        assert_eq!(json["CoordinatorAreaRestore"]["offset"], 4, "{json}");
        assert_eq!(serde_json::from_value::<ClientMsg>(json).unwrap(), later);
    }

    #[test]
    fn the_restored_answer_survives_both_wires() {
        let answer = OperationResult::CoordinatorAreaRestored {
            restored: true,
            head: "0123456789abcdef0123456789abcdef01234567".into(),
        };
        let bytes = postcard::to_stdvec(&answer).unwrap();
        assert_eq!(
            postcard::from_bytes::<OperationResult>(&bytes).unwrap(),
            answer
        );
        let json = serde_json::to_string(&answer).unwrap();
        assert_eq!(
            serde_json::from_str::<OperationResult>(&json).unwrap(),
            answer
        );
    }
}
