//! #2061 T049 (US3 scenario 1, contracts/structured-ws.md): over `/api/ws` a client creates a
//! structured session, follows its transcript live and sends it a prompt; a terminal session is
//! refused, and closing a transcript the socket never opened is `not_found`. #2061 T055/T056 (US3
//! scenario 2): a followed session's permission prompts are pushed and answered, and its effort set.
// unix-only: the stand-in CLI of support/structured.rs is a POSIX shell script on PATH.
#![cfg(unix)]

use std::time::Duration;

use micold_core::sessions::session::{AiCli, Session, SessionLabel, SessionLocation, TerminalMode};
use micold_core::sessions::structured::StructuredEvent;
use micold_core::sessions::terminal::LaunchMode;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::structured::{
    fake_stream_cli, prompt_answers, prompt_call_file, stdin_lines, stream_script,
    structured_session,
};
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
    pushed_of(ws, "transcript_entries").await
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
        micold_core::sessions::session::SessionId::new(),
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
        .ask(json!({"id":2,"type":"send_prompt","daemon":"d1","session":id,"text":"fix the login test","images":[{"name":"a.png","data":"iVBORw0KGgowMDAw"}]}))
        .await;
    assert_eq!(sent["type"], "ok", "{sent}");
    let delivered = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if stdin_lines(dir.path())
                .iter()
                .any(|l| l.contains("fix the login test") && l.contains("iVBORw0KGgowMDAw"))
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(
        delivered.is_ok(),
        "the CLI never got the prompt and its picture"
    );

    // #2061 M3d: the prompt above carried a picture; a file that is not one is refused.
    let refused = ws
        .ask(json!({"id":20,"type":"send_prompt","daemon":"d1","session":id,"text":"see","images":[{"name":"notes.txt","data":"aGVsbG8="}]}))
        .await;
    assert_eq!(refused["code"], "refused", "{refused}");
    assert_eq!(refused["reason"], "attachment_refused", "{refused}");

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

/// BUG-2216: a daemon that restarted holds its structured sessions on record with no process; a
/// prompt to one was refused with the bare `refused`. It now resumes the session and is delivered,
/// and a refused prompt names why (`blank_prompt` here) for the client to word.
#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_to_a_session_no_process_hosts_resumes_it() {
    let dir = tempfile::tempdir().unwrap();
    fake_stream_cli();
    let structured = structured_session(SessionLocation::Default);
    let id = structured.id.to_string();
    let api = Api::start().await;
    // Never started here: as every session is after the daemon restarted.
    let _daemon = api
        .daemon("d1", catalog(dir.path(), vec![structured]))
        .await;
    stream_script(dir.path(), "await-stdin\n");

    let mut ws = api.client().await;
    let blank = ws
        .ask(json!({"id":1,"type":"send_prompt","daemon":"d1","session":id,"text":"  "}))
        .await;
    assert_eq!(blank["reason"], "blank_prompt", "{blank}");
    let sent = ws
        .ask(json!({"id":2,"type":"send_prompt","daemon":"d1","session":id,"text":"after the restart"}))
        .await;
    assert_eq!(sent["type"], "ok", "{sent}");
    let delivered = tokio::time::timeout(Duration::from_secs(15), async {
        while !stdin_lines(dir.path())
            .iter()
            .any(|l| l.contains("after the restart"))
        {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(delivered.is_ok(), "the resumed CLI never got the prompt");
}

/// #3522: a history the daemon sends in several messages is answered whole, and `tail` answers
/// with its newest entries, saying what was left out.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_history_opens_on_its_newest_entries() {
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
    // Together past half the frame limit: two daemon messages at least.
    for n in 0..4 {
        stream.push(StructuredEvent::Unreadable {
            text: format!("line {n}{}", " ".repeat(3 * 1024 * 1024)),
        });
    }

    let mut ws = api.client().await;
    let (project, _) = project_and_root(&mut ws).await;
    let numbers = |entries: &Value| -> Vec<String> {
        texts(entries)
            .iter()
            .map(|t| t.trim_end().to_owned())
            .collect()
    };
    let opened = ws
        .ask(json!({"id":1,"type":"open_transcript","daemon":"d1","project":project,"session":id,"tail":2}))
        .await;
    assert_eq!(numbers(&opened["entries"]), ["line 2", "line 3"]);
    assert_eq!(opened["earlier"]["entries"], 2);

    let wider = ws
        .ask(json!({"id":2,"type":"open_transcript","daemon":"d1","project":project,"session":id,"tail":2,"from":2}))
        .await;
    assert_eq!(numbers(&wider["entries"]), ["line 1", "line 2", "line 3"]);
    assert_eq!(wider["earlier"]["entries"], 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_transcript_is_reset_when_its_follower_lags_past_the_live_buffer() {
    // Opened by default: the reset carries no `raw` (#2061 T266).
    let reset = lagged_reset(false).await;
    assert!(reset.get("raw").is_none(), "{reset}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_raw_transcripts_reset_says_so() {
    // The client drops a reset whose `raw` differs from its open's (#2061 T266).
    assert_eq!(lagged_reset(true).await["raw"], true);
}

/// The `transcript_reset` pushed to a follower of a session that lagged past the live buffer,
/// opened with `raw` or by default.
async fn lagged_reset(raw: bool) -> Value {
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
    let mut open =
        json!({"id":1,"type":"open_transcript","daemon":"d1","project":project,"session":id});
    if raw {
        open["raw"] = json!(true);
    }
    let opened = ws.ask(open).await;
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
    reset
}

/// The next unsolicited message of `kind`, within 15 s.
async fn pushed_of(ws: &mut Ws, kind: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            let message = ws.next().await;
            if message["type"] == kind {
                return message;
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no {kind} pushed"))
}

/// The stand-in's directive: wait for `gate` in `dir`, then ask permission for `npm test` as
/// tool call `toolu_<name>`.
fn gated_prompt(dir: &std::path::Path, gate: &str, name: &str) -> String {
    let input = json!({"command": "npm test"});
    let file = prompt_call_file(dir, name, "Bash", input, &format!("toolu_{name}"));
    format!(
        "await-file {}\nprompt {}\n",
        dir.join(gate).display(),
        file.display()
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn a_permission_prompt_is_pushed_answered_and_resolved() {
    let dir = tempfile::tempdir().unwrap();
    let bindings = tempfile::tempdir().unwrap();
    fake_stream_cli();
    crate::mcp::log();
    let structured = structured_session(SessionLocation::Default);
    let sid = structured.id;
    let id = sid.to_string();
    let api = Api::start().await;
    let daemon = api
        .daemon("d1", catalog(dir.path(), vec![structured]))
        .await;
    crate::mcp::serve_tool_server_as_is(&daemon.state, bindings.path().to_path_buf()).await;
    let script = gated_prompt(dir.path(), "gate1", "p1") + &gated_prompt(dir.path(), "gate2", "p2");
    stream_script(dir.path(), &script);
    daemon
        .state
        .start_session(sid, LaunchMode::Fresh)
        .expect("starts");

    let mut ws = api.client().await;
    let (project, _) = project_and_root(&mut ws).await;
    let opened = ws
        .ask(json!({"id":1,"type":"open_transcript","daemon":"d1","project":project,"session":id}))
        .await;
    assert_eq!(opened["type"], "transcript_opened", "{opened}");
    assert!(
        opened.get("prompts").is_none(),
        "none pending yet: {opened}"
    );

    std::fs::write(dir.path().join("gate1"), "").unwrap();
    let requested = pushed_of(&mut ws, "permission_requested").await;
    assert_eq!(requested["session"], id.as_str(), "{requested}");
    let prompt = &requested["prompt"];
    assert_eq!(prompt["tool_use_id"], "toolu_p1", "{requested}");
    assert_eq!(prompt["tool_name"], "Bash", "{requested}");
    assert_eq!(prompt["ask"]["kind"], "tool", "{requested}");
    let first = prompt["id"].as_u64().expect("an id");

    let answered = ws
        .ask(
            json!({"id":2,"type":"answer_permission","daemon":"d1","session":id,
            "prompt":first,"choice":{"kind":"allow"}}),
        )
        .await;
    assert_eq!(answered["type"], "ok", "{answered}");
    let resolved = pushed_of(&mut ws, "permission_resolved").await;
    assert_eq!(
        (
            &resolved["prompt"],
            &resolved["resolution"],
            &resolved["tool_use_id"]
        ),
        (&json!(first), &json!("allowed"), &json!("toolu_p1")),
        "{resolved}"
    );
    assert_eq!(prompt_answers(dir.path(), 1)[0]["behavior"], "allow");
    let again = ws
        .ask(
            json!({"id":3,"type":"answer_permission","daemon":"d1","session":id,
            "prompt":first,"choice":{"kind":"allow"}}),
        )
        .await;
    assert_eq!(again["code"], "refused", "{again}");

    // A socket opening the transcript while a prompt is pending is given it with the entries.
    std::fs::write(dir.path().join("gate2"), "").unwrap();
    let second = pushed_of(&mut ws, "permission_requested").await;
    let second_id = second["prompt"]["id"].as_u64().expect("an id");
    let mut late = api.client().await;
    let reopened = late
        .ask(json!({"id":1,"type":"open_transcript","daemon":"d1","project":project,"session":id}))
        .await;
    assert_eq!(reopened["prompts"][0]["id"], second_id, "{reopened}");
    assert_eq!(
        reopened["prompts"][0]["tool_use_id"], "toolu_p2",
        "{reopened}"
    );
    let denied = late
        .ask(
            json!({"id":2,"type":"answer_permission","daemon":"d1","session":id,
            "prompt":second_id,"choice":{"kind":"deny","message":"use the test db"}}),
        )
        .await;
    assert_eq!(denied["type"], "ok", "{denied}");
    let resolved = pushed_of(&mut ws, "permission_resolved").await;
    assert_eq!(resolved["resolution"], "denied", "{resolved}");
    let answers = prompt_answers(dir.path(), 2);
    assert_eq!(answers[1]["behavior"], "deny", "{answers:?}");
    assert_eq!(answers[1]["message"], "use the test db", "{answers:?}");
    daemon.state.stop_session(sid);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sessions_effort_is_set_and_carried_on_its_row() {
    let dir = tempfile::tempdir().unwrap();
    let structured = structured_session(SessionLocation::Default);
    let id = structured.id.to_string();
    let api = Api::start().await;
    let _daemon = api
        .daemon("d1", catalog(dir.path(), vec![structured]))
        .await;
    let mut ws = api.client().await;
    let _ = project_and_root(&mut ws).await;

    let set = ws
        .ask(json!({"id":2,"type":"set_effort","daemon":"d1","session":id,"effort":"high"}))
        .await;
    assert_eq!(set["type"], "ok", "{set}");
    let upsert = change_where(&mut ws, |c| {
        c["kind"] == "upsert"
            && c["entity"]["value"]["id"] == id.as_str()
            && c["entity"]["value"]["effort"] == "high"
    })
    .await;
    assert_eq!(upsert["entity"]["value"]["effort"], "high", "{upsert}");

    let bogus = ws
        .ask(json!({"id":3,"type":"set_effort","daemon":"d1","session":id,"effort":"--max"}))
        .await;
    assert_eq!(bogus["reason"], "invalid_effort", "{bogus}");
    let default = ws
        .ask(json!({"id":4,"type":"set_effort","daemon":"d1","session":id}))
        .await;
    assert_eq!(default["type"], "ok", "{default}");
    let cleared = change_where(&mut ws, |c| {
        c["kind"] == "upsert"
            && c["entity"]["value"]["id"] == id.as_str()
            && c["entity"]["value"].get("effort").is_none()
    })
    .await;
    assert_eq!(
        cleared["entity"]["value"]["kind"], "structured",
        "{cleared}"
    );
}

/// #2344 T004 (FR-004, FR-005, FR-006, contracts/client-api.md): `set_model` reaches the daemon's
/// existing model handling, and the session row carries the choice to every client.
#[tokio::test(flavor = "multi_thread")]
async fn a_sessions_model_is_set_and_carried_on_its_row() {
    let dir = tempfile::tempdir().unwrap();
    let structured = structured_session(SessionLocation::Default);
    let id = structured.id.to_string();
    let api = Api::start().await;
    let _daemon = api
        .daemon("d1", catalog(dir.path(), vec![structured]))
        .await;
    let mut ws = api.client().await;
    let _ = project_and_root(&mut ws).await;

    let set = ws
        .ask(json!({"id":2,"type":"set_model","daemon":"d1","session":id,"model":"opus"}))
        .await;
    assert_eq!(set["type"], "ok", "{set}");
    let upsert = change_where(&mut ws, |c| {
        c["kind"] == "upsert"
            && c["entity"]["value"]["id"] == id.as_str()
            && c["entity"]["value"]["model"] == "opus"
    })
    .await;
    assert_eq!(upsert["entity"]["value"]["model"], "opus", "{upsert}");

    for (ask, bad) in [(3, "--max"), (4, "two words")] {
        let refused = ws
            .ask(json!({"id":ask,"type":"set_model","daemon":"d1","session":id,"model":bad}))
            .await;
        assert_eq!(
            (&refused["type"], &refused["code"], &refused["reason"]),
            (&json!("error"), &json!("refused"), &json!("invalid_model")),
            "a name the app does not accept is refused before the daemon: {refused}"
        );
    }

    let default = ws
        .ask(json!({"id":5,"type":"set_model","daemon":"d1","session":id}))
        .await;
    assert_eq!(default["type"], "ok", "{default}");
    let cleared = change_where(&mut ws, |c| {
        c["kind"] == "upsert"
            && c["entity"]["value"]["id"] == id.as_str()
            && c["entity"]["value"].get("model").is_none()
    })
    .await;
    assert_eq!(
        cleared["entity"]["value"]["kind"], "structured",
        "the default model clears the key, not the row: {cleared}"
    );
}

/// #1737 M2 (T015): `create_session.model` is stored on the new row (with its `provider`); a bad
/// name is `invalid_model`; a terminal or another provider's create is `not_structured`.
#[tokio::test(flavor = "multi_thread")]
async fn a_model_on_create_is_stored_and_a_wrong_one_is_refused() {
    fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;

    let created = ws
        .ask(create_structured(
            2,
            &project,
            &root,
            json!({"model":"opus"}),
        ))
        .await;
    assert_eq!(created["type"], "session_created", "{created}");
    let session = created["session"].as_str().unwrap().to_owned();
    let row = change_where(&mut ws, |c| {
        c["kind"] == "upsert"
            && c["entity"]["value"]["id"] == session.as_str()
            && c["entity"]["value"]["model"] == "opus"
    })
    .await;
    assert_eq!(row["entity"]["value"]["provider"], "claude_code", "{row}");

    let bad = ws
        .ask(create_structured(
            3,
            &project,
            &root,
            json!({"model":"two words"}),
        ))
        .await;
    assert_eq!(bad["reason"], "invalid_model", "{bad}");
    for (n, request) in [
        json!({"id":4,"type":"create_session","daemon":"d1","project":project,"location":root,
            "kind":"terminal","model":"opus"}),
        json!({"id":5,"type":"create_session","daemon":"d1","project":project,"location":root,
            "kind":{"provider":"codex"},"model":"opus"}),
    ]
    .into_iter()
    .enumerate()
    {
        let refused = ws.ask(request).await;
        assert_eq!(refused["reason"], "not_structured", "{n}: {refused}");
    }
}

/// The texts of `entries` of kind `raw`.
fn raw_lines(entries: &Value) -> Vec<String> {
    entries
        .as_array()
        .expect("entries")
        .iter()
        .filter(|e| e["kind"] == "raw")
        .filter_map(|e| e["text"].as_str())
        .map(str::to_owned)
        .collect()
}

fn unknown_line(line: &str) -> StructuredEvent {
    StructuredEvent::Unrecognised {
        raw: line.to_owned(),
    }
}

/// #2061 T266 (FR-040, D16 item 3): with `raw`, a transcript's opening history, its live entries
/// and `read_session` carry the CLI lines no other entry shows, as written; without it, none.
#[tokio::test(flavor = "multi_thread")]
async fn raw_events_are_shown_only_when_asked() {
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
    stream.push(unknown_line(
        r#"{"type":"system","subtype":"unknown","n":0}"#,
    ));

    let mut ws = api.client().await;
    let (project, _) = project_and_root(&mut ws).await;
    let plain = ws
        .ask(json!({"id":1,"type":"open_transcript","daemon":"d1","project":project,"session":id}))
        .await;
    assert_eq!(plain["type"], "transcript_opened", "{plain}");
    assert_eq!(
        raw_lines(&plain["entries"]),
        Vec::<String>::new(),
        "{plain}"
    );
    let read = ws
        .ask(json!({"id":2,"type":"read_session","daemon":"d1","project":project,"session":id}))
        .await;
    assert_eq!(raw_lines(&read["entries"]), Vec::<String>::new(), "{read}");

    let raw = ws
        .ask(json!({"id":3,"type":"open_transcript","daemon":"d1","project":project,"session":id,"raw":true}))
        .await;
    assert_eq!(raw["type"], "transcript_opened", "{raw}");
    assert_eq!(
        raw["raw"], true,
        "the open says it shows raw entries: {raw}"
    );
    assert_eq!(
        raw_lines(&raw["entries"]),
        [r#"{"type":"system","subtype":"unknown","n":0}"#],
        "{raw}"
    );
    stream.push(unknown_line(
        r#"{"type":"system","subtype":"unknown","n":1}"#,
    ));
    let more = pushed(&mut ws).await;
    assert_eq!(
        raw_lines(&more["entries"]),
        [r#"{"type":"system","subtype":"unknown","n":1}"#],
        "{more}"
    );
    assert_eq!(
        more["raw"], true,
        "a raw relay says so on its pushes: {more}"
    );
    let read = ws
        .ask(json!({"id":4,"type":"read_session","daemon":"d1","project":project,"session":id,"raw":true}))
        .await;
    assert_eq!(raw_lines(&read["entries"]).len(), 2, "{read}");
    daemon.state.stop_session(sid);
}

/// A create of a structured Claude session with `extra` fields (a `permission_mode`).
fn create_structured(id: u64, project: &str, root: &str, extra: Value) -> Value {
    let mut request = json!({"id":id,"type":"create_session","daemon":"d1","project":project,
        "location":root,"kind":{"provider":"claude_code"},"structured":true});
    request
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    request
}

/// The row the feed upserts for `session`, once it carries `mode`.
async fn row_in_mode(ws: &mut Ws, session: &str, mode: &str) -> Value {
    change_where(ws, |c| {
        c["kind"] == "upsert"
            && c["entity"]["value"]["id"] == session
            && c["entity"]["value"]["permission_mode"] == mode
    })
    .await
}

/// #2206 T012 (FR-001, FR-003, SC-004): an explicit `permission_mode` is kept on create and `set_permission_mode` reaches every attached client's row.
#[tokio::test(flavor = "multi_thread")]
async fn an_explicit_permission_mode_is_kept_and_a_switch_reaches_every_client() {
    fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let mut other = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let _ = project_and_root(&mut other).await;

    for (n, mode) in [(2, "auto"), (4, "plan"), (6, "default")] {
        let created = ws
            .ask(create_structured(
                n,
                &project,
                &root,
                json!({"permission_mode": mode}),
            ))
            .await;
        assert_eq!(created["type"], "session_created", "{created}");
        let session = created["session"].as_str().unwrap().to_owned();
        row_in_mode(&mut ws, &session, mode).await;
    }

    // The session this one's CLI is to switch answers the control request.
    stream_script(dir.path(), "control success\n");
    let named = ws
        .ask(create_structured(
            8,
            &project,
            &root,
            json!({"permission_mode":"default"}),
        ))
        .await;
    let session = named["session"].as_str().unwrap().to_owned();
    row_in_mode(&mut ws, &session, "default").await;

    let set = ws
        .ask(json!({"id":9,"type":"set_permission_mode","daemon":"d1","session":session,"mode":"auto"}))
        .await;
    assert_eq!(set["type"], "ok", "{set}");
    row_in_mode(&mut ws, &session, "auto").await;
    row_in_mode(&mut other, &session, "auto").await;
}

/// #2206 T023 (FR-005, US1 s1): a structured Claude create that names no mode starts in Auto on a
/// daemon announcing `permission-auto/1`; a structured session of another provider stays Default.
#[tokio::test(flavor = "multi_thread")]
async fn default_mode_of_a_create_naming_none_is_auto_for_structured_claude_on_a_capable_daemon() {
    fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let created = ws
        .ask(create_structured(2, &project, &root, json!({})))
        .await;
    assert_eq!(created["type"], "session_created", "{created}");
    let session = created["session"].as_str().unwrap().to_owned();
    row_in_mode(&mut ws, &session, "auto").await;
    // An explicit Default is kept, not read as "none".
    let explicit = ws
        .ask(create_structured(
            4,
            &project,
            &root,
            json!({"permission_mode":"default"}),
        ))
        .await;
    let session = explicit["session"].as_str().unwrap().to_owned();
    row_in_mode(&mut ws, &session, "default").await;
}

/// #2225 T008 (FR-002 (5), FR-003, FR-008, US2 s4-s5): a Claude create with `structured` omitted
/// starts structured in Auto; an explicit `false` is a terminal session; a non-boolean is a
/// malformed request; an omitted `structured` with an explicit mode is accepted.
#[tokio::test(flavor = "multi_thread")]
async fn a_claude_create_without_structured_is_structured_in_auto() {
    fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let create = |id: u64, extra: Value| {
        let mut request = json!({"id":id,"type":"create_session","daemon":"d1",
            "project":project,"location":root,"kind":{"provider":"claude_code"}});
        request
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        request
    };

    let created = ws.ask(create(2, json!({}))).await;
    assert_eq!(created["type"], "session_created", "{created}");
    let session = created["session"].as_str().unwrap().to_owned();
    let row = row_in_mode(&mut ws, &session, "auto").await;
    assert_eq!(row["entity"]["value"]["kind"], "structured", "{row}");

    let terminal = ws.ask(create(3, json!({"structured":false}))).await;
    assert_eq!(terminal["type"], "session_created", "{terminal}");
    let session = terminal["session"].as_str().unwrap().to_owned();
    let row = change_where(&mut ws, |c| {
        c["kind"] == "upsert" && c["entity"]["value"]["id"] == session.as_str()
    })
    .await;
    assert_eq!(row["entity"]["value"]["kind"], "terminal", "{row}");

    // A non-boolean is the client API's malformed request, and creates nothing.
    let bad = ws.ask(create(4, json!({"structured":"yes"}))).await;
    assert_eq!(bad["code"], "malformed", "{bad}");

    let explicit = ws.ask(create(5, json!({"permission_mode":"plan"}))).await;
    assert_eq!(explicit["type"], "session_created", "{explicit}");
    let session = explicit["session"].as_str().unwrap().to_owned();
    row_in_mode(&mut ws, &session, "plan").await;
}

/// #2225 T008 (FR-003, spec edge case *concurrency*): two creates at once, one with an explicit
/// `false` and one with `structured` omitted, are terminal and structured: one request's flag does
/// not reach the other.
#[tokio::test(flavor = "multi_thread")]
async fn concurrent_creates_each_keep_their_own_structured_flag() {
    fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let (mut one, mut two) = (api.client().await, api.client().await);
    let (project, root) = project_and_root(&mut one).await;
    let _ = project_and_root(&mut two).await;
    let request = |id: u64, extra: Value| {
        let mut request = json!({"id":id,"type":"create_session","daemon":"d1",
            "project":project,"location":root,"kind":{"provider":"claude_code"}});
        request
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        request
    };
    let (terminal, structured) = tokio::join!(
        one.ask(request(2, json!({"structured":false}))),
        two.ask(request(2, json!({}))),
    );
    let terminal = terminal["session"].as_str().expect("created").to_owned();
    let structured = structured["session"].as_str().expect("created").to_owned();
    let row = row_in_mode(&mut one, &structured, "auto").await;
    assert_eq!(row["entity"]["value"]["kind"], "structured", "{row}");
    let row = change_where(&mut one, |c| {
        c["kind"] == "upsert" && c["entity"]["value"]["id"] == terminal.as_str()
    })
    .await;
    assert_eq!(row["entity"]["value"]["kind"], "terminal", "{row}");
}

/// #2206 T023 (FR-005, FR-011): on a daemon that did not announce `permission-auto/1` the same
/// create starts in Default, and is not refused.
#[tokio::test(flavor = "multi_thread")]
async fn default_mode_of_a_create_naming_none_is_default_on_a_daemon_without_the_capability() {
    fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api
        .daemon_lacking(
            "d1",
            catalog(dir.path(), vec![]),
            micold_core::coordination::work_order::CAP_PERMISSION_AUTO,
        )
        .await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let created = ws
        .ask(create_structured(2, &project, &root, json!({})))
        .await;
    assert_eq!(created["type"], "session_created", "{created}");
    let session = created["session"].as_str().unwrap().to_owned();
    row_in_mode(&mut ws, &session, "default").await;
}

/// #2206 T012 (FR-007): a `permission_mode` on a terminal or non-structured create is refused with
/// the sentence of feature 942 FR-018, and no session is created.
#[tokio::test(flavor = "multi_thread")]
async fn a_permission_mode_on_a_terminal_create_is_refused_with_the_mode_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let sentence = micold_core::sessions::session::ModeRefusal::NotStructured.to_string();
    for (n, request) in [
        json!({"id":2,"type":"create_session","daemon":"d1","project":project,"location":root,
            "kind":"terminal","permission_mode":"plan"}),
        json!({"id":3,"type":"create_session","daemon":"d1","project":project,"location":root,
            "kind":{"provider":"claude_code"},"structured":false,"permission_mode":"auto"}),
        json!({"id":4,"type":"create_session","daemon":"d1","project":project,"location":root,
            "kind":{"provider":"codex"},"permission_mode":"auto"}),
        // A structured create of another provider has no mode either (FR-007).
        json!({"id":5,"type":"create_session","daemon":"d1","project":project,"location":root,
            "kind":{"provider":"codex"},"structured":true,"permission_mode":"plan"}),
    ]
    .into_iter()
    .enumerate()
    {
        let refused = ws.ask(request).await;
        assert_eq!(refused["reason"], "not_structured", "{n}: {refused}");
        assert_eq!(refused["message"], sentence.as_str(), "{n}: {refused}");
    }
}

/// #2206 T012 (FR-011, US4 s3): an explicit Auto, on create or as a switch, is refused
/// `daemon_needs_upgrade` for a daemon that did not announce `permission-auto/1`; another mode is
/// not gated.
#[tokio::test(flavor = "multi_thread")]
async fn an_explicit_auto_permission_mode_needs_a_daemon_announcing_the_capability() {
    fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let structured = structured_session(SessionLocation::Default);
    let existing = structured.id.to_string();
    let api = Api::start().await;
    let _daemon = api
        .daemon_lacking(
            "d1",
            catalog(dir.path(), vec![structured]),
            micold_core::coordination::work_order::CAP_PERMISSION_AUTO,
        )
        .await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;

    let create = ws
        .ask(create_structured(
            2,
            &project,
            &root,
            json!({"permission_mode":"auto"}),
        ))
        .await;
    assert_eq!(create["reason"], "daemon_needs_upgrade", "{create}");
    let switch = ws
        .ask(json!({"id":3,"type":"set_permission_mode","daemon":"d1","session":existing,"mode":"auto"}))
        .await;
    assert_eq!(switch["reason"], "daemon_needs_upgrade", "{switch}");
    let plan = ws
        .ask(create_structured(
            4,
            &project,
            &root,
            json!({"permission_mode":"plan"}),
        ))
        .await;
    assert_eq!(plan["type"], "session_created", "{plan}");
}

/// #2206 review A F1: a terminal session never shows `auto_unavailable`, even when the flag was
/// set while it was an Auto structured session that fell back and was then switched to terminal.
#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_session_row_never_carries_permission_auto_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = structured_session(SessionLocation::Default);
    session.auto_unavailable = true;
    session.kind = micold_core::sessions::session::SessionKind::Terminal;
    let id = session.id.to_string();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![session])).await;
    let mut ws = api.client().await;
    let _ = project_and_root(&mut ws).await;

    let listed = ws.ask(json!({"id":2,"type":"list_sessions"})).await;
    let row = listed["rows"]
        .as_array()
        .and_then(|rows| rows.iter().find(|r| r["id"] == id.as_str()))
        .unwrap_or_else(|| panic!("no row for {id}: {listed}"));
    assert!(row.get("auto_unavailable").is_none(), "{row}");
}

// #2351 M1 (FR-001, FR-002, FR-011, SC-005, contracts/commands-ws.md): a structured session's own
// command list on `/api/ws`.

use micold_core::sessions::occupancy::Additional;

/// Wait, within 10 s, until `sid`'s history holds `count` events matching `which`.
async fn history_holds(
    state: &micold_daemon::platform::state::DaemonState,
    sid: micold_core::sessions::session::SessionId,
    count: usize,
    which: fn(&StructuredEvent) -> bool,
) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let held = state
            .event_stream(sid)
            .map(|s| {
                s.saved_snapshot()
                    .1
                    .iter()
                    .filter(|e| which(&e.event))
                    .count()
            })
            .unwrap_or(0);
        if held >= count {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "history holds {held} of {count}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn is_init(event: &StructuredEvent) -> bool {
    matches!(event, StructuredEvent::Init { .. })
}

fn is_report(event: &StructuredEvent) -> bool {
    matches!(event, StructuredEvent::CommandsReported { .. })
}

fn command_names(commands: &Value) -> Vec<String> {
    commands
        .as_array()
        .expect("commands")
        .iter()
        .map(|c| c["name"].as_str().expect("a name").to_owned())
        .collect()
}

fn one_command(name: &str) -> StructuredEvent {
    StructuredEvent::CommandsReported {
        commands: vec![micold_core::sessions::structured::ReportedCommand {
            name: name.into(),
            description: Some(format!("{name} described")),
            argument_hint: None,
            aliases: vec![],
            builtin: false,
        }],
        models: vec![],
    }
}

/// Stop `sid` and start it again with `script`, within 10 s.
async fn relaunch(
    state: &micold_daemon::platform::state::DaemonState,
    dir: &std::path::Path,
    sid: micold_core::sessions::session::SessionId,
    script: &str,
) {
    state.stop_session(sid);
    stream_script(dir, script);
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while state.start_session(sid, LaunchMode::Fresh).is_err() {
        assert!(std::time::Instant::now() < deadline, "never started again");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// T006 (FR-001, FR-005): a first spawn whose `initialize` goes unanswered still lists the
/// `init` names in the open; a session that reported nothing opens without a list.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_carries_the_sessions_init_names_or_no_list() {
    let dir = tempfile::tempdir().unwrap();
    fake_stream_cli();
    let listed = structured_session(SessionLocation::Default);
    let silent = structured_session(SessionLocation::Default);
    let (listed_id, silent_id) = (listed.id, silent.id);
    let api = Api::start().await;
    let daemon = api
        .daemon("d1", catalog(dir.path(), vec![listed, silent]))
        .await;
    stream_script(
        dir.path(),
        &format!(
            "replay {}\nawait-stdin\n",
            crate::structured::fixture("command-skill.jsonl").display()
        ),
    );
    daemon
        .state
        .start_session(listed_id, LaunchMode::Fresh)
        .expect("starts");
    history_holds(&daemon.state, listed_id, 1, is_init).await;
    stream_script(dir.path(), "");
    daemon
        .state
        .start_session_gated(silent_id, LaunchMode::Fresh, Additional::Yes)
        .expect("starts");
    daemon
        .state
        .event_stream(silent_id)
        .expect("a stream")
        .push(line(0));

    let mut ws = api.client().await;
    let (project, _) = project_and_root(&mut ws).await;
    let opened = ws
        .ask(
            json!({"id":1,"type":"open_transcript","daemon":"d1","project":project,
            "session":listed_id.to_string()}),
        )
        .await;
    assert_eq!(opened["type"], "transcript_opened", "{opened}");
    let names = command_names(&opened["commands"]);
    for name in ["greet", "hello", "doctor", "model", "config"] {
        assert!(names.iter().any(|n| n == name), "{name} in {names:?}");
    }
    let greet = opened["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "greet")
        .unwrap();
    assert_eq!(greet["kind"], "skill", "{greet}");
    assert!(
        greet.get("description").is_none(),
        "init names only: {greet}"
    );
    assert!(opened["commands_seq"].is_u64(), "{opened}");

    let bare = ws
        .ask(
            json!({"id":2,"type":"open_transcript","daemon":"d1","project":project,
            "session":silent_id.to_string()}),
        )
        .await;
    assert_eq!(bare["type"], "transcript_opened", "{bare}");
    assert!(bare.get("commands").is_none(), "{bare}");
    assert!(bare.get("commands_seq").is_none(), "{bare}");
    daemon.state.stop_session(listed_id);
    daemon.state.stop_session(silent_id);
}

/// #1737 (FR-002, FR-015): an open carries the model `system/init` reported as the resolved id and
/// no list before the CLI reported one; a relaunch whose `initialize` reports the models pushes
/// `transcript_models` with the list and the same resolved id.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_carries_the_resolved_model_and_a_relaunch_pushes_the_list() {
    let dir = tempfile::tempdir().unwrap();
    fake_stream_cli();
    let structured = structured_session(SessionLocation::Default);
    let sid = structured.id;
    let id = sid.to_string();
    let api = Api::start().await;
    let daemon = api
        .daemon("d1", catalog(dir.path(), vec![structured]))
        .await;
    stream_script(
        dir.path(),
        &format!(
            "replay {}\nawait-stdin\n",
            crate::structured::fixture("command-skill.jsonl").display()
        ),
    );
    daemon
        .state
        .start_session(sid, LaunchMode::Fresh)
        .expect("starts");
    history_holds(&daemon.state, sid, 1, is_init).await;

    let mut ws = api.client().await;
    let (project, _) = project_and_root(&mut ws).await;
    let opened = ws
        .ask(json!({"id":1,"type":"open_transcript","daemon":"d1","project":project,"session":id}))
        .await;
    assert_eq!(opened["resolved_model"], "claude-sonnet-5-5", "{opened}");
    assert!(opened.get("models").is_none(), "no report yet: {opened}");

    relaunch(&daemon.state, dir.path(), sid, "initialize\nawait-stdin\n").await;
    let push = pushed_of(&mut ws, "transcript_models").await;
    assert_eq!(push["session"], id.as_str(), "{push}");
    assert_eq!(push["resolved_model"], "claude-sonnet-5-5", "{push}");
    let values: Vec<_> = push["models"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|m| m["value"].as_str().unwrap().to_owned())
        .collect();
    assert!(values.iter().any(|v| v == "default"), "{values:?}");
    assert!(push["models"][0].get("effort").is_none(), "{push}");
    daemon.state.stop_session(sid);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_relaunch_that_reports_another_list_pushes_it_once() {
    relaunch_pushes(false).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_raw_opens_commands_push_says_so() {
    relaunch_pushes(true).await;
}

/// T007 (FR-002): a relaunch whose `initialize` reports a list other than the open's is pushed,
/// above the open's `seq` and with the open's `raw`; a further relaunch with the same list is not.
async fn relaunch_pushes(raw: bool) {
    let dir = tempfile::tempdir().unwrap();
    fake_stream_cli();
    let structured = structured_session(SessionLocation::Default);
    let sid = structured.id;
    let id = sid.to_string();
    let api = Api::start().await;
    let daemon = api
        .daemon("d1", catalog(dir.path(), vec![structured]))
        .await;
    stream_script(
        dir.path(),
        &format!(
            "replay {}\nawait-stdin\n",
            crate::structured::fixture("command-skill.jsonl").display()
        ),
    );
    daemon
        .state
        .start_session(sid, LaunchMode::Fresh)
        .expect("starts");
    history_holds(&daemon.state, sid, 1, is_init).await;

    let mut ws = api.client().await;
    let (project, _) = project_and_root(&mut ws).await;
    let mut open =
        json!({"id":1,"type":"open_transcript","daemon":"d1","project":project,"session":id});
    if raw {
        open["raw"] = json!(true);
    }
    let opened = ws.ask(open).await;
    let opened_seq = opened["commands_seq"].as_u64().expect("a list");

    relaunch(&daemon.state, dir.path(), sid, "initialize\nawait-stdin\n").await;
    let push = pushed_of(&mut ws, "transcript_commands").await;
    assert_eq!(push["session"], id.as_str(), "{push}");
    assert!(
        push["seq"].as_u64().unwrap() > opened_seq,
        "{push} after {opened_seq}"
    );
    let names = command_names(&push["commands"]);
    assert!(
        names.iter().any(|n| n == "compact"),
        "the recorded answer: {names:?}"
    );
    let compact = push["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "compact")
        .unwrap();
    assert!(compact["description"].is_string(), "{compact}");
    if raw {
        assert_eq!(push["raw"], true, "{push}");
    } else {
        assert!(push.get("raw").is_none(), "{push}");
    }

    relaunch(&daemon.state, dir.path(), sid, "initialize\nawait-stdin\n").await;
    history_holds(&daemon.state, sid, 2, is_report).await;
    let stream = daemon.state.event_stream(sid).expect("a stream");
    stream.push(line(99));
    let next = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            let message = ws.next().await;
            let entries = message["type"] == "transcript_entries"
                && texts(&message["entries"]).contains(&"line 99".to_owned());
            if message["type"] == "transcript_commands" || entries {
                return message;
            }
        }
    })
    .await
    .expect("line 99 pushed");
    assert_eq!(
        next["type"], "transcript_entries",
        "the same list again: {next}"
    );
    daemon.state.stop_session(sid);
}

/// T008 (FR-011, SC-005, Constitution II): two sessions on one socket each get only their own list,
/// in the open and in every push.
#[tokio::test(flavor = "multi_thread")]
async fn two_sessions_on_one_socket_each_get_only_their_own_list() {
    let dir = tempfile::tempdir().unwrap();
    fake_stream_cli();
    let sessions = vec![
        structured_session(SessionLocation::Default),
        structured_session(SessionLocation::Default),
    ];
    let sids = [sessions[0].id, sessions[1].id];
    let api = Api::start().await;
    let daemon = api.daemon("d1", catalog(dir.path(), sessions)).await;
    stream_script(dir.path(), "");
    let streams: Vec<_> = sids
        .iter()
        .zip(["alpha-only", "beta-only"])
        .map(|(sid, name)| {
            daemon
                .state
                .start_session_gated(*sid, LaunchMode::Fresh, Additional::Yes)
                .expect("starts");
            let stream = daemon.state.event_stream(*sid).expect("a stream");
            stream.push(one_command(name));
            stream
        })
        .collect();

    let mut ws = api.client().await;
    let (project, _) = project_and_root(&mut ws).await;
    for (n, (sid, (own, other))) in sids
        .iter()
        .zip([("alpha-only", "beta-only"), ("beta-only", "alpha-only")])
        .enumerate()
    {
        let opened = ws
            .ask(
                json!({"id":n + 1,"type":"open_transcript","daemon":"d1","project":project,
                "session":sid.to_string()}),
            )
            .await;
        let names = command_names(&opened["commands"]);
        assert!(names.iter().any(|x| x == own), "{own} in {names:?}");
        assert!(
            !names.iter().any(|x| x == other),
            "{other} not in {names:?}"
        );
    }
    streams[0].push(one_command("alpha-next"));
    streams[1].push(one_command("beta-next"));
    let mut seen = std::collections::HashMap::new();
    while seen.len() < 2 {
        let push = pushed_of(&mut ws, "transcript_commands").await;
        let session = push["session"].as_str().unwrap().to_owned();
        seen.insert(session, command_names(&push["commands"]));
    }
    for (sid, (own, other)) in sids
        .iter()
        .zip([("alpha-next", "beta-next"), ("beta-next", "alpha-next")])
    {
        let names = &seen[&sid.to_string()];
        assert!(names.iter().any(|x| x == own), "{own} in {names:?}");
        assert!(
            !names.iter().any(|x| x == other || x.ends_with("-only")),
            "only its own latest list: {names:?}"
        );
    }
    for sid in sids {
        daemon.state.stop_session(sid);
    }
}
