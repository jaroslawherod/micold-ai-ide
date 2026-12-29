//! Terminal / process boundary (FR-012–015, FR-019, FR-021/022).
//!
//! Isolates PTY + AI-CLI spawning from the pure core so session lifecycle and per-session
//! output routing are unit-testable without spawning processes (Constitution Principle I,
//! analyze finding C1). The real `portable-pty` + `alacritty_terminal` impl is daemon-side; the VT
//! grid is NOT part of this core seam. *Which* CLI a spec launches is the spec's own
//! [`LaunchSpec::provider`] since feature 026 — this module names no provider type. Contracts:
//! `terminal-backend-trait.md`, and the per-provider profiles in `contracts/`.

use crate::sessions::session::AiCli;
use std::io;
use std::path::PathBuf;
use uuid::Uuid;

/// Whether to start a fresh session or resume an existing one (research R6). Each provider spells
/// the two out in its own [`crate::sessions::provider::AiCliProvider::launch_args`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchMode {
    /// A brand-new session, under an id the application owns.
    Fresh,
    /// Restore/restart an existing session by its id — never "the most recent one here".
    Resume,
}

/// Everything the backend needs to launch a session's AI CLI (the provider profile in
/// `contracts/`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchSpec {
    /// Process cwd — the worktree directory; scopes the session (research R6).
    pub cwd: PathBuf,
    /// The session UUID (`--session-id` value, and the key a minting provider binds its
    /// conversation to).
    pub session_id: Uuid,
    /// The conversation a [`LaunchMode::Resume`] continues (`--resume` value, #943 FR-020): filled
    /// from `Session::resume_handle()`.
    pub resume_handle: Uuid,
    /// Which AI CLI to launch (feature 026, FR-007) — taken from the session's own record, never
    /// re-derived. Without this field the seam does not reach the spawn at all: the argument
    /// builder below had no way to be told, so it named one provider and every session got that
    /// one's argv.
    pub provider: AiCli,
    /// Fresh vs resume.
    pub mode: LaunchMode,
    /// Extra environment (e.g. `TERM=xterm-256color`).
    pub env: Vec<(String, String)>,
    /// The session's model choice (#943 FR-017), launched as the provider's
    /// [`model_args`](crate::sessions::provider::AiCliProvider::model_args).
    pub model: crate::sessions::structured::model::ModelChoice,
    /// The **effective** effort level at this launch (#1554 FR-010, FR-010a, research R3): the
    /// session's choice when the model is not known not to take it, else `None`, launched as the
    /// provider's [`effort_args`](crate::sessions::provider::AiCliProvider::effort_args) after the model.
    pub effort: Option<crate::sessions::structured::effort::EffortLevel>,
    /// The configured `[[ai.cli]].args` for this CLI (#1532, contract row `args`), appended after
    /// the provider's own launch args and `model_args`/`effort_args`, and before the tool-server
    /// binding the caller adds afterward — additions, never a replacement.
    pub cli_args: Vec<String>,
    /// The digest of the flow the session runs by (#3060), when it has one. It adds no argument here:
    /// what the flow asks for stands among those the daemon puts behind these.
    pub flow: Option<String>,
}

/// Build the AI CLI argument vector for a launch spec. Pure, so the fresh/resume flag choice is
/// unit-testable without spawning (FR-013, FR-021).
///
/// Driven by `spec.provider` through the registry, so the argument shape lives in one place behind
/// the provider seam (FR-024, feature 026 FR-020). It used to be called `claude_args` and ignore
/// the spec entirely — the rename is the point, not decoration: a function named for one CLI is a
/// decision, and this one is now the session's.
pub fn launch_args(spec: &LaunchSpec) -> Vec<String> {
    let provider = spec.provider.provider();
    let id = match spec.mode {
        LaunchMode::Fresh => spec.session_id,
        LaunchMode::Resume => spec.resume_handle,
    };
    let mut args = provider.launch_args_in(provider.config_dir().as_deref(), id, spec.mode);
    args.extend(provider.model_args(&spec.model));
    args.extend(provider.effort_args(spec.effort.as_ref()));
    args.extend(spec.cli_args.iter().cloned());
    args
}

/// Resolve the platform's default interactive shell command (feature 010, research R3;
/// contracts/shell-process.md). Pure and argument-driven — the impure `std::env::var("SHELL")`
/// read happens at the call site, not here, so this is testable
/// under `--no-default-features` without touching process env. An empty env value is treated
/// the same as absent (the convention every `AiCliProvider::config_dir` follows).
pub fn default_shell_command(shell_env: Option<&str>) -> String {
    shell_env
        .filter(|s| !s.is_empty())
        .unwrap_or("/bin/sh")
        .to_string()
}

impl crate::sessions::path_insert::ShellKind {
    /// The shell kind of a terminal's shell command (feature 487, research R2), by the file name
    /// of the program. A name that is not recognised is [`ShellKind::Posix`] on Unix and
    /// [`ShellKind::Cmd`] on Windows, the platform's default shell.
    ///
    /// [`ShellKind::Posix`]: crate::sessions::path_insert::ShellKind::Posix
    /// [`ShellKind::Cmd`]: crate::sessions::path_insert::ShellKind::Cmd
    pub fn detect(shell_command: &str) -> Self {
        use crate::sessions::path_insert::ShellKind;
        let program = shell_command
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(shell_command)
            .to_ascii_lowercase();
        let program = program.strip_suffix(".exe").unwrap_or(&program);
        match program {
            "bash" | "zsh" => ShellKind::Bash,
            "sh" | "dash" | "ash" | "ksh" | "mksh" => ShellKind::Posix,
            "fish" => ShellKind::Fish,
            "pwsh" | "powershell" => ShellKind::PowerShell,
            "cmd" => ShellKind::Cmd,
            _ => ShellKind::Posix,
        }
    }
}

/// A live handle to one running session's terminal. `Send` so its reader can live on a worker
/// thread (research R4).
pub trait TerminalHandle: Send {
    /// Deliver keystrokes to the PTY writer (FR-014).
    fn write_input(&mut self, bytes: &[u8]) -> io::Result<()>;
    /// Resize the PTY to `rows`×`cols`.
    fn resize(&mut self, rows: u16, cols: u16) -> io::Result<()>;
    /// Terminate and reap the child process (FR-015a).
    fn kill(&mut self) -> io::Result<()>;
}

/// Spawns a session's AI CLI. The real impl wraps `portable-pty` (daemon-side); the fake records
/// specs for assertions.
pub trait TerminalBackend {
    /// Launch per `spec`, returning a live handle.
    fn spawn(&self, spec: LaunchSpec) -> io::Result<Box<dyn TerminalHandle>>;
}

// NOTE: the pure `SessionRouter` byte-routing seam was removed with the W3 migration (T030): the
// daemon now owns a real per-session `alacritty_terminal::Term`, so per-session isolation is a
// property of separate `Term` instances, covered end-to-end by the daemon's `session_isolation`
// integration test rather than an in-memory byte-buffer approximation.

// ---------------------------------------------------------------------------------------
// In-memory fake for tests (public so `tests/` can share it). No real process.
// ---------------------------------------------------------------------------------------

use std::sync::{Arc, Mutex};

/// Records launches for assertions and hands back a [`FakeHandle`] (contract).
#[derive(Debug, Default)]
pub struct FakeTerminalBackend {
    specs: std::cell::RefCell<Vec<LaunchSpec>>,
}

impl FakeTerminalBackend {
    /// A fresh fake backend.
    pub fn new() -> Self {
        Self::default()
    }

    /// All launch specs seen, in order.
    pub fn specs(&self) -> Vec<LaunchSpec> {
        self.specs.borrow().clone()
    }

    /// The most recent launch spec, if any.
    pub fn last_spec(&self) -> Option<LaunchSpec> {
        self.specs.borrow().last().cloned()
    }
}

impl TerminalBackend for FakeTerminalBackend {
    fn spawn(&self, spec: LaunchSpec) -> io::Result<Box<dyn TerminalHandle>> {
        self.specs.borrow_mut().push(spec);
        Ok(Box::new(FakeHandle::default()))
    }
}

/// Records writes/resizes/kills for a fake session (Send via `Arc<Mutex<_>>`).
#[derive(Debug, Clone, Default)]
pub struct FakeHandle {
    /// Bytes written via `write_input`.
    pub written: Arc<Mutex<Vec<u8>>>,
    /// Last `(rows, cols)` resize.
    pub last_resize: Arc<Mutex<Option<(u16, u16)>>>,
    /// Whether `kill` was called.
    pub killed: Arc<Mutex<bool>>,
}

impl TerminalHandle for FakeHandle {
    fn write_input(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.written.lock().unwrap().extend_from_slice(bytes);
        Ok(())
    }
    fn resize(&mut self, rows: u16, cols: u16) -> io::Result<()> {
        *self.last_resize.lock().unwrap() = Some((rows, cols));
        Ok(())
    }
    fn kill(&mut self) -> io::Result<()> {
        *self.killed.lock().unwrap() = true;
        Ok(())
    }
}

#[cfg(test)]
mod shell_kind_tests {
    use crate::sessions::path_insert::ShellKind;

    #[test]
    fn a_shell_is_known_by_the_file_name_of_its_program() {
        for (cmd, kind) in [
            ("/bin/bash", ShellKind::Bash),
            ("/usr/bin/zsh", ShellKind::Bash),
            ("/bin/sh", ShellKind::Posix),
            ("/usr/bin/dash", ShellKind::Posix),
            ("/usr/local/bin/fish", ShellKind::Fish),
            ("pwsh", ShellKind::PowerShell),
            (
                "C:\\Program Files\\PowerShell\\7\\pwsh.exe",
                ShellKind::PowerShell,
            ),
            ("powershell.exe", ShellKind::PowerShell),
            ("C:\\Windows\\System32\\cmd.exe", ShellKind::Cmd),
            ("C:\\Git\\bin\\BASH.EXE", ShellKind::Bash),
        ] {
            assert_eq!(ShellKind::detect(cmd), kind, "{cmd}");
        }
    }

    #[test]
    fn an_unknown_shell_is_the_platform_default() {
        let expected = ShellKind::Posix;
        assert_eq!(ShellKind::detect("/opt/weird/nushell-ish"), expected);
        assert_eq!(ShellKind::detect(""), expected);
    }
}

#[cfg(test)]
mod launch_args_tests {
    use super::{launch_args, LaunchMode, LaunchSpec};
    use crate::sessions::session::AiCli;
    use crate::sessions::structured::effort::EffortLevel;
    use uuid::Uuid;

    /// #1554 T011 (FR-012): a stored level reaches only Claude Code's argv; every other CLI's
    /// launch is what it was before the feature.
    #[test]
    fn an_effort_level_adds_nothing_to_another_clis_launch() {
        for which in AiCli::ALL {
            let spec = |effort| LaunchSpec {
                cwd: "/w".into(),
                session_id: Uuid::from_u128(1),
                resume_handle: Uuid::from_u128(1),
                provider: which,
                mode: LaunchMode::Fresh,
                env: Vec::new(),
                model: Default::default(),
                effort,
                cli_args: Vec::new(),
                flow: None,
            };
            let with = launch_args(&spec(Some(EffortLevel::parse("max").unwrap())));
            let without = launch_args(&spec(None));
            match which {
                AiCli::ClaudeCode => assert_eq!(with[with.len() - 2..], ["--effort", "max"]),
                _ => assert_eq!(with, without, "{which:?}"),
            }
        }
    }

    /// Configured `[[ai.cli]].args` land last, after `model_args`/`effort_args`, additions on top
    /// of the provider's own argv (contract row `args`; #1532, T059).
    #[test]
    fn configured_cli_args_are_appended_after_the_providers_own_launch_args() {
        let spec = LaunchSpec {
            cwd: "/w".into(),
            session_id: Uuid::from_u128(1),
            resume_handle: Uuid::from_u128(1),
            provider: AiCli::ClaudeCode,
            mode: LaunchMode::Fresh,
            env: Vec::new(),
            model: Default::default(),
            effort: None,
            cli_args: vec!["--verbose".to_string()],
            flow: None,
        };
        let args = launch_args(&spec);
        assert_eq!(args.last(), Some(&"--verbose".to_string()));
    }
}
