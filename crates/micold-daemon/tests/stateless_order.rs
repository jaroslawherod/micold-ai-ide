//! #2126 M9 (FR-023, US8): a daemon outside local mode keeps no catalog, so after a restart it
//! lists no project; a work order for a repository on its disk is still served, because the order
//! names the project and the daemon adopts it in memory. Local mode keeps its catalog.
// unix-only: a real `git` repository and worktree.
#![cfg(unix)]

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use micold_core::coordination::work_order::{build_work_order, OrderRequest, TaskId};
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{ClientMsg, DaemonMsg, OperationResult};
use micold_core::workspaces::project_identity::ProjectIdentity;
use micold_core::workspaces::project_registry::{ProjectEntry, ProjectTokenChoice};
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;

#[path = "support/conn.rs"]
mod conn;
use conn::connect;

const BOUND: Duration = Duration::from_secs(20);

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    git(
        dir.path(),
        &[
            "-c",
            "user.name=root",
            "-c",
            "user.email=root@root.test",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "root",
        ],
    );
    git(
        dir.path(),
        &["remote", "add", "origin", "https://github.com/acme/app.git"],
    );
    dir
}

/// Send a worktree order for `project` and the daemon's answer.
async fn order_worktree(state: &Arc<DaemonState>, project: &Path) -> DaemonMsg {
    let mut client = connect(state).await;
    let entry = ProjectEntry::new(ProjectIdentity::new("remote:github.com/acme/app").unwrap());
    let built = build_work_order(
        &entry,
        &ProjectTokenChoice::None,
        OrderRequest {
            task_id: TaskId::generate(),
            branch: "9-restart".into(),
            mode: micold_core::workspaces::worktree::CreateMode::NewBranch,
            issue: None,
            session: None,
        },
    )
    .unwrap();
    client
        .send(Frame::Control(ClientMsg::WorkOrder {
            req: 1,
            project: project.to_path_buf(),
            order: Box::new(built.order),
        }))
        .await
        .unwrap();
    tokio::time::timeout(BOUND, async {
        loop {
            match client.next().await.expect("stream open").unwrap() {
                Frame::Control(
                    answer @ (DaemonMsg::OperationOk { req: 1, .. }
                    | DaemonMsg::OperationError { req: 1, .. }),
                ) => return answer,
                _ => continue,
            }
        }
    })
    .await
    .expect("the order is answered")
}

/// A restarted stateless daemon lists no project, and still serves an order for one on its disk.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stateless_daemon_serves_an_order_for_a_project_it_does_not_list() {
    let project = repo();
    let state = Arc::new(DaemonState::new(Catalog::ephemeral()));
    assert!(state.catalog_snapshot().projects.is_empty());
    match order_worktree(&state, project.path()).await {
        DaemonMsg::OperationOk {
            result: OperationResult::WorktreeCreated { .. },
            ..
        } => {}
        other => panic!("the order was not served: {other:?}"),
    }
    assert_eq!(
        state.catalog_snapshot().projects.len(),
        1,
        "adopted in memory"
    );
}

/// An order for a path that is no git repository is refused and adopts nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_order_for_a_folder_that_is_no_repository_adopts_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let state = Arc::new(DaemonState::new(Catalog::ephemeral()));
    assert!(matches!(
        order_worktree(&state, folder.path()).await,
        DaemonMsg::OperationError { .. }
    ));
    assert!(state.catalog_snapshot().projects.is_empty());
}

/// Local mode regression (Constitution IV): a daemon that keeps its own catalog does not adopt a
/// project an order names; the user adds projects there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn local_mode_keeps_its_catalog_and_adopts_nothing_from_an_order() {
    use micold_core::platform::settings::JsonFileSettingsStore;
    use micold_core::workspaces::store::FakeProjectStore;
    use micold_core::workspaces::workspace::Workspace;
    let project = repo();
    let store = tempfile::tempdir().unwrap();
    let state = Arc::new(DaemonState::new(Catalog::load(
        Box::new(FakeProjectStore::loaded(Workspace::default())),
        Box::new(JsonFileSettingsStore::at(
            store.path().join("settings.json"),
        )),
    )));
    assert!(matches!(
        order_worktree(&state, project.path()).await,
        DaemonMsg::OperationError { .. }
    ));
    assert!(state.catalog_snapshot().projects.is_empty());
}
