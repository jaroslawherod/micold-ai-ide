//! #2277 M3 T031 (US4, FR-016 to FR-018, FR-024, SC-006): over `/api/ws`, a project's default
//! prompt is stored in the registry, refused for the reasons the daemon-wide default is (and for
//! its length) with nothing stored, replaces the daemon-wide template when a new session is
//! prefilled, falls back to it once cleared, survives an orchestrator restart, and is changed only
//! by the users who may change the project's other settings.
// unix-only: the fixtures run `git` on temporary repositories.
#![cfg(unix)]

use std::sync::Arc;

use micold_core::access::auth::Role;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::mcp::{git, init_repo};
use crate::ws_support::{fast, Api, Ws};

const APP: &str = "remote:github.com/acme-org/app";
const DAEMON_TEMPLATE: &str = "Daemon says {issue_title}";
const PROJECT_PROMPT: &str = "Project says {issue_title} on {branch}";

fn repo() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    init_repo(repo.path());
    git(
        repo.path(),
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/acme-org/app.git",
        ],
    );
    repo
}

fn set(id: u64, prompt: Value) -> Value {
    json!({"id":id,"type":"update_project","project":APP,"patch":{"default_prompt":prompt}})
}

fn row(reply: &Value) -> Value {
    assert_eq!(reply["type"], "project_registry", "{reply}");
    reply["projects"]
        .as_array()
        .and_then(|rows| rows.iter().find(|p| p["identity"] == APP).cloned())
        .unwrap_or_else(|| panic!("no {APP}: {reply}"))
}

async fn stored(ws: &mut Ws, id: u64) -> Value {
    row(&ws
        .ask(json!({"id":id,"type":"list_project_registry"}))
        .await)
}

async fn project_id(ws: &mut Ws) -> String {
    let reply = ws.ask(json!({"id":1,"type":"subscribe"})).await;
    reply["snapshot"]["projects"][0]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("no project: {reply}"))
        .to_owned()
}

/// The prompt a new worktree of `project` on `branch` is prefilled with.
async fn prefilled(ws: &mut Ws, id: u64, project: &str, branch: &str) -> Option<String> {
    let created = ws
        .ask(
            json!({"id":id,"type":"create_worktree","daemon":"d1","project":project,
            "branch":branch,"from":"new"}),
        )
        .await;
    let location = created["location"]
        .as_str()
        .unwrap_or_else(|| panic!("a location: {created}"))
        .to_owned();
    let rendered = ws
        .ask(
            json!({"id":id + 1,"type":"render_prompt_template","daemon":"d1",
            "project":project,"location":location,"issue_title":"Crash"}),
        )
        .await;
    assert_eq!(rendered["type"], "rendered_prompt", "{rendered}");
    rendered["text"].as_str().map(str::to_owned)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_prompt_is_stored_replaces_the_daemons_and_falls_back_once_cleared() {
    let repo = repo();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _daemon = api.daemon("d1", catalog(repo.path(), vec![])).await;
    let mut ws = api.client().await;
    let project = project_id(&mut ws).await;
    ws.ask(json!({"id":2,"type":"update_settings","daemon":"d1",
        "default_prompt_template":DAEMON_TEMPLATE}))
        .await;

    // Nothing set: the daemon-wide default, and the limit is sent so the page can show it.
    let before = stored(&mut ws, 3).await;
    assert!(before.get("default_prompt").is_none(), "{before}");
    assert_eq!(before["default_prompt_max"], 8000, "{before}");
    assert_eq!(
        prefilled(&mut ws, 10, &project, "fix/1_a").await.as_deref(),
        Some("Daemon says Crash")
    );

    // Set: the project's prompt replaces the daemon's (D2), and is stored.
    let saved = row(&ws.ask(set(4, json!(PROJECT_PROMPT))).await);
    assert_eq!(saved["default_prompt"], PROJECT_PROMPT, "{saved}");
    assert_eq!(
        prefilled(&mut ws, 12, &project, "fix/2_b").await.as_deref(),
        Some("Project says Crash on fix/2_b")
    );

    // Cleared (null, and empty): the daemon-wide default again.
    for (id, clear) in [(5, Value::Null), (6, json!(""))] {
        ws.ask(set(id - 4 + 20, json!(PROJECT_PROMPT))).await;
        let cleared = row(&ws.ask(set(id, clear)).await);
        assert!(cleared.get("default_prompt").is_none(), "{cleared}");
        assert_eq!(
            prefilled(&mut ws, 30 + id * 2, &project, &format!("fix/{id}_c"))
                .await
                .as_deref(),
            Some("Daemon says Crash")
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_prompt_stores_nothing_and_gives_the_daemons_reason() {
    let repo = repo();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _daemon = api.daemon("d1", catalog(repo.path(), vec![])).await;
    let mut ws = api.client().await;
    ws.ask(set(1, json!("Keep {issue}"))).await;

    let unknown = ws.ask(set(2, json!("Fix {nope}"))).await;
    assert_eq!(unknown["code"], "refused", "{unknown}");
    assert_eq!(unknown["reason"], "unknown_placeholder", "{unknown}");
    assert!(
        unknown["message"]
            .as_str()
            .unwrap()
            .contains("Unknown placeholder {nope}"),
        "{unknown}"
    );
    let unbalanced = ws.ask(set(3, json!("a } b"))).await;
    assert_eq!(unbalanced["reason"], "unbalanced_brace", "{unbalanced}");
    assert!(
        unbalanced["message"]
            .as_str()
            .unwrap()
            .contains("Unbalanced brace"),
        "{unbalanced}"
    );
    let long = "x".repeat(8001);
    let too_long = ws.ask(set(4, json!(long))).await;
    assert_eq!(too_long["reason"], "too_long", "{too_long}");
    let at_limit = ws.ask(set(5, json!("y".repeat(8000)))).await;
    assert_eq!(row(&at_limit)["default_prompt"], "y".repeat(8000));

    ws.ask(set(6, json!("Keep {issue}"))).await;
    for (id, bad) in [(7, "{nope}"), (8, "}")] {
        ws.ask(set(id, json!(bad))).await;
    }
    let after = stored(&mut ws, 9).await;
    assert_eq!(
        after["default_prompt"], "Keep {issue}",
        "nothing stored: {after}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_prompt_survives_an_orchestrator_restart() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    ws.ask(set(1, json!(PROJECT_PROMPT))).await;
    drop(ws);
    let dir = api.stop().await;
    let api = Api::start_tokens_in(Arc::clone(&dir), fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    assert_eq!(stored(&mut ws, 2).await["default_prompt"], PROJECT_PROMPT);
    drop(ws);
    let dir = api.stop().await;
    let api = Api::start_tokens_in(dir, fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    assert_eq!(stored(&mut ws, 3).await["default_prompt"], PROJECT_PROMPT);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_an_owner_may_change_a_project_prompt() {
    for role in [Role::Viewer, Role::Operator] {
        let api = Api::start_with_tokens(
            ApiOptions {
                authenticator: Some(
                    micold_orchestrator::access::authn::StaticAuthenticator::new(role),
                ),
                ..fast()
            },
            |_, _| {},
        )
        .await;
        let mut ws = api.client().await;
        let reply = ws.ask(set(1, json!(PROJECT_PROMPT))).await;
        assert_eq!(reply["code"], "forbidden", "{role:?} {reply}");
    }
}
