//! Phase 6 (US4) — restart supervision runs with no client attached (T058, FR-004/FR-005).
//!
//! These drive [`DaemonState::supervise_exited_sessions`] directly — no socket, no viewer — which is
//! exactly the unattended path. They assert the catalog lifecycle and the live registry move as the
//! policy dictates: a clean exit stops the session and drops it; a crash advances the crash-loop
//! counter and respawns it. The crash-loop *give-up* case lives in `supervision_giveup.rs` (it needs
//! a crashing shell, so it owns its own test binary to keep `SHELL` isolated).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use alacritty_terminal::grid::Dimensions;
use micold_core::platform::clock::Uptime;
use micold_core::platform::protocol::messages::{ActivitySignal, SessionProcess, WireLifecycle};
use micold_core::platform::settings::FakeSettingsStore;
use micold_core::sessions::session::{
    AiCli, Session, SessionId, SessionLocation, TerminalMode, RESTART_STABLE_AFTER,
};
use micold_core::workspaces::project::{Availability, Project};
use micold_core::workspaces::store::FakeProjectStore;
use micold_core::workspaces::workspace::Workspace;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::sessions::supervisor::PtySession;
use portable_pty::CommandBuilder;

#[cfg(unix)]
use crate::conn::{connect, open_log, output_showing};

/// `sh -c "<script>"` — a real, short-lived child whose exit status we choose.
#[cfg(unix)]
fn sh(script: &str) -> CommandBuilder {
    let mut cmd = CommandBuilder::new("sh");
    cmd.arg("-c");
    cmd.arg(script);
    cmd
}

/// A daemon hosting one `Regular`-mode session at the project root, and its id.
fn state_with_regular_session(project: &Path) -> (Arc<DaemonState>, SessionId) {
    let mut session = Session::start_new(SessionLocation::Default, AiCli::ClaudeCode);
    session.set_mode(TerminalMode::Regular);
    let id = session.id;
    let workspace = Workspace {
        projects: vec![Project::new(
            project.to_path_buf(),
            true,
            Availability::Available,
        )],
        active: Some(project.to_path_buf()),
        sessions: BTreeMap::from([(project.to_path_buf(), vec![session])]),
        worktree_names: BTreeMap::new(),
        ..Default::default()
    };
    let catalog = Catalog::load(
        Box::new(FakeProjectStore::loaded(workspace)),
        Box::new(FakeSettingsStore::new()),
    );
    (Arc::new(DaemonState::new(catalog)), id)
}

/// The wire lifecycle the catalog reports for `id` in `project`.
fn lifecycle(state: &DaemonState, project: &Path, id: SessionId) -> Option<WireLifecycle> {
    state
        .sessions_for(project)
        .into_iter()
        .find(|s| s.id == id)
        .map(|s| s.lifecycle)
}

/// Block until the child is reaped (bounded).
fn wait_dead(pty: &PtySession) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while pty.is_alive() {
        assert!(Instant::now() < deadline, "child did not exit in time");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn an_unattended_clean_exit_stops_and_drops_the_session() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = state_with_regular_session(project.path());

    // A live primary that exits cleanly (status 0), with no client ever attached.
    let handle = state.register_session(PtySession::spawn(id, sh("exit 0"), 100, None).unwrap());
    wait_dead(&handle);

    let changed = state.supervise_exited_sessions();

    assert_eq!(changed, vec![project.path().to_path_buf()]);
    assert_eq!(
        lifecycle(&state, project.path(), id),
        Some(WireLifecycle::Idle),
        "a clean exit leaves the session stopped (Idle), never restarted"
    );
    assert!(
        state.primary_pty(id).is_none(),
        "a cleanly-exited session's process is dropped"
    );
}

#[test]
fn an_unattended_crash_triggers_a_restart() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = state_with_regular_session(project.path());

    // A live primary that crashes (nonzero), with no client attached.
    let handle = state.register_session(PtySession::spawn(id, sh("exit 1"), 100, None).unwrap());
    wait_dead(&handle);

    let changed = state.supervise_exited_sessions();

    assert_eq!(changed, vec![project.path().to_path_buf()]);
    assert_eq!(
        lifecycle(&state, project.path(), id),
        Some(WireLifecycle::Restarting { attempts: 1 }),
        "a crash advances the crash-loop counter"
    );
    assert!(
        state.primary_pty(id).is_some(),
        "a crashed session is respawned (a fresh live process exists)"
    );
}

#[test]
fn a_restart_that_survives_the_stability_window_resets_to_running() {
    // Closes the L5 gap: a respawned process that stays up must return to Running (clearing the
    // crash-loop counter), not read as Restarting forever — so crashes far apart never accumulate.
    // But only once it has stayed up for the window (`005` BUG-004): surviving a single tick is not
    // recovery, or a process that fails a second in restarts forever. Readings are injected; the
    // window is ten seconds and this is about the readings, not about sleeping through it.
    let project = tempfile::tempdir().unwrap();
    let (state, id) = state_with_regular_session(project.path());

    // Crash once → the tick respawns the platform shell, which stays alive on its PTY.
    let handle = state.register_session(PtySession::spawn(id, sh("exit 1"), 100, None).unwrap());
    wait_dead(&handle);
    let respawned_at = Uptime::from_nanos(1_000_000_000_000);
    state.supervise_exited_sessions_at(respawned_at);
    assert_eq!(
        lifecycle(&state, project.path(), id),
        Some(WireLifecycle::Restarting { attempts: 1 }),
        "the tick that respawns does not itself reset"
    );
    assert!(state.primary_pty(id).is_some_and(|p| p.is_alive()));

    // One tick later it is alive, and not yet proven.
    state.supervise_exited_sessions_at(later(respawned_at, Duration::from_millis(250)));
    assert_eq!(
        lifecycle(&state, project.path(), id),
        Some(WireLifecycle::Restarting { attempts: 1 }),
        "a respawn alive for one tick is still inside the stability window"
    );

    // Still alive once the window has passed → Running, crash-loop counter cleared.
    state.supervise_exited_sessions_at(later(respawned_at, RESTART_STABLE_AFTER));
    assert_eq!(
        lifecycle(&state, project.path(), id),
        Some(WireLifecycle::Running),
        "a restart that survives the stability window is healthy again"
    );

    if let Some(live) = state.primary_pty(id) {
        live.kill().expect("kill");
    }
}

/// BUG-2995: a CLI that crashes in a turn is started again by the daemon and stands idle, as after
/// a restart of the daemon.
#[test]
fn a_respawn_after_a_crash_in_a_turn_marks_the_session() {
    use micold_daemon::sessions::activity::{ActivityEvent, HookKind};
    let project = tempfile::tempdir().unwrap();
    let (state, id) = state_with_regular_session(project.path());
    let handle = state.register_session(PtySession::spawn(id, sh("exit 1"), 100, None).unwrap());
    state.note_activity(id, ActivityEvent::Hook(HookKind::UserPromptSubmit));
    wait_dead(&handle);
    state.supervise_exited_sessions();

    let session = state.sessions_for(project.path()).remove(0);
    assert!(session.interrupted_at.is_some(), "its turn was cut off");
    let mut listed = state.catalog_snapshot().projects.remove(0).sessions;
    let activity = listed.remove(0).activity;
    assert_eq!(activity, ActivitySignal::Unknown, "it is in no turn");
    state.primary_pty(id).unwrap().kill().expect("kill");
}

fn later(reading: Uptime, by: Duration) -> Uptime {
    let nanos = reading.saturating_sub(Uptime::from_nanos(0)) + by;
    Uptime::from_nanos(nanos.as_nanos() as u64)
}

/// BUG-003 (`006-real-terminal-emulator` FR-014a, `010` FR-020a/SC-023): a crash respawn must come
/// back at the size the session was last given. Nothing about the viewer changed when the process
/// died, so a respawn at the 100×30 seed silently shrinks a session the user is still looking at —
/// and no `SessionResize` follows, because the pane never changed size.
#[test]
fn a_respawn_comes_back_at_the_sessions_recorded_size() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = state_with_regular_session(project.path());

    // A client sized this session, then its process crashed.
    state.resize_session(id, 200, 55);
    let handle =
        state.register_session(PtySession::spawn(id, sh("exit 1"), 100, Some((200, 55))).unwrap());
    wait_dead(&handle);

    state.supervise_exited_sessions();

    let respawned = state.primary_pty(id).expect("a crash is respawned");
    let (cols, rows) = {
        let term = respawned.term().lock();
        (term.grid().columns(), term.grid().screen_lines())
    };
    assert_eq!(
        (cols, rows),
        (200, 55),
        "the respawn keeps the session's size instead of falling back to the seed"
    );

    respawned.kill().expect("kill");
}

/// #2870: a log opened on a session's terminal keeps receiving once supervision has replaced its
/// killed process, without being opened again. Under the service's backoff the replacement comes
/// ten seconds later, past what a process that is not being restarted is waited for.
#[cfg(unix)]
#[tokio::test]
async fn an_open_log_follows_the_process_supervision_restarts() {
    for backoff in [false, true] {
        let project = tempfile::tempdir().unwrap();
        let (state, id) = state_with_regular_session(project.path());
        if backoff {
            state.enable_respawn_backoff();
        }
        let old = state.register_session(
            PtySession::spawn(id, sh("printf ready; exec sleep 30"), 100, None).unwrap(),
        );
        let mut client = connect(&state).await;
        open_log(&mut client, id, SessionProcess::Primary).await;
        output_showing(&mut client, id, "ready").await;

        old.kill().expect("kill");
        wait_dead(&old);
        drop(old);
        let killed_at = Uptime::from_nanos(1_000_000_000_000);
        state.supervise_exited_sessions_at(killed_at);
        if backoff {
            // Nothing to wait on: the point is that the reader has not given up by now.
            tokio::time::sleep(Duration::from_secs(4)).await;
            state.supervise_exited_sessions_at(later(killed_at, Duration::from_secs(10)));
        }
        let new = state.primary_pty(id).expect("the session is restarted");
        assert!(new.is_alive(), "backoff {backoff}: a new process");

        // Spelled whole only in what the shell prints, never in the echo of what is typed.
        state.session_input(id, 0, b"echo still-$((40+2))\r");
        output_showing(&mut client, id, "still-42").await;
        new.teardown(Duration::from_secs(2));
    }
}
