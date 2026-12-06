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

/// A daemon whose store already holds two Sent comments on the project root, as a send leaves them.
async fn linked_with_sent(
    dir: &std::path::Path,
    store: &std::path::Path,
) -> (Api, crate::linked_daemon::Daemon, [String; 2]) {
    use micold_core::project::{Availability, Project};
    use micold_core::review::store::ReviewFile;
    use micold_core::settings::JsonFileSettingsStore;
    use micold_core::store::{JsonFileStore, ProjectStore};
    use micold_core::workspace::Workspace;

    init_repo(dir);
    let workspace = Workspace {
        projects: vec![Project::new(
            dir.to_path_buf(),
            true,
            Availability::Available,
        )],
        active: Some(dir.to_path_buf()),
        ..Default::default()
    };
    let projects = JsonFileStore::at(store.join("projects.json"));
    projects.save(&workspace).unwrap();
    let ids = [
        "7f1c1c0e-5a0b-4d8e-9a55-0c1d2e3f4a5b",
        "8a2d2d1f-6b1c-4e9f-8b66-1d2e3f4a5b6c",
    ];
    let comment = |id: &str| {
        json!({"id":id,"path":"a.txt","side":"new","start":1,"end":1,"quote":["one"],
            "text":"why","state":{"sent":{"at":9}},"created":5,"pr":null})
    };
    let file = json!({"version":2,"entries":[{"location":"default",
        "comments":[comment(ids[0]), comment(ids[1])]}]});
    let file = ReviewFile::from_json(&file.to_string()).expect("a stored review file");
    projects.save_reviews(dir, &file).unwrap();
    let catalog = micold_daemon::catalog::Catalog::load(
        Box::new(projects),
        Box::new(JsonFileSettingsStore::at(store.join("settings.json"))),
    );
    let api = Api::start().await;
    let daemon = api.daemon("d1", catalog).await;
    (api, daemon, ids.map(str::to_owned))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sent_comment_reads_as_sent_and_is_marked_applied_or_answered_with_its_reply() {
    let dir = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let (api, _daemon, [first, second]) = linked_with_sent(dir.path(), store.path()).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;

    let read = review(&mut ws, 1, &project, &root, None).await;
    assert_eq!(read["type"], "review", "{read}");
    let statuses: Vec<_> = read["comments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["status"].clone())
        .collect();
    assert_eq!(statuses, [json!("sent"), json!("sent")], "{read}");
    assert!(read["comments"][0].get("reply").is_none(), "{read}");

    let applied = review(
        &mut ws,
        2,
        &project,
        &root,
        Some(json!({"kind":"mark","id":first,"outcome":"applied","note":""})),
    )
    .await;
    assert_eq!(applied["comments"][0]["status"], "applied", "{applied}");
    assert!(applied["comments"][0].get("reply").is_none(), "{applied}");
    let answered = review(
        &mut ws,
        3,
        &project,
        &root,
        Some(json!({"kind":"mark","id":second,"outcome":"answered","note":" not needed "})),
    )
    .await;
    assert_eq!(answered["comments"][1]["status"], "answered", "{answered}");
    assert_eq!(answered["comments"][1]["reply"], "not needed", "{answered}");

    let again = review(
        &mut ws,
        4,
        &project,
        &root,
        Some(json!({"kind":"mark","id":first,"outcome":"answered","note":"x"})),
    )
    .await;
    assert_eq!(
        again["code"], "refused",
        "a reported comment is not marked again: {again}"
    );
    let pr0 = review(
        &mut ws,
        5,
        &project,
        &root,
        Some(json!({"kind":"clear_sent","pr":0})),
    )
    .await;
    assert_eq!(pr0["reason"], "invalid_input", "{pr0}");
    let cleared = review(
        &mut ws,
        6,
        &project,
        &root,
        Some(json!({"kind":"clear_sent"})),
    )
    .await;
    assert_eq!(cleared["comments"], json!([]), "{cleared}");
}

async fn ask(
    ws: &mut Ws,
    id: u64,
    kind: &str,
    project: &str,
    location: &str,
    extra: Value,
) -> Value {
    let mut request = json!({"id":id,"type":kind,"daemon":"d1","project":project,
        "location":location});
    for (k, v) in extra.as_object().unwrap() {
        request[k] = v.clone();
    }
    ws.ask(request).await
}

/// #2061 M5e3: a mark is made on the file's change id the daemon reads; it goes not current once
/// the file changes again, and unmarking removes it.
#[tokio::test(flavor = "multi_thread")]
async fn a_changed_file_is_marked_on_its_change_and_goes_stale_when_it_changes() {
    let dir = tempfile::tempdir().unwrap();
    let (api, _daemon) = linked(dir.path()).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    std::fs::write(dir.path().join("a.txt"), "one\ntwo\nthree\n").unwrap();

    let marked = ask(
        &mut ws,
        1,
        "set_reviewed",
        &project,
        &root,
        json!({"path":"a.txt","reviewed":true}),
    )
    .await;
    assert_eq!(marked["type"], "review", "{marked}");
    assert_eq!(
        marked["marks"],
        json!([{"path":"a.txt","current":true}]),
        "{marked}"
    );
    let read = review(&mut ws, 2, &project, &root, None).await;
    assert_eq!(read["marks"], marked["marks"], "{read}");

    std::fs::write(dir.path().join("a.txt"), "one\nchanged\n").unwrap();
    let stale = review(&mut ws, 3, &project, &root, None).await;
    assert_eq!(
        stale["marks"],
        json!([{"path":"a.txt","current":false}]),
        "{stale}"
    );

    let unmarked = ask(
        &mut ws,
        4,
        "set_reviewed",
        &project,
        &root,
        json!({"path":"a.txt","reviewed":false}),
    )
    .await;
    assert_eq!(unmarked["marks"], json!([]), "{unmarked}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unchanged_file_cannot_be_marked_and_a_send_without_a_session_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (api, daemon) = linked(dir.path()).await;
    // The send would start a new session of the default CLI; one that is not installed refuses it
    // whatever another test put on PATH (a stand-in `claude` now starts structured, #2225).
    daemon
        .state
        .set_default_ai_cli(micold_core::session::AiCli::Pi)
        .unwrap();
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;

    let unchanged = ask(
        &mut ws,
        1,
        "set_reviewed",
        &project,
        &root,
        json!({"path":"a.txt","reviewed":true}),
    )
    .await;
    assert_eq!(unchanged["type"], "error", "{unchanged}");
    assert_eq!(unchanged["code"], "refused", "{unchanged}");
    assert_eq!(unchanged["reason"], "not_changed", "{unchanged}");
    let bad = ask(
        &mut ws,
        2,
        "set_reviewed",
        &project,
        &root,
        json!({"path":"../x","reviewed":false}),
    )
    .await;
    assert_eq!(bad["reason"], "invalid_input", "{bad}");
    let bad_mark = ask(
        &mut ws,
        6,
        "set_reviewed",
        &project,
        &root,
        json!({"path":"../x","reviewed":true}),
    )
    .await;
    assert_eq!(
        bad_mark["reason"], "invalid_input",
        "a malformed path is refused before the change read: {bad_mark}"
    );

    let added = review(&mut ws, 3, &project, &root, Some(add("why?"))).await;
    let sent = ask(&mut ws, 4, "send_review", &project, &root, json!({})).await;
    assert_eq!(sent["type"], "error", "{sent}");
    assert_eq!(sent["code"], "refused", "{sent}");
    assert!(sent["reason"].is_string(), "{sent}");
    let kept = review(&mut ws, 5, &project, &root, None).await;
    assert_eq!(
        kept["comments"], added["comments"],
        "a refused send leaves the drafts: {kept}"
    );
    assert_eq!(kept["sending"], false, "{kept}");

    let foreign = ask(
        &mut ws,
        6,
        "send_review",
        &project,
        &root,
        json!({"daemon":"d9"}),
    )
    .await;
    assert_eq!(foreign["type"], "error", "{foreign}");
}

/// #2061 M5e3 review A F1: when the change ids cannot be read (the location's git is gone), the
/// review still reads, with working-tree marks of unknown currency.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_change_read_leaves_the_review_readable_with_marks_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let (api, _daemon) = linked(dir.path()).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    std::fs::write(dir.path().join("a.txt"), "one\nchanged\n").unwrap();
    let marked = ask(
        &mut ws,
        1,
        "set_reviewed",
        &project,
        &root,
        json!({"path":"a.txt","reviewed":true}),
    )
    .await;
    assert_eq!(
        marked["marks"],
        json!([{"path":"a.txt","current":true}]),
        "{marked}"
    );
    let added = review(&mut ws, 2, &project, &root, Some(add("why?"))).await;
    assert_eq!(added["type"], "review", "{added}");

    std::fs::remove_dir_all(dir.path().join(".git")).unwrap();
    let read = review(&mut ws, 3, &project, &root, None).await;
    assert_eq!(read["type"], "review", "{read}");
    assert_eq!(read["comments"], added["comments"], "{read}");
    assert_eq!(read["marks"], json!([{"path":"a.txt"}]), "{read}");
}
