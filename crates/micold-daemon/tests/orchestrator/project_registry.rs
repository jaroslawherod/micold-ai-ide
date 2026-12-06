//! #2126 M4 (US3, FR-005, FR-023, SC-001): the orchestrator's project registry over `/api/ws` with
//! no daemon connected. A project is mapped to a token, given a git identity and placements, and
//! all of it survives a restart of the orchestrator; the M1 mapping moves into the registry
//! without loss.

use serde_json::{json, Value};

use crate::ws_support::{fast, Api, Ws};

const APP: &str = "remote:github.com/acme-org/app";
const TOOL: &str = "remote:github.com/acme-org/tool";

fn projects(reply: &Value) -> &Vec<Value> {
    assert_eq!(reply["type"], "project_registry", "{reply}");
    reply["projects"].as_array().unwrap()
}

fn project<'a>(reply: &'a Value, identity: &str) -> &'a Value {
    projects(reply)
        .iter()
        .find(|p| p["identity"] == identity)
        .unwrap_or_else(|| panic!("no {identity} in {reply}"))
}

async fn add_token(ws: &mut Ws, id: u64, name: &str, owner: Option<&str>) -> String {
    let mut request =
        json!({"id":id,"type":"add_github_token","name":name,"value":"github_pat_X1"});
    if let Some(owner) = owner {
        request["owner"] = json!(owner);
    }
    let reply = ws.ask(request).await;
    reply["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == name)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn mapping_survives_restart() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let empty = ws.ask(json!({"id":1,"type":"list_project_registry"})).await;
    assert!(projects(&empty).is_empty(), "{empty}");
    let a = add_token(&mut ws, 2, "a", None).await;
    let b = add_token(&mut ws, 3, "b", Some("acme-org")).await;

    // A new project is added by its identity and mapped to "a" (US3-1).
    let mapped = ws
        .ask(json!({"id":4,"type":"update_project","project":APP,"patch":{"token":a}}))
        .await;
    let app = project(&mapped, APP);
    assert_eq!(app["token"], a.as_str());
    assert_eq!(app["token_choice"], "mapped");
    assert_eq!(app["name"], "app");
    // Changed to "b", then the explicit mapping cleared: the owner rule applies (US3-2).
    ws.ask(json!({"id":5,"type":"update_project","project":APP,"patch":{"token":b}}))
        .await;
    let cleared = ws
        .ask(json!({"id":6,"type":"update_project","project":TOOL,"patch":{"token":null}}))
        .await;
    assert!(project(&cleared, TOOL).get("token").is_none(), "{cleared}");
    assert_eq!(project(&cleared, TOOL)["token_choice"], "by_owner");
    let list = ws.ask(json!({"id":7,"type":"list_github_tokens"})).await;
    let b_row = list["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "b")
        .unwrap()
        .clone();
    assert_eq!(b_row["mapped_projects"], json!([APP]));
    drop(ws);

    let dir = api.stop().await;
    let api = Api::start_tokens_in(dir, fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let after = ws.ask(json!({"id":1,"type":"list_project_registry"})).await;
    assert_eq!(projects(&after).len(), 2, "{after}");
    assert_eq!(project(&after, APP)["token"], b.as_str());
    assert_eq!(project(&after, APP)["token_choice"], "mapped");
    assert!(project(&after, TOOL).get("token").is_none(), "{after}");
}

#[tokio::test]
async fn an_unknown_token_or_a_bad_identity_or_git_identity_is_refused() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let id = "00000000-0000-4000-8000-000000000000";
    for (n, request, expected) in [
        (
            1,
            json!({"type":"update_project","project":APP,"patch":{"token":id}}),
            "not_found",
        ),
        (
            2,
            json!({"type":"update_project","project":"nope","patch":{}}),
            "not_found",
        ),
        (
            3,
            json!({"type":"update_project","project":APP,
                "patch":{"git_identity":{"name":"Ada","email":"no-at"}}}),
            "refused",
        ),
        (
            4,
            json!({"type":"update_project","project":APP,"patch":{"repository_url":"https://x-access-token:ghp_secret@github.com/acme-org/app.git"}}),
            "refused",
        ),
        (
            5,
            json!({"type":"update_project","project":APP,"patch":{"repository_url":"https://ada@github.com/acme-org/app.git"}}),
            "refused",
        ),
        (
            6,
            json!({"type":"update_project","project":APP,"patch":{"repository_url":"ext::sh -c touch% /tmp/pwned"}}),
            "refused",
        ),
        (
            7,
            json!({"type":"update_project","project":APP,"patch":{"repository_url":"-uhttps://github.com/acme-org/app.git"}}),
            "refused",
        ),
        (
            8,
            json!({"type":"update_project","project":APP,"patch":{"repository_url":"file:///etc"}}),
            "refused",
        ),
        (
            9,
            json!({"type":"update_project","project":APP,"patch":{"default_branch":"--upload-pack=evil"}}),
            "refused",
        ),
        (
            10,
            json!({"type":"update_project","project":APP,"patch":{"default_branch":"main\nx"}}),
            "refused",
        ),
    ] {
        let mut request = request;
        request["id"] = json!(n);
        let reply = ws.ask(request).await;
        assert_eq!(reply["type"], "error", "{reply}");
        assert_eq!(reply["code"], expected, "{reply}");
    }
    let empty = ws.ask(json!({"id":9,"type":"list_project_registry"})).await;
    assert!(
        projects(&empty).is_empty(),
        "a refused update added nothing: {empty}"
    );
}

/// T034: the registry entry, its mapping, git identity and placements are intact after the
/// orchestrator process restarts.
#[tokio::test]
async fn registry_mapping_and_placements_survive_an_orchestrator_restart() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let a = add_token(&mut ws, 1, "a", None).await;
    let patch = json!({
        "token": a,
        "repository_url": "https://github.com/acme-org/app.git",
        "default_branch": "trunk",
        "git_identity": {"name": "Ada", "email": "ada@example.org"},
        "placements": [{"daemon":"d2","path":"/srv/app"},{"daemon":"d1","path":"/work/app"}],
    });
    let saved = ws
        .ask(json!({"id":2,"type":"update_project","project":APP,"patch":patch}))
        .await;
    let before = project(&saved, APP).clone();
    assert_eq!(
        before["placements"][0]["daemon"], "d1",
        "placements in daemon order: {saved}"
    );
    drop(ws);

    let dir = api.stop().await;
    let api = Api::start_tokens_in(dir, fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let after = ws.ask(json!({"id":1,"type":"list_project_registry"})).await;
    let entry = project(&after, APP);
    assert_eq!(entry, &before);
    assert_eq!(
        entry["repository_url"],
        "https://github.com/acme-org/app.git"
    );
    assert_eq!(entry["default_branch"], "trunk");
    assert_eq!(
        entry["git_identity"],
        json!({"name":"Ada","email":"ada@example.org"})
    );
    assert_eq!(
        entry["placements"],
        json!([{"daemon":"d1","path":"/work/app"},{"daemon":"d2","path":"/srv/app"}])
    );
}

/// #2175 T104a (US13-4, FR-045): the allowlist is saved trimmed and survives a restart; a reserved
/// or malformed name is refused with its own code and nothing is saved.
#[tokio::test]
async fn an_env_allowlist_is_saved_and_a_reserved_name_is_refused_saving_nothing() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let saved = ws
        .ask(json!({"id":1,"type":"update_project","project":APP,
            "patch":{"env_allowlist":[" SECRET_PROBE ","","SECRET_PROBE","OTHER"]}}))
        .await;
    assert_eq!(
        project(&saved, APP)["env_allowlist"],
        json!(["SECRET_PROBE", "OTHER"])
    );
    for (n, name, code) in [
        (2, "GH_TOKEN", "env_reserved"),
        (3, "GIT_ASKPASS", "env_reserved"),
        (4, "MICOLD_ORCHESTRATOR_SOCKET", "env_reserved"),
        (5, "bad name", "env_name_invalid"),
    ] {
        let reply = ws
            .ask(json!({"id":n,"type":"update_project","project":APP,
                "patch":{"env_allowlist":["FINE", name]}}))
            .await;
        assert_eq!(reply["type"], "error", "{reply}");
        assert_eq!(reply["code"], code, "{reply}");
        assert!(reply["message"].as_str().unwrap().contains(name), "{reply}");
    }
    let list = ws.ask(json!({"id":6,"type":"list_project_registry"})).await;
    assert_eq!(
        project(&list, APP)["env_allowlist"],
        json!(["SECRET_PROBE", "OTHER"]),
        "a refused save changes nothing"
    );
    drop(ws);
    let dir = api.stop().await;
    let api = Api::start_tokens_in(dir, fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let after = ws.ask(json!({"id":1,"type":"list_project_registry"})).await;
    assert_eq!(
        project(&after, APP)["env_allowlist"],
        json!(["SECRET_PROBE", "OTHER"])
    );
}
