//! T036, the daemon's places (#2816, FR-017; research R10 items 1 to 3): a token handed to a session
//! is not in the events of it that are streamed and saved, in its saved terminal history, or, once
//! the turn is over, in the files its CLI keeps. The values are masked in place, so the CLI goes on
//! appending to a whole file.
// unix-only: the stand-in CLI of support/structured.rs is a POSIX script on PATH.
#![cfg(unix)]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::access::scoped_credential::SecretToken;
use micold_core::coordination::work_order::{HandedToken, TaskId};
use micold_core::sessions::session::{AiCli, Session, SessionId, SessionLocation};
use micold_core::sessions::terminal::LaunchMode;
use micold_core::sessions::terminal_history::{EventsLoad, HistoryStore, LoadOutcome};
use micold_daemon::platform::state::DaemonState;
use micold_daemon::sessions::hooks::{self, HookReceiver};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[path = "support/conn.rs"]
mod conn;
#[path = "support/history.rs"]
mod history;
#[path = "support/structured.rs"]
mod structured;
use structured::{fake_stream_cli, stream_script, structured_session};

const OLD: &str = "ghp_the_token_before_it_was_replaced";
const NEW: &str = "ghp_the_token_after_it_was_replaced_";

/// The CLI's configuration directory of every test here; each has a session directory of its own.
fn claude_dir() -> &'static Path {
    static DIR: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        fake_stream_cli();
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("CLAUDE_CONFIG_DIR", dir.path());
        dir
    })
    .path()
}

struct Case {
    project: tempfile::TempDir,
    history: tempfile::TempDir,
    session: Session,
}

impl Case {
    fn new(session: Session, script: &str) -> Self {
        claude_dir();
        let project = tempfile::tempdir().unwrap();
        stream_script(project.path(), script);
        Self {
            project,
            history: tempfile::tempdir().unwrap(),
            session,
        }
    }

    fn structured(script: &str) -> Self {
        Self::new(structured_session(SessionLocation::Default), script)
    }

    fn id(&self) -> SessionId {
        self.session.id
    }

    /// A daemon with the session, in whose directory [`OLD`] and then [`NEW`] were handed over.
    fn daemon(&self) -> Arc<DaemonState> {
        self.daemon_in(self.project.path())
    }

    /// [`Self::daemon`] with the tokens handed over in `at`.
    fn daemon_in(&self, at: &Path) -> Arc<DaemonState> {
        let (project, sessions) = (self.project.path(), vec![self.session.clone()]);
        let state = history::service_saving(project, sessions, self.history.path());
        let task = TaskId::new("t1");
        let hand = |value: &str| {
            let token = HandedToken::new("org", SecretToken::new(value));
            state
                .begin_session_task(&task, "app", Some(&token), &[], &[], None, at)
                .unwrap();
        };
        hand(OLD);
        hand(NEW);
        state
    }

    /// Where the CLI keeps the conversations of the sessions in `at`.
    fn store_of(at: &Path) -> PathBuf {
        let at = at.to_string_lossy();
        let key: String = at
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        claude_dir().join("projects").join(key)
    }

    /// The conversation and a subagent's of it, each with a line that holds both tokens.
    fn recorded(&self) -> [PathBuf; 2] {
        self.recorded_in(self.project.path())
    }

    fn recorded_in(&self, at: &Path) -> [PathBuf; 2] {
        let conversation = Self::store_of(at).join(self.id().to_string());
        let files = [
            conversation.with_extension("jsonl"),
            conversation.join("subagents/agent-1.jsonl"),
        ];
        for file in &files {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, recorded_line()).unwrap();
        }
        files
    }
}

fn recorded_line() -> String {
    format!("{{\"type\":\"user\",\"text\":\"printed {OLD} and {NEW}\"}}\n")
}

fn masked_line() -> String {
    let stars = "*".repeat(OLD.len());
    recorded_line().replace(OLD, &stars).replace(NEW, &stars)
}

fn read(file: &Path) -> String {
    std::fs::read_to_string(file).unwrap()
}

fn eventually(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn holds_none(text: &str) -> bool {
    !text.contains(OLD) && !text.contains(NEW)
}

/// Post `body` to the hook receiver as `session`'s CLI does.
async fn post(addr: std::net::SocketAddr, token: &str, session: SessionId, body: &str) -> String {
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let request = format!(
        "POST /hook/{session} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    let body = answer.split_once("\r\n\r\n").map(|(_, body)| body);
    body.unwrap_or_default().to_owned()
}

/// The address of the hook receiver of `state` and `session`'s bearer token there.
async fn hooks_of(
    case: &Case,
    state: &Arc<DaemonState>,
) -> (std::net::SocketAddr, String, SessionId) {
    let (receiver, listener) = HookReceiver::bind(case.history.path().join("hooks"))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let token = receiver.token_for(case.id());
    tokio::spawn(hooks::serve(listener, receiver.tokens(), Arc::clone(state)));
    state.set_hooks(receiver);
    (addr, token, case.id())
}

#[test]
fn a_structured_sessions_events_hold_no_token_in_the_stream_or_on_disk() {
    let case = Case::structured(&format!("first {OLD}\nthen {NEW}\nlast line\n"));
    let state = case.daemon();
    state.start_session(case.id(), LaunchMode::Fresh).unwrap();
    let stream = state.event_stream(case.id()).unwrap();
    let streamed = || format!("{:?}", stream.saved_snapshot().1);
    eventually("the CLI's lines", || streamed().contains("last line"));
    assert!(streamed().contains("first ****"), "{}", streamed());
    assert!(holds_none(&streamed()), "{}", streamed());

    state.stop_session(case.id());
    let store = HistoryStore::new(case.history.path().to_path_buf(), false);
    let EventsLoad::Events { events, .. } = store.load_events(case.id()) else {
        panic!("nothing saved");
    };
    let saved = format!("{events:?}");
    assert!(saved.contains("then ****") && holds_none(&saved), "{saved}");
}

/// What the model writes arrives in pieces, and a token in several of them.
#[test]
fn a_token_that_the_cli_streams_in_pieces_is_not_kept_either() {
    fn piece(text: &str) -> String {
        let delta = serde_json::json!({"type":"stream_event","event":{"type":"content_block_delta",
            "index":0,"delta":{"type":"text_delta","text":text}}});
        format!("{delta}\n")
    }
    let (start, middle, end) = (&NEW[..12], &NEW[12..20], &NEW[20..]);
    let script: String = ["it is ", start, middle, end, " you see"]
        .map(piece)
        .concat();
    let case = Case::structured(&(script + "last line\n"));
    let state = case.daemon();
    state.start_session(case.id(), LaunchMode::Fresh).unwrap();
    let stream = state.event_stream(case.id()).unwrap();
    let streamed = || format!("{:?}", stream.saved_snapshot().1);
    eventually("the CLI's lines", || streamed().contains("last line"));
    let streamed = streamed();
    assert!(streamed.contains("it is ") && streamed.contains(" you see"));
    for piece in [start, middle, end] {
        assert!(!streamed.contains(piece), "{piece}: {streamed}");
    }
    state.stop_session(case.id());
}

#[test]
fn a_saved_terminal_history_holds_no_token() {
    let mut session = Session::start_new(SessionLocation::Default, AiCli::ClaudeCode);
    session.set_mode(micold_core::sessions::session::TerminalMode::AiCli);
    let case = Case::new(session, &format!("first {OLD}\nthen {NEW}\nlast line\n"));
    let state = case.daemon();
    state.start_session(case.id(), LaunchMode::Fresh).unwrap();
    history::history_showing(&state, case.id(), "last line");
    state.stop_session(case.id());
    let store = HistoryStore::new(case.history.path().to_path_buf(), false);
    let LoadOutcome::History(saved) = store.load(case.id()) else {
        panic!("nothing saved");
    };
    let saved = history::texts(&saved).join("\n");
    assert!(saved.contains("then ****") && holds_none(&saved), "{saved}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_clis_files_are_masked_in_place_at_a_turns_end_while_it_appends() {
    let case = Case::structured("");
    let state = case.daemon();
    let files = case.recorded();
    let (addr, token, session) = hooks_of(&case, &state).await;
    // The CLI goes on writing: its lines come after the masked one, whole.
    let conversation = files[0].clone();
    let appending = std::thread::spawn(move || {
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(conversation)
            .unwrap();
        for n in 0..400 {
            writeln!(file, "{{\"line\":{n}}}").unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    post(addr, &token, session, r#"{"hook_event_name":"Stop"}"#).await;
    eventually("both files masked", || {
        files.iter().all(|f| holds_none(&read(f)))
    });
    appending.join().unwrap();
    let lines: String = (0..400).map(|n| format!("{{\"line\":{n}}}\n")).collect();
    assert_eq!(read(&files[0]), masked_line() + &lines);
    assert_eq!(read(&files[1]), masked_line());
}

/// The CLI had written half of a value when a turn ended, and the rest by the next one.
#[tokio::test(flavor = "multi_thread")]
async fn a_token_cut_between_two_passes_over_a_file_is_masked_by_the_second() {
    let case = Case::structured("");
    let state = case.daemon();
    let [file, _] = case.recorded();
    let (first, rest) = OLD.split_at(OLD.len() / 2);
    let append = |text: &str| {
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&file)
            .unwrap();
        write!(file, "{text}").unwrap();
    };
    append(&format!("then {first}"));
    let (addr, token, session) = hooks_of(&case, &state).await;
    post(addr, &token, session, r#"{"hook_event_name":"Stop"}"#).await;
    // The whole values of the line before are masked: the first pass has read the file.
    eventually("the first pass", || read(&file).starts_with(&masked_line()));
    append(&format!("{rest}\n"));
    post(addr, &token, session, r#"{"hook_event_name":"Stop"}"#).await;
    eventually("the value that was cut", || holds_none(&read(&file)));
    let expected = format!("{}then {}\n", masked_line(), "*".repeat(OLD.len()));
    assert_eq!(read(&file), expected);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_subagents_file_is_masked_when_it_stops_and_no_file_outside_the_clis_directory() {
    let case = Case::structured("");
    let state = case.daemon();
    let (addr, token, session) = hooks_of(&case, &state).await;
    let outside = case.project.path().join("notes.jsonl");
    std::fs::write(&outside, recorded_line()).unwrap();
    // A name inside the CLI's directory that leads outside it.
    let elsewhere = claude_dir().join("projects/elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let link = elsewhere.join(format!("{session}.jsonl"));
    std::os::unix::fs::symlink(&outside, &link).unwrap();
    let agent = elsewhere.join(format!("agent-{session}.jsonl"));
    std::fs::write(&agent, recorded_line()).unwrap();
    for file in [&outside, &link, &agent] {
        let body = serde_json::json!({"hook_event_name":"SubagentStop","agent_id":"a1",
            "agent_transcript_path":file});
        post(addr, &token, session, &body.to_string()).await;
    }
    eventually("the agent's file masked", || read(&agent) == masked_line());
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(read(&outside), recorded_line());
}

/// The CLI puts the answer's output in the place of what the tool printed, in its files and before
/// the model reads it (research R10).
#[tokio::test(flavor = "multi_thread")]
async fn a_tools_output_goes_back_to_the_cli_without_the_token() {
    let case = Case::structured("");
    let state = case.daemon();
    let (addr, token, session) = hooks_of(&case, &state).await;
    let used = |stdout: &str| {
        serde_json::json!({"hook_event_name":"PostToolUse","tool_name":"Bash",
            "tool_response":{"stdout":stdout,"stderr":"","interrupted":false}})
        .to_string()
    };
    let answer = post(addr, &token, session, &used(&format!("it is {NEW}\n"))).await;
    let answer: serde_json::Value = serde_json::from_str(&answer).expect("a JSON answer");
    let stars = "*".repeat(NEW.len());
    assert_eq!(
        answer["hookSpecificOutput"],
        serde_json::json!({"hookEventName":"PostToolUse","updatedToolOutput":
            {"stdout":format!("it is {stars}\n"),"stderr":"","interrupted":false}})
    );
    // Nothing to mask, nothing to replace.
    let answer = post(addr, &token, session, &used("ok")).await;
    assert!(!answer.contains("hookSpecificOutput"), "{answer}");
}

/// The turn's last lines, which a structured session's CLI writes about when its result is out.
#[test]
fn a_structured_turns_end_masks_the_files() {
    let case = Case::structured("");
    let state = case.daemon();
    state.start_session(case.id(), LaunchMode::Fresh).unwrap();
    let files = case.recorded();
    let closed = micold_daemon::sessions::structured::TurnClosed {
        session: case.id(),
        process: 1,
        turn: None,
        interrupted: false,
        by: micold_daemon::sessions::structured::ClosedBy::Result,
        closing_text: None,
    };
    state.turn_closed(closed, None);
    eventually("both files masked", || {
        files.iter().all(|f| read(f) == masked_line())
    });
    state.stop_session(case.id());
}

/// A daemon that stopped in the middle of a turn left the value there; it is gone before the CLI
/// reads the conversation again, and whenever a session ends.
#[test]
fn the_files_are_masked_before_a_resume_and_when_the_session_ends() {
    let case = Case::structured("");
    let state = case.daemon();
    let files = case.recorded();
    state.start_session(case.id(), LaunchMode::Resume).unwrap();
    for file in &files {
        assert_eq!(read(file), masked_line(), "before the resume");
    }
    for file in &files {
        let mut file = std::fs::OpenOptions::new().append(true).open(file).unwrap();
        file.write_all(recorded_line().as_bytes()).unwrap();
    }
    state.stop_session(case.id());
    for file in &files {
        assert_eq!(read(file), masked_line().repeat(2), "at the end");
    }
}

/// A running session that is removed for good ends like a stopped one: its CLI's files are masked
/// once nothing writes to them any more, however it is removed.
#[test]
fn the_files_of_a_removed_session_are_masked() {
    type Remove = fn(&DaemonState, &Case);
    let ways: [(&str, SessionLocation, Remove); 3] = [
        ("deleted", SessionLocation::Default, |state, case| {
            state.delete_session(case.id()).unwrap();
        }),
        (
            "its project removed",
            SessionLocation::Default,
            |state, case| {
                state.forget_project(case.project.path()).unwrap();
            },
        ),
        (
            "its worktree removed",
            SessionLocation::Worktree("wt".into()),
            |state, case| {
                state
                    .archive_and_remove_worktree_sessions(case.project.path(), "wt")
                    .unwrap();
            },
        ),
    ];
    for (how, location, remove) in ways {
        let session = structured_session(location.clone());
        let case = Case::new(session, "");
        let cwd = location.cwd(case.project.path());
        std::fs::create_dir_all(&cwd).unwrap();
        stream_script(&cwd, "");
        let state = case.daemon_in(&cwd);
        state.start_session(case.id(), LaunchMode::Fresh).unwrap();
        let files = case.recorded_in(&cwd);
        // No task holds the directory any more, so removing its last session lets the tokens go.
        state.end_task(&TaskId::new("t1"));
        remove(&state, &case);
        for file in &files {
            assert_eq!(read(file), masked_line(), "{how}");
        }
        // And they are gone: a later line is none of the daemon's business.
        assert!(state.masks_nothing(), "{how}: the tokens are kept");
    }
}

/// #2901 FR-013: the question with which a turn ends leaves the daemon in the session's summary.
#[tokio::test(flavor = "multi_thread")]
async fn a_token_in_the_question_of_a_turn_is_masked_in_the_summary() {
    let result = serde_json::json!({"type":"result","subtype":"success","is_error":false,
        "result":format!("Is {OLD} or {NEW} the right one?")});
    let case = Case::structured(&format!("{result}\n"));
    let state = case.daemon();
    micold_daemon::platform::server::spawn_input_driver(Arc::clone(&state));
    state.start_session(case.id(), LaunchMode::Fresh).unwrap();
    let asked = || {
        let projects = state.catalog_snapshot().projects;
        let mut all = projects.into_iter().flat_map(|p| p.sessions);
        all.find(|s| s.id == case.id())?.closing_question
    };
    eventually("the question", || asked().is_some());
    let (old, new) = ("*".repeat(OLD.len()), "*".repeat(NEW.len()));
    assert_eq!(
        asked().unwrap().text,
        format!("Is {old} or {new} the right one?")
    );
    state.stop_session(case.id());
}
