//! #1952 (FR-005, FR-011): a session start that the CLI answers with `authentication_failed` rings
//! the daemon's check line and never waits for the check; a connecting client is told the Claude
//! state only once a check has ended.
//!
//! The stand-in CLI of `support/structured.rs` replays `auth-failure.jsonl` (a synthetic
//! `assistant` line with top-level `error: "authentication_failed"`).
// unix-only: the stand-in CLI is a `#!/bin/sh`-compatible program put first on PATH as `claude`.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{ClientMsg, DaemonMsg};
use micold_core::sessions::session::SessionId;
use micold_core::sessions::terminal::LaunchMode;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::sessions::claude_state::{asks_for_check, Probe};

#[path = "support/conn.rs"]
mod conn;
#[path = "support/history.rs"]
mod history;
#[path = "support/mcp.rs"]
mod mcp;
#[path = "support/stand_in_script.rs"]
mod stand_in_script;
#[path = "support/structured.rs"]
mod structured;
use conn::{connect, Client};
use history::service;
use stand_in_script::write_sh;
use structured::{
    events_until, fake_stream_cli, fixture, stream_script, structured_session, viewer,
};

const SIGNED_IN: &str = r#"{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty"}"#;

fn probe_of(path: PathBuf) -> Probe {
    Probe {
        program: path.into_os_string(),
        env: Vec::new(),
        timeout: Duration::from_secs(20),
        configured: None,
    }
}

/// A stand-in `claude` for a check: it signals `started` in `dir`, blocks until the test writes
/// the returned gate (a fifo), then prints a signed-in state.
fn gated_probe(dir: &Path) -> (Probe, PathBuf) {
    let gate = dir.join("gate");
    assert!(std::process::Command::new("mkfifo")
        .arg(&gate)
        .status()
        .unwrap()
        .success());
    let path = dir.join("claude");
    write_sh(
        &path,
        &format!(
            "echo x > '{}'\nread go < '{}'\nprintf '%s' '{SIGNED_IN}'\n",
            dir.join("started").display(),
            gate.display()
        ),
    );
    (probe_of(path), gate)
}

/// A daemon with one structured session whose CLI answers its start with `authentication_failed`.
fn failing_start(project: &Path) -> (Arc<DaemonState>, SessionId) {
    fake_stream_cli();
    let session = structured_session(micold_core::sessions::session::SessionLocation::Default);
    let id = session.id;
    let state = service(project, vec![session]);
    stream_script(
        project,
        &format!("replay {}\n", fixture("auth-failure.jsonl").display()),
    );
    (state, id)
}

/// Every control message `client` gets up to the answer of a ping sent now.
async fn messages_before_pong(client: &mut Client) -> Vec<DaemonMsg> {
    client
        .send(Frame::Control(ClientMsg::Ping { nonce: 7 }))
        .await
        .unwrap();
    let mut got = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match client.next().await.expect("stream open").expect("a frame") {
                Frame::Control(DaemonMsg::Pong { nonce: 7 }) => return,
                Frame::Control(message) => got.push(message),
                Frame::Grid(_) | Frame::Routed(_) => {}
            }
        }
    })
    .await
    .expect("the ping is answered");
    got
}

fn claude_states(messages: &[DaemonMsg]) -> Vec<&DaemonMsg> {
    messages
        .iter()
        .filter(|m| matches!(m, DaemonMsg::ClaudeState { .. }))
        .collect()
}

// FR-005: the start the CLI answers with `authentication_failed` asks for a check.
#[tokio::test(flavor = "multi_thread")]
async fn claude_state_an_authentication_failed_start_rings_the_check_line() {
    let project = tempfile::tempdir().unwrap();
    let (state, id) = failing_start(project.path());
    state.start_session(id, LaunchMode::Fresh).expect("starts");
    tokio::time::timeout(
        Duration::from_secs(10),
        state.claude_state().trigger().notified(),
    )
    .await
    .expect("the failed start asked for a check");
    state.stop_session(id);
}

// FR-005: no session start waits on a check: the session's events flow, and the start returned,
// while a check is still running.
#[tokio::test(flavor = "multi_thread")]
async fn claude_state_a_ring_does_not_wait_for_a_check_in_flight() {
    let project = tempfile::tempdir().unwrap();
    let probe_dir = tempfile::tempdir().unwrap();
    let (state, id) = failing_start(project.path());
    let (probe, gate) = gated_probe(probe_dir.path());
    let check = tokio::spawn({
        let state = Arc::clone(&state);
        async move { state.check_claude_state_with(probe).await }
    });
    let started = probe_dir.path().join("started");
    tokio::time::timeout(Duration::from_secs(10), async {
        while !started.exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the check is in flight");

    state.start_session(id, LaunchMode::Fresh).expect("starts");
    let mut view = viewer(&state, project.path(), id).await;
    let got = events_until(&mut view, id, |got| {
        got.iter().any(|r| asks_for_check(&r.event.event))
    })
    .await;
    assert!(!got.is_empty());
    assert!(!check.is_finished(), "the start ran while the check ran");
    assert!(state.claude_state().current().is_none());

    tokio::task::spawn_blocking(move || std::fs::write(gate, "go\n").unwrap())
        .await
        .unwrap();
    let report = check.await.unwrap();
    assert_eq!(state.claude_state().current(), Some(report));
    state.stop_session(id);
}

// FR-005: a client connecting before any check ended gets no Claude state; one connecting after a
// check gets it, once.
#[tokio::test(flavor = "multi_thread")]
async fn claude_state_connect_sends_the_state_only_once_a_check_has_ended() {
    let project = tempfile::tempdir().unwrap();
    let probe_dir = tempfile::tempdir().unwrap();
    let state = service(project.path(), Vec::new());

    let mut before = connect(&state).await;
    let got = messages_before_pong(&mut before).await;
    assert!(
        claude_states(&got).is_empty(),
        "an unchecked daemon sends nothing: {got:?}"
    );

    let path = probe_dir.path().join("claude");
    write_sh(&path, &format!("printf '%s' '{SIGNED_IN}'\n"));
    state.check_claude_state_with(probe_of(path)).await;

    let mut after = connect(&state).await;
    let got = messages_before_pong(&mut after).await;
    match claude_states(&got).as_slice() {
        [DaemonMsg::ClaudeState { report }] => {
            assert_eq!(Some(report.clone()), state.claude_state().current());
        }
        other => panic!("one ClaudeState expected: {other:?}"),
    }
}
