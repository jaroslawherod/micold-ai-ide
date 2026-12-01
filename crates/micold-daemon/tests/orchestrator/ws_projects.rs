//! #2061 T065 (FR-020, FR-021, contracts/projects-ws.md): over `/api/ws` a signed-in client adds a
//! git repository as a project and forgets it, lists a project's branches, and creates worktrees
//! from a new and an existing branch; every change reaches the feed, and a forgotten project's
//! folder stays on disk.
// unix-only: the fixtures run `git` on temporary repositories.
#![cfg(unix)]

use serde_json::{json, Value};

use crate::history::catalog;
use crate::mcp::{git, init_repo};
use crate::ws_session_control::{change_where, project_and_root};
use crate::ws_support::{Api, Ws};

fn upsert(kind: &'static str, want: impl Fn(&Value) -> bool) -> impl Fn(&Value) -> bool {
    move |c| c["kind"] == "upsert" && c["entity"]["type"] == kind && want(&c["entity"]["value"])
}

fn create(id: u64, project: &str, branch: &str, from: Value) -> Value {
    json!({"id":id,"type":"create_worktree","daemon":"d1","project":project,"branch":branch,"from":from})
}

/// The id of the project `name` once the feed shows it.
async fn project_named(ws: &mut Ws, name: &str) -> String {
    let change = change_where(ws, upsert("project", |p| p["name"] == name)).await;
    change["entity"]["value"]["id"]
        .as_str()
        .expect("an id")
        .to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_repository_is_added_and_forgotten_and_its_folder_stays() {
    let home = tempfile::tempdir().unwrap();
    init_repo(home.path());
    let other = tempfile::tempdir().unwrap();
    let repo = other.path().join("added-repo");
    std::fs::create_dir(&repo).unwrap();
    init_repo(&repo);
    let plain = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(home.path(), vec![])).await;
    let mut ws = api.client().await;
    ws.ask(json!({"id":1,"type":"subscribe"})).await;

    let add = |id: u64, path: &std::path::Path| json!({"id":id,"type":"add_project","daemon":"d1","path":path});
    let added = ws.ask(add(2, &repo)).await;
    assert_eq!(added["type"], "ok", "{added}");
    let project = project_named(&mut ws, "added-repo").await;

    let refused = ws.ask(add(3, plain.path())).await;
    assert_eq!(refused["reason"], "not_a_repository", "{refused}");
    let relative = ws
        .ask(json!({"id":30,"type":"add_project","daemon":"d1","path":"added-repo"}))
        .await;
    assert_eq!(relative["reason"], "invalid_path", "{relative}");
    let dotted = repo.join("..").join("added-repo");
    let climbing = ws.ask(add(31, &dotted)).await;
    assert_eq!(climbing["reason"], "invalid_path", "{climbing}");

    let forget = json!({"id":4,"type":"forget_project","daemon":"d1","project":project});
    let forgotten = ws.ask(forget).await;
    assert_eq!(forgotten["type"], "ok", "{forgotten}");
    change_where(&mut ws, |c| {
        c["kind"] == "remove" && c["entity"]["type"] == "project" && c["entity"]["id"] == project
    })
    .await;
    assert!(repo.join(".git").exists(), "forgetting removes no file");

    let unknown = ws
        .ask(json!({"id":5,"type":"forget_project","daemon":"d1","project":project}))
        .await;
    assert_eq!(unknown["code"], "not_found", "{unknown}");
    let foreign = ws
        .ask(json!({"id":6,"type":"add_project","daemon":"d9","path":repo}))
        .await;
    assert_eq!(foreign["reason"], "not_permitted", "{foreign}");
}

#[tokio::test(flavor = "multi_thread")]
async fn worktrees_are_created_from_a_new_and_an_existing_branch() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    git(dir.path(), &["branch", "existing"]);
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, _root) = project_and_root(&mut ws).await;

    let branches = ws
        .ask(json!({"id":1,"type":"list_branches","daemon":"d1","project":project}))
        .await;
    assert_eq!(branches["type"], "branches", "{branches}");
    let rows = branches["rows"].as_array().expect("rows");
    assert!(
        rows.contains(&json!({"name":"existing","blocked":false})),
        "{branches}"
    );
    assert!(
        rows.contains(&json!({"name":"main","blocked":true})),
        "the root's branch is checked out: {branches}"
    );

    let created = ws.ask(create(2, &project, "fix-login", json!("new"))).await;
    assert_eq!(created["type"], "worktree_created", "{created}");
    let location = created["location"].as_str().unwrap().to_owned();
    assert!(location.starts_with(&format!("{project}#")), "{created}");
    change_where(
        &mut ws,
        upsert("location", |l| {
            l["id"] == location.as_str() && l["branch"] == "fix-login"
        }),
    )
    .await;

    let reused = ws
        .ask(create(3, &project, "existing", json!("local")))
        .await;
    assert_eq!(reused["type"], "worktree_created", "{reused}");
    let location = reused["location"].as_str().unwrap().to_owned();
    change_where(
        &mut ws,
        upsert("location", |l| {
            l["id"] == location.as_str() && l["branch"] == "existing"
        }),
    )
    .await;

    let taken = ws.ask(create(4, &project, "fix-login", json!("new"))).await;
    assert_eq!(taken["code"], "refused", "a taken branch: {taken}");
    let blank = ws.ask(create(5, &project, "  ", json!("new"))).await;
    assert_eq!(blank["reason"], "invalid_branch", "{blank}");
    let nowhere = ws.ask(create(6, "elsewhere", "x", json!("new"))).await;
    assert_eq!(nowhere["code"], "not_found", "{nowhere}");
}
