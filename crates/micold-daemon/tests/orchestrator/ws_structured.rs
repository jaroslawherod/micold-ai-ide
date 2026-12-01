//! #2061 T049 (US3 scenario 1, contracts/structured-ws.md): over `/api/ws` a client creates a
//! structured session, follows its transcript live and sends it a prompt; a terminal session is
//! refused, and closing a transcript the socket never opened is `not_found`.
// unix-only: the stand-in CLI of support/structured.rs is a POSIX shell script on PATH.
#![cfg(unix)]

use std::time::Duration;

use micold_core::session::{AiCli, Session, SessionLabel, SessionLocation, TerminalMode};
use micold_core::structured::StructuredEvent;
use micold_core::terminal::LaunchMode;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::structured::{fake_stream_cli, stdin_lines, stream_script, structured_session};
use crate::ws_session_control::{change_where, project_and_root};
use crate::ws_support::{Api, Ws};

fn line(n: usize) -> StructuredEvent {
    StructuredEvent::Unreadable {
        text: format!("line {n}"),
    }
}

fn texts(entries: &Value) -> Vec<String> {
    entries
        .as_array()
        .expect("entries")
        .iter()
        .filter_map(|e| e["text"].as_str())
        .filter(|t| t.starts_with("line "))
        .map(str::to_owned)
        .collect()
}

/// The next unsolicited `transcript_entries` message.
async fn pushed(ws: &mut Ws) -> Value {
    loop {
        let message = ws.next().await;
        if message["type"] == "transcript_entries" {
            return message;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_structured_session_is_created() {
    fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let created = ws
        .ask(
            json!({"id":2,"type":"create_session","daemon":"d1","project":project,
            "location":root,"kind":{"provider":"claude_code"},"structured":true}),
        )
        .await;
    assert_eq!(created["type"], "session_created", "{created}");
    let session = created["session"].as_str().unwrap().to_owned();
    let upsert = change_where(&mut ws, |c| {
        c["kind"] == "upsert" && c["entity"]["value"]["id"] == session.as_str()
    })
    .await;
    assert_eq!(upsert["entity"]["value"]["kind"], "structured", "{upsert}");

    let refused = ws
        .ask(
            json!({"id":3,"type":"create_session","daemon":"d1","project":project,
            "location":root,"kind":"terminal","structured":true}),
        )
        .await;
    assert_eq!(refused["reason"], "not_structured", "{refused}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_transcript_is_followed_and_a_prompt_delivered() {
    let dir = tempfile::tempdir().unwrap();
    fake_stream_cli();
    let structured = structured_session(SessionLocation::Default);
    let terminal = Session::restored(
        micold_core::session::SessionId::new(),
        SessionLocation::Default,
        SessionLabel::Named("Shell".into()),
        TerminalMode::Regular,
        AiCli::ClaudeCode,
    );
    let sid = structured.id;
    let (id, terminal_id) = (sid.to_string(), terminal.id.to_string());
    let api = Api::start().await;
    let daemon = api
        .daemon("d1", catalog(dir.path(), vec![structured, terminal]))
        .await;
    stream_script(dir.path(), "");
    daemon
        .state
        .start_session(sid, LaunchMode::Fresh)
        .expect("starts");
    let stream = daemon.state.event_stream(sid).expect("a stream");
    stream.push(line(0));

    let mut ws = api.client().await;
    let (project, _) = project_and_root(&mut ws).await;
    let opened = ws
        .ask(json!({"id":1,"type":"open_transcript","daemon":"d1","project":project,"session":id}))
        .await;
    assert_eq!(opened["type"], "transcript_opened", "{opened}");
    assert_eq!(texts(&opened["entries"]), ["line 0"], "{opened}");

    stream.push(line(1));
    let more = pushed(&mut ws).await;
    assert_eq!(more["session"], id.as_str(), "{more}");
    assert_eq!(texts(&more["entries"]), ["line 1"], "{more}");

    let sent = ws
        .ask(json!({"id":2,"type":"send_prompt","daemon":"d1","session":id,"text":"fix the login test"}))
        .await;
    assert_eq!(sent["type"], "ok", "{sent}");
    let delivered = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if stdin_lines(dir.path())
                .iter()
                .any(|l| l.contains("fix the login test"))
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(delivered.is_ok(), "the CLI never got the prompt");

    let closed = ws
        .ask(json!({"id":3,"type":"close_transcript","session":"nope"}))
        .await;
    assert_eq!(closed["code"], "not_found", "{closed}");
    ws.send(json!({"id":4,"type":"close_transcript","session":id}))
        .await;
    let terminal = ws
        .ask(json!({"id":5,"type":"open_transcript","daemon":"d1","project":project,"session":terminal_id}))
        .await;
    assert_eq!(terminal["code"], "terminal_not_supported", "{terminal}");
    let prompt = ws
        .ask(json!({"id":6,"type":"send_prompt","daemon":"d1","session":terminal_id,"text":"x"}))
        .await;
    assert_eq!(prompt["code"], "refused", "{prompt}");
    assert_eq!(prompt["reason"], "not_structured", "{prompt}");
    let unknown = ws
        .ask(json!({"id":7,"type":"send_prompt","daemon":"d1","session":"nope","text":"x"}))
        .await;
    assert_eq!(unknown["code"], "not_found", "{unknown}");
    let other_project = ws
        .ask(json!({"id":8,"type":"open_transcript","daemon":"d1","project":"other","session":id}))
        .await;
    assert_eq!(other_project["code"], "not_found", "{other_project}");
    daemon.state.stop_session(sid);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_transcript_is_reset_when_its_follower_lags_past_the_live_buffer() {
    let dir = tempfile::tempdir().unwrap();
    fake_stream_cli();
    let structured = structured_session(SessionLocation::Default);
    let sid = structured.id;
    let id = sid.to_string();
    let api = Api::start().await;
    let daemon = api
        .daemon("d1", catalog(dir.path(), vec![structured]))
        .await;
    stream_script(dir.path(), "");
    daemon
        .state
        .start_session(sid, LaunchMode::Fresh)
        .expect("starts");
    let stream = daemon.state.event_stream(sid).expect("a stream");
    stream.push(line(0));

    let mut ws = api.client().await;
    let (project, _) = project_and_root(&mut ws).await;
    let opened = ws
        .ask(json!({"id":1,"type":"open_transcript","daemon":"d1","project":project,"session":id}))
        .await;
    assert_eq!(opened["type"], "transcript_opened", "{opened}");
    // A burst past the live buffer makes the daemon resend its snapshot, which the relay cannot
    // splice into the entries it already sent: it resets the client instead.
    let burst = tokio::task::spawn_blocking(move || {
        for round in 0..50 {
            for n in 0..4000 {
                stream.push(line(round * 4000 + n + 1));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    let reset = tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let message = ws.next().await;
            if message["type"] == "transcript_reset" {
                return message;
            }
        }
    })
    .await
    .expect("a reset once the follower lagged");
    assert_eq!(reset["session"], id.as_str(), "{reset}");
    burst.abort();
}
