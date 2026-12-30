//! Feature 938, milestone M2 (T014): a structured Claude Code session spawned over pipes streams the
//! stand-in's stdout to viewing clients as typed events, with a terminal session's launch.
//!
//! Every case runs the stand-in of `support/structured.rs` (R12), first on `PATH` for the whole test
//! process, scripted per project through `.fake-stream`.
// unix-only: the stand-in CLI of support/structured.rs is a POSIX shell script on PATH.
#![cfg(unix)]

use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use futures_util::SinkExt;
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{
    ActivitySignal, ClientMsg, DaemonMsg, OperationResult, WireLifecycle,
};
use micold_core::sessions::session::{AiCli, KindRefusal, SessionId, SessionKind, SessionLocation};
use micold_core::sessions::structured::{StructuredEvent, UserMessageRefusal};
use micold_core::sessions::terminal::LaunchMode;
use micold_daemon::platform::state::DaemonState;
use tracing_subscriber::fmt::MakeWriter;

#[path = "support/conn.rs"]
mod conn;
#[path = "support/history.rs"]
mod history;
#[path = "support/mcp.rs"]
mod mcp;
#[path = "support/structured.rs"]
mod structured;
use conn::{answer, connect, Client};
use history::{ai_session, service};
use structured::{
    events_of, events_until, fake_stream_cli, fixture, fixture_events, record, seqs_increase,
    stdin_lines, stream_script, structured_session, viewer, RECORDED,
};

/// The seven structured arguments, in order (FR-005).
const STRUCTURED_ARGS: [&str; 7] = [
    "-p",
    "--input-format",
    "stream-json",
    "--output-format",
    "stream-json",
    "--verbose",
    "--include-partial-messages",
];

/// Arguments a structured session must never carry (FR-006a).
const PERMISSION_OVERRIDES: [&str; 5] = [
    "--permission-mode",
    "--allowedTools",
    "--disallowedTools",
    "--dangerously-skip-permissions",
    "--permission-prompt-tool",
];

/// What every structured launch adds so a later switch to Bypass is reachable (#942 R6).
const BYPASS_REACHABLE: &str = "--allow-dangerously-skip-permissions";

#[derive(Clone, Default)]
struct LogBuffer(Arc<Mutex<Vec<u8>>>);

impl io::Write for LogBuffer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for LogBuffer {
    type Writer = LogBuffer;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

/// The daemon's log for this test process: a global subscriber, because the stderr reader logs from
/// its own thread.
fn daemon_log() -> &'static LogBuffer {
    static LOG: OnceLock<LogBuffer> = OnceLock::new();
    LOG.get_or_init(|| {
        let buffer = LogBuffer::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(buffer.clone())
            .with_ansi(false)
            .with_max_level(tracing::Level::INFO)
            .finish();
        tracing::subscriber::set_global_default(subscriber).expect("one global subscriber");
        buffer
    })
}

fn log_text() -> String {
    String::from_utf8_lossy(&daemon_log().0.lock().unwrap()).into_owned()
}

/// A service with one structured session at `project`'s root, started with `script`.
fn started(project: &Path, script: &str) -> (Arc<DaemonState>, SessionId) {
    fake_stream_cli();
    let session = structured_session(SessionLocation::Default);
    let id = session.id;
    let state = service(project, vec![session]);
    stream_script(project, script);
    state.start_session(id, LaunchMode::Fresh).expect("starts");
    (state, id)
}

/// `text` with every form of `id` replaced by `<id>`, so two sessions' records compare.
fn without_id(text: &str, id: SessionId) -> String {
    text.replace(&id.0.to_string(), "<id>")
        .replace(&id.0.simple().to_string(), "<id>")
}

fn replay(name: &str) -> String {
    format!("replay {}\n", fixture(name).display())
}

fn complete(expected: usize) -> impl Fn(&[structured::Received]) -> bool {
    move |got| got.len() >= expected
}

/// (a) FR-005, FR-006, FR-006a: the argv, cwd and environment of a terminal session at the same
/// location, behind the seven structured arguments, with no permission override. #942 (plan
/// *SC-007*) supersedes FR-006a in one point: every structured launch also carries
/// `--allow-dangerously-skip-permissions`, so a later switch to Bypass is reachable (R6); unbound,
/// it names no prompt tool.
#[test]
fn a_structured_launch_is_the_terminal_launch_behind_the_structured_args() {
    fake_stream_cli();
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let terminal = ai_session();
    let structured = structured_session(SessionLocation::Default);
    let (t, s) = (terminal.id, structured.id);
    let state = service(dir, vec![terminal, structured]);
    stream_script(dir, "");

    state
        .start_session(t, LaunchMode::Fresh)
        .expect("terminal starts");
    let records: Vec<String> = ["argv-record", "cwd-record", "env-record"]
        .iter()
        .map(|name| without_id(&record(dir, name), t))
        .collect();
    assert!(state.stop_session(t));
    structured::clear_records(dir);

    state
        .start_session_gated(
            s,
            LaunchMode::Fresh,
            micold_core::sessions::occupancy::Additional::Yes,
        )
        .expect("structured starts");
    let argv = record(dir, "argv-record");
    let args: Vec<&str> = argv.lines().collect();
    assert_eq!(
        args[..7],
        STRUCTURED_ARGS,
        "the structured args first: {args:#?}"
    );
    let id_at = args
        .iter()
        .position(|a| *a == "--session-id")
        .expect("--session-id");
    assert_eq!(args[id_at + 1], s.0.to_string(), "its own identity handle");
    assert_eq!(
        args.contains(&"--settings"),
        records[0].lines().any(|a| a == "--settings"),
        "the hook file, the one source of activity and attention, exactly when a terminal has it"
    );
    for flag in PERMISSION_OVERRIDES {
        assert!(!args.contains(&flag), "no {flag}: {args:#?}");
    }
    assert_eq!(
        args.iter().filter(|a| **a == BYPASS_REACHABLE).count(),
        1,
        "{BYPASS_REACHABLE} once: {args:#?}"
    );
    let rest: Vec<&str> = args[7..]
        .iter()
        .copied()
        .filter(|a| *a != BYPASS_REACHABLE)
        .collect();
    let rest = rest.join("\n") + "\n";
    assert_eq!(
        without_id(&rest, s),
        records[0],
        "the rest is the terminal session's argv, --mcp-config last as there"
    );
    assert_eq!(without_id(&record(dir, "cwd-record"), s), records[1]);
    assert_eq!(without_id(&record(dir, "env-record"), s), records[2]);
    state.stop_session(s);
}

/// Feature 944 T018 (research R5, D8): a structured Claude Code session runs with its subagents'
/// text forwarded, behind #938's seven structured arguments unchanged; a terminal session at the
/// same location does not.
#[test]
fn a_structured_launch_forwards_subagent_text() {
    fake_stream_cli();
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let terminal = ai_session();
    let structured = structured_session(SessionLocation::Default);
    let (t, s) = (terminal.id, structured.id);
    let state = service(dir, vec![terminal, structured]);
    stream_script(dir, "");

    state
        .start_session(t, LaunchMode::Fresh)
        .expect("terminal starts");
    // A terminal session gets the variable only as it inherits it from the test's own environment.
    let inherited = match std::env::var("CLAUDE_CODE_FORWARD_SUBAGENT_TEXT") {
        Ok(value) => format!("CLAUDE_CODE_FORWARD_SUBAGENT_TEXT={value}\n"),
        Err(_) => "CLAUDE_CODE_FORWARD_SUBAGENT_TEXT\n".to_string(),
    };
    assert_eq!(
        record(dir, "forward-record"),
        inherited,
        "a terminal session is launched as before"
    );
    assert!(state.stop_session(t));
    structured::clear_records(dir);

    state
        .start_session_gated(
            s,
            LaunchMode::Fresh,
            micold_core::sessions::occupancy::Additional::Yes,
        )
        .expect("structured starts");
    assert_eq!(
        record(dir, "forward-record"),
        "CLAUDE_CODE_FORWARD_SUBAGENT_TEXT=1\n"
    );
    let argv = record(dir, "argv-record");
    let args: Vec<&str> = argv.lines().collect();
    assert_eq!(args[..7], STRUCTURED_ARGS, "{args:#?}");
    state.stop_session(s);
}

/// #942 T028, T067 (plan *SC-007*, superseding FR-006a's refusal): a bound structured session
/// names the prompt tool, carries the Bypass flag once and no `--permission-mode` (Default), the
/// prompt tool before the binding, which stays last, and its binding waits as long as the prompt
/// tool may (R3).
#[tokio::test(flavor = "multi_thread")]
async fn a_bound_structured_launch_names_the_prompt_tool() {
    fake_stream_cli();
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let session = structured_session(SessionLocation::Default);
    let id = session.id;
    let state = service(dir, vec![session]);
    let bindings = tempfile::tempdir().unwrap();
    mcp::serve_tool_server(&state, bindings.path().to_path_buf()).await;
    stream_script(dir, "");
    let starting = Arc::clone(&state);
    tokio::task::spawn_blocking(move || starting.start_session(id, LaunchMode::Fresh))
        .await
        .unwrap()
        .expect("starts");
    let argv = record(dir, "argv-record");
    let args: Vec<&str> = argv.lines().collect();
    assert_eq!(
        args.iter().filter(|a| **a == BYPASS_REACHABLE).count(),
        1,
        "{args:#?}"
    );
    assert!(!args.contains(&"--permission-mode"), "Default: {args:#?}");
    let tool_at = args
        .iter()
        .position(|a| *a == "--permission-prompt-tool")
        .expect("names the prompt tool");
    let config_at = args
        .iter()
        .position(|a| *a == "--mcp-config")
        .expect("bound");
    // Its file, the allowed tools and the `micold` command (#3180) follow.
    assert_eq!(config_at, args.len() - 5, "the binding is last: {args:#?}");
    assert_eq!(args[tool_at + 1], "mcp__micold__permission_prompt");
    assert!(tool_at < config_at, "before the binding: {args:#?}");
    let binding: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(args[config_at + 1]).unwrap()).unwrap();
    assert_eq!(
        binding["mcpServers"]["micold"]["timeout"],
        serde_json::json!(2_147_483_647u64)
    );
    let stopping = Arc::clone(&state);
    tokio::task::spawn_blocking(move || stopping.stop_session(id))
        .await
        .unwrap();
}

/// (b) SC-001, FR-016: every recorded fixture's lines reach a viewer as one typed event each, in
/// order, with strictly increasing seq; a second viewer receives the same.
#[tokio::test(flavor = "multi_thread")]
async fn every_recorded_fixture_reaches_two_viewers_in_order() {
    for name in RECORDED {
        let project = tempfile::tempdir().unwrap();
        let (state, id) = started(project.path(), &replay(name));
        let expected = fixture_events(name);
        let mut first = viewer(&state, project.path(), id).await;
        let mut second = viewer(&state, project.path(), id).await;
        for client in [&mut first, &mut second] {
            let got = events_until(client, id, complete(expected.len())).await;
            assert_eq!(events_of(&got), expected, "{name}");
            assert!(seqs_increase(&got), "{name}: seqs strictly increase");
        }
        state.stop_session(id);
    }
}

/// (c) SC-006: an event written while the turn runs reaches the client before the result is
/// written.
#[tokio::test(flavor = "multi_thread")]
async fn an_assistant_event_arrives_before_the_turns_result_is_written() {
    let project = tempfile::tempdir().unwrap();
    let lines = structured::fixture_lines("text-turn.jsonl");
    let result_at = lines
        .iter()
        .position(|l| l.contains("\"type\":\"result\""))
        .expect("the fixture ends its turn with a result");
    let mut script: Vec<String> = lines[..result_at].to_vec();
    script.push("pause 1500".into());
    script.extend(lines[result_at..].iter().cloned());
    let (state, id) = started(project.path(), &(script.join("\n") + "\n"));
    let mut client = viewer(&state, project.path(), id).await;
    let got = events_until(&mut client, id, |got| {
        got.iter()
            .any(|r| matches!(r.event.event, StructuredEvent::Result { .. }))
    })
    .await;
    let assistant = got
        .iter()
        .find(|r| matches!(r.event.event, StructuredEvent::Assistant { .. }))
        .expect("an assistant event");
    let result = got
        .iter()
        .find(|r| matches!(r.event.event, StructuredEvent::Result { .. }))
        .unwrap();
    assert!(
        result.at.duration_since(assistant.at) >= Duration::from_millis(1000),
        "the assistant event came as it was written, not with the result"
    );
    state.stop_session(id);
}

/// #2286 M9: the context a turn's `result` read is on the session's summary, which is what the
/// orchestrator's `context_full` rule reads; before the result there is none.
#[tokio::test(flavor = "multi_thread")]
async fn a_turns_result_puts_the_context_it_read_on_the_session_summary() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = started(project.path(), &replay("text-turn.jsonl"));
    let mut client = viewer(&state, project.path(), id).await;
    let _ = events_until(&mut client, id, |got| {
        got.iter()
            .any(|r| matches!(r.event.event, StructuredEvent::Result { .. }))
    })
    .await;
    let summary = state
        .catalog_snapshot()
        .projects
        .into_iter()
        .flat_map(|p| p.sessions)
        .find(|s| s.id == id)
        .expect("the session is listed");
    assert!(
        summary.context_tokens.is_some_and(|t| t > 0),
        "{:?}",
        summary.context_tokens
    );
    state.stop_session(id);
}

/// #3157: a tool call that prints nothing for a long time is activity while it runs; once it has
/// its result, silence counts again.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_silent_tool_call_keeps_the_session_active_until_its_result() {
    let call = r#"{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"cargo test"}}]}}"#;
    let answer = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_1","content":"ok"}]}}"#;
    let project = tempfile::tempdir().unwrap();
    let script = format!("await-stdin\n{call}\nawait-file answer\n{answer}\n");
    let (state, id) = started(project.path(), &script);
    let mut client = viewer(&state, project.path(), id).await;
    state.send_user_message(id, "go").expect("sent");
    let _ = events_until(&mut client, id, |got| {
        got.iter()
            .any(|r| matches!(r.event.event, StructuredEvent::Assistant { .. }))
    })
    .await;
    // How long ago the summary says the session was last active, after a silence.
    let silence = || async {
        tokio::time::sleep(Duration::from_millis(3_100)).await;
        let summary = state
            .catalog_snapshot()
            .projects
            .into_iter()
            .flat_map(|p| p.sessions)
            .find(|s| s.id == id)
            .expect("the session is listed");
        assert_eq!(summary.activity, ActivitySignal::Working);
        let at = summary.last_activity_at.expect("a live session says when");
        micold_daemon::platform::state::unix_secs() - at
    };

    // Nothing changes during the call, so the activity is pushed on a clock of its own.
    let every = Duration::from_secs(1);
    assert!(!state.activity_refresh_due(every), "the clock only starts");
    let during = silence().await;
    assert!(state.activity_refresh_due(every));
    assert!(!state.activity_refresh_due(every), "once in that time");
    assert!(during <= 1, "silent for {during} s during a tool call");
    std::fs::write(project.path().join("answer"), "").unwrap();
    let _ = events_until(&mut client, id, |got| {
        got.iter()
            .any(|r| matches!(r.event.event, StructuredEvent::User { .. }))
    })
    .await;
    let after = silence().await;
    // The result itself was activity, so the silence is the one since it, not since the turn began.
    assert!((2..=5).contains(&after), "silent for {after} s after it");
    state.stop_session(id);
}

/// (d) FR-014, SC-002: every line of `tolerance.jsonl` is delivered, the trailing partial line at
/// exit, and the session runs until the stand-in exits.
#[tokio::test(flavor = "multi_thread")]
async fn no_line_of_the_tolerance_fixture_ends_the_session_or_is_lost() {
    let project = tempfile::tempdir().unwrap();
    let script = replay("tolerance.jsonl") + "pause 1500\nexit 0\n";
    let (state, id) = started(project.path(), &script);
    let expected = fixture_events("tolerance.jsonl");
    let mut client = viewer(&state, project.path(), id).await;
    let before_exit = events_until(&mut client, id, complete(expected.len() - 1)).await;
    assert_eq!(
        events_of(&before_exit)[..],
        expected[..expected.len() - 1],
        "every complete line, the unknown and unreadable ones kept"
    );
    assert_eq!(
        state
            .sessions_for(project.path())
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.lifecycle.clone()),
        Some(WireLifecycle::Running),
        "still running"
    );
    // The first call took every complete line; what is left is the partial one.
    let all = events_until(&mut client, id, complete(1)).await;
    assert_eq!(
        all.last().map(|r| r.event.event.clone()),
        expected.last().cloned(),
        "the trailing partial line, as an event at exit"
    );
    state.stop_session(id);
}

/// (e) FR-010, US2 scenario 5, US5 scenario 6: stderr goes to the daemon log, never into an event.
#[tokio::test(flavor = "multi_thread")]
async fn the_clis_stderr_is_logged_and_never_an_event() {
    daemon_log();
    let project = tempfile::tempdir().unwrap();
    let script = "stderr claude-stderr-marker\n".to_string() + &replay("text-turn.jsonl");
    let (state, id) = started(project.path(), &script);
    let expected = fixture_events("text-turn.jsonl");
    let mut client = viewer(&state, project.path(), id).await;
    let got = events_until(&mut client, id, complete(expected.len())).await;
    assert_eq!(events_of(&got), expected, "stderr did not enter the stream");
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !log_text().contains("claude-stderr-marker") {
        assert!(std::time::Instant::now() < deadline, "never logged");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(
        log_text()
            .lines()
            .any(|l| l.contains("claude-stderr-marker") && l.contains(&id.0.to_string())),
        "logged with its session"
    );
    state.stop_session(id);
}

fn create(req: u64, project: &Path, provider: AiCli, kind: Option<SessionKind>) -> ClientMsg {
    ClientMsg::SessionCreate {
        req,
        project: project.to_path_buf(),
        worktree_dir: String::new(),
        provider,
        allow_additional_session: true,
        kind: kind.unwrap_or_default(),
        permission_mode: Default::default(),
        first_prompt: None,
        model: Default::default(),
        effort: Default::default(),
        flow: None,
    }
}

async fn created(client: &mut Client, req: u64) -> SessionId {
    match answer(client, req).await {
        DaemonMsg::OperationOk {
            result: OperationResult::SessionCreated { session },
            ..
        } => session,
        other => panic!("not created: {other:?}"),
    }
}

fn kind_of(state: &DaemonState, project: &Path, id: SessionId) -> SessionKind {
    state
        .sessions_for(project)
        .into_iter()
        .find(|s| s.id == id)
        .expect("listed")
        .kind
}

/// (f) US1 scenario 3, (h) FR-020, US5 scenario 5: a `SessionCreate` without a kind is a terminal
/// session on the PTY path; one with `Structured` is listed as structured.
#[tokio::test(flavor = "multi_thread")]
async fn session_create_keeps_terminal_the_default_and_lists_each_kind() {
    fake_stream_cli();
    let project = tempfile::tempdir().unwrap();
    mcp::init_repo(project.path());
    stream_script(project.path(), "");
    let state = service(project.path(), vec![]);
    let mut client = connect(&state).await;
    let json = serde_json::json!({ "SessionCreate": {
        "req": 1, "project": project.path(), "worktree_dir": "", "provider": "ClaudeCode",
        "allow_additional_session": true
    }});
    let without_kind: ClientMsg = serde_json::from_value(json).expect("decodes without a kind");
    client.send(Frame::Control(without_kind)).await.unwrap();
    let terminal = created(&mut client, 1).await;
    assert_eq!(
        kind_of(&state, project.path(), terminal),
        SessionKind::Terminal
    );
    assert!(state.primary_pty(terminal).is_some(), "on the PTY path");

    client
        .send(Frame::Control(create(
            2,
            project.path(),
            AiCli::ClaudeCode,
            Some(SessionKind::Structured),
        )))
        .await
        .unwrap();
    let structured = created(&mut client, 2).await;
    assert_eq!(
        kind_of(&state, project.path(), structured),
        SessionKind::Structured
    );
    assert!(state.primary_pty(structured).is_none(), "no PTY");
    for id in [terminal, structured] {
        state.stop_session(id);
    }
}

/// (g) FR-003, US5 scenario 3: a structured Copilot session is refused with the `KindRefusal`
/// sentence and nothing is written.
#[tokio::test(flavor = "multi_thread")]
async fn a_structured_copilot_session_is_refused_and_not_recorded() {
    fake_stream_cli();
    let project = tempfile::tempdir().unwrap();
    mcp::init_repo(project.path());
    let state = service(project.path(), vec![]);
    let mut client = connect(&state).await;
    client
        .send(Frame::Control(create(
            1,
            project.path(),
            AiCli::Copilot,
            Some(SessionKind::Structured),
        )))
        .await
        .unwrap();
    match answer(&mut client, 1).await {
        DaemonMsg::OperationError { message, .. } => assert_eq!(
            message,
            KindRefusal::NotSupported(AiCli::Copilot).to_string()
        ),
        other => panic!("refused: {other:?}"),
    }
    assert!(state.sessions_for(project.path()).is_empty(), "no record");
}

/// Start `id` with `fixture` as its script, and return what a viewer of it receives.
async fn own_events(
    state: &Arc<DaemonState>,
    project: &Path,
    cwd: &Path,
    id: SessionId,
    fixture_name: &str,
) -> Client {
    stream_script(cwd, &replay(fixture_name));
    state
        .start_session_gated(
            id,
            LaunchMode::Fresh,
            micold_core::sessions::occupancy::Additional::Yes,
        )
        .expect("starts");
    let mut client = viewer(state, project, id).await;
    // The stand-in reads its script at start: wait for its first event before the next rewrite.
    events_until(&mut client, id, complete(1)).await;
    client
}

/// (i) Principle II: two structured sessions at once, in one worktree and in two, each deliver only
/// their own fixture's events.
#[tokio::test(flavor = "multi_thread")]
async fn two_structured_sessions_each_deliver_only_their_own_events() {
    fake_stream_cli();
    let project = tempfile::tempdir().unwrap();
    mcp::init_repo(project.path());
    let one = mcp::add_worktree(project.path(), "one");
    let two = mcp::add_worktree(project.path(), "two");
    let wt = |dir: &str| SessionLocation::Worktree(dir.into());
    let sessions = vec![
        structured_session(wt("one")),
        structured_session(wt("one")),
        structured_session(wt("two")),
    ];
    let ids: Vec<SessionId> = sessions.iter().map(|s| s.id).collect();
    let state = service(project.path(), sessions);
    let plan = [
        (ids[0], one.as_path(), "text-turn.jsonl"),
        (ids[1], one.as_path(), "tool-turn.jsonl"),
        (ids[2], two.as_path(), "error-result.jsonl"),
    ];
    let mut clients = Vec::new();
    for (id, cwd, name) in plan {
        clients.push(own_events(&state, project.path(), cwd, id, name).await);
    }
    for ((id, _, name), client) in plan.into_iter().zip(clients.iter_mut()) {
        let expected = fixture_events(name);
        // The viewer was attached from the start: everything again, from a fresh view.
        let mut fresh = viewer(&state, project.path(), id).await;
        let got = events_until(&mut fresh, id, complete(expected.len())).await;
        assert_eq!(events_of(&got), expected, "{name}: only its own events");
        let _ = client;
    }
    for id in ids {
        state.stop_session(id);
    }
}

// --- M3 (T024): the first prompt and user messages (FR-007, FR-008, US1 scenarios 4–5) ---

/// `SessionUserMessage` `req` for `id` with `text`.
fn user_message(req: u64, id: SessionId, text: &str) -> ClientMsg {
    ClientMsg::SessionUserMessage {
        req,
        session: id,
        text: text.into(),
        images: vec![],
    }
}

/// Send `text` to `id` and return the answer.
async fn send_text(client: &mut Client, req: u64, id: SessionId, text: &str) -> DaemonMsg {
    client
        .send(Frame::Control(user_message(req, id, text)))
        .await
        .expect("sent");
    answer(client, req).await
}

fn assert_ok(answer: &DaemonMsg, what: &str) {
    assert!(
        matches!(answer, DaemonMsg::OperationOk { .. }),
        "{what}: not accepted: {answer:?}"
    );
}

fn assert_refused(answer: &DaemonMsg, why: UserMessageRefusal, what: &str) {
    match answer {
        DaemonMsg::OperationError { message, .. } => {
            assert_eq!(message, &why.to_string(), "{what}: the refusal sentence")
        }
        other => panic!("{what}: not refused: {other:?}"),
    }
}

/// The texts of the user messages the stand-in read in `dir`, one per stdin line.
fn delivered(dir: &Path) -> Vec<String> {
    stdin_lines(dir)
        .iter()
        .map(|line| {
            let value: serde_json::Value = serde_json::from_str(line).expect("a JSON line");
            value["message"]["content"][0]["text"]
                .as_str()
                .expect("a text block")
                .to_owned()
        })
        .collect()
}

/// Wait, within 30 s (a loaded CI runner, #1787), until `delivered(dir)` equals `expected`: the stand-in records a message
/// asynchronously, so the daemon's `OperationOk` can arrive before the record has the line.
async fn delivered_is<const N: usize>(dir: &Path, expected: [&str; N]) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let got = delivered(dir);
        if got == expected {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "delivered {got:?}, expected {expected:?}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// `await-stdin`, then `text-turn.jsonl` with a pause of `pause_ms` before its result.
fn answering_turn(pause_ms: u64) -> String {
    let lines = structured::fixture_lines("text-turn.jsonl");
    let result_at = lines
        .iter()
        .position(|l| l.contains("\"type\":\"result\""))
        .expect("the fixture ends its turn with a result");
    let mut script = vec!["await-stdin".to_owned()];
    script.extend(lines[..result_at].iter().cloned());
    script.push(format!("pause {pause_ms}"));
    script.extend(lines[result_at..].iter().cloned());
    script.join("\n") + "\n"
}

fn is_result(r: &structured::Received) -> bool {
    matches!(r.event.event, StructuredEvent::Result { .. })
}

/// Wait, within 30 s, until the stand-in has started `n` times in `dir`.
async fn started_times(dir: &Path, n: usize) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while structured::starts(dir) < n {
        assert!(
            std::time::Instant::now() < deadline,
            "never started {n} times"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// US1 scenario 4, FR-007: a first prompt is the first stdin line, and a stop/start and a
/// `SessionRestart` do not send it again.
#[tokio::test(flavor = "multi_thread")]
async fn the_first_prompt_is_delivered_once_in_the_sessions_life() {
    fake_stream_cli();
    let project = tempfile::tempdir().unwrap();
    let session = structured_session(SessionLocation::Default);
    let id = session.id;
    let state = service(project.path(), vec![session]);
    stream_script(project.path(), &answering_turn(0));
    let prompt = "first \"prompt\"\nzażółć";
    let (_, typed) = micold_daemon::workspaces::ops::start_with_prompt(
        &state,
        id,
        project.path(),
        AiCli::ClaudeCode,
        LaunchMode::Fresh,
        micold_core::sessions::occupancy::Additional::Yes,
        Some(micold_daemon::workspaces::ops::FirstPrompt {
            text: prompt,
            asked: tokio::time::Instant::now(),
            require_bracketed: false,
        }),
    )
    .await;
    assert!(typed.is_ok(), "the prompt was delivered: {typed:?}");
    delivered_is(project.path(), [prompt]).await;

    state.stop_session(id);
    state
        .start_session(id, LaunchMode::Fresh)
        .expect("starts again");
    started_times(project.path(), 2).await;
    state.stop_session(id);
    let mut client = connect(&state).await;
    client
        .send(Frame::Control(ClientMsg::SessionRestart {
            session: id,
            allow_additional_session: true,
        }))
        .await
        .expect("sent");
    started_times(project.path(), 3).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(delivered(project.path()), [prompt], "never sent again");
    state.stop_session(id);
}

/// US1 scenario 5, FR-008: a message is one stdin line with its text unchanged, answered
/// `OperationOk`; the response reaches two viewers; the text is never logged.
#[tokio::test(flavor = "multi_thread")]
async fn a_user_message_is_one_line_and_its_answer_reaches_every_viewer() {
    daemon_log();
    let project = tempfile::tempdir().unwrap();
    let (state, id) = started(project.path(), &answering_turn(0));
    let mut first = viewer(&state, project.path(), id).await;
    let mut second = viewer(&state, project.path(), id).await;
    // Sent from a connection that views nothing: `answer` drops the frames it does not wait
    // for, and a viewer's `UserSent` can reach it before the `OperationOk`.
    let mut sender = connect(&state).await;
    let text = "two lines\n\"quoted\" — zażółć 🦀 m3-secret-marker";
    assert_ok(&send_text(&mut sender, 1, id, text).await, "the message");
    delivered_is(project.path(), [text]).await;
    // The daemon's note of the message (#941 R3), then the CLI's answer.
    let mut expected = vec![StructuredEvent::UserSent {
        text: text.into(),
        attachments: vec![],
    }];
    expected.extend(fixture_events("text-turn.jsonl"));
    for client in [&mut first, &mut second] {
        let got = events_until(client, id, complete(expected.len())).await;
        assert_eq!(events_of(&got), expected, "the answer reached the viewer");
    }
    assert!(
        !log_text().contains("m3-secret-marker"),
        "the text of a message is never logged"
    );
    state.stop_session(id);
}

/// FR-008: blank messages are refused with their sentence, as are messages to a terminal session. Mid-turn and back-to-back messages are queued and each result
/// delivers one (#941 FR-018, FR-019, superseding #938's refusal).
#[tokio::test(flavor = "multi_thread")]
async fn messages_are_refused_while_blank_mid_turn_stopped_or_to_a_terminal() {
    let project = tempfile::tempdir().unwrap();
    fake_stream_cli();
    let session = structured_session(SessionLocation::Default);
    let terminal = ai_session();
    let (id, terminal_id) = (session.id, terminal.id);
    let state = service(project.path(), vec![session, terminal]);
    stream_script(
        project.path(),
        // The second turn also holds its result, so "two" is seen alone before the third goes out.
        &(answering_turn(1500) + &answering_turn(1500)),
    );
    state.start_session(id, LaunchMode::Fresh).expect("starts");
    let mut client = viewer(&state, project.path(), id).await;

    for (req, blank) in [(1, ""), (2, "  \n\t")] {
        let got = send_text(&mut client, req, id, blank).await;
        assert_refused(&got, UserMessageRefusal::Blank, "a blank message");
    }
    // Back to back: the second arrives before the first's result. Feature 941 (FR-018)
    // supersedes the refusal: a message mid-turn is queued, and each result delivers one.
    micold_daemon::platform::server::spawn_input_driver(Arc::clone(&state));
    // The queued one is answered at once, the delivered one after its write: one at a time, as
    // `answer` drops the answers it does not wait for.
    assert_ok(
        &send_text(&mut client, 3, id, "one").await,
        "the first of two",
    );
    assert_ok(
        &send_text(&mut client, 4, id, "two").await,
        "the second of two, queued",
    );
    let got = send_text(&mut client, 5, id, "before the result").await;
    assert_ok(&got, "mid-turn, queued");
    delivered_is(project.path(), ["one"]).await;

    events_until(&mut client, id, |got| got.iter().any(is_result)).await;
    delivered_is(project.path(), ["one", "two"]).await;
    events_until(&mut client, id, |got| got.iter().any(is_result)).await;
    delivered_is(project.path(), ["one", "two", "before the result"]).await;

    // A stopped session is resumed by a message now (BUG-2216): see
    // `a_message_to_a_session_nothing_hosts_resumes_it_then_goes_to_it`.
    let got = send_text(&mut client, 8, terminal_id, "terminal").await;
    assert_refused(
        &got,
        UserMessageRefusal::NotStructured,
        "a terminal session",
    );
}

/// The refusal's name, `detail` of a refused message (BUG-2216), which the client words.
fn refusal_detail(answer: &DaemonMsg) -> Option<&str> {
    match answer {
        DaemonMsg::OperationError { detail, .. } => detail.as_deref(),
        other => panic!("not refused: {other:?}"),
    }
}

/// BUG-2216: after a restart of the daemon a structured session is on record with no process, and
/// a message to it was refused "not running", so the web client could never send to it again. The
/// message now resumes the session (`--resume`) and then goes to it; a refusal names itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_to_a_session_nothing_hosts_resumes_it_then_goes_to_it() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = started(project.path(), &(answering_turn(0) + &answering_turn(0)));
    let mut client = viewer(&state, project.path(), id).await;
    assert_ok(
        &send_text(&mut client, 1, id, "first").await,
        "the first message",
    );
    delivered_is(project.path(), ["first"]).await;
    let got = send_text(&mut client, 2, id, " ").await;
    assert_eq!(
        refusal_detail(&got),
        Some("blank"),
        "a refusal names itself"
    );

    state.stop_session(id);
    // Each result delivers the next queued message, as the daemon's input driver does.
    micold_daemon::platform::server::spawn_input_driver(Arc::clone(&state));
    // Two back to back: one resume, and both go out in the order sent (the second is queued
    // behind the first's turn).
    for (req, text) in [(3, "after the stop"), (4, "and then")] {
        client
            .send(Frame::Control(user_message(req, id, text)))
            .await
            .expect("sent");
    }
    assert_ok(&answer(&mut client, 4).await, "the second message");
    started_times(project.path(), 2).await;
    delivered_is(project.path(), ["first", "after the stop", "and then"]).await;
    assert_eq!(structured::starts(project.path()), 2, "resumed once");
    // The second start's arguments: each start writes the record anew.
    let argv = record(project.path(), "argv-record");
    assert!(
        argv.lines().any(|a| a == "--resume"),
        "the session was resumed, not started afresh: {argv}"
    );
    state.stop_session(id);
}

/// BUG-2216: a message whose session cannot be resumed is refused `not_started`, with why.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_whose_session_does_not_resume_says_why() {
    fake_stream_cli();
    let project = tempfile::tempdir().unwrap();
    mcp::init_repo(project.path());
    let dir = mcp::add_worktree(project.path(), "gone");
    let session = structured_session(SessionLocation::Worktree("gone".into()));
    let id = session.id;
    let state = service(project.path(), vec![session]);
    stream_script(&dir, &answering_turn(0));
    state.start_session(id, LaunchMode::Fresh).expect("starts");
    let mut client = viewer(&state, project.path(), id).await;
    state.stop_session(id);
    std::fs::remove_dir_all(&dir).unwrap();

    let got = send_text(&mut client, 1, id, "nowhere to run").await;
    assert_eq!(refusal_detail(&got), Some("not_started"), "{got:?}");
    let DaemonMsg::OperationError { message, .. } = &got else {
        unreachable!()
    };
    assert!(
        message.contains("folder no longer exists"),
        "says why: {message}"
    );
}

/// Edge case, FR-014: the CLI ends mid-turn: a `TurnEndedWithoutResult` note, and once restarted
/// the next message is accepted.
#[tokio::test(flavor = "multi_thread")]
async fn an_exit_mid_turn_ends_the_turn_with_a_note() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = started(project.path(), "await-stdin\nexit 1\n");
    let mut client = viewer(&state, project.path(), id).await;
    // Sent from a connection that views nothing: `answer` drops the frames it does not wait
    // for, and the turn's events can reach a viewer before the `OperationOk` (#2854).
    let mut sender = connect(&state).await;
    assert_ok(&send_text(&mut sender, 1, id, "crash").await, "the message");
    events_until(&mut client, id, |got| {
        got.iter()
            .any(|r| r.event.event == StructuredEvent::TurnEndedWithoutResult)
    })
    .await;
    // Supervision restarts the crash; the test drives its sweep, as the daemon's timer does.
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while structured::starts(project.path()) < 2 {
        state.supervise_exited_sessions();
        assert!(
            std::time::Instant::now() < deadline,
            "the crash was never restarted"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let mut req = 2;
    loop {
        // The respawn is registered a moment after the stand-in records its start.
        let got = send_text(&mut sender, req, id, "again").await;
        if matches!(got, DaemonMsg::OperationOk { .. }) {
            break;
        }
        assert_refused(&got, UserMessageRefusal::NotRunning, "before the respawn");
        assert!(std::time::Instant::now() < deadline, "never accepted again");
        req += 1;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    state.stop_session(id);
}

/// Principle II: a message to one of two running structured sessions reaches only that one.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_reaches_only_its_own_session() {
    fake_stream_cli();
    let project = tempfile::tempdir().unwrap();
    mcp::init_repo(project.path());
    let one = mcp::add_worktree(project.path(), "one");
    let two = mcp::add_worktree(project.path(), "two");
    let sessions = vec![
        structured_session(SessionLocation::Worktree("one".into())),
        structured_session(SessionLocation::Worktree("two".into())),
    ];
    let ids: Vec<SessionId> = sessions.iter().map(|s| s.id).collect();
    let state = service(project.path(), sessions);
    for (id, dir) in [(ids[0], &one), (ids[1], &two)] {
        stream_script(dir, &answering_turn(0));
        state
            .start_session_gated(
                id,
                LaunchMode::Fresh,
                micold_core::sessions::occupancy::Additional::Yes,
            )
            .expect("starts");
        started_times(dir, 1).await;
    }
    let mut client = connect(&state).await;
    assert_ok(
        &send_text(&mut client, 1, ids[0], "for one").await,
        "the message",
    );
    delivered_is(&one, ["for one"]).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        stdin_lines(&two).is_empty(),
        "the other session read nothing"
    );
    for id in ids {
        state.stop_session(id);
    }
}

// --- Feature 941: an interrupt of an idle session, and pictures over the limits ---------------

/// An interrupt of an idle session changes and answers nothing (nothing reaches the CLI's stdin,
/// FR-016); a message
/// whose pictures pass the limits is refused with the attachment's sentence and nothing is
/// written; a plain message is delivered as in #938.
#[tokio::test(flavor = "multi_thread")]
async fn an_idle_interrupt_is_ignored_and_pictures_over_the_limits_are_refused() {
    use micold_core::platform::protocol::messages::ErrorKind;
    use micold_core::sessions::structured::attachment::{admit, MAX_IMAGES_PER_MESSAGE};
    use micold_core::sessions::structured::TurnId;

    let project = tempfile::tempdir().unwrap();
    let (state, id) = started(project.path(), &answering_turn(0));
    let mut client = connect(&state).await;
    client
        .send(Frame::Control(ClientMsg::TurnInterrupt {
            session: id,
            turn: TurnId(1),
        }))
        .await
        .expect("sent");
    let pictures: Vec<_> = (0..=MAX_IMAGES_PER_MESSAGE)
        .map(|n| {
            admit(
                &[],
                &format!("shot-{n}.png"),
                b"\x89PNG\r\n\x1a\nIHDR".to_vec(),
            )
            .expect("a picture")
        })
        .collect();
    let too_many = micold_core::sessions::structured::attachment::check_images(&pictures)
        .expect_err("one picture too many")
        .to_string();
    client
        .send(Frame::Control(ClientMsg::SessionUserMessage {
            req: 15,
            session: id,
            text: "with pictures".into(),
            images: pictures,
        }))
        .await
        .expect("sent");
    match answer(&mut client, 15).await {
        DaemonMsg::OperationError {
            kind: ErrorKind::Refused,
            message,
            ..
        } => assert_eq!(message, too_many, "the attachment's sentence"),
        other => panic!("not refused: {other:?}"),
    }
    assert_ok(
        &send_text(&mut client, 16, id, "plain").await,
        "a plain message",
    );
    delivered_is(project.path(), ["plain"]).await;
    state.stop_session(id);
}

/// A structured process of the stand-in in `dir`, started with `script`, outside any daemon state:
/// what `StructuredSession::send_control` is tested on (#943 T026).
fn bare_process(
    dir: &Path,
    script: &str,
) -> micold_daemon::sessions::structured::StructuredSession {
    collected_process(dir, script).0
}

/// #943 T026 (I-4): `send_control` writes the line and returns the CLI's answer for its id.
#[tokio::test(flavor = "multi_thread")]
async fn send_control_returns_the_clis_answer_to_the_request() {
    let project = tempfile::tempdir().unwrap();
    let process = bare_process(project.path(), "control success\n");
    let id = micold_core::sessions::structured::control::next_request_id();
    let line = micold_core::sessions::structured::control::encode_set_mode(
        &id,
        micold_core::sessions::session::PermissionMode::Plan,
    );
    let outcome = process.send_control(&id, &line).await.expect("answered");
    match outcome {
        micold_core::sessions::structured::ControlOutcome::Success(answer) => {
            assert!(answer.contains("\"plan\""), "{answer}")
        }
        other => panic!("not a success: {other:?}"),
    }
}

/// #943 T026 (I-4): a process whose output ended answers nothing: `Stopped`, at once.
#[tokio::test(flavor = "multi_thread")]
async fn send_control_to_a_stopped_process_fails_stopped() {
    let project = tempfile::tempdir().unwrap();
    let process = bare_process(project.path(), "exit 0\n");
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !process.output_ended() {
        assert!(
            std::time::Instant::now() < deadline,
            "the output never ended"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let id = micold_core::sessions::structured::control::next_request_id();
    let line = micold_core::sessions::structured::control::encode_interrupt(&id);
    let failed = process.send_control(&id, &line).await;
    assert!(
        matches!(
            failed,
            Err(micold_daemon::sessions::structured::ControlFailed::Stopped)
        ),
        "{failed:?}"
    );
}

/// #943 T026 (I-4): a request the CLI never answers fails `NoAnswer` once
/// `CONTROL_ANSWER_BOUND` passed (on tokio's paused clock).
#[tokio::test(start_paused = true)]
async fn send_control_unanswered_fails_no_answer_after_the_bound() {
    let project = tempfile::tempdir().unwrap();
    let process = bare_process(project.path(), "control none\n");
    let id = micold_core::sessions::structured::control::next_request_id();
    let line = micold_core::sessions::structured::control::encode_interrupt(&id);
    let asked = tokio::time::Instant::now();
    let failed = process.send_control(&id, &line).await;
    assert!(
        matches!(
            failed,
            Err(micold_daemon::sessions::structured::ControlFailed::NoAnswer)
        ),
        "{failed:?}"
    );
    assert!(asked.elapsed() >= micold_daemon::sessions::structured::CONTROL_ANSWER_BOUND);
}

/// A bare process of `script` whose events are collected.
fn collected_process(
    dir: &Path,
    script: &str,
) -> (
    micold_daemon::sessions::structured::StructuredSession,
    Arc<Mutex<Vec<StructuredEvent>>>,
) {
    fake_stream_cli();
    stream_script(dir, script);
    let session_id = uuid::Uuid::new_v4();
    let spec = micold_core::sessions::terminal::LaunchSpec {
        cwd: dir.to_path_buf(),
        session_id,
        resume_handle: session_id,
        provider: AiCli::ClaudeCode,
        mode: LaunchMode::Fresh,
        env: Vec::new(),
        model: Default::default(),
        effort: Default::default(),
        cli_args: Vec::new(),
        flow: None,
    };
    let events: Arc<Mutex<Vec<StructuredEvent>>> = Arc::default();
    let sink = Arc::clone(&events);
    let process = micold_daemon::sessions::structured::StructuredSession::spawn(
        SessionId(session_id),
        &spec,
        &[],
        move |e| sink.lock().unwrap().push(e),
        |_| {},
        || {},
    )
    .expect("the stand-in spawns");
    (process, events)
}

async fn output_ended(process: &micold_daemon::sessions::structured::StructuredSession) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !process.output_ended() {
        assert!(
            std::time::Instant::now() < deadline,
            "the output never ended"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn notes(events: &Mutex<Vec<StructuredEvent>>) -> usize {
    events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| **e == StructuredEvent::TurnEndedWithoutResult)
        .count()
}

/// #2232 US1 scenario 1, FR-001: the CLI exits on its own while idle: one note, so the client
/// ends its background runs.
#[tokio::test(flavor = "multi_thread")]
async fn an_idle_exit_the_daemon_did_not_ask_for_adds_a_note() {
    let project = tempfile::tempdir().unwrap();
    let (process, events) = collected_process(project.path(), "exit 0\n");
    output_ended(&process).await;
    assert_eq!(notes(&events), 1);
}

/// #2232 R1 (b): a stop the daemon asks for while idle adds no note.
#[tokio::test(flavor = "multi_thread")]
async fn a_requested_stop_while_idle_adds_no_note() {
    let project = tempfile::tempdir().unwrap();
    let (process, events) = collected_process(project.path(), "await-stdin\n");
    process.teardown(Duration::from_secs(10));
    output_ended(&process).await;
    assert_eq!(notes(&events), 0);
}

/// #2232 R1 (b): the daemon's shutdown kill (`state.rs` `Proc::kill` -> `StructuredSession::kill`)
/// while idle adds no note.
#[tokio::test(flavor = "multi_thread")]
async fn a_shutdown_kill_while_idle_adds_no_note() {
    let project = tempfile::tempdir().unwrap();
    let (process, events) = collected_process(project.path(), "await-stdin\n");
    process.kill().unwrap();
    output_ended(&process).await;
    assert_eq!(notes(&events), 0);
}

/// #3218 R5: a message sent now is written after one that was decided before it, also when its own
/// thread comes to the write first.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_sent_now_is_written_after_the_ones_decided_before_it() {
    use micold_core::sessions::structured::{Message, TurnId};
    let project = tempfile::tempdir().unwrap();
    let (process, _events) = collected_process(project.path(), &structured::receipting());
    let message = |text: &str| Message {
        text: text.into(),
        images: Vec::new(),
    };
    let write =
        |turn, text| process.write_hand_over(turn, uuid::Uuid::new_v4(), &message(text), false);
    let first = process.will_write(TurnId(1));
    let second = process.will_write(TurnId(2));
    std::thread::scope(|threads| {
        let later = threads.spawn(|| write(TurnId(2), "second"));
        std::thread::sleep(Duration::from_millis(200));
        assert!(!later.is_finished(), "it waits for the first");
        write(TurnId(1), "first").expect("written");
        drop(first);
        later.join().expect("no panic").expect("written");
    });
    drop(second);
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while stdin_lines(project.path()).len() < 2 {
        assert!(std::time::Instant::now() < deadline, "both arrive");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let lines = stdin_lines(project.path());
    assert!(lines[0].contains("first") && lines[1].contains("second"));
}
