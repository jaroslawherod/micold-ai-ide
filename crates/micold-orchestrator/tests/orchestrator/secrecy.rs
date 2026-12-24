//! T036, the orchestrator's place (#2816, FR-017, research R10 item 4): a stored GitHub token's
//! value in what a session sends the orchestrator, or in an audit detail, is not kept.
// unix-only: the fixtures run `git` and the POSIX stand-in CLI.
#![cfg(unix)]

use std::sync::Arc;

use micold_core::access::audit::{AuditStore, NewAuditEntry};
use micold_core::fleet::record::TenantId;
use micold_core::platform::protocol::messages::SecretText;
use micold_orchestrator::access::audit_store::SqlAuditStore;
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::trackers::tokens::TokenService;
use serde_json::json;

use crate::access_start::{coordinator_of_a_ready_project, PROJECT, SESSION};
use crate::support::TestClock;
use crate::ws_clone_token::{daemon_with_room, stand, ORG_TOKEN};
use crate::ws_support::{fast, Api};

#[tokio::test(flavor = "multi_thread")]
async fn a_token_in_a_coordinators_call_is_masked_before_it_is_kept() {
    let s = stand();
    crate::ws_session_token::with_origin(s.home.path(), crate::access_start::URL);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon_with_room(&api, &s).await;
    coordinator_of_a_ready_project(&api, PROJECT).await;
    let gateway = d.state.peer_gateway().expect("a linked daemon");
    let call = |tool: &str, args: serde_json::Value| {
        gateway.coordinator_call(SESSION.to_owned(), tool.to_owned(), args.to_string())
    };
    let brief = format!("push with {ORG_TOKEN}, then report");
    let made = call(
        "enqueue_task",
        json!({"project":PROJECT,"title":format!("use {ORG_TOKEN}"),"brief":brief}),
    )
    .await
    .unwrap();
    assert!(!made.contains(ORG_TOKEN), "in the answer");
    let queue = call("list_queue", json!({})).await.unwrap();
    assert!(queue.contains("use ****"), "{queue}");
    assert!(!queue.contains(ORG_TOKEN), "in the queue");

    // Nothing the database keeps holds it; its own file, beside the database, does.
    let kept = crate::ws_upstreams::walk(api.orchestrator.dir.path());
    let holding: Vec<_> = kept
        .iter()
        .filter(|file| {
            let bytes = std::fs::read(file).unwrap_or_default();
            bytes
                .windows(ORG_TOKEN.len())
                .any(|w| w == ORG_TOKEN.as_bytes())
        })
        .collect();
    assert_eq!(holding.len(), 1, "{holding:?}");
    assert!(holding[0].to_string_lossy().contains("github-tokens"));
}

#[test]
fn a_token_in_an_audit_detail_is_masked_whoever_writes_it() {
    let dir = tempfile::tempdir().unwrap();
    let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
    let service = TokenService::open(Arc::clone(&handle), dir.path(), TestClock::new(1)).unwrap();
    let audit = SqlAuditStore::new(handle, TenantId::default());
    let append = || {
        let detail = format!("asked with {ORG_TOKEN}: refused");
        let entry = NewAuditEntry::new(1, "someone", "issue.created", ORG_TOKEN, &detail).unwrap();
        audit.append(&entry).unwrap()
    };
    assert!(
        append().detail.contains(ORG_TOKEN),
        "not a stored token yet"
    );
    service
        .add("client:owner", "org", &SecretText::new(ORG_TOKEN), None)
        .unwrap();
    let stored = append();
    assert_eq!(
        stored.detail,
        format!("asked with {}: refused", "*".repeat(ORG_TOKEN.len()))
    );
    assert_eq!(stored.target, "*".repeat(ORG_TOKEN.len()));
}
