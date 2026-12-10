//! A stateless daemon keeps one record per session on its volume and restores them before it
//! discovers conversations (#2309, FR-007, FR-008, FR-009, US3). Its own binary: the providers read
//! their store from the environment.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use micold_core::occupancy::Additional;
use micold_core::protocol::messages::SessionSummary;
use micold_core::session::{
    AiCli, PermissionMode, Session, SessionId, SessionKind, SessionLabel, SessionLifecycle,
    SessionLocation, TerminalMode,
};
use micold_core::structured::effort::{EffortChoice, EffortLevel};
use micold_core::structured::model::{ModelChoice, ModelName};
use micold_daemon::catalog::Catalog;
use micold_daemon::state::DaemonState;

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

/// A Claude Code conversation on the volume, as the CLI writes it, for the root of `project`.
fn seed_claude(project: &Path, id: uuid::Uuid) {
    let cwd = SessionLocation::Default.cwd(project);
    let encoded: String = cwd
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let dir = home().join("claude/projects").join(encoded);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{id}.jsonl")),
        "{\"type\":\"ai-title\",\"aiTitle\":\"Earlier work\"}\n\
         {\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"hello\"}}\n\
         {\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"hi\"}]}}\n",
    )
    .unwrap();
}

/// A record file for `session`, as a daemon that ran before wrote it.
fn write_record(data: &Path, project: &Path, session: &Session) {
    let dir = data.join(micold_daemon::session_records::DIR);
    std::fs::create_dir_all(&dir).unwrap();
    let record = serde_json::json!({
        "schema_version": 1,
        "project": project,
        "session": micold_core::store::StoredSession::from_session(session),
    });
    std::fs::write(
        dir.join(format!("{}.json", session.id.0)),
        serde_json::to_vec_pretty(&record).unwrap(),
    )
    .unwrap();
}

/// A structured Claude session at the project root, as a record holds it.
fn recorded(id: uuid::Uuid, mode: PermissionMode) -> Session {
    let mut s = Session::restored_of_kind(
        SessionId::from_uuid(id),
        SessionLocation::Default,
        SessionLabel::Pending,
        TerminalMode::AiCli,
        AiCli::ClaudeCode,
        SessionKind::Structured,
    );
    s.permission_mode = mode;
    s
}

fn history_of(state: &DaemonState, project: &Path, id: uuid::Uuid) -> String {
    let stream = state
        .structured_read(project, SessionId(id))
        .expect("the session is readable")
        .expect("it has a history");
    let (_, history, _) = stream.subscribe();
    format!("{history:?}")
}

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

#[test]
fn model_effort_and_the_unread_mark_survive_a_restart() {
    let (repo, data) = (project(), tempfile::tempdir().unwrap());
    let before = start(data.path(), repo.path());
    let id = create(&before, repo.path(), "", PermissionMode::AcceptEdits);
    let model = ModelChoice::Named(ModelName::parse("opus").unwrap());
    let effort = EffortChoice::Level(EffortLevel::parse("high").unwrap());
    before.pick_model(SessionId::from_uuid(id), model.clone());
    before.pick_effort(SessionId::from_uuid(id), effort.clone());
    settle(&before);
    drop(before);

    let after = start(data.path(), repo.path());
    after.discover_external_sessions(repo.path());
    let picks = after
        .session_picks(SessionId::from_uuid(id))
        .expect("the session is back");
    assert_eq!(picks, (PermissionMode::AcceptEdits, model, effort));
}

#[test]
fn the_unread_mark_of_a_record_is_kept() {
    let (repo, data) = (project(), tempfile::tempdir().unwrap());
    let id = uuid::Uuid::from_u128(0x2309_0001);
    let mut s = recorded(id, PermissionMode::Default);
    s.unread = true;
    write_record(data.path(), repo.path(), &s);
    let state = start(data.path(), repo.path());
    state.discover_external_sessions(repo.path());
    assert!(sessions(&state, repo.path())[0].unread);
}

#[test]
fn a_record_wins_over_its_conversation_and_the_conversation_is_not_adopted_twice() {
    home();
    let (repo, data) = (project(), tempfile::tempdir().unwrap());
    let (id, conversation) = (
        uuid::Uuid::from_u128(0x2309_0002),
        uuid::Uuid::from_u128(0xc0de),
    );
    seed_claude(repo.path(), conversation);
    let mut s = recorded(id, PermissionMode::Plan);
    s.conversation = Some(conversation);
    write_record(data.path(), repo.path(), &s);

    let state = start(data.path(), repo.path());
    state.discover_external_sessions(repo.path());
    let listed = sessions(&state, repo.path());
    assert_eq!(listed.len(), 1, "AS3: one session for the pair");
    assert_eq!(listed[0].id.0, id);
    assert_eq!(listed[0].permission_mode, PermissionMode::Plan, "not Auto");
    assert!(history_of(&state, repo.path(), id).contains("hello"));
    assert_eq!(state.discover_external_sessions(repo.path()), 0);
    assert_eq!(sessions(&state, repo.path()).len(), 1);
}

#[test]
fn a_conversation_with_no_record_is_adopted_as_structured_auto() {
    home();
    let (repo, data) = (project(), tempfile::tempdir().unwrap());
    let conversation = uuid::Uuid::from_u128(0xc0df);
    seed_claude(repo.path(), conversation);
    let state = start(data.path(), repo.path());
    assert_eq!(state.discover_external_sessions(repo.path()), 1);
    let listed = sessions(&state, repo.path());
    assert_eq!(listed[0].id.0, conversation);
    assert_eq!(listed[0].kind, SessionKind::Structured, "AS4");
    assert_eq!(listed[0].permission_mode, PermissionMode::Auto);
}

#[test]
fn a_session_of_a_daemon_killed_mid_turn_is_listed_idle_and_continues_its_conversation() {
    home();
    let (repo, data) = (project(), tempfile::tempdir().unwrap());
    let (id, conversation) = (
        uuid::Uuid::from_u128(0x2309_0003),
        uuid::Uuid::from_u128(0xc0e0),
    );
    seed_claude(repo.path(), conversation);
    // What a killed daemon leaves: the record of a session that was running.
    let mut s = recorded(id, PermissionMode::Plan);
    s.conversation = Some(conversation);
    s.lifecycle = SessionLifecycle::Running;
    write_record(data.path(), repo.path(), &s);

    let state = start(data.path(), repo.path());
    state.discover_external_sessions(repo.path());
    let listed = sessions(&state, repo.path());
    assert_eq!(listed.len(), 1);
    assert_eq!(
        listed[0].lifecycle,
        micold_core::protocol::messages::WireLifecycle::Idle
    );
    // Its next prompt resumes the conversation: that is what the history is read from.
    assert!(history_of(&state, repo.path(), id).contains("hello"));
}

#[test]
fn a_record_whose_conversation_is_gone_is_listed_under_the_same_id() {
    home();
    let (repo, data) = (project(), tempfile::tempdir().unwrap());
    let id = uuid::Uuid::from_u128(0x2309_0004);
    // No conversation was ever recorded: the session was never prompted.
    write_record(
        data.path(),
        repo.path(),
        &recorded(id, PermissionMode::Plan),
    );
    let state = start(data.path(), repo.path());
    state.discover_external_sessions(repo.path());
    let listed = sessions(&state, repo.path());
    assert_eq!(listed.len(), 1);
    assert_eq!(
        listed[0].id.0, id,
        "the first prompt starts a conversation under this id"
    );
    assert_eq!(listed[0].permission_mode, PermissionMode::Plan);
    assert_eq!(state.discover_external_sessions(repo.path()), 0);
}

#[test]
fn a_restored_session_closed_before_any_other_change_is_not_restored_again() {
    let (repo, data) = (project(), tempfile::tempdir().unwrap());
    let id = uuid::Uuid::from_u128(0x2309_0005);
    write_record(
        data.path(),
        repo.path(),
        &recorded(id, PermissionMode::Plan),
    );
    let file = data
        .path()
        .join(micold_daemon::session_records::DIR)
        .join(format!("{id}.json"));
    let state = start(data.path(), repo.path());
    state.discover_external_sessions(repo.path());
    state.delete_session(SessionId::from_uuid(id)).unwrap();
    settle(&state);
    assert!(
        !file.exists(),
        "the stale record is removed with the session"
    );
}

#[test]
fn two_records_of_one_location_leave_one_main() {
    let (repo, data) = (project(), tempfile::tempdir().unwrap());
    for n in [0x2309_0006u128, 0x2309_0007] {
        let mut s = recorded(uuid::Uuid::from_u128(n), PermissionMode::Default);
        s.main = true;
        write_record(data.path(), repo.path(), &s);
    }
    let state = start(data.path(), repo.path());
    state.discover_external_sessions(repo.path());
    let listed = sessions(&state, repo.path());
    assert_eq!(listed.iter().filter(|s| s.main).count(), 1, "{listed:?}");
}

/// FR-015: a terminating daemon's late write must not take back a record the replacement made.
/// The replacement reads and writes only after it holds `daemon.lock`.
#[test]
fn a_late_write_of_the_terminating_daemon_does_not_overwrite_the_replacements_record() {
    use micold_daemon::data_lock::DataLock;
    use micold_daemon::session_records::{RecordSync, SessionRecords};
    use std::sync::Arc;

    let (repo, data) = (project(), tempfile::tempdir().unwrap());
    let id = uuid::Uuid::from_u128(0x2309_0008);
    let lock = data.path().join("daemon.lock");
    let named = move |text: &str| {
        let mut s = recorded(id, PermissionMode::Default);
        s.label = SessionLabel::Named(text.into());
        s
    };
    let old_lock = DataLock::acquire(&lock).unwrap();
    let old = Arc::new(SessionRecords::at(data.path()));
    let old_sync = RecordSync::new(Arc::clone(&old));
    old_sync.sync([(repo.path(), &named("first"))].into_iter());
    old.flush();

    let (done, replaced) = std::sync::mpsc::channel();
    let replacement = std::thread::spawn({
        let (lock, data, project) = (
            lock.clone(),
            data.path().to_path_buf(),
            repo.path().to_path_buf(),
        );
        move || {
            let _held = DataLock::acquire(&lock).unwrap();
            let records = Arc::new(SessionRecords::at(&data));
            let sync = RecordSync::new(Arc::clone(&records));
            assert_eq!(
                records.load(&project).len(),
                1,
                "it reads what the old one left"
            );
            sync.sync([(project.as_path(), &named("replacement"))].into_iter());
            records.flush();
            done.send(()).unwrap();
        }
    });
    assert!(
        replaced
            .recv_timeout(std::time::Duration::from_millis(400))
            .is_err(),
        "the replacement wrote while the old daemon held the lock"
    );
    // The terminating daemon's late write, before it lets go.
    old_sync.sync([(repo.path(), &named("late write"))].into_iter());
    old.flush();
    drop(old_lock);
    replaced
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap();
    replacement.join().unwrap();

    let check = SessionRecords::at(data.path());
    let back = check.load(repo.path());
    assert_eq!(back[0].label, SessionLabel::Named("replacement".into()));
}
