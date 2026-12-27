//! #2996 (FR-028): what reaches a terminal session while its worker's daemon holds every turn: typed
//! input waits and keeps its order, a submission is refused, and one that came first makes the
//! daemon busy.
// unix-only: only the line mode of a Unix terminal hands the stand-in each line as it was typed.
#![cfg(unix)]

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::platform::protocol::messages::HoldAnswer;
use micold_core::sessions::session::SessionId;
use micold_core::sessions::terminal::LaunchMode;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::workspaces::ops::{write_submission, Undelivered};

#[path = "support/history.rs"]
mod history;

/// Longer than what was typed counts as a turn that may begin.
const SETTLED: Duration = Duration::from_millis(2_100);

/// A daemon with a terminal session that records what is typed, and no turn about to begin.
fn at_work(project: &Path) -> (Arc<DaemonState>, SessionId) {
    history::fake_cli();
    let session = history::ai_session();
    let id = session.id;
    history::script(project, "touch ready\nwait\n");
    let state = history::service(project, vec![session]);
    state.start_session(id, LaunchMode::Fresh).expect("starts");
    history::wait_file(&project.join("ready"));
    std::thread::sleep(SETTLED);
    (state, id)
}

/// Wait until the session has read `want` and nothing else.
fn reads(project: &Path, want: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let typed = std::fs::read_to_string(project.join("stdin-record")).unwrap_or_default();
        if typed.len() >= want.len() || Instant::now() > deadline {
            assert_eq!(typed, want);
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn submit(state: &DaemonState, id: SessionId, text: &str) -> Result<(), Undelivered> {
    let pty = state.primary_pty(id).expect("it runs");
    write_submission(state, id, &pty, text, false)
}

/// Input that is typed while the hold ends does not overtake what waited, which would be dropped as
/// stale then.
#[test]
fn what_is_typed_while_the_hold_ends_keeps_its_order() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = at_work(project.path());
    assert_eq!(state.hold_turns(), HoldAnswer::Held);
    let line = |n: u64| format!("{n:04}\n");
    let (waiting, all) = (1_000, 3_000);
    for n in 1..=waiting {
        state.session_input(id, n, line(n).as_bytes());
    }
    let typing = Arc::clone(&state);
    let begin = Arc::new(std::sync::Barrier::new(2));
    let begun = Arc::clone(&begin);
    let types = std::thread::spawn(move || {
        begun.wait();
        for n in waiting + 1..=all {
            typing.session_input(id, n, line(n).as_bytes());
        }
    });
    begin.wait();
    state.release_turns();
    assert!(!state.turns_held());
    types.join().unwrap();
    let want: String = (1..=all).map(line).collect();
    reads(project.path(), &want);
}

/// A submission and a hold, in both orders: never is one typed while the daemon says that it holds.
#[test]
fn a_submission_is_refused_while_turns_are_held_and_makes_a_hold_wait_before() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = at_work(project.path());
    assert_eq!(state.hold_turns(), HoldAnswer::Held);
    let refused = submit(&state, id, "held");
    assert!(matches!(refused, Err(Undelivered::Held)), "{refused:?}");
    state.release_turns();

    submit(&state, id, "first").expect("typed");
    assert_eq!(state.hold_turns(), HoldAnswer::Busy);
    reads(project.path(), "first\n");
}

/// What waited is typed at the end of a hold, so another hold right after it is refused.
#[test]
fn input_that_waited_counts_as_typed_when_the_hold_ends() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = at_work(project.path());
    assert_eq!(state.hold_turns(), HoldAnswer::Held);
    let ((), told) = history::logged_warnings(|| {
        for n in 1..=3 {
            state.session_input(id, n, b"a\n");
        }
    });
    let waits = |line: &&String| line.contains("typed input waits");
    assert_eq!(told.iter().filter(waits).count(), 2, "{told:?}");
    std::thread::sleep(SETTLED);
    state.release_turns();
    assert_eq!(state.hold_turns(), HoldAnswer::Busy);
    reads(project.path(), "a\na\na\n");
}
