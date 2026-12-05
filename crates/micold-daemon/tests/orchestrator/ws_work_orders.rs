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
