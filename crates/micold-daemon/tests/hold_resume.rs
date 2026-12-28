//! #2996 (T058, FR-027, FR-028): a worker's daemon that starts again in the same pod keeps its
//! sessions from resuming until the orchestrator answers, and one that is asked to hold runs no turn
//! and begins none.
// unix-only: the stand-in CLI of support/structured.rs is a POSIX shell script on PATH.
#![cfg(unix)]

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::SinkExt;
use micold_core::coordination::work_order::{CAP_WORKER_HOLD, ORCHESTRATOR_CAPABILITIES};
use micold_core::platform::memory::NoSource;
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{
    ClientMsg, DaemonMsg, ErrorKind, HoldAnswer, OperationResult,
};
use micold_core::sessions::session::{SessionId, SessionLocation};
use micold_core::sessions::structured::input::Message;
use micold_core::sessions::terminal::LaunchMode;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::sessions::resume::{after_restore, startup, LaunchFuture, ResumeConfig};
use micold_daemon::sessions::resume_hold::{holds, linked};

#[path = "support/conn.rs"]
mod conn;
#[path = "support/history.rs"]
mod history;
#[path = "support/structured.rs"]
mod structured;
use conn::Client;
use structured::{fake_stream_cli, fixture, stdin_lines, stream_script, structured_session};

/// Long enough for what must not happen to have happened.
const A_WHILE: Duration = Duration::from_millis(300);

/// A daemon with one session at `project`'s root that answers each message with one turn, whose end
/// waits for `turn-<n>` when it is `gated`; it does not run yet.
fn daemon(project: &Path, gated: bool) -> (Arc<DaemonState>, SessionId) {
    fake_stream_cli();
    let session = structured_session(SessionLocation::Default);
    let id = session.id;
    let on = if gated {
        "on-message-gated"
    } else {
        "on-message"
    };
    let script = format!("{on} {}\n", fixture("text-turn.jsonl").display());
    stream_script(project, &script);
    let state = history::service(project, vec![session]);
    micold_daemon::platform::server::spawn_input_driver(Arc::clone(&state));
    (state, id)
}

/// [`daemon`] with its session running.
fn at_work(project: &Path, gated: bool) -> (Arc<DaemonState>, SessionId) {
    let (state, id) = daemon(project, gated);
    state.start_session(id, LaunchMode::Fresh).expect("starts");
    (state, id)
}

async fn ask(client: &mut Client, req: u64, msg: ClientMsg) -> DaemonMsg {
    client.send(Frame::Control(msg)).await.expect("sent");
    conn::answer(client, req).await
}

async fn hold(client: &mut Client, req: u64) -> HoldAnswer {
    match ask(client, req, ClientMsg::WorkerHold { req }).await {
        DaemonMsg::OperationOk {
            result: OperationResult::WorkerHold(answer),
            ..
        } => answer,
        other => panic!("answered: {other:?}"),
    }
}

async fn resume(client: &mut Client, req: u64, go: bool) {
    let answer = ask(client, req, ClientMsg::WorkerResume { req, go }).await;
    let ack = matches!(
        answer,
        DaemonMsg::OperationOk {
            result: OperationResult::Ack,
            ..
        }
    );
    assert!(ack, "{answer:?}");
}

/// Whether the stand-in in `project` got a user message with `text`.
fn got(project: &Path, text: &str) -> bool {
    stdin_lines(project).iter().any(|line| line.contains(text))
}

async fn until(what: &str, holds: impl Fn() -> bool) {
    for _ in 0..1000 {
        if holds() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("not in time: {what}");
}

/// `send` of `text` to `id`, as a client's message goes; whether it opened a turn at once.
fn say(state: &DaemonState, id: SessionId, text: &str) -> bool {
    let message = Message {
        text: text.into(),
        images: Vec::new(),
    };
    let delivery = state.submit_user_message(1, id, message).expect("taken");
    let at_once = delivery.is_some();
    if let Some(delivery) = delivery {
        state.deliver(delivery).expect("written");
    }
    at_once
}

/// FR-037: `worker.toml` beside the daemon's own file says whether a daemon holds. An older pair
/// has none.
#[test]
fn a_daemon_holds_from_its_second_start_in_a_pod_when_its_file_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("daemon.toml");
    let worker = dir.path().join("worker.toml");
    assert!(!holds(&config, Some(2)), "without the file");
    std::fs::write(&worker, "hold_resume = true\nlater = 1\n").unwrap();
    assert!(!holds(&config, Some(1)), "the first start has its values");
    assert!(!holds(&config, None), "it is not known to be a second one");
    assert!(holds(&config, Some(2)));
    assert!(holds(&config, Some(7)));
    for text in ["hold_resume = false\n", "", "not toml ["] {
        std::fs::write(&worker, text).unwrap();
        assert!(!holds(&config, Some(2)), "{text:?}");
    }
}

/// FR-028: what ran before is not resumed, however long it takes, until the orchestrator says go; the
/// facts say that it waits. A session that is restored late waits too.
#[tokio::test(flavor = "multi_thread")]
async fn the_resume_waits_for_the_orchestrator() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = daemon(project.path(), false);
    state.hold_resume();
    let facts = |state: &DaemonState| {
        let facts = micold_daemon::fleet::facts_readings::facts(state);
        facts.measured.resume_held
    };
    assert_eq!(facts(&state), Some(true));

    let done = Arc::new(Mutex::new(Vec::new()));
    let sweep = |name: &'static str| {
        let (state, done) = (Arc::clone(&state), Arc::clone(&done));
        tokio::spawn(async move {
            let launch = |_| Box::pin(std::future::ready(true)) as LaunchFuture;
            let config = ResumeConfig::default();
            if name == "startup" {
                startup(&state, config, &NoSource, None, &launch).await;
            } else {
                state.sweeps().restored(vec![id]);
                after_restore(&state, config, &NoSource, &launch).await;
            }
            done.lock().unwrap().push(name);
        })
    };
    sweep("startup");
    sweep("late");
    let mut link = conn::connect_link(&state).await;
    tokio::time::sleep(A_WHILE).await;
    resume(&mut link, 1, false).await;
    tokio::time::sleep(A_WHILE).await;
    assert_eq!(*done.lock().unwrap(), Vec::<&str>::new());
    let refused = state.start_session(id, LaunchMode::Resume);
    assert!(refused.is_err(), "nobody else starts it either");

    resume(&mut link, 2, true).await;
    until("both sweeps are done", || done.lock().unwrap().len() == 2).await;
    assert_eq!(facts(&state), None);
    // An answer that is repeated changes nothing.
    resume(&mut link, 3, true).await;
    state.start_session(id, LaunchMode::Fresh).expect("starts");
}

/// An orchestrator from before the hold, as after a rollback, never says go: a daemon that is linked
/// to one goes on by itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_does_not_hold_under_an_orchestrator_that_cannot_answer() {
    let project = tempfile::tempdir().unwrap();
    let (state, _) = daemon(project.path(), false);
    state.hold_resume();
    let all: std::collections::BTreeSet<String> = ORCHESTRATOR_CAPABILITIES
        .iter()
        .map(|listed| (*listed).to_owned())
        .collect();
    linked(&state, &all).await;
    assert!(state.turns_held(), "this one answers");
    let older = all.into_iter().filter(|c| c != CAP_WORKER_HOLD).collect();
    linked(&state, &older).await;
    assert!(!state.turns_held());
}

/// `Held`: no turn runs and none begins; what is sent meanwhile waits, and goes out after the go.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_daemon_begins_no_turn_until_it_may_go_on() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = at_work(project.path(), false);
    let mut link = conn::connect_link(&state).await;
    assert_eq!(hold(&mut link, 1).await, HoldAnswer::Held);
    assert_eq!(hold(&mut link, 2).await, HoldAnswer::Held, "asked again");
    assert!(!say(&state, id, "first"), "it is queued");
    assert!(!say(&state, id, "second"), "it is queued");
    tokio::time::sleep(A_WHILE).await;
    assert!(!got(project.path(), "first"));
    assert!(state.sessions_in_turn().is_empty());

    resume(&mut link, 3, true).await;
    until("both are read", || {
        got(project.path(), "first") && got(project.path(), "second")
    })
    .await;
}

/// `Busy`: the turn goes on and nothing is held; what is queued behind it begins the next one.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_that_runs_is_not_held() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = at_work(project.path(), true);
    let mut link = conn::connect_link(&state).await;
    assert!(say(&state, id, "first"));
    assert_eq!(hold(&mut link, 1).await, HoldAnswer::Busy);
    assert!(!say(&state, id, "second"));
    std::fs::write(project.path().join("turn-1"), "").unwrap();
    until("the second turn begins", || got(project.path(), "second")).await;
    assert_eq!(hold(&mut link, 2).await, HoldAnswer::Busy);
    std::fs::write(project.path().join("turn-2"), "").unwrap();
    until("the turn ended", || state.sessions_in_turn().is_empty()).await;
    assert_eq!(hold(&mut link, 3).await, HoldAnswer::Held);
}

/// A message and a hold at the same moment: either the turn begins and the hold is refused, or the
/// daemon is held and the message waits. Never both.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_hold_and_a_turn_at_the_same_moment_do_not_both_win() {
    for _ in 0..25 {
        let project = tempfile::tempdir().unwrap();
        let (state, id) = at_work(project.path(), true);
        let both = Arc::new(std::sync::Barrier::new(2));
        let (other, begin) = (Arc::clone(&state), Arc::clone(&both));
        let sent = tokio::task::spawn_blocking(move || {
            begin.wait();
            say(&other, id, "now")
        });
        let holding = Arc::clone(&state);
        let held = tokio::task::spawn_blocking(move || {
            both.wait();
            holding.hold_turns()
        });
        let (began, held) = (sent.await.unwrap(), held.await.unwrap());
        assert_eq!(began, held == HoldAnswer::Busy);
    }
}

/// Only the orchestrator's link holds a daemon.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_cannot_hold_a_daemon() {
    let project = tempfile::tempdir().unwrap();
    let (state, _) = daemon(project.path(), false);
    let mut client = conn::connect(&state).await;
    for (req, msg) in [
        (1, ClientMsg::WorkerHold { req: 1 }),
        (2, ClientMsg::WorkerResume { req: 2, go: true }),
    ] {
        let answer = ask(&mut client, req, msg).await;
        let refused = matches!(
            answer,
            DaemonMsg::OperationError {
                kind: ErrorKind::Refused,
                ..
            }
        );
        assert!(refused, "{answer:?}");
    }
}

/// T084, FR-021: a first session is made and answered while the start-up script runs, shows as
/// starting, and starts after it, whatever its result; a message is refused meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_starts_once_the_start_up_script_has_ended() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = daemon(project.path(), false);
    let go = project.path().join("go");
    let ran = project.path().join("ran");
    let script = format!(
        "while [ ! -e {} ]; do sleep 0.02; done\necho x >{}\nexit 1\n",
        go.display(),
        ran.display()
    );
    let file = micold_core::fleet::worker_file::WorkerFile {
        startup_script: Some(script),
        ..Default::default()
    };
    let limit = Duration::from_secs(60);
    micold_daemon::sessions::startup_script::begin(&state, file, limit);
    let mut link = conn::connect_link(&state).await;
    let start = ClientMsg::SessionStart {
        session: id,
        allow_additional_session: true,
    };
    link.send(Frame::Control(start)).await.unwrap();
    let message = |req| ClientMsg::SessionUserMessage {
        req,
        session: id,
        text: "work".into(),
        images: Vec::new(),
    };
    let refused = ask(&mut link, 1, message(1)).await;
    assert!(
        matches!(&refused, DaemonMsg::OperationError { detail: Some(why), .. } if why == "start_blocked"),
        "{refused:?}"
    );
    let create = ClientMsg::SessionCreate {
        req: 2,
        project: project.path().to_path_buf(),
        worktree_dir: String::new(),
        provider: micold_core::sessions::session::AiCli::ClaudeCode,
        allow_additional_session: true,
        kind: micold_core::sessions::session::SessionKind::Structured,
        permission_mode: Default::default(),
        first_prompt: None,
        model: Default::default(),
        effort: Default::default(),
        flow: None,
    };
    let made = match ask(&mut link, 2, create).await {
        DaemonMsg::OperationOk {
            result: OperationResult::SessionCreated { session },
            ..
        } => session,
        other => panic!("answered: {other:?}"),
    };
    tokio::time::sleep(A_WHILE).await;
    assert!(!state.is_hosted(id) && !state.is_hosted(made));
    let shown = format!("{:?}", state.catalog_snapshot());
    assert_eq!(shown.matches("lifecycle: Starting").count(), 2, "{shown}");

    std::fs::write(&go, "").unwrap();
    until("both run", || state.is_hosted(id) && state.is_hosted(made)).await;
    assert!(ran.exists(), "after the script");
    let taken = ask(&mut link, 3, message(3)).await;
    assert!(matches!(taken, DaemonMsg::OperationOk { .. }), "{taken:?}");
    until("it is read", || got(project.path(), "work")).await;
}

/// D94: neither hold ends the other. An answer of the orchestrator that ends no hold, as a repeated
/// one, does not let the sessions work while the script runs.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_without_a_hold_does_not_end_the_wait_for_the_script() {
    let project = tempfile::tempdir().unwrap();
    let (state, _) = daemon(project.path(), false);
    state.script_begins();
    let mut link = conn::connect_link(&state).await;
    resume(&mut link, 1, true).await;
    assert!(state.script_runs());
    assert_eq!(hold(&mut link, 2).await, HoldAnswer::Held);
    resume(&mut link, 3, true).await;
    resume(&mut link, 4, true).await;
    assert!(state.script_runs() && !state.turns_held());
}

/// D94: a hold that is taken in the moment in which the script ends stays.
#[test]
fn a_hold_taken_as_the_script_ends_stays() {
    let project = tempfile::tempdir().unwrap();
    let state = history::service(project.path(), Vec::new());
    let both = Arc::new(std::sync::Barrier::new(2));
    let (other, begin) = (Arc::clone(&state), Arc::clone(&both));
    let ends = std::thread::spawn(move || {
        for _ in 0..20_000 {
            begin.wait();
            other.script_ended();
            begin.wait();
        }
    });
    let mut lost = 0;
    for _ in 0..20_000 {
        state.script_begins();
        both.wait();
        let answer = state.hold_turns();
        both.wait();
        assert!(!state.script_runs());
        lost += usize::from(answer == HoldAnswer::Held && !state.turns_held());
        state.release_turns();
    }
    ends.join().unwrap();
    assert_eq!(lost, 0, "holds that were answered and did not stay");
}

/// A start that waits for the script is work that was taken: a hold is refused until it is done, so
/// it is not lost with the pod.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_that_waits_for_the_script_is_not_held() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = daemon(project.path(), false);
    state.script_begins();
    let started = begin_start(&state, id);
    assert_eq!(state.hold_turns(), HoldAnswer::Busy);
    tokio::time::sleep(A_WHILE).await;
    assert!(!started.is_finished());
    let ending = Arc::clone(&state);
    tokio::task::spawn_blocking(move || ending.script_ended())
        .await
        .unwrap();
    assert!(started.await.unwrap(), "it starts");
    assert!(state.is_hosted(id));

    // The other way round: what is asked for under a hold is refused at once, as without a script.
    let project = tempfile::tempdir().unwrap();
    let (state, id) = daemon(project.path(), false);
    state.script_begins();
    assert_eq!(state.hold_turns(), HoldAnswer::Held);
    let started = begin_start(&state, id);
    let refused = tokio::time::timeout(Duration::from_secs(20), started).await;
    assert!(!refused.expect("at once").unwrap());
}

/// A stop does not wait for the script that the start waits for, and the start does not come later.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_ends_a_start_that_waits_for_the_script() {
    use micold_daemon::workspaces::ops;
    let project = tempfile::tempdir().unwrap();
    let (state, id) = daemon(project.path(), false);
    state.script_begins();
    let in_time = Duration::from_secs(20);
    for from_the_tools in [false, true] {
        let started = begin_start(&state, id);
        tokio::time::sleep(A_WHILE).await;
        let stopping = Arc::clone(&state);
        let stopped = if from_the_tools {
            tokio::task::spawn_blocking(move || stopping.stop_session(id))
        } else {
            ops::stop_session(&state, id)
        };
        let known = tokio::time::timeout(in_time, stopped).await;
        assert!(known.expect("the stop does not wait").unwrap());
        assert!(!started.await.unwrap(), "it was called off");
        assert!(state.script_runs() && !state.is_hosted(id));
    }
    // A start after the stop is one of its own.
    let first = begin_start(&state, id);
    let stopped = ops::stop_session(&state, id);
    let second = begin_start(&state, id);
    assert!(stopped.await.unwrap() && !first.await.unwrap());
    let shown = format!("{:?}", state.catalog_snapshot());
    assert!(shown.contains("lifecycle: Starting"), "{shown}");
    let ending = Arc::clone(&state);
    tokio::task::spawn_blocking(move || ending.script_ended())
        .await
        .unwrap();
    assert!(second.await.unwrap() && state.is_hosted(id));
}

/// As a client's start does it.
fn begin_start(state: &Arc<DaemonState>, id: SessionId) -> tokio::task::JoinHandle<bool> {
    let additional = micold_core::sessions::occupancy::Additional::default();
    state.begin_start(id);
    micold_daemon::workspaces::ops::start_session(state, id, LaunchMode::Fresh, additional)
}
