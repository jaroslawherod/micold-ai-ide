//! #2126 T003 (US1-6, FR-004, research D11): a user without the settings-write permission (any
//! role but Owner) is refused `forbidden` for every token change, and the store is unchanged; it
//! still reads the names.

use micold_core::access::auth::Role;
use micold_core::platform::protocol::messages::SecretText;
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::platform::ws::ApiOptions;
use micold_orchestrator::trackers::tokens::TokenService;
use serde_json::json;

use crate::ws_support::{fast, Api};

async fn as_role(role: Role) -> (Api, String) {
    let mut id = String::new();
    let api = Api::start_with_tokens(
        ApiOptions {
            authenticator: Some(micold_orchestrator::access::authn::StaticAuthenticator::new(role)),
            ..fast()
        },
        |dir, clock| {
            let service =
                TokenService::open(StoreHandle::open_sqlite(dir).unwrap(), dir, clock).unwrap();
            let rows = service
                .add(
                    "seed",
                    "acme",
                    &SecretText::new("github_pat_SEED"),
                    Some("acme"),
                )
                .unwrap();
            id = rows[0].id.clone();
        },
    )
    .await;
    (api, id)
}

#[tokio::test]
async fn viewer_is_forbidden() {
    for role in [Role::Viewer, Role::Operator] {
        let (api, id) = as_role(role).await;
        let mut ws = api.client().await;
        for request in [
            json!({"id":1,"type":"add_github_token","name":"b","value":"github_pat_X"}),
            json!({"id":2,"type":"replace_github_token","token":id,"value":"github_pat_X"}),
            json!({"id":3,"type":"remove_github_token","token":id,"confirm":true}),
            json!({"id":4,"type":"map_project_token","project":"remote:x/y","token":id}),
            // #2126 M8 (US8-3, FR-004): a project's Jira settings are a settings write too.
            json!({"id":6,"type":"update_project","project":"remote:x/y",
                "patch":{"jira":{"base_url":"https://jira.example.org"}}}),
        ] {
            let reply = ws.ask(request).await;
            assert_eq!(reply["type"], "error", "{role:?} {reply}");
            assert_eq!(reply["code"], "forbidden", "{role:?} {reply}");
        }
        let list = ws.ask(json!({"id":5,"type":"list_github_tokens"})).await;
        assert_eq!(list["tokens"].as_array().unwrap().len(), 1, "{list}");
        assert_eq!(list["tokens"][0]["name"], "acme");
        assert_eq!(list["tokens"][0]["mapped_projects"], json!([]));
    }
}

#[tokio::test]
async fn the_owner_may_change_tokens() {
    let (api, id) = as_role(Role::Owner).await;
    let mut ws = api.client().await;
    let reply = ws
        .ask(json!({"id":1,"type":"remove_github_token","token":id,"confirm":true}))
        .await;
    assert_eq!(reply["type"], "github_token_list", "{reply}");
}
