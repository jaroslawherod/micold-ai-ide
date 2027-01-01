//! BUG-2995: a session whose process was replaced in the middle of a turn says so
//! (`SessionSummary::interrupted_at`), until its next turn begins or its process ends cleanly.
//!
//! Every restart loads the catalog from disk, so what is asserted is what was stored.

use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::platform::protocol::messages::SessionSummary;
use micold_core::sessions::agent_run::AgentSignal;
use micold_core::sessions::session::{AiCli, SessionId};
use micold_core::workspaces::store::{JsonFileStore, ProjectStore};
use micold_daemon::platform::state::DaemonState;
use micold_daemon::sessions::activity::{ActivityEvent, HookKind};

use crate::attention;
use attention::{
    catalog_on, idle_process, process_that_exits, session_id, state_on, summary, wait_dead,
    Service, OWED,
};

const A: u128 = 0xA;

fn started(id: &str) -> AgentSignal {
    AgentSignal::Started {
        provider: AiCli::ClaudeCode,
        agent_id: id.into(),
        agent_type: None,
    }
}

fn stopped(id: &str) -> AgentSignal {
    AgentSignal::Stopped {
        provider: AiCli::ClaudeCode,
        agent_id: id.into(),
        agent_type: None,
        transcript: None,
    }
}

/// The service that starts on `service`'s store after this one is gone, its process up again.
fn restarted(service: &Service, id: SessionId) -> DaemonState {
    let next = state_on(service.store.path());
    next.register_session(idle_process(id));
    next
}

fn of(state: &DaemonState, id: SessionId) -> SessionSummary {
    summary(&state.catalog_snapshot(), id)
}

/// Date `id`'s stored cut back to `at`, so a later one cannot read as the same second.
fn date_back(service: &Service, at: i64) {
    let store = JsonFileStore::at(service.store.path().join("projects.json"));
    let mut workspace = store.load().workspace;
    for session in workspace.sessions.values_mut().flatten() {
        assert!(session.interrupted_at.is_some(), "a cut is stored");
        session.interrupted_at = Some(at);
    }
    store.save(&workspace).expect("the catalog saves");
}

#[test]
fn a_restart_in_a_turn_marks_the_session_until_its_next_turn() {
    let a = session_id(A);
    let service = Service::with_sessions(&[a]);
    service.works(a);
    service.state.persist_attention();

    let next = restarted(&service, a);
    assert!(
        of(&next, a).interrupted_at.is_some(),
        "its turn was cut off"
    );

    next.note_activity(a, ActivityEvent::Hook(HookKind::UserPromptSubmit));
    assert_eq!(of(&next, a).interrupted_at, None, "a new turn began");
    next.note_activity(a, ActivityEvent::Hook(HookKind::Stop));
    next.persist_attention();
    let last = restarted(&service, a);
    assert_eq!(of(&last, a).interrupted_at, None, "and it ended");
}

#[test]
fn a_restart_between_turns_marks_nothing() {
    let a = session_id(A);
    let service = Service::with_sessions(&[a]);
    service.finishes_a_turn(a);
    service.state.persist_attention();
    assert_eq!(of(&restarted(&service, a), a).interrupted_at, None);
}

#[test]
fn an_agent_run_that_was_running_counts_as_an_open_turn() {
    let a = session_id(A);
    let service = Service::with_sessions(&[a]);
    service.finishes_a_turn(a);
    service.state.note_agent_signal(a, started("one"));
    service.state.persist_attention();
    assert!(of(&restarted(&service, a), a).interrupted_at.is_some());
}

#[test]
fn an_agent_run_that_ended_before_the_restart_does_not() {
    let a = session_id(A);
    let service = Service::with_sessions(&[a]);
    service.finishes_a_turn(a);
    service.state.note_agent_signal(a, started("one"));
    service.state.note_agent_signal(a, stopped("one"));
    service.state.persist_attention();
    assert_eq!(of(&restarted(&service, a), a).interrupted_at, None);
}

/// The second service finds `was_running` true already, so nothing but the mark itself makes it
/// write; the third reads what the second stored.
#[test]
fn a_second_restart_keeps_the_time_of_the_first() {
    const FIRST: i64 = 1_000;
    let a = session_id(A);
    let service = Service::with_sessions(&[a]);
    service.works(a);
    service.state.persist_attention();

    let second = restarted(&service, a);
    second.persist_attention();
    drop(second);
    date_back(&service, FIRST);

    let third = restarted(&service, a);
    third.persist_attention();
    assert_eq!(of(&third, a).interrupted_at, Some(FIRST));
}

/// The turn that opens as soon as the process is registered is a new one: the mark is made in the
/// lock section that registers it.
#[test]
fn a_turn_that_begins_right_after_the_start_is_not_marked() {
    let a = session_id(A);
    let service = Service::with_sessions(&[a]);
    service.state.persist_attention();
    let next = restarted(&service, a);
    next.note_activity(a, ActivityEvent::Hook(HookKind::UserPromptSubmit));
    assert_eq!(of(&next, a).interrupted_at, None);
}

#[test]
fn a_stop_on_request_in_a_turn_marks_the_next_start() {
    let a = session_id(A);
    let service = Service::with_sessions(&[a]);
    service.works(a);
    assert!(service.state.stop_session(a));
    service.state.persist_attention();
    assert_eq!(
        of(&service.state, a).interrupted_at,
        None,
        "not before it is started again"
    );
    let next = restarted(&service, a);
    let first = of(&next, a).interrupted_at;
    assert!(first.is_some());

    // While it is interrupted, a stop opens the turn again: the next start is a new cut.
    assert!(next.stop_session(a));
    next.persist_attention();
    assert_eq!(of(&next, a).interrupted_at, None);
    assert!(of(&restarted(&service, a), a).interrupted_at.is_some());
}

#[test]
fn a_clean_exit_leaves_nothing_to_take_up() {
    let a = session_id(A);
    let service = Service::with_processes(&[a], process_that_exits);
    service.works(a);
    wait_dead(&service.live[0]);
    service.state.supervise_exited_sessions();
    service.state.persist_attention();
    assert_eq!(of(&restarted(&service, a), a).interrupted_at, None);
}

/// The turn is stored without the supervisor's tick: this waits on the writer that a change wakes.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_is_stored_as_soon_as_it_begins() {
    let a = session_id(A);
    let service = Service::with_sessions(&[a]);
    let wanted = service.state.write_wanted();
    service.works(a);
    tokio::time::timeout(OWED, wanted.notified())
        .await
        .expect("a turn that begins asks for a write");
    service.state.note_agent_signal(a, started("one"));
    tokio::time::timeout(OWED, wanted.notified())
        .await
        .expect("so does an agent run");

    micold_daemon::platform::server::spawn_supervisor(Arc::clone(&service.state));
    let deadline = Instant::now() + OWED;
    while catalog_on(service.store.path())
        .workspace()
        .find_session(a)
        .is_none_or(|(_, s)| !s.in_turn)
    {
        assert!(Instant::now() < deadline, "the open turn was not stored");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// `state_since` tells one spell from the next, so what is typed meanwhile must not move it.
#[test]
fn input_moves_the_last_activity_and_not_the_spell() {
    let a = session_id(A);
    let service = Service::with_sessions(&[a]);
    service.finishes_a_turn(a);
    let before = of(&service.state, a);
    std::thread::sleep(Duration::from_millis(2_100));
    service.state.session_input(a, 0, b"x");
    let shell = micold_core::platform::protocol::messages::SessionProcess::Shell(
        micold_core::sessions::session::ShellInstanceId(1),
    );
    service.state.session_input_to(a, 1, b"x", Some(shell));
    let after = of(&service.state, a);
    assert!(after.last_activity_at > before.last_activity_at);
    assert_eq!(after.state_since, before.state_since);
    assert!(before.state_since.is_some());

    service.works(a);
    assert!(of(&service.state, a).state_since > before.state_since);
}

/// #3266: each start of a session's process is another `run`, also in another service.
#[test]
fn each_start_of_a_session_is_another_run() {
    let a = session_id(A);
    let service = Service::with_sessions(&[a]);
    let first = of(&service.state, a).run.expect("it runs");
    assert_eq!(
        of(&service.state, a).run,
        Some(first),
        "until it starts again"
    );

    service.state.register_session(idle_process(a));
    let second = of(&service.state, a).run.expect("it runs");
    assert_ne!(second, first);
    assert_ne!(of(&restarted(&service, a), a).run, Some(second));
}
