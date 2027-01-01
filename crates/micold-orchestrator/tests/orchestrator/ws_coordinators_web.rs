//! ci-reads: no test files
//!
//! #2778 M1 (T011): the web client's coordinator list and a project's repositories over
//! `/api/ws`. No answer names a daemon (FR-007); each repository refusal is typed and changes
//! nothing; a viewer reads and is forbidden every change; no link message carries the new writes.

use std::path::Path;
use std::time::Duration;

use micold_core::access::auth::Role;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};

use crate::ws_coordinators::register;
use crate::ws_support::{authed, Api};

const A: &str = "remote:github.com/acme/a";
const B: &str = "remote:github.com/acme/b";

async fn start(role: Role) -> Api {
    let options = ApiOptions {
        poll: Duration::from_millis(50),
        ..authed(role)
    };
    Api::start_with_tokens(options, |_, _| {}).await
}

fn refused(reply: &Value, reason: &str) {
    assert_eq!(reply["type"], "error", "{reply}");
    assert_eq!(reply["reason"], reason, "{reply}");
}

fn repositories<'a>(reply: &'a Value, project: &str) -> &'a Vec<Value> {
    assert_eq!(reply["type"], "project_registry", "{reply}");
    reply["projects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["identity"] == project)
        .unwrap_or_else(|| panic!("{project}: {reply}"))["repositories"]
        .as_array()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_list_holds_every_coordinator_but_implicit_with_its_runtime_and_no_daemon() {
    let api = start(Role::Owner).await;
    let mut ws = api.client().await;
    register(&mut ws, &[A, B]).await;
    let made = ws
        .ask(json!({"id":1,"type":"create_coordinator","name":"payments","projects":[A]}))
        .await;
    let id = made["coordinator"]["id"].as_str().unwrap().to_owned();
    let listed = ws.ask(json!({"id":2,"type":"list_coordinators"})).await;
    assert_eq!(listed["type"], "coordinators", "{listed}");
    let all = listed["coordinators"].as_array().unwrap();
    assert_eq!(all.len(), 1, "implicit is not listed: {listed}");
    assert_eq!(all[0]["id"], id.as_str());
    assert_eq!(all[0]["name"], "payments");
    assert_eq!(all[0]["projects"], json!([A]));
    assert_eq!(all[0]["runtime"]["state"], "not_started", "{listed}");
    assert!(!listed.to_string().contains("daemon"), "{listed}");
    // No daemon online: the orchestrator cannot choose one, and says so without naming any.
    let started = ws
        .ask(json!({"id":3,"type":"start_coordinator_session","coordinator":id}))
        .await;
    refused(&started, "no_capacity");
}

#[tokio::test(flavor = "multi_thread")]
async fn repository_requests_change_the_registry_or_refuse_with_their_code() {
    let api = start(Role::Owner).await;
    let mut ws = api.client().await;
    register(&mut ws, &[A, B]).await;
    let add = |id: u64, project: &str, url: &str| json!({"id":id,"type":"add_project_repository","project":project,"url":url});
    let listed = ws.ask(json!({"id":1,"type":"list_project_registry"})).await;
    let first = repositories(&listed, A);
    assert_eq!(first.len(), 1, "{listed}");
    assert_eq!(first[0]["harness"], true);

    let added = ws.ask(add(2, A, "https://example.invalid/a-web")).await;
    let after = repositories(&added, A);
    assert_eq!(after.len(), 2, "{added}");
    assert_eq!(
        (after[1]["label"].as_str(), after[1]["harness"].as_bool()),
        (Some("a-web"), Some(false))
    );
    let second = after[1]["id"].as_str().unwrap().to_owned();
    let harness = after[0]["id"].as_str().unwrap().to_owned();

    refused(
        &ws.ask(add(3, A, "not a url")).await,
        "invalid_repository_url",
    );
    refused(
        &ws.ask(add(4, A, "https://example.invalid/a-web")).await,
        "duplicate_repository",
    );
    refused(
        &ws.ask(add(5, B, "https://example.invalid/a-web")).await,
        "repository_in_use",
    );
    refused(
        &ws.ask(add(
            6,
            "remote:github.com/acme/none",
            "https://example.invalid/x",
        ))
        .await,
        "unknown_project",
    );
    let remove = |id: u64, repository: &str| json!({"id":id,"type":"remove_project_repository","project":A,"repository":repository});
    refused(&ws.ask(remove(7, &harness)).await, "harness_repository");
    refused(&ws.ask(remove(8, "r99")).await, "unknown_repository");
    let set = ws
        .ask(json!({"id":9,"type":"set_project_harness","project":A,"repository":second}))
        .await;
    let marks: Vec<bool> = repositories(&set, A)
        .iter()
        .map(|r| r["harness"].as_bool().unwrap())
        .collect();
    assert_eq!(marks, [false, true], "{set}");
    let removed = ws.ask(remove(10, &harness)).await;
    assert_eq!(repositories(&removed, A).len(), 1, "{removed}");
    refused(&ws.ask(remove(11, &second)).await, "last_repository");

    let warnings = ws
        .ask(json!({"id":12,"type":"list_project_warnings","project":A}))
        .await;
    assert_eq!(
        warnings,
        json!({"id":12,"type":"project_warnings","warnings":[]}),
        "{warnings}"
    );
    refused(
        &ws.ask(
            json!({"id":13,"type":"list_project_warnings","project":"remote:github.com/acme/none"}),
        )
        .await,
        "unknown_project",
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_viewer_reads_and_is_forbidden_every_repository_change() {
    let api = start(Role::Owner).await;
    let mut ws = api.client().await;
    register(&mut ws, &[A]).await;
    let dir = api.stop().await;
    let options = ApiOptions {
        poll: Duration::from_millis(50),
        ..authed(Role::Viewer)
    };
    let api = Api::start_tokens_in(dir, options, |_, _| {}).await;
    let mut ws = api.client().await;
    for (id, body) in [
        (
            1,
            json!({"type":"add_project_repository","project":A,"url":"https://example.invalid/x"}),
        ),
        (
            2,
            json!({"type":"remove_project_repository","project":A,"repository":"r1"}),
        ),
        (
            3,
            json!({"type":"set_project_harness","project":A,"repository":"r1"}),
        ),
    ] {
        let mut body = body;
        body["id"] = json!(id);
        let reply = ws.ask(body).await;
        assert_eq!(reply["code"], "forbidden", "{reply}");
    }
    assert_eq!(
        ws.ask(json!({"id":4,"type":"list_coordinators"})).await["type"],
        "coordinators"
    );
    let warnings = ws
        .ask(json!({"id":5,"type":"list_project_warnings","project":A}))
        .await;
    assert_eq!(warnings["type"], "project_warnings", "{warnings}");
}

#[test]
fn no_daemon_link_message_or_peer_relay_kind_carries_a_repository_request() {
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../micold-core/src/platform");
    let mut sources: Vec<_> = std::fs::read_dir(core.join("protocol"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    sources.push(core.join("mcp").join("peer.rs"));
    for source in sources {
        let text = std::fs::read_to_string(&source).unwrap();
        for name in [
            "add_project_repository",
            "remove_project_repository",
            "set_project_harness",
            "AddProjectRepository",
            "RemoveProjectRepository",
            "SetProjectHarness",
        ] {
            assert!(!text.contains(name), "{} names {name}", source.display());
        }
    }
}

/// SC-014: a repository change reaches a second window by the feed, without a request there.
#[tokio::test(flavor = "multi_thread")]
async fn a_repository_change_reaches_another_window_by_the_feed() {
    let api = start(Role::Owner).await;
    let mut ws = api.client().await;
    register(&mut ws, &[A]).await;
    let mut other = api.client().await;
    other.ask(json!({"id":1,"type":"subscribe"})).await;
    ws.ask(json!({"id":9,"type":"add_project_repository","project":A,"url":"https://example.invalid/a-web"}))
        .await;
    loop {
        let changes = other.changes().await;
        let seen = changes.iter().find(|c| {
            c["entity"]["type"] == "project_repositories" && c["entity"]["value"]["id"] == A
        });
        if let Some(change) = seen {
            let rows = change["entity"]["value"]["repositories"]
                .as_array()
                .unwrap();
            if rows.len() == 2 {
                assert_eq!(rows[1]["label"], "a-web", "{change}");
                assert_eq!(rows[0]["harness"], true, "{change}");
                break;
            }
        }
    }
}
