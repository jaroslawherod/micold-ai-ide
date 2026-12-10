//! #2309 M1 (US2, FR-004, FR-006, SC-004): the orchestrator's task book and the boot ids it saw
//! live on its store, so a replaced orchestrator still lists a running task, and tells a daemon
//! that restarted meanwhile from one that did not.
// unix-only: the fixtures run `git`, task sockets and the POSIX stand-in CLI.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;

use crate::linked_daemon::Daemon;
use crate::structured::fake_stream_cli;
use crate::ws_clone_token::{add_org_token, daemon, stand, ORG_TOKEN};
use crate::ws_stateless_restart::{interrupted, project, served};
use crate::ws_support::{fast, Api};

/// A stack with one running location task on `d1`; the orchestrator is then stopped as a deleted
/// pod stops it, and a new one starts on the same data directory. Returns it, the daemon's state,
/// the project id and the project's path on the daemon.
async fn replaced_orchestrator() -> (Api, Arc<micold_daemon::state::DaemonState>, String, PathBuf) {
    replaced_orchestrator_seeded(|_, _, _| {}).await
}

/// As [`replaced_orchestrator`], `seed` having written to the store (data dir, project id, project
/// path) before the new orchestrator starts.
async fn replaced_orchestrator_seeded(
    seed: impl FnOnce(&Path, &str, &Path) + Send,
) -> (Api, Arc<micold_daemon::state::DaemonState>, String, PathBuf) {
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
    add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let placed = ws
        .ask(
            json!({"id":3,"type":"update_project","project":"remote:github.com/max-speed/max-speed",
            "patch":{"placements":[{"daemon":"d1","path":s.home.path().to_str().unwrap()}]}}),
        )
        .await;
    assert_eq!(placed["type"], "project_registry", "{placed}");
    let made = ws
        .ask(
            json!({"id":4,"type":"create_session","daemon":"d1","project":one,
            "location":format!("{one}#"),"kind":"terminal"}),
        )
        .await;
    assert_eq!(made["type"], "session_created", "{made}");
    assert_eq!(served(&d, &one).as_deref(), Some(ORG_TOKEN));
    // The write to the store is queued behind the change; give it a moment.
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop(ws);
    d.drop_link();
    let state = Arc::clone(&d.state);
    drop(d);
    let dir = api.stop().await;
    let home = s.home.path().to_path_buf();
    // Keep the stand alive for the second orchestrator's daemon.
    std::mem::forget(s);
    let seeded = one.clone();
    let at = home.clone();
    (
        Api::start_tokens_in(dir, fast(), move |data_dir, _| seed(data_dir, &seeded, &at)).await,
        state,
        one,
        home,
    )
}

/// US2 AS1: the daemon is back with the boot id it had: the task is still running, not lost.
#[tokio::test(flavor = "multi_thread")]
async fn a_replaced_orchestrator_lists_the_running_task_while_its_daemon_did_not_restart() {
    let _quiet = crate::support::children_quiet().await;
    let (api, state, one, _) = replaced_orchestrator().await;
    let mut ws = api.client().await;
    let d = Daemon::link_announcing(&api.orchestrator, "d1", state, |_| {});
    d.listed_online(&api.orchestrator).await;
    assert!(
        interrupted(&mut ws, 20).await.is_empty(),
        "running, not interrupted"
    );
    // It is a task of the book (it is interrupted by the next restart), so it was not forgotten.
    let d = crate::ws_stateless_restart::restart(&api, &d, "boot-after").await;
    let listed = interrupted(&mut ws, 21).await;
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0]["project"], one);
    drop(d);
}

/// #2309 US4 AS1, AS2 (FR-010): the orchestrator alone restarts while a task holds token T, and T
/// is then replaced: the daemon holding the task gets the new value. A task that had ended is not
/// restored from its note.
#[tokio::test(flavor = "multi_thread")]
async fn a_token_replaced_after_an_orchestrator_restart_reaches_the_running_task() {
    let _quiet = crate::support::children_quiet().await;
    let (api, state, one, _) = replaced_orchestrator().await;
    let mut ws = api.client().await;
    let d = Daemon::link_announcing(&api.orchestrator, "d1", state, |_| {});
    d.listed_online(&api.orchestrator).await;
    assert!(interrupted(&mut ws, 20).await.is_empty(), "not a restart");
    let listed = ws.ask(json!({"id":21,"type":"list_github_tokens"})).await;
    let token = listed["tokens"]
        .as_array()
        .and_then(|t| t.iter().find(|t| t["name"] == "org"))
        .and_then(|t| t["id"].as_str())
        .unwrap_or_else(|| panic!("no org token: {listed}"))
        .to_owned();
    let replaced = ws
        .ask(json!({"id":22,"type":"replace_github_token","token":token,
            "value":"fake-good-replacement-for-the-org","owner":"max-speed"}))
        .await;
    assert!(replaced["tokens"].is_array(), "{replaced}");
    crate::support::within("the replaced token reaches the task", async {
        while served(&d, &one).as_deref() != Some("fake-good-replacement-for-the-org") {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
}

/// US2 AS1, SC-004: the daemon restarted while the orchestrator was down: the task is interrupted.
#[tokio::test(flavor = "multi_thread")]
async fn a_replaced_orchestrator_lists_the_task_interrupted_when_its_daemon_restarted_too() {
    let _quiet = crate::support::children_quiet().await;
    let (api, state, _, _) = replaced_orchestrator().await;
    let mut ws = api.client().await;
    let d = Daemon::link_announcing(&api.orchestrator, "d1", state, |a| {
        a.boot_id = Some("another-boot".to_owned());
    });
    d.listed_online(&api.orchestrator).await;
    let listed = interrupted(&mut ws, 20).await;
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0]["daemon"], "d1");
}

/// US2 AS3: with no saved book a first connecting daemon is listed once: its placements are
/// listed on it, as for a restart.
#[tokio::test(flavor = "multi_thread")]
async fn with_no_saved_book_a_first_connecting_daemon_counts_as_restarted() {
    let book = micold_daemon::orchestrator::task_book::TaskBook::default();
    let (_, _, restarted) = book.observe_restart("d1", Some("boot-1"));
    assert!(restarted);
    let (_, _, again) = book.observe_restart("d1", Some("boot-1"));
    assert!(!again, "listed once");
}

/// US2 AS1, SC-004, FR-006 (T013): both processes restarted: the task is interrupted, and the
/// daemon, back with an empty catalog, is given its placed projects once; a link that follows
/// with the same boot id lists them no more.
#[tokio::test(flavor = "multi_thread")]
async fn both_processes_restart_and_the_placements_are_listed_once() {
    let _quiet = crate::support::children_quiet().await;
    let (api, _, _, home) = replaced_orchestrator().await;
    let mut ws = api.client().await;
    let empty = Arc::new(micold_daemon::state::DaemonState::new(
        micold_daemon::catalog::Catalog::ephemeral(),
    ));
    let d = Daemon::link_announcing(&api.orchestrator, "d1", Arc::clone(&empty), |a| {
        a.boot_id = Some("another-boot".to_owned());
    });
    d.listed_online(&api.orchestrator).await;
    assert_eq!(interrupted(&mut ws, 20).await.len(), 1);
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while !empty
        .catalog_snapshot()
        .projects
        .iter()
        .any(|p| p.path == home)
    {
        assert!(std::time::Instant::now() < deadline, "never listed again");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    // The same process dials again: it is not a restart, so nothing is listed on it again.
    d.drop_link();
    let again = Daemon::link_announcing(&api.orchestrator, "d1", Arc::clone(&empty), |a| {
        a.boot_id = Some("another-boot".to_owned());
    });
    again.listed_online(&api.orchestrator).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(empty.catalog_snapshot().projects.len(), 1, "listed once");
}

/// FR-003: a generated-id row (the order of a worktree) the orchestrator saved interrupted ends
/// as the one live task of its location when restarted: no pending row is left beside it.
#[tokio::test(flavor = "multi_thread")]
async fn restarting_a_generated_id_task_leaves_one_live_task() {
    let _quiet = crate::support::children_quiet().await;
    use micold_daemon::orchestrator::task_book::{TaskRow, TaskState};
    let (api, state, one, _) = replaced_orchestrator_seeded(|data_dir, project, home| {
        let store = book_in(data_dir);
        store
            .put(&TaskRow {
                daemon: "d1".into(),
                task: micold_core::work_order::TaskId::generate(),
                project: project.to_owned(),
                identity: micold_core::project_identity::ProjectIdentity::default(),
                path: home.to_path_buf(),
                dir: String::new(),
                state: TaskState::Interrupted,
                restarted: false,
            })
            .unwrap();
    })
    .await;
    let mut ws = api.client().await;
    let d = Daemon::link_announcing(&api.orchestrator, "d1", state, |_| {});
    d.listed_online(&api.orchestrator).await;
    let listed = interrupted(&mut ws, 20).await;
    assert_eq!(listed.len(), 1, "{listed:?}");
    let task = listed[0]["task"].as_str().expect("task").to_owned();
    let restarted = ws
        .ask(json!({"id":21,"type":"restart_task","daemon":"d1","task":task}))
        .await;
    assert_eq!(restarted["type"], "ok", "{restarted}");
    assert!(interrupted(&mut ws, 22).await.is_empty());
    tokio::time::sleep(Duration::from_millis(500)).await;
    drop((ws, d));
    let dir = api.stop().await;
    let rows = std::thread::scope(|s| {
        s.spawn(|| book_in(dir.path()).load().unwrap().rows)
            .join()
            .unwrap()
    });
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        rows[0].task,
        micold_core::work_order::TaskId::for_location(&format!("{one}#")),
        "{rows:?}"
    );
    assert_eq!(rows[0].state, TaskState::Running, "{rows:?}");
}

fn book_in(dir: &Path) -> micold_daemon::orchestrator::db::task_book::SqlTaskBookStore {
    micold_daemon::orchestrator::db::task_book::SqlTaskBookStore::new(
        micold_daemon::orchestrator::db::StoreHandle::open_sqlite(dir).unwrap(),
        micold_core::orchestrator::TenantId::default(),
    )
}
