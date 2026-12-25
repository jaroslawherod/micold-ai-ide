//! Shared daemon state: the client registry, per-project attachments, and the push projection that
//! keeps every connected client current (data-model §Attachment, FR-011, FR-023, task T022).
//!
//! One `std::sync::Mutex` guards the mutable state; it is **never** held across an `.await` — every
//! method locks, mutates, and (for pushes) hands `DaemonMsg`s to per-client unbounded channels whose
//! writer tasks own the socket sink. That keeps a slow or stuck client from blocking the state lock.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use micold_core::platform::mcp::binding::{
    self as mcp_binding, BindingNotice, ConfigLocations, SkipReason,
};
use micold_core::platform::mcp::policy::CrossSessionAccess;
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{
    ActivitySignal, CatalogSnapshot, ClientIdentity, ClientInstance, DaemonMsg, DaemonSettings,
    EnvIncludeFailure, RefusalReason, SessionProcess, SessionSummary, TerminalRef, TurnPhase,
    WindowView, WireLifecycle, WorktreeSnapshot, WorktreeStatus,
};
use micold_core::sessions::attention::{NotificationKind, NotificationKinds, TurnClock};
use micold_core::sessions::cli_reason::{AttemptDir, Place, SpawnEnv};
use micold_core::sessions::input::{InputOutcome, InputReceiver};
use micold_core::sessions::plan_usage::UsageReading;
use micold_core::sessions::provider::{ActivitySource, ConversationIdentity, ToolServerSupport};
use micold_core::sessions::session::{
    AiCli, PermissionMode, Session, SessionId, SessionKind, SessionLabel, SessionLifecycle,
    SessionLocation, ShellInstanceId, TerminalMode, RESTART_STABLE_AFTER,
};
use micold_core::sessions::structured::effort::{EffortChoice, EffortLevel};
use micold_core::sessions::structured::input::{
    Message, QueueEntryId, QueueRefusal, QueuedMessage, SessionInput, Submit,
};
use micold_core::sessions::structured::model::ModelChoice;
use micold_core::sessions::structured::UserMessageRefusal;
use micold_core::sessions::terminal::{LaunchMode, LaunchSpec};
use micold_core::workspaces::git::GitCli;
use micold_core::workspaces::worktree::{self, Worktree};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::sessions::activity::{turn_change, Activity, ActivityEvent, HookKind};

use crate::platform::catalog::Catalog;
use crate::platform::idle::Presence;
use crate::sessions::attention::Views;
use crate::sessions::framer::Framer;
use crate::sessions::history::{self, Seed};
use crate::sessions::structured::StructuredSession;
use crate::sessions::supervision::{ExitOutcome, SupervisionAction};
use crate::sessions::supervisor::{PtySession, TEARDOWN_WAIT};
use crate::sessions::terminal::TerminalColors;

/// A per-connection client identity (ephemeral; never persisted).
pub type ClientId = u64;

/// What one [`DaemonState::drain_signals`] pass observed on the live sessions.
///
/// Two things, because the supervisor does two different things with them: `changed` decides
/// whether to push a `CatalogChanged`, and `names` is durable state that has to be written — on a
/// blocking thread, which is why it comes back here rather than being written where it was seen
/// (feature 029, research R2).
#[derive(Debug, Default)]
pub struct DrainedSignals {
    /// A session's projected summary changed, so the supervisor tick pushes one `CatalogChanged`.
    pub changed: bool,
    /// The sessions whose stripped OSC-0 title differed from the previous drain, with the new
    /// title. Debounced against `LiveSession::last_title`, so each change appears exactly once
    /// however many ticks pass with the title unchanged.
    ///
    /// The title is the **stripped** one — the leading status glyph the agent puts in front of it
    /// is already gone, and the braille-spinner edge was taken separately as activity evidence.
    /// So this is precisely the text the row displays, which is what keeps the record and the
    /// screen from being able to diverge.
    pub names: Vec<(SessionId, String)>,
    /// The text a session's program asked to put on the clipboard (OSC 52) since the last drain,
    /// the latest per process of the session (#1720). The supervisor tick sends each as a
    /// `ClipboardStore`.
    pub clipboard: Vec<(SessionId, String)>,
}

type IssueLookupFactory =
    Arc<dyn Fn(&Path) -> Option<Arc<dyn micold_core::trackers::github::IssueLookup>> + Send + Sync>;

type GithubSourceFactory = Arc<
    dyn Fn(&Path) -> Option<Arc<dyn crate::trackers::github_reads::GithubSource>> + Send + Sync,
>;

/// One input batch held while its session starts: serial, bytes and the targeted process.
type HeldInput = (u64, Vec<u8>, Option<SessionProcess>);

/// How long a `location` order waits for the `SessionCreate` it comes before (#2126 M6): past it,
/// a location with no session may end its task.
const LOCATION_WAIT: std::time::Duration = std::time::Duration::from_secs(120);

/// The waiting "client" of a session an agent starts with the MCP tools (BUG-2222): no connected
/// client has it, as ids start at 1.
pub const AGENT_CLIENT: ClientId = 0;

/// How long the wait of an agent's start lasts at most: its guard ends it once the start is done,
/// however long a clone or the setup hooks take (review A F5 of BUG-2222); the bound only stops a
/// lost guard from keeping a location forever.
const AGENT_WAIT: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// A task and the environment its session gets (`DaemonState::task_session_env`, #2126 M5b).
/// The third part is the `-c` pairs of the task's worktree create (SSH rewrites, only with a token).
type TaskSessionEnv = (
    micold_core::coordination::work_order::TaskId,
    Vec<(String, String)>,
    Vec<String>,
);

/// At most this many SSH aliases of github.com are held (#1475).
const MAX_SSH_GITHUB_ALIASES: usize = 256;

/// The daemon's shared, mutable runtime state.
pub struct DaemonState {
    inner: Mutex<Inner>,
    next_id: AtomicU64,
    /// Respawns that wait out the unit ladder's backoff (#2286 M9): the crash was counted when it
    /// was seen, so the dead process is left alone until its turn instead of counted again.
    deferred_respawns: Mutex<HashMap<SessionId, DeferredRespawn>>,
    /// Whether a crash waits the unit ladder's backoff before its respawn. Off by default so a
    /// state built in a test respawns on the next tick; the daemon turns it on at startup.
    respawn_backoff: std::sync::atomic::AtomicBool,
    /// How the MCP tools reach the other daemons of a project: set while the orchestrator link is
    /// up and its orchestrator listed `mcp-peer/1` (#1727, FR-009).
    peer_gateway: Mutex<Option<Arc<dyn crate::platform::mcp::peer::PeerGateway>>>,
    /// The commit watcher of each coordinator state area on this daemon, by coordinator id (#2460
    /// FR-019): started when an area is created or found at boot, dropped when it is removed.
    area_watches: Mutex<BTreeMap<String, crate::coordination::state_area::AreaWatch>>,
    /// The areas with a commit not yet backed up to the orchestrator (#2460 M4, FR-022).
    dirty_areas: Arc<crate::coordination::state_area::DirtyAreas>,
    /// The tokens held for the work orders in hand, in memory only (#2126 M5b, FR-009). Its own
    /// field: a git helper's answer never waits on `inner`.
    task_tokens: crate::access::task_tokens::TaskTokens,
    /// The session environment of each worktree a work order started a session in, by working
    /// directory: the task's git environment ([`crate::access::credential_config::task_env`]).
    task_session_env: Mutex<HashMap<PathBuf, TaskSessionEnv>>,
    /// The issue writes whose answer was lost with the orchestrator's link (#2816).
    unanswered_writes: Mutex<HashSet<(SessionId, crate::platform::mcp::confirm::CallKey)>>,
    /// The tokens handed to the sessions here, which nothing kept of them may hold (#2816).
    secrets: Arc<crate::access::secrets::Secrets>,
    /// The git author the last work order for each project root carried (#2248): the sessions
    /// started with no order of their own (MCP `create_session`, a sidebar create) commit as it.
    project_identities:
        Mutex<HashMap<PathBuf, micold_core::workspaces::project_registry::GitIdentity>>,
    /// The `location` orders waiting for their `SessionCreate`, by working directory: the client
    /// that sent each and until when it waits (#2126 M6, review A F2). A location's task is not
    /// ended under a create on its way.
    location_waits: Mutex<HashMap<PathBuf, Vec<(ClientId, Instant)>>>,
    /// The allowlist names of the work order that started the task running in each worktree,
    /// beside [`Self::task_session_env`] (#2175, FR-044): names only.
    task_allowlist:
        Mutex<HashMap<PathBuf, (micold_core::coordination::work_order::TaskId, Vec<String>)>>,
    /// The issue tracker each project's work orders handed this daemon (#2341, FR-010), in memory
    /// and dropped with the task.
    held_trackers: crate::trackers::held_trackers::HeldTrackers,
    /// BUG-2222: per working directory, the location tasks its sessions got from an agent's
    /// location ([`Self::share_location_task`]) rather than from an order of their own. One stays
    /// listed after the location's own order takes the directory over, as the sessions already
    /// there keep its socket. Locked only under [`Self::task_session_env`].
    shared_tasks: Mutex<HashMap<PathBuf, Vec<micold_core::coordination::work_order::TaskId>>>,
    /// The location each shared task in `shared_tasks` came from (BUG-2626), by where it is used;
    /// read only while the location is in `shared_tasks`, so a stale entry is never used. Locked
    /// only under [`Self::task_session_env`].
    task_origins: Mutex<HashMap<PathBuf, PathBuf>>,
    /// The one-time upgrade notice of the explicit session environment, once the data directory
    /// is known (#2175, FR-046).
    env_notice: std::sync::OnceLock<crate::sessions::env_notice::EnvNotice>,
    /// The last memory sample (#2383), for a new client and for `MemoryRequest`.
    memory: crate::platform::memory::MemoryHub,
    /// The last Claude sign-in check and the one in flight (#1952).
    claude_state: Arc<crate::sessions::claude_state::ClaudeStateHub>,
    /// What the resume sweeps of this run share (#2479).
    sweeps: crate::sessions::resume::Sweeps,
    /// The connection count the idle rule reads (feature 028, data-model G1).
    ///
    /// Its own mutex rather than a field on `Inner`, because it is read on a timer by the idle
    /// tick and taken on every connect and disconnect, while `Inner` is the lock a multi-minute
    /// git operation can be holding. Sharing one would make "is anyone connected?" wait on
    /// whatever the session catalogue is doing.
    ///
    /// A mutex rather than the two atomics the retired `Lifecycle` used, because the count and its
    /// armed deadline have to move together — see [`Presence`].
    presence: Mutex<Presence>,
    /// Setup commands and runs (feature 1289, data-model §Daemon), through [`DaemonState::setup`].
    /// Its own mutex, so a run's every output chunk and flush tick never takes `inner` (review
    /// A-F2). Lock order: `setup`, then `inner`; never take `setup` while holding `inner`.
    setup: Mutex<crate::workspaces::setup::SetupRuns>,
    /// Where setup's records, logs and run id counter are written (feature 1289, M4); `None` for
    /// the ephemeral catalog and stores that persist nothing. Written without either lock.
    setup_store: Option<crate::workspaces::setup::SetupStore>,
    /// One setup at a time on an app-owned sandbox (#1439, contract setup-turn S2), through
    /// [`DaemonState::setup_turn`]. Fair: runs take it in the order they asked.
    setup_turn: Arc<tokio::sync::Mutex<()>>,
    /// The diagnostics handle (log location, runtime level reload, recent-errors ring), set once at
    /// startup by `server::run`. Absent for tests and the ephemeral catalog, which don't init logging.
    diagnostics: std::sync::OnceLock<crate::platform::logging::Logging>,
    /// The SSH host aliases of github.com the clients' machines resolved (#1475,
    /// `ClientMsg::SshHostAliases`), lower-cased; empty until a client reports one.
    ssh_github_aliases: Arc<Mutex<std::collections::BTreeSet<String>>>,
    /// The loopback hook receiver (US2, T045/T046), set once at startup by `server::run`. Absent for
    /// tests and when binding fails — activity then degrades to `Unknown` (H1), never to a wrong
    /// signal. When present, `start_session` writes each AI-CLI session a `--settings` file pointing
    /// `claude`'s lifecycle hooks at it.
    hooks: std::sync::OnceLock<crate::sessions::hooks::HookReceiver>,
    /// The configuration file in force and the machinery that reloads it (#1524); absent when the
    /// daemon runs without a file.
    config: std::sync::OnceLock<Arc<crate::platform::config_watch::ConfigRuntime>>,
    /// Whether this daemon's own configuration names a git author (#2816).
    own_author: crate::access::git_identity::OwnAuthor,
    /// Each prepared session's worktree guard, frozen when its settings file is written (feature
    /// 1210, research R7). Its own mutex: the hook receiver reads it on every `PreToolUse`, and it
    /// is never held across anything else.
    guards: Mutex<HashMap<SessionId, crate::sessions::hooks::GuardState>>,
    /// The sessions at a workspace root (#2778 M2): launched with the guard off.
    workspace_sessions: Mutex<std::collections::HashMap<SessionId, Vec<PathBuf>>>,
    /// The tool server (feature 034), set once at startup by `server::run`. Absent for tests that do
    /// not bind one and when binding fails: AI-CLI sessions then start unbound, with the reason
    /// logged (FR-005).
    tool_server: std::sync::OnceLock<crate::platform::mcp::server::ToolServer>,
    /// The credential relay of #2175 (M16), once bound.
    relay: std::sync::OnceLock<Arc<crate::access::mcp_relay::Relay>>,
    /// How long `create_session` waits for a new session to be ready for its first prompt,
    /// counted from the request (feature 034, FR-017). [`FIRST_PROMPT_BOUND`] outside tests.
    first_prompt_bound: Mutex<std::time::Duration>,
    /// How long a `github_issue` call waits for the issue's details (837 FR-011).
    details_bound: Mutex<std::time::Duration>,
    /// How long the default prompt template waits for an issue's title and body (1161 R5).
    prompt_lookup_bound: Mutex<std::time::Duration>,
    /// Where `create_worktree`'s `github_issue` reads the issue (550): `None` outside tests, which
    /// locates the user's `gh` per call.
    issue_lookup: Mutex<Option<IssueLookupFactory>>,
    /// The GitHub API a task's token reads issues from (BUG-2222): `None` outside tests, which is
    /// `MICOLD_GITHUB_API_URL`, else GitHub's, as for the orchestrator's reads.
    github_api: Mutex<Option<String>>,
    /// Where the web's issue list and review status read GitHub (#2061 M4c1): `None` outside
    /// tests, which locates this machine's `gh` per call (decision D7).
    github_source: Mutex<Option<GithubSourceFactory>>,
    /// Where the web's ticket list reads Jira and its token files (#2061 M4c3): `None` outside
    /// tests, which is Jira Cloud and `<data_dir>/jira`.
    jira_reads: Mutex<Option<(Arc<dyn micold_core::trackers::jira::JiraSource>, PathBuf)>>,
    /// Where the stored GitHub token and its opt-in live; `None`: `<data_dir>/github` (#2061 M5d2).
    github_tokens_dir: Mutex<Option<PathBuf>>,
    /// Every session start that has finished, whoever asked for it: each connection loop listens,
    /// so a window already viewing a session builds its stream once the session is live, including
    /// one an agent created (feature 034).
    session_started: tokio::sync::broadcast::Sender<SessionId>,
    /// The shared secret this daemon requires of a client, if it was started with one (feature
    /// 027, research R1).
    ///
    /// Set once at startup from the file `auth.client_token_file` names, which the container runtime
    /// bind-mounts read-only. **Absent for the host-process placement**, whose `0700`-guarded
    /// socket already proves the caller is the user — requiring a token there would break every
    /// existing installation and protect nothing that is not already protected.
    auth_token: std::sync::OnceLock<micold_core::platform::protocol::auth::Token>,
    /// The light/dark scheme a client last reported (`ClientMsg::TerminalColorScheme`), which every
    /// session's terminal answers `OSC 10/11/12` from (`006` FR-003a, BUG-007).
    terminal_colors: TerminalColors,
    /// The saved terminal histories (feature 041, data-model §5), set once at startup by
    /// `server::run`. Absent for tests that give the state none: nothing is then saved or loaded,
    /// and a history is carried in memory only.
    history_store: std::sync::OnceLock<Arc<micold_core::sessions::terminal_history::HistoryStore>>,
    /// How long an interrupt goes unanswered before it is overdue (#941 FR-015):
    /// [`crate::sessions::structured::INTERRUPT_OVERDUE`] unless a test shortened it.
    interrupt_overdue: Mutex<std::time::Duration>,
    /// The app's data directory, where pasted images of sessions without a worktree are kept
    /// (feature 487). Set once at startup; absent for tests that give the state none, which then
    /// remove and sweep only what lies in worktrees.
    pasted_data_dir: std::sync::OnceLock<PathBuf>,
    /// Where `offered.json` lists the AI CLIs a provisioning step installed (feature 806, FR-012).
    ai_clis_dir: std::sync::OnceLock<PathBuf>,
    /// Whether this daemon runs in an app-owned container: its data directory is the container's
    /// state directory (`sandbox::STATE_CONTAINER_DIR`), set once at startup by `server::run`.
    /// Gates the setup turn (#1439, contract setup-turn S1).
    in_sandbox: std::sync::atomic::AtomicBool,
    /// Whether the warning for a missing history directory (a sandbox made before the feature,
    /// R15) has been logged in this service run.
    history_directory_warned: std::sync::atomic::AtomicBool,
    /// The periodic saver's schedules (feature 041, R6). Never held across a write.
    saver: Mutex<history::Saver>,
    /// Serialises changes of the terminal history setting.
    setting_change: Mutex<()>,
    /// The plan-usage answers logged since each session's last accepted reading (feature 490,
    /// FR-016), shared by the status route and structured sessions (feature 944).
    plan_usage_rejections: crate::sessions::plan_usage::Rejections,
    /// Structured sessions' plan-limit readings on their way to [`Self::offer_plan_usage`]
    /// (feature 944, research R4).
    plan_usage_feed: crate::sessions::plan_usage::Feed,
    /// The permission modes structured sessions' CLIs report, on their way to
    /// [`Self::follow_reported_mode`] (#942 FR-016): a reader never takes the state's lock.
    mode_reports: crate::sessions::plan_usage::Feed<(SessionId, PermissionMode, bool)>,
    /// The CLIs' answers to model changes, on their way to [`Self::follow_model_answer`] (#943
    /// FR-016): a reader never takes the state's lock.
    model_answers: crate::sessions::plan_usage::Feed<(SessionId, ModelAnswer)>,
    /// The CLIs' answers to deferred effort changes, on their way to
    /// [`Self::follow_effort_answer`] (#1554 FR-005): a reader never takes the state's lock.
    effort_answers: crate::sessions::plan_usage::Feed<(SessionId, EffortAnswer)>,
    /// The conversations structured sessions' CLIs report in `init` lines that differ from the one
    /// launched, on their way to [`Self::follow_reported_conversation`] (#943 FR-005a,
    /// provisional): a reader never takes the state's lock.
    conversation_reports: crate::sessions::plan_usage::Feed<(SessionId, uuid::Uuid)>,
    /// The models structured sessions' CLIs report (#2811), kept by
    /// [`DaemonState::follow_reported_model`].
    model_reports: crate::sessions::plan_usage::Feed<(SessionId, String)>,
    /// The ends of structured sessions' turns and processes, for their waiting prompt calls (#942
    /// FR-011). Outside `Inner`: a session's stdout reader signals it, and never takes that lock.
    prompt_endings: Arc<crate::sessions::permission::Endings>,
    /// The turns structured sessions' stdout readers ended, and the ends of their output, on
    /// their way to the input driver (#941 research R2): a reader never takes the state's lock.
    input_feed: crate::sessions::plan_usage::Feed<crate::sessions::structured::TurnClosed>,
    /// Held across keeping a reading and telling the windows, so two sources offering at once
    /// push in the order they were kept (feature 944).
    plan_usage_offer: Mutex<()>,
}

struct Inner {
    catalog: Catalog,
    /// Projects added by URL whose clone is not ready (#2081).
    clones: crate::workspaces::project_clone::Clones,
    clients: HashMap<ClientId, ClientHandle>,
    /// At most one attachment per project (data-model P2/T1).
    attachments: HashMap<PathBuf, Attachment>,
    /// The live PTY-backed sessions the daemon is hosting, keyed by id (data-model §Session). Each
    /// carries its own [`InputReceiver`] so the append-only input contract (G2) is enforced per
    /// session, independent of which connection — or how many reconnects — drove it.
    sessions: HashMap<SessionId, LiveSession>,
    /// Shell instances already announced as dead (`012` FR-008, BUG-003). A shell that exits is not
    /// removed from `procs` — its PTY holds the final screen — so nothing else marks the moment it
    /// stopped being live. The supervision tick broadcasts once per instance and records it here;
    /// without the marker a dead shell would re-broadcast on every tick for as long as it is open.
    /// Cleared for an instance when it is closed or restarted, which is what makes a restart
    /// announceable again.
    announced_dead_shells: std::collections::HashSet<(SessionId, ShellInstanceId)>,
    /// The worktrees discovered live from git + the filesystem, per project (FR-018, T053). Git is
    /// the single source of truth for worktrees; this is a cache refreshed at well-defined points
    /// (client attach, and after each worktree mutation) so the catalog snapshot can surface them
    /// **without** running a git subprocess under the state lock. Absent for a project not yet
    /// attached/refreshed — the snapshot then shows no worktrees for it until the first refresh.
    worktrees: HashMap<PathBuf, Vec<Worktree>>,
    /// Why a session's last start attempt failed, when the reason is worth telling the user
    /// (feature 026, FR-010 — today, a CLI that is not installed).
    ///
    /// Runtime-only and per session, like `sessions` itself: it is a fact about this machine right
    /// now, not about the session, and a `PATH` fixed between runs must not leave a stale
    /// complaint behind. Cleared the moment the session starts.
    ///
    /// It lives here rather than on the domain `SessionLifecycle` because that enum's `Failed`
    /// means one specific thing — "auto-restart gave up after repeated quick failures" — and a
    /// start that never got as far as a first process is not that. `010` BUG-017 gave that variant
    /// a `reason` of its own, so the reason this is separate is no longer "there is nowhere to put
    /// the text"; it is that the two failures are different failures. This one spends no restart
    /// budget (`attempts: 0`) and is cleared by a start rather than by a survival.
    start_failures: HashMap<SessionId, String>,
    /// Why the startup resume sweep left a session that was running down (#2479): runtime-only,
    /// cleared when the session starts. Reported as `resume` by the session tools.
    resume_skips: HashMap<SessionId, String>,
    /// Messages per session waiting at its gate to be submitted after a resume (BUG-2216): while
    /// any wait, a later message joins the queue rather than overtake them.
    resume_waiting: HashMap<SessionId, usize>,
    /// The names of the allowlisted variables each running session received (#2175, FR-047):
    /// names only, runtime-only, like `start_failures`.
    env_received: HashMap<SessionId, Vec<String>>,
    /// Why each session's last start left out some or all of its MCP servers (#2630, FR-010):
    /// names and files only, runtime-only like `env_received`. No entry: fully bound.
    binding_notices: HashMap<SessionId, BindingNotice>,
    /// The context a structured session's last turn read, in tokens (#2286 M9): input plus cache
    /// reads and writes of its newest `result`. Shared with the session's event callback.
    context_tokens: Arc<Mutex<HashMap<SessionId, u64>>>,
    /// Compactions the CLI reported per session (#2891), from its `compact_boundary` events.
    compactions: Arc<Mutex<HashMap<SessionId, u32>>>,
    /// The model each session's CLI last reported (#2811).
    reported_models: HashMap<SessionId, String>,
    /// How many `set_permission_mode` requests per session are sent to the CLI and not yet answered
    /// (#2206 R5): a `default` report landing meanwhile is not an Auto fallback. A count, not a
    /// set, so one of two overlapping switches finishing does not open the guard for the other.
    mode_switching: HashMap<SessionId, usize>,
    /// Sessions whose current run was started by resuming a conversation (#1459). Only such a run
    /// that exits is asked whether the conversation is still there before it is restarted: a new
    /// conversation has not necessarily recorded anything yet.
    resumed: std::collections::HashSet<SessionId>,
    /// Each structured session's events (feature 938, R6): the history and the live channel, kept
    /// apart from the process so a restart continues it and an exit keeps it (FR-009); dropped
    /// with the session's record (`remove_live_by_ids`).
    event_streams: HashMap<SessionId, Arc<crate::sessions::structured::EventStream>>,
    /// Each structured session's input: its queue, the queue's hold and its turn counter (#941
    /// research R1). Made by the session's first process start, kept across its processes, and
    /// dropped with its event stream.
    structured_inputs: HashMap<SessionId, SessionInput>,
    /// Where a queue's snapshots go to be saved (#941 research R9): the queue writer's channel,
    /// made with the history store; `None` without one.
    queue_saves: Option<std::sync::mpsc::Sender<QueueSnapshot>>,
    /// The generation the next queue snapshot gets: one counter for every session, so the writer
    /// tells a snapshot older than one it wrote.
    queue_generation: u64,
    /// The [`SessionInput::revision`] each session's last snapshot was taken at.
    queue_saved: HashMap<SessionId, u64>,
    /// The bounds a new entry of `event_streams` gets (feature 938); lowered only by tests.
    event_bounds: crate::sessions::structured::StreamBounds,
    /// The final activity signal of a session whose process has exited, kept until it runs again
    /// (`010` BUG-018).
    ///
    /// `Ended` is the FSM's absorbing state, but the FSM lives on the [`LiveSession`], and
    /// supervision *drops* that entry the moment a session stops or gives up — so the one signal
    /// that describes the session's whole remaining life was the one guaranteed not to survive to
    /// be shown. A stopped row fell back to `Unknown` and drew nothing, exactly like a live session
    /// whose hooks never fired.
    ///
    /// Runtime-only and per session, like `start_failures` beside it: activity resets to `Unknown`
    /// on a daemon restart (H3/A4), and this holds no more than the FSM already produced.
    ///
    /// It is not derived from the lifecycle instead, which would need no field at all, because a
    /// clean exit leaves the session `Idle` — and so does a session that was created and never
    /// started. Deriving `Ended` from `Idle` would put a "finished" ring on a session that has
    /// never run, which is precisely the invented state H1 forbids. `Failed` is unambiguous, but
    /// covering only the crash-loop half would leave S3's actual case (a session that exited
    /// cleanly) still reading nothing.
    ///
    /// Cleared when the session runs again ([`Self::register_session`]) and when it leaves the
    /// catalog for good (`remove_live_by_ids`).
    ended: HashMap<SessionId, ActivitySignal>,
    /// Per-directory cache of the environment-include-resolved variables (feature 011), already
    /// merged with the hardcoded `TERM` pair — ready to hand straight to a spawn site's `env`
    /// (FR-012b, BUG-003). Keyed by the directory the sourcing subprocess ran in, mirroring
    /// `micold-client`'s pre-010 `env_include_cache`: a version-manager hook (mise, asdf, nvm,
    /// pyenv, rbenv, …) computes its `PATH` contribution from the sourcing shell's own cwd, so one
    /// directory-agnostic snapshot can never be correct for more than one project. Never persisted.
    /// Cleared entirely on a `SettingsSet` that changes any env-include field; a single entry is
    /// removed on that directory's `WorktreeDelete`. Each entry is a cell that is empty while its
    /// first resolve runs: later askers for the directory wait on that one run, and an invalidation
    /// removes the cell whether filled or not, so a resolve in progress fills only a cell nobody
    /// will be served from again (FR-021, BUG-005; see `DaemonState::env_include_vars_for`).
    ///
    /// Also the source of the catalog snapshot's `env_include_failures` (FR-022, BUG-454): every
    /// filled cell whose attempt failed is reported, for as long as the cell is here. Projected
    /// into what is sent to clients only, never into the catalog file, like `start_failures`.
    env_include_cache: HashMap<PathBuf, EnvIncludeCell>,
    /// One mutual-exclusion gate per project for mutating worktree work (BUG-009, T120). Worktree
    /// creates run as spawned tasks now — they must not park the connection loop that dispatched
    /// them (FR-026a) — so the serialization the old inline `.await` provided as a side effect is
    /// stated explicitly here instead of being lost. Keyed by project because two projects share no
    /// git state to race over. Entries are cheap (`Arc<Mutex<()>>`) and bounded by project count.
    worktree_gates: HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>,
    /// Sessions whose start is in flight, each holding the input typed while it runs, in arrival
    /// order (BUG-009, T125). Present only for the duration of a start — see
    /// [`DaemonState::session_input`] for why the input is held rather than dropped, and
    /// [`DaemonState::finish_start`] for how the buffer is closed without a gap.
    starting: HashMap<SessionId, Vec<HeldInput>>,
    /// One mutual-exclusion gate per session for starts (T125), for the same reason
    /// [`Self::worktree_gates`] exists: spawning the work removed the serialization the connection
    /// loop provided incidentally, and two concurrent starts would spawn two processes.
    session_gates: HashMap<SessionId, Arc<tokio::sync::Mutex<()>>>,
    /// The `(cols, rows)` a client last asked for per session — the size of its terminal pane —
    /// kept **whether or not the session is live** (BUG-003, `006-real-terminal-emulator`
    /// FR-014a). A `SessionResize` used to reach live PTYs only, so a size reported for a session
    /// whose process did not exist yet was lost and the spawn came up at the 100×30 seed; every
    /// spawn site now seeds from here instead. Survives stop/start and crash-respawn (the pane is
    /// still that size); dropped when the session is archived. Never persisted — it describes a
    /// client's window, not the session.
    sizes: HashMap<SessionId, (u16, u16)>,
    /// The history a covered terminal's last process left, kept for the session's next start
    /// (feature 041, data-model §6, R4). Put at every end of such a process, by
    /// [`DaemonState::carry_history`]; taken by the next start; dropped with the session in
    /// `remove_live_by_ids`. Filled whether saving is on or off (FR-015).
    ///
    /// Put and taken only under the session's gate ([`DaemonState::session_gate`]): a stop, the
    /// supervision tick's drop and respawn, and a start each hold it from before the process is
    /// taken out until its history is here, so a start never comes between the two.
    carried: HashMap<SessionId, Arc<micold_core::sessions::terminal_history::HistorySnapshot>>,
    /// Agents' destructive requests waiting for the user (feature 034, FR-014). Beside `clients`
    /// under one lock, so opening a prompt and broadcasting it, and a window's registration with
    /// its replay of the pending prompts, are each atomic (see [`crate::platform::mcp::confirm`]).
    confirmations: crate::platform::mcp::confirm::Registry,
    /// Structured sessions' pending permission requests and always-allow rules (#942, R4). Beside
    /// `clients` under one lock for the same reason as `confirmations` (FR-005).
    prompts: crate::sessions::permission::PromptRegistry,
    /// Each structured session's model picks while this daemon runs (#943 FR-015, FR-016).
    model_picks: HashMap<SessionId, ModelPicks>,
    /// Each Claude Code session's effort picks while this daemon runs (#1554 R5, Edge Cases).
    effort_picks: HashMap<SessionId, EffortPicks>,
    /// The sessions switching kind, each with the kind it switches to (#943 R8, FR-025): set for
    /// the whole switch, so a second request and the messages sent meanwhile see it.
    switching: HashMap<SessionId, SessionKind>,
    /// What each connected window has in view (feature 039, W1.2). Under this lock because
    /// [`DaemonState::note_activity`] reads it in the same step as the change it judges.
    views: Views,
    /// An attention event was counted in memory and is not written yet (feature 039, FR-008a);
    /// [`DaemonState::persist_attention`] writes it off the async runtime.
    attention_unsaved: bool,
    /// Wakes the writer of the catalog for a change that must not wait for the supervisor's tick
    /// ([`Inner::write_soon`], BUG-2995).
    write_wanted: Arc<tokio::sync::Notify>,
    /// Review comments per project and entry (feature 482), read on first use.
    reviews: crate::review::comments::Reviews,
    /// Run groups per project (feature 483), read on first use.
    runs: crate::coordination::runs::Runs,
    /// A test's override of the long-task threshold (feature 613, C2), set by
    /// [`DaemonState::set_long_task_threshold`]; `None` outside tests, where the stored setting
    /// decides ([`Inner::effective_long_task_threshold`]).
    long_task_threshold_override: Option<std::time::Duration>,
    /// How far a test has moved the turn clock forward (feature 613, T071), set by
    /// [`DaemonState::advance_turn_clock`]; zero outside tests.
    turn_clock_ahead: std::time::Duration,
    /// When the attention write last failed, when it may be tried again (BUG-567).
    attention_retry: AttentionRetry,
    /// The Claude plan's usage, the newest accepted reading from any session (feature 490,
    /// FR-019, research R6). Memory only (FR-014): a restart starts with none.
    plan_usage: Option<UsageReading>,
    /// The windows each session last reported (feature 490, FR-019). An idle session's status
    /// line repeats the values of its last response; a repeat is not newer than another session's
    /// change, so it does not replace the reading held.
    plan_usage_reported: HashMap<SessionId, Vec<micold_core::sessions::plan_usage::LimitWindow>>,
}

impl Inner {
    /// The catalog holds a change that must not wait for the supervisor's tick (BUG-2995):
    /// [`DaemonState::persist_attention`] writes it as soon as the lock is released, off the async
    /// runtime. The tick stays the retry.
    fn write_soon(&mut self) {
        self.attention_unsaved = true;
        self.write_wanted.notify_one();
    }

    /// A process of `id` is reachable from this lock section on: a turn that is still open was cut
    /// off with the one before it (BUG-2995). First in that section, before a turn of the new
    /// process can begin. Written whatever `was_running` says: after a restart it is true already.
    fn note_process_started(&mut self, id: SessionId) {
        if self.catalog.process_started(id, unix_secs()) {
            tracing::info!(session = %id.0, "the session's process was replaced in a turn");
            // The new process is in no turn, and no hook will say that the old one's is over.
            if let Some(live) = self.sessions.get_mut(&id) {
                live.activity = Activity::new();
                live.turn = TurnClock::default();
                live.state_since = unix_secs();
            }
            self.write_soon();
        }
    }

    /// The turn duration from which a finished turn is **Long task finished**: a test's override,
    /// else the stored setting (feature 613, C2, FR-025). Read on every event, so a change applies
    /// to the next turn end, one already running included (FR-013).
    fn effective_long_task_threshold(&self) -> std::time::Duration {
        self.long_task_threshold_override
            .unwrap_or_else(|| self.catalog.long_task_threshold())
    }

    /// The turn clock's reading: [`micold_core::platform::clock::now`], plus what a test advanced it by.
    fn turn_now(&self) -> micold_core::platform::clock::Uptime {
        micold_core::platform::clock::now().saturating_add(self.turn_clock_ahead)
    }
}

/// The back-off of a failing attention write (feature 039, BUG-567). A read-only data directory
/// fails every write; tried and warned about on every 250 ms tick, it would fill the log.
#[derive(Debug, Default)]
struct AttentionRetry {
    /// The write is not tried before this. `None` while writes succeed.
    not_before: Option<Instant>,
    /// The wait after the next failure.
    delay: Option<std::time::Duration>,
}

/// How often the bind step polls a minting provider's store, and for how long (research R1).
const BIND_POLL: std::time::Duration = std::time::Duration::from_secs(2);
const BIND_WINDOW: std::time::Duration = std::time::Duration::from_secs(60);

/// How many bind polls have started in this process. A test hook: a test that asserts a session
/// stays unbound waits for a poll that began after the state it checks, not for a fixed time.
static BIND_POLLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The number of [`DaemonState::bind_minted_conversation`] polls begun so far (test hook).
#[doc(hidden)]
pub fn bind_polls_started() -> usize {
    BIND_POLLS.load(std::sync::atomic::Ordering::SeqCst)
}

/// The first wait after a failed attention write, doubled on each further failure up to
/// [`ATTENTION_RETRY_MAX`].
const ATTENTION_RETRY_FIRST: std::time::Duration = std::time::Duration::from_secs(1);
const ATTENTION_RETRY_MAX: std::time::Duration = std::time::Duration::from_secs(60);

impl AttentionRetry {
    fn due(&self, now: Instant) -> bool {
        self.not_before.is_none_or(|at| now >= at)
    }

    /// Whether the write failed before, and has not succeeded since.
    fn failing(&self) -> bool {
        self.delay.is_some()
    }

    /// A write failed at `now`: wait before the next one.
    fn failed(&mut self, now: Instant) {
        let delay = self.delay.unwrap_or(ATTENTION_RETRY_FIRST);
        self.not_before = Some(now + delay);
        self.delay = Some((delay * 2).min(ATTENTION_RETRY_MAX));
    }
}

/// One directory's entry in `Inner::env_include_cache`: empty while its first resolve runs, then
/// what that resolve gave (FR-021, BUG-005).
type EnvIncludeCell = Arc<std::sync::OnceLock<ResolvedEnv>>;

/// The environment a session in one directory gets, and the state it is in (feature 037,
/// research R1).
///
/// `vars` and `env` come from one call of `env_include::resolve`. Nothing writes one without the
/// other, so what is offered and the reason given for what is not cannot describe two attempts
/// (FR-012).
#[derive(Debug, Clone, PartialEq, Eq)]
struct ResolvedEnv {
    /// The resolved variables merged with the hardcoded `TERM` pair, ready for a spawn site.
    vars: Vec<(String, String)>,
    /// Which of FR-001's six states the attempt, or the settings that ruled one out, left.
    env: SpawnEnv,
    /// The attempt's own outcome, with the script's captured output: what a failure reports to
    /// clients (011 FR-022, BUG-454). `None` when the settings ruled an attempt out.
    outcome: Option<micold_core::workspaces::env_include::EnvIncludeOutcome>,
}

impl ResolvedEnv {
    /// Whether this is an attempt that failed: what the catalog snapshot reports (FR-022).
    fn failed(&self) -> bool {
        self.outcome.as_ref().is_some_and(|outcome| {
            *outcome != micold_core::workspaces::env_include::EnvIncludeOutcome::Success
        })
    }
}

/// Whether `cell` holds a finished attempt that failed (FR-022, BUG-454).
fn holds_failure(cell: &EnvIncludeCell) -> bool {
    cell.get().is_some_and(ResolvedEnv::failed)
}

/// A user message whose turn a lock section opened, to be written off the lock
/// ([`DaemonState::deliver`], #941 R2). Its text and pictures are never logged.
pub struct Delivery {
    session: SessionId,
    child: Arc<StructuredSession>,
    /// The turn the section opened for it.
    turn: micold_core::sessions::structured::TurnId,
    message: Message,
    /// The queue entry it was, and who queued it: put back at the head should the write fail.
    queued: Option<(QueueEntryId, u64)>,
}

/// A structured session's queue as it was at one change, on its way to the queue writer (#941
/// research R9). Its pictures are never logged.
pub struct QueueSnapshot {
    session: SessionId,
    /// Rises with every snapshot of any session: the writer drops one older than one it wrote.
    generation: u64,
    entries: Vec<Message>,
}

/// Start the one thread that writes queue snapshots to `store`, in generation order (research
/// R9): a snapshot older than one already written for its session is dropped, so two quick
/// changes never land out of order. Saving off, the store writes nothing; a removed session's
/// snapshot writes nothing either (`HistoryStore::forget`). The thread ends with the state.
fn spawn_queue_writer(
    store: Arc<micold_core::sessions::terminal_history::HistoryStore>,
) -> Option<std::sync::mpsc::Sender<QueueSnapshot>> {
    let (sender, snapshots) = std::sync::mpsc::channel::<QueueSnapshot>();
    let spawned = std::thread::Builder::new()
        .name("queue-writer".into())
        .spawn(move || {
            let mut written: HashMap<SessionId, u64> = HashMap::new();
            for snapshot in snapshots {
                let last = written.entry(snapshot.session).or_insert(0);
                if snapshot.generation <= *last {
                    continue;
                }
                *last = snapshot.generation;
                if let Err(err) = store.save_queue(snapshot.session, &snapshot.entries) {
                    tracing::warn!(session = %snapshot.session.0, %err, "the queue was not saved");
                }
            }
        });
    match spawned {
        Ok(_) => Some(sender),
        Err(err) => {
            tracing::warn!(%err, "no queue writer: queues are kept in memory only");
            None
        }
    }
}

/// An interrupt the daemon wrote, for its overdue timer (#941 FR-015).
#[derive(Debug, Clone, Copy)]
pub struct AskedInterrupt {
    pub session: SessionId,
    /// The process it was written to ([`StructuredSession::serial`]).
    pub process: u64,
    pub turn: micold_core::sessions::structured::TurnId,
    /// The ask's epoch in its turn.
    pub ask: u32,
}

/// An interrupt asked for under the state lock, to be written off it ([`DaemonState::ask_interrupt`]).
pub struct PendingInterrupt {
    child: Arc<StructuredSession>,
    asked: AskedInterrupt,
}

impl PendingInterrupt {
    /// Write the request to the CLI (FR-013): the ask, for its overdue timer, when it was written;
    /// `None` when the turn ended first or the CLI's stdin is gone (its process end follows and
    /// ends the turn). **Blocking**: the write may wait on the pipe.
    pub fn write(self) -> Option<AskedInterrupt> {
        match self.child.write_interrupt(self.asked.turn) {
            Ok(true) => Some(self.asked),
            Ok(false) => None,
            Err(err) => {
                tracing::warn!(
                    session = %self.asked.session.0,
                    %err,
                    "the interrupt could not be written"
                );
                None
            }
        }
    }
}

/// One live process of a session.
///
/// A terminal process is its PTY and its framer. The [`PtySession`] is behind an `Arc` so a caller
/// can clone it and write to the PTY *after* dropping the state lock — PTY writes must never block
/// the shared lock (module invariant). The framer is per-process and session-lived so its
/// `scrolled_off` watermark (and every line's absolute `LineId`) is stable across reattach, and
/// scrollback-by-range resolves against the same eviction state the stream produced.
///
/// A structured session's primary (feature 938) has neither: every terminal-only operation finds
/// no PTY in it and does nothing. Its lifecycle — liveness, exit outcome, kill — is a PTY's.
#[derive(Clone)]
enum Proc {
    Pty {
        pty: Arc<PtySession>,
        framer: Arc<Mutex<Framer>>,
    },
    Structured(Arc<crate::sessions::structured::StructuredSession>),
}

impl Proc {
    /// The PTY of a terminal process; `None` for a structured one.
    fn pty(&self) -> Option<&Arc<PtySession>> {
        match self {
            Self::Pty { pty, .. } => Some(pty),
            Self::Structured(_) => None,
        }
    }

    /// The PTY and framer of a terminal process, cloned; `None` for a structured one.
    fn terminal(&self) -> Option<(Arc<PtySession>, Arc<Mutex<Framer>>)> {
        match self {
            Self::Pty { pty, framer } => Some((Arc::clone(pty), Arc::clone(framer))),
            Self::Structured(_) => None,
        }
    }

    fn is_alive(&self) -> bool {
        match self {
            Self::Pty { pty, .. } => pty.is_alive(),
            Self::Structured(child) => child.is_alive(),
        }
    }

    fn exit_outcome(&self) -> Option<ExitOutcome> {
        match self {
            Self::Pty { pty, .. } => pty.exit_outcome(),
            Self::Structured(child) => child.exit_outcome(),
        }
    }

    fn kill(&self) -> io::Result<()> {
        match self {
            Self::Pty { pty, .. } => pty.kill(),
            Self::Structured(child) => child.kill(),
        }
    }

    /// Whether `self` and `other` are the same process, not merely alike.
    fn same(&self, other: &Proc) -> bool {
        match (self, other) {
            (Self::Pty { pty: a, .. }, Self::Pty { pty: b, .. }) => Arc::ptr_eq(a, b),
            (Self::Structured(a), Self::Structured(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// A running session's processes (feature 011): a `Primary` (its AI CLI or mode-selected primary
/// shell) plus any additional Regular-terminal shell instances, of which exactly one is *attached*
/// (streamed + driven) at a time. Input and grid frames stay `SessionId`-addressed and route to the
/// attached process.
struct LiveSession {
    procs: HashMap<SessionProcess, Proc>,
    attached: SessionProcess,
    /// The input log is **per session, not per process**: the client's `SessionInputStamper` mints
    /// one monotonic serial stream per `SessionId`, so the receiver must live at this level too —
    /// otherwise switching the attached process (a fresh per-process receiver) would classify the
    /// next legitimate serial as a false `Lost` (G2, protocol.md §7).
    input: InputReceiver,
    /// The derived activity FSM (US2, T046). Per session (not per process) and **not persisted** —
    /// it resets to `Unknown` on daemon restart (H3/A4). Fed by claude-CLI lifecycle hooks (the
    /// loopback receiver) and by braille-spinner title evidence (`SpinnerObserved`, Working-only).
    activity: Activity,
    /// The turn clock that tells a finished turn's kind (feature 613, C1). Created `NotInTurn`
    /// with the live entry and dropped with it; not persisted.
    turn: TurnClock,
    /// The todo list and last prompt (its words, markup removed; feature 1120 R8) this session's
    /// hooks reported (feature 813, W2). Not persisted; never logged (FR-020).
    hook_activity: micold_core::sessions::hook_activity::HookActivity,
    /// The most recent OSC-0 title observed on the AI CLI's `Primary` process (glyph-stripped,
    /// the CLI's own startup title excluded), used to project a live session title and to
    /// debounce title-change pushes (T047). Persisted separately, as the catalog label (feature
    /// 029); re-emitted by `claude` on resume.
    last_title: Option<String>,
    /// Whether the conversation behind this session may have gained a name since it was last
    /// looked for. Set when the session starts and whenever its activity moves; cleared by
    /// [`DaemonState::recover_live_session_names`], which does the looking. A CLI whose terminal
    /// title names nothing until the user names the conversation — `pi` — would otherwise leave a
    /// running row on the placeholder while its store already holds the first message (feature
    /// 029, FR-011). A flag rather than a timer: the read happens because something happened.
    name_stale: bool,
    /// The tail of this session's own event log, for a provider whose activity source is
    /// `EventLog` (feature 026, T064). `None` for a `Hooks` provider — and `None` for every
    /// session this application merely *discovered* rather than started, since a tail is only ever
    /// opened here, for a session in the live registry (FR-018, SC-006).
    ///
    /// Dropping the `LiveSession` drops this, which unregisters the watch. That is the whole
    /// teardown: there is no timer to cancel, because there is no timer.
    event_log: Option<crate::sessions::event_log::EventLogTail>,
    /// When supervision last respawned this session's primary after a crash, or `None` if it has
    /// not. A `Restarting` session counts as recovered only once its respawn has stayed up for
    /// [`RESTART_STABLE_AFTER`] from this reading (`005` BUG-004, FR-022a).
    respawned_at: Option<micold_core::platform::clock::Uptime>,
    /// Whether the CLI has said it is ready for its first prompt (feature 034, FR-017): Pi's
    /// `session_start` event. `create_session` waits on it.
    ready: tokio::sync::watch::Sender<bool>,
    /// When the user last did something with this session: its start, their input, or a change
    /// of its activity (feature 482, research R5). A review send goes to the entry's running
    /// session with the latest reading.
    last_active: micold_core::platform::clock::Uptime,
    /// Since when `activity` and the pause on the user are what they are, in Unix seconds
    /// (BUG-2995): what tells one spell of a session from the next. Input and output do not move
    /// it, nor does a shell tab or a respawn between two turns.
    state_since: i64,
}

/// A respawn waiting for its backoff: when it is due, and the plan `respawn_primary` takes.
type DeferredRespawn = (
    micold_core::platform::clock::Uptime,
    PathBuf,
    TerminalMode,
    AiCli,
    Proc,
);

/// How long a default prompt waits for an issue's title and body before rendering them empty
/// (1161 FR-012).
pub const PROMPT_LOOKUP_BOUND: std::time::Duration = std::time::Duration::from_secs(5);

/// How long `create_session` waits for a new session to be ready for its first prompt, counted
/// from the request (feature 034, FR-017).
pub const FIRST_PROMPT_BOUND: std::time::Duration = std::time::Duration::from_secs(60);

/// [`micold_core::platform::unix_time::unix_secs`] signed, as plan-usage readings carry it: when one was
/// obtained, and whether its windows have reset (feature 490, R5, R7).
pub fn unix_secs() -> i64 {
    i64::try_from(micold_core::platform::unix_time::unix_secs()).unwrap_or(i64::MAX)
}

/// How long a reading with unchanged windows goes without being pushed again (feature 490, R6).
const PLAN_USAGE_UNCHANGED_SECS: i64 = 60;

/// Build a fresh [`Proc`] around a spawned PTY, with a session-lived framer.
/// The variable Pi's activity component reads to find its log (feature 029, contracts/pi-cli.md).
/// Makes the `claude` CLI load the `CLAUDE.md` of its `--add-dir` directories.
const ADDITIONAL_DIRECTORIES_CLAUDE_MD_VAR: &str = "CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD";

const PI_ACTIVITY_LOG_VAR: &str = "MICOLD_PI_ACTIVITY_LOG";

/// The component itself, compiled into this binary so it travels with the session service
/// wherever that runs — host or sandbox — and adds nothing an image has to carry (FR-012a,
/// FR-017a). Its full extent is that one file (FR-012b).
const PI_ACTIVITY_COMPONENT: &str = include_str!("../../assets/pi-activity.ts");

/// Write the component into the service's own data directory and return its path, for `pi -e`.
///
/// Rewritten on every Pi launch, and only when the bytes differ, so a daemon upgrade replaces what
/// an older one left behind and an unchanged file is not touched. It never goes near Pi's own
/// extension directories, so a `pi` run outside this application does not load it (FR-012a).
fn materialise_pi_activity_component() -> io::Result<PathBuf> {
    let dir = micold_core::platform::paths::data_subdir("pi")
        .unwrap_or_else(|| std::env::temp_dir().join("micold-daemon-pi"));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("pi-activity.ts");
    if std::fs::read(&path).ok().as_deref() != Some(PI_ACTIVITY_COMPONENT.as_bytes()) {
        std::fs::write(&path, PI_ACTIVITY_COMPONENT)?;
    }
    Ok(path)
}

/// Whether `unit`, a workspace's name on this daemon, can name a directory.
fn valid_unit(unit: &str) -> bool {
    !unit.is_empty()
        && unit.len() <= 64
        && unit
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The deny rules every workspace session's plan starts from.
fn managed_deny() -> Vec<String> {
    let rules = micold_core::workspaces::worktree_guard::DENY_RULES.iter();
    rules.map(|r| (*r).to_owned()).collect()
}

/// The tag of unit `unit`'s workspace root, which keeps it out of the projects a link announces.
fn workspace_tag(unit: &str, name: &str) -> micold_core::workspaces::project::CoordinatorAreaTag {
    micold_core::workspaces::project::CoordinatorAreaTag {
        coordinator: format!("workspace-{unit}"),
        name: name.to_owned(),
    }
}

/// `env`, a session's resolved environment, with `provider`'s own
/// [`AiCliProvider::launch_env`] merged in where `env` does not already name the variable
/// ([`DaemonState::ai_cli_env_for`] says why the session's own wins).
fn with_launch_env(mut env: Vec<(String, String)>, provider: AiCli) -> Vec<(String, String)> {
    for (name, value) in provider.provider().launch_env() {
        if !env.iter().any(|(existing, _)| *existing == name) {
            env.push((name, value));
        }
    }
    env
}

/// `env` with `cli`'s [`micold_core::platform::daemon_config::ai_cli::LaunchOverlay`] added, after
/// `launch_env` (contract row `env`: "Added to the CLI's launch environment, after
/// `launch_env`"). `api_key_file`'s content is read here — the one place this daemon reads a
/// secret file for an AI CLI's own launch — and only for the CLIs that take it at session start
/// rather than through `apiKeyHelper` ([`micold_core::platform::daemon_config::ai_cli::uses_api_key_helper`]);
/// a file that cannot be read contributes no key, logged rather than failing the launch (FR-019).
/// Unlike [`with_launch_env`], a configured name **replaces** any existing value of the same name:
/// this is the user's explicit configuration for this one CLI, more specific than an
/// environment-include script's general output.
fn with_configured_env(
    mut env: Vec<(String, String)>,
    cli: &micold_core::platform::daemon_config::AiCli,
) -> Vec<(String, String)> {
    use micold_core::platform::daemon_config::ai_cli::{
        launch_overlay, provider_env, token_file_env_variable, uses_api_key_helper,
        CLAUDE_API_KEY_FILE_VAR,
    };
    use micold_core::platform::daemon_config::matching::parse_token_file;
    let api_key = if uses_api_key_helper(cli.id) {
        None
    } else {
        cli.api_key_file
            .as_ref()
            .and_then(|file| match file.read() {
                Ok(value) => Some(value.expose().to_string()),
                Err(e) => {
                    tracing::warn!(error = %e, cli = ?cli.id, "api_key_file could not be read");
                    None
                }
            })
    };
    let overlay = launch_overlay(cli, api_key.as_deref());
    for (name, value) in overlay.env {
        env.retain(|(existing, _)| *existing != name);
        env.push((name, value));
    }
    // Claude Code's `apiKeyHelper` subprocess (`ai-key claude_code`) has no daemon state of its
    // own; it reads the key file's path from the session environment it inherits, never its
    // content (that would put the key where `ps`/`/proc` could see it, SC-008).
    if uses_api_key_helper(cli.id) {
        if let Some(file) = &cli.api_key_file {
            env.retain(|(existing, _)| existing != CLAUDE_API_KEY_FILE_VAR);
            env.push((
                CLAUDE_API_KEY_FILE_VAR.to_string(),
                file.path().display().to_string(),
            ));
        }
    }
    // `token_file`'s content (sign-in token, e.g. `claude setup-token`'s output) at session
    // start, never on argv (contract row `api_key_file`'s same rule, applied to the sign-in
    // token): the stored shape may carry a trailing `expires_at=` line (T065a), which
    // `parse_token_file` strips before the token reaches the session's environment. A missing
    // variable for this CLI (`validate.rs`'s V9 already refuses `token_file` for it) means there
    // is nothing to inject. A read failure logs and contributes nothing (FR-019, same as
    // `api_key_file`).
    if let Some(var) = token_file_env_variable(cli.id) {
        if let Some(file) = &cli.token_file {
            match file.read() {
                Ok(value) => {
                    if let Some((token, _expires_at)) = parse_token_file(value.expose()) {
                        env.retain(|(existing, _)| existing != var);
                        env.push((var.to_string(), token));
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %e, cli = ?cli.id, "token_file could not be read");
                }
            }
        }
    }
    // A cloud provider route (#1952): Bedrock and Vertex get the credential file's path, Foundry
    // the key read from it now. The content is held only for this call: never stored, logged or
    // put in an error. A read failure was refused at session start; on a respawn the route
    // variables are still set (Foundry with an empty key), so the launch fails rather than
    // falling back to the host's own sign-in.
    if let (Some(provider), Some(file)) = (cli.provider, &cli.provider_file) {
        let content = match file.read() {
            Ok(value) => value.expose().to_string(),
            Err(e) => {
                tracing::warn!(error = %e, path = %file.path().display(), "provider_file could not be read");
                String::new()
            }
        };
        for (name, value) in provider_env(provider, file.path(), &content) {
            env.retain(|(existing, _)| *existing != name);
            env.push((name, value));
        }
    }
    env
}

/// Write `wanted(<current content>)` to `file` unless it is already that, creating its folder; a
/// missing file reads as empty. Written in place, so the file keeps its mode, owner and any link to
/// it. A failure is logged (#1439 FR-019: never fatal); `false` then.
fn write_if_changed(file: &Path, wanted: impl FnOnce(&str) -> String) -> bool {
    let result = (|| -> std::io::Result<()> {
        let existing = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        let wanted = wanted(&existing);
        if wanted == existing {
            return Ok(());
        }
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(file, wanted)
    })();
    if let Err(why) = &result {
        tracing::warn!(file = %file.display(), %why, "sandbox guide for the AI agent not written");
    }
    result.is_ok()
}

/// The `PATH` in a session's resolved variables, or this process's own when they carry none
/// (environment-include off, or a script that left `PATH` alone). Matched without regard to case,
/// because Windows spells it `Path`.
fn session_path(vars: &[(String, String)]) -> std::ffi::OsString {
    vars.iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("PATH"))
        .map(|(_, value)| std::ffi::OsString::from(value))
        .unwrap_or_else(micold_core::sessions::provider::process_path)
}

/// What a start says when the session's folder was renamed or deleted from outside the application
/// (`010` BUG-001, FR-012). One sentence for the two places that find it out: the AI-CLI gate,
/// before it sources a script there (037 M2 review F2), and the refused spawn.
fn folder_gone(cwd: &Path) -> String {
    format!(
        "This session's folder no longer exists: {}. Restore it, or close this session.",
        cwd.display()
    )
}

/// The state an attempt to source the script left (FR-001's last four rows).
///
/// Written as its own total match, not through `SpawnEnv::classify`: an attempt was made, so
/// there is always a state. `env_include::resolve` does not return `Disabled` (its callers decide
/// whether to run it at all); the arm maps to the state that sources nothing, so that a change
/// there could not make a reason claim the script ran.
fn attempted(outcome: &micold_core::workspaces::env_include::EnvIncludeOutcome) -> SpawnEnv {
    use micold_core::workspaces::env_include::EnvIncludeOutcome;
    match outcome {
        EnvIncludeOutcome::Disabled => SpawnEnv::IncludeOff,
        EnvIncludeOutcome::MissingScript => SpawnEnv::ScriptNotFound,
        EnvIncludeOutcome::NonZeroExit { .. } => SpawnEnv::ScriptFailed,
        EnvIncludeOutcome::TimedOut { .. } => SpawnEnv::ScriptTimedOut,
        EnvIncludeOutcome::Success => SpawnEnv::Applied,
    }
}

/// The image this service's sessions run in: `daemon.image`, empty on the host.
pub(crate) fn image_reference() -> String {
    crate::platform::settings::current().image.clone()
}

/// The `HOME` a container daemon must run with: `daemon.home` when the daemon is in a container
/// (`image` non-empty) and `HOME` is something else. sshd resets `HOME` to the image user's passwd
/// home, so a daemon started through it sent every session's conversations, sign-ins and config
/// into the image's ephemeral layer, lost with the container (#1459). `None`: nothing to change.
pub fn container_home_fix(
    image: &str,
    micold_home: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    let wanted = micold_home.filter(|h| !h.is_empty())?;
    (!image.is_empty() && home != Some(wanted)).then(|| PathBuf::from(wanted))
}

/// Make this daemon's `HOME` the container's `daemon.home`, before anything reads it, so the
/// sessions it spawns keep their data where the container mounts it ([`container_home_fix`]).
/// Call it once, at startup, before other threads exist.
pub fn align_container_home() {
    let fix = container_home_fix(
        &image_reference(),
        crate::platform::settings::current()
            .home
            .as_deref()
            .map(Path::as_os_str),
        std::env::var_os("HOME").as_deref(),
    );
    if let Some(home) = fix {
        tracing::info!(home = %home.display(), "container HOME differs from daemon.home; using daemon.home");
        std::env::set_var("HOME", home);
    }
}

/// What a session is told when its CLI no longer has its conversation.
fn conversation_gone_text(provider: &dyn micold_core::sessions::provider::AiCliProvider) -> String {
    format!(
        "{} no longer has this conversation. Close this session, or start a new one.",
        provider.display_name()
    )
}

/// In a container, say which `HOME` a session starts with and which shared credential files are
/// there (names only, never contents): sshd resets the environment, so a daemon started without
/// the container's home looks in the image user's home and the CLI asks to sign in (#1434).
fn log_container_home(id: SessionId, image: &str) {
    if image.is_empty() {
        return;
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let found = home
        .as_deref()
        .map(|h| micold_core::fleet::sandbox::CredentialLayout::present_under(h, |p| p.is_file()));
    tracing::info!(
        session = %id.0,
        home = ?home,
        credentials_found = ?found.unwrap_or_default(),
        "container session home"
    );
}

/// Where sessions run, as a sentence about a missing AI CLI names it (feature 037, contract W4):
/// this computer when `image` is empty, otherwise that image. In a container, installing on this
/// computer changes nothing, so the image is named instead, as the settings notices name it.
pub(crate) fn place(image: &str) -> Place<'_> {
    if image.is_empty() {
        Place::ThisComputer
    } else {
        Place::Image(image)
    }
}

fn new_proc(pty: Arc<PtySession>, id: SessionId) -> Proc {
    Proc::Pty {
        pty,
        framer: Arc::new(Mutex::new(Framer::new(id))),
    }
}

/// The variable that relocates Claude Code's configuration, `.claude.json` included (research R14).
const CLAUDE_CONFIG_DIR_VAR: &str = "CLAUDE_CONFIG_DIR";

/// The variable that relocates Copilot's whole `~/.copilot` store, `mcp-config.json` included.
const COPILOT_HOME_VAR: &str = "COPILOT_HOME";
/// Relocates the Codex home, `config.toml` (its trust record) included.
const CODEX_HOME_VAR: &str = "CODEX_HOME";

/// How long after a turn's end its files are searched for tokens once more (#2816).
const FILES_SETTLE: std::time::Duration = std::time::Duration::from_secs(2);

/// Home and `CLAUDE_CONFIG_DIR` as a session launched with `spec` sees them.
fn claude_locations(spec: &LaunchSpec) -> ConfigLocations {
    ConfigLocations {
        home: directories::UserDirs::new().map(|dirs| dirs.home_dir().to_path_buf()),
        claude_config_dir: session_dir_var(&spec.env, CLAUDE_CONFIG_DIR_VAR),
        ..ConfigLocations::default()
    }
}

/// A directory named by `var` as the session will see it: its launch environment first (an
/// environment-include script may set it), then this process's. Empty counts as unset.
fn session_dir_var(env: &[(String, String)], var: &str) -> Option<PathBuf> {
    env.iter()
        .find(|(name, _)| name == var)
        .map(|(_, value)| OsString::from(value))
        .or_else(|| std::env::var_os(var))
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
}

/// Whether a session's provider has recorded the conversation `id` in `cwd` (FR-006a/b), asking
/// each provider about its own sessions (feature 026: one provider reports no conversation for ids
/// it has never seen). Config dirs are resolved lazily, once each, and independently: one
/// provider's unresolvable directory suppresses only its own sessions. **Blocking**: stats the
/// provider's store.
fn conversation_probe() -> impl Fn(SessionId, &Path, AiCli) -> bool {
    let config_dirs: RefCell<HashMap<AiCli, Option<PathBuf>>> = RefCell::new(HashMap::new());
    move |id, cwd, which| {
        let provider = which.provider();
        let mut dirs = config_dirs.borrow_mut();
        match dirs.entry(which).or_insert_with(|| provider.config_dir()) {
            Some(config) => provider.has_recorded_conversation(config, cwd, id.0),
            None => false,
        }
    }
}

/// Project the core [`worktree::WorktreeStatus`] (git-discovery facts) onto the wire enum the client
/// renders. `Invalid` (an on-disk dir git does not know) maps to `Prunable` — the actionable state
/// telling the user git would drop it.
fn wire_worktree_status(status: worktree::WorktreeStatus) -> WorktreeStatus {
    match status {
        worktree::WorktreeStatus::Valid => WorktreeStatus::Clean,
        worktree::WorktreeStatus::Missing => WorktreeStatus::Missing,
        worktree::WorktreeStatus::Invalid => WorktreeStatus::Prunable,
    }
}

/// The answer to a model change for `SetSessionModel` on a terminal session (#943 contracts/wire.md):
/// the choice is kept for the next launch all the same (FR-017).
pub const TERMINAL_MODEL_REFUSAL: &str =
    "Model switching is for structured sessions; the choice is used at the next structured launch";

/// The answer to `SetSessionEffort` for another CLI than Claude Code (#1554 FR-012): nothing is
/// stored.
pub const EFFORT_NOT_CLAUDE: &str = "Reasoning effort is for Claude Code sessions";

/// The answer to `SetSessionEffort` on a terminal session (#1554 contracts/wire.md): the choice is
/// kept for the next launch all the same (FR-010).
pub const TERMINAL_EFFORT_REFUSAL: &str =
    "Effort is changed from the structured view; the choice is used at the next launch";

/// Why a switch of kind was refused (#943 contracts/wire.md *SessionSwitchKind*).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwitchRefusal {
    /// No session has the id.
    NoSession,
    /// The session runs another CLI than Claude Code (FR-019).
    NotClaude(AiCli),
    /// Work is in progress and the request was not confirmed (FR-021): what would end.
    NeedsConfirmation(&'static str),
    /// A switch to the other kind is running (FR-025).
    SwitchInProgress,
    /// `command` was given with a switch to structured, or is not a terminal-only command.
    BadCommand(String),
    /// The new kind could not be saved; nothing changed.
    NotSaved(String),
}

impl SwitchRefusal {
    /// The wire's kind of this refusal.
    pub fn error_kind(&self) -> micold_core::platform::protocol::messages::ErrorKind {
        use micold_core::platform::protocol::messages::ErrorKind;
        match self {
            Self::NoSession => ErrorKind::NotFound,
            Self::NotClaude(_) | Self::SwitchInProgress => ErrorKind::Refused,
            Self::NeedsConfirmation(_) => ErrorKind::NeedsConfirmation,
            Self::BadCommand(_) => ErrorKind::InvalidInput,
            Self::NotSaved(_) => ErrorKind::IoFailed,
        }
    }
}

impl std::fmt::Display for SwitchRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoSession => f.write_str("no such session"),
            Self::NotClaude(cli) => write!(
                f,
                "Only Claude Code sessions switch between the terminal and the structured view; \
                 this one runs {}",
                cli.provider().display_name()
            ),
            Self::NeedsConfirmation(why) => f.write_str(why),
            Self::SwitchInProgress => {
                f.write_str("The session is already switching to the other kind")
            }
            Self::BadCommand(why) => f.write_str(why),
            Self::NotSaved(why) => write!(f, "the new kind could not be saved: {why}"),
        }
    }
}

/// How far [`DaemonState::begin_switch`] got: answered, or begun, for `ops::switch_kind` to
/// carry out.
pub enum KindSwitch {
    Answered(Result<(), SwitchRefusal>),
    Begun(BegunSwitch),
}

/// A switch of kind begun: the kind is saved and the session marked switching (#943 R8 step 3).
#[derive(Debug, Clone)]
pub struct BegunSwitch {
    /// The session.
    pub session: SessionId,
    /// The kind it now has.
    pub to: SessionKind,
    /// The terminal-only command to type into the terminal once it is ready (FR-022).
    pub command: Option<String>,
    /// Where it runs.
    pub cwd: PathBuf,
    /// Its CLI.
    pub cli: AiCli,
}

/// One structured session's model picks in this daemon run (#943 FR-015, FR-016, Edge Cases).
#[derive(Default)]
struct ModelPicks {
    /// The number of the latest pick.
    latest: u64,
    /// The number of the latest pick kept in the catalog: an earlier pick accepted after it is not.
    kept: u64,
    /// A pick deferred past a turn and not answered yet, with the choice it replaced.
    deferred: Option<DeferredPick>,
}

/// A model pick deferred past a turn: put back to `previous` when the CLI refuses `chosen` (FR-016).
struct DeferredPick {
    chosen: ModelChoice,
    previous: ModelChoice,
}

/// One session's effort picks in this daemon run (#1554 R5, Edge Cases "two windows"), as
/// [`ModelPicks`]: a pick is kept only if no later pick was kept first.
#[derive(Default)]
struct EffortPicks {
    /// The number of the latest pick.
    latest: u64,
    /// The number of the latest pick kept in the catalog.
    kept: u64,
    /// A pick deferred past a turn and not answered yet, with the choice it replaced.
    deferred: Option<DeferredEffort>,
    /// The number of the latest idle pick whose answer is awaited. Until it comes, the catalog
    /// does not hold the choice the CLI was last asked for, so no level is re-applied from it
    /// (#1554 R4); the answer re-applies it ([`DaemonState::finish_effort_pick`]).
    asking: Option<u64>,
    /// A re-apply held back while `deferred` was written and its answer not handled: the catalog
    /// may still hold a level the CLI refused (FR-005). That answer's handling re-applies it
    /// ([`DaemonState::follow_effort_answer`]).
    reapply_held: bool,
}

/// An effort pick deferred past a turn (#1554 FR-005): put back to `previous` when the CLI refuses
/// `chosen`, unless a pick was made after pick number `pick`.
struct DeferredEffort {
    chosen: EffortChoice,
    previous: EffortChoice,
    pick: u64,
    /// The [`StructuredSession::serial`] of the process it was deferred in.
    process: u64,
}

/// An effort pick's refusal: the kind of `OperationError` and the sentence the user is shown.
pub type EffortRefused = (micold_core::platform::protocol::messages::ErrorKind, String);

/// How far [`DaemonState::pick_effort`] got (#1554 contracts/wire.md *SetSessionEffort*).
pub enum EffortPick {
    /// Answered.
    Answered(Result<(), EffortRefused>),
    /// Stored, changed, for a session that is not running: its `EffortChanged` note is for
    /// [`DaemonState::note_effort_changed`], which reads a saved history (**blocking**).
    Stored,
    /// A running idle session's CLI asked, its answer for [`DaemonState::finish_effort_pick`].
    Asked(AskedEffort),
}

/// An `apply_flag_settings` request written to an idle session's CLI, waiting for its answer.
pub struct AskedEffort {
    session: SessionId,
    pick: u64,
    effort: EffortChoice,
    child: Arc<StructuredSession>,
    request_id: String,
    answer: tokio::sync::oneshot::Receiver<micold_core::sessions::structured::ControlOutcome>,
}

/// What a structured session's CLI answered to a deferred effort change, as its note says (#1554
/// FR-005).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffortAnswer {
    /// An `EffortChanged` note, for the choice named.
    Accepted(EffortChoice),
    /// An `EffortRefused` note, for the choice named.
    Refused(EffortChoice),
}

/// What a structured session's CLI answered to a model change, as its note says (#943 R7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelAnswer {
    /// A `ModelChanged` note.
    Accepted,
    /// A `ModelRefused` note, for the model named.
    Refused(String),
}

/// How far [`DaemonState::pick_model`] got: answered, or a running idle session's CLI asked, its
/// answer for [`DaemonState::finish_model_pick`].
pub enum ModelPick {
    Answered(Result<(), String>),
    Asked(AskedModel),
}

/// A `set_model` request written to an idle session's CLI, waiting for its answer.
pub struct AskedModel {
    session: SessionId,
    pick: u64,
    model: ModelChoice,
    child: Arc<StructuredSession>,
    request_id: String,
    answer: tokio::sync::oneshot::Receiver<micold_core::sessions::structured::ControlOutcome>,
}

/// What `start_session` needs to spawn a session, resolved from the catalog under the lock and then
/// used to spawn *outside* it.
struct SpawnPlan {
    cwd: std::path::PathBuf,
    mode: TerminalMode,
    /// Which AI CLI this session runs (feature 026, FR-007) — read from the record, never chosen
    /// here.
    provider: AiCli,
    /// How the AI CLI runs: in a terminal or as a structured session (feature 938).
    kind: SessionKind,
    /// Whether the record is one the daemon has already judged resumable — a conversation was
    /// found for it at startup (FR-008). Gates the "the CLI no longer has this conversation" check
    /// in [`DaemonState::start_session`], which must not fire for a session that never had one.
    resumable: bool,
    scrollback: usize,
    /// The conversation a resume continues (`Session::resume_handle`, #943 FR-020).
    resume_handle: uuid::Uuid,
    /// The session's model choice, launched with (#943 FR-017).
    model: ModelChoice,
    /// The session's effort choice, launched with as its effective level (#1554 FR-010, R3).
    effort: EffortChoice,
}

struct ClientHandle {
    /// The client's outgoing frame channel. Carries **both** control messages (wrapped
    /// `Frame::Control`) and pushed grid frames (`Frame::Grid`) so the writer task delivers them in
    /// one ordered stream — a grid delta never overtakes the control message that announced it.
    tx: mpsc::UnboundedSender<Frame<DaemonMsg>>,
    /// Who this connection's client is: its build string *and* its window instance. The instance
    /// is what the daemon reports back to other clients so a window can recognise itself
    /// (`010` BUG-022); the daemon itself never compares instances — exclusivity is per
    /// connection, and always was.
    identity: ClientIdentity,
    /// Which session (if any) this client is viewing per project (FR-016).
    viewed: HashMap<PathBuf, Option<SessionId>>,
}

struct Attachment {
    client: ClientId,
    since: Instant,
}

/// A session [`DaemonState::record_recovered_names`] reads a name for: read under the lock, used off
/// it.
struct RecoveryCandidate {
    id: SessionId,
    /// Where the session runs, which is where its CLI keeps its records.
    cwd: PathBuf,
    /// The CLI that owns it — the only store its name may come from (contract C16).
    provider: AiCli,
    /// It has no label of any kind yet, so a first-turn label may be derived for it (feature 032).
    unlabelled: bool,
}

impl RecoveryCandidate {
    fn of(session: &Session, project: &Path) -> Self {
        Self {
            id: session.id,
            cwd: session.location.cwd(project),
            provider: session.provider,
            unlabelled: matches!(session.label, SessionLabel::Pending),
        }
    }
}

/// What recovery found for a candidate: its CLI's title, or with none, its first-turn label.
enum Recovered {
    Title(String),
    Label(String),
}

/// Run `future` to its end on this thread, wherever it is called from: a blocking thread, a plain
/// one, or (in tests) a runtime's own. `tokio`'s `blocking_lock` refuses the last of these.
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    struct Unpark(std::thread::Thread);
    impl std::task::Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = std::task::Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut cx = std::task::Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        match future.as_mut().poll(&mut cx) {
            std::task::Poll::Ready(output) => return output,
            std::task::Poll::Pending => std::thread::park(),
        }
    }
}

/// Sessions about to be removed for good ([`DaemonState::leaving`]).
struct LeavingSessions {
    /// The directory of each one's CLI, and its files in it.
    files: Vec<(PathBuf, PathBuf)>,
    /// Their tokens are kept until the files are masked.
    _held: crate::access::secrets::Leaving,
}

impl DaemonState {
    /// Make a crashed session wait the unit ladder's backoff (10 s, then 30 s) before its respawn.
    pub fn enable_respawn_backoff(&self) {
        self.respawn_backoff
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// Build the shared state around an adopted [`Catalog`].
    pub fn new(catalog: Catalog) -> Self {
        // Feature 1289 (M4, FR-018, FR-019): the setup runs the last daemon left on disk.
        let setup_store = catalog
            .setup_files()
            .map(crate::workspaces::setup::SetupStore::new);
        let ssh_github_aliases = catalog.github_aliases();
        let setup_runs = setup_store.as_ref().map_or_else(Default::default, |store| {
            store.load(catalog.workspace().projects.iter().map(|p| p.path.clone()))
        });
        Self {
            inner: Mutex::new(Inner {
                catalog,
                clones: crate::workspaces::project_clone::Clones::default(),
                clients: HashMap::new(),
                attachments: HashMap::new(),
                sessions: HashMap::new(),
                announced_dead_shells: std::collections::HashSet::new(),
                worktrees: HashMap::new(),
                start_failures: HashMap::new(),
                resume_skips: HashMap::new(),
                resume_waiting: HashMap::new(),
                env_received: HashMap::new(),
                binding_notices: HashMap::new(),
                context_tokens: Arc::default(),
                compactions: Arc::default(),
                reported_models: HashMap::new(),
                mode_switching: HashMap::new(),
                resumed: std::collections::HashSet::new(),
                event_streams: HashMap::new(),
                structured_inputs: HashMap::new(),
                queue_saves: None,
                queue_generation: 0,
                queue_saved: HashMap::new(),
                event_bounds: crate::sessions::structured::StreamBounds::default(),
                ended: HashMap::new(),
                env_include_cache: HashMap::new(),
                worktree_gates: HashMap::new(),
                starting: HashMap::new(),
                session_gates: HashMap::new(),
                sizes: HashMap::new(),
                carried: HashMap::new(),
                confirmations: crate::platform::mcp::confirm::Registry::default(),
                prompts: crate::sessions::permission::PromptRegistry::default(),
                model_picks: HashMap::new(),
                effort_picks: HashMap::new(),
                switching: HashMap::new(),
                views: Views::default(),
                attention_unsaved: false,
                write_wanted: Arc::default(),
                long_task_threshold_override: None,
                turn_clock_ahead: std::time::Duration::ZERO,
                reviews: crate::review::comments::Reviews::default(),
                runs: crate::coordination::runs::Runs::default(),
                attention_retry: AttentionRetry::default(),
                plan_usage: None,
                plan_usage_reported: HashMap::new(),
            }),
            next_id: AtomicU64::new(1),
            deferred_respawns: Mutex::new(HashMap::new()),
            respawn_backoff: std::sync::atomic::AtomicBool::new(false),
            peer_gateway: Mutex::new(None),
            area_watches: Mutex::new(BTreeMap::new()),
            dirty_areas: Arc::default(),
            task_tokens: crate::access::task_tokens::TaskTokens::in_base(
                &crate::access::task_tokens::TaskTokens::base_dir(),
            ),
            task_session_env: Mutex::default(),
            unanswered_writes: Mutex::default(),
            secrets: Arc::default(),
            project_identities: Mutex::default(),
            location_waits: Mutex::default(),
            task_allowlist: Mutex::default(),
            held_trackers: crate::trackers::held_trackers::HeldTrackers::default(),
            shared_tasks: Mutex::default(),
            task_origins: Mutex::default(),
            env_notice: std::sync::OnceLock::new(),
            memory: crate::platform::memory::MemoryHub::default(),
            claude_state: Arc::default(),
            sweeps: crate::sessions::resume::Sweeps::default(),
            // Armed from construction: a daemon spawned by a client that dies before handshaking
            // must not outlive the machine (G1).
            presence: Mutex::new(Presence::new(micold_core::platform::clock::now())),
            setup: Mutex::new(setup_runs),
            setup_store,
            setup_turn: Arc::default(),
            diagnostics: std::sync::OnceLock::new(),
            ssh_github_aliases,
            hooks: std::sync::OnceLock::new(),
            config: std::sync::OnceLock::new(),
            own_author: Default::default(),
            guards: Mutex::new(HashMap::new()),
            workspace_sessions: Mutex::new(std::collections::HashMap::new()),
            tool_server: std::sync::OnceLock::new(),
            relay: std::sync::OnceLock::new(),
            first_prompt_bound: Mutex::new(FIRST_PROMPT_BOUND),
            details_bound: Mutex::new(micold_core::trackers::issue_details::DETAILS_BOUND),
            prompt_lookup_bound: Mutex::new(PROMPT_LOOKUP_BOUND),
            issue_lookup: Mutex::new(None),
            github_api: Mutex::new(None),
            github_source: Mutex::new(None),
            jira_reads: Mutex::new(None),
            github_tokens_dir: Mutex::new(None),
            session_started: tokio::sync::broadcast::channel(64).0,
            auth_token: std::sync::OnceLock::new(),
            terminal_colors: TerminalColors::default(),
            history_store: std::sync::OnceLock::new(),
            interrupt_overdue: Mutex::new(crate::sessions::structured::INTERRUPT_OVERDUE),
            pasted_data_dir: std::sync::OnceLock::new(),
            ai_clis_dir: std::sync::OnceLock::new(),
            in_sandbox: std::sync::atomic::AtomicBool::new(false),
            history_directory_warned: std::sync::atomic::AtomicBool::new(false),
            saver: Mutex::new(history::Saver::default()),
            setting_change: Mutex::new(()),
            plan_usage_rejections: crate::sessions::plan_usage::Rejections::default(),
            plan_usage_feed: crate::sessions::plan_usage::Feed::default(),
            mode_reports: crate::sessions::plan_usage::Feed::default(),
            model_answers: crate::sessions::plan_usage::Feed::default(),
            effort_answers: crate::sessions::plan_usage::Feed::default(),
            conversation_reports: crate::sessions::plan_usage::Feed::default(),
            model_reports: crate::sessions::plan_usage::Feed::default(),
            prompt_endings: Arc::default(),
            input_feed: crate::sessions::plan_usage::Feed::default(),
            plan_usage_offer: Mutex::new(()),
        }
    }

    /// Record the `ai-clis` directory whose `offered.json` says which AI CLIs this daemon offers
    /// (feature 806). A no-op if already set; with none set, or no file in it, nothing changes.
    pub fn set_ai_clis_dir(&self, dir: PathBuf) {
        let _ = self.ai_clis_dir.set(dir);
    }

    /// Record whether this daemon runs in an app-owned container (its data directory is
    /// `sandbox::STATE_CONTAINER_DIR`). Only such a daemon has a setup turn: a host daemon sees the
    /// container's `offered.json` through the mounted state directory, and one that lists no CLI
    /// passes [`Self::offered_clis`]'s ownership check (#1439 review A-F1).
    pub fn set_in_sandbox(&self, in_sandbox: bool) {
        self.in_sandbox.store(in_sandbox, Ordering::Relaxed);
    }

    /// What a provisioning step recorded as installed, read afresh on each call (FR-012). Missing:
    /// `None`, today's behaviour. Malformed: ignored and logged.
    ///
    /// Also `None` for an offer naming a `bin` outside this daemon's `ai-clis` directory: provisioning
    /// installs under the provisioned daemon's own `<state>/ai-clis`, so such a file is another
    /// daemon's. A host daemon meets one because the host's state directory is the container's,
    /// mounted (`sandbox::STATE_CONTAINER_DIR`); it must not take the container's CLIs or `PATH`
    /// (1289 FR-008).
    pub fn offered_clis(&self) -> Option<micold_core::fleet::provision::ai_cli::Offered> {
        let dir = self.ai_clis_dir.get()?;
        match micold_core::fleet::provision::ai_cli::read_offered(dir) {
            Ok(Some(offered)) if offered.clis.iter().any(|c| !c.bin.starts_with(dir)) => None,
            Ok(offered) => offered,
            Err(why) => {
                tracing::warn!(dir = %dir.display(), %why, "offered.json ignored");
                None
            }
        }
    }

    /// `resolved` with the `PATH` an app-owned sandbox gives every spawn (feature 1289, contract
    /// toolchain-path P2): the offered CLIs' `bin` directories, then the sandbox home's
    /// `.local/bin`, then mise's shims folder, then `resolved`'s own `PATH`. `HOME`,
    /// `MISE_DATA_DIR` and `XDG_DATA_HOME` are read from `resolved` first, else from this process
    /// (FR-002). After it, the install defaults of #1439's contract sandbox-install-env I2
    /// (`NPM_CONFIG_PREFIX`, `CARGO_INSTALL_ROOT`, `GOBIN` under that `HOME`) for each one neither
    /// `resolved` nor this process sets (FR-015). Without an `offered.json` of its own (host and
    /// remote daemons, R2), `resolved` unchanged (FR-008, I1).
    fn with_sandbox_path(&self, resolved: ResolvedEnv) -> ResolvedEnv {
        self.with_sandbox_env(resolved, |name| std::env::var_os(name))
    }

    /// [`Self::with_sandbox_path`] with `own` as this process's environment.
    fn with_sandbox_env(
        &self,
        mut resolved: ResolvedEnv,
        own: impl Fn(&str) -> Option<std::ffi::OsString>,
    ) -> ResolvedEnv {
        let Some(offered) = self.offered_clis() else {
            return resolved;
        };
        let var = |name: &str| -> Option<PathBuf> {
            resolved
                .vars
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| std::ffi::OsString::from(v))
                .or_else(|| own(name))
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let install_env = micold_core::fleet::sandbox::toolchain_path::install_env_defaults(
            var("HOME").as_deref(),
            |name| var(name).map(PathBuf::into_os_string),
        );
        let input = micold_core::fleet::sandbox::toolchain_path::ToolchainPathInput {
            offered_bins: offered.clis.into_iter().map(|c| c.bin).collect(),
            home: var("HOME"),
            mise_data_dir: var("MISE_DATA_DIR"),
            xdg_data_home: var("XDG_DATA_HOME"),
            rest: session_path(&resolved.vars),
        };
        let joined = micold_core::fleet::sandbox::toolchain_path::toolchain_path(input)
            .to_string_lossy()
            .into_owned();
        match resolved
            .vars
            .iter_mut()
            .find(|(name, _)| name.eq_ignore_ascii_case("PATH"))
        {
            Some((_, value)) => *value = joined,
            None => resolved.vars.push(("PATH".to_string(), joined)),
        }
        resolved.vars.extend(
            install_env
                .into_iter()
                .map(|(name, value)| (name.to_string(), value.to_string_lossy().into_owned())),
        );
        resolved
    }

    /// Tell the AI agent about the sandbox (#1439 FR-019, BUG-1500): on a daemon with an
    /// `offered.json` of its own (container and Kubernetes, the predicate of
    /// [`Self::with_sandbox_env`]) that offers at least one CLI, write the guide to
    /// `$HOME/.micold/AGENTS.md` and merge its marked block into the user-level instruction file of
    /// each offered CLI that has one (Claude Code, Codex). An offer listing no CLI has no agent to
    /// tell, and is also what a host daemon may see through the mounted state directory, so it
    /// writes nothing. `own` is this process's environment (`HOME`, `CLAUDE_CONFIG_DIR`,
    /// `CODEX_HOME`). Each failure is logged and the next file still tried; nothing is fatal. When the
    /// guide cannot be written no block is added, as it would name a missing file.
    pub fn write_agent_guide(&self, own: impl Fn(&str) -> Option<std::ffi::OsString>) {
        use micold_core::fleet::sandbox::agent_guide::{
            guide_files, merge_block, pointer_block, GUIDE,
        };
        let Some(offered) = self.offered_clis().filter(|o| !o.clis.is_empty()) else {
            return;
        };
        let Some(home) = own("HOME").filter(|h| !h.is_empty()).map(PathBuf::from) else {
            tracing::warn!("no HOME: the sandbox guide for the AI agent is not written");
            return;
        };
        let files = guide_files(&home, own);
        let targets: Vec<&PathBuf> = files
            .instructions
            .iter()
            .filter(|(cli, _)| offered.clis.iter().any(|o| o.cli == *cli))
            .map(|(_, file)| file)
            .collect();
        // No offered CLI reads an instruction file we know, or no guide to point at: no block.
        if targets.is_empty() || !write_if_changed(&files.guide, |_| GUIDE.to_string()) {
            return;
        }
        let block = pointer_block(&files.guide);
        for file in targets {
            write_if_changed(file, |existing| merge_block(existing, &block));
        }
    }

    /// `available` limited to the CLIs `offered.json` lists, when there is one, and to those whose
    /// command is in the `bin` folder it names: a copy elsewhere on the spawn `PATH` (the home's
    /// `.local/bin`, feature 1289) is not the one the application installed. Then, always, to the
    /// CLIs the configuration file does not disable (#1532, contract row `enabled`, FR-013): a
    /// `[[ai.cli]]` entry with `enabled = false` hides that CLI regardless of install or `PATH`
    /// state, on every daemon kind.
    fn only_offered(&self, available: Vec<AiCli>) -> Vec<AiCli> {
        let available: Vec<AiCli> = available
            .into_iter()
            .filter(|cli| !self.ai_cli_disabled(*cli))
            .collect();
        match self.offered_clis() {
            Some(offered) => available
                .into_iter()
                .filter(|cli| {
                    offered
                        .clis
                        .iter()
                        .any(|o| o.cli == *cli && cli.provider().is_available(o.bin.as_os_str()))
                })
                .collect(),
            None => available,
        }
    }

    /// `which`'s own `[[ai.cli]]` entry in the live configuration (#1532), or `None` with no
    /// configuration file at all, or none naming `which`.
    /// The auto-compact setting of a worker session in `cwd` (#2891): the daemon's
    /// `[session.worker_auto_compact]` when `cwd` is a work order's task, else the CLI's own.
    fn worker_auto_compact_for(
        &self,
        cwd: &Path,
    ) -> micold_core::sessions::auto_compact::AutoCompact {
        use micold_core::sessions::auto_compact::AutoCompact;
        let is_worker = self
            .task_session_env
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains_key(cwd);
        if !is_worker {
            return AutoCompact::Default;
        }
        self.config
            .get()
            .map(|runtime| runtime.current())
            .and_then(|config| config.session.worker_auto_compact.setting().ok())
            .unwrap_or_default()
    }

    fn configured_ai_cli(
        &self,
        which: AiCli,
    ) -> Option<micold_core::platform::daemon_config::AiCli> {
        self.config
            .get()
            .map(|runtime| runtime.current())
            .and_then(|config| {
                config
                    .ai
                    .cli
                    .iter()
                    .find(|entry| entry.id.ai_cli() == which)
                    .cloned()
            })
    }

    /// Which T065 mount shape this daemon's own sign-in relink should target, from
    /// `daemon.kind`: `Some` only for a sandbox kind (`is_sandbox`, container or kubernetes) —
    /// `None` on host and SSH, where [`Self::relink_ai_cli_sign_ins_before_launch`] must not run
    /// at all (SC-008 forbids ever touching a host/SSH session's real sign-in file). `None` too
    /// with no configuration file: a daemon that was never told its own kind cannot know which
    /// mount shape to recompute, so it relinks nothing rather than guessing.
    fn ai_cli_secrets_base(&self) -> Option<micold_core::fleet::sandbox::SecretsBase> {
        use micold_core::fleet::sandbox::SecretsBase;
        use micold_core::platform::daemon_config::Kind;
        match self.config.get()?.current().daemon.kind {
            Kind::Container => Some(SecretsBase::ContainerAuth),
            Kind::Kubernetes => Some(SecretsBase::PodSignIn),
            Kind::Host | Kind::Ssh => None,
        }
    }

    /// Re-creates every AI CLI's sign-in symlink from its live path to where this sandbox's own
    /// mount actually delivered it (T065), right before an AI-CLI session spawns: a container or
    /// pod daemon is the process that already lives inside the sandbox
    /// (`crates/micold-daemon/src/sessions/supervisor.rs`'s `CommandBuilder` spawns the AI CLI directly,
    /// no further `exec` into anything), so a plain call here reaches the sandbox's own
    /// filesystem with no extra indirection. A no-op on host and SSH
    /// ([`Self::ai_cli_secrets_base`]), and never fatal to the session: one CLI's sign-in failing
    /// to link must not stop another's (FR-019), and this call only logs what relinked.
    fn relink_ai_cli_sign_ins_before_launch(&self, id: SessionId) {
        let Some(base) = self.ai_cli_secrets_base() else {
            return;
        };
        let Some(home) = std::env::var_os("HOME")
            .filter(|h| !h.is_empty())
            .map(PathBuf::from)
        else {
            tracing::debug!(session = %id.0, "HOME is unset; no AI CLI sign-in relinked");
            return;
        };
        for path in micold_core::fleet::sandbox::relink_ai_cli_sign_ins(&home, base) {
            tracing::debug!(
                session = %id.0,
                sign_in = %path.display(),
                "relinked AI CLI sign-in before launch"
            );
        }
    }

    /// Whether `which` is explicitly disabled by the configuration (contract row `enabled`):
    /// `enabled = false`, never the absence of an entry (default `true`).
    fn ai_cli_disabled(&self, which: AiCli) -> bool {
        self.configured_ai_cli(which)
            .and_then(|entry| entry.enabled)
            == Some(false)
    }

    /// Why a configured Claude `provider_file` cannot be used to start a session (#1952, FR-004):
    /// the key and path with `missing`, `unreadable` or `empty`, never the content. `None` for any
    /// other CLI, an entry without a provider, or a readable non-blank file.
    fn provider_file_refusal(&self, which: AiCli) -> Option<String> {
        let entry = self.configured_ai_cli(which)?;
        let file = entry.provider_file.as_ref()?;
        entry.provider?;
        let state = match file.read() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => "missing",
            Err(_) => "unreadable",
            Ok(value) if value.expose().trim().is_empty() => "empty",
            Ok(_) => return None,
        };
        Some(format!(
            "ai.cli[{}].provider_file: {}: {state}",
            entry.id.as_str(),
            file.path().display()
        ))
    }

    /// `which`'s configured `args` (contract row `args`), appended after its own launch args
    /// ([`micold_core::sessions::terminal::LaunchSpec::cli_args`]) — empty with no entry or no `args` set.
    fn ai_cli_args_for(&self, which: AiCli) -> Vec<String> {
        self.configured_ai_cli(which)
            .map(|entry| entry.args)
            .unwrap_or_default()
    }

    /// `choice`, or — only when it is [`ModelChoice::Default`] — the configured `model` (contract
    /// row `model`, Claude Code only; refused for any other CLI at `validate` time, V7), as the
    /// session's default when nothing more specific was chosen.
    fn effective_model_for(&self, which: AiCli, choice: ModelChoice) -> ModelChoice {
        if !choice.is_default() {
            return choice;
        }
        self.configured_ai_cli(which)
            .and_then(|entry| entry.model)
            .and_then(|name| micold_core::sessions::structured::model::ModelName::parse(&name).ok())
            .map(ModelChoice::Named)
            .unwrap_or(choice)
    }

    /// The `apiKeyHelper` command for `which`'s per-session settings (#1532, contract row
    /// `api_key_file`): `<this executable> ai-key <cli>`, only for a CLI whose key reaches it that
    /// way ([`micold_core::platform::daemon_config::ai_cli::uses_api_key_helper`]) and only when one is
    /// actually configured. `None` with no current executable path either: that makes a missing
    /// helper, not a wrong one.
    fn api_key_helper_for(&self, which: AiCli) -> Option<String> {
        use micold_core::platform::daemon_config::ai_cli::uses_api_key_helper;
        let cli = self.configured_ai_cli(which)?;
        if cli.api_key_file.is_none() || !uses_api_key_helper(cli.id) {
            return None;
        }
        let exe = std::env::current_exe().ok()?;
        Some(format!(
            "{} ai-key {}",
            crate::sessions::hooks::shell_quoted(&exe),
            crate::access::ai_key::cli_arg(which),
        ))
    }

    /// Record the data directory pasted images are kept in (feature 487). A no-op if already set.
    pub fn set_pasted_data_dir(&self, dir: PathBuf) {
        let _ = self.pasted_data_dir.set(dir);
    }

    /// The data directory, once the service recorded it ([`Self::set_pasted_data_dir`]).
    pub fn data_dir(&self) -> Option<&Path> {
        self.pasted_data_dir.get().map(PathBuf::as_path)
    }

    // --- #2460 M1: coordinator state areas (FR-017 to FR-020) ---

    /// Start a coordinator's session in its state area (`CoordinatorSessionStart`,
    /// contracts/link-protocol.md): create the area unless `require_existing` (then a missing one
    /// is [`StartRefusal::AreaMissing`] and nothing is made), register its tagged project, watch
    /// it, and create one structured session at its worktree, role coordinator at depth 0. The
    /// caller starts the session. **Blocking**: it runs `git`.
    pub fn start_coordinator_session(
        &self,
        coordinator: &str,
        name: &str,
        provider: AiCli,
        require_existing: bool,
    ) -> Result<
        crate::coordination::state_area::Started,
        crate::coordination::state_area::StartRefusal,
    > {
        use crate::coordination::state_area::{StartRefusal, StateArea, WORKTREE};
        let data = self.data_dir().ok_or(StartRefusal::NoDataDir)?;
        let area = StateArea::at(data, coordinator).map_err(StartRefusal::InvalidId)?;
        if require_existing && !area.exists_once_shaped() {
            return Err(StartRefusal::AreaMissing);
        }
        let area_created = area.ensure(name).map_err(StartRefusal::Io)?;
        area.ensure_identity().map_err(StartRefusal::Io)?;
        if area_created {
            self.dirty_areas.mark(coordinator);
        }
        let tag = micold_core::workspaces::project::CoordinatorAreaTag {
            coordinator: coordinator.to_string(),
            name: name.to_string(),
        };
        self.lock()
            .catalog
            .register_area_project(
                area.repo(),
                tag,
                &micold_core::workspaces::fs_scan::StdFolderScanner::new(),
            )
            .map_err(StartRefusal::Io)?;
        self.watch_area(&area);
        self.refresh_worktrees(area.repo());
        // A restart after the session ended (FR-009): a session that no longer runs in the area
        // is archived, so the new one takes its place (review A M3 F6). One that runs holds it.
        if require_existing {
            let mut inner = self.lock();
            if let Some((ended, false)) = inner.catalog.occupant(area.repo(), WORKTREE) {
                if !inner.sessions.contains_key(&ended) {
                    inner
                        .catalog
                        .archive_session(ended)
                        .map_err(StartRefusal::Io)?;
                }
            }
        }
        let session = self
            .create_session_in_mode(
                area.repo(),
                WORKTREE,
                provider,
                SessionKind::Structured,
                PermissionMode::Default,
                micold_core::sessions::occupancy::Additional::No,
                micold_core::workspaces::depth::Standing::coordinator_area(),
            )
            .map_err(StartRefusal::Create)?;
        if let Some(hooks) = self.hooks.get() {
            let config = self.config_current();
            let section = config.as_ref().map(|c| &c.coordinator);
            hooks.set_coordinator_rules(
                session,
                micold_core::coordination::coordinator_permissions::resolve(
                    &area.worktree(),
                    section.and_then(|c| c.allow.as_deref()),
                    section.and_then(|c| c.ask.as_deref()),
                ),
            );
        }
        Ok(crate::coordination::state_area::Started {
            session,
            area_created,
        })
    }

    /// Lay out the workspace root of a several-repository task and create its session there
    /// (`WorkspaceProvision`, #2778 M2, FR-090 to FR-097): the root is `<data>/workspaces/<unit>`,
    /// registered as a tagged project (announced to no orchestrator, like a state area), the
    /// session a worker at the root whose settings file carries the plan's deny rules. The guard
    /// stays off for it: the root's links lead outside it, and the deny rules are the boundary.
    /// The caller starts the session. **Blocking**: it reads the worktrees.
    pub fn start_workspace_session(
        &self,
        unit: &str,
        name: &str,
        provider: AiCli,
        worktrees: &[(String, PathBuf)],
        harness: &str,
        access: Option<&micold_core::coordination::work_order::WorkspaceAccess>,
    ) -> Result<
        (
            SessionId,
            micold_core::workspaces::multi_repository::WorkspacePlan,
        ),
        crate::workspaces::workspace_root::WorkspaceRefusal,
    > {
        if !valid_unit(unit) {
            return Err(crate::workspaces::workspace_root::WorkspaceRefusal::InvalidUnit);
        }
        if !worktrees.iter().any(|(label, _)| label == harness) {
            return Err(crate::workspaces::workspace_root::WorkspaceRefusal::HarnessMissing);
        }
        let data = self
            .data_dir()
            .ok_or(crate::workspaces::workspace_root::WorkspaceRefusal::NoDataDir)?;
        let root = data.join("workspaces").join(unit);
        let plan = crate::workspaces::workspace_root::provision_workspace(
            &root,
            worktrees,
            harness,
            &managed_deny(),
        )
        .map_err(crate::workspaces::workspace_root::WorkspaceRefusal::Io)?;
        let tag = workspace_tag(unit, name);
        self.lock()
            .catalog
            .register_area_project(
                &root,
                tag,
                &micold_core::workspaces::fs_scan::StdFolderScanner::new(),
            )
            .map_err(crate::workspaces::workspace_root::WorkspaceRefusal::Io)?;
        let root = micold_core::workspaces::project::canonicalize_best_effort(&root);
        // Held before the session is made, so its first process has it (#2816, FR-002).
        if let Some(access) = access {
            self.begin_workspace_task(access, &root)
                .map_err(crate::workspaces::workspace_root::WorkspaceRefusal::Io)?;
        }
        let session = self
            .create_session_in_mode(
                &root,
                "",
                provider,
                SessionKind::Structured,
                PermissionMode::Default,
                micold_core::sessions::occupancy::Additional::No,
                micold_core::workspaces::depth::Standing::worker(
                    micold_core::workspaces::depth::Depth(0),
                ),
            )
            .map_err(crate::workspaces::workspace_root::WorkspaceRefusal::Create)?;
        self.note_workspace(session, worktrees, plan.deny.clone());
        Ok((session, plan))
    }

    /// What a workspace session is started with besides its root: one directory per repository and
    /// the plan's deny rules. The guard is off for it ([`Self::start_workspace_session`]).
    fn note_workspace(
        &self,
        session: SessionId,
        worktrees: &[(String, PathBuf)],
        deny: Vec<String>,
    ) {
        if let Some(hooks) = self.hooks.get() {
            hooks.set_workspace_deny(session, deny);
        }
        self.set_session_guard(session, crate::sessions::hooks::GuardState::Off);
        self.workspace_sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(
                session,
                worktrees.iter().map(|(_, path)| path.clone()).collect(),
            );
    }

    /// Hold the access of unit `unit`'s workspace session again (`WorkspaceHold`, #2816, FR-013,
    /// FR-014). After a restart the root is listed again with its recorded sessions, which the
    /// caller resumes: `Ok(true)` then. A unit whose session this daemon does not have is
    /// `NotFound`, and holds nothing. **Blocking**.
    pub fn hold_workspace(
        &self,
        unit: &str,
        session: SessionId,
        worktrees: &[(String, PathBuf)],
        harness: &str,
        access: &micold_core::coordination::work_order::WorkspaceAccess,
    ) -> io::Result<bool> {
        let missing = || {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("no workspace session of unit {unit}"),
            )
        };
        let root = self
            .data_dir()
            .filter(|_| valid_unit(unit))
            .map(|data| data.join("workspaces").join(unit))
            .filter(|root| root.is_dir())
            .ok_or_else(missing)?;
        let root = micold_core::workspaces::project::canonicalize_best_effort(&root);
        let (plan, _) =
            crate::workspaces::workspace_root::workspace_plan(worktrees, harness, &managed_deny())?;
        // Before its session is listed: from then on a resume sweep may start it.
        self.begin_workspace_task(access, &root)?;
        self.note_workspace(session, worktrees, plan.deny);
        let restored = self.area_of(&root).is_none()
            && self.restore_tagged_project(&root, workspace_tag(unit, unit)) > 0;
        let there = self
            .lock()
            .catalog
            .workspace()
            .find_session(session)
            .is_some_and(|(project, _)| project == root);
        if !there {
            self.workspace_sessions
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .remove(&session);
            self.end_vacant_locations();
            return Err(missing());
        }
        Ok(restored)
    }

    /// Whether `coordinator`'s area is on this daemon, its lost worktree aside (#2460 M5).
    pub fn has_coordinator_area(&self, coordinator: &str) -> bool {
        self.data_dir()
            .and_then(|data| crate::coordination::state_area::StateArea::at(data, coordinator).ok())
            .is_some_and(|area| area.exists())
    }

    /// Restore a coordinator's area from the orchestrator's backup `bundle`
    /// (`CoordinatorAreaRestore`, #2460 M5, FR-024): a restored area's tagged project is registered
    /// and the area watched, as a created one's is. An area that is there is left as it is. A bundle
    /// that does not verify is `InvalidData` and leaves nothing. **Blocking**: it runs `git`.
    pub fn restore_coordinator_area(
        &self,
        coordinator: &str,
        name: &str,
        bundle: &[u8],
    ) -> io::Result<crate::coordination::state_area::Restore> {
        use crate::coordination::state_area::{Restore, StateArea};
        let data = self
            .data_dir()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no data directory"))?;
        let area = StateArea::at(data, coordinator)?;
        let restore = area.restore(bundle)?;
        if matches!(restore, Restore::Restored { .. }) {
            let tag = micold_core::workspaces::project::CoordinatorAreaTag {
                coordinator: coordinator.to_string(),
                name: name.to_string(),
            };
            self.lock().catalog.register_area_project(
                area.repo(),
                tag,
                &micold_core::workspaces::fs_scan::StdFolderScanner::new(),
            )?;
            self.watch_area(&area);
            self.refresh_worktrees(area.repo());
        }
        Ok(restore)
    }

    /// Replace the area's `ledger.md` and commit it (`CoordinatorLedgerWrite`). `NotFound` when
    /// the area is absent. **Blocking**.
    pub fn write_coordinator_ledger(&self, coordinator: &str, content: &str) -> io::Result<()> {
        let data = self
            .data_dir()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no data directory"))?;
        crate::coordination::state_area::StateArea::at(data, coordinator)?.write_ledger(content)?;
        self.dirty_areas.mark(coordinator);
        Ok(())
    }

    /// The areas with a commit not yet backed up (#2460 M4, FR-022).
    pub fn dirty_areas(&self) -> &Arc<crate::coordination::state_area::DirtyAreas> {
        &self.dirty_areas
    }

    /// The ids of the coordinators whose area is on this daemon, sorted. **Blocking**.
    pub fn area_ids(&self) -> Vec<String> {
        let Some(data) = self.data_dir() else {
            return Vec::new();
        };
        crate::coordination::state_area::existing(data)
            .into_iter()
            .filter(|id| {
                crate::coordination::state_area::StateArea::at(data, id).is_ok_and(|a| a.exists())
            })
            .collect()
    }

    /// The backup bundle of `coordinator`'s area over `cap` (#2460 M4, FR-022), `None` when the
    /// area is not here. **Blocking**: it runs `git`.
    pub fn area_bundle(
        &self,
        coordinator: &str,
        cap: u64,
    ) -> io::Result<Option<crate::coordination::state_area::AreaBundle>> {
        let Some(data) = self.data_dir() else {
            return Ok(None);
        };
        let area = crate::coordination::state_area::StateArea::at(data, coordinator)?;
        if !area.exists() {
            return Ok(None);
        }
        area.bundle(cap).map(Some)
    }

    /// Remove a coordinator's area (`CoordinatorAreaRemove`, FR-020): stop its watcher, forget its
    /// project with its sessions, delete its directory. An absent area is a success. Returns the
    /// sessions' processes for the caller to kill outside the lock. **Blocking**.
    pub fn remove_coordinator_area(&self, coordinator: &str) -> io::Result<Vec<Arc<PtySession>>> {
        let Some(data) = self.data_dir() else {
            return Ok(Vec::new());
        };
        let area = crate::coordination::state_area::StateArea::at(data, coordinator)?;
        self.area_watches
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(coordinator);
        let known = self.lock().catalog.area_of(area.repo()).is_some();
        let ptys = if known {
            self.forget_project(area.repo())?
        } else {
            Vec::new()
        };
        area.remove()?;
        Ok(ptys)
    }

    /// Watch every area found under the data directory again (FR-019 after a restart).
    /// **Blocking**: reads the directory.
    pub fn watch_existing_areas(&self) {
        let Some(data) = self.data_dir() else {
            return;
        };
        for id in crate::coordination::state_area::existing(data) {
            match crate::coordination::state_area::StateArea::at(data, &id) {
                Ok(area) if area.exists() => self.watch_area(&area),
                _ => {}
            }
        }
    }

    /// List the areas of this daemon's disk that its catalog does not hold, with their recorded
    /// sessions (#2816, US3 s3), for the resume sweep. A stateless daemon starts with no project,
    /// and an area is no project the orchestrator could list again. Returns how many sessions came
    /// back. **Blocking**.
    pub fn restore_existing_areas(&self) -> usize {
        let Some(data) = self.data_dir() else {
            return 0;
        };
        let mut restored = 0;
        for id in crate::coordination::state_area::existing(data) {
            let area = match crate::coordination::state_area::StateArea::at(data, &id) {
                Ok(area) if area.exists() && self.area_of(area.repo()).is_none() => area,
                _ => continue,
            };
            let tag = micold_core::workspaces::project::CoordinatorAreaTag {
                name: area.name().unwrap_or_else(|| id.clone()),
                coordinator: id,
            };
            restored += self.restore_tagged_project(area.repo(), tag);
        }
        restored
    }

    /// Register `root` with `tag` and add the sessions recorded for it.
    fn restore_tagged_project(
        &self,
        root: &Path,
        tag: micold_core::workspaces::project::CoordinatorAreaTag,
    ) -> usize {
        let scanner = micold_core::workspaces::fs_scan::StdFolderScanner::new();
        let registered = self
            .lock()
            .catalog
            .register_area_project(root, tag, &scanner);
        if let Err(error) = registered {
            tracing::warn!(root = %root.display(), %error, "could not list it again");
            return 0;
        }
        self.refresh_worktrees(root);
        self.restore_session_records(root)
    }

    /// The coordinator `project` is the state area of, when it is one (#2460 FR-018).
    pub fn area_of(
        &self,
        project: &Path,
    ) -> Option<micold_core::workspaces::project::CoordinatorAreaTag> {
        self.lock().catalog.area_of(project)
    }

    fn watch_area(&self, area: &crate::coordination::state_area::StateArea) {
        let mut watches = self.area_watches.lock().unwrap_or_else(|e| e.into_inner());
        if watches.contains_key(area.coordinator()) {
            return;
        }
        match area.watch(&self.dirty_areas) {
            Ok(watch) => {
                watches.insert(area.coordinator().to_string(), watch);
            }
            Err(e) => {
                tracing::warn!(coordinator = %area.coordinator(), error = %e, "the state area is not watched; its changes are not committed");
            }
        }
    }

    /// Record where terminal histories are saved (feature 041). A no-op if already set.
    ///
    /// Takes the stored setting: with saving off, every file in the directory is deleted now,
    /// before any session is started (feature 041, FR-033). **Blocking** in that case.
    pub fn set_history_store(&self, store: micold_core::sessions::terminal_history::HistoryStore) {
        let enabled = self.lock().catalog.save_terminal_history();
        let store = store.with_enabled(enabled);
        if !enabled {
            self.log_undeleted(&store.purge());
        }
        let store = Arc::new(store);
        if self.history_store.set(Arc::clone(&store)).is_ok() {
            self.lock().queue_saves = spawn_queue_writer(store);
        }
    }

    /// How long an interrupt goes unanswered before every window is told it is overdue (#941
    /// FR-015).
    pub fn interrupt_overdue(&self) -> std::time::Duration {
        *self
            .interrupt_overdue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Shorten (or lengthen) the interrupt's overdue bound, so a test need not wait 10 s to see
    /// it pass.
    pub fn set_interrupt_overdue(&self, bound: std::time::Duration) {
        *self
            .interrupt_overdue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = bound;
    }

    /// The scheme sessions answer colour queries for (`006` FR-003a, BUG-007). Clones share it.
    pub fn terminal_colors(&self) -> &TerminalColors {
        &self.terminal_colors
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().expect("daemon state mutex poisoned")
    }

    /// A snapshot of who is connected, for the idle rule and for tests (data-model G1).
    ///
    /// By value, and `Presence` is `Copy`: the rule is a pure function of a snapshot, so handing
    /// out a reference into the lock would let a caller hold it across an evaluation for no gain.
    pub fn presence(&self) -> Presence {
        *self.presence.lock().expect("presence mutex poisoned")
    }

    /// Record the diagnostics handle at startup so the `LogLocation`/`RecentErrors`/`SetLogLevel`
    /// RPCs can serve it (FR-043–046). A no-op if already set.
    pub fn set_diagnostics(&self, logging: crate::platform::logging::Logging) {
        let _ = self.diagnostics.set(logging);
    }

    /// The diagnostics handle, if logging was initialised (absent in tests / ephemeral catalog).
    pub fn diagnostics(&self) -> Option<&crate::platform::logging::Logging> {
        self.diagnostics.get()
    }

    /// How long `create_session` waits for a new session to be ready for its first prompt.
    pub fn first_prompt_bound(&self) -> std::time::Duration {
        *self
            .first_prompt_bound
            .lock()
            .expect("first-prompt bound poisoned")
    }

    /// Replace how `github_issue` reaches GitHub, so a test injects a fake. The factory is given
    /// the project's path and answers `None` for "no `gh` on this machine". Nothing else calls it.
    pub fn set_issue_lookup(
        &self,
        factory: impl Fn(&Path) -> Option<Arc<dyn micold_core::trackers::github::IssueLookup>>
            + Send
            + Sync
            + 'static,
    ) {
        *self.issue_lookup.lock().expect("issue lookup poisoned") = Some(Arc::new(factory));
    }

    /// Point the issue reads made with a task's token at another GitHub API (tests).
    pub fn set_github_api(&self, base: String) {
        *self.github_api.lock().expect("github api poisoned") = Some(base);
    }

    /// [`Self::issue_lookup`] for a call made from `cwd` (BUG-2222): with the token of the task
    /// held there, over the GitHub API as the orchestrator reads it (#2126 FR-018), so an
    /// orchestrator's daemon, which has no `gh` sign-in of its own, can read. Only a token of a
    /// project on github.com goes to GitHub's API (review A F6); with none to use (no task, no
    /// token mapped, another host) it is [`Self::issue_lookup`], as before (F4). **Blocking**.
    pub fn issue_lookup_at(
        &self,
        project: &Path,
        cwd: &Path,
    ) -> Option<Arc<dyn micold_core::trackers::github::IssueLookup>> {
        let injected = self
            .issue_lookup
            .lock()
            .expect("issue lookup poisoned")
            .is_some();
        let token = self
            .task_at(cwd)
            .filter(|_| !injected)
            .filter(|task| {
                self.task_tokens
                    .project_of(task)
                    .is_some_and(|p| p.starts_with("remote:github.com/"))
            })
            .and_then(
                |task| match self.task_tokens.answer_at(&task, Instant::now()) {
                    crate::access::task_tokens::Answer::Token(token) => Some(token),
                    crate::access::task_tokens::Answer::Denied(_) => None,
                },
            );
        let Some(token) = token else {
            return self.issue_lookup(project);
        };
        let base = self
            .github_api
            .lock()
            .expect("github api poisoned")
            .clone()
            .unwrap_or_else(crate::trackers::github_http::base_url);
        let http = crate::trackers::github_http::HttpGh::new(&base, token);
        Some(Arc::new(micold_core::trackers::github::GhCli::over(
            Arc::new(http),
        )))
    }

    /// What reads an issue for a call in `project` (550 FR-008): the injected lookup, else the
    /// user's own `gh` found as the form finds it (the project's environment-include `PATH`, then
    /// the process's). `None` when there is no `gh`. **Blocking**: it may source the environment.
    pub fn issue_lookup(
        &self,
        project: &Path,
    ) -> Option<Arc<dyn micold_core::trackers::github::IssueLookup>> {
        let injected = self
            .issue_lookup
            .lock()
            .expect("issue lookup poisoned")
            .clone();
        if let Some(factory) = injected {
            return factory(project);
        }
        Some(Arc::new(self.host_gh(project)?))
    }

    /// Replace how the web's issue list and review status reach GitHub, so a test injects a fake
    /// (#2061 M4c1). The factory answers `None` for "no `gh` on this machine".
    pub fn set_github_source(
        &self,
        factory: impl Fn(&Path) -> Option<Arc<dyn crate::trackers::github_reads::GithubSource>>
            + Send
            + Sync
            + 'static,
    ) {
        *self.github_source.lock().expect("github source poisoned") = Some(Arc::new(factory));
    }

    /// What reads issues and pull requests for the web in `project` (#2061 M4c1, decision D7):
    /// the injected source, else this machine's own `gh`, found as [`Self::issue_lookup`] finds
    /// it. `None` when there is no `gh`. **Blocking**: it may source the environment.
    pub fn github_source(
        &self,
        project: &Path,
    ) -> Option<Arc<dyn crate::trackers::github_reads::GithubSource>> {
        let injected = self
            .github_source
            .lock()
            .expect("github source poisoned")
            .clone();
        if let Some(factory) = injected {
            return factory(project);
        }
        Some(Arc::new(self.host_gh(project)?))
    }

    /// Replace how the web's ticket list reaches Jira and where it finds the token files, so a
    /// test injects a fake (#2061 M4c3).
    pub fn set_jira_reads(
        &self,
        source: Arc<dyn micold_core::trackers::jira::JiraSource>,
        tokens: PathBuf,
    ) {
        *self.jira_reads.lock().expect("jira reads poisoned") = Some((source, tokens));
    }

    /// What reads Jira for the web: the injected source, else Jira Cloud (#2061 M4c3).
    pub fn jira_source(&self) -> Arc<dyn micold_core::trackers::jira::JiraSource> {
        match &*self.jira_reads.lock().expect("jira reads poisoned") {
            Some((source, _)) => Arc::clone(source),
            None => Arc::new(crate::trackers::jira_reads::JiraCloud::default()),
        }
    }

    /// The directory this machine's Jira token files live in (decision D7): the injected one,
    /// else `<data_dir>/jira`; `None` when there is no data directory.
    pub fn jira_token_dir(&self) -> Option<PathBuf> {
        match &*self.jira_reads.lock().expect("jira reads poisoned") {
            Some((_, dir)) => Some(dir.clone()),
            None => micold_core::workspaces::store::jira_token_dir(),
        }
    }

    /// This machine's own `gh` for a call in `project`: the project's environment-include `PATH`,
    /// then the process's. `None` when there is none. **Blocking**: it may source the environment.
    fn host_gh(&self, project: &Path) -> Option<micold_core::trackers::github::GhCli> {
        let vars = self.env_include_vars_for(project);
        let gh = micold_core::trackers::github::locate_gh_on_host(
            micold_core::trackers::github::env_include_path(&vars),
            &std::env::var("PATH").unwrap_or_default(),
        )?;
        Some(micold_core::trackers::github::GhCli::new(gh))
    }

    /// Replace where the GitHub token and its opt-in are kept, so a test uses a directory of its
    /// own (#2061 M5d2).
    pub fn set_github_tokens_dir(&self, dir: PathBuf) {
        *self
            .github_tokens_dir
            .lock()
            .expect("github tokens dir poisoned") = Some(dir);
    }

    /// The directory the stored GitHub token and its opt-in live in: the injected one, else
    /// `<data_dir>/github`; `None` when there is no data directory.
    pub fn github_tokens_dir(&self) -> Option<PathBuf> {
        self.github_tokens_dir
            .lock()
            .expect("github tokens dir poisoned")
            .clone()
            .or_else(micold_core::trackers::github_tokens::dir)
    }

    /// Where migration step 1 keeps its marker: the GitHub tokens directory, beside the token
    /// file it guards (#2126 M6); `io_failed` when there is no data directory.
    pub fn migration_dir(&self) -> Result<PathBuf, (&'static str, String)> {
        self.github_tokens_dir()
            .ok_or_else(|| ("io_failed", "this machine has no data directory".to_owned()))
    }

    /// The opt-in and whether a token is stored (#2061 M5d2). Never the token. **Blocking.**
    pub fn github_tokens_state(&self) -> (bool, bool) {
        self.github_tokens_dir().map_or((false, false), |dir| {
            (
                micold_core::trackers::github_tokens::is_enabled(&dir),
                micold_core::trackers::github_tokens::token_saved(&dir),
            )
        })
    }

    /// Turn the "GitHub tokens" opt-in on or off, answering the state after it (#2061 M5d2).
    /// A failed write is `io_failed`. **Blocking.**
    pub fn set_github_tokens_enabled(
        &self,
        enabled: bool,
    ) -> Result<(bool, bool), (&'static str, String)> {
        let io_failed = |err: std::io::Error| {
            tracing::warn!(kind = ?err.kind(), "the GitHub tokens opt-in could not be written");
            ("io_failed", "the setting could not be saved".to_owned())
        };
        let Some(dir) = self.github_tokens_dir() else {
            return Err(("io_failed", "this machine has no data directory".to_owned()));
        };
        let _one_at_a_time = self
            .setting_change
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        micold_core::trackers::github_tokens::set_enabled(&dir, enabled).map_err(io_failed)?;
        Ok(self.github_tokens_state())
    }

    /// Store this machine's GitHub token (mode 0600), or remove it for `None`, answering the state
    /// after it (#2061 M5d2): `invalid_token` for a blank or malformed token, `io_failed` for a
    /// failed write. Neither the refusal nor the log carries the token. **Blocking.**
    pub fn set_github_token(
        &self,
        token: Option<&str>,
    ) -> Result<(bool, bool), (&'static str, String)> {
        use micold_core::trackers::github_tokens::{parse_token, save_token, TokenRefusal};
        let io_failed = |err: std::io::Error| {
            tracing::warn!(kind = ?err.kind(), "the GitHub token file could not be written");
            (
                "io_failed",
                "the GitHub token could not be saved".to_owned(),
            )
        };
        let Some(dir) = self.github_tokens_dir() else {
            return match token {
                None => Ok((false, false)),
                Some(_) => Err(("io_failed", "this machine has no data directory".to_owned())),
            };
        };
        let token = match token.map(parse_token).transpose() {
            Ok(token) => token,
            Err(TokenRefusal::Blank) => {
                return Err(("invalid_token", "the GitHub token is blank".to_owned()))
            }
            Err(TokenRefusal::Malformed) => {
                return Err((
                    "invalid_token",
                    "the GitHub token has spaces or line breaks in it".to_owned(),
                ))
            }
        };
        let _one_at_a_time = self
            .setting_change
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        save_token(&dir, token).map_err(io_failed)?;
        Ok(self.github_tokens_state())
    }

    /// Whether a Jira API token for `project` is stored on this machine (#2061 M5c2). **Blocking.**
    pub fn jira_token_saved(&self, project: &Path) -> bool {
        self.jira_token_dir()
            .and_then(|dir| crate::trackers::jira_reads::read_token(&dir, project))
            .is_some()
    }

    /// Store `project`'s Jira API token in this machine's token file (mode 0600), or remove the
    /// file for `None` (#2061 M5c2). Answers whether a token is stored now, or a refusal `(code,
    /// message)`: `invalid_token` for a blank token, `io_failed` for a failed write. Neither the
    /// refusal nor the log carries the token. **Blocking.**
    pub fn set_jira_token(
        &self,
        project: &Path,
        token: Option<&str>,
    ) -> Result<bool, (&'static str, String)> {
        let io_failed = |err: std::io::Error| {
            tracing::warn!(kind = ?err.kind(), "the Jira token file could not be written");
            ("io_failed", "the Jira token could not be saved".to_owned())
        };
        let Some(dir) = self.jira_token_dir() else {
            return match token {
                None => Ok(false),
                Some(_) => Err(("io_failed", "this machine has no data directory".to_owned())),
            };
        };
        // One token write at a time: `owner_only::write` stages every write of a file in the same
        // temporary file, so two at once could rename an empty one into place.
        let _one_at_a_time = self
            .setting_change
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(token) = token else {
            return match std::fs::remove_file(micold_core::workspaces::store::jira_token_path(
                &dir, project,
            )) {
                Ok(()) => Ok(false),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
                Err(err) => Err(io_failed(err)),
            };
        };
        let token = micold_core::trackers::jira::ApiToken::parse(token)
            .map_err(|_| ("invalid_token", "the Jira token is blank".to_owned()))?;
        micold_core::platform::owner_only::write(
            &dir,
            &micold_core::workspaces::store::jira_token_file_name(project),
            token.expose().as_bytes(),
        )
        .map_err(io_failed)?;
        Ok(true)
    }

    /// Replace the label-to-type mapping (#2061 M5c2), checked first: a blank or repeated label is
    /// refused `invalid_mapping`, a failed write `io_failed`. Labels are stored trimmed. Answers the
    /// mapping read back while no other change can land. **Blocking.**
    pub fn set_label_mapping(
        &self,
        mut entries: Vec<micold_core::trackers::issue_types::LabelTypeEntry>,
    ) -> Result<Vec<micold_core::trackers::issue_types::LabelTypeEntry>, (&'static str, String)>
    {
        if let Err(bad) = micold_core::trackers::issue_types::validate_mapping(&entries) {
            let what = match bad.kind {
                micold_core::trackers::issue_types::MappingErrorKind::Blank => {
                    "is blank".to_owned()
                }
                micold_core::trackers::issue_types::MappingErrorKind::Duplicate { of } => {
                    format!("repeats entry {}", of + 1)
                }
            };
            return Err((
                "invalid_mapping",
                format!("the label of entry {} {what}", bad.index + 1),
            ));
        }
        let _one_at_a_time = self
            .setting_change
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for entry in &mut entries {
            entry.label = entry.label.trim().to_owned();
        }
        let mut inner = self.lock();
        inner.catalog.set_label_mapping(entries).map_err(|err| {
            tracing::warn!(%err, "the label mapping could not be saved");
            (
                "io_failed",
                "the label mapping could not be saved".to_owned(),
            )
        })?;
        Ok(inner.catalog.label_mapping())
    }

    /// The label-to-type mapping as it is saved now (550 FR-005). **Blocking.**
    pub fn label_mapping(&self) -> Vec<micold_core::trackers::issue_types::LabelTypeEntry> {
        self.lock().catalog.label_mapping()
    }

    /// The AI CLI a new session runs when none is named (the Settings default).
    pub fn default_ai_cli(&self) -> AiCli {
        self.lock().catalog.settings_wire().default_ai_cli
    }

    /// The default prompt template text (feature 1161); empty when none is set.
    pub fn default_prompt_template(&self) -> String {
        self.lock().catalog.settings_wire().default_prompt_template
    }

    /// Hear of every session start that finishes from now on (see `session_started`).
    pub fn subscribe_session_started(&self) -> tokio::sync::broadcast::Receiver<SessionId> {
        self.session_started.subscribe()
    }

    /// Tell every listener that `session`'s start has finished.
    pub fn announce_session_started(&self, session: SessionId) {
        // No listener (no window connected) is not an error.
        let _ = self.session_started.send(session);
    }

    /// How long a `github_issue` call waits for the issue's details after the read starts (837
    /// FR-011): `micold_core::trackers::issue_details::DETAILS_BOUND` unless a test shortened it.
    pub fn details_bound(&self) -> std::time::Duration {
        *self.details_bound.lock().expect("details bound poisoned")
    }

    /// How long a default prompt waits for the issue's title and body (1161 FR-012):
    /// [`PROMPT_LOOKUP_BOUND`] unless a test shortened it.
    pub fn prompt_lookup_bound(&self) -> std::time::Duration {
        *self
            .prompt_lookup_bound
            .lock()
            .expect("prompt lookup bound poisoned")
    }

    /// Shorten the prompt lookup bound, so a test need not wait 5 s to see it pass.
    pub fn set_prompt_lookup_bound(&self, bound: std::time::Duration) {
        *self
            .prompt_lookup_bound
            .lock()
            .expect("prompt lookup bound poisoned") = bound;
    }

    /// Shorten (or lengthen) the details bound, so a test need not wait 10 s to see it pass.
    pub fn set_details_bound(&self, bound: std::time::Duration) {
        *self.details_bound.lock().expect("details bound poisoned") = bound;
    }

    /// Shorten (or lengthen) the first-prompt bound, so a test need not wait 60 s to see it pass.
    pub fn set_first_prompt_bound(&self, bound: std::time::Duration) {
        *self
            .first_prompt_bound
            .lock()
            .expect("first-prompt bound poisoned") = bound;
    }

    /// Bound the event streams of structured sessions started from now on (feature 938), so a test
    /// need not write 5,000 events to see eviction or 1,024 to see a viewer lag.
    pub fn set_event_stream_bounds(&self, bounds: crate::sessions::structured::StreamBounds) {
        self.lock().event_bounds = bounds;
    }

    /// Override the turn duration from which a finished turn is **Long task finished**, so a test
    /// need not wait a minute for a long turn (feature 613, C2). It wins over the stored setting.
    /// Nothing else calls it.
    pub fn set_long_task_threshold(&self, threshold: std::time::Duration) {
        self.lock().long_task_threshold_override = Some(threshold);
    }

    /// Move the turn clock forward by `by`, so a test makes a turn long without sleeping and a
    /// short turn stays short however slow the machine is (feature 613, T071). Nothing else calls
    /// it.
    pub fn advance_turn_clock(&self, by: std::time::Duration) {
        self.lock().turn_clock_ahead += by;
    }

    /// The long-task threshold the next turn end is judged by: a test's override, else the stored
    /// setting (feature 613, C2, FR-013). This is what the turn-end paths read.
    pub fn effective_long_task_threshold(&self) -> std::time::Duration {
        self.lock().effective_long_task_threshold()
    }

    /// Record the loopback hook receiver at startup so AI-CLI spawns can be pointed at it (US2,
    /// T045/T046). A no-op if already set.
    pub fn set_hooks(&self, receiver: crate::sessions::hooks::HookReceiver) {
        // Sessions prepared from now on follow the stored plan-usage switch (feature 490).
        receiver.set_plan_usage(self.lock().catalog.plan_usage_enabled());
        let _ = self.hooks.set(receiver);
    }

    /// Record the configuration runtime at startup (#1524). A no-op if already set.
    pub fn set_config(&self, runtime: Arc<crate::platform::config_watch::ConfigRuntime>) {
        let id = runtime.current().wire_id();
        // The id is read once: a changed `[daemon] id` takes a restart, like the other start keys.
        if self.config.set(runtime).is_ok() {
            self.lock().catalog.set_daemon_id(id);
        }
    }

    /// Whether a session here has a git author with none from its project (#2816, FR-022).
    pub fn has_own_author(&self) -> bool {
        self.config
            .get()
            .is_some_and(|runtime| self.own_author.complete(runtime.started()))
    }

    /// The configuration in force, if the daemon started with a file.
    pub fn config_current(
        &self,
    ) -> Option<Arc<micold_core::platform::daemon_config::DaemonConfig>> {
        self.config.get().map(|runtime| runtime.current())
    }

    /// The maximum worktree depth in force (spec 2286, FR-001), read on every call so a live edit
    /// applies to the next create: 3 when the daemon started without a file.
    pub fn max_depth(&self) -> micold_core::workspaces::depth::MaxDepth {
        self.config_current()
            .map(|config| config.session.max_depth())
            .unwrap_or_default()
    }

    /// This daemon's start script as its configuration file names it now (not as the watcher last
    /// applied it), and whether it may change it (#2061 M6a3b). **Blocking**: the file is read.
    pub fn startup_script(
        &self,
    ) -> (
        bool,
        Option<micold_core::platform::protocol::messages::StartupScriptForm>,
    ) {
        let Some(runtime) = self.config.get() else {
            return (false, None);
        };
        // Not while a write may have put a script in place it could still take back.
        let _one_at_a_time = self
            .setting_change
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let file = crate::platform::startup_edit::config_file(runtime.path());
        crate::platform::startup_edit::read(&file, &runtime.current())
    }

    /// Replace this daemon's start script, or remove it for `None` (#2061 M6a3b), then look at the
    /// file at once so the restart flag shows; answers the script as the written file has it.
    /// Never runs it.
    /// **Blocking.**
    pub fn set_startup_script(
        &self,
        form: Option<micold_core::platform::protocol::messages::StartupScriptForm>,
    ) -> Result<
        (
            bool,
            Option<micold_core::platform::protocol::messages::StartupScriptForm>,
        ),
        (&'static str, String),
    > {
        let Some(runtime) = self.config.get() else {
            let refusal = crate::platform::startup_edit::not_editable();
            return Err((refusal.code, refusal.message));
        };
        let _one_at_a_time = self
            .setting_change
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let config = runtime.current();
        let file = crate::platform::startup_edit::config_file(runtime.path());
        let written = crate::platform::startup_edit::write(&file, &config, form.as_ref())
            .map_err(|refusal| (refusal.code, refusal.message))?;
        runtime.check(std::time::Instant::now());
        // The file as written, not what the watcher applied: it may hold a change back.
        Ok((true, written))
    }

    /// The daemon-wide environment allowlist as its configuration file names it now, and whether
    /// this daemon may change it (#2175, FR-045). **Blocking**: the file is read.
    pub fn env_allowlist(&self) -> (bool, Vec<String>) {
        let Some(runtime) = self.config.get() else {
            return (false, Vec::new());
        };
        let _one_at_a_time = self
            .setting_change
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let file = crate::platform::startup_edit::config_file(runtime.path());
        crate::workspaces::env_allowlist_edit::read(&file, &runtime.current())
    }

    /// Replace the daemon-wide environment allowlist in the configuration file, then look at the
    /// file at once so sessions started next get it (#2175, FR-045). **Blocking.**
    pub fn set_env_allowlist(
        &self,
        names: &[String],
    ) -> Result<(bool, Vec<String>), (&'static str, String)> {
        let Some(runtime) = self.config.get() else {
            let refusal = crate::platform::startup_edit::not_editable();
            return Err((refusal.code, refusal.message));
        };
        let _one_at_a_time = self
            .setting_change
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let config = runtime.current();
        let file = crate::platform::startup_edit::config_file(runtime.path());
        let written = crate::workspaces::env_allowlist_edit::write(&file, &config, names)
            .map_err(|refusal| (refusal.code, refusal.message))?;
        runtime.check(std::time::Instant::now());
        Ok((true, written))
    }

    /// The `config` section of the diagnostic (contract §5); `None` without a configuration file.
    pub fn config_status(&self) -> Option<micold_core::platform::protocol::messages::ConfigStatus> {
        self.config.get().map(|runtime| runtime.status())
    }

    /// Record the tool server at startup so AI-CLI spawns can be bound to it (feature 034). A no-op
    /// if already set.
    pub fn set_tool_server(&self, server: crate::platform::mcp::server::ToolServer) {
        let _ = self.tool_server.set(server);
    }

    /// Record the credential relay at startup (#2175 M16). A no-op if already set.
    pub fn set_relay(&self, relay: Arc<crate::access::mcp_relay::Relay>) {
        let _ = self.relay.set(relay);
    }

    /// The credential relay, if one is bound.
    pub fn relay(&self) -> Option<&Arc<crate::access::mcp_relay::Relay>> {
        self.relay.get()
    }

    /// The tool server, if one is running.
    pub fn tool_server(&self) -> Option<&crate::platform::mcp::server::ToolServer> {
        self.tool_server.get()
    }

    /// The launch arguments — and, for Pi, the environment — that wire a session's activity
    /// reporting, keyed on the provider's [`ActivitySource`]. Returns no arguments when there is
    /// nothing to wire or preparing it failed; the caller then spawns without it and activity stays
    /// `Unknown` (H1), never wrong. Blocking (small file writes); the AI-CLI spawn path is already
    /// off the async runtime.
    ///
    /// - `Hooks` → `--settings <file>`, if the hook receiver is running (tests or a bind failure
    ///   leave it absent). The file is `claude`'s mechanism — a port and a per-session bearer token
    ///   in a `--settings` JSON — and `copilot` has no flag to hand it to (feature 026, T016a).
    /// - `Extension { log }` → `-e <component>` and `MICOLD_PI_ACTIVITY_LOG=<log>` (feature 029,
    ///   FR-012a), unless the user declined the component (FR-012e).
    /// - `EventLog` → nothing: Copilot writes its own log, and the tail reads it.
    fn activity_launch_for(&self, id: SessionId, spec: &mut LaunchSpec) -> Vec<OsString> {
        let provider = spec.provider.provider();
        // The source is derived from a config dir the provider may not be able to resolve. For
        // `Hooks` the question is only *which mechanism* — it carries no payload — so an
        // unresolvable directory is not a reason to skip the file; ask with what is available.
        let config_dir = provider.config_dir();
        let source = provider.activity_source(
            config_dir.as_deref().unwrap_or(Path::new("")),
            &spec.cwd,
            spec.session_id,
        );
        match source {
            ActivitySource::Hooks => self
                .hook_settings_file(id, spec)
                .map(|path| vec!["--settings".into(), path.into_os_string()])
                .unwrap_or_default(),
            // Pi (feature 029). Everything here is best-effort in the same way the hook file is: a
            // failure costs the badge, which reads `Unknown`, and never the start (FR-012d).
            ActivitySource::Extension { log } => {
                // Declined (FR-012e): no `-e`, no variable, and `open_event_log_tail` opens no
                // watch. The session is otherwise identical, and nothing reports it as a fault.
                if !self.lock().catalog.pi_activity_component() {
                    return Vec::new();
                }
                // A log under an empty base would land relative to the session's cwd.
                if config_dir.is_none() {
                    return Vec::new();
                }
                let Some(log_var) = log.to_str() else {
                    tracing::warn!(session = %id.0, "Pi activity log path is not UTF-8; activity will be Unknown");
                    return Vec::new();
                };
                if let Some(parent) = log.parent() {
                    if let Err(err) = std::fs::create_dir_all(parent) {
                        tracing::warn!(session = %id.0, %err, "could not create the Pi activity log directory; activity will be Unknown");
                        return Vec::new();
                    }
                }
                match materialise_pi_activity_component() {
                    Ok(component) => {
                        spec.env
                            .push((PI_ACTIVITY_LOG_VAR.to_string(), log_var.to_string()));
                        vec!["-e".into(), component.into_os_string()]
                    }
                    Err(err) => {
                        tracing::warn!(session = %id.0, %err, "could not write the Pi activity component; activity will be Unknown");
                        Vec::new()
                    }
                }
            }
            ActivitySource::EventLog { .. } | ActivitySource::None => Vec::new(),
        }
    }

    /// Every argument an AI-CLI launch adds after its own: the activity wiring, then for a
    /// structured session its permission arguments (#942, contracts/claude-permission.md
    /// *Launch*), then, last of all so no positional argument can follow it, the tool-server
    /// binding (contracts/binding.md §4). The prompt tool is named whenever the session is bound
    /// (T067).
    fn ai_cli_extra(
        &self,
        id: SessionId,
        spec: &mut LaunchSpec,
        respawn: bool,
        kind: SessionKind,
    ) -> Vec<OsString> {
        let mut extra = self.activity_launch_for(id, spec);
        extra.extend(self.workspace_launch_for(id, spec));
        // Before the binding, which must stay last so no positional argument can follow it.
        extra.extend(self.role_prompt_launch_for(id, spec));
        let binding = self.tool_server_launch_for(id, spec, respawn, kind);
        if kind == SessionKind::Structured {
            let (prompt_tool, mode) = {
                let inner = self.lock();
                // The session's persisted mode, on every launch of it (FR-015).
                let mode = inner
                    .catalog
                    .workspace()
                    .find_session(id)
                    .map_or(PermissionMode::Default, |(_, s)| s.permission_mode);
                // A bound session asks through the prompt tool (#942 FR-001).
                (!binding.is_empty(), mode)
            };
            extra.extend(
                micold_core::sessions::structured::permission::launch_args(mode, prompt_tool)
                    .into_iter()
                    .map(OsString::from),
            );
        }
        extra.extend(binding);
        extra
    }

    /// A workspace session's directory arguments (#2778 M2, FR-091): one `--add-dir <worktree>` per
    /// repository and the variable that makes the CLI load those directories' `CLAUDE.md` (a
    /// nested one is not found through the root's links). Nothing for any other session.
    fn workspace_launch_for(&self, id: SessionId, spec: &mut LaunchSpec) -> Vec<OsString> {
        let worktrees = self
            .workspace_sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&id)
            .cloned();
        let Some(worktrees) = worktrees else {
            return Vec::new();
        };
        spec.env.push((
            ADDITIONAL_DIRECTORIES_CLAUDE_MD_VAR.to_owned(),
            "1".to_owned(),
        ));
        worktrees
            .into_iter()
            .flat_map(|path| ["--add-dir".into(), path.into_os_string()])
            .collect()
    }

    /// The role a session acts in (#2894): a coordinator by the standing stored at creation, a
    /// worker only when the runtime started it for a task. Any other session, a user's own, has no
    /// role prompt.
    fn role_of_launch(
        &self,
        id: SessionId,
        cwd: &Path,
    ) -> Option<micold_core::workspaces::depth::Role> {
        use micold_core::workspaces::depth::Role;
        let standing = self
            .lock()
            .catalog
            .workspace()
            .find_session(id)
            .and_then(|(_, s)| s.standing)?;
        match standing.role() {
            Role::Coordinator => Some(Role::Coordinator),
            Role::Worker => self.task_at(cwd).map(|_| Role::Worker),
        }
    }

    /// The role prompt of a launch (#2894): the arguments that give the session its role's
    /// instructions as its highest-priority ones, on **every** launch (a fresh start, a resume and
    /// a crash respawn), so it is in force again after each of them and after a compaction. None
    /// for a session with no role, or for a CLI with no system-prompt flag. Reads the project's
    /// extension file, so it runs off the state lock like [`Self::tool_server_launch_for`].
    fn role_prompt_launch_for(&self, id: SessionId, spec: &LaunchSpec) -> Vec<OsString> {
        use micold_core::coordination::role_prompt::{self, RoleFacts};
        let Some(role) = self.role_of_launch(id, &spec.cwd) else {
            return Vec::new();
        };
        let facts = RoleFacts {
            project: self
                .lock()
                .catalog
                .workspace()
                .find_session(id)
                .and_then(|(project, _)| project.file_name())
                .map(|name| name.to_string_lossy().into_owned()),
            task: self.task_at(&spec.cwd).map(|task| task.as_str().to_owned()),
        };
        let extension_path = spec
            .cwd
            .join(role_prompt::OVERRIDE_DIR)
            .join(role_prompt::override_file(role));
        let extension = std::fs::read_to_string(&extension_path).ok();
        let text = role_prompt::render(role, &facts, extension.as_deref()).unwrap_or_else(|why| {
            tracing::warn!(
                session = %id.0,
                file = %extension_path.display(),
                "the project's role prompt is not used: {why}"
            );
            role_prompt::render(role, &facts, None).expect("the shipped templates render")
        });
        spec.provider
            .provider()
            .role_prompt_args(text.trim_end())
            .unwrap_or_default()
            .into_iter()
            .map(OsString::from)
            .collect()
    }

    /// The arguments that bind an AI-CLI session to the tool server (feature 034, FR-002), appended
    /// after every other argument. A session that cannot be bound starts without them and logs one
    /// `info` line saying why (FR-005); nothing here ever fails the start. Writes the binding file,
    /// so it runs off the state lock like [`Self::activity_launch_for`].
    ///
    /// A `respawn` (supervision restarting a crashed process) is the same session continuing, so it
    /// keeps what it started with whatever the toggle says now (FR-004). A start that ends unbound
    /// withdraws any credential and file an earlier bound start of the session left behind.
    fn tool_server_launch_for(
        &self,
        id: SessionId,
        spec: &LaunchSpec,
        respawn: bool,
        kind: SessionKind,
    ) -> Vec<OsString> {
        let (args, skipped) = match self.tool_server_binding(id, spec, respawn, kind) {
            Ok((args, relay_skipped)) => (args, relay_skipped),
            Err(reason) => {
                tracing::info!(session = %id.0, "no tool server: {reason}");
                if !respawn {
                    if let Some(server) = self.tool_server() {
                        server.revoke(id);
                    }
                }
                (Vec::new(), Some(reason))
            }
        };
        // The notice says why this start left servers out; a fully bound one clears it (FR-010).
        self.set_binding_notice(id, skipped.as_ref().map(BindingNotice::from));
        args.into_iter().map(OsString::from).collect()
    }

    /// Records (or, with `None`, clears) the binding notice the session's summary carries.
    fn set_binding_notice(&self, id: SessionId, notice: Option<BindingNotice>) {
        let mut inner = self.lock();
        match notice {
            Some(notice) => inner.binding_notices.insert(id, notice),
            None => inner.binding_notices.remove(&id),
        };
    }

    /// The binding notice of `id`'s last start, if it left servers out (#2630, FR-010).
    pub fn binding_notice(&self, id: SessionId) -> Option<BindingNotice> {
        self.lock().binding_notices.get(&id).cloned()
    }

    fn tool_server_binding(
        &self,
        id: SessionId,
        spec: &LaunchSpec,
        respawn: bool,
        kind: SessionKind,
    ) -> Result<(Vec<String>, Option<SkipReason>), SkipReason> {
        if !respawn && !self.lock().catalog.tool_server_enabled() {
            return Err(SkipReason::Disabled);
        }
        let provider = spec.provider.provider();
        let support = provider.tool_server_support();
        if let ToolServerSupport::Unsupported { reason } = support {
            return Err(SkipReason::Unsupported(reason));
        }
        let server = self.tool_server().ok_or(SkipReason::ServerUnavailable)?;
        if respawn && !server.is_bound(id) {
            return Err(SkipReason::UnboundAtStart);
        }
        // Where the user's own configuration lives, as the session will see it.
        let locations = ConfigLocations {
            copilot_config_dir: matches!(support, ToolServerSupport::AdditionalMcpConfig)
                .then(|| {
                    session_dir_var(&spec.env, COPILOT_HOME_VAR).or_else(|| provider.config_dir())
                })
                .flatten(),
            codex_home: None,
            ..claude_locations(spec)
        };
        if let Some(path) = mcp_binding::name_taken(support, &locations, &spec.cwd) {
            return Err(SkipReason::NameTaken(path));
        }
        let credential = server.credential_for(id);
        let plan = mcp_binding::plan(
            support,
            &server.url(),
            &credential,
            &server.binding_file(id),
            // A structured session's prompt tool holds its call until the user decides (#942 R3).
            match kind {
                SessionKind::Structured => mcp_binding::PROMPT_TOOL_TIMEOUT_MS,
                SessionKind::Terminal => mcp_binding::TOOL_TIMEOUT_MS,
            },
        )?;
        let (plan, relay_skipped) = self.with_relay_servers(spec, support, plan);
        server
            .write_binding(id, plan.file_contents.as_bytes())
            .map_err(|e| SkipReason::WriteFailed(e.to_string()))?;
        Ok((plan.args, relay_skipped))
    }

    /// `plan` with the relay entries of the task whose session runs in `spec.cwd` (#2175, FR-040):
    /// the relay address and per-upstream token only. A task with upstreams but no bound relay
    /// logs why, starts without them and returns the reason for the session's notice (#2630).
    fn with_relay_servers(
        &self,
        spec: &LaunchSpec,
        support: ToolServerSupport,
        plan: mcp_binding::BindingPlan,
    ) -> (mcp_binding::BindingPlan, Option<SkipReason>) {
        let Some(task) = self.task_at(&spec.cwd) else {
            return (plan, None);
        };
        let entries = self.task_tokens.upstreams().entries_of(&task);
        if entries.is_empty() {
            return (plan, None);
        }
        let Some(relay) = self.relay() else {
            let names: Vec<String> = entries.iter().map(|e| e.name.as_str().to_owned()).collect();
            let reason = SkipReason::RelayUnavailable(names);
            tracing::warn!("{reason}");
            return (plan, Some(reason));
        };
        let servers: Vec<mcp_binding::RelayServer> = entries
            .iter()
            .map(|e| mcp_binding::RelayServer {
                name: e.name.as_str().to_owned(),
                url: relay.url_for(&e.name),
                token: e.token.clone(),
            })
            .collect();
        let plan = mcp_binding::plan_relay(support, plan, &servers, mcp_binding::TOOL_TIMEOUT_MS);
        (plan, None)
    }

    fn hook_settings_file(&self, id: SessionId, spec: &LaunchSpec) -> Option<PathBuf> {
        let receiver = self.hooks.get()?;
        // Decided here, once per launch: the deny rules go into the file below and the hook guard
        // is frozen with the same answer (feature 1210, FR-008, R7).
        let guard = if self
            .workspace_sessions
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains_key(&id)
        {
            crate::sessions::hooks::GuardState::Off
        } else {
            self.guard_state_for(id)
        };
        // Where the session's own status line is looked up (feature 490, research R4).
        let status = crate::sessions::hooks::StatusContext {
            cwd: spec.cwd.clone(),
            locations: claude_locations(spec),
            guarded: guard != crate::sessions::hooks::GuardState::Off,
            api_key_helper: self.api_key_helper_for(spec.provider),
        };
        match receiver.prepare_settings(id, status) {
            Ok(path) => {
                self.set_session_guard(id, guard);
                Some(path)
            }
            Err(e) => {
                tracing::warn!(session = %id.0, error = %e, "could not write hook settings; activity will be Unknown");
                None
            }
        }
    }

    /// The worktree guard a session launched now gets (feature 1210, FR-001, FR-011): bound to its
    /// own worktree, or to the project root for a Default session. A session the catalog does not
    /// know is `Off`: the call is allowed (FR-009). So is every session while the opt-out is set
    /// (FR-008).
    pub fn guard_state_for(&self, id: SessionId) -> crate::sessions::hooks::GuardState {
        let inner = self.lock();
        if !inner.catalog.worktree_guard_enabled() {
            return crate::sessions::hooks::GuardState::Off;
        }
        let Some((project, record)) = inner.catalog.workspace().find_session(id) else {
            return crate::sessions::hooks::GuardState::Off;
        };
        let binding = match &record.location {
            SessionLocation::Worktree(_) => {
                micold_core::workspaces::worktree_guard::SessionBinding::Worktree(
                    record.location.cwd(project),
                )
            }
            SessionLocation::Default => {
                micold_core::workspaces::worktree_guard::SessionBinding::Default(
                    project.to_path_buf(),
                )
            }
        };
        crate::sessions::hooks::GuardState::On {
            binding,
            project: project.to_path_buf(),
        }
    }

    /// Freeze `session`'s worktree guard (written at launch; see [`Self::guard_state_for`]).
    pub fn set_session_guard(&self, session: SessionId, guard: crate::sessions::hooks::GuardState) {
        self.guards
            .lock()
            .expect("guards lock poisoned")
            .insert(session, guard);
    }

    /// `session`'s frozen worktree guard, if it was launched with one.
    pub fn session_guard(&self, session: SessionId) -> Option<crate::sessions::hooks::GuardState> {
        self.guards
            .lock()
            .expect("guards lock poisoned")
            .get(&session)
            .cloned()
    }

    /// Every location of `project` the guard judges against: the root and each worktree the last
    /// refresh found, from the cache (no `git` per call, feature 1210 R6). Empty when the project
    /// has not been refreshed yet, which the guard reads as unknown and allows (FR-009).
    pub fn guard_worktrees(&self, project: &Path) -> Vec<PathBuf> {
        let inner = self.lock();
        let Some(found) = inner.worktrees.get(project) else {
            return Vec::new();
        };
        std::iter::once(project.to_path_buf())
            .chain(found.iter().map(|w| w.path.clone()))
            .collect()
    }

    /// The environment-include-resolved variables for `cwd`, merged with the hardcoded `TERM` pair
    /// (FR-012b, BUG-003) — ready to hand straight to a spawn site's `env`. Disabled/blank-path
    /// short-circuits to `merge_with_term(&[])` without spawning a subprocess or caching (contracts/
    /// env-include-resolution.md's Non-goals). Otherwise served from `env_include_cache`, or
    /// resolved and cached on a miss.
    ///
    /// Sourcing the script (`env_include::resolve`) spawns a real, disposable subprocess and may
    /// block for up to the configured timeout (module invariant: never done under the state lock,
    /// same reason PTY spawning itself happens off-lock). So the settings are read and the
    /// directory's cell taken (created empty on a miss) under **one** short lock, and the cell is
    /// filled off-lock (FR-021, BUG-005):
    ///
    /// - **Concurrent first asks share one run.** An ask that finds the cell still being filled
    ///   waits for that run, off the state lock, instead of running the script again (FR-020).
    /// - **An invalidation wins over a resolve in progress.** [`Self::invalidate_env_include`] and
    ///   [`Self::set_env_include`] remove the cell from the cache whether it is filled or not. The
    ///   resolve still answers the callers that asked before the invalidation — they hold the cell
    ///   — but nothing is served from it again, so the next ask gets a new cell and resolves
    ///   afresh under the settings as they are now (FR-007, FR-016).
    /// - **A resolve that unwinds** leaves the cell empty (`OnceLock`), and the next waiter runs the
    ///   script itself rather than waiting forever.
    fn env_include_vars_for(&self, cwd: &Path) -> Vec<(String, String)> {
        self.spawn_env_for(cwd).vars
    }

    /// [`Self::env_include_vars_for`] with the state the environment is in (feature 037, research
    /// R1): which of FR-001's six cases a session spawned in `cwd` is in. Everything said there
    /// about locking, sharing one run and invalidation holds here, because this is that function.
    ///
    /// The state costs no run of the script (FR-014): it is the outcome of the one attempt the
    /// cell already holds, or it follows from the settings alone, in which case no cell is taken.
    ///
    /// A failed attempt is reported, not only logged (011 FR-022, BUG-454): its outcome stays in
    /// the cell, [`Self::snapshot_locked`] projects it into the catalog snapshot's
    /// `env_include_failures`, and the catalog is broadcast once the cell is filled, so an open
    /// Environment page lists the directory with what the script printed. The log line names the
    /// directory and the outcome's kind only, never the script's output.
    fn spawn_env_for(&self, cwd: &Path) -> ResolvedEnv {
        self.with_gh_shim_path(self.with_sandbox_path(self.resolved_env_for(cwd)))
    }

    /// `resolved` with `<data_dir>/bin` first on its `PATH` (#1531, T057): the `gh` shim written
    /// there resolves `GH_TOKEN`/`GH_HOST` for every `gh` call through the configuration's
    /// chooser, on every session kind (host, SSH, container, Kubernetes) alike — unlike
    /// [`Self::with_sandbox_path`], this needs no `offered.json` of its own. A no-op without a data
    /// directory or this process's own executable path (both the shim bakes in), and when writing
    /// it fails: a session must not fail to spawn over a shim it does not strictly need.
    fn with_gh_shim_path(&self, mut resolved: ResolvedEnv) -> ResolvedEnv {
        let Some(data_dir) = crate::platform::settings::current()
            .data_dir
            .clone()
            .or_else(micold_core::platform::paths::data_dir)
        else {
            return resolved;
        };
        let Ok(exe) = std::env::current_exe() else {
            return resolved;
        };
        let Ok(bin_dir) = crate::access::gh_shim::write_shim(&data_dir.join("bin"), &exe) else {
            return resolved;
        };
        let mut joined = bin_dir.into_os_string();
        joined.push(":");
        joined.push(session_path(&resolved.vars));
        let joined = joined.to_string_lossy().into_owned();
        match resolved
            .vars
            .iter_mut()
            .find(|(name, _)| name.eq_ignore_ascii_case("PATH"))
        {
            Some((_, value)) => *value = joined,
            None => resolved.vars.push(("PATH".to_string(), joined)),
        }
        resolved
    }

    /// [`Self::spawn_env_for`] before [`Self::with_sandbox_path`] orders its `PATH`.
    fn resolved_env_for(&self, cwd: &Path) -> ResolvedEnv {
        let (script_path, timeout_secs, cell) = {
            let mut inner = self.lock();
            let settings = inner.catalog.settings_wire();
            if let Some(env) = SpawnEnv::classify(
                settings.env_include_enabled,
                &settings.env_include_script_path,
                None,
            ) {
                return ResolvedEnv {
                    vars: micold_core::workspaces::env_include::merge_with_term(&[]),
                    env,
                    outcome: None,
                };
            }
            let cell = Arc::clone(
                inner
                    .env_include_cache
                    .entry(cwd.to_path_buf())
                    .or_default(),
            );
            (
                settings.env_include_script_path,
                settings.env_include_timeout_secs,
                cell,
            )
        };
        let mut failed_here = false;
        let resolved = cell
            .get_or_init(|| {
                let (vars, outcome) = micold_core::workspaces::env_include::resolve(
                    Path::new(&script_path),
                    cwd,
                    std::time::Duration::from_secs(timeout_secs),
                );
                let resolved = ResolvedEnv {
                    vars: micold_core::workspaces::env_include::merge_with_term(&vars),
                    env: attempted(&outcome),
                    outcome: Some(outcome),
                };
                if resolved.failed() {
                    // The category and the directory only: the captured output stays in memory
                    // (FR-013), and this log is a file.
                    tracing::warn!(env = ?resolved.env, cwd = %cwd.display(), "env-include resolution did not succeed");
                    failed_here = true;
                }
                resolved
            })
            .clone();
        // A new failure is news to every open Settings page (FR-022, BUG-454). Off the lock, after
        // the cell is filled, so the snapshot holds it unless an invalidation already took it.
        if failed_here {
            self.broadcast_catalog();
        }
        resolved
    }

    /// The environment an **AI-CLI** launch runs in: the session's resolved environment
    /// ([`Self::env_include_vars_for`]) with the provider's own [`AiCliProvider::launch_env`]
    /// merged in (feature 029, FR-020).
    ///
    /// Asked of every provider, never of one by name. Two of the three answer with nothing, and
    /// that is the point: the alternative was a `match` on which CLI a session runs at the spawn
    /// site, which is precisely the conditional the provider seam exists to remove (FR-019).
    ///
    /// **The session's own environment wins.** A provider's pair is added only where the resolved
    /// environment does not already carry that name, so a user who sets one of these in their
    /// environment-include script keeps it. That is the trait's own contract — a provider may not
    /// use `launch_env` to reach past settings that belong to the user (FR-007) — and it costs
    /// nothing in practice: nobody sets `PI_OFFLINE` by accident, and someone who sets it
    /// deliberately means it.
    fn ai_cli_env_for(&self, cwd: &Path, provider: AiCli) -> Vec<(String, String)> {
        let mut env = self.ai_cli_env_overlay(
            with_launch_env(self.env_include_vars_for(cwd), provider),
            provider,
        );
        env.extend(self.passed_env_for(cwd));
        env
    }

    /// Work out the upgrade notice under `dir` at start (FR-046): the names this daemon inherited
    /// that sessions no longer get, less its daemon-wide allowlist. A failure is logged, not fatal.
    pub fn init_env_notice(&self, dir: &Path) {
        let notice = crate::sessions::env_notice::EnvNotice::new(dir);
        let allow = self
            .config_current()
            .map(|c| c.session.env_allowlist.clone())
            .unwrap_or_default();
        if let Err(e) = notice.prepare(&crate::sessions::supervisor::inherited_env(), &allow) {
            tracing::warn!(error = %e, "could not record the session environment notice");
        }
        let _ = self.env_notice.set(notice);
    }

    /// What the resume sweeps of this run share (#2479).
    #[must_use]
    pub fn sweeps(&self) -> &crate::sessions::resume::Sweeps {
        &self.sweeps
    }

    /// The daemon's memory sampler state (#2383).
    #[must_use]
    pub fn memory(&self) -> &crate::platform::memory::MemoryHub {
        &self.memory
    }

    /// The daemon's Claude sign-in state (#1952).
    #[must_use]
    pub fn claude_state(&self) -> &Arc<crate::sessions::claude_state::ClaudeStateHub> {
        &self.claude_state
    }

    /// What one Claude sign-in check runs: `claude auth status` with the launch environment of a
    /// Claude Code session of this daemon, so a configured provider route is the one checked.
    fn claude_probe(&self) -> crate::sessions::claude_state::Probe {
        use micold_core::platform::daemon_config::ClaudeProvider;
        use micold_core::sessions::claude_state::ClaudeMethod;
        let configured = self
            .configured_ai_cli(AiCli::ClaudeCode)
            .and_then(|cli| cli.provider)
            .map(|provider| match provider {
                ClaudeProvider::Bedrock => ClaudeMethod::Bedrock,
                ClaudeProvider::Vertex => ClaudeMethod::Vertex,
                ClaudeProvider::Foundry => ClaudeMethod::Foundry,
            });
        let env = self.ai_cli_env_overlay(Vec::new(), AiCli::ClaudeCode);
        crate::sessions::claude_state::Probe::claude(env, configured)
    }

    /// Run the Claude sign-in check, or join the one in flight, and push the report to every
    /// client when this call ran it (#1952, FR-005, FR-011). Never held under the state lock.
    pub async fn check_claude_state(
        &self,
    ) -> micold_core::sessions::claude_state::ClaudeStateReport {
        self.check_claude_state_with(self.claude_probe()).await
    }

    /// [`Self::check_claude_state`] running `probe`, for a test with a stand-in `claude`.
    pub async fn check_claude_state_with(
        &self,
        probe: crate::sessions::claude_state::Probe,
    ) -> micold_core::sessions::claude_state::ClaudeStateReport {
        let (report, ran) = self.claude_state.refresh(probe).await;
        if ran {
            self.broadcast(DaemonMsg::ClaudeState {
                report: report.clone(),
            });
        }
        report
    }

    /// The upgrade notice a connecting client is sent while it is pending (FR-046).
    pub fn env_notice_pending(&self) -> Option<DaemonMsg> {
        let names = self.env_notice.get()?.pending()?;
        Some(DaemonMsg::EnvNotice { names })
    }

    /// A client showed the upgrade notice: it is over (FR-046).
    pub fn acknowledge_env_notice(&self) {
        if let Some(notice) = self.env_notice.get() {
            if let Err(e) = notice.acknowledge() {
                tracing::warn!(error = %e, "could not record the session environment notice");
            }
        }
    }

    /// The names a session or setup script in `cwd` also gets from the daemon's environment: the
    /// daemon-wide `session.env_allowlist` and the allowlist of the task started there (#2175,
    /// FR-044), without duplicates.
    pub fn env_allowlist_for(&self, cwd: &Path) -> Vec<String> {
        let mut names: Vec<String> = self
            .config_current()
            .map(|c| c.session.env_allowlist.clone())
            .unwrap_or_default();
        if let Some((_, task)) = self
            .task_allowlist
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(cwd)
        {
            names.extend(task.iter().cloned());
        }
        names.sort();
        names.dedup();
        names.retain(|n| !micold_core::sessions::session_env::is_reserved_env_name(n));
        names
    }

    /// The allowlisted variables of `cwd` the daemon has, with its values (FR-047: a name the
    /// daemon lacks is left unset).
    fn allowlisted_env_for(&self, cwd: &Path) -> Vec<(String, String)> {
        let names = self.env_allowlist_for(cwd);
        crate::sessions::supervisor::inherited_env()
            .into_iter()
            .filter(|(k, _)| names.contains(k))
            .collect()
    }

    /// The names of the allowlisted variables a session in `cwd` receives: the allowlist names
    /// the daemon has, names only (FR-047).
    pub fn env_received_for(&self, cwd: &Path) -> Vec<String> {
        self.allowlisted_env_for(cwd)
            .into_iter()
            .map(|(k, _)| k)
            .collect()
    }

    /// What the daemon adds to the environment of a session or setup script in `cwd` beyond the
    /// basics and the environment-include script: the task's git environment and the allowlisted
    /// variables. The one place both are chosen, so a shell, a structured session and a setup
    /// script cannot differ (#2175, #2126 M5b).
    fn passed_env_for(&self, cwd: &Path) -> Vec<(String, String)> {
        let mut env = self.task_env_for(cwd);
        env.extend(self.allowlisted_env_for(cwd));
        env
    }

    /// `env_include_vars_for(cwd)` with [`Self::passed_env_for`] added: what a shell or a setup
    /// script in `cwd` starts with besides the basics.
    pub fn shell_env_for(&self, cwd: &Path) -> Vec<(String, String)> {
        let mut env = self.env_include_vars_for(cwd);
        env.extend(self.passed_env_for(cwd));
        env
    }

    /// Keep, or forget, that the orchestrator's answer to `caller`'s issue write `key` was lost
    /// (#2816, FR-023).
    pub(crate) fn issue_write_unanswered(
        &self,
        caller: SessionId,
        key: crate::platform::mcp::confirm::CallKey,
        lost: bool,
    ) {
        let mut writes = self
            .unanswered_writes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if lost {
            writes.insert((caller, key));
        } else {
            writes.remove(&(caller, key));
        }
    }

    /// Whether `caller`'s issue write `key` asks whatever was allowed since: its answer was lost, or
    /// the user declined it.
    pub(crate) fn issue_write_asks(
        &self,
        caller: SessionId,
        key: crate::platform::mcp::confirm::CallKey,
    ) -> bool {
        let declined = self.lock().confirmations.declined_last(caller, &key);
        declined
            || self
                .unanswered_writes
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .contains(&(caller, key))
    }

    /// The gateway to the other daemons of a project, while one exists (#1727).
    pub fn peer_gateway(&self) -> Option<Arc<dyn crate::platform::mcp::peer::PeerGateway>> {
        self.peer_gateway
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Install or clear the gateway with the orchestrator link's state (#1727).
    pub fn set_peer_gateway(
        &self,
        gateway: Option<Arc<dyn crate::platform::mcp::peer::PeerGateway>>,
    ) {
        *self
            .peer_gateway
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = gateway;
    }

    /// The tokens held for the work orders in hand (#2126 M5b).
    pub fn task_tokens(&self) -> &crate::access::task_tokens::TaskTokens {
        &self.task_tokens
    }

    /// The git environment of the task whose session runs in `cwd`. With no task there, the author
    /// of the last order for the project it is under, if one carried it (#2248); else empty. The
    /// names come from [`crate::access::credential_config::task_env`]. A coordinator's state area has the
    /// runtime's author and no task (#2816, FR-005).
    fn task_env_for(&self, cwd: &Path) -> Vec<(String, String)> {
        let in_area = |data: &Path| crate::coordination::state_area::holds(data, cwd);
        if self.data_dir().is_some_and(in_area) {
            let mut env = crate::coordination::state_area::author_env();
            env.push((
                crate::access::git_identity::MISSING_ENV.to_owned(),
                String::new(),
            ));
            return env;
        }
        let held = self
            .task_session_env
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(cwd)
            .map(|(_, env, _)| env.clone());
        held.unwrap_or_else(|| self.remembered_identity_env(cwd))
    }

    /// Whether a task is held for the sessions in `cwd`.
    pub fn has_task_in(&self, cwd: &Path) -> bool {
        self.task_session_env
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains_key(cwd)
    }

    /// Remember the author `order` carried for `project` (none clears it), for the sessions that
    /// start there with no order (#2248).
    pub fn remember_project_identity(
        &self,
        project: &Path,
        identity: Option<&micold_core::workspaces::project_registry::GitIdentity>,
    ) {
        let mut known = self
            .project_identities
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match identity {
            Some(identity) => {
                known.insert(project.to_path_buf(), identity.clone());
            }
            None => {
                known.remove(project);
            }
        }
    }

    /// The author variables of the innermost remembered project root above `cwd`, and an empty
    /// missing-identity notice, since an identity resolves.
    fn remembered_identity_env(&self, cwd: &Path) -> Vec<(String, String)> {
        let known = self
            .project_identities
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some((_, identity)) = known
            .iter()
            .filter(|(root, _)| cwd.starts_with(root))
            .max_by_key(|(root, _)| root.components().count())
        else {
            return Vec::new();
        };
        let mut env: Vec<(String, String)> =
            micold_core::access::scoped_credential::git_env::identity_env(
                &identity.name,
                &identity.email,
            )
            .into_iter()
            .collect();
        env.push((
            crate::access::git_identity::MISSING_ENV.to_owned(),
            String::new(),
        ));
        env
    }

    /// The git boundary of a worktree create in `cwd`: with the credential of the task a work order
    /// started there (#2126 M5b, FR-011) for the commands that reach a remote, else a plain one.
    /// Nothing is written to a git config file: the pairs and variables live on those commands.
    pub fn git_for_create(&self, cwd: &Path) -> micold_core::workspaces::git::GitCli {
        let held = self
            .task_session_env
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(cwd)
            .map(|(_, env, config)| (config.clone(), env.clone()));
        match held {
            Some((config, env)) => micold_core::workspaces::git::GitCli::with_extras(config, env),
            None => GitCli::new(),
        }
    }

    /// The task a work order started in `cwd`, while it lives.
    pub fn task_at(&self, cwd: &Path) -> Option<micold_core::coordination::work_order::TaskId> {
        self.task_session_env
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(cwd)
            .map(|(task, _, _)| task.clone())
    }

    /// Hold `token` for `task`, whose session will run in `cwd` (FR-008, FR-011): its git
    /// environment is added to that session's. The token is the project's, or none.
    #[allow(clippy::too_many_arguments)] // the order's own fields
    pub fn begin_session_task(
        &self,
        task: &micold_core::coordination::work_order::TaskId,
        project: &str,
        token: Option<&micold_core::coordination::work_order::HandedToken>,
        env_allowlist: &[String],
        upstreams: &[micold_core::access::upstream_credentials::UpstreamGrant],
        git_identity: Option<&micold_core::workspaces::project_registry::GitIdentity>,
        cwd: &Path,
    ) -> std::io::Result<()> {
        self.begin_task(
            task,
            project,
            token,
            env_allowlist,
            upstreams,
            git_identity,
            cwd,
            true,
        )
    }

    /// [`Self::begin_session_task`]; `git_env` false holds the task without pointing the sessions'
    /// git at its socket (a location order that carries no token, review A F1 of #2175 M17).
    #[allow(clippy::too_many_arguments)] // the order's own fields plus the git switch
    fn begin_task(
        &self,
        task: &micold_core::coordination::work_order::TaskId,
        project: &str,
        token: Option<&micold_core::coordination::work_order::HandedToken>,
        env_allowlist: &[String],
        upstreams: &[micold_core::access::upstream_credentials::UpstreamGrant],
        git_identity: Option<&micold_core::workspaces::project_registry::GitIdentity>,
        cwd: &Path,
        git_env: bool,
    ) -> std::io::Result<()> {
        // The identity probe runs git: before the lock below, never under it, so a spawn never
        // blocks other tasks (#2248).
        let identity_missing = crate::access::git_identity::missing_for(
            &crate::platform::settings::current(),
            git_identity,
            Some(cwd),
        );
        let mut sessions = self
            .task_session_env
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // A live task in `cwd` keeps it: a second order must neither take over its environment
        // nor, failing, end it. Only a task an agent's session there shares (BUG-2222) gives way to
        // the location's own order; it stays listed as shared, and so held, for the sessions
        // already using its socket.
        let shared = self
            .shared_tasks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if sessions.get(cwd).is_some_and(|(live, _, _)| {
            live != task
                && !(task.is_location() && shared.get(cwd).is_some_and(|l| l.contains(live)))
        }) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                format!("a task is already running in {}", cwd.display()),
            ));
        }
        drop(shared);
        // The same task again (a second session in a location) keeps its socket, which the
        // sessions already there were given.
        let held = match self.task_tokens.refresh(task, project, token) {
            Some(held) => held,
            None => self.task_tokens.hold(task, project, token)?,
        };
        let lease = std::time::Duration::from_secs(
            token.map_or(micold_core::coordination::work_order::LEASE_SECS, |t| {
                t.lease_secs
            }),
        );
        self.task_tokens
            .upstreams()
            .hold(task, project, upstreams, lease);
        let (env, rewrites) = self.task_env_with(
            &held,
            token.is_some(),
            git_identity,
            identity_missing,
            git_env,
        );
        sessions.insert(cwd.to_path_buf(), (task.clone(), env, rewrites));
        if let Some(token) = token {
            self.secrets.remember(cwd, &token.value);
        }
        self.task_allowlist
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(cwd.to_path_buf(), (task.clone(), env_allowlist.to_vec()));
        Ok(())
    }

    /// Hold the tokens and the author of a session over several repositories, whose root is `root`
    /// (#2816, FR-002). It is a location's task, so it ends with the last session there. **Blocking**:
    /// the identity probe runs git.
    fn begin_workspace_task(
        &self,
        access: &micold_core::coordination::work_order::WorkspaceAccess,
        root: &Path,
    ) -> io::Result<()> {
        let author = access.git_identity.as_ref();
        let missing = crate::access::git_identity::missing_for(
            &crate::platform::settings::current(),
            author,
            Some(root),
        );
        let base = self.with_clones(|clones, _| clones.base_or_github());
        let mut sessions = self
            .task_session_env
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let held = self.task_tokens.hold_repositories(
            &access.task_id,
            &root.display().to_string(),
            &access.grants,
            &crate::access::credential_config::bare_host(&base),
        )?;
        let any = access.grants.iter().any(|grant| grant.token.is_some());
        let (env, rewrites) = self.task_env_with(&held, any, author, missing, true);
        sessions.insert(root.to_path_buf(), (access.task_id.clone(), env, rewrites));
        for token in access
            .grants
            .iter()
            .filter_map(|grant| grant.token.as_ref())
        {
            self.secrets.remember(root, &token.value);
        }
        Ok(())
    }

    /// The orchestrator replaced token `name` with `value` for each of `tasks` (#2126, FR-010).
    pub fn update_token(
        &self,
        name: &str,
        value: &micold_core::access::scoped_credential::SecretToken,
        tasks: &[micold_core::coordination::work_order::TaskId],
    ) {
        let sessions = self
            .task_session_env
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for (cwd, (task, _, _)) in sessions.iter() {
            if tasks.contains(task) {
                self.secrets.remember(cwd, value);
            }
        }
        drop(sessions);
        self.task_tokens.update(name, value, tasks);
    }

    /// The mask of the tokens handed to the sessions here (#2816).
    pub(crate) fn secret_mask(&self) -> Arc<micold_core::sessions::secret_mask::SecretMask> {
        self.secrets.mask()
    }

    /// Whether no token is known here that would have to be masked.
    pub fn masks_nothing(&self) -> bool {
        self.secrets.mask().is_empty()
    }

    /// Forget the tokens of directories with no session on the list and no task held (#2816).
    fn forget_unlisted_secrets(&self) {
        let listed: std::collections::HashSet<PathBuf> = {
            let inner = self.lock();
            let sessions = &inner.catalog.workspace().sessions;
            let of = |(project, sessions): (&PathBuf, &Vec<Session>)| {
                let cwd = |s: &Session| (!s.archived).then(|| s.location.cwd(project));
                sessions.iter().filter_map(cwd).collect::<Vec<_>>()
            };
            sessions.iter().flat_map(of).collect()
        };
        // Held meanwhile: a start remembers its token under this lock before its session is listed.
        let tasks = self
            .task_session_env
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.secrets
            .keep(|cwd| listed.contains(cwd) || tasks.contains_key(cwd));
    }

    /// Claude Code's directory and, in it, the files of the sessions in `session`'s own directory;
    /// `None` when there is nothing to mask in them.
    fn files_to_mask(&self, session: SessionId) -> Option<(PathBuf, PathBuf)> {
        if self.secrets.mask().is_empty() {
            return None;
        }
        let (cli, cwd) = {
            let inner = self.lock();
            let (project, found) = inner.catalog.workspace().find_session(session)?;
            (found.provider, found.location.cwd(project))
        };
        self.files_of(cli, &cwd)
    }

    /// `cli`'s directory and, in it, the files of the sessions in `cwd`, for a CLI whose files are
    /// masked.
    fn files_of(&self, cli: AiCli, cwd: &Path) -> Option<(PathBuf, PathBuf)> {
        let provider = cli.provider();
        let env = self.ai_cli_env_for(cwd, cli);
        let config =
            session_dir_var(&env, CLAUDE_CONFIG_DIR_VAR).or_else(|| provider.config_dir())?;
        let store = provider.conversation_store(&config, cwd)?;
        Some((config, store))
    }

    /// The listed sessions that `which` names, by their project, are about to be removed for good
    /// (#2816, FR-017): what [`Self::end_leaving`] needs of them, read while they and their
    /// environment are there.
    fn leaving(&self, which: impl Fn(&Path, &Session) -> bool) -> LeavingSessions {
        let (sessions, held) = {
            let inner = self.lock();
            let mut found: Vec<(AiCli, PathBuf)> = Vec::new();
            for (project, listed) in &inner.catalog.workspace().sessions {
                let named = listed.iter().filter(|s| !s.archived && which(project, s));
                found.extend(named.map(|s| (s.provider, s.location.cwd(project))));
            }
            let cwds = found.iter().map(|(_, cwd)| cwd.clone()).collect();
            // Under the lock, so nothing forgets them once they are off the list.
            (
                found,
                crate::access::secrets::Leaving::of(&self.secrets, cwds),
            )
        };
        let files = if self.secrets.mask().is_empty() {
            Vec::new()
        } else {
            let files = |(cli, cwd): &(AiCli, PathBuf)| self.files_of(*cli, cwd);
            sessions.iter().filter_map(files).collect()
        };
        LeavingSessions { files, _held: held }
    }

    /// The sessions of `leaving` are off the list and `removed` are their processes: end these and
    /// wait for it, mask what their CLIs wrote, and only then forget the tokens that no session is
    /// left for. The terminals are returned, ended, for a caller that counts them. **Blocking**, as a
    /// stop is, and off the state lock.
    fn end_leaving(&self, leaving: LeavingSessions, removed: Vec<Proc>) -> Vec<Arc<PtySession>> {
        for proc in &removed {
            let _ = proc.kill();
        }
        for proc in &removed {
            match proc {
                Proc::Pty { pty, .. } => pty.teardown(TEARDOWN_WAIT),
                Proc::Structured(child) => child.teardown(TEARDOWN_WAIT),
            }
        }
        for (config, store) in &leaving.files {
            self.secrets.mask_below(config, store);
        }
        drop(leaving);
        self.forget_unlisted_secrets();
        let terminals = removed.into_iter().filter_map(|proc| match proc {
            Proc::Pty { pty, .. } => Some(pty),
            Proc::Structured(_) => None,
        });
        terminals.collect()
    }

    /// Mask the tokens in the files `session`'s CLI keeps (#2816, FR-017): before the CLI reads them
    /// again, and once it ended. **Blocking**.
    fn mask_session_files(&self, session: SessionId) {
        if let Some((config, store)) = self.files_to_mask(session) {
            self.secrets.mask_below(&config, &store);
        }
    }

    /// [`Self::mask_session_files`] on a thread of its own, at once and again a moment later: the CLI
    /// writes a turn's last lines about when it says that the turn ended. `reported` is a file it
    /// named, which may be anywhere in its directory.
    pub(crate) fn mask_session_files_soon(&self, session: SessionId, reported: Option<PathBuf>) {
        let Some((config, store)) = self.files_to_mask(session) else {
            return;
        };
        let secrets = Arc::clone(&self.secrets);
        std::thread::spawn(move || {
            for wait in [std::time::Duration::ZERO, FILES_SETTLE] {
                std::thread::sleep(wait);
                match &reported {
                    Some(file) => secrets.mask_file(&config, file),
                    None => secrets.mask_below(&config, &store),
                }
            }
        });
    }

    /// The environment of a held task's sessions and the ssh rewrites of its git; `any_token` false
    /// rewrites nothing, `git_env` false leaves git alone but for the author.
    fn task_env_with(
        &self,
        held: &crate::access::task_tokens::TaskEnv,
        any_token: bool,
        git_identity: Option<&micold_core::workspaces::project_registry::GitIdentity>,
        identity_missing: bool,
        git_env: bool,
    ) -> (Vec<(String, String)>, Vec<String>) {
        let helper = crate::workspaces::project_clone::Job::helper_of(self);
        let base = self.with_clones(|clones, _| clones.base_or_github());
        // A token in hand lets a GitHub submodule named by an SSH URL be fetched over HTTPS with it
        // (unless `[git] ssh_to_https` is off), in the create and in the session's own git and
        // shells (#2126 M6); without one nothing is rewritten.
        let ssh_to_https = self
            .config_current()
            .is_none_or(|c| c.git.ssh_to_https.unwrap_or(true));
        let mut env = if git_env {
            crate::access::credential_config::task_env(
                &base,
                &helper,
                held,
                any_token && ssh_to_https,
                git_identity,
            )
        } else if let Some(identity) = git_identity {
            // A location order with no token: the sessions' git keeps the user's own credentials
            // but commits as the project's author (#2248), by variables alone: no `GIT_CONFIG_*`
            // block to replace the session's.
            micold_core::access::scoped_credential::git_env::identity_env(
                &identity.name,
                &identity.email,
            )
            .into_iter()
            .collect()
        } else {
            Vec::new()
        };
        // The task's block replaces the session's, so the notice is decided here too: set when
        // no identity resolves, emptied when one does and the session's own env says otherwise.
        if identity_missing {
            env.push((
                crate::access::git_identity::MISSING_ENV.to_owned(),
                crate::access::git_identity::MISSING_MESSAGE.to_owned(),
            ));
        } else if !env.is_empty() {
            env.push((
                crate::access::git_identity::MISSING_ENV.to_owned(),
                String::new(),
            ));
        }
        let rewrites = if any_token {
            crate::access::credential_config::ssh_rewrites(&base, ssh_to_https)
        } else {
            Vec::new()
        };
        (env, rewrites)
    }

    /// Hold a `location` order's token for the sessions in `cwd` (#2126 M6, FR-008):
    /// [`Self::begin_session_task`], and a wait for the `SessionCreate` that `client` sends next,
    /// so the last session leaving the location meanwhile does not end the task under it. The wait
    /// is set first: a vacancy check that runs between the two sees it and keeps the task, and one
    /// that ran before it holds `task_session_env` until its end is done, so the task begins after.
    #[allow(clippy::too_many_arguments)] // the order's own fields plus the waiting client
    pub fn begin_location_task(
        &self,
        client: ClientId,
        task: &micold_core::coordination::work_order::TaskId,
        project: &str,
        token: Option<&micold_core::coordination::work_order::HandedToken>,
        env_allowlist: &[String],
        upstreams: &[micold_core::access::upstream_credentials::UpstreamGrant],
        git_identity: Option<&micold_core::workspaces::project_registry::GitIdentity>,
        cwd: &Path,
    ) -> std::io::Result<()> {
        let until = Instant::now() + LOCATION_WAIT;
        self.location_waits
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry(cwd.to_path_buf())
            .or_default()
            .push((client, until));
        // No token, no git socket: the order then carries only upstream credentials, and the
        // sessions' git keeps the user's own credentials (review A F1, #2175 M17).
        let begun = self.begin_task(
            task,
            project,
            token,
            env_allowlist,
            upstreams,
            git_identity,
            cwd,
            token.is_some(),
        );
        if begun.is_err() {
            let mut first = true;
            self.drop_location_waits(|at, c, u| {
                let gone = first && at == cwd && c == client && u == until;
                first &= !gone;
                gone
            });
        }
        begun
    }

    /// `client`'s `SessionCreate` in `cwd` is answered, made, refused or turned away: its wait
    /// ends, and with it a location's task that has no session there (a failed create).
    pub fn location_create_settled(&self, client: ClientId, cwd: &Path) {
        let mut first = true;
        self.drop_location_waits(|at, c, _| {
            let gone = first && at == cwd && c == client;
            first &= !gone;
            gone
        });
    }

    /// Waits past their deadline at `now` end (review A round 2 F2), and with them a location's
    /// task that has no session: the supervisor's tick runs it.
    pub fn expire_location_waits_at(&self, now: Instant) {
        self.drop_location_waits(|_, _, until| until <= now);
    }

    /// Drop the waits `gone` picks (by location, client and deadline); when one went, end the
    /// locations left vacant.
    fn drop_location_waits(&self, mut gone: impl FnMut(&Path, ClientId, Instant) -> bool) {
        let mut any = false;
        self.location_waits
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|cwd, list| {
                list.retain(|(client, until)| {
                    let drop = gone(cwd, *client, *until);
                    any |= drop;
                    !drop
                });
                !list.is_empty()
            });
        if any {
            self.end_vacant_locations();
        }
    }

    /// End every location's task whose location has no session in the catalog and no create on
    /// its way (FR-009, review A F2). Runs after any route that removes a session from the
    /// catalog, so the last session to go ends the task however it goes.
    ///
    /// One decision under `task_session_env` (review A round 2 F1): the lock is held from the
    /// snapshot of the tasks to their removal, so a `location` order cannot begin a task between
    /// the check and the end. The waits are read before the catalog: a create puts its session in
    /// the catalog before it settles its wait, so whichever read comes second sees it. Lock order:
    /// `task_session_env`, then `location_waits`, then `inner` (as `begin_session_task` takes
    /// `inner` under `task_session_env`).
    fn end_vacant_locations(&self) {
        let mut sessions = self
            .task_session_env
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Each place a location's task is used: its entries, and where it is shared (BUG-2222).
        let mut held: Vec<(PathBuf, micold_core::coordination::work_order::TaskId)> = sessions
            .iter()
            .filter(|(_, (task, _, _))| task.is_location())
            .map(|(cwd, (task, _, _))| (cwd.clone(), task.clone()))
            .collect();
        held.extend(
            self.shared_tasks
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .iter()
                .flat_map(|(cwd, tasks)| tasks.iter().map(move |t| (cwd.clone(), t.clone()))),
        );
        held.sort();
        held.dedup();
        if held.is_empty() {
            return;
        }
        let now = Instant::now();
        let waiting: std::collections::HashSet<PathBuf> = {
            let mut waits = self
                .location_waits
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            waits.retain(|_, list| {
                list.retain(|(_, until)| *until > now);
                !list.is_empty()
            });
            waits.keys().cloned().collect()
        };
        let occupied: std::collections::HashSet<PathBuf> = {
            let inner = self.lock();
            inner
                .catalog
                .workspace()
                .sessions
                .iter()
                .flat_map(|(project, list)| {
                    list.iter()
                        .filter(|s| !s.archived)
                        .map(move |s| s.location.cwd(project))
                })
                .collect()
        };
        let vacant = |cwd: &PathBuf| !occupied.contains(cwd) && !waiting.contains(cwd);
        let mut allowlist = self
            .task_allowlist
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut shared = self
            .shared_tasks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for (cwd, task) in held.iter().filter(|(cwd, _)| vacant(cwd)) {
            // A task an agent's session shares (BUG-2222) lives while any place it is used is: a
            // vacant one drops only its own use.
            if held.iter().any(|(other, t)| t == task && !vacant(other)) {
                if sessions.get(cwd).is_some_and(|(t, _, _)| t == task) {
                    sessions.remove(cwd);
                }
                if allowlist.get(cwd).is_some_and(|(t, _)| t == task) {
                    allowlist.remove(cwd);
                }
                if let Some(list) = shared.get_mut(cwd) {
                    list.retain(|t| t != task);
                }
            } else {
                self.task_tokens.end(task);
                self.held_trackers.end(task);
                sessions.retain(|_, (id, _, _)| id != task);
                allowlist.retain(|_, (id, _)| id != task);
                shared
                    .values_mut()
                    .for_each(|list| list.retain(|t| t != task));
            }
        }
        shared.retain(|_, list| !list.is_empty());
    }

    /// The orchestrator's `EndTask` (FR-009): a location's task ends only when its location is
    /// empty and no create waits, so a repeated or late one never ends it under a session (review
    /// A F2); any other task ends now.
    pub fn end_task_asked(&self, task: &micold_core::coordination::work_order::TaskId) {
        if task.is_location() {
            self.end_vacant_locations();
        } else {
            self.end_task(task);
        }
    }

    /// The task is over: drop its holding, its socket and its session environment (FR-009).
    pub fn end_task(&self, task: &micold_core::coordination::work_order::TaskId) {
        self.task_tokens.end(task);
        self.held_trackers.end(task);
        let mut sessions = self
            .task_session_env
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        sessions.retain(|_, (id, _, _)| id != task);
        self.shared_tasks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|_, list| {
                list.retain(|t| t != task);
                !list.is_empty()
            });
        drop(sessions);
        self.task_allowlist
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|_, (id, _)| id != task);
    }

    /// BUG-2222: the session an agent starts with the MCP tools in `cwd` gets the task of the
    /// agent's own location `from`, as the web client's create gets its location's (#2126 M6):
    /// the same token, socket and allowlist, so `TokenUpdate`, `TokenRevoke` and the lease reach
    /// it too, and the task lives while either location has a session. A tool call is scoped to
    /// its caller's project, so the token is that project's. Only a location's task is shared, and
    /// never over another task held in `cwd`.
    ///
    /// True when `cwd` now holds that task: then a wait of [`AGENT_CLIENT`] keeps the vacancy
    /// check off `cwd` until [`Self::location_create_settled`] with it, once the start is done,
    /// one wait per start (review A F3), for as long as the start takes (F5).
    pub fn share_location_task(&self, from: &Path, cwd: &Path) -> bool {
        if !self.share_held_task(from, cwd) {
            return false;
        }
        self.location_waits
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry(cwd.to_path_buf())
            .or_default()
            .push((AGENT_CLIENT, Instant::now() + AGENT_WAIT));
        true
    }

    /// BUG-2626: a session of a child worktree, started or respawned, gets the task its agent
    /// shared there ([`Self::share_location_task`]), which a daemon restart ends: it re-holds only
    /// the locations an order named, never the worktrees an agent's session shared a task into.
    ///
    /// On a `resume` with no task in the session's location, the task is shared again from the
    /// location the session's record names, the project's own location when it names none (a
    /// session created before the record kept it); never on a fresh start, which has no task to
    /// get back. The session is in the catalog, so its location is occupied and no wait is needed.
    /// Then, a session with nothing recorded gets the place its location's shared task came from
    /// recorded, for the next restart.
    fn restore_shared_task(&self, id: SessionId, resume: bool) {
        let found = {
            let inner = self.lock();
            inner
                .catalog
                .workspace()
                .sessions
                .iter()
                .find_map(|(project, list)| {
                    list.iter().find(|s| s.id == id).map(|s| {
                        (
                            project.clone(),
                            s.location.cwd(project),
                            s.task_from.clone(),
                        )
                    })
                })
        };
        let Some((project, cwd, recorded)) = found else {
            return;
        };
        if resume && self.task_at(&cwd).is_none() {
            let from = recorded.clone().unwrap_or(project);
            if from != cwd {
                self.share_held_task(&from, &cwd);
            }
        }
        if recorded.is_none() {
            if let Some(origin) = self.shared_task_origin(&cwd) {
                self.lock().catalog.set_task_from(id, &origin);
            }
        }
    }

    /// Where the task shared into `cwd` came from, while it is shared there.
    fn shared_task_origin(&self, cwd: &Path) -> Option<PathBuf> {
        let sessions = self
            .task_session_env
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (live, _, _) = sessions.get(cwd)?;
        let shared = self
            .shared_tasks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !shared.get(cwd).is_some_and(|list| list.contains(live)) {
            return None;
        }
        self.task_origins
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(cwd)
            .cloned()
    }

    /// Share the location task held at `from` into `cwd` (see [`Self::share_location_task`]),
    /// without a wait. True when `cwd` holds that task now.
    fn share_held_task(&self, from: &Path, cwd: &Path) -> bool {
        let mut sessions = self
            .task_session_env
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(held) = sessions
            .get(from)
            .filter(|(t, _, _)| t.is_location())
            .cloned()
        else {
            return false;
        };
        match sessions.get(cwd) {
            Some((live, _, _)) if *live != held.0 => return false,
            // Shared by another start already, or the agent's own location.
            Some(_) => {}
            None => {
                let mut allowlist = self
                    .task_allowlist
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if let Some(names) = allowlist.get(from).cloned() {
                    allowlist.insert(cwd.to_path_buf(), names);
                }
                drop(allowlist);
                self.shared_tasks
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .entry(cwd.to_path_buf())
                    .or_default()
                    .push(held.0.clone());
                self.task_origins
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .insert(cwd.to_path_buf(), from.to_path_buf());
                sessions.insert(cwd.to_path_buf(), held);
            }
        }
        true
    }

    /// `env` with `which`'s configured `[[ai.cli]]` overlay added (`with_configured_env`), or
    /// `env` unchanged with no entry for `which`.
    fn ai_cli_env_overlay(
        &self,
        env: Vec<(String, String)>,
        which: AiCli,
    ) -> Vec<(String, String)> {
        match self.configured_ai_cli(which) {
            Some(cli) => {
                let env = with_configured_env(env, &cli);
                self.with_host_config_dir(env, which, &cli)
            }
            None => env,
        }
    }

    /// T065, host and SSH: a configured `sign_in_file` wins, so the session gets
    /// `<data_dir>/ai/<id>/` as its config dir with the sign-in and the user's own settings linked
    /// in ([`micold_core::platform::daemon_config::ai_cli::prepare_host_config_dir`]); the machine's own
    /// sign-in file is never touched. A no-op on a sandbox kind (its sign-in arrives through the
    /// read-only mount) and without a data directory; a failure is logged, never fatal (FR-019).
    fn with_host_config_dir(
        &self,
        mut env: Vec<(String, String)>,
        which: AiCli,
        cli: &micold_core::platform::daemon_config::AiCli,
    ) -> Vec<(String, String)> {
        use micold_core::platform::daemon_config::{
            ai_cli::prepare_host_config_dir,
            ai_cli_seed::{seed_host_config_dir, uses_machine_sign_in},
            Kind,
        };
        // `use_machine_sign_in` (T099): the CLI keeps the machine's own sign-in and config dir.
        if uses_machine_sign_in(cli) {
            return env;
        }
        let (Some(sign_in), Some(data_dir)) = (&cli.sign_in_file, self.pasted_data_dir.get())
        else {
            return env;
        };
        let on_host = matches!(
            self.config.get().map(|c| c.current().daemon.kind),
            Some(Kind::Host | Kind::Ssh)
        );
        if !on_host {
            return env;
        }
        let live = which.provider().config_dir();
        match prepare_host_config_dir(data_dir, cli.id, sign_in.path(), live.as_deref()) {
            Ok(Some((name, dir))) => {
                env.retain(|(existing, _)| existing != name);
                env.push((name.to_string(), dir.display().to_string()));
                // T096/T098: seeded copies beside the sign-in, never links, never copied back.
                let user_claude_json =
                    directories::UserDirs::new().map(|dirs| dirs.home_dir().join(".claude.json"));
                if let Err(e) =
                    seed_host_config_dir(data_dir, cli, user_claude_json.as_deref(), false)
                {
                    tracing::warn!(error = %e, cli = ?cli.id, "could not seed the config dir");
                }
            }
            Ok(None) => {}
            Err(e) => {
                tracing::warn!(error = %e, cli = ?cli.id, "could not prepare the sign-in config dir")
            }
        }
        env
    }

    /// The `PATH` a session spawned in `cwd` gets (feature 029, BUG-001, FR-003b): the one the
    /// environment-include result for `cwd` carries, or this process's own when environment-include
    /// is off or the script left `PATH` alone.
    ///
    /// On Unix the fallback is exactly what the spawn inherits. On Windows it is a subset:
    /// `supervisor::prefer_process_path` gives the child this process's `PATH` *followed by* the
    /// system and user `PATH` the registry holds, so a CLI installed since the service started
    /// spawns but is not offered. That is the safe direction — nothing is offered that would then
    /// fail to start — and closing it belongs with the registry read, not here.
    ///
    /// Through [`Self::env_include_vars_for`], so it shares that per-directory cache with the
    /// spawns themselves, is invalidated by the same `SettingsSet` and `WorktreeDelete` paths
    /// (which win over a resolve in progress), and may block on a first resolution — its own, or
    /// one already in progress for `cwd` that it shares rather than repeats (FR-021, BUG-005):
    /// never call it under the state lock. Matched without regard
    /// to case, because Windows spells it `Path`.
    fn spawn_path_for(&self, cwd: &Path) -> std::ffi::OsString {
        session_path(&self.env_include_vars_for(cwd))
    }

    /// Whether `cli`, started in `cwd`, would first ask the user to trust that folder (feature
    /// 034, FR-017, research R12): its own trust record, read where the session would see it
    /// (`CLAUDE_CONFIG_DIR` / `COPILOT_HOME` from its launch environment first). Read-only; the
    /// CLI's configuration is never written.
    pub fn cli_would_ask_trust(&self, cwd: &Path, cli: AiCli) -> bool {
        use micold_core::sessions::provider::FolderTrust;
        let provider = cli.provider();
        let trust = provider.folder_trust();
        if trust == FolderTrust::NeverAsks {
            return false;
        }
        let env = self.ai_cli_env_for(cwd, cli);
        let locations = ConfigLocations {
            home: directories::UserDirs::new().map(|dirs| dirs.home_dir().to_path_buf()),
            claude_config_dir: session_dir_var(&env, CLAUDE_CONFIG_DIR_VAR),
            copilot_config_dir: (trust == FolderTrust::CopilotTrustedFolders)
                .then(|| session_dir_var(&env, COPILOT_HOME_VAR).or_else(|| provider.config_dir()))
                .flatten(),
            codex_home: (trust == FolderTrust::CodexProjects)
                .then(|| session_dir_var(&env, CODEX_HOME_VAR).or_else(|| provider.config_dir()))
                .flatten(),
        };
        micold_core::platform::mcp::trust::would_ask_trust(trust, &locations, cwd)
    }

    /// Which AI CLIs a session spawned in `cwd` would find (feature 029, BUG-001, FR-003b) — the
    /// answer to `ClientMsg::AiCliAvailabilityRequest`. May block on a first environment-include
    /// resolution for `cwd`; the caller runs it off the connection loop.
    pub fn ai_clis_available_in(&self, cwd: &Path) -> Vec<AiCli> {
        self.only_offered(micold_core::sessions::provider::available_in(
            &self.spawn_path_for(cwd),
        ))
    }

    /// [`Self::ai_clis_available_in`] with the state of the environment that was walked (feature
    /// 037, contract A3). Both come from one [`ResolvedEnv`], so the set and the reason for what
    /// it lacks describe one attempt (FR-012). Blocks as `ai_clis_available_in` does.
    pub fn availability_in(&self, cwd: &Path) -> (Vec<AiCli>, SpawnEnv) {
        let resolved = self.spawn_env_for(cwd);
        (
            self.only_offered(micold_core::sessions::provider::available_in(
                &session_path(&resolved.vars),
            )),
            resolved.env,
        )
    }

    /// The answer to `ClientMsg::AiCliAvailabilityRequest` for `dir` (contract A2).
    ///
    /// `None` is the request that named no directory on a machine with no home directory, and the
    /// answer when the resolving task itself failed (S7): this process's own `PATH` is walked, as
    /// before, and the state is known only where the settings alone decide it. With the settings
    /// calling for an attempt and none made it is `None`, and the client gives no reason (FR-011).
    pub fn availability_for(&self, dir: Option<&Path>) -> (Vec<AiCli>, Option<SpawnEnv>) {
        match dir {
            Some(dir) => {
                let (available, env) = self.availability_in(dir);
                (available, Some(env))
            }
            None => {
                let settings = self.lock().catalog.settings_wire();
                (
                    micold_core::sessions::provider::available_here(),
                    SpawnEnv::classify(
                        settings.env_include_enabled,
                        &settings.env_include_script_path,
                        None,
                    ),
                )
            }
        }
    }

    /// Invalidate the cached environment-include resolution for one directory (BUG-003) — called
    /// when the worktree at that path is deleted, mirroring the equivalent fix recorded in
    /// `specs/011-env-include-script/bugs/BUG-002.md`'s Resolution: a worktree recreated for the
    /// same branch reuses the exact same path (dir names are derived from the branch name), so a
    /// stale pre-deletion snapshot would otherwise be served forever for that path. Also called
    /// after a refused AI-CLI start (`mcp/tools.rs`), and, through
    /// [`Self::forget_session_env`], by both manual restart controls (`ClientMsg::SessionRestart`
    /// and `ClientMsg::SessionRestartShell`, 011 FR-007(b), BUG-442).
    ///
    /// Removes a resolve in progress for `cwd` too, which then answers only the callers already
    /// waiting on it and caches nothing: the invalidation wins, and the next ask resolves afresh
    /// (FR-021, BUG-005).
    ///
    /// A cell that held a failure takes its report with it, so every window is sent the catalog
    /// again (FR-022, BUG-454).
    pub fn invalidate_env_include(&self, cwd: &Path) {
        let removed = self.lock().env_include_cache.remove(cwd);
        if removed.as_ref().is_some_and(holds_failure) {
            self.broadcast_catalog();
        }
    }

    /// Drop the cached environment-include resolution for `session`'s own directory, so the next
    /// spawn there re-sources the script (feature 011, FR-007(b), BUG-442): the user's manual
    /// restart of a session's AI CLI (`ClientMsg::SessionRestart`) or of one of its terminals
    /// (`ClientMsg::SessionRestartShell`). Only that directory: others stay cached (FR-020).
    ///
    /// The directory is the one [`Self::open_shell`] and `start_session` spawn in,
    /// `SessionLocation::cwd` of the catalog entry. A session the catalog does not hold drops
    /// nothing. Two short locks, no subprocess.
    pub fn forget_session_env(&self, session: SessionId) {
        let cwd =
            self.lock()
                .catalog
                .workspace()
                .sessions
                .iter()
                .find_map(|(project, sessions)| {
                    sessions
                        .iter()
                        .find(|s| s.id == session)
                        .map(|s| s.location.cwd(project))
                });
        if let Some(cwd) = cwd {
            self.invalidate_env_include(&cwd);
        }
    }

    /// Record `reason` as why `id` did not start, and drop the resolution of `cwd` the launch gate
    /// read to reach it (037 M2 review F1).
    ///
    /// The reason tells the user to change something and start again, so the next start has to
    /// look again. Served from the cache, a restart after the script was fixed, or the folder
    /// restored, read the attempt that failed and was refused in the same words. Only the gate's
    /// own refusals drop it; what else should is #438's question.
    ///
    /// One short lock for both. Not for a caller that holds the state lock: it is not reentrant.
    ///
    /// A failure the dropped cell held leaves the catalog snapshot's `env_include_failures` with it
    /// (FR-022, BUG-454). Nothing is broadcast here: the start this refuses returns an error, and
    /// `ops::start_session` broadcasts the catalog for a failed start once it has finished.
    fn refuse_and_forget_env(&self, id: SessionId, cwd: &Path, reason: &str) {
        let mut inner = self.lock();
        inner.start_failures.insert(id, reason.to_string());
        inner.env_include_cache.remove(cwd);
    }

    /// Adopt the token this daemon will require, read from `path`.
    ///
    /// Called once at startup. A daemon that was given a token path and cannot read it must fail
    /// loudly rather than fall back to accepting everyone: a sandbox whose authentication silently
    /// turned itself off is worse than one that refuses to start.
    pub fn set_auth_token(&self, path: &Path) -> std::io::Result<()> {
        let token = micold_core::platform::protocol::auth::Token::read_from(path)?;
        let _ = self.auth_token.set(token);
        Ok(())
    }

    /// What this daemon compares a client's introduction against (feature 027).
    pub fn expectation(&self) -> micold_core::platform::protocol::handshake::Expectation {
        micold_core::platform::protocol::handshake::Expectation {
            token: self.auth_token.get().cloned(),
            build: crate::platform::server::daemon_build(),
            image: image_reference(),
        }
    }

    /// See [`Catalog::restore_missing_file`]: write the held list back if a launch moved the file
    /// aside (002 BUG-007). Asked on every connection and at the stop. Best-effort, like every
    /// catalog write — a failure is logged, and the caller proceeds.
    pub fn restore_missing_catalog_file(&self) {
        let inner = self.lock();
        match inner.catalog.restore_missing_file() {
            Ok(true) => tracing::warn!(
                "projects.json was missing; wrote back the project list this service holds"
            ),
            Ok(false) => {}
            Err(err) => tracing::warn!(%err, "could not write back a missing projects.json"),
        }
    }

    /// Run stateless (#2126 M9, FR-023): the catalog and settings stop reaching the disk, then the
    /// files go. Asked once step 2 is confirmed outside local mode ([`crate::fleet::stateless`]).
    pub fn go_stateless(&self, data_dir: &Path) {
        {
            let mut inner = self.lock();
            inner.catalog.stop_persisting();
            // #2309 (FR-007): what the daemon no longer keeps in `projects.json` goes to one
            // record file per session on its volume.
            if inner.catalog.session_records().is_none() {
                inner.catalog.enable_session_records(data_dir);
            }
        }
        let removed = crate::fleet::stateless::retire(data_dir);
        tracing::info!(
            removed,
            "the daemon is stateless: the orchestrator owns the projects"
        );
    }

    /// A stateless daemon lists no project after a restart, so a work order's project is adopted in
    /// memory when it is a git repository on this disk (#2126 M9, FR-023). A daemon that persists
    /// its catalog keeps its own list, and a folder that is no repository is left to refuse.
    /// **Blocking.**
    pub fn adopt_ordered_project(&self, project: &Path) {
        if self.lock().catalog.persists() || !project.join(".git").exists() {
            return;
        }
        if self
            .catalog_snapshot()
            .projects
            .iter()
            .any(|p| p.path == project)
        {
            return;
        }
        if let Err(err) = self.add_project(project) {
            tracing::warn!(%err, project = %project.display(), "could not adopt the ordered project");
        }
    }

    /// The `Welcome` payload for a freshly-handshaked client.
    pub fn welcome_payload(&self) -> (CatalogSnapshot, DaemonSettings) {
        let inner = self.lock();
        (Self::snapshot_locked(&inner), inner.catalog.settings_wire())
    }

    /// The plan usage a freshly-handshaked client is given: the reading held, dropped first if
    /// every window of it has reset (feature 490, W1, R7).
    pub fn welcome_plan_usage(&self) -> Option<UsageReading> {
        let mut inner = self.lock();
        let now = unix_secs();
        if inner
            .plan_usage
            .as_ref()
            .is_some_and(|reading| reading.current(now).is_none())
        {
            inner.plan_usage = None;
        }
        inner.plan_usage.clone()
    }

    /// Whether plan usage is on (feature 490, FR-001).
    pub fn plan_usage_enabled(&self) -> bool {
        self.lock().catalog.plan_usage_enabled()
    }

    /// Keep `reading`, reported by `session`, as the plan's usage (feature 490, FR-019, R6).
    /// Returns whether it was kept, and every window is to be told: not while plan usage is off
    /// (S3.2), not for a session this service does not run, not when the session only repeats
    /// what it last reported (an idle session's status line, which must not undo another
    /// session's newer values), and not for the same windows as the reading held less than a
    /// minute later — so ten idle sessions do not push on every turn.
    pub fn note_plan_usage(&self, session: SessionId, reading: UsageReading) -> bool {
        let mut inner = self.lock();
        if !inner.catalog.plan_usage_enabled() || !inner.sessions.contains_key(&session) {
            return false;
        }
        let repeated = inner
            .plan_usage_reported
            .insert(session, reading.windows.clone())
            .is_some_and(|last| last == reading.windows);
        if repeated && inner.plan_usage.is_some() {
            return false;
        }
        if inner.plan_usage.as_ref().is_some_and(|held| {
            held.same_windows(&reading)
                && reading.obtained_at - held.obtained_at < PLAN_USAGE_UNCHANGED_SECS
        }) {
            return false;
        }
        inner.plan_usage = Some(reading);
        true
    }

    /// Offer `reading`, reported by `session`, to every window (feature 490, FR-018, FR-019; feature
    /// 944, research R4): kept as [`Self::note_plan_usage`] decides — never while plan usage is off
    /// (FR-011) — and, when kept, pushed as `PlanUsageChanged` and the session's logged failures
    /// forgotten (FR-016). Returns whether it was kept. Both sources, the status route and a
    /// structured session's plan-limit event, come here.
    pub fn offer_plan_usage(&self, session: SessionId, reading: UsageReading) -> bool {
        let _order = self
            .plan_usage_offer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let kept = self.note_plan_usage(session, reading.clone());
        if kept {
            self.plan_usage_rejections.accepted(session.0);
            self.broadcast(DaemonMsg::PlanUsageChanged {
                reading: Some(reading),
            });
        }
        kept
    }

    /// The once-per-answer log of plan-usage readings not used (feature 490, FR-016).
    pub fn plan_usage_rejections(&self) -> &crate::sessions::plan_usage::Rejections {
        &self.plan_usage_rejections
    }

    /// The feed of structured sessions' plan-limit readings (feature 944).
    pub fn plan_usage_feed(&self) -> &crate::sessions::plan_usage::Feed {
        &self.plan_usage_feed
    }

    /// The feed of the permission modes structured sessions' CLIs report (#942 FR-016), drained by
    /// [`crate::platform::server::spawn_mode_reports`]. Each report is the session, the mode and whether it
    /// came from the CLI's `init` (a launch) rather than a `status` line (#2206 R5).
    pub fn mode_reports(
        &self,
    ) -> &crate::sessions::plan_usage::Feed<(SessionId, PermissionMode, bool)> {
        &self.mode_reports
    }

    /// The feed of the conversations structured sessions' CLIs report (#943 FR-005a), drained by
    /// [`crate::platform::server::spawn_conversation_reports`].
    pub fn conversation_reports(
        &self,
    ) -> &crate::sessions::plan_usage::Feed<(SessionId, uuid::Uuid)> {
        &self.conversation_reports
    }

    /// The conversation `session`'s CLI reported in an `init` line (#943 FR-005a, provisional:
    /// ledger decision 2): kept, so every later launch resumes it, when it differs from the
    /// recorded one. Not on the wire.
    /// `true` when the recorded conversation changed.
    pub fn follow_reported_conversation(&self, session: SessionId, handle: uuid::Uuid) -> bool {
        match self.lock().catalog.set_conversation(session, handle) {
            Ok(changed) => changed,
            Err(err) => {
                tracing::warn!(session = %session.0, %err, "the conversation the CLI reported was not kept");
                false
            }
        }
    }

    /// The structured sessions' turn ends, for [`crate::platform::server::spawn_input_driver`] (#941).
    pub fn input_feed(
        &self,
    ) -> &crate::sessions::plan_usage::Feed<crate::sessions::structured::TurnClosed> {
        &self.input_feed
    }

    /// Turn plan usage on or off (feature 490, FR-002) and push `SettingsChanged` to every
    /// client; turning it off also drops the reading held and pushes `PlanUsageChanged { None }`.
    pub fn set_plan_usage_enabled(&self, on: bool) -> std::io::Result<()> {
        let (settings, cleared) = {
            let mut inner = self.lock();
            inner.catalog.set_plan_usage_enabled(on)?;
            if !on {
                inner.plan_usage_reported.clear();
            }
            let cleared = !on && inner.plan_usage.take().is_some();
            (inner.catalog.settings_wire(), cleared)
        };
        // Every live Claude Code session gets its settings file rewritten with or without the relay
        // (research R9, FR-002); off the state lock, as it writes files.
        if let Some(receiver) = self.hooks.get() {
            receiver.set_plan_usage(on);
        }
        self.broadcast(DaemonMsg::SettingsChanged { settings });
        if cleared {
            self.broadcast(DaemonMsg::PlanUsageChanged { reading: None });
        }
        Ok(())
    }

    /// Set the plan-usage warning threshold, clamped into 50–100 (feature 490, FR-005), and push
    /// `SettingsChanged` to every client. Each window recomputes the warning look from the reading
    /// it holds.
    pub fn set_plan_usage_warn_percent(&self, percent: u8) -> std::io::Result<()> {
        self.change_settings(|catalog| catalog.set_plan_usage_warn_percent(percent))
    }

    /// A full catalog snapshot with each project's worktrees overlaid from the live git+fs discovery
    /// cache (T053). The catalog is the single writer of *durable* state (projects, sessions, display
    /// names); worktree existence/branch/status is git truth, cached in [`Inner::worktrees`] and
    /// merged here so a snapshot never runs a git subprocess under the state lock. Display names still
    /// come from the durable `worktree_names` overrides.
    fn snapshot_locked(inner: &Inner) -> CatalogSnapshot {
        let mut snapshot = inner.catalog.snapshot();
        // Each session directory whose cached attempt failed (FR-022, BUG-454), in a stable order.
        snapshot.env_include_failures = inner
            .env_include_cache
            .iter()
            .filter_map(|(dir, cell)| {
                let resolved = cell.get()?;
                let outcome = resolved.outcome.as_ref().filter(|_| resolved.failed())?;
                Some(EnvIncludeFailure {
                    dir: dir.clone(),
                    outcome: outcome.clone(),
                })
            })
            .collect();
        snapshot
            .env_include_failures
            .sort_by(|a, b| a.dir.cmp(&b.dir));
        let overrides = &inner.catalog.workspace().worktree_names;
        for project in &mut snapshot.projects {
            if let Some(clone) = inner.clones.state_of(&project.path) {
                if let Ok(repo) = micold_core::trackers::github_url::parse_github_url(&format!(
                    "https://github.com/{}",
                    clone.repo()
                )) {
                    project.identity = crate::workspaces::project_clone::identity_of(&repo);
                }
                project.clone = Some(clone.clone());
            }
            Self::overlay_live_summaries(inner, &mut project.sessions);
            if let Some(discovered) = inner.worktrees.get(&project.path) {
                let names = overrides.get(&project.path);
                let parents = inner.catalog.worktree_parent_views(&project.path);
                project.worktrees = discovered
                    .iter()
                    .map(|wt| {
                        let (parent, parent_dir) = parents
                            .get(&wt.dir_name)
                            .map(|view| {
                                view.wire(|dir| {
                                    crate::platform::catalog::display_name_of(names, dir)
                                })
                            })
                            .unzip();
                        WorktreeSnapshot {
                            daemon: inner.catalog.daemon_id().clone(),
                            dir_name: wt.dir_name.clone(),
                            branch: wt.branch.clone(),
                            display_name: crate::platform::catalog::display_name_of(
                                names,
                                &wt.dir_name,
                            ),
                            status: wire_worktree_status(wt.status),
                            path: wt.path.clone(),
                            included: wt.included,
                            parent,
                            parent_dir: parent_dir.flatten(),
                        }
                    })
                    .collect();
            }
        }
        snapshot
    }

    /// Overlay each summary's runtime-only fields — `activity`, the live OSC-0 title, and the input
    /// high-water mark — from the live registry (US2, T046/T047; T110/FR-028a). Durable state (the
    /// catalog) never carries activity (H3/A4), the persisted `label` lags the terminal title, and
    /// the `InputReceiver` lives with the session rather than the catalog, so all three are projected
    /// here at snapshot time. A session with no live entry keeps the catalog's values (activity
    /// `Unknown`, the persisted label, input serial `0`).
    ///
    /// `input_serial` is what lets a **new client process** drive a session it did not start: its
    /// stamper is empty, so without this it would stamp `0` into a receiver already at `N` and have
    /// every keystroke discarded as `Stale` (BUG-006).
    /// How one client is named to another: build **and** window instance (`010` BUG-022).
    ///
    /// A client that has already gone is named by a placeholder whose nonce is empty, so it can
    /// never compare equal to a live window's instance — a "who holds it" answer about a
    /// connection that no longer exists must not read as "you do".
    fn identify(inner: &Inner, id: ClientId) -> ClientIdentity {
        inner
            .clients
            .get(&id)
            .map(|c| c.identity.clone())
            .unwrap_or_else(|| {
                ClientIdentity::new(
                    "(a client that has since disconnected)",
                    ClientInstance {
                        pid: 0,
                        nonce: String::new(),
                    },
                )
            })
    }

    fn overlay_live_summaries(inner: &Inner, summaries: &mut [SessionSummary]) {
        for summary in summaries {
            summary.binding_notice = inner.binding_notices.get(&summary.id).cloned();
            summary.context_tokens = inner
                .context_tokens
                .lock()
                .ok()
                .and_then(|m| m.get(&summary.id).copied());
            summary.compactions = inner
                .compactions
                .lock()
                .ok()
                .and_then(|m| m.get(&summary.id).copied())
                .unwrap_or(0);
            summary.reported_model = inner
                .reported_models
                .get(&summary.id)
                .filter(|_| summary.kind == SessionKind::Structured)
                .cloned();
            if let Some(live) = inner.sessions.get(&summary.id) {
                // Unix seconds of the last activity change or input (#2286 M9): what the stuck
                // rule reads. Output frames alone do not move it.
                let idle = micold_core::platform::clock::now().saturating_sub(live.last_active);
                summary.last_activity_at = Some(
                    unix_secs().saturating_sub(i64::try_from(idle.as_secs()).unwrap_or(i64::MAX)),
                );
                summary.activity = live.activity.signal().clone();
                summary.paused_on_user = live.turn.paused_on_user();
                summary.state_since = Some(live.state_since);
                summary.input_serial = live.input.expected();
                summary.hook_activity =
                    (!live.hook_activity.is_empty()).then(|| live.hook_activity.clone());
                summary.env_received = inner
                    .env_received
                    .get(&summary.id)
                    .cloned()
                    .unwrap_or_default();
                // `012` FR-008/BUG-003: which shell instances exist is durable-ish client state,
                // but which are *alive* is only knowable here. The client cannot infer it — no
                // frames is a quiet shell as much as a dead one.
                // Filtered by actual liveness, not merely by presence in the map: a shell that
                // exits stays registered so its final screen survives, and reporting it live would
                // make `exited` unreachable — the state `012` FR-008 most needs (BUG-003).
                summary.live_shells = live
                    .procs
                    .iter()
                    .filter_map(|(p, proc)| match p {
                        SessionProcess::Shell(id) if proc.is_alive() => Some(*id),
                        _ => None,
                    })
                    .collect();
                if let Some(title) = &live.last_title {
                    summary.title = SessionLabel::Named(title.clone());
                }
            } else if let Some(signal) = inner.ended.get(&summary.id) {
                // No live entry, but this daemon watched it end (`010` BUG-018). The catalog cannot
                // carry activity (H3/A4) and the FSM went with the live entry, so this is the only
                // place the signal can come from — and it is only ever consulted here, where there
                // is no live FSM to disagree with.
                summary.activity = signal.clone();
            }
            // A start that failed for a reason worth saying (feature 026, FR-010). `attempts: 0`
            // deliberately: a missing binary is not a crash loop, and letting it climb toward
            // `MAX_RESTART_ATTEMPTS` would be three retries of a `PATH` problem — noise, and it
            // makes the reason arrive late.
            if let Some(reason) = inner.start_failures.get(&summary.id) {
                summary.lifecycle = WireLifecycle::Failed {
                    reason: reason.clone(),
                    attempts: 0,
                };
            }
            // A start in flight (`begin_start` until `finish_start`) of a session with no process
            // yet is `Starting`, whatever the record still says: the record learns `Running` only
            // once the process exists, and a previous failure is no longer the latest news
            // (feature 034, US3 s1). Projected here rather than written to the record, because the
            // start reads the record's `InterruptedResumable` to decide how to resume.
            if inner.starting.contains_key(&summary.id)
                && !inner.sessions.contains_key(&summary.id)
                && matches!(
                    summary.lifecycle,
                    WireLifecycle::Idle
                        | WireLifecycle::Failed { .. }
                        | WireLifecycle::InterruptedResumable
                )
            {
                summary.lifecycle = WireLifecycle::Starting;
            }
        }
    }

    /// Register a client, returning its id and the receiver its writer task drains. Increments the
    /// connected-client count (FR-002).
    pub fn register(
        &self,
        identity: ClientIdentity,
    ) -> (ClientId, mpsc::UnboundedReceiver<Frame<DaemonMsg>>) {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::unbounded_channel();
        {
            let mut inner = self.lock();
            // A window that connects while prompts are pending is shown each of them, with the
            // time it has left (FR-014). Under the same lock as the insert, so a prompt opened
            // meanwhile reaches it exactly once: by this replay or by its broadcast.
            for prompt in inner.confirmations.replay(tokio::time::Instant::now()) {
                let _ = tx.send(Frame::Control(prompt));
            }
            // And each pending permission request, by the same rule (#942 FR-005).
            for request in inner.prompts.replay() {
                let _ = tx.send(Frame::Control(request));
            }
            // And each structured session's input, by the same rule (#941 FR-009, FR-021).
            for session in inner.structured_inputs.keys() {
                if let Some(input) = Self::input_message(&inner, *session) {
                    let _ = tx.send(Frame::Control(input));
                }
            }
            inner.clients.insert(
                id,
                ClientHandle {
                    tx,
                    identity,
                    viewed: HashMap::new(),
                },
            );
        }
        self.presence
            .lock()
            .expect("presence mutex poisoned")
            .client_connected();
        (id, rx)
    }

    /// Deregister a client on disconnect (for any reason). Releases every attachment it held —
    /// since the connection owns the attachment, EOF is the release signal (data-model T2).
    pub fn deregister(&self, id: ClientId) {
        {
            let mut inner = self.lock();
            inner.clients.remove(&id);
            inner.attachments.retain(|_, att| att.client != id);
            inner.views.remove(id);
        }
        // After `inner` is released: the lock order is `setup`, then `inner`.
        self.setup(|runs, _| runs.unwatch_all(id));
        // A `location` order whose `SessionCreate` will never come now waits no more (#2126 M6,
        // review A round 2 F2); after `inner`, which the vacancy check takes.
        self.drop_location_waits(|_, client, _| client == id);
        self.presence
            .lock()
            .expect("presence mutex poisoned")
            .client_disconnected(micold_core::platform::clock::now());
    }

    /// Record what window `id` has in view (feature 039, W1.1, W1.2). It replaces the window's
    /// last report and is forgotten when its connection ends.
    ///
    /// A report that brings an unread session into view reads it (W2.2, FR-019): `unread` is
    /// cleared, every window is sent the catalog, and the supervisor tick writes the store, as it
    /// does for an attention event ([`Self::persist_attention`]).
    pub fn set_window_view(&self, id: ClientId, view: WindowView) {
        let read = {
            let mut inner = self.lock();
            // Reborrowed so the views and the catalog borrow apart.
            let inner = &mut *inner;
            let relay = inner
                .clients
                .get(&id)
                .is_some_and(|client| client.identity.is_view_relay());
            let brought = if relay {
                inner.views.set_relay_view(id, view)
            } else {
                inner.views.set_view(id, view)
            };
            let read = brought.is_some_and(|session| inner.catalog.mark_read(session));
            inner.attention_unsaved |= read;
            read
        };
        if read {
            self.broadcast_catalog();
        }
    }

    /// Answer window `id`'s claim of attention event `seq` of `session` (feature 039, W1.4): send
    /// it `AttentionGranted` when no window has claimed that event before, and nothing otherwise.
    /// An unknown session, or a sequence the session has not reached, is not answered. Nor is a
    /// claim whose event's kind does not notify now: the **Notifications** setting or the
    /// kind's own switch is off (W4.2, FR-027; feature 613, C11). The grant names the kind.
    pub fn claim_attention(&self, id: ClientId, session: SessionId, seq: u64) {
        let granted = {
            let mut inner = self.lock();
            let inner = &mut *inner;
            let Some(current) = inner.catalog.attention_seq(session) else {
                return;
            };
            let catalog = &inner.catalog;
            inner
                .views
                .grant(session, seq, current, |kind| catalog.notify(kind))
        };
        if let Some(kind) = granted {
            self.send(id, DaemonMsg::AttentionGranted { session, seq, kind });
        }
    }

    /// Forward window `sender`'s request to show `session` of `project` to exactly one window
    /// (feature 039, W3.1, FR-012): the one attached to `project`; else the one that last reported
    /// keyboard focus; else `sender`. Nothing is checked and nothing changes (W3.2, W3.3): the
    /// window that receives it decides whether the session can still be shown. `activation` is
    /// forwarded unread (W3.4).
    pub fn reveal_session(
        &self,
        sender: ClientId,
        project: PathBuf,
        session: SessionId,
        activation: Option<String>,
    ) {
        let target = {
            let inner = self.lock();
            let holder = inner.attachments.get(&project).map(|att| att.client);
            inner.views.reveal_target(holder, sender)
        };
        self.send(
            target,
            DaemonMsg::RevealSession {
                project,
                session,
                activation,
            },
        );
    }

    /// Release every attachment `id` holds, without deregistering it (FR-025a, BUG-009, T121).
    ///
    /// `deregister` above is the ordinary release, and it runs when the connection's message loop
    /// exits. That is the right *place* only while nothing can park that loop: a handler blocked on
    /// a multi-minute git operation kept a departed client's project held for the rest of it, so the
    /// client's own reconnect was refused as busy by a connection that no longer existed — the
    /// takeover banner naming the reconnecting window's own build. T120 removes the parking; this
    /// makes the release independent of it, driven by the transport itself: the writer task calls it
    /// the moment a push to this client fails, which is the earliest observable proof the peer is
    /// gone. Idempotent, and safe to interleave with `deregister`.
    pub fn release_attachments(&self, id: ClientId) {
        let mut inner = self.lock();
        inner.attachments.retain(|_, att| att.client != id);
        // Its view goes with it: a stale report would keep a session "in view" until `deregister`.
        inner.views.remove(id);
    }

    /// Whether an attention event waits to be written (feature 039); the supervisor tick asks
    /// before it spends a `spawn_blocking` hop on [`Self::persist_attention`].
    ///
    /// Not while a failed write waits out its back-off (BUG-567).
    pub fn has_unsaved_attention(&self) -> bool {
        let inner = self.lock();
        inner.attention_unsaved && inner.attention_retry.due(Instant::now())
    }

    /// Wakes when a change is to be written at once by [`Self::persist_attention`] rather than with
    /// the supervisor's tick, which stays its retry (BUG-2995).
    pub fn write_wanted(&self) -> Arc<tokio::sync::Notify> {
        Arc::clone(&self.lock().write_wanted)
    }

    /// Write the attention events counted since the last write (feature 039, FR-008a).
    ///
    /// **Blocking**: it runs in the supervisor's `spawn_blocking` hop. The catalog is copied under
    /// the state lock and written after it is released, so no user of the lock waits for the disk
    /// (BUG-567).
    ///
    /// A failed write is due again after a back-off ([`Self::has_unsaved_attention`]), so a read
    /// is not lost at the next restart when no later event writes the catalog (BUG-567). It is
    /// warned about once until a write succeeds; a read-only data directory is not a session
    /// failure.
    pub fn persist_attention(&self) {
        let pending = {
            let mut inner = self.lock();
            if !std::mem::take(&mut inner.attention_unsaved) {
                return;
            }
            inner.catalog.pending_write()
        };
        let Some(pending) = pending else {
            return;
        };
        let result = pending.write();
        let mut inner = self.lock();
        match result {
            Ok(_) => {
                if inner.attention_retry.failing() {
                    tracing::info!("stored the attention events again");
                }
                inner.attention_retry = AttentionRetry::default();
            }
            Err(err) => {
                if inner.attention_retry.failing() {
                    tracing::debug!(%err, "could not store the attention events; will retry");
                } else {
                    tracing::warn!(
                        %err,
                        "could not store the attention events; they are still counted, and the \
                         write will be retried"
                    );
                }
                // Due again once the back-off has passed.
                inner.attention_unsaved = true;
                inner.attention_retry.failed(Instant::now());
            }
        }
    }

    /// The per-project gate serializing mutating worktree work (BUG-009, T120). Created on first
    /// use. Callers `lock()` it inside the spawned operation — never on the connection loop, which
    /// must stay free to answer this client's other frames (FR-026a).
    pub fn worktree_gate(&self, project: &Path) -> Arc<tokio::sync::Mutex<()>> {
        Arc::clone(
            self.lock()
                .worktree_gates
                .entry(project.to_path_buf())
                .or_default(),
        )
    }

    /// Send one message to a specific client (best-effort; a dead channel is ignored).
    pub fn send(&self, id: ClientId, msg: DaemonMsg) {
        // A refused mutation is a failure of this service, so it belongs in this service's log
        // (S13: "for each failure in S7, S8 and S11, confirm the cause is determinable from
        // logs"). It was determinable only from the UI: every `OperationError` was sent and none
        // was logged, so a user who had closed the dialog had nothing left to read (`010`
        // BUG-020).
        //
        // Here rather than at the call sites: there are twenty-five of them across `server.rs` and
        // this is the one door they all leave by, so a new refusal is logged without anyone having
        // to remember to. `detail` is included because it is usually the only part that names the
        // cause — git's own stderr for a worktree create — and it is never terminal content or
        // session input, which is the only thing FR-047 forbids.
        if let DaemonMsg::OperationError {
            req,
            kind,
            message,
            detail,
        } = &msg
        {
            tracing::warn!(
                req = %req,
                kind = ?kind,
                detail = detail.as_deref().unwrap_or("-"),
                "operation refused: {message}"
            );
        }
        if let Some(client) = self.lock().clients.get(&id) {
            let _ = client.tx.send(Frame::Control(msg));
        }
    }

    /// A clone of a client's outgoing frame sender, for a streaming task to push `Frame::Grid` into
    /// the same ordered channel the writer drains. `None` if the client has gone.
    pub fn frame_sender(&self, id: ClientId) -> Option<mpsc::UnboundedSender<Frame<DaemonMsg>>> {
        self.lock().clients.get(&id).map(|c| c.tx.clone())
    }

    /// Attach `id` to `project`. A second attach on a held project is refused with an actionable
    /// takeover offer unless `force`, in which case the prior holder is `Displaced` (FR-023/024).
    /// Returns the project's session summaries on success.
    pub fn attach(
        &self,
        id: ClientId,
        project: PathBuf,
        force: bool,
    ) -> Result<Vec<SessionSummary>, RefusalReason> {
        let mut inner = self.lock();

        if let Some(att) = inner.attachments.get(&project) {
            if att.client != id {
                if !force {
                    let holder = Self::identify(&inner, att.client);
                    return Err(RefusalReason::ProjectBusy {
                        project,
                        holder,
                        since_secs: att.since.elapsed().as_secs(),
                    });
                }
                // Forced takeover: notify the displaced holder, but do NOT terminate it (T4).
                let displaced = att.client;
                let by = Self::identify(&inner, id);
                if let Some(prev) = inner.clients.get(&displaced) {
                    let _ = prev.tx.send(Frame::Control(DaemonMsg::Displaced {
                        project: project.clone(),
                        by,
                    }));
                }
            }
        }

        inner.attachments.insert(
            project.clone(),
            Attachment {
                client: id,
                since: Instant::now(),
            },
        );
        let mut sessions = inner.catalog.sessions_for(&project);
        Self::overlay_live_summaries(&inner, &mut sessions);
        Ok(sessions)
    }

    /// Release `id`'s attachment on `project` (if it holds it).
    pub fn detach(&self, id: ClientId, project: &Path) {
        let mut inner = self.lock();
        if inner.attachments.get(project).map(|a| a.client) == Some(id) {
            inner.attachments.remove(project);
        }
        if let Some(client) = inner.clients.get_mut(&id) {
            client.viewed.remove(project);
        }
    }

    /// Record which session a client is viewing for a project (FR-016), and remember it durably
    /// so reopening the application lands there (feature 025, FR-001).
    ///
    /// Two records, deliberately different in lifetime. `client.viewed` is per connection and dies
    /// with it — it is what the daemon streams output to. The catalog's memory outlives every
    /// process, and is what a launch reads.
    ///
    /// **Only a `Some` is remembered.** A report of no session does not clear the memory: the
    /// pointer goes to nothing for reasons the user never took — closing a session, an internal
    /// cleanup — and erasing the memory on those would silently cost them the place they would
    /// have returned to. A memory naming a session that can no longer be shown is harmless,
    /// because restoring declines it (feature 025, FR-005a).
    ///
    /// A write failure is logged rather than propagated: losing the memory for one project is not
    /// a reason to fail the message that reports it, and the session the user is viewing is
    /// unaffected either way.
    pub fn set_viewed(&self, id: ClientId, project: PathBuf, session: Option<SessionId>) {
        let mut inner = self.lock();
        if let Some(client) = inner.clients.get_mut(&id) {
            client.viewed.insert(project.clone(), session);
        }
        if let Some(session) = session {
            if let Err(err) = inner.catalog.remember_foreground(&project, session) {
                tracing::warn!(
                    project = %project.display(),
                    %err,
                    "could not persist the last-used session for this project"
                );
            }
        }
    }

    /// Store a project's pane layout (feature 484, `SetPaneLayout`). Returns whether it was
    /// accepted: an unusable layout is logged and dropped, and the stored one stays.
    pub fn set_pane_layout(&self, project: &Path, layout: Option<&str>) -> bool {
        match self.lock().catalog.set_pane_layout(project, layout) {
            Ok(_) => true,
            Err(err) => {
                tracing::warn!(project = %project.display(), %err, "pane layout not stored");
                false
            }
        }
    }

    /// Apply one catalog settings change under the state lock, then push `SettingsChanged` to every
    /// client after the lock is released.
    fn change_settings<T>(
        &self,
        change: impl FnOnce(&mut Catalog) -> std::io::Result<T>,
    ) -> std::io::Result<()> {
        let settings = {
            let mut inner = self.lock();
            change(&mut inner.catalog)?;
            inner.catalog.settings_wire()
        };
        self.broadcast(DaemonMsg::SettingsChanged { settings });
        Ok(())
    }

    /// Set the scrollback limit and push `SettingsChanged` to every client (FR-012a, FR-011).
    pub fn set_scrollback(&self, lines: usize) -> std::io::Result<()> {
        self.change_settings(|catalog| catalog.set_scrollback(lines))
    }

    /// Set the default AI CLI and push `SettingsChanged` to every client (feature 026, FR-003).
    pub fn set_default_ai_cli(&self, which: AiCli) -> std::io::Result<()> {
        self.change_settings(|catalog| catalog.set_default_ai_cli(which))
    }

    /// Set the default prompt template and push `SettingsChanged` to every client (feature 1161).
    pub fn set_default_prompt_template(&self, text: String) -> std::io::Result<()> {
        self.change_settings(|catalog| catalog.set_default_prompt_template(text))
    }

    /// Turn the Pi activity component on or off and push `SettingsChanged` to every client
    /// (feature 029, FR-012e).
    pub fn set_pi_activity_component(&self, on: bool) -> std::io::Result<()> {
        self.change_settings(|catalog| catalog.set_pi_activity_component(on))
    }

    /// Turn terminal history saving on or off, push `SettingsChanged` to every client, and apply it
    /// to the store before this returns, so the reply that follows is sent after the files are
    /// gone (feature 041, FR-027, contracts/setting.md §3). **Blocking** while it deletes. Running
    /// terminals and carried histories are untouched (FR-033); turned on, every running terminal
    /// is saved at the next tick.
    pub fn set_save_terminal_history(&self, on: bool) -> std::io::Result<()> {
        // One change at a time, so two windows cannot leave the store and the setting disagreeing.
        let _one_at_a_time = self
            .setting_change
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (persisted, settings) = {
            let mut inner = self.lock();
            let persisted = inner.catalog.set_save_terminal_history(on);
            (persisted, inner.catalog.settings_wire())
        };
        // The value in memory has changed even when it could not be written, so it is applied to
        // the store either way: off must never keep writing terminal output to disk.
        if let Some(store) = self.history_store.get() {
            let failures = store.set_enabled(on);
            self.log_undeleted(&failures);
            if on {
                self.saver
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .mark_all_due();
                // Every queue is saved from now on, also those that have not changed since.
                let mut inner = self.lock();
                inner.queue_saved.clear();
                let sessions: Vec<_> = inner.structured_inputs.keys().copied().collect();
                for session in sessions {
                    Self::save_queue_locked(&mut inner, session);
                }
            }
        }
        self.broadcast(DaemonMsg::SettingsChanged { settings });
        persisted
    }

    /// One warning per file and reason that could not be deleted (FR-033).
    fn log_undeleted(&self, failures: &[micold_core::sessions::terminal_history::DeletionFailure]) {
        let mut saver = self
            .saver
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for failure in failures {
            let reason = failure.error.to_string();
            let session = failure.session.unwrap_or(SessionId(uuid::Uuid::nil()));
            if saver.deletion_failed(session, &reason) {
                tracing::warn!(session = %session.0, %reason, "saved terminal history was not deleted");
            }
        }
    }

    /// Turn the tool-server binding on or off for sessions started afterwards (feature 034, FR-004).
    /// Running sessions keep the binding they were started with. Pushes `SettingsChanged` to every
    /// client.
    pub fn set_tool_server_enabled(&self, on: bool) -> std::io::Result<()> {
        self.change_settings(|catalog| catalog.set_tool_server_enabled(on))
    }

    /// The cross-session option as it is now (feature 034, FR-016). The tool server reads it on
    /// every request, never from a copy taken when a session started.
    pub fn cross_session_access(&self) -> CrossSessionAccess {
        self.lock().catalog.cross_session_access()
    }

    /// Set the cross-session option (feature 034, FR-016). It applies to the next tool request,
    /// including from sessions already running. Pushes `SettingsChanged` to every client.
    pub fn set_cross_session_access(&self, access: CrossSessionAccess) -> std::io::Result<()> {
        self.change_settings(|catalog| catalog.set_cross_session_access(access))
    }

    /// Turn the worktree guard on or off for sessions launched afterwards (feature 1210, FR-008).
    /// A running session keeps the guard it was launched with (R7). Pushes `SettingsChanged` to
    /// every client.
    pub fn set_worktree_guard_enabled(&self, on: bool) -> std::io::Result<()> {
        self.change_settings(|catalog| catalog.set_worktree_guard_enabled(on))
    }

    /// Turn pull request status on or off (feature 040, FR-030). Pushes `SettingsChanged` to every
    /// client, so each open window starts or stops reading pull requests.
    pub fn set_pr_status_enabled(&self, on: bool) -> std::io::Result<()> {
        self.change_settings(|catalog| catalog.set_pr_status_enabled(on))
    }

    /// Turn the Jira integration on or off (feature 533, FR-002). Pushes `SettingsChanged` to
    /// every client, so every window follows the switch (FR-022).
    pub fn set_jira_enabled(&self, on: bool) -> std::io::Result<()> {
        let settings = {
            let mut inner = self.lock();
            inner.catalog.set_jira_enabled(on)?;
            inner.catalog.settings_wire()
        };
        self.broadcast(DaemonMsg::SettingsChanged { settings });
        Ok(())
    }

    /// Turn the GitHub issues integration on or off (feature 1102, FR-001). Pushes
    /// `SettingsChanged` to every client, so every window follows the switch (FR-008).
    pub fn set_github_issues_enabled(&self, on: bool) -> std::io::Result<()> {
        self.change_settings(|catalog| catalog.set_github_issues_enabled(on))
    }

    /// The issue tracker handed to this daemon for `project` with a work order, if any (#2341).
    pub fn held_trackers(&self) -> &crate::trackers::held_trackers::HeldTrackers {
        &self.held_trackers
    }

    /// Where `project`'s GitHub issues are read from: the held tracker's, else this daemon's own
    /// switch (#2341, FR-010, FR-013). See [`crate::trackers::held_trackers::HeldTrackers::github_issues`].
    pub fn github_issues_for(
        &self,
        project: &Path,
    ) -> Result<
        Option<micold_core::trackers::github::GithubRepo>,
        crate::trackers::held_trackers::IssuesOff,
    > {
        self.held_trackers
            .github_issues(project, self.github_issues_enabled())
    }

    /// Whether the GitHub issues integration is on (feature 1102).
    pub fn github_issues_enabled(&self) -> bool {
        self.lock().catalog.settings_wire().github_issues_enabled
    }

    /// Whether the Jira integration is on (feature 533, FR-001; #2061 M4c3).
    pub fn jira_enabled(&self) -> bool {
        self.lock().catalog.settings_wire().jira_enabled
    }

    /// `project`'s saved Jira connection, minus the token (#2061 M4c3).
    pub fn jira_connection(
        &self,
        project: &Path,
    ) -> Option<micold_core::trackers::jira::JiraConnection> {
        self.lock()
            .catalog
            .settings_wire()
            .jira_connections
            .remove(&micold_core::trackers::jira::connection_key(project))
    }

    /// Whether pull request status may be read from GitHub (feature 040, FR-030; #2061 M4c1).
    pub fn pr_status_enabled(&self) -> bool {
        self.lock().catalog.settings_wire().pr_status_enabled
    }

    /// Upsert or remove one project's Jira connection (feature 533, FR-006). Pushes
    /// `SettingsChanged` carrying the whole merged map to every client.
    pub fn set_jira_connection(
        &self,
        change: &micold_core::platform::settings::JiraConnectionChange,
    ) -> std::io::Result<()> {
        let settings = {
            let mut inner = self.lock();
            inner.catalog.set_jira_connection(change)?;
            inner.catalog.settings_wire()
        };
        self.broadcast(DaemonMsg::SettingsChanged { settings });
        Ok(())
    }

    /// Make `project`'s Jira settings the ones a work order carries (#2126 M8, FR-023): its
    /// connection and base URL become the order's, each written only when it differs, so an order
    /// that changes nothing writes nothing. Settings the daemon would not store refuse the order.
    pub fn apply_project_jira(
        &self,
        project: &Path,
        jira: &micold_core::workspaces::project_registry::ProjectJira,
    ) -> Result<(), String> {
        use micold_core::platform::settings::{
            JiraBaseUrlChange, JiraChange, JiraConnectionChange,
        };
        let (connection, base_url) = jira
            .check()
            .map_err(|reason| format!("work order refused: its Jira settings: {reason}"))?;
        let key = micold_core::trackers::jira::connection_key(project);
        let held = self.lock().catalog.settings_wire();
        let failed = |e: std::io::Error| format!("could not apply the Jira settings: {e}");
        if held.jira_connections.get(&key) != connection.as_ref() {
            let change = match connection {
                Some(connection) => JiraChange::Upsert(connection),
                None => JiraChange::Remove,
            };
            self.set_jira_connection(&JiraConnectionChange {
                project: key.clone(),
                change,
            })
            .map_err(failed)?;
        }
        if held.jira_base_urls.get(&key) != base_url.as_ref() {
            self.set_jira_base_url(&JiraBaseUrlChange {
                project: key,
                url: base_url,
            })
            .map_err(failed)?;
        }
        Ok(())
    }

    /// Set or clear one project's Jira base URL (feature 1122, D4). Pushes `SettingsChanged`
    /// carrying the whole merged map to every client, so every window follows it (FR-012).
    pub fn set_jira_base_url(
        &self,
        change: &micold_core::platform::settings::JiraBaseUrlChange,
    ) -> std::io::Result<()> {
        let settings = {
            let mut inner = self.lock();
            inner.catalog.set_jira_base_url(change)?;
            inner.catalog.settings_wire()
        };
        self.broadcast(DaemonMsg::SettingsChanged { settings });
        Ok(())
    }

    /// Set the Changes view's diff layout (feature 482, R12). Pushes `SettingsChanged` to every
    /// client, so every window shows the next diff in it.
    pub fn set_diff_layout(
        &self,
        layout: micold_core::platform::settings::DiffLayout,
    ) -> std::io::Result<()> {
        self.change_settings(|catalog| catalog.set_diff_layout(layout))
    }

    /// Turn desktop notifications on or off (feature 039, FR-026, W4.1). Pushes `SettingsChanged`
    /// to every client. It applies to the next claim, from any window, with nothing restarted
    /// (FR-027); unread state is not touched (FR-017).
    pub fn set_desktop_notifications(&self, on: bool) -> std::io::Result<()> {
        let settings = {
            let mut inner = self.lock();
            if on && !inner.catalog.desktop_notifications() {
                // What was granted is kept in memory only, so a service restarted while the
                // switch was off no longer knows which events were made while off. Turning it on
                // uses up every event made so far: none is notified after the fact (FR-027).
                // Done before the write, which sets the switch in memory even when it fails. An
                // event made while the switch was on and not claimed yet is used up with the rest.
                for (session, seq) in inner.catalog.attention_seqs() {
                    // Recorded as granted, so the kind is not consulted.
                    inner
                        .views
                        .note_event(session, seq, NotificationKind::TurnFinished, false);
                }
            }
            inner.catalog.set_desktop_notifications(on)?;
            inner.catalog.settings_wire()
        };
        self.broadcast(DaemonMsg::SettingsChanged { settings });
        Ok(())
    }

    /// Set every notification kind's switch (feature 613, T038, W5.4) and push `SettingsChanged`
    /// to every client. Applies to the next claim with nothing restarted (FR-013); unread state is
    /// not touched (SC-003). Nothing is used up here (C15): an event made while its kind was off
    /// was already noted as not to notify, and a pending event of a kind that was on stays
    /// claimable.
    pub fn set_notification_kinds(&self, kinds: NotificationKinds) -> std::io::Result<()> {
        self.change_settings(|catalog| catalog.set_notification_kinds(kinds))
    }

    /// Set the long-task threshold in seconds, clamped into 10–3600 (feature 613, T063, W5.6, FR-026), and
    /// push `SettingsChanged` to every client. The next turn end reads it (FR-013).
    pub fn set_long_task_threshold_secs(&self, secs: u64) -> std::io::Result<()> {
        self.change_settings(|catalog| catalog.set_long_task_threshold(secs))
    }

    /// Set any of the three environment-include settings and push `SettingsChanged` to every
    /// client (FR-012b, FR-011). Invalidates every cached per-directory resolution (T098/BUG-003):
    /// each cached directory's snapshot was resolved under the now-stale configuration — and so
    /// was every resolve still in progress, whose cell is removed too (FR-021, BUG-005).
    ///
    /// The cache is cleared in the same critical section that persists the settings, never after
    /// it: [`Self::env_include_vars_for`] reads the settings and takes its cell under one lock, so
    /// every resolve either reads the new settings or holds a cell this clear removed.
    pub fn set_env_include(
        &self,
        enabled: Option<bool>,
        script_path: Option<String>,
        timeout_secs: Option<u64>,
    ) -> std::io::Result<()> {
        let (settings, had_failure) = {
            let mut inner = self.lock();
            inner
                .catalog
                .set_env_include(enabled, script_path, timeout_secs)?;
            let had_failure = inner.env_include_cache.values().any(holds_failure);
            inner.env_include_cache.clear();
            (inner.catalog.settings_wire(), had_failure)
        };
        self.broadcast(DaemonMsg::SettingsChanged { settings });
        // The failures went with the cache (FR-022, BUG-454).
        if had_failure {
            self.broadcast_catalog();
        }
        Ok(())
    }

    /// Run `f` over the clone ledger and the catalog under one lock (#2081).
    pub fn with_clones<R>(
        &self,
        f: impl FnOnce(&mut crate::workspaces::project_clone::Clones, &mut Catalog) -> R,
    ) -> R {
        let mut inner = self.lock();
        let inner = &mut *inner;
        f(&mut inner.clones, &mut inner.catalog)
    }

    /// Load the clone ledger from `file` and recover it (#2081, FR-005, FR-013): run before the
    /// socket accepts.
    pub fn recover_clones(&self, file: Option<PathBuf>, root: Option<&Path>) {
        self.with_clones(|clones, catalog| {
            *clones = crate::workspaces::project_clone::Clones::load(file);
            let paths: std::collections::HashSet<PathBuf> = catalog
                .workspace()
                .projects
                .iter()
                .map(|p| p.path.clone())
                .collect();
            clones.recover(|p| paths.contains(p), root);
        });
    }

    /// A full catalog snapshot (worktrees overlaid from the discovery cache). The client-facing
    /// projection of durable state + git-discovered worktrees.
    pub fn catalog_snapshot(&self) -> CatalogSnapshot {
        Self::snapshot_locked(&self.lock())
    }

    /// The sessions that are in a turn now.
    pub fn sessions_in_turn(&self) -> BTreeSet<SessionId> {
        let guard = self.lock();
        let working = guard
            .sessions
            .iter()
            .filter(|(_, live)| live.activity.signal() == &ActivitySignal::Working);
        working.map(|(id, _)| *id).collect()
    }

    /// The roots of the projects, without the state areas of coordinators.
    pub fn repository_roots(&self) -> Vec<PathBuf> {
        let projects = self.catalog_snapshot().projects.into_iter();
        projects
            .filter(|p| p.area.is_none())
            .map(|p| p.path)
            .collect()
    }

    /// Whether this daemon runs in a pod.
    pub fn in_pod(&self) -> bool {
        self.ai_cli_secrets_base() == Some(micold_core::fleet::sandbox::SecretsBase::PodSignIn)
    }

    /// Apply a review edit to entry `worktree_dir` of `project` and push the entry's comments to
    /// every client (feature 482, W1–W3, W5). A project the catalog does not list, or a worktree
    /// it does not have, is `NotFound` and nothing is stored (W2). Every window is told: attach is
    /// exclusive per project, so a window keeps only its own project's pushes.
    pub fn review_edit(
        &self,
        project: &Path,
        worktree_dir: &str,
        op: micold_core::platform::protocol::messages::ReviewEditOp,
    ) -> Result<(), crate::review::comments::Refusal> {
        let mut inner = self.lock();
        Self::check_entry_locked(&inner, project, worktree_dir)?;
        let inner = &mut *inner;
        let msg = inner.reviews.apply_edit(
            &inner.catalog,
            project,
            worktree_dir,
            op,
            micold_core::platform::unix_time::unix_secs(),
        )?;
        if let Some(msg) = msg {
            Self::broadcast_locked(inner, vec![msg]);
        }
        Ok(())
    }

    /// Entry `worktree_dir` of `project`'s review comments, send flag and marks, for a client that
    /// has not attached (#2061 M5e). Unlisted project or worktree: `NotFound` (W2).
    pub fn review_read(
        &self,
        project: &Path,
        worktree_dir: &str,
    ) -> Result<
        micold_core::platform::protocol::messages::OperationResult,
        crate::review::comments::Refusal,
    > {
        let mut inner = self.lock();
        Self::check_entry_locked(&inner, project, worktree_dir)?;
        let inner = &mut *inner;
        Ok(inner.reviews.read(&inner.catalog, project, worktree_dir))
    }

    /// Report a comment of `project`'s entry `worktree_dir` for the `report_review_comment` tool
    /// (feature 946, contracts/agent-tool.md) and push the entry's comments to every client (W17).
    /// Returns the reported comment and its status before.
    #[allow(clippy::too_many_arguments)] // the report's own fields, as the tool gives them
    pub fn review_report(
        &self,
        project: &Path,
        worktree_dir: &str,
        reference: micold_core::review::comment::CommentRef,
        outcome: micold_core::review::comment::Outcome,
        reply: &str,
        by: micold_core::review::comment::Reporter,
    ) -> Result<
        (
            micold_core::review::comment::ReviewComment,
            micold_core::review::comment::Status,
        ),
        micold_core::platform::mcp::errors::OpError,
    > {
        let mut inner = self.lock();
        let inner = &mut *inner;
        let (comment, previous, msg) = inner.reviews.report(
            &inner.catalog,
            project,
            worktree_dir,
            reference,
            outcome,
            reply,
            by,
            micold_core::platform::unix_time::unix_secs(),
        )?;
        Self::broadcast_locked(inner, vec![msg]);
        Ok((comment, previous))
    }

    /// W2: a project the catalog does not list, or a worktree it does not have, is `NotFound`.
    fn check_entry_locked(
        inner: &Inner,
        project: &Path,
        worktree_dir: &str,
    ) -> Result<(), crate::review::comments::Refusal> {
        let snapshot = Self::snapshot_locked(inner);
        let known = snapshot
            .projects
            .iter()
            .find(|p| p.path == project)
            .is_some_and(|p| {
                worktree_dir.is_empty() || p.worktrees.iter().any(|w| w.dir_name == worktree_dir)
            });
        if known {
            Ok(())
        } else {
            Err(crate::review::comments::Refusal {
                kind: micold_core::platform::protocol::messages::ErrorKind::NotFound,
                message: "no such project or worktree".into(),
            })
        }
    }

    /// Send entry `worktree_dir`'s pending comments to its running session as one prompt (feature
    /// 482, W6–W9): open the send and push `sending`, pick the entry's running session with the
    /// latest `last_active` (W7, R5), type the prompt, then close the send — the comments become
    /// sent only once the prompt was typed (FR-017), and stay pending otherwise. With no running
    /// session in the entry, a new one is started for it (US3). The prompt is never logged (W12).
    pub async fn review_send(
        self: &Arc<Self>,
        project: &Path,
        worktree_dir: &str,
        outdated: &[micold_core::review::comment::CommentId],
        pr: Option<&micold_core::platform::protocol::messages::PrSend>,
    ) -> Result<
        micold_core::platform::protocol::messages::OperationResult,
        crate::review::comments::Refusal,
    > {
        use micold_core::platform::protocol::messages::{ErrorKind, OperationResult};
        use micold_core::review::prompt::EntryKind;
        let asked = tokio::time::Instant::now();
        let kind = if worktree_dir.is_empty() {
            EntryKind::Default
        } else {
            EntryKind::Worktree
        };
        // W20: a pull request's send is checked before anything else.
        let checked = pr
            .map(|pr| Self::checked_pr_send(pr, worktree_dir))
            .transpose()?;
        let scope = checked
            .as_ref()
            .map_or(micold_core::review::comment::Scope::WorkingTree, |pr| {
                micold_core::review::comment::Scope::PullRequest(pr.number)
            });
        let drafts = {
            let mut inner = self.lock();
            Self::check_entry_locked(&inner, project, worktree_dir)?;
            let inner = &mut *inner;
            inner
                .reviews
                .drafts(&inner.catalog, project, worktree_dir, scope)
        };
        let root = crate::platform::catalog::location_of(worktree_dir).cwd(project);
        let (mut judged, moves, context) = match checked {
            // W20: read the checked-out branch and each recorded commit, off the state lock. A
            // pull request's comments are never relocated against the working tree.
            Some(pr) => {
                let context = Self::pr_context(&root, pr, &drafts).await;
                (outdated.to_vec(), Vec::new(), Some(context))
            }
            // W16: find where each Draft's code is now, reading files off the state lock.
            None => {
                let located_drafts = drafts.clone();
                let relocated = tokio::task::spawn_blocking(move || {
                    crate::review::comments::relocate(&root, &located_drafts)
                })
                .await
                .unwrap_or_default();
                // The client's verdict stands for removed-side comments only.
                let mut judged = relocated.outdated;
                judged.extend(
                    drafts
                        .iter()
                        .filter(|c| {
                            c.side == micold_core::review::Side::Old && outdated.contains(&c.id)
                        })
                        .map(|c| c.id),
                );
                (judged, relocated.moves, None)
            }
        };
        judged.sort();
        judged.dedup();
        let (snapshot, candidates) = {
            let mut inner = self.lock();
            Self::check_entry_locked(&inner, project, worktree_dir)?;
            let inner = &mut *inner;
            if !moves.is_empty() {
                let moved = inner.reviews.apply_edit(
                    &inner.catalog,
                    project,
                    worktree_dir,
                    micold_core::platform::protocol::messages::ReviewEditOp::Reanchor { moves },
                    micold_core::platform::unix_time::unix_secs(),
                );
                match moved {
                    Ok(Some(msg)) => Self::broadcast_locked(inner, vec![msg]),
                    Ok(None) => {}
                    Err(refusal) => {
                        tracing::warn!(entry = worktree_dir, %refusal.message, "moved comments not written");
                    }
                }
            }
            let (snapshot, msg) = inner.reviews.begin_send(
                &inner.catalog,
                project,
                worktree_dir,
                kind,
                (scope, context.as_ref()),
                &judged,
            )?;
            Self::broadcast_locked(inner, vec![msg]);
            let candidates = Self::running_sessions_locked(inner, project, worktree_dir);
            (snapshot, candidates)
        };
        let count = snapshot.ids.len();
        let Some(target) = micold_core::review::target::pick_target(&candidates) else {
            return self
                .review_send_to_new_session(project, worktree_dir, &snapshot, asked)
                .await;
        };
        match crate::workspaces::ops::type_submission(self, target, &snapshot.prompt).await {
            Ok(()) => {
                self.close_review_send(project, worktree_dir, Some(&snapshot));
                tracing::info!(
                    project = %project.display(),
                    entry = worktree_dir,
                    comments = count,
                    session = %target.0,
                    outcome = "delivered",
                    "review sent"
                );
                Ok(OperationResult::ReviewSent {
                    session: target,
                    started: false,
                })
            }
            Err(why) => {
                self.close_review_send(project, worktree_dir, None);
                let kind = match why {
                    crate::workspaces::ops::Undelivered::WriteFailed(_) => ErrorKind::Internal,
                    _ => ErrorKind::Refused,
                };
                let message = why.message(target);
                tracing::warn!(
                    project = %project.display(),
                    entry = worktree_dir,
                    comments = count,
                    session = %target.0,
                    outcome = %message,
                    "review not delivered"
                );
                Err(crate::review::comments::Refusal { kind, message })
            }
        }
    }

    /// A pull request's send as the wire carries it, checked (W20): the rules of W18 for the
    /// number, head branch and `current_head` (stored lower-cased), and no pull request for the
    /// Default entry. The title stays as sent; `build_pr` flattens it.
    fn checked_pr_send(
        pr: &micold_core::platform::protocol::messages::PrSend,
        worktree_dir: &str,
    ) -> Result<micold_core::platform::protocol::messages::PrSend, crate::review::comments::Refusal>
    {
        use micold_core::platform::protocol::messages::ErrorKind;
        if worktree_dir.is_empty() {
            return Err(crate::review::comments::Refusal {
                kind: ErrorKind::InvalidInput,
                message: "the project root has no pull request to send comments of".into(),
            });
        }
        let anchor = micold_core::review::comment::PrAnchor::checked(
            pr.number,
            &pr.head_branch,
            &pr.current_head,
        )?;
        Ok(micold_core::platform::protocol::messages::PrSend {
            current_head: anchor.head_commit,
            ..pr.clone()
        })
    }

    /// What the batch says about pull request `pr` (W20, G1): the entry's checked-out branch and
    /// which recorded commits of `drafts` the worktree at `root` does not hold. A git failure
    /// counts as no branch and not available, never as a refusal.
    async fn pr_context(
        root: &Path,
        pr: micold_core::platform::protocol::messages::PrSend,
        drafts: &[micold_core::review::comment::ReviewComment],
    ) -> micold_core::review::prompt::PrContext {
        let recorded: std::collections::BTreeSet<String> = drafts
            .iter()
            .filter_map(|c| c.pr.as_ref().map(|anchor| anchor.head_commit.clone()))
            .collect();
        let root = root.to_path_buf();
        let (checked_out, unreadable) = tokio::task::spawn_blocking(move || {
            let git = micold_core::workspaces::git::GitCli::new();
            let unreadable: Vec<String> = recorded
                .into_iter()
                .filter(|commit| !git.has_commit(&root, commit))
                .collect();
            (git.checked_out_branch(&root), unreadable)
        })
        .await
        .unwrap_or_default();
        micold_core::review::prompt::PrContext {
            number: pr.number,
            title: pr.title,
            head_branch: pr.head_branch,
            state: pr.state,
            current_head: pr.current_head,
            checked_out,
            unreadable,
        }
    }

    /// The rest of [`Self::review_send`] when no session of the entry runs (feature 482 W7, W9,
    /// US3): start a new session of the default AI CLI in the entry, never resuming an ended one,
    /// and type the prompt as its first input once it is ready. The send stays open meanwhile, so
    /// a second send of the entry is `Busy` (FR-018). A session the send started stays, delivered
    /// to or not.
    async fn review_send_to_new_session(
        self: &Arc<Self>,
        project: &Path,
        worktree_dir: &str,
        snapshot: &micold_core::review::comment::SendSnapshot,
        asked: tokio::time::Instant,
    ) -> Result<
        micold_core::platform::protocol::messages::OperationResult,
        crate::review::comments::Refusal,
    > {
        use micold_core::platform::protocol::messages::{ErrorKind, OperationResult};
        let count = snapshot.ids.len();
        let location = crate::platform::catalog::location_of(worktree_dir);
        let cwd = location.cwd(project);
        // One session per location (feature 776, R10): an entry whose own session is not running
        // gets that session started again, never a second one. A free entry gets a new session of
        // the default CLI.
        let own = {
            let inner = self.lock();
            match inner.catalog.occupancy(project, &location) {
                micold_core::sessions::occupancy::Occupancy::Taken(existing) => inner
                    .catalog
                    .workspace()
                    .find_session(existing.id)
                    .map(|(_, s)| (s.id, s.provider)),
                micold_core::sessions::occupancy::Occupancy::Free => None,
            }
        };
        let cli = own.map_or_else(|| self.default_ai_cli(), |(_, provider)| provider);
        let refuse = |kind: ErrorKind, message: String| {
            self.close_review_send(project, worktree_dir, None);
            tracing::warn!(
                project = %project.display(),
                entry = worktree_dir,
                comments = count,
                outcome = %message,
                "review not delivered to a new session"
            );
            Err(crate::review::comments::Refusal { kind, message })
        };
        if let Some(why) = crate::workspaces::ops::cli_unavailable(self, &cwd, cli).await {
            return refuse(ErrorKind::Refused, why);
        }
        let first = crate::workspaces::ops::FirstPrompt {
            text: &snapshot.prompt,
            asked,
            require_bracketed: true,
        };
        let sent = match own {
            Some((session, provider)) => Ok(crate::workspaces::ops::start_with_prompt(
                self,
                session,
                &cwd,
                provider,
                micold_core::sessions::terminal::LaunchMode::Resume,
                micold_core::sessions::occupancy::Additional::No,
                Some(first),
            )
            .await),
            None => {
                let new = crate::workspaces::ops::NewSession {
                    project,
                    worktree_dir,
                    cwd: &cwd,
                    cli,
                    // #2225 D19: a review send is not one of FR-002's entry points; it
                    // keeps the terminal session the review flow types into.
                    structured: Some(false),
                    additional: micold_core::sessions::occupancy::Additional::No,
                    parameters: None,
                    standing: self.location_standing(project, worktree_dir),
                };
                crate::workspaces::ops::create_session_with_prompt(self, new, Some(first)).await
            }
        };
        match sent {
            // A session appeared at the location after the check above (FR-009): refused, not
            // an internal failure; the comments stay pending and a retry resumes it.
            Err(err @ crate::platform::catalog::CreateSessionError::Occupied(..)) => {
                refuse(ErrorKind::Refused, err.to_string())
            }
            Err(err) => refuse(
                ErrorKind::Internal,
                format!("a session could not be created: {err}"),
            ),
            Ok((session, Err(why))) => {
                let kind = match why {
                    crate::workspaces::ops::FirstPromptUndelivered::Typing(
                        crate::workspaces::ops::Undelivered::WriteFailed(_),
                    ) => ErrorKind::Internal,
                    _ => ErrorKind::Refused,
                };
                refuse(kind, why.message(session))
            }
            Ok((session, Ok(()))) => {
                self.close_review_send(project, worktree_dir, Some(snapshot));
                tracing::info!(
                    project = %project.display(),
                    entry = worktree_dir,
                    comments = count,
                    session = %session.0,
                    outcome = "delivered to a new session",
                    "review sent"
                );
                Ok(OperationResult::ReviewSent {
                    session,
                    started: true,
                })
            }
        }
    }

    /// Close entry `worktree_dir`'s open send, as delivered when `delivered` holds its snapshot
    /// and as undelivered otherwise, and push the entry to every client.
    fn close_review_send(
        &self,
        project: &Path,
        worktree_dir: &str,
        delivered: Option<&micold_core::review::comment::SendSnapshot>,
    ) {
        let mut inner = self.lock();
        let inner = &mut *inner;
        let msg = match delivered {
            Some(snapshot) => inner.reviews.finish_send(
                &inner.catalog,
                project,
                worktree_dir,
                snapshot,
                micold_core::platform::unix_time::unix_secs(),
            ),
            None => inner
                .reviews
                .abort_send(&inner.catalog, project, worktree_dir),
        };
        Self::broadcast_locked(inner, vec![msg]);
    }

    /// The running AI CLI sessions of entry `worktree_dir` (`""` = Default) of `project`, each
    /// with when the user was last active in it (feature 482, W7, R5): live with a living primary
    /// process, not starting, not archived.
    pub fn running_sessions_in(
        &self,
        project: &Path,
        worktree_dir: &str,
    ) -> Vec<(SessionId, micold_core::platform::clock::Uptime)> {
        Self::running_sessions_locked(&self.lock(), project, worktree_dir)
    }

    fn running_sessions_locked(
        inner: &Inner,
        project: &Path,
        worktree_dir: &str,
    ) -> Vec<(SessionId, micold_core::platform::clock::Uptime)> {
        let workspace = inner.catalog.workspace();
        inner
            .sessions
            .iter()
            .filter(|(id, live)| {
                !inner.starting.contains_key(id)
                    && live
                        .procs
                        .get(&SessionProcess::Primary)
                        .is_some_and(|p| p.is_alive())
                    && workspace.find_session(**id).is_some_and(|(path, session)| {
                        path == project
                            && session.mode == TerminalMode::AiCli
                            && !session.archived
                            && match &session.location {
                                SessionLocation::Default => worktree_dir.is_empty(),
                                SessionLocation::Worktree(dir) => dir == worktree_dir,
                            }
                    })
            })
            .map(|(id, live)| (*id, live.last_active))
            .collect()
    }

    /// The live AI CLI sessions of every project of this daemon, as `(workers, coordinators)`:
    /// the liveness of [`Self::running_sessions_in`] plus sessions still starting; a session stored without a role is a
    /// worker (spec 2449, the start gate). A running session whose worktree is gone counts for
    /// nothing (#2763).
    pub fn live_session_counts(&self) -> (u64, u64) {
        let inner = self.lock();
        let workspace = inner.catalog.workspace();
        let (mut workers, mut coordinators) = (0, 0);
        // A session still starting counts too, even before it has an entry in `sessions`.
        let mut ids: std::collections::BTreeSet<SessionId> =
            inner.starting.keys().copied().collect();
        ids.extend(inner.sessions.iter().filter_map(|(id, live)| {
            live.procs
                .get(&SessionProcess::Primary)
                .is_some_and(|p| p.is_alive())
                .then_some(*id)
        }));
        let mut counted = Vec::new();
        for id in &ids {
            let Some((project, session)) = workspace.find_session(*id) else {
                continue;
            };
            if session.mode != TerminalMode::AiCli || session.archived {
                continue;
            }
            // A start in flight counts whatever the disk says: it is refused on its own.
            let worktree = (matches!(session.location, SessionLocation::Worktree(_))
                && !inner.starting.contains_key(id))
            .then(|| session.location.cwd(project));
            counted.push((session.standing.map(|s| s.role()), worktree));
        }
        drop(inner);
        // The disk is asked off the lock.
        for (role, worktree) in counted {
            if worktree.is_some_and(|cwd| crate::sessions::worktree_procs::worktree_removed(&cwd)) {
                continue;
            }
            match role {
                Some(micold_core::workspaces::depth::Role::Coordinator) => coordinators += 1,
                _ => workers += 1,
            }
        }
        (workers, coordinators)
    }

    /// Where `session` runs and which AI CLI it is, from its record (feature 482).
    pub fn session_cwd_and_cli(&self, session: SessionId) -> Option<(PathBuf, AiCli)> {
        let inner = self.lock();
        let (project, record) = inner.catalog.workspace().find_session(session)?;
        Some((record.location.cwd(project), record.provider))
    }

    /// Forget the review comments of worktree `dir_name` of `project`, which has just been deleted,
    /// and push its empty `ReviewChanged` to every client (feature 482, W11, FR-020).
    pub fn forget_review_worktree(&self, project: &Path, dir_name: &str) {
        let mut inner = self.lock();
        let inner = &mut *inner;
        let msg = inner
            .reviews
            .forget_worktree(&inner.catalog, project, dir_name);
        Self::broadcast_locked(inner, vec![msg]);
    }

    /// The `ReviewChanged` pushes a client that has just attached to `project` is owed: one per
    /// entry with comments or marks (feature 482, review-wire; feature 1271, RM3).
    pub fn review_pushes_on_attach(&self, project: &Path) -> Vec<DaemonMsg> {
        let mut inner = self.lock();
        let inner = &mut *inner;
        inner.reviews.pushes_on_attach(&inner.catalog, project)
    }

    /// The `RunGroupsChanged` a client that has just attached to `project` is owed (feature 483).
    pub fn run_groups_on_attach(&self, project: &Path) -> DaemonMsg {
        let mut inner = self.lock();
        let inner = &mut *inner;
        inner.runs.changed(&mut inner.catalog, project)
    }

    /// Record a new run group of `project`, written before it is held (feature 483, W5). Pushes
    /// nothing: the caller answers first, then [`Self::broadcast_run_groups`].
    pub fn add_run_group(
        &self,
        project: &Path,
        group: micold_core::coordination::runs::RunGroup,
    ) -> Result<(), crate::review::comments::Refusal> {
        let mut inner = self.lock();
        let inner = &mut *inner;
        inner.runs.add(&mut inner.catalog, project, group)
    }

    /// A copy of run group `group` of `project` (feature 483).
    pub fn run_group(
        &self,
        project: &Path,
        group: micold_core::coordination::runs::GroupId,
    ) -> Option<micold_core::coordination::runs::RunGroup> {
        let mut inner = self.lock();
        let inner = &mut *inner;
        inner.runs.group(&mut inner.catalog, project, group)
    }

    /// Record run `number` as `group`'s winner once the base branch moved (feature 483, W3). Pushes
    /// nothing: the caller answers first, then [`Self::broadcast_run_groups`]. `false` when nothing
    /// changed.
    pub fn record_pick(
        &self,
        project: &Path,
        group: micold_core::coordination::runs::GroupId,
        number: u8,
    ) -> bool {
        let mut inner = self.lock();
        let inner = &mut *inner;
        inner
            .runs
            .pick(&mut inner.catalog, project, group, number)
            .is_some()
    }

    /// Dismiss run group `group` of `project`, leaving its worktrees, branches and sessions
    /// (feature 483, W4). Pushes nothing: the caller answers first, then
    /// [`Self::broadcast_run_groups`].
    pub fn dismiss_run_group(
        &self,
        project: &Path,
        group: micold_core::coordination::runs::GroupId,
    ) -> Result<(), crate::review::comments::Refusal> {
        let mut inner = self.lock();
        let inner = &mut *inner;
        inner.runs.dismiss(&mut inner.catalog, project, group)
    }

    /// Take the run of the deleted worktree `dir_name` out of its group, and push the project's
    /// run groups when one changed (feature 483, W5, FR-008).
    pub fn forget_run_worktree(&self, project: &Path, dir_name: &str) {
        let mut inner = self.lock();
        let inner = &mut *inner;
        if let Some(msg) = inner
            .runs
            .forget_worktree(&mut inner.catalog, project, dir_name)
        {
            Self::broadcast_locked(inner, vec![msg]);
        }
    }

    /// Push `project`'s run groups to every client (feature 483).
    pub fn broadcast_run_groups(&self, project: &Path) {
        let mut inner = self.lock();
        let inner = &mut *inner;
        let msg = inner.runs.changed(&mut inner.catalog, project);
        Self::broadcast_locked(inner, vec![msg]);
    }

    /// Move a run to `status` (and record its session) when the transition is allowed, and push
    /// the project's run groups (feature 483, W2). `false` when nothing changed: the group is no
    /// longer held, or the transition is not allowed.
    pub fn set_run_status(
        &self,
        project: &Path,
        group: micold_core::coordination::runs::GroupId,
        number: u8,
        status: micold_core::coordination::runs::RunStatus,
        session: Option<SessionId>,
    ) -> bool {
        let mut inner = self.lock();
        let inner = &mut *inner;
        match inner
            .runs
            .set_run(&mut inner.catalog, project, group, number, status, session)
        {
            Some(msg) => {
                Self::broadcast_locked(inner, vec![msg]);
                true
            }
            None => false,
        }
    }

    /// Run `f` on the setup runs under their lock, then send what it queued, still under it, so
    /// pushes leave in the order the changes were made (feature 1289). `f` does no I/O. The state
    /// lock is taken only when there is something to send.
    pub(crate) fn setup<R>(
        &self,
        f: impl FnOnce(
            &mut crate::workspaces::setup::SetupRuns,
            &mut crate::workspaces::setup::Outgoing,
        ) -> R,
    ) -> R {
        let mut runs = self.setup.lock().expect("setup mutex poisoned");
        let mut out = Vec::new();
        let result = f(&mut runs, &mut out);
        if out.is_empty() {
            return result;
        }
        let inner = self.lock();
        for (to, msg) in out {
            match to {
                crate::workspaces::setup::To::All => Self::broadcast_locked(&inner, vec![msg]),
                crate::workspaces::setup::To::One(id) => {
                    if let Some(client) = inner.clients.get(&id) {
                        let _ = client.tx.send(Frame::Control(msg));
                    }
                }
            }
        }
        result
    }

    /// Where setup's files are written; `None` when nothing persists (feature 1289, M4).
    pub(crate) fn setup_store(&self) -> Option<&crate::workspaces::setup::SetupStore> {
        self.setup_store.as_ref()
    }

    /// The daemon-wide setup turn (#1439, contract setup-turn S1): `Some` only on an app-owned
    /// sandbox (in its container, [`Self::set_in_sandbox`], with an `offered.json` of its own),
    /// where concurrent installs into the one home break. Host and remote daemons run setups
    /// concurrently (1289), even a host daemon that sees the container's offer through the mount.
    pub fn setup_turn(&self) -> Option<Arc<tokio::sync::Mutex<()>>> {
        if !self.in_sandbox.load(Ordering::Relaxed) {
            return None;
        }
        self.offered_clis().map(|_| Arc::clone(&self.setup_turn))
    }

    /// What a client attaching to `project` is sent about its setup runs (feature 1289, FR-018).
    pub fn setup_on_attach(&self, project: &Path) -> Vec<DaemonMsg> {
        self.setup(|runs, _| runs.on_attach(project))
    }

    /// Replace `project`'s setup command (`ProjectSetupSet`, contract C1); `None` clears it. Never
    /// starts a run.
    pub fn set_setup_command(
        &self,
        project: &Path,
        command: Option<micold_core::workspaces::setup::SetupCommand>,
    ) {
        self.setup(|runs, _| runs.set_command(project, command));
    }

    /// The folder setup runs in at `location`: the project's own for `Default`, the worktree's as
    /// the last refresh found it. `None` for a project or worktree this daemon does not know.
    pub(crate) fn setup_dir(
        &self,
        project: &Path,
        location: &micold_core::sessions::session::SessionLocation,
    ) -> Option<PathBuf> {
        let inner = self.lock();
        let (repo, _) = inner.catalog.project_repo(project)?;
        match location {
            micold_core::sessions::session::SessionLocation::Default => Some(repo),
            micold_core::sessions::session::SessionLocation::Worktree(dir) => inner
                .worktrees
                .get(project)?
                .iter()
                .find(|w| &w.dir_name == dir)
                .map(|w| w.path.clone()),
        }
    }

    /// Where `project`'s worktree `dir_name` is and its branch, as the last refresh found them
    /// (#2098); the project root's repository path with no branch for `None`. `None` for a
    /// project or worktree this daemon does not know.
    pub(crate) fn change_location(
        &self,
        project: &Path,
        dir_name: Option<&str>,
    ) -> Option<(PathBuf, Option<String>)> {
        let inner = self.lock();
        let (repo, _) = inner.catalog.project_repo(project)?;
        let Some(dir) = dir_name else {
            return Some((repo, None));
        };
        inner
            .worktrees
            .get(project)?
            .iter()
            .find(|w| w.dir_name == dir)
            .map(|w| (w.path.clone(), w.branch.clone()))
    }

    /// The environment a session spawned in `cwd` gets, and its `PATH`, for a setup run there
    /// (FR-011). May run the environment-include script: never call it under the state lock.
    pub(crate) fn setup_env_for(&self, cwd: &Path) -> (Vec<(String, String)>, std::ffi::OsString) {
        let vars = self.shell_env_for(cwd);
        let path = session_path(&vars);
        (vars, path)
    }

    /// Push a full `CatalogChanged` snapshot to every connected client (FR-011; idempotent).
    pub fn broadcast_catalog(&self) {
        let catalog = Self::snapshot_locked(&self.lock());
        self.broadcast(DaemonMsg::CatalogChanged { catalog });
    }

    /// Send every client the `SessionChanged` the archive paths queued for the children of an
    /// archived origin (feature 551, FR-012): each now reads `origin.status == removed`. Called in
    /// the step that archived, so no window infers the removal from an id leaving its list.
    fn broadcast_origin_events(&self) {
        let events = {
            let mut inner = self.lock();
            let mut events = inner.catalog.take_origin_events();
            // The catalog builds the summaries from persisted state; the live overlay keeps a
            // running child's activity, shells and input serial intact on the wire.
            for event in &mut events {
                if let DaemonMsg::SessionChanged { summary, .. } = event {
                    Self::overlay_live_summaries(&inner, std::slice::from_mut(summary));
                }
            }
            events
        };
        for event in events {
            self.broadcast(event);
        }
    }

    /// Send `msg` to every connected client (a mutation reaches all affected clients without further
    /// user action — FR-011).
    pub fn broadcast(&self, msg: DaemonMsg) {
        let inner = self.lock();
        for client in inner.clients.values() {
            let _ = client.tx.send(Frame::Control(msg.clone()));
        }
    }

    /// Wait for the user to confirm an agent's destructive request (feature 034, FR-014; feature
    /// 2349).
    ///
    /// With no window connected the answer is [`ConfirmOutcome::NoWindow`] at once and nothing is
    /// broadcast. Otherwise every window is shown the prompt and this waits for the first answer,
    /// the 60 s deadline, or the target or caller going away. At the deadline the prompt is
    /// retained, not withdrawn: it is announced again with the retained period's time left, stays
    /// answerable until then, and this answers [`ConfirmOutcome::Pending`] with its id (FR-001,
    /// FR-002). Dropping the future while it waits — the agent's HTTP connection closed —
    /// abandons the request and withdraws it.
    ///
    /// [`ConfirmOutcome::NoWindow`]: crate::platform::mcp::confirm::ConfirmOutcome::NoWindow
    /// [`ConfirmOutcome::Pending`]: crate::platform::mcp::confirm::ConfirmOutcome::Pending
    pub async fn confirm(
        self: &Arc<Self>,
        request: crate::platform::mcp::confirm::ConfirmRequest,
        key: crate::platform::mcp::confirm::CallKey,
        binding: crate::platform::mcp::confirm::Binding,
    ) -> crate::platform::mcp::confirm::ConfirmOutcome {
        use crate::platform::mcp::confirm::ConfirmOutcome;

        let opened = {
            let mut inner = self.lock();
            if inner.clients.is_empty() {
                return ConfirmOutcome::NoWindow;
            }
            let opened =
                inner
                    .confirmations
                    .open(request, key, binding, tokio::time::Instant::now());
            for client in inner.clients.values() {
                for withdrawn in &opened.withdrawn {
                    let _ = client.tx.send(Frame::Control(withdrawn.clone()));
                }
                let _ = client.tx.send(Frame::Control(opened.prompt.clone()));
            }
            opened
        };

        /// Withdraws the prompt if the waiter is dropped while the first call waits.
        struct Abandon<'a> {
            state: &'a DaemonState,
            id: u64,
        }
        impl Drop for Abandon<'_> {
            fn drop(&mut self) {
                let mut inner = self.state.lock();
                let withdrawn = inner.confirmations.abandon(self.id);
                DaemonState::broadcast_locked(&inner, withdrawn.into_iter().collect());
            }
        }
        let _abandon = Abandon {
            state: self,
            id: opened.id,
        };

        let mut answer = opened.answer;
        match tokio::time::timeout_at(opened.deadline, &mut answer).await {
            Ok(Ok(outcome)) => outcome,
            // The registry dropped the sender without an answer; it never does.
            Ok(Err(_)) => ConfirmOutcome::Abandoned,
            Err(_elapsed) => {
                let retained = {
                    let mut inner = self.lock();
                    let retained = inner
                        .confirmations
                        .retain(opened.id, tokio::time::Instant::now());
                    if let Some((prompt, _)) = &retained {
                        Self::broadcast_locked(&inner, vec![prompt.clone()]);
                    }
                    retained
                };
                match retained {
                    Some((_, until)) => {
                        self.expire_confirmation_at(opened.id, until);
                        ConfirmOutcome::Pending(opened.id)
                    }
                    // Something resolved it in the same instant the deadline passed; that wins.
                    None => answer
                        .try_recv()
                        .unwrap_or(ConfirmOutcome::Expired(opened.id)),
                }
            }
        }
    }

    /// End retained request `id` at `until` unless something ended it first, and withdraw it
    /// (FR-003). The task holds the state weakly: a daemon shutting down does not wait on it.
    fn expire_confirmation_at(self: &Arc<Self>, id: u64, until: tokio::time::Instant) {
        let state = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep_until(until).await;
            if let Some(state) = state.upgrade() {
                let mut inner = state.lock();
                let withdrawn = inner.confirmations.expire(id, tokio::time::Instant::now());
                Self::broadcast_locked(&inner, withdrawn.into_iter().collect());
            }
        });
    }

    /// Check follow-up id `id` of `caller`'s call `key` (FR-011, FR-012): the token to ask
    /// [`Self::follow_up`] with, or the call's failure.
    pub fn claim_confirmation(
        &self,
        id: u64,
        caller: SessionId,
        key: &crate::platform::mcp::confirm::CallKey,
    ) -> Result<crate::platform::mcp::confirm::FollowUp, micold_core::platform::mcp::errors::OpError>
    {
        self.lock().confirmations.claim(id, caller, key)
    }

    /// The answer a follow-up gets once its call's checks passed (FR-005 to FR-007): an allow at
    /// once, or a wait of up to 60 s (never past the retained period) for the user. `Ok` holds
    /// the target and binding the allow was given for, to re-check before it is used; the
    /// request is then used up.
    pub async fn follow_up(
        &self,
        follow_up: crate::platform::mcp::confirm::FollowUp,
    ) -> Result<
        (
            crate::platform::mcp::confirm::ConfirmTarget,
            crate::platform::mcp::confirm::Binding,
        ),
        micold_core::platform::mcp::errors::OpError,
    > {
        use crate::platform::mcp::confirm::{Follow, CONFIRM_TIMEOUT};

        let now = tokio::time::Instant::now();
        let follow = self.lock().confirmations.follow(follow_up, now);
        let (mut answer, until, target, binding) = match follow {
            Follow::Use { target, binding } => return Ok((target, binding)),
            Follow::Answer(outcome) => {
                return Err(outcome
                    .into_result()
                    .expect_err("a follow-up's answer here is never an allow"))
            }
            Follow::Wait {
                answer,
                until,
                target,
                binding,
            } => (answer, until, target, binding),
        };
        let outcome =
            match tokio::time::timeout_at(until.min(now + CONFIRM_TIMEOUT), &mut answer).await {
                Ok(Ok(outcome)) => outcome,
                Ok(Err(_)) | Err(_) => {
                    // Answers are sent under the lock: closing the receiver under it means no answer
                    // can arrive between this check and the detach, and one already sent wins.
                    let mut inner = self.lock();
                    answer.close();
                    match answer.try_recv() {
                        Ok(outcome) => outcome,
                        Err(_) => {
                            let (outcome, withdrawn) = inner
                                .confirmations
                                .detach(follow_up.id(), tokio::time::Instant::now());
                            Self::broadcast_locked(&inner, withdrawn.into_iter().collect());
                            outcome
                        }
                    }
                }
            };
        outcome.into_result().map(|()| (target, binding))
    }

    /// A follow-up whose re-run policy no longer asks performs the operation: its request ends
    /// as used, and its prompt is withdrawn.
    pub fn spend_confirmation(&self, follow_up: crate::platform::mcp::confirm::FollowUp) {
        let mut inner = self.lock();
        let withdrawn = inner.confirmations.spend(follow_up.id());
        Self::broadcast_locked(&inner, withdrawn.into_iter().collect());
    }

    /// Stop `session` as the sidebar's stop does (feature 034, FR-009; the protocol `SessionStop`):
    /// end every process it has, mark the record `Idle`, and tell every window. The record, its
    /// conversation and its tool-server credential are kept, so it can be started (resumed) again.
    /// A request the stopped session was waiting on for confirmation is withdrawn (FR-014), and so
    /// is each of its pending permission requests (#942 FR-011).
    ///
    /// The live entry is taken under the lock and its processes killed and dropped off it (module
    /// invariant), so the supervisor never sees the kill as a crash. Returns whether the session is
    /// known.
    ///
    /// Runs under the session's gate, which it waits for: **blocking**, up to `TEARDOWN_WAIT` for a
    /// process that holds its terminal open (041, R4). Async code takes the gate itself and calls
    /// [`Self::stop_session_gated`] on a blocking thread (`ops::stop_session`).
    pub fn stop_session(&self, session: SessionId) -> bool {
        let _gate = self.hold_gate(session);
        self.stop_session_gated(session)
    }

    /// [`Self::stop_session`] for a caller that holds the session's gate. The gate is held until
    /// every process has ended and the covered primary's history is carried, so the session's next
    /// start finds both done.
    pub fn stop_session_gated(&self, session: SessionId) -> bool {
        let (removed, covered, owner) = {
            let mut inner = self.lock();
            let removed = inner.sessions.remove(&session);
            let covered = Self::covered(&inner, session);
            let owner = inner.catalog.mark_session_stopped(session);
            (removed, covered, owner)
        };
        self.confirmations_caller_stopped(session);
        self.withdraw_session_prompts(
            session,
            micold_core::platform::protocol::messages::WithdrawReason::SessionStopped,
        );
        if owner.is_some() {
            tracing::info!(session = %session.0, reason = "stopped on request", "session stopped");
            self.broadcast_catalog();
        }
        self.end_processes(session, removed, covered);
        owner.is_some()
    }

    /// End the processes of a live entry taken out of the state, off the state lock and under the
    /// session's gate: every process is killed first, so no shell goes on running while the primary
    /// is waited for; then the primary of a `covered` session is torn down and its history carried
    /// (R4); then the entry is dropped, which joins each process's reader. Blocking.
    fn end_processes(&self, session: SessionId, live: Option<LiveSession>, covered: bool) {
        let Some(live) = live else { return };
        for proc in live.procs.values() {
            let _ = proc.kill();
        }
        // A structured process's events are whole once its readers are joined, and are saved then
        // (research R14).
        if let Some(Proc::Structured(child)) = live.procs.get(&SessionProcess::Primary) {
            child.teardown(TEARDOWN_WAIT);
            self.save_events_final(session);
        }
        if covered {
            if let Some(primary) = live.procs.get(&SessionProcess::Primary).and_then(Proc::pty) {
                self.carry_history(session, primary);
            }
        }
        drop(live);
        self.mask_session_files(session);
    }

    /// The tools `caller` is offered (#942 FR-001): the prompt tool too when it is a structured
    /// session.
    pub fn prompt_scope(
        &self,
        caller: SessionId,
    ) -> micold_core::platform::mcp::jsonrpc::ListScope {
        use micold_core::platform::mcp::jsonrpc::ListScope;
        let inner = self.lock();
        if Self::kind_of(&inner, caller) == Some(SessionKind::Structured) {
            ListScope::Structured
        } else {
            ListScope::Terminal
        }
    }

    /// Open a permission request of `session` (#942 R4) and show it to every client, under the
    /// lock that registers clients, unless one of the session's rules answers it.
    pub fn open_prompt(
        &self,
        session: SessionId,
        call: micold_core::sessions::structured::permission::PromptCall,
        kind: micold_core::sessions::structured::permission::RequestKind,
    ) -> crate::sessions::permission::Opened {
        let mut inner = self.lock();
        let opened = inner.prompts.open(session, call, kind);
        let mut begins_waiting = false;
        if let crate::sessions::permission::Opened::Pending {
            broadcast,
            first_of_session,
            ..
        } = &opened
        {
            Self::broadcast_locked(&inner, vec![(**broadcast).clone()]);
            begins_waiting = *first_of_session;
        }
        drop(inner);
        // The session waits for the user, as a terminal session whose CLI's `Notification` hook
        // came (FR-009, R8): one notification, however many requests or hooks follow.
        if begins_waiting {
            self.note_prompt_activity(session, HookKind::Notification);
        }
        opened
    }

    /// The ends of structured sessions' turns and processes, which their waiting prompt calls
    /// watch (FR-011).
    pub fn prompt_endings(&self) -> &crate::sessions::permission::Endings {
        &self.prompt_endings
    }

    /// Withdraw every pending permission request of `session` for `reason`, telling every client
    /// and answering each call still waiting deny (FR-011). It changes no activity: the turn's own
    /// end, or the process's, decides that (R8).
    pub fn withdraw_session_prompts(
        &self,
        session: SessionId,
        reason: micold_core::platform::protocol::messages::WithdrawReason,
    ) {
        let mut inner = self.lock();
        let withdrawn = inner.prompts.withdraw_session(session, reason);
        Self::broadcast_locked(&inner, withdrawn);
    }

    /// Apply `hook` to `session`'s activity as the hook receiver does, and push the catalog when
    /// it changed.
    fn note_prompt_activity(&self, session: SessionId, hook: HookKind) {
        if self.note_activity(session, ActivityEvent::Hook(hook)) {
            self.broadcast_catalog();
        }
    }

    /// Withdraw permission request `id` for `reason`, telling every client, if it is pending.
    pub fn withdraw_prompt(
        &self,
        id: micold_core::platform::protocol::messages::PromptId,
        reason: micold_core::platform::protocol::messages::WithdrawReason,
    ) {
        let mut inner = self.lock();
        if let Some(resolved) = inner.prompts.withdraw(id, reason) {
            Self::broadcast_locked(&inner, vec![resolved]);
        }
    }

    /// A client's decision on permission request `id` of `session`
    /// (`ClientMsg::PermissionDecision`): the first one reaches the CLI and every client is told it
    /// is resolved; any other is refused and changes nothing (FR-010, FR-012).
    pub fn decide_prompt(
        &self,
        session: SessionId,
        id: micold_core::platform::protocol::messages::PromptId,
        choice: &micold_core::platform::protocol::messages::PromptChoice,
    ) -> Result<
        crate::sessions::permission::Decided,
        micold_core::sessions::structured::permission::DecisionRefusal,
    > {
        use micold_core::sessions::structured::permission::DecisionRefusal;
        let mut inner = self.lock();
        if Self::kind_of(&inner, session) != Some(SessionKind::Structured) {
            return Err(DecisionRefusal::NotStructured);
        }
        let decided = inner.prompts.decide(session, id, choice)?;
        // An approved plan is announced by [`Self::finish_plan_approval`], with the mode it set,
        // once the CLI answered the mode change (up to 10 s): meanwhile another client still shows
        // it, and its decision is refused as no longer pending, as for any request decided first.
        if decided.plan.is_none() {
            Self::broadcast_locked(&inner, vec![decided.resolved.clone()]);
        }
        drop(inner);
        // The last request decided, the turn goes on (R8).
        if decided.last_of_session {
            self.note_prompt_activity(session, HookKind::PreToolUse);
        }
        Ok(decided)
    }

    /// The rest of a decision [`Self::decide_prompt`] returned for an approved plan (R7, FR-010):
    /// set the session's mode to the one the approval chose, then answer the CLI allow, then tell
    /// every client the plan is approved, in the mode the session now has. A mode change the CLI
    /// refuses still approves the plan; the error says the mode stayed as it was, and why. A
    /// decision of another kind was finished by `decide_prompt`.
    pub async fn finish_plan_approval(
        &self,
        session: SessionId,
        decided: crate::sessions::permission::Decided,
    ) -> Result<(), String> {
        use micold_core::platform::protocol::messages::Resolution;
        let crate::sessions::permission::Decided {
            mut resolved, plan, ..
        } = decided;
        let Some(plan) = plan else { return Ok(()) };
        let chosen = plan.mode;
        let set = self.set_permission_mode(session, chosen).await;
        plan.answer();
        let mode = self.permission_mode_of(session).unwrap_or(chosen);
        if let DaemonMsg::PermissionResolved {
            resolution: Resolution::PlanApproved { mode: shown },
            ..
        } = &mut resolved
        {
            *shown = mode;
        }
        Self::broadcast_locked(&self.lock(), vec![resolved]);
        set.map_err(|why| {
            format!(
                "The plan was approved, but the mode stayed {}: {why}",
                mode.label()
            )
        })
    }

    /// The model pick `ClientMsg::SetSessionModel` makes (#943 FR-014–FR-017, contracts/wire.md),
    /// up to the CLI's answer. Persisted and answered at once for a session not running and for a
    /// busy one, whose CLI is asked once its turn is over ([`StructuredSession::defer_model`]); a
    /// terminal session's is persisted and answered [`TERMINAL_MODEL_REFUSAL`]. A running idle
    /// session's CLI is asked here, before this returns, so picks sent one after another reach it in
    /// that order; [`Self::finish_model_pick`] waits for the answer.
    pub fn pick_model(&self, session: SessionId, model: ModelChoice) -> ModelPick {
        let (child, pick) = {
            let mut guard = self.lock();
            let inner = &mut *guard;
            let current = match inner.catalog.workspace().find_session(session) {
                None => {
                    return ModelPick::Answered(Err(
                        crate::platform::catalog::SetModeError::NoSession.to_string(),
                    ))
                }
                Some((_, s)) if s.kind == SessionKind::Terminal => {
                    drop(guard);
                    return ModelPick::Answered(
                        self.keep_model(session, &model)
                            .and(Err(TERMINAL_MODEL_REFUSAL.to_owned())),
                    );
                }
                Some((_, s)) => s.model.clone(),
            };
            let Some(child) = Self::structured_primary(inner, session)
                .filter(|child| child.is_running())
                .cloned()
            else {
                drop(guard);
                return ModelPick::Answered(self.keep_model(session, &model));
            };
            let busy = !child.turn().is_idle();
            let picks = inner.model_picks.entry(session).or_default();
            picks.latest += 1;
            if busy {
                let previous = picks.deferred.take().map_or(current, |d| d.previous);
                picks.deferred = Some(DeferredPick {
                    chosen: model.clone(),
                    previous,
                });
                picks.kept = picks.latest;
                child.defer_model(model.clone());
                // #1554 R4: the level the effort choice gives on the new model goes right after it.
                // While an idle effort pick is unanswered, its answer re-applies it instead.
                let asking = inner
                    .effort_picks
                    .get(&session)
                    .is_some_and(|picks| picks.asking.is_some());
                if let Some((_, s)) = inner.catalog.workspace().find_session(session) {
                    if !asking {
                        child.defer_effort_level(Self::effort_level(
                            inner, session, &model, &s.effort,
                        ));
                    }
                }
                drop(guard);
                return ModelPick::Answered(self.keep_model(session, &model));
            }
            (child, picks.latest)
        };
        match child.ask_model(&model) {
            Ok((request_id, answer)) => ModelPick::Asked(AskedModel {
                session,
                pick,
                model,
                child,
                request_id,
                answer,
            }),
            Err(failed) => ModelPick::Answered(Err(
                crate::sessions::structured::model_change_failed(&failed),
            )),
        }
    }

    /// Wait for the CLI's answer to an idle session's pick (FR-015, FR-016): accepted, the choice is
    /// kept and broadcast, unless a later pick was kept first; refused, the error is the CLI's
    /// reason and the choice stays as it was.
    pub async fn finish_model_pick(&self, asked: AskedModel) -> Result<(), String> {
        let AskedModel {
            session,
            pick,
            model,
            child,
            request_id,
            answer,
        } = asked;
        child.model_answer(&request_id, answer).await?;
        let latest = {
            let mut inner = self.lock();
            let picks = inner.model_picks.entry(session).or_default();
            let latest = pick > picks.kept;
            if latest {
                picks.kept = pick;
            }
            latest
        };
        if latest {
            self.keep_model(session, &model)?;
        }
        Ok(())
    }

    /// A session's CLI answered a model change (#943 R7): a deferred pick it refused is put back to
    /// the choice before it, unless another pick was made since (FR-016). Either way the effort
    /// level is re-applied for the model the CLI runs now (#1554 R4).
    pub fn follow_model_answer(&self, session: SessionId, answer: ModelAnswer) {
        let restore = {
            let mut inner = self.lock();
            let deferred = inner
                .model_picks
                .get_mut(&session)
                .and_then(|picks| picks.deferred.take());
            match (answer, deferred) {
                (ModelAnswer::Refused(model), Some(deferred))
                    if model == deferred.chosen.cli_value() =>
                {
                    Some(deferred)
                }
                _ => None,
            }
        };
        self.reapply_effort(session);
        if let Some(DeferredPick { chosen, previous }) = restore {
            let unchanged = self
                .launch_identity(session)
                .is_some_and(|(_, model, _)| model == chosen);
            if unchanged {
                if let Err(err) = self.keep_model(session, &previous) {
                    tracing::warn!(session = %session.0, %err, "the refused model choice was not put back");
                }
            }
        }
    }

    /// Begin the switch of `session` to kind `to` that `ClientMsg::SessionSwitchKind` asks for
    /// (#943 R8 steps 1–3, contracts/wire.md): refused for another CLI than Claude Code, a
    /// `command` that is not a terminal-only command of a switch to terminal, a switch the other
    /// way already running and, unless `confirmed`, work in progress; answered at once when the
    /// session already has kind `to` or a switch to `to` is running. Otherwise the new kind is
    /// saved and broadcast, the session is marked switching and its queue held, and the switch is
    /// [`KindSwitch::Begun`] for `ops::switch_kind`. In the caller's order of requests, so a
    /// message sent after it is queued on hold.
    pub fn begin_switch(
        &self,
        session: SessionId,
        to: SessionKind,
        command: Option<String>,
        confirmed: bool,
    ) -> KindSwitch {
        let begun = {
            let mut guard = self.lock();
            let inner = &mut *guard;
            match Self::switch_locked(inner, session, to, command, confirmed) {
                Ok(Some(begun)) => begun,
                Ok(None) => return KindSwitch::Answered(Ok(())),
                Err(refusal) => return KindSwitch::Answered(Err(refusal)),
            }
        };
        tracing::info!(session = %session.0, ?to, "session switching kind");
        self.broadcast_catalog();
        KindSwitch::Begun(begun)
    }

    /// [`Self::begin_switch`] under the state lock: `Ok(None)` when there is nothing to do.
    fn switch_locked(
        inner: &mut Inner,
        session: SessionId,
        to: SessionKind,
        command: Option<String>,
        confirmed: bool,
    ) -> Result<Option<BegunSwitch>, SwitchRefusal> {
        let (cwd, cli, kind) = inner
            .catalog
            .workspace()
            .find_session(session)
            .map(|(project, s)| (s.location.cwd(project), s.provider, s.kind))
            .ok_or(SwitchRefusal::NoSession)?;
        if SessionKind::Structured.check(cli).is_err() {
            return Err(SwitchRefusal::NotClaude(cli));
        }
        if let Some(command) = &command {
            Self::check_switch_command(inner, session, to, command)?;
        }
        match inner.switching.get(&session) {
            Some(&running) if running == to => return Ok(None),
            Some(_) => return Err(SwitchRefusal::SwitchInProgress),
            None => {}
        }
        if kind == to && command.is_some() {
            return Err(SwitchRefusal::BadCommand(
                "The session already is a terminal session: type the command there".into(),
            ));
        }
        if kind == to {
            return Ok(None);
        }
        if !confirmed {
            if let Some(why) = Self::work_in_progress(inner, session) {
                return Err(SwitchRefusal::NeedsConfirmation(why));
            }
        }
        inner
            .catalog
            .set_kind(session, to)
            .map_err(|e| SwitchRefusal::NotSaved(e.to_string()))?;
        inner.switching.insert(session, to);
        if let Some(input) = inner.structured_inputs.get_mut(&session) {
            input.on_switch();
        }
        Self::broadcast_input(inner, session);
        Ok(Some(BegunSwitch {
            session,
            to,
            command,
            cwd,
            cli,
        }))
    }

    /// A switch's `command` is typed into a terminal, and only a terminal-only one is (FR-022), by
    /// the command list `session`'s history holds.
    fn check_switch_command(
        inner: &Inner,
        session: SessionId,
        to: SessionKind,
        command: &str,
    ) -> Result<(), SwitchRefusal> {
        use micold_core::sessions::structured::commands::{classify_draft, DraftCommand};
        if to == SessionKind::Structured {
            return Err(SwitchRefusal::BadCommand(
                "Only a switch to the terminal takes a command".into(),
            ));
        }
        match classify_draft(command, &Self::command_list_of(inner, session)) {
            DraftCommand::TerminalOnly(_) => Ok(()),
            DraftCommand::Send
            | DraftCommand::Model(_)
            | DraftCommand::Effort(_)
            | DraftCommand::Shortcuts => Err(SwitchRefusal::BadCommand(
                "The command of a switch to the terminal must be one that needs the terminal"
                    .into(),
            )),
        }
    }

    /// What a switch of `session` would end (FR-021): a turn in progress, a pending permission
    /// request, or a terminal CLI that reports it is working; `None` when nothing.
    fn work_in_progress(inner: &Inner, session: SessionId) -> Option<&'static str> {
        if inner.prompts.has_pending(session) {
            return Some("A permission request is waiting; switching now withdraws it");
        }
        let live = inner.sessions.get(&session)?;
        match live.procs.get(&SessionProcess::Primary)? {
            Proc::Structured(child) if child.is_running() && !child.turn().is_idle() => {
                Some("A turn is in progress; switching now ends it")
            }
            Proc::Pty { .. } if live.activity.signal() == &ActivitySignal::Working => {
                Some("Claude Code is working; switching now ends its work")
            }
            _ => None,
        }
    }

    /// Note in `session`'s event history that it switched to `to` (#943 R8, FR-023), after its
    /// earlier process's last event: the pair of notes brackets the terminal period. A session
    /// with no event history, in this run or saved, gets none. **Blocking**: a saved history is
    /// read.
    pub fn note_kind_switched(&self, session: SessionId, to: SessionKind) {
        if let Some(stream) = self.event_stream_loading(session, false) {
            stream.push(micold_core::sessions::structured::StructuredEvent::KindSwitched { to });
        }
    }

    /// How a switch launches `session`'s CLI (FR-020): resuming its conversation when the CLI
    /// recorded one, or when where it records them is unknown; a new one otherwise. **Blocking**.
    pub fn switch_launch(&self, session: SessionId) -> LaunchMode {
        let found = self
            .lock()
            .catalog
            .workspace()
            .find_session(session)
            .map(|(project, s)| (s.provider, s.location.cwd(project), s.resume_handle()));
        let Some((cli, cwd, handle)) = found else {
            return LaunchMode::Resume;
        };
        let provider = cli.provider();
        match provider.config_dir() {
            Some(config) if !provider.has_recorded_conversation(&config, &cwd, handle) => {
                LaunchMode::Fresh
            }
            _ => LaunchMode::Resume,
        }
    }

    /// The switch of `session` is over (#943 R8 step 5): messages go out again as the queue allows,
    /// which a queue held by the switch does not until **Send queued**. The delivery that makes,
    /// for [`Self::deliver`].
    pub fn switch_ended(&self, session: SessionId) -> Option<Delivery> {
        let mut guard = self.lock();
        let inner = &mut *guard;
        inner.switching.remove(&session);
        let delivery = Self::pump_locked(inner, session);
        let activity = Self::follow_turn(inner, session, delivery.is_some(), false);
        Self::save_queue_locked(inner, session);
        Self::broadcast_input(inner, session);
        drop(guard);
        self.after_turn_activity(activity);
        delivery
    }

    /// A session's CLI answered an effort change deferred past a turn (#1554 FR-005): a refused one
    /// is put back to the choice before it, unless another pick was kept since. An idle pick
    /// made after it and not answered yet is not one: if the CLI takes it, its answer keeps it
    /// ([`Self::finish_effort_pick`]); if not, the CLI is still on the choice before both.
    /// The choice is put back under the lock that takes the deferred pick, so a re-apply never
    /// sees the pick answered and the refused level still held. A re-apply held back for this
    /// answer ([`Self::reapply_effort`]) is made then, unless the choice could not be put back.
    pub fn follow_effort_answer(&self, session: SessionId, answer: EffortAnswer) {
        let (restored, reapply) = {
            let mut guard = self.lock();
            let inner = &mut *guard;
            let Some(picks) = inner.effort_picks.get_mut(&session) else {
                return;
            };
            let kept = picks.kept;
            let previous = match (&answer, picks.deferred.take()) {
                (EffortAnswer::Refused(effort), Some(deferred)) if *effort == deferred.chosen => {
                    (deferred.pick == kept).then_some(deferred.previous)
                }
                (EffortAnswer::Accepted(effort), Some(deferred)) if *effort == deferred.chosen => {
                    None
                }
                (_, deferred) => {
                    picks.deferred = deferred;
                    return;
                }
            };
            let reapply = std::mem::take(&mut picks.reapply_held);
            let restored = previous.map_or(Ok(false), |previous| {
                inner
                    .catalog
                    .set_effort(session, &previous)
                    .map_err(|why| why.to_string())
            });
            (restored, reapply)
        };
        match restored {
            Ok(changed) => {
                if changed {
                    self.broadcast_catalog();
                }
                if reapply {
                    self.reapply_effort(session);
                }
            }
            Err(err) => {
                tracing::warn!(session = %session.0, %err, "the refused effort choice was not put back");
            }
        }
    }

    /// The CLIs' answers to deferred effort changes, for [`crate::platform::server::spawn_effort_answers`].
    pub fn effort_answers(&self) -> &crate::sessions::plan_usage::Feed<(SessionId, EffortAnswer)> {
        &self.effort_answers
    }

    /// The effort level `session`'s CLI is asked for with `model` for `choice` (#1554 R2, R4): none
    /// for `Default`, or where the models the CLI reported say `model` does not take the level.
    fn effort_level(
        inner: &Inner,
        session: SessionId,
        model: &ModelChoice,
        choice: &EffortChoice,
    ) -> Option<EffortLevel> {
        use micold_core::sessions::structured::effort::{effective_level, effort_support};
        let models = inner
            .event_streams
            .get(&session)
            .map(|stream| stream.reported_models())
            .unwrap_or_default();
        effective_level(choice, effort_support(&models, model)).cloned()
    }

    /// Ask `session`'s running CLI again for the level its effort choice gives on the model it runs
    /// now, when that is not the level last sent (#1554 R4): after a model change it accepted, or
    /// a deferred one it refused, or an idle effort pick's answer. At once when idle, else at the
    /// turn's end; never noted. Not while an idle effort pick is unanswered: its answer does it.
    /// Nor while a deferred pick is written to this process and its answer not handled (FR-005):
    /// the catalog may hold a level the CLI refused; that answer's handling does it.
    fn reapply_effort(&self, session: SessionId) {
        let (child, level) = {
            let mut guard = self.lock();
            let inner = &mut *guard;
            if inner
                .effort_picks
                .get(&session)
                .is_some_and(|picks| picks.asking.is_some())
            {
                return;
            }
            let Some(child) = Self::structured_primary(inner, session)
                .filter(|child| child.is_running())
                .cloned()
            else {
                return;
            };
            if let Some(picks) = inner.effort_picks.get_mut(&session) {
                let written = picks.deferred.as_ref().is_some_and(|deferred| {
                    deferred.process == child.serial() && child.effort_pick_written()
                });
                // A re-apply made now replaces one held back before.
                picks.reapply_held = written;
                if written {
                    return;
                }
            }
            let Some((_, s)) = inner.catalog.workspace().find_session(session) else {
                return;
            };
            let level = Self::effort_level(inner, session, &child.cli_model(), &s.effort);
            (child, level)
        };
        child.reapply_effort(level);
    }

    /// The CLIs' answers to model changes, for [`crate::platform::server::spawn_model_answers`].
    pub fn model_answers(&self) -> &crate::sessions::plan_usage::Feed<(SessionId, ModelAnswer)> {
        &self.model_answers
    }

    /// Persist `model` as `session`'s choice, broadcasting the catalog when it changed.
    pub(crate) fn keep_model(&self, session: SessionId, model: &ModelChoice) -> Result<(), String> {
        let changed = self
            .lock()
            .catalog
            .set_model(session, model)
            .map_err(|why| why.to_string())?;
        if changed {
            self.broadcast_catalog();
        }
        Ok(())
    }

    /// Store what a new structured session starts on, before its first launch (#2811): `Default`
    /// adds nothing. One that cannot be stored is logged and the session starts without it, and a
    /// terminal session takes none (FR-003a, FR-004a).
    pub fn keep_picks(&self, session: SessionId, model: &ModelChoice, effort: &EffortChoice) {
        let structured = self
            .lock()
            .catalog
            .workspace()
            .find_session(session)
            .is_some_and(|(_, s)| s.kind == SessionKind::Structured);
        if !structured {
            return;
        }
        if !model.is_default() {
            if let Err(why) = self.keep_model(session, model) {
                tracing::warn!(session = %session.0, %why, "could not store the model of a new session");
            }
        }
        if !effort.is_default() {
            if let Err(why) = self.keep_effort(session, effort) {
                tracing::warn!(session = %session.0, %why, "could not store the effort of a new session");
            }
        }
    }

    /// The models CLIs report, for [`crate::platform::server::spawn_model_reports`].
    pub fn model_reports(&self) -> &crate::sessions::plan_usage::Feed<(SessionId, String)> {
        &self.model_reports
    }

    /// `session`'s CLI reported that it runs `model` (#2811 FR-008): every window is told when that
    /// is another one than before.
    pub fn follow_reported_model(&self, session: SessionId, model: String) {
        let changed = {
            let mut inner = self.lock();
            inner.catalog.workspace().find_session(session).is_some()
                && inner.reported_models.insert(session, model.clone()) != Some(model)
        };
        if changed {
            self.broadcast_catalog();
        }
    }

    /// `session`'s permission mode, model and effort as the catalog holds them (#2226, FR-010).
    pub fn session_picks(
        &self,
        session: SessionId,
    ) -> Option<(PermissionMode, ModelChoice, EffortChoice)> {
        self.lock()
            .catalog
            .workspace()
            .find_session(session)
            .map(|(_, s)| (s.permission_mode, s.model.clone(), s.effort.clone()))
    }

    /// `session`'s resume handle, model choice and effort choice as the catalog holds them (#943
    /// FR-017, FR-020; #1554 FR-010).
    fn launch_identity(
        &self,
        session: SessionId,
    ) -> Option<(uuid::Uuid, ModelChoice, EffortChoice)> {
        self.lock()
            .catalog
            .workspace()
            .find_session(session)
            .map(|(_, s)| (s.resume_handle(), s.model.clone(), s.effort.clone()))
    }

    /// The effort level a launch of `session` with `model` names for `choice` (#1554 R3, FR-010,
    /// FR-010a, FR-011): none for `Default`; else the choice unless the latest models its CLI
    /// reported, in this run or in its saved history, say `model` does not take it. A launch
    /// never fails over it. **Blocking** when the history is not loaded: a saved one is read.
    fn launch_effort(
        &self,
        session: SessionId,
        model: &ModelChoice,
        choice: &EffortChoice,
    ) -> Option<EffortLevel> {
        use micold_core::sessions::structured::effort::{effective_level, effort_support};
        if choice.is_default() {
            return None;
        }
        let models = match self.event_stream(session) {
            Some(stream) => stream.reported_models(),
            None => match self
                .history_store
                .get()
                .map(|store| store.load_events(session))
            {
                Some(micold_core::sessions::terminal_history::EventsLoad::Events {
                    events,
                    ..
                }) => crate::sessions::structured::latest_reported_models(events.iter()).to_vec(),
                _ => Vec::new(),
            },
        };
        effective_level(choice, effort_support(&models, model)).cloned()
    }

    /// Store `effort` as `session`'s choice and broadcast the catalog when it changed; whether it
    /// did.
    pub(crate) fn keep_effort(
        &self,
        session: SessionId,
        effort: &EffortChoice,
    ) -> Result<bool, String> {
        let changed = self
            .lock()
            .catalog
            .set_effort(session, effort)
            .map_err(|why| why.to_string())?;
        if changed {
            self.broadcast_catalog();
        }
        Ok(changed)
    }

    /// The effort pick `ClientMsg::SetSessionEffort` makes (#1554 R5, FR-004–FR-006, FR-012,
    /// contracts/wire.md), up to the CLI's answer: refused for an unknown session and for another
    /// CLI than Claude Code; a terminal session's is stored and answered
    /// [`TERMINAL_EFFORT_REFUSAL`]; a session not running has it stored, its note to follow
    /// ([`EffortPick::Stored`]) when it changed, answered at once when it did not. A running idle
    /// session's CLI is asked here, with the effective level for the session's model, before this
    /// returns, so picks sent one after another reach it in that order;
    /// [`Self::finish_effort_pick`] waits for the answer. A busy session's is stored and answered at
    /// once, its CLI asked when the turn is over ([`StructuredSession::defer_effort`]), and put
    /// back if it refuses ([`Self::follow_effort_answer`]).
    pub fn pick_effort(&self, session: SessionId, effort: EffortChoice) -> EffortPick {
        use micold_core::platform::protocol::messages::ErrorKind;
        let refused = |kind, message: String| EffortPick::Answered(Err((kind, message)));
        let (child, pick, level) = {
            let mut guard = self.lock();
            let inner = &mut *guard;
            let (kind, model, current) = match inner.catalog.workspace().find_session(session) {
                None => {
                    return refused(
                        ErrorKind::NotFound,
                        crate::platform::catalog::SetModeError::NoSession.to_string(),
                    )
                }
                Some((_, s)) if s.provider != AiCli::ClaudeCode => {
                    return refused(ErrorKind::Refused, EFFORT_NOT_CLAUDE.to_owned())
                }
                Some((_, s)) => (s.kind, s.model.clone(), s.effort.clone()),
            };
            let child = Self::structured_primary(inner, session)
                .filter(|child| child.is_running())
                .cloned();
            // A pick stored here is the latest: an earlier idle pick answered late is not kept
            // over it (`finish_effort_pick`).
            if kind == SessionKind::Terminal || child.is_none() {
                let picks = inner.effort_picks.entry(session).or_default();
                picks.latest += 1;
                picks.kept = picks.latest;
            }
            let child = match (kind, child) {
                (SessionKind::Terminal, _) => {
                    drop(guard);
                    return match self.keep_effort(session, &effort) {
                        Ok(_) => refused(ErrorKind::Refused, TERMINAL_EFFORT_REFUSAL.to_owned()),
                        Err(why) => refused(ErrorKind::Refused, why),
                    };
                }
                (SessionKind::Structured, None) => {
                    drop(guard);
                    return match self.keep_effort(session, &effort) {
                        Ok(true) => EffortPick::Stored,
                        Ok(false) => EffortPick::Answered(Ok(())),
                        Err(why) => refused(ErrorKind::Refused, why),
                    };
                }
                (SessionKind::Structured, Some(child)) => child,
            };
            let level = Self::effort_level(inner, session, &model, &effort);
            let busy = !child.turn().is_idle();
            let picks = inner.effort_picks.entry(session).or_default();
            if busy {
                // FR-004: the turn in progress keeps its level; the pick is written at its end.
                // The CLI ends on the stored choice unless an idle pick is still unanswered.
                if effort == current && picks.asking.is_none() {
                    return EffortPick::Answered(Ok(()));
                }
                picks.latest += 1;
                picks.kept = picks.latest;
                // FR-005: a refusal puts back the choice the CLI was last asked for: the one before
                // a pick this one replaces unwritten, else the stored one.
                let replaced = child.defer_effort(&effort, level.as_ref());
                let previous = match picks.deferred.take() {
                    Some(unwritten) if replaced => unwritten.previous,
                    _ => current,
                };
                picks.deferred = Some(DeferredEffort {
                    chosen: effort.clone(),
                    previous,
                    pick: picks.latest,
                    process: child.serial(),
                });
                // Held for the pick this one replaces: this one is written with the choice now.
                picks.reapply_held = false;
                drop(guard);
                return match self.keep_effort(session, &effort) {
                    Ok(_) => EffortPick::Answered(Ok(())),
                    Err(why) => refused(ErrorKind::Refused, why),
                };
            }
            // An idle pick goes after a deferred one (`ask_effort` writes it first), and is the
            // choice the CLI ends on until its answer. The deferred one stays for its own answer:
            // refused, and this one too, the choice goes back to the one before both.
            picks.latest += 1;
            picks.asking = Some(picks.latest);
            (child, picks.latest, level)
        };
        match child.ask_effort(&effort, level.as_ref()) {
            Ok((request_id, answer)) => EffortPick::Asked(AskedEffort {
                session,
                pick,
                effort,
                child,
                request_id,
                answer,
            }),
            Err(failed) => {
                self.settle_effort_ask(session, pick);
                refused(
                    ErrorKind::Refused,
                    crate::sessions::structured::effort_change_failed(&failed),
                )
            }
        }
    }

    /// Wait for the CLI's answer to an idle session's effort pick (FR-004, FR-005): accepted, the
    /// choice is kept and broadcast, unless a later pick was kept first; refused or unanswered,
    /// the error is the reason and the choice stays as it was. The answer to the latest idle pick
    /// then re-applies the level for the model the CLI runs (R4), held back while it was awaited.
    pub async fn finish_effort_pick(&self, asked: AskedEffort) -> Result<(), EffortRefused> {
        let (session, pick) = (asked.session, asked.pick);
        let picked = self.keep_answered_effort(asked).await;
        self.settle_effort_ask(session, pick);
        picked
    }

    /// Idle effort pick number `pick` is answered, or was never sent: when it is the latest, the
    /// level held back for it is re-applied for the choice the catalog holds now (#1554 R4).
    fn settle_effort_ask(&self, session: SessionId, pick: u64) {
        let settled = self
            .lock()
            .effort_picks
            .get_mut(&session)
            .is_some_and(|picks| picks.asking.take_if(|asking| *asking == pick).is_some());
        if settled {
            self.reapply_effort(session);
        }
    }

    /// [`Self::finish_effort_pick`] up to keeping the choice.
    async fn keep_answered_effort(&self, asked: AskedEffort) -> Result<(), EffortRefused> {
        let AskedEffort {
            session,
            pick,
            effort,
            child,
            request_id,
            answer,
        } = asked;
        let refused = |message| {
            (
                micold_core::platform::protocol::messages::ErrorKind::Refused,
                message,
            )
        };
        child
            .effort_answer(&request_id, answer)
            .await
            .map_err(refused)?;
        let latest = {
            let mut inner = self.lock();
            let picks = inner.effort_picks.entry(session).or_default();
            let latest = pick > picks.kept;
            if latest {
                picks.kept = pick;
            }
            latest
        };
        if latest {
            self.keep_effort(session, &effort).map_err(refused)?;
        }
        Ok(())
    }

    /// Note in `session`'s event history the effort choice the catalog holds now (#1554 R5,
    /// FR-004): the marker of a pick made while it was not running, where the choice starts to
    /// apply. Read and written under the daemon lock, which every catalog change takes, so of picks
    /// noted out of order the history still ends with the choice held; nothing is written when the
    /// history's last effort note already names it. **Blocking**: a saved history is read.
    pub fn note_effort_changed(&self, session: SessionId) {
        let Some(stream) = self.event_stream_loading(session, true) else {
            return;
        };
        let inner = self.lock();
        if let Some((_, s)) = inner.catalog.workspace().find_session(session) {
            stream.push_effort_note(&s.effort);
        }
    }

    /// `session`'s permission mode as the catalog holds it.
    fn permission_mode_of(&self, session: SessionId) -> Option<PermissionMode> {
        self.lock()
            .catalog
            .workspace()
            .find_session(session)
            .map(|(_, s)| s.permission_mode)
    }

    /// Change structured session `session`'s permission mode (`ClientMsg::SetPermissionMode`,
    /// FR-017): a running session's CLI is asked first and the mode kept only on its `success`; a
    /// session not running is persisted at once and launched in it next (FR-015). Either way the
    /// catalog is broadcast when the mode changed. The error is the sentence the user is shown: a
    /// terminal session's [`ModeRefusal`], the CLI's refusal, or that it did not answer.
    pub async fn set_permission_mode(
        &self,
        session: SessionId,
        mode: PermissionMode,
    ) -> Result<(), String> {
        let running = {
            let inner = self.lock();
            match Self::kind_of(&inner, session) {
                None => return Err(crate::platform::catalog::SetModeError::NoSession.to_string()),
                Some(SessionKind::Terminal) => {
                    return Err(
                        micold_core::sessions::session::ModeRefusal::NotStructured.to_string()
                    )
                }
                Some(SessionKind::Structured) => {}
            }
            match inner
                .sessions
                .get(&session)
                .and_then(|live| live.procs.get(&SessionProcess::Primary))
            {
                Some(Proc::Structured(child)) if child.is_alive() && !child.output_ended() => {
                    Some(Arc::clone(child))
                }
                _ => None,
            }
        };
        if let Some(child) = running {
            mode_switch_begin(&mut self.lock().mode_switching, session);
            let answer = child.set_permission_mode(mode).await;
            mode_switch_end(&mut self.lock().mode_switching, session);
            answer.map_err(|why| why.to_string())?;
        }
        self.keep_permission_mode(session, mode)
            .map_err(|why| why.to_string())?;
        // The user picked a mode, so a launch fallback's notice has done its work (#2206 R5).
        self.set_auto_unavailable(session, false)
            .map_err(|why| why.to_string())
    }

    /// Record, and broadcast when it changed, whether `session`'s CLI fell back from Auto (#2206).
    fn set_auto_unavailable(
        &self,
        session: SessionId,
        value: bool,
    ) -> Result<(), crate::platform::catalog::SetModeError> {
        let changed = self.lock().catalog.set_auto_unavailable(session, value)?;
        if changed {
            self.broadcast_catalog();
        }
        Ok(())
    }

    /// The mode `session`'s CLI reported in its `init` or a `status` line (FR-016): kept, and
    /// broadcast, when it differs from the persisted one.
    ///
    /// Auto (#2206 R5): a report of `auto` clears the fallback flag; a `default` in the `init` of
    /// a launch whose stored mode is Auto, with no switch in flight, is the CLI's fallback, so the
    /// session is Default with `auto_unavailable` set (FR-009). A `default` from a `status` line
    /// is followed and sets no flag.
    pub fn follow_reported_mode(&self, session: SessionId, mode: PermissionMode, from_init: bool) {
        let fell_back = from_init && mode == PermissionMode::Default && {
            let inner = self.lock();
            !inner.mode_switching.contains_key(&session)
                && inner
                    .catalog
                    .workspace()
                    .find_session(session)
                    .is_some_and(|(_, s)| s.permission_mode == PermissionMode::Auto)
        };
        // Keep the mode before the flag: a reader that sees the fallback flag sees Default too.
        if let Err(err) = self.keep_permission_mode(session, mode) {
            tracing::warn!(session = %session.0, %err, "the mode the CLI reported was not kept");
        }
        if fell_back {
            tracing::warn!(
                session = %session.0,
                "the CLI started in default although Auto was requested; Auto is not available for this session"
            );
            if let Err(err) = self.set_auto_unavailable(session, true) {
                tracing::warn!(session = %session.0, %err, "the Auto fallback was not recorded");
            }
        } else if mode == PermissionMode::Auto {
            if let Err(err) = self.set_auto_unavailable(session, false) {
                tracing::warn!(session = %session.0, %err, "the Auto fallback was not cleared");
            }
        }
    }

    /// Persist `mode` as `session`'s, broadcasting the catalog when it changed.
    fn keep_permission_mode(
        &self,
        session: SessionId,
        mode: PermissionMode,
    ) -> Result<(), crate::platform::catalog::SetModeError> {
        let changed = self.lock().catalog.set_permission_mode(session, mode)?;
        if changed {
            self.broadcast_catalog();
        }
        Ok(())
    }

    /// The whole input of pending permission request `id` of `session` (R10).
    pub fn prompt_input(
        &self,
        session: SessionId,
        id: micold_core::platform::protocol::messages::PromptId,
    ) -> Result<String, micold_core::sessions::structured::permission::DecisionRefusal> {
        self.lock().prompts.input_text(session, id)
    }

    /// A window's answer to prompt `id` (`ClientMsg::ConfirmationAnswer`). The first answer
    /// decides; a later one, or one for an unknown id, is ignored (FR-014). A retained prompt's
    /// allow waits for the agent's follow-up (FR-008).
    pub fn answer_confirmation(&self, id: u64, allow: bool) {
        let mut inner = self.lock();
        let withdrawn = inner.confirmations.answer(id, allow);
        Self::broadcast_locked(&inner, withdrawn.into_iter().collect());
    }

    /// Resolve every pending prompt `session` is the caller or target of: it was deleted, or the
    /// caller was stopped (FR-014, edge case *Target changes while pending*).
    pub fn confirmations_session_gone(&self, session: SessionId) {
        let mut inner = self.lock();
        let withdrawn = inner.confirmations.session_gone(session);
        Self::broadcast_locked(&inner, withdrawn);
    }

    /// Resolve every pending prompt `session` is waiting on as the caller: it was stopped, so the
    /// agent that asked is gone (FR-014). A prompt about stopping or interrupting it stays: the
    /// answer then finds nothing to stop, or nothing running.
    pub fn confirmations_caller_stopped(&self, session: SessionId) {
        let mut inner = self.lock();
        let withdrawn = inner.confirmations.caller_stopped(session);
        Self::broadcast_locked(&inner, withdrawn);
    }

    /// Resolve every pending prompt whose target is `project`'s worktree `dir_name`: it was
    /// deleted while the prompt was pending.
    pub fn confirmations_worktree_gone(&self, project: &Path, dir_name: &str) {
        let mut inner = self.lock();
        let withdrawn = inner.confirmations.worktree_gone(project, dir_name);
        Self::broadcast_locked(&inner, withdrawn);
    }

    fn broadcast_locked(inner: &Inner, messages: Vec<DaemonMsg>) {
        for msg in messages {
            for client in inner.clients.values() {
                let _ = client.tx.send(Frame::Control(msg.clone()));
            }
        }
    }

    /// Create a new durable session in `project` at `worktree_dir` (empty = project root), returning
    /// the daemon-assigned id. Persists the catalog under the lock; the caller then `start_session`s
    /// it and broadcasts the updated catalog. Its kind and mode come from `structured`
    /// ([`crate::platform::catalog::Catalog::create_session`], #2225).
    pub fn create_session(
        &self,
        project: &Path,
        worktree_dir: &str,
        provider: AiCli,
        structured: Option<bool>,
        additional: micold_core::sessions::occupancy::Additional,
        standing: micold_core::workspaces::depth::Standing,
    ) -> Result<SessionId, crate::platform::catalog::CreateSessionError> {
        self.lock().catalog.create_session(
            project,
            worktree_dir,
            provider,
            structured,
            additional,
            standing,
        )
    }

    /// [`Self::create_session`] of a session of `kind`, refused before anything is written when
    /// `provider` cannot run it (feature 938, FR-003).
    pub fn create_session_of_kind(
        &self,
        project: &Path,
        worktree_dir: &str,
        provider: AiCli,
        kind: SessionKind,
        additional: micold_core::sessions::occupancy::Additional,
        standing: micold_core::workspaces::depth::Standing,
    ) -> Result<SessionId, crate::platform::catalog::CreateSessionError> {
        self.create_session_in_mode(
            project,
            worktree_dir,
            provider,
            kind,
            PermissionMode::Default,
            additional,
            standing,
        )
    }

    /// [`Self::create_session_of_kind`] in permission mode `mode` (#942, FR-013), refused before
    /// anything is written for a terminal session in another mode than Default (FR-018).
    #[allow(clippy::too_many_arguments)] // the session's own fields, and its stored standing (2414)
    pub fn create_session_in_mode(
        &self,
        project: &Path,
        worktree_dir: &str,
        provider: AiCli,
        kind: SessionKind,
        mode: PermissionMode,
        additional: micold_core::sessions::occupancy::Additional,
        standing: micold_core::workspaces::depth::Standing,
    ) -> Result<SessionId, crate::platform::catalog::CreateSessionError> {
        self.lock().catalog.create_session_in_mode(
            project,
            worktree_dir,
            provider,
            kind,
            mode,
            additional,
            standing,
        )
    }

    /// Whether the entry `worktree_dir` (empty = project root) of `project` has an un-archived
    /// session, and which (feature 776). A snapshot: the authority for creating is
    /// [`Self::create_session`], which checks again under the same lock.
    pub fn occupancy(
        &self,
        project: &Path,
        worktree_dir: &str,
    ) -> micold_core::sessions::occupancy::Occupancy {
        self.lock().catalog.occupancy(
            project,
            &crate::platform::catalog::location_of(worktree_dir),
        )
    }

    // --- US3: worktree management through the daemon (T053) ---

    /// Every known project's path (#1002: the daemon reports where each pushes).
    pub fn project_paths(&self) -> Vec<PathBuf> {
        self.catalog_snapshot()
            .projects
            .into_iter()
            .map(|p| p.path)
            .collect()
    }

    /// Add `hosts` to the SSH aliases of github.com a client reported (#1475); `true` when the set
    /// grew. Added to, never replaced: two windows may each have resolved only some of them.
    pub fn remember_ssh_github_aliases(&self, hosts: Vec<String>) -> bool {
        let mut known = self
            .ssh_github_aliases
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let before = known.len();
        // Bounded: a client cannot grow the daemon's memory without limit.
        for host in hosts {
            if known.len() >= MAX_SSH_GITHUB_ALIASES {
                break;
            }
            known.insert(host.to_ascii_lowercase());
        }
        let changed = known.len() != before;
        drop(known);
        if changed {
            // A project row's GitHub repository may now resolve (#2126).
            self.lock().catalog.forget_identities();
        }
        changed
    }

    /// The SSH aliases of github.com the clients reported (#1475).
    pub fn ssh_github_aliases(&self) -> std::collections::BTreeSet<String> {
        self.ssh_github_aliases
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// `remotes` with each SSH alias of github.com rewritten to its `ssh://git@github.com/…` form
    /// (#1475): the aliases the client reported first, then, for a host-process daemon only, this
    /// machine's own `ssh -G`. A container daemon has no `~/.ssh` and never asks its own `ssh`.
    /// Blocking.
    pub fn resolve_ssh_aliases(
        &self,
        remotes: Vec<micold_core::workspaces::git::GitRemote>,
    ) -> Vec<micold_core::workspaces::git::GitRemote> {
        resolve_ssh_aliases_known(&self.ssh_github_aliases(), remotes)
    }

    /// A known project's repo path + whether it is a git repository. `None` if unknown.
    pub fn project_repo(&self, project: &Path) -> Option<(PathBuf, bool)> {
        self.lock().catalog.project_repo(project)
    }

    /// Re-discover `project`'s worktrees from git + the filesystem and refresh the cache the catalog
    /// snapshot reads (T053). **Blocking** — it runs a `git` subprocess — so the caller must invoke it
    /// off the async runtime (`spawn_blocking`) and, critically, this never holds the state lock across
    /// the subprocess: it locks once to read the repo path, runs git *unlocked*, then locks again to
    /// store the result. A non-git or unknown project clears any stale cache entry.
    pub fn refresh_worktrees(&self, project: &Path) {
        let repo = self.lock().catalog.project_repo(project);
        match repo {
            Some((repo, true)) => {
                let included = self.included_worktrees(project);
                let discovered = worktree::discover(&GitCli::new(), &repo, &included);
                let mut inner = self.lock();
                // Feature 482 (Edge Case "removed worktree"): a worktree removed outside the app
                // takes its review comments with it, and spec 1857 retires its id. Both only when
                // discovery no longer lists it *and* its absence is proven: a stat that fails, or
                // a folder that is missing or cannot be listed (renamed, unreadable, on an absent
                // drive), proves nothing (review A M8 F1, F2; #2478, #2600). An unmounted
                // worktrees directory that leaves an empty mount point behind still reads as
                // deletion: that looks the same as every worktree having been removed.
                let root = micold_core::workspaces::worktree::worktrees_root(&repo);
                let absent = |p: &Path| {
                    matches!(p.try_exists(), Ok(false))
                        && p.parent().is_some_and(|d| std::fs::read_dir(d).is_ok())
                };
                let gone = |dir: &str| {
                    let mut outside = included
                        .iter()
                        .filter(|p| p.file_name().is_some_and(|n| n == dir))
                        .peekable();
                    // An included worktree lives elsewhere, so its own folder is the proof and
                    // the worktrees directory may not exist at all.
                    let own = root.join(dir);
                    !discovered.iter().any(|w| w.dir_name == dir)
                        && if outside.peek().is_some() {
                            matches!(own.try_exists(), Ok(false)) && outside.all(|p| absent(p))
                        } else {
                            absent(&own)
                        }
                };
                let inner = &mut *inner;
                if repo.is_dir() {
                    let pruned = inner.reviews.prune_worktrees(&inner.catalog, project, gone);
                    Self::broadcast_locked(inner, pruned);
                }
                // Spec 1857: a worktree is live while discovery lists it or it is not proven gone
                // (which also keeps a failed git query from retiring everyone). A delete through
                // the daemon forgets its own entries.
                if repo.is_dir() {
                    let mut live: BTreeSet<String> =
                        discovered.iter().map(|w| w.dir_name.clone()).collect();
                    live.extend(
                        inner
                            .catalog
                            .worktree_ids(project)
                            .into_keys()
                            .filter(|dir| !gone(dir)),
                    );
                    if let Err(e) = inner.catalog.reconcile_worktree_parents(project, &live) {
                        tracing::warn!(%e, "recording worktree ids failed");
                    }
                }
                inner.worktrees.insert(project.to_path_buf(), discovered);
            }
            _ => {
                self.lock().worktrees.remove(project);
            }
        }
    }

    /// A worktree of `project` was just created: give it a fresh id and record `parent`, if any
    /// (spec 1857, FR-001). A failed write is logged; the worktree exists either way.
    pub fn record_worktree_parent(
        &self,
        project: &Path,
        dir_name: &str,
        parent: Option<&micold_core::workspaces::worktree_parent::Placement>,
    ) {
        if let Err(e) = self.try_record_worktree_parent(project, dir_name, parent) {
            tracing::warn!(%e, "recording the worktree's parent failed");
        }
    }

    /// [`Self::record_worktree_parent`], with the failure returned for the caller to report. The
    /// link is stored at the depth the worktree has now; the inner refusal says that this is past
    /// the maximum, because an adoption moved the parent since the placement (spec 1857 FR-018).
    pub fn try_record_worktree_parent(
        &self,
        project: &Path,
        dir_name: &str,
        parent: Option<&micold_core::workspaces::worktree_parent::Placement>,
    ) -> std::io::Result<Result<(), micold_core::workspaces::depth::DepthRefusal>> {
        let max = self.max_depth();
        let depth = self
            .lock()
            .catalog
            .record_worktree_parent(project, dir_name, parent)?;
        if depth.0 <= max.get() {
            return Ok(Ok(()));
        }
        Ok(Err(micold_core::workspaces::depth::DepthRefusal {
            attempted: depth,
            max,
            target: micold_core::workspaces::depth::RefusalTarget::Created(dir_name.to_owned()),
        }))
    }

    /// Whether the worktree `dir_name` may be adopted under `choice` now, and the identities the
    /// user is asked about (spec 1857 FR-018).
    pub fn check_adoption(
        &self,
        project: &Path,
        dir_name: &str,
        choice: &micold_core::workspaces::worktree_parent::ParentChoice,
    ) -> Result<
        micold_core::workspaces::worktree_parent::AdoptionIds,
        micold_core::workspaces::worktree_parent::AdoptRefusal,
    > {
        let max = self.max_depth();
        self.lock()
            .catalog
            .check_adoption(project, dir_name, choice, max)
    }

    /// Record the adoption the user allowed for the identities `asked` (spec 1857 FR-018): the
    /// checks run again and the write is one step under the state's lock.
    pub fn adopt_worktree(
        &self,
        project: &Path,
        dir_name: &str,
        asked: micold_core::workspaces::worktree_parent::AdoptionIds,
        choice: &micold_core::workspaces::worktree_parent::ParentChoice,
    ) -> std::io::Result<Result<(), micold_core::workspaces::worktree_parent::AdoptRefusal>> {
        let max = self.max_depth();
        self.lock()
            .catalog
            .adopt_worktree(project, dir_name, asked, choice, max)
    }

    /// Where a new worktree of `project` under `choice` goes, at the depth the maximum in force
    /// admits (spec 2286, FR-004); a refusal when it would be deeper.
    pub fn place_worktree(
        &self,
        project: &Path,
        choice: Option<micold_core::workspaces::worktree_parent::ParentChoice>,
    ) -> Result<
        Option<micold_core::workspaces::worktree_parent::Placement>,
        micold_core::workspaces::depth::DepthRefusal,
    > {
        micold_core::workspaces::worktree_parent::place(
            choice,
            &self.worktree_parent_views(project),
            self.max_depth(),
        )
    }

    /// A worktree of `project` was deleted: its children become removed, its own entries go
    /// (spec 1857, FR-006).
    pub fn forget_worktree_parent(&self, project: &Path, dir_name: &str) {
        if let Err(e) = self
            .lock()
            .catalog
            .forget_worktree_parent(project, dir_name)
        {
            tracing::warn!(%e, "dropping the deleted worktree's parent entries failed");
        }
    }

    /// Each linked worktree of `project` and its parent (spec 1857), by directory name.
    pub fn worktree_parent_views(
        &self,
        project: &Path,
    ) -> BTreeMap<String, micold_core::workspaces::worktree_parent::ParentView> {
        self.lock().catalog.worktree_parent_views(project)
    }

    /// The stored role and depth of each of `project`'s worktrees, by directory name (spec 2414).
    pub fn worktree_standings(
        &self,
        project: &Path,
    ) -> BTreeMap<String, micold_core::workspaces::depth::Standing> {
        self.lock().catalog.worktree_standings(project)
    }

    /// The role and depth stored with each session of `project` that has them (spec 2414).
    pub fn session_standings(
        &self,
        project: &Path,
    ) -> BTreeMap<SessionId, micold_core::workspaces::depth::Standing> {
        let inner = self.lock();
        inner
            .catalog
            .workspace()
            .sessions
            .get(project)
            .map(|sessions| {
                sessions
                    .iter()
                    .filter_map(|s| Some((s.id, s.standing?)))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The standing a session created at `worktree_dir` (empty is the project root) is stored
    /// with: a worker at the depth of that location (spec 2414 FR-002).
    pub fn location_standing(
        &self,
        project: &Path,
        worktree_dir: &str,
    ) -> micold_core::workspaces::depth::Standing {
        self.lock().catalog.location_standing(project, worktree_dir)
    }

    /// The stable ids of `project`'s worktrees, by directory name (spec 1857, FR-014).
    pub fn worktree_ids(
        &self,
        project: &Path,
    ) -> BTreeMap<String, micold_core::workspaces::worktree::WorktreeId> {
        self.lock().catalog.worktree_ids(project)
    }

    /// The worktrees `project` shows from outside the app's own directory (016 BUG-002, FR-030).
    ///
    /// Read under the lock and returned by value, never held across the git subprocess that uses it
    /// — the same discipline [`Self::refresh_worktrees`] states for the repo path.
    pub fn included_worktrees(&self, project: &Path) -> Vec<PathBuf> {
        self.lock().catalog.included_worktrees(project)
    }

    /// Each of `project`'s sessions and the mode its pane is in (feature 034: the tools report a
    /// Regular-terminal session as such). The wire summary does not carry `mode`, so the tools read
    /// it here.
    pub fn session_modes(&self, project: &Path) -> BTreeMap<SessionId, TerminalMode> {
        let inner = self.lock();
        inner
            .catalog
            .workspace()
            .sessions
            .get(project)
            .map(|sessions| sessions.iter().map(|s| (s.id, s.mode)).collect())
            .unwrap_or_default()
    }

    /// Discover `project`'s worktrees unless the cache already holds them (feature 034). The tools
    /// answer from the same cache the sidebar's snapshot reads; this fills it when no client has
    /// attached to the project since the service started. **Blocking**, like
    /// [`Self::refresh_worktrees`].
    pub fn ensure_worktrees(&self, project: &Path) {
        if !self.lock().worktrees.contains_key(project) {
            self.refresh_worktrees(project);
        }
    }

    /// Start showing `path` among `project`'s worktrees, persisting it (016 BUG-002, FR-027).
    pub fn include_worktree(&self, project: &Path, path: &Path) -> io::Result<()> {
        self.lock().catalog.include_worktree(project, path)
    }

    /// What `project` offers to attach: the stored provider sessions the catalog lacks (feature
    /// 552, FR-009). **Blocking**: it re-reads git so the list is live. Read-only toward the
    /// repository and the provider stores.
    pub fn attach_discover(
        &self,
        project: &Path,
    ) -> micold_core::workspaces::attach::DiscoveryReport {
        self.refresh_worktrees(project);
        let (live, known) = {
            let inner = self.lock();
            (
                inner.worktrees.get(project).cloned().unwrap_or_default(),
                inner
                    .catalog
                    .known_session_ids(project)
                    .into_iter()
                    .collect::<BTreeSet<Uuid>>(),
            )
        };
        let resumable = self.discover_resumable_sessions(project, &live, &known, None);
        micold_core::workspaces::attach::DiscoveryReport {
            sessions: resumable.sessions,
            notes: resumable.notes,
        }
    }

    /// Read the provider stores for sessions the catalog does not hold (feature 582). Runs off the
    /// lock. A sandboxed daemon (the one that has an authentication token) cannot see the host's
    /// stores, so it skips them and says so rather than reporting an empty store.
    fn discover_resumable_sessions(
        &self,
        project: &Path,
        live: &[Worktree],
        known: &std::collections::BTreeSet<Uuid>,
        only: Option<&std::collections::BTreeSet<Uuid>>,
    ) -> micold_core::workspaces::attach::ResumableDiscovery {
        use micold_core::workspaces::attach::{
            DiscoverInput, DiscoveryNote, SkipReason, StoreView,
        };
        if self.auth_token.get().is_some() {
            return micold_core::workspaces::attach::ResumableDiscovery {
                sessions: Vec::new(),
                notes: vec![DiscoveryNote {
                    provider: None,
                    path: None,
                    reason: SkipReason::SandboxStoreNotReadable,
                }],
            };
        }
        let providers: Vec<_> = AiCli::ALL.iter().map(|c| c.provider()).collect();
        let stores: Vec<StoreView<'_>> = providers
            .iter()
            .map(|p| StoreView {
                provider: &**p,
                config_dir: p.config_dir(),
            })
            .collect();
        micold_core::workspaces::attach::discover_resumable(
            &stores,
            &DiscoverInput {
                root: project,
                worktrees: live,
                known_ids: known,
                page: 200,
                only,
            },
        )
    }

    /// Attach `targets` under `project` (feature 582). **Blocking**: a session target reads the
    /// provider stores.
    ///
    /// A session target is found again in a fresh discovery limited to its id, so a stale list
    /// cannot attach what is gone; it then joins the catalog as an idle entry that no provider
    /// process backs (FR-008).
    ///
    /// Into a location that has a session (feature 776) the item is refused with
    /// `LocationHasSession`, naming the occupant, unless it carries `replace` (the occupant's
    /// processes are stopped, the resumed session takes its place and its main role, FR-007) or
    /// `allow_additional_session` (it is added beside as a helper, FR-008c); both on one item is
    /// malformed and refused. A batch of several items catalogues only the most recent session per
    /// location (FR-012); a single item is the user's pick and is never capped.
    pub fn attach_apply(
        &self,
        project: &Path,
        targets: &[micold_core::workspaces::attach::AttachItem],
    ) -> io::Result<Vec<micold_core::workspaces::attach::AttachResult>> {
        use micold_core::sessions::occupancy::{ExistingSession, Occupancy};
        use micold_core::workspaces::attach::{
            cap_per_location, AttachItem, AttachOutcome, AttachResult, AttachTarget, RefuseReason,
            ResumableSession, ResumableStatus,
        };

        /// What the discovery step made of one item.
        enum Step {
            Settled(AttachOutcome, Option<ExistingSession>),
            Known,
            Candidate(ResumableSession),
        }
        use micold_core::sessions::occupancy::Additional;
        let location_of = |target: &AttachTarget| match target {
            AttachTarget::Default => SessionLocation::Default,
            AttachTarget::Worktree { dir_name } => SessionLocation::Worktree(dir_name.clone()),
        };

        let mut steps = Vec::with_capacity(targets.len());
        for item in targets {
            let AttachItem::Session {
                id,
                replace,
                allow_additional_session,
            } = item;
            if *replace && *allow_additional_session {
                steps.push(Step::Settled(
                    AttachOutcome::Refused(RefuseReason::Unavailable),
                    None,
                ));
                continue;
            }
            let only: BTreeSet<Uuid> = [*id].into();
            let (live, known) = {
                let inner = self.lock();
                (
                    inner.worktrees.get(project).cloned().unwrap_or_default(),
                    inner
                        .catalog
                        .known_session_ids(project)
                        .into_iter()
                        .collect::<BTreeSet<Uuid>>(),
                )
            };
            let found = self
                .discover_resumable_sessions(project, &live, &known, Some(&only))
                .sessions
                .into_iter()
                .find(|s| s.id == *id);
            steps.push(match found {
                // Already in the catalog: the catalog says whether it is running.
                None if known.contains(id) => Step::Known,
                None => Step::Settled(AttachOutcome::Refused(RefuseReason::Unavailable), None),
                Some(s) if matches!(s.status, ResumableStatus::Unresumable(_)) => {
                    Step::Settled(AttachOutcome::Refused(RefuseReason::Unavailable), None)
                }
                Some(s) => Step::Candidate(s),
            });
        }

        // A batch keeps the most recent candidate per location and none for an occupied one; the
        // others stay resumable (FR-012). An item that asked for replace or keep both is explicit.
        if targets.len() > 1 {
            let plain = |i: usize| {
                matches!(
                    &targets[i],
                    AttachItem::Session {
                        replace: false,
                        allow_additional_session: false,
                        ..
                    }
                )
            };
            let candidates: Vec<(usize, AttachTarget, std::time::SystemTime)> = steps
                .iter()
                .enumerate()
                .filter_map(|(i, step)| match step {
                    Step::Candidate(s) if plain(i) => Some((i, s.target.clone(), s.last_activity)),
                    _ => None,
                })
                .collect();
            let occupied: BTreeSet<AttachTarget> = {
                let inner = self.lock();
                candidates
                    .iter()
                    .filter(|(_, t, _)| {
                        matches!(
                            inner.catalog.occupancy(project, &location_of(t)),
                            Occupancy::Taken(_)
                        )
                    })
                    .map(|(_, t, _)| t.clone())
                    .collect()
            };
            let kept: BTreeSet<usize> =
                cap_per_location(candidates.clone(), &occupied, |(_, t, at)| (t.clone(), *at))
                    .into_iter()
                    .map(|(i, _, _)| i)
                    .collect();
            for (i, target, _) in &candidates {
                if kept.contains(i) {
                    continue;
                }
                let existing = match self.lock().catalog.occupancy(project, &location_of(target)) {
                    Occupancy::Taken(existing) => Some(existing),
                    // Another candidate of this batch took the location.
                    Occupancy::Free => candidates
                        .iter()
                        .find(|(k, t, _)| kept.contains(k) && t == target)
                        .and_then(|(k, _, _)| match &steps[*k] {
                            Step::Candidate(s) => Some(ExistingSession {
                                id: SessionId::from_uuid(s.id),
                                name: s.title.clone().unwrap_or_default(),
                            }),
                            _ => None,
                        }),
                };
                steps[*i] = Step::Settled(
                    AttachOutcome::Refused(RefuseReason::LocationHasSession),
                    existing,
                );
            }
        }

        let mut results = Vec::with_capacity(targets.len());
        for (item, step) in targets.iter().zip(steps) {
            let AttachItem::Session {
                id,
                replace,
                allow_additional_session,
            } = item;
            let (outcome, existing) = match step {
                Step::Settled(outcome, existing) => (outcome, existing),
                Step::Known => (
                    self.lock()
                        .catalog
                        .attach_session(project, self.restored_stub(*id))
                        .unwrap_or(AttachOutcome::Refused(RefuseReason::IoFailed)),
                    None,
                ),
                Step::Candidate(s) => {
                    let label = s
                        .title
                        .clone()
                        .map_or(SessionLabel::Pending, SessionLabel::Derived);
                    let session = Session::restored(
                        SessionId::from_uuid(*id),
                        location_of(&s.target),
                        label,
                        TerminalMode::AiCli,
                        s.provider,
                    );
                    self.resume_into(
                        project,
                        session,
                        *replace,
                        Additional::from(*allow_additional_session),
                    )
                }
            };
            results.push(AttachResult {
                item: item.clone(),
                outcome,
                existing,
            });
        }
        Ok(results)
    }

    /// Put one resumed `session` into the catalog (feature 776): refused when its location has a
    /// session, replacing it when `replace`, beside it when `additional`.
    fn resume_into(
        &self,
        project: &Path,
        session: Session,
        replace: bool,
        additional: micold_core::sessions::occupancy::Additional,
    ) -> (
        micold_core::workspaces::attach::AttachOutcome,
        Option<micold_core::sessions::occupancy::ExistingSession>,
    ) {
        use micold_core::sessions::occupancy::Occupancy;
        use micold_core::workspaces::attach::{AttachOutcome, RefuseReason};
        let io_failed = || AttachOutcome::Refused(RefuseReason::IoFailed);
        let leaving =
            self.leaving(|at, s| replace && at == project && s.location == session.location);
        let mut inner = self.lock();
        let old = match (replace, inner.catalog.occupancy(project, &session.location)) {
            (true, Occupancy::Taken(old)) => old,
            _ => {
                return inner
                    .catalog
                    .attach_session_as(project, session, additional)
                    .unwrap_or((io_failed(), None));
            }
        };
        // The record is archived once the new one is durable (research R7), and the old session's
        // processes stop only then: a failed replace leaves the running session untouched. The
        // new session starts no process here, so no two of them ever run (FR-008a).
        let worktree = inner.catalog.session_worktree_dir(old.id);
        let outcome = inner
            .catalog
            .replace_session(project, old.id, session)
            .unwrap_or_else(|_| io_failed());
        let ptys = if outcome == AttachOutcome::Attached {
            Self::remove_live_by_ids(&mut inner, vec![old.id])
        } else {
            Vec::new()
        };
        drop(inner);
        self.end_leaving(leaving, ptys);
        if outcome == AttachOutcome::Attached {
            self.revoke_tool_credentials(&[old.id]);
            self.remove_pasted_images(old.id, worktree.as_deref());
        }
        (outcome, None)
    }

    /// A placeholder entry for [`Catalog::attach_session`] when the id is already in the catalog:
    /// the catalog looks it up by id and never stores this.
    fn restored_stub(&self, id: Uuid) -> Session {
        Session::restored(
            SessionId::from_uuid(id),
            SessionLocation::Default,
            SessionLabel::Pending,
            TerminalMode::AiCli,
            AiCli::ClaudeCode,
        )
    }

    /// Stop showing `path` (016 BUG-002, FR-030).
    pub fn exclude_worktree(&self, project: &Path, path: &Path) -> io::Result<()> {
        self.lock().catalog.exclude_worktree(project, path)
    }

    /// `project`'s worktree at `path`, as the catalog snapshot now presents it (016 BUG-002).
    ///
    /// Read after a refresh, so it answers from live discovery rather than from what the caller
    /// hoped: a path that was included but is no longer there simply is not here.
    pub fn worktree_snapshot_at(
        &self,
        project: &Path,
        path: &Path,
    ) -> Option<micold_core::platform::protocol::messages::WorktreeSnapshot> {
        self.catalog_snapshot()
            .projects
            .into_iter()
            .find(|p| p.path == project)?
            .worktrees
            .into_iter()
            .find(|w| w.path == path)
    }

    /// Discover sessions started outside this application, for every location of `project` and
    /// every registered AI CLI (feature 026, FR-014/FR-015 — research R15).
    ///
    /// **Blocking**: it reads each provider's own conversation store, so the caller runs it off the
    /// async runtime — in the same `spawn_blocking` hop that already refreshed the worktrees, whose
    /// cache this reads for the location list.
    ///
    /// # Why it lives here
    ///
    /// The daemon is `projects.json`'s single writer, it already enumerates the project's
    /// worktrees, and a catalog snapshot is about to be sent. So the pass is a fourth step in the
    /// attach sequence rather than a new RPC, a protocol change or a client round trip (R15).
    ///
    /// # The cost rule, and how it is held
    ///
    /// FR-014's work is **per location** — one index read or one directory listing each — never per
    /// conversation, so a worktree holding hundreds of recorded conversations costs what one
    /// holding three costs. That is held by **ordering**: the catalog's own ids are subtracted
    /// *before* any `is_archived` check, so the per-id filesystem probe only ever runs over ids the
    /// application has genuinely never seen. Reverse those two steps and a project with a long
    /// history stats every conversation on every open.
    ///
    /// Each provider's `config_dir()` is resolved independently: one returning `None` must not
    /// suppress the other's contribution.
    ///
    /// Returns how many sessions were adopted (`0` ⇒ no write happened).
    pub fn discover_external_sessions(&self, project: &Path) -> usize {
        // The session records come first (#2309, FR-008): a recorded session keeps its settings,
        // and its conversation is then known, so it is not adopted a second time below.
        let restored = self.restore_session_records(project);
        // Locations, and the ids we already know — both read under the lock, once.
        let (locations, known, occupied) = {
            let inner = self.lock();
            let mut locations = vec![SessionLocation::Default];
            if let Some(worktrees) = inner.worktrees.get(project) {
                locations.extend(
                    worktrees
                        .iter()
                        .filter(|wt| wt.can_start_session())
                        .map(|wt| SessionLocation::Worktree(wt.dir_name.clone())),
                );
            }
            let occupied = inner.catalog.occupied_slots(project);
            (
                locations,
                inner.catalog.known_session_ids(project),
                occupied,
            )
        };

        // Off the lock: everything below touches the providers' stores.
        let mut found = Vec::new();
        let mut seen = known;
        for which in AiCli::ALL {
            let provider = which.provider();
            let Some(config_dir) = provider.config_dir() else {
                continue;
            };
            for location in &locations {
                let cwd = location.cwd(project);
                for id in provider.recorded_session_ids(&config_dir, &cwd) {
                    // Subtract first — see the cost rule above.
                    if !seen.insert(id) {
                        continue;
                    }
                    if provider.is_archived(&config_dir, &cwd, id) {
                        continue;
                    }
                    // A `/clear` successor of a live session is not a second session (BUG-904,
                    // FR-017). Archive it durably so later passes skip it at the check above.
                    if occupied.contains(&(which, location.clone()))
                        && provider.starts_as_continuation(&config_dir, &cwd, id)
                    {
                        let _ = provider.mark_archived(&config_dir, &cwd, id);
                        continue;
                    }
                    // A title wins; with none, the first typed turn (feature 032, C6.1). Both are
                    // read once, here, and persisted by the adoption below.
                    let label = match provider.read_title(&config_dir, &cwd, id) {
                        Some(title) => SessionLabel::Named(title),
                        None => provider
                            .read_label(&config_dir, &cwd, id)
                            .map_or(SessionLabel::Pending, SessionLabel::Derived),
                    };
                    let at = provider
                        .last_activity(&config_dir, &cwd, id)
                        .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                    // The kind a new session of this CLI is (#2309, FR-001): a recovered Claude
                    // Code conversation is structured in Auto and resumes, any other CLI's stays
                    // a terminal session. A CLI that cannot run Auto reports it on its `init`.
                    let Ok((kind, mode)) = crate::platform::catalog::new_session_kind(which, None)
                    else {
                        continue;
                    };
                    let mut session = Session::restored_of_kind(
                        SessionId::from_uuid(id),
                        location.clone(),
                        label,
                        TerminalMode::AiCli,
                        which,
                        kind,
                    );
                    session.permission_mode = mode;
                    found.push((at, session));
                }
            }
        }

        if found.is_empty() {
            return restored;
        }
        // Newest first: the catalog keeps the first session of each location (FR-012).
        found.sort_by_key(|a| std::cmp::Reverse(a.0));
        let found = found.into_iter().map(|(_, session)| session).collect();
        restored
            + self
                .lock()
                .catalog
                .adopt_discovered_sessions(project, found)
    }

    /// Wait until the session records queued so far are on disk (the end of a process, and tests).
    pub fn flush_session_records(&self) {
        let records = self.lock().catalog.session_records();
        if let Some(records) = records {
            records.flush();
        }
    }

    /// Add the sessions `project`'s record files hold that the catalog does not know yet (#2309,
    /// FR-007, FR-008). A project whose folder is gone lists none and keeps its files. The files
    /// are read off the state lock. **Blocking.**
    fn restore_session_records(&self, project: &Path) -> usize {
        let Some(records) = self.lock().catalog.session_records() else {
            return 0;
        };
        if !project.exists() {
            return 0;
        }
        let recorded = records.load(project);
        if recorded.is_empty() {
            return 0;
        }
        // #2479: these come back after the startup presentation ran on a catalog that did not hold
        // them yet, so the ones that were running are presented here, for the resume sweep
        // (`crate::sessions::resume::after_restore`). The provider store is read now, off the lock.
        let has_conversation = conversation_probe();
        let mut found = HashSet::new();
        for s in recorded.iter().filter(|s| s.was_running && !s.archived) {
            let cwd = s.location.cwd(project);
            for id in [s.resume_handle(), s.id.0] {
                if has_conversation(SessionId::from_uuid(id), &cwd, s.provider) {
                    found.insert(id);
                }
            }
        }
        let (added, presented) = {
            let mut inner = self.lock();
            let added = inner.catalog.adopt_recorded_sessions(project, recorded);
            let presented = inner.catalog.present_interrupted_resumable_where(
                |s| s.was_running,
                |id, _, _, _| found.contains(&id.0),
            );
            (added, presented)
        };
        self.sweeps.restored(presented);
        added
    }

    /// Record the origin each provider reports for the open sessions of `project` that have none,
    /// then settle the pending ones (feature 551, FR-001, R3, R4). Runs in the discovery hop,
    /// after [`Self::discover_external_sessions`], so a session adopted a moment ago is asked
    /// about too, as is every later pass for a session whose origin was not yet visible.
    ///
    /// A provider with no native signal answers `None` (the default), so its sessions stay
    /// top-level (FR-002). The reads happen off the lock; the writes are `record_origin` (write
    /// once, validated) and `settle_pending_origins` (clears a pending origin that fails the full
    /// check, once). Returns how many sessions changed, so the caller knows to broadcast.
    pub fn discover_origins(&self, project: &Path) -> usize {
        let candidates = self.lock().catalog.origin_candidates(project);
        let reports: Vec<(SessionId, SessionId)> = candidates
            .into_iter()
            .filter_map(|c| {
                let provider = c.provider.provider();
                let config_dir = provider.config_dir()?;
                let origin =
                    provider.reported_origin(&config_dir, &c.location.cwd(project), c.id.0)?;
                Some((c.id, SessionId::from_uuid(origin)))
            })
            .collect();
        let mut changed = 0;
        let mut guard = self.lock();
        for (id, origin) in reports {
            match guard.catalog.record_origin(id, origin, true) {
                Ok(true) => changed += 1,
                Ok(false) => {}
                Err(err) => tracing::warn!(%err, "could not persist a provider-reported origin"),
            }
        }
        match guard.catalog.settle_pending_origins(project) {
            Ok(cleared) => changed += cleared,
            Err(err) => tracing::warn!(%err, "could not persist a rejected origin"),
        }
        changed
    }

    /// Give every **known but unnamed** session of `project` the name its own AI CLI recorded for
    /// it, persisting each one (feature 029, US2 — FR-006, FR-007, FR-010). Returns how many names
    /// **and labels** were recorded (`0` ⇒ no write happened, so the caller need not broadcast —
    /// feature 032, C6.3a).
    ///
    /// "Unnamed" is **not `Named`**, which since feature 032 is two states, not one: `Pending` (the
    /// row reads "New session") and `Derived` (the row reads the first thing the user typed). A
    /// `Derived` session is still a candidate here, because the title the CLI writes later has to
    /// replace the label (FR-006, C6.2); it is asked for a title only, never for a second label.
    ///
    /// This is the one-time repair for every session that predates the live write path: the name
    /// was observed and displayed for as long as the session ran, and never written, so the record
    /// says `Pending` and the row reads "New session" until something runs it again. The
    /// conversation's own store still has the name, and this pass fetches it without starting
    /// anything.
    ///
    /// # Why it is not folded into [`Self::discover_external_sessions`]
    ///
    /// That pass deliberately subtracts the ids the catalog already knows *before* touching the
    /// filesystem, which is what holds its per-*location* cost rule. These are exactly the ids it
    /// subtracts. Recovery cannot be per location — a name is per conversation — so it is a
    /// separate pass with a different bound: a recovered name is **persisted**, so a session costs
    /// one read once and is `Named` for good (research R4).
    ///
    /// # Blocking
    ///
    /// Reads the providers' stores, so it runs in the same `spawn_blocking` hop as the worktree
    /// refresh and the discovery pass, never on the async runtime.
    ///
    /// A `Named` session is filtered out **under the lock, before any filesystem access** — that is
    /// what bounds the pass, and it is also what protects FR-008: a name already recorded is never
    /// re-read, so a deleted transcript cannot take it away. A `None` read is a no-op for the same
    /// reason: never an error, never a wrong name, and never a way back to `Pending`.
    ///
    /// A session showing a derived label (feature 032) **is** a candidate: it has no name yet, and
    /// the title the CLI writes later must replace the label (FR-006, C6.2). It is asked for a
    /// title only — `unlabelled` is false, so its records are never read for a second label
    /// (FR-007).
    pub fn recover_session_names(&self, project: &Path) -> usize {
        // Candidates, read under the lock, once: the session, where it runs, which CLI owns it, and
        // whether it has no label at all yet.
        let candidates: Vec<RecoveryCandidate> = {
            let inner = self.lock();
            inner
                .catalog
                .workspace()
                .sessions
                .get(project)
                .map(|sessions| {
                    sessions
                        .iter()
                        .filter(|s| !s.archived && !matches!(s.label, SessionLabel::Named(_)))
                        .map(|s| RecoveryCandidate::of(s, project))
                        .collect()
                })
                .unwrap_or_default()
        };
        self.record_recovered_names(candidates)
    }

    /// [`Self::recover_session_names`] for the sessions running here whose conversation may have
    /// gained a name since it was last looked for — they started, or their activity moved — and
    /// that still have none (feature 029, FR-011). Returns how many were named, so the caller knows
    /// whether to broadcast.
    ///
    /// This is what shows a running `pi` row its first message: `pi` titles its terminal with a
    /// name only after `/name`, so the terminal alone would hold the row on the placeholder until
    /// the next refresh. Bounded the same way — a `Named` session is never a candidate — and by the
    /// flag, which only an event sets.
    ///
    /// # Blocking
    ///
    /// Reads the providers' stores, so it runs in the supervisor's `spawn_blocking` hop.
    pub fn recover_live_session_names(&self) -> usize {
        let candidates: Vec<RecoveryCandidate> = {
            let mut guard = self.lock();
            let inner = &mut *guard;
            let workspace = inner.catalog.workspace();
            inner
                .sessions
                .iter_mut()
                .filter(|(_, live)| live.name_stale)
                .filter_map(|(id, live)| {
                    live.name_stale = false;
                    let (project, session) = workspace.find_session(*id)?;
                    (session.mode == TerminalMode::AiCli
                        && !session.archived
                        && !matches!(session.label, SessionLabel::Named(_)))
                    .then(|| RecoveryCandidate::of(session, project))
                })
                .collect()
        };
        self.record_recovered_names(candidates)
    }

    /// Read each candidate's name from its own provider's store, off the lock, and record the ones
    /// found against sessions that are still unnamed. Returns how many were recorded — titles and
    /// labels alike, so a label alone makes the supervisor broadcast (feature 032, C6.3a).
    ///
    /// "Still unnamed" is re-checked **under the lock**, and the two kinds are checked differently:
    /// a title is recorded unless the session became `Named` while this was off the lock, and a
    /// label only while the session is still `Pending` (C6.3). So a title and a label racing for
    /// one session always end on the title, and nothing ever walks a session back toward `Pending`
    /// (C6.6).
    ///
    /// A candidate with no title and no label yet is also asked for its first-turn label (feature
    /// 032, C6.3): the title first, because a title outranks a label (FR-005), and the label only
    /// when there is no title — one read per session, and never a second label (FR-007). Both kinds
    /// count, so a label alone is enough for the caller to broadcast (C6.3a).
    fn record_recovered_names(&self, candidates: Vec<RecoveryCandidate>) -> usize {
        if candidates.is_empty() {
            return 0;
        }

        // Off the lock: everything below touches the providers' stores. Each session asks its
        // **own** provider — one hoisted provider would read a Copilot session's name out of
        // `claude`'s store, find nothing, or worse find another CLI's conversation under the same
        // id and name the row wrongly (contract C16). A provider with no resolvable config dir
        // contributes nothing and stops nothing (C20).
        let found: Vec<(SessionId, Recovered)> = candidates
            .into_iter()
            .filter_map(|candidate| {
                let RecoveryCandidate {
                    id,
                    cwd,
                    provider: which,
                    unlabelled,
                } = candidate;
                let provider = which.provider();
                let config_dir = provider.config_dir()?;
                if let Some(title) = provider.read_title(&config_dir, &cwd, id.0) {
                    return Some((id, Recovered::Title(title)));
                }
                if !unlabelled {
                    return None;
                }
                let label = provider.read_label(&config_dir, &cwd, id.0)?;
                Some((id, Recovered::Label(label)))
            })
            .collect();
        if found.is_empty() {
            return 0;
        }

        let mut inner = self.lock();
        let mut recovered = 0;
        for (id, found) in found {
            let result = match found {
                Recovered::Title(name) => {
                    // The live path may have named it in the time this spent off the lock, and the
                    // terminal's name is the newer one. A label is replaced (FR-006).
                    let named = inner
                        .catalog
                        .workspace()
                        .find_session(id)
                        .is_none_or(|(_, s)| matches!(s.label, SessionLabel::Named(_)));
                    if named {
                        continue;
                    }
                    inner.catalog.record_session_name(id, &name)
                }
                // Only onto a session still without any label: the catalog refuses a `Named` or
                // `Derived` one, so a title that arrived meanwhile keeps its place (C6.6).
                Recovered::Label(label) => inner.catalog.record_session_label(id, &label),
            };
            match result {
                Ok(true) => recovered += 1,
                Ok(false) => {}
                Err(err) => tracing::warn!(
                    session = %id.0,
                    %err,
                    "could not persist the recovered session name or label; it is still shown"
                ),
            }
        }
        recovered
    }

    /// Set a worktree's display-name override for `project` (validated by the caller), persisting.
    pub fn set_worktree_display_name(
        &self,
        project: &Path,
        dir_name: &str,
        name: &str,
    ) -> io::Result<()> {
        self.lock()
            .catalog
            .set_worktree_display_name(project, dir_name, name)
    }

    /// The ids of `project`'s `dir_name` worktree sessions that are **currently live** (hosted in the
    /// registry) — the ones a delete would orphan (W2). A durable-but-not-live session is not counted:
    /// there is no process to strand, so it never blocks a `stop_sessions:false` delete.
    pub fn worktree_live_sessions(&self, project: &Path, dir_name: &str) -> Vec<SessionId> {
        let inner = self.lock();
        inner
            .catalog
            .worktree_session_ids(project, dir_name)
            .into_iter()
            .filter(|id| inner.sessions.contains_key(id))
            .collect()
    }

    /// Every unarchived session of `project`'s `dir_name` worktree, live or not.
    pub fn worktree_session_ids(&self, project: &Path, dir_name: &str) -> Vec<SessionId> {
        self.lock().catalog.worktree_session_ids(project, dir_name)
    }

    /// Stop the sessions whose worktree was removed behind the daemon's back, and kill every
    /// process such a worktree's sessions left running (#2763). Run at start and on a timer.
    /// Blocking.
    pub fn sweep_removed_worktrees(&self) {
        let (orphaned, gone_ids): (Vec<SessionId>, Vec<String>) = {
            let records: Vec<(SessionId, uuid::Uuid, PathBuf, bool)> = {
                let inner = self.lock();
                let workspace = inner.catalog.workspace();
                workspace
                    .sessions
                    .iter()
                    .flat_map(|(project, list)| {
                        list.iter()
                            .filter(|s| matches!(s.location, SessionLocation::Worktree(_)))
                            .map(|s| {
                                (
                                    s.id,
                                    s.resume_handle(),
                                    s.location.cwd(project),
                                    inner.sessions.contains_key(&s.id),
                                )
                            })
                    })
                    .collect()
            };
            let gone = records
                .into_iter()
                .filter(|(_, _, cwd, _)| crate::sessions::worktree_procs::worktree_removed(cwd));
            let mut orphaned = Vec::new();
            let mut ids = Vec::new();
            for (id, handle, _, live) in gone {
                if live {
                    orphaned.push(id);
                }
                ids.push(id.0.to_string());
                ids.push(handle.to_string());
            }
            (orphaned, ids)
        };
        for id in orphaned {
            tracing::warn!(session = %id.0, "its worktree is gone; stopping the session");
            self.stop_session(id);
        }
        let killed = crate::sessions::worktree_procs::sweep(&gone_ids);
        if killed > 0 {
            tracing::warn!(killed, "killed processes left by removed worktrees");
        }
    }

    /// The git branch bound to `project`'s `dir_name` worktree, from the live git-discovery cache
    /// (T053; feature 013, FR-011). `None` if the worktree is unknown or has no bound branch
    /// (an orphan/invalid directory) — the caller treats that as "nothing to delete", never as
    /// an error.
    pub fn worktree_branch(&self, project: &Path, dir_name: &str) -> Option<String> {
        let inner = self.lock();
        inner
            .worktrees
            .get(project)?
            .iter()
            .find(|w| w.dir_name == dir_name)
            .and_then(|w| w.branch.clone())
    }

    /// Archive (durably) every session of `project`'s `dir_name` worktree and drop each from the live
    /// registry, returning the removed primaries so the caller can `kill()` them **outside** the lock
    /// (module invariant; mirrors `remove_session`). Gated: the caller invokes this only after the git
    /// worktree removal succeeded (main `d88c7a1`) — never before — so a failed delete leaves the
    /// sessions untouched, not permanently archived.
    pub fn archive_and_remove_worktree_sessions(
        &self,
        project: &Path,
        dir_name: &str,
    ) -> io::Result<Vec<Arc<PtySession>>> {
        let leaving = self.leaving(|at, s| at == project && s.location.is_worktree(dir_name));
        let (ids, ptys) = {
            let mut inner = self.lock();
            let ids = inner.catalog.archive_worktree_sessions(project, dir_name)?;
            let ptys = Self::remove_live_by_ids(&mut inner, ids.clone());
            (ids, ptys)
        };
        self.broadcast_origin_events();
        self.revoke_tool_credentials(&ids);
        self.end_vacant_locations();
        Ok(self.end_leaving(leaving, ptys))
    }

    /// Withdraw the tool-server credentials and binding files of sessions that have left the
    /// catalog (feature 034, FR-006). Deletes files, so it runs **outside** the state lock; every
    /// path that archives a session comes through here once the archive is durable.
    ///
    /// The same sessions are gone for any confirmation that names them as caller or target, so
    /// those prompts are withdrawn here too (FR-014, edge case *Target changes while pending*), as
    /// are their pending permission requests (#942 FR-011).
    fn revoke_tool_credentials(&self, ids: &[SessionId]) {
        if let Some(server) = self.tool_server() {
            for id in ids {
                server.revoke(*id);
            }
        }
        for id in ids {
            self.confirmations_session_gone(*id);
            self.withdraw_session_prompts(
                *id,
                micold_core::platform::protocol::messages::WithdrawReason::SessionRemoved,
            );
        }
        // And their saved terminal history, before the action is reported as done, also while
        // saving is off (feature 041, FR-023).
        if let Some(store) = self.history_store.get() {
            self.log_undeleted(&store.forget(ids));
        }
    }

    /// At service start, delete every saved history that belongs to no session that can still be
    /// shown (feature 041, FR-024). Does nothing with saving off (everything is gone already) or
    /// when the catalog did not load: its sessions are unknown then, and none is to be judged
    /// removed. **Blocking**; runs before the accept loop.
    pub fn sweep_saved_histories(&self) {
        let Some(store) = self.history_store.get() else {
            return;
        };
        if !store.enabled() {
            return;
        }
        let keep = {
            let inner = self.lock();
            if inner.catalog.load_status() != micold_core::workspaces::store::LoadStatus::Loaded {
                return;
            }
            inner.catalog.unarchived_session_ids()
        };
        self.log_undeleted(&store.sweep(&keep));
    }

    /// Remove the given session ids from the live registry, returning **every** removed process
    /// handle so the caller can `kill()` them **outside** the lock (module invariant). Shared by the
    /// worktree-, project-, and session-delete paths.
    ///
    /// All of them, not just each primary (BUG-001): dropping the `LiveSession` only reclaims a
    /// process when its `Arc` refcount reaches zero, and a view-stream task holds a clone of
    /// whichever process it is streaming. The explicit `kill()` is what makes teardown prompt rather
    /// than dependent on when some other task happens to let go — the primary always got one, and
    /// shell instances silently did not.
    ///
    /// Hand what this returns to [`Self::end_leaving`] once the lock is released: a process blocks in
    /// its teardown, which must not happen under the lock (feature 938).
    fn remove_live_by_ids(inner: &mut Inner, ids: Vec<SessionId>) -> Vec<Proc> {
        let mut removed = Vec::new();
        for id in ids {
            if let Some(mut live) = inner.sessions.remove(&id) {
                removed.extend(std::mem::take(&mut live.procs).into_values());
            }
            // Every caller here is an archive/forget path — the session is not coming back, so its
            // recorded size goes with it (FR-020a). A mere stop/kill does *not* come through here,
            // which is what keeps the size across a restart of the same session.
            inner.sizes.remove(&id);
            inner.env_received.remove(&id);
            inner.binding_notices.remove(&id);
            inner.reported_models.remove(&id);
            // Same reasoning for how it ended (BUG-018): an archived session has no row to badge.
            inner.ended.remove(&id);
            // And the history its last process left (feature 041, R4).
            inner.carried.remove(&id);
            // And a structured session's events (feature 938), and its input (#941).
            inner.event_streams.remove(&id);
            inner.structured_inputs.remove(&id);
            inner.queue_saved.remove(&id);
        }
        removed
    }

    /// Add (open) a project by path, discovering its git/availability facts, persisting (T053). The
    /// caller broadcasts the refreshed catalog.
    pub fn add_project(&self, path: &Path) -> io::Result<()> {
        self.lock().catalog.add_project(
            path,
            &micold_core::workspaces::fs_scan::StdFolderScanner::new(),
        )
    }

    /// Serves one `[[projects]]` entry of the configuration: makes sure it is on disk
    /// ([`crate::workspaces::repo_clone::ensure_project`]), then adds it to the catalog. A project that could
    /// not be made is not served; the error says why. Blocking: it may clone. The caller
    /// broadcasts the refreshed catalog (#1534, FR-014). A project the catalog already knows is left
    /// as it is, so a restart does not change which project is active.
    pub fn serve_configured_project(
        &self,
        project: &crate::platform::settings::ConfiguredProject,
        clone_root: Option<&Path>,
    ) -> Result<(), String> {
        crate::workspaces::repo_clone::ensure_project(clone_root, project).map_err(|e| {
            format!(
                "{}: {}",
                project.path.display(),
                crate::workspaces::repo_clone::describe(&e)
            )
        })?;
        let known = std::fs::canonicalize(&project.path).unwrap_or_else(|_| project.path.clone());
        if self.lock().catalog.project_repo(&known).is_some() {
            return Ok(());
        }
        self.add_project(&project.path)
            .map_err(|e| format!("{}: {e}", project.path.display()))
    }

    /// Record a known project as the active one (002 BUG-003). `Ok(false)` when the path is not a
    /// known project or its folder is unavailable; nothing is persisted then.
    pub fn activate_project(&self, path: &Path) -> io::Result<bool> {
        self.lock().catalog.activate_project(
            path,
            &micold_core::workspaces::fs_scan::StdFolderScanner::new(),
        )
    }

    /// Forget a known project, dropping its discovery cache and returning its live primaries so the
    /// caller can `kill()` them outside the lock (T053, feature 014). A no-op for an unknown path.
    pub fn forget_project(&self, path: &Path) -> io::Result<Vec<Arc<PtySession>>> {
        // Feature 1289 (T038): its setup runs end and are forgotten before the catalog removes
        // their files, so a late line finds no run to write for. Lock order: `setup`, then `inner`.
        self.setup(|runs, out| runs.forget_project(path, out));
        let leaving = self.leaving(|at, _| at == path);
        let (ids, ptys) = {
            let mut inner = self.lock();
            let ids = inner.catalog.forget_project(path)?;
            inner.worktrees.remove(path);
            // Feature 482 (W11): the catalog deleted its review file; memory forgets them too.
            inner.reviews.forget_project(path);
            // Feature 483 (W5): and its run groups.
            inner.runs.forget_project(path);
            let ptys = Self::remove_live_by_ids(&mut inner, ids.clone());
            (ids, ptys)
        };
        self.revoke_tool_credentials(&ids);
        self.end_vacant_locations();
        Ok(self.end_leaving(leaving, ptys))
    }

    /// Rename a project's display name (validated by the caller), persisting (T053).
    pub fn rename_project(&self, path: &Path, name: &str) -> io::Result<()> {
        self.lock().catalog.rename_project(path, name)
    }

    /// Delete (archive) a session and stop its live processes (T053). Returns the owning project
    /// path (if the session was known) and every removed process handle for the caller to `kill()`
    /// outside the lock. A `None` project means the id was unknown — the handler replies `NotFound`.
    pub fn delete_session(
        &self,
        session: SessionId,
    ) -> io::Result<(Option<PathBuf>, Vec<Arc<PtySession>>)> {
        let leaving = self.leaving(|_, s| s.id == session);
        let (owner, ptys, worktree) = {
            let mut inner = self.lock();
            let worktree = inner.catalog.session_worktree_dir(session);
            let owner = inner.catalog.archive_session(session)?;
            let ptys = Self::remove_live_by_ids(&mut inner, vec![session]);
            (owner, ptys, worktree)
        };
        self.broadcast_origin_events();
        self.revoke_tool_credentials(&[session]);
        if owner.is_some() {
            self.remove_pasted_images(session, worktree.as_deref());
        }
        self.end_vacant_locations();
        Ok((owner, self.end_leaving(leaving, ptys)))
    }

    /// Remove a session whose recorded conversation no longer exists (FR-008a, BUG-1795): the
    /// same persisted removal as the user's, and the reason logged by the caller only. Returns the
    /// owning project when the session was known. A failed write is logged and leaves the catalog.
    fn remove_dead_session(&self, id: SessionId) -> Option<PathBuf> {
        match self.delete_session(id) {
            Ok((owner, _)) => owner,
            Err(err) => {
                tracing::warn!(session = %id.0, %err, "could not remove a session whose conversation is gone");
                None
            }
        }
    }

    /// Make `session` the main session of its location (FR-021) and push the catalog when the
    /// record changed. A no-op for an unknown, archived or already-main id; a failed write is
    /// logged and leaves the catalog as it was.
    pub fn set_main(&self, session: SessionId) {
        let changed = match self.lock().catalog.set_main(session) {
            Ok(changed) => changed,
            Err(err) => {
                tracing::warn!(%session, %err, "could not persist the main session");
                false
            }
        };
        if changed {
            self.broadcast_catalog();
        }
    }

    /// Remove the images pasted into `session`: its directory in its worktree and the one in the
    /// data directory. Never a file the user dropped (feature 487, FR-013). Deletes files, so it
    /// runs outside the state lock; a failure is logged, never fatal.
    fn remove_pasted_images(&self, session: SessionId, worktree: Option<&Path>) {
        use micold_core::sessions::path_insert::PastedLayout;
        let layouts = worktree
            .map(|w| PastedLayout::in_worktree(w, session))
            .into_iter()
            .chain(
                self.pasted_data_dir
                    .get()
                    .map(|d| PastedLayout::in_data_dir(d, session)),
            );
        for layout in layouts {
            if let Err(e) = layout.remove() {
                tracing::warn!(session = %session.0, error = %e, "pasted images were not removed");
            }
        }
    }

    /// At service start, remove the pasted images of every session the catalog no longer shows
    /// (feature 487, FR-014): a crash or an archive that never reached `delete_session` leaves
    /// them. Does nothing when the catalog did not load, since its sessions are then unknown.
    /// **Blocking**; runs before the accept loop.
    pub fn sweep_pasted_images(&self) {
        use micold_core::sessions::path_insert::{pasted_roots, PastedLayout};
        let (live, worktrees) = {
            let inner = self.lock();
            if inner.catalog.load_status() != micold_core::workspaces::store::LoadStatus::Loaded {
                return;
            }
            (
                inner.catalog.unarchived_session_ids(),
                inner.catalog.session_worktree_dirs(),
            )
        };
        let roots = pasted_roots(&worktrees, self.pasted_data_dir.get().map(PathBuf::as_path));
        for dir in PastedLayout::orphans(&roots, &live) {
            if let Err(e) = std::fs::remove_dir_all(&dir) {
                tracing::warn!(dir = %dir.display(), error = %e, "orphaned pasted images were not removed");
            }
        }
    }

    /// Prune (archive) empty sessions of `project` — those the AI CLI never recorded a conversation
    /// for (FR-007a, T056). **Blocking**: it stats the provider's conversation store, so the caller
    /// runs it off the async runtime. The filesystem checks happen **outside** the state lock (the
    /// lock is taken only to gather candidates and, at the end, to archive). Live sessions are
    /// excluded — a just-created session has no conversation yet but must not be pruned. Returns the
    /// ids archived (empty ⇒ no write happened). The handler calls this only for an attached project,
    /// so pruning always has an observer.
    pub fn prune_empty_sessions(&self, project: &Path) -> io::Result<Vec<SessionId>> {
        // 1. Candidates under the lock: non-archived and not currently live. Each carries its own
        //    provider (feature 026) — this loop *archives* what it judges empty, so judging a mixed
        //    set with one hoisted provider would silently archive every session of the other CLI.
        let candidates: Vec<(SessionId, PathBuf, AiCli)> = {
            let inner = self.lock();
            inner
                .catalog
                .prunable_session_cwds(project)
                .into_iter()
                .filter(|(id, _, _)| !inner.sessions.contains_key(id))
                .collect()
        };
        if candidates.is_empty() {
            return Ok(Vec::new());
        }
        // 2. Off-lock: keep only those with NO recorded conversation, each asked of **its own**
        //    provider. Config dirs are resolved once per provider and independently: one provider
        //    being undeterminable must not condemn or spare the other's sessions, and an
        //    undeterminable one still prunes nothing of its own (never drop a session on
        //    uncertainty).
        let mut config_dirs: HashMap<AiCli, Option<PathBuf>> = HashMap::new();
        let empty: Vec<SessionId> = candidates
            .into_iter()
            .filter(|(id, cwd, which)| {
                let provider = which.provider();
                let config = config_dirs
                    .entry(*which)
                    .or_insert_with(|| provider.config_dir());
                match config {
                    // The session's own id, not its resume handle: a session that followed a
                    // `/clear` recorded its own conversation before it, so it is never empty.
                    Some(config) => {
                        let empty = !provider.has_recorded_conversation(config, cwd, id.0);
                        if empty {
                            // BUG-1164: name each pruned session so a "missing session" report
                            // can be traced.
                            tracing::info!(
                                session = %id.0,
                                provider = ?which,
                                cwd = %cwd.display(),
                                "pruning empty session: no recorded conversation at that cwd"
                            );
                        }
                        empty
                    }
                    None => false,
                }
            })
            .map(|(id, _, _)| id)
            .collect();
        if empty.is_empty() {
            return Ok(Vec::new());
        }
        // 3. Archive under the lock, persisting once.
        let archived = {
            let mut inner = self.lock();
            let archived = inner.catalog.archive_session_ids(&empty)?;
            // An archived session is never started again, so its carried history goes with it.
            for id in &archived {
                inner.carried.remove(id);
            }
            archived
        };
        self.broadcast_origin_events();
        // An archived session no longer answers as itself (FR-011).
        self.revoke_tool_credentials(&archived);
        Ok(archived)
    }

    /// FR-006a/b: at service startup, present every session with a recorded AI-CLI conversation as
    /// `InterruptedResumable`. This relaunches nothing; the resume sweep (`crate::sessions::resume`, #2383,
    /// FR-010) does, for the sessions that were running, unless `auto_resume_on_restart` is off.
    /// **Blocking** (it stats the provider's conversation store), so the caller runs it off the async
    /// runtime. Runs exactly once, before the accept loop starts, so there is no other client to
    /// contend for the lock — the provider stat happening under the lock is safe here for that reason
    /// (unlike the steady-state paths, which must never block under the lock). Returns the count.
    /// A `Named`/`Derived` session whose conversation is gone is not handled here: it is removed by
    /// [`Self::remove_gone_sessions_at_startup`], which runs right after.
    pub fn present_interrupted_resumable_at_startup(&self) -> usize {
        let has_conversation = conversation_probe();
        self.lock()
            .catalog
            .present_interrupted_resumable(|id, cwd, _mode, which| has_conversation(id, cwd, which))
    }

    /// Every un-archived session the catalog holds, for the resume planner (#2383, T033).
    pub fn sessions_for_resume(&self) -> Vec<Session> {
        let inner = self.lock();
        let all = inner.catalog.workspace().sessions.values().flatten();
        all.filter(|s| !s.archived).cloned().collect()
    }

    /// Flag `ids` lost to an OOM kill (#2383, FR-011); how many changed.
    pub fn flag_lost_to_oom(&self, ids: &[SessionId]) -> usize {
        self.lock().catalog.flag_lost_to_oom(ids)
    }

    /// The user dismissed `id`'s lost-to-OOM marker (#2383, FR-011): clear it and tell the clients
    /// when it was set. Returns whether it was.
    pub fn dismiss_lost_to_oom(&self, id: SessionId) -> bool {
        let changed = self.lock().catalog.dismiss_lost_to_oom(id);
        if changed {
            self.broadcast_catalog();
        }
        changed
    }

    /// Settle `id` `Failed` for a spent resume budget (#2383, research D7) and tell the clients.
    pub fn give_up_resume(&self, id: SessionId, reason: String, attempts: u8) {
        if self.lock().catalog.give_up_resume(id, reason, attempts) {
            self.broadcast_catalog();
        }
    }

    /// Mark `id` as waiting for memory (#2383, T031) and tell the clients when it changed.
    pub fn queue_resume(&self, id: SessionId) {
        if self.lock().catalog.queue_resume(id) {
            self.broadcast_catalog();
        }
    }

    /// Spend one resume launch of `id` and write it to disk before returning (#2383, FR-010): the
    /// write is made after the state lock is released and bypasses the asynchronous record writer,
    /// so a daemon killed right after the launch finds the increment. Blocking.
    ///
    /// # Errors
    /// The write's error; the caller must not launch then.
    pub fn begin_resume_attempt(&self, id: SessionId) -> io::Result<()> {
        let (pending, records) = {
            let mut inner = self.lock();
            let pending = inner.catalog.begin_resume_attempt(id);
            (pending, inner.catalog.records_handle())
        };
        if let Some(pending) = pending {
            pending.write_durable()?;
        }
        if let Some(records) = records {
            records.flush();
        }
        Ok(())
    }

    /// Record why the startup sweep did not resume `id` (#2479).
    pub fn note_resume_skip(&self, id: SessionId, reason: impl Into<String>) {
        self.lock().resume_skips.insert(id, reason.into());
    }

    /// The sessions of `project` the startup sweep left down, with why (#2479).
    pub fn resume_skips(&self, project: &Path) -> BTreeMap<SessionId, String> {
        let inner = self.lock();
        let listed = inner.catalog.workspace().sessions.get(project);
        let ids = listed.into_iter().flatten().map(|s| s.id);
        ids.filter_map(|id| Some((id, inner.resume_skips.get(&id)?.clone())))
            .collect()
    }

    /// Reset the resume counter of `id` (research D7): it ran stably, or the user acted.
    pub fn reset_resume_attempts(&self, id: SessionId) {
        self.lock().catalog.reset_resume_attempts(id);
    }

    /// Whether `id` has spent any resume launch (#2383).
    pub fn resume_attempts_spent(&self, id: SessionId) -> bool {
        let inner = self.lock();
        let mut all = inner.catalog.workspace().sessions.values().flatten();
        all.any(|s| s.id == id && s.resume_attempts > 0)
    }

    /// FR-008a (BUG-1852): at service startup, remove every `Named`/`Derived` AI-CLI session whose
    /// conversation is confirmed gone, through the same persisted removal as the start-time one.
    /// `Pending` sessions are `prune_empty_sessions`'s, and a provider that mints its own ids is
    /// never "gone" ([`Self::conversation_gone`], the predicate start-time removal uses).
    ///
    /// Destructive and durable, so ignorance removes nothing: a provider is judged only when its
    /// conversation store exists, reads as a directory and holds at least one entry (an unmounted disk or a moved home is a
    /// lost store, not lost conversations), and one whose every candidate (more than one) looks
    /// gone at once is treated as a lost store too. Runs once before the accept loop, so no client
    /// sees the intermediate list. **Blocking** (stats the store); the caller runs it off the async
    /// runtime. Returns how many sessions were removed.
    pub fn remove_gone_sessions_at_startup(&self) -> usize {
        let mut by_provider: HashMap<AiCli, Vec<(SessionId, PathBuf, uuid::Uuid)>> = HashMap::new();
        {
            let inner = self.lock();
            let sessions = inner.catalog.workspace().sessions.iter();
            for (project, list) in sessions {
                for s in list.iter().filter(|s| {
                    !s.archived
                        && s.mode == TerminalMode::AiCli
                        && matches!(s.label, SessionLabel::Named(_) | SessionLabel::Derived(_))
                }) {
                    by_provider.entry(s.provider).or_default().push((
                        s.id,
                        s.location.cwd(project),
                        s.resume_handle(),
                    ));
                }
            }
        }
        let mut removed = 0;
        for (cli, candidates) in by_provider {
            let provider = cli.provider();
            // Non-empty too: an emptied or recreated store holds no conversations at all, which a
            // lone candidate cannot tell from one lost conversation (the all-gone rule below needs
            // more than one).
            let store_readable = provider.config_dir().is_some_and(|config| {
                std::fs::read_dir(provider.conversation_store_root(&config))
                    .is_ok_and(|mut entries| entries.next().is_some())
            });
            if !store_readable {
                continue;
            }
            let gone: Vec<SessionId> = candidates
                .iter()
                .filter(|(_, cwd, handle)| Self::conversation_gone(provider, cwd, *handle))
                .map(|(id, _, _)| *id)
                .collect();
            if gone.is_empty() {
                continue;
            }
            if candidates.len() > 1 && gone.len() == candidates.len() {
                tracing::warn!(
                    cli = provider.command(),
                    count = gone.len(),
                    "every session of the provider looks gone at once; treating the store as lost, removing none"
                );
                continue;
            }
            for id in gone {
                tracing::info!(
                    session = %id.0,
                    cli = provider.command(),
                    "removing a session whose conversation is gone, at startup"
                );
                if self.remove_dead_session(id).is_some() {
                    removed += 1;
                }
            }
        }
        removed
    }

    /// Phase one of the idle unwind: make every live session durable as `InterruptedResumable`
    /// (feature 028, data-model G5, lifecycle contract §3.11). Returns how many records changed.
    ///
    /// **Runs before [`Self::take_live_sessions`], and that order is the whole point.** The record
    /// has to be true of a daemon that is already gone, so it reaches disk while the processes it
    /// describes are still running — a stop interrupted between the two phases then leaves a
    /// resumable session and an orphaned process tree, which is recoverable, rather than a record
    /// claiming `Running` with nothing behind it, which is not.
    ///
    /// Sessions are *marked*, never resumed (FR-006b/c): the next start presents them as resumable
    /// and waits for the user to ask.
    pub fn mark_live_sessions_interrupted(&self) -> usize {
        let mut inner = self.lock();
        let ids: Vec<SessionId> = inner.sessions.keys().copied().collect();
        match inner.catalog.mark_sessions_interrupted(&ids) {
            Ok(marked) => marked,
            Err(err) => {
                // Logged, not propagated. The daemon is stopping either way; failing the unwind
                // here would skip the process teardown below it and leave the tree orphaned, which
                // is strictly worse than a stale record the next start will reconcile.
                tracing::error!(%err, "could not persist sessions as interrupted-resumable");
                0
            }
        }
    }

    /// How many sessions are live on this daemon right now: what `status.json` reports, and so
    /// what decides whether a mismatched remote daemon may be replaced (feature 489, FR-011).
    pub fn live_session_count(&self) -> usize {
        self.lock().sessions.len()
    }

    /// Phase two of the idle unwind: drop the live session table, returning how many were dropped.
    ///
    /// Dropping is the teardown. Each [`LiveSession`] owns its `PtySession`, whose `Drop`
    /// terminates the process tree (`supervisor.rs`), so there is no kill loop here and no way for
    /// one to drift out of step with the normal close path.
    ///
    /// Taken out of the lock before being dropped, so the (possibly slow) process teardown does not
    /// happen with the state lock held.
    pub fn take_live_sessions(&self) -> usize {
        let sessions = std::mem::take(&mut self.lock().sessions);
        let count = sessions.len();
        drop(sessions);
        count
    }

    /// The (non-archived) session summaries for a project, from durable state. Used to build the
    /// `Attached` reply after any attach-time pruning so it reflects the pruned result.
    ///
    /// **Not overlaid** — unlike every snapshot path, this does not run
    /// [`Self::overlay_live_summaries`], so each summary carries the catalog's defaults for the
    /// runtime-only fields: `activity` is always `Unknown`, `title` is the persisted label rather
    /// than the live OSC-0 title, and `input_serial` is `0` even for a session the daemon has been
    /// driving for hours. Correct for what `Attached` is (an acknowledgement naming the project's
    /// sessions), and harmless because a `CatalogChanged` built from the real snapshot follows every
    /// `Attached` — but it means a client MUST NOT adopt these values as state. Seeding an input
    /// counter from one would re-create BUG-006 exactly.
    pub fn sessions_for(&self, project: &Path) -> Vec<SessionSummary> {
        self.lock().catalog.sessions_for(project)
    }

    /// Bring a durable session to life: spawn its PTY-backed process and adopt it into the live
    /// registry (`ClientMsg::SessionStart`). Idempotent — a session that is already live is a no-op,
    /// so a redundant Start never double-spawns.
    ///
    /// The launch plan is read from the catalog (cwd from the session's location, mode = which
    /// process to attach) and the service-owned scrollback; the PTY open + fork happen **outside**
    /// the state lock so a slow spawn never blocks other clients. An AI-CLI session resumes its prior
    /// `claude` session by id; a Regular session spawns the platform shell.
    ///
    /// `launch` selects the AI-CLI spawn mode: [`LaunchMode::Fresh`] for a brand-new session
    /// (`SessionCreate` — `claude --session-id`), [`LaunchMode::Resume`] for bringing an existing
    /// durable session back (`SessionStart` — `claude --resume`). Ignored for a Regular/shell primary.
    ///
    /// Resolves `env_include` in the session's own directory (FR-012b, BUG-003).
    ///
    /// Runs under the session's gate, which it waits for (**blocking**): a stop or a supervision
    /// respawn of the same session in flight ends first, so its processes are gone and its history
    /// is carried before this spawns (041, R4). Async code takes the gate itself and calls
    /// [`Self::start_session_gated`] on a blocking thread (`ops::start_session`).
    pub fn start_session(&self, id: SessionId, launch: LaunchMode) -> io::Result<()> {
        let _gate = self.hold_gate(id);
        self.start_session_gated(id, launch, micold_core::sessions::occupancy::Additional::No)
    }

    /// The refusal of starting `id` beside another session of its location that is starting,
    /// running or restarting (feature 776, FR-013), in `occupancy::start_block_text`'s words; `None`
    /// when the start may go ahead, including when `additional` is the explicit request (FR-015).
    /// An unknown id is not refused here: the start reports it.
    pub fn start_refusal(
        &self,
        id: SessionId,
        additional: micold_core::sessions::occupancy::Additional,
    ) -> Option<String> {
        self.start_refusal_in(
            id,
            additional,
            micold_core::sessions::occupancy::start_block_text,
        )
    }

    /// [`Self::start_refusal`] in `words`: an agent's refusal names no way to run both
    /// (`occupancy::agent_start_block_text`, spec 2415).
    pub fn start_refusal_in(
        &self,
        id: SessionId,
        additional: micold_core::sessions::occupancy::Additional,
        words: fn(
            &micold_core::sessions::occupancy::ExistingSession,
            &micold_core::sessions::session::SessionLocation,
        ) -> String,
    ) -> Option<String> {
        use micold_core::sessions::occupancy::{start_block, StartBlock};
        if additional.is_yes() {
            return None;
        }
        let inner = self.lock();
        let hosted: std::collections::HashSet<SessionId> = inner
            .sessions
            .keys()
            .chain(inner.starting.keys())
            .copied()
            .collect();
        inner
            .catalog
            .workspace()
            .sessions
            .values()
            .find_map(|list| {
                let target = list.iter().find(|s| s.id == id)?;
                match start_block(list, id, &hosted) {
                    StartBlock::Blocked { live } => Some(words(&live, &target.location)),
                    StartBlock::Clear => None,
                }
            })
    }

    /// [`Self::start_session`] for a caller that holds the session's gate. `additional` is the
    /// caller's explicit request to run beside another live session of the location (FR-015);
    /// without it such a start is refused (`WouldBlock`, FR-013) before anything is spawned.
    pub fn start_session_gated(
        &self,
        id: SessionId,
        launch: LaunchMode,
        additional: micold_core::sessions::occupancy::Additional,
    ) -> io::Result<()> {
        if self.lock().sessions.contains_key(&id) {
            return Ok(()); // already running — Start is idempotent
        }
        if let Some(refusal) = self.start_refusal(id, additional) {
            tracing::warn!(session = %id.0, "start refused: another session of its location is live");
            return Err(io::Error::new(io::ErrorKind::WouldBlock, refusal));
        }

        let plan = {
            let inner = self.lock();
            let scrollback = inner.catalog.settings_wire().scrollback_lines;
            inner
                .catalog
                .workspace()
                .sessions
                .iter()
                .find_map(|(project, sessions)| {
                    sessions
                        .iter()
                        .find(|s| s.id == id && !s.archived)
                        .map(|s| SpawnPlan {
                            cwd: s.location.cwd(project),
                            mode: s.mode,
                            provider: s.provider,
                            kind: s.kind,
                            resumable: matches!(
                                s.lifecycle,
                                SessionLifecycle::InterruptedResumable
                                    | SessionLifecycle::WaitingForMemory
                            ),
                            scrollback,
                            resume_handle: s.resume_handle(),
                            model: s.model.clone(),
                            effort: s.effort.clone(),
                        })
                })
        };
        let Some(plan) = plan else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "no such session in the catalog",
            ));
        };

        // BUG-2626: a session resumed in a child worktree gets its task back.
        self.restore_shared_task(id, launch == LaunchMode::Resume);

        // FR-010 / T076: is the CLI actually there? Checked again *here*, at launch, and not only
        // when the choice was offered — the offer-time check answers a different question at a
        // different moment, and a CLI can be uninstalled between the two (research R11).
        //
        // Reported rather than attempted: spawning a binary that is not on `PATH` fails with an
        // `ENOENT` the user cannot act on, and it would spend the crash-loop budget doing it.
        //
        // The `PATH` checked is the one this session is about to be spawned with (029 BUG-001,
        // FR-003b), the same one the offer was made from. Checking the service's own would refuse
        // a CLI that only the environment-include script puts on `PATH` — offered, then refused.
        //
        // The reason is written for the state that same resolution is in (037, FR-009, contract
        // W4 U4): one read gives the `PATH` walked and why it is what it is, so the refusal cannot
        // describe a different attempt than the one that failed to find the CLI (FR-012). The
        // sentence is `cli_reason`'s, as the availability answer's notes are in the client.
        //
        // One resolution serves the check and the spawn (#441): looked up twice, an invalidation
        // landing in between (a Settings save, a worktree delete) gave the spawn another
        // environment than the one the CLI was found in, and re-ran the script.
        let ai_cli_env = if plan.mode == TerminalMode::AiCli {
            let provider = plan.provider.provider();
            // Checked ahead of the `PATH` walk below (#1532, contract row `enabled`, FR-009):
            // a CLI the configuration disables is refused for that reason, never reported as
            // "not on PATH" when it may be installed and found just fine — the two causes
            // need two sentences, or the log and the refusal shown to the user describe an
            // attempt that did not happen.
            if self.ai_cli_disabled(plan.provider) {
                let reason = format!(
                    "{} is disabled in the daemon's configuration",
                    provider.display_name()
                );
                tracing::warn!(
                    session = %id.0,
                    cli = provider.command(),
                    "AI CLI disabled in the configuration; not starting"
                );
                self.refuse_and_forget_env(id, &plan.cwd, &reason);
                return Err(io::Error::new(io::ErrorKind::NotFound, reason));
            }
            if let Some(reason) = self.provider_file_refusal(plan.provider) {
                tracing::warn!(
                    session = %id.0,
                    cli = provider.command(),
                    "{reason}; not starting"
                );
                self.refuse_and_forget_env(id, &plan.cwd, &reason);
                return Err(io::Error::new(io::ErrorKind::NotFound, reason));
            }
            let resolved = self.spawn_env_for(&plan.cwd);
            if !provider.is_available(&session_path(&resolved.vars))
                || !self
                    .only_offered(vec![plan.provider])
                    .contains(&plan.provider)
            {
                // Is there a folder to have looked in (037 M2 review F2)? The script cannot be
                // sourced in a directory that does not exist, and `env_include::resolve` reports
                // that attempt as timed out. Without this a session whose folder was deleted was
                // refused for a script that "timed out" there, and never reached the sentence that
                // names the folder. Asked only once the CLI was not found: a start that finds it
                // goes on as before, and learns of the folder from the refused spawn below, as a
                // Regular session does.
                if !plan.cwd.is_dir() {
                    let reason = folder_gone(&plan.cwd);
                    tracing::warn!(
                        session = %id.0,
                        cwd = %plan.cwd.display(),
                        "session folder is gone; not starting"
                    );
                    self.refuse_and_forget_env(id, &plan.cwd, &reason);
                    return Err(io::Error::new(io::ErrorKind::NotFound, reason));
                }
                let image = image_reference();
                // In an image or a pod the startup script is not where a CLI comes from: the
                // image provides it or nothing does, so a missing script is not the cause (#2190).
                // On a host or SSH daemon a missing script may be exactly why the CLI is not on
                // the PATH (a minimal service PATH, the CLI in ~/.local/bin), so it keeps that
                // wording.
                let in_sandbox = !image.is_empty() || self.ai_cli_secrets_base().is_some();
                let reason = if resolved.env == SpawnEnv::ScriptNotFound && in_sandbox {
                    micold_core::sessions::cli_reason::start_refusal_not_installed(
                        plan.provider,
                        place(&image),
                        launch,
                    )
                } else {
                    micold_core::sessions::cli_reason::start_refusal(
                        plan.provider,
                        resolved.env,
                        place(&image),
                        AttemptDir::Dir(&plan.cwd),
                        launch,
                    )
                };
                tracing::warn!(
                    session = %id.0,
                    cli = provider.command(),
                    env = ?resolved.env,
                    "AI CLI not on PATH; not starting"
                );
                self.refuse_and_forget_env(id, &plan.cwd, &reason);
                return Err(io::Error::new(io::ErrorKind::NotFound, reason));
            }

            // FR-008 / T046: the CLI is installed, but is the conversation still there? A row the
            // user is clicking Start on was offered because a conversation existed at startup; it
            // can be deleted afterwards, by the CLI or by hand, and nothing tells us.
            //
            // Gated on `resumable` — the record having been marked at startup — for two reasons.
            // It is the only state in which absence is *news*: a session created but never used
            // has no recorded conversation either, and refusing that would break `Fresh`-adjacent
            // resumes of sessions the daemon never saw a transcript for. And it keeps the check to
            // one stat() on the path a user actually clicks.
            //
            // Reported, not silently started fresh: reusing the id for a new conversation would
            // put the user in an empty session wearing the old one's title (spec clarification
            // 2026-08-16).
            //
            // Not for a provider that mints its own ids (feature 488, FR-006): a session of one
            // that never recorded a conversation (or whose binding was never made) is not "gone",
            // it simply starts fresh, which is what its launch arguments already do.
            if launch == LaunchMode::Resume
                && plan.resumable
                && provider.identity() == ConversationIdentity::AppAssigned
            {
                let gone = Self::conversation_gone(provider, &plan.cwd, plan.resume_handle);
                if gone {
                    let reason = conversation_gone_text(provider);
                    tracing::warn!(
                        session = %id.0,
                        cli = provider.command(),
                        "no recorded conversation to resume; not starting"
                    );
                    // FR-008a (BUG-1795): the row can never start, so it is removed, persistently,
                    // rather than left listed with a reason only the start's error carried.
                    self.remove_dead_session(id);
                    return Err(io::Error::new(io::ErrorKind::NotFound, reason));
                }
            }
            // A work order's task gives the session its own git environment (#2126 M5b, FR-011) and the
            // project's allowlisted variables (#2175, FR-044): the same choice as a shell's.
            let mut env = self
                .ai_cli_env_overlay(with_launch_env(resolved.vars, plan.provider), plan.provider);
            env.extend(self.passed_env_for(&plan.cwd));
            Some(env)
        } else {
            None
        };

        let size = self.desired_size(id);
        let cwd = plan.cwd.clone();
        let mut seeded = None;
        let spawned = match plan.mode {
            TerminalMode::AiCli => {
                // T065: a sandbox-kind daemon re-links every AI CLI's sign-in to this sandbox's
                // own read-only mount before the CLI itself ever starts; a no-op on host and SSH.
                self.relink_ai_cli_sign_ins_before_launch(id);
                // The configured default model (#1532, contract row `model`) is resolved once and
                // fed to both `effort`'s lookup and `model` itself: `launch_effort` looks an
                // effort level up by the model that is actually launching
                // (`structured::effort::effort_support`), and doing that lookup against the raw,
                // pre-override choice named a model nothing launches, letting an effort level the
                // configured model does not support through unfiltered.
                let effective_model = self.effective_model_for(plan.provider, plan.model.clone());
                let mut ai_cli_env =
                    ai_cli_env.expect("the launch gate resolves every AI-CLI start's environment");
                self.worker_auto_compact_for(&plan.cwd)
                    .apply(plan.provider, &mut ai_cli_env);
                let mut spec = LaunchSpec {
                    cwd: plan.cwd.clone(),
                    session_id: id.0,
                    resume_handle: plan.resume_handle,
                    provider: plan.provider,
                    mode: launch,
                    env: ai_cli_env,
                    effort: self.launch_effort(id, &effective_model, &plan.effort),
                    model: effective_model,
                    cli_args: self.ai_cli_args_for(plan.provider),
                };
                // The hook settings file follows the provider's `activity_source`, not the terminal
                // mode: it is `claude`'s mechanism, and `copilot` has no `--settings` flag to hand
                // it to (feature 026, T016a).
                let extra = self.ai_cli_extra(id, &mut spec, false, plan.kind);
                // What a stop in the middle of a turn left there (#2816, FR-017).
                self.mask_session_files(id);
                match plan.kind {
                    SessionKind::Terminal => {
                        let (seed, from) = self.start_seed(id);
                        seeded = from;
                        PtySession::spawn_ai_cli(
                            id,
                            &spec,
                            plan.scrollback,
                            size,
                            &extra,
                            &self.terminal_colors,
                            seed,
                        )
                        .map(|pty| new_proc(Arc::new(pty), id))
                    }
                    SessionKind::Structured => self.spawn_structured(id, &spec, &extra),
                }
            }
            TerminalMode::Regular => PtySession::spawn_shell(
                id,
                &plan.cwd,
                &self.shell_env_for(&plan.cwd),
                plan.scrollback,
                size,
                &self.terminal_colors,
            )
            .map(|pty| new_proc(Arc::new(pty), id)),
        };
        // A refused spawn is recorded like the refusals above (`010` BUG-001, FR-012). Returned
        // bare, it left the record in the state it was created in, so the catalog broadcast that
        // follows every failed start said `starting…` for good. The one refusal a user causes from
        // outside the application — the session's folder renamed or deleted — gets a sentence that
        // names it; anything else is passed through, since it is still better read than lost.
        let session = match spawned {
            Ok(session) => session,
            Err(err) => {
                let reason = if err.kind() == io::ErrorKind::NotFound && !cwd.is_dir() {
                    folder_gone(&cwd)
                } else {
                    format!("Couldn't start this session: {err}")
                };
                tracing::warn!(session = %id.0, error = %err, "session spawn refused; not starting");
                self.lock().start_failures.insert(id, reason.clone());
                return Err(io::Error::new(err.kind(), reason));
            }
        };
        // Session-start event with the launch reason (FR-045). No terminal content — id + mode only.
        tracing::info!(session = %id.0, mode = ?plan.mode, ?launch, "session started");
        log_container_home(id, &image_reference());
        // It started, so whatever was wrong before is no longer true, and the history it was
        // seeded with has been taken (R4).
        let received = self.env_received_for(&cwd);
        {
            let mut inner = self.lock();
            inner.start_failures.remove(&id);
            inner.resume_skips.remove(&id);
            inner.env_received.insert(id, received);
            if launch == LaunchMode::Resume {
                inner.resumed.insert(id);
            } else {
                inner.resumed.remove(&id);
            }
            Self::take_carried(&mut inner.carried, id, seeded.as_ref());
        }
        self.register_proc(id, session);
        // The durable record has to learn that the process exists (FR-006d, BUG-011). Nothing else
        // will tell it: the live registry above is a separate map, and `overlay_live_summaries`
        // projects activity/title/input-serial onto the wire snapshot but not `lifecycle`. Without
        // this the record keeps whatever it held before the spawn — `InterruptedResumable` for a
        // resume, `Starting` for a session created and never advanced — for the whole life of the
        // process, and the client dutifully renders it: `restart` offered for a running agent.
        //
        // Marked here rather than in the `ClientMsg::SessionStart` handler because this is the one
        // place that knows a process now exists; `SessionCreate` and the restart path reach it too.
        // Not persisted, deliberately — lifecycle is runtime state (FR-021) and every durable
        // session loads `Idle`.
        let owner = self.lock().catalog.mark_session_running(id);
        if owner.is_some() {
            // Outside the lock: `broadcast_catalog` takes it. And unconditionally rather than only
            // on a reply, which is what `spawn_session_start` used to do — `SessionStart` carries
            // no reply, so a resume changed the world and announced nothing.
            self.broadcast_catalog();
        }
        Ok(())
    }

    /// Adopt a freshly-spawned session into the live registry as its `Primary` process (attached by
    /// default), starting its input log at serial `0`. Returns the shared handle.
    pub fn register_session(&self, session: PtySession) -> Arc<PtySession> {
        let pty = Arc::new(session);
        let id = pty.id();
        self.register_proc(id, new_proc(Arc::clone(&pty), id));
        pty
    }

    /// Spawn `id`'s structured session, its events appended to and broadcast from `id`'s event
    /// stream (feature 938, R6). The stream is the session's for its life, so a restart continues
    /// it and an exit leaves it to be viewed (FR-009).
    fn spawn_structured(
        &self,
        id: SessionId,
        spec: &LaunchSpec,
        extra: &[OsString],
    ) -> io::Result<Proc> {
        let stream = self.event_stream_loading(id, true).ok_or_else(|| {
            io::Error::other("the session was removed before its event stream was made")
        })?;
        // A plan-limit event the running CLI writes is a plan-usage reading (feature 944, R4); a
        // restored history never passes here (FR-013).
        let feed = self.plan_usage_feed.sender();
        let rejections = self.plan_usage_rejections.clone();
        // A new process has none of the always-allow rules given to the one before (#942 R9).
        self.lock().prompts.forget_rules(id);
        // A `result`, or the note of a turn the output's end cut off, ends the turn its pending
        // permission requests belong to; the output's end, the process (#942 FR-011).
        let (turn_ends, process_ends) = (
            Arc::clone(&self.prompt_endings),
            Arc::clone(&self.prompt_endings),
        );
        // The mode the CLI reports is the session's (FR-016); one the app never sets is logged
        // once per process and changes nothing (R6). Applied off this thread, so a report the CLI
        // wrote just before a mode change's `success` could land after the change is kept; the CLI
        // reports the new mode right after its `success` (P-9), which puts it back.
        let modes = self.mode_reports.sender();
        let answers = self.model_answers.sender();
        let effort_answers = self.effort_answers.sender();
        // The conversation this run continues; an `init` naming another one (after a `/clear`) is
        // kept for every later launch (#943 FR-005a).
        let conversations = self.conversation_reports.sender();
        let model_reports = self.model_reports.sender();
        let mut conversation = spec.resume_handle;
        let mut unknown_mode_logged = false;
        // A start the CLI answers with `authentication_failed` asks for a sign-in check; the
        // loop of `claude_state::run` runs it, and nothing here waits (#1952, FR-005).
        let claude_check = self.claude_state.trigger();
        let context_tokens = Arc::clone(&self.lock().context_tokens);
        let secrets = Arc::clone(&self.secrets);
        let mut masking = micold_core::sessions::secret_mask::EventMask::default();
        let compactions = Arc::clone(&self.lock().compactions);
        let on_event = move |event: micold_core::sessions::structured::StructuredEvent| {
            use micold_core::sessions::structured::StructuredEvent;
            if let Some(usage) = assistant_usage(&event) {
                remember_context(&context_tokens, id, &usage);
            }
            if matches!(event, StructuredEvent::CompactBoundary { .. }) {
                note_compaction(&compactions, &context_tokens, id);
            }
            if crate::sessions::claude_state::asks_for_check(&event) {
                claude_check.notify_one();
            }
            if let StructuredEvent::Unrecognised { raw } = &event {
                crate::sessions::plan_usage::offer_line(id, raw, &feed, &rejections);
            }
            if let StructuredEvent::Init {
                permission_mode: Some(name),
                ..
            }
            | StructuredEvent::Status {
                permission_mode: Some(name),
                ..
            } = &event
            {
                match PermissionMode::from_cli(name) {
                    // A send fails only once the service is stopping.
                    Some(mode) => {
                        let from_init = matches!(event, StructuredEvent::Init { .. });
                        let _ = modes.send((id, mode, from_init));
                    }
                    None if !unknown_mode_logged => {
                        unknown_mode_logged = true;
                        tracing::info!(
                            session = %id.0,
                            mode = %name,
                            "the CLI reported a permission mode the app does not set; the session's mode is unchanged"
                        );
                    }
                    None => {}
                }
            }
            if let StructuredEvent::Init { session_id, .. } = &event {
                match uuid::Uuid::parse_str(session_id) {
                    Ok(reported) if reported != conversation => {
                        conversation = reported;
                        // A send fails only once the service is stopping.
                        let _ = conversations.send((id, reported));
                    }
                    _ => {}
                }
            }
            if let StructuredEvent::Init {
                model: Some(model), ..
            }
            | StructuredEvent::ModelChanged { model } = &event
            {
                let _ = model_reports.send((id, model.clone()));
            }
            // A send fails only once the service is stopping.
            match &event {
                StructuredEvent::ModelChanged { .. } => {
                    let _ = answers.send((id, ModelAnswer::Accepted));
                }
                StructuredEvent::ModelRefused { model, .. } => {
                    let _ = answers.send((id, ModelAnswer::Refused(model.clone())));
                }
                StructuredEvent::EffortChanged { effort } => {
                    let _ = effort_answers.send((id, EffortAnswer::Accepted(effort.clone())));
                }
                StructuredEvent::EffortRefused { effort, .. } => {
                    let _ = effort_answers.send((id, EffortAnswer::Refused(effort.clone())));
                }
                _ => {}
            }
            let turn_ended = matches!(
                event,
                StructuredEvent::Result { .. } | StructuredEvent::TurnEndedWithoutResult
            );
            // No token is streamed or saved (#2816, FR-017).
            stream.push(masking.apply(&secrets.mask(), event));
            if turn_ended {
                turn_ends.end(
                    id,
                    micold_core::platform::protocol::messages::WithdrawReason::TurnEnded,
                );
            }
        };
        let on_end = move || {
            process_ends.end(
                id,
                micold_core::platform::protocol::messages::WithdrawReason::ProcessEnded,
            )
        };
        // A send fails only once the service is stopping.
        let turn_ends = self.input_feed.sender();
        let on_turn_end = move |closed| {
            let _ = turn_ends.send(closed);
        };
        StructuredSession::spawn(id, spec, extra, on_event, on_turn_end, on_end)
            .map(|child| Proc::Structured(Arc::new(child)))
    }

    /// `id`'s structured event stream, if it has ever run as a structured session (feature 938).
    pub fn event_stream(
        &self,
        id: SessionId,
    ) -> Option<Arc<crate::sessions::structured::EventStream>> {
        self.lock().event_streams.get(&id).cloned()
    }

    /// The earlier messages of `id`'s recorded conversation, as events: what its AI CLI wrote
    /// before this daemon had a history for it (#2309, FR-008). Empty when it recorded none.
    /// **Blocking**.
    fn recorded_history(
        &self,
        id: SessionId,
    ) -> Vec<micold_core::sessions::structured::StructuredEvent> {
        let found = self
            .lock()
            .catalog
            .workspace()
            .find_session(id)
            .map(|(project, s)| (s.provider, s.location.cwd(project), s.resume_handle()));
        let Some((cli, cwd, handle)) = found else {
            return Vec::new();
        };
        let provider = cli.provider();
        let Some(config) = provider.config_dir() else {
            return Vec::new();
        };
        // The conversation the CLI last reported, else the one the session was adopted with: a
        // CLI that resumes under a new conversation id has not always written it yet when the
        // daemon dies (#2309, FR-008).
        let Some(handle) = [handle, id.0]
            .into_iter()
            .find(|h| provider.has_recorded_conversation(&config, &cwd, *h))
        else {
            return Vec::new();
        };
        provider
            .recorded_events(&config, &cwd, handle)
            .iter()
            .map(|line| micold_core::sessions::structured::parse_line(line))
            .map(|event| self.secrets.mask().apply_to(event))
            .collect()
    }

    /// `id`'s event stream, made when this daemon run has none yet: restored from the saved event
    /// history when there is one, else empty when `create` (the structured spawn), else `None`
    /// (a viewer of a session that never ran); `None` also when the session was removed or archived
    /// meanwhile, whatever `create` says. The one call the spawn and the view path share, so
    /// two first users agree on one stream (research R14). The file is read **off the state lock**
    /// and the result inserted only if still absent. **Blocking**.
    ///
    /// A file that cannot be read in full gives an empty stream, one warning naming the session and
    /// the reason, and a save due at the saver's first look, which replaces the file (FR-021c).
    pub fn event_stream_loading(
        &self,
        id: SessionId,
        create: bool,
    ) -> Option<Arc<crate::sessions::structured::EventStream>> {
        use micold_core::sessions::terminal_history::{EventsLoad, QueueLoad};
        let bounds = {
            let inner = self.lock();
            if let Some(stream) = inner.event_streams.get(&id) {
                return Some(Arc::clone(stream));
            }
            inner.event_bounds
        };
        let mut restored_at = None;
        let mut damaged = false;
        let loaded = match self.history_store.get().map(|store| store.load_events(id)) {
            Some(EventsLoad::Events { omitted, events }) => {
                tracing::info!(
                    session = %id.0,
                    omitted,
                    events = events.len(),
                    "restored the session's event history from its saved file"
                );
                let stream =
                    crate::sessions::structured::EventStream::restored(omitted, events, bounds);
                restored_at = Some(stream.next_seq());
                Some(stream)
            }
            Some(EventsLoad::Damaged(reason)) => {
                tracing::warn!(
                    session = %id.0,
                    %reason,
                    "the saved event history could not be read; starting without it"
                );
                damaged = true;
                Some(crate::sessions::structured::EventStream::with_bounds(
                    bounds,
                ))
            }
            Some(EventsLoad::None) | None => {
                let recorded = self.recorded_history(id);
                tracing::info!(
                    session = %id.0,
                    recorded = recorded.len(),
                    create,
                    "no saved event history; read the CLI's recorded conversation"
                );
                if recorded.is_empty() {
                    create.then(|| crate::sessions::structured::EventStream::with_bounds(bounds))
                } else {
                    // A recovered conversation shows its earlier messages (#2309, FR-008).
                    Some(crate::sessions::structured::EventStream::restored(
                        0, recorded, bounds,
                    ))
                }
            }
        }?;
        // The queue saved with it (#941 R9), restored on hold; a damaged one is not restored.
        let mut queue_damaged = false;
        let queue = match self.history_store.get().map(|store| store.load_queue(id)) {
            Some(QueueLoad::Queue(entries)) => entries,
            Some(QueueLoad::Damaged(reason)) => {
                tracing::warn!(
                    session = %id.0,
                    %reason,
                    "the saved queue could not be read; starting without it"
                );
                queue_damaged = true;
                Vec::new()
            }
            Some(QueueLoad::None) | None => Vec::new(),
        };
        let mut inner = self.lock();
        // A session removed while its file was read has no stream made for it: nothing would drop
        // it again.
        let kept = inner
            .catalog
            .workspace()
            .find_session(id)
            .is_some_and(|(_, session)| !session.archived);
        if !kept {
            return None;
        }
        let stream = match inner.event_streams.entry(id) {
            std::collections::hash_map::Entry::Occupied(entry) => Arc::clone(entry.get()),
            std::collections::hash_map::Entry::Vacant(entry) => {
                if damaged {
                    // The next save replaces the file (FR-021c).
                    self.saver
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .events_started_damaged(id);
                }
                if let Some(count) = restored_at {
                    // The file already holds it all: saved again only after a new event.
                    self.saver
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .events_restored(id, count);
                }
                let stream = Arc::clone(entry.insert(Arc::new(loaded)));
                if !queue.is_empty() && !inner.structured_inputs.contains_key(&id) {
                    let restored = SessionInput::restored(queue);
                    // What the file holds already: saved again only after a change.
                    inner.queue_saved.insert(id, restored.revision());
                    inner.structured_inputs.insert(id, restored);
                    Self::broadcast_input(&inner, id);
                } else if queue_damaged {
                    // Its file is replaced by the empty queue's: removed.
                    inner.structured_inputs.entry(id).or_default();
                    Self::save_queue_locked(&mut inner, id);
                }
                stream
            }
        };
        Some(stream)
    }

    /// Whether `id` has a saved event history that a viewer would load (research R14).
    pub fn has_saved_events(&self, id: SessionId) -> bool {
        self.history_store
            .get()
            .is_some_and(|store| store.has_events(id))
    }

    /// What a [`ClientMsg::ReadStructuredEvents`] of `session` in `project` is served from (#1732
    /// R9): the session's event stream (`Some`), or none yet because it never ran and saved
    /// nothing (`None`: an empty history). Takes no attachment, lock or view. **Blocking**: it may
    /// read the saved history.
    ///
    /// # Errors
    ///
    /// [`StructuredReadRefusal::NotFound`] when `project` has no such session,
    /// [`StructuredReadRefusal::TerminalSession`] when it is not a structured one.
    pub fn structured_read(
        &self,
        project: &Path,
        session: SessionId,
    ) -> Result<
        Option<Arc<crate::sessions::structured::EventStream>>,
        micold_core::platform::protocol::messages::StructuredReadRefusal,
    > {
        use micold_core::platform::protocol::messages::StructuredReadRefusal as Refusal;
        if !self
            .lock()
            .catalog
            .sessions_for(project)
            .iter()
            .any(|s| s.id == session)
        {
            return Err(Refusal::NotFound);
        }
        if self.session_kind(session) != Some(SessionKind::Structured) {
            return Err(Refusal::TerminalSession);
        }
        Ok(self.event_stream_loading(session, false))
    }

    /// The sessions that have an event stream in this daemon run.
    pub(crate) fn event_stream_ids(&self) -> Vec<SessionId> {
        self.lock().event_streams.keys().copied().collect()
    }

    /// Save `id`'s event history if the last save does not hold all of it, for a process end and
    /// the orderly stop (research R14). **Blocking**. The caller holds the session's gate, or is
    /// [`Self::save_events_gated`]. A failure is one warning, once per reason.
    fn save_events_final(&self, id: SessionId) {
        let Some(store) = self.history_store.get() else {
            return;
        };
        let Some(stream) = self.event_stream(id) else {
            return;
        };
        if !store.enabled()
            || !self
                .saver
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .events_unsaved(id, stream.next_seq())
        {
            return;
        }
        self.save_stream(store, id, &stream, Instant::now());
    }

    /// [`Self::save_events_final`] under the session's gate, so a periodic save never lands after it.
    pub(crate) fn save_events_gated(&self, id: SessionId) {
        if !self
            .history_store
            .get()
            .is_some_and(|store| store.enabled())
        {
            return;
        }
        let _gate = self.hold_gate(id);
        self.save_events_final(id);
    }

    /// Write `stream`'s history as `id`'s events file and tell the saver how it went.
    fn save_stream(
        &self,
        store: &micold_core::sessions::terminal_history::HistoryStore,
        id: SessionId,
        stream: &crate::sessions::structured::EventStream,
        now: Instant,
    ) {
        // Counted with the snapshot: an event pushed meanwhile is saved again later.
        let (omitted, events, count) = stream.saved_snapshot();
        let result = store.save_events(id, omitted, &events);
        self.note_missing_directory(&result);
        let mut saver = self
            .saver
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match result {
            Ok(_) => saver.events_saved(id, now, count),
            Err(err) => {
                let reason = err.to_string();
                if saver.events_failed(id, now, &reason) {
                    tracing::warn!(session = %id.0, %reason, "the event history was not saved");
                }
            }
        }
    }

    /// Save every event stream that is due at `now`: one with a new event and a last attempt 30 s
    /// ago (research R14). **Blocking**; under each session's gate.
    fn save_event_streams_due(
        &self,
        store: &micold_core::sessions::terminal_history::HistoryStore,
        now: Instant,
    ) {
        let streams: Vec<_> = {
            let inner = self.lock();
            inner
                .event_streams
                .iter()
                .map(|(id, stream)| (*id, Arc::clone(stream)))
                .collect()
        };
        let counts: Vec<_> = streams
            .iter()
            .map(|(id, stream)| (*id, stream.next_seq()))
            .collect();
        let due = self
            .saver
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .events_due(now, &counts);
        for (id, _) in due {
            let Some((_, stream)) = streams.iter().find(|(live, _)| *live == id) else {
                continue;
            };
            let _gate = self.hold_gate(id);
            self.save_stream(store, id, stream, now);
        }
    }

    /// Adopt a freshly-spawned process into the live registry as `id`'s `Primary` (attached by
    /// default), starting its input log at serial `0`.
    fn register_proc(&self, id: SessionId, proc: Proc) {
        let structured = matches!(proc, Proc::Structured(_));
        let mut procs = HashMap::new();
        procs.insert(SessionProcess::Primary, proc);
        let mut inner = self.lock();
        inner.sessions.insert(
            id,
            LiveSession {
                procs,
                attached: SessionProcess::Primary,
                input: InputReceiver::new(),
                activity: Activity::new(),
                turn: TurnClock::default(),
                hook_activity: Default::default(),
                last_title: None,
                name_stale: true,
                event_log: None,
                respawned_at: None,
                ready: tokio::sync::watch::Sender::new(false),
                last_active: micold_core::platform::clock::now(),
                state_since: unix_secs(),
            },
        );
        // A fresh FSM starts at `Unknown`, so a retained `Ended` from the previous run would be
        // shadowed anyway — but only for as long as this entry lives. Dropping it here is what
        // stops the next stop-then-start from re-showing the *old* run's ending (BUG-018).
        inner.ended.remove(&id);
        inner.note_process_started(id);
        if structured {
            Self::structured_process_started(&mut inner, id);
            // The CLI can call the prompt tool before its process is registered here: that
            // request's waiting mark (FR-009, R8) found no live entry and was lost, so it is made
            // on the fresh one (#1930).
            if inner.prompts.has_pending(id) {
                Self::apply_activity(&mut inner, id, ActivityEvent::Hook(HookKind::Notification));
            }
        }
    }

    /// After a start, learn which conversation a provider that mints its own ids (Codex, OpenCode)
    /// created for the session and bind it, so a restart resumes it (feature 488, research R1).
    ///
    /// The CLI records the conversation when it likes, so this polls its store every
    /// [`BIND_POLL`] for [`BIND_WINDOW`] on a thread of its own, then gives up: the session stays
    /// unbound and a restart starts fresh. **It never guesses** (FR-006): it binds only when
    /// exactly one unclaimed conversation matches the directory and no other running session of
    /// the same provider in that directory is still unbound, since either could own it.
    /// A no-op for a provider that assigns its ids.
    pub fn bind_minted_conversation(self: &Arc<Self>, id: SessionId) {
        let Some((provider, cwd)) = ({
            let inner = self.lock();
            inner
                .catalog
                .workspace()
                .sessions
                .iter()
                .find_map(|(project, sessions)| {
                    sessions
                        .iter()
                        .find(|s| s.id == id && s.mode == TerminalMode::AiCli)
                        .map(|s| (s.provider, s.location.cwd(project)))
                })
        }) else {
            return;
        };
        let handle = provider.provider();
        if handle.identity() != ConversationIdentity::Minted {
            return;
        }
        let Some(config_dir) = handle.config_dir() else {
            return;
        };
        if handle.has_recorded_conversation(&config_dir, &cwd, id.0) {
            return; // already bound: a resume
        }
        let since = std::time::SystemTime::now();
        let state = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("conversation-bind".into())
            .spawn(move || {
                let deadline = std::time::Instant::now() + BIND_WINDOW;
                loop {
                    if state.live_session(id).is_none() {
                        return;
                    }
                    if state.try_bind(id, provider, &config_dir, &cwd, since) {
                        return;
                    }
                    if std::time::Instant::now() >= deadline {
                        tracing::info!(session = %id.0, "no conversation to bind; a restart starts fresh");
                        return;
                    }
                    std::thread::sleep(BIND_POLL);
                }
            });
        if let Err(err) = spawned {
            tracing::warn!(session = %id.0, %err, "could not start the conversation bind step");
        }
    }

    /// One poll of [`Self::bind_minted_conversation`]. `true` when it is over (bound, or refused
    /// for good), `false` to try again.
    fn try_bind(
        &self,
        id: SessionId,
        which: AiCli,
        config_dir: &Path,
        cwd: &Path,
        since: std::time::SystemTime,
    ) -> bool {
        // One binder at a time in the process: "exactly one candidate" and the write must not
        // interleave with another session's.
        static BINDING: Mutex<()> = Mutex::new(());
        BIND_POLLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let _one_at_a_time = BINDING
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let provider = which.provider();
        let peers: Vec<SessionId> = {
            let inner = self.lock();
            inner
                .catalog
                .workspace()
                .sessions
                .iter()
                .flat_map(|(project, sessions)| {
                    sessions
                        .iter()
                        .filter(|s| s.mode == TerminalMode::AiCli)
                        .filter(|s| s.provider == which && s.id != id)
                        .filter(|s| s.location.cwd(project) == cwd)
                        .filter(|s| inner.sessions.contains_key(&s.id))
                        .map(|s| s.id)
                })
                .collect()
        };
        if peers
            .iter()
            .any(|peer| !provider.has_recorded_conversation(config_dir, cwd, peer.0))
        {
            return false; // another running session here could own the conversation
        }
        let candidates = provider.new_conversations(config_dir, cwd, since);
        let Some(found) = micold_core::sessions::provider::sole_candidate(&candidates) else {
            return false;
        };
        match provider.bind(config_dir, id.0, found) {
            Ok(()) => tracing::info!(session = %id.0, "bound the session to its conversation"),
            Err(err) => tracing::warn!(session = %id.0, %err, "could not bind the conversation"),
        }
        true
    }

    /// Open the event-log tail for a session this daemon has just started (feature 026, T064 —
    /// FR-018, FR-019).
    ///
    /// Called from the `SessionStart` path after [`Self::start_session`] succeeds, and by nothing
    /// else. **That call site is the enforcement** of "only a supervised session is watched": a
    /// session discovered under FR-014 never reaches this code, so a project holding hundreds of
    /// them schedules no observation work at all (SC-006, SC-009).
    ///
    /// A no-op for a provider whose activity source is not `EventLog` — `claude` pushes to the
    /// loopback hook receiver instead, and that mechanism is untouched by this feature.
    ///
    /// Everything it needs comes from the session's own durable record, so nothing here re-decides
    /// which CLI a session runs. A failure to open the watch is logged and dropped: the session
    /// runs, its badge stays `Unknown`, and nothing else is affected — the same posture as a hook
    /// settings file that could not be written.
    ///
    /// **Blocking** (it resolves a config directory and registers a watch), so the caller runs it
    /// off the async runtime, alongside the spawn it follows.
    pub fn open_event_log_tail(self: &Arc<Self>, id: SessionId) {
        // The provider and cwd from the record, under the lock and nothing more.
        let Some((provider, cwd)) = ({
            let inner = self.lock();
            inner
                .catalog
                .workspace()
                .sessions
                .iter()
                .find_map(|(project, sessions)| {
                    sessions
                        .iter()
                        .find(|s| s.id == id)
                        .map(|s| (s.provider, s.location.cwd(project)))
                })
        }) else {
            return;
        };

        let provider = provider.provider();
        let Some(config_dir) = provider.config_dir() else {
            return;
        };
        // Each log-shaped source brings its own vocabulary. Pi's log is written by the component
        // this daemon injects at spawn (feature 029, FR-012c); with that component declined
        // (FR-012e) nothing writes it, so no watch is opened and the badge stays `Unknown`.
        let (path, map): (PathBuf, crate::sessions::event_log::LineMapper) = match provider
            .activity_source(&config_dir, &cwd, id.0)
        {
            ActivitySource::EventLog { path } => (path, crate::sessions::activity::copilot_event),
            ActivitySource::Extension { log } => {
                if !self.lock().catalog.pi_activity_component() {
                    return;
                }
                (log, crate::sessions::activity::pi_tail_event)
            }
            ActivitySource::Hooks | ActivitySource::None => return,
        };

        let state = Arc::clone(self);
        match crate::sessions::event_log::EventLogTail::open(path, map, move |event| {
            // A direct push, not a queued one: the badge moves as the line lands, and SC-005's
            // one-second budget is spent on the platform's notification latency rather than on a
            // cadence of ours.
            //
            // Announcing it is part of that, and the part this originally left out (T086): moving
            // the signal only changes what a *snapshot* would say, and no client takes one on its
            // own. Every other producer of this change pushes — the hook receiver on the same
            // `bool` (`hooks.rs`), `drain_signals` by returning it to the supervisor tick — and
            // there is no tick behind a watch, so without this the badge waited for an unrelated
            // broadcast. Guarded on the `bool` for the same reason they are: the event vocabulary
            // is full of lines that are deliberately no-ops, and a snapshot per line of
            // `events.jsonl` would be a broadcast storm for a badge that never moves.
            if state.note_activity(id, event) {
                state.broadcast_catalog();
            }
        }) {
            Ok(tail) => {
                if let Some(live) = self.lock().sessions.get_mut(&id) {
                    live.event_log = Some(tail);
                }
            }
            Err(err) => tracing::warn!(
                session = %id.0,
                %err,
                "could not watch the session's event log; activity will be Unknown"
            ),
        }
    }

    /// Remove a session (all its processes) from the live registry, returning **every** removed
    /// process handle so the caller can `kill()` them outside the lock. The removed [`LiveSession`]
    /// — whose `Proc` drops each kill+reader-join the PTYs — is dropped **outside** the state lock
    /// so that blocking teardown never stalls other clients (module invariant; mirrors
    /// `close_shell`).
    ///
    /// Returns all processes rather than just the primary (BUG-001) — see `remove_live_by_ids` for
    /// why `Drop` alone is not enough, and note that a session opened straight into Regular Terminal
    /// mode has no primary at all, so the old signature returned nothing for it.
    pub fn remove_session(&self, session: SessionId) -> Vec<Arc<PtySession>> {
        let removed = {
            let mut inner = self.lock();
            // The grants of a session that is gone are not kept (feature 039).
            inner.views.forget_session(session);
            inner.env_received.remove(&session);
            inner.binding_notices.remove(&session);
            inner.sessions.remove(&session)
        };
        // Its hook token and status-line relay file go with it (feature 490); a later start
        // prepares them afresh.
        if let Some(receiver) = self.hooks.get() {
            receiver.forget(session);
        }
        self.guards
            .lock()
            .expect("guards lock poisoned")
            .remove(&session);
        // A structured process is no PTY to hand back: it ends as the entry drops here, off the
        // lock (its `Drop` kills its tree).
        removed
            .map(|s| s.procs.values().filter_map(Proc::pty).cloned().collect())
            .unwrap_or_default()
    }

    /// Supervise every live session whose primary process has exited (US4, FR-005): apply the
    /// crash-loop policy to the catalog, respawn on `Restart`, and drop the live process on
    /// `Stop`/`GiveUp`. Runs on a timer regardless of whether any client is attached — the identity
    /// between attended and unattended handling is the whole point of this user story.
    ///
    /// Locking discipline (module invariant): the policy is applied and respawn plans gathered under
    /// the lock; the blocking PTY spawn and the old-process teardown happen **off** the lock.
    ///
    /// Each exited session is handled under its gate (041, R4), from before the policy is applied
    /// to the end of its drop or respawn, so a stop or a start of it waits for that and never meets
    /// it half done. The tick does not wait for a gate: it tries each one (`try_lock`, off the state
    /// lock), and a session whose stop or start is in flight is left untouched for the next tick,
    /// 250 ms later, which sees whatever that stop or start left. Returns
    /// the distinct projects whose catalog lifecycle changed, so the caller broadcasts one
    /// `CatalogChanged` per affected project.
    pub fn supervise_exited_sessions(&self) -> Vec<PathBuf> {
        self.supervise_exited_sessions_at(micold_core::platform::clock::now())
    }

    /// [`Self::supervise_exited_sessions`] with the tick's clock reading supplied, so the restart
    /// stability window (`RESTART_STABLE_AFTER`, `005` BUG-004) is tested with injected readings
    /// rather than ten-second sleeps. Every reading within one daemon must come from the same clock.
    pub fn supervise_exited_sessions_at(
        &self,
        now: micold_core::platform::clock::Uptime,
    ) -> Vec<PathBuf> {
        // Phase 1 — under the lock: classify exits, apply the policy, gather the follow-up work.
        let scrollback;
        let mut changed: Vec<PathBuf> = Vec::new();
        // Each with whether its primary is a covered terminal, whose history is carried (R4).
        let mut to_drop: Vec<(SessionId, bool)> = Vec::new();
        let mut dead_sessions: Vec<SessionId> = Vec::new();
        // Each with the dead process the policy was applied to.
        let mut to_respawn: Vec<(SessionId, PathBuf, TerminalMode, AiCli, Proc)> = Vec::new();
        // The Session error notices of this tick's give-ups, sent off the lock (feature 613, C13).
        let mut notices: Vec<(ClientId, DaemonMsg)> = Vec::new();
        // Phase 0: the gate of every session whose primary has exited, tried off the state lock.
        let dead: Vec<(SessionId, Arc<tokio::sync::Mutex<()>>)> = {
            let mut inner = self.lock();
            let waiting = self
                .deferred_respawns
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let ids: Vec<SessionId> = inner
                .sessions
                .iter()
                .filter(|(id, _)| !waiting.contains_key(id))
                .filter(|(_, live)| {
                    live.procs
                        .get(&SessionProcess::Primary)
                        .is_some_and(|proc| !proc.is_alive())
                })
                .map(|(id, _)| *id)
                .collect();
            ids.into_iter()
                .map(|id| (id, Arc::clone(inner.session_gates.entry(id).or_default())))
                .collect()
        };
        let mut gates: HashMap<SessionId, tokio::sync::OwnedMutexGuard<()>> = dead
            .into_iter()
            .filter_map(|(id, gate)| Some((id, gate.try_lock_owned().ok()?)))
            .collect();
        // A session whose CLI exited and whose conversation is gone is not restarted: `--resume`
        // would fail on it again and again (#1459). Asked off the state lock, it reads the disk.
        let gone: HashMap<SessionId, String> = {
            let exited: Vec<SessionId> = gates.keys().copied().collect();
            exited
                .into_iter()
                .filter_map(|id| Some((id, self.gone_conversation_reason(id)?)))
                .collect()
        };
        {
            let mut inner = self.lock();
            scrollback = inner.catalog.settings_wire().scrollback_lines;
            // Partition live primaries into those that have exited and those still alive. The alive
            // set is captured *before* this tick's respawns, so a process respawned this tick is not
            // in it; each carries the reading of its last respawn, for the survivor check below.
            let mut exited: Vec<(SessionId, ExitOutcome, Proc)> = Vec::new();
            let mut alive: Vec<(SessionId, Option<micold_core::platform::clock::Uptime>)> =
                Vec::new();
            for (id, live) in &inner.sessions {
                let Some(proc) = live.procs.get(&SessionProcess::Primary) else {
                    continue;
                };
                if proc.is_alive() {
                    alive.push((*id, live.respawned_at));
                } else if gates.contains_key(id) {
                    // A reaped-but-unclassifiable exit is treated as a crash so supervision still
                    // runs rather than the session lingering as a dead-but-alive entry.
                    exited.push((
                        *id,
                        proc.exit_outcome()
                            .unwrap_or_else(|| ExitOutcome::crashed("exit status not observed")),
                        proc.clone(),
                    ));
                }
                // Else its gate is not held: a stop or a start of it is in flight, or it exited
                // after the gates were tried. The next tick sees it.
            }
            for (id, outcome, dead) in exited {
                // Reported as the start refuses it, and settled like a stop: nothing counted.
                let outcome = match gone.get(&id) {
                    Some(_) if matches!(outcome, ExitOutcome::Crashed { .. }) => {
                        tracing::warn!(session = %id.0, "no recorded conversation to resume; not restarting");
                        dead_sessions.push(id);
                        ExitOutcome::Clean
                    }
                    _ => outcome,
                };
                match inner.catalog.supervise_session_exit(id, outcome) {
                    Some((project, SupervisionAction::Restart, cwd, mode, provider)) => {
                        // Session exit + restart-attempt event, with the reason (FR-045).
                        tracing::warn!(session = %id.0, reason = "unexpected exit", "session crashed; restarting");
                        // The unit ladder's backoff before the k-th resume (#2286 M9): 10 s, then
                        // 30 s; the third crash is the core's give-up. Not waited for here, so the
                        // tick keeps supervising other sessions.
                        let failure =
                            inner
                                .catalog
                                .workspace()
                                .find_session(id)
                                .map_or(1, |(_, s)| match s.lifecycle {
                                    SessionLifecycle::Restarting { attempts } => attempts,
                                    _ => 1,
                                });
                        let delay = if self
                            .respawn_backoff
                            .load(std::sync::atomic::Ordering::Relaxed)
                        {
                            std::time::Duration::from_secs(
                                u64::try_from(micold_core::coordination::unit_ladder::backoff(
                                    failure,
                                ))
                                .unwrap_or(0),
                            )
                        } else {
                            std::time::Duration::ZERO
                        };
                        changed.push(project);
                        self.deferred_respawns
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(id, (now.saturating_add(delay), cwd, mode, provider, dead));
                    }
                    Some((project, SupervisionAction::GiveUp, _, mode, _)) => {
                        tracing::error!(session = %id.0, reason = "crash loop", "session gave up after repeated crashes (Failed)");
                        changed.push(project.to_path_buf());
                        // `Ended` is absorbing and survives a respawn, so a session the CLI
                        // already reported ended (C8) had its one notice then (FR-007).
                        let already_ended = inner.sessions.get(&id).is_some_and(|live| {
                            matches!(live.activity.signal(), ActivitySignal::Ended { .. })
                        });
                        Self::note_ended(&mut inner, id, "crash loop");
                        // An error ending (feature 613, C7), unless the session had already ended.
                        if let Some(notice) = (!already_ended)
                            .then(|| Self::error_notice(&inner, &project, id))
                            .flatten()
                        {
                            notices.push(notice);
                        }
                        to_drop.push((id, mode == TerminalMode::AiCli));
                    }
                    Some((project, SupervisionAction::Stop, _, mode, _)) => {
                        tracing::info!(session = %id.0, reason = "clean exit", "session stopped");
                        changed.push(project.to_path_buf());
                        Self::note_ended(&mut inner, id, "clean exit");
                        to_drop.push((id, mode == TerminalMode::AiCli));
                    }
                    // Session already gone from the catalog (closed concurrently) — just reap the
                    // orphaned live entry, no catalog change to broadcast.
                    None => to_drop.push((id, false)),
                }
            }
            // Shell instances that have stopped since the last tick (`012` FR-008, BUG-003). They
            // are deliberately NOT removed from `procs` — the PTY holds the final screen the user
            // is still looking at — so nothing else marks the transition, and `overlay_live_summaries`
            // would go on reporting the same absence without ever announcing it. Announced once per
            // instance: the marker is what stops a dead shell re-broadcasting on every tick.
            let mut newly_dead: Vec<(SessionId, ShellInstanceId)> = Vec::new();
            for (id, live) in &inner.sessions {
                for (key, proc) in &live.procs {
                    if let SessionProcess::Shell(instance) = key {
                        if !proc.is_alive()
                            && !inner.announced_dead_shells.contains(&(*id, *instance))
                        {
                            newly_dead.push((*id, *instance));
                        }
                    }
                }
            }
            for (id, instance) in newly_dead {
                inner.announced_dead_shells.insert((id, instance));
                if let Some((project, _)) = inner.catalog.workspace().find_session(id) {
                    tracing::info!(session = %id.0, instance = instance.0, "shell instance exited");
                    changed.push(project.to_path_buf());
                }
            }
            // Survivors: a session still alive while marked `Restarting` is healthy again once its
            // respawn has stayed up for `RESTART_STABLE_AFTER` — reset it to `Running`, which clears
            // the crash-loop counter (closes the L5 gap). Not sooner: a respawn seen alive one tick
            // after spawning can still be a CLI failing a second into its startup, and resetting it
            // then restarted that forever (`005` BUG-004). A session never respawned has nothing to
            // wait out.
            for (id, respawned_at) in alive {
                let stable =
                    respawned_at.is_none_or(|at| now.saturating_sub(at) >= RESTART_STABLE_AFTER);
                if !stable {
                    continue;
                }
                if let Some(project) = inner.catalog.mark_running_if_restarting(id) {
                    tracing::info!(session = %id.0, reason = "restart survived", "session recovered; running");
                    changed.push(project.to_path_buf());
                }
            }
        }
        for (target, notice) in notices {
            self.send(target, notice);
        }
        // Phase 2 — off the lock: tear down stopped/failed processes (blocking kill+join in Drop).
        for (id, covered) in to_drop {
            let removed = {
                let mut inner = self.lock();
                // The grants of a session that is gone are not kept (feature 039).
                inner.views.forget_session(id);
                inner.env_received.remove(&id);
                inner.binding_notices.remove(&id);
                inner.sessions.remove(&id)
            };
            self.end_processes(id, removed, covered);
            gates.remove(&id);
        }
        // FR-008a (BUG-1795): a session whose conversation is gone is removed once its processes
        // are torn down, so the row does not outlive its refusal.
        for id in dead_sessions {
            if let Some(project) = self.remove_dead_session(id) {
                changed.push(project);
            }
        }
        // The respawns whose backoff has run out (#2286 M9).
        {
            let mut waiting = self
                .deferred_respawns
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let due: Vec<SessionId> = waiting
                .iter()
                .filter(|(_, (at, ..))| *at <= now)
                .map(|(id, _)| *id)
                .collect();
            for id in due {
                if let Some((_, cwd, mode, provider, dead)) = waiting.remove(&id) {
                    to_respawn.push((id, cwd, mode, provider, dead));
                }
            }
        }
        // Phase 3 — off the lock: respawn restart-eligible sessions.
        for (id, cwd, mode, provider, dead) in to_respawn {
            self.respawn_primary(id, cwd, mode, provider, scrollback, now, &dead);
            gates.remove(&id);
        }
        changed.sort();
        changed.dedup();
        changed
    }

    /// End a session's activity FSM and keep its verdict past the live entry (`010` BUG-018).
    ///
    /// Called from the two supervision outcomes that stop a session for good — a clean exit and a
    /// crash-loop give-up — immediately before the live entry is dropped, and given the same one-word
    /// `reason` the tick logs there, so the badge and the log agree about what happened. The
    /// detailed sentence for a give-up is not duplicated here: it lives on
    /// [`SessionLifecycle::Failed`], which the client already reads (BUG-017), and two copies of one
    /// sentence are two things that can disagree.
    ///
    /// The FSM is still the producer — this applies [`ActivityEvent::Ended`] to it and keeps what
    /// it returns, so `Ended`'s absorbing rule decides the result rather than this function.
    fn note_ended(inner: &mut Inner, id: SessionId, reason: &str) {
        let Some(live) = inner.sessions.get_mut(&id) else {
            return;
        };
        live.activity.apply(ActivityEvent::Ended {
            reason: reason.to_string(),
            error: false,
        });
        live.state_since = unix_secs();
        let signal = live.activity.signal().clone();
        inner.ended.insert(id, signal);
    }

    /// The **Session error** notice for an error ending of `session` of `project` (feature 613,
    /// C13), and the one window it goes to: `Views::error_notice_target`, as a reveal reaches one
    /// window. `None`, and nothing kept, when the kind does not notify, the session is in view in
    /// a window, or no window is connected (FR-007). Neither `attention_seq` nor unread changes.
    fn error_notice(
        inner: &Inner,
        project: &Path,
        session: SessionId,
    ) -> Option<(ClientId, DaemonMsg)> {
        if !inner.catalog.notify(NotificationKind::SessionError) || inner.views.is_in_view(session)
        {
            return None;
        }
        let target = inner.views.error_notice_target()?;
        Some((
            target,
            DaemonMsg::SessionErrorNotice {
                project: project.to_path_buf(),
                session,
            },
        ))
    }

    /// Fold a hook body into the session's [`HookActivity`]; `true` when it changed (feature 813,
    /// W2). Only that session's live entry is touched.
    pub fn note_hook_activity(&self, session: SessionId, body: &serde_json::Value) -> bool {
        self.lock()
            .sessions
            .get_mut(&session)
            .is_some_and(|live| live.hook_activity.apply(body))
    }

    /// Apply an activity [`ActivityEvent`] to a live session's FSM (US2, T046). Returns `true` if the
    /// derived signal changed, so the caller can push a `CatalogChanged` reflecting the new badge.
    /// A no-op (returns `false`) for an unknown/not-live session — a hook for a session the daemon is
    /// not hosting reports nothing, matching invariant H1 (never invent state).
    ///
    /// It also re-arms the live name lookup (`name_stale`): on any signal change, and on a
    /// `UserPromptSubmit` hook **whether or not the signal changed** (feature 032, FR-010, C6.3c).
    /// The unconditional case is not belt-and-braces. `SpinnerObserved` can only move the FSM from
    /// `Unknown` to `Working`, so a CLI that draws a spinner while it starts up spends that one
    /// transition before the user has typed anything; the prompt hook then finds the session already
    /// `Working` and changes nothing, and re-arming on a change alone would leave the first turn
    /// unread until the closing `Stop`. The prompt is the event that wrote the turn, and it fires
    /// at most once per turn, so the bound SC-006 rests on is unmoved.
    pub fn note_activity(&self, session: SessionId, event: ActivityEvent) -> bool {
        if matches!(event, ActivityEvent::ReadyForInput) {
            self.mark_ready_for_input(session);
            return false;
        }
        let mut guard = self.lock();
        // A structured session's turn is the daemon's own reading (#941 FR-011, research R5): the
        // CLI's prompt and stop hooks would only say it later, or wrongly.
        let structured_turn_hook = matches!(
            event,
            ActivityEvent::Hook(HookKind::UserPromptSubmit | HookKind::Stop)
        ) && Self::kind_of(&guard, session)
            == Some(SessionKind::Structured);
        if structured_turn_hook {
            return false;
        }
        let (changed, notice) = Self::apply_activity(&mut guard, session, event);
        drop(guard);
        if let Some((target, notice)) = notice {
            self.send(target, notice);
        }
        changed
    }

    /// [`Self::note_activity`]'s change, under the state lock: whether the signal (or the pause)
    /// changed, and the error notice to send one window off the lock.
    fn apply_activity(
        inner: &mut Inner,
        session: SessionId,
        event: ActivityEvent,
    ) -> (bool, Option<(ClientId, DaemonMsg)>) {
        let threshold = inner.effective_long_task_threshold();
        let turn_now = inner.turn_now();
        let Some(live) = inner.sessions.get_mut(&session) else {
            return (false, None);
        };
        let first_turn_evidence = matches!(
            event,
            ActivityEvent::Hook(HookKind::UserPromptSubmit) | ActivityEvent::TurnBegan
        );
        let reported_error = matches!(event, ActivityEvent::Ended { error: true, .. });
        // Not `Ended`: a process that goes in the middle of a turn is the cut itself.
        let turn_open = match event {
            ActivityEvent::Hook(HookKind::UserPromptSubmit) | ActivityEvent::TurnBegan => {
                Some(true)
            }
            ActivityEvent::Hook(HookKind::Stop) | ActivityEvent::TurnEnded => Some(false),
            _ => None,
        };
        let before = live.activity.signal().clone();
        let event_for_turn = event.clone();
        live.activity.apply(event);
        let changed = live.activity.signal() != &before;
        let paused_before = live.turn.paused_on_user();
        live.name_stale |= changed || first_turn_evidence;
        // The turn clock sees every event, before the attention event is decided (feature 613,
        // C2); its kind is used only if the session began waiting just now.
        let kind = turn_change(&event_for_turn, changed)
            .and_then(|change| live.turn.change(change, turn_now, threshold));
        // A change of the paused flag alone is a change the windows must see (feature 905, W3):
        // a `Stop` after a permission stop leaves the signal `AwaitingInput` but ends the pause.
        let paused_changed = live.turn.paused_on_user() != paused_before;
        if changed {
            live.last_active = micold_core::platform::clock::now();
        }
        if changed || paused_changed {
            live.state_since = unix_secs();
        }
        // An attention event (feature 039, FR-001, FR-004): the session came to await input from
        // another signal while no window had it in view. Counted here, by the service, so it is
        // counted with no window open as well (FR-008).
        let began_waiting = before != ActivitySignal::AwaitingInput
            && live.activity.signal() == &ActivitySignal::AwaitingInput;
        if began_waiting
            && !inner.views.is_in_view(session)
            && inner.catalog.mark_attention(session)
        {
            inner.attention_unsaved = true;
            // While the event's kind does not notify the event is used up here, so that no
            // window is granted it after it is turned on (W4.2, FR-027; feature 613, C10).
            // `unread` was set above either way (FR-017, FR-018). Every path into awaiting input
            // returns a kind; should one not, the event is `TurnFinished` (C3).
            if let Some(seq) = inner.catalog.attention_seq(session) {
                let kind = kind.unwrap_or(NotificationKind::TurnFinished);
                let notify = inner.catalog.notify(kind);
                inner.views.note_event(session, seq, kind, notify);
            }
        }
        // Written now, not with the next tick: a stale value would report a worker that had
        // finished as cut off by a restart, or miss one that was (BUG-2995).
        if turn_open.is_some_and(|open| inner.catalog.note_turn(session, open)) {
            inner.write_soon();
        }
        // An error ending (feature 613, C8): the CLI reported an error, and the session had not
        // already ended. Sent to one window under the lock, as the grant above is decided.
        let notice = if reported_error && !matches!(before, ActivitySignal::Ended { .. }) {
            inner
                .catalog
                .workspace()
                .find_session(session)
                .and_then(|(project, _)| Self::error_notice(inner, project, session))
        } else {
            None
        };
        (changed || paused_changed, notice)
    }

    /// Record a provider-native agent report against its origin `session` (feature 552, FR-004).
    /// Returns `true` when the recorded runs changed, so the caller broadcasts the catalog. A
    /// report for a session the catalog does not hold records nothing (FR-008).
    ///
    /// **Never reaches the activity state machine** (FR-007): a sub-agent finishing is not the end
    /// of the origin's turn, so `note_activity` is not called. The change is written by
    /// [`Self::persist_attention`], at once ([`Self::write_wanted`]).
    pub fn note_agent_signal(
        &self,
        session: SessionId,
        signal: micold_core::sessions::agent_run::AgentSignal,
    ) -> bool {
        let mut guard = self.lock();
        let inner = &mut *guard;
        let changed = inner.catalog.record_agent_signal(session, signal);
        if changed {
            // A run that is running is an open turn when a restart cuts it off (BUG-2995).
            inner.write_soon();
        }
        changed
    }

    /// Record that `session`'s CLI is ready for its first prompt (feature 034, FR-017). A no-op for
    /// a session that is not live.
    pub fn mark_ready_for_input(&self, session: SessionId) {
        if let Some(live) = self.lock().sessions.get(&session) {
            live.ready.send_replace(true);
        }
    }

    /// Wait until `session`'s CLI is ready for its first prompt, or until `deadline` (feature 034,
    /// FR-017, research R12). `true` when it became ready in time.
    ///
    /// Each CLI names its own signal ([`InputReadiness`]): Pi's `session_start` event. Where that
    /// signal cannot arrive — the Pi component is declined — and for a CLI with no signal at all
    /// (Claude Code, Copilot), the session is ready once its terminal has produced output and then
    /// been quiet for [`SETTLE_AFTER`].
    ///
    /// [`InputReadiness`]: micold_core::sessions::provider::InputReadiness
    /// [`SETTLE_AFTER`]: micold_core::platform::mcp::submission::SETTLE_AFTER
    pub async fn wait_ready_for_input(
        self: &Arc<Self>,
        session: SessionId,
        deadline: tokio::time::Instant,
    ) -> bool {
        use micold_core::sessions::provider::InputReadiness;
        let (provider, signal) = {
            let inner = self.lock();
            let Some(live) = inner.sessions.get(&session) else {
                return false;
            };
            let provider = inner
                .catalog
                .workspace()
                .sessions
                .values()
                .flatten()
                .find(|s| s.id == session)
                .map(|s| s.provider);
            (provider, live.ready.subscribe())
        };
        let Some(provider) = provider else {
            return false;
        };
        let signalled = match provider.provider().input_readiness() {
            InputReadiness::ExtensionEvent(_) => self.lock().catalog.pi_activity_component(),
            InputReadiness::OutputSettled => false,
        };
        if signalled {
            // The event, or the output-settled rule should the event never reach the service (its
            // log tail failed to open, or the line came before the tail did): whichever is first.
            let mut signal = signal;
            let event = async move { signal.wait_for(|ready| *ready).await.is_ok() };
            let settled = self.wait_output_settled(session, deadline);
            tokio::pin!(event, settled);
            tokio::time::timeout_at(deadline, async {
                tokio::select! {
                    true = &mut event => true,
                    ready = &mut settled => ready,
                }
            })
            .await
            .unwrap_or(false)
        } else {
            self.wait_output_settled(session, deadline).await
        }
    }

    /// The output-settled rule over `session`'s primary terminal, sampled every 100 ms.
    async fn wait_output_settled(
        &self,
        session: SessionId,
        deadline: tokio::time::Instant,
    ) -> bool {
        use micold_core::platform::mcp::submission::OutputSettled;
        const SAMPLE: std::time::Duration = std::time::Duration::from_millis(100);
        let mut rule = OutputSettled::new();
        let mut seen = 0;
        loop {
            let Some(pty) = self.primary_pty(session) else {
                return false;
            };
            let now = micold_core::platform::clock::now();
            let count = pty.signals().output_count();
            if count != seen {
                seen = count;
                rule.output(now);
            }
            if rule.is_ready(now) {
                return true;
            }
            if tokio::time::Instant::now() + SAMPLE > deadline {
                return false;
            }
            tokio::time::sleep(SAMPLE).await;
        }
    }

    /// Drain each live session's out-of-band terminal signals into runtime state (US2, T046/T047):
    /// the latest OSC-0 title (debounced against `last_title`) and the braille-spinner edge (fed to
    /// the FSM as Working-only evidence, H1a).
    ///
    /// Cheap and lock-only — it reads atomics/`Mutex<Option<String>>` already populated by the
    /// reader thread, never blocking I/O. **That is why it returns the name changes instead of
    /// recording them** (feature 029, research R2): the supervisor calls this directly on its async
    /// task, and persisting a name means writing a project's state file, which is blocking I/O and
    /// does not belong on the async runtime — let alone on the 250 ms tick path while the state
    /// lock is held. The write is the caller's job, in its own `spawn_blocking` hop, and only when
    /// there is something to write. See [`Self::record_observed_names`].
    ///
    /// It has one other effect, and it is on runtime state rather than on disk: an activity change
    /// it makes here **re-arms the live name lookup** (`name_stale`), exactly as
    /// [`Self::note_activity`] does for a hook, so the next supervisor pass reads the conversation
    /// of a session the spinner has just shown to be working (feature 032, FR-010, C6.3b).
    pub fn drain_signals(&self) -> DrainedSignals {
        let mut out = DrainedSignals::default();
        let mut guard = self.lock();
        let inner = &mut *guard;
        let workspace = inner.catalog.workspace();
        let threshold = inner.effective_long_task_threshold();
        let turn_now = inner.turn_now();
        for (id, live) in inner.sessions.iter_mut() {
            // Any process of the session may copy: the primary or a shell tab (#1720).
            for proc in live.procs.values() {
                if let Some(text) = proc.pty().and_then(|pty| pty.signals().take_clipboard()) {
                    out.clipboard.push((*id, text));
                }
            }
            // The name comes from the conversation, so from the AI CLI and nothing else (feature
            // 029, FR-011): the `Primary` of an `AiCli` session. A shell tab is attached to the
            // same session but titles itself `user@host: ~/dir`, and a Regular Terminal session's
            // primary *is* a shell — neither has a conversation to name. And only the part of the
            // title the CLI means as the name counts: not its product name, not its decoration
            // (FR-004). Nor the title a Windows console gives itself, its executable's path.
            let title = workspace
                .find_session(*id)
                .filter(|(_, session)| session.mode == TerminalMode::AiCli)
                .and_then(|(project, session)| {
                    let proc = live.procs.get(&SessionProcess::Primary)?;
                    let title = proc.pty()?.signals().title()?;
                    if crate::sessions::activity::is_console_default_title(&title) {
                        return None;
                    }
                    session
                        .provider
                        .provider()
                        .name_in_terminal_title(&title, &session.location.cwd(project))
                });
            // The title is read before the spinner is taken, not after: the terminal stores a
            // title's spinner edge before the title itself, so a drain that sees a title also
            // takes the spinner that came with it. Taken first, a title landing in between was
            // reported here while its spinner waited for the next drain (feature 613 CI flake on
            // `a_copilot_session_is_watched_by_its_event_log…`).
            // A spinner glyph seen since the last drain is positive `Working` evidence.
            if let Some(proc) = live.procs.get(&live.attached) {
                if proc.pty().is_some_and(|pty| pty.signals().take_spinner()) {
                    let before = live.activity.signal().clone();
                    live.activity.apply(ActivityEvent::SpinnerObserved);
                    if live.activity.signal() != &before {
                        out.changed = true;
                        // A spinner that lifted the signal is the turn's work (feature 613,
                        // data-model "Mapping"): the turn clock starts here when no hook did.
                        if let Some(change) = turn_change(&ActivityEvent::SpinnerObserved, true) {
                            live.turn.change(change, turn_now, threshold);
                        }
                        // An activity change here re-arms the live name lookup, exactly as
                        // `note_activity` does for a hook (feature 032, FR-010, C6.3b, research
                        // R9). Without it, a spinner drained *before* the `UserPromptSubmit` hook
                        // leaves the hook with nothing to change, and the session's first turn
                        // waits for the end of the turn to be read — well outside the minute US3
                        // promises.
                        live.name_stale = true;
                        live.last_active = micold_core::platform::clock::now();
                        live.state_since = unix_secs();
                    }
                }
            }
            // Debounced: only a real change is a push — and only a real change is a durable
            // write. A spinner cycling through glyph frames on an otherwise stable title produces
            // one change here, not thirty, because the glyph was stripped before the title
            // reached `signals`.
            if title != live.last_title {
                if let Some(name) = title.as_deref() {
                    out.names.push((*id, name.to_string()));
                }
                live.last_title = title;
                out.changed = true;
            }
        }
        out
    }

    /// Record the names [`Self::drain_signals`] observed, durably (feature 029, FR-003).
    ///
    /// **Blocking**: each write persists a project's state file, so this runs in the supervisor's
    /// `spawn_blocking` hop and never on the async runtime.
    ///
    /// A failed write is logged and the rest of the batch continues — one session's bad write does
    /// not abandon the others — and nothing is surfaced to the client. That is deliberate and is
    /// what FR-009 asks for: the label is already updated in memory, so the user sees the right
    /// name either way, and a read-only data directory is not a session failure. `WireLifecycle::
    /// Failed` is about the session's *process*. It is the same posture `adopt_discovered_sessions`
    /// takes, for the same reason.
    pub fn record_observed_names(&self, changes: &[(SessionId, String)]) {
        if changes.is_empty() {
            return;
        }
        let mut inner = self.lock();
        for (id, name) in changes {
            if let Err(err) = inner.catalog.record_session_name(*id, name) {
                tracing::warn!(
                    session = %id.0,
                    %err,
                    "could not persist the session's name; it is still shown"
                );
            }
        }
    }

    /// Whether `id`'s primary is a covered terminal: the AI CLI of an `AiCli` session. Nothing else
    /// is captured, carried or seeded (FR-014, data-model §6).
    fn covered(inner: &Inner, id: SessionId) -> bool {
        inner
            .catalog
            .workspace()
            .find_session(id)
            .is_some_and(|(_, session)| session.mode == TerminalMode::AiCli)
    }

    /// Data-model §6's order at the end of a covered process, once its `Arc` is out of the state:
    /// tear it down off the state lock, so every byte it wrote has reached the `Term`, then capture
    /// the history and carry it to the session's next start. The caller holds the session's gate
    /// across this and whatever it does next (reply, spawn), so no start runs meanwhile.
    ///
    /// Not kept for a session that was removed meanwhile: a removal takes no gate, and clears
    /// `carried` for good (`remove_live_by_ids`).
    ///
    /// The snapshot is then saved, off the state lock and before this returns, so before the
    /// caller releases the gate: the file of a process end is whole on disk before the session's
    /// next start, and before the stop is answered. Every caller is on a blocking thread already
    /// (the teardown above waits), which is where the write belongs.
    fn carry_history(&self, id: SessionId, pty: &PtySession) {
        pty.teardown(TEARDOWN_WAIT);
        self.mask_session_files(id);
        let snapshot = Arc::new(history::capture(&pty.term().lock()));
        let kept = {
            let mut inner = self.lock();
            let kept = inner
                .catalog
                .workspace()
                .find_session(id)
                .is_some_and(|(_, session)| !session.archived);
            if kept {
                inner.carried.insert(id, Arc::clone(&snapshot));
            }
            kept
        };
        if kept {
            self.save_history(id, &snapshot);
        }
    }

    /// `store.save`, with the one warning for a store that skipped it for want of its directory.
    fn save_to_store(
        &self,
        store: &micold_core::sessions::terminal_history::HistoryStore,
        id: SessionId,
        snapshot: &micold_core::sessions::terminal_history::HistorySnapshot,
    ) -> std::io::Result<micold_core::sessions::terminal_history::SaveOutcome> {
        let mask = self.secrets.mask();
        let outcome = if mask.is_empty() {
            store.save(id, snapshot)
        } else {
            let mut masked = snapshot.clone();
            for line in &mut masked.lines {
                line.text = mask.apply(&line.text).into_owned();
            }
            store.save(id, &masked)
        };
        self.note_missing_directory(&outcome);
        outcome
    }

    /// The one warning for a save the store skipped for want of its directory (research R15).
    fn note_missing_directory(
        &self,
        outcome: &std::io::Result<micold_core::sessions::terminal_history::SaveOutcome>,
    ) {
        use micold_core::sessions::terminal_history::{SaveOutcome, SkipReason};
        if matches!(outcome, Ok(SaveOutcome::Skipped(SkipReason::NoDirectory)))
            && history::first_missing_directory(&self.history_directory_warned)
        {
            history::warn_directory_missing();
        }
    }

    /// Write `id`'s history to its file. **Blocking**, and never under the state lock. A save
    /// that fails is one warning and nothing else: the history stays carried in memory (FR-007).
    /// A save the store skips (no directory in a container, R15) is not a failure.
    fn save_history(
        &self,
        id: SessionId,
        snapshot: &micold_core::sessions::terminal_history::HistorySnapshot,
    ) {
        let Some(store) = self.history_store.get() else {
            return;
        };
        if let Err(err) = self.save_to_store(store, id, snapshot) {
            tracing::warn!(session = %id.0, reason = %err, "terminal history was not saved");
        }
    }

    /// The covered live terminals: the AI CLI of each live `AiCli` session (FR-014).
    pub(crate) fn covered_live_terminals(&self) -> Vec<(SessionId, Arc<PtySession>)> {
        let inner = self.lock();
        inner
            .sessions
            .iter()
            .filter(|(id, _)| Self::covered(&inner, **id))
            .filter_map(|(id, live)| {
                live.procs
                    .get(&SessionProcess::Primary)
                    .and_then(Proc::pty)
                    .map(|pty| (*id, Arc::clone(pty)))
            })
            .collect()
    }

    /// Save the history of every covered running terminal that is due at `now` (FR-003, FR-004,
    /// research R6), one at a time. **Blocking**: it takes each session's gate and writes a file,
    /// so the saver task runs it on the blocking pool. The state lock is never held while writing.
    ///
    /// The gate is held from the check that the process is still the live one until the write is
    /// done, so a stop or a process end, which save the final history under the same gate, never
    /// has an older save land after theirs.
    pub fn save_due_at(&self, now: Instant) {
        let Some(store) = self.history_store.get() else {
            return;
        };
        if self
            .saver
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retry_due(now)
        {
            self.log_undeleted(&store.retry_deletions());
        }
        // Nothing is captured while saving is off; turned on, every terminal is marked due.
        if !store.enabled() {
            return;
        }
        self.save_event_streams_due(store, now);
        let terminals = self.covered_live_terminals();
        let due = self
            .saver
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .due(now, &terminals);
        for (id, pty) in due {
            let _gate = self.hold_gate(id);
            if !self
                .primary_pty(id)
                .is_some_and(|live| Arc::ptr_eq(&live, &pty))
            {
                continue;
            }
            // Read before the capture: output that lands between them is saved again later.
            let count = pty.signals().output_count();
            let snapshot = history::capture(&pty.term().lock());
            let result = self.save_to_store(store, id, &snapshot);
            let mut saver = self
                .saver
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            match result {
                Ok(_) => saver.saved(id, now, count),
                Err(err) => {
                    let reason = err.to_string();
                    if saver.failed(id, now, &reason) {
                        tracing::warn!(session = %id.0, %reason, "terminal history was not saved");
                    }
                }
            }
        }
    }

    /// Save `pty`'s terminal for the orderly stop (FR-002), unless the last save already holds all of
    /// its output (FR-004). **Blocking**, under the session's gate like [`Self::save_due_at`], so a
    /// periodic save never lands after it. A failure is one warning, once per reason (FR-007).
    pub(crate) fn save_final(&self, id: SessionId, pty: &Arc<PtySession>) {
        let Some(store) = self.history_store.get() else {
            return;
        };
        if !store.enabled() {
            return;
        }
        let _gate = self.hold_gate(id);
        if !self
            .primary_pty(id)
            .is_some_and(|live| Arc::ptr_eq(&live, pty))
        {
            return;
        }
        let count = pty.signals().output_count();
        if !self
            .saver
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .unsaved(id, pty, count)
        {
            return;
        }
        let snapshot = history::capture(&pty.term().lock());
        let result = self.save_to_store(store, id, &snapshot);
        let mut saver = self
            .saver
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match result {
            Ok(_) => saver.saved(id, Instant::now(), count),
            Err(err) => {
                let reason = err.to_string();
                if saver.failed(id, Instant::now(), &reason) {
                    tracing::warn!(session = %id.0, %reason, "terminal history was not saved");
                }
            }
        }
    }

    /// The seed for `id`'s next start, by data-model §6's table, and the carried entry it came
    /// from, which the start takes only once it has succeeded. The caller holds the session's
    /// gate, so the capture and the save of its last process are not still under way.
    ///
    /// A carried history decides alone, with lines or without: the file is read only when nothing
    /// is carried, which is the first start of the session in this service run. That read is
    /// **blocking** and off the state lock; every caller is on a blocking thread.
    fn start_seed(
        &self,
        id: SessionId,
    ) -> (
        Seed,
        Option<Arc<micold_core::sessions::terminal_history::HistorySnapshot>>,
    ) {
        let carried = self.lock().carried.get(&id).cloned();
        // The copy is made off the lock: a history can hold up to the scrollback limit of lines.
        match carried {
            Some(snapshot) if !snapshot.is_empty() => (
                Seed::History {
                    snapshot: (*snapshot).clone(),
                    at: micold_core::platform::local_time::LocalTime::now(),
                },
                Some(snapshot),
            ),
            Some(_) => (Seed::None, None),
            None => (self.saved_seed(id), None),
        }
    }

    /// The seed from `id`'s saved history. A file that cannot be read is skipped with one warning
    /// and the session starts as one with no saved history, but for a notice line (FR-016, FR-017).
    fn saved_seed(&self, id: SessionId) -> Seed {
        use micold_core::sessions::terminal_history::LoadOutcome;
        let Some(store) = self.history_store.get() else {
            return Seed::None;
        };
        match store.load(id) {
            LoadOutcome::History(snapshot) if !snapshot.is_empty() => Seed::History {
                snapshot,
                at: micold_core::platform::local_time::LocalTime::now(),
            },
            LoadOutcome::History(_) | LoadOutcome::None => Seed::None,
            LoadOutcome::Damaged(reason) => {
                tracing::warn!(
                    session = %id.0,
                    %reason,
                    "saved terminal history could not be read; starting without it"
                );
                self.saver
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .started_damaged(id);
                Seed::Notice
            }
        }
    }

    /// A start that succeeded with the history `seeded` takes it out of `carried`, unless a newer
    /// history replaced it meanwhile.
    fn take_carried(
        carried: &mut HashMap<
            SessionId,
            Arc<micold_core::sessions::terminal_history::HistorySnapshot>,
        >,
        id: SessionId,
        seeded: Option<&Arc<micold_core::sessions::terminal_history::HistorySnapshot>>,
    ) {
        let Some(seeded) = seeded else { return };
        if carried
            .get(&id)
            .is_some_and(|entry| Arc::ptr_eq(entry, seeded))
        {
            carried.remove(&id);
        }
    }

    /// Whether supervision is restarting session `id` after a crash (#2061 T061): a terminal
    /// reader of its primary waits for the respawn rather than reporting an end.
    pub fn is_restarting(&self, id: SessionId) -> bool {
        self.lock()
            .catalog
            .workspace()
            .find_session(id)
            .is_some_and(|(_, s)| matches!(s.lifecycle, SessionLifecycle::Restarting { .. }))
    }

    /// Respawn a session's primary process after a crash and swap it into the live registry. The
    /// session stays `Restarting { attempts }` — the policy set that, and only an explicit healthy
    /// signal clears it — so a process that dies again right away keeps advancing toward `Failed`.
    ///
    /// On a spawn *failure* (the binary is gone, or the working directory is — `010` BUG-012), the
    /// dead entry is left exactly where it is. That is not an oversight: `supervise_exited_sessions`
    /// classifies by `pty.is_alive()` over the live registry, so a dead primary left in place is
    /// re-observed by the very next tick and counted like any other crash, once per tick, until the
    /// budget runs out and the give-up path drops it *and* announces the change. Counting the
    /// failure here instead and dropping the entry — which this did until `010` BUG-024 — took the
    /// session out of the only collection anything walks, stranding it at `Restarting` with no
    /// process behind it for the life of the daemon.
    ///
    /// The tick holds the session's gate from before the policy was applied to `dead` until this
    /// returns, so no stop and no start of the session runs in between. A removal takes no gate:
    /// when `dead` is no longer the session's primary, this does nothing.
    #[allow(clippy::too_many_arguments)]
    fn respawn_primary(
        &self,
        id: SessionId,
        cwd: PathBuf,
        mode: TerminalMode,
        provider: AiCli,
        scrollback: usize,
        now: micold_core::platform::clock::Uptime,
        dead: &Proc,
    ) {
        if !self.is_primary(id, dead) {
            return;
        }
        // The viewer's pane did not change size because the process died — come back at the size the
        // session was last given, not at the seed (FR-020a, `006` SC-011).
        let size = self.desired_size(id);
        let mut seeded = None;
        // BUG-2626: the task an agent shared into this worktree, when a restart ended it.
        self.restore_shared_task(id, true);
        // The allowlisted names the respawned session gets, as `start_session` records (FR-047).
        let received = self.env_received_for(&cwd);
        let spawned = match mode {
            TerminalMode::AiCli => {
                // The record as it is now: a model chosen since the last start is launched with.
                let (resume_handle, model, effort) = self.launch_identity(id).unwrap_or((
                    id.0,
                    ModelChoice::Default,
                    EffortChoice::Default,
                ));
                // Resolved once, then fed to both `effort` and `model` — see the start path's
                // comment above the same two lines for why the order matters (#1532).
                let effective_model = self.effective_model_for(provider, model);
                let effort = self.launch_effort(id, &effective_model, &effort);
                let mut spec = LaunchSpec {
                    env: self.ai_cli_env_for(&cwd, provider),
                    cwd,
                    session_id: id.0,
                    resume_handle,
                    provider,
                    mode: LaunchMode::Resume,
                    model: effective_model,
                    effort,
                    cli_args: self.ai_cli_args_for(provider),
                };
                let kind = match dead {
                    Proc::Pty { .. } => SessionKind::Terminal,
                    Proc::Structured(_) => SessionKind::Structured,
                };
                let extra = self.ai_cli_extra(id, &mut spec, true, kind);
                self.mask_session_files(id);
                match dead {
                    Proc::Pty { pty, .. } => {
                        // The dead process's history first, whole, then the seed from it (R4).
                        self.carry_history(id, pty);
                        let (seed, from) = self.start_seed(id);
                        seeded = from;
                        PtySession::spawn_ai_cli(
                            id,
                            &spec,
                            scrollback,
                            size,
                            &extra,
                            &self.terminal_colors,
                            seed,
                        )
                        .map(|pty| new_proc(Arc::new(pty), id))
                    }
                    // Its events are kept in its stream, which the new process continues; the
                    // dead process's are saved first, once its readers are joined.
                    Proc::Structured(child) => {
                        child.teardown(TEARDOWN_WAIT);
                        self.save_events_final(id);
                        self.spawn_structured(id, &spec, &extra)
                    }
                }
            }
            TerminalMode::Regular => PtySession::spawn_shell(
                id,
                &cwd,
                &self.shell_env_for(&cwd),
                scrollback,
                size,
                &self.terminal_colors,
            )
            .map(|pty| new_proc(Arc::new(pty), id)),
        };
        match spawned {
            Ok(session) => {
                self.lock().env_received.insert(id, received);
                // Swap in the fresh process; the old (dead) one is dropped off the lock. The session
                // stays `Restarting { attempts }` (set by the policy) — it is NOT reset to `Running`
                // here, so a process that crashes again right after respawn keeps advancing the
                // crash-loop counter toward `Failed`. `now` is recorded as the respawn's reading:
                // the tick resets the counter only once the process has outlived
                // `RESTART_STABLE_AFTER` from it (`005` BUG-004).
                let _old = self.swap_primary(id, session, now, dead, seeded.as_ref());
            }
            Err(_) => {
                // Couldn't even respawn. Leave the dead primary in the registry: the next tick sees
                // a session whose process is not alive, which is precisely the case supervision is
                // written for, and counts one crash for it like any other. Removing it here would
                // be the last anything ever heard of this session (BUG-024).
            }
        }
    }

    /// Whether `provider` has lost the conversation `handle` of the session in `cwd`: a provider
    /// that assigns its own ids, and a recorded conversation that is not there. An unresolvable
    /// config directory is ignorance, not evidence of absence, so it is not "gone". Reads the disk.
    fn conversation_gone(
        provider: &dyn micold_core::sessions::provider::AiCliProvider,
        cwd: &Path,
        handle: uuid::Uuid,
    ) -> bool {
        provider.identity() == ConversationIdentity::AppAssigned
            && provider
                .config_dir()
                .is_some_and(|config| !provider.has_recorded_conversation(&config, cwd, handle))
    }

    /// The sentence for a session whose exited CLI would be resumed again but whose conversation
    /// is gone (#1459), or `None` when it is there, when its run did not start by resuming, or is not an AI-CLI session of a provider that
    /// assigns its own ids. Known before any respawn, so it never reaches the crash-loop counter.
    /// **Blocking**: stats the transcript.
    fn gone_conversation_reason(&self, id: SessionId) -> Option<String> {
        let (cli, cwd, handle) = {
            let inner = self.lock();
            if !inner.resumed.contains(&id) {
                return None;
            }
            let (project, s) = inner.catalog.workspace().find_session(id)?;
            (s.mode == TerminalMode::AiCli)
                .then(|| (s.provider, s.location.cwd(project), s.resume_handle()))?
        };
        let provider = cli.provider();
        Self::conversation_gone(provider, &cwd, handle).then(|| conversation_gone_text(provider))
    }

    /// Whether `process` is `id`'s primary process right now.
    fn is_primary(&self, id: SessionId, process: &Proc) -> bool {
        self.lock()
            .sessions
            .get(&id)
            .and_then(|live| live.procs.get(&SessionProcess::Primary))
            .is_some_and(|proc| proc.same(process))
    }

    /// Replace a session's `Primary` process `dead` with `session`, returning the displaced [`Proc`]
    /// so the caller drops it **off** the lock. If the session vanished meanwhile (closed
    /// concurrently), or its primary is no longer `dead`, the freshly-spawned process is torn down
    /// off the lock instead of leaking or replacing a process this respawn was not for.
    fn swap_primary(
        &self,
        id: SessionId,
        session: Proc,
        respawned_at: micold_core::platform::clock::Uptime,
        dead: &Proc,
        seeded: Option<&Arc<micold_core::sessions::terminal_history::HistorySnapshot>>,
    ) -> Option<Proc> {
        let mut inner = self.lock();
        let live = inner.sessions.get_mut(&id).filter(|live| {
            live.procs
                .get(&SessionProcess::Primary)
                .is_some_and(|proc| proc.same(dead))
        });
        let Some(live) = live else {
            drop(inner);
            // `session` drops here, now that the lock is released: its Drop kills + joins off-lock.
            return None;
        };
        live.respawned_at = Some(respawned_at);
        let structured = matches!(session, Proc::Structured(_));
        let old = live.procs.insert(SessionProcess::Primary, session);
        inner.note_process_started(id);
        if structured {
            Self::structured_process_started(&mut inner, id);
        }
        // Swapped in, so the history it was seeded with is taken; a swap that found no session
        // leaves it for the next start (R4).
        Self::take_carried(&mut inner.carried, id, seeded);
        drop(inner);
        old
    }

    /// How `session` runs its CLI, from its record; `None` for no such session (feature 938).
    pub fn session_kind(&self, session: SessionId) -> Option<SessionKind> {
        Self::kind_of(&self.lock(), session)
    }

    /// Whether a message to `session`, refused as not running, should resume it first (BUG-2216):
    /// a structured session the user has not archived, whose record says no process hosts it or
    /// is about to (`Idle` after a restart of the daemon, `InterruptedResumable`, or `Failed`, which
    /// the user may retry), with no switch of it in flight. A crash that supervision is restarting
    /// is not: its own restart comes first. A start in flight is no reason to refuse: the resume
    /// waits for it at the session's gate and finds the session running.
    pub fn resumes_on_message(&self, session: SessionId) -> bool {
        use micold_core::sessions::session::SessionLifecycle;
        let inner = self.lock();
        if inner.sessions.contains_key(&session) || inner.switching.contains_key(&session) {
            return false;
        }
        inner
            .catalog
            .workspace()
            .find_session(session)
            .is_some_and(|(_, s)| {
                s.kind == SessionKind::Structured
                    && !s.archived
                    && matches!(
                        s.lifecycle,
                        SessionLifecycle::Idle
                            | SessionLifecycle::InterruptedResumable
                            | SessionLifecycle::Failed { .. }
                    )
            })
    }

    /// One more message waits at `session`'s gate for a resume (BUG-2216).
    pub fn resume_wait_begins(&self, session: SessionId) {
        *self.lock().resume_waiting.entry(session).or_default() += 1;
    }

    /// A message that waited for a resume was submitted or refused (BUG-2216).
    pub fn resume_wait_ends(&self, session: SessionId) {
        let mut inner = self.lock();
        if let Some(n) = inner.resume_waiting.get_mut(&session) {
            *n -= 1;
            if *n == 0 {
                inner.resume_waiting.remove(&session);
            }
        }
    }

    /// Whether a message waits at `session`'s gate for a resume: a later one must queue behind it.
    pub fn resume_waiting(&self, session: SessionId) -> bool {
        self.lock().resume_waiting.contains_key(&session)
    }

    /// Whether a process hosts `session` now.
    pub fn is_hosted(&self, session: SessionId) -> bool {
        self.lock().sessions.contains_key(&session)
    }

    fn kind_of(inner: &Inner, session: SessionId) -> Option<SessionKind> {
        inner
            .catalog
            .workspace()
            .find_session(session)
            .map(|(_, s)| s.kind)
    }

    /// Deliver `text` to structured session `session`'s CLI as one user message, or queue it
    /// while a turn is open (feature 938, FR-008; #941 FR-018): [`Self::submit_user_message`],
    /// then the write. **Blocking**. Never logs the text.
    pub fn send_user_message(
        &self,
        session: SessionId,
        text: &str,
    ) -> Result<(), crate::sessions::structured::UserMessageUndelivered> {
        use crate::sessions::structured::UserMessageUndelivered::{Refused, WriteFailed};
        let message = Message {
            text: text.to_owned(),
            images: Vec::new(),
        };
        match self
            .submit_user_message(0, session, message)
            .map_err(Refused)?
        {
            Some(delivery) => self.deliver(delivery).map_err(WriteFailed),
            None => Ok(()),
        }
    }

    /// `session`'s primary process when it is a structured one.
    fn structured_primary(inner: &Inner, session: SessionId) -> Option<&Arc<StructuredSession>> {
        match inner
            .sessions
            .get(&session)?
            .procs
            .get(&SessionProcess::Primary)?
        {
            Proc::Structured(child) => Some(child),
            Proc::Pty { .. } => None,
        }
    }

    /// What every window is shown of `session`'s input (#941 contracts/wire.md
    /// *StructuredInput*), when the daemon holds input state for it.
    fn input_message(inner: &Inner, session: SessionId) -> Option<DaemonMsg> {
        let input = inner.structured_inputs.get(&session)?;
        let phase = Self::structured_primary(inner, session)
            .map_or(TurnPhase::NotRunning, |child| child.phase());
        let (queue, hold) = input.snapshot();
        Some(DaemonMsg::StructuredInput {
            session,
            phase,
            hold,
            queue,
        })
    }

    /// Tell every window `session`'s input, under the lock that changed it, so windows see the
    /// changes in the order they were made (#941 FR-009, FR-021).
    fn broadcast_input(inner: &Inner, session: SessionId) {
        if let Some(input) = Self::input_message(inner, session) {
            Self::broadcast_locked(inner, vec![input]);
        }
    }

    /// A structured process of `session` was registered: its input is made on the first start,
    /// a non-empty queue stays on hold (Q1), and every window is told.
    fn structured_process_started(inner: &mut Inner, session: SessionId) {
        inner
            .structured_inputs
            .entry(session)
            .or_default()
            .on_process_start();
        Self::broadcast_input(inner, session);
    }

    /// The queue's head of `session`, popped and its turn opened, when the turn is idle, the
    /// process runs and the queue is not on hold (#941 R2: called at the end of every lock section
    /// that changes the queue, the hold or the turn). The caller writes it off the lock.
    fn pump_locked(inner: &mut Inner, session: SessionId) -> Option<Delivery> {
        if inner.switching.contains_key(&session) {
            return None;
        }
        let child = Arc::clone(Self::structured_primary(inner, session)?);
        if !child.is_running() {
            return None;
        }
        let input = inner.structured_inputs.get_mut(&session)?;
        let mut turn = child.turn();
        let (id, queued) = input.pump(&turn)?;
        if turn.accept(id, true).is_err() {
            // Not reached: `pump` read the turn idle under the same lock.
            drop(turn);
            input.put_back(queued);
            return None;
        }
        drop(turn);
        Some(Delivery {
            session,
            child,
            turn: id,
            message: queued.message,
            queued: Some((queued.id, queued.queued_by)),
        })
    }

    /// Follow `session`'s turn in its activity, in the lock section that read it (#941 FR-011):
    /// `TurnBegan` when this section opened a turn, `TurnEnded` when `ended` and the turn is idle
    /// now. Returns whether the catalog must be broadcast and the notice to send.
    fn follow_turn(
        inner: &mut Inner,
        session: SessionId,
        opened: bool,
        ended: bool,
    ) -> (bool, Option<(ClientId, DaemonMsg)>) {
        let idle = Self::structured_primary(inner, session)
            .is_some_and(|child| child.is_running() && child.turn().is_idle());
        if opened {
            Self::apply_activity(inner, session, ActivityEvent::TurnBegan)
        } else if ended && idle {
            Self::apply_activity(inner, session, ActivityEvent::TurnEnded)
        } else {
            (false, None)
        }
    }

    /// Off the lock: push the catalog when the activity changed, and send its notice.
    fn after_turn_activity(&self, (changed, notice): (bool, Option<(ClientId, DaemonMsg)>)) {
        if let Some((target, notice)) = notice {
            self.send(target, notice);
        }
        if changed {
            self.broadcast_catalog();
        }
    }

    /// A message `client` sent to structured session `session` (#941 R2, FR-018, FR-032): under
    /// the state lock, with the turn read in the same section, it is opened as the next turn
    /// (`Some`, to [`Self::deliver`] off the lock) or queued (`None`), and every window is told;
    /// or it is refused. Never logs the text or the pictures.
    pub fn submit_user_message(
        &self,
        client: ClientId,
        session: SessionId,
        message: Message,
    ) -> Result<Option<Delivery>, UserMessageRefusal> {
        let mut guard = self.lock();
        let inner = &mut *guard;
        if inner.switching.contains_key(&session) {
            // Neither the process being ended nor the one starting gets it (#943 FR-025).
            Self::refuse_app_handled(inner, session, &message.text)?;
            inner
                .structured_inputs
                .entry(session)
                .or_default()
                .queue_held(message, client)?;
            Self::save_queue_locked(inner, session);
            Self::broadcast_input(inner, session);
            return Ok(None);
        }
        let child = match inner
            .sessions
            .get(&session)
            .and_then(|live| live.procs.get(&SessionProcess::Primary))
        {
            Some(Proc::Structured(child)) => Some(Arc::clone(child)),
            Some(Proc::Pty { .. }) => return Err(UserMessageRefusal::NotStructured),
            None if Self::kind_of(inner, session) == Some(SessionKind::Terminal) => {
                return Err(UserMessageRefusal::NotStructured)
            }
            None => None,
        };
        Self::refuse_app_handled(inner, session, &message.text)?;
        let child = match child {
            Some(child) => child,
            // Not running: `Blank` still comes first, as for a running session.
            None if message.is_blank() => return Err(UserMessageRefusal::Blank),
            None => return Err(UserMessageRefusal::NotRunning),
        };
        let running = child.is_running();
        let input = inner.structured_inputs.entry(session).or_default();
        let mut delivery = {
            let mut turn = child.turn();
            match input.submit(message, client, !turn.is_idle(), running)? {
                Submit::Deliver(id, message) => {
                    turn.accept(id, running)?;
                    Some(Delivery {
                        session,
                        child: Arc::clone(&child),
                        turn: id,
                        message,
                        queued: None,
                    })
                }
                Submit::Queued(_) => None,
            }
        };
        if delivery.is_none() {
            delivery = Self::pump_locked(inner, session);
        }
        let activity = Self::follow_turn(inner, session, delivery.is_some(), false);
        Self::save_queue_locked(inner, session);
        Self::broadcast_input(inner, session);
        drop(guard);
        self.after_turn_activity(activity);
        Ok(delivery)
    }

    /// `session`'s command list as its event history holds it, the documented one without a history
    /// (#943 FR-009).
    fn command_list_of(
        inner: &Inner,
        session: SessionId,
    ) -> micold_core::sessions::structured::commands::CommandList {
        inner.event_streams.get(&session).map_or_else(
            micold_core::sessions::structured::commands::CommandList::fallback,
            |stream| stream.command_list(),
        )
    }

    /// `/model`, `/effort` and the terminal-only commands, by `session`'s command list as its history holds it,
    /// never reach the CLI, idle or busy (#943 R3, FR-010, FR-018); anything else may.
    fn refuse_app_handled(
        inner: &Inner,
        session: SessionId,
        text: &str,
    ) -> Result<(), UserMessageRefusal> {
        use micold_core::sessions::structured::commands::{
            classify_draft, parse_invocation, DraftCommand,
        };
        if parse_invocation(text).is_none() {
            return Ok(());
        }
        match classify_draft(text, &Self::command_list_of(inner, session)) {
            DraftCommand::Send => Ok(()),
            DraftCommand::Effort(_) => Err(UserMessageRefusal::EffortIsTheApps),
            DraftCommand::Model(_) => Err(UserMessageRefusal::ModelIsTheApps),
            DraftCommand::Shortcuts => Err(UserMessageRefusal::ShortcutsIsTheApps),
            DraftCommand::TerminalOnly(name) => Err(UserMessageRefusal::NeedsTerminal(name)),
        }
    }

    /// Write `delivery` to its CLI (#941 FR-003, FR-019). **Blocking**: the write may wait on a
    /// full pipe. A failed write of a queued message puts it back at the head of the queue, on
    /// hold; either way the windows are told and the next delivery, if any, follows. Returns the
    /// outcome of `delivery`'s own write.
    pub fn deliver(&self, delivery: Delivery) -> io::Result<()> {
        let mut outcome = None;
        let mut next = Some(delivery);
        while let Some(delivery) = next.take() {
            let written = delivery
                .child
                .write_user_message(delivery.turn, &delivery.message);
            let failed = written.is_err();
            outcome.get_or_insert(written);
            if failed {
                next = self.delivery_failed(delivery);
            }
        }
        outcome.unwrap_or(Ok(()))
    }

    /// A write of `delivery` failed and its turn was closed again: a queued message goes back to
    /// the head, held (edge case *Refusal or delivery failure*); the windows are told. The next
    /// delivery the queue makes, if any.
    fn delivery_failed(&self, delivery: Delivery) -> Option<Delivery> {
        let session = delivery.session;
        tracing::warn!(
            session = %session.0,
            queued = delivery.queued.is_some(),
            "a user message could not be written to the structured session's CLI"
        );
        let mut guard = self.lock();
        let inner = &mut *guard;
        if let (Some((id, queued_by)), Some(input)) =
            (delivery.queued, inner.structured_inputs.get_mut(&session))
        {
            input.put_back(QueuedMessage {
                id,
                message: delivery.message,
                queued_by,
            });
        }
        let next = Self::pump_locked(inner, session);
        let activity = Self::follow_turn(inner, session, next.is_some(), true);
        Self::save_queue_locked(inner, session);
        Self::broadcast_input(inner, session);
        drop(guard);
        self.after_turn_activity(activity);
        next
    }

    /// The input driver's step for one turn end or output end a stdout reader reported (#941 R2,
    /// FR-019, FR-022): the end of the current process's output holds a non-empty queue; then the
    /// queue's head goes out when the turn is idle and the queue not on hold, the activity
    /// follows, and every window is told. **Blocking**: it writes the delivery.
    pub fn turn_closed(&self, closed: crate::sessions::structured::TurnClosed) {
        self.mask_session_files_soon(closed.session, None);
        let delivery = {
            let mut guard = self.lock();
            let inner = &mut *guard;
            let session = closed.session;
            if closed.by == crate::sessions::structured::ClosedBy::Exit {
                // A late end of an earlier process leaves a running later one's queue alone.
                let current = Self::structured_primary(inner, session)
                    .is_none_or(|child| child.serial() == closed.process || !child.is_running());
                if let Some(input) = inner
                    .structured_inputs
                    .get_mut(&session)
                    .filter(|_| current)
                {
                    input.on_process_end();
                }
            }
            let delivery = Self::pump_locked(inner, session);
            let ended = closed.by == crate::sessions::structured::ClosedBy::Result;
            let activity = Self::follow_turn(inner, session, delivery.is_some(), ended);
            Self::save_queue_locked(inner, session);
            Self::broadcast_input(inner, session);
            // A model and an effort picked during the turn go out now (#943 FR-015, #1554 R1); a
            // delivery writes them first.
            let flush = Self::structured_primary(inner, session)
                .filter(|child| ended && child.serial() == closed.process)
                .cloned();
            drop(guard);
            self.after_turn_activity(activity);
            if let Some(child) = flush {
                child.flush_deferred();
            }
            delivery
        };
        if let Some(delivery) = delivery {
            let _ = self.deliver(delivery);
        }
    }

    /// A queue edit of `client` on `session`'s queue (#941 FR-020, FR-022): `change` under the
    /// state lock, then the `pump` every such section ends with, and one `StructuredInput` to every
    /// window. A session the daemon holds no input for has no entry: `Gone`. The delivery the
    /// `pump` made, for [`Self::deliver`] off the lock.
    pub fn change_queue<T>(
        &self,
        session: SessionId,
        change: impl FnOnce(&mut SessionInput) -> Result<T, QueueRefusal>,
    ) -> Result<(T, Option<Delivery>), QueueRefusal> {
        self.change_queue_to(session, None, change)
    }

    /// Edit `entry` of `session`'s queue to `text`, keeping the pictures at `keep`, as
    /// [`Self::change_queue`]; an edit into `/model` or a terminal-only command is refused as a
    /// send of it is, and the entry keeps its text (#943 FR-010, FR-018).
    pub fn edit_queue(
        &self,
        session: SessionId,
        entry: QueueEntryId,
        text: String,
        keep: &[u32],
    ) -> Result<((), Option<Delivery>), QueueRefusal> {
        let checked = text.clone();
        self.change_queue_to(session, Some(&checked), |input| {
            input.edit(entry, text, keep)
        })
    }

    /// [`Self::change_queue`], refused first when `text` is a command the CLI never gets.
    fn change_queue_to<T>(
        &self,
        session: SessionId,
        text: Option<&str>,
        change: impl FnOnce(&mut SessionInput) -> Result<T, QueueRefusal>,
    ) -> Result<(T, Option<Delivery>), QueueRefusal> {
        let mut guard = self.lock();
        let inner = &mut *guard;
        if let Some(text) = text {
            Self::refuse_app_handled(inner, session, text).map_err(QueueRefusal::Refused)?;
        }
        let input = inner
            .structured_inputs
            .get_mut(&session)
            .ok_or(QueueRefusal::Gone)?;
        let changed = change(input)?;
        let delivery = Self::pump_locked(inner, session);
        let activity = Self::follow_turn(inner, session, delivery.is_some(), false);
        Self::save_queue_locked(inner, session);
        Self::broadcast_input(inner, session);
        drop(guard);
        self.after_turn_activity(activity);
        Ok((changed, delivery))
    }

    /// **Send queued** from any window (#941 FR-022): the hold cleared once and the head delivered
    /// when idle. A session with no input has nothing held.
    pub fn release_queue(&self, session: SessionId) -> Option<Delivery> {
        self.change_queue(session, |input| {
            input.release();
            Ok(())
        })
        .ok()
        .and_then(|((), delivery)| delivery)
    }

    /// Hand a snapshot of `session`'s queue to the queue writer when it changed since the last one
    /// and **Save terminal history** is on (#941 research R9). Under the lock that changed it, so
    /// snapshots are numbered in the order of the changes.
    fn save_queue_locked(inner: &mut Inner, session: SessionId) {
        if !inner.catalog.save_terminal_history() {
            return;
        }
        let (Some(saves), Some(input)) =
            (&inner.queue_saves, inner.structured_inputs.get(&session))
        else {
            return;
        };
        let revision = input.revision();
        if inner.queue_saved.get(&session) == Some(&revision) {
            return;
        }
        inner.queue_generation += 1;
        let snapshot = QueueSnapshot {
            session,
            generation: inner.queue_generation,
            entries: input.queued().map(|q| q.message.clone()).collect(),
        };
        if saves.send(snapshot).is_ok() {
            inner.queue_saved.insert(session, revision);
        }
    }

    /// An interrupt of `turn` of structured session `session` from any window (#941 R4, FR-013,
    /// FR-016, Q2), under the lock, in the order the window's requests arrive: when `turn` is the
    /// open turn and not already asked, it is `Asked` and a non-empty queue goes on hold; when it
    /// names the turn that ended last, only the hold — it never interrupts a later turn. The
    /// request to write off the lock ([`PendingInterrupt::write`]); nothing for any other session
    /// or turn.
    pub fn ask_interrupt(
        &self,
        session: SessionId,
        turn: micold_core::sessions::structured::TurnId,
    ) -> Option<PendingInterrupt> {
        use micold_core::sessions::structured::InterruptOutcome;
        let (child, ask) = {
            let mut guard = self.lock();
            let inner = &mut *guard;
            let child = Arc::clone(Self::structured_primary(inner, session)?);
            if !child.is_running() {
                return None;
            }
            let input = inner.structured_inputs.entry(session).or_default();
            let mut state = child.turn();
            let ask = match state.ask_interrupt(turn) {
                InterruptOutcome::Write { ask } => Some(ask),
                InterruptOutcome::AlreadyAsked => return None,
                InterruptOutcome::NotThisTurn if state.last_ended() == Some(turn) => None,
                InterruptOutcome::NotThisTurn => return None,
            };
            drop(state);
            input.on_interrupt();
            Self::broadcast_input(inner, session);
            (child, ask?)
        };
        let asked = AskedInterrupt {
            session,
            process: child.serial(),
            turn,
            ask,
        };
        Some(PendingInterrupt { child, asked })
    }

    /// The running process ([`StructuredSession::serial`]) and open turn of structured session
    /// `session`: what an interrupt asks about. `None` when its process is not running or no turn
    /// is open. Read-only.
    pub fn open_turn(
        &self,
        session: SessionId,
    ) -> Option<(u64, micold_core::sessions::structured::TurnId)> {
        let inner = self.lock();
        let child = Self::structured_primary(&inner, session)?;
        if !child.is_running() {
            return None;
        }
        let micold_core::sessions::structured::Turn::InTurn { turn, .. } = child.turn().now()
        else {
            return None;
        };
        Some((child.serial(), turn))
    }

    /// Interrupt `turn` of process `process` of structured session `session`, as a window's
    /// interrupt does ([`Self::ask_interrupt`]), when that is still the process and turn the
    /// caller was shown by [`Self::open_turn`]: `None` for a restart or a later turn.
    pub fn ask_open_turn_interrupt(
        &self,
        session: SessionId,
        (process, turn): (u64, micold_core::sessions::structured::TurnId),
    ) -> Option<PendingInterrupt> {
        if self.open_turn(session) != Some((process, turn)) {
            return None;
        }
        self.ask_interrupt(session, turn)
    }

    /// Whether structured session `session`'s primary process runs.
    pub fn structured_running(&self, session: SessionId) -> bool {
        Self::structured_primary(&self.lock(), session).is_some_and(|child| child.is_running())
    }

    /// The overdue bound of `asked` passed (#941 FR-015): when the same process's turn is still on
    /// that ask, it becomes `Overdue` and every window is told. Nothing is stopped.
    pub fn interrupt_went_overdue(&self, asked: AskedInterrupt) {
        let inner = self.lock();
        let Some(child) = Self::structured_primary(&inner, asked.session) else {
            return;
        };
        if child.serial() == asked.process && child.turn().overdue(asked.turn, asked.ask) {
            Self::broadcast_input(&inner, asked.session);
        }
    }

    /// Whether a terminal-only request (input, resize, scrollback, interrupt) addressed to
    /// `process` of `session` lands on a structured session's AI process (feature 938, FR-019). A
    /// `None` process is the attached one. The session's shell instances are terminals and answer
    /// `false`, as does a session that is not structured.
    pub fn refuses_terminal_request(
        &self,
        session: SessionId,
        process: Option<SessionProcess>,
    ) -> bool {
        let inner = self.lock();
        let target = process
            .or_else(|| inner.sessions.get(&session).map(|live| live.attached))
            .unwrap_or(SessionProcess::Primary);
        target == SessionProcess::Primary
            && Self::kind_of(&inner, session) == Some(SessionKind::Structured)
    }

    /// The session's primary process PTY, whichever process is attached (feature 034: the first
    /// prompt is for the AI CLI, never a shell the user attached meanwhile).
    pub fn primary_pty(&self, session: SessionId) -> Option<Arc<PtySession>> {
        let inner = self.lock();
        let live = inner.sessions.get(&session)?;
        live.procs
            .get(&SessionProcess::Primary)
            .and_then(Proc::pty)
            .cloned()
    }

    /// The session's primary process framer, whichever process is attached (feature 034, FR-012:
    /// `read_session_output` reads the AI CLI's terminal even while the user has a shell attached).
    pub fn primary_framer(&self, session: SessionId) -> Option<Arc<Mutex<Framer>>> {
        let inner = self.lock();
        let live = inner.sessions.get(&session)?;
        live.procs
            .get(&SessionProcess::Primary)
            .and_then(Proc::terminal)
            .map(|(_, framer)| framer)
    }

    /// The *attached* process's PTY handle, if the daemon is hosting the session.
    pub fn live_session(&self, session: SessionId) -> Option<Arc<PtySession>> {
        let inner = self.lock();
        let live = inner.sessions.get(&session)?;
        live.procs.get(&live.attached).and_then(Proc::pty).cloned()
    }

    /// Whether the daemon hosts any process of `session`, a structured one included (a PTY count
    /// misses it).
    pub fn session_has_process(&self, session: SessionId) -> bool {
        self.lock()
            .sessions
            .get(&session)
            .is_some_and(|l| !l.procs.is_empty())
    }

    /// Every one of a session's process PTY handles (for a resize that must reach all of them, not
    /// just the attached one). Empty if the session isn't live.
    pub fn session_ptys(&self, session: SessionId) -> Vec<Arc<PtySession>> {
        self.lock()
            .sessions
            .get(&session)
            .map(|l| l.procs.values().filter_map(Proc::pty).cloned().collect())
            .unwrap_or_default()
    }

    /// Resize a session to the client's visible grid (`ClientMsg::SessionResize`).
    ///
    /// The size is **recorded first**, whether or not the session has any process yet, and every
    /// spawn site seeds from that record (FR-020a; BUG-003 of `006-real-terminal-emulator`). This
    /// method used to be the `SessionResize` arm's inline loop over the live PTYs, which meant a
    /// size arriving before the process — routine, since `SessionStart` is spawned and may wait on a
    /// 60 s environment-include script — was applied to an empty list and lost, leaving the session
    /// at the 100×30 seed until an unrelated window resize produced another one.
    ///
    /// Every one of the session's processes is then resized, not just the attached one, so a later
    /// attach-switch shows a correctly-sized grid too. PTY resizes happen outside the state lock
    /// (the handles are cloned `Arc`s).
    pub fn resize_session(&self, session: SessionId, cols: u16, rows: u16) {
        self.resize_terminal(session, None, cols, rows);
    }

    /// Resize one process of a session (feature 484): `Some` touches that PTY only and leaves the
    /// session's others alone; a process the session does not have is ignored. `None` is
    /// [`Self::resize_session`]'s reach, every process.
    pub fn resize_terminal(
        &self,
        session: SessionId,
        process: Option<SessionProcess>,
        cols: u16,
        rows: u16,
    ) {
        // A degenerate size is not a size: `PtySession::resize` rejects a zero dimension, and
        // recording one would seed a spawn with it. A client reporting one keeps whatever it last
        // reported for real.
        if cols > 0 && rows > 0 {
            self.lock().sizes.insert(session, (cols, rows));
        }
        let ptys = match process {
            None => self.session_ptys(session),
            Some(p) => self
                .terminal(TerminalRef {
                    session,
                    process: p,
                })
                .map(|(pty, _)| vec![pty])
                .unwrap_or_default(),
        };
        for pty in ptys {
            if let Err(err) = pty.resize(cols, rows) {
                tracing::warn!(session = %session.0, %err, "resize failed");
            }
            // Force the stream to re-frame at the new size even for a process that doesn't redraw
            // on SIGWINCH (the framer treats a size change as structural → full frame).
            pty.signals().mark_dirty();
        }
    }

    /// The size this session's next process should be spawned at — whatever a client last reported
    /// for it (FR-020a). `None` for a session no client has ever sized, where the supervisor's own
    /// seed applies.
    fn desired_size(&self, session: SessionId) -> Option<(u16, u16)> {
        self.lock().sizes.get(&session).copied()
    }

    /// One terminal's `(pty, framer)`, if the daemon hosts it (feature 484).
    pub fn terminal(&self, t: TerminalRef) -> Option<(Arc<PtySession>, Arc<Mutex<Framer>>)> {
        let inner = self.lock();
        inner
            .sessions
            .get(&t.session)?
            .procs
            .get(&t.process)?
            .terminal()
    }

    /// The process currently attached for `session`, if it is live.
    pub fn attached_process(&self, session: SessionId) -> Option<SessionProcess> {
        self.lock().sessions.get(&session).map(|l| l.attached)
    }

    /// The *attached* process's framer (used by the view-stream task and the scrollback handler).
    pub fn session_framer(&self, session: SessionId) -> Option<Arc<Mutex<Framer>>> {
        let inner = self.lock();
        let live = inner.sessions.get(&session)?;
        live.procs
            .get(&live.attached)
            .and_then(Proc::terminal)
            .map(|(_, framer)| framer)
    }

    /// Attach `process` (make it the streamed + driven one). Returns the new attached process's
    /// `(pty, framer)` so the caller can restart the view stream, or `None` if it isn't live.
    pub fn attach_process(
        &self,
        session: SessionId,
        process: SessionProcess,
    ) -> Option<(Arc<PtySession>, Arc<Mutex<Framer>>)> {
        let mut inner = self.lock();
        let live = inner.sessions.get_mut(&session)?;
        if !live.procs.contains_key(&process) {
            return None;
        }
        live.attached = process;
        live.procs.get(&process)?.terminal()
    }

    /// Open (spawn) a shell instance for a session (feature 011). Idempotent — an already-open
    /// instance is a no-op. The shell shares the session's id (for its frames) but has its own PTY,
    /// input log, and framer. cwd/scrollback come from the catalog; the PTY fork happens outside the
    /// lock.
    pub fn open_shell(&self, session: SessionId, instance: ShellInstanceId) -> io::Result<()> {
        let key = SessionProcess::Shell(instance);
        if self
            .lock()
            .sessions
            .get(&session)
            .is_some_and(|l| l.procs.contains_key(&key))
        {
            return Ok(());
        }
        let (cwd, scrollback) = {
            let inner = self.lock();
            let scrollback = inner.catalog.settings_wire().scrollback_lines;
            let cwd = inner
                .catalog
                .workspace()
                .sessions
                .iter()
                .find_map(|(project, sessions)| {
                    sessions
                        .iter()
                        .find(|s| s.id == session)
                        .map(|s| s.location.cwd(project))
                });
            (cwd, scrollback)
        };
        let Some(cwd) = cwd else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "no such session in the catalog",
            ));
        };
        let env = self.shell_env_for(&cwd);
        // A second terminal for a session is displayed in the same pane as the first, so it starts
        // at the same size (FR-020a, `006` SC-011).
        let size = self.desired_size(session);
        let pty = Arc::new(PtySession::spawn_shell(
            session,
            &cwd,
            &env,
            scrollback,
            size,
            &self.terminal_colors,
        )?);
        let mut inner = self.lock();
        match inner.sessions.get_mut(&session) {
            Some(live) => {
                live.procs.insert(key, new_proc(pty, session));
            }
            // The session has no live entry — its AI CLI exited, failed to start, or has not been
            // relaunched since the service restarted. Create one around this shell rather than
            // dropping it: registering conditionally meant the spawned `pty` fell out of scope
            // here, its `Drop` killed the child that had just started, and this still returned
            // `Ok(())` — so switching such a session to Regular Terminal mode silently did nothing
            // at all (BUG-001, feature 010-regular-terminal-mode).
            //
            // The AI CLI is deliberately NOT started as a side effect: FR-003 makes the shell
            // depend only on there not already being one, and resuming a conversation the user did
            // not ask for is what switching *to* AI CLI mode is for (FR-005).
            //
            // A `LiveSession` with no `Primary` is sound: teardown removes the whole entry and each
            // `Proc`'s `Drop` kills its child, so nothing leaks, and supervision (which only ever
            // restarts a primary) skips it — shell instances never auto-restart anyway.
            None => {
                let mut procs = HashMap::new();
                procs.insert(key, new_proc(pty, session));
                inner.sessions.insert(
                    session,
                    LiveSession {
                        procs,
                        attached: key,
                        input: InputReceiver::new(),
                        activity: Activity::new(),
                        turn: TurnClock::default(),
                        hook_activity: Default::default(),
                        last_title: None,
                        // A shell-only session has no conversation to name.
                        name_stale: false,
                        // A shell-only session has no AI CLI, so there is nothing to tail.
                        event_log: None,
                        respawned_at: None,
                        ready: tokio::sync::watch::Sender::new(false),
                        last_active: micold_core::platform::clock::now(),
                        state_since: unix_secs(),
                    },
                );
            }
        }
        Ok(())
    }

    /// Close (kill) a session's shell instance. If it was the attached one, attachment falls back to
    /// `Primary`; the new attached `(pty, framer)` is returned so the caller can restart the stream.
    /// The killed process is dropped *outside* the state lock (its teardown may block).
    pub fn close_shell(
        &self,
        session: SessionId,
        instance: ShellInstanceId,
    ) -> Option<(Arc<PtySession>, Arc<Mutex<Framer>>)> {
        let key = SessionProcess::Shell(instance);
        let (_removed, reattach) = {
            let mut inner = self.lock();
            // A closed instance can be opened again under the same id (that is what restart is), so
            // its death must be announceable a second time (BUG-003).
            inner.announced_dead_shells.remove(&(session, instance));
            let live = inner.sessions.get_mut(&session)?;
            let removed = live.procs.remove(&key);
            let reattach = if live.attached == key {
                live.attached = SessionProcess::Primary;
                live.procs
                    .get(&SessionProcess::Primary)
                    .and_then(Proc::terminal)
            } else {
                None
            };
            (removed, reattach)
        };
        // `_removed` (the killed process) drops here, outside the lock.
        reattach
    }

    /// Drive one input batch into a session's PTY, enforcing the append-only input contract (G2,
    /// protocol.md §7). The [`InputReceiver`] classifies the serial under the lock; the actual PTY
    /// write happens *after* the lock is dropped so it can never stall the shared state.
    ///
    /// - `Apply` — the expected next serial: the bytes are written to the PTY.
    /// - `Lost` — a gap (only possible across a reconnect): surfaced loudly, then the arrived bytes
    ///   are still written, because dropping input that *did* arrive would compound the loss.
    /// - `Stale` — a duplicate/reordered serial: dropped and never written, so the log is never
    ///   reordered or coalesced.
    ///
    /// While a start for this session is in flight (BUG-009, T125), the session does not exist yet
    /// — so input for it is *held*, in arrival order, and replayed by [`Self::finish_start`] the
    /// moment it does. Without this, spawning the start off the connection loop would trade a
    /// visible disconnect for silently swallowed keystrokes, which §7 forbids and BUG-006 already
    /// demonstrated the cost of. Classification is deliberately deferred with the bytes: replaying
    /// in arrival order puts every serial through [`InputReceiver`] exactly as it would have been
    /// had the start been instant.
    pub fn session_input(&self, session: SessionId, serial: u64, bytes: &[u8]) {
        self.session_input_to(session, serial, bytes, None);
    }

    /// [`Self::session_input`] addressed to one of the session's processes (feature 484): `Some`
    /// writes to that process only, `None` to the attached one. Serials stay per session.
    pub fn session_input_to(
        &self,
        session: SessionId,
        serial: u64,
        bytes: &[u8],
        process: Option<SessionProcess>,
    ) {
        {
            let mut inner = self.lock();
            // The user typed into it: it is the session they are working with (feature 482, R5).
            if let Some(live) = inner.sessions.get_mut(&session) {
                live.last_active = micold_core::platform::clock::now();
            }
            if let Some(held) = inner.starting.get_mut(&session) {
                held.push((serial, bytes.to_vec(), process));
                return;
            }
        }
        self.apply_input(session, serial, bytes, process);
    }

    /// Mark a start as in flight, so input for `session` is held rather than dropped (T125).
    /// Idempotent — a redundant `SessionStart` must not discard input already held.
    pub fn begin_start(&self, session: SessionId) {
        self.lock().starting.entry(session).or_default();
    }

    /// End the in-flight start and replay whatever was typed while it ran, in arrival order (T125).
    ///
    /// Drains repeatedly rather than once: the connection loop keeps appending while the marker is
    /// set, so only an empty buffer observed *under the lock* proves nothing more can arrive before
    /// the marker goes. That last observation removes the marker in the same critical section, so
    /// there is no window in which an input could take the direct path and overtake a held one.
    /// Writes happen outside the lock, as everywhere else.
    pub fn finish_start(&self, session: SessionId) {
        loop {
            let batch = {
                let mut inner = self.lock();
                match inner.starting.get_mut(&session) {
                    Some(held) if held.is_empty() => {
                        inner.starting.remove(&session);
                        return;
                    }
                    Some(held) => std::mem::take(held),
                    None => return, // never begun, or already finished
                }
            };
            for (serial, bytes, process) in batch {
                self.apply_input(session, serial, &bytes, process);
            }
        }
    }

    /// The per-session gate serializing starts (T125). Spawning removed the serialization the
    /// connection loop used to provide, and two concurrent starts would both observe "not live" and
    /// spawn a process each. Awaited *inside* the spawned task, never on the loop.
    ///
    /// It serializes everything that ends or begins the session's processes and keeps the session
    /// (feature 041, R4): a start, a stop, and the supervision tick's drop and respawn each run
    /// under it from their first look at the state to their last write, so none meets another half
    /// done. A removal of the session (archive, forget, kill) does not take it; the paths above
    /// re-check for that under the state lock.
    ///
    /// Lock order: the gate first, the state lock inside it. Never waited for while the state lock
    /// is held, and nothing that holds it calls a function that takes it again
    /// (`start_session`, `stop_session`; their `_gated` forms are for holders).
    pub fn session_gate(&self, session: SessionId) -> Arc<tokio::sync::Mutex<()>> {
        Arc::clone(self.lock().session_gates.entry(session).or_default())
    }

    /// Wait for `session`'s gate from blocking code. `unconstrained`, since outside a task there
    /// is no budget to yield to.
    fn hold_gate(&self, session: SessionId) -> tokio::sync::OwnedMutexGuard<()> {
        let gate = self.session_gate(session);
        block_on(tokio::task::unconstrained(gate.lock_owned()))
    }

    fn apply_input(
        &self,
        session: SessionId,
        serial: u64,
        bytes: &[u8],
        process: Option<SessionProcess>,
    ) {
        let resolved = {
            let mut inner = self.lock();
            inner.sessions.get_mut(&session).and_then(|live| {
                // Classify against the *session-level* input log (matches the client's per-session
                // stamper), then write to whichever process is attached.
                let outcome = live.input.accept(serial);
                // Read *after* `accept`: a stale serial leaves the high-water mark unmoved, so this
                // is the serial the client should have sent — the number a diagnostic needs (T113).
                let expected = live.input.expected();
                let target = process.unwrap_or(live.attached);
                live.procs
                    .get(&target)
                    .and_then(Proc::pty)
                    .map(|pty| (outcome, expected, Arc::clone(pty)))
            })
        };

        let Some((outcome, expected, pty)) = resolved else {
            // Input for a session the daemon is not hosting: nothing to write. Loud, not silent —
            // this means the client's view diverged from the daemon's (a bug or a lost session).
            tracing::warn!(session = %session.0, "dropping input for an unknown session");
            return;
        };

        match outcome {
            InputOutcome::Apply => {}
            InputOutcome::Lost { missing } => {
                tracing::warn!(
                    session = %session.0,
                    missing,
                    serial,
                    "input loss detected across a reconnect; applying the arrived bytes and resyncing"
                );
            }
            InputOutcome::Stale => {
                // `warn!`, not `debug!` (T113/FR-045a, BUG-006): this branch discards user
                // keystrokes, and at the shipped `MICOLD_LOG=info` a `debug!` here made a total,
                // user-visible loss of input produce no diagnostic anywhere — not in the journal,
                // and not in the FR-046 recent-errors ring, which captures WARN and above. Session
                // id and serials only, never the bytes (FR-047).
                tracing::warn!(
                    session = %session.0,
                    serial,
                    expected,
                    "dropping stale/duplicate input; these keystrokes are discarded"
                );
                return;
            }
        }

        if let Err(err) = pty.write_input(bytes) {
            tracing::warn!(session = %session.0, %err, "failed to write input to the PTY");
        }
    }

    /// How many clients have attached since the daemon started, gone or not (test/observability:
    /// the orchestrator's idle cost, BUG-2213).
    pub fn attach_count(&self) -> u64 {
        self.next_id.load(Ordering::SeqCst) - 1
    }

    /// The number of currently connected clients (test/observability).
    ///
    /// Reads [`Self::presence`] rather than the length of the client table, so that this and the
    /// idle rule cannot disagree (feature 028, lifecycle contract §2.5: *exactly one* presence
    /// count). The table's length tracked the same two transitions and so agreed by construction —
    /// but two things that agree by construction drift the moment one of them grows a third
    /// mutator, and the drift would show up as a daemon stopping with a window open.
    pub fn client_count(&self) -> usize {
        self.presence().connected()
    }

    /// Whether `project` currently has an attachment (test/observability).
    pub fn is_attached(&self, project: &Path) -> bool {
        self.lock().attachments.contains_key(project)
    }
}

/// `offered.json` (feature 806, FR-012): what provisioning installed is what a daemon offers.
/// Count one more switch of `session`'s mode in flight.
fn mode_switch_begin(switching: &mut HashMap<SessionId, usize>, session: SessionId) {
    *switching.entry(session).or_default() += 1;
}

/// Count one switch of `session`'s mode answered; the session leaves the map with its last one.
fn mode_switch_end(switching: &mut HashMap<SessionId, usize>, session: SessionId) {
    if let Some(n) = switching.get_mut(&session) {
        *n -= 1;
        if *n == 0 {
            switching.remove(&session);
        }
    }
}

#[cfg(test)]
mod mode_switch_tests {
    use super::*;

    /// #2206 review A F2: with two switches in flight, the first answer leaves the guard up.
    #[test]
    fn overlapping_permission_mode_switches_keep_the_guard_until_the_last_answer() {
        let session = SessionId::new();
        let mut switching = HashMap::new();
        mode_switch_begin(&mut switching, session);
        mode_switch_begin(&mut switching, session);
        mode_switch_end(&mut switching, session);
        assert!(switching.contains_key(&session));
        mode_switch_end(&mut switching, session);
        assert!(!switching.contains_key(&session));
        mode_switch_end(&mut switching, session); // an extra end is harmless
    }
}

#[cfg(test)]
mod offered_tests {
    use super::*;
    use micold_core::platform::settings::JsonFileSettingsStore;
    use micold_core::workspaces::store::JsonFileStore;

    /// A daemon whose `ai-clis` directory is `<store>/ai-clis`, and that directory.
    fn daemon(store: &Path) -> (DaemonState, PathBuf) {
        let state = DaemonState::new(Catalog::load(
            Box::new(JsonFileStore::at(store.join("projects.json"))),
            Box::new(JsonFileSettingsStore::at(store.join("settings.json"))),
        ));
        let dir = store.join("ai-clis");
        std::fs::create_dir_all(&dir).unwrap();
        state.set_ai_clis_dir(dir.clone());
        (state, dir)
    }

    /// A `bin` directory holding a file per command of `clis`. One an offer names must be under
    /// the daemon's `ai-clis` directory, as provisioning puts it, or the offer is another daemon's.
    fn bin_of(root: &Path, name: &str, clis: &[AiCli]) -> PathBuf {
        let bin = root.join(name);
        std::fs::create_dir_all(&bin).unwrap();
        for cli in clis {
            std::fs::write(bin.join(cli.provider().command()), b"#!/bin/sh\n").unwrap();
        }
        bin
    }

    fn offer(dir: &Path, entries: &[(AiCli, &Path)]) {
        let clis: Vec<_> = entries
            .iter()
            .map(|(cli, bin)| format!(r#"{{"cli":"{cli:?}","bin":{:?}}}"#, bin.to_string_lossy()))
            .collect();
        std::fs::write(
            dir.join("offered.json"),
            format!(r#"{{"version":1,"clis":[{}]}}"#, clis.join(",")),
        )
        .unwrap();
    }

    fn path_of(state: &DaemonState, cwd: &Path) -> Vec<PathBuf> {
        std::env::split_paths(&state.spawn_path_for(cwd)).collect()
    }

    /// `DaemonState::with_gh_shim_path` (#1531, T057) puts this first on every spawn's `PATH` in
    /// this test binary too: nothing here configures `daemon.data_dir`, so it falls back to the
    /// real per-user data directory, same as a host daemon with no configuration of its own.
    /// `None` only where that directory cannot be resolved at all (`with_gh_shim_path` is then a
    /// no-op, and so is this).
    fn gh_shim_bin_dir() -> Option<PathBuf> {
        // Mirrors `DaemonState::with_gh_shim_path`'s own precedence exactly: settings' `data_dir`
        // (itself `MICOLD_DATA_DIR` read fresh from this process's real environment when nothing
        // installed settings, as here) before `micold_core::platform::paths::data_dir()`'s fallback — not
        // the fallback alone, which an earlier test's `apply_to_process()` may have frozen to a
        // tempdir through its process-wide `OnceLock` by the time this one runs.
        crate::platform::settings::current()
            .data_dir
            .clone()
            .or_else(micold_core::platform::paths::data_dir)
            .map(|dir| dir.join("bin"))
    }

    /// `path`, without a leading `gh_shim_bin_dir()` — these pre-#1531 tests are about the rest of
    /// the ordering, which the dedicated `tests/gh_shim.rs` does not cover.
    fn without_gh_shim_dir(mut path: Vec<PathBuf>) -> Vec<PathBuf> {
        if path.first() == gh_shim_bin_dir().as_ref() {
            path.remove(0);
        }
        path
    }

    #[test]
    fn the_listed_cli_is_offered_and_its_bin_leads_the_spawn_path() {
        let store = tempfile::tempdir().unwrap();
        let (state, dir) = daemon(store.path());
        let bin = bin_of(&dir, "claude-bin", &[AiCli::ClaudeCode]);
        offer(&dir, &[(AiCli::ClaudeCode, &bin)]);
        let cwd = tempfile::tempdir().unwrap();
        assert_eq!(without_gh_shim_dir(path_of(&state, cwd.path()))[0], bin);
        assert_eq!(state.ai_clis_available_in(cwd.path()), [AiCli::ClaudeCode]);
        let spawn = state.spawn_env_for(cwd.path());
        assert!(path_var(&spawn.vars).starts_with(&*bin.to_string_lossy()));
    }

    #[test]
    fn exactly_the_listed_clis_are_offered_even_when_another_resolves_on_the_path() {
        let store = tempfile::tempdir().unwrap();
        let (state, dir) = daemon(store.path());
        // Both commands exist in the bin directory, only Pi is listed.
        let bin = bin_of(&dir, "bin", &[AiCli::ClaudeCode, AiCli::Pi]);
        offer(&dir, &[(AiCli::Pi, &bin)]);
        let cwd = tempfile::tempdir().unwrap();
        assert_eq!(state.ai_clis_available_in(cwd.path()), [AiCli::Pi]);
        assert_eq!(state.availability_in(cwd.path()).0, [AiCli::Pi]);
    }

    #[test]
    fn a_missing_or_malformed_file_changes_nothing() {
        let store = tempfile::tempdir().unwrap();
        let (state, dir) = daemon(store.path());
        let cwd = tempfile::tempdir().unwrap();
        // Today's behaviour is that of a daemon told of no directory at all.
        let plain = DaemonState::new(Catalog::load(
            Box::new(JsonFileStore::at(store.path().join("p2.json"))),
            Box::new(JsonFileSettingsStore::at(store.path().join("s2.json"))),
        ));
        let today = plain.ai_clis_available_in(cwd.path());
        assert_eq!(state.ai_clis_available_in(cwd.path()), today, "no file");
        std::fs::write(dir.join("offered.json"), "{ not json").unwrap();
        assert_eq!(state.ai_clis_available_in(cwd.path()), today, "malformed");
        assert_eq!(path_of(&state, cwd.path()), path_of(&plain, cwd.path()));
    }

    #[test]
    fn the_file_is_read_on_each_query() {
        let store = tempfile::tempdir().unwrap();
        let (state, dir) = daemon(store.path());
        let bin = bin_of(&dir, "bin", &[AiCli::Pi]);
        let cwd = tempfile::tempdir().unwrap();
        offer(&dir, &[]);
        assert!(state.ai_clis_available_in(cwd.path()).is_empty());
        offer(&dir, &[(AiCli::Pi, &bin)]);
        assert_eq!(state.ai_clis_available_in(cwd.path()), [AiCli::Pi]);
    }

    /// Turn environment-include on with a script that exports `lines`. Only a value that differs
    /// from this test process's own reaches the resolved environment (`diff_env`), and the sandbox
    /// `PATH` falls back to the process's value for one it lacks, so a test that depends on a
    /// variable being unset exports it empty (empty counts as unset).
    fn resolve_with(state: &DaemonState, store: &Path, lines: &[String]) {
        let script = store.join("env-include.sh");
        let body: String = lines.iter().map(|l| format!("export {l}\n")).collect();
        std::fs::write(&script, body).unwrap();
        state
            .set_env_include(
                Some(true),
                Some(script.to_string_lossy().into_owned()),
                Some(30),
            )
            .unwrap();
    }

    /// The `PATH` in `vars`, stripped of the leading `gh_shim_bin_dir()` segment
    /// `DaemonState::with_gh_shim_path` (#1531, T057) puts there — these pre-#1531 tests are about
    /// the rest of the ordering.
    fn path_var(vars: &[(String, String)]) -> String {
        let raw = vars
            .iter()
            .find(|(k, _)| k == "PATH")
            .map(|(_, v)| v.clone())
            .expect("a PATH in the spawn environment");
        match gh_shim_bin_dir() {
            Some(dir) => {
                let prefix = format!("{}{}", dir.display(), ':');
                raw.strip_prefix(prefix.as_str())
                    .map_or(raw.clone(), str::to_string)
            }
            None => raw,
        }
    }

    /// The first folder of `path` holding `command`, as a spawn would find it.
    fn found_in(path: &std::ffi::OsStr, command: &str) -> Option<PathBuf> {
        std::env::split_paths(path).find(|dir| dir.join(command).is_file())
    }

    /// 1289 A2 (a), contract P2: the offered bin, then the home's `.local/bin`, then mise's shims,
    /// then the resolved `PATH`, for terminals and AI CLI launches alike (FR-001, FR-005, FR-006).
    /// #2126 M6 (drift-M5b.md): a shell in a location whose task holds a token asks the task's
    /// socket, and a GitHub submodule named by an SSH URL is fetched over HTTPS with it; a task
    /// with no token rewrites nothing, and a shell elsewhere gets neither.
    #[cfg(unix)]
    #[test]
    fn a_shell_in_a_tasks_location_gets_its_git_environment_and_ssh_rewrite() {
        use micold_core::access::scoped_credential::SecretToken;
        use micold_core::coordination::work_order::{HandedToken, TaskId};
        let store = tempfile::tempdir().unwrap();
        let (state, _) = daemon(store.path());
        let (with, without, elsewhere) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        let token = HandedToken::new("org", SecretToken::new("ghp_shell_test"));
        state
            .begin_session_task(
                &TaskId::new("a"),
                "p",
                Some(&token),
                &[],
                &[],
                None,
                with.path(),
            )
            .unwrap();
        state
            .begin_session_task(&TaskId::new("b"), "q", None, &[], &[], None, without.path())
            .unwrap();
        let has = |env: &[(String, String)], name: &str| env.iter().any(|(k, _)| k == name);
        let rewrites = |env: &[(String, String)]| {
            env.iter()
                .any(|(k, v)| k.starts_with("GIT_CONFIG_VALUE_") && v == "git@github.com:")
        };
        let shell = state.shell_env_for(with.path());
        assert!(
            has(&shell, crate::access::task_tokens::TASK_SOCK_ENV),
            "{shell:?}"
        );
        assert!(rewrites(&shell), "{shell:?}");
        assert!(!shell.iter().any(|(_, v)| v.contains("ghp_shell_test")));
        let plain = state.shell_env_for(without.path());
        assert!(has(&plain, crate::access::task_tokens::TASK_SOCK_ENV) && !rewrites(&plain));
        let other = state.shell_env_for(elsewhere.path());
        assert!(!has(&other, crate::access::task_tokens::TASK_SOCK_ENV) && !rewrites(&other));
        state.end_task(&TaskId::new("a"));
        state.end_task(&TaskId::new("b"));
    }

    #[cfg(unix)]
    #[test]
    fn a_sandbox_spawn_path_puts_the_home_folders_after_the_offered_bins() {
        let store = tempfile::tempdir().unwrap();
        let (state, dir) = daemon(store.path());
        let bin = bin_of(&dir, "claude-bin", &[AiCli::ClaudeCode]);
        offer(&dir, &[(AiCli::ClaudeCode, &bin)]);
        resolve_with(
            &state,
            store.path(),
            &[
                "HOME=/home/u".into(),
                // Empty counts as unset, so this test process's own value cannot win.
                "MISE_DATA_DIR=".into(),
                "XDG_DATA_HOME=/home/u/.local/share".into(),
                "PATH=/usr/local/bin:/usr/bin:/bin".into(),
            ],
        );
        let cwd = tempfile::tempdir().unwrap();
        let want = format!(
            "{}:/home/u/.local/bin:/home/u/.local/share/mise/shims:/usr/local/bin:/usr/bin:/bin",
            bin.display()
        );
        assert_eq!(path_var(&state.env_include_vars_for(cwd.path())), want);
        assert_eq!(
            path_var(&state.ai_cli_env_for(cwd.path(), AiCli::ClaudeCode)),
            want
        );
    }

    /// T148 (#1531, Finding 1, HIGH): the positive assertion the pre-existing tests above never
    /// make — they all go through `path_var`/`without_gh_shim_dir`, which strip
    /// `gh_shim_bin_dir()` away before asserting the rest of the ordering, so none of them would
    /// notice `with_gh_shim_path(...)` being dropped from `spawn_env_for`. Verified against that
    /// mutant by hand: commenting out the `with_gh_shim_path` call in `spawn_env_for` and running
    /// just this test turns it red (`assert!` on `starts_with` fails because the shim directory is
    /// simply absent from `PATH`); restoring the call turns it green again, with no diff left
    /// from that experiment.
    #[test]
    fn the_spawn_path_actually_starts_with_the_gh_shim_directory() {
        let store = tempfile::tempdir().unwrap();
        let (state, _dir) = daemon(store.path());
        let cwd = tempfile::tempdir().unwrap();
        let shim_dir = gh_shim_bin_dir().expect("a data directory to put the shim in");
        let resolved = state.spawn_env_for(cwd.path());
        let path = resolved
            .vars
            .iter()
            .find(|(k, _)| k == "PATH")
            .map(|(_, v)| v.clone())
            .expect("a PATH in the spawn environment");
        let prefix = format!("{}{}", shim_dir.display(), ':');
        assert!(
            path.starts_with(&prefix),
            "PATH {path:?} does not start with the gh shim directory {shim_dir:?}"
        );
    }

    /// T149 (#1531, Finding 4, MED, continued): `spawn_env_for` (and the `with_gh_shim_path` it
    /// calls) takes no `daemon.kind` of any sort — unlike, say, `ai_cli_secrets_base` or
    /// `with_host_config_dir` just above, which branch on `Kind::Container`/`Kind::Kubernetes`/
    /// `Kind::Host`/`Kind::Ssh` explicitly, `with_gh_shim_path`'s only inputs are the settings'
    /// `data_dir` and this process's own executable path. This test exercises that directly: a
    /// `DaemonState` with each one of the four kinds loaded into `self.config` (the same
    /// `ConfigRuntime` a real daemon installs at startup) still gets the shim directory first on
    /// `spawn_env_for`'s `PATH`, proving the wiring does not depend on which kind is configured.
    ///
    /// This is the honest ceiling of what this sandbox can exercise: there is no real SSH host or
    /// Kubernetes cluster here to spawn an actual remote or pod session through, so this does not
    /// claim an end-to-end spawn for those kinds — only that the one function every session kind's
    /// spawn goes through (`spawn_env_for`, called from exactly three non-test sites in this
    /// file — `env_include_vars_for`, and two session-spawn call sites — none of them inside a
    /// kind-conditional branch, confirmed by grep, not merely asserted here) is not
    /// kind-gated at the unit level, for all four kinds the configuration can name.
    #[test]
    fn the_gh_shim_reaches_every_configured_daemon_kind() {
        use micold_core::platform::daemon_config::Kind;

        for kind in ["host", "ssh", "container", "kubernetes"] {
            let store = tempfile::tempdir().unwrap();
            let (state, _dir) = daemon(store.path());
            let config_dir = tempfile::tempdir().unwrap();
            let file = config_dir.path().join("daemon.toml");
            std::fs::write(
                &file,
                format!("schema = 1\n[daemon]\nname = \"t\"\nkind = \"{kind}\"\n"),
            )
            .unwrap();
            let runtime = std::sync::Arc::new(
                crate::platform::config_watch::ConfigRuntime::open(&file).unwrap(),
            );
            assert!(
                matches!(
                    runtime.current().daemon.kind,
                    Kind::Host | Kind::Ssh | Kind::Container | Kind::Kubernetes
                ),
                "{kind} parsed to a real Kind"
            );
            state.set_config(runtime);

            let cwd = tempfile::tempdir().unwrap();
            let shim_dir = gh_shim_bin_dir().expect("a data directory to put the shim in");
            let resolved = state.spawn_env_for(cwd.path());
            let path = resolved
                .vars
                .iter()
                .find(|(k, _)| k == "PATH")
                .map(|(_, v)| v.clone())
                .expect("a PATH in the spawn environment");
            let prefix = format!("{}{}", shim_dir.display(), ':');
            assert!(
                path.starts_with(&prefix),
                "kind {kind}: PATH {path:?} does not start with the gh shim directory {shim_dir:?}"
            );
        }
    }

    /// 1439 setup-turn S1: a daemon in its container with an `offered.json` of its own (an
    /// app-owned sandbox) has one setup turn; without one (host and remote daemons) it has none.
    #[test]
    fn setup_turn_only_on_a_sandbox_daemon_with_an_offer_of_its_own() {
        let store = tempfile::tempdir().unwrap();
        let (state, dir) = daemon(store.path());
        // A host daemon sees the container's offer through the mounted state directory; one
        // listing no CLI passes the ownership check, yet the host gets no turn (review A-F1).
        offer(&dir, &[]);
        assert!(state.setup_turn().is_none(), "host daemon: no turn");
        state.set_in_sandbox(true);
        std::fs::remove_file(dir.join("offered.json")).unwrap();
        assert!(state.setup_turn().is_none(), "no offer: no turn");
        offer(&dir, &[]);
        let turn = state.setup_turn().expect("a sandbox daemon has a turn");
        assert!(
            Arc::ptr_eq(&turn, &state.setup_turn().unwrap()),
            "one turn per daemon"
        );
        let elsewhere = bin_of(store.path(), "other-bin", &[AiCli::ClaudeCode]);
        offer(&dir, &[(AiCli::ClaudeCode, &elsewhere)]);
        assert!(
            state.setup_turn().is_none(),
            "another daemon's offer is not this daemon's"
        );
    }

    /// 1289 A2 (b): an `offered.json` that lists no CLI still adds the two home folders, and
    /// `MISE_DATA_DIR` from the resolved environment names the shims folder (FR-002).
    #[cfg(unix)]
    #[test]
    fn an_empty_offer_still_adds_the_home_folders() {
        let store = tempfile::tempdir().unwrap();
        let (state, dir) = daemon(store.path());
        offer(&dir, &[]);
        resolve_with(
            &state,
            store.path(),
            &[
                "HOME=/home/u".into(),
                "MISE_DATA_DIR=/opt/mise".into(),
                "PATH=/usr/bin:/bin".into(),
            ],
        );
        let cwd = tempfile::tempdir().unwrap();
        assert_eq!(
            path_var(&state.env_include_vars_for(cwd.path())),
            "/home/u/.local/bin:/opt/mise/shims:/usr/bin:/bin"
        );
    }

    const INSTALL_ENV: [&str; 3] = ["NPM_CONFIG_PREFIX", "CARGO_INSTALL_ROOT", "GOBIN"];

    /// The install variables among `vars`, in `INSTALL_ENV` order.
    fn install_env_of(vars: &[(String, String)]) -> Vec<(String, String)> {
        INSTALL_ENV
            .iter()
            .flat_map(|name| vars.iter().filter(move |(k, _)| k == name).cloned())
            .collect()
    }

    fn install_env_pairs(want: &[(&str, &str)]) -> Vec<(String, String)> {
        want.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    /// `own` as a daemon's own environment, for [`DaemonState::with_sandbox_env`].
    fn own_env<'a>(
        own: &'a [(&'a str, &'a str)],
    ) -> impl Fn(&str) -> Option<std::ffi::OsString> + 'a {
        move |name| {
            own.iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| std::ffi::OsString::from(v))
        }
    }

    /// 1439 A8 (contract sandbox-install-env I1, I2, I4): every spawn of a daemon with an
    /// `offered.json` of its own gets the three install defaults under the resolved `HOME`, unless
    /// this process's own environment names one, and its `PATH` is ordered as before (1289 P2).
    #[cfg(unix)]
    #[test]
    fn install_env_defaults_reach_a_sandbox_spawn_under_the_resolved_home() {
        let store = tempfile::tempdir().unwrap();
        let (state, dir) = daemon(store.path());
        offer(&dir, &[]);
        resolve_with(
            &state,
            store.path(),
            &[
                "HOME=/home/u".into(),
                // Empty counts as unset, so this test process's own value cannot win (#2418).
                "MISE_DATA_DIR=".into(),
                "PATH=/usr/bin:/bin".into(),
            ],
        );
        let cwd = tempfile::tempdir().unwrap();
        let vars = state.env_include_vars_for(cwd.path());
        let defaults = [
            ("NPM_CONFIG_PREFIX", "/home/u/.local", "npm_config_prefix"),
            ("CARGO_INSTALL_ROOT", "/home/u/.local", "CARGO_INSTALL_ROOT"),
            ("GOBIN", "/home/u/.local/bin", "GOBIN"),
        ];
        // The daemon's own value wins (I2), so one this test process happens to have is left out.
        let unset = |name: &str| std::env::var_os(name).is_none_or(|v| v.is_empty());
        let want: Vec<(&str, &str)> = defaults
            .iter()
            .filter(|(name, _, alias)| unset(name) && unset(alias))
            .map(|(name, value, _)| (*name, *value))
            .collect();
        assert_eq!(install_env_of(&vars), install_env_pairs(&want));
        assert_eq!(
            path_var(&vars),
            "/home/u/.local/bin:/home/u/.local/share/mise/shims:/usr/bin:/bin",
            "the PATH is the one 1289 orders"
        );
        let resolved = state.with_sandbox_env(state.resolved_env_for(cwd.path()), own_env(&[]));
        assert_eq!(
            install_env_of(&resolved.vars),
            install_env_pairs(&[
                ("NPM_CONFIG_PREFIX", "/home/u/.local"),
                ("CARGO_INSTALL_ROOT", "/home/u/.local"),
                ("GOBIN", "/home/u/.local/bin"),
            ])
        );
        assert_eq!(path_var(&resolved.vars), path_var(&vars));
    }

    /// 1439 A8 (I2): a value environment-include sets is kept unchanged and the others are added.
    #[cfg(unix)]
    #[test]
    fn install_env_keeps_a_value_set_by_environment_include() {
        let store = tempfile::tempdir().unwrap();
        let (state, dir) = daemon(store.path());
        offer(&dir, &[]);
        resolve_with(
            &state,
            store.path(),
            &["HOME=/home/u".into(), "GOBIN=/opt/go/bin".into()],
        );
        let cwd = tempfile::tempdir().unwrap();
        let resolved = state.with_sandbox_env(state.resolved_env_for(cwd.path()), own_env(&[]));
        assert_eq!(
            install_env_of(&resolved.vars),
            install_env_pairs(&[
                ("NPM_CONFIG_PREFIX", "/home/u/.local"),
                ("CARGO_INSTALL_ROOT", "/home/u/.local"),
                ("GOBIN", "/opt/go/bin"),
            ])
        );
    }

    /// 1439 A8 (I2): the daemon's own environment is not overridden (lower-case
    /// `npm_config_prefix` included), and its `HOME` serves when the resolved one has none.
    #[cfg(unix)]
    #[test]
    fn install_env_does_not_override_the_daemons_own_environment() {
        let store = tempfile::tempdir().unwrap();
        let (state, dir) = daemon(store.path());
        offer(&dir, &[]);
        let cwd = tempfile::tempdir().unwrap();
        let own = [
            ("HOME", "/h"),
            ("CARGO_INSTALL_ROOT", "/daemon/cargo"),
            ("npm_config_prefix", "/daemon/npm"),
        ];
        let resolved = state.with_sandbox_env(state.resolved_env_for(cwd.path()), own_env(&own));
        assert_eq!(
            install_env_of(&resolved.vars),
            install_env_pairs(&[("GOBIN", "/h/.local/bin")])
        );
    }

    /// 1439 A8 (I1): without an `offered.json` (host and remote daemons) no install variable is
    /// added.
    #[cfg(unix)]
    #[test]
    fn install_env_none_without_an_offer() {
        let store = tempfile::tempdir().unwrap();
        let (state, _dir) = daemon(store.path());
        resolve_with(&state, store.path(), &["HOME=/home/u".into()]);
        let cwd = tempfile::tempdir().unwrap();
        assert_eq!(
            install_env_of(&state.env_include_vars_for(cwd.path())),
            install_env_pairs(&[])
        );
        let resolved = state.with_sandbox_env(state.resolved_env_for(cwd.path()), own_env(&[]));
        assert_eq!(install_env_of(&resolved.vars), install_env_pairs(&[]));
    }

    /// An `offered.json` of the daemon's own offering `clis`, their `bin` under its `ai-clis`.
    fn offer_own(dir: &Path, clis: &[AiCli]) {
        let bin = bin_of(dir, "bin", clis);
        let entries: Vec<(AiCli, &Path)> = clis.iter().map(|c| (*c, bin.as_path())).collect();
        offer(dir, &entries);
    }

    /// 1439 FR-019 (BUG-1500): a sandbox daemon offering Claude Code and Codex writes the agent
    /// guide and merges the marked block into both CLIs' instruction files under its `HOME`,
    /// keeping the user's text; a second start changes no byte.
    #[cfg(unix)]
    #[test]
    fn agent_guide_written_on_a_sandbox_daemon_and_kept_idempotent() {
        use micold_core::fleet::sandbox::agent_guide::{BEGIN, GUIDE};
        let store = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let (state, dir) = daemon(store.path());
        offer_own(&dir, &[AiCli::ClaudeCode, AiCli::Codex]);
        let claude = home.path().join(".claude/CLAUDE.md");
        std::fs::create_dir_all(claude.parent().unwrap()).unwrap();
        std::fs::write(&claude, "my own rule\n").unwrap();
        let home_str = home.path().to_str().unwrap();
        let own = [("HOME", home_str)];
        let read = |files: &[&PathBuf]| -> Vec<String> {
            files
                .iter()
                .map(|f| std::fs::read_to_string(f).unwrap())
                .collect()
        };

        state.write_agent_guide(own_env(&own));

        let guide = home.path().join(".micold/AGENTS.md");
        assert_eq!(std::fs::read_to_string(&guide).unwrap(), GUIDE);
        let codex = home.path().join(".codex/AGENTS.md");
        let first = read(&[&claude, &codex]);
        assert!(first[0].starts_with("my own rule\n\n"), "{}", first[0]);
        for text in &first {
            assert!(text.contains(BEGIN), "{text}");
            assert!(text.contains(&guide.display().to_string()), "{text}");
        }

        state.write_agent_guide(own_env(&own));
        assert_eq!(read(&[&claude, &codex]), first);
    }

    /// 1439 FR-019: only an offered CLI's file gets the block; an offer listing no CLI (no agent,
    /// and what a host daemon may see through the mounted state directory) and no offer at all
    /// write nothing.
    #[cfg(unix)]
    #[test]
    fn agent_guide_only_for_offered_clis_and_nothing_without_one() {
        let store = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let (state, dir) = daemon(store.path());
        let home_str = home.path().to_str().unwrap();
        let own = [("HOME", home_str)];
        let empty = |home: &Path| std::fs::read_dir(home).unwrap().count() == 0;

        state.write_agent_guide(own_env(&own));
        assert!(empty(home.path()), "no offer: nothing written");
        offer(&dir, &[]);
        state.write_agent_guide(own_env(&own));
        assert!(empty(home.path()), "an offer of no CLI: nothing written");

        offer_own(&dir, &[AiCli::ClaudeCode]);
        state.write_agent_guide(own_env(&own));
        assert!(home.path().join(".micold/AGENTS.md").is_file());
        assert!(home.path().join(".claude/CLAUDE.md").is_file());
        assert!(!home.path().join(".codex").exists(), "Codex is not offered");
    }

    /// 1439 FR-019: a file that cannot be written is logged while the others are still written.
    #[cfg(unix)]
    #[test]
    fn agent_guide_a_failed_write_is_not_fatal() {
        let store = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let (state, dir) = daemon(store.path());
        offer_own(&dir, &[AiCli::ClaudeCode, AiCli::Codex]);
        // `.claude` is a file, so `.claude/CLAUDE.md` cannot be written.
        std::fs::write(home.path().join(".claude"), "").unwrap();
        let home_str = home.path().to_str().unwrap();
        state.write_agent_guide(own_env(&[("HOME", home_str)]));
        assert!(home.path().join(".micold/AGENTS.md").is_file());
        assert!(home.path().join(".codex/AGENTS.md").is_file());
    }

    /// 1289 A2 (c), FR-008: without an `offered.json` (host and remote daemons) the resolved
    /// `PATH` is passed on byte for byte.
    #[cfg(unix)]
    #[test]
    fn without_an_offer_the_resolved_path_is_unchanged() {
        let store = tempfile::tempdir().unwrap();
        let (state, _dir) = daemon(store.path());
        resolve_with(
            &state,
            store.path(),
            // `/usr/bin` and `/bin` stay on it: the script's environment is read back with `env`.
            &["HOME=/home/u".into(), "PATH=/a:/usr/bin:/a:/bin".into()],
        );
        let cwd = tempfile::tempdir().unwrap();
        assert_eq!(
            path_var(&state.env_include_vars_for(cwd.path())),
            "/a:/usr/bin:/a:/bin"
        );
    }

    /// 1289 A3, US1 scenario 5 and FR-007: a `claude` in the home's `.local/bin` neither runs
    /// ahead of the offered one nor gets offered on its own, while a tool in mise's shims folder
    /// is found on the path the availability check walks.
    #[cfg(unix)]
    #[test]
    fn a_home_copy_of_a_cli_is_not_offered_ahead_and_a_shim_resolves() {
        let store = tempfile::tempdir().unwrap();
        let (state, dir) = daemon(store.path());
        let home = store.path().join("home");
        let local_bin = bin_of(&home, ".local/bin", &[AiCli::ClaudeCode]);
        let shims = home.join(".local/share/mise/shims");
        std::fs::create_dir_all(&shims).unwrap();
        std::fs::write(shims.join("probe-tool"), b"#!/bin/sh\n").unwrap();
        resolve_with(
            &state,
            store.path(),
            &[
                format!("HOME={}", home.display()),
                "MISE_DATA_DIR=".into(),
                format!("XDG_DATA_HOME={}", home.join(".local/share").display()),
                "PATH=/usr/bin:/bin".into(),
            ],
        );
        let cwd = tempfile::tempdir().unwrap();

        let bin = bin_of(&dir, "claude-bin", &[AiCli::ClaudeCode]);
        offer(&dir, &[(AiCli::ClaudeCode, &bin)]);
        let path = state.spawn_path_for(cwd.path());
        assert_eq!(found_in(&path, "claude"), Some(bin.clone()));
        assert_eq!(state.availability_in(cwd.path()).0, [AiCli::ClaudeCode]);
        assert_eq!(found_in(&path, "probe-tool"), Some(shims));

        let pi = bin_of(&dir, "pi-bin", &[AiCli::Pi]);
        offer(&dir, &[(AiCli::Pi, &pi)]);
        assert_eq!(
            found_in(&state.spawn_path_for(cwd.path()), "claude"),
            Some(local_bin)
        );
        assert_eq!(state.availability_in(cwd.path()).0, [AiCli::Pi]);
    }

    /// Review M1 A-F3, US1 scenario 5: an offered CLI whose own `bin` folder lacks it, or is
    /// missing, is not offered, even though a `claude` in the home's `.local/bin` resolves on the
    /// spawn `PATH`: that copy is not the one the application installed.
    #[cfg(unix)]
    #[test]
    fn an_offered_cli_missing_from_its_bin_is_not_offered_through_a_home_copy() {
        let store = tempfile::tempdir().unwrap();
        let (state, dir) = daemon(store.path());
        let home = store.path().join("home");
        bin_of(&home, ".local/bin", &[AiCli::ClaudeCode]);
        resolve_with(
            &state,
            store.path(),
            &[
                format!("HOME={}", home.display()),
                "MISE_DATA_DIR=".into(),
                "PATH=/usr/bin:/bin".into(),
            ],
        );
        let cwd = tempfile::tempdir().unwrap();

        let empty = bin_of(&dir, "claude-bin", &[]);
        offer(&dir, &[(AiCli::ClaudeCode, &empty)]);
        assert!(found_in(&state.spawn_path_for(cwd.path()), "claude").is_some());
        assert!(
            state.availability_in(cwd.path()).0.is_empty(),
            "bin lacks it"
        );

        offer(&dir, &[(AiCli::ClaudeCode, &dir.join("no-such-bin"))]);
        assert!(
            state.availability_in(cwd.path()).0.is_empty(),
            "bin missing"
        );
    }

    /// FR-008, CI `sandbox_real_history`: the host's state directory is the container's, mounted,
    /// so a host daemon reads the `offered.json` the container's provisioning wrote. Its `bin`
    /// folders are under the container's state directory, not this daemon's `ai-clis`: the offer
    /// is another daemon's, and the host daemon offers and spawns as without one.
    #[cfg(unix)]
    #[test]
    fn another_daemons_offer_in_a_shared_state_directory_changes_nothing() {
        let store = tempfile::tempdir().unwrap();
        let (state, dir) = daemon(store.path());
        let host_bin = bin_of(store.path(), "host-bin", &[AiCli::ClaudeCode]);
        let path = format!("{}:/usr/bin:/bin", host_bin.display());
        resolve_with(
            &state,
            store.path(),
            &[
                "HOME=/home/u".into(),
                "MISE_DATA_DIR=".into(),
                format!("PATH={path}"),
            ],
        );
        let cwd = tempfile::tempdir().unwrap();
        offer(
            &dir,
            &[(
                AiCli::ClaudeCode,
                Path::new("/var/lib/micold-ai-ide/ai-clis/ClaudeCode@1/bin"),
            )],
        );
        assert_eq!(path_var(&state.env_include_vars_for(cwd.path())), path);
        assert_eq!(state.availability_in(cwd.path()).0, [AiCli::ClaudeCode]);
    }
}

#[cfg(test)]
mod prompt_lookup_bound_tests {
    use super::*;
    use micold_core::platform::settings::JsonFileSettingsStore;
    use micold_core::workspaces::store::JsonFileStore;

    /// 1161 US4 s6, FR-012: a fresh daemon waits 5 seconds for an issue's title and body, no more.
    #[test]
    fn a_fresh_daemon_waits_five_seconds_for_an_issue() {
        let store = tempfile::tempdir().unwrap();
        let state = DaemonState::new(Catalog::load(
            Box::new(JsonFileStore::at(store.path().join("p.json"))),
            Box::new(JsonFileSettingsStore::at(store.path().join("s.json"))),
        ));
        assert_eq!(
            state.prompt_lookup_bound(),
            std::time::Duration::from_secs(5)
        );
    }
}

#[cfg(test)]
mod live_session_counts_tests {
    use super::*;
    use micold_core::platform::settings::JsonFileSettingsStore;
    use micold_core::sessions::session::{Session, SessionLabel};
    use micold_core::workspaces::depth::Standing;
    use micold_core::workspaces::project::{Availability, Project};
    use micold_core::workspaces::store::{JsonFileStore, ProjectStore};
    use micold_core::workspaces::workspace::Workspace;

    fn record(n: u128, mode: TerminalMode) -> Session {
        Session::restored(
            SessionId::from_uuid(uuid::Uuid::from_u128(n)),
            SessionLocation::Default,
            SessionLabel::Pending,
            mode,
            AiCli::ClaudeCode,
        )
    }

    fn id(n: u128) -> SessionId {
        SessionId::from_uuid(uuid::Uuid::from_u128(n))
    }

    /// A daemon storing the sessions 1 (a worker, no stored role), 2 (stored as a coordinator),
    /// 3 (archived), 4 (a shell, not an AI CLI) and 5 (a worker); none of them runs a process.
    fn daemon() -> (DaemonState, tempfile::TempDir) {
        let store = tempfile::tempdir().unwrap();
        let project = PathBuf::from("/tmp/live-counts-project");
        let mut coordinator = record(2, TerminalMode::AiCli);
        coordinator.standing = Some(Standing::coordinator_area());
        let mut archived = record(3, TerminalMode::AiCli);
        archived.archive();
        let workspace = Workspace {
            projects: vec![Project::new(project.clone(), true, Availability::Available)],
            active: Some(project.clone()),
            sessions: [(
                project,
                vec![
                    record(1, TerminalMode::AiCli),
                    coordinator,
                    archived,
                    record(4, TerminalMode::Regular),
                    record(5, TerminalMode::AiCli),
                ],
            )]
            .into(),
            ..Default::default()
        };
        JsonFileStore::at(store.path().join("projects.json"))
            .save(&workspace)
            .unwrap();
        let state = DaemonState::new(Catalog::load(
            Box::new(JsonFileStore::at(store.path().join("projects.json"))),
            Box::new(JsonFileSettingsStore::at(
                store.path().join("settings.json"),
            )),
        ));
        (state, store)
    }

    /// FR-005: stored sessions that run nothing count for nothing.
    #[test]
    fn stored_sessions_with_no_process_count_for_nobody() {
        let (state, _store) = daemon();
        assert_eq!(state.live_session_counts(), (0, 0));
    }

    /// FR-005: a session still starting counts, by its stored role; an archived session and a
    /// non-AI-CLI session count for neither, and a coordinator is not a worker.
    #[test]
    fn starting_sessions_count_by_stored_role_and_archived_and_shell_sessions_not() {
        let (state, _store) = daemon();
        state.begin_start(id(1));
        assert_eq!(state.live_session_counts(), (1, 0), "a worker starting");
        state.begin_start(id(2));
        assert_eq!(
            state.live_session_counts(),
            (1, 1),
            "a coordinator starting"
        );
        state.begin_start(id(3));
        state.begin_start(id(4));
        assert_eq!(
            state.live_session_counts(),
            (1, 1),
            "archived and shell sessions count for neither"
        );
        state.begin_start(id(5));
        assert_eq!(state.live_session_counts(), (2, 1));
        state.finish_start(id(1));
        assert_eq!(
            state.live_session_counts(),
            (1, 1),
            "a finished start is not live"
        );
    }
}

#[cfg(test)]
mod setup_lock_tests {
    use super::*;
    use micold_core::platform::settings::JsonFileSettingsStore;
    use micold_core::workspaces::store::JsonFileStore;

    /// Review A-F2: a setup run's output is kept without the daemon-wide lock, so a noisy install
    /// never waits on (or holds up) the sessions' state.
    #[test]
    fn keeping_setup_output_does_not_wait_on_the_state_lock() {
        let store = tempfile::tempdir().unwrap();
        let state = DaemonState::new(Catalog::load(
            Box::new(JsonFileStore::at(store.path().join("p.json"))),
            Box::new(JsonFileSettingsStore::at(store.path().join("s.json"))),
        ));
        let key = (
            PathBuf::from("/p"),
            micold_core::sessions::session::SessionLocation::Default,
        );
        let held = state.lock();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            s.spawn(|| {
                state.setup(|runs, _| {
                    runs.push(
                        &key,
                        micold_core::workspaces::setup::RunId(1),
                        micold_core::platform::process::Stream::Stdout,
                        b"x\n",
                    );
                });
                tx.send(()).unwrap();
            });
            let pushed = rx.recv_timeout(std::time::Duration::from_secs(2));
            drop(held);
            assert!(pushed.is_ok(), "the push waited on the state lock");
        });
    }
}

#[cfg(test)]
mod container_home_tests {
    use super::*;
    use std::ffi::OsStr;

    /// #1459: a container daemon whose `HOME` is not `MICOLD_HOME` writes user data into the image
    /// layer; it takes `MICOLD_HOME` instead, and only in a container.
    #[test]
    fn a_container_daemon_takes_micold_home_as_its_home() {
        let fix = |image, micold: Option<&str>, home: Option<&str>| {
            container_home_fix(image, micold.map(OsStr::new), home.map(OsStr::new))
        };
        assert_eq!(
            fix("img", Some("/home/jaro"), Some("/home/node")),
            Some(PathBuf::from("/home/jaro"))
        );
        assert_eq!(
            fix("img", Some("/home/jaro"), None),
            Some(PathBuf::from("/home/jaro"))
        );
        assert_eq!(fix("img", Some("/home/jaro"), Some("/home/jaro")), None);
        assert_eq!(fix("img", None, Some("/home/node")), None);
        assert_eq!(fix("img", Some(""), Some("/home/node")), None);
        assert_eq!(fix("", Some("/home/jaro"), Some("/home/node")), None);
    }
}

/// `remotes` with each SSH alias of github.com in `known` (#1475) rewritten to its
/// `ssh://git@github.com/…` form, then, for a host-process daemon only, any other alias this
/// machine's own `ssh -G` resolves to github.com. A container daemon has no `~/.ssh` and never
/// asks its own `ssh`. Blocking.
pub fn resolve_ssh_aliases_known(
    known: &std::collections::BTreeSet<String>,
    remotes: Vec<micold_core::workspaces::git::GitRemote>,
) -> Vec<micold_core::workspaces::git::GitRemote> {
    let host_ssh: micold_core::trackers::github::HostResolver<'_> =
        &micold_core::trackers::github::ssh_resolved_hostname;
    let fallback = crate::access::git_credential::credential_root()
        .is_none()
        .then_some(host_ssh);
    let resolve = micold_core::trackers::github::known_github_aliases(known, fallback);
    micold_core::trackers::github::resolve_ssh_aliases_with(remotes, &resolve)
}

#[cfg(test)]
mod location_wait_tests {
    use super::*;
    use micold_core::coordination::work_order::TaskId;
    use micold_core::platform::settings::JsonFileSettingsStore;
    use micold_core::workspaces::store::JsonFileStore;

    /// A daemon, a location directory with no session, and a `location` order `client` sent for
    /// it (its `SessionCreate` not yet arrived), already asked to end by the orchestrator.
    fn waiting(store: &Path, client: ClientId) -> (DaemonState, PathBuf, TaskId) {
        let state = DaemonState::new(Catalog::load(
            Box::new(JsonFileStore::at(store.join("p.json"))),
            Box::new(JsonFileSettingsStore::at(store.join("s.json"))),
        ));
        let cwd = store.join("loc");
        std::fs::create_dir_all(&cwd).unwrap();
        let task = TaskId::for_location("p#");
        state
            .begin_location_task(client, &task, "github.com/o/r", None, &[], &[], None, &cwd)
            .unwrap();
        state.end_task_asked(&task);
        assert_eq!(state.task_at(&cwd), Some(task.clone()), "the wait keeps it");
        (state, cwd, task)
    }

    /// Review A round 2 F2: a client that drops its link before its `SessionCreate` waits no more,
    /// so the location's task ends with it rather than outliving the orchestrator's `EndTask`.
    #[test]
    fn a_wait_ends_when_its_client_disconnects() {
        let store = tempfile::tempdir().unwrap();
        let (state, cwd, _) = waiting(store.path(), 7);
        state.deregister(8);
        assert!(
            state.task_at(&cwd).is_some(),
            "another client's leaving keeps it"
        );
        state.deregister(7);
        assert_eq!(state.task_at(&cwd), None, "the task outlived its client");
    }

    /// Review A round 2 F2: a wait past its deadline ends a vacant location's task on the next
    /// tick, with nothing else removing a session to run the check.
    #[test]
    fn an_expired_wait_ends_a_vacant_locations_task() {
        let store = tempfile::tempdir().unwrap();
        let (state, cwd, _) = waiting(store.path(), 7);
        state.expire_location_waits_at(Instant::now());
        assert!(state.task_at(&cwd).is_some(), "a live wait keeps it");
        state.expire_location_waits_at(
            Instant::now() + LOCATION_WAIT + std::time::Duration::from_secs(1),
        );
        assert_eq!(state.task_at(&cwd), None, "the expired wait kept the task");
    }

    /// BUG-2222: a location's task shared with an agent's session lives while either location
    /// is used: the vacant one drops only its own entry, and the last one ends the task.
    #[test]
    fn a_shared_task_lives_while_any_of_its_locations_is_used() {
        let store = tempfile::tempdir().unwrap();
        let (state, from, task) = waiting(store.path(), 7);
        let cwd = store.path().join("agents");
        state.share_location_task(&from, &cwd);
        assert_eq!(state.task_at(&cwd), Some(task.clone()), "not shared");
        state.location_create_settled(7, &from);
        assert_eq!(state.task_at(&from), None, "the vacant location kept it");
        assert_eq!(
            state.task_at(&cwd),
            Some(task.clone()),
            "ended under the agent's"
        );
        assert!(state.task_tokens().holds(&task));
        state.location_create_settled(AGENT_CLIENT, &cwd);
        assert_eq!(state.task_at(&cwd), None);
        assert!(
            !state.task_tokens().holds(&task),
            "the last location left it held"
        );
    }

    /// BUG-2222: the location's own order (a prompt or a create from the web client) takes over
    /// the task its agent-made session shares, which goes on for the agent's location.
    #[test]
    fn a_locations_own_order_takes_over_a_shared_task() {
        let store = tempfile::tempdir().unwrap();
        let (state, from, task) = waiting(store.path(), 7);
        let cwd = store.path().join("agents");
        state.share_location_task(&from, &cwd);
        let own = TaskId::for_location("p#agents");
        state
            .begin_location_task(8, &own, "github.com/o/r", None, &[], &[], None, &cwd)
            .unwrap();
        assert_eq!(state.task_at(&cwd), Some(own));
        assert_eq!(state.task_at(&from), Some(task));
    }

    /// Review A F1 (BUG-2222): the sessions already in a location keep the socket of the shared
    /// task a takeover replaced, so it lives until that location is vacant too.
    #[test]
    fn a_taken_over_shared_task_lives_while_its_location_is_used() {
        let store = tempfile::tempdir().unwrap();
        let (state, from, task) = waiting(store.path(), 7);
        let cwd = store.path().join("agents");
        state.share_location_task(&from, &cwd);
        let own = TaskId::for_location("p#agents");
        state
            .begin_location_task(8, &own, "github.com/o/r", None, &[], &[], None, &cwd)
            .unwrap();
        state.location_create_settled(7, &from);
        assert!(
            state.task_tokens().holds(&task),
            "ended under the sessions that use its socket"
        );
        state.location_create_settled(AGENT_CLIENT, &cwd);
        state.location_create_settled(8, &cwd);
        assert!(!state.task_tokens().holds(&task), "outlived its locations");
        assert!(!state.task_tokens().holds(&own));
    }

    /// Review A F2 (BUG-2222): only a shared task gives way to a location's own order; another
    /// location's task held there keeps it, and the order is refused as before.
    #[test]
    fn a_location_order_does_not_take_over_a_task_that_is_not_shared() {
        let store = tempfile::tempdir().unwrap();
        let (state, cwd, task) = waiting(store.path(), 7);
        let other = TaskId::for_location("p#other");
        let begun =
            state.begin_location_task(8, &other, "github.com/o/r", None, &[], &[], None, &cwd);
        assert_eq!(
            begun.map_err(|e| e.kind()),
            Err(std::io::ErrorKind::AlreadyExists)
        );
        assert_eq!(state.task_at(&cwd), Some(task));
        assert!(
            !state.task_tokens().holds(&other),
            "the refused task is held"
        );
    }

    /// Review A F3 (BUG-2222): two agent starts in one location each keep it until their own is
    /// done: the first to finish does not end the other's wait.
    #[test]
    fn each_agent_start_in_a_location_keeps_its_own_wait() {
        let store = tempfile::tempdir().unwrap();
        let (state, from, task) = waiting(store.path(), 7);
        let cwd = store.path().join("agents");
        assert!(state.share_location_task(&from, &cwd));
        assert!(state.share_location_task(&from, &cwd));
        assert!(
            !state.share_location_task(&store.path().join("none"), &cwd),
            "a start with no task to share set a wait its guard ends"
        );
        state.location_create_settled(AGENT_CLIENT, &cwd);
        state.location_create_settled(7, &from);
        assert_eq!(
            state.task_at(&cwd),
            Some(task),
            "the other start lost its wait"
        );
    }

    /// Review A F5 (BUG-2222): an agent's start may run past `LOCATION_WAIT` (a clone, the setup
    /// hooks); its wait lasts until the start is done, not until the deadline of a client's.
    #[test]
    fn an_agent_start_keeps_its_wait_past_a_clients_deadline() {
        let store = tempfile::tempdir().unwrap();
        let (state, from, task) = waiting(store.path(), 7);
        let cwd = store.path().join("agents");
        state.share_location_task(&from, &cwd);
        state.expire_location_waits_at(
            Instant::now() + LOCATION_WAIT + std::time::Duration::from_secs(1),
        );
        assert_eq!(state.task_at(&from), None, "the client's wait outlived it");
        assert_eq!(state.task_at(&cwd), Some(task), "expired under the start");
    }

    /// Review A F1 (#2175 M17): a location order with no token (it carries only upstream
    /// credentials) must not point the sessions' git at a task socket that reports a missing
    /// token: the user's own git credentials keep applying, as before the order was sent.
    #[test]
    fn a_tokenless_location_order_leaves_the_sessions_git_alone() {
        let store = tempfile::tempdir().unwrap();
        let (state, cwd, _) = waiting(store.path(), 7);
        let env = state.task_env_for(&cwd);
        assert!(
            env.iter()
                .all(|(k, _)| k == crate::access::git_identity::MISSING_ENV),
            "git was pointed at a task socket with no token behind it: {env:?}"
        );
    }

    fn bare_state(store: &Path) -> DaemonState {
        DaemonState::new(Catalog::load(
            Box::new(JsonFileStore::at(store.join("p.json"))),
            Box::new(JsonFileSettingsStore::at(store.join("s.json"))),
        ))
    }

    /// The session's `GIT_CONFIG_*` entries, in order, from a merged environment.
    fn git_entries(env: &std::collections::BTreeMap<String, String>) -> Vec<(String, String)> {
        let count: usize = env["GIT_CONFIG_COUNT"].parse().unwrap();
        (0..count)
            .map(|i| {
                (
                    env[&format!("GIT_CONFIG_KEY_{i}")].clone(),
                    env[&format!("GIT_CONFIG_VALUE_{i}")].clone(),
                )
            })
            .collect()
    }

    /// #2248 (T071): the order's `git_identity` reaches the task's environment through every way a
    /// task begins: a session order with a token, one without, and a location order with no token.
    #[cfg(unix)]
    #[test]
    fn a_task_env_carries_the_orders_identity_for_each_way_a_task_begins() {
        use micold_core::access::scoped_credential::SecretToken;
        use micold_core::coordination::work_order::{HandedToken, TaskId};
        use micold_core::workspaces::project_registry::GitIdentity;
        let store = tempfile::tempdir().unwrap();
        let state = bare_state(store.path());
        let ada = GitIdentity {
            name: "Ada L".into(),
            email: "ada@example.org".into(),
        };
        let token = HandedToken::new("org", SecretToken::new("ghp_identity_test"));
        let dirs: Vec<_> = (0..4).map(|_| tempfile::tempdir().unwrap()).collect();
        state
            .begin_session_task(
                &TaskId::new("a"),
                "p",
                Some(&token),
                &[],
                &[],
                Some(&ada),
                dirs[0].path(),
            )
            .unwrap();
        state
            .begin_session_task(
                &TaskId::new("b"),
                "p",
                None,
                &[],
                &[],
                Some(&ada),
                dirs[1].path(),
            )
            .unwrap();
        state
            .begin_session_task(&TaskId::new("c"), "p", None, &[], &[], None, dirs[2].path())
            .unwrap();
        state
            .begin_location_task(
                1,
                &TaskId::new("d"),
                "p",
                None,
                &[],
                &[],
                Some(&ada),
                dirs[3].path(),
            )
            .unwrap();
        let env = |i: usize| -> std::collections::BTreeMap<String, String> {
            state.task_env_for(dirs[i].path()).into_iter().collect()
        };
        for i in [0, 1, 3] {
            let e = env(i);
            assert_eq!(e["GIT_AUTHOR_NAME"], "Ada L", "{e:?}");
            assert_eq!(e["GIT_COMMITTER_EMAIL"], "ada@example.org", "{e:?}");
        }
        for i in [0, 1] {
            let entries = git_entries(&env(i));
            assert!(entries
                .iter()
                .any(|(k, v)| k == "user.useConfigOnly" && v == "true"));
        }
        let none = env(2);
        assert!(!none.contains_key("GIT_AUTHOR_NAME"), "{none:?}");
        // A location order with no token: only the author variables, no `GIT_CONFIG_*` block to
        // replace the session's own (review A F3).
        let tokenless = env(3);
        assert!(
            !tokenless.keys().any(|k| k.starts_with("GIT_CONFIG")),
            "{tokenless:?}"
        );
    }

    /// Review A F2 (#2248): a session with no order of its own (MCP `create_session`) under a
    /// project whose last order carried an author commits as it; the next order without one
    /// clears it.
    #[test]
    fn a_session_with_no_order_gets_the_projects_last_identity() {
        use micold_core::workspaces::project_registry::GitIdentity;
        let store = tempfile::tempdir().unwrap();
        let state = bare_state(store.path());
        let root = Path::new("/p/root");
        let nested = root.join(".claude/worktrees/w");
        assert!(state.task_env_for(&nested).is_empty());
        let ada = GitIdentity {
            name: "Ada L".into(),
            email: "ada@example.org".into(),
        };
        state.remember_project_identity(root, Some(&ada));
        let env: std::collections::BTreeMap<_, _> =
            state.task_env_for(&nested).into_iter().collect();
        assert_eq!(env["GIT_AUTHOR_EMAIL"], "ada@example.org");
        assert_eq!(env[crate::access::git_identity::MISSING_ENV], "");
        assert!(state.task_env_for(Path::new("/p/other")).is_empty());
        state.remember_project_identity(root, None);
        assert!(state.task_env_for(&nested).is_empty());
    }

    /// #2248 (T071): at the spawn-env merge (`passed_env_for` extended over the session's own
    /// variables, last value wins) the task's block replaces the session's wholesale, and its
    /// identity and `useConfigOnly` survive. The session's extras do not (pre-existing, BUG-2248).
    #[cfg(unix)]
    #[test]
    fn the_orders_identity_survives_the_spawn_env_merge() {
        use micold_core::access::scoped_credential::git_env::{session_git_env, SessionGit};
        use micold_core::coordination::work_order::TaskId;
        use micold_core::workspaces::project_registry::GitIdentity;
        let store = tempfile::tempdir().unwrap();
        let state = bare_state(store.path());
        let dir = tempfile::tempdir().unwrap();
        let ada = GitIdentity {
            name: "Ada L".into(),
            email: "ada@example.org".into(),
        };
        state
            .begin_session_task(
                &TaskId::new("t"),
                "p",
                None,
                &[],
                &[],
                Some(&ada),
                dir.path(),
            )
            .unwrap();
        let session_block = session_git_env(&SessionGit {
            bases: &[],
            daemon: "d",
            config: "/c",
            isolate: true,
            ssh_to_https: true,
            fallback: &[],
        });
        let mut merged: std::collections::BTreeMap<String, String> = session_block
            .into_iter()
            .chain([(
                crate::access::git_identity::MISSING_ENV.to_owned(),
                "stale".to_owned(),
            )])
            .collect();
        merged.extend(state.shell_env_for(dir.path()));
        let entries = git_entries(&merged);
        assert!(entries.iter().any(|(k, _)| k == "user.useConfigOnly"));
        assert_eq!(merged["GIT_AUTHOR_NAME"], "Ada L");
        assert_eq!(merged[crate::access::git_identity::MISSING_ENV], "");
    }

    /// Merge of #2175 into M6: a location's order brings its project's allowlist to the sessions
    /// there, and the allowlist goes with the task when the last session leaves.
    #[test]
    fn a_locations_allowlist_lasts_as_long_as_its_task() {
        let store = tempfile::tempdir().unwrap();
        let (state, cwd) = (
            DaemonState::new(Catalog::load(
                Box::new(JsonFileStore::at(store.path().join("p.json"))),
                Box::new(JsonFileSettingsStore::at(store.path().join("s.json"))),
            )),
            store.path().join("loc"),
        );
        std::fs::create_dir_all(&cwd).unwrap();
        let task = TaskId::for_location("p#");
        let names = ["M6_MERGE_PROBE".to_owned()];
        state
            .begin_location_task(7, &task, "github.com/o/r", None, &names, &[], None, &cwd)
            .unwrap();
        assert!(state.env_allowlist_for(&cwd).contains(&names[0]));
        state.end_task_asked(&task);
        state.location_create_settled(7, &cwd);
        assert_eq!(
            state.task_at(&cwd),
            None,
            "the vacant location kept its task"
        );
        assert!(
            !state.env_allowlist_for(&cwd).contains(&names[0]),
            "the ended task's allowlist outlived it"
        );
    }
}

/// The usage of one main-thread assistant message: that API call's own input plus cache reads and
/// writes is the size of the context it saw. A turn's `result.usage` sums every call of the turn,
/// so it can exceed the window and is not used for the context size.
fn assistant_usage(
    event: &micold_core::sessions::structured::StructuredEvent,
) -> Option<micold_core::sessions::structured::Usage> {
    use micold_core::sessions::structured::StructuredEvent;
    let StructuredEvent::Assistant {
        parent_tool_use_id: None,
        raw,
        ..
    } = event
    else {
        return None;
    };
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    serde_json::from_value(value["message"]["usage"].clone()).ok()
}

/// Keep the context an assistant message's usage read: its input plus cache reads and writes, in tokens
/// (#2286 M9). A report with none changes nothing.
fn remember_context(
    map: &Mutex<HashMap<SessionId, u64>>,
    id: SessionId,
    usage: &micold_core::sessions::structured::Usage,
) {
    let read = [
        usage.input_tokens,
        usage.cache_creation_input_tokens,
        usage.cache_read_input_tokens,
    ]
    .into_iter()
    .flatten()
    .fold(0u64, u64::saturating_add);
    if read > 0 {
        if let Ok(mut map) = map.lock() {
            map.insert(id, read);
        }
    }
}

/// The CLI compacted the session's context (#2891): count it, and drop the context size read
/// before it, which no longer holds.
fn note_compaction(
    compactions: &Mutex<HashMap<SessionId, u32>>,
    context_tokens: &Mutex<HashMap<SessionId, u64>>,
    id: SessionId,
) {
    if let Ok(mut map) = compactions.lock() {
        let n = map.entry(id).or_insert(0);
        *n = n.saturating_add(1);
    }
    if let Ok(mut map) = context_tokens.lock() {
        map.remove(&id);
    }
}

#[cfg(test)]
mod context_tests {
    use super::*;
    use micold_core::sessions::structured::Usage;

    #[test]
    fn the_context_comes_from_one_assistant_message_not_the_turns_summed_result() {
        use micold_core::sessions::structured::StructuredEvent;
        let assistant = |parent: Option<&str>| {
            StructuredEvent::Assistant {
            message_id: None,
            blocks: vec![],
            parent_tool_use_id: parent.map(str::to_string),
            model: None,
            error: None,
            raw: r#"{"type":"assistant","message":{"usage":{"input_tokens":3,"cache_creation_input_tokens":1000,"cache_read_input_tokens":99000,"output_tokens":5}}}"#.to_string(),
        }
        };
        let usage = assistant_usage(&assistant(None)).expect("main-thread usage");
        let map = Mutex::new(HashMap::new());
        let id = SessionId(uuid::Uuid::from_u128(2));
        remember_context(&map, id, &usage);
        assert_eq!(map.lock().unwrap().get(&id), Some(&100_003));
        assert!(assistant_usage(&assistant(Some("toolu_1"))).is_none());
    }

    #[test]
    fn a_compaction_is_counted_and_forgets_the_context_read_before_it() {
        let compactions = Mutex::new(HashMap::new());
        let tokens = Mutex::new(HashMap::new());
        let id = SessionId(uuid::Uuid::from_u128(2));
        tokens.lock().unwrap().insert(id, 190_000u64);
        note_compaction(&compactions, &tokens, id);
        note_compaction(&compactions, &tokens, id);
        assert_eq!(compactions.lock().unwrap().get(&id), Some(&2));
        assert!(tokens.lock().unwrap().is_empty());
    }

    #[test]
    fn a_result_keeps_the_context_it_read_and_an_empty_one_changes_nothing() {
        let map = Mutex::new(HashMap::new());
        let id = SessionId(uuid::Uuid::from_u128(1));
        let usage = |i, c, r| Usage {
            input_tokens: i,
            output_tokens: Some(9),
            cache_creation_input_tokens: c,
            cache_read_input_tokens: r,
        };
        remember_context(&map, id, &usage(Some(10), Some(100), Some(1000)));
        assert_eq!(map.lock().unwrap().get(&id), Some(&1110));
        remember_context(&map, id, &usage(None, None, None));
        assert_eq!(map.lock().unwrap().get(&id), Some(&1110));
        remember_context(&map, id, &usage(Some(5), None, None));
        assert_eq!(map.lock().unwrap().get(&id), Some(&5));
    }
}
