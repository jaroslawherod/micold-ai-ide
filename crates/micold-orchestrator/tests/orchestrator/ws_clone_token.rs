//! #2126 M5b T048a (US2, FR-008, FR-011, SC-003, SC-004): a user adds a project by URL over
//! `/api/ws`; the orchestrator sends the daemon a `clone` work order carrying the token it chose
//! from the URL's owner, and the daemon clones from the fake GitHub, which serves the repository
//! only to a request carrying that token (jaro's `clone by URL failed ... the remote needs a
//! credential`). Without a token the clone fails cleanly; a daemon that does not take task tokens
//! is driven the old way.
// unix-only: the fixtures run `git` and a credential helper.
#![cfg(unix)]

use std::path::Path;

use micold_e2e::trackers::fake_github::{seed_repo, start, Running};
use serde_json::{json, Value};

use crate::history::catalog;
use crate::mcp::init_repo;
use crate::ws_session_control::change_where;
use crate::ws_support::{fast, Api, Ws};

pub(crate) const ORG_TOKEN: &str = "fake-good-org-token-for-max-speed";
const URL: &str = "https://github.com/max-speed/max-speed";

pub(crate) struct Stand {
    pub(crate) _dir: tempfile::TempDir,
    pub(crate) forge: Running,
    pub(crate) home: tempfile::TempDir,
    pub(crate) root: tempfile::TempDir,
}

pub(crate) fn stand() -> Stand {
    let dir = tempfile::tempdir().unwrap();
    let repos = dir.path().join("repos");
    seed_repo(&repos, "max-speed/max-speed");
    let home = tempfile::tempdir().unwrap();
    init_repo(home.path());
    Stand {
        forge: start(&repos, true),
        home,
        root: tempfile::tempdir().unwrap(),
        _dir: dir,
    }
}

/// A daemon `d1` whose clones go under the stand's root, from its fake GitHub, with the built
/// `micold-daemon` as the credential helper of a task's git.
pub(crate) async fn daemon(api: &Api, s: &Stand, older: bool) -> crate::linked_daemon::Daemon {
    daemon_holding(api, s, older, vec![]).await
}

/// [`daemon`] whose catalog already holds `sessions` in the stand's home project, none of them
/// started: as a daemon has them on record after a restart.
pub(crate) async fn daemon_holding(
    api: &Api,
    s: &Stand,
    older: bool,
    sessions: Vec<micold_core::sessions::session::Session>,
) -> crate::linked_daemon::Daemon {
    daemon_set_up(api, s, older, sessions, |_| {}).await
}

/// [`daemon`] with room for a worker however busy the machine of the test is: the start gate reads
/// the host's own load.
pub(crate) async fn daemon_with_room(api: &Api, s: &Stand) -> crate::linked_daemon::Daemon {
    // The id is the one it links as: a configuration in force replaces the catalog's.
    let config =
        crate::mcp::host_config("id = \"d1\"\n[session.start_gate]\nmax_load = 1000000.0\n");
    daemon_set_up(api, s, false, vec![], |state| {
        state.set_config(config);
    })
    .await
}

pub(crate) async fn daemon_set_up(
    api: &Api,
    s: &Stand,
    older: bool,
    sessions: Vec<micold_core::sessions::session::Session>,
    more: impl FnOnce(&micold_daemon::platform::state::DaemonState),
) -> crate::linked_daemon::Daemon {
    let (root, base): (&Path, String) = (s.root.path(), s.forge.base.clone());
    let setup = move |state: &micold_daemon::platform::state::DaemonState| {
        state.recover_clones(None, Some(root));
        state.with_clones(|clones, _| {
            clones.set_base(base);
            clones.set_helper(env!("CARGO_BIN_EXE_micold-daemon").into());
        });
        more(state);
    };
    let catalog = catalog(s.home.path(), sessions);
    if older {
        api.older_daemon_with("d1", catalog, setup).await
    } else {
        api.daemon_with("d1", catalog, setup).await
    }
}

pub(crate) async fn add_org_token(ws: &mut Ws, name: &str, value: &str) -> String {
    let reply = ws
        .ask(json!({"id":50,"type":"add_github_token","name":name,"value":value,"owner":"max-speed"}))
        .await;
    reply["tokens"]
        .as_array()
        .expect("tokens")
        .iter()
        .find(|t| t["name"] == name)
        .and_then(|t| t["id"].as_str())
        .unwrap_or_else(|| panic!("no token {name}: {reply}"))
        .to_owned()
}

fn upsert(kind: &'static str, want: impl Fn(&Value) -> bool) -> impl Fn(&Value) -> bool {
    move |c| c["kind"] == "upsert" && c["entity"]["type"] == kind && want(&c["entity"]["value"])
}

fn add_url(id: u64) -> Value {
    json!({"id":id,"type":"add_project","daemon":"d1","url":URL})
}

pub(crate) fn git_tokens(forge: &Running) -> Vec<String> {
    use base64::Engine;
    forge
        .requests()
        .iter()
        .filter_map(|r| r.authorization.strip_prefix("Basic "))
        .filter_map(|b| {
            base64::engine::general_purpose::STANDARD
                .decode(b.trim())
                .ok()
        })
        .filter_map(|b| String::from_utf8(b).ok())
        .filter_map(|c| c.split_once(':').map(|(_, t)| t.to_owned()))
        .collect()
}

/// The org's token, stored in the orchestrator, clones the private repository: the fake saw it on
/// the git requests, the daemon holds nothing afterwards, and no token file was written.
#[tokio::test(flavor = "multi_thread")]
async fn adding_by_url_clones_with_the_orchestrators_token() {
    let s = stand();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    ws.ask(json!({"id":1,"type":"subscribe"})).await;
    add_org_token(&mut ws, "org", ORG_TOKEN).await;

    let added = ws.ask(add_url(2)).await;
    assert_eq!(added["type"], "project_added", "{added}");
    let project = added["project"].as_str().unwrap().to_owned();
    change_where(
        &mut ws,
        upsert("project", |p| {
            p["id"] == project.as_str() && p.get("clone").is_none_or(Value::is_null)
        }),
    )
    .await;
    assert!(s.root.path().join("max-speed/max-speed/.git").exists());
    let tokens = git_tokens(&s.forge);
    assert!(
        !tokens.is_empty() && tokens.iter().all(|t| t == ORG_TOKEN),
        "{tokens:?}"
    );
    // SC-004: the clone is over, so the daemon holds nothing for it.
    assert!(d.state.task_tokens().held().is_empty());
}

/// With no token for the owner the order carries none: the private repository is refused, the
/// project is `failed` with a class (no value, no git words), and nothing was cloned.
#[tokio::test(flavor = "multi_thread")]
async fn adding_by_url_without_a_token_fails_cleanly() {
    let s = stand();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    ws.ask(json!({"id":1,"type":"subscribe"})).await;

    let added = ws.ask(add_url(2)).await;
    assert_eq!(added["type"], "project_added", "{added}");
    let failed = change_where(
        &mut ws,
        upsert("project", |p| p["clone"]["state"] == "failed"),
    )
    .await;
    assert!(
        failed["entity"]["value"]["clone"]["reason"].is_string(),
        "{failed}"
    );
    assert!(!s.root.path().join("max-speed/max-speed/.git").exists());
    assert!(
        git_tokens(&s.forge).is_empty(),
        "no credential was ever sent"
    );
}

/// Two tokens declare the owner and none is mapped: no guess (FR-006), refused before any clone.
#[tokio::test(flavor = "multi_thread")]
async fn two_tokens_for_the_owner_refuse_the_add() {
    let s = stand();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _d = daemon(&api, &s, false).await;
    let mut ws = api.client().await;
    add_org_token(&mut ws, "a", ORG_TOKEN).await;
    add_org_token(&mut ws, "b", "fake-good-second").await;
    let refused = ws.ask(add_url(2)).await;
    assert_eq!(refused["reason"], "github_token_ambiguous", "{refused}");
    assert!(git_tokens(&s.forge).is_empty());
}

/// A daemon that does not take task tokens gets the old request: no token reaches it (FR-025).
#[tokio::test(flavor = "multi_thread")]
async fn an_older_daemon_keeps_the_old_request_and_gets_no_token() {
    let s = stand();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon(&api, &s, true).await;
    let mut ws = api.client().await;
    ws.ask(json!({"id":1,"type":"subscribe"})).await;
    add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let added = ws.ask(add_url(2)).await;
    assert_eq!(added["type"], "project_added", "{added}");
    change_where(
        &mut ws,
        upsert("project", |p| p["clone"]["state"] == "failed"),
    )
    .await;
    assert!(d.state.task_tokens().held().is_empty());
    assert!(
        !git_tokens(&s.forge).iter().any(|t| t == ORG_TOKEN),
        "the orchestrator's token never went to a daemon that cannot hold it"
    );
}

/// FR-008 (review B): a token is told only to the daemon that was handed it. Daemon `d1` clones
/// with the org's token; `d2`, which has no work, hears of neither its replacement nor its removal.
#[tokio::test(flavor = "multi_thread")]
async fn a_changed_token_is_told_to_the_daemon_with_its_work_and_to_no_other() {
    use std::time::Duration;
    let s = stand();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d1 = daemon(&api, &s, false).await;
    let other_home = tempfile::tempdir().unwrap();
    init_repo(other_home.path());
    let d2 = api.daemon("d2", catalog(other_home.path(), vec![])).await;
    let mut ws = api.client().await;
    ws.ask(json!({"id":1,"type":"subscribe"})).await;
    let id = add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let added = ws.ask(add_url(2)).await;
    assert_eq!(added["type"], "project_added", "{added}");

    let replaced = ws
        .ask(json!({"id":3,"type":"replace_github_token","token":id,
            "value":"fake-good-replacement-for-the-org","owner":"max-speed"}))
        .await;
    assert!(replaced["tokens"].is_array(), "{replaced}");
    let told = |d: &crate::linked_daemon::Daemon| d.state.task_tokens().messages();
    tokio::time::timeout(Duration::from_secs(10), async {
        while told(&d1) < 1 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the daemon with the work is told of the replacement");
    let removed = ws
        .ask(json!({"id":4,"type":"remove_github_token","token":id,"confirm":true}))
        .await;
    assert!(removed["tokens"].is_array(), "{removed}");
    tokio::time::timeout(Duration::from_secs(10), async {
        while told(&d1) < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("and of the removal");
    assert_eq!(told(&d2), 0, "a daemon with no work is told nothing");
}
