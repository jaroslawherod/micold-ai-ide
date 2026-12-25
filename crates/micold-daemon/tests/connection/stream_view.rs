//! The drive loop over the wire: a client reads a live session's output and drives it with input and
//! sizes, all through `serve_connection` (FR-014/FR-016/FR-019/FR-020), as the orchestrator does for
//! the web client.

use futures_util::SinkExt;
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{ClientMsg, SessionProcess};
use micold_core::sessions::session::SessionId;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::sessions::supervisor::PtySession;
use portable_pty::CommandBuilder;

use crate::conn;
use conn::{connect, open_log, output_showing, Client};

/// Register a live session of `cmd` with `scrollback` lines of history, 80x24, under a new id.
fn spawn_session(state: &DaemonState, mut cmd: CommandBuilder, scrollback: usize) -> SessionId {
    let sid = SessionId::new();
    cmd.cwd(std::env::temp_dir());
    let session = PtySession::spawn(sid, cmd, scrollback, Some((80, 24))).expect("spawn session");
    state.register_session(session);
    sid
}

/// Say goodbye, then stop the test-owned process so nothing leaks.
async fn finish(mut client: Client, state: &DaemonState, sid: SessionId) {
    client
        .send(Frame::Control(ClientMsg::Goodbye))
        .await
        .unwrap();
    if let Some(pty) = state.live_session(sid) {
        let _ = pty.kill();
    }
}

/// A process that echoes whatever is typed into its PTY: a deterministic sink for proving typed
/// bytes come back as rendered output.
#[cfg(unix)]
fn echo_sink() -> CommandBuilder {
    CommandBuilder::new("cat")
}

/// Print `scrollback_line_1` to `scrollback_line_100`, then idle for about a minute.
#[cfg(unix)]
fn hundred_lines_then_idle() -> CommandBuilder {
    let mut cmd = CommandBuilder::new("sh");
    cmd.arg("-c");
    cmd.arg("i=1; while [ $i -le 100 ]; do echo scrollback_line_$i; i=$((i+1)); done; sleep 60");
    cmd
}

/// Type `text` into `sid`'s primary process.
async fn types(client: &mut Client, sid: SessionId, text: &str) {
    client
        .send(Frame::Control(ClientMsg::SessionInput {
            process: None,
            session: sid,
            serial: 0,
            bytes: text.as_bytes().to_vec(),
        }))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_client_reads_the_output_and_can_drive_the_session() {
    let state = std::sync::Arc::new(DaemonState::new(Catalog::ephemeral()));
    let sid = spawn_session(&state, echo_sink(), 1_000);
    let mut client = connect(&state).await;
    open_log(&mut client, sid, SessionProcess::Primary).await;

    types(&mut client, sid, "hello\n").await;

    output_showing(&mut client, sid, "hello").await;
    finish(client, &state, sid).await;
}

/// Regression: the daemon must honour `SessionResize`; every session once stayed at its spawn size.
#[tokio::test]
async fn session_resize_reaches_the_process() {
    let state = std::sync::Arc::new(DaemonState::new(Catalog::ephemeral()));
    let mut cmd = CommandBuilder::new("sh");
    cmd.arg("-c");
    cmd.arg("while :; do stty size; sleep 0.1; done");
    let sid = spawn_session(&state, cmd, 1_000);
    let mut client = connect(&state).await;
    open_log(&mut client, sid, SessionProcess::Primary).await;
    output_showing(&mut client, sid, "24 80").await;

    client
        .send(Frame::Control(ClientMsg::SessionResize {
            process: None,
            session: sid,
            cols: 120,
            rows: 40,
        }))
        .await
        .unwrap();

    output_showing(&mut client, sid, "40 120").await;
    finish(client, &state, sid).await;
}

/// Far more lines than the 24-row screen: a client that comes later reads the ones scrolled off.
#[tokio::test]
async fn a_later_client_reads_the_lines_that_left_the_screen() {
    let state = std::sync::Arc::new(DaemonState::new(Catalog::ephemeral()));
    let sid = spawn_session(&state, hundred_lines_then_idle(), 10_000);
    let mut first = connect(&state).await;
    open_log(&mut first, sid, SessionProcess::Primary).await;
    output_showing(&mut first, sid, "scrollback_line_100").await;

    let mut client = connect(&state).await;
    open_log(&mut client, sid, SessionProcess::Primary).await;

    let text = output_showing(&mut client, sid, "scrollback_line_100").await;
    for n in 1..=100 {
        assert!(
            text.contains(&format!("scrollback_line_{n}\r\n")),
            "line {n} is missing: {text}"
        );
    }
    finish(client, &state, sid).await;
}

/// A catalog holding one Regular (shell) session at `project`, so `SessionStart` can spawn it.
fn catalog_with_shell(
    project: &std::path::Path,
    store: &std::path::Path,
    id: SessionId,
) -> Catalog {
    use micold_core::sessions::session::{
        AiCli, Session, SessionLabel, SessionLocation, TerminalMode,
    };
    use micold_core::workspaces::project::{Availability, Project};
    use micold_core::workspaces::store::ProjectStore;
    use micold_core::workspaces::workspace::Workspace;
    use std::collections::BTreeMap;

    let session = Session::restored(
        id,
        SessionLocation::Default,
        SessionLabel::Named("Shell".into()),
        TerminalMode::Regular,
        AiCli::ClaudeCode,
    );
    let mut sessions = BTreeMap::new();
    sessions.insert(project.to_path_buf(), vec![session]);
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
    micold_core::workspaces::store::JsonFileStore::at(projects_path.clone())
        .save(&workspace)
        .unwrap();
    Catalog::load(
        Box::new(micold_core::workspaces::store::JsonFileStore::at(
            projects_path,
        )),
        Box::new(micold_core::platform::settings::JsonFileSettingsStore::at(
            store.join("settings.json"),
        )),
    )
}

#[tokio::test]
async fn a_client_can_start_and_drive_a_session_from_cold_over_the_wire() {
    // Nothing is pre-registered: the client asks the daemon to start a durable session, then reads
    // and drives it, all through serve_connection.
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let sid = SessionId::new();
    let state = std::sync::Arc::new(DaemonState::new(catalog_with_shell(
        project.path(),
        store.path(),
        sid,
    )));
    let mut client = connect(&state).await;

    client
        .send(Frame::Control(ClientMsg::SessionStart {
            session: sid,
            allow_additional_session: false,
        }))
        .await
        .unwrap();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    while state.live_session(sid).is_none() {
        assert!(tokio::time::Instant::now() < deadline, "it never started");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    open_log(&mut client, sid, SessionProcess::Primary).await;
    types(&mut client, sid, "wire_marker\n").await;

    output_showing(&mut client, sid, "wire_marker").await;
    finish(client, &state, sid).await;
}
