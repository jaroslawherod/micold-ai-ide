//! #2061 M6c3 (T260, contracts/prompt-prefill-ws.md): over `/api/ws` the orchestrator renders a
//! daemon's default prompt template for a new worktree, from the template the daemon's `Welcome`
//! carries and the facts the worktree's name and branch carry, with the issue title the client
//! holds; the same rendering the daemon's MCP tools type (1161 FR-011).
// unix-only: the fixtures run `git` on temporary repositories.
#![cfg(unix)]

use serde_json::{json, Value};

use crate::history::catalog;
use crate::mcp::init_repo;
use crate::ws_session_control::project_and_root;
use crate::ws_support::{Api, Ws};

const TEMPLATE: &str = "Fix #{issue} {issue_title} on {branch} ({type}/{name}) {{ok}}";

/// The location of a new worktree on `branch`, created through the API.
async fn worktree(ws: &mut Ws, project: &str, branch: &str) -> String {
    let created = ws
        .ask(
            json!({"id":50,"type":"create_worktree","daemon":"d1","project":project,
            "branch":branch,"from":"new"}),
        )
        .await;
    created["location"]
        .as_str()
        .unwrap_or_else(|| panic!("a location: {created}"))
        .to_owned()
}

async fn render(ws: &mut Ws, project: &str, location: &str, title: Option<&str>) -> Value {
    let mut ask = json!({"id":60,"type":"render_prompt_template","daemon":"d1",
        "project":project,"location":location});
    if let Some(title) = title {
        ask["issue_title"] = json!(title);
    }
    ws.ask(ask).await
}

#[tokio::test(flavor = "multi_thread")]
async fn the_template_renders_against_the_new_worktree_and_its_issue_title() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;

    let none = render(&mut ws, &project, &root, None).await;
    assert_eq!(none["type"], "rendered_prompt", "{none}");
    assert!(none.get("text").is_none(), "no template, no text: {none}");

    let saved = ws
        .ask(json!({"id":2,"type":"update_settings","daemon":"d1",
            "default_prompt_template":TEMPLATE}))
        .await;
    assert_eq!(
        saved["settings"]["default_prompt_template"], TEMPLATE,
        "{saved}"
    );
    let location = worktree(&mut ws, &project, "fix/42_crash").await;
    let rendered = render(&mut ws, &project, &location, Some("Crash on save")).await;
    assert_eq!(
        rendered["text"], "Fix #42 Crash on save on fix/42_crash (fix/crash) {ok}",
        "{rendered}"
    );
    let untitled = render(&mut ws, &project, &location, None).await;
    assert_eq!(
        untitled["text"], "Fix #42  on fix/42_crash (fix/crash) {ok}",
        "{untitled}"
    );

    let unknown = render(&mut ws, &project, &format!("{project}#nope"), None).await;
    assert_eq!(unknown["type"], "error", "{unknown}");
    assert_eq!(unknown["code"], "not_found", "{unknown}");
}
