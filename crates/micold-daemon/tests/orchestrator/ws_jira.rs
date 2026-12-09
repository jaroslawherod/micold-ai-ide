//! #2061 M4c3: the web's Jira ticket list, read on the owning daemon with its own stored token and
//! relayed by the orchestrator. The web never sends or sees the token.

use std::path::Path;
use std::sync::Arc;

use micold_core::github::{Issue, IssueLoadError, IssuePage};
use micold_core::jira::{FakeJiraSource, JiraConnection};
use micold_core::settings::{JiraChange, JiraConnectionChange};
use micold_daemon::state::DaemonState;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::ws_session_control::project_and_root;
use crate::ws_support::{Api, Ws};

const TOKEN: &str = "s3cret-token";

fn ticket(number: u64, title: &str) -> Issue {
    Issue::jira(
        &format!("ABC-{number}"),
        number,
        title.into(),
        vec!["bug".into()],
        "2026-12-01T10:00:00.000+0000".into(),
    )
    .with_type_name("Bug")
    .reported_by("Ada")
}

/// How the linked daemon is set up.
struct Setup {
    enabled: bool,
    connected: bool,
    token: Option<&'static str>,
}

const READY: Setup = Setup {
    enabled: true,
    connected: true,
    token: Some(TOKEN),
};

/// A project linked as daemon `d1`, reading Jira through `source`, with token files in `tokens`.
async fn linked(
    dir: &Path,
    tokens: &Path,
    source: Arc<FakeJiraSource>,
    setup: Setup,
) -> (Api, crate::linked_daemon::Daemon) {
    let api = Api::start().await;
    let daemon = linked_on(&api, dir, tokens, source, setup).await;
    (api, daemon)
}

/// [`linked`] on an orchestrator already started.
async fn linked_on(
    api: &Api,
    dir: &Path,
    tokens: &Path,
    source: Arc<FakeJiraSource>,
    setup: Setup,
) -> crate::linked_daemon::Daemon {
    if let Some(token) = setup.token {
        std::fs::write(micold_core::store::jira_token_path(tokens, dir), token).unwrap();
    }
    let tokens = tokens.to_owned();
    let project = dir.to_owned();
    api.daemon_with("d1", catalog(dir, vec![]), move |state: &DaemonState| {
        state.set_jira_enabled(setup.enabled).unwrap();
        if setup.connected {
            let connection =
                JiraConnection::parse("https://acme.atlassian.net", "ABC", "ada@acme.io").unwrap();
            state
                .set_jira_connection(&JiraConnectionChange {
                    project: micold_core::jira::connection_key(&project),
                    change: JiraChange::Upsert(connection),
                })
                .unwrap();
        }
        state.set_jira_reads(source, tokens);
    })
    .await
}

async fn ask(ws: &mut Ws, id: u64, project: &str, extra: Value) -> Value {
    let mut request = json!({"id":id,"type":"list_tickets","daemon":"d1","project":project});
    if let (Some(request), Some(extra)) = (request.as_object_mut(), extra.as_object()) {
        request.extend(extra.clone());
    }
    ws.ask(request).await
}

#[tokio::test(flavor = "multi_thread")]
async fn tickets_are_listed_and_searched_with_the_daemons_own_token() {
    let dir = tempfile::tempdir().unwrap();
    let tokens = tempfile::tempdir().unwrap();
    let source = Arc::new(
        FakeJiraSource::new()
            .with_page(IssuePage {
                issues: vec![ticket(7, "Login fails"), ticket(3, "Slow start")],
                total_open: 2,
                next_cursor: None,
            })
            .with_search(Ok(vec![ticket(7, "Login fails")])),
    );
    let (api, _daemon) = linked(dir.path(), tokens.path(), Arc::clone(&source), READY).await;
    let mut ws = api.client().await;
    let (project, _root) = project_and_root(&mut ws).await;

    let listed = ask(&mut ws, 1, &project, json!({})).await;
    assert_eq!(listed["type"], "tickets", "{listed}");
    assert_eq!(listed["total_open"], 2, "{listed}");
    assert_eq!(listed["complete"], true, "{listed}");
    assert_eq!(
        listed["tickets"][0],
        json!({"key":"ABC-7","number":7,"title":"Login fails","labels":["bug"],
               "updated_at":"2026-12-01T10:00:00.000+0000","author":"Ada","type_name":"Bug"}),
        "{listed}"
    );
    assert!(!listed.to_string().contains(TOKEN), "{listed}");

    let searched = ask(&mut ws, 2, &project, json!({"search":" login "})).await;
    assert_eq!(searched["type"], "tickets", "{searched}");
    assert_eq!(searched["complete"], false, "{searched}");
    assert_eq!(
        searched["tickets"].as_array().map(Vec::len),
        Some(1),
        "{searched}"
    );
    assert_eq!(source.search_calls(), vec!["login".to_owned()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn each_way_jira_cannot_be_read_is_refused_with_its_reason() {
    let cases = [
        (
            Setup {
                enabled: false,
                ..READY
            },
            None,
            "jira_disabled",
        ),
        (
            Setup {
                connected: false,
                ..READY
            },
            None,
            "not_connected",
        ),
        (
            Setup {
                token: None,
                ..READY
            },
            None,
            "no_token",
        ),
        (
            READY,
            Some(IssueLoadError::CredentialsRefused),
            "credentials_refused",
        ),
        (
            READY,
            Some(IssueLoadError::Unreachable("dns".into())),
            "offline",
        ),
    ];
    for (setup, error, reason) in cases {
        let dir = tempfile::tempdir().unwrap();
        let tokens = tempfile::tempdir().unwrap();
        let source = match error {
            Some(error) => FakeJiraSource::new().with_error(error),
            None => FakeJiraSource::new(),
        };
        let (api, _daemon) = linked(dir.path(), tokens.path(), Arc::new(source), setup).await;
        let mut ws = api.client().await;
        let (project, _root) = project_and_root(&mut ws).await;
        let refused = ask(&mut ws, 1, &project, json!({})).await;
        assert_eq!(refused["reason"], reason, "{refused}");
        assert!(!refused.to_string().contains(TOKEN), "{refused}");
    }
}

/// #2279: the Jira settings saved in the registry reach the daemon before a ticket list, which is
/// asked before any work order exists; a work order was the only way they got there.
#[tokio::test(flavor = "multi_thread")]
async fn the_registrys_jira_settings_reach_the_daemon_before_a_ticket_list() {
    let dir = tempfile::tempdir().unwrap();
    let tokens = tempfile::tempdir().unwrap();
    let source = Arc::new(FakeJiraSource::new().with_page(IssuePage {
        issues: vec![ticket(7, "Login fails")],
        total_open: 1,
        next_cursor: None,
    }));
    for args in [
        &["init", "-q"][..],
        &["remote", "add", "origin", "https://github.com/acme/app.git"],
    ] {
        let status = std::process::Command::new("git")
            .args(args)
            .current_dir(dir.path())
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }
    let api = Api::start_with_tokens(crate::ws_support::fast(), |_, _| {}).await;
    let _daemon = linked_on(
        &api,
        dir.path(),
        tokens.path(),
        source,
        Setup {
            connected: false,
            ..READY
        },
    )
    .await;
    let mut ws = api.client().await;
    let reply = ws.ask(json!({"id":90,"type":"subscribe"})).await;
    let project = reply["snapshot"]["projects"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let identity = "remote:github.com/acme/app";

    let before = ask(&mut ws, 1, &project, json!({})).await;
    assert_eq!(before["reason"], "not_connected", "{before}");

    let jira = json!({"connection":{"site":"https://acme.atlassian.net","project_key":"ABC",
        "email":"ada@acme.io"}});
    let saved = ws
        .ask(json!({"id":2,"type":"update_project","project":identity,"patch":{"jira":jira}}))
        .await;
    assert_eq!(saved["type"], "project_registry", "{saved}");

    let listed = ask(&mut ws, 3, &project, json!({})).await;
    assert_eq!(listed["type"], "tickets", "{listed}");
    assert_eq!(listed["tickets"][0]["key"], "ABC-7", "{listed}");
}
