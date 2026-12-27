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
use std::sync::Arc;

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

/// #2061 T042a/T061 (FR-009): a terminal session's primary that crashes is restarted by
/// supervision; the open terminal follows it, reset to the new process's epoch, then live again.
#[tokio::test(flavor = "multi_thread")]
async fn a_supervised_restart_resets_the_terminal_then_streams_the_new_process() {
    use micold_core::sessions::session::{
        AiCli, Session, SessionLabel, SessionLocation, TerminalMode,
    };
    use micold_core::sessions::terminal::LaunchMode;

    let dir = tempfile::tempdir().unwrap();
    let shell = Session::restored(
        micold_core::sessions::session::SessionId::new(),
        SessionLocation::Default,
        SessionLabel::Named("Shell".into()),
        TerminalMode::Regular,
        AiCli::ClaudeCode,
    );
    let id = shell.id;
    let api = Api::start().await;
    let daemon = api.daemon("d1", catalog(dir.path(), vec![shell])).await;
    daemon
        .state
        .start_session(id, LaunchMode::Fresh)
        .expect("starts");
    let session = id.to_string();
    let mut ws = api.client().await;
    project_and_root(&mut ws).await;
    let opened = ws.ask(open(2, &session, None)).await;
    assert_eq!(opened["type"], "terminal_opened", "{opened}");
    let epoch = opened["epoch"].as_u64().unwrap();
    let mut stream = Stream {
        next: opened["pos"].as_u64().unwrap(),
        text: String::new(),
    };
    input(&mut ws, 3, &session, "echo before$((1+1))\r").await;
    stream.until(&mut ws, "before2").await;

    input(&mut ws, 4, &session, "exit 7\r").await;
    // Supervision ticks until the crash is seen and the shell respawned.
    let ticking = {
        let state = std::sync::Arc::clone(&daemon.state);
        tokio::spawn(async move {
            loop {
                micold_daemon::platform::server::supervisor_tick(&state).await;
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        })
    };
    let reset = loop {
        let message = ws.next().await;
        match message["type"].as_str() {
            Some("terminal_reset") => break message,
            Some("terminal_ended") => panic!("ended instead of restarting: {message}"),
            _ => {}
        }
    };
    ticking.abort();
    let new_epoch = reset["epoch"].as_u64().unwrap();
    assert!(new_epoch > epoch, "{reset}");
    let mut after = Stream {
        next: reset["pos"].as_u64().unwrap(),
        text: String::new(),
    };
    input(&mut ws, 5, &session, "echo after$((2+1))\r").await;
    after.until(&mut ws, "after3").await;
}

/// #2061 T062 (M1b review A F2): an open terminal is keyed by the session id, not its spelling, so
/// input naming it in upper case reaches it.
#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_is_found_by_its_session_id_in_any_spelling() {
    let (_api, _daemon, _dir, mut ws, session) = terminal_session().await;
    let opened = ws.ask(open(2, &session, None)).await;
    let mut stream = Stream {
        next: opened["pos"].as_u64().unwrap(),
        text: String::new(),
    };
    input(&mut ws, 3, &session.to_uppercase(), "echo upper$((1+1))\r").await;
    stream.until(&mut ws, "upper2").await;
}

/// #2061 T062 (M1b review A F1): when the daemon's link goes for good, the open terminal counts as
/// ended and input to it is refused `session_ended`. Since #1730 a lost link parks the relay's
/// conn; it ends when the daemon (here crashed, its conns gone) links again without it.
#[tokio::test(flavor = "multi_thread")]
async fn input_after_the_daemon_link_went_is_refused_as_ended() {
    let (api, daemon, _dir, mut ws, session) = terminal_session().await;
    ws.ask(open(2, &session, None)).await;
    daemon.drop_link();
    let _relinked = crate::linked_daemon::Daemon::link_state(
        &api.orchestrator,
        "d1",
        Arc::clone(&daemon.state),
    );
    for n in 3.. {
        input(&mut ws, n, &session, "echo hi\r").await;
        let reply = tokio::time::timeout(std::time::Duration::from_millis(200), ws.reply(n)).await;
        if let Ok(refused) = reply {
            assert_eq!(refused["reason"], "session_ended", "{refused}");
            break;
        }
        assert!(n < 100, "input was never refused");
    }
}

/// #2999 US4 scenario 1: two browsers show and size terminals of one daemon at the same time, and
/// neither is pushed out.
#[tokio::test(flavor = "multi_thread")]
async fn two_sockets_show_and_resize_terminals_of_one_daemon() {
    let (api, _daemon, _dir, mut one, first) = terminal_session().await;
    let mut two = api.client().await;
    let (project, root) = project_and_root(&mut two).await;
    let created = two
        .ask(json!({"id":1,"type":"create_session","daemon":"d1","project":project,"location":root,"kind":"terminal","allow_additional_session":true}))
        .await;
    assert_eq!(created["type"], "session_created", "{created}");
    let second = created["session"].as_str().unwrap().to_owned();

    let mut streams = Vec::new();
    for (ws, session) in [(&mut one, &first), (&mut two, &second)] {
        let opened = ws.ask(open(2, session, None)).await;
        assert_eq!(opened["type"], "terminal_opened", "{opened}");
        streams.push(Stream {
            next: opened["pos"].as_u64().unwrap(),
            text: String::new(),
        });
    }
    for (stream, cols) in [(0, 101), (1, 102), (0, 103)] {
        let (ws, session) = match stream {
            0 => (&mut one, &first),
            _ => (&mut two, &second),
        };
        ws.send(json!({"id":4,"type":"terminal_resize","session":session,"cols":cols,"rows":33}))
            .await;
        input(ws, cols, session, "stty size\r").await;
        // `until` panics when the stream ends.
        streams[stream].until(ws, &format!("33 {cols}")).await;
    }
}
