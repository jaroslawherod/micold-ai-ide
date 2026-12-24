//! The orchestrator's relay (T009): candidates by identity, the caller's own daemon left out.
//! Exercised through the tools in `reads.rs`; here, the caller's daemon is never asked.

use serde_json::json;

use crate::support::Orchestrator;
use crate::{Peer, PROJECT};

#[tokio::test(flavor = "multi_thread")]
async fn a_lone_daemon_lists_only_itself_and_no_daemon_is_unreachable() {
    let orchestrator = Orchestrator::start().await;
    let a = Peer::start(&orchestrator, "alpha", PROJECT, 1).await;
    let listed = a.call("list_sessions", json!({})).await.to_string();
    assert!(listed.contains("alpha:"), "{listed}");
    assert!(listed.contains("unreachable"), "{listed}");
    assert!(!listed.contains("beta"), "{listed}");
}
