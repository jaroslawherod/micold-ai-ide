//! #3001 (`specs/3001-web-stop-turn-queue`, plan.md *End-to-end cases*): over `/api/ws`, against a
//! real daemon and the recorded stand-in CLI, every window that shows a structured session knows
//! its turn, its hold and the messages that wait.
// unix-only: the stand-in CLI of support/structured.rs is a POSIX shell script on PATH.
#![cfg(unix)]

use std::sync::Arc;
use std::time::Duration;

use micold_core::access::auth::Role;
use micold_core::sessions::session::{
    AiCli, Session, SessionId, SessionLabel, SessionLocation, TerminalMode,
};
use micold_core::sessions::terminal::LaunchMode;
use micold_orchestrator::access::authn::StaticAuthenticator;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::linked_daemon::Daemon;
use crate::structured::{fake_stream_cli, fixture, stream_script, structured_session};
use crate::ws_session_control::project_and_root;
use crate::ws_support::{fast, Api, Ws};

/// How long a push may take before the case fails. SC-004's 1 s is asserted where it is claimed.
const WAIT: Duration = Duration::from_secs(15);

/// One running structured session on a real daemon behind a real orchestrator.
struct Rig {
    dir: tempfile::TempDir,
    api: Api,
    auth: Arc<StaticAuthenticator>,
    daemon: Daemon,
    sid: SessionId,
    terminal: String,
}

/// One turn per message, each open until the test writes `turn-<n>` ([`Rig::end_turn`]).
fn gated() -> String {
    format!(
        "on-message-gated {}\n",
        fixture("text-turn.jsonl").display()
    )
}

impl Rig {
    async fn start(script: &str) -> Self {
        fake_stream_cli();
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
        let api = Api::start_with(ApiOptions {
            authenticator: Some(Arc::clone(&auth) as _),
            ..fast()
        })
        .await;
        let daemon = api
            .daemon("d1", catalog(dir.path(), vec![structured, terminal]))
            .await;
        micold_daemon::platform::server::spawn_input_driver(Arc::clone(&daemon.state));
        stream_script(dir.path(), script);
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
        }
    }

    /// A socket that shows the session.
    async fn window(&self) -> Window {
        let mut ws = self.api.client().await;
        let (project, _) = project_and_root(&mut ws).await;
        let mut window = Window {
            ws,
            project,
            session: self.sid.to_string(),
            stream: 0,
            input: Value::Null,
        };
        window.open().await;
        window
    }

    fn end_turn(&self, n: u32) {
        std::fs::write(self.dir.path().join(format!("turn-{n}")), "").unwrap();
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.daemon.state.stop_session(self.sid);
    }
}

/// One client window: its socket and the input it was last told.
struct Window {
    ws: Ws,
    project: String,
    session: String,
    stream: u64,
    input: Value,
}

impl Window {
    /// Open the session's transcript, again when it is open.
    async fn open(&mut self) -> Value {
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
        opened
    }

    async fn ask(&mut self, id: u64, kind: &str, fields: Value) -> Value {
        let mut request = json!({"id":id,"type":kind,"daemon":"d1","session":self.session});
        for (key, value) in fields.as_object().expect("fields") {
            request[key] = value.clone();
        }
        self.ws.ask(request).await
    }

    async fn send(&mut self, id: u64, text: &str) {
        let sent = self.ask(id, "send_prompt", json!({"text":text})).await;
        assert_eq!(sent["type"], "ok", "{text}: {sent}");
    }

    /// Wait until the input satisfies `done`; returns it.
    async fn sees(&mut self, what: &str, done: impl Fn(&Value) -> bool) -> Value {
        let wait = tokio::time::timeout(WAIT, async {
            while !done(&self.input) {
                let message = self.ws.next().await;
                if message["type"] == "session_input" && message["session"] == self.session {
                    assert_eq!(message["stream"], self.stream, "{message}");
                    self.input = message["input"].clone();
                }
            }
        })
        .await;
        assert!(wait.is_ok(), "{what}: never seen; last {}", self.input);
        self.input.clone()
    }
}

fn texts(input: &Value) -> Vec<&str> {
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
