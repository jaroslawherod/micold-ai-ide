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

    // The feed pushes the location as the daemon announces it, which may be before the reply.
    let (created, _) = ws
        .ask_seeing(
            create(2, &project, "fix-login", json!("new")),
            upsert("location", |l| l["branch"] == "fix-login"),
        )
        .await;
    assert_eq!(created["type"], "worktree_created", "{created}");
    let location = created["location"].as_str().unwrap().to_owned();
    assert!(location.starts_with(&format!("{project}#")), "{created}");

    let (reused, seen) = ws
        .ask_seeing(
            create(3, &project, "existing", json!("local")),
            upsert("location", |l| l["branch"] == "existing"),
        )
        .await;
    assert_eq!(reused["type"], "worktree_created", "{reused}");
    let location = reused["location"].as_str().unwrap().to_owned();
    assert_eq!(seen["entity"]["value"]["id"], location.as_str(), "{seen}");

    let taken = ws.ask(create(4, &project, "fix-login", json!("new"))).await;
    assert_eq!(taken["code"], "refused", "a taken branch: {taken}");
    let blank = ws.ask(create(5, &project, "  ", json!("new"))).await;
    assert_eq!(blank["reason"], "invalid_branch", "{blank}");
    let nowhere = ws.ask(create(6, "elsewhere", "x", json!("new"))).await;
    assert_eq!(nowhere["code"], "not_found", "{nowhere}");
}

/// The worktree directory a `worktree_created` reply names: its location id after the `#`.
fn dir_of(created: &Value) -> String {
    let location = created["location"].as_str().expect("a location");
    location
        .rsplit_once('#')
        .expect("a worktree id")
        .1
        .to_owned()
}

/// #2174 T039 (FR-022, contracts/location-parent.md): a worktree created from another worktree
/// reaches the client with `parent_id` set to its parent's location id, in the snapshot and in
/// the feed, and loses it in a change batch once the parent is removed.
#[tokio::test(flavor = "multi_thread")]
async fn a_worktree_carries_its_parent_id_until_the_parent_is_removed() {
    use micold_core::workspaces::worktree_parent::ParentChoice;
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let api = Api::start().await;
    let daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, _root) = project_and_root(&mut ws).await;

    let parent = ws
        .ask(create(1, &project, "feature-auth", json!("new")))
        .await;
    assert_eq!(parent["type"], "worktree_created", "{parent}");
    let child = ws.ask(create(2, &project, "fix-login", json!("new"))).await;
    assert_eq!(child["type"], "worktree_created", "{child}");
    let (parent_id, child_id) = (
        parent["location"].as_str().unwrap().to_owned(),
        child["location"].as_str().unwrap().to_owned(),
    );
    // What a create from inside worktree `feature-auth` records (spec 1857): the web client's
    // create names no parent yet.
    let placed = daemon
        .state
        .place_worktree(dir.path(), Some(ParentChoice::Worktree(dir_of(&parent))))
        .unwrap();
    daemon
        .state
        .record_worktree_parent(dir.path(), &dir_of(&child), placed.as_ref());
    daemon.state.broadcast_catalog();
    change_where(
        &mut ws,
        upsert("location", |l| {
            l["id"] == child_id.as_str() && l["parent_id"] == parent_id.as_str()
        }),
    )
    .await;
    let mut fresh = api.client().await;
    let reply = fresh.ask(json!({"id":3,"type":"subscribe"})).await;
    let locations = reply["snapshot"]["locations"]
        .as_array()
        .expect("locations");
    let row = |id: &str| locations.iter().find(|l| l["id"] == id).cloned();
    assert_eq!(
        row(&child_id).map(|l| l["parent_id"].clone()),
        Some(json!(parent_id)),
        "{reply}"
    );
    assert!(
        row(&parent_id).is_some_and(|l| l.get("parent_id").is_none()),
        "{reply}"
    );

    micold_daemon::workspaces::ops::delete_worktree(
        &daemon.state,
        dir.path().to_path_buf(),
        dir_of(&parent),
        true,
        false,
    )
    .await
    .expect("the parent is removed");
    change_where(
        &mut ws,
        upsert("location", |l| {
            l["id"] == child_id.as_str() && l.get("parent_id").is_none()
        }),
    )
    .await;
}

fn add_url(id: u64, url: &str) -> Value {
    json!({"id":id,"type":"add_project","daemon":"d1","url":url})
}

/// A daemon `d1` whose clones by URL go under `root`, from `base`.
async fn cloning_daemon(
    api: &Api,
    home: &std::path::Path,
    root: &std::path::Path,
    base: String,
) -> crate::linked_daemon::Daemon {
    let root = root.to_path_buf();
    api.daemon_with("d1", catalog(home, vec![]), move |state| {
        state.recover_clones(None, Some(&root));
        state.with_clones(|clones, _| clones.set_base(base));
    })
    .await
}

fn clone_state(value: &Value) -> &Value {
    &value["clone"]["state"]
}

/// #2081 T006 (SC-002, FR-003, FR-009): `project_added` comes before the clone ends, the https
/// and `git@` forms are one project, and a worktree can be created once the clone lands.
#[tokio::test(flavor = "multi_thread")]
async fn a_github_url_is_cloned_and_both_forms_are_one_project() {
    let home = tempfile::tempdir().unwrap();
    init_repo(home.path());
    let remote = tempfile::tempdir().unwrap();
    let base = crate::mcp::github_bare(remote.path(), "o", "r");
    let root = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = cloning_daemon(&api, home.path(), root.path(), base).await;
    let mut ws = api.client().await;
    ws.ask(json!({"id":1,"type":"subscribe"})).await;

    let added = ws.ask(add_url(2, "https://github.com/O/R")).await;
    assert_eq!(added["type"], "project_added", "{added}");
    let project = added["project"].as_str().unwrap().to_owned();
    assert!(project.ends_with("remote:github.com/o/r"), "{project}");
    change_where(
        &mut ws,
        upsert("project", |p| {
            p["id"] == project.as_str() && p.get("clone").is_none_or(Value::is_null)
        }),
    )
    .await;
    assert!(root.path().join("o/r/.git").exists());

    let again = ws.ask(add_url(3, "git@github.com:o/r.git")).await;
    assert_eq!(again["project"], project.as_str(), "{again}");
    let made = ws.ask(create(4, &project, "feature", json!("new"))).await;
    assert_eq!(made["type"], "worktree_created", "{made}");

    let forgotten = ws
        .ask(json!({"id":5,"type":"forget_project","daemon":"d1","project":project}))
        .await;
    assert_eq!(forgotten["type"], "ok", "{forgotten}");
    assert!(
        root.path().join("o/r/.git").exists(),
        "a ready clone keeps its files when forgotten"
    );
}

/// #2081 T006: a URL that is not GitHub's is `invalid_url`; a daemon with no clone root says so.
#[tokio::test(flavor = "multi_thread")]
async fn a_bad_url_and_a_missing_root_are_refused() {
    let home = tempfile::tempdir().unwrap();
    init_repo(home.path());
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(home.path(), vec![])).await;
    let mut ws = api.client().await;
    let bad = ws.ask(add_url(1, "https://gitlab.com/o/r")).await;
    assert_eq!(bad["reason"], "invalid_url", "{bad}");
    let both = ws
        .ask(json!({"id":2,"type":"add_project","daemon":"d1","url":"https://github.com/o/r","path":"/x"}))
        .await;
    assert_eq!(both["reason"], "bad_request", "{both}");
    let rootless = ws.ask(add_url(3, "https://github.com/o/r")).await;
    assert_eq!(rootless["reason"], "no_clone_root", "{rootless}");
}

/// #2081 T013 (FR-006, FR-007, FR-008): a failed clone is `failed` with a class, refuses worktree
/// creation `not_ready`, a re-add retries it, and forgetting it deletes its directory.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_clone_refuses_work_and_is_removed_with_its_files() {
    let home = tempfile::tempdir().unwrap();
    init_repo(home.path());
    let remote = tempfile::tempdir().unwrap();
    let base = format!("file://{}", remote.path().display());
    let root = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = cloning_daemon(&api, home.path(), root.path(), base).await;
    let mut ws = api.client().await;
    ws.ask(json!({"id":1,"type":"subscribe"})).await;

    let added = ws.ask(add_url(2, "https://github.com/o/gone")).await;
    let project = added["project"].as_str().unwrap().to_owned();
    let failed = change_where(&mut ws, upsert("project", |p| clone_state(p) == "failed")).await;
    let row = &failed["entity"]["value"];
    assert_eq!(row["clone"]["repo"], "o/gone", "{row}");
    assert!(row["clone"]["reason"].is_string(), "{row}");

    let refused = ws.ask(create(3, &project, "x", json!("new"))).await;
    assert_eq!(refused["reason"], "not_ready", "{refused}");

    crate::mcp::github_bare(remote.path(), "o", "gone");
    let retried = ws.ask(add_url(4, "https://github.com/o/gone")).await;
    assert_eq!(retried["project"], project.as_str(), "{retried}");
    change_where(
        &mut ws,
        upsert("project", |p| {
            p["id"] == project.as_str() && p.get("clone").is_none_or(Value::is_null)
        }),
    )
    .await;

    std::fs::remove_dir_all(remote.path().join("o")).unwrap();
    let other = ws.ask(add_url(5, "https://github.com/o/gone2")).await;
    let other = other["project"].as_str().unwrap().to_owned();
    change_where(
        &mut ws,
        upsert("project", |p| {
            p["id"] == other.as_str() && clone_state(p) == "failed"
        }),
    )
    .await;
    let forgotten = ws
        .ask(json!({"id":6,"type":"forget_project","daemon":"d1","project":other}))
        .await;
    assert_eq!(forgotten["type"], "ok", "{forgotten}");
    assert!(!root.path().join("o/gone2").exists());
}

/// #2081 T017 (FR-010): concurrent adds of one repository make one project and one clone.
#[tokio::test(flavor = "multi_thread")]
async fn concurrent_adds_make_one_project() {
    let home = tempfile::tempdir().unwrap();
    init_repo(home.path());
    let remote = tempfile::tempdir().unwrap();
    let base = crate::mcp::github_bare(remote.path(), "o", "r");
    let root = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = cloning_daemon(&api, home.path(), root.path(), base).await;
    let (mut a, mut b) = (api.client().await, api.client().await);
    let (one, two) = tokio::join!(
        a.ask(add_url(1, "https://github.com/o/r")),
        b.ask(add_url(1, "git@github.com:O/r"))
    );
    assert_eq!(one["project"], two["project"], "{one} {two}");
    // The clone runs in the background: its owner folder may not exist yet, which is zero clones.
    let owner = std::fs::read_dir(root.path().join("o")).map_or(0, |d| d.count());
    assert!(owner <= 1, "one clone directory");
}
