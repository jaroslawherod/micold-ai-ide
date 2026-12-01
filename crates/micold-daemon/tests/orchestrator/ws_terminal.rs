//! #2061 T014 (FR-003, FR-004, FR-007, FR-012, SC-004): a terminal session's output over `/api/ws`.
//! `open_terminal` replays the retained output then streams live with contiguous positions; `from`
//! resumes, an evicted `from` starts with `terminal_gap`, another epoch's with `terminal_reset`;
//! input reaches the PTY, a resize changes `stty size`, the end arrives as `terminal_ended` with
//! the exit status, and later input is refused `session_ended`. The 1 MiB cap on unsent output is
//! the unit test of `orchestrator::terminal::Outbox`.
// unix-only: the session runs the user's login shell.
#![cfg(unix)]

use base64::Engine;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::ws_session_control::project_and_root;
use crate::ws_support::{Api, Ws};

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

/// An orchestrator, a daemon and a terminal session created over the API, with its client.
async fn terminal_session() -> (
    Api,
    crate::linked_daemon::Daemon,
    tempfile::TempDir,
    Ws,
    String,
) {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let created = ws
        .ask(json!({"id":1,"type":"create_session","daemon":"d1","project":project,"location":root,"kind":"terminal"}))
        .await;
    assert_eq!(created["type"], "session_created", "{created}");
    let session = created["session"].as_str().unwrap().to_owned();
    (api, daemon, dir, ws, session)
}

fn open(id: u64, session: &str, from: Option<(u64, u64)>) -> Value {
    let mut request = json!({"id":id,"type":"open_terminal","daemon":"d1","session":session});
    if let Some((epoch, pos)) = from {
        request["from"] = json!({"epoch":epoch,"pos":pos});
    }
    request
}

async fn input(ws: &mut Ws, id: u64, session: &str, text: &str) {
    ws.send(json!({"id":id,"type":"terminal_input","session":session,"serial":id,"data":B64.encode(text)}))
        .await;
}

/// The stream as read: output bytes from `next`, contiguous, until they contain `marker`.
struct Stream {
    next: u64,
    text: String,
}

impl Stream {
    async fn until(&mut self, ws: &mut Ws, marker: &str) {
        while !self.text.contains(marker) {
            let message = ws.next().await;
            match message["type"].as_str() {
                Some("terminal_output") => {
                    assert_eq!(message["pos"], self.next, "contiguous output: {message}");
                    let bytes = B64.decode(message["data"].as_str().unwrap()).unwrap();
                    assert!(bytes.len() <= 64 * 1024);
                    self.next += bytes.len() as u64;
                    self.text.push_str(&String::from_utf8_lossy(&bytes));
                }
                Some("terminal_gap" | "terminal_reset" | "terminal_ended") => {
                    panic!("unexpected {message} before {marker:?}")
                }
                _ => {}
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_streams_takes_input_and_resizes_then_ends() {
    let (_api, _daemon, _dir, mut ws, session) = terminal_session().await;
    let opened = ws.ask(open(2, &session, None)).await;
    assert_eq!(opened["type"], "terminal_opened", "{opened}");
    assert_eq!(opened["start"], 0, "{opened}");
    let epoch = opened["epoch"].as_u64().unwrap();
    let mut stream = Stream {
        next: opened["pos"].as_u64().unwrap(),
        text: String::new(),
    };

    input(&mut ws, 3, &session, "echo mark$((40+2))\r").await;
    stream.until(&mut ws, "mark42").await;
    ws.send(json!({"id":4,"type":"terminal_resize","session":session,"cols":120,"rows":40}))
        .await;
    input(&mut ws, 5, &session, "stty size\r").await;
    stream.until(&mut ws, "40 120").await;

    // A second socket resumes from a mid position and sees the bytes from there.
    let mut other = _api.client().await;
    let resumed = other.ask(open(1, &session, Some((epoch, 3)))).await;
    assert_eq!(resumed["pos"], 3, "{resumed}");
    let mut from_mid = Stream {
        next: 3,
        text: String::new(),
    };
    from_mid.until(&mut other, "mark42").await;
    // Another epoch's position: reset, then the current epoch from its start.
    let reset_open = other.ask(open(2, &session, Some((epoch + 1, 9)))).await;
    assert_eq!(reset_open["type"], "terminal_opened", "{reset_open}");
    loop {
        let message = other.next().await;
        if message["type"] == "terminal_reset" {
            assert_eq!(message["epoch"], epoch, "{message}");
            break;
        }
    }

    input(&mut ws, 6, &session, "exit 3\r").await;
    let ended = loop {
        let message = ws.next().await;
        if message["type"] == "terminal_ended" {
            break message;
        }
    };
    assert_eq!(ended["session"], session.as_str(), "{ended}");
    assert_eq!(ended["exit_status"], 3, "{ended}");
    input(&mut ws, 7, &session, "echo late\r").await;
    let refused = ws.reply(7).await;
    assert_eq!(refused["reason"], "session_ended", "{refused}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_evicted_position_starts_with_a_gap() {
    let (_api, _daemon, _dir, mut ws, session) = terminal_session().await;
    let opened = ws.ask(open(2, &session, None)).await;
    let epoch = opened["epoch"].as_u64().unwrap();
    // 5 MB through a 4 MiB ring evicts the start.
    input(
        &mut ws,
        3,
        &session,
        "head -c 5000000 /dev/zero | tr '\\0' a; echo done$((1+1))\r",
    )
    .await;
    let mut stream = Stream {
        next: opened["pos"].as_u64().unwrap(),
        text: String::new(),
    };
    loop {
        let message = ws.next().await;
        match message["type"].as_str() {
            Some("terminal_output") => {
                let bytes = B64.decode(message["data"].as_str().unwrap()).unwrap();
                stream.next = message["pos"].as_u64().unwrap() + bytes.len() as u64;
                if String::from_utf8_lossy(&bytes).contains("done2") {
                    break;
                }
            }
            Some("terminal_gap") => stream.next = message["to"].as_u64().unwrap(),
            _ => {}
        }
    }
    ws.send(json!({"id":4,"type":"close_terminal","session":session}))
        .await;
    let mut other = _api.client().await;
    let reopened = other.ask(open(1, &session, Some((epoch, 0)))).await;
    assert_eq!(reopened["type"], "terminal_opened", "{reopened}");
    let start = reopened["start"].as_u64().unwrap();
    assert!(start > 0, "{reopened}");
    let gap = other.next().await;
    assert_eq!(gap["type"], "terminal_gap", "{gap}");
    assert_eq!(
        (gap["from"].as_u64(), gap["to"].as_u64()),
        (Some(0), Some(start))
    );
    let first = other.next().await;
    assert_eq!(first["type"], "terminal_output", "{first}");
    assert_eq!(first["pos"], start, "{first}");
}

#[tokio::test(flavor = "multi_thread")]
async fn input_for_a_terminal_not_opened_here_is_refused() {
    let (_api, _daemon, _dir, mut ws, session) = terminal_session().await;
    input(&mut ws, 2, &session, "echo hi\r").await;
    assert_eq!(ws.reply(2).await["reason"], "terminal_not_open");
    let resize = ws
        .ask(json!({"id":3,"type":"terminal_resize","session":session,"cols":80,"rows":24}))
        .await;
    assert_eq!(resize["reason"], "terminal_not_open");
}

/// #2061 T042b (Edge *Concurrency*, M1b review): two sockets typing into one session share its
/// input serial, so neither goes stale: each one's typing, in turn, reaches the shell.
#[tokio::test(flavor = "multi_thread")]
async fn two_sockets_typing_into_one_session_both_reach_it() {
    let (api, _daemon, _dir, mut ws, session) = terminal_session().await;
    let mut other = api.client().await;
    let first = ws.ask(open(2, &session, None)).await;
    let second = other.ask(open(2, &session, None)).await;
    let mut seen = Stream {
        next: first["pos"].as_u64().unwrap(),
        text: String::new(),
    };
    let mut also = Stream {
        next: second["pos"].as_u64().unwrap(),
        text: String::new(),
    };
    input(&mut ws, 3, &session, "echo one$((1+1))\r").await;
    seen.until(&mut ws, "one2").await;
    input(&mut other, 3, &session, "echo two$((2+1))\r").await;
    also.until(&mut other, "two3").await;
    input(&mut ws, 4, &session, "echo three$((3+1))\r").await;
    seen.until(&mut ws, "three4").await;
    also.until(&mut other, "three4").await;
}
