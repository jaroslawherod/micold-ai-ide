//! Where a coordinator's worker may go (#2816 T018; FR-022): a daemon of another version cannot take
//! a token per task, so it is not offered, gets no order and no token, and the refusal is
//! placement's own. The placement by author is in `access_gate.rs`, the actor in `access_start.rs`.
// unix-only: the fixtures run `git`, a task socket and the POSIX stand-in CLI.
#![cfg(unix)]

use serde_json::{json, Value};

use crate::access_start::{coordinator_of_a_ready_project, PROJECT, SESSION, URL};
use crate::structured::fake_stream_cli;
use crate::ws_clone_token::{daemon, stand};
use crate::ws_session_token::with_origin;
use crate::ws_support::{fast, Api};

#[tokio::test(flavor = "multi_thread")]
async fn an_older_daemon_is_offered_no_work_and_handed_nothing() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), URL);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, true).await;
    coordinator_of_a_ready_project(&api).await;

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
