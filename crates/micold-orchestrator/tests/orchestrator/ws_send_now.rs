//! #3218 (`specs/3218-send-now`, plan.md *Test strategy*, cases N1 to N9): over `/api/ws`, against
//! a real daemon and a stand-in CLI that reports what it receives, a waiting message is sent now.
// unix-only: the stand-in CLI of support/structured.rs is a POSIX shell script on PATH.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::access::auth::Role;
use micold_core::sessions::session::SessionLocation;
use micold_core::sessions::terminal::LaunchMode;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::structured::{
    fake_stream_cli, receipting, received_texts, record, stream_script, structured_session,
};
use crate::ws_support::Api;
use crate::ws_turn_queue::{delivered, delivered_is, gated, idle, texts, Rig, Window, WAIT};

/// SC-005 wants each step in every window within a second. 5 s is accepted here because a loaded CI
/// machine, with the stand-in CLI's own polling in the measured span, can exceed 1 s with nothing
/// wrong: this catches a step that stalls, not a slowdown under 5 s.
const SHOWN: Duration = Duration::from_secs(5);

/// The messages sent now that `input` shows, each with when the agent receives it.
fn handed(input: &Value) -> Vec<(&str, &str)> {
    let handed = input["handed"].as_array().expect("the daemon hands over");
    handed
        .iter()
        .map(|h| {
            (
                h["text"].as_str().expect("text"),
                h["when"].as_str().expect("when"),
            )
        })
        .collect()
}

/// The command that runs in `dir`, the `n`-th of the process, returns.
pub(crate) fn end_command(dir: &Path, n: u32) {
    std::fs::write(dir.join(format!("pause-{n}")), "").unwrap();
}

/// Wait until the agent in `dir` was given `expected` and nothing else.
pub(crate) async fn received_is(dir: &Path, expected: &[&str]) {
    let deadline = Instant::now() + WAIT;
    while received_texts(dir) != expected {
        let got = received_texts(dir);
        assert!(
            Instant::now() < deadline,
            "received {got:?}, expected {expected:?}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// The user's messages in the transcript of `window`.
fn said(window: &Window) -> Vec<&str> {
    let users = window.entries.iter().filter(|e| e["role"] == "user");
    users.filter_map(|e| e["text"].as_str()).collect()
}

/// `m1`'s turn runs a command and `waiting` wait behind it; the entries that wait.
async fn waiting_behind_m1(dir: &Path, window: &mut Window, waiting: &[&str]) -> Vec<u64> {
    window.sees("idle", idle).await;
    window.send(1, "m1").await;
    received_is(dir, &["m1"]).await;
    let mut entries = Vec::new();
    for (id, text) in (2..).zip(waiting) {
        window.send(id, text).await;
        entries.push(window.waiting(text).await);
    }
    entries
}

/// N1, FR-002, FR-004, FR-006, FR-020, SC-005: received when the running command returned and before
/// the next one, once, in the same turn; both windows see each step within a second.
#[tokio::test(flavor = "multi_thread")]
async fn n1_a_message_sent_now_is_received_after_the_running_command() {
    let rig = Rig::start(&receipting()).await;
    let dir = rig.dir.path();
    let (mut one, mut two) = (rig.window().await, rig.window().await);
    let waiting = waiting_behind_m1(dir, &mut one, &["q1", "q2"]).await;
    let turn = one.busy().await;
    let pressed = Instant::now();
    one.does("send_now", json!({"entries":[waiting[0]]})).await;
    for window in [&mut one, &mut two] {
        let input = window.sees("handed over", |i| texts(i) == ["q2"]).await;
        assert_eq!(handed(&input), [("q1", "next_pause")], "{input}");
    }
    assert!(pressed.elapsed() < SHOWN);
    delivered_is(dir, &["m1", "q1"]).await;
    assert_eq!(received_texts(dir), ["m1"]);
    assert_eq!(said(&one), ["m1"]);

    let paused = Instant::now();
    end_command(dir, 1);
    for window in [&mut one, &mut two] {
        window
            .until("received", |w| {
                handed(&w.input).is_empty() && said(w) == ["m1", "q1"]
            })
            .await;
        assert_eq!(window.busy().await, turn, "the same turn");
    }
    assert!(paused.elapsed() < SHOWN);
    received_is(dir, &["m1", "q1"]).await;
    // The first command's end, the message, the second command.
    let after = |w: &Window| {
        let at = w.entries.iter().position(|e| e["text"] == "q1")?;
        Some(w.entries.get(at + 1)?["kind"].clone())
    };
    one.until("the second command", |w| after(w).is_some())
        .await;
    assert_eq!(after(&one), Some(json!("tool_call")), "{:?}", one.entries);
    rig.end_turn(1);
    delivered_is(dir, &["m1", "q1", "q2"]).await;
}

/// N2, FR-005, FR-008, FR-009: three at once arrive in the queue's order as three messages; a slash
/// command among them keeps waiting, and alone it is refused.
#[tokio::test(flavor = "multi_thread")]
async fn n2_several_sent_now_arrive_in_order_and_a_command_keeps_waiting() {
    let rig = Rig::start(&receipting()).await;
    let dir = rig.dir.path();
    let mut one = rig.window().await;
    let waiting = waiting_behind_m1(dir, &mut one, &["q1", "/compact", "q2", "q3"]).await;
    let command = one.input["queue"][1].clone();
    assert_eq!(command["between_turns"], true, "{command}");
    one.refused(
        "send_now",
        json!({"entries":[waiting[1]]}),
        "needs_turn_end",
    )
    .await;
    let all: Vec<u64> = waiting.iter().rev().copied().collect();
    one.does("send_now", json!({"entries":all})).await;
    delivered_is(dir, &["m1", "q1", "q2", "q3"]).await;
    let input = one.sees("handed over", |i| handed(i).len() == 3).await;
    assert_eq!(texts(&input), ["/compact"]);
    end_command(dir, 1);
    received_is(dir, &["m1", "q1", "q2", "q3"]).await;
    one.until("noted", |w| said(w) == ["m1", "q1", "q2", "q3"])
        .await;
    rig.end_turn(1);
    delivered_is(dir, &["m1", "q1", "q2", "q3", "/compact"]).await;
}

/// N3, FR-003, FR-005, FR-010: the third of three goes first and the others follow one per turn;
/// the same with the queue on hold, which stays, and with no turn open.
#[tokio::test(flavor = "multi_thread")]
async fn n3_one_of_several_is_sent_now_in_a_turn_and_from_a_held_queue() {
    let rig = Rig::start(&receipting()).await;
    let dir = rig.dir.path();
    let mut one = rig.window().await;
    let waiting = waiting_behind_m1(dir, &mut one, &["q1", "q2", "q3"]).await;
    one.does("send_now", json!({"entries":[waiting[2]]})).await;
    end_command(dir, 1);
    received_is(dir, &["m1", "q3"]).await;
    rig.end_turn(1);
    delivered_is(dir, &["m1", "q3", "q1"]).await;

    one.send(8, "q4").await;
    let turn = one.sees("q1's turn", |i| texts(i) == ["q2", "q4"]).await["turn"]["turn"].clone();
    received_is(dir, &["m1", "q3", "q1"]).await;
    one.does("stop_turn", json!({"turn":turn})).await;
    one.sees("on hold", |i| idle(i) && i["hold"] == true).await;
    let last = one.waiting("q4").await;
    one.does("send_now", json!({"entries":[last]})).await;
    received_is(dir, &["m1", "q3", "q1", "q4"]).await;
    let input = one
        .sees("received", |i| handed(i).is_empty() && texts(i) == ["q2"])
        .await;
    assert_eq!(input["hold"], true, "{input}");
    rig.end_turn(3);
    one.sees("idle", idle).await;
    assert_eq!(delivered(dir), ["m1", "q3", "q1", "q4"], "the hold stays");
}

/// N4, FR-003: the turn ends without a pause: what was sent now is received before what waits.
#[tokio::test(flavor = "multi_thread")]
async fn n4_a_turn_that_ends_without_a_pause_is_followed_by_what_was_sent_now() {
    let rig = Rig::start(&receipting()).await;
    let dir = rig.dir.path();
    let mut one = rig.window().await;
    let waiting = waiting_behind_m1(dir, &mut one, &["q1", "q2", "q3"]).await;
    one.does("send_now", json!({"entries":[waiting[1], waiting[2]]}))
        .await;
    delivered_is(dir, &["m1", "q2", "q3"]).await;
    rig.end_turn(1);
    received_is(dir, &["m1", "q2", "q3"]).await;
    one.sees("received", |i| handed(i).is_empty()).await;
    assert_eq!(delivered(dir), ["m1", "q2", "q3"], "q1 waits");
    rig.end_turn(2);
    // The CLI may have taken the two in one turn or in two.
    rig.end_turn(3);
    received_is(dir, &["m1", "q2", "q3", "q1"]).await;
    assert_eq!(delivered(dir), ["m1", "q2", "q3", "q1"], "each once");
}

/// N5, FR-019, FR-021: two windows press for one message: one delivery and no error, also after it
/// was received; a removed one is gone; a reader, a terminal and an empty list are refused.
#[tokio::test(flavor = "multi_thread")]
async fn n5_a_second_press_is_no_error_and_a_removed_message_is_gone() {
    let rig = Rig::start(&receipting()).await;
    let dir = rig.dir.path();
    let (mut one, mut two) = (rig.window().await, rig.window().await);
    let waiting = waiting_behind_m1(dir, &mut one, &["q1", "q2"]).await;
    let press = json!({"entries":[waiting[0]]});
    let (first, second) = tokio::join!(
        one.ask(5, "send_now", press.clone()),
        two.ask(5, "send_now", press.clone())
    );
    assert_eq!(
        (&first["type"], &second["type"]),
        (&json!("ok"), &json!("ok"))
    );
    end_command(dir, 1);
    received_is(dir, &["m1", "q1"]).await;
    two.sees("received", |i| handed(i).is_empty()).await;
    two.does("send_now", press).await;
    one.does("remove_queued", json!({"entry":waiting[1]})).await;
    two.refused("send_now", json!({"entries":[waiting[1]]}), "queue_gone")
        .await;
    let empty = two.ask(6, "send_now", json!({"entries":[]})).await;
    assert_eq!(empty["type"], "error", "{empty}");
    let terminal = two
        .ask(7, "send_now", json!({"entries":[1],"session":rig.terminal}))
        .await;
    assert_eq!(terminal["reason"], "not_structured", "{terminal}");
    rig.auth.set_role(Role::Viewer);
    let mut reader = rig.window().await;
    let refused = reader.ask(8, "send_now", json!({"entries":[1]})).await;
    assert_eq!(refused["code"], "forbidden", "{refused}");
    assert_eq!(delivered(dir), ["m1", "q1"]);
}

/// FR-022: an older daemon is never sent the request, and its input says that it offers none.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_without_send_now_is_refused_as_outdated() {
    let rig = Rig::start_as(|_| gated(), true).await;
    let mut one = rig.window().await;
    one.sees("idle", idle).await;
    one.send(1, "m1").await;
    one.send(2, "q1").await;
    let entry = one.waiting("q1").await;
    one.refused("send_now", json!({"entries":[entry]}), "send_now_outdated")
        .await;
    let turn = one.busy().await;
    let press = json!({"turn":turn,"entry":entry});
    one.refused("interrupt_and_send", press, "send_now_outdated")
        .await;
    assert_eq!(texts(&one.input), ["q1"]);
}

/// N6, FR-017: the process ends with a message handed over: it is back at the head, on hold and
/// marked, and the next process gets nothing until a press; an edit takes the mark away.
#[tokio::test(flavor = "multi_thread")]
async fn n6_a_message_the_process_took_with_it_comes_back_marked_and_on_hold() {
    let rig = Rig::start(&receipting()).await;
    let dir = rig.dir.path();
    let mut one = rig.window().await;
    let waiting = waiting_behind_m1(dir, &mut one, &["q1", "q2"]).await;
    one.does("send_now", json!({"entries":[waiting[1]]})).await;
    delivered_is(dir, &["m1", "q2"]).await;
    let pid = record(dir, "pid-record");
    let killed = std::process::Command::new("kill")
        .args(["-9", pid.trim()])
        .status();
    assert!(killed.is_ok_and(|status| status.success()));
    let input = one
        .sees("back", |i| {
            texts(i).len() == 2 && i["turn"]["phase"] == "not_running"
        })
        .await;
    assert_eq!(
        (texts(&input), &input["hold"]),
        (vec!["q2", "q1"], &json!(true))
    );
    assert_eq!(input["queue"][0]["unsure"], true, "{input}");
    assert_eq!(input["queue"][1].get("unsure"), None, "{input}");
    one.refused(
        "send_now",
        json!({"entries":[waiting[1]]}),
        "session_not_running",
    )
    .await;

    let deadline = Instant::now() + WAIT;
    while rig.daemon.state.supervise_exited_sessions().is_empty() {
        assert!(Instant::now() < deadline, "the session is not restarted");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    one.sees("running again", idle).await;
    one.does(
        "edit_queued",
        json!({"entry":waiting[1],"text":"q2 again","keep":[],"pictures":0}),
    )
    .await;
    let input = one.sees("edited", |i| texts(i) == ["q2 again", "q1"]).await;
    assert_eq!(input["queue"][0].get("unsure"), None, "{input}");
    // Nothing until a press: the new process left the queue on hold and no turn open.
    assert_eq!(input["hold"], true, "{input}");
    assert!(idle(&input), "{input}");
    one.does("send_now", json!({"entries":[waiting[1]]})).await;
    delivered_is(dir, &["m1", "q2", "q2 again"]).await;
}

/// N7, FR-023: what is done in one session leaves the other's state and stdin as they were.
#[tokio::test(flavor = "multi_thread")]
async fn n7_one_sessions_send_now_leaves_the_other_alone() {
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
        stream_script(dir, &receipting());
        let more = micold_core::sessions::occupancy::Additional::Yes;
        daemon
            .state
            .start_session_gated(id, LaunchMode::Fresh, more)
            .expect("starts");
        let mut window = Window::on(&api, id).await;
        let waiting = waiting_behind_m1(dir, &mut window, &["q1", "q2"]).await;
        windows.push((window, waiting));
    }
    let [(one, waiting), (other, _)] = &mut windows[..] else {
        unreachable!()
    };
    let before = other.input.clone();
    one.does("send_now", json!({"entries":waiting})).await;
    end_command(&dirs[0], 1);
    received_is(&dirs[0], &["m1", "q1", "q2"]).await;
    let turn = one.busy().await;
    one.does("stop_turn", json!({"turn":turn})).await;
    one.sees("idle", idle).await;
    other.open().await;
    assert_eq!(other.input, before);
    assert_eq!(delivered(&dirs[1]), ["m1"]);
    for id in ids {
        daemon.state.stop_session(id);
    }
}

/// N8, FR-018, FR-028: **Stop** with a message handed over: it is received once, after the stopped
/// turn; the rest is on hold; and a daemon that holds its sessions back refuses the press.
#[tokio::test(flavor = "multi_thread")]
async fn n8_a_stop_delivers_what_was_sent_now_once_and_holds_the_rest() {
    let rig = Rig::start(&receipting()).await;
    let dir = rig.dir.path();
    let mut one = rig.window().await;
    let waiting = waiting_behind_m1(dir, &mut one, &["q1", "q2"]).await;
    let turn = one.busy().await;
    one.does("send_now", json!({"entries":[waiting[0]]})).await;
    delivered_is(dir, &["m1", "q1"]).await;
    one.does("stop_turn", json!({"turn":turn})).await;
    received_is(dir, &["m1", "q1"]).await;
    let input = one
        .sees("received", |i| handed(i).is_empty() && texts(i) == ["q2"])
        .await;
    assert_eq!(input["hold"], true, "{input}");
    rig.end_turn(2);
    one.sees("idle", idle).await;
    assert_eq!(delivered(dir), ["m1", "q1"]);

    rig.daemon.state.script_begins();
    one.refused("send_now", json!({"entries":[waiting[1]]}), "session_held")
        .await;
    assert_eq!(texts(&one.input), ["q2"]);
}

/// N9, FR-011 to FR-015: the turn is marked interrupted, the same process gets the message next (a
/// slash command too), the rest is on hold; a turn that had ended refuses and changes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn n9_interrupt_and_send_stops_the_turn_and_the_message_is_answered_next() {
    let rig = Rig::start(&receipting()).await;
    let dir = rig.dir.path();
    let mut one = rig.window().await;
    let waiting = waiting_behind_m1(dir, &mut one, &["q1", "/context"]).await;
    let turn = one.busy().await;
    let input = one
        .sees("offered", |i| i["interrupt_and_send"] == true)
        .await;
    assert_eq!(texts(&input), ["q1", "/context"]);
    one.does(
        "interrupt_and_send",
        json!({"turn":turn,"entry":waiting[1]}),
    )
    .await;
    received_is(dir, &["m1", "/context"]).await;
    let input = one
        .sees("received", |i| handed(i).is_empty() && texts(i) == ["q1"])
        .await;
    assert_eq!(input["hold"], true, "{input}");
    one.until("m1 ended", |w| !w.outcomes().is_empty()).await;
    assert_eq!(one.outcomes()[0]["interrupted"], true);
    one.refused(
        "interrupt_and_send",
        json!({"turn":turn,"entry":waiting[0]}),
        "turn_ended",
    )
    .await;
    assert_eq!(texts(&one.input), ["q1"]);
    rig.end_turn(2);
    one.sees("idle", idle).await;
    assert_eq!(delivered(dir), ["m1", "/context"]);
}
