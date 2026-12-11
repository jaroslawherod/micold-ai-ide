//! #1734 (T002): the audit harness of the feature and the actor of an entry. A listener with an
//! audit store in its options, `fail(true)` switchable as in `ws_users.rs`; a signed-in user's
//! entry names the user id, not its role.

use std::sync::Arc;

use micold_core::orchestrator::{AuditStore, MemoryAuditStore, Role, TenantId};
use micold_daemon::orchestrator::db::{SqlAuditStore, StoreHandle};
use micold_daemon::orchestrator::ws::ApiOptions;
use serde_json::json;

use crate::ws_support::{authed, Api};

/// Options for a listener signing in as `role`, with an in-memory audit store in
/// [`ApiOptions::audit`]; the store is returned to read it or make it fail.
pub fn audited(role: Role) -> (ApiOptions, Arc<MemoryAuditStore>) {
    let audit = Arc::new(MemoryAuditStore::new(TenantId::default()));
    let options = ApiOptions {
        audit: Some(Arc::clone(&audit) as Arc<dyn AuditStore>),
        ..authed(role)
    };
    (options, audit)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_signed_in_users_entry_names_the_user_id() {
    let (options, _audit) = audited(Role::Owner);
    let api = Api::start_with_tokens(options, |_, _| {}).await;
    let mut ws = api.client().await;
    let reply = ws
        .ask(json!({"id":1,"type":"add_github_token","name":"acme","value":"github_pat_AAA111"}))
        .await;
    assert_eq!(reply["type"], "github_token_list", "{reply}");
    let data = api.stop().await;
    let path = data.path().to_path_buf();
    let rows = std::thread::spawn(move || {
        let db = StoreHandle::open_sqlite(&path).unwrap();
        SqlAuditStore::new(db, TenantId::default())
            .recent(10, None)
            .unwrap()
    })
    .join()
    .unwrap();
    let added = rows.iter().find(|r| r.action == "token.added").unwrap();
    assert_eq!(added.actor, "test-user", "{added:?}");
}
