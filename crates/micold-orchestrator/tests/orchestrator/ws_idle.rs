//! BUG-2213 (FR-003a, SC-006, SC-009): with a client subscribed and nothing changing, the feed
//! costs a daemon one attach (its watch), not one per poll; a change on the daemon still reaches
//! the subscriber within 2 s through the watch alone; a dropped link is watched again.
// unix-only: the fixtures run `git` on temporary repositories.
#![cfg(unix)]

use std::time::Duration;

use serde_json::{json, Value};

use crate::history::catalog;
use crate::mcp::init_repo;
use crate::structured::fake_stream_cli;
use crate::ws_session_control::{change_where, project_and_root};
use crate::ws_support::{authed, fast, Api, Ws};
use micold_core::access::auth::Role;
use micold_orchestrator::platform::ws::ApiOptions;

/// SC-006: how long a change may take to reach a subscriber.
const REACHES: Duration = Duration::from_secs(2);

/// An API whose feed would poll once an hour: whatever reaches a subscriber arrived by a push.
async fn api_without_polling() -> Api {
    Api::start_with(ApiOptions {
        poll: Duration::from_secs(3600),
        ..authed(Role::Owner)
    })
    .await
}

async fn reaches(ws: &mut Ws, what: &str, want: impl Fn(&Value) -> bool) -> Value {
    tokio::time::timeout(REACHES, change_where(ws, want))
        .await
        .unwrap_or_else(|_| panic!("{what} did not reach the subscriber within 2 s"))
}

fn upsert_of(session: &str) -> impl Fn(&Value) -> bool + '_ {
    move |c| c["kind"] == "upsert" && c["entity"]["value"]["id"] == session
}

#[tokio::test(flavor = "multi_thread")]
async fn an_idle_subscribed_feed_attaches_to_the_daemon_once() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    // The feed lists every 50 ms: forty passes in two seconds, one attach each before the fix.
    let api = Api::start_with(fast()).await;
    let daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let before = daemon.state.attach_count();
    let mut ws = api.client().await;
    ws.ask(json!({"id":1,"type":"subscribe"})).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let attached = daemon.state.attach_count() - before;
    assert_eq!(attached, 1, "one watch, no attach per poll");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_on_the_daemon_reaches_the_subscriber_through_the_watch_alone() {
    fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let api = api_without_polling().await;
    let daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let mut watcher = api.client().await;
    watcher.ask(json!({"id":1,"type":"subscribe"})).await;

    // A session appears, is renamed and ends: each is a change the daemon pushes.
    let created = ws
        .ask(
            json!({"id":2,"type":"create_session","daemon":"d1","project":project,
            "location":root,"kind":"terminal"}),
        )
        .await;
    assert_eq!(created["type"], "session_created", "{created}");
    let session = created["session"].as_str().unwrap().to_owned();
    reaches(&mut watcher, "a new session", upsert_of(&session)).await;

    let wt = ws
        .ask(
            json!({"id":3,"type":"create_worktree","daemon":"d1","project":project,
            "branch":"alpha","from":"new"}),
        )
        .await;
    let location = wt["location"].as_str().expect("a location").to_owned();
    reaches(&mut watcher, "a new location", |c| {
        c["kind"] == "upsert" && c["entity"]["value"]["id"] == location.as_str()
    })
    .await;
    let beside = ws
        .ask(
            json!({"id":4,"type":"create_session","daemon":"d1","project":project,
            "location":location,"kind":"terminal"}),
        )
        .await;
    let named = beside["session"].as_str().expect("a session").to_owned();
    reaches(&mut watcher, "a session in a worktree", upsert_of(&named)).await;
    let renamed = ws
        .ask(json!({"id":5,"type":"rename_session","daemon":"d1","session":named,"name":"fix login"}))
        .await;
    assert_eq!(renamed["type"], "ok", "{renamed}");
    reaches(&mut watcher, "a renamed session", |c| {
        upsert_of(&named)(c) && c["entity"]["value"]["display_name"] == "fix login"
    })
    .await;

    let end = ws
        .ask(json!({"id":6,"type":"end_session","daemon":"d1","session":session}))
        .await;
    assert_eq!(end["type"], "ok", "{end}");
    reaches(&mut watcher, "an ended session", |c| {
        c["kind"] == "remove" && c["entity"]["id"] == session.as_str()
    })
    .await;

    // A project added on the daemon, as its `ProjectAdd` handler does: add, then push.
    let second = tempfile::Builder::new()
        .prefix("second-project-")
        .tempdir()
        .unwrap();
    init_repo(second.path());
    let name = second
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    daemon.state.add_project(second.path()).unwrap();
    daemon.state.broadcast_catalog();
    reaches(&mut watcher, "a new project", |c| {
        c["kind"] == "upsert" && c["entity"]["value"]["name"] == name.as_str()
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dropped_link_is_watched_again_without_a_tight_loop() {
    fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let api = api_without_polling().await;
    let daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let before = daemon.state.attach_count();

    daemon.drop_link();
    let relinked = crate::linked_daemon::Daemon::link_state(
        &api.orchestrator,
        "d1",
        std::sync::Arc::clone(&daemon.state),
    );
    relinked.listed_online(&api.orchestrator).await;
    // The watch reopens on the new link; a session made now still reaches the subscriber.
    let created = loop {
        let reply = ws
            .ask(
                json!({"id":2,"type":"create_session","daemon":"d1","project":project,
                "location":root,"kind":"terminal"}),
            )
            .await;
        if reply["type"] == "session_created" {
            break reply;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    let session = created["session"].as_str().unwrap().to_owned();
    tokio::time::timeout(
        Duration::from_secs(10),
        change_where(&mut ws, upsert_of(&session)),
    )
    .await
    .expect("the reopened watch carries the change");
    let attached = daemon.state.attach_count() - before;
    assert!(
        (1..=8).contains(&attached),
        "the watch reopened a few times, not once per poll: {attached}"
    );
}
