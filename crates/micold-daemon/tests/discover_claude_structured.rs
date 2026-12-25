//! A conversation recovered from a daemon's volume is the kind of session a new one is (#2309,
//! FR-001, US1): a Claude Code conversation is structured, in Auto, and resumes; any other CLI's
//! stays a terminal session. Its own binary: the providers read their store from the environment.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use micold_core::platform::settings::JsonFileSettingsStore;
use micold_core::sessions::session::{
    AiCli, PermissionMode, Session, SessionId, SessionKind, SessionLocation,
};
use micold_core::workspaces::project::{Availability, Project};
use micold_core::workspaces::store::{JsonFileStore, ProjectStore};
use micold_core::workspaces::workspace::Workspace;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;
use uuid::Uuid;

/// One scratch home for the providers of this binary; each test seeds under its own project path.
fn home() -> &'static Path {
    static HOME: OnceLock<tempfile::TempDir> = OnceLock::new();
    HOME.get_or_init(|| {
        let home = tempfile::tempdir().unwrap();
        std::env::set_var("CLAUDE_CONFIG_DIR", home.path().join("claude"));
        std::env::set_var("COPILOT_HOME", home.path().join("copilot"));
        home
    })
    .path()
}

fn encoded(cwd: &Path) -> String {
    cwd.to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

fn seed_claude(project: &Path, id: Uuid) {
    let cwd = SessionLocation::Default.cwd(project);
    let dir = home().join("claude/projects").join(encoded(&cwd));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{id}.jsonl")),
        "{\"type\":\"ai-title\",\"aiTitle\":\"Earlier work\"}\n\
         {\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"hello\"}}\n\
         {\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"hi\"}]}}\n",
    )
    .unwrap();
}

fn seed_copilot(project: &Path, id: Uuid) {
    let cwd = SessionLocation::Default.cwd(project);
    let hashed =
        micold_core::platform::protocol::hashing::sha256_hex(cwd.to_string_lossy().as_bytes());
    let index = home().join("copilot/sidebar-sessions-state");
    std::fs::create_dir_all(&index).unwrap();
    std::fs::write(
        index.join(format!("{hashed}.json")),
        format!("{{\"schemaVersion\":1,\"sessionIds\":[\"{id}\"]}}"),
    )
    .unwrap();
    let session = home().join("copilot/session-state").join(id.to_string());
    std::fs::create_dir_all(&session).unwrap();
    std::fs::write(session.join("events.jsonl"), "{}\n").unwrap();
}

fn state_for(project: &Path) -> (DaemonState, PathBuf) {
    let data = tempfile::tempdir().unwrap().keep();
    let mut sessions = BTreeMap::new();
    sessions.insert(project.to_path_buf(), Vec::new());
    let ws = Workspace {
        projects: vec![Project::new(
            project.to_path_buf(),
            true,
            Availability::Available,
        )],
        active: Some(project.to_path_buf()),
        sessions,
        worktree_names: BTreeMap::new(),
        ..Default::default()
    };
    let path = data.join("projects.json");
    JsonFileStore::at(path.clone()).save(&ws).unwrap();
    let catalog = Catalog::load(
        Box::new(JsonFileStore::at(path)),
        Box::new(JsonFileSettingsStore::at(data.join("settings.json"))),
    );
    (DaemonState::new(catalog), data)
}

/// The sessions the volume holds for `project`, as a freshly started daemon would load them.
fn stored(data: &Path, project: &Path) -> Vec<Session> {
    let catalog = Catalog::load(
        Box::new(JsonFileStore::at(data.join("projects.json"))),
        Box::new(JsonFileSettingsStore::at(data.join("settings.json"))),
    );
    catalog
        .workspace()
        .sessions
        .get(project)
        .cloned()
        .unwrap_or_default()
}

#[test]
fn discovered_claude_conversation_is_structured_auto() {
    home();
    let project = PathBuf::from("/repo/discover-claude-structured");
    let id = Uuid::from_u128(0xc1);
    seed_claude(&project, id);
    let (state, data) = state_for(&project);
    assert_eq!(state.discover_external_sessions(&project), 1);
    let s = &stored(&data, &project)[0];
    assert_eq!(s.kind, SessionKind::Structured, "recovered Claude session");
    assert_eq!(s.permission_mode, PermissionMode::Auto);
    assert_eq!(s.provider, AiCli::ClaudeCode);
    // It resumes the recovered conversation on its first prompt, not a new one.
    assert_eq!(s.resume_handle(), id);
}

#[test]
fn discovered_copilot_conversation_stays_terminal() {
    home();
    let project = PathBuf::from("/repo/discover-copilot-terminal");
    seed_copilot(&project, Uuid::from_u128(0xc2));
    let (state, data) = state_for(&project);
    assert_eq!(state.discover_external_sessions(&project), 1);
    let s = &stored(&data, &project)[0];
    assert_eq!(s.provider, AiCli::Copilot);
    assert_eq!(s.kind, SessionKind::Terminal);
    assert_eq!(s.permission_mode, PermissionMode::Default);
}

#[test]
fn a_second_discovery_changes_and_duplicates_nothing() {
    home();
    let project = PathBuf::from("/repo/discover-twice");
    seed_claude(&project, Uuid::from_u128(0xc3));
    let (state, data) = state_for(&project);
    assert_eq!(state.discover_external_sessions(&project), 1);
    let before: Vec<_> = stored(&data, &project)
        .iter()
        .map(|s| (s.id, s.kind, s.permission_mode))
        .collect();
    assert_eq!(state.discover_external_sessions(&project), 0);
    let after: Vec<_> = stored(&data, &project)
        .iter()
        .map(|s| (s.id, s.kind, s.permission_mode))
        .collect();
    assert_eq!(before, after);
}

#[test]
fn a_recovered_session_survives_a_daemon_restart_idle_and_structured() {
    // The daemon killed mid-turn: the catalog on its volume is all that is left. A new process
    // lists the session idle, still structured in Auto, and its next prompt continues the
    // conversation (the resume handle is the recovered conversation).
    home();
    let project = PathBuf::from("/repo/discover-restart");
    let id = Uuid::from_u128(0xc4);
    seed_claude(&project, id);
    let (state, data) = state_for(&project);
    assert_eq!(state.discover_external_sessions(&project), 1);
    drop(state);
    let s = &stored(&data, &project)[0];
    assert_eq!(s.kind, SessionKind::Structured);
    assert_eq!(s.permission_mode, PermissionMode::Auto);
    assert_eq!(
        s.lifecycle,
        micold_core::sessions::session::SessionLifecycle::Idle
    );
    assert_eq!(s.resume_handle(), id);
}

#[test]
fn a_recovered_session_shows_its_earlier_messages_after_a_daemon_restart() {
    // The reported data loss: the conversation is on the volume, yet the recovered session's
    // transcript was empty because its event history lived only in the lost process.
    home();
    let project = PathBuf::from("/repo/discover-history");
    let id = Uuid::from_u128(0xc5);
    seed_claude(&project, id);
    let (state, _data) = state_for(&project);
    assert_eq!(state.discover_external_sessions(&project), 1);
    let stream = state
        .structured_read(&project, SessionId(id))
        .expect("the recovered session is readable")
        .expect("its recorded conversation is its history");
    let (_, history, _) = stream.subscribe();
    let shown = format!("{history:?}");
    assert!(
        shown.contains("hello") && shown.contains("\"hi\""),
        "earlier messages missing: {shown}"
    );
    assert_eq!(
        history.len(),
        2,
        "only the user and assistant lines: {shown}"
    );
}

#[test]
fn a_session_whose_cli_resumed_under_a_new_conversation_still_shows_its_earlier_messages() {
    // A daemon killed in the middle of a turn: the CLI had reported a new conversation id whose
    // transcript was not written yet, so the earlier messages are the adopted one's.
    home();
    let project = PathBuf::from("/repo/discover-history-resumed");
    let id = Uuid::from_u128(0xc6);
    seed_claude(&project, id);
    let (state, _data) = state_for(&project);
    assert_eq!(state.discover_external_sessions(&project), 1);
    assert!(state.follow_reported_conversation(SessionId(id), Uuid::from_u128(0xc7)));
    let stream = state
        .structured_read(&project, SessionId(id))
        .expect("the recovered session is readable")
        .expect("its recorded conversation is its history");
    let (_, history, _) = stream.subscribe();
    let shown = format!("{history:?}");
    assert!(
        shown.contains("hello") && shown.contains("\"hi\""),
        "earlier messages missing: {shown}"
    );
}

#[test]
fn earlier_messages_survive_a_second_restart_through_the_saved_history() {
    // The kind e2e: the first daemon run shows the recorded conversation and saves its history; the
    // next run loads that file, not the transcript, and must show the same messages.
    home();
    let project = PathBuf::from("/repo/discover-history-saved");
    let id = Uuid::from_u128(0xc8);
    seed_claude(&project, id);
    let (state, data) = state_for(&project);
    let history = tempfile::tempdir().unwrap();
    let store = || {
        micold_core::sessions::terminal_history::HistoryStore::new(
            history.path().to_path_buf(),
            true,
        )
    };
    state.set_history_store(store());
    assert_eq!(state.discover_external_sessions(&project), 1);
    let shown = |state: &DaemonState| {
        let stream = state
            .structured_read(&project, SessionId(id))
            .expect("the recovered session is readable")
            .expect("it has a history");
        format!("{:?}", stream.subscribe().1)
    };
    assert!(shown(&state).contains("hello"));
    state.save_due_at(std::time::Instant::now() + std::time::Duration::from_secs(120));
    assert!(
        history.path().join(format!("{id}.events")).is_file(),
        "the history was not saved"
    );
    drop(state);
    let catalog = Catalog::load(
        Box::new(JsonFileStore::at(data.join("projects.json"))),
        Box::new(JsonFileSettingsStore::at(data.join("settings.json"))),
    );
    let restarted = DaemonState::new(catalog);
    restarted.set_history_store(store());
    let after = shown(&restarted);
    assert!(
        after.contains("hello") && after.contains("\"hi\""),
        "earlier messages missing after the restart: {after}; files: {:?}",
        std::fs::read_dir(history.path())
            .map(|d| d.flatten().map(|e| e.file_name()).collect::<Vec<_>>())
    );
}

#[test]
fn the_auto_unavailable_notice_follows_a_cli_that_starts_in_default() {
    home();
    let project = PathBuf::from("/repo/discover-auto-unavailable");
    seed_claude(&project, Uuid::from_u128(0xc5));
    let (state, data) = state_for(&project);
    state.discover_external_sessions(&project);
    let id = stored(&data, &project)[0].id;
    state.follow_reported_mode(id, PermissionMode::Default, true);
    let s = &stored(&data, &project)[0];
    assert!(s.auto_unavailable, "the CLI fell back from Auto");
    assert_eq!(s.permission_mode, PermissionMode::Default);
}
