//! US1 and US4 across real daemons: rows of every daemon, qualified refs, scope (T015).

use serde_json::json;

use crate::support::Orchestrator;
use crate::{Peer, PROJECT};

fn refs(answer: &serde_json::Value) -> Vec<String> {
    let rows = answer["sessions"].as_array().cloned().unwrap_or_default();
    rows.iter()
        .map(|r| r["ref"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn list_sessions_merges_the_rows_of_every_daemon_and_reads_a_qualified_ref() {
    let orchestrator = Orchestrator::start().await;
    let a = Peer::start(&orchestrator, "alpha", PROJECT, 1).await;
    let b = Peer::start(&orchestrator, "beta", PROJECT, 2).await;
    let other = Peer::start(&orchestrator, "gamma", "/tmp/mcp-peer-other-project", 3).await;
    let listed = a.call("list_sessions", json!({})).await;
    let found = refs(&listed);
    assert_eq!(found.len(), 2, "{listed}");
    assert!(found.iter().any(|r| r.starts_with("alpha:")), "{found:?}");
    let remote = found
        .iter()
        .find(|r| r.starts_with("beta:"))
        .expect("beta's row");
    assert!(
        !found.iter().any(|r| r.starts_with("gamma:")),
        "another project leaked"
    );
    let _ = (&b, &other);
    // The qualified ref goes back unchanged.
    let got = a.call("get_session", json!({ "session": remote })).await;
    assert!(got.to_string().contains(&b.session.0.to_string()), "{got}");
    // A daemon that is not of the project, and an unknown one, are `not_found`.
    let denied = a
        .call_err(
            "get_session",
            json!({ "session": format!("gamma:{}", other.session.0) }),
        )
        .await;
    assert!(denied.to_string().contains("not_found"), "{denied}");
    let unknown = a
        .call_err(
            "get_session",
            json!({ "session": format!("nowhere:{}", b.session.0) }),
        )
        .await;
    assert!(unknown.to_string().contains("not_found"), "{unknown}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_offline_daemon_is_named_in_unreachable() {
    let orchestrator = Orchestrator::start().await;
    let a = Peer::start(&orchestrator, "alpha", PROJECT, 1).await;
    let b = Peer::start(&orchestrator, "beta", PROJECT, 2).await;
    b.daemon.drop_link();
    // A drop is silence: beta lists offline once the liveness deadline passes.
    orchestrator
        .clock
        .advance(micold_core::protocol::keepalive::LIVENESS_DEADLINE);
    crate::support::record_when(&orchestrator, "beta", |r| r["health"] == "offline").await;
    let listed = a.call("list_sessions", json!({})).await;
    let text = listed.to_string();
    assert!(
        text.contains("unreachable") && text.contains("beta") && text.contains("offline"),
        "{text}"
    );
}
