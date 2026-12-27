//! The daemon finds what git says about a project's worktrees each time it lists them: one made
//! behind its back appears, and those of a project that is no repository any more go
//! with their folders.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use micold_core::platform::protocol::messages::CatalogSnapshot;
use micold_core::platform::settings::JsonFileSettingsStore;
use micold_core::workspaces::project::{Availability, Project};
use micold_core::workspaces::store::{JsonFileStore, ProjectStore};
use micold_core::workspaces::workspace::Workspace;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;

/// Init a real git repo with one commit (so `HEAD` exists for `git worktree add`).
fn init_git_repo(dir: &Path) {
    let run = |args: &[&str]| {
        let ok = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .expect("git runs")
            .status
            .success();
        assert!(ok, "git {args:?} failed");
    };
    run(&["init", "-q"]);
    run(&["config", "user.email", "t@t.test"]);
    run(&["config", "user.name", "T"]);
    run(&["commit", "-q", "--allow-empty", "-m", "root"]);
}

/// Create a worktree the way something *other than this application* would: a plain `git worktree
/// add` in the repository, with the daemon neither asked nor told.
fn git_worktree_add(repo: &Path, dir_name: &str, branch: &str) {
    let target = repo.join(".claude/worktrees").join(dir_name);
    std::fs::create_dir_all(target.parent().unwrap()).expect("worktrees root");
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["worktree", "add", "-b", branch])
        .arg(&target)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git worktree add failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A catalog holding one git-repo project rooted at `project_dir`, persisted to `store_dir`.
fn catalog_with_project(project_dir: &Path, store_dir: &Path) -> Catalog {
    let workspace = Workspace {
        projects: vec![Project::new(
            project_dir.to_path_buf(),
            true, // is_git_repo
            Availability::Available,
        )],
        active: Some(project_dir.to_path_buf()),
        sessions: BTreeMap::new(),
        worktree_names: BTreeMap::new(),
        ..Default::default()
    };
    let projects_path = store_dir.join("projects.json");
    JsonFileStore::at(projects_path.clone())
        .save(&workspace)
        .unwrap();
    Catalog::load(
        Box::new(JsonFileStore::at(projects_path)),
        Box::new(JsonFileSettingsStore::at(store_dir.join("settings.json"))),
    )
}

/// The worktree directory names the daemon reports for `project` in a snapshot.
fn worktrees_for(snapshot: &CatalogSnapshot, project: &Path) -> Vec<String> {
    snapshot
        .projects
        .iter()
        .find(|p| p.path == project)
        .map(|p| p.worktrees.iter().map(|w| w.dir_name.clone()).collect())
        .unwrap_or_default()
}

#[test]
fn a_worktree_made_behind_the_daemons_back_is_found() {
    let (project, store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    init_git_repo(project.path());
    let state = DaemonState::new(catalog_with_project(project.path(), store.path()));
    state.refresh_worktrees(project.path());
    git_worktree_add(project.path(), "outside", "feat/outside");
    assert!(
        worktrees_for(&state.catalog_snapshot(), project.path()).is_empty(),
        "precondition: nothing watches the repository"
    );

    state.refresh_worktrees(project.path());

    assert_eq!(
        worktrees_for(&state.catalog_snapshot(), project.path()),
        ["outside"]
    );
}

#[test]
fn a_project_that_is_no_repository_any_more_is_emptied() {
    let (project, store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    init_git_repo(project.path());
    let state = DaemonState::new(catalog_with_project(project.path(), store.path()));
    git_worktree_add(project.path(), "gone-soon", "feat/gone-soon");
    state.refresh_worktrees(project.path());
    assert_eq!(
        worktrees_for(&state.catalog_snapshot(), project.path()),
        ["gone-soon"],
        "precondition: it was found"
    );

    // Its worktree folders go with it: a folder that is left is listed as one, git or not.
    std::fs::remove_dir_all(project.path().join(".git")).expect("remove .git");
    std::fs::remove_dir_all(project.path().join(".claude")).expect("remove the worktrees");
    state.refresh_worktrees(project.path());

    assert!(worktrees_for(&state.catalog_snapshot(), project.path()).is_empty());
}
