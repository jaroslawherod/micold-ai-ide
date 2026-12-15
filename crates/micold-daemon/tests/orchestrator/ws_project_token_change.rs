//! #2614: a project's token is changed in the settings while a session runs: the session's next git
//! command uses the new one, with no restart. The daemon holds a location's token for its sessions
//! (`task_tokens`), so the orchestrator hands the task its order again when the project's mapping
//! changes, and tells the task of a token whose value was replaced.
// unix-only: the fixtures run `git`, task sockets and the POSIX stand-in CLI.
#![cfg(unix)]

use std::time::{Duration, Instant};

use serde_json::json;

use crate::structured::fake_stream_cli;
use crate::ws_clone_token::{add_org_token, daemon, stand, ORG_TOKEN};
use crate::ws_stateless_restart::{project, served};
use crate::ws_support::{fast, Api};

const OTHER_TOKEN: &str = "fake-good-other-token-for-the-org";
const REPLACED_TOKEN: &str = "fake-good-replacement-for-the-mapped-token";
const REPO: &str = "remote:github.com/max-speed/max-speed";

async fn serving(d: &crate::linked_daemon::Daemon, project: &str, want: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while served(d, project).as_deref() != Some(want) {
        assert!(
            Instant::now() < deadline,
            "the session never got {want}: it is served {:?}",
            served(d, project)
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Mapping another token to the project (as the settings page does, with `update_project`, or with
/// `map_project_token`) or replacing the mapped token's value reaches the running session.
#[tokio::test(flavor = "multi_thread")]
async fn a_running_session_uses_the_token_the_project_maps_now() {
    let _quiet = crate::support::children_quiet().await;
    fake_stream_cli();
    let s = stand();
    crate::mcp::git(
        s.home.path(),
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/max-speed/max-speed.git",
        ],
    );
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    let one = project(&mut ws).await;
    let org = add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let other = {
        let reply = ws
            .ask(
                json!({"id":51,"type":"add_github_token","name":"other","value":OTHER_TOKEN,
                "owner":"max-speed"}),
            )
            .await;
        reply["tokens"]
            .as_array()
            .expect("tokens")
            .iter()
            .find(|t| t["name"] == "other")
            .and_then(|t| t["id"].as_str())
            .unwrap_or_else(|| panic!("no token: {reply}"))
            .to_owned()
    };
    // Two tokens fit the project's owner: the mapping says which one it uses.
    let mapped = ws
        .ask(
            json!({"id":2,"type":"update_project","project":REPO,"patch":{"token":org,
            "placements":[{"daemon":"d1","path":s.home.path().to_str().unwrap()}]}}),
        )
        .await;
    assert_eq!(mapped["type"], "project_registry", "{mapped}");
    let made = ws
        .ask(
            json!({"id":4,"type":"create_session","daemon":"d1","project":one,
            "location":format!("{one}#"),"kind":"terminal"}),
        )
        .await;
    assert_eq!(made["type"], "session_created", "{made}");
    assert_eq!(served(&d, &one).as_deref(), Some(ORG_TOKEN));

    // Another token mapped, by the settings page's request.
    let changed = ws
        .ask(json!({"id":5,"type":"update_project","project":REPO,"patch":{"token":other}}))
        .await;
    assert_eq!(changed["type"], "project_registry", "{changed}");
    serving(&d, &one, OTHER_TOKEN).await;

    // And back, by the token service's own request.
    let back = ws
        .ask(json!({"id":6,"type":"map_project_token","project":REPO,"token":org}))
        .await;
    assert_eq!(back["type"], "github_token_list", "{back}");
    serving(&d, &one, ORG_TOKEN).await;

    // The mapped token's value replaced: the hand-over note followed the mapping.
    let replaced = ws
        .ask(json!({"id":7,"type":"replace_github_token","token":org,
            "value":REPLACED_TOKEN,"owner":"max-speed"}))
        .await;
    assert_eq!(replaced["type"], "github_token_list", "{replaced}");
    serving(&d, &one, REPLACED_TOKEN).await;

    // The token the project no longer maps does not reach it.
    let again = ws
        .ask(json!({"id":8,"type":"update_project","project":REPO,"patch":{"token":other}}))
        .await;
    assert_eq!(again["type"], "project_registry", "{again}");
    serving(&d, &one, OTHER_TOKEN).await;
    let replaced = ws
        .ask(json!({"id":9,"type":"replace_github_token","token":org,
            "value":ORG_TOKEN,"owner":"max-speed"}))
        .await;
    assert_eq!(replaced["type"], "github_token_list", "{replaced}");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(served(&d, &one).as_deref(), Some(OTHER_TOKEN));
}
