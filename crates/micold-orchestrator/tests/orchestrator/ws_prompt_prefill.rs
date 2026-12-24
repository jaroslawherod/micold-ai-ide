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
    render_with_body(ws, project, location, title, None).await
}

async fn render_with_body(
    ws: &mut Ws,
    project: &str,
    location: &str,
    title: Option<&str>,
    body: Option<&str>,
) -> Value {
    let mut ask = json!({"id":60,"type":"render_prompt_template","daemon":"d1",
        "project":project,"location":location});
    if let Some(title) = title {
        ask["issue_title"] = json!(title);
    }
    if let Some(body) = body {
        ask["issue_body"] = json!(body);
    }
    ws.ask(ask).await
}

/// #2198: the issue body the client holds reaches `facts.issue_body`; absent, it is empty.
#[tokio::test(flavor = "multi_thread")]
async fn the_issue_body_reaches_the_rendered_prompt() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, _) = project_and_root(&mut ws).await;
    ws.ask(json!({"id":2,"type":"update_settings","daemon":"d1",
        "default_prompt_template":"{issue_title}|{issue_body}"}))
        .await;
    let location = worktree(&mut ws, &project, "fix/42_crash").await;
    let with = render_with_body(&mut ws, &project, &location, Some("T"), Some("It crashes")).await;
    assert_eq!(with["text"], "T|It crashes", "{with}");
    let without = render(&mut ws, &project, &location, Some("T")).await;
    assert_eq!(without["text"], "T|", "{without}");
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

/// The web's whole delivery path: `create_session` with a `prompt` reaches the daemon as
/// `SessionCreate.first_prompt`, and a structured session gets it as its first user message.
#[tokio::test(flavor = "multi_thread")]
async fn a_created_sessions_prompt_reaches_its_cli() {
    crate::structured::fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let created = ws
        .ask(
            json!({"id":2,"type":"create_session","daemon":"d1","project":project,
            "location":root,"kind":{"provider":"claude_code"},"structured":true,
            "prompt":"Fix #42 first"}),
        )
        .await;
    assert_eq!(created["type"], "session_created", "{created}");
    let delivered = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while !crate::structured::stdin_lines(dir.path())
            .iter()
            .any(|l| l.contains("Fix #42 first"))
        {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(delivered.is_ok(), "the CLI never got the first prompt");
    let lines = crate::structured::stdin_lines(dir.path());
    assert!(
        lines[0].contains("Fix #42 first"),
        "the first message: {lines:?}"
    );
    assert_eq!(
        lines.iter().filter(|l| l.contains("Fix #42 first")).count(),
        1,
        "sent once: {lines:?}"
    );
}

/// A daemon one version behind reads `SessionCreate` without `first_prompt` and would type
/// nothing, so a prompt for it is refused and no session is made; without a prompt it still works.
#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_for_a_daemon_older_than_first_prompt_is_refused() {
    crate::structured::fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let _daemon = api.older_daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let refused = ws
        .ask(
            json!({"id":2,"type":"create_session","daemon":"d1","project":project,
            "location":root,"kind":{"provider":"claude_code"},"structured":true,
            "prompt":"Fix #42 first"}),
        )
        .await;
    assert_eq!(refused["type"], "error", "{refused}");
    assert_eq!(refused["code"], "refused", "{refused}");
    assert_eq!(refused["reason"], "daemon_outdated", "{refused}");
    let plain = ws
        .ask(
            json!({"id":3,"type":"create_session","daemon":"d1","project":project,
            "location":root,"kind":{"provider":"claude_code"},"structured":true}),
        )
        .await;
    assert_eq!(plain["type"], "session_created", "{plain}");
}
