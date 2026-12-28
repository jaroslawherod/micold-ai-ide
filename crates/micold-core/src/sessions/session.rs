//! Session domain model and lifecycle state machine (FR-010, FR-015a, FR-020–023a).
//!
//! Pure and unit-testable; no process spawning (that lives behind
//! [`crate::sessions::terminal::TerminalBackend`]). A session is bound to one [`SessionLocation`] — either
//! a worktree (by `dir_name`) or, as of feature 010, the project's own root directory (the
//! "Default" location, constitution v1.3.0) — and one `claude` process; its identity +
//! `claude`-provided title are persisted so it restores across restarts (FR-020). Contract:
//! `contracts/terminal-backend-trait.md`.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Stable session identity — the app-generated UUID passed to `claude --session-id` and used
/// as the `--resume` handle (research R6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SessionId(pub Uuid);

impl SessionId {
    /// Generate a fresh random id for a new session.
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    /// Wrap an existing UUID (persistence / tests).
    pub fn from_uuid(uuid: Uuid) -> Self {
        Self(uuid)
    }
}

impl Default for SessionId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Which AI coding CLI backs a session (feature 026, FR-001).
///
/// A closed enum, not a string: the set of supported CLIs is known at compile time, and "some
/// string a session record happens to contain" is not a provider (Principle V). It carries no
/// behaviour — that lives behind [`crate::sessions::provider::AiCliProvider`], which
/// [`AiCli::provider`] resolves this name to. This is the name you persist and look up.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum AiCli {
    /// Anthropic's `claude` CLI — the default, and every session written before feature 026
    /// (FR-003, FR-013). Being the `Default` is what satisfies both, by never writing anything
    /// down.
    #[default]
    ClaudeCode,
    /// GitHub's `copilot` CLI.
    Copilot,
    /// The `pi` coding agent (feature 029, FR-002). Third rather than special: it is a member of
    /// this list and nothing else, which is what keeps the supported set enumerated once
    /// (FR-021).
    Pi,
    /// OpenAI's `codex` CLI (feature 488).
    Codex,
    /// The `opencode` CLI (feature 488).
    OpenCode,
    /// Google's Antigravity CLI, `agy` (#2740). Structured only: it speaks ACP over stdio and has
    /// no terminal session ([`KindRefusal::TerminalNotSupported`]).
    Antigravity,
}

impl AiCli {
    /// Every variant, in the order the application offers them.
    ///
    /// The UI's menus are built from this, so the order is not incidental — it is what the user
    /// sees. Kept sorted, so this and any `BTreeSet<AiCli>` agree.
    pub const ALL: [AiCli; 6] = [
        AiCli::ClaudeCode,
        AiCli::Copilot,
        AiCli::Pi,
        AiCli::Codex,
        AiCli::OpenCode,
        AiCli::Antigravity,
    ];
}

/// How a session runs its AI CLI (feature 938, data-model *SessionKind*).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SessionKind {
    /// Today's session: the CLI in a pseudo-terminal.
    #[default]
    Terminal,
    /// The CLI over pipes: stream-json for Claude Code, ACP for Antigravity.
    Structured,
}

impl SessionKind {
    /// Whether this is the default kind.
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Terminal)
    }

    /// Whether `provider` can run a session of this kind (FR-003): every CLI but Antigravity runs a
    /// terminal session; only a CLI with [`AiCliProvider::structured_args`] runs a structured one.
    ///
    /// [`AiCliProvider::structured_args`]: crate::sessions::provider::AiCliProvider::structured_args
    pub fn check(self, provider: AiCli) -> Result<(), KindRefusal> {
        match self {
            Self::Terminal if provider == AiCli::Antigravity => {
                Err(KindRefusal::TerminalNotSupported(provider))
            }
            Self::Terminal => Ok(()),
            Self::Structured if provider.provider().structured_args().is_some() => Ok(()),
            Self::Structured => Err(KindRefusal::NotSupported(provider)),
        }
    }
}

/// Why a session of a kind cannot be created.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KindRefusal {
    /// The CLI has no structured mode.
    NotSupported(AiCli),
    /// The CLI runs only structured sessions (Antigravity, #2740).
    TerminalNotSupported(AiCli),
    /// A plain shell runs no AI CLI, so it cannot be structured (#2225 FR-005).
    PlainShell,
    /// The CLI is not one a client may pick yet ([`crate::sessions::provider::offered`], #2740): the daemon
    /// refuses it on every create path.
    NotOffered(AiCli),
}

/// The kind of a **new** session (#2225 FR-001, FR-003, FR-005; data-model *New-session kind
/// resolution*): `provider` is `None` for a plain shell, `structured` is the request's optional
/// flag. Omitted means structured for a CLI that can run structured (Claude Code) and terminal for
/// every other; explicit `false` is terminal; explicit `true` is refused where it cannot run.
/// Restore, resume and restart read the record instead (FR-004).
pub fn resolve_new_kind(
    provider: Option<AiCli>,
    structured: Option<bool>,
) -> Result<SessionKind, KindRefusal> {
    match (provider, structured) {
        (None, Some(false) | None) => Ok(SessionKind::Terminal),
        (None, Some(true)) => Err(KindRefusal::PlainShell),
        (Some(cli), Some(false)) => SessionKind::Terminal
            .check(cli)
            .map(|()| SessionKind::Terminal),
        (Some(cli), Some(true)) => SessionKind::Structured
            .check(cli)
            .map(|()| SessionKind::Structured),
        (Some(cli), None) => Ok(match SessionKind::Structured.check(cli) {
            Ok(()) => SessionKind::Structured,
            Err(_) => SessionKind::Terminal,
        }),
    }
}

impl fmt::Display for KindRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSupported(provider) => write!(
                f,
                "{} has no structured mode: only Claude Code and Antigravity sessions can be structured",
                provider.provider().display_name()
            ),
            Self::TerminalNotSupported(provider) => write!(
                f,
                "{} runs only structured sessions: it has no terminal session",
                provider.provider().display_name()
            ),
            Self::PlainShell => f.write_str("a terminal session cannot be structured"),
            Self::NotOffered(provider) => write!(
                f,
                "{} is not available yet",
                provider.provider().display_name()
            ),
        }
    }
}

/// How a structured session asks before Claude uses a tool (#942, data-model *PermissionMode*,
/// FR-013): the CLI's own permission modes the app sets. Persisted, on the wire, and mutable for a
/// session's life (unlike [`SessionKind`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PermissionMode {
    /// Ask as the user's rules say; the launch adds no mode override (feature 938 FR-006a).
    #[default]
    Default,
    /// Change files without asking.
    AcceptEdits,
    /// Investigate and propose only, until the user approves a plan.
    Plan,
    /// Never ask (`bypassPermissions`).
    Bypass,
    /// The CLI's classifier approves routine requests and hands the rest to the prompt tool
    /// (`auto`, #2206). Declared **last** so the postcard indices of the other modes do not move.
    Auto,
}

impl PermissionMode {
    /// Every mode, in the order a mode control lists them (Auto first, #2206).
    pub const ALL: [PermissionMode; 5] = [
        PermissionMode::Auto,
        PermissionMode::Default,
        PermissionMode::AcceptEdits,
        PermissionMode::Plan,
        PermissionMode::Bypass,
    ];

    /// The CLI's name of the mode: `--permission-mode`, `set_permission_mode` and the
    /// `permissionMode` it reports (research R6).
    pub fn cli_name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::AcceptEdits => "acceptEdits",
            Self::Plan => "plan",
            Self::Bypass => "bypassPermissions",
            Self::Auto => "auto",
        }
    }

    /// The mode the CLI reports by `name`, or `None` for a mode the app never sets (`dontAsk`,
    /// `manual`, ...), which leaves the persisted mode unchanged (FR-013).
    pub fn from_cli(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.cli_name() == name)
    }

    /// The mode's name as the user reads it (spec *Permission mode*).
    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::AcceptEdits => "Accept edits",
            Self::Plan => "Plan",
            Self::Bypass => "Bypass",
            Self::Auto => "Auto",
        }
    }

    /// Whether this is the default mode (every session that chose none, FR-013).
    pub fn is_default(&self) -> bool {
        matches!(self, Self::Default)
    }
}

/// Why a session's permission mode cannot be set (#942, data-model *PermissionMode*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeRefusal {
    /// Only a structured session has a permission mode; a terminal one keeps its CLI's own
    /// permission configuration (FR-018).
    NotStructured,
}

impl fmt::Display for ModeRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotStructured => f.write_str(
                "Only a structured session has a permission mode: a terminal session keeps its CLI's own permission settings",
            ),
        }
    }
}

impl SessionKind {
    /// Whether a session of this kind can be created in `mode` (FR-018): any kind in `Default`,
    /// only a structured session in another mode.
    pub fn check_mode(self, mode: PermissionMode) -> Result<(), ModeRefusal> {
        match self {
            Self::Terminal if !mode.is_default() => Err(ModeRefusal::NotStructured),
            _ => Ok(()),
        }
    }
}

/// The sidebar label for a session — read from the AI CLI's own records, never user-entered
/// (FR-011a).
///
/// Three kinds, in rising precedence: nothing yet, a label derived from the first turn, the CLI's
/// own title (feature 032, FR-005). A title replaces a label; a label only ever fills a `Pending`
/// session; nothing goes back to `Pending` (data-model *Transitions*).
///
/// `Derived` is declared **last** so the variant indices `Pending` and `Named` already have on the
/// wire do not move (postcard encodes the index).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionLabel {
    /// No title and no label yet; show a neutral placeholder.
    Pending,
    /// The title the session's AI CLI recorded for it.
    Named(String),
    /// A label derived from the first thing the user typed in the conversation (feature 032,
    /// FR-002), for a session its AI CLI never titled. Shown exactly like a title (D7), and
    /// replaced by one when it arrives (FR-006).
    Derived(String),
}

impl SessionLabel {
    /// The text to display (placeholder while pending).
    pub fn display(&self) -> &str {
        match self {
            SessionLabel::Pending => "New session",
            SessionLabel::Named(name) => name,
            SessionLabel::Derived(label) => label,
        }
    }
}

/// Runtime state of a session's `claude` process (FR-016, FR-022/022a). Never persisted.
///
/// Not `Copy`: `Failed` carries the sentence explaining it (010 BUG-017). The alternative was to
/// keep the reason somewhere beside the state, which is what the daemon had to do for start
/// failures precisely because this enum had nowhere to put one — two records of the same fact, able
/// to disagree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionLifecycle {
    /// Persisted but no process running (after restart / project close). Reopen resumes it.
    Idle,
    /// The `claude` process is (re)launching.
    Starting,
    /// Running; the terminal is live.
    Running,
    /// Process exited unexpectedly; an auto-restart is pending (FR-022). `attempts` counts
    /// consecutive failed (re)starts for the crash-loop guard.
    Restarting { attempts: u8 },
    /// Auto-restart gave up after repeated quick failures (FR-022a); user may retry manually.
    ///
    /// Both fields are measurements, not decoration (FR-005: *record the give-up state and reason*;
    /// 010 BUG-017). `reason` is the sentence shown to a user who was not watching — it is also the
    /// whole trigger for announcing the failure at all, since the client announces exactly when the
    /// reason is non-empty. `attempts` is what the budget actually spent.
    ///
    /// It outlives the process and every client, but not the daemon: this enum is not persisted
    /// (see above), so a give-up survives an unobserved period and a reattach, and not a restart of
    /// the service.
    Failed {
        /// Why it gave up, in one sentence: how many attempts were spent and what the last exit
        /// was. Assembled in [`Session::on_unexpected_exit`], which owns the budget half, from the
        /// caller's account of the exit, which owns the other.
        reason: String,
        /// Consecutive failed (re)starts spent before giving up.
        attempts: u8,
    },
    /// The service restarted (reboot, crash, or a deliberate contract-mismatch restart) and found a
    /// durable record of a session that had a recorded conversation. Presented distinctly from both
    /// `Running` and a deliberately stopped (`Idle`) session, and **never auto-relaunched** — only a
    /// single explicit `start` resumes it (FR-006a/b, data-model L4).
    InterruptedResumable,
    /// The startup sweep queued the session behind the memory gate and cap (#2383, FR-010):
    /// `InterruptedResumable -> WaitingForMemory -> Starting`. Not persisted and not live.
    WaitingForMemory,
}

impl SessionLifecycle {
    /// Whether a process is, or is about to be, hosting the session: a second resume of it would
    /// run it in two places (feature 582, FR-016).
    pub fn is_live(&self) -> bool {
        matches!(
            self,
            Self::Starting | Self::Running | Self::Restarting { .. }
        )
    }
}

/// The maximum consecutive auto-restarts before giving up (FR-022a crash-loop guard).
pub const MAX_RESTART_ATTEMPTS: u8 = 3;

/// How long a respawned process has to stay up before its restart counts as *recovered*, clearing
/// the crash-loop counter (FR-022a's "within a short interval", `005` BUG-004).
///
/// A respawn that exits sooner is a further failed restart, however long it managed to live, so a
/// CLI that fails a second into its own startup still reaches the guard — and crashes further
/// apart than this never accumulate. Ten seconds covers the failures the guard exists for (a bad
/// `--resume`, a missing credential) with margin on a loaded machine; the cost is that a session
/// that genuinely recovered reads `restarting…` for that long before `running`.
pub const RESTART_STABLE_AFTER: std::time::Duration = std::time::Duration::from_secs(10);

/// What the backend should do after a process exit (FR-022/022a).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartDecision {
    /// Relaunch via `claude --resume <id>`.
    Resume,
    /// Stop trying; the session is now `Failed`.
    GiveUp,
}

/// Which of a session's two processes is currently attached to its visible terminal pane
/// (feature 010, FR-001–FR-007). Persisted (FR-011); independent of `SessionLifecycle`/
/// `ShellLifecycle` — it says which process is *displayed*, not which are *running*
/// (contracts/terminal-mode-lifecycle.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TerminalMode {
    /// The session's `claude` process is attached (default — today's only behavior).
    #[default]
    AiCli,
    /// The session's plain shell process is attached.
    Regular,
}

// `TerminalMode::other()` — "the mode a single toggle press switches *to*" — was removed with the
// toggle in feature 027. Nothing else ever wanted it: a tab names the mode it selects, so every
// remaining caller assigns a mode outright rather than asking what the opposite one is.

/// Runtime state of a session's shell process (feature 010). Deliberately **not** a copy of
/// [`SessionLifecycle`] — no crash-loop, no `Failed`; restart is always manual (spec
/// Clarifications, 2026-07-18; contracts/terminal-mode-lifecycle.md). Never persisted, mirroring
/// `SessionLifecycle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShellLifecycle {
    /// No shell process has been started for this session yet (or the session was just
    /// restored — the process cannot survive an app restart).
    #[default]
    NotStarted,
    /// The shell process is (re)launching.
    Starting,
    /// Running; the shell is live (attached or backgrounded).
    Running,
    /// The shell process exited (intentional `exit` or a crash) — restart is manual only.
    Exited,
}

impl ShellLifecycle {
    /// Whether the shell currently has a running/launching process.
    pub fn is_active(self) -> bool {
        matches!(self, ShellLifecycle::Starting | ShellLifecycle::Running)
    }

    /// Begin (re)starting the shell: `NotStarted`/`Exited` → `Starting`; a no-op if already
    /// `Starting`/`Running` (mirrors `Session::start`'s idempotency, FR-003/FR-004).
    pub fn start_shell(&mut self) {
        if matches!(self, ShellLifecycle::NotStarted | ShellLifecycle::Exited) {
            *self = ShellLifecycle::Starting;
        }
    }

    /// The shell process is up: → `Running`.
    pub fn mark_running(&mut self) {
        *self = ShellLifecycle::Running;
    }

    /// The shell process exited: → `Exited`, unconditionally, with no restart decision (FR-013
    /// — unlike `Session::on_unexpected_exit`, there is no automatic follow-up).
    pub fn mark_exited(&mut self) {
        *self = ShellLifecycle::Exited;
    }
}

/// Identifies one Regular Terminal instance within a single session (feature 011, research R1).
/// Allocated from `Session.next_shell_id`, a per-session monotonic counter — unique only within
/// its owning session, for the lifetime of the running app; never persisted, never compared
/// across sessions. Doubles as the switcher row's display label (spec Assumptions: instances are
/// identified by creation order) — there is no separate "display name" field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ShellInstanceId(pub u32);

/// One of possibly several Regular Terminal instances a session may have open (feature 011,
/// contracts/shell-instance-lifecycle.md). `lifecycle` reuses [`ShellLifecycle`] unchanged — an
/// instance's state machine is identical to the single-shell case feature 010 established, just
/// now scoped to one element of `Session.shells` instead of the session's whole Regular side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellInstance {
    pub id: ShellInstanceId,
    pub lifecycle: ShellLifecycle,
}

/// Where a session's working directory lives (feature 010, data-model.md). A closed enum
/// (Constitution Principle V) so a session can never be ambiguously "maybe a worktree, maybe
/// not" — every session maps to exactly one of these two sanctioned locations (constitution
/// v1.3.0, Principle III).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SessionLocation {
    /// Hosted by a worktree, identified by its `dir_name` (identity, unchanged from before
    /// feature 010).
    Worktree(String),
    /// Hosted directly by the project's own root directory — no worktree. Presented to users
    /// as "Default".
    Default,
}

impl SessionLocation {
    /// The resolved working directory for a session at this location, given the project's
    /// root (`repo`). The single authoritative implementation — every cwd-resolution call site
    /// (`src/main.rs`) and test that needs this decision calls through here rather than
    /// re-deriving the `Worktree`/`Default` branch by hand.
    pub fn cwd(&self, repo: &Path) -> PathBuf {
        match self {
            SessionLocation::Worktree(dir) => repo.join(".claude/worktrees").join(dir),
            SessionLocation::Default => repo.to_path_buf(),
        }
    }

    /// Whether this location is the worktree named `dir` — a borrowing comparison so callers
    /// don't need to allocate a `SessionLocation::Worktree(dir.to_string())` just to compare.
    pub fn is_worktree(&self, dir: &str) -> bool {
        matches!(self, SessionLocation::Worktree(d) if d == dir)
    }
}

/// A unit of work bound to a single [`SessionLocation`], with one embedded terminal
/// (data-model.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    /// Stable identity + `--resume` handle.
    pub id: SessionId,
    /// Where this session's working directory lives — a worktree or the project root.
    pub location: SessionLocation,
    /// Which AI CLI backs this session (feature 026, FR-001). Set at construction by **both**
    /// constructors and never changed afterwards: there is no setter, and no message that
    /// mutates it. That is what makes FR-005 — "changing the default affects nothing already
    /// open" — true by shape rather than by discipline.
    ///
    /// The shape only holds because it is a constructor *argument*. This struct's fields are
    /// `pub`, and two callers already write to them after construction (`store.rs`'s
    /// `into_session` sets `archived`; the client's `reconcile_catalog` sets `lifecycle` and
    /// `activity`, from another crate) — so a `provider` assigned the same way would satisfy the
    /// field list while contradicting the sentence above it.
    pub provider: AiCli,
    /// Sidebar label (from `claude`).
    pub label: SessionLabel,
    /// Runtime state of the AI CLI process (transient — not persisted).
    pub lifecycle: SessionLifecycle,
    /// Derived activity signal from the daemon (feature 010 US2, FR-016d) — transient, never
    /// persisted, resets to `Unknown` on daemon restart (H3). Drives the sidebar activity badge.
    pub activity: crate::platform::protocol::messages::ActivitySignal,
    /// Whether the session stopped mid-turn to ask the user for a permission or an answer and has
    /// not resumed or finished (feature 905, data-model *Session*). Runtime-only, like `activity`;
    /// `false` from every constructor. Read only when `activity` is `AwaitingInput`.
    pub paused_on_user: bool,
    /// What the session's hooks reported (feature 813, US5): its todo list and latest prompt, for
    /// the location's Overview card. Runtime-only, like `activity`: never persisted, `None` from
    /// every constructor, replaced by each catalog snapshot. Never logged (FR-020).
    pub hook_activity: Option<crate::sessions::hook_activity::HookActivity>,
    /// Which process is attached to the visible pane (feature 010). Persisted (FR-011).
    pub mode: TerminalMode,
    /// Every currently-open Regular Terminal instance, in creation ("open") order (feature 011;
    /// transient — not persisted, mirrors `lifecycle`'s non-persistence). Replaces feature 010's
    /// single `shell_lifecycle: ShellLifecycle` field.
    pub shells: Vec<ShellInstance>,
    /// Which instance is attached to the visible pane when `mode == Regular` (feature 011).
    /// Invariant: `Some(id)` names a live element of `shells`, or `None` iff `shells` is empty —
    /// enforced by construction by the methods below; no other code path writes this field.
    pub active_shell: Option<ShellInstanceId>,
    /// Monotonic counter allocating the next `ShellInstanceId` (feature 011, research R1) —
    /// never decremented or reused, even after every instance is closed.
    pub next_shell_id: u32,
    /// Whether the user closed this session (bugfix BUG-003, FR-015a). An archived session's
    /// process has been stopped and its record is kept, but it is never shown in the sidebar
    /// again (an "invisible tombstone" — no unarchive path). This field is a fast, in-memory
    /// convenience only: the *durable* record that suppresses reconciliation (FR-020c) is a
    /// marker in the AI CLI provider's own storage (`AiCliProvider::mark_archived`), which
    /// survives even if this field's own persisted copy is lost. Set via [`Session::archive`].
    pub archived: bool,
    /// Whether this is the main session of its location (feature 776, FR-020, research R14).
    /// Persisted. At most one un-archived session per location has it; a catalog written before
    /// the marker has none, and readers derive the main as the first un-archived session
    /// (`occupancy::main_session`). The daemon's catalog is its only writer.
    pub main: bool,
    /// How many attention events the session has had (feature 039, FR-008a): changes into awaiting
    /// input while no window had the session in view. Persisted, and only the session service
    /// adds to it; a session written before the feature reads `0`.
    pub attention_seq: u64,
    /// Whether the session has had an attention event since a window last had it in view
    /// (feature 039, FR-016). Persisted (FR-008a); only the session service sets and clears it,
    /// and a session written before the feature reads `false`.
    pub unread: bool,
    /// The session that started this one (feature 551, FR-006): write-once, `None` for a session
    /// the user started. Only `id` is stored; `status` is runtime, overlaid by the daemon from the
    /// catalog. Written only through the daemon's `Catalog`, after `origin::validate_origin`.
    pub origin: Option<crate::sessions::origin::SessionOrigin>,
    /// Set once a provider-reported origin failed the full check, so no later discovery pass
    /// records it again (research R4). Persisted; never set for a validated origin.
    pub origin_rejected: bool,
    /// The agent runs the AI CLI reported against this session (feature 552, FR-004, FR-005):
    /// persisted, bounded, and never read from a name. A `Running` run is `Stopped` once the
    /// session exits or the daemon restarts.
    pub agents: Vec<crate::sessions::agent_run::AgentRun>,
    /// Terminal or structured (feature 938). Changed only by the daemon's `Catalog::set_kind`, a
    /// switch of kind (#943 FR-019).
    pub kind: SessionKind,
    /// How a structured session asks before Claude uses a tool (#942, FR-013, FR-015). Persisted
    /// and mutable, through the daemon's `Catalog::set_permission_mode` only. A session created
    /// terminal has `Default`; a structured session switched to terminal keeps its mode for its
    /// next structured launch, and no terminal launch uses it (FR-018, #943 FR-024).
    pub permission_mode: PermissionMode,
    /// The CLI fell back from Auto to Default at launch (#2206, FR-009): set by the daemon on the
    /// launch report, cleared by the next user mode change. Persisted; never set for a terminal
    /// session.
    pub auto_unavailable: bool,
    /// The model the user chose for the session (#943, FR-017): persisted and used on every
    /// launch, in either kind. Changed through the daemon's `Catalog::set_model` only.
    pub model: crate::sessions::structured::model::ModelChoice,
    /// The reasoning effort the user chose for the session (#1554, FR-010, FR-011): persisted and
    /// used on every launch, in either kind; `Default` for a new session. Changed through the
    /// daemon's `Catalog::set_effort` only.
    pub effort: crate::sessions::structured::effort::EffortChoice,
    /// The conversation a structured session's CLI last reported when it is not the session's
    /// own id, as after a `/clear` (#943 FR-005a, provisional: ledger decision 2). Persisted;
    /// changed through the daemon's `Catalog::set_conversation` only, and read only through
    /// [`Session::resume_handle`].
    pub conversation: Option<uuid::Uuid>,
    /// The daemon started this session's process and nothing has ended it on purpose since (#2383,
    /// FR-010). Persisted. Set on a process start, cleared by a user stop and a clean exit, kept by
    /// a kill and by a daemon-initiated shutdown, so the startup sweep resumes what a restart cut
    /// short and nothing the user stopped.
    pub was_running: bool,
    /// How many times the startup sweep has launched this session without it recovering (#2383,
    /// research D7). Persisted; reset when it stays up or ends cleanly, never by a daemon restart.
    pub resume_attempts: u8,
    /// The previous daemon run ended with a cgroup `oom_kill` while this session was running
    /// (#2383, FR-011). Persisted; cleared when the session next ends normally or the user
    /// dismisses it.
    pub lost_to_oom: bool,
    /// A turn of this session is open (BUG-2995): a prompt began it and nothing ended it yet, or
    /// an agent run of it was running when its process went. Persisted; what a process that is
    /// replaced leaves set is a turn it cut off.
    pub in_turn: bool,
    /// When a new process of this session found the turn of the one before it still open, in Unix
    /// seconds (BUG-2995). Persisted; the first cut of a spell, until the next turn begins or the
    /// process ends cleanly.
    pub interrupted_at: Option<i64>,
    /// The location whose task this session's task was shared from, when an agent's session
    /// started it there (BUG-2222, BUG-2626). Persisted, so a resume after a daemon restart shares
    /// from the same place; never on the wire.
    pub task_from: Option<std::path::PathBuf>,
    /// The role and depth stored when the session was created (spec 2414 FR-001), never changed
    /// afterwards. `None` for a session written before the feature, until the daemon fills it from
    /// the session's location; set once by the creating path, never from a tool argument.
    pub standing: Option<crate::workspaces::depth::Standing>,
    /// The flow this worker's session runs by (#3060). Persisted, so that no launch of it goes without:
    /// set once by the creating path, before the first launch.
    pub flow: Option<crate::platform::protocol::messages::TaskFlowRef>,
}

impl Session {
    /// The conversation a resume of this session continues (#943 FR-020, FR-005a): every
    /// `LaunchMode::Resume` names it. The conversation a `/clear` started when one was recorded,
    /// else the session's own id.
    pub fn resume_handle(&self) -> uuid::Uuid {
        self.conversation.unwrap_or(self.id.0)
    }

    /// A brand-new session at `location`, starting immediately (FR-010). Always starts
    /// attached to the AI CLI (feature 010 FR-010 — today's only behavior for a fresh session).
    ///
    /// `provider` is the resolved default-or-override the caller already decided (feature 026,
    /// FR-004); it is fixed for the session's whole life from here.
    pub fn start_new(location: SessionLocation, provider: AiCli) -> Self {
        Self::start_new_of_kind(location, provider, SessionKind::Terminal)
    }

    /// A brand-new session of `kind` (feature 938, FR-002, as #943 FR-019 replaces it): the kind is
    /// chosen here and changes only by a switch of kind, which the daemon's `Catalog::set_kind`
    /// alone makes; the provider is fixed for the session's whole life. [`Session::start_new`] is
    /// this with [`SessionKind::Terminal`].
    pub fn start_new_of_kind(
        location: SessionLocation,
        provider: AiCli,
        kind: SessionKind,
    ) -> Self {
        Self {
            id: SessionId::new(),
            location,
            provider,
            label: SessionLabel::Pending,
            lifecycle: SessionLifecycle::Starting,
            activity: crate::platform::protocol::messages::ActivitySignal::Unknown,
            paused_on_user: false,
            hook_activity: None,
            mode: TerminalMode::AiCli,
            shells: Vec::new(),
            active_shell: None,
            next_shell_id: 1,
            archived: false,
            main: false,
            attention_seq: 0,
            unread: false,
            origin: None,
            origin_rejected: false,
            agents: Vec::new(),
            kind,
            permission_mode: PermissionMode::Default,
            auto_unavailable: false,
            model: crate::sessions::structured::model::ModelChoice::Default,
            effort: crate::sessions::structured::effort::EffortChoice::Default,
            conversation: None,
            was_running: false,
            resume_attempts: 0,
            lost_to_oom: false,
            in_turn: false,
            interrupted_at: None,
            task_from: None,
            standing: None,
            flow: None,
        }
    }

    /// A persisted session restored from disk — `Idle` until reopened (FR-020, FR-023a).
    /// `provider` is the persisted value too (feature 026, FR-012/FR-013), which is why it is an
    /// argument here and not only on [`Session::start_new`]: this is how a session comes back
    /// from the store *and* how a daemon-reported one enters the client.
    /// `mode` is the persisted value (feature 010 FR-011); `shells` is always empty since no
    /// process survives an app restart (feature 011 FR-017 — at most one instance is ever
    /// restored, lazily, on first switch into Regular mode).
    pub fn restored(
        id: SessionId,
        location: SessionLocation,
        label: SessionLabel,
        mode: TerminalMode,
        provider: AiCli,
    ) -> Self {
        Self::restored_of_kind(id, location, label, mode, provider, SessionKind::Terminal)
    }

    /// A persisted session of `kind` (feature 938, FR-004): the kind comes back from the store
    /// with the session. [`Session::restored`] is this with [`SessionKind::Terminal`].
    pub fn restored_of_kind(
        id: SessionId,
        location: SessionLocation,
        label: SessionLabel,
        mode: TerminalMode,
        provider: AiCli,
        kind: SessionKind,
    ) -> Self {
        Self {
            id,
            location,
            provider,
            label,
            lifecycle: SessionLifecycle::Idle,
            activity: crate::platform::protocol::messages::ActivitySignal::Unknown,
            paused_on_user: false,
            hook_activity: None,
            mode,
            shells: Vec::new(),
            active_shell: None,
            next_shell_id: 1,
            archived: false,
            main: false,
            attention_seq: 0,
            unread: false,
            origin: None,
            origin_rejected: false,
            agents: Vec::new(),
            kind,
            permission_mode: PermissionMode::Default,
            auto_unavailable: false,
            model: crate::sessions::structured::model::ModelChoice::Default,
            effort: crate::sessions::structured::effort::EffortChoice::Default,
            conversation: None,
            was_running: false,
            resume_attempts: 0,
            lost_to_oom: false,
            in_turn: false,
            interrupted_at: None,
            task_from: None,
            standing: None,
            flow: None,
        }
    }

    /// Set the currently-attached mode (feature 010 FR-002) — always legal, regardless of
    /// either process's running state.
    pub fn set_mode(&mut self, mode: TerminalMode) {
        self.mode = mode;
    }

    /// Open a new Regular Terminal instance: always succeeds (feature 011 FR-001, FR-007;
    /// contracts/shell-instance-lifecycle.md). Allocates the next id, appends a `Starting`
    /// instance to the end of `shells` (append-on-open order), and makes it the active one.
    /// Used both for an explicit "open an additional instance" action and for lazily creating a
    /// session's first-ever instance on its first switch into Regular mode.
    pub fn open_shell_instance(&mut self) -> ShellInstanceId {
        let id = ShellInstanceId(self.next_shell_id);
        self.next_shell_id += 1;
        let mut instance = ShellInstance {
            id,
            lifecycle: ShellLifecycle::NotStarted,
        };
        instance.lifecycle.start_shell();
        self.shells.push(instance);
        self.active_shell = Some(id);
        id
    }

    /// Switch which instance is attached to the visible pane (feature 011 FR-004). A no-op if
    /// `id` does not name a live element of `shells` (e.g. a race with a concurrent close).
    pub fn select_shell(&mut self, id: ShellInstanceId) {
        if self.shells.iter().any(|s| s.id == id) {
            self.active_shell = Some(id);
        }
    }

    /// Close one Regular Terminal instance (feature 011 FR-011–FR-013). A no-op if `id` does not
    /// name a live instance. If the closed instance was the active one, reassigns `active_shell`
    /// to the element now sitting at the removed position (the former *next* instance in list
    /// order) or, if there is none, the new last element (FR-012 — resolved 2026-07-20: "next in
    /// list, else previous"). If `shells` is empty afterward, `active_shell` is already `None`
    /// from that fallback chain, and `mode` reverts to `TerminalMode::AiCli` (FR-013).
    pub fn close_shell(&mut self, id: ShellInstanceId) {
        let Some(pos) = self.shells.iter().position(|s| s.id == id) else {
            return;
        };
        self.shells.remove(pos);
        if self.active_shell == Some(id) {
            self.active_shell = self
                .shells
                .get(pos)
                .or_else(|| self.shells.last())
                .map(|s| s.id);
        }
        if self.shells.is_empty() {
            self.mode = TerminalMode::AiCli;
        }
    }

    /// Manually restart one instance after it exited (feature 011 FR-010) — a no-op if `id` is
    /// absent, else delegates to that instance's unchanged `ShellLifecycle::start_shell`
    /// (idempotent: also a no-op if that instance is already `Starting`/`Running`).
    pub fn restart_shell_instance(&mut self, id: ShellInstanceId) {
        if let Some(instance) = self.shells.iter_mut().find(|s| s.id == id) {
            instance.lifecycle.start_shell();
        }
    }

    /// The shell process for instance `id` is up (feature 011). No-op if `id` is absent.
    pub fn mark_shell_running(&mut self, id: ShellInstanceId) {
        if let Some(instance) = self.shells.iter_mut().find(|s| s.id == id) {
            instance.lifecycle.mark_running();
        }
    }

    /// Instance `id`'s shell process exited — no restart decision (feature 011 FR-008). No-op if
    /// `id` is absent.
    pub fn mark_shell_exited(&mut self, id: ShellInstanceId) {
        if let Some(instance) = self.shells.iter_mut().find(|s| s.id == id) {
            instance.lifecycle.mark_exited();
        }
    }

    /// The currently-active instance's lifecycle, or `None` if `shells` is empty (feature 011;
    /// replaces direct `session.shell_lifecycle` field reads at feature-010-era call sites).
    pub fn active_shell_lifecycle(&self) -> Option<ShellLifecycle> {
        let id = self.active_shell?;
        self.shells.iter().find(|s| s.id == id).map(|s| s.lifecycle)
    }

    /// Whether the session currently has a running/launching process.
    pub fn is_active(&self) -> bool {
        matches!(
            self.lifecycle,
            SessionLifecycle::Starting
                | SessionLifecycle::Running
                | SessionLifecycle::Restarting { .. }
        )
    }

    /// Begin (or resume) running: `Idle`/`Failed`/`InterruptedResumable` → `Starting` (FR-010,
    /// FR-023a). For an `InterruptedResumable` session this is the single explicit action that
    /// resumes the prior conversation (FR-006a) — startup never does it automatically (FR-006b).
    pub fn start(&mut self) {
        if matches!(
            self.lifecycle,
            SessionLifecycle::Idle
                | SessionLifecycle::Failed { .. }
                | SessionLifecycle::InterruptedResumable
                | SessionLifecycle::WaitingForMemory
        ) {
            self.lifecycle = SessionLifecycle::Starting;
        }
    }

    /// Present a durable session as interrupted-but-resumable after a service restart (FR-006a): a
    /// no-op unless it is currently `Idle` (the state every session loads in), so this never
    /// overrides a persisted `Failed`, a live process, or an already-marked session.
    pub fn mark_interrupted_resumable(&mut self) {
        if matches!(self.lifecycle, SessionLifecycle::Idle) {
            self.lifecycle = SessionLifecycle::InterruptedResumable;
        }
    }

    /// Present a live session as interrupted-but-resumable because *this* service is stopping
    /// (feature 028, data-model G5, lifecycle contract §3.11).
    ///
    /// The counterpart to [`Self::mark_interrupted_resumable`], and deliberately a second method
    /// rather than a relaxed guard on that one. They answer different questions. That one runs at
    /// startup over records loaded from disk, where everything is `Idle` and anything else is a
    /// persisted fact this must not overwrite. This one runs at shutdown over sessions whose
    /// processes are about to be killed, where `Running` is exactly the state that has to change —
    /// leaving it would put a record on disk that is false the moment the daemon is gone, and the
    /// next start would show a running session with no process behind it.
    ///
    /// A no-op for a session that is not active, so a `Failed` or already-interrupted record keeps
    /// the more specific thing it says.
    pub fn mark_interrupted_by_shutdown(&mut self) {
        if self.is_active() {
            self.lifecycle = SessionLifecycle::InterruptedResumable;
        }
    }

    /// The run ended for a reason a restart must not undo (#2383, FR-010, FR-011): it is not
    /// resumed again and no longer lost to an OOM kill. `reset_attempts` also clears the resume
    /// counter (a clean exit or a user action, research D7). Returns whether a field changed.
    pub fn end_run(&mut self, reset_attempts: bool) -> bool {
        let before = (self.was_running, self.resume_attempts, self.lost_to_oom);
        self.was_running = false;
        if reset_attempts {
            // A crash-loop give-up is not a normal end: it keeps the OOM marker.
            self.lost_to_oom = false;
            self.resume_attempts = 0;
        }
        before != (self.was_running, self.resume_attempts, self.lost_to_oom)
    }

    /// Note that a turn began (`open`) or ended (BUG-2995). A turn that begins ends the mark of
    /// the one that was cut off. Returns whether a field changed.
    pub fn note_turn(&mut self, open: bool) -> bool {
        let before = (self.in_turn, self.interrupted_at);
        self.in_turn = open;
        if open {
            self.interrupted_at = None;
        }
        before != (self.in_turn, self.interrupted_at)
    }

    /// The process is gone, so no stop report of its agent runs can arrive (feature 552, FR-005):
    /// they are stopped. One that was running counts as an open turn (BUG-2995).
    pub fn stop_agent_runs(&mut self) {
        self.in_turn |= crate::sessions::agent_run::stop_running(&mut self.agents);
    }

    /// The process ended cleanly: nothing of its turn is left to take up (BUG-2995). Returns
    /// whether a field changed.
    pub fn end_turn_cleanly(&mut self) -> bool {
        let before = (self.in_turn, self.interrupted_at);
        self.in_turn = false;
        self.interrupted_at = None;
        before != (false, None)
    }

    /// The process was stopped on request (BUG-2995): its open turn stays open, and one that was
    /// marked as cut off is open again, so the next start marks it anew. Returns whether a field
    /// changed.
    pub fn stop_turn(&mut self) -> bool {
        let before = (self.in_turn, self.interrupted_at);
        self.in_turn |= self.interrupted_at.take().is_some();
        before != (self.in_turn, self.interrupted_at)
    }

    /// A new process of this session is up at `now` (Unix seconds): a turn that is still open was
    /// cut off with the process before it (BUG-2995). A second cut keeps the first time. Returns
    /// whether a field changed.
    pub fn process_started(&mut self, now: i64) -> bool {
        if !std::mem::take(&mut self.in_turn) {
            return false;
        }
        self.interrupted_at.get_or_insert(now);
        true
    }

    /// The process is up: `Starting`/`Restarting` → `Running` (resets the crash-loop counter).
    pub fn mark_running(&mut self) {
        self.lifecycle = SessionLifecycle::Running;
    }

    /// Update the label from the AI CLI's title (FR-011a). Replaces a derived label too: a title
    /// always outranks one (feature 032, FR-006).
    pub fn set_title(&mut self, title: impl Into<String>) {
        self.label = SessionLabel::Named(title.into());
    }

    /// Give a session its first-turn label (feature 032, FR-001) — only when it has neither a
    /// title nor a label yet. Returns whether the label changed, so the caller persists only then.
    ///
    /// A `Named` session keeps its title (FR-005), a `Derived` one keeps the label it was first
    /// given (FR-007), and an empty label is refused: "New session" is the truthful reading of a
    /// conversation with nothing typed in it (FR-004).
    pub fn set_derived_label(&mut self, label: impl Into<String>) -> bool {
        let label = label.into();
        if label.is_empty() || !matches!(self.label, SessionLabel::Pending) {
            return false;
        }
        self.label = SessionLabel::Derived(label);
        true
    }

    /// Handle an UNEXPECTED process exit (crash / external kill), applying the crash-loop
    /// guard (FR-022/022a). Returns whether to resume or give up.
    ///
    /// `how` is the caller's short account of the exit — `exit status 1`, `killed by SIGSEGV`. The
    /// caller owns it because only the caller has the exit status; this owns the budget, so the
    /// sentence a give-up records is assembled here from both halves and there is exactly one of
    /// it, shared by the attended and unattended paths (010 BUG-017, FR-005).
    ///
    /// It is only *kept* on a give-up. A crash still under budget is about to be restarted, and a
    /// reason for a state the session is leaving is a reason nobody reads.
    pub fn on_unexpected_exit(&mut self, how: &str) -> RestartDecision {
        let attempts = match self.lifecycle {
            SessionLifecycle::Restarting { attempts } => attempts,
            _ => 0,
        };
        let next = attempts + 1;
        if next >= MAX_RESTART_ATTEMPTS {
            self.lifecycle = SessionLifecycle::Failed {
                reason: format!("Gave up after {next} restart attempts — last exit: {how}."),
                attempts: next,
            };
            RestartDecision::GiveUp
        } else {
            self.lifecycle = SessionLifecycle::Restarting { attempts: next };
            RestartDecision::Resume
        }
    }

    /// The process was ended by a rollout the session did not cause (#2819; a template image patch
    /// rolling every instance): resume it without spending a restart attempt, so a rolled
    /// session is never failed by it. Attempts already spent stay as they were.
    pub fn on_rollout_exit(&mut self) -> RestartDecision {
        let attempts = match self.lifecycle {
            SessionLifecycle::Restarting { attempts } => attempts,
            _ => 0,
        };
        self.lifecycle = SessionLifecycle::Restarting { attempts };
        RestartDecision::Resume
    }

    /// Stop the process intentionally on project **close** → `Idle`, preserving the record; NO
    /// auto-restart applies (FR-023). Note: as of feature 008, merely *switching* the active
    /// project no longer calls this — switched-away sessions keep running in the background.
    pub fn stop_for_project_change(&mut self) {
        self.lifecycle = SessionLifecycle::Idle;
    }

    /// The process exited **cleanly** on its own (status 0 — the user quit `claude`, ran `exit`):
    /// → `Idle`, no auto-restart (FR-004 scenario 3). Distinct from [`Self::on_unexpected_exit`],
    /// which governs crashes with the retry budget. Resets any in-flight crash-loop counter, since
    /// a clean exit is not a failure.
    pub fn record_clean_exit(&mut self) {
        self.lifecycle = SessionLifecycle::Idle;
    }

    /// The user closed this session (bugfix BUG-003, FR-015a): stop the process (`Idle`, no
    /// auto-restart, mirrors [`stop_for_project_change`](Self::stop_for_project_change)) and flag
    /// it `archived` so it is excluded from the sidebar. The record itself is kept — callers must
    /// NOT remove it from the workspace, and must additionally record the durable, provider-side
    /// marker (`AiCliProvider::mark_archived`) so reconciliation (FR-020c) never reconstructs it,
    /// even if this in-memory flag's own persisted copy is later lost.
    pub fn archive(&mut self) {
        self.lifecycle = SessionLifecycle::Idle;
        self.archived = true;
    }
}

#[cfg(test)]
mod location_order_tests {
    use super::SessionLocation;

    /// A location is the key of the Changes view's per-entry memory (feature 775): a total order.
    #[test]
    fn locations_are_totally_ordered_and_usable_as_a_map_key() {
        let mut map = std::collections::BTreeMap::new();
        map.insert(SessionLocation::Default, 1);
        map.insert(SessionLocation::Worktree("b".into()), 2);
        map.insert(SessionLocation::Worktree("a".into()), 3);
        assert_eq!(map.len(), 3);
        assert!(SessionLocation::Worktree("a".into()) < SessionLocation::Worktree("b".into()));
        assert_eq!(map[&SessionLocation::Worktree("a".into())], 3);
    }
}

#[cfg(test)]
mod permission_mode_tests {
    use super::PermissionMode;

    #[test]
    fn each_mode_has_the_cli_name_and_back() {
        let names: Vec<&str> = PermissionMode::ALL.iter().map(|m| m.cli_name()).collect();
        assert_eq!(
            names,
            [
                "auto",
                "default",
                "acceptEdits",
                "plan",
                "bypassPermissions"
            ],
            "research R6, P-9; #2206 lists Auto first"
        );
        for mode in PermissionMode::ALL {
            assert_eq!(PermissionMode::from_cli(mode.cli_name()), Some(mode));
        }
    }

    #[test]
    fn a_mode_the_app_never_sets_is_none() {
        for name in ["dontAsk", "manual", "", "Default", "bypass", "Auto"] {
            assert_eq!(PermissionMode::from_cli(name), None, "{name:?} (FR-013)");
        }
    }

    #[test]
    fn default_is_the_default_mode() {
        assert_eq!(PermissionMode::default(), PermissionMode::Default);
        assert!(PermissionMode::Default.is_default());
        for mode in PermissionMode::ALL
            .iter()
            .filter(|m| **m != PermissionMode::Default)
        {
            assert!(!mode.is_default(), "{mode:?}");
        }
    }

    /// #2206 FR-001, FR-008: `auto` is a mode of its own, the CLI reports it by that name.
    #[test]
    fn auto_is_the_fifth_mode_named_auto() {
        assert_eq!(PermissionMode::ALL.len(), 5);
        assert_eq!(PermissionMode::Auto.cli_name(), "auto");
        assert_eq!(PermissionMode::Auto.label(), "Auto");
        assert_eq!(PermissionMode::from_cli("auto"), Some(PermissionMode::Auto));
        assert!(!PermissionMode::Auto.is_default());
    }

    /// #2206 FR-011: postcard encodes the variant index, so the four old modes keep theirs and
    /// Auto is index 4.
    #[test]
    fn postcard_indices_of_the_old_modes_are_unchanged() {
        let index = |m: PermissionMode| postcard::to_stdvec(&m).unwrap();
        assert_eq!(index(PermissionMode::Default), [0]);
        assert_eq!(index(PermissionMode::AcceptEdits), [1]);
        assert_eq!(index(PermissionMode::Plan), [2]);
        assert_eq!(index(PermissionMode::Bypass), [3]);
        assert_eq!(index(PermissionMode::Auto), [4]);
    }

    /// #2206 FR-009: a new session has not fallen back.
    #[test]
    fn a_new_session_has_no_auto_fallback() {
        let session = super::Session::start_new_of_kind(
            super::SessionLocation::Default,
            super::AiCli::ClaudeCode,
            super::SessionKind::Structured,
        );
        assert!(!session.auto_unavailable);
    }
}

#[cfg(test)]
mod resume_handle_tests {
    use super::*;

    /// #943 T033 (FR-020): until a `/clear` is followed (M5), a session resumes its own id.
    #[test]
    fn the_resume_handle_is_the_session_id() {
        let session = Session::start_new_of_kind(
            SessionLocation::Default,
            AiCli::ClaudeCode,
            SessionKind::Structured,
        );
        assert_eq!(session.resume_handle(), session.id.0);
        assert_eq!(
            session.model,
            crate::sessions::structured::model::ModelChoice::Default,
            "a new session runs the CLI's default"
        );
        assert_eq!(
            session.effort,
            crate::sessions::structured::effort::EffortChoice::Default,
            "#1554 FR-011: a new session's effort is the CLI's default"
        );
        assert_eq!(
            session.conversation, None,
            "a new session has cleared nothing"
        );
    }

    /// #943 T039 (FR-005a, provisional M5): after a `/clear`, every resume names the
    /// conversation the CLI reported, and the session keeps its own id.
    #[test]
    fn the_resume_handle_follows_the_recorded_conversation() {
        let mut session = Session::start_new_of_kind(
            SessionLocation::Default,
            AiCli::ClaudeCode,
            SessionKind::Structured,
        );
        let id = session.id;
        let cleared = uuid::Uuid::from_u128(0x943_0005);
        session.conversation = Some(cleared);
        assert_eq!(session.resume_handle(), cleared);
        assert_eq!(session.id, id, "the session's own identity never changes");
    }
}

#[cfg(test)]
mod resolve_new_kind_tests {
    use super::*;

    /// #2225 T001 (data-model *New-session kind resolution*): the 3×3 table. `None` is a plain
    /// shell; Copilot stands for every CLI with no structured mode.
    #[test]
    fn a_new_session_resolves_its_kind_from_the_table() {
        use SessionKind::{Structured, Terminal};
        let claude = Some(AiCli::ClaudeCode);
        let other = Some(AiCli::Copilot);
        assert_eq!(resolve_new_kind(claude, None), Ok(Structured));
        assert_eq!(resolve_new_kind(claude, Some(false)), Ok(Terminal));
        assert_eq!(resolve_new_kind(claude, Some(true)), Ok(Structured));
        assert_eq!(resolve_new_kind(other, None), Ok(Terminal));
        assert_eq!(resolve_new_kind(other, Some(false)), Ok(Terminal));
        assert_eq!(
            resolve_new_kind(other, Some(true)),
            Err(KindRefusal::NotSupported(AiCli::Copilot))
        );
        assert_eq!(resolve_new_kind(None, None), Ok(Terminal));
        assert_eq!(resolve_new_kind(None, Some(false)), Ok(Terminal));
        assert_eq!(
            resolve_new_kind(None, Some(true)),
            Err(KindRefusal::PlainShell)
        );
        assert!(!KindRefusal::PlainShell.to_string().is_empty());
    }

    /// Research R1: the stored default, read by restore for a record with no kind, stays Terminal.
    #[test]
    fn the_recorded_default_kind_stays_terminal() {
        assert_eq!(SessionKind::default(), SessionKind::Terminal);
    }
}
