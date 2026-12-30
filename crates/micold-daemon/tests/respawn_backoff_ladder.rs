//! The unit ladder's respawn backoff (#2286 M9): 10 s before the first resume, 30 s before the
//! second, and the third crash is the give-up. Ticks carry injected clock readings, so nothing waits.
// unix-only: the stand-in CLI is a POSIX shell script.
#![cfg(unix)]

use std::time::Duration;

use micold_core::platform::clock::Uptime;
use micold_core::platform::protocol::messages::WireLifecycle;
use micold_core::sessions::terminal::LaunchMode;

#[path = "support/conn.rs"]
mod conn;
#[path = "support/history.rs"]
mod history;
#[path = "support/structured.rs"]
mod structured;
use history::service;

/// Each crash waits its backoff, counted in launches of the stand-in: 10 s, then 30 s, then the give-up.
#[test]
fn a_structured_session_waits_the_same_backoff_and_gives_up_the_third_time() {
    structured::fake_stream_cli();
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let session =
        structured::structured_session(micold_core::sessions::session::SessionLocation::Default);
    let id = session.id;
    let state = service(dir, vec![session]);
    state.enable_respawn_backoff();
    structured::stream_script(dir, "exit 1\n");
    state.start_session(id, LaunchMode::Fresh).expect("starts");
    let settle = || std::thread::sleep(Duration::from_millis(600));
    settle();

    let t0 = Uptime::from_nanos(1_000_000_000_000);
    let at = |s: u64| t0.saturating_add(Duration::from_secs(s));
    state.supervise_exited_sessions_at(at(0));
    state.supervise_exited_sessions_at(at(9));
    assert_eq!(structured::starts(dir), 1, "no respawn before 10 s");
    state.supervise_exited_sessions_at(at(10));
    starts_reach(dir, 2, "respawned after 10 s");
    settle();
    state.supervise_exited_sessions_at(at(11));
    state.supervise_exited_sessions_at(at(40));
    assert_eq!(structured::starts(dir), 2, "no respawn before 30 s");
    state.supervise_exited_sessions_at(at(41));
    starts_reach(dir, 3, "respawned after 30 s");
    settle();
    state.supervise_exited_sessions_at(at(42));
    let lifecycle = state
        .sessions_for(dir)
        .into_iter()
        .find(|s| s.id == id)
        .map(|s| s.lifecycle);
    assert!(
        matches!(lifecycle, Some(WireLifecycle::Failed { .. })),
        "the third crash gives up: {lifecycle:?}"
    );
}

/// #3229, US1.1 and US1.3 (FR-007): a coordinator in the structured view has the default window of
/// auto-compact at its start and at the respawn after a crash.
#[test]
fn a_structured_coordinator_has_the_default_window_at_its_start_and_its_respawn() {
    structured::fake_stream_cli();
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let mut session =
        structured::structured_session(micold_core::sessions::session::SessionLocation::Default);
    session.standing = Some(micold_core::workspaces::depth::Standing::coordinator_area());
    let id = session.id;
    let state = service(dir, vec![session]);
    structured::stream_script(dir, "exit 1\n");
    let had = |launch: &str| {
        let env = structured::record(dir, "env-record");
        assert!(
            env.lines()
                .any(|var| var == "CLAUDE_CODE_AUTO_COMPACT_WINDOW=180000"),
            "{launch}: {env}"
        );
    };

    state.start_session(id, LaunchMode::Fresh).expect("starts");
    starts_reach(dir, 1, "started");
    had("the start");
    structured::clear_records(dir);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while structured::starts(dir) == 1 {
        assert!(std::time::Instant::now() < deadline, "never respawned");
        std::thread::sleep(Duration::from_millis(50));
        state.supervise_exited_sessions();
    }
    had("the respawn after a crash");
    state.stop_session(id);
}

/// The stand-in records its start a moment after it is spawned.
fn starts_reach(dir: &std::path::Path, n: usize, what: &str) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while structured::starts(dir) < n {
        assert!(std::time::Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(structured::starts(dir), n, "{what}");
}
