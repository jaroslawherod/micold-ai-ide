//! #2175 M16 T112a/T115a (FR-039, FR-041, FR-042, SC-018, SC-019): a daemon holds a work order's
//! upstream credentials per task in memory, hands the session only an address and a relay token,
//! and drops them with the task; a lease sweep and the `UpstreamUpdate`/`UpstreamRevoke` paths
//! change what a held credential answers.

use std::sync::Arc;

use micold_core::access::scoped_credential::SecretToken;
use micold_core::access::upstream_credentials::{
    UpstreamAuth, UpstreamCredential, UpstreamGrant, UpstreamName, UpstreamUrl,
};
use micold_core::coordination::work_order::TaskId;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;

const SECRET: &str = "HELD-VALUE-PROBE-2175";

fn grant(name: &str) -> UpstreamGrant {
    UpstreamGrant {
        credential: UpstreamCredential {
            name: UpstreamName::parse(name).unwrap(),
            url: UpstreamUrl::parse("http://127.0.0.1:9/mcp").unwrap(),
            auth: UpstreamAuth::header("X-Api-Key", None).unwrap(),
        },
        value: SecretToken::new(SECRET),
    }
}

fn begin(state: &DaemonState, task: &TaskId, dir: &std::path::Path, grants: &[UpstreamGrant]) {
    state
        .begin_session_task(task, "remote:github.com/a/b", None, &[], grants, None, dir)
        .unwrap();
}

#[test]
fn a_task_holds_entries_of_a_token_and_a_name_never_the_value() {
    let dir = tempfile::tempdir().unwrap();
    let state = DaemonState::new(Catalog::ephemeral());
    let task = TaskId::new("t1");
    begin(
        &state,
        &task,
        dir.path(),
        &[grant("metrics"), grant("docs")],
    );
    let entries = state.task_tokens().upstreams().entries_of(&task);
    let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["docs", "metrics"]);
    for e in &entries {
        assert!(!e.token.contains(SECRET), "the token is not the value");
        assert!(e.token.len() >= 64, "unguessable: {}", e.token.len());
    }
    let rows = format!("{:?}", state.task_tokens().upstreams().rows());
    assert!(!rows.contains(SECRET), "{rows}");
    assert_ne!(entries[0].token, entries[1].token);
}

#[test]
fn ending_the_task_drops_its_upstream_tokens() {
    let dir = tempfile::tempdir().unwrap();
    let state = DaemonState::new(Catalog::ephemeral());
    let task = TaskId::new("t1");
    begin(&state, &task, dir.path(), &[grant("metrics")]);
    assert_eq!(state.task_tokens().upstreams().rows().len(), 1);
    state.end_task(&task);
    assert!(state.task_tokens().upstreams().rows().is_empty());
    assert!(state.task_tokens().upstreams().entries_of(&task).is_empty());
}

#[test]
fn a_second_order_for_the_same_task_keeps_the_tokens_of_what_it_still_holds() {
    let dir = tempfile::tempdir().unwrap();
    let state = DaemonState::new(Catalog::ephemeral());
    let task = TaskId::new("t1");
    begin(&state, &task, dir.path(), &[grant("metrics")]);
    let first = state.task_tokens().upstreams().entries_of(&task);
    begin(
        &state,
        &task,
        dir.path(),
        &[grant("metrics"), grant("docs")],
    );
    let second = state.task_tokens().upstreams().entries_of(&task);
    assert_eq!(second.len(), 2);
    let metrics = |e: &[micold_daemon::access::mcp_relay::RelayEntry]| {
        e.iter()
            .find(|e| e.name.as_str() == "metrics")
            .unwrap()
            .token
            .clone()
    };
    assert_eq!(
        metrics(&first),
        metrics(&second),
        "a bound session keeps working"
    );
    begin(&state, &task, dir.path(), &[grant("docs")]);
    assert_eq!(state.task_tokens().upstreams().entries_of(&task).len(), 1);
}

#[test]
fn an_order_without_upstreams_holds_none() {
    let dir = tempfile::tempdir().unwrap();
    let state = DaemonState::new(Catalog::ephemeral());
    let task = TaskId::new("t1");
    begin(&state, &task, dir.path(), &[]);
    assert!(state.task_tokens().upstreams().entries_of(&task).is_empty());
    assert!(state.task_tokens().upstreams().rows().is_empty());
}

#[test]
fn update_and_revoke_reach_only_the_named_upstream_of_the_named_tasks() {
    let dir = tempfile::tempdir().unwrap();
    let state = DaemonState::new(Catalog::ephemeral());
    let up = Arc::clone(state.task_tokens().upstreams());
    let (a, b) = (TaskId::new("a"), TaskId::new("b"));
    begin(&state, &a, dir.path(), &[grant("metrics"), grant("docs")]);
    let other = tempfile::tempdir().unwrap();
    begin(&state, &b, other.path(), &[grant("metrics")]);
    up.revoke("metrics", std::slice::from_ref(&a));
    up.update("docs", &SecretToken::new("new"), std::slice::from_ref(&a));
    // Tokens stay: the holding is still there, only the value of `metrics` for `a` is gone.
    assert_eq!(up.entries_of(&a).len(), 2);
    assert_eq!(up.entries_of(&b).len(), 1);
    state.task_tokens().renew();
    assert_eq!(up.rows().len(), 3, "renewal keeps every holding");
}
