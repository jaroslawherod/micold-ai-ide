//! ci-reads: no test files
//!
//! #2451 M12a (SC-005): over `/api/ws` an owner or operator creates a coordinator with a project
//! selection and replaces it, on the default SQLite store. Both survive a restart, are checked
//! against the project registry, audited once per change and refused for a viewer, and no daemon
//! link message or MCP tool carries either request.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use micold_core::access::audit::AuditStore;
use micold_core::access::auth::Role;
use micold_core::coordination::coordinator::CoordinatorRecord;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::CoordinatorStore;
use micold_orchestrator::access::audit_store::SqlAuditStore;
use micold_orchestrator::coordination::coordinators_store::SqlCoordinatorStore;
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};

use crate::ws_support::{authed, Api, Ws};

const A: &str = "remote:github.com/acme/a";
const B: &str = "remote:github.com/acme/b";
const C: &str = "remote:github.com/acme/c";

fn options(role: Role) -> ApiOptions {
    ApiOptions {
        poll: Duration::from_millis(50),
        ..authed(role)
    }
}

async fn start(role: Role) -> Api {
    Api::start_with_tokens(options(role), |_, _| {}).await
}

/// The orchestrator restarted on `dir`, its sockets signing in as `role`.
async fn restart(dir: Arc<tempfile::TempDir>, role: Role) -> Api {
    Api::start_tokens_in(dir, options(role), |_, _| {}).await
}

/// Every coordinator in the data directory's store, read off the runtime's thread.
pub(crate) async fn coordinators(data: &Path) -> Vec<CoordinatorRecord> {
    let data = data.to_path_buf();
    tokio::task::spawn_blocking(move || {
        SqlCoordinatorStore::new(
            StoreHandle::open_sqlite(&data).unwrap(),
            TenantId::default(),
        )
        .list()
        .unwrap()
    })
    .await
    .unwrap()
}

/// The coordinator audit entries, oldest first, as `(actor, action, target, detail)`.
async fn trail(data: &Path) -> Vec<(String, String, String, String)> {
    audited(data, |action| action.starts_with("coordinator.")).await
}

/// The audit entries of the actions that `keep` takes, as [`trail`] gives them.
pub(crate) async fn audited(
    data: &Path,
    keep: fn(&str) -> bool,
) -> Vec<(String, String, String, String)> {
    let data = data.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let audit = SqlAuditStore::new(
            StoreHandle::open_sqlite(&data).unwrap(),
            TenantId::default(),
        );
        let mut entries = audit.recent(100, None).unwrap();
        entries.retain(|e| keep(&e.action));
        entries.reverse();
        entries
            .into_iter()
            .map(|e| (e.actor, e.action, e.target, e.detail))
            .collect()
    })
    .await
    .unwrap()
}

/// Put `projects` in the tenant's registry as the owner's `update_project` does, with a setting so
/// the start-up sweep of empty unplaced rows keeps them.
pub(crate) async fn register(ws: &mut Ws, projects: &[&str]) {
    for (id, project) in (900u64..).zip(projects) {
        let added = ws
            .ask(json!({"id":id,"type":"update_project","project":project,"patch":{"default_branch":"main"}}))
            .await;
        assert_eq!(added["type"], "project_registry", "{added}");
    }
}

pub(crate) fn create(id: u64, name: &str, projects: &[&str]) -> Value {
    json!({"id":id,"type":"create_coordinator","name":name,"projects":projects})
}

pub(crate) fn set(id: u64, coordinator: &str, projects: &[&str]) -> Value {
    json!({"id":id,"type":"set_coordinator_projects","coordinator":coordinator,"projects":projects})
}

pub(crate) fn made(reply: &Value) -> &str {
    assert_eq!(reply["type"], "coordinator", "{reply}");
    reply["coordinator"]["id"].as_str().expect("an id")
}

fn refused(reply: &Value, reason: &str) {
    assert_eq!(reply["type"], "error", "{reply}");
    assert_eq!(
        (reply["code"].as_str(), reply["reason"].as_str()),
        (Some("refused"), Some(reason)),
        "{reply}"
    );
}

fn code(reply: &Value, code: &str) {
    assert_eq!(reply["type"], "error", "{reply}");
    assert_eq!(reply["code"], code, "{reply}");
}

#[tokio::test(flavor = "multi_thread")]
async fn owner_and_operator_create_coordinators_that_survive_a_restart() {
    let api = start(Role::Owner).await;
    let mut ws = api.client().await;
    register(&mut ws, &[A, B]).await;
    let owned = ws.ask(create(1, "api", &[B, A, B])).await;
    assert_eq!(owned["coordinator"]["name"], "api", "{owned}");
    assert_eq!(owned["coordinator"]["projects"], json!([A, B]), "{owned}");
    let owned_id = made(&owned).to_owned();
    // A template is accepted and not stored.
    let templated = ws
        .ask(json!({"id":2,"type":"create_coordinator","name":"tpl","projects":[],"template":"default"}))
        .await;
    made(&templated);
    let dir = api.stop().await;

    let api = restart(dir, Role::Operator).await;
    let mut ws = api.client().await;
    let ops = ws.ask(create(3, "ops", &[A])).await;
    let ops_id = made(&ops).to_owned();
    let dir = api.stop().await;

    let rows = coordinators(dir.path()).await;
    let named = |name: &str| {
        rows.iter()
            .find(|r| r.name == name)
            .unwrap_or_else(|| panic!("{name}: {rows:?}"))
    };
    let (api_row, ops_row) = (named("api"), named("ops"));
    assert_eq!(api_row.id.as_str(), owned_id);
    assert_eq!(api_row.projects, [A, B]);
    assert_eq!(api_row.creator.as_deref(), Some("client:owner"));
    assert!(api_row.created_at > 0, "{api_row:?}");
    assert_eq!(
        (ops_row.id.as_str(), ops_row.creator.as_deref()),
        (ops_id.as_str(), Some("client:operator"))
    );
    assert_eq!(ops_row.projects, [A]);
    assert!(named("tpl").projects.is_empty());
    assert_eq!(rows.len(), 3, "{rows:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_input_is_refused_and_leaves_the_store_unchanged() {
    let api = start(Role::Owner).await;
    let mut ws = api.client().await;
    register(&mut ws, &[A, B]).await;
    let id = made(&ws.ask(create(1, "api", &[A])).await).to_owned();
    let before = coordinators(api.orchestrator.dir.path()).await;

    refused(&ws.ask(create(2, "x", &[A, C])).await, "unknown_project");
    refused(&ws.ask(create(3, "api", &[B])).await, "duplicate_name");
    refused(&ws.ask(create(4, "implicit", &[])).await, "reserved_name");
    refused(&ws.ask(create(5, "  ", &[])).await, "invalid_name");
    let many: Vec<String> = (0..257)
        .map(|i| format!("remote:github.com/acme/p{i}"))
        .collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    refused(&ws.ask(create(6, "big", &many)).await, "too_many_projects");
    refused(&ws.ask(create(7, "x", &[""])).await, "invalid_project");
    code(&ws.ask(set(8, "ghost", &[A])).await, "not_found");
    refused(&ws.ask(set(9, &id, &[B, C])).await, "unknown_project");
    refused(&ws.ask(set(10, "implicit", &[A])).await, "reserved_name");
    assert_eq!(coordinators(api.orchestrator.dir.path()).await, before);
    assert_eq!(
        trail(api.orchestrator.dir.path()).await.len(),
        1,
        "only the creation is audited"
    );

    // An empty selection is accepted on a set.
    let emptied = ws.ask(set(11, &id, &[])).await;
    assert_eq!(emptied["coordinator"]["projects"], json!([]), "{emptied}");
    assert!(coordinators(api.orchestrator.dir.path()).await[0]
        .projects
        .is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn each_change_is_audited_once_and_an_unchanged_set_or_a_refusal_not_at_all() {
    let api = start(Role::Owner).await;
    let mut ws = api.client().await;
    register(&mut ws, &[A, B, C]).await;
    let id = made(&ws.ask(create(1, "api", &[A])).await).to_owned();
    made(&ws.ask(set(2, &id, &[A, B])).await);
    made(&ws.ask(set(3, &id, &[B, A])).await);
    refused(
        &ws.ask(set(4, &id, &["remote:github.com/acme/zz"])).await,
        "unknown_project",
    );
    refused(&ws.ask(create(5, "api", &[])).await, "duplicate_name");
    made(&ws.ask(set(6, &id, &[C])).await);
    let rows = trail(api.orchestrator.dir.path()).await;
    let owner = "client:owner".to_owned();
    assert_eq!(
        rows,
        vec![
            (
                owner.clone(),
                "coordinator.created".into(),
                id.clone(),
                format!("added=[{A}] removed=[]")
            ),
            (
                owner.clone(),
                "coordinator.projects_set".into(),
                id.clone(),
                format!("added=[{B}] removed=[]")
            ),
            (
                owner,
                "coordinator.projects_set".into(),
                id,
                format!("added=[{C}] removed=[{A} {B}]")
            ),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_viewer_is_forbidden_on_both_requests_and_nothing_is_written() {
    let api = start(Role::Owner).await;
    let mut ws = api.client().await;
    register(&mut ws, &[A]).await;
    let id = made(&ws.ask(create(1, "api", &[A])).await).to_owned();
    let dir = api.stop().await;
    let (rows, entries) = (coordinators(dir.path()).await, trail(dir.path()).await);

    let api = restart(dir, Role::Viewer).await;
    let mut ws = api.client().await;
    code(&ws.ask(create(2, "viewer", &[A])).await, "forbidden");
    code(&ws.ask(set(3, &id, &[])).await, "forbidden");
    assert_eq!(coordinators(api.orchestrator.dir.path()).await, rows);
    assert_eq!(trail(api.orchestrator.dir.path()).await, entries);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_removed_from_the_registry_keeps_its_id_in_the_selection() {
    let api = start(Role::Owner).await;
    let mut ws = api.client().await;
    register(&mut ws, &[A, B]).await;
    let id = made(&ws.ask(create(1, "api", &[A, B])).await).to_owned();
    let deleted = ws
        .ask(json!({"id":2,"type":"delete_project","project":B,"remove_credentials":[]}))
        .await;
    assert_eq!(deleted["type"], "project_registry", "{deleted}");
    let rows = coordinators(api.orchestrator.dir.path()).await;
    assert_eq!(
        (rows[0].id.as_str(), rows[0].projects.clone()),
        (id.as_str(), vec![A.to_owned(), B.to_owned()])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_store_failure_is_an_internal_error_and_audits_nothing() {
    let api = start(Role::Owner).await;
    let mut ws = api.client().await;
    register(&mut ws, &[A]).await;
    let data = api.orchestrator.dir.path().to_path_buf();
    let handle = tokio::task::spawn_blocking(move || StoreHandle::open_sqlite(&data).unwrap())
        .await
        .unwrap();
    let broken = Arc::clone(&handle);
    tokio::task::spawn_blocking(move || {
        broken
            .block_on(async {
                sqlx::query("ALTER TABLE coordinator_projects RENAME TO coordinator_projects_gone")
                    .execute(broken.pool())
                    .await
                    .map(|_| ())
            })
            .unwrap()
            .unwrap();
    })
    .await
    .unwrap();
    code(&ws.ask(create(1, "api", &[A])).await, "internal");
    assert!(trail(api.orchestrator.dir.path()).await.is_empty());
}

/// FR-006, SC-004: the daemon link has no message kind that carries either request. A source-level
/// check, since no variant exists to send: the names appear in no `ClientMsg`, `DaemonMsg`, envelope
/// kind, routing or peer relay source.
#[test]
fn no_daemon_link_message_or_peer_relay_kind_carries_a_coordinator_request() {
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../micold-core/src/platform");
    let mut sources: Vec<_> = std::fs::read_dir(core.join("protocol"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    sources.push(core.join("mcp").join("peer.rs"));
    assert!(sources.len() > 4, "{sources:?}");
    for source in sources {
        let text = std::fs::read_to_string(&source).unwrap();
        for name in [
            "create_coordinator",
            "set_coordinator_projects",
            "CreateCoordinator",
            "SetCoordinatorProjects",
        ] {
            assert!(!text.contains(name), "{} names {name}", source.display());
        }
    }
}
