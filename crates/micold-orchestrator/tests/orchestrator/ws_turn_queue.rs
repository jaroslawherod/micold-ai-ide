//! #3001 (`specs/3001-web-stop-turn-queue`, plan.md *End-to-end cases*): over `/api/ws`, against a
//! real daemon and the recorded stand-in CLI, every window that shows a structured session knows
//! its turn, its hold and the messages that wait.
// unix-only: the stand-in CLI of support/structured.rs is a POSIX shell script on PATH.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::access::auth::Role;
use micold_core::coordination::coordinator_pod::PodState;
use micold_core::sessions::session::{
    AiCli, Session, SessionId, SessionLabel, SessionLocation, TerminalMode,
};
use micold_core::sessions::terminal::LaunchMode;
use micold_core::sessions::terminal_history::HistoryStore;
use micold_orchestrator::access::authn::StaticAuthenticator;
use micold_orchestrator::coordination::coordinator_runtime_store::RuntimeRow;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

use crate::history::catalog;
use crate::linked_daemon::Daemon;
use crate::structured::{
    fake_stream_cli, fixture, prompt_answers, prompt_call_file, starts, stdin_lines, stream_script,
    structured_session,
};
use crate::support::offline_after_drop;
use crate::ws_coordinator_runtime::{create, runtime_store};
use crate::ws_session_control::project_and_root;
use crate::ws_support::{fast, Api, Ws};
use crate::ws_upstreams::audit_rows;

/// How long a push may take before the case fails. SC-004's 1 s is asserted where it is claimed.
pub(crate) const WAIT: Duration = Duration::from_secs(15);

/// One running structured session on a real daemon behind a real orchestrator.
pub(crate) struct Rig {
    pub(crate) dir: tempfile::TempDir,
    pub(crate) api: Api,
    pub(crate) auth: Arc<StaticAuthenticator>,
    pub(crate) daemon: Daemon,
    pub(crate) sid: SessionId,
    pub(crate) terminal: String,
    _bindings: tempfile::TempDir,
}

/// One turn per message, each open until the test writes `turn-<n>` ([`Rig::end_turn`]).
pub(crate) fn gated() -> String {
    format!(
        "on-message-gated {}\n",
        fixture("text-turn.jsonl").display()
    )
}

/// One turn per message that ends by [`Rig::end_turn`] or by a stop, in the same process.
fn stoppable() -> String {
    format!(
        "on-message-stoppable {}\t{}\n",
        fixture("text-turn.jsonl").display(),
        fixture("interrupt-turn.jsonl").display()
    )
}

/// One turn per message; a stop is recorded and ignored.
fn ignoring() -> String {
    format!(
        "ignore-interrupt {}\n",
        fixture("text-turn.jsonl").display()
    )
}

impl Rig {
    pub(crate) async fn start(script: &str) -> Self {
        Self::start_as(|_| script.to_owned(), false).await
    }

    /// `script`: made from the session's folder. `older`: a daemon before the picture check.
    pub(crate) async fn start_as(script: impl FnOnce(&Path) -> String, older: bool) -> Self {
        fake_stream_cli();
        crate::mcp::log();
        let dir = tempfile::tempdir().unwrap();
        let structured = structured_session(SessionLocation::Default);
        let terminal = Session::restored(
            SessionId::new(),
            SessionLocation::Default,
            SessionLabel::Named("Shell".into()),
            TerminalMode::Regular,
            AiCli::ClaudeCode,
        );
        let (sid, terminal_id) = (structured.id, terminal.id.to_string());
        let auth = StaticAuthenticator::new(Role::Owner);
        let options = ApiOptions {
            authenticator: Some(Arc::clone(&auth) as _),
            ..fast()
        };
        let api = Api::start_with_tokens(options, |_, _| {}).await;
        let sessions = catalog(dir.path(), vec![structured, terminal]);
        let daemon = if older {
            api.older_daemon("d1", sessions).await
        } else {
            api.daemon("d1", sessions).await
        };
        micold_daemon::platform::server::spawn_input_driver(Arc::clone(&daemon.state));
        let bindings = tempfile::tempdir().unwrap();
        crate::mcp::serve_tool_server_as_is(&daemon.state, bindings.path().to_path_buf()).await;
        stream_script(dir.path(), &script(dir.path()));
        daemon
            .state
            .start_session(sid, LaunchMode::Fresh)
            .expect("starts");
        Self {
            dir,
            api,
            auth,
            daemon,
            sid,
            terminal: terminal_id,
            _bindings: bindings,
        }
    }

    /// A socket that shows the session.
    pub(crate) async fn window(&self) -> Window {
        Window::on(&self.api, self.sid).await
    }

    pub(crate) fn end_turn(&self, n: u32) {
        end_turn(self.dir.path(), n);
    }

    /// The interrupts the CLI was sent.
    fn interrupts(&self) -> usize {
        stdin_lines(self.dir.path())
            .iter()
            .filter(|l| l.contains("\"control_request\"") && l.contains("\"interrupt\""))
            .count()
    }
}

fn end_turn(dir: &Path, n: u32) {
    std::fs::write(dir.join(format!("turn-{n}")), "").unwrap();
}

/// The texts of the messages the CLI in `dir` was sent, in order.
pub(crate) fn delivered(dir: &Path) -> Vec<String> {
    stdin_lines(dir)
        .iter()
        .filter(|line| line.contains("\"type\":\"user\""))
        .map(|line| {
            let line: Value = serde_json::from_str(line).expect("a JSON line");
            let content = line["message"]["content"].as_array().expect("content");
            let text = content.iter().find_map(|block| block["text"].as_str());
            text.unwrap_or_default().to_owned()
        })
        .collect()
}

/// Wait until the CLI in `dir` was sent `expected` and nothing else.
pub(crate) async fn delivered_is(dir: &Path, expected: &[&str]) {
    let deadline = Instant::now() + WAIT;
    while delivered(dir) != expected {
        assert!(
            Instant::now() < deadline,
            "delivered {:?}, expected {expected:?}",
            delivered(dir)
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// A picture as a client sends it; only its magic number has to be right.
fn picture(name: &str) -> Value {
    json!({"name":name,"data":"iVBORw0KGgo="})
}

/// Nothing the daemon or the orchestrator logged holds `text` (plan.md *Privacy*).
fn never_logged(text: &str) {
    let log = crate::mcp::log();
    let log = log.lock().unwrap();
    let log = String::from_utf8_lossy(&log);
    let line = log.lines().find(|line| line.contains(text));
    assert!(line.is_none(), "{text} was logged: {line:?}");
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.daemon.state.stop_session(self.sid);
    }
}

/// One client window: its socket, the input it was last told and what else it was pushed.
pub(crate) struct Window {
    ws: Ws,
    project: String,
    session: String,
    stream: u64,
    pub(crate) input: Value,
    pub(crate) entries: Vec<Value>,
    prompts: Vec<Value>,
    resolved: Vec<Value>,
}

impl Window {
    pub(crate) async fn on(api: &Api, session: SessionId) -> Self {
        let mut ws = api.client().await;
        let (project, _) = project_and_root(&mut ws).await;
        let mut window = Self {
            ws,
            project,
            session: session.to_string(),
            stream: 0,
            input: Value::Null,
            entries: Vec::new(),
            prompts: Vec::new(),
            resolved: Vec::new(),
        };
        window.open().await;
        window
    }

    /// Open the session's transcript, again when it is open.
    pub(crate) async fn open(&mut self) -> Value {
        let opened = self
            .ws
            .ask(
                json!({"id":900,"type":"open_transcript","daemon":"d1","project":self.project,
                "session":self.session}),
            )
            .await;
        assert_eq!(opened["type"], "transcript_opened", "{opened}");
        self.stream = opened["stream"].as_u64().expect("a stream");
        self.input = opened["input"].clone();
        self.entries = opened["entries"].as_array().expect("entries").clone();
        self.prompts = opened["prompts"].as_array().cloned().unwrap_or_default();
        opened
    }

    /// Take a push into account; the answer to request `id` comes back.
    fn take(&mut self, message: Value, id: Option<u64>) -> Option<Value> {
        if id.is_some() && message["id"].as_u64() == id {
            return Some(message);
        }
        if message["session"] != self.session {
            return None;
        }
        match message["type"].as_str().expect("a type") {
            "session_input" => {
                assert_eq!(message["stream"], self.stream, "{message}");
                self.input = message["input"].clone();
            }
            "transcript_entries" => {
                let entries = message["entries"].as_array().expect("entries");
                self.entries.extend(entries.iter().cloned());
            }
            "permission_requested" => self.prompts.push(message["prompt"].clone()),
            "permission_resolved" => self.resolved.push(message),
            _ => {}
        }
        None
    }

    pub(crate) async fn ask(&mut self, id: u64, kind: &str, fields: Value) -> Value {
        let mut request = json!({"id":id,"type":kind,"daemon":"d1","session":self.session});
        for (key, value) in fields.as_object().expect("fields") {
            request[key] = value.clone();
        }
        self.ws.send(request).await;
        loop {
            let message = self.ws.next().await;
            if let Some(answer) = self.take(message, Some(id)) {
                return answer;
            }
        }
    }

    /// [`Self::ask`], answered `ok`.
    pub(crate) async fn does(&mut self, kind: &str, fields: Value) {
        let answer = self.ask(700, kind, fields).await;
        assert_eq!(answer["type"], "ok", "{kind}: {answer}");
    }

    /// [`Self::ask`], refused with `reason`.
    pub(crate) async fn refused(&mut self, kind: &str, fields: Value, reason: &str) {
        let answer = self.ask(701, kind, fields).await;
        assert_eq!(answer["type"], "error", "{kind}: {answer}");
        assert_eq!(answer["reason"], reason, "{kind}: {answer}");
    }

    pub(crate) async fn send(&mut self, id: u64, text: &str) {
        let sent = self.ask(id, "send_prompt", json!({"text":text})).await;
        assert_eq!(sent["type"], "ok", "{text}: {sent}");
    }

    /// Wait until the window satisfies `done`.
    pub(crate) async fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let wait = tokio::time::timeout(WAIT, async {
            while !done(self) {
                let message = self.ws.next().await;
                self.take(message, None);
            }
        })
        .await;
        assert!(wait.is_ok(), "{what}: never seen; last {}", self.input);
    }

    /// Wait until the input satisfies `done`; returns it.
    pub(crate) async fn sees(&mut self, what: &str, done: impl Fn(&Value) -> bool) -> Value {
        self.until(what, |w| done(&w.input)).await;
        self.input.clone()
    }

    /// Wait for a turn in progress; its id.
    pub(crate) async fn busy(&mut self) -> u64 {
        let input = self
            .sees("busy", |i| i["turn"]["phase"] == "busy" && !asked(i))
            .await;
        input["turn"]["turn"].as_u64().expect("a turn")
    }

    /// The id of the waiting message `text`.
    pub(crate) async fn waiting(&mut self, text: &str) -> u64 {
        let input = self.sees(text, |i| texts(i).contains(&text)).await;
        let queue = input["queue"].as_array().expect("a queue");
        let entry = queue.iter().find(|q| q["text"] == text).expect("queued");
        entry["id"].as_u64().expect("an id")
    }

    /// The outcomes of the turns shown, oldest first.
    pub(crate) fn outcomes(&self) -> Vec<&Value> {
        self.entries
            .iter()
            .filter(|e| e["turn_end"] == true)
            .collect()
    }
}

/// Whether a stop was asked for the turn and is not overdue.
fn asked(input: &Value) -> bool {
    input["turn"]["stop"] == "asked"
}

fn overdue(input: &Value) -> bool {
    input["turn"]["stop"] == "overdue"
}

pub(crate) fn idle(input: &Value) -> bool {
    input["turn"]["phase"] == "idle"
}

pub(crate) fn texts(input: &Value) -> Vec<&str> {
    input["queue"]
        .as_array()
        .map(|queue| queue.iter().filter_map(|q| q["text"].as_str()).collect())
        .unwrap_or_default()
}

/// FR-007, FR-008, FR-018: what the session's turn and queue are comes with the transcript, every
/// change follows with the open's number, and a reader is told both.
#[tokio::test(flavor = "multi_thread")]
async fn the_input_comes_with_the_transcript_and_follows_every_change() {
    let rig = Rig::start(&gated()).await;
    let mut one = rig.window().await;
    one.sees("idle", |i| i["turn"]["phase"] == "idle").await;
    one.send(1, "m1").await;
    one.send(2, "q1").await;
    let input = one.sees("q1 waits", |i| texts(i) == ["q1"]).await;
    assert_eq!(input["turn"]["phase"], "busy", "{input}");
    assert_eq!(input["turn"]["stop"], "none", "{input}");
    assert_eq!(input["hold"], false, "{input}");

    rig.auth.set_role(Role::Viewer);
    let mut reader = rig.window().await;
    assert_eq!(reader.input, input, "whole at the open");
    assert_ne!(reader.stream, one.stream, "each open has its number");
    let first = reader.stream;
    reader.open().await;
    assert_ne!(reader.stream, first, "opened again");

    rig.end_turn(1);
    for window in [&mut one, &mut reader] {
        window
            .sees("q1 is sent", |i| {
                texts(i).is_empty() && i["turn"]["phase"] == "busy"
            })
            .await;
    }
    rig.end_turn(2);
    reader.sees("idle", |i| i["turn"]["phase"] == "idle").await;
}

/// FR-022: a terminal session has no transcript, so none of this.
#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_session_has_no_input() {
    let rig = Rig::start(&gated()).await;
    let mut window = rig.window().await;
    window.session = rig.terminal.clone();
    let refused = window
        .ws
        .ask(
            json!({"id":1,"type":"open_transcript","daemon":"d1","project":window.project,
            "session":rig.terminal}),
        )
        .await;
    assert_eq!(refused["code"], "terminal_not_supported", "{refused}");
    let refused = window.ask(2, "send_prompt", json!({"text":"x"})).await;
    assert_eq!(refused["reason"], "not_structured", "{refused}");
}

/// E1, FR-002, FR-004, FR-005: a stop ends the turn, its entry says so, also when the transcript is
/// opened again, and the same process answers the next message. A stop for a turn that ended is
/// `ok` and interrupts nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_turn_says_so_and_the_session_goes_on() {
    let rig = Rig::start(&stoppable()).await;
    let mut one = rig.window().await;
    one.sees("idle", idle).await;
    one.send(1, "m1").await;
    let turn = one.busy().await;
    one.does("stop_turn", json!({"turn":turn})).await;
    one.until("the outcome", |w| !w.outcomes().is_empty()).await;
    one.sees("idle", idle).await;
    let live = one.entries.clone();
    one.open().await;
    for entries in [&live, &one.entries] {
        let end = entries.iter().find(|e| e["turn_end"] == true).expect("end");
        assert_eq!(end["interrupted"], true, "{end}");
        assert_eq!(end["text"], "", "{end}");
        let said = Value::from(entries.clone()).to_string();
        assert!(!said.contains("Request interrupted"), "{said}");
    }

    one.does("stop_turn", json!({"turn":turn})).await;
    assert_eq!(rig.interrupts(), 1, "it was over");
    one.does("stop_turn", json!({"turn":turn + 9})).await;
    assert_eq!(rig.interrupts(), 1, "no such turn");

    one.send(2, "m2").await;
    one.busy().await;
    rig.end_turn(2);
    one.until("m2 is answered", |w| w.outcomes().len() == 2)
        .await;
    assert!(one.outcomes()[1].get("interrupted").is_none(), "answered");
    assert_eq!(starts(rig.dir.path()), 1, "the same process");
    delivered_is(rig.dir.path(), &["m1", "m2"]).await;
}

/// E6, FR-003, FR-006: two windows that stop the same turn send one interrupt and both see it
/// asked, then overdue; it can be asked again; stopping the session keeps the queue on hold, is
/// audited as `session.halt`, and the next message starts the agent again.
#[tokio::test(flavor = "multi_thread")]
async fn an_ignored_stop_is_overdue_everywhere_and_the_session_can_be_stopped() {
    let rig = Rig::start(&ignoring()).await;
    rig.daemon
        .state
        .set_interrupt_overdue(Duration::from_millis(400));
    let (mut one, mut two) = (rig.window().await, rig.window().await);
    one.sees("idle", idle).await;
    one.send(1, "m1").await;
    one.send(2, "q1").await;
    let turn = one.busy().await;
    two.busy().await;
    one.does("stop_turn", json!({"turn":turn})).await;
    two.does("stop_turn", json!({"turn":turn})).await;
    for window in [&mut one, &mut two] {
        window.sees("overdue", overdue).await;
    }
    assert_eq!(rig.interrupts(), 1, "two windows, one interrupt");

    two.does("stop_turn", json!({"turn":turn})).await;
    one.sees("asked again", asked).await;
    one.sees("overdue again", overdue).await;
    assert_eq!(rig.interrupts(), 2);

    one.does("stop_session", json!({})).await;
    for window in [&mut one, &mut two] {
        let input = window
            .sees("not running", |i| i["turn"]["phase"] == "not_running")
            .await;
        assert_eq!(texts(&input), ["q1"], "{input}");
        assert_eq!(input["hold"], true, "{input}");
    }
    let rows = audit_rows(rig.api.orchestrator.dir.path());
    let actions: Vec<_> = rows
        .iter()
        .filter(|row| row.action.starts_with("session."))
        .map(|row| (row.action.as_str(), row.actor.as_str()))
        .collect();
    assert_eq!(actions, [("session.halt", "user:test-user")]);

    one.send(3, "m2").await;
    delivered_is(rig.dir.path(), &["m1", "m2"]).await;
    assert_eq!(starts(rig.dir.path()), 2, "the agent runs again");
    one.waiting("q1").await;

    one.session = rig.terminal.clone();
    one.refused("stop_session", json!({}), "not_structured")
        .await;
    one.refused("stop_turn", json!({"turn":1}), "not_structured")
        .await;
}

/// US1 scenario 6: a stop while the agent waits for a permission answer closes the request.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_during_a_permission_request_closes_it() {
    let rig = Rig::start_as(
        |dir| {
            let input = json!({"command": "npm test"});
            let call = prompt_call_file(dir, "p1", "Bash", input, "toolu_p1");
            format!(
                "await-stdin\nprompt-async {}\non-interrupt {}\n",
                call.display(),
                fixture("interrupt-turn.jsonl").display()
            )
        },
        false,
    )
    .await;
    let mut one = rig.window().await;
    one.sees("idle", idle).await;
    one.send(1, "m1").await;
    one.until("asked for permission", |w| !w.prompts.is_empty())
        .await;
    let turn = one.busy().await;
    one.does("stop_turn", json!({"turn":turn})).await;
    one.until("the request is closed", |w| !w.resolved.is_empty())
        .await;
    one.sees("idle", idle).await;
}

/// FR-018: a reader is told everything and may change none of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_reader_may_change_none_of_it() {
    let rig = Rig::start(&stoppable()).await;
    let mut owner = rig.window().await;
    owner.sees("idle", idle).await;
    owner.send(1, "m1").await;
    owner.send(2, "q1").await;
    let turn = owner.busy().await;
    let entry = owner.waiting("q1").await;
    rig.auth.set_role(Role::Viewer);
    let mut reader = rig.window().await;
    let before = reader.input.clone();
    for (kind, fields) in [
        ("stop_turn", json!({"turn":turn})),
        ("stop_session", json!({})),
        (
            "edit_queued",
            json!({"entry":entry,"text":"x","keep":[],"pictures":0}),
        ),
        ("remove_queued", json!({"entry":entry})),
        ("take_queued", json!({"entry":entry})),
        ("release_queue", json!({})),
    ] {
        let answer = reader.ask(5, kind, fields).await;
        assert_eq!(answer["code"], "forbidden", "{kind}: {answer}");
    }
    reader.open().await;
    assert_eq!(reader.input, before);
    assert_eq!(rig.interrupts(), 0);
}

/// E2, SC-004, FR-007, FR-009, FR-010: a change of a waiting message shows in the other window
/// within a second; an edited message is sent once with its new text, a removed one never. Of two
/// edits the last counts.
#[tokio::test(flavor = "multi_thread")]
async fn a_queued_message_is_edited_and_removed_in_every_window() {
    let rig = Rig::start(&gated()).await;
    let (mut one, mut two) = (rig.window().await, rig.window().await);
    one.sees("idle", idle).await;
    one.send(1, "m1").await;
    one.send(2, "3001-secret-q1").await;
    one.send(3, "3001-secret-q2").await;
    let first = two.waiting("3001-secret-q1").await;
    let second = two.waiting("3001-secret-q2").await;

    let edit = |text: &str| json!({"entry":first,"text":text,"keep":[],"pictures":0});
    one.does("edit_queued", edit("3001-secret-draft")).await;
    let pressed = Instant::now();
    two.does("edit_queued", edit("3001-secret-final")).await;
    one.waiting("3001-secret-final").await;
    two.does("remove_queued", json!({"entry":second})).await;
    one.sees("q2 is gone", |i| texts(i) == ["3001-secret-final"])
        .await;
    assert!(
        pressed.elapsed() < Duration::from_secs(1),
        "both changes took {:?} (SC-004)",
        pressed.elapsed()
    );

    rig.end_turn(1);
    delivered_is(rig.dir.path(), &["m1", "3001-secret-final"]).await;
    rig.end_turn(2);
    one.sees("idle", idle).await;
    delivered_is(rig.dir.path(), &["m1", "3001-secret-final"]).await;
    never_logged("3001-secret-");
}

/// E4, FR-012, FR-013: a change of a message that was sent, an edit against other pictures and an
/// edit to a command of the terminal are refused, each by its name, and change nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_change_says_why_and_changes_nothing() {
    let rig = Rig::start(&gated()).await;
    let mut one = rig.window().await;
    one.sees("idle", idle).await;
    one.send(1, "m1").await;
    one.send(2, "q1").await;
    let sent = one.waiting("q1").await;
    let images = json!([picture("3001-a.png"), picture("3001-b.png")]);
    one.does("send_prompt", json!({"text":"q2","images":images}))
        .await;
    let entry = one.waiting("q2").await;
    let edit = |entry: u64, text: &str, keep: Value, pictures: u32| json!({"entry":entry,"text":text,"keep":keep,"pictures":pictures});

    let before = one.input.clone();
    one.refused(
        "edit_queued",
        edit(entry, "new", json!([0]), 1),
        "queue_pictures_changed",
    )
    .await;
    one.refused(
        "edit_queued",
        edit(entry, "/model", json!([0, 1]), 2),
        "app_handled",
    )
    .await;
    one.refused("edit_queued", edit(sent, " ", json!([]), 0), "blank_prompt")
        .await;
    one.open().await;
    assert_eq!(one.input, before, "nothing changed");

    one.does("edit_queued", edit(entry, "new", json!([1]), 2))
        .await;
    let input = one.sees("the edit", |i| texts(i).contains(&"new")).await;
    assert_eq!(
        input["queue"][1]["pictures"],
        json!([{"name":"3001-b.png","size":8}])
    );
    let taken = one.ask(9, "take_queued", json!({"entry":entry})).await;
    assert_eq!(taken["type"], "queued_taken", "{taken}");
    assert_eq!(taken["text"], "new", "{taken}");
    assert_eq!(taken["images"], json!([picture("3001-b.png")]), "{taken}");
    one.sees("it is taken", |i| texts(i) == ["q1"]).await;

    rig.end_turn(1);
    delivered_is(rig.dir.path(), &["m1", "q1"]).await;
    for text in ["late", "/model"] {
        one.refused("edit_queued", edit(sent, text, json!([]), 0), "queue_gone")
            .await;
    }
    for kind in ["remove_queued", "take_queued"] {
        one.refused(kind, json!({"entry":sent}), "queue_gone").await;
    }
    never_logged("3001-a.png");
    never_logged("3001-b.png");
}

/// A daemon that would not check the pictures is not asked to edit a message that has some.
#[tokio::test(flavor = "multi_thread")]
async fn an_older_daemon_edits_no_message_with_pictures() {
    let rig = Rig::start_as(|_| gated(), true).await;
    let mut one = rig.window().await;
    one.sees("idle", idle).await;
    one.send(1, "m1").await;
    one.does(
        "send_prompt",
        json!({"text":"q1","images":[picture("a.png")]}),
    )
    .await;
    one.send(2, "q2").await;
    let (first, second) = (one.waiting("q1").await, one.waiting("q2").await);
    one.refused(
        "edit_queued",
        json!({"entry":first,"text":"x","keep":[0],"pictures":1}),
        "queue_edit_outdated",
    )
    .await;
    one.does(
        "edit_queued",
        json!({"entry":second,"text":"x","keep":[],"pictures":0}),
    )
    .await;
    one.sees("the edit", |i| texts(i) == ["q1", "x"]).await;
}

/// What the socket in front of the orchestrator does with a take-back the daemon was sent.
#[derive(Clone, Copy)]
enum OnTake {
    /// The link ends before the answer, and the socket is gone.
    Cut,
    /// The answer comes this much later.
    Late(Duration),
}

/// A socket in `dir` that passes the bytes of each link on to `orchestrator`, and does `on_take` once.
fn in_front(dir: &Path, orchestrator: &Path, on_take: OnTake) -> PathBuf {
    let at = dir.join("front.sock");
    let listener = tokio::net::UnixListener::bind(&at).unwrap();
    let orchestrator = orchestrator.to_path_buf();
    tokio::spawn(async move {
        let mut on_take = Some(on_take);
        while let Ok((mut daemon, _)) = listener.accept().await {
            let mut up = UnixStream::connect(&orchestrator).await.unwrap();
            if pass_on(&mut daemon, &mut up, &mut on_take).await {
                return;
            }
        }
    });
    at
}

/// Pass bytes both ways until one side ends, or until [`OnTake::Cut`]: whether it was that.
async fn pass_on(
    daemon: &mut UnixStream,
    up: &mut UnixStream,
    on_take: &mut Option<OnTake>,
) -> bool {
    let (mut from_daemon, mut from_up) = (vec![0; 65536], vec![0; 65536]);
    loop {
        tokio::select! {
            Ok(n) = daemon.read(&mut from_daemon) => {
                if n == 0 || up.write_all(&from_daemon[..n]).await.is_err() {
                    return false;
                }
            }
            Ok(n) = up.read(&mut from_up) => {
                let sent = &from_up[..n];
                if n == 0 || daemon.write_all(sent).await.is_err() {
                    return false;
                }
                if !String::from_utf8_lossy(sent).contains("QueueTake") {
                    continue;
                }
                match on_take.take() {
                    Some(OnTake::Cut) => {
                        // It does the take, and its answer goes nowhere. The link ends only once
                        // the answer is here: other frames reach us before the take is done.
                        let mut said = Vec::new();
                        while !String::from_utf8_lossy(&said).contains("\"Taken\"") {
                            let n = daemon.read(&mut from_daemon).await.unwrap();
                            assert_ne!(n, 0, "the daemon left before its answer");
                            said.extend_from_slice(&from_daemon[..n]);
                        }
                        return true;
                    }
                    Some(OnTake::Late(by)) => tokio::time::sleep(by).await,
                    None => {}
                }
            }
            else => return false,
        }
    }
}

/// A session with `q1` waiting behind a turn, on a daemon whose take-backs meet `on_take`.
async fn behind(on_take: OnTake) -> (Rig, Window) {
    let mut rig = Rig::start(&gated()).await;
    rig.daemon.drop_link();
    offline_after_drop(&rig.api.orchestrator, "d1").await;
    let front = in_front(rig.dir.path(), &rig.api.orchestrator.socket, on_take);
    rig.daemon = Daemon::link_at(&front, "d1", Arc::clone(&rig.daemon.state), |_| {});
    rig.daemon.listed_online(&rig.api.orchestrator).await;
    let mut one = rig.window().await;
    one.sees("idle", idle).await;
    one.send(1, "m1").await;
    one.send(2, "q1").await;
    one.waiting("q1").await;
    (rig, one)
}

/// FR-019: a daemon that is gone once the take-back was sent has not refused it: the client keeps
/// the text until the queue tells where the message is. (A link that is only cut resumes.)
#[tokio::test(flavor = "multi_thread")]
async fn a_take_back_whose_daemon_is_gone_says_that_no_answer_came() {
    let (mut rig, mut one) = behind(OnTake::Cut).await;
    let entry = one.waiting("q1").await;
    let front = rig.dir.path().join("front.sock");
    let (answer, ()) = tokio::join!(one.ask(9, "take_queued", json!({"entry":entry})), async {
        while UnixStream::connect(&front).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        rig.daemon.drop_link();
        offline_after_drop(&rig.api.orchestrator, "d1").await;
        // Another boot of it: nothing is resumed.
        let (socket, state) = (&rig.api.orchestrator.socket, Arc::clone(&rig.daemon.state));
        rig.daemon = Daemon::link_at(socket, "d1", state, |a| a.boot_id = None);
        rig.daemon.listed_online(&rig.api.orchestrator).await;
    });
    assert_eq!(answer["code"], "daemon_unreachable", "{answer}");
    assert!(answer["reason"].is_null(), "{answer}");
    let again = rig.window().await;
    assert_eq!(texts(&again.input), Vec::<&str>::new(), "it was taken");
}

/// The pictures of a message come with the answer, so it may take longer than a list may.
#[tokio::test(flavor = "multi_thread")]
async fn a_take_back_is_waited_for_longer_than_a_list() {
    let (_rig, mut one) = behind(OnTake::Late(Duration::from_millis(2500))).await;
    let entry = one.waiting("q1").await;
    let taken = one.ask(9, "take_queued", json!({"entry":entry})).await;
    assert_eq!(taken["type"], "queued_taken", "{taken}");
    assert_eq!(taken["text"], "q1", "{taken}");
}

/// FR-005: a coordinator's session is not stopped on its own, as its supervisor would start another
/// one in its place. Its turn can be.
#[tokio::test(flavor = "multi_thread")]
async fn a_coordinators_session_is_not_stopped() {
    let rig = Rig::start(&gated()).await;
    let mut one = rig.window().await;
    one.sees("idle", idle).await;
    let coordinator = create(&mut one.ws, 1, "release", &[]).await;
    let (data, session) = (
        rig.api.orchestrator.dir.path().to_path_buf(),
        rig.sid.to_string(),
    );
    tokio::task::spawn_blocking(move || {
        let row = RuntimeRow {
            state: PodState::Running,
            session: Some(session),
            ..RuntimeRow::dedicated(&coordinator, 1)
        };
        runtime_store(&data).put(&row).unwrap();
    })
    .await
    .unwrap();
    one.send(2, "m1").await;
    let turn = one.busy().await;
    one.refused("stop_session", json!({}), "coordinator_session")
        .await;
    one.does("stop_turn", json!({"turn":turn})).await;
    one.sees("asked", asked).await;
    assert_eq!(starts(rig.dir.path()), 1, "its agent runs on");
}

/// US3 scenario 5: after a daemon restart the queue is shown again, on hold, under new ids.
#[tokio::test(flavor = "multi_thread")]
async fn a_queue_is_shown_on_hold_after_a_daemon_restart() {
    fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let history = tempfile::tempdir().unwrap();
    let session = structured_session(SessionLocation::Default);
    let sid = session.id;
    let api = Api::start().await;
    stream_script(dir.path(), &gated());
    let store = || HistoryStore::new(history.path().to_path_buf(), true);
    let link = || {
        let sessions = catalog(dir.path(), vec![session.clone()]);
        api.daemon_with("d1", sessions, |state| state.set_history_store(store()))
    };
    let daemon = link().await;
    micold_daemon::platform::server::spawn_input_driver(Arc::clone(&daemon.state));
    let start = |d: &Daemon| {
        d.state
            .start_session(sid, LaunchMode::Fresh)
            .expect("starts")
    };
    start(&daemon);
    let mut one = Window::on(&api, sid).await;
    one.sees("idle", idle).await;
    one.send(1, "m1").await;
    one.send(2, "q1").await;
    let entry = one.waiting("q1").await;
    let file = history.path().join(format!("{}.queue", sid.0));
    let deadline = Instant::now() + WAIT;
    while !file.exists() {
        assert!(Instant::now() < deadline, "the queue was never saved");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    daemon.state.stop_session(sid);
    daemon.drop_link();

    let again = link().await;
    micold_daemon::platform::server::spawn_input_driver(Arc::clone(&again.state));
    start(&again);
    let mut one = Window::on(&api, sid).await;
    let input = one
        .sees("idle, held", |i| idle(i) && i["hold"] == true)
        .await;
    assert_eq!(texts(&input), ["q1"], "{input}");
    let restored = one.waiting("q1").await;
    assert_ne!(restored, entry, "an id is never used twice");
    one.refused("remove_queued", json!({"entry":entry}), "queue_gone")
        .await;
    one.does("release_queue", json!({})).await;
    delivered_is(dir.path(), &["m1", "q1"]).await;
    again.state.stop_session(sid);
}

/// E3, FR-014, FR-015: a stop puts the waiting messages on hold; a message sent then goes first; two
/// windows that release at once send each waiting message once, in order.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_queue_is_released_once_and_in_order() {
    let rig = Rig::start(&stoppable()).await;
    let (mut one, mut two) = (rig.window().await, rig.window().await);
    one.sees("idle", idle).await;
    one.does("release_queue", json!({})).await;
    one.send(1, "m1").await;
    one.send(2, "q1").await;
    one.send(3, "q2").await;
    let turn = one.busy().await;
    one.does("stop_turn", json!({"turn":turn})).await;
    for window in [&mut one, &mut two] {
        let input = window
            .sees("on hold", |i| idle(i) && i["hold"] == true)
            .await;
        assert_eq!(texts(&input), ["q1", "q2"], "{input}");
    }
    one.send(4, "m2").await;
    one.busy().await;
    rig.end_turn(2);
    let input = one.sees("idle again", idle).await;
    assert_eq!(texts(&input), ["q1", "q2"], "still held: {input}");
    delivered_is(rig.dir.path(), &["m1", "m2"]).await;

    let (first, second) = tokio::join!(
        one.ask(5, "release_queue", json!({})),
        two.ask(5, "release_queue", json!({}))
    );
    assert_eq!(
        (&first["type"], &second["type"]),
        (&json!("ok"), &json!("ok"))
    );
    for window in [&mut one, &mut two] {
        window
            .sees("released", |i| i["hold"] == false && texts(i) == ["q2"])
            .await;
    }
    rig.end_turn(3);
    rig.end_turn(4);
    one.sees("all sent", |i| idle(i) && texts(i).is_empty())
        .await;
    delivered_is(rig.dir.path(), &["m1", "m2", "q1", "q2"]).await;
}

/// E5, FR-016, FR-017: a permission input past the preview is read whole, by a reader too, until the
/// request is answered; then it is `prompt_closed`.
#[tokio::test(flavor = "multi_thread")]
async fn a_cut_permission_input_is_read_whole() {
    let input = json!({"command": format!("echo {}3001-the-end", "x".repeat(1_000_000))});
    let asked = input.clone();
    let rig = Rig::start_as(
        move |dir| {
            let call = prompt_call_file(dir, "p1", "Bash", asked, "toolu_p1");
            format!("prompt {}\n", call.display())
        },
        false,
    )
    .await;
    let mut one = rig.window().await;
    one.until("asked for permission", |w| !w.prompts.is_empty())
        .await;
    let prompt = one.prompts[0].clone();
    assert_eq!(prompt["input_truncated"], true, "the preview is cut");
    let id = prompt["id"].clone();
    rig.auth.set_role(Role::Viewer);
    let mut reader = rig.window().await;
    for window in [&mut one, &mut reader] {
        let read = window
            .ask(3, "read_permission_input", json!({"prompt":id}))
            .await;
        assert_eq!(read["type"], "permission_input", "{}", read["type"]);
        let text = read["text"].as_str().expect("a text");
        assert_eq!(serde_json::from_str::<Value>(text).unwrap(), input);
    }
    let answer = json!({"prompt":id,"choice":{"kind":"allow"}});
    let refused = reader.ask(4, "answer_permission", answer.clone()).await;
    assert_eq!(refused["code"], "forbidden", "{refused}");
    rig.auth.set_role(Role::Owner);
    let mut owner = rig.window().await;
    owner.does("answer_permission", answer).await;
    assert_eq!(prompt_answers(rig.dir.path(), 1)[0]["behavior"], "allow");
    for prompt in [id, json!(999)] {
        owner
            .refused(
                "read_permission_input",
                json!({"prompt":prompt}),
                "prompt_closed",
            )
            .await;
    }
    never_logged("3001-the-end");
}

/// E7, FR-020: a stop, an edit and a release in one session leave the other's turn, queue and CLI
/// alone.
#[tokio::test(flavor = "multi_thread")]
async fn one_sessions_changes_leave_the_other_alone() {
    fake_stream_cli();
    let project = tempfile::tempdir().unwrap();
    crate::mcp::init_repo(project.path());
    let dirs: Vec<PathBuf> = ["a", "b"]
        .into_iter()
        .map(|name| crate::mcp::add_worktree(project.path(), name))
        .collect();
    let sessions = ["a", "b"].map(|n| structured_session(SessionLocation::Worktree(n.into())));
    let ids = [sessions[0].id, sessions[1].id];
    let api = Api::start().await;
    let daemon = api
        .daemon("d1", catalog(project.path(), sessions.to_vec()))
        .await;
    micold_daemon::platform::server::spawn_input_driver(Arc::clone(&daemon.state));
    let mut windows = Vec::new();
    for (id, dir) in ids.into_iter().zip(&dirs) {
        stream_script(dir, &stoppable());
        daemon
            .state
            .start_session_gated(
                id,
                LaunchMode::Fresh,
                micold_core::sessions::occupancy::Additional::Yes,
            )
            .expect("starts");
        let mut window = Window::on(&api, id).await;
        window.sees("idle", idle).await;
        window.send(1, "m1").await;
        window.send(2, "q1").await;
        window.busy().await;
        window.waiting("q1").await;
        windows.push(window);
    }
    let [one, other] = &mut windows[..] else {
        unreachable!()
    };
    let before = other.input.clone();
    let (turn, entry) = (one.busy().await, one.waiting("q1").await);
    one.does(
        "edit_queued",
        json!({"entry":entry,"text":"edited","keep":[],"pictures":0}),
    )
    .await;
    one.does("stop_turn", json!({"turn":turn})).await;
    one.sees("held", |i| idle(i) && i["hold"] == true).await;
    one.does("release_queue", json!({})).await;
    delivered_is(&dirs[0], &["m1", "edited"]).await;
    // Another session's id for an entry or a turn is not this one's.
    other
        .refused("remove_queued", json!({"entry":entry + 77}), "queue_gone")
        .await;
    assert_eq!(other.input, before);
    other.open().await;
    assert_eq!(other.input, before);
    delivered_is(&dirs[1], &["m1"]).await;
    for id in ids {
        daemon.state.stop_session(id);
    }
}
