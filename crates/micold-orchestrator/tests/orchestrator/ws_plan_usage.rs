//! #2061 M6c2 (T255, contracts/plan-usage-ws.md): a daemon's Claude plan usage read over `/api/ws`,
//! relayed by the orchestrator from the daemon's own `Welcome`: the windows still current, the
//! headline, the warning threshold; nothing while plan usage is off or no reading is held.
// unix-only: the session that reports the reading runs `cat`.
#![cfg(unix)]

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use micold_core::sessions::plan_usage::{LimitWindow, UsageReading};
use micold_core::sessions::session::SessionId;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::sessions::supervisor::PtySession;
use portable_pty::CommandBuilder;
use serde_json::json;
use uuid::Uuid;

use crate::history::catalog;
use crate::linked_daemon::Daemon;
use crate::ws_support::Api;

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

fn window(key: &str, used_tenths: u32, resets_at: Option<i64>) -> LimitWindow {
    LimitWindow {
        key: key.into(),
        used_tenths,
        resets_at,
    }
}

/// A live session on `state`, as the one that reports `windows`.
fn report(state: &DaemonState, windows: Vec<LimitWindow>) {
    let id = SessionId::from_uuid(Uuid::from_u128(0x2061_06c2));
    let mut cmd = CommandBuilder::new("cat");
    cmd.cwd(std::env::temp_dir());
    let session = PtySession::spawn(id, cmd, 1_000, Some((80, 24))).expect("a process starts");
    // Kept alive for the test's length.
    std::mem::forget(state.register_session(session));
    let reading = UsageReading {
        windows,
        obtained_at: now(),
    };
    assert!(state.note_plan_usage(id, reading), "the reading is kept");
}

#[tokio::test(flavor = "multi_thread")]
async fn no_reading_held_answers_without_usage() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;

    let reply = ws
        .ask(json!({"id":1,"type":"get_plan_usage","daemon":"d1"}))
        .await;
    assert_eq!(reply["type"], "plan_usage", "{reply}");
    assert!(reply.get("usage").is_none(), "{reply}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_held_reading_is_relayed_with_its_headline_and_threshold() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let at = now() + 3600;
    let _daemon = api
        .daemon_with("d1", catalog(dir.path(), vec![]), |state: &DaemonState| {
            report(
                state,
                vec![
                    window("five_hour", 420, Some(at)),
                    window("seven_day", 835, None),
                    window("seven_day_opus", 100, Some(at)),
                ],
            );
        })
        .await;
    let mut ws = api.client().await;

    let reply = ws
        .ask(json!({"id":1,"type":"get_plan_usage","daemon":"d1"}))
        .await;
    assert_eq!(reply["type"], "plan_usage", "{reply}");
    let usage = &reply["usage"];
    assert_eq!(usage["headline"], 1, "the highest window: {reply}");
    assert_eq!(usage["warn_percent"], 80, "{reply}");
    let windows = usage["windows"].as_array().expect("windows");
    let names: Vec<_> = windows
        .iter()
        .map(|w| w["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["5-hour", "Weekly", "Seven day opus"], "{reply}");
    assert_eq!(windows[0]["used_tenths"], 420, "{reply}");
    assert_eq!(windows[0]["resets_at"], at, "{reply}");
    assert!(windows[1].get("resets_at").is_none(), "{reply}");
}

/// An older daemon can have plan usage off in its settings file (#2999 edge case): the reading it
/// still holds is not shown.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_relayed_while_plan_usage_is_off() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let mut catalog = catalog(dir.path(), vec![]);
    catalog.set_daemon_id("d1".parse().unwrap());
    let state = Arc::new(DaemonState::new(catalog));
    report(&state, vec![window("five_hour", 420, Some(now() + 3600))]);
    let daemon = Daemon::link_reporting(
        &api.orchestrator,
        "d1",
        state,
        json!({"plan_usage_enabled": false}),
        |_| {},
    );
    daemon.listed_online(&api.orchestrator).await;
    let mut ws = api.client().await;

    let reply = ws
        .ask(json!({"id":1,"type":"get_plan_usage","daemon":"d1"}))
        .await;
    assert_eq!(reply["type"], "plan_usage", "{reply}");
    assert!(reply.get("usage").is_none(), "{reply}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_that_is_not_listed_is_refused() {
    let api = Api::start().await;
    let mut ws = api.client().await;

    let reply = ws
        .ask(json!({"id":1,"type":"get_plan_usage","daemon":"nope"}))
        .await;
    assert_eq!(reply["type"], "error", "{reply}");
    assert_eq!(reply["code"], "not_found", "{reply}");
}
