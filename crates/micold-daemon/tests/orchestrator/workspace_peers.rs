//! T035 (#2816, FR-003, research R7): a task's socket answers the processes of the sessions given
//! it and the daemon's own git children, also after they detached; `session-exec` keeps a detached
//! process below its session and changes nothing else about the start.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use micold_core::scoped_credential::SecretToken;
use micold_core::session::{AiCli, SessionId};
use micold_core::terminal::{LaunchMode, LaunchSpec};
use micold_core::work_order::{HandedToken, TaskId};
use micold_daemon::credential_config::task_env;
use micold_daemon::structured::StructuredSession;
use micold_daemon::supervisor::PtySession;
use micold_daemon::task_tokens::{ask, TaskEnv, TaskTokens};

const DAEMON: &str = env!("CARGO_BIN_EXE_micold-daemon");
const OURS: &str = "ghp_token_of_this_session";
const THEIRS: &str = "ghp_token_of_the_other_one";
const NO_ACCESS: &str = "this session has no access to that task";

struct Rig {
    dir: tempfile::TempDir,
    _tokens: TaskTokens,
    ours: TaskEnv,
    theirs: TaskEnv,
}

fn rig() -> Rig {
    micold_daemon::session_exec::install(PathBuf::from(DAEMON));
    let dir = tempfile::tempdir().unwrap();
    let tokens = TaskTokens::new(dir.path().join("tasks"));
    let hold = |task: &str, value: &str| {
        let token = HandedToken::new(task, SecretToken::new(value));
        tokens
            .hold(&TaskId::new(task), "app", Some(&token))
            .unwrap()
    };
    let (ours, theirs) = (hold("ours", OURS), hold("theirs", THEIRS));
    let repo = dir.path().join("repo");
    for args in [
        vec!["init", "-q", repo.to_str().unwrap()],
        vec![
            "-C",
            repo.to_str().unwrap(),
            "remote",
            "add",
            "origin",
            "https://github.com/octo/one.git",
        ],
    ] {
        assert!(std::process::Command::new("git")
            .args(args)
            .status()
            .unwrap()
            .success());
    }
    Rig {
        dir,
        _tokens: tokens,
        ours,
        theirs,
    }
}

impl Rig {
    fn repo(&self) -> PathBuf {
        self.dir.path().join("repo")
    }

    /// A script that asks with git's helper and with what the `gh` shim runs, from a process that
    /// detached twice and outlived its parents, then asks the other session's socket.
    fn script(&self) -> String {
        let at = self.dir.path().display();
        let ask = format!(
            "sleep 0.3; \
             printf 'protocol=https\\nhost=github.com\\npath=octo/one.git\\n\\n' | \
             git credential fill >{at}/git 2>&1; \
             '{DAEMON}' gh-token --cwd \"$PWD\" >{at}/gh 2>&1; \
             MICOLD_TASK_SOCK='{}' '{DAEMON}' gh-token --cwd \"$PWD\" >{at}/other 2>&1; \
             ps -o ppid= -p $$ >{at}/parent; echo done >{at}/done",
            self.theirs.sock.display()
        );
        std::fs::write(self.dir.path().join("ask.sh"), ask).unwrap();
        format!(
            "(setsid sh {at}/ask.sh </dev/null >/dev/null 2>&1 &); echo $$ >{at}/root; sleep 20"
        )
    }

    fn env(&self) -> Vec<(String, String)> {
        let mut env = task_env(
            "https://github.com",
            Path::new(DAEMON),
            &self.ours,
            false,
            None,
        );
        env.push(("HOME".to_owned(), self.dir.path().display().to_string()));
        env.push(("GIT_TERMINAL_PROMPT".to_owned(), "0".to_owned()));
        env
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(name)).unwrap_or_default()
    }

    fn check(&self) {
        let until = Instant::now() + Duration::from_secs(15);
        while self.read("done").is_empty() {
            assert!(
                Instant::now() < until,
                "nothing asked: {:?}",
                self.read("git")
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(
            self.read("parent").trim(),
            self.read("root").trim(),
            "the session adopted the detached process"
        );
        let git = self.read("git");
        assert!(git.contains(&format!("password={OURS}")), "git: {git}");
        assert_eq!(self.read("gh"), format!("{OURS}\ngithub.com\n"));
        let other = self.read("other");
        assert!(other.contains(NO_ACCESS), "{other}");
        assert!(!other.contains("ghp_"), "{other}");
    }
}

#[test]
fn a_detached_git_and_gh_of_a_terminal_session_get_its_own_token() {
    let rig = rig();
    let mut cmd = portable_pty::CommandBuilder::new("sh");
    cmd.args(["-c", &rig.script()]);
    cmd.cwd(rig.repo());
    for (key, value) in rig.env() {
        cmd.env(key, value);
    }
    let session = PtySession::spawn(SessionId::new(), cmd, 100, None).unwrap();
    rig.check();
    let _ = session.kill();
}

fn structured(rig: &Rig, bin: &Path) -> std::io::Result<StructuredSession> {
    let id = SessionId::new();
    let mut env = rig.env();
    let path = std::env::var("PATH").unwrap();
    env.push(("PATH".to_owned(), format!("{}:{path}", bin.display())));
    let spec = LaunchSpec {
        cwd: rig.repo(),
        session_id: id.0,
        resume_handle: id.0,
        provider: AiCli::ClaudeCode,
        mode: LaunchMode::Fresh,
        env,
        model: Default::default(),
        effort: Default::default(),
        cli_args: Vec::new(),
    };
    StructuredSession::spawn(id, &spec, &[], |_| {}, |_| {}, || {})
}

#[test]
fn a_detached_git_and_gh_of_a_structured_session_get_its_own_token() {
    use std::os::unix::fs::PermissionsExt;
    let rig = rig();
    let bin = rig.dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    // Only the CLI is a stand-in: git, the helper and the shim's command are the real ones.
    let cli = bin.join("claude");
    std::fs::write(&cli, format!("#!/bin/sh\n{}\n", rig.script())).unwrap();
    std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
    let session = structured(&rig, &bin).unwrap();
    rig.check();
    let _ = session.kill();
}

/// The daemon is no session: it starts them, and its own process is given no socket.
#[test]
fn a_process_no_session_started_is_refused_and_no_token_is_named() {
    let rig = rig();
    assert_eq!(
        ask(&rig.ours.sock).map(|t| t.expose().to_owned()),
        Err(NO_ACCESS.to_owned())
    );
}

#[test]
fn a_git_child_the_daemon_registered_is_answered() {
    let rig = rig();
    let mut fill = std::process::Command::new("git");
    fill.args(["credential", "fill"])
        .envs(rig.env())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped());
    let mut child = micold_core::socket_peers::spawn(&mut fill).unwrap();
    std::io::Write::write_all(
        &mut child.stdin.take().unwrap(),
        b"protocol=https\nhost=github.com\npath=octo/one.git\n\n",
    )
    .unwrap();
    let out = child.wait_with_output().unwrap();
    let out = String::from_utf8_lossy(&out.stdout);
    assert!(out.contains(&format!("password={OURS}")), "{out}");
}

/// The wrapper starts for any command, so it must not turn a missing CLI into a session that ends.
#[test]
fn a_missing_cli_still_gives_the_spawn_error() {
    let rig = rig();
    let empty = rig.dir.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    let id = SessionId::new();
    let spec = LaunchSpec {
        cwd: rig.repo(),
        session_id: id.0,
        resume_handle: id.0,
        provider: AiCli::ClaudeCode,
        mode: LaunchMode::Fresh,
        env: vec![("PATH".to_owned(), empty.display().to_string())],
        model: Default::default(),
        effort: Default::default(),
        cli_args: Vec::new(),
    };
    let refused = StructuredSession::spawn(id, &spec, &[], |_| {}, |_| {}, || {})
        .err()
        .expect("no claude there");
    assert_eq!(refused.kind(), std::io::ErrorKind::NotFound, "{refused}");
    let mut cmd = portable_pty::CommandBuilder::new("claude");
    cmd.cwd(rig.repo());
    cmd.env("PATH", &empty);
    let refused = PtySession::spawn(id, cmd, 100, None)
        .err()
        .expect("no claude there")
        .to_string();
    assert!(refused.contains("claude"), "{refused}");
}
