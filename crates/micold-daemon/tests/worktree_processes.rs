//! #2763: no process of a worktree's sessions outlives the worktree. Real processes throughout: a
//! stand-in `claude` in a real git worktree, the delete sent over a connection, and the real
//! `micold-daemon` binary for what a restart and PID 1 must clean up.
#![cfg(target_os = "linux")]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::SinkExt;
use micold_core::platform::daemon_config::test_file::KubernetesTestConfig;
use micold_core::platform::process::pid_is_running;
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{ClientMsg, DaemonMsg};
use micold_core::sessions::session::{AiCli, SessionId};
use micold_daemon::platform::state::DaemonState;

#[path = "support/conn.rs"]
mod conn;
#[path = "support/mcp.rs"]
mod mcp;
#[path = "support/stand_in_cli.rs"]
mod stand_in_cli;
use conn::{answer, connect};
use mcp::{add_session_beside, add_worktree, init_repo, state_over};
use stand_in_cli::{trust_project, Env};

const DAEMON_BIN: &str = env!("CARGO_BIN_EXE_micold-daemon-host");
const BOUND: Duration = Duration::from_secs(30);

/// The process-wide environment is one; the cases that change it run one at a time.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// A project with worktree `w` holding one running `claude` session, whose stand-in also starts a
/// helper in a process group of its own, as a real CLI's background commands do.
struct Running {
    state: Arc<DaemonState>,
    project: tempfile::TempDir,
    bin: tempfile::TempDir,
    session: SessionId,
    _home: tempfile::TempDir,
    _store: tempfile::TempDir,
    _env: Env,
}

impl Running {
    async fn start() -> Self {
        let bin = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        let dir = bin.path().display().to_string();
        let claude = bin.path().join("claude");
        std::fs::write(
            &claude,
            format!(
                "#!/bin/sh\nsetsid sh -c 'echo $$ > {dir}/helper.pid; exec sleep 300' \
                 >/dev/null 2>&1 &\necho $$ > {dir}/main.pid\nwhile :; do sleep 1; done\n"
            ),
        )
        .unwrap();
        std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
        init_repo(project.path());
        add_worktree(project.path(), "w");
        trust_project(home.path(), project.path());
        let path = [bin.path().to_path_buf(), "/usr/bin".into(), "/bin".into()];
        let env = Env::set(&[
            ("PATH", Some(std::env::join_paths(path).unwrap())),
            ("HOME", Some(home.path().into())),
            ("XDG_DATA_HOME", Some(home.path().join("data").into())),
            ("CLAUDE_CONFIG_DIR", None),
            ("MICOLD_IMAGE_REFERENCE", None),
        ]);
        let state = state_over(
            vec![(project.path().to_path_buf(), true, Vec::new())],
            store.path(),
        );
        let session = add_session_beside(&state, project.path(), "w", AiCli::ClaudeCode).await;
        let this = Self {
            state,
            project,
            bin,
            session,
            _home: home,
            _store: store,
            _env: env,
        };
        wait_for("the session and its helper to start", || {
            this.pid("main.pid").is_some() && this.pid("helper.pid").is_some()
        })
        .await;
        this
    }

    fn pid(&self, file: &str) -> Option<i32> {
        std::fs::read_to_string(self.bin.path().join(file))
            .ok()?
            .trim()
            .parse()
            .ok()
    }

    /// Whether the session, its helper or anything naming its resume id still runs.
    fn anything_left(&self) -> bool {
        let id = self.session.0.to_string();
        ["main.pid", "helper.pid"]
            .iter()
            .any(|file| self.pid(file).is_some_and(pid_is_running))
            || std::fs::read_dir("/proc").unwrap().any(|entry| {
                std::fs::read(entry.unwrap().path().join("cmdline"))
                    .is_ok_and(|args| String::from_utf8_lossy(&args).contains(&id))
            })
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        for pid in ["main.pid", "helper.pid"]
            .iter()
            .filter_map(|f| self.pid(f))
        {
            // SAFETY: signalling a pid borrows no memory; a gone one is an ignored error.
            unsafe { libc::kill(pid, libc::SIGKILL) };
        }
    }
}

async fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + BOUND;
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn deleting_a_worktree_leaves_no_process_of_its_session() {
    let _serial = SERIAL.lock().await;
    let running = Running::start().await;
    assert!(
        running.anything_left(),
        "the session runs before the delete"
    );
    assert_eq!(running.state.live_session_counts(), (1, 0));

    let mut client = connect(&running.state).await;
    client
        .send(Frame::Control(ClientMsg::WorktreeDelete {
            req: 1,
            project: running.project.path().to_path_buf(),
            dir_name: "w".into(),
            stop_sessions: true,
            delete_branch: true,
        }))
        .await
        .unwrap();
    let reply = answer(&mut client, 1).await;

    assert!(
        matches!(reply, DaemonMsg::OperationOk { .. }),
        "the delete succeeds: {reply:?}"
    );
    assert!(!running.anything_left(), "a process outlived the worktree");
    assert_eq!(running.state.live_session_counts(), (0, 0));
}

/// FR-023c: a delete git refuses stops nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_delete_refused_for_a_lock_leaves_the_session_running() {
    let _serial = SERIAL.lock().await;
    let running = Running::start().await;
    mcp::git(
        running.project.path(),
        &["worktree", "lock", ".claude/worktrees/w"],
    );

    let mut client = connect(&running.state).await;
    client
        .send(Frame::Control(ClientMsg::WorktreeDelete {
            req: 1,
            project: running.project.path().to_path_buf(),
            dir_name: "w".into(),
            stop_sessions: true,
            delete_branch: true,
        }))
        .await
        .unwrap();
    let reply = answer(&mut client, 1).await;

    assert!(
        matches!(reply, DaemonMsg::OperationError { .. }),
        "git refuses a locked worktree: {reply:?}"
    );
    assert!(running.anything_left(), "the session still runs");
    assert_eq!(running.state.live_session_counts(), (1, 0));
}

/// FR-023c (amended for #2763): when git fails for another reason than a lock, the sessions are
/// already stopped; they are not archived and can be resumed.
#[tokio::test(flavor = "multi_thread")]
async fn a_delete_git_fails_leaves_the_session_stopped_and_resumable() {
    let _serial = SERIAL.lock().await;
    let running = Running::start().await;
    // Git refuses to remove a working tree whose `.git` is not a link back to its repository.
    let link = running.project.path().join(".claude/worktrees/w/.git");
    std::fs::write(link, "not a gitdir link\n").unwrap();

    let mut client = connect(&running.state).await;
    client
        .send(Frame::Control(ClientMsg::WorktreeDelete {
            req: 1,
            project: running.project.path().to_path_buf(),
            dir_name: "w".into(),
            stop_sessions: true,
            delete_branch: true,
        }))
        .await
        .unwrap();
    let reply = answer(&mut client, 1).await;

    assert!(
        matches!(reply, DaemonMsg::OperationError { .. }),
        "git fails: {reply:?}"
    );
    wait_for("the session to stop", || !running.anything_left()).await;
    assert_eq!(running.state.live_session_counts(), (0, 0));
    let resumed = micold_daemon::workspaces::ops::start_session(
        &running.state,
        running.session,
        micold_core::sessions::terminal::LaunchMode::Resume,
        micold_core::sessions::occupancy::Additional::Yes,
    )
    .await
    .unwrap();
    assert!(resumed, "the session is not archived and starts again");
    wait_for("the resumed session to run", || {
        running.state.live_session_counts() == (1, 0)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worktree_removed_outside_the_app_is_swept_and_its_session_is_not_restarted() {
    let _serial = SERIAL.lock().await;
    let running = Running::start().await;
    std::fs::remove_dir_all(running.project.path().join(".claude/worktrees/w")).unwrap();
    assert_eq!(
        running.state.live_session_counts(),
        (0, 0),
        "a session whose worktree is gone takes no capacity"
    );

    let state = Arc::clone(&running.state);
    tokio::task::spawn_blocking(move || state.sweep_removed_worktrees())
        .await
        .unwrap();

    wait_for("every process to end", || !running.anything_left()).await;
    let started = micold_daemon::workspaces::ops::start_session(
        &running.state,
        running.session,
        micold_core::sessions::terminal::LaunchMode::Resume,
        micold_core::sessions::occupancy::Additional::Yes,
    )
    .await
    .unwrap();
    assert!(!started, "a start for a missing worktree is refused");
}

/// The real daemon over its own home; killed on drop.
struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_daemon(home: &Path, config: &Path, extra: &[(&str, &str)]) -> Daemon {
    Daemon(
        Command::new(DAEMON_BIN)
            .arg("--config")
            .arg(config)
            .env("HOME", home)
            .env("XDG_RUNTIME_DIR", home)
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_STATE_HOME", home.join("state"))
            .env("XDG_CACHE_HOME", home.join("cache"))
            .env("MICOLD_LOG", "warn")
            .env_remove(micold_daemon::platform::server::LISTEN_ADDR_ENV)
            .env_remove("LISTEN_FDS")
            .env_remove("LISTEN_PID")
            .envs(extra.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    )
}

#[tokio::test]
async fn a_starting_daemon_ends_what_an_earlier_one_left_in_a_removed_worktree() {
    let home = tempfile::tempdir().unwrap();
    let repo = tempfile::tempdir().unwrap();
    let worktree: PathBuf = repo.path().join(".claude/worktrees/gone");
    let mut left = Daemon(
        Command::new("sleep")
            .arg("300")
            .env(
                micold_daemon::sessions::worktree_procs::SESSION_CWD_VAR,
                &worktree,
            )
            .spawn()
            .unwrap(),
    );

    let config = KubernetesTestConfig::default().write(home.path());
    let _daemon = spawn_daemon(home.path(), &config, &[]);

    wait_for("the leftover process to be ended", || {
        left.0.try_wait().unwrap().is_some()
    })
    .await;
}

#[tokio::test]
async fn an_orphan_of_the_daemon_as_init_is_reaped() {
    let home = tempfile::tempdir().unwrap();
    let pid_file = home.path().join("orphan.pid");
    let script = home.path().join("start.sh");
    std::fs::write(
        &script,
        format!(
            "setsid sh -c 'echo $$ > {}; exec sleep 2' >/dev/null 2>&1 &\n",
            pid_file.display()
        ),
    )
    .unwrap();
    let config = home.path().join("daemon.toml");
    std::fs::write(
        &config,
        format!(
            "schema = 1\n[daemon]\nname = \"t\"\nkind = \"kubernetes\"\ndata_dir = \"{}\"\n\
             [startup]\nscript_file = \"{}\"\n",
            home.path().join("data").display(),
            script.display()
        ),
    )
    .unwrap();

    let mut daemon = spawn_daemon(
        home.path(),
        &config,
        &[(micold_daemon::platform::init::AS_INIT_ENV, "1")],
    );

    let mut orphan = None;
    wait_for("the orphan to start", || {
        orphan = std::fs::read_to_string(&pid_file)
            .ok()
            .and_then(|text| text.trim().parse::<u32>().ok());
        orphan.is_some()
    })
    .await;
    let stat = PathBuf::from(format!("/proc/{}/stat", orphan.unwrap()));
    wait_for("the daemon to adopt the orphan", || {
        std::fs::read_to_string(&stat).is_ok_and(|text| {
            text.rsplit_once(')')
                .and_then(|(_, rest)| rest.split_whitespace().nth(1))
                == Some(daemon.0.id().to_string().as_str())
        })
    })
    .await;
    wait_for("the orphan to be reaped, not left defunct", || {
        !stat.exists()
    })
    .await;

    // The init passes a stop signal on to the daemon and ends with the daemon's status.
    // SAFETY: `kill` borrows no memory.
    unsafe { libc::kill(daemon.0.id() as libc::pid_t, libc::SIGTERM) };
    let mut ended = None;
    wait_for("the init to end with its daemon", || {
        ended = daemon.0.try_wait().unwrap();
        ended.is_some()
    })
    .await;
    let code = ended.and_then(|status| status.code());
    assert!(
        matches!(code, Some(0) | Some(143)),
        "the init ends with the daemon's status, not by the signal: {code:?}"
    );
}
