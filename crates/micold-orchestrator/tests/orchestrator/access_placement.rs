//! Where a coordinator's worker may go (#2816 T018; FR-022): a daemon of another version cannot take
//! a token per task, so it is not offered, gets no order and no token, and the refusal is
//! placement's own. The placement by author is in `access_gate.rs`, the actor in `access_start.rs`.
// unix-only: the fixtures run `git`, a task socket and the POSIX stand-in CLI.
#![cfg(unix)]

use micold_core::coordination::work_order::CAP_DAEMON_FACTS;
use micold_core::workspaces::project_identity::ProjectIdentity;
use serde_json::{json, Value};

use crate::access_start::{coordinator_of_a_ready_project, PROJECT, SESSION, URL};
use crate::structured::fake_stream_cli;
use crate::support::{announcement, FakeDaemon};
use crate::ws_clone_token::{daemon, daemon_with_room, stand};
use crate::ws_session_token::with_origin;
use crate::ws_support::{fast, Api};

#[tokio::test(flavor = "multi_thread")]
async fn an_older_daemon_is_offered_no_work_and_handed_nothing() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), URL);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, true).await;
    coordinator_of_a_ready_project(&api, PROJECT).await;

    let gateway = d.state.peer_gateway().expect("a linked daemon");
    let call = |tool: &str, args: Value| {
        gateway.coordinator_call(SESSION.to_owned(), tool.to_owned(), args.to_string())
    };
    let asked = call("start_capacity", json!({ "project": PROJECT })).await;
    let room: Value = serde_json::from_str(&asked.unwrap()).unwrap();
    assert_eq!(room["admit"], false, "{room}");
    assert_eq!(room["reason"], "no_capacity", "{room}");
    let args = json!({"project":PROJECT,"branch":"feat"});
    let refused = call("create_worktree", args).await.unwrap_err();
    // The project has all it needs: nothing is said to be missing.
    assert_eq!(refused.code, "no_capacity", "{}", refused.message);
    assert_eq!(refused.access, None);

    assert!(d.state.task_tokens().held().is_empty());
    let audit = crate::ws_upstreams::audit_rows(api.orchestrator.dir.path());
    assert!(audit.iter().all(|r| r.action != "token.handed"));
    let branches = std::process::Command::new("git")
        .current_dir(s.home.path())
        .args(["branch", "--list", "feat"])
        .output()
        .unwrap();
    assert!(branches.stdout.is_empty(), "a refused start made a branch");
}

/// #2816: a daemon that holds the project and has not reported yet (the orchestrator restarted) may
/// have an author, so the start is not refused for one; it finds no room until the report.
#[tokio::test(flavor = "multi_thread")]
async fn the_author_is_not_missing_while_a_daemon_has_not_reported() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), URL);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon_with_room(&api, &s).await;
    coordinator_of_a_ready_project(&api, PROJECT).await;
    let mut ws = api.client().await;
    let saved = ws
        .ask(
            json!({"id":9,"type":"update_project","project":PROJECT,"patch":{
            "repository_url":URL,"git_identity":null}}),
        )
        .await;
    assert_eq!(saved["type"], "project_registry", "{saved}");

    let gateway = d.state.peer_gateway().expect("a linked daemon");
    let room = || async {
        let args = json!({ "project": PROJECT }).to_string();
        let asked = gateway.coordinator_call(SESSION.to_owned(), "start_capacity".to_owned(), args);
        serde_json::from_str::<Value>(&asked.await.unwrap()).unwrap()
    };
    // The one daemon has reported, and has none.
    let mut first = Value::Null;
    for _ in 0..200 {
        first = room().await;
        if first["reason"] == "access_missing" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(first["access"]["author"], "missing", "{first}");

    let mut silent = announcement("d2");
    silent.capabilities.insert(CAP_DAEMON_FACTS.to_owned());
    silent.project_identities = vec![ProjectIdentity::from_remote_url(URL).unwrap()];
    let _silent = FakeDaemon::link(&api.orchestrator, &silent).await;
    let answer = room().await;
    assert_eq!(answer["reason"], "no_capacity", "{answer}");
    assert_eq!(answer["access"]["author"], "not_verified", "{answer}");
}
