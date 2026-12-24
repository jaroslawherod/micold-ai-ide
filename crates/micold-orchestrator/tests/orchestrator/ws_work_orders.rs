//! #2126 M5a T036, T041 (US2, FR-007, FR-019, FR-025): over `/api/ws`, a worktree on a daemon that
//! announced `work-order/1` is made from a work order built from the orchestrator's registry, for
//! two projects; a daemon one protocol version behind still links and is driven the old way.
//!
//! What tells the two paths apart from outside: an order is built with the project's token choice
//! (FR-006), so a project two tokens could serve is refused `github_token_ambiguous` on a daemon
//! that takes orders, while an older daemon gets the plain worktree create it always got.
// unix-only: the fixtures run `git` on temporary repositories.
#![cfg(unix)]

use std::path::Path;

use serde_json::{json, Value};

use crate::history::catalog;
use crate::mcp::{git, init_repo};
use crate::ws_support::{fast, Api, Ws};

const APP: &str = "remote:github.com/acme-org/app";

/// A repository at `dir` whose origin is `https://github.com/<repo>.git`.
fn repo(dir: &Path, repo: &str) {
    init_repo(dir);
    git(
        dir,
        &[
            "remote",
            "add",
            "origin",
            &format!("https://github.com/{repo}.git"),
        ],
    );
}

/// The id of the one project daemon `daemon` holds.
async fn project_of(ws: &mut Ws, id: u64, daemon: &str) -> String {
    let reply = ws.ask(json!({"id":id,"type":"subscribe"})).await;
    reply["snapshot"]["projects"]
        .as_array()
        .expect("projects")
        .iter()
        .find(|p| p["daemon_id"] == daemon)
        .and_then(|p| p["id"].as_str())
        .unwrap_or_else(|| panic!("no project on {daemon}: {reply}"))
        .to_owned()
}

fn create(id: u64, daemon: &str, project: &str, branch: &str) -> Value {
    json!({"id":id,"type":"create_worktree","daemon":daemon,"project":project,
        "branch":branch,"from":"new"})
}

async fn add_token(ws: &mut Ws, id: u64, name: &str) -> String {
    let reply = ws
        .ask(json!({"id":id,"type":"add_github_token","name":name,
            "value":"github_pat_X1","owner":"acme-org"}))
        .await;
    reply["tokens"]
        .as_array()
        .expect("tokens")
        .iter()
        .find(|t| t["name"] == name)
        .and_then(|t| t["id"].as_str())
        .unwrap_or_else(|| panic!("no token {name}: {reply}"))
        .to_owned()
}

fn worktree(root: &Path, dir: &str) -> bool {
    root.join(".claude/worktrees")
        .join(dir)
        .join(".git")
        .exists()
}

#[tokio::test(flavor = "multi_thread")]
async fn worktrees_come_from_work_orders_and_an_older_daemon_works_the_old_way() {
    let (app, lib, app_old) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    repo(app.path(), "acme-org/app");
    repo(lib.path(), "other-org/lib");
    repo(app_old.path(), "acme-org/app");
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _d1 = api.daemon("d1", catalog(app.path(), vec![])).await;
    let _d2 = api.daemon("d2", catalog(lib.path(), vec![])).await;
    let _old = api
        .older_daemon("d3", catalog(app_old.path(), vec![]))
        .await;
    let mut ws = api.client().await;
    let (on_d1, on_d2, on_d3) = (
        project_of(&mut ws, 1, "d1").await,
        project_of(&mut ws, 2, "d2").await,
        project_of(&mut ws, 3, "d3").await,
    );

    // Two tokens declare app's owner and none is mapped: no order can be built for it (FR-006).
    let a = add_token(&mut ws, 4, "a").await;
    add_token(&mut ws, 5, "b").await;
    let refused = ws.ask(create(6, "d1", &on_d1, "fix-1")).await;
    assert_eq!(refused["reason"], "github_token_ambiguous", "{refused}");
    assert!(
        !worktree(app.path(), "fix-1"),
        "a refused order makes nothing"
    );

    // The older daemon (T036, FR-025) links and is driven the old way: no order, no choice.
    let old_way = ws.ask(create(7, "d3", &on_d3, "fix-1")).await;
    assert_eq!(old_way["type"], "worktree_created", "{old_way}");
    assert!(worktree(app_old.path(), "fix-1"));

    // A second project with no token: its order carries none, and the worktree is made (T041).
    let on_lib = ws.ask(create(8, "d2", &on_d2, "fix-2")).await;
    assert_eq!(on_lib["type"], "worktree_created", "{on_lib}");
    assert!(worktree(lib.path(), "fix-2"));

    // Mapped, app's order is built and the worktree is made from it.
    let mapped = ws
        .ask(json!({"id":9,"type":"update_project","project":APP,"patch":{"token":a}}))
        .await;
    assert_eq!(mapped["type"], "project_registry", "{mapped}");
    let made = ws.ask(create(10, "d1", &on_d1, "fix-1")).await;
    assert_eq!(made["type"], "worktree_created", "{made}");
    assert!(made["location"]
        .as_str()
        .is_some_and(|l| l.starts_with(&format!("{on_d1}#"))));
    assert!(worktree(app.path(), "fix-1"));
}

/// A terminal session in `project` on `daemon`: its order holds a task on the daemon.
async fn session_on(ws: &mut Ws, id: u64, daemon: &str, project: &str) {
    let created = ws
        .ask(
            json!({"id":id,"type":"create_session","daemon":daemon,"project":project,
            "location":format!("{project}#"),"kind":"terminal"}),
        )
        .await;
    assert_eq!(created["type"], "session_created", "{created}");
}

/// The tracker daemon `d` holds for the project at `dir`.
fn held(
    d: &crate::linked_daemon::Daemon,
    dir: &Path,
) -> Option<micold_core::coordination::work_order::OrderTracker> {
    d.state.held_trackers().of(dir)
}

fn save_tracker(id: u64, kind: &str, repository: Value) -> Value {
    json!({"id":id,"type":"update_project","project":APP,"patch":{"tracker":{"kind":kind,
        "github":{"repository":repository},"origin":"user","notice":null,
        "noticeDismissed":false}}})
}

/// #2341 T024 (US1 scenario 6, SC-005, FR-010): an order carries the project's tracker to a daemon
/// that announced `issue-tracker/1`, the same one to every such daemon from one save, and not to an
/// older daemon; a project with no tracker set sends none; an order already built keeps the tracker
/// it was built with when the tracker is saved again.
#[tokio::test(flavor = "multi_thread")]
async fn orders_carry_the_tracker_only_to_a_daemon_that_follows_it() {
    use micold_core::coordination::work_order::{OrderTracker, CAP_ISSUE_TRACKER};
    use micold_core::workspaces::project_registry::TrackerKind;

    let (one, two, old, bare) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    repo(one.path(), "acme-org/app");
    repo(two.path(), "acme-org/app");
    repo(old.path(), "acme-org/app");
    repo(bare.path(), "acme-org/bare");
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d1 = api.daemon("d1", catalog(one.path(), vec![])).await;
    let d2 = api.daemon("d2", catalog(two.path(), vec![])).await;
    let d3 = api
        .daemon_lacking("d3", catalog(old.path(), vec![]), CAP_ISSUE_TRACKER)
        .await;
    let d4 = api.daemon("d4", catalog(bare.path(), vec![])).await;
    let mut ws = api.client().await;
    let (on_d1, on_d2, on_d3, on_d4) = (
        project_of(&mut ws, 1, "d1").await,
        project_of(&mut ws, 2, "d2").await,
        project_of(&mut ws, 3, "d3").await,
        project_of(&mut ws, 4, "d4").await,
    );

    // No tracker set: no order carries one.
    session_on(&mut ws, 5, "d4", &on_d4).await;
    assert_eq!(held(&d4, bare.path()), None);

    // One save, three daemons placing the project.
    let other = json!({"owner":"acme-org","name":"issues"});
    let saved = ws.ask(save_tracker(6, "githubIssues", other.clone())).await;
    assert_eq!(saved["type"], "project_registry", "{saved}");
    session_on(&mut ws, 7, "d1", &on_d1).await;
    session_on(&mut ws, 8, "d2", &on_d2).await;
    session_on(&mut ws, 9, "d3", &on_d3).await;
    let want = OrderTracker {
        kind: TrackerKind::GithubIssues,
        github_repository: serde_json::from_value(other).ok(),
    };
    assert!(want.github_repository.is_some());
    assert_eq!(held(&d1, one.path()), Some(want.clone()));
    assert_eq!(held(&d2, two.path()), Some(want.clone()));
    assert_eq!(held(&d3, old.path()), None, "an older daemon is sent none");

    // A later save does not change what a task already holds.
    let saved = ws.ask(save_tracker(10, "none", Value::Null)).await;
    assert_eq!(saved["type"], "project_registry", "{saved}");
    assert_eq!(held(&d1, one.path()), Some(want), "built before the save");
}

/// #2341 T025 (US3 scenario 2): a project with a tracker lists the placing daemons that did not
/// announce `issue-tracker/1` in `tracker_lagging`; with no tracker set it lists none.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_lists_the_daemons_that_cannot_follow_its_tracker() {
    use micold_core::coordination::work_order::CAP_ISSUE_TRACKER;
    let (one, old) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    repo(one.path(), "acme-org/app");
    repo(old.path(), "acme-org/app");
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _d1 = api.daemon("d1", catalog(one.path(), vec![])).await;
    let _d2 = api
        .daemon_lacking("d2", catalog(old.path(), vec![]), CAP_ISSUE_TRACKER)
        .await;
    let mut ws = api.client().await;
    project_of(&mut ws, 1, "d1").await;
    project_of(&mut ws, 2, "d2").await;
    let lagging = |reply: &Value| {
        let row = reply["projects"]
            .as_array()
            .and_then(|rows| rows.iter().find(|p| p["identity"] == APP))
            .unwrap_or_else(|| panic!("no {APP}: {reply}"))
            .clone();
        row["tracker_lagging"].clone()
    };
    let unset = ws.ask(json!({"id":3,"type":"list_project_registry"})).await;
    assert!(lagging(&unset).is_null(), "{unset}");
    let saved = ws.ask(save_tracker(4, "none", Value::Null)).await;
    assert_eq!(lagging(&saved), json!(["d2"]), "{saved}");
    let listed = ws.ask(json!({"id":5,"type":"list_project_registry"})).await;
    assert_eq!(lagging(&listed), json!(["d2"]), "{listed}");
}
