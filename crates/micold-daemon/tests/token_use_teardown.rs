//! #3141: every way a terminal session's processes end says so to the token use collector, so a
//! turn cut in the middle is closed and sent.
// unix-only: the stand-in CLI and shell are Unix ones.
#![cfg(unix)]

#[path = "support/history.rs"]
mod history;

use std::sync::Arc;
use std::time::{Duration, Instant};

use history::{ai_session, fake_cli, script, service, wait_exited};
use micold_core::sessions::session::SessionId;
use micold_core::sessions::terminal::LaunchMode;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::sessions::token_use::collector::{Handle, Tap};
use tokio::sync::mpsc::Receiver;

/// A running session of a daemon whose taps the test reads.
fn running(project: &std::path::Path) -> (Arc<DaemonState>, SessionId, Receiver<Tap>) {
    fake_cli();
    script(project, "print hello\n");
    let session = ai_session();
    let id = session.id;
    let state = service(project, vec![session]);
    let (handle, taps) = Handle::spied();
    state.use_token_use(handle);
    state.start_session(id, LaunchMode::Fresh).expect("starts");
    (state, id, taps)
}

/// Whether a `Gone` of `id` is among the taps so far.
fn gone(taps: &mut Receiver<Tap>, id: SessionId) -> bool {
    let mut gone = false;
    while let Ok(tap) = taps.try_recv() {
        gone |= matches!(&tap, Tap::Gone { session, .. } if *session == id.0.to_string());
    }
    gone
}

#[test]
fn a_stopped_session_is_gone() {
    let project = tempfile::tempdir().unwrap();
    let (state, id, mut taps) = running(project.path());
    assert!(!gone(&mut taps, id));
    state.stop_session(id);
    assert!(gone(&mut taps, id));
}

#[test]
fn a_deleted_session_is_gone() {
    let project = tempfile::tempdir().unwrap();
    let (state, id, mut taps) = running(project.path());
    state.delete_session(id).unwrap();
    assert!(gone(&mut taps, id));
}

#[test]
fn the_sessions_of_a_forgotten_project_are_gone() {
    let project = tempfile::tempdir().unwrap();
    let (state, id, mut taps) = running(project.path());
    state.forget_project(project.path()).unwrap();
    assert!(gone(&mut taps, id));
}

#[test]
fn a_session_whose_cli_exits_is_gone() {
    let project = tempfile::tempdir().unwrap();
    fake_cli();
    script(project.path(), "exit 0\n");
    let session = ai_session();
    let id = session.id;
    let state = service(project.path(), vec![session]);
    let (handle, mut taps) = Handle::spied();
    state.use_token_use(handle);
    state.start_session(id, LaunchMode::Fresh).expect("starts");
    wait_exited(&state, id);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !gone(&mut taps, id) {
        assert!(Instant::now() < deadline, "no Gone");
        state.supervise_exited_sessions();
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A stop is under way while the daemon still ends the session's processes, under its gate. The
/// drain before a removal waits for it, so the turn the stop cuts is closed before the look.
#[tokio::test(flavor = "multi_thread")]
async fn a_drain_waits_for_a_stop_under_way() {
    let project = tempfile::tempdir().unwrap();
    fake_cli();
    script(project.path(), "print hello\n");
    let session = ai_session();
    let id = session.id;
    let state = service(project.path(), vec![session]);
    let (handle, mut taps) = Handle::spied();
    state.use_token_use(handle);
    let stopping = state.session_gate(id).lock_owned().await;
    let drained = tokio::spawn({
        let state = Arc::clone(&state);
        async move { state.drain_token_use(Duration::from_secs(10)).await }
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(taps.try_recv().is_err(), "looked while the stop runs");
    drop(stopping);
    let tap = tokio::time::timeout(Duration::from_secs(5), taps.recv()).await;
    assert!(matches!(tap, Ok(Some(Tap::Drain { .. }))), "no look");
    drop(tap);
    drained.await.unwrap();
}
