//! Spec 2416 (M3 of #2286): role rows over the real tool server. A session stored without a role
//! is a worker; with a row set to `block` under `[session.role_rules]` the call is refused by
//! policy with the row's code and nothing is created; with no setting the row only warns and the
//! call goes through.

use serde_json::json;

use crate::mcp_support::log;

use super::mcp_depth_limit::{set_session_config, Fixture, DEFAULT, IN_A};

pub(crate) fn block(rows: &[&str]) -> String {
    let lines: String = rows.iter().map(|r| format!("{r} = \"block\"\n")).collect();
    format!("[session.role_rules]\n{lines}")
}

fn assert_refused(error: &serde_json::Value, code: &str) {
    assert_eq!(error["category"], "refused_by_policy", "{error}");
    let message = error["message"].as_str().unwrap_or_default();
    assert!(message.starts_with(&format!("{code}: ")), "{error}");
    // Spec 2448: the code and what to do next are fields of their own.
    assert_eq!(error["code"], code, "{error}");
    assert!(
        !error["next"].as_str().unwrap_or_default().is_empty(),
        "{error}"
    );
}

#[tokio::test]
async fn a_blocked_worker_row_refuses_create_worktree_and_create_session() {
    let f = Fixture::unconfigured().await;
    set_session_config(
        &f.state,
        &block(&["worker_create_worktree", "worker_create_session"]),
    );
    let error = f.refused(IN_A, "w1", json!({})).await;
    assert_refused(&error, "worker_create_worktree");
    f.assert_nothing_of("w1");
    let error = f
        .err(DEFAULT, "create_session", json!({"worktree": "default"}))
        .await;
    assert_refused(&error, "worker_create_session");
}

#[tokio::test]
async fn a_parent_passed_by_an_agent_is_refused_when_its_row_blocks() {
    let f = Fixture::unconfigured().await;
    set_session_config(&f.state, &block(&["agent_parent"]));
    let error = f.refused(DEFAULT, "w2", json!({"parent": "default"})).await;
    assert_refused(&error, "agent_parent");
    f.assert_nothing_of("w2");
}

#[tokio::test]
async fn a_row_in_warn_mode_lets_the_call_through_and_logs_the_row() {
    let log = log();
    let f = Fixture::new(None).await;
    f.create(DEFAULT, "w3", json!({"parent": "default"})).await;
    let text = String::from_utf8_lossy(&log.lock().unwrap()).to_string();
    assert!(
        text.lines()
            .any(|l| l.contains("role rule in warn mode") && l.contains("agent_parent")),
        "{text}"
    );
}
