//! #2126 T002 (US1, FR-001 to FR-003, FR-016): with no daemon connected, a client adds, lists,
//! replaces, maps and removes the orchestrator's named GitHub tokens over `/api/ws`; no reply and
//! no stored row carries a value, each value lives in an owner-only file, and every change leaves
//! one `token.*` audit row naming the token, never the value.

use micold_core::access::audit::AuditStore;
use micold_core::fleet::record::TenantId;
use micold_orchestrator::access::audit_store::SqlAuditStore;
use micold_orchestrator::platform::store::StoreHandle;
use serde_json::{json, Value};

use crate::ws_support::{fast, Api, Ws};

const V1: &str = "github_pat_ONE111";
const V2: &str = "github_pat_TWO222";
const V3: &str = "github_pat_THREE333";

/// Send `request`, check no value is in the reply, and return it.
async fn ask(ws: &mut Ws, request: Value) -> Value {
    let reply = ws.ask(request).await;
    let text = reply.to_string();
    for value in [V1, V2, V3] {
        assert!(!text.contains(value), "a value in a reply: {text}");
    }
    reply
}

fn names(reply: &Value) -> Vec<String> {
    assert_eq!(reply["type"], "github_token_list", "{reply}");
    reply["tokens"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_owned())
        .collect()
}

fn code(reply: &Value) -> &str {
    assert_eq!(reply["type"], "error", "{reply}");
    reply["code"].as_str().unwrap()
}

#[tokio::test]
async fn no_value_in_any_reply() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let empty = ask(&mut ws, json!({"id":1,"type":"list_github_tokens"})).await;
    assert!(names(&empty).is_empty());

    let added = ask(
        &mut ws,
        json!({"id":2,"type":"add_github_token","name":"acme",
        "value":V1,"owner":"acme-org"}),
    )
    .await;
    assert_eq!(names(&added), ["acme"]);
    let acme = added["tokens"][0].clone();
    assert_eq!(acme["owner"], "acme-org");
    assert_eq!(acme["saved"], true);
    let acme_id = acme["id"].as_str().unwrap().to_owned();

    let dup = ask(
        &mut ws,
        json!({"id":3,"type":"add_github_token","name":"acme","value":V2}),
    )
    .await;
    assert_eq!(code(&dup), "duplicate_name");
    for (id, value) in [(4, "  "), (5, "a b")] {
        let bad = ask(
            &mut ws,
            json!({"id":id,"type":"add_github_token","name":"x","value":value}),
        )
        .await;
        assert_eq!(code(&bad), "invalid_token");
    }
    let both = ask(
        &mut ws,
        json!({"id":6,"type":"add_github_token","name":"beta","value":V2}),
    )
    .await;
    assert_eq!(names(&both), ["acme", "beta"]);
    assert!(both["tokens"][1].get("owner").is_none(), "no owner: {both}");

    let replaced = ask(
        &mut ws,
        json!({"id":7,"type":"replace_github_token","token":acme_id,
        "value":V3,"owner":"acme-org"}),
    )
    .await;
    assert_eq!(replaced["tokens"][0]["id"], acme_id.as_str());

    let project = "remote:github.com/acme-org/app";
    let mapped = ask(
        &mut ws,
        json!({"id":8,"type":"map_project_token","project":project,
        "token":acme_id}),
    )
    .await;
    assert_eq!(mapped["tokens"][0]["mapped_projects"], json!([project]));

    let asked = ask(
        &mut ws,
        json!({"id":9,"type":"remove_github_token","token":acme_id}),
    )
    .await;
    assert_eq!(asked["type"], "confirm_required", "{asked}");
    assert_eq!(asked["projects"], json!([project]));
    let still = ask(&mut ws, json!({"id":10,"type":"list_github_tokens"})).await;
    assert_eq!(names(&still), ["acme", "beta"]);

    let removed = ask(
        &mut ws,
        json!({"id":11,"type":"remove_github_token","token":acme_id,
        "confirm":true}),
    )
    .await;
    assert_eq!(names(&removed), ["beta"]);

    let data = api.orchestrator.dir.path();
    let tokens_dir = data.join("github-tokens");
    let files: Vec<_> = std::fs::read_dir(&tokens_dir).unwrap().collect();
    assert_eq!(files.len(), 1, "only beta's value file is left");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode();
        assert_eq!(mode(&tokens_dir) & 0o077, 0);
        assert_eq!(mode(&files[0].as_ref().unwrap().path()) & 0o077, 0);
    }
    // No value outside its own file: the store's files, and every other file under the data dir.
    for entry in walk(data) {
        if entry.starts_with(&tokens_dir) {
            continue;
        }
        let bytes = std::fs::read(&entry).unwrap_or_default();
        for value in [V1, V2, V3] {
            assert!(
                !bytes.windows(value.len()).any(|w| w == value.as_bytes()),
                "{} holds a value",
                entry.display()
            );
        }
    }

    // The store blocks: read it off the runtime's thread.
    let data_dir = data.to_path_buf();
    let mut rows = std::thread::spawn(move || {
        let db = StoreHandle::open_sqlite(&data_dir).unwrap();
        SqlAuditStore::new(db, TenantId::default())
            .recent(50, None)
            .unwrap()
    })
    .join()
    .unwrap();
    rows.reverse();
    let actions: Vec<(&str, &str)> = rows
        .iter()
        .map(|r| (r.action.as_str(), r.target.as_str()))
        .collect();
    assert_eq!(
        actions,
        [
            ("token.added", "acme"),
            ("token.added", "beta"),
            ("token.replaced", "acme"),
            ("token.mapped", "acme"),
            ("token.removed", "acme"),
        ]
    );
    assert_eq!(rows[3].detail, project);
    for row in &rows {
        let text = format!("{} {} {} {}", row.actor, row.action, row.target, row.detail);
        assert!(![V1, V2, V3].iter().any(|v| text.contains(v)), "{text}");
    }
}

#[tokio::test]
async fn an_unknown_token_or_project_is_not_found() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let id = "00000000-0000-4000-8000-000000000000";
    for request in [
        json!({"id":1,"type":"replace_github_token","token":id,"value":V1}),
        json!({"id":2,"type":"remove_github_token","token":"../x"}),
        json!({"id":3,"type":"map_project_token","project":"remote:x/y","token":id}),
        json!({"id":4,"type":"map_project_token","project":"not-an-identity","token":null}),
    ] {
        let reply = ask(&mut ws, request).await;
        assert_eq!(code(&reply), "not_found", "{reply}");
    }
}

/// Every file under `dir`.
fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(walk(&path));
        } else {
            out.push(path);
        }
    }
    out
}
