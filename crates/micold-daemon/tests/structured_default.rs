//! #2225 T003 (FR-001, FR-008): the daemon's core create path decides a new session's kind. A
//! Claude Code session created with `structured` omitted is structured in Auto, never Bypass; an
//! explicit `false` keeps today's terminal session in Default. Non-Claude CLIs (T007) stay
//! terminal when omitted and are refused, with nothing written, on an explicit `true` (FR-005).

use micold_core::workspaces::depth::{Depth, Standing};
use std::collections::BTreeMap;
use std::path::Path;

use micold_core::platform::settings::JsonFileSettingsStore;
use micold_core::sessions::occupancy::Additional;
use micold_core::sessions::session::{AiCli, KindRefusal, PermissionMode, SessionId, SessionKind};
use micold_core::workspaces::project::{Availability, Project};
use micold_core::workspaces::store::{JsonFileStore, ProjectStore};
use micold_core::workspaces::workspace::Workspace;
use micold_daemon::platform::catalog::{Catalog, CreateSessionError};
use micold_daemon::platform::state::DaemonState;

/// A daemon whose saved catalog has `project` and no session.
fn daemon(store: &Path, project: &Path) -> DaemonState {
    JsonFileStore::at(store.join("projects.json"))
        .save(&Workspace {
            projects: vec![Project::new(
                project.to_path_buf(),
                true,
                Availability::Available,
            )],
            active: Some(project.to_path_buf()),
            sessions: BTreeMap::new(),
            worktree_names: BTreeMap::new(),
            ..Default::default()
        })
        .unwrap();
    DaemonState::new(load(store))
}

/// The kind and permission mode `id` was persisted with, read back from `store`.
fn recorded(store: &Path, project: &Path, id: SessionId) -> (SessionKind, PermissionMode) {
    let catalog = load(store);
    let session = catalog
        .sessions_for(project)
        .iter()
        .find(|s| s.id == id)
        .cloned()
        .expect("the session is recorded");
    (session.kind, session.permission_mode)
}

/// The number of sessions persisted for `project`.
fn count(store: &Path, project: &Path) -> usize {
    load(store).sessions_for(project).len()
}

fn load(store: &Path) -> Catalog {
    Catalog::load(
        Box::new(JsonFileStore::at(store.join("projects.json"))),
        Box::new(JsonFileSettingsStore::at(store.join("settings.json"))),
    )
}

#[test]
fn a_claude_session_with_structured_omitted_is_structured_in_auto() {
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let state = daemon(store.path(), project.path());
    let id = state
        .create_session(
            project.path(),
            "",
            AiCli::ClaudeCode,
            None,
            Additional::No,
            Standing::worker(Depth(0)),
        )
        .expect("created");
    let (kind, mode) = recorded(store.path(), project.path(), id);
    assert_eq!(kind, SessionKind::Structured);
    assert_eq!(mode, PermissionMode::Auto, "Auto, never Bypass (FR-008)");
    assert_eq!(state.session_kind(id), Some(SessionKind::Structured));
}

#[test]
fn a_claude_session_with_structured_false_stays_terminal_in_default() {
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let state = daemon(store.path(), project.path());
    let id = state
        .create_session(
            project.path(),
            "",
            AiCli::ClaudeCode,
            Some(false),
            Additional::No,
            Standing::worker(Depth(0)),
        )
        .expect("created");
    assert_eq!(
        recorded(store.path(), project.path(), id),
        (SessionKind::Terminal, PermissionMode::Default)
    );
}

/// T007 (FR-005): a CLI with no structured mode is terminal when omitted or `false`, and an
/// explicit `true` is refused with the reason before anything is written.
#[test]
fn a_cli_without_a_structured_mode_is_terminal_and_refuses_an_explicit_true() {
    for cli in [AiCli::Codex, AiCli::OpenCode, AiCli::Copilot, AiCli::Pi] {
        let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let state = daemon(store.path(), project.path());
        for structured in [None, Some(false)] {
            let id = state
                .create_session(
                    project.path(),
                    "",
                    cli,
                    structured,
                    Additional::Yes,
                    Standing::worker(Depth(0)),
                )
                .expect("created");
            assert_eq!(
                recorded(store.path(), project.path(), id),
                (SessionKind::Terminal, PermissionMode::Default),
                "{cli:?} {structured:?}"
            );
        }
        let before = count(store.path(), project.path());
        let refused = state.create_session(
            project.path(),
            "",
            cli,
            Some(true),
            Additional::Yes,
            Standing::worker(Depth(0)),
        );
        assert!(
            matches!(refused, Err(CreateSessionError::Kind(KindRefusal::NotSupported(c))) if c == cli),
            "{cli:?}: {refused:?}"
        );
        assert_eq!(
            count(store.path(), project.path()),
            before,
            "no record written"
        );
    }
}

/// #2740 (jaro's rule): Claude Code stays the only backend a user can pick until Antigravity's
/// sign-in lands (T027), so the daemon refuses a CLI outside `provider::offered()` on every create
/// path, whatever a client puts on the wire, and writes nothing.
#[test]
fn a_cli_that_is_not_offered_is_refused_on_every_create_path() {
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let state = daemon(store.path(), project.path());
    let cli = AiCli::Antigravity;
    assert!(!micold_core::sessions::provider::offered().any(|offered| offered == cli));
    for structured in [None, Some(true), Some(false)] {
        let refused = state.create_session(
            project.path(),
            "",
            cli,
            structured,
            Additional::Yes,
            Standing::worker(Depth(0)),
        );
        assert!(
            matches!(refused, Err(CreateSessionError::Kind(KindRefusal::NotOffered(c))) if c == cli),
            "{structured:?}: {refused:?}"
        );
    }
    for kind in [SessionKind::Structured, SessionKind::Terminal] {
        let refused = state.create_session_of_kind(
            project.path(),
            "",
            cli,
            kind,
            Additional::Yes,
            Standing::worker(Depth(0)),
        );
        assert!(
            matches!(refused, Err(CreateSessionError::Kind(KindRefusal::NotOffered(c))) if c == cli),
            "{kind:?}: {refused:?}"
        );
    }
    assert_eq!(count(store.path(), project.path()), 0, "no record written");
    assert!(
        micold_daemon::platform::catalog::new_session_kind(cli, None).is_err(),
        "a recovered conversation is not adopted either"
    );
}

/// #2740 L3: a stored record of a CLI that is not offered (a hand edit, or a later build's file) is
/// refused at start, where the create paths' check cannot reach it.
#[test]
fn a_stored_session_of_a_cli_that_is_not_offered_is_refused_at_start() {
    use micold_core::sessions::session::{Session, SessionLocation};
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let session = Session::start_new_of_kind(
        SessionLocation::Default,
        AiCli::Antigravity,
        SessionKind::Structured,
    );
    let id = session.id;
    JsonFileStore::at(store.path().join("projects.json"))
        .save(&Workspace {
            projects: vec![Project::new(
                project.path().to_path_buf(),
                true,
                Availability::Available,
            )],
            active: Some(project.path().to_path_buf()),
            sessions: BTreeMap::from([(project.path().to_path_buf(), vec![session])]),
            worktree_names: BTreeMap::new(),
            ..Default::default()
        })
        .unwrap();
    let state = DaemonState::new(load(store.path()));
    let err = state
        .start_session(id, micold_core::sessions::terminal::LaunchMode::Fresh)
        .expect_err("not offered");
    assert_eq!(err.kind(), std::io::ErrorKind::Unsupported, "{err}");
    assert!(err.to_string().contains("not available yet"), "{err}");
}
