//! #2061 T012 (FR-001, FR-002, FR-008): over `/api/ws` a signed-in client lists a daemon's
//! providers, creates a session (a provider's or a terminal) and ends it; every subscribed socket
//! sees the feed's `upsert` and `remove`; ending twice is `ok`; a daemon refusal arrives as
//! `refused` with its `reason`, and a daemon the viewer may not drive is refused before it is asked.
// unix-only: the stand-in CLI of support/structured.rs is a POSIX shell script on PATH.
#![cfg(unix)]

use serde_json::{json, Value};

use crate::history::catalog;
use crate::structured::fake_stream_cli;
use crate::ws_support::{Api, Ws};

/// The ids of the one project the daemon lists and of its root location.
pub async fn project_and_root(ws: &mut Ws) -> (String, String) {
    let reply = ws.ask(json!({"id":90,"type":"subscribe"})).await;
    let project = reply["snapshot"]["projects"][0]["id"]
        .as_str()
        .expect("a project")
        .to_owned();
    (project.clone(), format!("{project}#"))
}

/// Reads `changes` until one satisfies `want`.
pub async fn change_where(ws: &mut Ws, want: impl Fn(&Value) -> bool) -> Value {
    loop {
        if let Some(found) = ws.changes().await.into_iter().find(|c| want(c)) {
            return found;
        }
    }
}

fn upsert_of(session: &str) -> impl Fn(&Value) -> bool + '_ {
    move |c| c["kind"] == "upsert" && c["entity"]["value"]["id"] == session
}

fn remove_of(session: &str) -> impl Fn(&Value) -> bool + '_ {
    move |c| c["kind"] == "remove" && c["entity"]["id"] == session
}

fn create(id: u64, project: &str, location: &str, kind: Value) -> Value {
    json!({"id":id,"type":"create_session","daemon":"d1","project":project,"location":location,"kind":kind})
}

#[tokio::test(flavor = "multi_thread")]
async fn providers_are_listed_and_sessions_created_and_ended() {
    fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let mut watcher = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    watcher.ask(json!({"id":1,"type":"subscribe"})).await;

    let providers = ws
        .ask(json!({"id":1,"type":"list_providers","daemon":"d1"}))
        .await;
    assert_eq!(providers["type"], "providers", "{providers}");
    let rows = providers["rows"].as_array().expect("rows");
    assert!(rows.contains(&json!("claude_code")), "{providers}");

    let created = ws
        .ask(create(
            2,
            &project,
            &root,
            json!({"provider":"claude_code"}),
        ))
        .await;
    assert_eq!(created["type"], "session_created", "{created}");
    let session = created["session"].as_str().unwrap().to_owned();
    let upsert = change_where(&mut watcher, upsert_of(&session)).await;
    // #2225 FR-001: a Claude create with `structured` omitted is structured.
    assert_eq!(upsert["entity"]["value"]["kind"], "structured", "{upsert}");

    let beside = ws
        .ask(create(
            3,
            &project,
            &root,
            json!({"provider":"claude_code"}),
        ))
        .await;
    assert_eq!(
        beside["type"], "session_created",
        "an occupied location takes another session beside it: {beside}"
    );
    let second = beside["session"].as_str().unwrap().to_owned();
    assert_ne!(second, session, "{beside}");
    change_where(&mut watcher, upsert_of(&second)).await;

    let end = json!({"id":4,"type":"end_session","daemon":"d1","session":session});
    assert_eq!(ws.ask(end.clone()).await["type"], "ok");
    change_where(&mut watcher, remove_of(&session)).await;
    assert_eq!(ws.ask(end).await["type"], "ok", "ending twice is ok");
    let end_second = json!({"id":40,"type":"end_session","daemon":"d1","session":second});
    assert_eq!(ws.ask(end_second).await["type"], "ok");
    change_where(&mut watcher, remove_of(&second)).await;

    let terminal = ws.ask(create(5, &project, &root, json!("terminal"))).await;
    assert_eq!(terminal["type"], "session_created", "{terminal}");
    let session = terminal["session"].as_str().unwrap().to_owned();
    change_where(&mut watcher, upsert_of(&session)).await;
    let end = json!({"id":6,"type":"end_session","daemon":"d1","session":session});
    assert_eq!(ws.ask(end).await["type"], "ok");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_location_or_provider_and_a_foreign_daemon_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;

    let nowhere = ws
        .ask(create(1, &project, "elsewhere#", json!("terminal")))
        .await;
    assert_eq!(nowhere["code"], "not_found", "{nowhere}");
    let unknown = ws
        .ask(create(2, &project, &root, json!({"provider":"nope"})))
        .await;
    assert_eq!(unknown["reason"], "unknown_provider", "{unknown}");
    let foreign = ws.ask(json!({"id":3,"type":"create_session","daemon":"d9","project":project,"location":root,"kind":"terminal"})).await;
    assert_eq!(foreign["reason"], "not_permitted", "{foreign}");
    let unknown_session = ws
        .ask(json!({"id":4,"type":"end_session","daemon":"d1","session":"00000000-0000-0000-0000-000000000000"}))
        .await;
    assert_eq!(unknown_session["type"], "ok", "{unknown_session}");
}

/// #2061 T031 (FR-013, research R7): `rename_session` sets the session's location display name
/// through `WorktreeRename`; the feed's `upsert` carries it as `display_name`, and `null` clears
/// it. A session at the project root has no location of its own to name and is refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_is_renamed_and_its_name_cleared() {
    let dir = tempfile::tempdir().unwrap();
    let mut in_worktree = crate::history::ai_session();
    in_worktree.location = micold_core::sessions::session::SessionLocation::Worktree("wt1".into());
    let at_root = crate::history::ai_session();
    let (named, root) = (in_worktree.id.to_string(), at_root.id.to_string());
    let api = Api::start().await;
    let _daemon = api
        .daemon("d1", catalog(dir.path(), vec![in_worktree, at_root]))
        .await;
    let mut ws = api.client().await;
    ws.ask(json!({"id":1,"type":"subscribe"})).await;

    let rename = |id: u64, session: &str, name: Value| json!({"id":id,"type":"rename_session","daemon":"d1","session":session,"name":name});
    let renamed = ws.ask(rename(2, &named, json!("fix login"))).await;
    assert_eq!(renamed["type"], "ok", "{renamed}");
    let upsert = change_where(&mut ws, |c| {
        upsert_of(&named)(c) && c["entity"]["value"]["display_name"] == "fix login"
    })
    .await;
    assert_eq!(upsert["entity"]["value"]["id"], named.as_str());

    let cleared = ws.ask(rename(3, &named, Value::Null)).await;
    assert_eq!(cleared["type"], "ok", "{cleared}");
    change_where(&mut ws, |c| {
        upsert_of(&named)(c) && c["entity"]["value"].get("display_name").is_none()
    })
    .await;

    let refused = ws.ask(rename(4, &root, json!("x"))).await;
    assert_eq!(refused["reason"], "not_renamable", "{refused}");
    let unknown = ws
        .ask(rename(
            5,
            "00000000-0000-0000-0000-000000000000",
            json!("x"),
        ))
        .await;
    assert_eq!(unknown["code"], "not_found", "{unknown}");
}

/// #2383 FR-011: `dismiss_lost_to_oom` clears the daemon's "lost to OOM" marker of a session and
/// answers `ok`; an unknown session is `not_found`.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_to_oom_marker_is_dismissed_through_the_daemon() {
    let dir = tempfile::tempdir().unwrap();
    let mut flagged = crate::history::ai_session();
    flagged.lost_to_oom = true;
    let id = flagged.id;
    let api = Api::start().await;
    let (_daemon, state) = api
        .daemon_and_state("d1", catalog(dir.path(), vec![flagged]))
        .await;
    let lost = || {
        state
            .sessions_for_resume()
            .into_iter()
            .any(|s| s.id == id && s.lost_to_oom)
    };
    assert!(lost());
    let mut ws = api.client().await;
    ws.ask(json!({"id":1,"type":"subscribe"})).await;

    let reply = ws
        .ask(json!({"id":2,"type":"dismiss_lost_to_oom","daemon":"d1","session":id.to_string()}))
        .await;
    assert_eq!(reply["type"], "ok", "{reply}");
    // The directory waits for the daemon to read the request, but a swallowed timeout under load
    // must not flake the test: poll briefly.
    for _ in 0..100 {
        if !lost() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(!lost(), "the daemon cleared the marker");

    let unknown = ws
        .ask(json!({"id":3,"type":"dismiss_lost_to_oom","daemon":"d1","session":"00000000-0000-0000-0000-000000000000"}))
        .await;
    assert_eq!(unknown["code"], "not_found", "{unknown}");
}
