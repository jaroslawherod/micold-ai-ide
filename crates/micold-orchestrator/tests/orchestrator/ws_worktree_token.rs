//! #2126 M5b T048f-T048h (US2, FR-008, FR-011): the user's real failure. A worktree created over
//! `/api/ws` in a project whose submodule is private (jaro's `git submodule update --init
//! --recursive failed: Cloning into ...`). The orchestrator's work order carries the org's token,
//! the daemon runs the worktree add and the submodule fetch with the task's credential, and the
//! fake GitHub (`--private-git`) serves the submodule only to a request carrying that token. The
//! submodule is named by an SSH URL, which the token's HTTPS fetch replaces. Without a token it
//! fails with `GitFailed` as before, and an older daemon is driven the old way.
// unix-only: the fixtures run `git` and a credential helper.
#![cfg(unix)]

use std::path::Path;
use std::process::Command;

use micold_e2e::trackers::fake_github::seed_repo;
use serde_json::{json, Value};

use crate::mcp::git;
use crate::ws_clone_token::{add_org_token, daemon, git_tokens, stand, Stand, ORG_TOKEN};
use crate::ws_support::{fast, Api, Ws};

const SUBMODULE: &str = "max-speed/private-sub";

/// The home repository with `sub` as a submodule named `url`, committed without cloning it.
fn with_submodule(home: &Path, repos: &Path, url: &str) {
    git(
        home,
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/max-speed/max-speed.git",
        ],
    );
    let tip = Command::new("git")
        .arg("-C")
        .arg(repos.join(format!("{SUBMODULE}.git")))
        .args(["rev-parse", "main"])
        .output()
        .unwrap();
    let tip = String::from_utf8(tip.stdout).unwrap();
    std::fs::write(
        home.join(".gitmodules"),
        format!("[submodule \"sub\"]\n\tpath = sub\n\turl = {url}\n"),
    )
    .unwrap();
    git(home, &["add", ".gitmodules"]);
    git(
        home,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{},sub", tip.trim()),
        ],
    );
    git(home, &["commit", "-q", "-m", "a private submodule"]);
}

async fn project(ws: &mut Ws) -> String {
    let reply = ws.ask(json!({"id":1,"type":"subscribe"})).await;
    reply["snapshot"]["projects"]
        .as_array()
        .expect("projects")
        .iter()
        .find(|p| p["daemon_id"] == "d1")
        .and_then(|p| p["id"].as_str())
        .unwrap_or_else(|| panic!("no project: {reply}"))
        .to_owned()
}

fn create(id: u64, project: &str) -> Value {
    json!({"id":id,"type":"create_worktree","daemon":"d1","project":project,
        "branch":"fix-1","from":"new"})
}

fn stand_with_submodule(url: impl Fn(&Stand) -> String) -> Stand {
    let s = stand();
    let repos = s._dir.path().join("repos");
    seed_repo(&repos, SUBMODULE);
    with_submodule(s.home.path(), &repos, &url(&s));
    s
}

fn submodule_checked_out(s: &Stand) -> bool {
    s.home
        .path()
        .join(".claude/worktrees/fix-1/sub/README.md")
        .exists()
}

/// The SSH-named private submodule is fetched with the org's token over HTTPS, and the daemon
/// holds nothing once the create is over.
#[tokio::test(flavor = "multi_thread")]
async fn a_worktree_with_a_private_ssh_submodule_is_created_with_the_orchestrators_token() {
    let s = stand_with_submodule(|_| format!("git@github.com:{SUBMODULE}.git"));
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    let project = project(&mut ws).await;
    add_org_token(&mut ws, "org", ORG_TOKEN).await;

    let made = ws.ask(create(2, &project)).await;
    assert_eq!(made["type"], "worktree_created", "{made}");
    assert!(submodule_checked_out(&s));
    let tokens = git_tokens(&s.forge);
    assert!(
        !tokens.is_empty() && tokens.iter().all(|t| t == ORG_TOKEN),
        "{tokens:?}"
    );
    assert!(
        s.forge
            .requests()
            .iter()
            .any(|r| r.path.contains("private-sub")),
        "the submodule was fetched from the fake"
    );
    assert!(d.state.task_tokens().held().is_empty());
    // The create is over: the orchestrator ended the task and no socket directory is left.
    let left = std::fs::read_dir(d.state.task_tokens().dir()).map_or(0, Iterator::count);
    assert_eq!(left, 0, "no task socket directory is left");
}

/// With no token for the owner the order carries none, nothing is rewritten and the private
/// submodule is refused: the create fails and leaves nothing, as before M5b.
#[tokio::test(flavor = "multi_thread")]
async fn without_a_token_the_private_submodule_fails_the_create() {
    let s = stand_with_submodule(|s| format!("{}/{SUBMODULE}.git", s.forge.base));
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    let project = project(&mut ws).await;

    let failed = ws.ask(create(2, &project)).await;
    assert_ne!(failed["type"], "worktree_created", "{failed}");
    assert_eq!(failed["reason"], "git_failed", "{failed}");
    assert!(!s.home.path().join(".claude/worktrees/fix-1").exists());
    assert!(git_tokens(&s.forge).is_empty(), "no credential was sent");
}

/// A daemon that does not take task tokens is driven the old way: the order carries no token, so
/// the private submodule fails as it did.
#[tokio::test(flavor = "multi_thread")]
async fn an_older_daemon_gets_no_token_for_the_worktree() {
    let s = stand_with_submodule(|s| format!("{}/{SUBMODULE}.git", s.forge.base));
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, true).await;
    let mut ws = api.client().await;
    let project = project(&mut ws).await;
    add_org_token(&mut ws, "org", ORG_TOKEN).await;

    let failed = ws.ask(create(2, &project)).await;
    assert_ne!(failed["type"], "worktree_created", "{failed}");
    assert_eq!(failed["reason"], "git_failed", "{failed}");
    assert!(d.state.task_tokens().held().is_empty());
    assert!(
        !git_tokens(&s.forge).iter().any(|t| t == ORG_TOKEN),
        "the token never went to a daemon that cannot hold it"
    );
}
