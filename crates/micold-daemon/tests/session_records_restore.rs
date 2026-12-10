//! A stateless daemon keeps one record per session on its volume and restores them before it
//! discovers conversations (#2309, FR-007, FR-008, FR-009, US3). Its own binary: the providers read
//! their store from the environment.

use std::path::{Path, PathBuf};

use micold_core::occupancy::Additional;
use micold_core::protocol::messages::SessionSummary;
use micold_core::session::{AiCli, PermissionMode, SessionKind};
use micold_daemon::catalog::Catalog;
use micold_daemon::state::DaemonState;

fn project() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    std::fs::create_dir(repo.path().join(".git")).unwrap();
    repo
}

/// A daemon started on `data`: stateless, with its project adopted, as an orchestrated one is.
fn start(data: &Path, project: &Path) -> DaemonState {
    let state = DaemonState::new(Catalog::ephemeral());
    state.go_stateless(data);
    state.adopt_ordered_project(project);
    state
}

fn sessions(state: &DaemonState, project: &Path) -> Vec<SessionSummary> {
    state
        .catalog_snapshot()
        .projects
        .into_iter()
        .find(|p| p.path == project)
        .map(|p| p.sessions)
        .unwrap_or_default()
}

/// Everything queued reaches the disk, as it does before the process ends.
fn settle(state: &DaemonState) {
    state.flush_session_records();
}

fn create(state: &DaemonState, project: &Path, dir: &str, mode: PermissionMode) -> uuid::Uuid {
    state
        .create_session_in_mode(
            project,
            dir,
            AiCli::ClaudeCode,
            SessionKind::Structured,
            mode,
            Additional::default(),
        )
        .unwrap()
        .0
}

#[test]
fn a_never_prompted_session_keeps_its_mode_across_a_restart() {
    let (repo, data) = (project(), tempfile::tempdir().unwrap());
    let before = start(data.path(), repo.path());
    let id = create(&before, repo.path(), "", PermissionMode::Plan);
    settle(&before);
    drop(before);

    let after = start(data.path(), repo.path());
    assert_eq!(after.discover_external_sessions(repo.path()), 1);
    let listed = sessions(&after, repo.path());
    assert_eq!(listed.len(), 1, "AS2: listed though never prompted");
    assert_eq!(listed[0].id.0, id, "AS1: the same id");
    assert_eq!(listed[0].permission_mode, PermissionMode::Plan, "not Auto");
    assert!(listed[0].main, "the main flag is the recorded one");
}

#[test]
fn a_closed_session_is_not_restored() {
    let (repo, data) = (project(), tempfile::tempdir().unwrap());
    let before = start(data.path(), repo.path());
    let id = create(&before, repo.path(), "", PermissionMode::Default);
    settle(&before);
    before
        .delete_session(micold_core::session::SessionId::from_uuid(id))
        .unwrap();
    settle(&before);
    drop(before);

    let after = start(data.path(), repo.path());
    after.discover_external_sessions(repo.path());
    assert!(sessions(&after, repo.path()).is_empty(), "AS5");
}

#[test]
fn an_empty_volume_starts_empty() {
    let (repo, data) = (project(), tempfile::tempdir().unwrap());
    let state = start(data.path(), repo.path());
    assert_eq!(state.discover_external_sessions(repo.path()), 0);
    assert!(sessions(&state, repo.path()).is_empty());
}

#[test]
fn a_record_of_a_project_whose_folder_is_gone_is_not_listed_and_its_file_is_kept() {
    let (repo, data) = (project(), tempfile::tempdir().unwrap());
    let kept: PathBuf = {
        let before = start(data.path(), repo.path());
        let id = create(&before, repo.path(), "", PermissionMode::Default);
        settle(&before);
        data.path()
            .join(micold_daemon::session_records::DIR)
            .join(format!("{id}.json"))
    };
    let gone = repo.path().to_path_buf();
    drop(repo);
    let after = DaemonState::new(Catalog::ephemeral());
    after.go_stateless(data.path());
    assert_eq!(after.discover_external_sessions(&gone), 0);
    assert!(
        kept.exists(),
        "the record stays for when the folder returns"
    );
}

#[test]
fn a_session_is_removed_with_its_project() {
    let (repo, data) = (project(), tempfile::tempdir().unwrap());
    let state = start(data.path(), repo.path());
    let id = create(&state, repo.path(), "", PermissionMode::Default);
    settle(&state);
    let file = data
        .path()
        .join(micold_daemon::session_records::DIR)
        .join(format!("{id}.json"));
    assert!(file.exists());
    state.forget_project(repo.path()).unwrap();
    settle(&state);
    assert!(!file.exists(), "FR-007");
}
