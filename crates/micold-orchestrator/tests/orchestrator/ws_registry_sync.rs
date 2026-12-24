//! #2277 M1 T004, T005 (US1, FR-001 to FR-004, SC-002, SC-003): the orchestrator's project
//! registry follows the daemons' projects. A project added by path or by URL (a clone) is listed
//! with its placement; a forgotten one loses its placement and goes when nothing else is stored
//! for it, or stays placed nowhere when something is; one repository on two daemons is one entry;
//! a forget is committed before it is answered; a relink reconciles the registry with what the
//! daemon lists, and a stateless daemon that restarted keeps its placements.
// unix-only: the fixtures run `git`.
#![cfg(unix)]

use std::sync::Arc;
use std::time::Duration;

use micold_core::platform::protocol::keepalive::LIVENESS_DEADLINE;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::linked_daemon::Daemon;
use crate::mcp::{git, init_repo};
use crate::support::{announcement, record_when, within, FakeDaemon};
use crate::ws_support::{fast, Api, Ws};

const APP: &str = "remote:github.com/acme/app";

/// The registry's projects.
pub(crate) async fn registry(ws: &mut Ws) -> Vec<Value> {
    let reply = ws
        .ask(json!({"id":90,"type":"list_project_registry"}))
        .await;
    assert_eq!(reply["type"], "project_registry", "{reply}");
    reply["projects"].as_array().cloned().unwrap_or_default()
}

/// The registry once `want` holds of it (a connect reconciles in the background).
pub(crate) async fn registry_when(ws: &mut Ws, want: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    within("the registry follows", async {
        loop {
            let rows = registry(ws).await;
            if want(&rows) {
                return rows;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
}

/// The `(daemon, path)` placements of every row.
fn placements(rows: &[Value]) -> Vec<(String, String)> {
    rows.iter()
        .flat_map(|r| r["placements"].as_array().cloned().unwrap_or_default())
        .map(|p| {
            (
                p["daemon"].as_str().unwrap().to_owned(),
                p["path"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn placed(rows: &[Value], daemon: &str, path: &std::path::Path) -> bool {
    placements(rows).contains(&(daemon.to_owned(), path.display().to_string()))
}

fn row<'a>(rows: &'a [Value], identity: &str) -> Option<&'a Value> {
    rows.iter().find(|r| r["identity"] == identity)
}

/// A repository whose `origin` is `github.com/acme/app`.
pub(crate) fn app_repo(dir: &std::path::Path) -> std::path::PathBuf {
    let repo = dir.join("app");
    std::fs::create_dir_all(&repo).unwrap();
    init_repo(&repo);
    git(
        &repo,
        &["remote", "add", "origin", "https://github.com/acme/app.git"],
    );
    repo
}

/// Forget project `identity` on `daemon`.
async fn forget(ws: &mut Ws, id: u64, daemon: &str, identity: &str) {
    let project = format!("{daemon}:{identity}");
    let reply = ws
        .ask(json!({"id":id,"type":"forget_project","daemon":daemon,"project":project}))
        .await;
    assert_eq!(reply["type"], "ok", "{reply}");
}

/// T004 (US1-1, US1-2, SC-003): added by path, listed with its placement; forgotten, gone.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_added_by_path_is_listed_and_forgetting_it_removes_it() {
    let home = tempfile::tempdir().unwrap();
    init_repo(home.path());
    let other = tempfile::tempdir().unwrap();
    let repo = app_repo(other.path());
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _d1 = api.daemon("d1", catalog(home.path(), vec![])).await;
    let mut ws = api.client().await;
    registry_when(&mut ws, |rows| placed(rows, "d1", home.path())).await;

    let added = ws
        .ask(json!({"id":2,"type":"add_project","daemon":"d1","path":repo}))
        .await;
    assert_eq!(added["type"], "ok", "{added}");
    // Answered after the registry has it: no wait.
    let rows = registry(&mut ws).await;
    let app = row(&rows, APP).unwrap_or_else(|| panic!("no {APP} in {rows:?}"));
    assert_eq!(
        app["placements"],
        json!([{"daemon":"d1","path":repo.display().to_string()}])
    );

    forget(&mut ws, 3, "d1", APP).await;
    let rows = registry(&mut ws).await;
    assert!(row(&rows, APP).is_none(), "forgotten, gone: {rows:?}");
    assert!(
        placed(&rows, "d1", home.path()),
        "the other stays: {rows:?}"
    );
}

/// T004 (US1-1, FR-001): a clone by URL is listed with its placement once added.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_added_by_url_is_listed() {
    let home = tempfile::tempdir().unwrap();
    init_repo(home.path());
    let remote = tempfile::tempdir().unwrap();
    let base = crate::mcp::github_bare(remote.path(), "o", "r");
    let root = tempfile::tempdir().unwrap();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let clone_root = root.path().to_path_buf();
    let _d1 = api
        .daemon_with("d1", catalog(home.path(), vec![]), move |state| {
            state.recover_clones(None, Some(&clone_root));
            state.with_clones(|clones, _| clones.set_base(base));
        })
        .await;
    let mut ws = api.client().await;
    let added = ws
        .ask(json!({"id":2,"type":"add_project","daemon":"d1","url":"https://github.com/o/r"}))
        .await;
    assert_eq!(added["type"], "project_added", "{added}");
    let rows = registry(&mut ws).await;
    let cloned = row(&rows, "remote:github.com/o/r")
        .unwrap_or_else(|| panic!("the clone is not listed: {rows:?}"));
    assert_eq!(cloned["placements"][0]["daemon"], "d1", "{cloned}");
}

/// T004 (FR-003): a forgotten project with a stored setting stays, placed nowhere.
#[tokio::test(flavor = "multi_thread")]
async fn a_forgotten_project_with_settings_stays_placed_nowhere() {
    let home = tempfile::tempdir().unwrap();
    let repo = app_repo(home.path());
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _d1 = api.daemon("d1", catalog(&repo, vec![])).await;
    let mut ws = api.client().await;
    registry_when(&mut ws, |rows| row(rows, APP).is_some()).await;
    let saved = ws
        .ask(json!({"id":2,"type":"update_project","project":APP,
            "patch":{"env_allowlist":["APP_MODE"]}}))
        .await;
    assert_eq!(saved["type"], "project_registry", "{saved}");

    forget(&mut ws, 3, "d1", APP).await;
    let rows = registry(&mut ws).await;
    let app = row(&rows, APP).unwrap_or_else(|| panic!("kept: {rows:?}"));
    assert_eq!(app["placements"], json!([]), "placed nowhere: {app}");
    assert_eq!(app["env_allowlist"], json!(["APP_MODE"]));
}

/// T004 (US1-3, FR-001): one repository on two daemons is one entry with two placements; forgot
/// on one, it stays placed on the other.
#[tokio::test(flavor = "multi_thread")]
async fn one_repository_on_two_daemons_is_one_entry() {
    let home = tempfile::tempdir().unwrap();
    let repo = app_repo(home.path());
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _d1 = api.daemon("d1", catalog(&repo, vec![])).await;
    let _d2 = api.daemon("d2", catalog(&repo, vec![])).await;
    let mut ws = api.client().await;
    let rows = registry_when(&mut ws, |rows| {
        placed(rows, "d1", &repo) && placed(rows, "d2", &repo)
    })
    .await;
    assert_eq!(rows.len(), 1, "one entry: {rows:?}");

    forget(&mut ws, 2, "d1", APP).await;
    let rows = registry(&mut ws).await;
    let app = row(&rows, APP).unwrap_or_else(|| panic!("still on d2: {rows:?}"));
    assert_eq!(
        app["placements"],
        json!([{"daemon":"d2","path":repo.display().to_string()}])
    );
}

/// T004 (data-model.md *Commit before ack*): a relink right after a forget does not bring the
/// project back, and a save racing the forget does not bring its placement back.
#[tokio::test(flavor = "multi_thread")]
async fn a_forget_is_committed_before_its_answer() {
    let home = tempfile::tempdir().unwrap();
    init_repo(home.path());
    let other = tempfile::tempdir().unwrap();
    let repo = app_repo(other.path());
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d1 = api.daemon("d1", catalog(home.path(), vec![])).await;
    let mut ws = api.client().await;
    ws.ask(json!({"id":2,"type":"add_project","daemon":"d1","path":repo}))
        .await;
    forget(&mut ws, 3, "d1", APP).await;
    d1.drop_link();
    let again = Daemon::link_state(&api.orchestrator, "d1", Arc::clone(&d1.state));
    again.listed_online(&api.orchestrator).await;
    let rows = registry_when(&mut ws, |rows| placed(rows, "d1", home.path())).await;
    assert!(row(&rows, APP).is_none(), "not resurrected: {rows:?}");

    // A settings save that lands after the forget keeps its setting, placed nowhere: the
    // placement is not brought back.
    let saved = ws
        .ask(json!({"id":4,"type":"update_project","project":APP,
            "patch":{"default_branch":"main"}}))
        .await;
    let app = row(saved["projects"].as_array().unwrap(), APP).cloned();
    assert_eq!(app.unwrap()["placements"], json!([]), "{saved}");
}

/// T005 (FR-004): a daemon that links (not restarted) adds what it lists and loses placements it
/// no longer lists; an entry left empty and unplaced goes.
#[tokio::test(flavor = "multi_thread")]
async fn a_connect_reconciles_the_daemons_placements() {
    let home = tempfile::tempdir().unwrap();
    let repo = app_repo(home.path());
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let stale = "remote:github.com/acme/gone";
    let seeded = ws
        .ask(json!({"id":2,"type":"update_project","project":stale,
            "patch":{"placements":[{"daemon":"d1","path":"/gone"}]}}))
        .await;
    assert!(row(seeded["projects"].as_array().unwrap(), stale).is_some());

    let _d1 = api.daemon("d1", catalog(&repo, vec![])).await;
    let rows = registry_when(&mut ws, |rows| {
        placed(rows, "d1", &repo) && row(rows, stale).is_none()
    })
    .await;
    assert_eq!(rows.len(), 1, "{rows:?}");
}

/// #2460 FR-018: a coordinator's state area is in the daemon's catalog but is no project, so the
/// registry does not take it.
#[tokio::test(flavor = "multi_thread")]
async fn a_coordinators_state_area_is_not_placed() {
    let home = tempfile::tempdir().unwrap();
    let repo = app_repo(home.path());
    let area = home.path().join("coordinator-areas").join("c1");
    std::fs::create_dir_all(&area).unwrap();
    init_repo(&area);
    let mut listed = catalog(&repo, vec![]);
    let tag = micold_core::workspaces::project::CoordinatorAreaTag {
        coordinator: "c1".to_owned(),
        name: "c1".to_owned(),
    };
    listed
        .register_area_project(
            &area,
            tag,
            &micold_core::workspaces::fs_scan::StdFolderScanner::new(),
        )
        .unwrap();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _d1 = api.daemon("d1", listed).await;
    let mut ws = api.client().await;
    let rows = registry_when(&mut ws, |rows| placed(rows, "d1", &repo)).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
}

/// A forgotten daemon's placements go with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_forgotten_daemon_leaves_no_placement() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    drop(FakeDaemon::link(&api.orchestrator, &announcement("a")).await);
    api.orchestrator
        .clock
        .advance(LIVENESS_DEADLINE + Duration::from_secs(1));
    record_when(&api.orchestrator, "a", |r| r["health"] == "offline").await;
    let mut ws = api.client().await;
    let seeded = ws
        .ask(json!({"id":2,"type":"update_project","project":APP,
            "patch":{"placements":[{"daemon":"a","path":"/app"}]}}))
        .await;
    assert!(row(seeded["projects"].as_array().unwrap(), APP).is_some());

    let forgotten = ws
        .ask(json!({"id":3,"type":"forget_daemon","daemon":"a"}))
        .await;

    assert_eq!(forgotten["type"], "ok", "{forgotten}");
    let rows = registry(&mut ws).await;
    assert!(rows.is_empty(), "{rows:?}");
}

/// Waits until the restarted daemon's catalog lists `repo` again.
async fn listed_again(state: &DaemonState, repo: &std::path::Path) {
    within("the placed project is listed again", async {
        while !state
            .catalog_snapshot()
            .projects
            .iter()
            .any(|p| p.path == repo)
        {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
}

/// T005 (research R2): a stateless daemon back after a restart with an empty catalog gets its
/// placed projects again and keeps its placements.
#[tokio::test(flavor = "multi_thread")]
async fn a_restarted_stateless_daemon_keeps_its_placements() {
    let home = tempfile::tempdir().unwrap();
    let repo = app_repo(home.path());
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d1 = Daemon::link_announcing(
        &api.orchestrator,
        "d1",
        Arc::new(DaemonState::new(catalog(&repo, vec![]))),
        |a| a.boot_id = Some("boot-1".to_owned()),
    );
    d1.listed_online(&api.orchestrator).await;
    let mut ws = api.client().await;
    registry_when(&mut ws, |rows| placed(rows, "d1", &repo)).await;

    d1.drop_link();
    let state = Arc::new(DaemonState::new(Catalog::ephemeral()));
    let again = Daemon::link_announcing(&api.orchestrator, "d1", Arc::clone(&state), |a| {
        a.boot_id = Some("boot-2".to_owned());
    });
    again.listed_online(&api.orchestrator).await;
    listed_again(&state, &repo).await;
    // Give the add-only reconcile its turn; the placement is never pruned.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let rows = registry(&mut ws).await;
    assert!(placed(&rows, "d1", &repo), "{rows:?}");
}

/// #2299: the whole stack restarts (`local-stack-down`, then `local-stack`): the orchestrator
/// comes back with the registry's persisted placements (#2277 M1) and the stateless daemon with an
/// empty catalog. A project added before the restart is listed again, from the registry's persisted
/// placement.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_added_is_listed_again_when_orchestrator_and_daemon_both_restart() {
    let home = tempfile::tempdir().unwrap();
    let repo = app_repo(home.path());
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d1 = Daemon::link_announcing(
        &api.orchestrator,
        "d1",
        Arc::new(DaemonState::new(Catalog::ephemeral())),
        |a| a.boot_id = Some("boot-1".to_owned()),
    );
    d1.listed_online(&api.orchestrator).await;
    let mut ws = api.client().await;
    let added = ws
        .ask(json!({"id":2,"type":"add_project","daemon":"d1","path":repo}))
        .await;
    assert_eq!(added["type"], "ok", "{added}");
    drop(ws);
    d1.drop_link();
    let dir = api.stop().await;

    let api = Api::start_tokens_in(dir, fast(), |_, _| {}).await;
    let state = Arc::new(DaemonState::new(Catalog::ephemeral()));
    let again = Daemon::link_announcing(&api.orchestrator, "d1", Arc::clone(&state), |a| {
        a.boot_id = Some("boot-2".to_owned());
    });
    again.listed_online(&api.orchestrator).await;
    listed_again(&state, &repo).await;
}

/// T005 (data-model.md *prune_empty_unplaced*): an empty unplaced entry goes when the orchestrator
/// starts; one with a stored setting stays, placed nowhere.
#[tokio::test]
async fn empty_unplaced_entries_are_swept_on_start() {
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let (empty, kept) = (
        "remote:github.com/acme/empty",
        "remote:github.com/acme/kept",
    );
    ws.ask(json!({"id":2,"type":"update_project","project":empty,"patch":{"placements":[]}}))
        .await;
    ws.ask(json!({"id":3,"type":"update_project","project":kept,
        "patch":{"default_branch":"main"}}))
        .await;
    assert_eq!(registry(&mut ws).await.len(), 2);
    drop(ws);
    let dir = api.stop().await;

    let api = Api::start_tokens_in(dir, fast(), |_, _| {}).await;
    let mut ws = api.client().await;
    let rows = registry(&mut ws).await;
    assert!(row(&rows, empty).is_none(), "{rows:?}");
    assert_eq!(row(&rows, kept).unwrap()["placements"], json!([]));
}
