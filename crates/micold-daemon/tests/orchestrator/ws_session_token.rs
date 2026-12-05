//! #2126 M6 (US2, FR-008, FR-009, FR-011; drift-M5b.md "left for M6"): sessions created over
//! `/api/ws` in two projects of one daemon, each project served by its own token. The orchestrator
//! hands each location's token to the daemon with a `location` work order before the session
//! starts; the daemon holds one task per location (a second session there joins it), each task's
//! socket answers its own project's token and never the other's, and the orchestrator sends
//! `EndTask` when the last session of a location ends: the daemon's lease alone never would.
// unix-only: the fixtures run `git`, task sockets and the POSIX stand-in CLI.
#![cfg(unix)]

use std::path::Path;
use std::time::Instant;

use micold_core::work_order::TaskId;
use micold_daemon::task_tokens::Answer;
use serde_json::{json, Value};

use crate::mcp::{git, init_repo};
use crate::structured::fake_stream_cli;
use crate::ws_clone_token::{add_org_token, daemon, stand, ORG_TOKEN};
use crate::ws_support::{fast, Api, Ws};

const ACME_TOKEN: &str = "fake-good-token-for-acme";

/// The id of the project whose identity contains `repo`.
async fn project_of(ws: &mut Ws, repo: &str) -> String {
    for _ in 0..100 {
        let reply = ws.ask(json!({"id":91,"type":"subscribe"})).await;
        let found = reply["snapshot"]["projects"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p["id"].as_str())
            .find(|id| id.contains(repo))
            .map(str::to_owned);
        if let Some(found) = found {
            return found;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("no project for {repo}");
}

fn create(id: u64, project: &str) -> Value {
    json!({"id":id,"type":"create_session","daemon":"d1","project":project,
        "location":format!("{project}#"),"kind":"terminal"})
}

fn end(id: u64, session: &str) -> Value {
    json!({"id":id,"type":"end_session","daemon":"d1","session":session})
}

async fn session(ws: &mut Ws, id: u64, project: &str) -> String {
    let created = ws.ask(create(id, project)).await;
    assert_eq!(created["type"], "session_created", "{created}");
    created["session"].as_str().unwrap().to_owned()
}

fn served(d: &crate::linked_daemon::Daemon, project: &str) -> Option<String> {
    match d.state.task_tokens().answer_at(
        &TaskId::for_location(&format!("{project}#")),
        Instant::now(),
    ) {
        Answer::Token(value) => Some(value.expose().to_owned()),
        Answer::Denied(_) => None,
    }
}

/// Waits until `done` holds: `EndTask` is sent after the reply to `end_session`.
async fn eventually(what: &str, done: impl Fn() -> bool) {
    crate::support::within(what, async {
        while !done() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await;
}

fn with_origin(repo: &Path, url: &str) {
    git(repo, &["remote", "add", "origin", url]);
}

#[tokio::test(flavor = "multi_thread")]
async fn sessions_in_two_projects_hold_their_own_tokens_until_the_last_one_ends() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let other = tempfile::tempdir().unwrap();
    init_repo(other.path());
    with_origin(other.path(), "https://github.com/acme/app.git");
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    let added = ws
        .ask(json!({"id":2,"type":"add_project","daemon":"d1",
            "path":other.path().to_str().unwrap()}))
        .await;
    assert_eq!(added["type"], "ok", "{added}");
    let (one, two) = (
        project_of(&mut ws, "max-speed/max-speed").await,
        project_of(&mut ws, "acme/app").await,
    );
    add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let acme = ws
        .ask(
            json!({"id":3,"type":"add_github_token","name":"acme","value":ACME_TOKEN,
            "owner":"acme"}),
        )
        .await;
    assert_eq!(acme["type"], "github_token_list", "{acme}");

    let first = session(&mut ws, 4, &one).await;
    let beside = session(&mut ws, 5, &one).await;
    let theirs = session(&mut ws, 6, &two).await;
    let held: Vec<(String, String)> = d
        .state
        .task_tokens()
        .held()
        .into_iter()
        .map(|r| (r.token_name, r.task_id.to_string()))
        .collect();
    assert_eq!(
        held,
        vec![
            ("acme".to_owned(), format!("location:{two}#")),
            ("org".to_owned(), format!("location:{one}#")),
        ],
        "one task per location, each with its own project's token"
    );
    assert_eq!(served(&d, &one).as_deref(), Some(ORG_TOKEN));
    assert_eq!(served(&d, &two).as_deref(), Some(ACME_TOKEN));

    // A session ends while another is still in the location: the task stays.
    assert_eq!(ws.ask(end(7, &first)).await["type"], "ok");
    assert_eq!(served(&d, &one).as_deref(), Some(ORG_TOKEN));
    // The last one there ends: the orchestrator ends the task.
    assert_eq!(ws.ask(end(8, &beside)).await["type"], "ok");
    eventually("the location's task ends", || served(&d, &one).is_none()).await;
    assert_eq!(served(&d, &two).as_deref(), Some(ACME_TOKEN));
    assert_eq!(ws.ask(end(9, &theirs)).await["type"], "ok");
    eventually("every task ends", || {
        d.state.task_tokens().held().is_empty()
    })
    .await;
    let left = std::fs::read_dir(d.state.task_tokens().dir()).map_or(0, Iterator::count);
    assert_eq!(left, 0, "no task socket directory is left");
}

/// A daemon that does not take task tokens gets no location order: its sessions start as before
/// and it holds nothing.
#[tokio::test(flavor = "multi_thread")]
async fn an_older_daemons_session_gets_no_token() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, true).await;
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let created = session(&mut ws, 4, &one).await;
    assert!(d.state.task_tokens().held().is_empty());
    assert_eq!(ws.ask(end(5, &created)).await["type"], "ok");
}

/// #2126 M6 (FR-017, SC-007, US5): the daemon's held tokens, as the client reads them: name,
/// project and task of each token held now, never a value; an empty list once the work ends; an
/// older daemon cannot report them.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "#2126 M6 T054: `get_held_tokens` is not served yet (see the ledger's Handover)"]
async fn a_daemons_held_tokens_match_its_holdings_and_carry_no_value() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), "https://github.com/max-speed/max-speed.git");
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    let one = project_of(&mut ws, "max-speed/max-speed").await;
    let ask = json!({"id":10,"type":"get_held_tokens","daemon":"d1"});
    let none = ws.ask(ask.clone()).await;
    assert_eq!(
        none,
        json!({"id":10,"type":"held_tokens","tokens":[]}),
        "{none}"
    );
    add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let created = session(&mut ws, 4, &one).await;

    let held = ws.ask(ask.clone()).await;
    let identity = one.split_once(':').map(|(_, i)| i).unwrap();
    assert_eq!(
        held["tokens"],
        json!([{"name":"org","project":identity,"task":format!("location:{one}#")}]),
        "{held}"
    );
    assert!(!held.to_string().contains(ORG_TOKEN), "{held}");
    let rows: Vec<String> = d
        .state
        .task_tokens()
        .held()
        .into_iter()
        .map(|r| r.token_name)
        .collect();
    assert_eq!(rows, ["org"], "the report matches the holdings");

    assert_eq!(ws.ask(end(5, &created)).await["type"], "ok");
    eventually("the task ends", || d.state.task_tokens().held().is_empty()).await;
    let after = ws.ask(ask).await;
    assert_eq!(after["tokens"], json!([]), "{after}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "#2126 M6 T054: `get_held_tokens` is not served yet (see the ledger's Handover)"]
async fn an_older_daemon_cannot_report_held_tokens() {
    let s = stand();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _d = daemon(&api, &s, true).await;
    let mut ws = api.client().await;
    let refused = ws
        .ask(json!({"id":10,"type":"get_held_tokens","daemon":"d1"}))
        .await;
    assert_eq!(refused["reason"], "unsupported", "{refused}");
}
