//! #2277 M1 T006 (US1-5, FR-003, FR-024, contracts/client-api.md *delete_project*): a registry
//! project placed nowhere is deleted with its token mapping, its upstream mappings and the
//! credentials only it used; a credential another project uses stays. A placed or unknown
//! project, or a credential list that is not exactly the sole-use ones, is refused; only the
//! users who may change the project's settings may delete it; the delete is audited by name.

use micold_core::access::auth::Role;
use micold_orchestrator::platform::ws::ApiOptions;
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
                    micold_orchestrator::access::authn::StaticAuthenticator::new(role),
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

/// #2277 M4 T038 (US5, FR-019 to FR-023, D1): the project card's sequence. A server added to a
/// project is a credential mapped to it and handed out only for it; a refused add (an invalid
/// address, a name taken orchestrator-wide) stores nothing; removing the project's entry removes
/// the value file of the credential only it used, and no file of the data directory holds a value.
#[tokio::test]
async fn a_project_s_mcp_servers_go_with_its_entry_and_leave_no_value_behind() {
    const MARKER: &str = "mcp-marker-value-9b2e";
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    // The project card is a registry entry: the server is added to it.
    ws.ask(json!({"id":0,"type":"update_project","project":GONE,"patch":{}}))
        .await;
    let mut add = upstream(1, "docs");
    add["value"] = json!(MARKER);
    assert_eq!(
        ws.ask(add.clone()).await["type"],
        "upstream_credential_list"
    );
    let mapped = ws
        .ask(json!({"id":2,"type":"map_project_upstreams","project":GONE,"names":["docs"]}))
        .await;
    assert_eq!(
        mapped["upstreams"][0]["mapped_projects"],
        json!([GONE]),
        "{mapped}"
    );
    assert!(
        !mapped.to_string().contains(MARKER),
        "no value in an answer"
    );

    add["id"] = json!(3);
    assert_eq!(ws.ask(add.clone()).await["code"], "upstream_name_taken");
    let mut bad = upstream(4, "other");
    bad["url"] = json!("ftp://mcp.example.com/mcp");
    assert_eq!(ws.ask(bad).await["code"], "invalid_upstream_url");
    let list = ws
        .ask(json!({"id":5,"type":"list_upstream_credentials"}))
        .await;
    assert_eq!(
        list["upstreams"].as_array().unwrap().len(),
        1,
        "nothing stored: {list}"
    );

    let values = api.orchestrator.dir.path().join("upstream-credentials");
    assert_eq!(std::fs::read_dir(&values).unwrap().count(), 1);
    let deleted = ws.ask(delete(6, GONE, &["docs"])).await;
    assert_eq!(deleted["type"], "project_registry", "{deleted}");
    assert_eq!(
        std::fs::read_dir(&values).unwrap().count(),
        0,
        "the value file goes with the entry"
    );
    for entry in crate::ws_upstreams::walk(api.orchestrator.dir.path()) {
        let bytes = std::fs::read(&entry).unwrap_or_default();
        assert!(
            !bytes.windows(MARKER.len()).any(|w| w == MARKER.as_bytes()),
            "{} holds the value",
            entry.display()
        );
    }
}

/// #2341 T009 (FR-015, data-model.md *Project Jira credential*): a project's saved Jira token is
/// named in its credential list and its file goes with the entry; another project's stays.
#[tokio::test]
async fn a_project_s_jira_token_is_named_and_removed_with_its_entry() {
    use micold_core::access::scoped_credential::SecretToken;
    use micold_orchestrator::trackers::jira_tokens::{JiraTokenStore, CREDENTIAL_NAME};

    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    for (id, project) in [(1, GONE), (2, OTHER)] {
        ws.ask(json!({"id":id,"type":"update_project","project":project,"patch":{}}))
            .await;
    }
    let jira = JiraTokenStore::new(api.orchestrator.dir.path());
    jira.set(GONE, &SecretToken::new("jira-gone-value"))
        .unwrap();
    jira.set(OTHER, &SecretToken::new("jira-other-value"))
        .unwrap();

    let changed = ws.ask(delete(3, GONE, &[])).await;
    assert_eq!(reason(&changed), "credentials_changed");
    assert!(
        changed["message"]
            .as_str()
            .unwrap()
            .contains(CREDENTIAL_NAME),
        "names the Jira token: {changed}"
    );
    assert!(!changed.to_string().contains("jira-gone-value"));
    assert!(jira.saved(GONE), "a refused delete removes nothing");

    let deleted = ws.ask(delete(4, GONE, &[CREDENTIAL_NAME])).await;
    assert_eq!(deleted["type"], "project_registry", "{deleted}");
    assert!(!jira.saved(GONE), "the token file goes with the entry");
    assert!(jira.saved(OTHER), "another project's token stays");
}
