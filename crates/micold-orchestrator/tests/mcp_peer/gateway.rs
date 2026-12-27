//! The gateway and FR-009 (T013): none without an orchestrator, tools answer as today.

use std::sync::Arc;

use micold_core::sessions::session::{AiCli, TerminalMode};
use serde_json::json;

use crate::mcp;
use crate::PROJECT;

#[tokio::test(flavor = "multi_thread")]
async fn without_an_orchestrator_the_rows_stay_unqualified() {
    let store = tempfile::tempdir().unwrap();
    let session = mcp::sid(7);
    let state = mcp::state_over(
        vec![(
            PROJECT.into(),
            false,
            vec![mcp::session(
                session,
                None,
                TerminalMode::Regular,
                AiCli::ClaudeCode,
            )],
        )],
        store.path(),
    );
    assert!(state.peer_gateway().is_none());
    let addr = mcp::serve_tool_server(&state, store.path().join("bind")).await;
    let bearer = mcp::full_view_credential(&state, session);
    let listed = mcp::call_ok(addr, &bearer, "list_sessions", json!({}))
        .await
        .to_string();
    assert!(
        !listed.contains("unreachable") && !listed.contains("\"daemon\""),
        "{listed}"
    );
    let _ = Arc::clone(&state);
}
