//! #2098 (T010): `ChangeList` and `ChangeDiff` sent to the daemon answer the read results, and a
//! refusal carries its reason code as the error's `detail`.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use futures_util::{SinkExt, StreamExt};
use micold_core::project::{Availability, Project};
use micold_core::protocol::codec::Frame;
use micold_core::protocol::messages::{
    ChangeBase, ChangeFileDiff, ClientMsg, DaemonMsg, ErrorKind, OperationResult,
};
use micold_core::settings::JsonFileSettingsStore;
use micold_core::store::{JsonFileStore, ProjectStore};
use micold_core::workspace::Workspace;
use micold_daemon::catalog::Catalog;
use micold_daemon::state::DaemonState;

#[path = "support/conn.rs"]
mod conn;
use conn::{connect, Client};

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

fn state_for(store: &Path, project: &Path, is_git: bool) -> Arc<DaemonState> {
    let projects_path = store.join("projects.json");
    let workspace = Workspace {
        projects: vec![Project::new(
            project.to_path_buf(),
            is_git,
            Availability::Available,
        )],
        active: Some(project.to_path_buf()),
        ..Default::default()
    };
    JsonFileStore::at(projects_path.clone())
        .save(&workspace)
        .unwrap();
    let catalog = Catalog::load(
        Box::new(JsonFileStore::at(projects_path)),
        Box::new(JsonFileSettingsStore::at(store.join("settings.json"))),
    );
    Arc::new(DaemonState::new(catalog))
}

/// A repository with a commit and a worktree `alpha` holding an uncommitted file.
fn repo_with_worktree(project: &Path) {
    git(project, &["init", "-q", "-b", "main"]);
    git(project, &["config", "user.email", "t@t.test"]);
    git(project, &["config", "user.name", "T"]);
    std::fs::write(project.join("a.txt"), "a\n").unwrap();
    git(project, &["add", "-A"]);
    git(project, &["commit", "-q", "-m", "root"]);
    let target = project.join(".claude/worktrees/alpha");
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    git(
        project,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "alpha",
            target.to_str().unwrap(),
        ],
    );
    std::fs::write(target.join("new.txt"), "x\ny\n").unwrap();
}

async fn ask(client: &mut Client, msg: ClientMsg, req: u64) -> DaemonMsg {
    client.send(Frame::Control(msg)).await.unwrap();
    loop {
        match client.next().await.expect("stream open").unwrap() {
            Frame::Control(
                m @ (DaemonMsg::OperationOk { req: r, .. }
                | DaemonMsg::OperationError { req: r, .. }),
            ) if r == req => return m,
            _ => continue,
        }
    }
}

fn list(req: u64, project: &Path, worktree: Option<&str>) -> ClientMsg {
    ClientMsg::ChangeList {
        req,
        project: project.to_path_buf(),
        worktree: worktree.map(str::to_owned),
    }
}

fn refusal(reply: DaemonMsg) -> (ErrorKind, Option<String>) {
    match reply {
        DaemonMsg::OperationError { kind, detail, .. } => (kind, detail),
        other => panic!("not an error: {other:?}"),
    }
}

#[tokio::test]
async fn a_worktree_and_the_root_answer_the_change_reads() {
    let store = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    repo_with_worktree(project.path());
    let state = state_for(store.path(), project.path(), true);
    state.refresh_worktrees(project.path());
    let mut client = connect(&state).await;

    let DaemonMsg::OperationOk {
        result: OperationResult::ChangeList { base, files, .. },
        ..
    } = ask(&mut client, list(1, project.path(), Some("alpha")), 1).await
    else {
        panic!("worktree list");
    };
    assert_eq!(
        base,
        ChangeBase::MergeBase {
            branch: "main".into()
        }
    );
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "new.txt");

    let DaemonMsg::OperationOk {
        result: OperationResult::ChangeList { base, files, .. },
        ..
    } = ask(&mut client, list(2, project.path(), None), 2).await
    else {
        panic!("root list");
    };
    assert_eq!(base, ChangeBase::Head);
    assert!(files.is_empty(), "{files:?}");

    let diff = ClientMsg::ChangeDiff {
        req: 3,
        project: project.path().to_path_buf(),
        worktree: Some("alpha".into()),
        path: "new.txt".into(),
        from: None,
        force_large: false,
    };
    let DaemonMsg::OperationOk {
        result: OperationResult::ChangeDiff { diff },
        ..
    } = ask(&mut client, diff, 3).await
    else {
        panic!("diff");
    };
    assert!(matches!(diff, ChangeFileDiff::Text { hunks } if hunks.len() == 1));
}

#[tokio::test]
async fn refusals_carry_the_reason_code_as_detail() {
    let store = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    repo_with_worktree(project.path());
    let state = state_for(store.path(), project.path(), true);
    state.refresh_worktrees(project.path());
    let mut client = connect(&state).await;

    let bad_path = ClientMsg::ChangeDiff {
        req: 1,
        project: project.path().to_path_buf(),
        worktree: None,
        path: "../x".into(),
        from: None,
        force_large: false,
    };
    assert_eq!(
        refusal(ask(&mut client, bad_path, 1).await),
        (ErrorKind::Refused, Some("invalid_path".into()))
    );

    let unknown = list(2, Path::new("/no/such/project"), None);
    assert_eq!(
        refusal(ask(&mut client, unknown, 2).await).0,
        ErrorKind::NotFound
    );
    let unknown = list(3, project.path(), Some("nope"));
    assert_eq!(
        refusal(ask(&mut client, unknown, 3).await).0,
        ErrorKind::NotFound
    );

    std::fs::remove_dir_all(project.path().join(".claude/worktrees/alpha")).unwrap();
    assert_eq!(
        refusal(ask(&mut client, list(4, project.path(), Some("alpha")), 4).await),
        (ErrorKind::Refused, Some("worktree_dir_gone".into()))
    );
}

#[tokio::test]
async fn a_project_that_is_not_a_repository_is_refused() {
    let store = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let state = state_for(store.path(), project.path(), false);
    let mut client = connect(&state).await;
    assert_eq!(
        refusal(ask(&mut client, list(1, project.path(), None), 1).await),
        (ErrorKind::Refused, Some("not_a_repository".into()))
    );
}
