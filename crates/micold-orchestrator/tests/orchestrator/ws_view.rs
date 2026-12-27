//! #2061 M5g1 (T148, contracts/structured-ws.md *report_view*): a socket that reports a session in
//! view reads it on its daemon, so its `attention` clears; an empty report, a half report and a
//! daemon that is not listed answer in words, and the report ends with the socket. That no new
//! needs-you counts while in view is the daemon's own rule (feature 039, `Views::is_in_view`); the
//! relay's part is unit-tested in `attention.rs`.
// unix-only: the structured session needs the stand-in CLI of support/structured.rs.
#![cfg(unix)]

use serde_json::{json, Value};

use crate::history::catalog;
use crate::structured::{fake_stream_cli, structured_session};
use crate::ws_session_control::{change_where, project_and_root};
use crate::ws_support::{Api, Ws};
use micold_core::sessions::session::SessionLocation;

fn attention_of(change: &Value) -> bool {
    change["entity"]["value"]["attention"] == true
}

/// A daemon listing one unread structured session; returns it with a subscribed socket.
async fn unread_session(
    dir: &std::path::Path,
    api: &Api,
) -> (String, Ws, crate::linked_daemon::Daemon) {
    fake_stream_cli();
    let mut session = structured_session(SessionLocation::Default);
    session.unread = true;
    let id = session.id.to_string();
    let daemon = api.daemon("d1", catalog(dir, vec![session])).await;
    let mut ws = api.client().await;
    project_and_root(&mut ws).await;
    (id, ws, daemon)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_reported_in_view_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let (id, mut ws, _daemon) = unread_session(dir.path(), &api).await;
    let listed = ws.ask(json!({"id":1,"type":"list_sessions"})).await;
    let row = listed["rows"]
        .as_array()
        .and_then(|rows| rows.iter().find(|s| s["id"] == id.as_str()))
        .cloned()
        .expect("the session is listed");
    assert_eq!(row["attention"], true, "{row}");

    let ok = ws
        .ask(json!({"id":2,"type":"report_view","daemon":"d1","session":id}))
        .await;
    assert_eq!(ok["type"], "ok", "{ok}");
    let read = change_where(&mut ws, |c| {
        c["kind"] == "upsert" && c["entity"]["value"]["id"] == id.as_str() && !attention_of(c)
    })
    .await;
    assert_ne!(read["entity"]["value"]["attention"], true, "{read}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_report_naming_part_of_a_session_or_an_unknown_one_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let (id, mut ws, _daemon) = unread_session(dir.path(), &api).await;

    let half = ws
        .ask(json!({"id":1,"type":"report_view","daemon":"d1"}))
        .await;
    assert_eq!(half["code"], "malformed", "{half}");
    let half = ws
        .ask(json!({"id":2,"type":"report_view","session":id}))
        .await;
    assert_eq!(half["code"], "malformed", "{half}");
    let unknown = ws
        .ask(json!({"id":3,"type":"report_view","daemon":"nope","session":id}))
        .await;
    assert_eq!(unknown["type"], "error", "{unknown}");
    let not_an_id = ws
        .ask(json!({"id":4,"type":"report_view","daemon":"d1","session":"not-a-session"}))
        .await;
    assert_eq!(not_an_id["code"], "not_found", "{not_an_id}");
    // Nothing in view is always answered `ok`, and clears an earlier report.
    let none = ws.ask(json!({"id":5,"type":"report_view"})).await;
    assert_eq!(none["type"], "ok", "{none}");
}
