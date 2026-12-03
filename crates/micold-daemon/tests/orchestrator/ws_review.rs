//! #2061 M5e2 (contracts/review-ws.md): over `/api/ws` a client reads a location's review comments
//! and edits them, relayed by the orchestrator to the daemon's `ReviewEdit` and `ReviewRead`; every
//! answer is the entry read after the edit.
// unix-only: the fixture runs `git` on a temporary repository.
#![cfg(unix)]

use serde_json::{json, Value};

use crate::history::catalog;
use crate::mcp::{git, init_repo};
use crate::ws_session_control::project_and_root;
use crate::ws_support::{Api, Ws};

async fn linked(dir: &std::path::Path) -> (Api, crate::linked_daemon::Daemon) {
    init_repo(dir);
    std::fs::write(dir.join("a.txt"), "one\ntwo\n").unwrap();
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", "second"]);
    let api = Api::start().await;
    let daemon = api.daemon("d1", catalog(dir, vec![])).await;
    (api, daemon)
}

async fn review(ws: &mut Ws, id: u64, project: &str, location: &str, edit: Option<Value>) -> Value {
    let mut request = json!({"id":id,"type":"get_review","daemon":"d1","project":project,
        "location":location});
    if let Some(edit) = edit {
        request["type"] = json!("edit_review");
        request["edit"] = edit;
    }
    ws.ask(request).await
}

fn add(text: &str) -> Value {
    json!({"kind":"add","path":"a.txt","side":"new","start":1,"end":2,
        "quote":["one","two"],"text":text})
}

#[tokio::test(flavor = "multi_thread")]
async fn comments_are_added_changed_and_removed_and_each_answer_reads_the_entry() {
    let dir = tempfile::tempdir().unwrap();
    let (api, _daemon) = linked(dir.path()).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;

    let empty = review(&mut ws, 1, &project, &root, None).await;
    assert_eq!(empty["type"], "review", "{empty}");
    assert_eq!(empty["comments"], json!([]), "{empty}");
    assert_eq!(empty["sending"], false, "{empty}");

    let added = review(&mut ws, 2, &project, &root, Some(add("why?"))).await;
    assert_eq!(added["type"], "review", "{added}");
    let comment = added["comments"][0].clone();
    assert_eq!(added["comments"].as_array().unwrap().len(), 1, "{added}");
    assert_eq!(comment["path"], "a.txt", "{added}");
    assert_eq!(comment["side"], "new", "{added}");
    assert_eq!((&comment["start"], &comment["end"]), (&json!(1), &json!(2)));
    assert_eq!(comment["quote"], json!(["one", "two"]), "{added}");
    assert_eq!(comment["text"], "why?", "{added}");
    assert_eq!(comment["status"], "draft", "{added}");
    assert!(
        comment.get("reply").is_none() && comment.get("pr").is_none(),
        "{added}"
    );
    let id = comment["id"].as_str().expect("an id").to_owned();

    let mut other = api.client().await;
    let read = review(&mut other, 3, &project, &root, None).await;
    assert_eq!(
        read["comments"], added["comments"],
        "another client reads it too"
    );

    let edited = review(
        &mut ws,
        4,
        &project,
        &root,
        Some(json!({"kind":"set_text","id":id,"text":"better"})),
    )
    .await;
    assert_eq!(edited["comments"][0]["text"], "better", "{edited}");

    let second = review(&mut ws, 5, &project, &root, Some(add("again"))).await;
    assert_eq!(second["comments"].as_array().unwrap().len(), 2, "{second}");
    let discarded = review(
        &mut ws,
        6,
        &project,
        &root,
        Some(json!({"kind":"discard_pending"})),
    )
    .await;
    assert_eq!(discarded["comments"], json!([]), "{discarded}");

    let third = review(&mut ws, 7, &project, &root, Some(add("last"))).await;
    let last = third["comments"][0]["id"].as_str().unwrap().to_owned();
    let deleted = review(
        &mut ws,
        8,
        &project,
        &root,
        Some(json!({"kind":"delete","id":last})),
    )
    .await;
    assert_eq!(deleted["comments"], json!([]), "{deleted}");
    let cleared = review(
        &mut ws,
        9,
        &project,
        &root,
        Some(json!({"kind":"clear_sent"})),
    )
    .await;
    assert_eq!(cleared["type"], "review", "{cleared}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_edit_carries_the_daemons_reason_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (api, _daemon) = linked(dir.path()).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let added = review(&mut ws, 1, &project, &root, Some(add("keep"))).await;
    let id = added["comments"][0]["id"].as_str().unwrap().to_owned();

    for (n, edit) in [
        add("   "),
        json!({"kind":"set_text","id":id,"text":""}),
        json!({"kind":"delete","id":"00000000-0000-4000-8000-000000000000"}),
        json!({"kind":"delete","id":"not a uuid"}),
        json!({"kind":"mark","id":id,"outcome":"answered","note":""}),
    ]
    .into_iter()
    .enumerate()
    {
        let refused = review(&mut ws, 10 + n as u64, &project, &root, Some(edit.clone())).await;
        assert_eq!(refused["type"], "error", "{edit}: {refused}");
        assert_eq!(refused["code"], "refused", "{edit}: {refused}");
        assert!(refused["reason"].is_string(), "{edit}: {refused}");
    }
    let kept = review(&mut ws, 30, &project, &root, None).await;
    assert_eq!(kept["comments"], added["comments"], "{kept}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_foreign_daemon_and_an_unknown_project_or_location_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (api, _daemon) = linked(dir.path()).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;

    let foreign = ws
        .ask(
            json!({"id":1,"type":"edit_review","daemon":"d9","project":project,
            "location":root,"edit":add("x")}),
        )
        .await;
    assert_eq!(foreign["reason"], "not_permitted", "{foreign}");
    let unknown = review(&mut ws, 2, "d1:nope", "d1:nope#", None).await;
    assert_eq!(unknown["code"], "not_found", "{unknown}");
    let location = review(&mut ws, 3, &project, &format!("{project}#gone"), None).await;
    assert_eq!(location["code"], "not_found", "{location}");
    let edit = review(
        &mut ws,
        4,
        &project,
        &format!("{project}#gone"),
        Some(add("x")),
    )
    .await;
    assert_eq!(edit["code"], "not_found", "{edit}");
    let kept = review(&mut ws, 5, &project, &root, None).await;
    assert_eq!(kept["comments"], json!([]), "nothing was added: {kept}");
}
