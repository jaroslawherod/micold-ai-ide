//! #3160: over `/api/ws` the user reads and edits a coordinator's state area on the daemon that
//! holds it, and sets a project's implementation rules, which the coordinator is briefed with.
// unix-only: the fixtures run `git` and a fake CLI.
#![cfg(unix)]

use serde_json::{json, Value};

use crate::history::catalog;
use crate::support::offline_after_drop;
use crate::ws_coordinator_runtime::{area_of, create, start};
use crate::ws_coordinators::register;
use crate::ws_support::{fast, Api, Ws};

const A: &str = "remote:github.com/acme/a";

fn refused(reply: &Value, reason: &str) {
    assert_eq!(reply["type"], "error", "{reply}");
    assert_eq!(reply["reason"], reason, "{reply}");
}

async fn read(ws: &mut Ws, coordinator: &str, path: &str) -> Value {
    ws.ask(json!({"id":30,"type":"read_state_file","coordinator":coordinator,"path":path}))
        .await
}

async fn write(ws: &mut Ws, coordinator: &str, path: &str, content: &str, base: &Value) -> Value {
    ws.ask(
        json!({"id":31,"type":"write_state_file","coordinator":coordinator,"path":path,
        "content":content,"base":base}),
    )
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_state_area_is_listed_read_and_written_where_its_coordinator_runs() {
    crate::structured::fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("daemon-data");
    std::fs::create_dir_all(&data).unwrap();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let at = data.clone();
    let daemon = api
        .daemon_with("d1", catalog(dir.path(), vec![]), move |s| {
            s.set_pasted_data_dir(at)
        })
        .await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "release", &[]).await;
    let list = json!({"id":2,"type":"list_state_files","coordinator":c1});

    // Never started: no area yet.
    refused(&ws.ask(list.clone()).await, "area_missing");
    start(&mut ws, 3, &c1, "d1").await;

    let listed = ws.ask(list.clone()).await;
    assert_eq!(listed["type"], "state_files", "{listed}");
    assert!(listed.to_string().contains("memory.md"), "{listed}");
    let got = read(&mut ws, &c1, "memory.md").await;
    assert_eq!(
        (&got["type"], &got["editable"]),
        (&json!("state_file"), &json!(true))
    );

    let written = write(
        &mut ws,
        &c1,
        "memory.md",
        "Remember this.\n",
        &got["version"],
    )
    .await;
    assert_eq!(written["type"], "state_file_written", "{written}");
    let text = std::fs::read_to_string(area_of(&data, &c1).worktree().join("memory.md"));
    assert!(
        text.is_ok_and(|t| t.contains("Remember this.")),
        "{written}"
    );
    // The version it was made from is gone.
    let stale = write(&mut ws, &c1, "memory.md", "Mine.\n", &got["version"]).await;
    assert!(stale.to_string().contains("Remember this."), "{stale}");
    // A new note, then one that must not exist yet.
    let none = Value::Null;
    let note = write(&mut ws, &c1, "notes/release.md", "Steps.\n", &none).await;
    assert_eq!(note["type"], "state_file_written", "{note}");

    refused(&read(&mut ws, &c1, "notes/none.md").await, "file_missing");
    refused(&read(&mut ws, &c1, "../outside").await, "invalid_area_path");
    refused(
        &write(&mut ws, &c1, "ledger.md", "x", &none).await,
        "invalid_area_path",
    );

    drop(daemon);
    offline_after_drop(&api.orchestrator, "d1").await;
    refused(&ws.ask(list).await, "daemon_offline");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_projects_rules_are_stored_once_per_version_and_brief_its_coordinator() {
    crate::structured::fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("daemon-data");
    std::fs::create_dir_all(&data).unwrap();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let at = data.clone();
    let _d1 = api
        .daemon_with("d1", catalog(dir.path(), vec![]), move |s| {
            s.set_pasted_data_dir(at)
        })
        .await;
    let mut ws = api.client().await;
    register(&mut ws, &[A]).await;
    let c1 = create(&mut ws, 1, "release", &[A]).await;

    let get = json!({"id":2,"type":"get_implementation_rules","project":A});
    let empty = ws.ask(get.clone()).await;
    assert_eq!(empty["type"], "implementation_rules", "{empty}");
    let set = |text: &str, base: &Value| json!({"id":3,"type":"set_implementation_rules","project":A,"text":text,"base":base});
    let base = &empty["rules"]["version"];
    let saved = ws.ask(set("Write the test first.", base)).await;
    assert_eq!(saved["saved"], true, "{saved}");
    let stale = ws.ask(set("Other.", base)).await;
    assert_eq!(stale["saved"], false, "{stale}");
    assert_eq!(ws.ask(get).await["rules"]["text"], "Write the test first.");
    let long = "x".repeat(17 * 1024);
    let over = ws.ask(set(&long, &saved["rules"]["version"])).await;
    assert_eq!(over["type"], "error", "{over}");

    let started = start(&mut ws, 4, &c1, "d1").await;
    let briefing = started["runtime"]["briefing"].as_str().unwrap();
    assert!(briefing.contains("Write the test first."), "{briefing}");
    // A running one is told of a change.
    let changed = ws
        .ask(set("Then refactor.", &saved["rules"]["version"]))
        .await;
    assert_eq!(changed["saved"], true, "{changed}");
}
