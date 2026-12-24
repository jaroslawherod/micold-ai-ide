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

/// A running terminal session of the project, which maps `org` of two tokens the owner has.
struct Running {
    _quiet: Box<dyn std::any::Any>,
    _stand: Box<dyn std::any::Any>,
    _api: Api,
    d: crate::linked_daemon::Daemon,
    ws: crate::ws_support::Ws,
    one: String,
    org: String,
    other: String,
    home: std::path::PathBuf,
}

async fn running_session() -> Running {
    let quiet = crate::support::children_quiet().await;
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
    let other = add_org_token(&mut ws, "other", OTHER_TOKEN).await;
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
    let home = s.home.path().to_path_buf();
    Running {
        home,
        _quiet: Box::new(quiet),
        _stand: Box::new(s),
        _api: api,
        d,
        ws,
        one,
        org,
        other,
    }
}

/// Mapping another token to the project (as the settings page does, with `update_project`, or with
/// `map_project_token`) or replacing the mapped token's value reaches the running session.
#[tokio::test(flavor = "multi_thread")]
async fn a_running_session_uses_the_token_the_project_maps_now() {
    let Running {
        _quiet,
        _stand,
        _api,
        d,
        mut ws,
        one,
        org,
        other,
        ..
    } = running_session().await;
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

/// A change the orchestrator cannot hand over (clearing the mapping leaves two tokens that fit the
/// owner: ambiguous) must not leave the session on the old token (review A F2).
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_change_stops_the_old_token_being_served() {
    let Running {
        _quiet,
        _stand,
        _api,
        d,
        mut ws,
        one,
        ..
    } = running_session().await;
    let cleared = ws
        .ask(json!({"id":5,"type":"update_project","project":REPO,"patch":{"token":null}}))
        .await;
    assert_eq!(cleared["type"], "project_registry", "{cleared}");
    let deadline = Instant::now() + Duration::from_secs(10);
    while served(&d, &one).is_some() {
        assert!(
            Instant::now() < deadline,
            "the old token is still served: {:?}",
            served(&d, &one)
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The variables a session started now at `cwd` gets.
fn session_env(
    d: &crate::linked_daemon::Daemon,
    cwd: &std::path::Path,
) -> std::collections::BTreeMap<String, String> {
    d.state.shell_env_for(cwd).into_iter().collect()
}

/// Sets the project's git author, or clears it with `null`, then starts a session and gives what
/// it got: the order for a session's start carries the author the project has then.
async fn set_author(
    r: &mut Running,
    author: serde_json::Value,
) -> std::collections::BTreeMap<String, String> {
    let saved =
        r.ws.ask(json!({"id":10,"type":"update_project","project":REPO,
            "patch":{"git_identity":author}}))
            .await;
    assert_eq!(saved["type"], "project_registry", "{saved}");
    let made =
        r.ws.ask(
            json!({"id":11,"type":"create_session","daemon":"d1","project":r.one,
            "location":format!("{}#", r.one),"kind":"terminal"}),
        )
        .await;
    assert_eq!(made["type"], "session_created", "{made}");
    session_env(&r.d, &r.home)
}

/// The git author the settings save for a project is the one its sessions commit as, and clearing
/// it takes it from the next one (FR-023). What that one is then told is `git_identity.rs`'s.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_commits_as_the_author_the_project_has_now() {
    let mut r = running_session().await;
    let ada = |env: &std::collections::BTreeMap<String, String>| {
        env.values().any(|v| v == "Ada Lovelace")
    };
    let env = set_author(
        &mut r,
        json!({"name":"Ada Lovelace","email":"ada@example.org"}),
    )
    .await;
    assert!(ada(&env), "{env:?}");
    let commit = std::process::Command::new("git")
        .arg("-C")
        .arg(&r.home)
        .args(["commit", "--allow-empty", "-qm", "author-set"])
        .envs(&env)
        .output()
        .unwrap();
    assert!(commit.status.success(), "{commit:?}");
    let author = std::process::Command::new("git")
        .arg("-C")
        .arg(&r.home)
        .args(["log", "-1", "--format=%an|%ae|%cn|%ce"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&author.stdout).trim(),
        "Ada Lovelace|ada@example.org|Ada Lovelace|ada@example.org"
    );

    let cleared = set_author(&mut r, serde_json::Value::Null).await;
    assert!(!ada(&cleared), "{cleared:?}");
}
