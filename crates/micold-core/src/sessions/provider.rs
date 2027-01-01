//! AI CLI provider abstraction (FR-024, bugfix BUG-002; reshaped by feature 026 FR-020–FR-022).
//!
//! The AI coding CLI that backs a session is reached through a single seam, so adding another
//! provider means adding one implementation and touching nothing else. Two exist: [`ClaudeProvider`]
//! (`claude`) and [`CopilotProvider`] (`copilot`).
//!
//! # What feature 026 changed, and why
//!
//! The trait used to encode *one* CLI's storage layout as trait-level defaults — `transcript_dir`
//! plus a `discover_transcript_session_ids` that listed it, and an `archived_marker_path` that
//! built `{id}.archived` inside it. That is a per-cwd *directory* whose `*.jsonl` filenames are
//! session ids, which is exactly and only how `claude` works. Copilot's is a per-cwd *index file*
//! listing ids (`sidebar-sessions-state/<sha256(cwd)>.json`), with each conversation in its own
//! directory. A second provider would have had to override the defaults to stop them being wrong,
//! which is how a seam comes to be un-substitutable while looking fine.
//!
//! So **the trait had no defaults at all then**; feature 582 added two, `store_dirs` and
//! `last_activity`, whose common answer genuinely is the same for every provider. Every other
//! method is required, the layout arithmetic
//! moved into each implementation as private helpers, and the seam gained identity
//! ([`AiCliProvider::id`], [`AiCliProvider::display_name`]), availability
//! ([`AiCliProvider::is_available`]) and an activity source ([`ActivitySource`]).
//!
//! Feature 032 added the second half of the naming seam beside [`AiCliProvider::read_title`]:
//! [`AiCliProvider::read_label`], the first thing the user typed in a conversation the CLI never
//! named. Both read the provider's own store and both are per provider, because where a turn is
//! written, and which records are the user's rather than the CLI's own, is as much a storage
//! layout as a transcript directory is. A title always outranks a label, and that precedence is
//! the daemon's, not the seam's.
//!
//! # Choosing one
//!
//! [`AiCli::provider`] — an exhaustive match, so the lookup is total by construction and no call
//! site has an `Option` to mishandle. It lives *here*, in the one crate all three can see:
//! `micold-daemon` depends on `micold-client` only as a dev-dependency and `micold-core` cannot
//! depend on it at all, while the daemon's catalog, state and supervisor and this crate's own
//! `terminal.rs` all need to resolve a provider from a session's [`AiCli`]. The client's
//! `Capabilities` delegates here rather than owning a second map.
//!
//! This module is therefore the **one place a concrete provider type is named**, and
//! `micold-client/tests/no_concrete_implementations.rs` lists it as an explicit exemption. It is
//! the definition site: it names both types by necessity.
//!
//! Pure + unit-testable: this module never spawns a process (the real PTY launch lives behind
//! [`crate::sessions::terminal::TerminalBackend`]); its I/O is limited to best-effort reads of a provider's
//! own on-disk conversation store, and a `PATH` lookup for [`AiCliProvider::is_available`].
//! Contracts: `specs/005-worktree-session-terminal/contracts/claude-cli.md`,
//! `specs/026-multi-provider-sessions/contracts/{ai-cli-provider,copilot-cli}.md` and
//! `specs/032-untitled-session-labels/contracts/first-turn-label.md`.

use crate::sessions::session::AiCli;
use crate::sessions::terminal::LaunchMode;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Who chooses a conversation's id (feature 488, R1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversationIdentity {
    /// The application picks the id and hands it to the CLI (`claude`, `copilot`, `pi`).
    AppAssigned,
    /// The CLI mints its own id; the application learns it after the start and binds it to the
    /// session (Codex, OpenCode).
    Minted,
}

/// A conversation a minting CLI recorded, found in its own store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationRef {
    /// The CLI's own id for the conversation (a UUID for Codex, `ses_…` for OpenCode).
    pub id: String,
    /// The working directory the conversation was recorded in.
    pub cwd: PathBuf,
    /// When the record was last written; candidates are ordered by it.
    pub created: std::time::SystemTime,
}

/// The one candidate that may be bound, or `None` (research R1, FR-006): with none there is nothing
/// to bind, and with two there is no telling which belongs to which session, so nothing is bound.
/// Never guessing is what keeps a restart from resuming another session's conversation.
pub fn sole_candidate(candidates: &[ConversationRef]) -> Option<&ConversationRef> {
    match candidates {
        [only] => Some(only),
        _ => None,
    }
}

/// Where one session's busy/idle events come from (feature 026, FR-018).
///
/// The daemon's `Activity` state machine consumes the same events either way and is **not**
/// changed by this feature; this only says which mechanism delivers them.
///
/// Answering this does not commit the daemon to observing anything. A source is opened only for a
/// session the application is *supervising*; a session merely discovered under FR-014 is never
/// watched, however many of them a project holds (SC-006).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActivitySource {
    /// The provider pushes to the loopback hook receiver, and its launch needs the per-session
    /// settings file the daemon already writes (`claude` — feature 010's mechanism, unchanged).
    ///
    /// **Deliberately payload-free.** An earlier draft carried `Hooks { settings: PathBuf }`,
    /// which no provider can honour: that path is *chosen and written* by the daemon, not derived.
    /// `State::hook_settings_file` calls `receiver.prepare_settings(id)`, which writes a file
    /// containing a port picked at daemon start and a per-session bearer token. A pure
    /// `(config_dir, cwd, id)` derivation in this crate cannot see any of that. The variant's job
    /// is to name the mechanism; the daemon supplies the file exactly as it does today.
    Hooks,
    /// The daemon tails an append-only event log the provider writes, at a path the provider
    /// *can* derive (`copilot`).
    EventLog {
        /// The log to tail.
        path: PathBuf,
    },
    /// The provider reports busy/idle **only to code loaded into its own process**, so the
    /// daemon supplies that code at launch and tails the append-only log it writes here
    /// (`pi` — feature 029, FR-012a).
    ///
    /// **This one carries its path, and `Hooks` does not, for a reason worth keeping straight.**
    /// `Hooks` is payload-free because the daemon *chooses* what it hands the provider: a port
    /// picked at daemon start and a per-session token, neither of which a pure
    /// `(config_dir, cwd, id)` derivation in this crate can see. Here the opposite holds — the log
    /// path is the provider's own arithmetic over exactly those three values, and the daemon is
    /// told where it is rather than deciding. What the daemon still supplies is the component
    /// itself and the spawn wiring that points it at this path.
    ///
    /// It is a distinct variant rather than a reuse of [`ActivitySource::EventLog`] because the
    /// difference is work at spawn: `EventLog` means "the provider writes a log we can find", and
    /// a session whose log nobody was asked to write would be tailed forever with nothing in it.
    /// Keying that work off `EventLog` would fire it for `copilot` too, and keying it off which
    /// CLI a session runs is the conditional FR-019/FR-020 forbid.
    Extension {
        /// The log the supplied component appends to, and the daemon tails.
        log: PathBuf,
    },
    /// This provider reports nothing; the signal stays `Unknown`.
    None,
}

/// The event Pi's activity component reports once a session is ready for input.
pub const PI_SESSION_START: &str = "session_start";

/// How the service learns that a new session of a CLI is ready for input (feature 034, FR-017,
/// research R12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputReadiness {
    /// An event the injected activity component reports (`pi`: `session_start`). With the
    /// component declined the service falls back to [`Self::OutputSettled`].
    ExtensionEvent(&'static str),
    /// The terminal produced output and then none for 1.5 s: `copilot`, which writes nothing
    /// before its first prompt, and `claude`, which posts no `SessionStart` over an HTTP hook
    /// (quickstart §B3, `specs/034-daemon-mcp-server/evidence/m3-real-cli.md`).
    OutputSettled,
}

/// Where a CLI records the folders it trusts, so a first prompt is never typed into its trust
/// question (feature 034, FR-017, research R12). A trusted folder trusts every folder below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderTrust {
    /// This CLI asks no trust question (`pi`).
    NeverAsks,
    /// `.claude.json`'s `projects[<path>].hasTrustDialogAccepted` (`claude`).
    ClaudeProjects,
    /// `config.json`'s `trustedFolders` in the config directory (`copilot`).
    CopilotTrustedFolders,
    /// `config.toml`'s `[projects."<path>"] trust_level = "trusted"` in the Codex home (`codex`).
    CodexProjects,
}

/// How a CLI's sessions are bound to the session service's tool server (feature 034, FR-002,
/// contracts/binding.md §4). Each variant names a launch mechanism; the daemon builds the arguments
/// and the file from it, so no code outside this module asks which CLI a session runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolServerSupport {
    /// `--mcp-config <file> --allowedTools mcp__micold`: the file adds a server to the user's own.
    McpConfigArg,
    /// `--additional-mcp-config @<file> --allow-tool micold`: the file augments the user's config.
    AdditionalMcpConfig,
    /// The CLI cannot reach an MCP server; its sessions start unbound and the reason is logged
    /// (FR-005).
    Unsupported {
        /// Why, as the log line and the user guide state it.
        reason: &'static str,
    },
}

/// Abstraction over an AI coding CLI. Consolidates every provider-specific detail: identity,
/// availability, the launch command + argument shape, how the app-owned session id is passed and
/// resumed, where the conversation record lives, how a recorded conversation is detected, how the
/// session title is extracted, the durable close marker, and where activity events come from.
///
/// Adding a provider means adding an impl of this trait and one arm to [`AiCli::provider`] —
/// nothing above the seam changes.
///
/// **No method has a default.** That is the point of the reshape (FR-021): a default that assumes
/// one CLI's storage shape is how the previous version came to be un-substitutable, and the third
/// provider must inherit nothing it has to override.
pub trait AiCliProvider {
    // --- identity & availability ---

    /// The persisted, looked-up name of this provider.
    fn id(&self) -> AiCli;

    /// The user-facing name ("Claude Code", "GitHub Copilot"), used where the application **offers
    /// a choice or names a failure** — the Settings default, the per-session override list, the
    /// missing-CLI message. Those are menus and sentences.
    fn display_name(&self) -> &'static str;

    /// The executable to spawn, resolved on `PATH` — and also the string a sidebar row and the
    /// terminal bar carry as their label (`claude`, `copilot`), per FR-016/FR-016a.
    ///
    /// Two registers, one provider: a label inside a width budget is not a menu entry, and letting
    /// either leak into the other is the likeliest drift in this seam.
    fn command(&self) -> &'static str;

    /// Whether [`Self::command`] resolves on `path`, a `PATH` value, right now. Never cached here
    /// and never persisted (research R11) — the answer changes when the user installs something.
    ///
    /// The `PATH` is the caller's to supply (feature 029, BUG-001, FR-003b): the one that matters
    /// is the one a session would be spawned with, which the session service resolves per
    /// directory and which is not, in general, its own. [`process_path`] is its own.
    fn is_available(&self, path: &OsStr) -> bool;

    // --- launching ---

    /// The argument vector for a launch, given the app-owned session id and fresh/resume mode.
    fn launch_args(&self, session_id: Uuid, mode: LaunchMode) -> Vec<String>;

    /// The provider's base config directory (environment-derived), or `None` when it cannot be
    /// determined — callers treat that as "uncertain", never as "absent".
    fn config_dir(&self) -> Option<PathBuf>;

    /// The directory under `config_dir` that holds this provider's recorded conversations (Claude:
    /// `<config>/projects/`). A conversation can only be called gone (BUG-1852) while this exists
    /// and reads as a directory: an unmounted disk or a moved home loses the store, not the
    /// conversations. Defaults to the config directory itself.
    fn conversation_store_root(&self, config_dir: &Path) -> PathBuf {
        config_dir.to_path_buf()
    }

    /// The one file under `home` that holds this CLI's sign-in, shared read-only into a sandbox
    /// (feature 488, FR-013), or `None` when the CLI keeps none a sandbox could share.
    ///
    /// Only that file, never the CLI's directory: the rest is its session store and history. Pure
    /// of the file's presence: whether it exists is a question for the moment the sandbox starts.
    fn sandbox_auth_file(&self, home: &Path) -> Option<PathBuf>;

    /// Environment variables this CLI's launches need, merged into the session's environment by
    /// the daemon (feature 029, FR-020).
    ///
    /// A property of the provider, not of a session: no id, no working directory, no mode, so the
    /// daemon merges one answer for every launch of that CLI in one place. Most providers need
    /// nothing and say so by returning an empty vector — which is the point of asking all of them.
    /// The alternative was a `match` on which CLI a session runs at the spawn site, and a
    /// conditional on the provider's *name* rather than on its answers is what this seam exists to
    /// avoid.
    ///
    /// It does not replace or override what the user's own environment supplies; it is merged with
    /// it, and a provider must not use it to reach settings that belong to the user (FR-007).
    fn launch_env(&self) -> Vec<(String, String)>;

    // --- minted conversation ids (feature 488, research R1) ---

    /// Who chooses this provider's conversation ids. [`ConversationIdentity::AppAssigned`]
    /// providers keep the old behaviour in every method below.
    fn identity(&self) -> ConversationIdentity;

    /// [`Self::launch_args`] given where the provider's store is, which a minting provider needs to
    /// look up the conversation bound to `session_id`. `None` (the directory cannot be told) means
    /// a fresh start. [`ConversationIdentity::AppAssigned`] providers answer `launch_args`.
    fn launch_args_in(
        &self,
        config_dir: Option<&Path>,
        session_id: Uuid,
        mode: LaunchMode,
    ) -> Vec<String>;

    /// Conversations in the store for `cwd` written since `since` (less a small allowance) that no
    /// session is bound to yet. Best-effort: nothing readable yields an empty vector.
    /// [`ConversationIdentity::AppAssigned`] providers answer empty.
    fn new_conversations(
        &self,
        config_dir: &Path,
        cwd: &Path,
        since: std::time::SystemTime,
    ) -> Vec<ConversationRef>;

    /// Set a start up so that [`Self::own_conversation`] can later tell which conversation the
    /// CLI process of `session_id` created. May add to the launch's `args` and `env`.
    fn prepare_ownership(
        &self,
        _config_dir: &Path,
        _session_id: Uuid,
        _env: &mut Vec<(String, String)>,
        _args: &mut Vec<String>,
    ) {
    }

    /// The one of [`Self::new_conversations`] that the CLI process of `session_id` is **proven** to
    /// have created, or `None` without proof. Directory and time are not proof: a neighbouring
    /// session or a CLI run outside the app writes to the same store (#3217). `holds` answers
    /// whether the session's process tree has a file open.
    fn own_conversation(
        &self,
        _config_dir: &Path,
        _cwd: &Path,
        _session_id: Uuid,
        _since: std::time::SystemTime,
        _holds: &dyn Fn(&Path) -> bool,
    ) -> Option<ConversationRef> {
        None
    }

    /// Bind `conversation` to `session_id` so a restart resumes it. Written once, in the
    /// application's own storage, never in the CLI's. [`ConversationIdentity::AppAssigned`]
    /// providers write nothing.
    fn bind(
        &self,
        config_dir: &Path,
        session_id: Uuid,
        conversation: &ConversationRef,
    ) -> io::Result<()>;

    // --- conversation storage ---

    /// Every session id this provider has recorded for `cwd` (FR-014).
    ///
    /// Best-effort: a missing or unreadable source contributes nothing, never an error, so
    /// discovery never fails a project open. Replaces feature 021's `transcript_dir` + listing
    /// default, which encoded `claude`'s layout for everybody.
    fn recorded_session_ids(&self, config_dir: &Path, cwd: &Path) -> Vec<Uuid>;

    /// Whether this provider has recorded a conversation for this session.
    fn has_recorded_conversation(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> bool;

    /// Whether this conversation only continues another one the CLI had running in `cwd`
    /// (BUG-904, FR-017): `claude`'s `/clear` gives the same process a new conversation id, whose
    /// transcript opens with the `/clear` command. Best-effort, bounded read; defaults to `false`,
    /// the answer for a CLI whose conversation id never changes under a live session.
    fn starts_as_continuation(&self, _config_dir: &Path, _cwd: &Path, _session_id: Uuid) -> bool {
        false
    }

    /// The session that started `session_id`, when this provider's own record says so (feature 551,
    /// FR-001): a pure, bounded read, never a write. `None` is the answer for a provider with no
    /// native signal, for a record that names no parent, and for a parent no session is known by
    /// yet (the next discovery pass asks again). Never derived from a name, a path, a prefix or a
    /// timestamp (FR-002). Defaults to `None`.
    fn reported_origin(&self, _config_dir: &Path, _cwd: &Path, _session_id: Uuid) -> Option<Uuid> {
        None
    }

    /// The lines of this provider's recorded conversation that a structured session replays as
    /// its earlier messages (#2309, FR-008), each one a stream-json line. Best-effort like
    /// [`Self::read_title`]: nothing recorded, or unreadable, is empty. Defaults to empty, the
    /// answer for a CLI whose sessions are never structured.
    fn recorded_events(&self, _config_dir: &Path, _cwd: &Path, _session_id: Uuid) -> Vec<String> {
        Vec::new()
    }

    /// The latest title this provider has recorded, read from disk (best-effort I/O). NEVER
    /// errors: any missing file / read / parse failure yields `None`, so a title read never fails
    /// the session (FR-017).
    fn read_title(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> Option<String>;

    /// A label derived from the conversation's first typed turn (feature 032, FR-002), or `None`.
    ///
    /// Best-effort like [`Self::read_title`]: a missing, unreadable or unrecognised record yields
    /// `None`, never an error (FR-011). Reads a bounded prefix only (FR-014). It never reads a title,
    /// and `read_title` never returns a label: which of the two a row shows is the daemon's call
    /// (contract C1.4, C6). Required like every other method here — a CLI whose title already is
    /// its first message (`pi`) says so by answering `None` (C1.2).
    fn read_label(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> Option<String>;

    /// The conversation name carried by `title`, the (glyph-stripped) terminal title this CLI set
    /// while running in `cwd` — or `None` when the title names no conversation.
    ///
    /// The daemon learns a session's name from the OSC-0 title, so it has to know which titles are
    /// not names (feature 029, FR-004): recorded, a CLI's own product name would label every
    /// never-named session with it, and name recovery would then skip that session as already
    /// named. Each CLI decorates differently. Observed 2026-09-13: `claude` 2.1.270 starts as
    /// `"✳ Claude Code"` and `copilot` as `"GitHub Copilot"`, then each shows the bare name; `pi`
    /// shows `π - <folder>` until the conversation has a name and `π - <name> - <folder>` after.
    fn name_in_terminal_title(&self, title: &str, cwd: &Path) -> Option<String>;

    // --- durable close/remove suppression ---

    /// Record that the user closed or removed this session (FR-015): write an empty marker in the
    /// provider's own storage, so it survives even if the application's own record is lost.
    /// Best-effort I/O — a failure never fails the caller.
    fn mark_archived(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> io::Result<()>;

    /// Whether the user has closed or removed this session — the durable check discovery consults,
    /// independent of the application's own store.
    fn is_archived(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> bool;

    // --- activity ---

    /// How this provider's busy/idle events reach the daemon for one session. Pure, like every
    /// other derivation here — which is why [`ActivitySource::Hooks`] carries nothing.
    fn activity_source(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> ActivitySource;

    // --- tool server (feature 034) ---

    /// How a session of this CLI is bound to the session service's tool server at launch (FR-002),
    /// or why it cannot be (FR-005).
    /// The arguments that give a session `prompt` as its highest-priority instructions (#2894), or
    /// `None` when the CLI has no system-prompt mechanism: the role prompt then goes in front of
    /// the first typed prompt. Added to every launch of the session, resumes and respawns too.
    fn role_prompt_args(&self, prompt: &str) -> Option<Vec<String>>;

    /// The arguments that give a session its [`system_prompt`] from `role`, `added` (#2996) and
    /// `tools` (#3180).
    fn system_prompt_args(
        &self,
        role: Option<&str>,
        added: Option<&str>,
        tools: Option<&str>,
    ) -> Option<Vec<String>> {
        self.role_prompt_args(&system_prompt(role, added, tools)?)
    }

    fn tool_server_support(&self) -> ToolServerSupport;

    /// The signal that says a freshly started session is ready for its first prompt (FR-017,
    /// research R12). A fresh session never reports "awaiting input" before that prompt, so this
    /// is a separate signal, and it never moves the activity badge.
    fn input_readiness(&self) -> InputReadiness;

    /// Where this CLI records the folders it trusts without asking (FR-017, research R12). In a
    /// folder it has not trusted it shows a trust question first, and a first prompt typed then
    /// would answer it.
    fn folder_trust(&self) -> FolderTrust;

    /// The arguments that make a launch a structured session (feature 938, FR-005): the CLI reads
    /// user messages as stream-json on stdin and writes its events as stream-json on stdout,
    /// with partial-message deltas. `None` for a CLI that has no such mode, which is what refuses
    /// a structured session of it (FR-003, `SessionKind::check`). Placed before the session-id
    /// argument and the rest of [`Self::launch_args`] by the daemon (contracts/claude-stream-json.md).
    fn structured_args(&self) -> Option<&'static [&'static str]>;

    /// The environment a structured session of this CLI runs with besides a terminal session's
    /// (feature 944, research R5): set after the daemon's environment hygiene and before the
    /// launch's own variables. Empty by default.
    fn structured_env(&self) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    /// The arguments that launch a session with the user's model `choice` (#943 FR-017), after
    /// [`Self::launch_args`]. Empty by default: only Claude Code's model is chosen in the app.
    fn model_args(&self, _choice: &crate::sessions::structured::model::ModelChoice) -> Vec<String> {
        Vec::new()
    }

    /// The arguments that launch a session with the effective effort `level` (#1554 FR-010),
    /// after [`Self::model_args`]. Empty by default: only Claude Code's effort is chosen in the app
    /// (FR-012).
    fn effort_args(
        &self,
        _level: Option<&crate::sessions::structured::effort::EffortLevel>,
    ) -> Vec<String> {
        Vec::new()
    }

    // --- attaching existing sessions (feature 582) ---

    /// The working directories under which this provider's store may hold sessions of the project
    /// rooted at `root`, with `worktrees` the paths git lists (feature 582, research R3).
    ///
    /// **Unlike every other method here this one has a default**, because the common answer is
    /// the same for every provider: the known locations, the root and each listed worktree. Only a
    /// provider whose store directory *carries the path* ([`ClaudeProvider`]) can also find the
    /// directory of a worktree git no longer lists, and overrides it. Read-only: it lists
    /// directories and reads the first line of at most one transcript per unknown directory.
    fn store_dirs(&self, _config_dir: &Path, root: &Path, worktrees: &[PathBuf]) -> StoreDirs {
        StoreDirs::known(root, worktrees)
    }

    /// The directory this CLI keeps the conversations of sessions run in `cwd` in, with every file
    /// that belongs to one (#2816, research R10). Pure path derivation. `None` for a CLI whose files
    /// the application leaves alone: only Claude Code appends lines that can be masked in place.
    fn conversation_store(&self, _config_dir: &Path, _cwd: &Path) -> Option<PathBuf> {
        None
    }

    /// When the conversation was last written, for ordering a listing newest first (feature 582,
    /// research R4). One `stat`, never a read. `None` when it cannot be told.
    fn last_activity(
        &self,
        _config_dir: &Path,
        _cwd: &Path,
        _session_id: Uuid,
    ) -> Option<std::time::SystemTime> {
        None
    }
}

/// A working directory under which a provider's store may hold sessions of one project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreDir {
    /// The directory the sessions ran in; what the provider's read methods are asked about.
    pub cwd: PathBuf,
}

/// What [`AiCliProvider::store_dirs`] found: the directories, and what it skipped on the way.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoreDirs {
    /// The directories to list.
    pub dirs: Vec<StoreDir>,
    /// Entries skipped, to be shown to the user (an unreadable or corrupt directory never aborts).
    pub notes: Vec<crate::workspaces::attach::DiscoveryNote>,
}

impl StoreDirs {
    /// The known locations only: the project root and every listed worktree.
    pub fn known(root: &Path, worktrees: &[PathBuf]) -> Self {
        let mut dirs = vec![StoreDir {
            cwd: root.to_path_buf(),
        }];
        dirs.extend(worktrees.iter().map(|cwd| StoreDir { cwd: cwd.clone() }));
        Self {
            dirs,
            notes: Vec::new(),
        }
    }
}

impl AiCli {
    /// The name the tool server reports for this CLI (`ai_cli` in contracts/mcp-tools.md).
    pub fn tool_name(self) -> &'static str {
        match self {
            AiCli::ClaudeCode => "claude_code",
            AiCli::Copilot => "copilot",
            AiCli::Pi => "pi",
            AiCli::Codex => "codex",
            AiCli::OpenCode => "opencode",
            AiCli::Antigravity => "antigravity",
        }
    }

    /// The implementation behind this name.
    ///
    /// An **exhaustive match**, not a map: the map made the lookup partial by type while every
    /// caller wanted it infallible, and a `provider(which)` that can be absent is exactly the shape
    /// that invites an `unwrap()` on the set-wide paths where a wrong answer silently archives
    /// someone's sessions. Totality is structural here, and it costs a `match`.
    pub fn provider(self) -> &'static dyn AiCliProvider {
        static CLAUDE: ClaudeProvider = ClaudeProvider;
        static COPILOT: CopilotProvider = CopilotProvider;
        static PI: PiProvider = PiProvider;
        static CODEX: CodexProvider = CodexProvider;
        static OPENCODE: OpenCodeProvider = OpenCodeProvider;
        static ANTIGRAVITY: AntigravityProvider = AntigravityProvider;
        match self {
            AiCli::ClaudeCode => &CLAUDE,
            AiCli::Copilot => &COPILOT,
            AiCli::Pi => &PI,
            AiCli::Codex => &CODEX,
            AiCli::OpenCode => &OPENCODE,
            AiCli::Antigravity => &ANTIGRAVITY,
        }
    }
}

impl std::fmt::Display for AiCli {
    /// The **human-readable** name — "Claude Code", "GitHub Copilot".
    ///
    /// Of the two registers this seam carries, `Display` is the one a menu wants, and menus are
    /// what formats an `AiCli`: the Settings select and the per-session override list both render
    /// their options through `ToString`. So this is [`AiCliProvider::display_name`], and the other
    /// register — [`AiCliProvider::command`], the `claude`/`copilot` a sidebar row and the terminal
    /// bar carry — is only ever reached by asking for it in as many words.
    ///
    /// That asymmetry is deliberate rather than incidental. Both strings hang off the same
    /// provider and letting either leak into the other is the likeliest drift here, so the rule is
    /// that the *implicit* rendering is the sentence form and the label form must be spelled out.
    /// `tests/features_settings.rs` and `tests/features_sidebar.rs` hold both ends of it.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.provider().display_name())
    }
}

/// Which AI CLIs resolve **in this process's own environment** (feature 027, FR-023c).
///
/// The name is the point. FR-023c says availability MUST be determined *where sessions run* —
/// inside the sandbox under sandboxed placement, on the host under host placement — and the only
/// honest way to answer that is to ask the process that runs them. That process is the session
/// service, so the service calls this and reports the answer over the protocol
/// ([`crate::platform::protocol::messages::ClientMsg::AiCliAvailabilityRequest`]).
///
/// **The client must not call it.** Under sandboxed placement the client is on the host and the
/// sessions are not, so the client's own `PATH` answers a different question — one whose answer
/// happens to look plausible, which is why the mistake survived a whole feature. Before 027 the
/// client probed itself and the picker offered whatever the *developer's* machine had installed;
/// `micold-client/tests/cli_availability_comes_from_the_service.rs` is the gate that keeps it from
/// coming back.
///
/// In `AiCli::ALL`'s order, so the list a picker is built from is the declared one.
pub fn available_here() -> Vec<AiCli> {
    available_in(&process_path())
}

/// Which AI CLIs resolve on `path`, a `PATH` value the caller supplies (feature 029, BUG-001,
/// FR-003b).
///
/// [`available_here`] asks about this process's own `PATH`. A session service started from a
/// graphical login inherits the login session's, which lacks the directories a version manager adds, while
/// the sessions it spawns get those directories from the environment-include script. So the
/// service resolves the `PATH` a session *would be spawned with* and asks about that: a CLI is
/// offered exactly when a session started on it would find it.
///
/// In `AiCli::ALL`'s order, like [`available_here`].
pub fn available_in(path: &OsStr) -> Vec<AiCli> {
    offered()
        .filter(|which| which.provider().is_available(path))
        .collect()
}

/// The CLIs a client may choose: `AiCli::ALL` without [`NOT_YET_OFFERED`]. The picker, the MCP
/// tools' `ai_cli` and the orchestrator's provider lookup all use it (#2740).
pub fn offered() -> impl Iterator<Item = AiCli> {
    AiCli::offered()
}

impl AiCli {
    /// [`offered`], reachable from platform code through the type it already names (#2740).
    pub fn offered() -> impl Iterator<Item = AiCli> {
        AiCli::ALL
            .into_iter()
            .filter(|which| !NOT_YET_OFFERED.contains(which))
    }

    /// The refusal text for a CLI that is not [`offered`](Self::offered), as every create path words it.
    pub fn not_offered_message(self) -> String {
        crate::sessions::session::KindRefusal::NotOffered(self).to_string()
    }
}

pub use crate::platform::protocol::messages::StructuredCapabilities;

impl StructuredCapabilities {
    /// Claude Code: every control the client has.
    pub const CLAUDE: Self = Self {
        interrupt: true,
        steer: true,
        model_switch: true,
        effort_switch: true,
        mode_switch: true,
        permission_prompts: true,
        images: true,
    };

    /// An ACP agent as Micold drives it today: cancel, prompts and the Micold-side modes; no
    /// model or effort switch and no pictures until an agent advertises and the backend sends
    /// them. No steer: the daemon holds a message sent during a turn until the turn ends, since
    /// the hand-over of #3218 needs the CLI's receipts, which an ACP agent does not give; the
    /// backend's concurrent `session/prompt` waits for T001 to say how an agent treats it.
    pub const ACP: Self = Self {
        interrupt: true,
        steer: false,
        model_switch: false,
        effort_switch: false,
        mode_switch: true,
        permission_prompts: true,
        images: false,
    };

    /// A CLI with no structured mode.
    pub const NONE: Self = Self {
        interrupt: false,
        steer: false,
        model_switch: false,
        effort_switch: false,
        mode_switch: false,
        permission_prompts: false,
        images: false,
    };
}

impl AiCli {
    /// What `self`'s structured sessions can do ([`StructuredCapabilities`]).
    pub fn structured_capabilities(self) -> StructuredCapabilities {
        match self {
            AiCli::ClaudeCode => StructuredCapabilities::CLAUDE,
            AiCli::Antigravity => StructuredCapabilities::ACP,
            AiCli::Copilot | AiCli::Pi | AiCli::Codex | AiCli::OpenCode => {
                StructuredCapabilities::NONE
            }
        }
    }
}

/// CLIs the picker's listing leaves out although they may be installed: Antigravity cannot sign in
/// before #2740 T027, and offering a CLI nobody can sign in to is worse than not offering it.
const NOT_YET_OFFERED: [AiCli; 1] = [AiCli::Antigravity];

/// This process's own `PATH`, empty when it has none — the value [`available_here`] walks.
pub fn process_path() -> OsString {
    std::env::var_os("PATH").unwrap_or_default()
}

/// Whether `command` resolves to a file in a directory of `path`, a `PATH` value (feature 026,
/// FR-006/FR-010; the value is the caller's since feature 029 BUG-001).
///
/// Platform-neutral **without a `cfg`**, which is Principle VI's ask rather than a flourish: the
/// separator comes from [`std::env::split_paths`], and the Windows `.exe`/`.cmd` question is
/// answered by `PATHEXT`, which Windows sets and Unix does not. So one code path decides it on all
/// three platforms, and the least-exercised one is not the one with its own branch.
///
/// It deliberately does not check the executable bit: that needs `PermissionsExt` behind a
/// `cfg(unix)`, and a file on `PATH` under the CLI's own name that is not executable is a broken
/// installation the spawn will report anyway (FR-010's failure path).
fn resolves_on_path(command: &str, path: &OsStr) -> bool {
    resolve_on_path(command, path).is_some()
}

/// The `PATHEXT` entries of this process, each with its leading dot (`.EXE;.CMD;…`); empty where
/// the variable is unset, as on Unix.
pub fn pathext() -> Vec<String> {
    std::env::var("PATHEXT")
        .unwrap_or_default()
        .split(';')
        .filter(|entry| !entry.is_empty())
        .map(str::to_string)
        .collect()
}

/// The file `command` resolves to on `path` (same rules as [`resolves_on_path`]), so a spawn can
/// use it directly: `Command::new` would not find a Windows `.cmd` shim by its bare name.
pub fn resolve_on_path(command: &str, path: &OsStr) -> Option<PathBuf> {
    let is_file = |candidate: &PathBuf| {
        std::fs::metadata(candidate)
            .map(|meta| meta.is_file())
            .unwrap_or(false)
    };
    let extensions = pathext();
    // An empty component is dropped rather than walked. `split_paths("")` yields one empty path,
    // and joining a command onto it gives the bare relative name, which would resolve against the
    // process's current directory — so a `pi` file sitting in the service's working directory would
    // read as installed. Before feature 029 the caller's `PATH` was always this process's own and
    // an absent one returned `false` outright; now the value comes from the environment-include
    // result, where an empty or partly empty `PATH` is ordinary.
    std::env::split_paths(path)
        .filter(|dir| !dir.as_os_str().is_empty())
        .find_map(|dir| {
            std::iter::once(dir.join(command))
                .chain(
                    extensions
                        .iter()
                        .map(|ext| dir.join(format!("{command}{ext}"))),
                )
                .find(|candidate| is_file(candidate))
        })
}

// ---------------------------------------------------------------------------------------
// Claude Code
// ---------------------------------------------------------------------------------------

/// Anthropic's `claude` (Claude Code) CLI. Verified against v2.1.210 (research R6). See the
/// `claude` profile in `specs/005-worktree-session-terminal/contracts/claude-cli.md`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClaudeProvider;

/// Where Claude Code writes the conversation `id` of a session in `cwd` (#3141). Pure, no I/O.
#[must_use]
pub fn claude_transcript(config_dir: &Path, cwd: &Path, id: Uuid) -> PathBuf {
    ClaudeProvider.transcript_path(config_dir, cwd, id)
}

impl ClaudeProvider {
    /// Environment variable overriding the default `~/.claude` config directory.
    const CONFIG_DIR_ENV: &'static str = "CLAUDE_CONFIG_DIR";

    /// `<config>/projects/<encoded-cwd>/` — every conversation transcript for sessions run in
    /// `cwd` (research R6). Pure path derivation, no I/O.
    ///
    /// A private helper rather than trait surface: it is `claude`'s layout and nothing else's, and
    /// leaving it on the seam is what made the seam un-substitutable (FR-021).
    fn transcript_dir(&self, config_dir: &Path, cwd: &Path) -> PathBuf {
        config_dir.join("projects").join(Self::encode(cwd))
    }

    /// The worktree path with every non-alphanumeric char replaced by `-`. Lossy, which is why
    /// [`AiCliProvider::store_dirs`] checks a transcript's own `cwd` before trusting a directory.
    fn encode(cwd: &Path) -> String {
        cwd.to_string_lossy()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect()
    }

    /// The `cwd` the first transcript of `dir` records: `Ok(None)` when there is no transcript or
    /// none of its leading lines names one, `Err` when the first line is not JSON or the
    /// directory cannot be read. Bounded to one transcript's first-turn prefix (research R3).
    fn first_transcript_cwd(dir: &Path) -> Result<Option<PathBuf>, ()> {
        let mut transcripts: Vec<PathBuf> = std::fs::read_dir(dir)
            .map_err(|_| ())?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("jsonl"))
            .collect();
        transcripts.sort();
        let Some(first) = transcripts.first() else {
            return Ok(None);
        };
        let prefix = crate::sessions::first_turn::read_prefix(first).ok_or(())?;
        let text = String::from_utf8_lossy(&prefix);
        for (index, line) in text.lines().filter(|l| !l.trim().is_empty()).enumerate() {
            match serde_json::from_str::<serde_json::Value>(line) {
                Ok(value) => {
                    if let Some(cwd) = value.get("cwd").and_then(|c| c.as_str()) {
                        return Ok(Some(PathBuf::from(cwd)));
                    }
                }
                // Only the first line decides "corrupt": later lines are the CLI's to shape.
                Err(_) if index == 0 => return Err(()),
                Err(_) => {}
            }
        }
        Ok(None)
    }

    /// The conversation transcript for one session. Pure path derivation, no I/O.
    fn transcript_path(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> PathBuf {
        self.transcript_dir(config_dir, cwd)
            .join(format!("{session_id}.jsonl"))
    }

    /// The durable close/remove marker, beside the transcript. Pure path derivation, no I/O.
    fn archived_marker_path(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> PathBuf {
        self.transcript_dir(config_dir, cwd)
            .join(format!("{session_id}.archived"))
    }

    /// The name `claude` **currently** holds for the conversation, from its JSONL transcript.
    ///
    /// The latest non-empty `{"type":"custom-title","customTitle":"…"}` if there is one: that kind
    /// alone ranks above position, because `claude` re-emits the *pre-rename*
    /// `{"type":"ai-title","aiTitle":"…"}` on every turn after a `/rename`, so the last name record
    /// written is not the current name (C16.1, BUG-002).
    ///
    /// Failing that, the latest `{"type":"agent-name","agentName":"…"}` **or** `ai-title` **by
    /// position**. Those two stay positional rather than ranked by kind: they agree on every
    /// observed transcript and `claude` writes `agent-name` last, so position gives today's answer,
    /// and it stays right if a later `claude` re-titles a conversation without re-emitting
    /// `agent-name` — where ranking that kind above position would pin an early name for ever,
    /// which is this bug again.
    ///
    /// Best-effort: blank and unparseable lines are skipped, and an empty value is not a name.
    fn parse_title(&self, transcript: &str) -> Option<String> {
        let mut custom = None;
        let mut positional = None;
        for line in transcript.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
                continue;
            };
            let (slot, field) = match value.get("type").and_then(|t| t.as_str()) {
                Some("custom-title") => (&mut custom, "customTitle"),
                Some("agent-name") => (&mut positional, "agentName"),
                Some("ai-title") => (&mut positional, "aiTitle"),
                _ => continue,
            };
            if let Some(name) = value.get(field).and_then(|t| t.as_str()) {
                if !name.is_empty() {
                    *slot = Some(name.to_string());
                }
            }
        }
        custom.or(positional)
    }
}

impl AiCliProvider for ClaudeProvider {
    fn id(&self) -> AiCli {
        AiCli::ClaudeCode
    }

    fn display_name(&self) -> &'static str {
        "Claude Code"
    }

    fn command(&self) -> &'static str {
        "claude"
    }

    fn is_available(&self, path: &OsStr) -> bool {
        resolves_on_path(self.command(), path)
    }

    fn launch_args(&self, session_id: Uuid, mode: LaunchMode) -> Vec<String> {
        let id = session_id.to_string();
        match mode {
            // The app owns the id up front (research R6).
            LaunchMode::Fresh => vec!["--session-id".to_string(), id],
            // Resume a specific session — never `--continue` (claude-cli.md).
            LaunchMode::Resume => vec!["--resume".to_string(), id],
        }
    }

    fn identity(&self) -> ConversationIdentity {
        ConversationIdentity::AppAssigned
    }

    fn launch_args_in(
        &self,
        _config_dir: Option<&Path>,
        session_id: Uuid,
        mode: LaunchMode,
    ) -> Vec<String> {
        self.launch_args(session_id, mode)
    }

    fn new_conversations(
        &self,
        _config_dir: &Path,
        _cwd: &Path,
        _since: std::time::SystemTime,
    ) -> Vec<ConversationRef> {
        Vec::new()
    }

    fn bind(
        &self,
        _config_dir: &Path,
        _session_id: Uuid,
        _conversation: &ConversationRef,
    ) -> io::Result<()> {
        Ok(())
    }

    fn config_dir(&self) -> Option<PathBuf> {
        env_or_home(Self::CONFIG_DIR_ENV, &[".claude"])
    }

    fn sandbox_auth_file(&self, home: &Path) -> Option<PathBuf> {
        Some(home.join(".claude").join(".credentials.json"))
    }

    fn launch_env(&self) -> Vec<(String, String)> {
        // Nothing. `claude` is configured by its own files and by the user's environment, and this
        // application adds neither.
        Vec::new()
    }

    fn recorded_session_ids(&self, config_dir: &Path, cwd: &Path) -> Vec<Uuid> {
        // List the per-cwd transcript directory and parse each `*.jsonl` filename as an id.
        // Best-effort: a missing or unreadable directory, or an unparseable filename, simply
        // contributes nothing. The `.jsonl` filter is also what excludes this provider's own
        // `<uuid>.archived` markers, which live in the same directory.
        let Ok(entries) = std::fs::read_dir(self.transcript_dir(config_dir, cwd)) else {
            return Vec::new();
        };
        entries
            .filter_map(|entry| entry.ok())
            .filter_map(|entry| {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("jsonl") {
                    return None;
                }
                path.file_stem()?.to_str()?.parse::<Uuid>().ok()
            })
            .collect()
    }

    fn conversation_store_root(&self, config_dir: &Path) -> PathBuf {
        config_dir.join("projects")
    }

    fn has_recorded_conversation(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> bool {
        self.transcript_path(config_dir, cwd, session_id).exists()
    }

    fn starts_as_continuation(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> bool {
        crate::sessions::first_turn::read_prefix(&self.transcript_path(config_dir, cwd, session_id))
            .is_some_and(|prefix| crate::sessions::first_turn::claude_starts_with_clear(&prefix))
    }

    fn read_title(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> Option<String> {
        let contents =
            std::fs::read_to_string(self.transcript_path(config_dir, cwd, session_id)).ok()?;
        self.parse_title(&contents)
    }

    fn recorded_events(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> Vec<String> {
        // Only the tail a stream can hold: the last MAX_EVENTS_FILE_BYTES, whole lines, newest
        // MAX_EVENTS kept (the stream would trim to its bounds anyway).
        let Some(bytes) = crate::sessions::first_turn::read_suffix_bounded(
            &self.transcript_path(config_dir, cwd, session_id),
            crate::sessions::structured::MAX_EVENTS_FILE_BYTES,
        ) else {
            return Vec::new();
        };
        let mut kept: Vec<String> = String::from_utf8_lossy(&bytes)
            .lines()
            .filter(|line| {
                serde_json::from_str::<serde_json::Value>(line).is_ok_and(|value| {
                    crate::sessions::first_turn::claude_is_replayed_message(&value)
                })
            })
            .map(str::to_owned)
            .collect();
        let excess = kept
            .len()
            .saturating_sub(crate::sessions::structured::MAX_EVENTS);
        kept.drain(..excess);
        kept
    }

    fn read_label(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> Option<String> {
        // The same transcript `read_title` reads, but only its bounded prefix (C2, FR-014).
        let prefix = crate::sessions::first_turn::read_prefix(
            &self.transcript_path(config_dir, cwd, session_id),
        )?;
        crate::sessions::first_turn::claude_first_turn(&prefix)
    }

    fn name_in_terminal_title(&self, title: &str, _cwd: &Path) -> Option<String> {
        (title != "Claude Code").then(|| title.to_string())
    }

    fn mark_archived(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> io::Result<()> {
        let path = self.archived_marker_path(config_dir, cwd, session_id);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, "")
    }

    fn is_archived(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> bool {
        self.archived_marker_path(config_dir, cwd, session_id)
            .exists()
    }

    fn role_prompt_args(&self, prompt: &str) -> Option<Vec<String>> {
        // A system prompt outranks the first message, and is given again on every launch, so it
        // survives a resume, a respawn and a compaction (#2894).
        Some(vec![
            "--append-system-prompt".to_string(),
            prompt.to_string(),
        ])
    }

    fn tool_server_support(&self) -> ToolServerSupport {
        // `claude --mcp-config <file>` adds servers on top of the user's own (research R1).
        ToolServerSupport::McpConfigArg
    }

    fn input_readiness(&self) -> InputReadiness {
        // Its `SessionStart` hook never reaches an HTTP receiver (quickstart §B3).
        InputReadiness::OutputSettled
    }

    fn model_args(&self, choice: &crate::sessions::structured::model::ModelChoice) -> Vec<String> {
        crate::sessions::structured::model::launch_args(choice)
    }

    fn effort_args(
        &self,
        level: Option<&crate::sessions::structured::effort::EffortLevel>,
    ) -> Vec<String> {
        level
            .map(|level| vec!["--effort".to_owned(), level.as_str().to_owned()])
            .unwrap_or_default()
    }

    fn structured_args(&self) -> Option<&'static [&'static str]> {
        Some(&[
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
        ])
    }

    /// Without it a subagent's stream carries only its first message and its tool calls; with it,
    /// its text and thinking too, at every depth (feature 944, research R5). An environment
    /// variable rather than `--forward-subagent-text`, which an older CLI refuses.
    fn structured_env(&self) -> &'static [(&'static str, &'static str)] {
        &[("CLAUDE_CODE_FORWARD_SUBAGENT_TEXT", "1")]
    }

    fn folder_trust(&self) -> FolderTrust {
        FolderTrust::ClaudeProjects
    }

    fn conversation_store(&self, config_dir: &Path, cwd: &Path) -> Option<PathBuf> {
        Some(self.transcript_dir(config_dir, cwd))
    }

    fn store_dirs(&self, config_dir: &Path, root: &Path, worktrees: &[PathBuf]) -> StoreDirs {
        use crate::workspaces::attach::{is_within, path_key, DiscoveryNote, SkipReason};
        let mut found = StoreDirs::known(root, worktrees);
        let known: std::collections::HashSet<String> =
            found.dirs.iter().map(|d| Self::encode(&d.cwd)).collect();
        let managed = root.join(".claude").join("worktrees");
        // Every directory a worktree of this project could encode to starts with this.
        let prefix = format!("{}-", Self::encode(&managed)).to_lowercase();
        let Ok(entries) = std::fs::read_dir(config_dir.join("projects")) else {
            return found;
        };
        let mut candidates: Vec<(String, PathBuf)> = entries
            .flatten()
            .filter_map(|e| Some((e.file_name().to_str()?.to_string(), e.path())))
            .filter(|(name, path)| {
                !known.contains(name) && name.to_lowercase().starts_with(&prefix) && path.is_dir()
            })
            .collect();
        candidates.sort();
        for (_, dir) in candidates {
            match Self::first_transcript_cwd(&dir) {
                // The encoding collides across projects (`a/b-c` and `a-b/c`), so the transcript
                // has the last word (FR-007).
                Ok(Some(cwd)) if is_within(&path_key(&cwd), &path_key(&managed)) => {
                    found.dirs.push(StoreDir { cwd });
                }
                Ok(_) => {}
                Err(()) => found.notes.push(DiscoveryNote {
                    provider: Some(AiCli::ClaudeCode),
                    path: Some(dir),
                    reason: SkipReason::EntryCorrupt,
                }),
            }
        }
        found
    }

    fn last_activity(
        &self,
        config_dir: &Path,
        cwd: &Path,
        session_id: Uuid,
    ) -> Option<std::time::SystemTime> {
        std::fs::metadata(self.transcript_path(config_dir, cwd, session_id))
            .and_then(|m| m.modified())
            .ok()
    }

    fn activity_source(
        &self,
        _config_dir: &Path,
        _cwd: &Path,
        _session_id: Uuid,
    ) -> ActivitySource {
        // Feature 010's mechanism, preserved byte-for-byte precisely *because* the variant carries
        // nothing: the daemon keeps choosing, writing and passing the hook settings file exactly
        // as it does today, and this only names which mechanism applies.
        ActivitySource::Hooks
    }
}

// ---------------------------------------------------------------------------------------
// GitHub Copilot
// ---------------------------------------------------------------------------------------

/// GitHub's `copilot` CLI. Verified against 1.0.62 and re-verified against 1.0.80 (research
/// R1–R6, R12). See `specs/026-multi-provider-sessions/contracts/copilot-cli.md` — with one clause
/// of it since superseded: that contract says only `name:` is ever read from `workspace.yaml`, and
/// feature 032 (FR-016, `specs/032-untitled-session-labels/contracts/first-turn-label.md` C7) added
/// the older `summary:` behind it and a first-turn label from `events.jsonl`.
#[derive(Debug, Clone, Copy, Default)]
pub struct CopilotProvider;

impl CopilotProvider {
    /// Environment variable relocating the whole `~/.copilot` store (verified: no leakage).
    const CONFIG_DIR_ENV: &'static str = "COPILOT_HOME";

    /// `<base>/sidebar-sessions-state/<sha256_hex(cwd)>.json` — the per-working-directory index of
    /// session ids Copilot maintains for its own picker. Pure path derivation, no I/O.
    fn index_path(&self, config_dir: &Path, cwd: &Path) -> PathBuf {
        let hashed =
            crate::platform::protocol::hashing::sha256_hex(cwd.to_string_lossy().as_bytes());
        config_dir
            .join("sidebar-sessions-state")
            .join(format!("{hashed}.json"))
    }

    /// `<base>/session-state/<uuid>/` — one conversation's own directory. Pure, no I/O.
    fn session_dir(&self, config_dir: &Path, session_id: Uuid) -> PathBuf {
        config_dir
            .join("session-state")
            .join(session_id.to_string())
    }

    /// `<base>/session-state/<uuid>/events.jsonl` — the append-only turn log. Created lazily on
    /// the first user message, so its *existence* is what "a conversation was recorded" means.
    fn events_path(&self, config_dir: &Path, session_id: Uuid) -> PathBuf {
        self.session_dir(config_dir, session_id)
            .join("events.jsonl")
    }

    /// `<base>/session-state/<uuid>/workspace.yaml` — the session's own metadata, of which only the
    /// two title keys are ever read (`name:`, and `summary:` behind it). Pure, no I/O.
    fn workspace_path(&self, config_dir: &Path, session_id: Uuid) -> PathBuf {
        self.session_dir(config_dir, session_id)
            .join("workspace.yaml")
    }

    /// The value of a top-level `key:` scalar in a small YAML document, or `None`.
    ///
    /// Purpose-built rather than a YAML dependency (research R4), and it handles exactly the three
    /// forms Copilot writes: plain, single-quoted and double-quoted. The quoted forms are not
    /// decoration — a summarised title routinely contains a colon (`name: 'Reply with the single
    /// word: hello'` is a captured fixture), and a naive `split(':')` reader truncates it at the
    /// first one while looking correct on every title that has none.
    ///
    /// Deliberately narrow: no block scalars, no anchors, no escapes beyond stripping the quotes.
    /// Anything it cannot read yields `None`, which is a label that stays `Pending` — never an
    /// error, and never a wrong title (FR-017). A block scalar (`summary: |-`) is exactly that
    /// case: its value lives on the *following* lines, so the key's own value is the indicator
    /// itself, and returning it would title the row `|-` (C7.2).
    fn read_yaml_scalar(contents: &str, key: &str) -> Option<String> {
        for line in contents.lines() {
            // Top-level keys only: an indented `name:` belongs to some nested mapping we are not
            // reading, and taking it would attribute another object's value to the session.
            if line.starts_with(char::is_whitespace) {
                continue;
            }
            let Some(rest) = line.strip_prefix(key) else {
                continue;
            };
            let Some(value) = rest.strip_prefix(':') else {
                continue;
            };
            let value = value.trim();
            // Tested on the **raw** value, before the quotes come off: a block scalar is an
            // unquoted `|` or `>` where the value should be, while `summary: "> rewrite the
            // release notes"` is an ordinary one-line title that happens to start with `>` (C7.2).
            if value.starts_with(['|', '>']) {
                return None;
            }
            let unquoted = match (value.chars().next(), value.chars().last()) {
                (Some('\''), Some('\'')) | (Some('"'), Some('"')) if value.len() >= 2 => {
                    &value[1..value.len() - 1]
                }
                _ => value,
            };
            if unquoted.is_empty() {
                return None;
            }
            return Some(unquoted.to_string());
        }
        None
    }

    /// `<base>/session-state/<uuid>/micold.archived` — our sentinel in Copilot's storage.
    ///
    /// Safe *inside* the session directory because discovery reads the index file, not a directory
    /// listing, so this can never be misread as a session — `claude`'s `.jsonl`-extension filter
    /// has no counterpart to need here.
    fn archived_marker_path(&self, config_dir: &Path, session_id: Uuid) -> PathBuf {
        self.session_dir(config_dir, session_id)
            .join("micold.archived")
    }
}

impl AiCliProvider for CopilotProvider {
    fn id(&self) -> AiCli {
        AiCli::Copilot
    }

    fn display_name(&self) -> &'static str {
        "GitHub Copilot"
    }

    fn command(&self) -> &'static str {
        "copilot"
    }

    fn is_available(&self, path: &OsStr) -> bool {
        resolves_on_path(self.command(), path)
    }

    fn launch_args(&self, session_id: Uuid, mode: LaunchMode) -> Vec<String> {
        let id = session_id.to_string();
        // `--no-remote` is deliberate, not incidental: without it Copilot enables remote session
        // access, and a session this application spawned on the user's behalf must not be remotely
        // steerable absent an explicit opt-in (Principle IV, research R12). It is a per-launch
        // flag, so no user configuration is modified (FR-011).
        //
        // `--allow-all-tools` is **not** passed: the session is interactive and the user answers
        // Copilot's permission prompts in its own terminal, exactly as they answer `claude`'s.
        match mode {
            LaunchMode::Fresh => vec!["--session-id".to_string(), id, "--no-remote".to_string()],
            // `--resume=<uuid>`, one argument: bare `--resume` opens Copilot's interactive picker,
            // and the application always targets a specific id.
            LaunchMode::Resume => vec![format!("--resume={id}"), "--no-remote".to_string()],
        }
    }

    fn identity(&self) -> ConversationIdentity {
        ConversationIdentity::AppAssigned
    }

    fn launch_args_in(
        &self,
        _config_dir: Option<&Path>,
        session_id: Uuid,
        mode: LaunchMode,
    ) -> Vec<String> {
        self.launch_args(session_id, mode)
    }

    fn new_conversations(
        &self,
        _config_dir: &Path,
        _cwd: &Path,
        _since: std::time::SystemTime,
    ) -> Vec<ConversationRef> {
        Vec::new()
    }

    fn bind(
        &self,
        _config_dir: &Path,
        _session_id: Uuid,
        _conversation: &ConversationRef,
    ) -> io::Result<()> {
        Ok(())
    }

    fn config_dir(&self) -> Option<PathBuf> {
        // Home-relative on every platform, including Windows, where it is `%USERPROFILE%\.copilot`
        // — verified against the shipped CLI rather than assumed (T081). Copilot's own resolver
        // takes the home directory as an argument and neither the platform nor `%LOCALAPPDATA%`,
        // while its *cache* home right beside it takes all three; every `.copilot` literal in the
        // CLI joins it to `homedir()` with no branch. Nothing here needs a `cfg!(windows)` arm.
        env_or_home(Self::CONFIG_DIR_ENV, &[".copilot"])
    }

    fn sandbox_auth_file(&self, _home: &Path) -> Option<PathBuf> {
        // Signs in inside the sandbox; nothing a read-only share could carry.
        None
    }

    fn launch_env(&self) -> Vec<(String, String)> {
        // Nothing. Copilot's one deliberate restraint — `--no-remote` — is a launch *argument*,
        // where it is visible in the command line the user can read back.
        Vec::new()
    }

    fn recorded_session_ids(&self, config_dir: &Path, cwd: &Path) -> Vec<Uuid> {
        // Copilot's per-working-directory index — the same file its own session picker reads, so it
        // is as authoritative as anything on disk. One file read per location, against a scan of
        // every session directory ever created (253 on the development machine, a number that only
        // grows); the scan is the documented recovery path, never the primary route (research R3).
        //
        // Best-effort at every step: a missing, unreadable, truncated or empty file contributes
        // nothing and never an error, so a project open cannot fail on another vendor's file.
        let Ok(bytes) = std::fs::read(self.index_path(config_dir, cwd)) else {
            return Vec::new();
        };
        let Ok(index) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            return Vec::new();
        };
        // `schemaVersion` is Copilot's, not ours. Anything other than `1` is treated as unreadable
        // rather than parsed hopefully — a format we have not seen is not a format we can read.
        if index.get("schemaVersion").and_then(|v| v.as_u64()) != Some(1) {
            return Vec::new();
        }
        index
            .get("sessionIds")
            .and_then(|ids| ids.as_array())
            .map(|ids| {
                ids.iter()
                    .filter_map(|id| id.as_str()?.parse::<Uuid>().ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn conversation_store_root(&self, config_dir: &Path) -> PathBuf {
        config_dir.join("session-state")
    }

    fn has_recorded_conversation(&self, config_dir: &Path, _cwd: &Path, session_id: Uuid) -> bool {
        // `events.jsonl` is created lazily on the **first user message**, not at session start, so
        // its existence is exactly "a conversation was recorded". A session directory without it
        // was opened and never used (contract, "Recorded-conversation detection").
        //
        // Note `cwd` is unused: Copilot keys conversations by session id alone, and the working
        // directory only ever enters through the per-cwd *index*. The parameter stays because the
        // seam is shared — `claude` needs it, and a signature that varied by provider would not be
        // a seam.
        self.events_path(config_dir, session_id).exists()
    }

    fn read_title(&self, config_dir: &Path, _cwd: &Path, session_id: Uuid) -> Option<String> {
        // `name:` in the session's own `workspace.yaml`, absent until Copilot has summarised the
        // conversation and updated as it grows — the same lifecycle as `claude`'s `ai-title`, so
        // the same `Pending → Named` transition applies.
        //
        // Copilot 1.0.36 and earlier wrote that same title under `summary:` instead, and 44 of the
        // sessions on the development machine still carry only that key (feature 032 FR-016, C7.1).
        // It is Copilot's own summary of the conversation, so it is a title and outranks anything
        // derived from a raw prompt; a `name:` beside it is the newer key and wins.
        //
        // Read with a purpose-built single-scalar reader rather than a YAML crate (research R4).
        // Only the title keys are ever wanted from this file: `cwd` is already known from the
        // index, and `git_root`/`repository`/`branch` are not used. A dozen lines against a new
        // dependency tree is not a close call.
        let contents = std::fs::read_to_string(self.workspace_path(config_dir, session_id)).ok()?;
        Self::read_yaml_scalar(&contents, "name")
            .or_else(|| Self::read_yaml_scalar(&contents, "summary"))
    }

    fn read_label(&self, config_dir: &Path, _cwd: &Path, session_id: Uuid) -> Option<String> {
        // The same `events.jsonl` `has_recorded_conversation` and `activity_source` point at, read
        // only as far as the bound allows (C2, C4, FR-014).
        let prefix =
            crate::sessions::first_turn::read_prefix(&self.events_path(config_dir, session_id))?;
        crate::sessions::first_turn::copilot_first_turn(&prefix)
    }

    fn name_in_terminal_title(&self, title: &str, _cwd: &Path) -> Option<String> {
        (title != "GitHub Copilot").then(|| title.to_string())
    }

    fn mark_archived(&self, config_dir: &Path, _cwd: &Path, session_id: Uuid) -> io::Result<()> {
        let path = self.archived_marker_path(config_dir, session_id);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, "")
    }

    fn is_archived(&self, config_dir: &Path, _cwd: &Path, session_id: Uuid) -> bool {
        self.archived_marker_path(config_dir, session_id).exists()
    }

    fn last_activity(
        &self,
        config_dir: &Path,
        _cwd: &Path,
        session_id: Uuid,
    ) -> Option<std::time::SystemTime> {
        std::fs::metadata(self.events_path(config_dir, session_id))
            .and_then(|m| m.modified())
            .ok()
    }

    fn role_prompt_args(&self, _prompt: &str) -> Option<Vec<String>> {
        None
    }

    fn tool_server_support(&self) -> ToolServerSupport {
        // `copilot --additional-mcp-config @<file>` augments the user's config (research R3).
        ToolServerSupport::AdditionalMcpConfig
    }

    fn input_readiness(&self) -> InputReadiness {
        // Copilot writes nothing to its event log before the first user message (feature 026).
        InputReadiness::OutputSettled
    }

    fn structured_args(&self) -> Option<&'static [&'static str]> {
        None
    }

    fn folder_trust(&self) -> FolderTrust {
        FolderTrust::CopilotTrustedFolders
    }

    fn activity_source(&self, config_dir: &Path, _cwd: &Path, session_id: Uuid) -> ActivitySource {
        // A path, unlike `claude`'s payload-free `Hooks`, because this one *is* arithmetic:
        // `<base>/session-state/<uuid>/events.jsonl`. The asymmetry is the point of the enum —
        // see [`ActivitySource::Hooks`] for why the other arm cannot carry one.
        //
        // Naming a source commits the daemon to nothing. It opens one only for a session it is
        // supervising; a session merely discovered under FR-014 is never watched (SC-006).
        ActivitySource::EventLog {
            path: self.events_path(config_dir, session_id),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Pi
// ---------------------------------------------------------------------------------------

/// The `pi` coding agent (`@earendil-works/pi-coding-agent`). Verified against 0.85.1 (feature
/// 029, research R1-R12). See `specs/029-pi-cli-provider/contracts/pi-cli.md`.
///
/// The third provider, and the first the seam was not designed around — which is the feature's
/// second purpose. Everything Pi needs that `claude` and `copilot` did not is expressed as an
/// answer this trait already asks every provider for, except one: activity, which is why
/// [`ActivitySource::Extension`] exists.
#[derive(Debug, Clone, Copy, Default)]
pub struct PiProvider;

impl PiProvider {
    /// Environment variable relocating Pi's whole base directory (documented as "Override the
    /// config directory"). Empty is treated as absent, matching the other two providers.
    const CONFIG_DIR_ENV: &'static str = "PI_CODING_AGENT_DIR";

    /// Pi's per-working-directory encoding: the absolute path with its leading separator stripped
    /// and every `/`, `\` and `:` turned into `-`, wrapped in `--`…`--`. For `/home/u/proj/wt`
    /// that is `--home-u-proj-wt--`. Pure, no I/O.
    ///
    /// The `:` is not decoration — it is what makes a Windows path (`C:\Users\u\proj`) encode to
    /// something without a drive separator in it. One encoder for all three platforms, which is why
    /// there is no `cfg` arm anywhere in this provider (Principle VI).
    fn encoded_cwd(cwd: &Path) -> String {
        let raw = cwd.to_string_lossy();
        let trimmed = raw
            .strip_prefix('/')
            .or_else(|| raw.strip_prefix('\\'))
            .unwrap_or(&raw);
        let body: String = trimmed
            .chars()
            .map(|c| {
                if matches!(c, '/' | '\\' | ':') {
                    '-'
                } else {
                    c
                }
            })
            .collect();
        format!("--{body}--")
    }

    /// `<base>/sessions/--<encoded cwd>--/` — every conversation Pi has recorded for `cwd`. Pure,
    /// no I/O.
    fn session_dir(&self, config_dir: &Path, cwd: &Path) -> PathBuf {
        config_dir.join("sessions").join(Self::encoded_cwd(cwd))
    }

    /// How much of a conversation a label is worth reading (FR-011, SC-006b). A name set at
    /// startup, and the first user message by definition, sit well inside it; a `/name` hours into
    /// a long conversation does not, and the row falls back rather than paying for the whole file.
    const TITLE_BUDGET_BYTES: u64 = 64 * 1024;

    /// A conversation's file in the store: `(session id, path)` for every `<timestamp>_<id>.jsonl`
    /// in `cwd`'s directory. The id is the part after the *first* underscore — the timestamp Pi
    /// writes carries `-` separators and no underscore. Nothing is opened: a listing is the cost.
    fn conversations(&self, config_dir: &Path, cwd: &Path) -> Vec<(String, PathBuf)> {
        let Ok(entries) = std::fs::read_dir(self.session_dir(config_dir, cwd)) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
            .filter_map(|entry| {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("jsonl") {
                    return None;
                }
                let (_timestamp, id) = path.file_stem()?.to_str()?.split_once('_')?;
                Some((id.to_string(), path))
            })
            .collect()
    }

    /// `<session dir>/<session-id>.archived` — beside the conversation, and filtered out of every
    /// listing (ours and Pi's) because it is not `.jsonl`.
    fn archived_marker_path(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> PathBuf {
        self.session_dir(config_dir, cwd)
            .join(format!("{session_id}.archived"))
    }

    /// Resolve a label from a bounded prefix of a conversation: the latest non-empty
    /// `session_info` name, else the first user message's text. The last line is dropped unless
    /// the prefix ended on a newline, so a line still being appended is never read half-written.
    fn parse_title(prefix: &[u8]) -> Option<String> {
        let complete = &prefix[..prefix.iter().rposition(|byte| *byte == b'\n')?];
        let mut name = None;
        let mut first_message = None;
        for line in complete.split(|byte| *byte == b'\n') {
            let Ok(entry) = serde_json::from_slice::<serde_json::Value>(line) else {
                continue;
            };
            match entry.get("type").and_then(|kind| kind.as_str()) {
                Some("session_info") => {
                    if let Some(named) = entry
                        .get("name")
                        .and_then(|value| value.as_str())
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                    {
                        name = Some(named.to_string());
                    }
                }
                Some("message") if first_message.is_none() => {
                    let message = entry.get("message");
                    if message
                        .and_then(|m| m.get("role"))
                        .and_then(|role| role.as_str())
                        != Some("user")
                    {
                        continue;
                    }
                    first_message = message
                        .and_then(|m| m.get("content"))
                        .and_then(Self::message_text);
                }
                _ => {}
            }
        }
        name.or(first_message)
    }

    /// A message's text, whichever of Pi's two content shapes it uses: a bare string, or an array
    /// of parts of which only `text` parts carry words. Whitespace is collapsed, because a row
    /// label is one line.
    fn message_text(content: &serde_json::Value) -> Option<String> {
        let raw = match content {
            serde_json::Value::String(text) => text.clone(),
            serde_json::Value::Array(parts) => parts
                .iter()
                .filter(|part| part.get("type").and_then(|kind| kind.as_str()) == Some("text"))
                .filter_map(|part| part.get("text").and_then(|text| text.as_str()))
                .collect::<Vec<_>>()
                .join(" "),
            _ => return None,
        };
        let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        (!collapsed.is_empty()).then_some(collapsed)
    }

    /// The conversation file for `(cwd, session_id)`, if one is there.
    ///
    /// A *listing*, not a path derivation, and that is forced by the layout: the filename is
    /// `<timestamp>_<session-id>.jsonl` and the timestamp is the creation time, which nobody
    /// holding the id can reconstruct. So the id is read back out of each name — the part after
    /// the **first** underscore, which is what keeps Pi's own `-`-separated timestamp form
    /// unambiguous — and compared.
    ///
    /// Best-effort at every step: a missing or unreadable directory yields `None`, never an error.
    /// One directory listing, no file opened (FR-015).
    fn conversation_path(
        &self,
        config_dir: &Path,
        cwd: &Path,
        session_id: Uuid,
    ) -> Option<PathBuf> {
        let wanted = session_id.to_string();
        self.conversations(config_dir, cwd)
            .into_iter()
            .find_map(|(id, path)| (id == wanted).then_some(path))
    }
}

impl AiCliProvider for PiProvider {
    fn id(&self) -> AiCli {
        AiCli::Pi
    }

    fn display_name(&self) -> &'static str {
        "Pi Coding Agent"
    }

    fn command(&self) -> &'static str {
        "pi"
    }

    fn name_in_terminal_title(&self, title: &str, cwd: &Path) -> Option<String> {
        // `π - <name> - <folder>`; the unnamed `π - <folder>` leaves no ` - ` to strip. A title of
        // any other shape — an extension's `setTitle`, a `piConfigName` build — names nothing.
        let folder = cwd.file_name()?.to_str()?;
        let name = title
            .strip_prefix("π - ")?
            .strip_suffix(folder)?
            .strip_suffix(" - ")?;
        (!name.is_empty()).then(|| name.to_string())
    }

    fn is_available(&self, path: &OsStr) -> bool {
        // A `PATH` resolution, like the other two: no spawn, no `--version` read, no minimum
        // version gate (FR-003, FR-003a). What is installed is what the user gets, and a failure
        // names the version rather than pre-empting it.
        resolves_on_path(self.command(), path)
    }

    fn launch_args(&self, session_id: Uuid, _mode: LaunchMode) -> Vec<String> {
        // **One vector for both modes**, and Pi is the first provider for which that is true.
        // `--session-id` is documented as "Use exact project session ID, creating it if missing":
        // Pi looks the id up among the conversations recorded for this cwd, opens it if found, and
        // otherwise creates one carrying that id. So "start" and "resume" are the same request,
        // and `mode` genuinely has nothing to say. It stays in the signature because the seam is
        // shared — `claude` and `copilot` both need it.
        //
        // Not passed, each deliberately:
        //
        // - `--name` / `-n`: Pi's conversation name is the user's, and is what the sidebar reads
        //   (FR-005a, FR-011). Writing an identity into it would put a UUID on every row this
        //   application started.
        // - `--no-session`: the conversation must persist in Pi's own store, so a bare `pi` can
        //   resume it outside this application (FR-005a).
        // - `--session-dir`: relocating the store is exactly what FR-005a forbids.
        // - `--continue`, `--resume`, `--session`: Pi rejects each in combination with
        //   `--session-id`, and each addresses a conversation by something other than its id.
        // - `-p` / `--print`: a non-interactive run, which is not what a session terminal is.
        //
        // See `specs/029-pi-cli-provider/contracts/pi-cli.md` §"Launch" and §"Not used".
        vec!["--session-id".to_string(), session_id.to_string()]
    }

    fn identity(&self) -> ConversationIdentity {
        ConversationIdentity::AppAssigned
    }

    fn launch_args_in(
        &self,
        _config_dir: Option<&Path>,
        session_id: Uuid,
        mode: LaunchMode,
    ) -> Vec<String> {
        self.launch_args(session_id, mode)
    }

    fn new_conversations(
        &self,
        _config_dir: &Path,
        _cwd: &Path,
        _since: std::time::SystemTime,
    ) -> Vec<ConversationRef> {
        Vec::new()
    }

    fn bind(
        &self,
        _config_dir: &Path,
        _session_id: Uuid,
        _conversation: &ConversationRef,
    ) -> io::Result<()> {
        Ok(())
    }

    fn config_dir(&self) -> Option<PathBuf> {
        // Home-relative on every platform, Windows included: Pi is a JavaScript bundle with no
        // per-platform resolver, and its default is `homedir()` joined with `.pi/agent` on all
        // three. No `%APPDATA%`/`%LOCALAPPDATA%` divergence to encode, so no `cfg` arm
        // (research R8, Principle VI).
        //
        // `PI_CODING_AGENT_SESSION_DIR` also exists and relocates the *session store* independently
        // of this directory. It is deliberately not consulted: honouring it would mean the
        // application and the user's own `pi` could disagree about where a conversation lives, and
        // the store this reads has to be the one `--session-id` writes (contract, §Known
        // limitations).
        env_or_home(Self::CONFIG_DIR_ENV, &[".pi", "agent"])
    }

    fn sandbox_auth_file(&self, _home: &Path) -> Option<PathBuf> {
        // Signs in inside the sandbox; nothing a read-only share could carry.
        None
    }

    fn launch_env(&self) -> Vec<(String, String)> {
        // Pi's documented startup does three things this application will not do on the user's
        // behalf: check for an update, ask `pi.dev` for the current version, and report
        // install/update telemetry. All three are off per launch (research R9, Principle IV) — the
        // same judgement that made `--no-remote` deliberate for `copilot`, expressed as environment
        // because that is the control surface Pi offers for it.
        //
        // Per-launch, not configuration: nothing in the user's `~/.pi` is touched (FR-007) and
        // their own `pi` is unaffected. Model traffic is untouched too — that is the user's own
        // configured provider, and the reason they started the session.
        vec![
            ("PI_OFFLINE".to_string(), "1".to_string()),
            ("PI_SKIP_VERSION_CHECK".to_string(), "1".to_string()),
            ("PI_TELEMETRY".to_string(), "0".to_string()),
        ]
    }

    fn recorded_session_ids(&self, config_dir: &Path, cwd: &Path) -> Vec<Uuid> {
        // One listing per location, no file opened (FR-015). A conversation Pi started on its own
        // carries a UUIDv7 and ours a v4; both parse and both are listed. An id a user chose by
        // hand that is not a UUID cannot become an application session id, so it is skipped
        // rather than guessed at. Parentage is never read: a fork is listed like any other file.
        self.conversations(config_dir, cwd)
            .into_iter()
            .filter_map(|(id, _path)| id.parse::<Uuid>().ok())
            .collect()
    }

    fn conversation_store_root(&self, config_dir: &Path) -> PathBuf {
        config_dir.join("sessions")
    }

    fn has_recorded_conversation(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> bool {
        // Pi writes the file, header line included, at session *creation* — so unlike `copilot`'s
        // lazily-created `events.jsonl` there is no "started but never used" window to account for.
        // Presence of the file is the whole answer (contract, §"Recorded-conversation detection").
        self.conversation_path(config_dir, cwd, session_id)
            .is_some()
    }

    fn read_title(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> Option<String> {
        // A bounded prefix, not the whole file (contract, §"Session label extraction"). Pi's own
        // picker streams every line of every conversation; doing that here would make opening a
        // busy project cost the total bytes of its history, which FR-011's bound exists to refuse.
        // The name is therefore best-effort by construction, and the first-message fallback exact.
        use std::io::Read;
        let path = self.conversation_path(config_dir, cwd, session_id)?;
        let mut prefix = Vec::new();
        std::fs::File::open(path)
            .ok()?
            .take(Self::TITLE_BUDGET_BYTES)
            .read_to_end(&mut prefix)
            .ok()?;
        Self::parse_title(&prefix)
    }

    fn read_label(&self, _config_dir: &Path, _cwd: &Path, _session_id: Uuid) -> Option<String> {
        // `read_title` already falls back to the first user message (029-pi-cli-provider FR-011),
        // so a second, lower-priority source could only repeat it (feature 032, C1.2).
        None
    }

    fn mark_archived(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> io::Result<()> {
        // An empty sentinel beside the conversation — never a deletion or a truncation. The store
        // is shared with the user's own `pi`, and closing a row here is not permission to remove
        // their history from it (FR-016).
        let path = self.archived_marker_path(config_dir, cwd, session_id);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, "")
    }

    fn is_archived(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> bool {
        self.archived_marker_path(config_dir, cwd, session_id)
            .exists()
    }

    fn last_activity(
        &self,
        config_dir: &Path,
        cwd: &Path,
        session_id: Uuid,
    ) -> Option<std::time::SystemTime> {
        let path = self.conversation_path(config_dir, cwd, session_id)?;
        std::fs::metadata(path).and_then(|m| m.modified()).ok()
    }

    fn role_prompt_args(&self, _prompt: &str) -> Option<Vec<String>> {
        None
    }

    fn tool_server_support(&self) -> ToolServerSupport {
        // Pi has no MCP client at all (research R4), so FR-002's condition does not hold.
        ToolServerSupport::Unsupported {
            reason: "Pi has no MCP support",
        }
    }

    fn input_readiness(&self) -> InputReadiness {
        InputReadiness::ExtensionEvent(PI_SESSION_START)
    }

    fn structured_args(&self) -> Option<&'static [&'static str]> {
        None
    }

    fn folder_trust(&self) -> FolderTrust {
        FolderTrust::NeverAsks
    }

    fn activity_source(&self, config_dir: &Path, _cwd: &Path, session_id: Uuid) -> ActivitySource {
        // Pi reports busy/idle only to code loaded into its own process, so the source names the
        // log that code writes and the daemon supplies the code at spawn. Beside `sessions/`, never
        // inside it, so neither our listing nor Pi's can mistake it for a conversation.
        //
        // Pure: whether the component is actually loaded (FR-012e) is the daemon's decision at
        // spawn, and this answers the same either way.
        ActivitySource::Extension {
            log: config_dir
                .join("micold-activity")
                .join(format!("{session_id}.jsonl")),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Codex and OpenCode (feature 488, M1 and M3)
// ---------------------------------------------------------------------------------------

/// `<base>/micold-bindings/<session>.archived` — the durable close marker both providers keep
/// outside their own store, which is never written (contracts/codex-cli.md, opencode-cli.md).
fn binding_archived_marker(base: &Path, session_id: Uuid) -> PathBuf {
    base.join("micold-bindings")
        .join(format!("{session_id}.archived"))
}

fn write_archived_marker(base: &Path, session_id: Uuid) -> io::Result<()> {
    let path = binding_archived_marker(base, session_id);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, "")
}

/// Codex's sign-in file: `$CODEX_HOME/auth.json` when that directory is under `home`, else
/// `~/.codex/auth.json`. A `$CODEX_HOME` outside the home is not shared (feature 488, research R5).
pub fn codex_sign_in(home: &Path, codex_home: Option<&Path>) -> PathBuf {
    match codex_home {
        Some(dir) if dir.starts_with(home) => dir.join("auth.json"),
        _ => home.join(".codex").join("auth.json"),
    }
}

/// A non-empty environment variable as a path.
fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// `env` as a path when set and non-empty, else `rel` under the home directory.
fn env_or_home(env: &str, rel: &[&str]) -> Option<PathBuf> {
    env_dir(env).or_else(|| {
        directories::UserDirs::new().map(|d| {
            rel.iter()
                .fold(d.home_dir().to_path_buf(), |p, s| p.join(s))
        })
    })
}

/// `<base>/micold-bindings/<session>` — the file holding the CLI's conversation id for a session
/// (research R1). App-owned, written once at bind, never inside the CLI's own store.
fn binding_path(base: &Path, session_id: Uuid) -> PathBuf {
    base.join("micold-bindings").join(session_id.to_string())
}

/// A conversation id that is safe to hand to a CLI as an argument and to keep in a file name.
fn valid_conversation_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The conversation id bound to `session_id`, if any. Best-effort: unreadable or odd ⇒ `None`.
fn bound_conversation(base: &Path, session_id: Uuid) -> Option<String> {
    let text = std::fs::read_to_string(binding_path(base, session_id)).ok()?;
    let id = text.trim();
    valid_conversation_id(id).then(|| id.to_string())
}

/// The binding files under `base`: `(session, conversation id)` for each session bound to one.
/// Archive markers (`<session>.archived`) are not bindings.
fn bindings(base: &Path) -> impl Iterator<Item = (Uuid, String)> {
    std::fs::read_dir(base.join("micold-bindings"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let session = Uuid::parse_str(entry.file_name().to_str()?).ok()?;
            let text = std::fs::read_to_string(entry.path()).ok()?;
            Some((session, text.trim().to_string()))
        })
}

/// Every conversation id some session is bound to under `base`.
fn bound_ids(base: &Path) -> std::collections::HashSet<String> {
    bindings(base)
        .map(|(_, conversation)| conversation)
        .collect()
}

/// The session bound to conversation `conversation` under `base`: the reverse of
/// [`bound_conversation`], how a provider's native parent id becomes a session id (feature 551).
fn session_bound_to(base: &Path, conversation: &str) -> Option<Uuid> {
    bindings(base).find_map(|(session, bound)| (bound == conversation).then_some(session))
}

/// Write the binding once. Binding the same id again is a no-op; a different id, or an id another
/// session already holds, is refused (a conversation belongs to one session).
fn write_binding(base: &Path, session_id: Uuid, conversation: &ConversationRef) -> io::Result<()> {
    use std::io::Write;
    if !valid_conversation_id(&conversation.id) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a usable conversation id",
        ));
    }
    if let Some(existing) = bound_conversation(base, session_id) {
        return if existing == conversation.id {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "session is already bound to another conversation",
            ))
        };
    }
    if bound_ids(base).contains(&conversation.id) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "conversation is bound to another session",
        ));
    }
    let path = binding_path(base, session_id);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    let written = file.write_all(conversation.id.as_bytes());
    if written.is_err() {
        // An empty or partial file would block every later bind.
        let _ = std::fs::remove_file(&path);
    }
    written
}

/// OpenAI's Codex CLI (`codex`).
///
/// Starts it in the worktree, resumes a bound conversation, names it, and reads its rollout
/// store (feature 488, M1 and M3).
#[derive(Debug, Clone, Copy, Default)]
pub struct CodexProvider;

impl CodexProvider {
    /// How much of a rollout is read for its first line and its first turn (research R3).
    const PREFIX_BYTES: u64 = 64 * 1024;
    /// A rollout older than the spawn by more than this is not this session's.
    const CLOCK_ALLOWANCE: std::time::Duration = std::time::Duration::from_secs(2);
    /// Day directories walked for candidates: today's, yesterday's and the one before.
    const RECENT_DAYS: usize = 3;
    /// Keeps a TUI's threads in its own process, not in the server every `codex` shares.
    const NO_DAEMON: &'static str = "--no-daemon";
    /// How long `codex --help` may take before the start goes on without the flag.
    const HELP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

    fn sub_dirs_newest_first(dir: &Path) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut dirs: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| entry.path())
            .collect();
        // `YYYY`, `MM` and `DD` are zero-padded, so name order is time order.
        dirs.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
        dirs
    }

    /// Every `sessions/YYYY/MM/DD` directory, newest first.
    fn day_dirs(config_dir: &Path) -> impl Iterator<Item = PathBuf> {
        Self::sub_dirs_newest_first(&config_dir.join("sessions"))
            .into_iter()
            .flat_map(|year| Self::sub_dirs_newest_first(&year))
            .flat_map(|month| Self::sub_dirs_newest_first(&month))
    }

    /// The conversation id in `rollout-<timestamp>-<id>.jsonl`: the trailing UUID of the name.
    fn rollout_id(path: &Path) -> Option<String> {
        let stem = path.file_name()?.to_str()?.strip_suffix(".jsonl")?;
        let stem = stem.strip_prefix("rollout-")?;
        let id = stem.get(stem.len().checked_sub(36)?..)?;
        Uuid::parse_str(id).ok().map(|id| id.to_string())
    }

    fn rollouts_in(day: &Path) -> Vec<(String, PathBuf)> {
        let Ok(entries) = std::fs::read_dir(day) else {
            return Vec::new();
        };
        entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let path = entry.path();
                Self::rollout_id(&path).map(|id| (id, path))
            })
            .collect()
    }

    /// Whether a rollout's thread was spawned by another one (a sub-agent, a review): it is not
    /// the conversation the user has.
    fn is_subagent(prefix: &[u8]) -> bool {
        if Self::rollout_parent(prefix).is_some() {
            return true;
        }
        let first = prefix
            .split(|byte| *byte == b'\n')
            .next()
            .unwrap_or_default();
        serde_json::from_slice::<serde_json::Value>(first)
            .is_ok_and(|record| record.pointer("/payload/source/subagent").is_some())
    }

    /// Whether the `codex` this environment runs has a shared background server to stay out of.
    /// A release without one keeps its threads in its own process and rejects the flag.
    fn has_daemon(env: &[(String, String)]) -> bool {
        let path = env
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("PATH"))
            .map_or_else(process_path, |(_, value)| value.into());
        let Some(program) = resolve_on_path("codex", &path) else {
            return false;
        };
        let mut cmd = std::process::Command::new(program);
        crate::platform::process::no_window(&mut cmd)
            .arg("--help")
            .env("PATH", path)
            .stdin(std::process::Stdio::null());
        matches!(
            crate::platform::process::run_bounded(cmd, Self::HELP_TIMEOUT),
            crate::platform::process::RunOutcome::Exited { code: 0, stdout, .. }
                if String::from_utf8_lossy(&stdout).contains(Self::NO_DAEMON)
        )
    }

    /// The rollout of conversation `id`, newest day first.
    fn rollout_path(config_dir: &Path, id: &str) -> Option<PathBuf> {
        Self::day_dirs(config_dir).find_map(|day| {
            Self::rollouts_in(&day)
                .into_iter()
                .find_map(|(found, path)| (found == id).then_some(path))
        })
    }

    /// The bound conversation's id and rollout, or `None` when unbound or the rollout is gone.
    fn bound_rollout(config_dir: &Path, session_id: Uuid) -> Option<(String, PathBuf)> {
        let id = bound_conversation(config_dir, session_id)?;
        let path = Self::rollout_path(config_dir, &id)?;
        Some((id, path))
    }

    /// The working directory in a rollout's first line (a `session_meta` record).
    fn rollout_cwd(prefix: &[u8]) -> Option<PathBuf> {
        let line = prefix.split(|byte| *byte == b'\n').next()?;
        // A first line the prefix cut short is not read.
        prefix.contains(&b'\n').then_some(())?;
        let record: serde_json::Value = serde_json::from_slice(line).ok()?;
        if record.get("type")?.as_str()? != "session_meta" {
            return None;
        }
        record
            .get("payload")?
            .get("cwd")?
            .as_str()
            .map(PathBuf::from)
    }

    fn read_bounded(path: &Path) -> Option<Vec<u8>> {
        crate::sessions::first_turn::read_prefix_bounded(path, Self::PREFIX_BYTES)
    }

    /// The conversation a rollout's first line says spawned it: the sub-agent thread spawn's
    /// `parent_thread_id`, else the payload's own `parent_thread_id` (`codex-rs/protocol`).
    fn rollout_parent(prefix: &[u8]) -> Option<String> {
        prefix.contains(&b'\n').then_some(())?;
        let line = prefix.split(|byte| *byte == b'\n').next()?;
        let record: serde_json::Value = serde_json::from_slice(line).ok()?;
        if record.get("type")?.as_str()? != "session_meta" {
            return None;
        }
        let payload = record.get("payload")?;
        payload
            .pointer("/source/subagent/thread_spawn/parent_thread_id")
            .or_else(|| payload.get("parent_thread_id"))?
            .as_str()
            .filter(|id| valid_conversation_id(id))
            .map(str::to_string)
    }
}

impl AiCliProvider for CodexProvider {
    fn id(&self) -> AiCli {
        AiCli::Codex
    }

    fn display_name(&self) -> &'static str {
        "Codex"
    }

    fn command(&self) -> &'static str {
        "codex"
    }

    fn is_available(&self, path: &OsStr) -> bool {
        resolves_on_path(self.command(), path)
    }

    fn launch_args(&self, _session_id: Uuid, _mode: LaunchMode) -> Vec<String> {
        // Codex mints its own conversation ids (research V5), so without a store to look in a
        // start carries none: a fresh conversation, never `--last`, which could be another
        // session's (FR-006). [`Self::launch_args_in`] resumes a bound one.
        Vec::new()
    }

    fn identity(&self) -> ConversationIdentity {
        ConversationIdentity::Minted
    }

    fn launch_args_in(
        &self,
        config_dir: Option<&Path>,
        session_id: Uuid,
        mode: LaunchMode,
    ) -> Vec<String> {
        if mode == LaunchMode::Fresh {
            return self.launch_args(session_id, mode);
        }
        match config_dir.and_then(|base| Self::bound_rollout(base, session_id)) {
            Some((id, _)) => vec!["resume".to_string(), id],
            None => self.launch_args(session_id, mode),
        }
    }

    fn new_conversations(
        &self,
        config_dir: &Path,
        cwd: &Path,
        since: std::time::SystemTime,
    ) -> Vec<ConversationRef> {
        let earliest = since
            .checked_sub(Self::CLOCK_ALLOWANCE)
            .unwrap_or(std::time::UNIX_EPOCH);
        let taken = bound_ids(config_dir);
        let mut found: Vec<ConversationRef> = Self::day_dirs(config_dir)
            .take(Self::RECENT_DAYS)
            .flat_map(|day| Self::rollouts_in(&day))
            .filter(|(id, _)| !taken.contains(id))
            .filter_map(|(id, path)| {
                let written = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
                if written < earliest {
                    return None;
                }
                let recorded = Self::rollout_cwd(&Self::read_bounded(&path)?)?;
                (recorded == cwd).then_some(ConversationRef {
                    id,
                    cwd: recorded,
                    created: written,
                })
            })
            .collect();
        found.sort_by_key(|conversation| conversation.created);
        found
    }

    fn prepare_ownership(
        &self,
        _config_dir: &Path,
        _session_id: Uuid,
        env: &mut Vec<(String, String)>,
        args: &mut Vec<String>,
    ) {
        // The user's own choice of server stands; ownership is then not provable and the
        // session stays unbound.
        let chosen = args
            .iter()
            .any(|arg| arg == Self::NO_DAEMON || arg.starts_with("--remote"));
        if !chosen && Self::has_daemon(env) {
            args.push(Self::NO_DAEMON.to_string());
        }
    }

    fn own_conversation(
        &self,
        config_dir: &Path,
        cwd: &Path,
        _session_id: Uuid,
        since: std::time::SystemTime,
        holds: &dyn Fn(&Path) -> bool,
    ) -> Option<ConversationRef> {
        // The process that owns a thread keeps its rollout open for as long as it runs.
        self.new_conversations(config_dir, cwd, since)
            .into_iter()
            .find(|conversation| {
                Self::rollout_path(config_dir, &conversation.id).is_some_and(|path| {
                    holds(&path)
                        && Self::read_bounded(&path)
                            .is_some_and(|prefix| !Self::is_subagent(&prefix))
                })
            })
    }

    fn bind(
        &self,
        config_dir: &Path,
        session_id: Uuid,
        conversation: &ConversationRef,
    ) -> io::Result<()> {
        // A binding whose conversation is gone from Codex's store points at nothing: replace it
        // rather than leave the session unable to bind again.
        if bound_conversation(config_dir, session_id).is_some()
            && Self::bound_rollout(config_dir, session_id).is_none()
        {
            let _ = std::fs::remove_file(binding_path(config_dir, session_id));
        }
        write_binding(config_dir, session_id, conversation)
    }

    fn config_dir(&self) -> Option<PathBuf> {
        env_dir("CODEX_HOME")
            .or_else(|| directories::UserDirs::new().map(|d| d.home_dir().join(".codex")))
    }

    fn sandbox_auth_file(&self, home: &Path) -> Option<PathBuf> {
        Some(codex_sign_in(home, env_dir("CODEX_HOME").as_deref()))
    }

    fn launch_env(&self) -> Vec<(String, String)> {
        // The T001 probe found no environment switch for the update check or telemetry.
        Vec::new()
    }

    fn recorded_session_ids(&self, _config_dir: &Path, _cwd: &Path) -> Vec<Uuid> {
        Vec::new()
    }

    fn has_recorded_conversation(&self, config_dir: &Path, _cwd: &Path, session_id: Uuid) -> bool {
        Self::bound_rollout(config_dir, session_id).is_some()
    }

    fn read_title(&self, config_dir: &Path, _cwd: &Path, session_id: Uuid) -> Option<String> {
        // The first typed turn, from a bounded prefix. Codex records no name of its own, so the
        // turn is the name (the label seam stays empty, as for Pi).
        let (_, path) = Self::bound_rollout(config_dir, session_id)?;
        crate::sessions::first_turn::codex_first_turn(&Self::read_bounded(&path)?)
    }

    fn reported_origin(&self, config_dir: &Path, _cwd: &Path, session_id: Uuid) -> Option<Uuid> {
        // The spawning thread's conversation, mapped to the session bound to it: a parent no
        // session is bound to yet is not guessed at.
        let (_, path) = Self::bound_rollout(config_dir, session_id)?;
        let parent = Self::rollout_parent(&Self::read_bounded(&path)?)?;
        session_bound_to(config_dir, &parent).filter(|parent| *parent != session_id)
    }

    fn read_label(&self, _config_dir: &Path, _cwd: &Path, _session_id: Uuid) -> Option<String> {
        None
    }

    fn name_in_terminal_title(&self, _title: &str, _cwd: &Path) -> Option<String> {
        None
    }

    fn mark_archived(&self, config_dir: &Path, _cwd: &Path, session_id: Uuid) -> io::Result<()> {
        write_archived_marker(config_dir, session_id)
    }

    fn is_archived(&self, config_dir: &Path, _cwd: &Path, session_id: Uuid) -> bool {
        binding_archived_marker(config_dir, session_id).exists()
    }

    fn activity_source(&self, _config_dir: &Path, _cwd: &Path, _id: Uuid) -> ActivitySource {
        ActivitySource::None
    }

    fn role_prompt_args(&self, _prompt: &str) -> Option<Vec<String>> {
        None
    }

    fn tool_server_support(&self) -> ToolServerSupport {
        ToolServerSupport::Unsupported {
            reason: "no per-launch tool-server binding was verified for Codex",
        }
    }

    fn input_readiness(&self) -> InputReadiness {
        InputReadiness::OutputSettled
    }

    fn structured_args(&self) -> Option<&'static [&'static str]> {
        None
    }

    fn folder_trust(&self) -> FolderTrust {
        FolderTrust::CodexProjects
    }
}

/// The `opencode` CLI.
///
/// Its store is a database, so it is read through the CLI itself (`session list`, `export`) with a
/// bounded call (research R2), never opened, and never written: bindings and archive markers live
/// beside it under `micold-bindings/`.
#[derive(Debug, Clone, Copy, Default)]
pub struct OpenCodeProvider;

impl OpenCodeProvider {
    /// A read that takes longer than this is abandoned and yields nothing.
    const READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);
    /// Output beyond this is not parsed.
    const OUTPUT_CAP: usize = 256 * 1024;
    /// A conversation created longer before the spawn than this is not this session's.
    const CLOCK_ALLOWANCE: std::time::Duration = std::time::Duration::from_secs(2);
    /// Sessions asked of `session list`: the newest are the ones that can have just appeared.
    const LIST_LIMIT: &'static str = "50";
    /// The plugin that records which conversation this session's CLI process created.
    const PLUGIN: &'static str = include_str!("opencode_bind.js");
    /// The variable naming the file the plugin writes.
    const CLAIM_VAR: &'static str = "MICOLD_BIND_FILE";
    /// OpenCode's variable for configuration merged over its files.
    const CONFIG_VAR: &'static str = "OPENCODE_CONFIG_CONTENT";

    /// The file the plugin of `session_id`'s process writes its conversation id to.
    fn claim_path(config_dir: &Path, session_id: Uuid) -> PathBuf {
        config_dir
            .join("micold-bindings")
            .join(format!("{session_id}.created"))
    }

    /// `path` as a `file:` URL.
    fn file_url(path: &Path) -> String {
        let path = path
            .display()
            .to_string()
            .replace('%', "%25")
            .replace(' ', "%20")
            .replace('#', "%23")
            .replace('?', "%3F");
        format!("file://{path}")
    }

    /// `existing` configuration with `plugin` added to its plugins, or `None` when it is not a
    /// JSON object this can extend.
    fn with_plugin(existing: Option<&str>, plugin: &str) -> Option<String> {
        let mut config: serde_json::Value = match existing.filter(|text| !text.trim().is_empty()) {
            Some(text) => serde_json::from_str(text).ok()?,
            None => serde_json::json!({}),
        };
        config
            .as_object_mut()?
            .entry("plugin")
            .or_insert_with(|| serde_json::json!([]))
            .as_array_mut()?
            .push(plugin.into());
        Some(config.to_string())
    }

    /// Run `opencode <args>` in `cwd`, bounded, and return its stdout as JSON, or `None` for
    /// anything else: no CLI on the `PATH`, a spawn failure, a timeout, a non-zero exit, oversized
    /// or bad output. `session list` is scoped to the project of the directory it runs in, so the
    /// session's own folder is where it must run. The 2 s timeout is what bounds memory too.
    fn run_json(cwd: &Path, args: &[&str]) -> Option<serde_json::Value> {
        let program = resolve_on_path("opencode", &process_path())?;
        let mut cmd = std::process::Command::new(program);
        crate::platform::process::no_window(&mut cmd)
            .current_dir(cwd)
            .args(args)
            .env("OPENCODE_DISABLE_AUTOUPDATE", "1")
            .stdin(std::process::Stdio::null());
        match crate::platform::process::run_bounded(cmd, Self::READ_TIMEOUT) {
            crate::platform::process::RunOutcome::Exited {
                code: 0, stdout, ..
            } if stdout.len() <= Self::OUTPUT_CAP => serde_json::from_slice(&stdout).ok(),
            _ => None,
        }
    }

    /// A time field in milliseconds since the epoch.
    fn millis(value: &serde_json::Value) -> Option<std::time::SystemTime> {
        let ms = value
            .as_u64()
            .or_else(|| value.as_f64().map(|f| f as u64))?;
        Some(std::time::UNIX_EPOCH + std::time::Duration::from_millis(ms))
    }

    /// One `session list` entry as a candidate. The creation time is `created` or `time.created`.
    fn listed(entry: &serde_json::Value) -> Option<ConversationRef> {
        let id = entry.get("id")?.as_str()?;
        let created = entry
            .get("created")
            .or_else(|| entry.get("time")?.get("created"))
            .and_then(Self::millis)?;
        let cwd = PathBuf::from(entry.get("directory")?.as_str()?);
        valid_conversation_id(id).then(|| ConversationRef {
            id: id.to_string(),
            cwd,
            created,
        })
    }

    /// The first typed turn in an `export`: the first non-synthetic text part of the first user
    /// message that has one.
    fn first_turn(export: &serde_json::Value) -> Option<String> {
        export
            .get("messages")?
            .as_array()?
            .iter()
            .find_map(|message| {
                if message.get("info")?.get("role")?.as_str()? != "user" {
                    return None;
                }
                message
                    .get("parts")?
                    .as_array()?
                    .iter()
                    .filter(|part| part.get("type").and_then(|t| t.as_str()) == Some("text"))
                    .filter(|part| part.get("synthetic").and_then(|s| s.as_bool()) != Some(true))
                    .filter_map(|part| part.get("text")?.as_str())
                    .find_map(crate::sessions::first_turn::shape_label)
            })
    }
}

impl AiCliProvider for OpenCodeProvider {
    fn id(&self) -> AiCli {
        AiCli::OpenCode
    }

    fn display_name(&self) -> &'static str {
        "OpenCode"
    }

    fn command(&self) -> &'static str {
        "opencode"
    }

    fn is_available(&self, path: &OsStr) -> bool {
        resolves_on_path(self.command(), path)
    }

    fn launch_args(&self, _session_id: Uuid, _mode: LaunchMode) -> Vec<String> {
        // OpenCode mints its own `ses_…` ids (research V5); see `CodexProvider::launch_args`.
        Vec::new()
    }

    fn identity(&self) -> ConversationIdentity {
        ConversationIdentity::Minted
    }

    fn launch_args_in(
        &self,
        config_dir: Option<&Path>,
        session_id: Uuid,
        mode: LaunchMode,
    ) -> Vec<String> {
        // Resume only a conversation bound to this session; never `--continue`, which resumes
        // whichever is newest and may be another session's (FR-006).
        if mode == LaunchMode::Resume {
            if let Some(id) = config_dir.and_then(|base| bound_conversation(base, session_id)) {
                return vec!["--session".to_string(), id];
            }
        }
        self.launch_args(session_id, mode)
    }

    fn new_conversations(
        &self,
        config_dir: &Path,
        cwd: &Path,
        since: std::time::SystemTime,
    ) -> Vec<ConversationRef> {
        let earliest = since
            .checked_sub(Self::CLOCK_ALLOWANCE)
            .unwrap_or(std::time::UNIX_EPOCH);
        let Some(serde_json::Value::Array(listed)) = Self::run_json(
            cwd,
            &[
                "session",
                "list",
                "--format",
                "json",
                "-n",
                Self::LIST_LIMIT,
            ],
        ) else {
            return Vec::new();
        };
        let taken = bound_ids(config_dir);
        let mut found: Vec<ConversationRef> = listed
            .iter()
            .filter_map(Self::listed)
            .filter(|conversation| conversation.cwd == cwd)
            .filter(|conversation| conversation.created >= earliest)
            .filter(|conversation| !taken.contains(&conversation.id))
            .collect();
        found.sort_by_key(|conversation| conversation.created);
        found
    }

    fn prepare_ownership(
        &self,
        config_dir: &Path,
        session_id: Uuid,
        env: &mut Vec<(String, String)>,
        _args: &mut Vec<String>,
    ) {
        let claim = Self::claim_path(config_dir, session_id);
        let dir = config_dir.join("micold-bindings");
        let plugin = dir.join("micold-bind.js");
        // An earlier run's claim would keep this one from being written.
        let _ = std::fs::remove_file(&claim);
        // Without the plugin there is no proof, and the session stays unbound.
        if std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(&plugin, Self::PLUGIN))
            .is_err()
        {
            return;
        }
        let existing = env
            .iter()
            .find(|(name, _)| name == Self::CONFIG_VAR)
            .map(|(_, value)| value.clone())
            .or_else(|| std::env::var(Self::CONFIG_VAR).ok());
        // A value this cannot extend is the user's, and stays as it is.
        let Some(config) = Self::with_plugin(existing.as_deref(), &Self::file_url(&plugin)) else {
            return;
        };
        env.retain(|(name, _)| name != Self::CONFIG_VAR && name != Self::CLAIM_VAR);
        env.push((Self::CONFIG_VAR.to_string(), config));
        env.push((Self::CLAIM_VAR.to_string(), claim.display().to_string()));
    }

    fn own_conversation(
        &self,
        config_dir: &Path,
        cwd: &Path,
        session_id: Uuid,
        since: std::time::SystemTime,
        _holds: &dyn Fn(&Path) -> bool,
    ) -> Option<ConversationRef> {
        // Every `opencode` shares one database, so the proof is what the plugin recorded.
        let claim = std::fs::read_to_string(Self::claim_path(config_dir, session_id)).ok()?;
        self.new_conversations(config_dir, cwd, since)
            .into_iter()
            .find(|conversation| conversation.id == claim.trim())
    }

    fn bind(
        &self,
        config_dir: &Path,
        session_id: Uuid,
        conversation: &ConversationRef,
    ) -> io::Result<()> {
        write_binding(config_dir, session_id, conversation)?;
        let _ = std::fs::remove_file(Self::claim_path(config_dir, session_id));
        Ok(())
    }

    fn config_dir(&self) -> Option<PathBuf> {
        // The data directory `opencode debug paths` reports: `$XDG_DATA_HOME/opencode`, else
        // `~/.local/share/opencode` (contracts/opencode-cli.md).
        env_dir("XDG_DATA_HOME")
            .or_else(|| {
                directories::UserDirs::new().map(|d| d.home_dir().join(".local").join("share"))
            })
            .map(|dir| dir.join("opencode"))
    }

    fn sandbox_auth_file(&self, home: &Path) -> Option<PathBuf> {
        Some(
            home.join(".local")
                .join("share")
                .join("opencode")
                .join("auth.json"),
        )
    }

    fn launch_env(&self) -> Vec<(String, String)> {
        // The one switch the T001 probe found: no self-update in a managed session.
        vec![("OPENCODE_DISABLE_AUTOUPDATE".to_string(), "1".to_string())]
    }

    fn recorded_session_ids(&self, _config_dir: &Path, _cwd: &Path) -> Vec<Uuid> {
        Vec::new()
    }

    fn has_recorded_conversation(&self, config_dir: &Path, _cwd: &Path, session_id: Uuid) -> bool {
        // The binding is the record: asking the CLI would spawn it on every sweep.
        bound_conversation(config_dir, session_id).is_some()
    }

    fn read_title(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> Option<String> {
        // OpenCode's own title is generated and may be a placeholder, so the name is the first
        // typed turn, as for Codex. An unbound session has nothing to ask about.
        let id = bound_conversation(config_dir, session_id)?;
        Self::first_turn(&Self::run_json(cwd, &["export", &id])?)
    }

    fn reported_origin(&self, config_dir: &Path, cwd: &Path, session_id: Uuid) -> Option<Uuid> {
        // `export` carries the session's `info.parentID` (the `session.parent_id` column).
        let id = bound_conversation(config_dir, session_id)?;
        let export = Self::run_json(cwd, &["export", &id])?;
        let parent = export.pointer("/info/parentID")?.as_str()?;
        valid_conversation_id(parent).then_some(())?;
        session_bound_to(config_dir, parent).filter(|parent| *parent != session_id)
    }

    fn read_label(&self, _config_dir: &Path, _cwd: &Path, _session_id: Uuid) -> Option<String> {
        None
    }

    fn name_in_terminal_title(&self, _title: &str, _cwd: &Path) -> Option<String> {
        None
    }

    fn mark_archived(&self, config_dir: &Path, _cwd: &Path, session_id: Uuid) -> io::Result<()> {
        write_archived_marker(config_dir, session_id)
    }

    fn is_archived(&self, config_dir: &Path, _cwd: &Path, session_id: Uuid) -> bool {
        binding_archived_marker(config_dir, session_id).exists()
    }

    fn activity_source(&self, _config_dir: &Path, _cwd: &Path, _id: Uuid) -> ActivitySource {
        ActivitySource::None
    }

    fn role_prompt_args(&self, _prompt: &str) -> Option<Vec<String>> {
        None
    }

    fn tool_server_support(&self) -> ToolServerSupport {
        ToolServerSupport::Unsupported {
            reason: "no per-launch tool-server binding was verified for OpenCode",
        }
    }

    fn input_readiness(&self) -> InputReadiness {
        InputReadiness::OutputSettled
    }

    fn structured_args(&self) -> Option<&'static [&'static str]> {
        None
    }

    fn folder_trust(&self) -> FolderTrust {
        FolderTrust::NeverAsks
    }
}

/// Google's Antigravity CLI, `agy` (#2740). Structured only: it speaks ACP over stdio (`agy acp`)
/// and has no terminal session, so every terminal-side method is an explicit stub. Its
/// conversations live in agy's own store, which Micold never reads: the structured session keeps
/// the ACP `sessionId` itself.
#[derive(Debug, Clone, Copy, Default)]
pub struct AntigravityProvider;

impl AntigravityProvider {
    /// agy's home inside a pod (`GEMINI_HOME`): a fixed path, because [`AiCliProvider::structured_env`]
    /// is static. The login file is copied into it at daemon start (#2740 FR-008).
    pub const HOME: &'static str = "/var/lib/micold/agy";
}

impl AiCliProvider for AntigravityProvider {
    fn id(&self) -> AiCli {
        AiCli::Antigravity
    }

    fn display_name(&self) -> &'static str {
        "Antigravity"
    }

    fn command(&self) -> &'static str {
        "agy"
    }

    fn is_available(&self, path: &OsStr) -> bool {
        resolves_on_path(self.command(), path)
    }

    fn launch_args(&self, _session_id: Uuid, _mode: LaunchMode) -> Vec<String> {
        Vec::new()
    }

    fn identity(&self) -> ConversationIdentity {
        ConversationIdentity::Minted
    }

    fn launch_args_in(
        &self,
        _config_dir: Option<&Path>,
        session_id: Uuid,
        mode: LaunchMode,
    ) -> Vec<String> {
        self.launch_args(session_id, mode)
    }

    fn new_conversations(
        &self,
        _config_dir: &Path,
        _cwd: &Path,
        _since: std::time::SystemTime,
    ) -> Vec<ConversationRef> {
        Vec::new()
    }

    fn bind(
        &self,
        _config_dir: &Path,
        _session_id: Uuid,
        _conversation: &ConversationRef,
    ) -> io::Result<()> {
        Ok(())
    }

    fn config_dir(&self) -> Option<PathBuf> {
        None
    }

    fn sandbox_auth_file(&self, _home: &Path) -> Option<PathBuf> {
        None
    }

    fn launch_env(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    fn recorded_session_ids(&self, _config_dir: &Path, _cwd: &Path) -> Vec<Uuid> {
        Vec::new()
    }

    fn has_recorded_conversation(&self, _config_dir: &Path, _cwd: &Path, _id: Uuid) -> bool {
        false
    }

    fn read_title(&self, _config_dir: &Path, _cwd: &Path, _session_id: Uuid) -> Option<String> {
        None
    }

    fn read_label(&self, _config_dir: &Path, _cwd: &Path, _session_id: Uuid) -> Option<String> {
        None
    }

    fn name_in_terminal_title(&self, _title: &str, _cwd: &Path) -> Option<String> {
        None
    }

    fn mark_archived(&self, _config_dir: &Path, _cwd: &Path, _session_id: Uuid) -> io::Result<()> {
        Ok(())
    }

    fn is_archived(&self, _config_dir: &Path, _cwd: &Path, _session_id: Uuid) -> bool {
        false
    }

    fn activity_source(&self, _config_dir: &Path, _cwd: &Path, _id: Uuid) -> ActivitySource {
        ActivitySource::None
    }

    fn role_prompt_args(&self, _prompt: &str) -> Option<Vec<String>> {
        None
    }

    fn tool_server_support(&self) -> ToolServerSupport {
        ToolServerSupport::Unsupported {
            reason: "Antigravity's MCP wiring (ACP `mcpServers`) is not built yet",
        }
    }

    fn input_readiness(&self) -> InputReadiness {
        InputReadiness::OutputSettled
    }

    fn structured_args(&self) -> Option<&'static [&'static str]> {
        Some(&["acp"])
    }

    fn structured_env(&self) -> &'static [(&'static str, &'static str)] {
        &[("GEMINI_HOME", Self::HOME)]
    }

    fn folder_trust(&self) -> FolderTrust {
        FolderTrust::NeverAsks
    }
}

// ---------------------------------------------------------------------------------------
// In-memory fake for unit tests. Public (not `#[cfg(test)]`) so integration tests in
// `tests/` can share it, matching `FakeGit` (FR-019, feature 021 T048). Pure — no process,
// no conversation record on disk.
// ---------------------------------------------------------------------------------------

use std::cell::RefCell;
use std::collections::BTreeMap;

/// An in-memory [`AiCliProvider`] for tests: canned paths and titles, and a record of the
/// launches it was asked for.
///
/// The point of faking this one is not the path arithmetic — the real providers' own tests cover
/// that — but everything *above* the seam: that session wiring asks the provider rather than
/// hardcoding one CLI, and asks it with the right id and mode. So the fake answers with a
/// distinctive command name and logs every `launch_args` call.
///
/// Since feature 026 the trait has **no defaults**, so this type implements every method on it.
/// That is deliberate and not merely mechanical: the four it used to inherit
/// (`has_recorded_conversation`, `read_title`, `mark_archived`, `is_archived`) all reached the real
/// filesystem, which is the one thing a fake exists to avoid — a fake that inherited them would
/// answer plausibly while quietly making a syscall.
///
/// `RefCell`, unlike the store fakes: no consumer boxes a provider across threads.
#[derive(Debug, Default)]
pub struct FakeAiCliProvider {
    inner: RefCell<FakeProviderState>,
}

#[derive(Debug, Default)]
struct FakeProviderState {
    /// Which provider this fake claims to be.
    id: AiCli,
    /// The configured base directory, or `None` for "cannot be determined".
    config_dir: Option<PathBuf>,
    /// Whether `is_available` answers true.
    available: bool,
    /// Titles keyed by conversation contents, consulted by `read_title`.
    titles: BTreeMap<String, String>,
    /// First-turn labels keyed by conversation contents, consulted by `read_label` (feature 032).
    labels: BTreeMap<String, String>,
    /// Conversation contents by `(cwd, id)` — what the fake has "on disk".
    conversations: BTreeMap<(PathBuf, Uuid), String>,
    /// Sessions marked archived, by `(cwd, id)`.
    archived: RefCell<Vec<(PathBuf, Uuid)>>,
    /// Every `(session_id, mode)` passed to `launch_args`, in call order.
    launches: Vec<(Uuid, LaunchMode)>,
}

impl FakeAiCliProvider {
    /// A provider with no config directory and no recorded conversations, claiming to be
    /// [`AiCli::ClaudeCode`] and to be installed.
    pub fn new() -> Self {
        let fake = Self::default();
        fake.inner.borrow_mut().available = true;
        fake
    }

    /// Which provider this fake answers [`AiCliProvider::id`] with — the field the mixed-provider
    /// tests key on.
    pub fn with_id(self, id: AiCli) -> Self {
        self.inner.borrow_mut().id = id;
        self
    }

    /// The directory `config_dir` reports. `None` is the "uncertain" answer, which several
    /// consumers treat specially and only a mixed test can catch them getting wrong.
    pub fn with_config_dir(self, dir: impl Into<PathBuf>) -> Self {
        self.inner.borrow_mut().config_dir = Some(dir.into());
        self
    }

    /// Make `config_dir()` answer `None` — "cannot be determined".
    pub fn with_no_config_dir(self) -> Self {
        self.inner.borrow_mut().config_dir = None;
        self
    }

    /// What `is_available(_)` answers, whatever `PATH` it is given.
    pub fn with_availability(self, available: bool) -> Self {
        self.inner.borrow_mut().available = available;
        self
    }

    /// Make `read_title` answer `title` for exactly these conversation contents.
    pub fn with_title(self, conversation: &str, title: &str) -> Self {
        self.inner
            .borrow_mut()
            .titles
            .insert(conversation.to_string(), title.to_string());
        self
    }

    /// Make `read_label` answer `label` for exactly these conversation contents — the first-turn
    /// counterpart of [`Self::with_title`] (feature 032, C1.3). A label is never offered as a title.
    pub fn with_label(self, conversation: &str, label: &str) -> Self {
        self.inner
            .borrow_mut()
            .labels
            .insert(conversation.to_string(), label.to_string());
        self
    }

    /// Record a conversation for `(cwd, id)` — what [`AiCliProvider::has_recorded_conversation`],
    /// `read_title` and `recorded_session_ids` would find.
    pub fn with_conversation(self, cwd: impl Into<PathBuf>, id: Uuid, contents: &str) -> Self {
        self.inner
            .borrow_mut()
            .conversations
            .insert((cwd.into(), id), contents.to_string());
        self
    }

    /// Every `(session_id, mode)` passed to `launch_args`, in call order.
    pub fn launches(&self) -> Vec<(Uuid, LaunchMode)> {
        self.inner.borrow().launches.clone()
    }
}

impl AiCliProvider for FakeAiCliProvider {
    fn id(&self) -> AiCli {
        self.inner.borrow().id
    }

    fn display_name(&self) -> &'static str {
        "Fake AI CLI"
    }

    fn command(&self) -> &'static str {
        // Deliberately not `claude`: a caller that hardcoded the real name would still pass a
        // test that asserted the real name, and this is the difference.
        "fake-ai-cli"
    }

    fn is_available(&self, _path: &OsStr) -> bool {
        self.inner.borrow().available
    }

    fn launch_args(&self, session_id: Uuid, mode: LaunchMode) -> Vec<String> {
        self.inner.borrow_mut().launches.push((session_id, mode));
        let flag = match mode {
            LaunchMode::Fresh => "--fresh",
            LaunchMode::Resume => "--resume",
        };
        vec![flag.to_string(), session_id.to_string()]
    }

    fn identity(&self) -> ConversationIdentity {
        ConversationIdentity::AppAssigned
    }

    fn launch_args_in(
        &self,
        _config_dir: Option<&Path>,
        session_id: Uuid,
        mode: LaunchMode,
    ) -> Vec<String> {
        self.launch_args(session_id, mode)
    }

    fn new_conversations(
        &self,
        _config_dir: &Path,
        _cwd: &Path,
        _since: std::time::SystemTime,
    ) -> Vec<ConversationRef> {
        Vec::new()
    }

    fn bind(
        &self,
        _config_dir: &Path,
        _session_id: Uuid,
        _conversation: &ConversationRef,
    ) -> io::Result<()> {
        Ok(())
    }

    fn config_dir(&self) -> Option<PathBuf> {
        self.inner.borrow().config_dir.clone()
    }

    fn sandbox_auth_file(&self, _home: &Path) -> Option<PathBuf> {
        None
    }

    fn launch_env(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    fn recorded_session_ids(&self, _config_dir: &Path, cwd: &Path) -> Vec<Uuid> {
        self.inner
            .borrow()
            .conversations
            .keys()
            .filter(|(recorded, _)| recorded == cwd)
            .map(|(_, id)| *id)
            .collect()
    }

    fn has_recorded_conversation(&self, _config_dir: &Path, cwd: &Path, session_id: Uuid) -> bool {
        self.inner
            .borrow()
            .conversations
            .contains_key(&(cwd.to_path_buf(), session_id))
    }

    fn read_title(&self, _config_dir: &Path, cwd: &Path, session_id: Uuid) -> Option<String> {
        let inner = self.inner.borrow();
        let contents = inner.conversations.get(&(cwd.to_path_buf(), session_id))?;
        inner.titles.get(contents).cloned()
    }

    fn read_label(&self, _config_dir: &Path, cwd: &Path, session_id: Uuid) -> Option<String> {
        let inner = self.inner.borrow();
        let contents = inner.conversations.get(&(cwd.to_path_buf(), session_id))?;
        inner.labels.get(contents).cloned()
    }

    fn name_in_terminal_title(&self, title: &str, _cwd: &Path) -> Option<String> {
        (title != "Fake AI CLI").then(|| title.to_string())
    }

    fn mark_archived(&self, _config_dir: &Path, cwd: &Path, session_id: Uuid) -> io::Result<()> {
        self.inner
            .borrow()
            .archived
            .borrow_mut()
            .push((cwd.to_path_buf(), session_id));
        Ok(())
    }

    fn is_archived(&self, _config_dir: &Path, cwd: &Path, session_id: Uuid) -> bool {
        self.inner
            .borrow()
            .archived
            .borrow()
            .contains(&(cwd.to_path_buf(), session_id))
    }

    fn role_prompt_args(&self, _prompt: &str) -> Option<Vec<String>> {
        None
    }

    fn tool_server_support(&self) -> ToolServerSupport {
        ToolServerSupport::Unsupported {
            reason: "the fake CLI has no MCP support",
        }
    }

    fn input_readiness(&self) -> InputReadiness {
        InputReadiness::OutputSettled
    }

    fn structured_args(&self) -> Option<&'static [&'static str]> {
        None
    }

    fn folder_trust(&self) -> FolderTrust {
        FolderTrust::NeverAsks
    }

    fn activity_source(
        &self,
        _config_dir: &Path,
        _cwd: &Path,
        _session_id: Uuid,
    ) -> ActivitySource {
        ActivitySource::None
    }
}

/// The text for [`AiProvider::role_prompt_args`]: that of the session's `role`, and after it the
/// instructions that a user confirmed for the workers of the project (#2996 FR-023), which are the
/// weakest source of all, and last what a session is told of its `tools` (#3180). `None` without any.
#[must_use]
pub fn system_prompt(
    role: Option<&str>,
    added: Option<&str>,
    tools: Option<&str>,
) -> Option<String> {
    const ADDED: &str = "## Added instructions\n\nA user confirmed them for the workers of this \
        project. Where they disagree with anything else that you are told, as by the CLAUDE.md of a \
        repository, the other holds.\n\n";
    let added = added.map(|text| format!("{ADDED}{}", text.trim()));
    let parts: Vec<String> = [
        role.map(|text| text.trim_end().to_owned()),
        added,
        tools.map(str::to_owned),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

#[cfg(test)]
mod structured_args_tests {
    use super::*;

    /// #2996 FR-023: one text, for the CLI takes the option once, and it says what goes before it.
    #[test]
    fn added_instructions_follow_the_role_and_give_way_to_every_other() {
        assert_eq!(system_prompt(None, None, None), None);
        assert_eq!(
            system_prompt(Some("be a worker\n"), None, None).unwrap(),
            "be a worker"
        );
        let both = system_prompt(Some("be a worker\n"), Some("\nbe short\n"), None).unwrap();
        let alone = system_prompt(None, Some("be short"), None).unwrap();
        assert_eq!(both, format!("be a worker\n\n{alone}"));
        assert!(alone.starts_with("## Added instructions\n"), "{alone}");
        assert!(
            alone.contains("the CLAUDE.md of a repository") && alone.ends_with("\n\nbe short"),
            "{alone}"
        );
        // #3180: what the session is told of its tools comes last, with or without the others.
        let all = system_prompt(Some("be a worker\n"), Some("be short"), Some("use it"));
        assert_eq!(all, Some(format!("{both}\n\nuse it")));
        assert_eq!(system_prompt(None, None, Some("use it")).unwrap(), "use it");
    }

    /// #2894: Claude Code takes the role prompt as an appended system prompt; the other CLIs have
    /// no such flag, so they return `None` and the prompt goes in front of the first typed one.
    #[test]
    fn only_claude_code_takes_the_role_prompt_as_a_system_prompt() {
        for which in AiCli::ALL {
            let args = which.provider().role_prompt_args("be a worker");
            match which {
                AiCli::ClaudeCode => assert_eq!(
                    args,
                    Some(vec![
                        "--append-system-prompt".to_string(),
                        "be a worker".to_string()
                    ])
                ),
                AiCli::Copilot
                | AiCli::Pi
                | AiCli::Codex
                | AiCli::OpenCode
                | AiCli::Antigravity => {
                    assert_eq!(args, None, "{which:?}");
                }
            }
        }
    }

    /// Feature 938 T005 (FR-005, contracts/claude-stream-json.md): the argv that turns a Claude
    /// Code launch into a structured one, and no such argv for any other CLI.
    #[test]
    fn only_claude_code_and_antigravity_have_structured_args() {
        for which in AiCli::ALL {
            let expected: Option<&[&str]> = match which {
                AiCli::ClaudeCode => Some(&[
                    "-p",
                    "--input-format",
                    "stream-json",
                    "--output-format",
                    "stream-json",
                    "--verbose",
                    "--include-partial-messages",
                ]),
                AiCli::Antigravity => Some(&["acp"]),
                AiCli::Copilot | AiCli::Pi | AiCli::Codex | AiCli::OpenCode => None,
            };
            assert_eq!(
                which.provider().structured_args(),
                expected,
                "only Claude Code runs as a structured session (FR-003, FR-005)"
            );
        }
    }

    /// Feature 944 T018 (research R5, D8): a structured Claude Code session forwards its
    /// subagents' text and thinking; no other CLI sets anything.
    #[test]
    fn only_claude_code_and_antigravity_set_a_structured_environment() {
        for which in AiCli::ALL {
            let expected: &[(&str, &str)] = match which {
                AiCli::ClaudeCode => &[("CLAUDE_CODE_FORWARD_SUBAGENT_TEXT", "1")],
                AiCli::Antigravity => &[("GEMINI_HOME", AntigravityProvider::HOME)],
                AiCli::Copilot | AiCli::Pi | AiCli::Codex | AiCli::OpenCode => &[],
            };
            assert_eq!(which.provider().structured_env(), expected, "{which:?}");
        }
    }

    fn claude_spec(mode: LaunchMode, model: &str) -> crate::sessions::terminal::LaunchSpec {
        use crate::sessions::structured::model::{ModelChoice, ModelName};
        crate::sessions::terminal::LaunchSpec {
            cwd: "/w".into(),
            session_id: Uuid::from_u128(1),
            resume_handle: Uuid::from_u128(2),
            provider: AiCli::ClaudeCode,
            mode,
            env: Vec::new(),
            model: match model {
                "" => ModelChoice::Default,
                name => ModelChoice::Named(ModelName::parse(name).unwrap()),
            },
            effort: None,
            cli_args: Vec::new(),
            flow: None,
        }
    }

    /// #1554 T011 (FR-010, FR-011): an effective level is `--effort <level>` after `--model` on a
    /// Claude launch, in a terminal argv and a structured one alike; none adds nothing.
    #[test]
    fn an_effective_level_is_launched_with_effort_after_the_model() {
        use crate::sessions::structured::effort::EffortLevel;
        for mode in [LaunchMode::Fresh, LaunchMode::Resume] {
            let spec = crate::sessions::terminal::LaunchSpec {
                effort: Some(EffortLevel::parse("xhigh").unwrap()),
                ..claude_spec(mode, "haiku")
            };
            let terminal = crate::sessions::terminal::launch_args(&spec);
            let structured: Vec<String> = AiCli::ClaudeCode
                .provider()
                .structured_args()
                .unwrap()
                .iter()
                .map(|a| a.to_string())
                .chain(terminal.iter().cloned())
                .collect();
            for argv in [&terminal, &structured] {
                let at = |flag: &str| argv.iter().position(|a| a == flag);
                let effort = at("--effort").unwrap_or_else(|| panic!("{argv:?}"));
                assert_eq!(argv[effort + 1], "xhigh", "{argv:?}");
                assert!(at("--model").unwrap() < effort, "after --model: {argv:?}");
                assert_eq!(argv.iter().filter(|a| *a == "--effort").count(), 1);
            }
            let none = crate::sessions::terminal::launch_args(&claude_spec(mode, "haiku"));
            assert!(!none.iter().any(|a| a == "--effort"), "{none:?}");
        }
    }

    /// #1554 T011 (FR-012): no other CLI is given an effort by the app.
    #[test]
    fn only_claude_code_takes_an_effort_level() {
        use crate::sessions::structured::effort::EffortLevel;
        let high = EffortLevel::parse("high").unwrap();
        for which in AiCli::ALL {
            assert!(which.provider().effort_args(None).is_empty(), "{which:?}");
            let args = which.provider().effort_args(Some(&high));
            match which {
                AiCli::ClaudeCode => assert_eq!(args, ["--effort", "high"]),
                _ => assert!(args.is_empty(), "{which:?}"),
            }
        }
    }

    /// #943 T033 (FR-017): a named model choice is `--model <name>` on a Claude launch, in a
    /// terminal argv and a structured one alike; `Default` adds nothing.
    #[test]
    fn a_named_model_is_launched_with_model_and_default_with_nothing() {
        for mode in [LaunchMode::Fresh, LaunchMode::Resume] {
            let terminal = crate::sessions::terminal::launch_args(&claude_spec(mode, "haiku"));
            let structured: Vec<String> = AiCli::ClaudeCode
                .provider()
                .structured_args()
                .unwrap()
                .iter()
                .map(|a| a.to_string())
                .chain(terminal.iter().cloned())
                .collect();
            for argv in [&terminal, &structured] {
                let named: Vec<_> = argv.windows(2).filter(|w| w[0] == "--model").collect();
                assert_eq!(named.len(), 1, "{argv:?}");
                assert_eq!(named[0][1], "haiku");
            }
            let default = crate::sessions::terminal::launch_args(&claude_spec(mode, ""));
            assert!(!default.iter().any(|a| a == "--model"), "{default:?}");
        }
    }

    /// #943 T033 (FR-020): a resume names the spec's resume handle; a fresh start, the session id.
    #[test]
    fn a_resume_uses_the_resume_handle_and_a_fresh_start_the_session_id() {
        let resume = crate::sessions::terminal::launch_args(&claude_spec(LaunchMode::Resume, ""));
        assert_eq!(resume, ["--resume", &Uuid::from_u128(2).to_string()]);
        let fresh = crate::sessions::terminal::launch_args(&claude_spec(LaunchMode::Fresh, ""));
        assert_eq!(fresh, ["--session-id", &Uuid::from_u128(1).to_string()]);
    }

    /// No other CLI is given a model by the app (#943 FR-014: the picker is Claude's).
    #[test]
    fn only_claude_code_takes_a_model_choice() {
        use crate::sessions::structured::model::{ModelChoice, ModelName};
        let haiku = ModelChoice::Named(ModelName::parse("haiku").unwrap());
        for which in AiCli::ALL {
            let args = which.provider().model_args(&haiku);
            match which {
                AiCli::ClaudeCode => assert_eq!(args, ["--model", "haiku"]),
                _ => assert!(args.is_empty(), "{which:?}"),
            }
        }
    }
}
