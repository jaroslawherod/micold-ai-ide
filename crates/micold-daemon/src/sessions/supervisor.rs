//! PTY spawn + child supervision (plan W3, task T031).
//!
//! Each [`PtySession`] owns one child process in a pseudo-terminal and the [`Term`] that interprets
//! its output — both live in the daemon, so the process and its interpreted grid **outlive every
//! client** (FR-001). A per-session reader thread absorbs the blocking PTY read (research R4): it
//! streams raw bytes into the VT parser under the shared [`FairMutex`], and on EOF records that the
//! child is gone. Nothing here depends on a client being attached; a session with no viewer keeps
//! running and its grid keeps updating.
//!
//! Detached sizing (Edge: resize while detached): a session always has a defined grid size — seeded
//! at spawn and only changed by an explicit [`PtySession::resize`], which the client drives on
//! attach via `SessionResize`. No attached client is required for the size to be valid.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use alacritty_terminal::event::WindowSize;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::vte::ansi::Processor;
use micold_core::platform::protocol::messages::ShellOpenFailure;
use micold_core::sessions::session::SessionId;
use micold_core::sessions::terminal::{default_shell_command, launch_args, LaunchSpec};
use micold_core::workspaces::env_include::is_inherited_terminal_identity;
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};

use crate::sessions::history::Seed;
use crate::sessions::session_exec::Reaper;
use crate::sessions::supervision::ExitOutcome;
use crate::sessions::terminal::{
    DaemonListener, SharedTerm, SharedWriter, TerminalColors, VtSignals,
};

/// The grid size a session starts with before any client reports its real pane dimensions
/// (bugfix: a new terminal must not start at 1×1). Matches the client's historical seed.
const INIT_COLS: u16 = 100;
const INIT_ROWS: u16 = 30;

/// Fixed grid dimensions handed to `Term` at construction / resize (alacritty needs a `Dimensions`).
struct TermDimensions {
    rows: usize,
    cols: usize,
}

impl Dimensions for TermDimensions {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

/// One daemon-hosted terminal session: a PTY child plus its VT emulator, alive independently of any
/// client connection (FR-001).
pub struct PtySession {
    id: SessionId,
    /// The VT emulator, shared with the reader thread and the framer (plan W3).
    term: SharedTerm,
    /// The child process, its process tree and its exit outcome.
    process: SupervisedChild,
    /// The PTY master — used for resize. Behind a `Mutex` only so [`PtySession`] is `Sync` (the
    /// trait object is `Send` but not `Sync`); this lets the session live in the shared daemon
    /// registry. `resize` takes `&self` and the lock is never held across an `.await`.
    ///
    /// An `Option` only so [`Drop`] can close it before joining the reader; it is `Some` for the
    /// whole of the session's public life.
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    /// The PTY writer, shared with the [`DaemonListener`] (VT replies use the same writer as user
    /// input, so both hold this).
    writer: SharedWriter,
    /// Out-of-band signals (dirty flag, title, bell, child-exit) the framer/catalog read.
    signals: VtSignals,
    /// The current grid size, shared with the listener (answers `TextAreaSizeRequest`).
    size: Arc<Mutex<WindowSize>>,
    /// Set true when the reader thread sees EOF on the PTY (the child's output ended).
    reader_done: Arc<AtomicBool>,
    /// The reader thread handle, joined by [`Self::teardown`]. Behind a `Mutex` so the teardown
    /// takes `&self`: a window's stream task may hold the last `Arc` (R4).
    reader: Mutex<Option<JoinHandle<()>>>,
    /// Set by the first [`Self::teardown`]; a later call does nothing.
    torn_down: AtomicBool,
    /// The raw output, by byte position, for web clients (#2061, research R1).
    output_log: Arc<crate::sessions::output_log::OutputLog>,
}

/// How long [`PtySession::teardown`] waits for the reader's end-of-file before it gives up on it
/// (R4). A guard against a process outside the killed tree that keeps the terminal open, not the
/// mechanism: closing the master is what brings the end-of-file.
pub const TEARDOWN_WAIT: Duration = Duration::from_secs(2);

/// Refuse a spawn whose working directory does not exist (FR-006c, BUG-012).
///
/// [`CommandBuilder`] does **not** fail on a missing `cwd`: it filters the path out and substitutes
/// the user's home directory, which also changes how the command binary itself is resolved. So a
/// session whose worktree was deleted outside the application would otherwise start — silently, and
/// against `$HOME` rather than the project it names. For an AI-CLI session, which is a thing the
/// user gives instructions to, that is the wrong tree to act on rather than a cosmetic detail.
///
/// Checked against the filesystem at spawn time rather than against the daemon's cached worktree
/// statuses: the cache is refreshed on its own schedule, and the directory can vanish between a
/// refresh and this call. The cache remains the right source for the row's `missing` badge.
///
/// The refusal carries a [`WorkingDirMissing`] inside the `io::Error`, so a caller can tell it from
/// any other spawn failure without matching the message (BUG-592): see [`shell_open_failure`].
pub(crate) fn ensure_cwd_exists(cwd: &std::path::Path) -> io::Result<()> {
    if cwd.is_dir() {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        WorkingDirMissing(cwd.to_path_buf()),
    ))
}

/// A spawn refused because the session's working directory does not exist (FR-006c, BUG-012).
/// Carried inside the `io::Error` [`ensure_cwd_exists`] returns.
#[derive(Debug)]
pub struct WorkingDirMissing(pub std::path::PathBuf);

impl std::fmt::Display for WorkingDirMissing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "session working directory does not exist: {}",
            self.0.display()
        )
    }
}

impl std::error::Error for WorkingDirMissing {}

/// What to tell a client whose shell open or restart failed with `err` (BUG-592).
pub fn shell_open_failure(err: &io::Error) -> ShellOpenFailure {
    match err
        .get_ref()
        .and_then(|e| e.downcast_ref::<WorkingDirMissing>())
    {
        Some(_) => ShellOpenFailure::WorkingDirMissing,
        None => ShellOpenFailure::Other(err.to_string()),
    }
}

/// A session's child together with the process tree its teardown reaches.
///
/// They share a lock because on Unix the tree is reached through the child's pid, and that pid stops
/// naming the child the moment the child is reaped. Every reap below is followed, under the same
/// guard, by [`Supervised::reaped`]; every tree teardown happens under it too. A liveness check on
/// another thread therefore cannot reap between a teardown reading the pid and signalling it.
pub(crate) struct Supervised {
    child: Box<dyn Child + Send + Sync>,
    /// The child and everything it starts, as the platform reaches them at teardown — a process
    /// group on Unix, a job object on Windows (FR-036). Adopted at spawn, because a job has to
    /// exist before the child starts the processes it should contain.
    tree: crate::platform::os::ProcessTree,
    /// Whether the child has been reaped. After that nothing may signal its pid — including
    /// `portable-pty`'s own `Child::kill`, which on Unix sends `SIGHUP` to the pid without asking
    /// whether it has already been waited on.
    reaped: bool,
}

impl Supervised {
    /// The freshly spawned `child`, with the `tree` adopted from its pid.
    pub(crate) fn new(
        child: Box<dyn Child + Send + Sync>,
        tree: crate::platform::os::ProcessTree,
    ) -> Self {
        Self {
            child,
            tree,
            reaped: false,
        }
    }

    /// The child's exit status if it has exited, `None` while it runs. On Unix an exited child is
    /// left unreaped, so teardown can still reach what it left running (see
    /// [`crate::platform::os::ProcessTree::exit_status`]).
    fn exit_status(&mut self) -> io::Result<Option<portable_pty::ExitStatus>> {
        let status = self.tree.exit_status(self.child.as_mut());
        if status.is_err() {
            self.reaped();
        }
        status
    }

    /// End the child's whole tree, then the child, and reap it. Does nothing to a child already
    /// reaped but the tree teardown, which forgets a reaped Unix child's group and on Windows still
    /// ends whatever is left in the job.
    fn terminate(&mut self) -> io::Result<()> {
        self.tree.terminate();
        if !self.reaped {
            self.child.kill()?;
            let _ = self.child.wait();
            self.reaped();
        }
        Ok(())
    }

    /// The child has been waited on — or can no longer be, which is treated the same way: a pid
    /// that cannot be vouched for is not one to signal.
    fn reaped(&mut self) {
        self.reaped = true;
        self.tree.leader_reaped();
    }
}

/// A command a spawn can edit the environment of: the PTY path's [`CommandBuilder`] and a
/// structured session's [`std::process::Command`] (feature 938, R3). Both get the same edits from
/// [`env_hygiene`], so a session's environment does not depend on which way it was spawned.
#[doc(hidden)]
pub trait EnvTarget {
    /// The variables the command itself carries, as UTF-8: on Windows a [`CommandBuilder`] also
    /// carries the registry's, which the daemon's own environment does not show.
    fn own_vars(&self) -> Vec<(String, String)>;
    /// The command's own value of `key`, if it carries one.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn own_var(&self, key: &str) -> Option<std::ffi::OsString>;
    /// The directory the child starts in, when already set.
    fn own_cwd(&self) -> Option<std::path::PathBuf>;
    /// Set `key` to `value` for the child.
    fn set_var(&mut self, key: std::ffi::OsString, value: std::ffi::OsString);
    /// Leave `key` out of the child's environment.
    fn remove_var(&mut self, key: std::ffi::OsString);
    /// Start the child with no environment at all, inherited or carried.
    fn clear_vars(&mut self);
}

impl EnvTarget for CommandBuilder {
    fn own_vars(&self) -> Vec<(String, String)> {
        self.iter_full_env_as_str()
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect()
    }
    fn own_var(&self, key: &str) -> Option<std::ffi::OsString> {
        self.get_env(key).map(ToOwned::to_owned)
    }
    fn own_cwd(&self) -> Option<std::path::PathBuf> {
        self.get_cwd().map(std::path::PathBuf::from)
    }
    fn set_var(&mut self, key: std::ffi::OsString, value: std::ffi::OsString) {
        self.env(key, value);
    }
    fn remove_var(&mut self, key: std::ffi::OsString) {
        self.env_remove(key);
    }
    fn clear_vars(&mut self) {
        self.env_clear();
    }
}

impl EnvTarget for std::process::Command {
    fn own_vars(&self) -> Vec<(String, String)> {
        self.get_envs()
            .filter_map(|(key, value)| {
                Some((key.to_str()?.to_owned(), value?.to_str()?.to_owned()))
            })
            .collect()
    }
    fn own_var(&self, key: &str) -> Option<std::ffi::OsString> {
        self.get_envs()
            .find(|(name, _)| *name == std::ffi::OsStr::new(key))
            .and_then(|(_, value)| value.map(ToOwned::to_owned))
    }
    fn own_cwd(&self) -> Option<std::path::PathBuf> {
        self.get_current_dir().map(std::path::Path::to_path_buf)
    }
    fn set_var(&mut self, key: std::ffi::OsString, value: std::ffi::OsString) {
        self.env(key, value);
    }
    fn remove_var(&mut self, key: std::ffi::OsString) {
        self.env_remove(key);
    }
    fn clear_vars(&mut self) {
        self.env_clear();
    }
}

/// One change to a child's environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EnvEdit {
    /// Give the variable this value.
    #[cfg_attr(not(windows), allow(dead_code))]
    Set(std::ffi::OsString, std::ffi::OsString),
    /// Leave the variable out.
    Remove(std::ffi::OsString),
}

/// The locale a container session gets unless `session.env` sets `LANG`.
pub(crate) const CONTAINER_LANG: &str = "C.UTF-8";

/// The edits every session spawn makes before its own variables are applied: on Windows
/// [`prefer_process_path`], then [`strip_inherited_terminal_identity`], and the removal of the
/// daemon's own `MICOLD_DATA_DIR` (1286, retired in #1537 but still honoured by a `test-env` build):
/// it beats `XDG_DATA_HOME` in `micold_core::platform::paths`, so such a build run inside a session would
/// otherwise write the live state directory.
pub(crate) fn env_hygiene(target: &impl EnvTarget) -> Vec<EnvEdit> {
    // From the installed settings: the configuration file's `data_dir` (a container daemon started
    // over SSH is passed no variable, #1527), else the variable a `test-env` build reads.
    let data_dir = crate::platform::settings::current()
        .data_dir
        .as_ref()
        .and_then(|dir| dir.to_str().map(str::to_owned));
    let exe = std::env::current_exe().ok();
    let settings = crate::platform::settings::current();
    let lang_inherited = std::env::var_os("LANG").is_some_and(|v| !v.is_empty());
    let edits = env_hygiene_with(
        target,
        data_dir.as_deref(),
        GitFacts {
            kind: settings.kind,
            // A file that is not there (the copy could not be written) would make every git call
            // fail; leave the user's git configuration out instead.
            config_file: settings.git_config_file.as_deref().filter(|f| f.is_file()),
        },
        lang_inherited,
    );
    let config = config_git_edits(&settings, exe.as_deref(), target.own_cwd().as_deref());
    config_extra_edits(edits.into_iter().chain(config).collect(), &settings)
}

/// `edits` with what `[git]`, `[network]` and `[[session.files]]` add (#1536, FR-036..038); the
/// files are copied into the home now, so each session start finds them. Unchanged for a daemon
/// with no readable file.
fn config_extra_edits(
    edits: Vec<EnvEdit>,
    settings: &crate::platform::settings::DaemonSettings,
) -> Vec<EnvEdit> {
    let Some(loaded) = settings
        .config_path
        .as_deref()
        .and_then(|path| crate::platform::config_load::load_file(path).ok())
    else {
        return edits;
    };
    let config = &loaded.config;
    let home = settings
        .home
        .clone()
        .or_else(|| std::env::var_os("HOME").map(std::path::PathBuf::from));
    if let Some(home) = home {
        for failure in crate::sessions::session_extras::deliver_files(&config.session.files, &home)
        {
            tracing::warn!(%failure, "a session file was not delivered");
        }
    }
    crate::sessions::session_extras::add_extras(
        edits,
        crate::sessions::session_extras::extras(config),
    )
}

/// The git environment the configuration asks for (#1530, FR-010, research D7): the daemon's
/// file is read now, so a token added since start is honoured by the next session. Empty for a
/// daemon with no file, and on host and SSH while no token is configured.
pub(crate) fn config_git_edits(
    settings: &crate::platform::settings::DaemonSettings,
    exe: Option<&std::path::Path>,
    cwd: Option<&std::path::Path>,
) -> Vec<EnvEdit> {
    use micold_core::access::scoped_credential::git_env::{session_git_env, SessionGit};
    use micold_core::access::scoped_credential::reach::forge_base;
    use micold_core::platform::daemon_config::Kind;
    let (Some(path), Some(exe)) = (
        settings.config_path.as_deref(),
        exe.and_then(std::path::Path::to_str),
    ) else {
        return Vec::new();
    };
    let Ok(mut loaded) = crate::platform::config_load::load_file(path) else {
        return Vec::new();
    };
    crate::access::credential_config::with_stored_token(&mut loaded.config);
    let config = &loaded.config;
    let mut bases: Vec<String> = Vec::new();
    for token in &config.github.tokens {
        let base = forge_base(
            token
                .host
                .as_deref()
                .unwrap_or(micold_core::platform::daemon_config::DEFAULT_FORGE_HOST),
        );
        if !bases.contains(&base) {
            bases.push(base);
        }
    }
    let isolate = config.git.isolate_host_helpers.unwrap_or(matches!(
        config.daemon.kind,
        Kind::Container | Kind::Kubernetes
    ));
    let fallback = if isolate || bases.is_empty() {
        Vec::new()
    } else {
        captured_helpers(&bases)
    };
    let daemon = shell_word(exe);
    let config_path = path.to_string_lossy();
    let git = SessionGit {
        bases: &bases,
        daemon: &daemon,
        config: &config_path,
        isolate,
        ssh_to_https: config.git.ssh_to_https.unwrap_or(true),
        fallback: &fallback,
    };
    let mut edits: Vec<EnvEdit> = session_git_env(&git)
        .into_iter()
        .map(|(k, v)| EnvEdit::Set(k.into(), v.into()))
        .collect();
    // A session with no work order: its identity is the shared copy or the user's own, and when
    // neither resolves it is told where it fails (#2248). A work order's own env decides again.
    // Only where the daemon already shapes the session's git (a sandbox, or a token configured):
    // a host session with no tokens keeps the user's own git untouched.
    if !edits.is_empty() && crate::access::git_identity::missing_for(settings, None, cwd) {
        edits.push(EnvEdit::Set(
            crate::access::git_identity::MISSING_ENV.into(),
            crate::access::git_identity::MISSING_MESSAGE.into(),
        ));
    }
    edits
}

/// The credential helpers git names before our reset: those for each forge, then the general ones.
fn captured_helpers(bases: &[String]) -> Vec<String> {
    let ask = |key: String| {
        let mut cmd = std::process::Command::new("git");
        let out = micold_core::platform::process::no_window(&mut cmd)
            .args(["config", "--get-all", &key])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
        micold_core::access::scoped_credential::git_env::parse_helper_list(&out.unwrap_or_default())
    };
    let mut helpers = Vec::new();
    for base in bases {
        helpers.extend(ask(format!("credential.{base}.helper")));
    }
    helpers.extend(ask("credential.helper".to_string()));
    helpers
}

/// [`env_hygiene`] with the process facts it reads passed in, so a test can drive the wiring.
fn env_hygiene_with(
    target: &impl EnvTarget,
    data_dir: Option<&str>,
    git: GitFacts<'_>,
    lang_inherited: bool,
) -> Vec<EnvEdit> {
    let mut edits = vec![EnvEdit::Remove(
        micold_core::platform::paths::DATA_DIR_ENV.into(),
    )];
    edits.extend(strip_inherited_terminal_identity(target));
    // The daemon's data directory is the container signal: the configuration file names it,
    // whichever way the daemon was started.
    if data_dir == Some(micold_core::fleet::ssh::argv::CONTAINER_DATA_DIR) && !lang_inherited {
        // sshd gives a login no `LANG`, and a container image sets none, so a session would run in
        // the POSIX locale. Not when the daemon inherited one (an image's `ENV LANG`), and before
        // the session's own variables are applied, so `session.env` wins (#1527, FR-039).
        edits.push(EnvEdit::Set("LANG".into(), CONTAINER_LANG.into()));
    }
    // Overwriting an inherited GIT_CONFIG_* is intended.
    let git = container_git_edits(&git);
    if !git.is_empty() {
        let names: Vec<String> = git
            .iter()
            .filter_map(|e| match e {
                EnvEdit::Set(key, _) => Some(key.to_string_lossy().into_owned()),
                EnvEdit::Remove(_) => None,
            })
            .collect();
        tracing::info!(variables = %names.join(","), "container session: git credential env applied");
    }
    edits.extend(git);
    edits
}

/// What [`container_git_edits`] reads: facts about the daemon, passed in so a test can drive them.
#[derive(Clone, Copy, Default)]
pub(crate) struct GitFacts<'a> {
    /// `daemon.kind`; `None` for a daemon with no file.
    pub kind: Option<micold_core::platform::daemon_config::Kind>,
    /// `[git] config_file`.
    pub config_file: Option<&'a std::path::Path>,
}

/// The global git configuration a session in a container or pod reads (#1438, specs/1002 FR-004,
/// #1530 FR-016, research D15 rows 1 and 2).
///
/// Chosen by `daemon.kind`, not by the data directory's value, so a daemon started over SSH and
/// the one the entrypoint starts both get it. The credential helper, the reset and the HTTPS
/// rewrite come from the file's tokens ([`config_git_edits`]); this adds the identity: `[git]
/// config_file` only. Empty on host and SSH.
pub(crate) fn container_git_edits(git: &GitFacts<'_>) -> Vec<EnvEdit> {
    use micold_core::platform::daemon_config::Kind;
    if !matches!(git.kind, Some(Kind::Container | Kind::Kubernetes)) {
        return Vec::new();
    }
    // No file, no identity: an older app's copy in the state directory is not read any more.
    let Some(file) = git.config_file else {
        return Vec::new();
    };
    vec![EnvEdit::Set(
        "GIT_CONFIG_GLOBAL".into(),
        file.as_os_str().to_owned(),
    )]
}

/// `word` as one shell word: unchanged when it holds only safe characters, else single-quoted.
pub(crate) fn shell_word(word: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || "/._-+=:@%,".contains(c);
    if !word.is_empty() && word.chars().all(safe) {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

/// The daemon's own environment as UTF-8 pairs (a name or value with other bytes is not passed).
pub(crate) fn inherited_env() -> Vec<(String, String)> {
    std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect()
}

/// Start `target` with the explicit environment of a session or a setup script (#2175, FR-044):
/// nothing inherited, then the basics of the daemon's environment, then [`env_hygiene`]. What the
/// daemon sets for the session and the allowlisted variables are added by the caller afterwards.
#[doc(hidden)]
pub fn apply_session_base(target: &mut impl EnvTarget) {
    target.clear_vars();
    for (key, value) in micold_core::sessions::session_env::build(&inherited_env(), &[], &[]) {
        target.set_var(key.into(), value.into());
    }
    apply_env_hygiene(target);
}

/// Apply [`env_hygiene`] to `target`.
#[doc(hidden)]
pub fn apply_env_hygiene(target: &mut impl EnvTarget) {
    for edit in env_hygiene(target) {
        match edit {
            EnvEdit::Set(key, value) => target.set_var(key, value),
            EnvEdit::Remove(key) => target.remove_var(key),
        }
    }
}

/// Remove every inherited variable that names another terminal (feature 031, FR-006, contract
/// session-terminal-identity §2), so a program in the session asks micold's own identity, not the
/// one of the terminal the daemon was started from. Applied before `TERM` and the include values
/// are, so a value the include script sets survives.
///
/// Read from the daemon's own environment, lossily, because the command lists only its UTF-8
/// entries and an identity variable with other bytes would otherwise slip through; and from the
/// command too, which on Windows also carries the registry's variables.
fn strip_inherited_terminal_identity(target: &impl EnvTarget) -> Vec<EnvEdit> {
    let matches = |key: &str, value: &str| is_inherited_terminal_identity(key, value, false);
    std::env::vars_os()
        .filter(|(key, value)| matches(&key.to_string_lossy(), &value.to_string_lossy()))
        .map(|(key, _)| key)
        .chain(
            target
                .own_vars()
                .into_iter()
                .filter(|(key, value)| matches(key, value))
                .map(|(key, _)| key.into()),
        )
        .map(EnvEdit::Remove)
        .collect()
}

/// A session's child as supervision sees it, whichever way it was spawned: the [`Supervised`]
/// child and tree, and the exit outcome once seen. Shared by [`PtySession`] and
/// [`crate::sessions::structured::StructuredSession`] so both have one lifecycle (feature 938, FR-009).
pub(crate) struct SupervisedChild {
    /// The child process and its process tree. Behind a mutex so liveness checks / kill take
    /// `&self`, and one mutex for both so that reaping the child and forgetting its pid happen
    /// together — see [`Supervised`].
    child: Mutex<Supervised>,
    /// The child's exit outcome once reaped — `Some(outcome)` after [`Self::is_alive`] or
    /// [`Self::exit_outcome`] observes the child gone, `None` while it is still running. Cached
    /// because `try_wait` only yields the status once; the supervisor reads it after the child dies
    /// to classify a clean exit vs a crash (US4, FR-005).
    exit: Mutex<Option<ExitOutcome>>,
}

impl SupervisedChild {
    pub(crate) fn new(supervised: Supervised) -> Self {
        Self {
            child: Mutex::new(supervised),
            exit: Mutex::new(None),
        }
    }

    /// Whether the child is still running, via a non-blocking exit check. Authoritative for
    /// liveness (the reader-thread EOF flag is only a hint — a child can close stdout yet linger).
    /// On observing the child gone, caches its exit success bit for [`Self::exit_outcome`].
    ///
    /// It does not reap on Unix: the exited child stays a zombie until [`Self::kill`], so the
    /// descendants it left running are still reachable then (FR-036).
    pub(crate) fn is_alive(&self) -> bool {
        match self.child.lock() {
            Ok(mut supervised) => match supervised.exit_status() {
                Ok(Some(status)) => {
                    self.cache_exit(ExitOutcome::from_status(&status));
                    false
                }
                Ok(None) => true,
                // An error means we can no longer track the child; treat it as gone (a crash, so
                // supervision can react) rather than pretend it is alive forever.
                Err(_) => {
                    self.cache_exit(ExitOutcome::crashed("could not be reaped"));
                    false
                }
            },
            Err(_) => false,
        }
    }

    /// Record how the child exited the first time it is observed (idempotent — later reaps never
    /// overwrite the first-seen outcome).
    fn cache_exit(&self, outcome: ExitOutcome) {
        if let Ok(mut e) = self.exit.lock() {
            e.get_or_insert(outcome);
        }
    }

    /// The child's exit outcome once it has exited, or `None` while it is still running. Reaps via
    /// [`Self::is_alive`] if not yet observed, so a caller can poll this directly. Drives the
    /// restart supervision policy (US4, FR-005): a clean exit stops the session, a crash restarts.
    pub(crate) fn exit_outcome(&self) -> Option<ExitOutcome> {
        if self.exit.lock().ok().is_some_and(|e| e.is_none()) {
            // Not yet observed — attempt a reap now.
            let _ = self.is_alive();
        }
        self.exit.lock().ok().and_then(|e| e.clone())
    }

    /// The child's OS process id, if known.
    pub(crate) fn pid(&self) -> Option<u32> {
        self.child.lock().ok().and_then(|s| s.child.process_id())
    }

    /// Terminate and reap the child (FR-015a / session close). Terminates the child's whole process
    /// tree first — its process group — so processes the session started don't orphan (FR-036,
    /// T061), then kills and reaps the direct child.
    ///
    /// The tree is terminated under the child's lock, so it cannot be racing a reap that would free
    /// the pid it signals through. A second `kill()` — the drop after a session close — finds the
    /// child reaped and signals nothing through its pid.
    pub(crate) fn kill(&self) -> io::Result<()> {
        match self.child.lock() {
            Ok(mut supervised) => supervised.terminate(),
            Err(_) => Ok(()),
        }
    }
}

impl PtySession {
    /// Spawn `spec`'s AI CLI as a daemon-owned session (FR-006). `scrollback_lines` sets the VT
    /// history depth; `initial_size` seeds the grid (falls back to the standard seed).
    ///
    /// Refused if `spec.cwd` does not exist (FR-006c, BUG-012).
    ///
    /// Was `spawn_claude`, and the rename is the substance rather than tidying (feature 026,
    /// T016a): the command and the argv now come from `spec.provider` through the seam, so this
    /// function names no CLI and decides nothing about which one runs.
    pub fn spawn_ai_cli(
        id: SessionId,
        spec: &LaunchSpec,
        scrollback_lines: usize,
        initial_size: Option<(u16, u16)>,
        activity_args: &[std::ffi::OsString],
        colors: &TerminalColors,
        seed: Seed,
    ) -> io::Result<Self> {
        ensure_cwd_exists(&spec.cwd)?;
        let mut cmd = CommandBuilder::new(spec.provider.provider().command());
        cmd.cwd(&spec.cwd);
        apply_session_base(&mut cmd);
        for (k, v) in &spec.env {
            cmd.env(k, v);
        }
        cmd.env(crate::sessions::worktree_procs::SESSION_CWD_VAR, &spec.cwd);
        for arg in launch_args(spec) {
            cmd.arg(arg);
        }
        // Whatever wires this session's activity reporting, appended after the launch arguments:
        // `claude`'s per-session `--settings` file (contracts/hooks.md §Configuration, T046), or
        // Pi's `-e <component>` (feature 029, FR-012a). Empty when there is nothing to wire — no
        // hook receiver, a declined component, or a provider that needs neither. Which it is was
        // the caller's decision (`DaemonState::activity_launch_for`), not this function's.
        for arg in activity_args {
            cmd.arg(arg);
        }
        Self::spawn_answering(
            id,
            cmd,
            Reaper::Wrapper,
            scrollback_lines,
            initial_size,
            colors.clone(),
            seed,
        )
    }

    /// Spawn the platform's plain interactive shell in `cwd` as a daemon-owned session
    /// (contracts/shell-process.md). No AI-CLI args apply.
    ///
    /// Refused if `cwd` does not exist (FR-006c, BUG-012).
    pub fn spawn_shell(
        id: SessionId,
        cwd: &std::path::Path,
        env: &[(String, String)],
        scrollback_lines: usize,
        initial_size: Option<(u16, u16)>,
        colors: &TerminalColors,
    ) -> io::Result<Self> {
        ensure_cwd_exists(cwd)?;
        let shell = std::env::var("SHELL").ok();
        let command = default_shell_command(shell.as_deref());
        let mut cmd = CommandBuilder::new(command);
        cmd.cwd(cwd);
        apply_session_base(&mut cmd);
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd.env(crate::sessions::worktree_procs::SESSION_CWD_VAR, cwd);
        Self::spawn_answering(
            id,
            cmd,
            Reaper::Command,
            scrollback_lines,
            initial_size,
            colors.clone(),
            Seed::None,
        )
    }

    /// Open a PTY, spawn `cmd` as its child, start the reader thread, and build the VT emulator with
    /// its daemon listener, which answers colour queries for the light scheme. For a session whose
    /// colour answers follow a reported scheme, see [`Self::spawn_answering`].
    pub fn spawn(
        id: SessionId,
        cmd: CommandBuilder,
        scrollback_lines: usize,
        initial_size: Option<(u16, u16)>,
    ) -> io::Result<Self> {
        Self::spawn_answering(
            id,
            cmd,
            Reaper::Command,
            scrollback_lines,
            initial_size,
            TerminalColors::default(),
            Seed::None,
        )
    }

    /// [`Self::spawn`], with the terminal answering `OSC 10/11/12` from `colors` (`006` FR-003a,
    /// BUG-007). `reaper` collects what detaches from the session. Shared plumbing for [`Self::spawn_ai_cli`] / [`Self::spawn_shell`].
    pub fn spawn_answering(
        id: SessionId,
        mut cmd: CommandBuilder,
        reaper: Reaper,
        scrollback_lines: usize,
        initial_size: Option<(u16, u16)>,
        colors: TerminalColors,
        seed: Seed,
    ) -> io::Result<Self> {
        let (cols, rows) = initial_size.unwrap_or((INIT_COLS, INIT_ROWS));
        let pty = native_pty_system();
        let pair = pty
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(io::Error::other)?;

        let prefix = cmd.get_argv().first().and_then(|command| {
            crate::sessions::session_exec::prefix(
                command,
                cmd.get_env("PATH"),
                cmd.get_cwd().map(std::path::Path::new),
                reaper,
            )
        });
        if let Some(prefix) = prefix {
            cmd.get_argv_mut().splice(0..0, prefix);
        }
        let sock = cmd
            .get_env(micold_core::access::socket_peers::SOCKET_ENV)
            .map(std::path::PathBuf::from);
        let mut child = micold_core::access::socket_peers::spawn_with(
            sock.as_deref(),
            || pair.slave.spawn_command(cmd),
            |child| child.process_id(),
        )
        .map_err(io::Error::other)?;
        // Before anything else: on Windows this is what puts the child in a job object, and every
        // instant between the spawn and this call is one in which a grandchild would escape it.
        let tree = match child.process_id() {
            Some(pid) => crate::platform::os::ProcessTree::adopt(pid),
            None => {
                // Neither platform's `portable-pty` child can lack a pid; if one ever does, end it
                // rather than hand back a session whose tree nothing could reap.
                let _ = child.kill();
                return Err(io::Error::other(
                    "the PTY child has no process id, so its process tree cannot be reaped",
                ));
            }
        };
        // Drop the slave so the PTY reports EOF once the child (and any of its children holding the
        // slave open) exit — otherwise the reader thread would block forever.
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader().map_err(io::Error::other)?;
        let writer: SharedWriter = Arc::new(Mutex::new(
            pair.master.take_writer().map_err(io::Error::other)?,
        ));

        let size = Arc::new(Mutex::new(WindowSize {
            num_lines: rows,
            num_cols: cols,
            cell_width: 0,
            cell_height: 0,
        }));
        let signals = VtSignals::default();

        let listener = DaemonListener::new(
            Arc::clone(&writer),
            Arc::clone(&size),
            signals.clone(),
            colors,
        );
        let dims = TermDimensions {
            rows: rows as usize,
            cols: cols as usize,
        };
        let config = Config {
            scrolling_history: scrollback_lines,
            // Stores only: a program may put text on the clipboard (#1720), never read it.
            osc52: alacritty_terminal::term::Osc52::OnlyCopy,
            ..Config::default()
        };
        let mut term = Term::new(config, &dims, listener);
        // Before the reader thread exists, so nothing the new process writes can land among the
        // seeded rows, and through the `Term` only: nothing is written to the PTY (FR-009, R3).
        crate::sessions::history::seed(&mut term, seed, scrollback_lines);
        let term: SharedTerm = Arc::new(FairMutex::new(term));

        // The reader thread: absorb the blocking PTY read, feeding bytes into the VT parser under
        // the shared lock. It, and only it, advances the parser (research R4).
        let reader_term = Arc::clone(&term);
        let reader_dirty = signals.clone();
        let reader_done = Arc::new(AtomicBool::new(false));
        let done_flag = Arc::clone(&reader_done);
        let output_log = Arc::new(crate::sessions::output_log::OutputLog::new());
        let reader_log = Arc::clone(&output_log);
        let reader = std::thread::Builder::new()
            .name(format!("vt-reader-{id}"))
            .spawn(move || {
                let mut parser: Processor = Processor::new();
                let mut buf = [0u8; 8192];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            // Before the parser, so a log reader never lags the grid (#2061).
                            reader_log.append(&buf[..n]);
                            let mut term = reader_term.lock();
                            parser.advance(&mut *term, &buf[..n]);
                            drop(term);
                            reader_dirty.note_output();
                            reader_dirty.mark_dirty();
                        }
                    }
                }
                done_flag.store(true, Ordering::Release);
                reader_log.close();
                reader_dirty.mark_dirty();
            })?;

        Ok(Self {
            id,
            term,
            process: SupervisedChild::new(Supervised::new(child, tree)),
            master: Mutex::new(Some(pair.master)),
            writer,
            signals,
            size,
            reader_done,
            reader: Mutex::new(Some(reader)),
            torn_down: AtomicBool::new(false),
            output_log,
        })
    }

    /// The process's raw output log (#2061).
    pub fn output_log(&self) -> &Arc<crate::sessions::output_log::OutputLog> {
        &self.output_log
    }

    /// The session's stable identity.
    pub fn id(&self) -> SessionId {
        self.id
    }

    /// The shared VT emulator (the framer reads the grid through this).
    pub fn term(&self) -> &SharedTerm {
        &self.term
    }

    /// Out-of-band VT signals (dirty flag, title, bell, child-exit).
    pub fn signals(&self) -> &VtSignals {
        &self.signals
    }

    /// Deliver keystrokes to the child (FR-014/FR-019). The writer is shared with VT replies, so
    /// user input and terminal replies serialize on the one PTY writer.
    pub fn write_input(&self, bytes: &[u8]) -> io::Result<()> {
        let mut w = self
            .writer
            .lock()
            .map_err(|_| io::Error::other("writer poisoned"))?;
        w.write_all(bytes)?;
        w.flush()
    }

    /// Resize the PTY and the VT grid to `cols`×`rows`. Valid whether or not a client is attached
    /// (detached sizing): the size is authoritative daemon state.
    pub fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        if cols == 0 || rows == 0 {
            return Ok(());
        }
        {
            let master = self
                .master
                .lock()
                .map_err(|_| io::Error::other("pty master mutex poisoned"))?;
            // After a teardown the master is gone, and so is anything a size would apply to (R4).
            let Some(master) = master.as_ref() else {
                return Ok(());
            };
            master
                .resize(PtySize {
                    rows,
                    cols,
                    pixel_width: 0,
                    pixel_height: 0,
                })
                .map_err(io::Error::other)?;
        }
        {
            let mut term = self.term.lock();
            term.resize(TermSizeShim {
                cols: cols as usize,
                rows: rows as usize,
            });
        }
        if let Ok(mut s) = self.size.lock() {
            s.num_cols = cols;
            s.num_lines = rows;
        }
        Ok(())
    }

    /// Whether the child is still running: [`SupervisedChild::is_alive`].
    pub fn is_alive(&self) -> bool {
        self.process.is_alive()
    }

    /// The child's exit outcome once it has exited: [`SupervisedChild::exit_outcome`].
    pub fn exit_outcome(&self) -> Option<ExitOutcome> {
        self.process.exit_outcome()
    }

    /// Whether the PTY reader has seen EOF (the child's output stream ended). A hint for the framer;
    /// [`Self::is_alive`] is authoritative for process liveness.
    pub fn output_ended(&self) -> bool {
        self.reader_done.load(Ordering::Acquire)
    }

    /// The child's OS process id, if known.
    pub fn pid(&self) -> Option<u32> {
        self.process.pid()
    }

    /// Terminate and reap the child and its tree: [`SupervisedChild::kill`].
    pub fn kill(&self) -> io::Result<()> {
        self.process.kill()
    }

    /// End the session so that every byte its process wrote has reached the `Term` (R4): kill the
    /// process tree, close the master, wait up to `wait` for the reader's end-of-file, then join
    /// the reader. Through `&self`, because the state's `Arc` is not the last one while a window
    /// streams the session. A second call does nothing; [`Drop`] calls it.
    ///
    /// The master must close *before* the join. On Unix the reader sees end-of-file as soon as the
    /// child's side of the PTY is gone, so the order never mattered there. On ConPTY it sees it
    /// only when the pseudoconsole is closed — `conhost` keeps the output pipe open after the child
    /// exits — and dropping the master is what closes it (the slave was dropped at spawn). Joining
    /// first waited forever. The reader stays running meanwhile, which matters too: before
    /// Windows 11 24H2 `ClosePseudoConsole` blocks until pending output is drained.
    ///
    /// When `wait` passes without end-of-file (a process outside the killed tree holds the
    /// terminal open), one warning is logged and the reader is left to end by itself.
    pub fn teardown(&self, wait: Duration) {
        if self.torn_down.swap(true, Ordering::AcqRel) {
            return;
        }
        let _ = self.kill();
        drop(self.master.lock().ok().and_then(|mut master| master.take()));
        let deadline = std::time::Instant::now() + wait;
        while !self.output_ended() {
            if std::time::Instant::now() >= deadline {
                tracing::warn!(
                    session = %self.id.0,
                    ?wait,
                    "the terminal's output did not end after the stop; keeping what was read"
                );
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if let Some(handle) = self.reader.lock().ok().and_then(|mut reader| reader.take()) {
            let _ = handle.join();
        }
    }
}

impl Drop for PtySession {
    fn drop(&mut self) {
        // Best-effort teardown: kill the child, close the master, then join the reader so no thread
        // outlives the session (bounded: see `teardown`).
        self.teardown(TEARDOWN_WAIT);
    }
}

/// `Term::resize` takes any `Dimensions`; this is the resize-time shim (distinct from the
/// construction-time `TermDimensions` only to keep call sites obvious).
struct TermSizeShim {
    cols: usize,
    rows: usize,
}

impl Dimensions for TermSizeShim {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

#[cfg(test)]
mod container_git_tests {
    use super::*;
    use std::path::Path;

    /// The state directory of a container daemon (`ssh::argv::CONTAINER_DATA_DIR`, K2b: container-only).
    const DATA: &str = "/var/lib/micold-ai-ide";
    const EXE: &str = "/home/node/.micold/remote/0.18.0-x/micold-daemon";
    use micold_core::platform::daemon_config::Kind;

    fn set(edits: &[EnvEdit]) -> std::collections::BTreeMap<String, String> {
        edits
            .iter()
            .filter_map(|e| match e {
                EnvEdit::Set(k, v) => Some((
                    k.to_string_lossy().into_owned(),
                    v.to_string_lossy().into_owned(),
                )),
                EnvEdit::Remove(_) => None,
            })
            .collect()
    }

    const SHARED: &str = "/run/micold/secrets/gitconfig";

    fn facts(kind: Option<Kind>, file: Option<&'static str>) -> GitFacts<'static> {
        GitFacts {
            kind,
            config_file: file.map(Path::new),
        }
    }

    fn global(git: &GitFacts<'_>) -> Option<String> {
        set(&container_git_edits(git)).remove("GIT_CONFIG_GLOBAL")
    }

    #[test]
    fn a_container_or_pod_session_reads_the_configured_git_file() {
        for kind in [Kind::Container, Kind::Kubernetes] {
            let git = facts(Some(kind), Some(SHARED));
            assert_eq!(global(&git).as_deref(), Some(SHARED), "{kind:?}");
        }
    }

    #[test]
    fn without_a_git_file_a_session_gets_no_identity_even_if_an_older_copy_is_in_the_state_dir() {
        for kind in [Kind::Container, Kind::Kubernetes] {
            assert_eq!(global(&facts(Some(kind), None)), None, "{kind:?}");
        }
    }

    #[test]
    fn host_ssh_and_a_daemon_with_no_file_get_nothing_whatever_the_data_dir() {
        for kind in [None, Some(Kind::Host), Some(Kind::Ssh)] {
            assert!(container_git_edits(&facts(kind, Some(SHARED))).is_empty());
        }
    }

    #[test]
    fn env_hygiene_wires_the_git_file_into_every_spawn_whatever_the_data_dir() {
        let wire = |kind, data_dir| {
            set(&env_hygiene_with(
                &std::process::Command::new("true"),
                data_dir,
                facts(kind, Some(SHARED)),
                false,
            ))
        };
        // The start path that passes no `MICOLD_DATA_DIR` (SSH-started) and the one that does.
        for data_dir in [None, Some(DATA)] {
            let env = wire(Some(Kind::Container), data_dir);
            assert_eq!(env["GIT_CONFIG_GLOBAL"], SHARED, "{data_dir:?}");
        }
        assert!(!wire(Some(Kind::Host), Some(DATA)).contains_key("GIT_CONFIG_GLOBAL"));
    }

    #[test]
    fn a_container_session_gets_a_utf8_locale_and_a_host_session_does_not() {
        let lang = |data_dir, inherited| {
            set(&env_hygiene_with(
                &std::process::Command::new("true"),
                data_dir,
                GitFacts::default(),
                inherited,
            ))
            .get("LANG")
            .cloned()
        };
        assert_eq!(lang(Some(DATA), false).as_deref(), Some("C.UTF-8"));
        assert_eq!(lang(Some(DATA), true), None, "an inherited LANG is kept");
        assert_eq!(lang(None, false), None);
        assert_eq!(lang(Some("/x"), false), None);
    }

    /// #1527, FR-039: the container signal is the configuration file's `data_dir`; `session.env` is
    /// applied after the hygiene edits and beats the default `LANG`; `TZ` is left alone. Driven with
    /// explicit facts, so neither the test process's `LANG` nor the installed settings matter.
    #[test]
    fn a_container_data_dir_sets_lang_and_leaves_tz_and_session_env_to_win() {
        let mut cmd = CommandBuilder::new("true");
        cmd.env("TZ", "Europe/Berlin");
        let edits = env_hygiene_with(&cmd, Some(DATA), GitFacts::default(), false);
        assert!(
            !edits
                .iter()
                .any(|e| matches!(e, EnvEdit::Remove(k) if k == "TZ")),
            "TZ is removed from a session"
        );
        assert_eq!(set(&edits).get("LANG").map(String::as_str), Some("C.UTF-8"));

        // The session's own variables follow the hygiene edits, as in `spawn_shell`/`spawn_ai_cli`.
        for edit in edits {
            match edit {
                EnvEdit::Set(key, value) => cmd.env(key, value),
                EnvEdit::Remove(key) => cmd.env_remove(key),
            }
        }
        cmd.env("LANG", "de_DE.UTF-8");
        assert_eq!(
            cmd.get_env("LANG").and_then(|v| v.to_str()),
            Some("de_DE.UTF-8")
        );
        assert_eq!(
            cmd.get_env("TZ").and_then(|v| v.to_str()),
            Some("Europe/Berlin")
        );
    }

    #[test]
    fn a_helper_path_with_a_space_is_one_shell_word() {
        assert_eq!(shell_word("/a b/it's"), r"'/a b/it'\''s'");
        assert_eq!(shell_word(EXE), EXE);
    }
}

#[cfg(all(test, unix))]
mod tests {
    #[test]
    fn a_spawned_command_does_not_inherit_the_daemons_data_dir_variable() {
        let mut cmd = std::process::Command::new("true");
        micold_core::platform::process::no_window(&mut cmd);
        cmd.env(
            micold_core::platform::paths::DATA_DIR_ENV,
            "/var/lib/micold-ai-ide",
        );
        super::apply_env_hygiene(&mut cmd);
        let value = cmd
            .get_envs()
            .find(|(k, _)| *k == std::ffi::OsStr::new(micold_core::platform::paths::DATA_DIR_ENV))
            .map(|(_, v)| v);
        assert_eq!(value, Some(None), "removed, not merely unset");
    }

    use super::*;
    use std::time::{Duration, Instant};

    /// A `sh -c "<script>"` command builder for a real, short-lived child.
    fn sh(script: &str) -> CommandBuilder {
        let mut cmd = CommandBuilder::new("sh");
        cmd.arg("-c");
        cmd.arg(script);
        cmd
    }

    /// Poll `exit_outcome` until the child is reaped (bounded), returning the classification.
    fn wait_for_exit(session: &PtySession) -> ExitOutcome {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(outcome) = session.exit_outcome() {
                return outcome;
            }
            assert!(Instant::now() < deadline, "child did not exit in time");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_zero_exit_is_classified_clean() {
        let s = PtySession::spawn(SessionId::new(), sh("exit 0"), 100, None).unwrap();
        assert_eq!(wait_for_exit(&s), ExitOutcome::Clean);
    }

    #[test]
    fn a_nonzero_exit_is_classified_crashed_and_keeps_the_status() {
        let s = PtySession::spawn(SessionId::new(), sh("exit 3"), 100, None).unwrap();
        // The status, not just the classification: it is the only place the give-up reason can come
        // from, and it is gone the moment this cache drops it (BUG-017).
        assert_eq!(wait_for_exit(&s), ExitOutcome::crashed("exit status 3"));
    }

    #[test]
    fn a_signalled_child_is_named_by_its_signal() {
        let s = PtySession::spawn(SessionId::new(), sh("kill -KILL $$"), 100, None).unwrap();
        let ExitOutcome::Crashed { how } = wait_for_exit(&s) else {
            panic!("a signalled child is not a clean exit");
        };
        // `portable_pty` gives the signal's *description*, not its `SIG…` name — a `kill -KILL`
        // reads `killed by Killed`. Asserting the prefix rather than that exact word keeps
        // this from depending on libc's wording, while still failing if the signal is reduced to
        // the code 1 the same child also reports (which is what `exit status 1` would say).
        assert!(
            how.starts_with("killed by ") && !how.contains("exit status"),
            "a signal reported as a bare code reads as an ordinary failure; got {how:?}"
        );
    }

    #[test]
    fn a_live_child_has_no_exit_outcome_yet() {
        let s = PtySession::spawn(SessionId::new(), sh("sleep 5"), 100, None).unwrap();
        assert!(s.is_alive());
        assert_eq!(s.exit_outcome(), None);
        let _ = s.kill();
    }

    #[test]
    fn the_first_seen_outcome_is_cached_and_stable() {
        let s = PtySession::spawn(SessionId::new(), sh("exit 0"), 100, None).unwrap();
        let first = wait_for_exit(&s);
        // Repeated reads never flip the outcome (try_wait only yields the status once).
        assert_eq!(s.exit_outcome(), Some(first.clone()));
        assert_eq!(s.exit_outcome(), Some(ExitOutcome::Clean));
    }

    /// The pid a teardown would signal the process group of.
    fn signalled_pid(session: &PtySession) -> Option<u32> {
        session.process.child.lock().unwrap().tree.signal_target()
    }

    /// Teardown reaches a live session's group through the child's own pid — the only handle Unix
    /// offers, and a sound one while the child is unreaped, because until then the kernel cannot
    /// give that pid to anything else.
    #[test]
    fn a_live_child_is_signalled_through_its_own_pid() {
        let s = PtySession::spawn(SessionId::new(), sh("sleep 5"), 100, None).unwrap();
        assert!(s.is_alive());
        assert_eq!(signalled_pid(&s), s.pid());
        let _ = s.kill();
    }

    /// #2775 (FR-016): a session's PTY child is the OOM killer's first choice over the daemon, so a
    /// session that outgrows its memory limit loses its own process, not the daemon.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_session_is_preferred_over_the_daemon_by_the_oom_killer() {
        use crate::platform::os::read_oom_score_adj;
        let s = PtySession::spawn(SessionId::new(), sh("sleep 5"), 100, None).unwrap();
        let pid = s.pid().expect("a spawned session has a pid").to_string();
        let session = read_oom_score_adj(&pid).expect("the session's oom_score_adj");
        let daemon = read_oom_score_adj("self").expect("the daemon's oom_score_adj");
        let _ = s.kill();
        assert!(
            session > daemon || session == 1000,
            "the session ({session}) must outrank the daemon ({daemon}) for the OOM killer"
        );
    }

    /// A liveness check that sees the child exited must not reap it: reaping is what frees the pid,
    /// and the pid is the only way teardown can still reach the child's group — the descendants it
    /// left running. Unreaped, the child is a zombie holding that pid, so no other process can be
    /// given it and signalling through it stays sound until teardown reaps.
    #[test]
    fn a_child_seen_exited_by_a_liveness_check_keeps_its_pid_until_teardown() {
        let s = PtySession::spawn(SessionId::new(), sh("exit 0"), 100, None).unwrap();
        wait_for_exit(&s);
        assert!(!s.is_alive(), "a later liveness check still sees the exit");
        assert_eq!(signalled_pid(&s), s.pid());
    }

    /// Once teardown has reaped the child, its pid belongs to the kernel again and can be handed to
    /// an unrelated process — which, as a group leader, would have its whole group `SIGKILL`ed by the
    /// session's drop, which kills again. So nothing may be left to signal.
    ///
    /// Reuse itself cannot be provoked here: pids are allocated cyclically up to `pid_max`, and
    /// forcing a particular one needs `CAP_SYS_ADMIN` in a pid namespace. What this pins is the
    /// precondition — no pid is retained past the reap — without which reuse is only a matter of load.
    #[test]
    fn a_child_reaped_by_kill_leaves_no_pid_to_signal() {
        let s = PtySession::spawn(SessionId::new(), sh("sleep 300"), 100, None).unwrap();
        s.kill().unwrap();
        assert_eq!(signalled_pid(&s), None);
    }

    /// Every session close is a `kill()` and then the session's drop, which kills again — by then
    /// on a reaped child. `portable-pty`'s Unix `Child::kill` sends `SIGHUP` to the pid without
    /// checking for that, so it must not be reached: the pid may already be someone else's. Unreused,
    /// the stray signal fails with `ESRCH`, which is what this can see.
    #[test]
    fn a_second_kill_signals_nothing_through_the_reaped_pid() {
        let s = PtySession::spawn(SessionId::new(), sh("sleep 300"), 100, None).unwrap();
        s.kill().unwrap();
        s.kill().unwrap();
    }

    /// Spawn `sh -c "<script>"` after substituting `{pidfile}` with a file the script writes a
    /// grandchild's pid to; return the session and that pid once it has been recorded.
    fn spawn_with_grandchild(script: &str) -> (PtySession, i32, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let pidfile = dir.path().join("grandchild.pid");
        let script = script.replace("{pidfile}", &pidfile.display().to_string());
        let session = PtySession::spawn(SessionId::new(), sh(&script), 100, None).unwrap();

        // Read the grandchild pid once the shell has recorded it.
        let deadline = Instant::now() + Duration::from_secs(10);
        let grandchild: i32 = loop {
            if let Ok(text) = std::fs::read_to_string(&pidfile) {
                if let Ok(pid) = text.trim().parse::<i32>() {
                    break pid;
                }
            }
            assert!(Instant::now() < deadline, "grandchild pid never recorded");
            std::thread::sleep(Duration::from_millis(20));
        };
        (session, grandchild, dir)
    }

    /// Whether a process with `pid` is running (a zombie has ended).
    fn exists(pid: i32) -> bool {
        micold_core::platform::process::pid_is_running(pid)
    }

    /// Wait (bounded — reparenting + reaping is not instantaneous) for `pid` to be gone.
    fn assert_gone(pid: i32, what: &str) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while exists(pid) {
            assert!(Instant::now() < deadline, "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// FR-036 / T061: tearing down a session reaps its whole process group, not just the direct
    /// child — a backgrounded grandchild must not orphan.
    #[test]
    fn kill_reaps_the_whole_process_group() {
        // sh backgrounds a `sleep` (a grandchild in the same process group), records its pid, then
        // waits. Killing the group must take the grandchild with it.
        let (session, grandchild, _dir) =
            spawn_with_grandchild("sleep 300 & echo $! > {pidfile} ; wait");
        assert!(
            exists(grandchild),
            "grandchild should be alive before teardown"
        );

        session.kill().unwrap();

        assert_gone(grandchild, "grandchild survived the process-group teardown");
    }

    /// FR-036, and parity with Windows (Principle VI): a grandchild still running after the child
    /// exited *on its own* — and after supervision has noticed the exit — is ended at teardown too.
    /// A Windows job holds it regardless of the child; on Unix the group is reachable only through
    /// the child's pid, which a liveness check that reaped would give up.
    ///
    /// The grandchild ignores `SIGHUP`, as anything started under `nohup` does. One that does not is
    /// already gone by teardown: a session leader's exit hangs up its terminal, and the kernel sends
    /// `SIGHUP` to the terminal's foreground group — which, with no job control, is the whole group.
    #[test]
    fn a_grandchild_outliving_its_exited_parent_dies_at_teardown() {
        // The grandchild records its own pid once it ignores SIGHUP, and the child exits only after
        // that: the child leads the session, so its exit hangs up the terminal, and a grandchild
        // not yet past its `trap` died of it (seen on macOS).
        let (session, grandchild, _dir) = spawn_with_grandchild(
            "sh -c 'trap \"\" HUP; echo $$ > {pidfile}; exec sleep 300' & \
             until [ -s {pidfile} ]; do sleep 0.01; done; exit 0",
        );
        assert_eq!(wait_for_exit(&session), ExitOutcome::Clean);
        assert!(
            exists(grandchild),
            "the grandchild outlives its parent's exit"
        );

        session.kill().unwrap();

        assert_gone(
            grandchild,
            "grandchild of an exited child survived teardown",
        );
    }
}

#[cfg(test)]
mod config_git_tests {
    use super::*;
    use std::path::Path;

    const EXE: &str = "/usr/bin/micold-daemon";

    fn set(edits: &[EnvEdit]) -> std::collections::BTreeMap<String, String> {
        edits
            .iter()
            .filter_map(|e| match e {
                EnvEdit::Set(k, v) => Some((
                    k.to_string_lossy().into_owned(),
                    v.to_string_lossy().into_owned(),
                )),
                EnvEdit::Remove(_) => None,
            })
            .collect()
    }

    /// The edits of a daemon whose file has kind `kind` and `tokens` tokens, plus `git` lines.
    fn edits(kind: &str, tokens: usize, git: &str) -> (tempfile::TempDir, Vec<EnvEdit>) {
        edits_with(kind, tokens, git, |_| {})
    }

    /// [`edits`] with `patch` applied to the daemon settings first.
    fn edits_with(
        kind: &str,
        tokens: usize,
        git: &str,
        patch: impl FnOnce(&mut crate::platform::settings::DaemonSettings),
    ) -> (tempfile::TempDir, Vec<EnvEdit>) {
        let dir = tempfile::tempdir().unwrap();
        let mut text = format!("schema = 1\n[daemon]\nname = \"t\"\nkind = \"{kind}\"\n");
        if kind == "container" || kind == "kubernetes" {
            text.push_str("image = \"img\"\n[listen]\ntcp = \"127.0.0.1:7000\"\n");
            let client = dir.path().join("client");
            std::fs::write(&client, "x").unwrap();
            #[cfg(unix)]
            std::fs::set_permissions(&client, std::os::unix::fs::PermissionsExt::from_mode(0o600))
                .unwrap();
            text.push_str(&format!(
                "[auth]\nclient_token_file = '{}/client'\n",
                dir.path().display()
            ));
        }
        text.push_str(&format!("[git]\n{git}\n"));
        for i in 0..tokens {
            text.push_str(&format!(
                "[[github.tokens]]\nname = \"t{i}\"\ntoken_file = '{}/t{i}'\n",
                dir.path().display()
            ));
        }
        let file = dir.path().join("daemon.toml");
        std::fs::write(&file, text).unwrap();
        let mut settings = crate::platform::settings::DaemonSettings {
            config_path: Some(file),
            ..Default::default()
        };
        patch(&mut settings);
        // The probe asks git from the temp dir, not the checkout whose own config may name an author.
        let edits = config_git_edits(&settings, Some(Path::new(EXE)), Some(dir.path()));
        (dir, edits)
    }

    /// #2248: a session with no work order in a sandbox never invents an author, and is told where
    /// it fails when no identity resolves (pod path 2); a shared copy resolves one.
    #[test]
    fn a_sandbox_session_without_an_identity_is_told_and_one_with_a_shared_copy_is_not() {
        let home = tempfile::tempdir().unwrap();
        let (_dir, bare) = edits_with("container", 0, "", |s| {
            s.kind = Some(micold_core::platform::daemon_config::Kind::Container);
            s.home = Some(home.path().to_path_buf());
        });
        let env = set(&bare);
        assert!(env.values().any(|v| v == "user.useConfigOnly"), "{env:?}");
        assert_eq!(
            env.get(crate::access::git_identity::MISSING_ENV)
                .map(String::as_str),
            Some(crate::access::git_identity::MISSING_MESSAGE)
        );
        let copy = home.path().join("shared.gitconfig");
        std::fs::write(&copy, "[user]\n\tname = S\n\temail = s@e.test\n").unwrap();
        let (_dir, shared) = edits_with("container", 0, "", |s| {
            s.kind = Some(micold_core::platform::daemon_config::Kind::Container);
            s.home = Some(home.path().to_path_buf());
            s.git_config_file = Some(copy.clone());
        });
        assert!(!set(&shared).contains_key(crate::access::git_identity::MISSING_ENV));
    }

    /// #2248: a host daemon with no token leaves the user's git alone, notice included.
    #[test]
    fn a_host_session_with_no_token_gets_no_identity_notice() {
        let (_dir, host) = edits("host", 0, "");
        assert!(host.is_empty(), "{host:?}");
    }

    /// #2061 M5d2: a host daemon with no `[[github.tokens]]` gets the git helper for github.com in
    /// its sessions once a web client stored a token and turned the opt-in on, and not before.
    #[test]
    fn a_stored_github_token_adds_the_git_helper_only_while_the_opt_in_is_on() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("daemon.toml");
        std::fs::write(
            &file,
            format!(
                "schema = 1\n[daemon]\nname = \"t\"\nkind = \"host\"\ndata_dir = '{}'\n",
                dir.path().display()
            ),
        )
        .unwrap();
        let settings = crate::platform::settings::DaemonSettings {
            config_path: Some(file),
            ..Default::default()
        };
        let tokens = micold_core::trackers::github_tokens::dir_in(dir.path());
        micold_core::trackers::github_tokens::save_token(&tokens, Some("github_pat_x")).unwrap();
        assert!(config_git_edits(&settings, Some(Path::new(EXE)), None).is_empty());

        micold_core::trackers::github_tokens::set_enabled(&tokens, true).unwrap();
        let env = set(&config_git_edits(&settings, Some(Path::new(EXE)), None));
        let values: Vec<&String> = env
            .iter()
            .filter(|(k, _)| k.starts_with("GIT_CONFIG_VALUE_"))
            .map(|(_, v)| v)
            .collect();
        assert!(
            values
                .iter()
                .any(|v| **v == format!("!{EXE} git-credential")),
            "{env:?}"
        );
        assert!(env.values().all(|v| !v.contains("github_pat_x")), "{env:?}");
    }

    /// #1536, I16-3: `config_extra_edits` with a configuration file of `kind` carrying an SSH key, a
    /// CA file and a session file; returns the dir (the home is `home` in it) and the edits.
    fn extra_edits(kind: &str) -> (tempfile::TempDir, Vec<EnvEdit>) {
        extra_edits_with_home(kind, true)
    }

    /// As `extra_edits`; `set_home` false leaves `DaemonSettings::home` unset (the `HOME` fallback).
    fn extra_edits_with_home(kind: &str, set_home: bool) -> (tempfile::TempDir, Vec<EnvEdit>) {
        let dir = tempfile::tempdir().unwrap();
        let p = |name: &str, mode: u32| {
            let path = dir.path().join(name);
            std::fs::write(&path, "x").unwrap();
            #[cfg(unix)]
            std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(mode))
                .unwrap();
            path.display().to_string()
        };
        let (key, hosts, ca, src, client) = (
            p("id", 0o600),
            p("known", 0o644),
            p("ca.pem", 0o644),
            p("npmrc", 0o600),
            p("client", 0o600),
        );
        let text = format!(
            "schema = 1\n[daemon]\nname = \"t\"\nkind = \"{kind}\"\nimage = \"img\"\n\
             [listen]\ntcp = \"127.0.0.1:7000\"\n[auth]\nclient_token_file = '{client}'\n\
             [git]\nssh_key_file = '{key}'\nknown_hosts_file = '{hosts}'\n\
             [network]\nca_file = '{ca}'\n\
             [[session.files]]\nfile = '{src}'\nas = \".npmrc\"\n"
        );
        let file = dir.path().join("daemon.toml");
        std::fs::write(&file, text).unwrap();
        let settings = crate::platform::settings::DaemonSettings {
            config_path: Some(file),
            home: set_home.then(|| dir.path().join("home")),
            ..Default::default()
        };
        let edits = config_extra_edits(Vec::new(), &settings);
        (dir, edits)
    }

    #[test]
    fn a_container_and_a_pod_session_carry_the_ssh_command_ca_and_git_config_and_the_session_file()
    {
        for kind in ["container", "kubernetes"] {
            let (dir, edits) = extra_edits(kind);
            let env = set(&edits);
            assert!(
                env["GIT_SSH_COMMAND"].contains("IdentitiesOnly=yes"),
                "{kind}"
            );
            let ca = dir.path().join("ca.pem");
            for name in crate::sessions::session_extras::CA_VARIABLES {
                assert_eq!(env[name], ca.to_string_lossy(), "{kind} {name}");
            }
            // No signing key: signing is switched off through the GIT_CONFIG block.
            assert_eq!(env["GIT_CONFIG_COUNT"], "2", "{kind}");
            assert_eq!(env["GIT_CONFIG_KEY_0"], "commit.gpgsign", "{kind}");
            assert_eq!(env["GIT_CONFIG_VALUE_1"], "false", "{kind}");
            assert_eq!(
                std::fs::read_to_string(dir.path().join("home/.npmrc")).unwrap(),
                "x",
                "{kind}: the session file was not delivered"
            );
        }
    }

    /// I16-16: with no `home` setting the session files land under the daemon's `HOME`.
    #[test]
    fn session_files_fall_back_to_the_daemons_home_variable() {
        static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::env::var_os("HOME");
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("env-home");
        std::fs::create_dir_all(&home).unwrap();
        std::env::set_var("HOME", &home);
        let _ = extra_edits_with_home("container", false);
        match saved {
            Some(v) => std::env::set_var("HOME", v),
            None => std::env::remove_var("HOME"),
        }
        assert_eq!(std::fs::read_to_string(home.join(".npmrc")).unwrap(), "x");
    }

    #[test]
    fn a_host_daemon_with_no_token_leaves_the_sessions_git_untouched() {
        assert!(edits("host", 0, "").1.is_empty());
    }

    #[test]
    fn a_host_daemon_with_a_token_resets_adds_its_helper_and_names_the_file() {
        let (dir, edits) = edits("host", 1, "");
        let env = set(&edits);
        // Only the token forge's list is reset: the session's helpers for other hosts keep working.
        assert_eq!(
            env["GIT_CONFIG_KEY_0"],
            "credential.https://github.com.helper"
        );
        assert_eq!(env["GIT_CONFIG_VALUE_0"], "");
        assert_eq!(env["GIT_CONFIG_VALUE_1"], format!("!{EXE} git-credential"));
        assert_eq!(
            env["MICOLD_DAEMON_CONFIG"],
            dir.path().join("daemon.toml").to_string_lossy()
        );
        // The host's own helpers stay available to ours as the fallback.
        assert!(!env.contains_key("GIT_TERMINAL_PROMPT"));
    }

    #[test]
    fn a_sandbox_clears_inherited_helpers_with_or_without_a_token() {
        for tokens in [0, 1] {
            let env = set(&edits("container", tokens, "").1);
            assert_eq!(env["GIT_CONFIG_KEY_0"], "credential.helper", "{tokens}");
            assert_eq!(env["GIT_CONFIG_VALUE_0"], "");
            assert_eq!(env["GIT_TERMINAL_PROMPT"], "0");
            assert!(!env.contains_key("MICOLD_GIT_FALLBACK_HELPERS"));
        }
    }

    #[test]
    fn the_git_table_overrides_isolation_and_the_rewrite() {
        let env = set(&edits(
            "host",
            1,
            "isolate_host_helpers = true\nssh_to_https = false",
        )
        .1);
        assert_eq!(env["GIT_TERMINAL_PROMPT"], "0");
        assert!(!env.values().any(|v| v == "git@github.com:"));
        let env = set(&edits("host", 1, "").1);
        assert!(env.values().any(|v| v == "git@github.com:"));
    }

    #[test]
    fn a_daemon_without_a_file_adds_nothing() {
        let settings = crate::platform::settings::DaemonSettings::default();
        assert!(config_git_edits(&settings, Some(Path::new(EXE)), None).is_empty());
    }
}
