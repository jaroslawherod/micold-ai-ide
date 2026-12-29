//! T035 (#2816, FR-003, research R7): a task's socket answers the processes of the sessions given
//! it and the daemon's own git children, also after they detached; `session-exec` keeps a detached
//! process below its session and changes nothing else about the start.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use micold_core::access::scoped_credential::SecretToken;
use micold_core::coordination::work_order::{HandedToken, TaskId};
use micold_core::sessions::session::{AiCli, SessionId};
use micold_core::sessions::terminal::{LaunchMode, LaunchSpec};
use micold_daemon::access::credential_config::task_env;
use micold_daemon::access::task_tokens::{ask, TaskEnv, TaskTokens};
use micold_daemon::sessions::history::Seed;
use micold_daemon::sessions::structured::StructuredSession;
use micold_daemon::sessions::supervision::ExitOutcome;
use micold_daemon::sessions::supervisor::PtySession;
use micold_daemon::sessions::terminal::TerminalColors;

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
    micold_daemon::sessions::session_exec::install(PathBuf::from(DAEMON));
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
    /// `adopter` is the shell's name for the process that is to adopt it.
    fn script(&self, adopter: &str) -> String {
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
            "(setsid sh {at}/ask.sh </dev/null >/dev/null 2>&1 &); echo {adopter} >{at}/root; sleep 20"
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
    cmd.args(["-c", &rig.script("$$")]);
    cmd.cwd(rig.repo());
    for (key, value) in rig.env() {
        cmd.env(key, value);
    }
    let session = PtySession::spawn(SessionId::new(), cmd, 100, None).unwrap();
    rig.check();
    let _ = session.kill();
}

/// Puts `script` where the session looks for its CLI: only the CLI is a stand-in; git, the helper
/// and the shim's command are the real ones.
fn cli(rig: &Rig, script: &str) -> LaunchSpec {
    use std::os::unix::fs::PermissionsExt;
    let bin = rig.dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let cli = bin.join("claude");
    std::fs::write(&cli, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var("PATH").unwrap();
    let mut env = rig.env();
    env.push(("PATH".to_owned(), format!("{}:{path}", bin.display())));
    launch(rig, env)
}

fn launch(rig: &Rig, env: Vec<(String, String)>) -> LaunchSpec {
    let id = SessionId::new();
    LaunchSpec {
        cwd: rig.repo(),
        session_id: id.0,
        resume_handle: id.0,
        provider: AiCli::ClaudeCode,
        mode: LaunchMode::Fresh,
        env,
        model: Default::default(),
        effort: Default::default(),
        cli_args: Vec::new(),
        flow: None,
    }
}

fn structured(spec: &LaunchSpec) -> std::io::Result<StructuredSession> {
    StructuredSession::spawn(SessionId(spec.session_id), spec, &[], |_| {}, |_| {}, || {})
}

fn terminal(spec: &LaunchSpec) -> PtySession {
    PtySession::spawn_ai_cli(
        SessionId(spec.session_id),
        spec,
        100,
        None,
        &[],
        &TerminalColors::default(),
        Seed::None,
    )
    .unwrap()
}

fn eventually(what: &str, mut holds: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(15);
    while !holds() {
        assert!(Instant::now() < until, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_detached_git_and_gh_of_a_structured_session_get_its_own_token() {
    let rig = rig();
    let session = structured(&cli(&rig, &rig.script("$PPID"))).unwrap();
    rig.check();
    let _ = session.kill();
}

/// The state letter in `/proc/<pid>/stat`, or `None` once nobody has the process any more.
fn state_of(pid: &str) -> Option<char> {
    let stat = std::fs::read_to_string(format!("/proc/{}/stat", pid.trim())).ok()?;
    stat.rsplit_once(')')?.1.trim_start().chars().next()
}

/// Claude Code collects only the children it started, so what detaches from it would stay a zombie
/// for as long as the session runs. `exec sleep` collects nothing either.
#[test]
fn a_detached_process_that_ends_leaves_no_zombie_while_its_cli_runs() {
    let rig = rig();
    let at = rig.dir.path().display().to_string();
    let script = format!("(setsid sh -c 'echo $$ >{at}/gone' &); echo $$ >{at}/cli; exec sleep 20");
    let spec = cli(&rig, &script);
    for start in ["terminal", "structured"] {
        for name in ["gone", "cli"] {
            let _ = std::fs::remove_file(rig.dir.path().join(name));
        }
        let kept: Box<dyn std::any::Any> = match start {
            "terminal" => Box::new(terminal(&spec)),
            _ => Box::new(structured(&spec).unwrap()),
        };
        eventually("the detached process never ran", || {
            !rig.read("gone").trim().is_empty() && !rig.read("cli").trim().is_empty()
        });
        eventually("the detached process was left a zombie", || {
            state_of(&rig.read("gone")).is_none()
        });
        assert!(state_of(&rig.read("cli")).is_some(), "{start}: the CLI ran");
        drop(kept);
        eventually("the CLI outlived its session", || {
            state_of(&rig.read("cli")).is_none_or(|state| state == 'Z')
        });
    }
}

/// The daemon sees the wrapper's end where it saw the CLI's, so it has to be the same.
#[test]
fn a_cli_s_exit_status_and_signal_are_the_session_s() {
    let rig = rig();
    let ends = |script: &str| {
        let mut spec = cli(&rig, script);
        spec.session_id = SessionId::new().0;
        let session = structured(&spec).unwrap();
        eventually("the session never ended", || {
            session.exit_outcome().is_some()
        });
        std::fs::remove_dir_all(rig.dir.path().join("bin")).unwrap();
        session.exit_outcome().unwrap()
    };
    assert_eq!(ends("exit 0"), ExitOutcome::Clean);
    assert_eq!(ends("exit 3"), ExitOutcome::crashed("exit status 3"));
    assert_eq!(ends("kill -TERM $$"), ExitOutcome::Rollout);
}

/// The terminal's keys and a signal to the group reach the CLI without the wrapper's help.
#[test]
fn a_cli_s_terminal_signals_reach_it_once() {
    let rig = rig();
    let at = rig.dir.path().display().to_string();
    let script = format!(
        "trap 'echo int >>{at}/got' INT; trap 'echo hup >>{at}/got; exit 0' HUP; echo up >{at}/up; \
         while :; do sleep 0.1; done"
    );
    let session = terminal(&cli(&rig, &script));
    eventually("the CLI never started", || !rig.read("up").is_empty());
    session.write_input(b"\x03").unwrap();
    eventually("no interrupt", || !rig.read("got").is_empty());
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(rig.read("got"), "int\n");
    // SAFETY: a signal to the group this test started.
    unsafe { libc::kill(-(session.pid().unwrap() as libc::pid_t), libc::SIGHUP) };
    eventually("no hang-up", || rig.read("got").contains("hup"));
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(rig.read("got"), "int\nhup\n");
}

/// The kernel tells only the session's leader, the wrapper, that the terminal is gone.
#[test]
fn a_terminal_that_hangs_up_tells_the_cli() {
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().display().to_string();
    let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap_or_default();
    let pair = portable_pty::native_pty_system()
        .openpty(portable_pty::PtySize::default())
        .unwrap();
    let mut cmd = portable_pty::CommandBuilder::new(DAEMON);
    cmd.args([
        "session-exec",
        "--stay",
        "--",
        "sh",
        "-c",
        &format!(
            "trap 'echo hup >>{at}/got; exit 7' HUP; echo up >{at}/up; \
             while :; do sleep 0.1; done"
        ),
    ]);
    let mut child = pair.slave.spawn_command(cmd).unwrap();
    eventually("the command never started", || !read("up").is_empty());
    drop(pair);
    // A CLI that is not told goes on for ever: the test fails instead of waiting with it.
    let mut status = None;
    let deadline = Instant::now() + Duration::from_secs(20);
    while status.is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
        status = child.try_wait().unwrap();
    }
    if status.is_none() {
        // SAFETY: a signal to the process this test started; its CLI ends with it.
        unsafe { libc::kill(child.process_id().unwrap() as libc::pid_t, libc::SIGKILL) };
    }
    assert_eq!(status.map(|s| s.exit_code()), Some(7));
    assert_eq!(read("got"), "hup\n");
}

/// A wrapper that alone is killed takes its CLI with it.
#[test]
fn a_cli_does_not_outlive_its_wrapper() {
    let rig = rig();
    let at = rig.dir.path().display().to_string();
    let session = structured(&cli(&rig, &format!("echo $$ >{at}/cli; exec sleep 20"))).unwrap();
    eventually("the CLI never started", || {
        !rig.read("cli").trim().is_empty()
    });
    // SAFETY: a signal to the process this test started.
    unsafe { libc::kill(session.pid().unwrap() as libc::pid_t, libc::SIGKILL) };
    eventually("the CLI outlived its wrapper", || {
        state_of(&rig.read("cli")).is_none_or(|state| state == 'Z')
    });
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
    let mut child = micold_core::access::socket_peers::spawn(&mut fill).unwrap();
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
    let spec = launch(&rig, vec![("PATH".to_owned(), empty.display().to_string())]);
    let refused = structured(&spec).err().expect("no claude there");
    assert_eq!(refused.kind(), std::io::ErrorKind::NotFound, "{refused}");
    let mut cmd = portable_pty::CommandBuilder::new("claude");
    cmd.cwd(rig.repo());
    cmd.env("PATH", &empty);
    let refused = PtySession::spawn(SessionId::new(), cmd, 100, None)
        .err()
        .expect("no claude there")
        .to_string();
    assert!(refused.contains("claude"), "{refused}");
}
