//! Input, size and output of one process of a session: they reach that process only, a restarted
//! process is read again, and sessions stay apart.

use crate::conn::{connect, open_log, output_showing, Client};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use futures_util::StreamExt;
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{DaemonMsg, SessionProcess, TerminalRef};
use micold_core::platform::settings::JsonFileSettingsStore;
use micold_core::sessions::session::{
    AiCli, Session, SessionId, SessionLabel, SessionLocation, ShellInstanceId, TerminalMode,
};
use micold_core::workspaces::project::{Availability, Project};
use micold_core::workspaces::store::{JsonFileStore, ProjectStore};
use micold_core::workspaces::workspace::Workspace;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::sessions::supervisor::PtySession;
use portable_pty::CommandBuilder;

fn text(pty: &PtySession) -> String {
    let term = pty.term().lock();
    let grid = term.grid();
    let mut out = String::new();
    for line in 0..grid.screen_lines() {
        for col in 0..grid.columns() {
            out.push(grid[Line(line as i32)][Column(col)].c);
        }
        out.push('\n');
    }
    out
}

fn size(pty: &PtySession) -> (usize, usize) {
    let term = pty.term().lock();
    (term.grid().columns(), term.grid().screen_lines())
}

fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    cond()
}

fn cat(id: SessionId, size: (u16, u16)) -> PtySession {
    let mut cmd = CommandBuilder::new("cat");
    cmd.cwd(std::env::temp_dir());
    PtySession::spawn(id, cmd, 1_000, Some(size)).expect("spawn cat")
}

/// A catalog holding `sessions` at the project root (a real dir, so a shell instance can `cwd`).
fn catalog_with(project: &Path, store: &Path, ids: &[SessionId]) -> Catalog {
    let sessions_vec = ids
        .iter()
        .map(|id| {
            Session::restored(
                *id,
                SessionLocation::Default,
                SessionLabel::Named("S".into()),
                TerminalMode::AiCli,
                AiCli::ClaudeCode,
            )
        })
        .collect();
    let mut sessions = BTreeMap::new();
    sessions.insert(project.to_path_buf(), sessions_vec);
    let workspace = Workspace {
        projects: vec![Project::new(
            project.to_path_buf(),
            false,
            Availability::Available,
        )],
        active: Some(project.to_path_buf()),
        sessions,
        worktree_names: BTreeMap::new(),
        ..Default::default()
    };
    let projects_path = store.join("projects.json");
    JsonFileStore::at(projects_path.clone())
        .save(&workspace)
        .unwrap();
    Catalog::load(
        Box::new(JsonFileStore::at(projects_path)),
        Box::new(JsonFileSettingsStore::at(store.join("settings.json"))),
    )
}

#[test]
fn input_and_resize_with_a_process_act_on_that_pty_only() {
    let (project, store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let sid = SessionId::new();
    let state = DaemonState::new(catalog_with(project.path(), store.path(), &[sid]));
    let primary_pty = state.register_session(cat(sid, (80, 24)));
    state
        .open_shell(sid, ShellInstanceId(1))
        .expect("open shell");
    let (shell_pty, _) = state
        .terminal(TerminalRef {
            session: sid,
            process: SessionProcess::Shell(ShellInstanceId(1)),
        })
        .expect("the shell runs");

    // A named process takes the input.
    state.session_input_to(
        sid,
        0,
        b"to_shell\n",
        Some(SessionProcess::Shell(ShellInstanceId(1))),
    );
    assert!(wait_until(Duration::from_secs(5), || text(&shell_pty)
        .contains("to_shell")));
    assert!(!text(&primary_pty).contains("to_shell"));

    // Without a name it is the primary's.
    state.session_input_to(sid, 1, b"to_primary\n", None);
    assert!(wait_until(Duration::from_secs(5), || text(&primary_pty)
        .contains("to_primary")));
    assert!(!text(&shell_pty).contains("to_primary"));

    // The processes of one session hold distinct sizes.
    state.resize_terminal(sid, Some(SessionProcess::Primary), 100, 30);
    state.resize_terminal(sid, Some(SessionProcess::Shell(ShellInstanceId(1))), 60, 12);
    assert!(wait_until(Duration::from_secs(5), || {
        size(&primary_pty) == (100, 30) && size(&shell_pty) == (60, 12)
    }));

    // A terminal the session does not have is ignored; the others keep their size.
    state.resize_terminal(sid, Some(SessionProcess::Shell(ShellInstanceId(9))), 10, 10);
    state.session_input_to(
        sid,
        2,
        b"x",
        Some(SessionProcess::Shell(ShellInstanceId(9))),
    );
    assert_eq!(size(&primary_pty), (100, 30));
    assert_eq!(size(&shell_pty), (60, 12));

    // Without a name a resize reaches every process of the session.
    state.resize_terminal(sid, None, 90, 20);
    assert!(wait_until(Duration::from_secs(5), || {
        size(&primary_pty) == (90, 20) && size(&shell_pty) == (90, 20)
    }));
    for p in state.remove_session(sid) {
        let _ = p.kill();
    }
}

/// A restart replaces the PTY: the log of the new process is served to a client that read the old.
#[tokio::test]
async fn the_log_of_a_restarted_terminal_is_served_to_the_client_that_read_the_old_one() {
    let (project, store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let a = SessionId::new();
    let state = Arc::new(DaemonState::new(catalog_with(
        project.path(),
        store.path(),
        &[a],
    )));
    state.register_session(cat(a, (80, 24)));
    let mut client = connect(&state).await;
    open_log(&mut client, a, SessionProcess::Primary).await;
    state.session_input_to(a, 0, b"before_restart\n", None);
    output_showing(&mut client, a, "before_restart").await;

    for p in state.remove_session(a) {
        let _ = p.kill();
    }
    let new = state.register_session(cat(a, (80, 24)));
    state.announce_session_started(a);
    open_log(&mut client, a, SessionProcess::Primary).await;
    new.write_input(b"after_restart\n").unwrap();

    output_showing(&mut client, a, "after_restart").await;
    for p in state.remove_session(a) {
        let _ = p.kill();
    }
}

/// What `client` is sent of `a`'s and of `b`'s output until `b`'s holds `needle`.
async fn read_both(client: &mut Client, a: SessionId, b: SessionId, needle: &str) -> [String; 2] {
    let mut got = [Vec::new(), Vec::new()];
    let shown = async {
        while !String::from_utf8_lossy(&got[1]).contains(needle) {
            if let Frame::Control(DaemonMsg::TerminalLogBytes { session, bytes, .. }) =
                client.next().await.expect("stream open").expect("a frame")
            {
                assert!(session == a || session == b, "a session nobody reads");
                got[usize::from(session == b)].extend(bytes);
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(10), shown)
        .await
        .expect("the output arrives");
    got.map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// One client reads two sessions: neither's output reaches the other, and ending one leaves the
/// other readable and writable.
#[tokio::test]
async fn sessions_stay_isolated_and_one_ending_leaves_the_other() {
    let (project, store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b) = (SessionId::new(), SessionId::new());
    let state = Arc::new(DaemonState::new(catalog_with(
        project.path(),
        store.path(),
        &[a, b],
    )));
    state.register_session(cat(a, (80, 24)));
    state.register_session(cat(b, (80, 24)));
    let mut client = connect(&state).await;
    open_log(&mut client, a, SessionProcess::Primary).await;
    open_log(&mut client, b, SessionProcess::Primary).await;

    state.session_input_to(a, 0, b"secret_of_a\n", None);
    output_showing(&mut client, a, "secret_of_a").await;
    state.session_input_to(b, 0, b"first_of_b\n", None);
    let [_, of_b] = read_both(&mut client, a, b, "first_of_b").await;
    assert!(
        !of_b.contains("secret_of_a"),
        "A's output reached B: {of_b}"
    );

    for p in state.remove_session(a) {
        let _ = p.kill();
    }
    state.session_input_to(b, 1, b"still_b\n", None);
    let [of_a, _] = read_both(&mut client, a, b, "still_b").await;
    assert!(!of_a.contains("still_b"), "B's output reached A: {of_a}");
    for p in state.remove_session(b) {
        let _ = p.kill();
    }
}
