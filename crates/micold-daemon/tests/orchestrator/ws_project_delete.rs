//! #2277 M1 T006 (US1-5, FR-003, FR-024, contracts/client-api.md *delete_project*): a registry
//! project placed nowhere is deleted with its token mapping, its upstream mappings and the
//! credentials only it used; a credential another project uses stays. A placed or unknown
//! project, or a credential list that is not exactly the sole-use ones, is refused; only the
//! users who may change the project's settings may delete it; the delete is audited by name.

use micold_core::orchestrator::Role;
use micold_daemon::orchestrator::ws::ApiOptions;
use serde_json::{json, Value};

use crate::ws_support::{fast, Api, Ws};

const GONE: &str = "remote:github.com/acme/gone";
const OTHER: &str = "remote:github.com/acme/other";

fn upstream(id: u64, name: &str) -> Value {
    json!({"id":id,"type":"add_upstream_credential","name":name,
        "url":"https://mcp.example.com/mcp",
        "auth":{"header":"Authorization","scheme":"Bearer"},"value":"secret-value-1"})
}

fn reason(reply: &Value) -> &str {
    assert_eq!(reply["type"], "error", "{reply}");
    reply["reason"].as_str().unwrap_or_default()
}

fn delete(id: u64, project: &str, credentials: &[&str]) -> Value {
    json!({"id":id,"type":"delete_project","project":project,"remove_credentials":credentials})
}

/// `GONE` placed nowhere with a token mapping and credentials `sole` (only its) and `shared`
/// (also `OTHER`'s).
async fn seed(ws: &mut Ws) {
    let token = ws
        .ask(json!({"id":1,"type":"add_github_token","name":"t","value":"github_pat_X1"}))
        .await["tokens"][0]["id"]
        .clone();
    for (id, name) in [(2, "sole"), (3, "shared")] {
        let added = ws.ask(upstream(id, name)).await;
        assert_eq!(added["type"], "upstream_credential_list", "{added}");
    }
    let mapped = ws
        .ask(json!({"id":4,"type":"update_project","project":GONE,"patch":{"token":token}}))
        .await;
    assert_eq!(mapped["type"], "project_registry", "{mapped}");
    ws.ask(json!({"id":5,"type":"map_project_upstreams","project":GONE,"names":["sole","shared"]}))
        .await;
    ws.ask(json!({"id":6,"type":"map_project_upstreams","project":OTHER,"names":["shared"]}))
        .await;
}

#[tokio::test]
async fn a_project_placed_nowhere_is_deleted_with_its_sole_use_credentials() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    seed(&mut ws).await;

    let unknown = ws.ask(delete(10, "remote:github.com/acme/none", &[])).await;
    assert_eq!(reason(&unknown), "unknown_project");
    let placed = "remote:github.com/acme/placed";
    ws.ask(json!({"id":11,"type":"update_project","project":placed,
        "patch":{"placements":[{"daemon":"d1","path":"/p"}]}}))
        .await;
    let still = ws.ask(delete(12, placed, &[])).await;
    assert_eq!(reason(&still), "still_placed");
    let changed = ws.ask(delete(13, GONE, &[])).await;
    assert_eq!(reason(&changed), "credentials_changed");
    assert!(
        changed["message"].as_str().unwrap().contains("sole"),
        "names the sole-use credential: {changed}"
    );
    let too_many = ws.ask(delete(14, GONE, &["sole", "shared"])).await;
    assert_eq!(reason(&too_many), "credentials_changed");

    let deleted = ws.ask(delete(15, GONE, &["sole"])).await;
    assert_eq!(deleted["type"], "project_registry", "{deleted}");
    let projects = deleted["projects"].as_array().unwrap();
    assert!(projects.iter().all(|p| p["identity"] != GONE), "{deleted}");
    let upstreams = ws
        .ask(json!({"id":16,"type":"list_upstream_credentials"}))
        .await;
    let names: Vec<&str> = upstreams["upstreams"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["shared"], "the shared credential stays");
    let tokens = ws.ask(json!({"id":17,"type":"list_github_tokens"})).await;
    assert_eq!(
        tokens["tokens"][0]["mapped_projects"],
        json!([]),
        "{tokens}"
    );

    let audit = crate::ws_upstreams::audit_rows(api.orchestrator.dir.path());
    let row = audit
        .iter()
        .find(|r| r.action == "project.deleted")
        .expect("the delete is audited");
    assert_eq!(row.target, GONE);
    assert_eq!(row.detail, "sole");
    assert!(
        audit.iter().all(|r| !r.detail.contains("secret-value")),
        "no value in the audit"
    );
}

#[tokio::test]
async fn only_an_owner_may_delete_a_project() {
    for role in [Role::Viewer, Role::Operator] {
        let api = Api::start_with_tokens(
            ApiOptions {
                authenticator: Some(
                    micold_daemon::orchestrator::authn::StaticAuthenticator::new(role),
                ),
                ..fast()
            },
            |_, _| {},
        )
        .await;
        let mut ws = api.client().await;
        let reply = ws.ask(delete(1, GONE, &[])).await;
        assert_eq!(reply["code"], "forbidden", "{role:?} {reply}");
    }
}
