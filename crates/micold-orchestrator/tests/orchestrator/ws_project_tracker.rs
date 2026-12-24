//! #2341 T005 (US1, FR-006, FR-007, FR-014 to FR-016, contracts/client-api.md): over `/api/ws`, a
//! project's issue tracker and Jira connection are saved whole, with `origin` `user` and no notice;
//! a refused save stores nothing; the project's Jira token is set and cleared by identity and only
//! ever reported as saved; the tracker notice is dismissed idempotently; and only the owner writes.

use std::sync::Arc;

use micold_core::access::auth::Role;
use micold_orchestrator::platform::ws::ApiOptions;
use micold_orchestrator::trackers::jira_tokens::{JiraTokenStore, CREDENTIAL_NAME};
use serde_json::{json, Value};

use crate::ws_support::{fast, Api, Ws};

const APP: &str = "remote:github.com/acme-org/app";
const TOOL: &str = "remote:github.com/acme-org/tool";
const TOKEN_VALUE: &str = "jira-secret-value-1234";

fn jira(key: &str) -> Value {
    json!({"connection":{"site":"https://acme.atlassian.net","project_key":key,
        "email":"dev@acme.test"}})
}

fn tracker(kind: &str, repository: Value) -> Value {
    // What a client might send: the server stores `origin` `user` and no notice regardless.
    json!({"kind":kind,"github":{"repository":repository},"origin":"migrated",
        "notice":"githubIssuesTurnedOff","noticeDismissed":false})
}

fn save(id: u64, project: &str, patch: Value) -> Value {
    json!({"id":id,"type":"update_project","project":project,"patch":patch})
}

fn row_of(reply: &Value, identity: &str) -> Value {
    assert_eq!(reply["type"], "project_registry", "{reply}");
    reply["projects"]
        .as_array()
        .and_then(|rows| rows.iter().find(|p| p["identity"] == identity).cloned())
        .unwrap_or_else(|| panic!("no {identity}: {reply}"))
}

async fn stored(ws: &mut Ws, id: u64, identity: &str) -> Value {
    row_of(
        &ws.ask(json!({"id":id,"type":"list_project_registry"}))
            .await,
        identity,
    )
}

fn set_token(id: u64, project: &str, token: Option<&str>) -> Value {
    json!({"id":id,"type":"set_project_jira_token","project":project,"token":token})
}

fn dismiss(id: u64, project: &str) -> Value {
    json!({"id":id,"type":"dismiss_tracker_notice","project":project})
}

/// The refusal's reason and message.
fn refusal(reply: &Value) -> (String, String) {
    assert_eq!(reply["type"], "error", "{reply}");
    (
        reply["reason"].as_str().unwrap_or_default().to_owned(),
        reply["message"].as_str().unwrap_or_default().to_owned(),
    )
}

async fn owner_api() -> (Api, Ws) {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let ws = api.client().await;
    (api, ws)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_save_stores_tracker_and_connection_whole_as_the_users_with_no_notice() {
    let (_api, mut ws) = owner_api().await;
    let saved = ws
        .ask(save(
            1,
            APP,
            json!({"tracker":tracker("jira", json!({"owner":"acme-org","name":"issues"})),
                "jira":jira("APP")}),
        ))
        .await;
    let row = row_of(&saved, APP);
    assert_eq!(row["tracker"]["kind"], "jira", "{row}");
    assert_eq!(row["tracker"]["origin"], "user", "{row}");
    assert!(row["tracker"]["notice"].is_null(), "{row}");
    assert_eq!(
        row["tracker"]["github"]["repository"],
        json!({"owner":"acme-org","name":"issues"}),
        "{row}"
    );
    assert_eq!(row["jira"]["connection"]["project_key"], "APP", "{row}");
    assert_eq!(row["jira_token_saved"], false, "{row}");
    assert_eq!(stored(&mut ws, 2, APP).await, row, "listed as saved");

    // A typed entry (URL with `.git`) is read like `owner/name`.
    let typed = ws
        .ask(save(
            3,
            APP,
            json!({"tracker":tracker("githubIssues", json!("https://github.com/acme-org/other.git"))}),
        ))
        .await;
    let row = row_of(&typed, APP);
    assert_eq!(
        row["tracker"]["github"]["repository"],
        json!({"owner":"acme-org","name":"other"}),
        "{row}"
    );
    assert_eq!(
        row["jira"]["connection"]["project_key"], "APP",
        "kept: {row}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_save_stores_nothing_and_names_the_problem() {
    let (_api, mut ws) = owner_api().await;
    ws.ask(save(
        1,
        APP,
        json!({"tracker":tracker("githubIssues", Value::Null),"jira":jira("APP")}),
    ))
    .await;
    let before = stored(&mut ws, 2, APP).await;

    let blank = |field: &str| {
        let mut connection = jira("NEW");
        connection["connection"][field] = json!("  ");
        connection
    };
    let cases = [
        (
            json!({"tracker":tracker("jira", Value::Null),"jira":blank("site")}),
            "missing_jira_field:site",
        ),
        (
            json!({"tracker":tracker("jira", Value::Null),"jira":blank("project_key")}),
            "missing_jira_field:projectKey",
        ),
        (
            json!({"tracker":tracker("jira", Value::Null),"jira":blank("email")}),
            "missing_jira_field:email",
        ),
        (
            json!({"tracker":tracker("jira", Value::Null),"jira":{}}),
            "missing_jira_field:site",
        ),
        (
            json!({"tracker":tracker("githubIssues", json!("not a repository")),"jira":jira("NEW")}),
            "bad_repository",
        ),
        (
            json!({"tracker":tracker("githubIssues", json!({"owner":"acme-org","name":".."})),
                "jira":jira("NEW")}),
            "bad_repository",
        ),
        (
            json!({"tracker":tracker("githubIssues", json!("https://gitlab.com/acme-org/app")),
                "jira":jira("NEW")}),
            "other_host",
        ),
    ];
    for (n, (patch, code)) in cases.into_iter().enumerate() {
        let reply = ws.ask(save(10 + n as u64, APP, patch)).await;
        let (reason, message) = refusal(&reply);
        assert_eq!(reason, "invalid_input", "{code}: {reply}");
        assert!(message.contains(code), "{code}: {reply}");
    }
    // A project on another host than github.com takes no GitHub repository override.
    ws.ask(save(
        30,
        TOOL,
        json!({"repository_url":"https://gitlab.com/acme-org/tool.git"}),
    ))
    .await;
    let tool_before = stored(&mut ws, 31, TOOL).await;
    let reply = ws
        .ask(save(
            32,
            TOOL,
            json!({"tracker":tracker("githubIssues", json!({"owner":"acme-org","name":"tool"}))}),
        ))
        .await;
    let (reason, message) = refusal(&reply);
    assert_eq!(reason, "invalid_input", "{reply}");
    assert!(message.contains("other_host"), "{reply}");

    assert_eq!(stored(&mut ws, 40, APP).await, before, "nothing stored");
    assert_eq!(
        stored(&mut ws, 41, TOOL).await,
        tool_before,
        "nothing stored"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn only_an_owner_writes_and_every_signed_in_user_reads_the_choice() {
    let (api, mut ws) = owner_api().await;
    ws.ask(save(
        1,
        APP,
        json!({"tracker":tracker("jira", Value::Null),"jira":jira("APP")}),
    ))
    .await;
    ws.ask(set_token(2, APP, Some(TOKEN_VALUE))).await;
    drop(ws);
    let mut dir = api.stop().await;
    for role in [Role::Viewer, Role::Operator] {
        let api = Api::start_tokens_in(
            Arc::clone(&dir),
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
        for request in [
            save(
                3,
                APP,
                json!({"tracker":tracker("none", Value::Null),"jira":jira("APP")}),
            ),
            set_token(4, APP, None),
            dismiss(5, APP),
        ] {
            let reply = ws.ask(request).await;
            assert_eq!(reply["code"], "forbidden", "{role:?} {reply}");
        }
        let listed = ws.ask(json!({"id":6,"type":"list_project_registry"})).await;
        let row = row_of(&listed, APP);
        assert_eq!(row["tracker"]["kind"], "jira", "{role:?} {row}");
        assert_eq!(
            row["jira"]["connection"]["project_key"], "APP",
            "{role:?} {row}"
        );
        assert_eq!(row["jira_token_saved"], true, "{role:?} {row}");
        assert!(!listed.to_string().contains(TOKEN_VALUE), "{listed}");
        drop(ws);
        dir = api.stop().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_projects_save_leaves_another_alone_and_none_keeps_the_jira_side() {
    let (api, mut ws) = owner_api().await;
    for (id, project, key) in [(1, APP, "APP"), (2, TOOL, "TOOL")] {
        ws.ask(save(
            id,
            project,
            json!({"tracker":tracker("jira", Value::Null),"jira":jira(key)}),
        ))
        .await;
        ws.ask(set_token(id + 10, project, Some(TOKEN_VALUE))).await;
    }
    let tool = stored(&mut ws, 3, TOOL).await;

    // Jira -> None keeps the connection and the token (FR-015); the other project is unchanged
    // (FR-014).
    let switched = row_of(
        &ws.ask(save(
            4,
            APP,
            json!({"tracker":tracker("none", Value::Null)}),
        ))
        .await,
        APP,
    );
    assert_eq!(switched["tracker"]["kind"], "none", "{switched}");
    assert_eq!(
        switched["jira"]["connection"]["project_key"], "APP",
        "{switched}"
    );
    assert_eq!(switched["jira_token_saved"], true, "{switched}");
    assert_eq!(stored(&mut ws, 5, TOOL).await, tool, "the other project");
    let tokens = JiraTokenStore::new(api.orchestrator.dir.path());
    assert!(tokens.saved(APP) && tokens.saved(TOOL));

    // Back to Jira with the stored connection, the patch naming none.
    let back = row_of(
        &ws.ask(save(
            6,
            APP,
            json!({"tracker":tracker("jira", Value::Null)}),
        ))
        .await,
        APP,
    );
    assert_eq!(back["tracker"]["kind"], "jira", "{back}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_jira_token_is_reported_saved_only_and_null_clears_it() {
    let (api, mut ws) = owner_api().await;
    ws.ask(save(1, APP, json!({}))).await;
    let reply = ws.ask(set_token(2, APP, Some(TOKEN_VALUE))).await;
    assert_eq!(reply, json!({"id":2,"type":"jira_token","saved":true}));
    let tokens = JiraTokenStore::new(api.orchestrator.dir.path());
    assert_eq!(
        tokens.read(APP).map(|t| t.expose().to_owned()).as_deref(),
        Some(TOKEN_VALUE)
    );
    let listed = ws.ask(json!({"id":3,"type":"list_project_registry"})).await;
    assert_eq!(row_of(&listed, APP)["jira_token_saved"], true, "{listed}");
    assert!(!listed.to_string().contains(TOKEN_VALUE), "{listed}");

    let cleared = ws.ask(set_token(4, APP, None)).await;
    assert_eq!(cleared, json!({"id":4,"type":"jira_token","saved":false}));
    assert!(!tokens.saved(APP));
    assert_eq!(stored(&mut ws, 5, APP).await["jira_token_saved"], false);

    let unknown = ws.ask(set_token(6, TOOL, Some(TOKEN_VALUE))).await;
    assert_eq!(refusal(&unknown).0, "unknown_project", "{unknown}");
    assert!(!tokens.saved(TOOL));
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_project_names_and_removes_the_saved_jira_token() {
    let (api, mut ws) = owner_api().await;
    ws.ask(save(1, APP, json!({}))).await;
    ws.ask(set_token(2, APP, Some(TOKEN_VALUE))).await;
    let changed = ws
        .ask(json!({"id":3,"type":"delete_project","project":APP}))
        .await;
    let (reason, message) = refusal(&changed);
    assert_eq!(reason, "credentials_changed", "{changed}");
    assert!(message.contains(CREDENTIAL_NAME), "{changed}");
    let deleted = ws
        .ask(json!({"id":4,"type":"delete_project","project":APP,
            "remove_credentials":[CREDENTIAL_NAME]}))
        .await;
    assert_eq!(deleted["type"], "project_registry", "{deleted}");
    assert!(!JiraTokenStore::new(api.orchestrator.dir.path()).saved(APP));
}

#[tokio::test(flavor = "multi_thread")]
async fn dismissing_the_notice_is_idempotent_and_survives_a_save() {
    use micold_core::fleet::record::TenantId;
    use micold_core::workspaces::project_registry::ProjectTracker;
    use micold_orchestrator::platform::store::StoreHandle;
    use micold_orchestrator::workspaces::projects_store::{RowChange, SqlProjectStore};

    let api = Api::start_with_tokens(fast(), |dir, _| {
        // A migrated project with a pending notice: only the migration sets one.
        let store =
            SqlProjectStore::new(StoreHandle::open_sqlite(dir).unwrap(), TenantId::default());
        let migrated: ProjectTracker = serde_json::from_value(json!({"kind":"jira",
            "github":{},"origin":"migrated","notice":"githubIssuesTurnedOff"}))
        .unwrap();
        store
            .update(
                APP,
                &RowChange {
                    jira: Some(serde_json::from_value(jira("APP")).unwrap()),
                    tracker: Some(migrated),
                    ..RowChange::default()
                },
            )
            .unwrap();
    })
    .await;
    let mut ws = api.client().await;
    let before = stored(&mut ws, 1, APP).await;
    assert_eq!(
        before["tracker"]["notice"], "githubIssuesTurnedOff",
        "{before}"
    );

    for id in [2, 3] {
        let reply = ws.ask(dismiss(id, APP)).await;
        assert_eq!(reply["type"], "ok", "{reply}");
        let row = stored(&mut ws, id + 10, APP).await;
        assert!(row["tracker"]["notice"].is_null(), "{row}");
        assert_eq!(row["tracker"]["noticeDismissed"], true, "{row}");
        assert_eq!(row["tracker"]["origin"], "migrated", "{row}");
        assert_eq!(row["tracker"]["kind"], "jira", "{row}");
    }
    // A save never un-dismisses, whatever the client sends.
    let saved = row_of(
        &ws.ask(save(
            4,
            APP,
            json!({"tracker":tracker("jira", Value::Null)}),
        ))
        .await,
        APP,
    );
    assert_eq!(saved["tracker"]["noticeDismissed"], true, "{saved}");
    // A project with no tracker: nothing to dismiss, still `ok`.
    ws.ask(save(5, TOOL, json!({}))).await;
    assert_eq!(ws.ask(dismiss(6, TOOL)).await["type"], "ok");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_registered_project_keeps_no_tracker() {
    let (_api, mut ws) = owner_api().await;
    let row = row_of(
        &ws.ask(save(
            1,
            APP,
            json!({"jira":jira("APP"),"placements":[{"daemon":"d1","path":"/a"}]}),
        ))
        .await,
        APP,
    );
    assert!(row.get("tracker").is_none(), "not set yet: {row}");
}

#[tokio::test(flavor = "multi_thread")]
async fn concurrent_saves_stick_per_project_and_stay_whole_on_one() {
    let (api, mut ws) = owner_api().await;
    let mut other = api.client().await;
    for (id, project) in [(1, APP), (2, TOOL)] {
        ws.ask(save(id, project, json!({}))).await;
    }
    let (a, b) = tokio::join!(
        ws.ask(save(
            3,
            APP,
            json!({"tracker":tracker("jira", Value::Null),"jira":jira("APP")})
        )),
        other.ask(save(
            4,
            TOOL,
            json!({"tracker":tracker("none", Value::Null),"jira":jira("TOOL")})
        )),
    );
    assert_eq!(a["type"], "project_registry", "{a}");
    assert_eq!(b["type"], "project_registry", "{b}");
    let app = stored(&mut ws, 5, APP).await;
    let tool = stored(&mut ws, 6, TOOL).await;
    assert_eq!(
        (
            &app["tracker"]["kind"],
            &app["jira"]["connection"]["project_key"]
        ),
        (&json!("jira"), &json!("APP"))
    );
    assert_eq!(
        (
            &tool["tracker"]["kind"],
            &tool["jira"]["connection"]["project_key"]
        ),
        (&json!("none"), &json!("TOOL"))
    );

    for round in 0..5u64 {
        let (x, y) = tokio::join!(
            ws.ask(save(
                10 + round * 2,
                APP,
                json!({"tracker":tracker("jira", Value::Null),"jira":jira("ONE")})
            )),
            other.ask(save(
                11 + round * 2,
                APP,
                json!({"tracker":tracker("none", Value::Null),"jira":jira("TWO")})
            )),
        );
        assert_eq!(x["type"], "project_registry", "{x}");
        assert_eq!(y["type"], "project_registry", "{y}");
        let row = stored(&mut ws, 30 + round, APP).await;
        let pair = (
            row["tracker"]["kind"].as_str().unwrap().to_owned(),
            row["jira"]["connection"]["project_key"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
        assert!(
            pair == ("jira".to_owned(), "ONE".to_owned())
                || pair == ("none".to_owned(), "TWO".to_owned()),
            "one save whole, never a mix: {row}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_save_of_the_connection_or_remote_alone_is_checked_against_the_stored_tracker() {
    let (_api, mut ws) = owner_api().await;
    ws.ask(save(
        1,
        APP,
        json!({"tracker":tracker("jira", json!({"owner":"acme-org","name":"issues"})),
            "jira":jira("APP")}),
    ))
    .await;
    let before = stored(&mut ws, 2, APP).await;
    let mut blank = jira("APP");
    blank["connection"]["site"] = json!("");
    for (n, (patch, code)) in [
        (json!({"jira":blank}), "missing_jira_field:site"),
        (
            json!({"repository_url":"https://gitlab.com/acme-org/app.git"}),
            "other_host",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let reply = ws.ask(save(10 + n as u64, APP, patch)).await;
        let (reason, message) = refusal(&reply);
        assert_eq!(reason, "invalid_input", "{code}: {reply}");
        assert!(message.contains(code), "{code}: {reply}");
    }
    assert_eq!(stored(&mut ws, 20, APP).await, before, "nothing stored");
}
