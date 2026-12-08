//! #2126 M8 T062, T066 (US8, FR-023, FR-026): over `/api/ws`, an edit of a project's Jira
//! settings is stored in the registry, rides the next work order for the project, and the daemon
//! applies it once the order is held; settings the daemon would refuse are refused and nothing changes.
// unix-only: the fixtures run `git` on temporary repositories.
#![cfg(unix)]

use std::path::PathBuf;

use micold_core::jira::{connection_key, JiraConnection};
use serde_json::{json, Value};

use crate::history::catalog;
use crate::mcp::{git, init_repo};
use crate::ws_support::{fast, Api, Ws};

const APP: &str = "remote:github.com/acme-org/app";

fn create(id: u64, project: &str, branch: &str) -> Value {
    json!({"id":id,"type":"create_worktree","daemon":"d1","project":project,
        "branch":branch,"from":"new"})
}

async fn project_id(ws: &mut Ws) -> String {
    let reply = ws.ask(json!({"id":1,"type":"subscribe"})).await;
    reply["snapshot"]["projects"][0]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("no project: {reply}"))
        .to_owned()
}

fn app_row(reply: &Value) -> Value {
    reply["projects"]
        .as_array()
        .and_then(|rows| rows.iter().find(|p| p["identity"] == APP).cloned())
        .unwrap_or_else(|| panic!("no {APP}: {reply}"))
}

fn jira_patch(id: u64, jira: &Value) -> Value {
    json!({"id":id,"type":"update_project","project":APP,"patch":{"jira":jira}})
}

#[tokio::test(flavor = "multi_thread")]
async fn a_jira_edit_reaches_the_next_work_order_and_the_daemon_applies_it() {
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
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let daemon = api.daemon("d1", catalog(repo.path(), vec![])).await;
    let path: PathBuf = daemon.state.welcome_payload().0.projects[0].path.clone();
    let mut ws = api.client().await;
    let project = project_id(&mut ws).await;

    // Stored in the daemon's own form (the site's origin), shown back as stored (US8-1).
    let edit = json!({"connection":{"site":"https://acme.atlassian.net/","project_key":"APP",
        "email":"dev@acme.test"},"base_url":"https://jira.acme.test"});
    let saved = ws.ask(jira_patch(2, &edit)).await;
    assert_eq!(saved["type"], "project_registry", "{saved}");
    assert_eq!(
        app_row(&saved)["jira"]["connection"]["site"],
        "https://acme.atlassian.net",
        "{saved}"
    );
    assert!(
        daemon.state.jira_connection(&path).is_none(),
        "nothing reaches the daemon before an order"
    );

    // The next order carries it and the daemon applies it once the order is held (US8-2).
    let made = ws.ask(create(3, &project, "fix-1")).await;
    assert_eq!(made["type"], "worktree_created", "{made}");
    let expected =
        JiraConnection::parse("https://acme.atlassian.net", "APP", "dev@acme.test").unwrap();
    assert_eq!(daemon.state.jira_connection(&path), Some(expected));
    let base_urls = |state: &micold_daemon::state::DaemonState| {
        state
            .welcome_payload()
            .1
            .jira_base_urls
            .get(&connection_key(&path))
            .cloned()
    };
    assert_eq!(
        base_urls(&daemon.state)
            .map(|u| u.as_str().to_owned())
            .as_deref(),
        Some("https://jira.acme.test")
    );

    // A second edit replaces both parts; the next order applies the change.
    let next = json!({"connection":{"site":"https://acme.atlassian.net","project_key":"NEXT",
        "email":"dev@acme.test"}});
    ws.ask(jira_patch(4, &next)).await;
    let again = ws.ask(create(5, &project, "fix-2")).await;
    assert_eq!(again["type"], "worktree_created", "{again}");
    let applied = daemon.state.jira_connection(&path).expect("connected");
    assert_eq!(applied.project_key.as_str(), "NEXT");
    assert_eq!(base_urls(&daemon.state), None, "the base URL was unset");

    // Settings the daemon would refuse are refused and nothing changes (FR-026).
    let bad = json!({"connection":{"site":"http://acme.atlassian.net","project_key":"APP",
        "email":"dev@acme.test"}});
    let refused = ws.ask(jira_patch(6, &bad)).await;
    assert_eq!(refused["type"], "error", "{refused}");
    let listed = ws.ask(json!({"id":7,"type":"list_project_registry"})).await;
    assert_eq!(
        app_row(&listed)["jira"]["connection"]["project_key"],
        "NEXT",
        "{listed}"
    );
}

/// The ticket list of a project whose Jira settings were saved in the registry and sent to no
/// daemon yet (the web's picker asks before any worktree order): the read carries them, so the
/// daemon needs no order first and answers with its own token, not `not_connected`.
#[tokio::test(flavor = "multi_thread")]
async fn tickets_are_listed_with_the_registrys_jira_settings_before_any_order() {
    use micold_core::github::{Issue, IssuePage};
    use micold_core::jira::FakeJiraSource;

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
    let tokens = tempfile::tempdir().unwrap();
    std::fs::write(
        micold_core::store::jira_token_path(tokens.path(), repo.path()),
        "s3cret",
    )
    .unwrap();
    let ticket = Issue::jira(
        "APP-7",
        7,
        "Login fails".into(),
        vec![],
        "2026-12-01T10:00:00.000+0000".into(),
    );
    let source = std::sync::Arc::new(FakeJiraSource::new().with_page(IssuePage {
        issues: vec![ticket],
        total_open: 1,
        next_cursor: None,
    }));
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let (dir, reads) = (tokens.path().to_owned(), source);
    let _daemon = api
        .daemon_with("d1", catalog(repo.path(), vec![]), move |state| {
            state.set_jira_enabled(true).unwrap();
            state.set_jira_reads(reads, dir);
        })
        .await;
    let mut ws = api.client().await;
    let project = project_id(&mut ws).await;
    let list = |id| json!({"id":id,"type":"list_tickets","daemon":"d1","project":project});

    let before = ws.ask(list(2)).await;
    assert!(before.to_string().contains("not_connected"), "{before}");

    let jira = json!({"connection":{"site":"https://acme.atlassian.net","project_key":"APP",
        "email":"dev@acme.test"}});
    ws.ask(jira_patch(3, &jira)).await;
    let after = ws.ask(list(4)).await;
    assert_eq!(after["type"], "tickets", "{after}");
    assert_eq!(after["tickets"][0]["key"], "APP-7", "{after}");
}
