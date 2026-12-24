//! T021 — the Catalog adopts the existing durable state in place and is its single writer
//! (data-model §Catalog C1–C4, FR-008, FR-012).

use micold_core::workspaces::depth::{Depth, Standing};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use micold_core::platform::protocol::messages::WireLifecycle;
use micold_core::platform::settings::{JsonFileSettingsStore, SettingsStore, MIN_SCROLLBACK_LINES};
use micold_core::sessions::occupancy::Additional;
use micold_core::sessions::session::{
    AiCli, Session, SessionId, SessionLabel, SessionLocation, TerminalMode,
};
use micold_core::workspaces::project::{Availability, Project};
use micold_core::workspaces::store::{JsonFileStore, LoadStatus, ProjectStore};
use micold_core::workspaces::workspace::Workspace;
use micold_daemon::platform::catalog::Catalog;
use uuid::Uuid;

fn seeded_workspace(project_path: &Path) -> Workspace {
    let session = Session::restored(
        SessionId::from_uuid(Uuid::from_u128(0x42)),
        SessionLocation::Worktree("feat-login".into()),
        SessionLabel::Named("Fix login".into()),
        TerminalMode::AiCli,
        AiCli::ClaudeCode,
    );
    let mut sessions = BTreeMap::new();
    sessions.insert(project_path.to_path_buf(), vec![session]);

    let mut worktree_names = BTreeMap::new();
    let mut names = BTreeMap::new();
    names.insert("feat-login".to_string(), "Login work".to_string());
    worktree_names.insert(project_path.to_path_buf(), names);

    Workspace {
        projects: vec![Project::new(
            project_path.to_path_buf(),
            true,
            Availability::Available,
        )],
        active: Some(project_path.to_path_buf()),
        sessions,
        worktree_names,
        included_worktrees: BTreeMap::new(),
        foreground_by_project: BTreeMap::new(),
        ..Workspace::empty()
    }
}

#[test]
fn adopts_an_existing_projects_json_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let projects_path = dir.path().join("projects.json");
    let settings_path = dir.path().join("settings.json");
    let project_path = PathBuf::from("/repo/alpha");

    // Seed the store exactly as the existing app writes it — the shape is unchanged.
    let store = JsonFileStore::at(projects_path.clone());
    store.save(&seeded_workspace(&project_path)).unwrap();

    let catalog = Catalog::load(
        Box::new(JsonFileStore::at(projects_path)),
        Box::new(JsonFileSettingsStore::at(settings_path)),
    );
    assert_eq!(catalog.load_status(), LoadStatus::Loaded);

    let snapshot = catalog.snapshot();
    assert_eq!(snapshot.schema_version, 1);
    assert_eq!(snapshot.last_active, Some(project_path.clone()));
    assert_eq!(snapshot.projects.len(), 1);

    let project = &snapshot.projects[0];
    assert_eq!(project.path, project_path);
    assert!(project.is_git_repo);
    assert!(project.available);

    // The persisted session survives with its identity and title.
    assert_eq!(project.sessions.len(), 1);
    let session = &project.sessions[0];
    assert_eq!(session.id, SessionId::from_uuid(Uuid::from_u128(0x42)));
    assert_eq!(session.worktree_dir.as_deref(), Some("feat-login"));
    assert_eq!(session.title, SessionLabel::Named("Fix login".into()));
    // Restored sessions are Idle; activity is never persisted (data-model S3/A4).
    assert_eq!(session.lifecycle, WireLifecycle::Idle);

    // The worktree is known from its display-name override + the session binding.
    assert_eq!(project.worktrees.len(), 1);
    assert_eq!(project.worktrees[0].dir_name, "feat-login");
    assert_eq!(project.worktrees[0].display_name, "Login work");
}

#[test]
fn archived_sessions_are_excluded_from_the_snapshot() {
    // Anti-resurrection (main 93a0a08/7dc9c8a): a session marked `archived` in durable state — its
    // worktree was deleted, or it was removed — must never reappear via the daemon catalog, which is
    // the single source clients render.
    let dir = tempfile::tempdir().unwrap();
    let projects_path = dir.path().join("projects.json");
    let settings_path = dir.path().join("settings.json");
    let project_path = PathBuf::from("/repo/alpha");

    let live = Session::restored(
        SessionId::from_uuid(Uuid::from_u128(0x1)),
        SessionLocation::Worktree("feat-live".into()),
        SessionLabel::Named("Live".into()),
        TerminalMode::AiCli,
        AiCli::ClaudeCode,
    );
    let mut archived = Session::restored(
        SessionId::from_uuid(Uuid::from_u128(0x2)),
        SessionLocation::Worktree("feat-gone".into()),
        SessionLabel::Named("Gone".into()),
        TerminalMode::AiCli,
        AiCli::ClaudeCode,
    );
    archived.archive();

    let mut sessions = BTreeMap::new();
    sessions.insert(project_path.to_path_buf(), vec![live, archived]);
    let workspace = Workspace {
        projects: vec![Project::new(
            project_path.to_path_buf(),
            true,
            Availability::Available,
        )],
        active: Some(project_path.to_path_buf()),
        sessions,
        worktree_names: BTreeMap::new(),
        included_worktrees: BTreeMap::new(),
        foreground_by_project: BTreeMap::new(),
        ..Workspace::empty()
    };
    JsonFileStore::at(projects_path.clone())
        .save(&workspace)
        .unwrap();

    let catalog = Catalog::load(
        Box::new(JsonFileStore::at(projects_path)),
        Box::new(JsonFileSettingsStore::at(settings_path)),
    );
    let snapshot = catalog.snapshot();
    let project = &snapshot.projects[0];

    // Only the live session surfaces; the archived one is gone.
    assert_eq!(
        project.sessions.len(),
        1,
        "archived session must be filtered out"
    );
    assert_eq!(
        project.sessions[0].id,
        SessionId::from_uuid(Uuid::from_u128(0x1))
    );
    assert!(
        project
            .sessions
            .iter()
            .all(|s| s.title != SessionLabel::Named("Gone".into())),
        "the archived session must not appear"
    );
}

#[test]
fn a_corrupt_catalog_is_preserved_and_recovered_to_empty() {
    // C4: an unparseable file is kept as `.json.bak` and an empty catalog is loaded with a status
    // the daemon can surface, rather than crashing or silently discarding the user's data.
    let dir = tempfile::tempdir().unwrap();
    let projects_path = dir.path().join("projects.json");
    std::fs::write(&projects_path, "{ this is not json").unwrap();

    let catalog = Catalog::load(
        Box::new(JsonFileStore::at(projects_path.clone())),
        Box::new(JsonFileSettingsStore::at(dir.path().join("settings.json"))),
    );

    assert_eq!(catalog.load_status(), LoadStatus::Recovered);
    assert!(catalog.snapshot().projects.is_empty());
    assert!(
        projects_path.with_extension("json.bak").exists(),
        "the corrupt file must be preserved, not discarded"
    );
    // 002 BUG-007: and the daemon can say where, for the warning its diagnostics carry.
    assert_eq!(
        catalog.recovered_backup(),
        Some(projects_path.with_extension("json.bak").as_path())
    );
}

#[test]
fn a_missing_catalog_is_a_clean_first_run() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = Catalog::load(
        Box::new(JsonFileStore::at(dir.path().join("projects.json"))),
        Box::new(JsonFileSettingsStore::at(dir.path().join("settings.json"))),
    );
    assert_eq!(catalog.load_status(), LoadStatus::Missing);
    assert!(catalog.snapshot().projects.is_empty());
    assert_eq!(
        catalog.recovered_backup(),
        None,
        "a first run recovered nothing"
    );
}

/// 002 BUG-007: a warm launch moves a damaged `projects.json` aside before it dials a daemon
/// that is still running. That daemon holds the list in memory; on the connection it writes it
/// back, or an idle stop later would leave the next launch with nothing.
#[test]
fn a_running_daemon_writes_back_a_catalog_file_that_went_missing() {
    let dir = tempfile::tempdir().unwrap();
    let projects_path = dir.path().join("projects.json");
    let store = JsonFileStore::at(projects_path.clone());
    let mut ws = Workspace::empty();
    ws.projects.push(Project::new(
        PathBuf::from("/repo/alpha"),
        true,
        Availability::Available,
    ));
    store.save(&ws).unwrap();
    let catalog = Catalog::load(
        Box::new(JsonFileStore::at(projects_path.clone())),
        Box::new(JsonFileSettingsStore::at(dir.path().join("settings.json"))),
    );
    assert!(
        !catalog.restore_missing_file().unwrap(),
        "present: nothing to do"
    );

    // The launch's read moved the (by now damaged) file aside.
    std::fs::rename(&projects_path, projects_path.with_extension("json.bak")).unwrap();

    assert!(catalog.restore_missing_file().unwrap());
    let reread = JsonFileStore::at(projects_path).load();
    assert_eq!(reread.status, LoadStatus::Loaded);
    assert_eq!(reread.workspace.projects.len(), 1);
}

/// …and a first run, holding nothing, writes nothing.
#[test]
fn an_empty_catalog_writes_back_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let projects_path = dir.path().join("projects.json");
    let catalog = Catalog::load(
        Box::new(JsonFileStore::at(projects_path.clone())),
        Box::new(JsonFileSettingsStore::at(dir.path().join("settings.json"))),
    );

    assert!(!catalog.restore_missing_file().unwrap());
    assert!(!projects_path.exists());
}

#[test]
fn scrollback_is_clamped_and_persisted_by_the_daemon_as_single_writer() {
    let dir = tempfile::tempdir().unwrap();
    let settings_path = dir.path().join("settings.json");

    let mut catalog = Catalog::load(
        Box::new(JsonFileStore::at(dir.path().join("projects.json"))),
        Box::new(JsonFileSettingsStore::at(settings_path.clone())),
    );

    // Below the supported minimum: clamped, not rejected (FR-012a).
    let applied = catalog.set_scrollback(5).unwrap();
    assert_eq!(applied, MIN_SCROLLBACK_LINES);
    assert_eq!(
        catalog.settings_wire().scrollback_lines,
        MIN_SCROLLBACK_LINES
    );

    // It reached disk — the daemon is the writer.
    let reloaded = JsonFileSettingsStore::at(settings_path).load();
    assert_eq!(reloaded.settings.scrollback_lines, MIN_SCROLLBACK_LINES);
}

#[test]
fn persist_round_trips_the_workspace_atomically() {
    let dir = tempfile::tempdir().unwrap();
    let projects_path = dir.path().join("projects.json");
    let project_path = PathBuf::from("/repo/beta");

    let store = JsonFileStore::at(projects_path.clone());
    store.save(&seeded_workspace(&project_path)).unwrap();

    let catalog = Catalog::load(
        Box::new(JsonFileStore::at(projects_path.clone())),
        Box::new(JsonFileSettingsStore::at(dir.path().join("settings.json"))),
    );
    catalog.persist().unwrap();

    // No temp file left behind, and the catalog still reads back identically.
    assert!(!projects_path.with_extension("json.tmp").exists());
    let again = JsonFileStore::at(projects_path).load();
    assert_eq!(again.status, LoadStatus::Loaded);
    assert_eq!(again.workspace.projects.len(), 1);
}

// --- Feature 025: the catalog remembers which session a project was last showing ---------------
//
// The daemon is the store's single writer, so it is the only thing that may persist this. The
// client keeps the same value in memory for its own run and never writes it — `store.rs` has no
// locking, and a client-side save would clobber whatever the daemon wrote since the client loaded.

/// A catalog holding one project with one session, plus the temp dir keeping its files alive.
fn catalog_with_one_session() -> (tempfile::TempDir, Catalog, PathBuf, SessionId) {
    let dir = tempfile::tempdir().unwrap();
    let projects_path = dir.path().join("projects.json");
    let settings_path = dir.path().join("settings.json");
    let project_path = PathBuf::from("/repo");

    let mut ws = Workspace::empty();
    ws.projects.push(Project {
        path: project_path.clone(),
        display_name: "repo".into(),
        is_git_repo: true,
        availability: Availability::Available,
        area: None,
    });
    let session = Session::start_new(SessionLocation::Default, AiCli::ClaudeCode);
    let id = session.id;
    ws.sessions.insert(project_path.clone(), vec![session]);
    JsonFileStore::at(projects_path.clone()).save(&ws).unwrap();

    let catalog = Catalog::load(
        Box::new(JsonFileStore::at(projects_path)),
        Box::new(JsonFileSettingsStore::at(settings_path)),
    );
    (dir, catalog, project_path, id)
}

#[test]
fn recording_the_viewed_session_persists_it() {
    let (dir, mut catalog, project, id) = catalog_with_one_session();

    let wrote = catalog.remember_foreground(&project, id).unwrap();

    assert!(
        wrote,
        "a session that was not remembered before is a change, and is written"
    );
    let reloaded = JsonFileStore::at(dir.path().join("projects.json"))
        .load()
        .workspace;
    assert_eq!(
        reloaded.foreground_by_project.get(&project),
        Some(&id),
        "it has to survive the process, which is the whole point — an in-memory record is what \
         this feature already had"
    );
}

#[test]
fn recording_the_same_session_again_writes_nothing() {
    let (_dir, mut catalog, project, id) = catalog_with_one_session();
    assert!(catalog.remember_foreground(&project, id).unwrap());

    let wrote = catalog.remember_foreground(&project, id).unwrap();

    assert!(
        !wrote,
        "attach re-sends the current session id and a session start may name the session already \
         in front of the user. Writing on those rewrites a file holding every session record with \
         identical content, on every reconnect (FR-001a)"
    );
}

#[test]
fn each_project_is_remembered_independently() {
    let (dir, mut catalog, project, id) = catalog_with_one_session();
    let other = PathBuf::from("/elsewhere");

    catalog.remember_foreground(&project, id).unwrap();

    let reloaded = JsonFileStore::at(dir.path().join("projects.json"))
        .load()
        .workspace;
    assert_eq!(reloaded.foreground_by_project.get(&project), Some(&id));
    assert_eq!(
        reloaded.foreground_by_project.get(&other),
        None,
        "one project's memory is not another's (FR-008)"
    );
}

#[test]
fn nothing_in_the_catalog_erases_a_projects_memory() {
    let (dir, mut catalog, project, id) = catalog_with_one_session();
    catalog.remember_foreground(&project, id).unwrap();

    // Archiving the very session the memory names — the durable half of closing it.
    catalog.archive_worktree_sessions(&project, "").ok();

    let reloaded = JsonFileStore::at(dir.path().join("projects.json"))
        .load()
        .workspace;
    assert_eq!(
        reloaded.foreground_by_project.get(&project),
        Some(&id),
        "the memory is replaced by another session becoming current and by nothing else. Closing \
         the session it names leaves it in place — restoring already declines a closed session, so \
         a stale memory costs nothing, where an erased one costs the user their place (FR-005a)"
    );
}

/// The regression that a visual pass found and every automated test missed (feature 027, T075).
///
/// `settings.json` has two writers, not one: the client owns the theme, the placement and the whole
/// sandbox profile, and this daemon owns the four fields `settings_wire` projects. A `SettingsSet`
/// arrives right after the client has written the file, so a daemon that saves its whole in-memory
/// `Settings` reverts everything it does not own to whatever it read at its own boot.
///
/// It was silent for as long as the Settings form held only the fields the daemon carries. Feature
/// 027 put the theme and the credential opt-ins in the same save, and a save that changed nothing
/// at all then cleared both — measured, on a running client, before this test existed.
#[test]
fn a_service_settings_write_leaves_the_clients_own_fields_alone() {
    use micold_core::fleet::sandbox::placement::PlacementKind;
    use micold_core::fleet::sandbox::CredentialShare;
    use micold_core::platform::settings::Settings;
    use micold_core::platform::theme::ThemePreference;

    let dir = tempfile::tempdir().unwrap();
    let settings_path = dir.path().join("settings.json");

    // The daemon boots and reads the file as it stands: defaults for everything.
    let mut catalog = Catalog::load(
        Box::new(JsonFileStore::at(dir.path().join("projects.json"))),
        Box::new(JsonFileSettingsStore::at(settings_path.clone())),
    );

    // Then the user saves Settings. The client writes the whole document first — a theme and a
    // shared credential the daemon has never heard of — and only then sends `SettingsSet`.
    let store = JsonFileSettingsStore::at(settings_path.clone());
    let mut written = store.load().settings;
    written.theme = ThemePreference::Dark;
    written.daemon.placement = PlacementKind::LocalSandbox;
    written
        .daemon
        .sandbox
        .credentials
        .insert(CredentialShare::AiCliAuth);
    store.save(&written).unwrap();

    catalog.set_scrollback(20_000).unwrap();
    catalog
        .set_env_include(Some(false), None, Some(30))
        .unwrap();

    let after: Settings = store.load().settings;
    assert_eq!(
        after.theme,
        ThemePreference::Dark,
        "the daemon reverted the theme the client had just saved"
    );
    assert_eq!(
        after.daemon.placement,
        PlacementKind::LocalSandbox,
        "the daemon reverted where the client had asked the service to run"
    );
    assert!(
        after
            .daemon
            .sandbox
            .credentials
            .contains(&CredentialShare::AiCliAuth),
        "the daemon cleared a credential the user had explicitly shared"
    );

    // And it did write its own fields, or the merge above would be preserving by doing nothing.
    assert_eq!(after.scrollback_lines, 20_000);
    assert!(!after.env_include_enabled);
    assert_eq!(after.env_include_timeout_secs, 30);
}

// ---------------------------------------------------------------------------------------
// Feature 026 (T045/T045a) — a session comes back on its own CLI, and resumes its own conversation
// ---------------------------------------------------------------------------------------

/// A restored session resumes rather than starting fresh (FR-008), on **its own** provider.
///
/// The catalog's own leg of it: `present_interrupted_resumable` is what decides that a durable
/// session has a conversation worth coming back to, and it is asked with the session's provider.
/// The launch that follows is `LaunchMode::Resume`, and `micold-core/tests/terminal_backend.rs`
/// pins what that produces for each CLI — `--resume=<uuid>` for Copilot, `--resume <uuid>` for
/// Claude Code. The two halves together are FR-008.
///
/// What this catches that neither half alone would: a catalog that asked one provider about every
/// session would report the Copilot session as having no conversation, so it would never be offered
/// as resumable and its next start would be a **fresh** `--session-id` — silently beginning a new
/// conversation under the old session's identity.
#[test]
fn a_restored_session_resumes_on_the_cli_it_was_started_on() {
    let dir = tempfile::tempdir().unwrap();
    let project_path = PathBuf::from("/repo/alpha");

    let claude = Session::restored(
        SessionId::from_uuid(Uuid::from_u128(0xC1)),
        SessionLocation::Default,
        SessionLabel::Pending,
        TerminalMode::AiCli,
        AiCli::ClaudeCode,
    );
    let copilot = Session::restored(
        SessionId::from_uuid(Uuid::from_u128(0xC0)),
        SessionLocation::Worktree("feat-x".into()),
        SessionLabel::Pending,
        TerminalMode::AiCli,
        AiCli::Copilot,
    );

    let mut sessions = BTreeMap::new();
    sessions.insert(project_path.clone(), vec![claude.clone(), copilot.clone()]);
    let workspace = Workspace {
        projects: vec![Project::new(
            project_path.clone(),
            true,
            Availability::Available,
        )],
        active: Some(project_path.clone()),
        sessions,
        worktree_names: BTreeMap::new(),
        ..Default::default()
    };
    let projects_path = dir.path().join("projects.json");
    JsonFileStore::at(projects_path.clone())
        .save(&workspace)
        .unwrap();
    let mut catalog = Catalog::load(
        Box::new(JsonFileStore::at(projects_path)),
        Box::new(JsonFileSettingsStore::at(dir.path().join("settings.json"))),
    );

    // Both were reloaded on the CLI they were started on — the store round-trip, seen from the
    // daemon's side (T045a's persistence leg).
    let provider_of = |catalog: &Catalog, id: SessionId| {
        catalog
            .workspace()
            .sessions
            .values()
            .flatten()
            .find(|s| s.id == id)
            .map(|s| s.provider)
            .expect("session reloaded")
    };
    assert_eq!(provider_of(&catalog, claude.id), AiCli::ClaudeCode);
    assert_eq!(
        provider_of(&catalog, copilot.id),
        AiCli::Copilot,
        "a daemon restart does not change which CLI a session runs"
    );

    // Only Copilot has a conversation recorded. The callback is what the real daemon backs with the
    // provider seam; here it stands in for it so the *question asked* is observable.
    let asked = std::cell::RefCell::new(Vec::new());
    let marked = catalog.present_interrupted_resumable(|id, _cwd, _mode, provider| {
        asked.borrow_mut().push((id, provider));
        provider == AiCli::Copilot
    });

    assert_eq!(marked, 1);
    let asked = asked.into_inner();
    assert!(
        asked.contains(&(claude.id, AiCli::ClaudeCode))
            && asked.contains(&(copilot.id, AiCli::Copilot)),
        "each session was asked about with its own provider, got {asked:?}"
    );

    let resumable: Vec<SessionId> = catalog
        .workspace()
        .sessions
        .values()
        .flatten()
        .filter(|s| {
            matches!(
                s.lifecycle,
                micold_core::sessions::session::SessionLifecycle::InterruptedResumable
            )
        })
        .map(|s| s.id)
        .collect();
    assert_eq!(
        resumable,
        vec![copilot.id],
        "the Copilot session is offered for resume; the Claude one, with no conversation, stays \
         `Idle` and is visibly a session that was created and never used"
    );

    // And the wire form says so, which is what the sidebar renders.
    let summary = catalog
        .sessions_for(&project_path)
        .into_iter()
        .find(|s| s.id == copilot.id)
        .expect("in the snapshot");
    assert_eq!(summary.lifecycle, WireLifecycle::InterruptedResumable);
    assert_eq!(summary.provider, AiCli::Copilot);
}

/// 002 BUG-007: the write-back does not wait for a handshake. A client of another build is refused
/// and then replaces this daemon; one that dies before its `Hello` never gets that far. Here the
/// client connects and hangs up without a word, and the list still goes back on disk.
#[tokio::test]
async fn a_connection_that_never_handshakes_still_writes_back_a_missing_catalog() {
    let dir = tempfile::tempdir().unwrap();
    let projects_path = dir.path().join("projects.json");
    let mut ws = Workspace::empty();
    ws.projects.push(Project::new(
        PathBuf::from("/repo/alpha"),
        true,
        Availability::Available,
    ));
    JsonFileStore::at(projects_path.clone()).save(&ws).unwrap();
    let state = std::sync::Arc::new(micold_daemon::platform::state::DaemonState::new(
        Catalog::load(
            Box::new(JsonFileStore::at(projects_path.clone())),
            Box::new(JsonFileSettingsStore::at(dir.path().join("settings.json"))),
        ),
    ));
    std::fs::rename(&projects_path, projects_path.with_extension("json.bak")).unwrap();

    let (server_io, client_io) = tokio::io::duplex(1024);
    drop(client_io);
    let _ = micold_daemon::platform::server::serve_connection(state, server_io).await;

    let reread = JsonFileStore::at(projects_path).load();
    assert_eq!(reread.status, LoadStatus::Loaded);
    assert_eq!(reread.workspace.projects.len(), 1);
}

// --- Feature 551: the origin of a session (FR-006, FR-010) ---

fn origin_paths(dir: &Path) -> (PathBuf, PathBuf, PathBuf) {
    (
        dir.join("projects.json"),
        dir.join("settings.json"),
        PathBuf::from("/repo/alpha"),
    )
}

fn load_catalog(projects: &Path, settings: &Path) -> Catalog {
    Catalog::load(
        Box::new(JsonFileStore::at(projects.to_path_buf())),
        Box::new(JsonFileSettingsStore::at(settings.to_path_buf())),
    )
}

/// An empty catalog holding one project, saved to `projects`.
fn empty_project_catalog(projects: &Path, settings: &Path, project: &Path) -> Catalog {
    let workspace = Workspace {
        projects: vec![Project::new(
            project.to_path_buf(),
            true,
            Availability::Available,
        )],
        active: Some(project.to_path_buf()),
        ..Workspace::empty()
    };
    JsonFileStore::at(projects.to_path_buf())
        .save(&workspace)
        .unwrap();
    load_catalog(projects, settings)
}

fn origin_of(catalog: &Catalog, project: &Path, id: SessionId) -> Option<SessionId> {
    catalog
        .sessions_for(project)
        .into_iter()
        .find(|s| s.id == id)
        .expect("session in catalog")
        .origin
        .map(|o| o.id)
}

/// A session the daemon found in a provider's own store, adopted into worktree `wt`: the only way a
/// second session exists beside the user's own one (feature 776 refuses `create_session`), and so
/// the only way a child of an origin appears.
fn adopt_into(catalog: &mut Catalog, project: &Path, wt: &str) -> SessionId {
    // Several sessions in one location (a parent and its children) exist only beside one another
    // on purpose now (feature 776): `Additional::Yes`, as an explicit request.
    catalog
        .create_session(
            project,
            wt,
            AiCli::ClaudeCode,
            Some(false),
            Additional::Yes,
            Standing::worker(Depth(0)),
        )
        .unwrap()
}

/// [`adopt_into`], then the provider-reported origin recorded for it.
fn adopt_child(catalog: &mut Catalog, project: &Path, wt: &str, origin: SessionId) -> SessionId {
    let id = adopt_into(catalog, project, wt);
    assert!(catalog.record_origin(id, origin, true).unwrap());
    id
}

#[test]
fn origins_and_nesting_survive_a_restart_and_a_live_child_comes_back_resumable() {
    // SC-002, US2 scenarios 1 and 2: the origin is persisted in the same write as the session.
    let dir = tempfile::tempdir().unwrap();
    let (projects, settings, project) = origin_paths(dir.path());
    let mut catalog = empty_project_catalog(&projects, &settings, &project);
    let a = catalog
        .create_session(
            &project,
            "feat-x",
            AiCli::ClaudeCode,
            Some(false),
            Additional::No,
            Standing::worker(Depth(0)),
        )
        .unwrap();
    let b = adopt_child(&mut catalog, &project, "feat-x", a);
    let c = adopt_child(&mut catalog, &project, "feat-x", a);
    let d = adopt_child(&mut catalog, &project, "feat-x", b);
    catalog.mark_session_running(b);
    drop(catalog);

    // Read back from disk only: no `persist()` after the writes.
    let mut restarted = load_catalog(&projects, &settings);
    assert_eq!(origin_of(&restarted, &project, a), None);
    assert_eq!(origin_of(&restarted, &project, b), Some(a));
    assert_eq!(origin_of(&restarted, &project, c), Some(a));
    assert_eq!(origin_of(&restarted, &project, d), Some(b));

    restarted.present_interrupted_resumable(|id, _, _, _| id == b);
    let after = restarted.sessions_for(&project);
    let child = after.iter().find(|s| s.id == b).unwrap();
    assert_eq!(child.lifecycle, WireLifecycle::InterruptedResumable);
    assert_eq!(child.origin.map(|o| o.id), Some(a), "still nested");
}

#[test]
fn an_origin_is_recorded_once_and_the_same_origin_again_is_idempotent() {
    // FR-010: the first origin stands; a later, different one never replaces it.
    let dir = tempfile::tempdir().unwrap();
    let (projects, settings, project) = origin_paths(dir.path());
    let mut catalog = empty_project_catalog(&projects, &settings, &project);
    let a = catalog
        .create_session(
            &project,
            "w",
            AiCli::ClaudeCode,
            Some(false),
            Additional::No,
            Standing::worker(Depth(0)),
        )
        .unwrap();
    let other = adopt_into(&mut catalog, &project, "w");
    let child = adopt_into(&mut catalog, &project, "w");

    assert!(catalog.record_origin(child, a, false).unwrap());
    assert!(!catalog.record_origin(child, other, false).unwrap());
    assert!(!catalog.record_origin(child, a, false).unwrap());
    assert_eq!(origin_of(&catalog, &project, child), Some(a));
    drop(catalog);
    let restarted = load_catalog(&projects, &settings);
    assert_eq!(origin_of(&restarted, &project, child), Some(a));
}

#[test]
fn an_origin_that_fails_validation_leaves_the_session_top_level() {
    // FR-009: another worktree, an archived session, and a session the catalog does not know.
    let dir = tempfile::tempdir().unwrap();
    let (projects, settings, project) = origin_paths(dir.path());
    let mut catalog = empty_project_catalog(&projects, &settings, &project);
    let elsewhere = catalog
        .create_session(
            &project,
            "other",
            AiCli::ClaudeCode,
            Some(false),
            Additional::No,
            Standing::worker(Depth(0)),
        )
        .unwrap();
    let gone = catalog
        .create_session(
            &project,
            "w",
            AiCli::ClaudeCode,
            Some(false),
            Additional::No,
            Standing::worker(Depth(0)),
        )
        .unwrap();
    catalog.archive_session(gone).unwrap();
    let unknown = SessionId::from_uuid(Uuid::from_u128(0xdead));

    for candidate in [elsewhere, gone, unknown] {
        let child = adopt_into(&mut catalog, &project, "w");
        assert!(!catalog.record_origin(child, candidate, false).unwrap());
        assert_eq!(origin_of(&catalog, &project, child), None);
    }
}

// --- Feature 551, US3: a provider-reported origin that is not yet known (T027, R4) ---------------

/// A session with a chosen id, as a provider's store names it, added beside the others of `wt`.
fn appear(catalog: &mut Catalog, project: &Path, wt: &str, id: SessionId) {
    let session = Session::restored(
        id,
        SessionLocation::Worktree(wt.into()),
        SessionLabel::Pending,
        TerminalMode::AiCli,
        AiCli::Codex,
    );
    catalog
        .attach_session_as(project, session, Additional::Yes)
        .unwrap();
}

#[test]
fn a_reported_origin_not_yet_known_is_kept_pending_and_stands_once_it_appears() {
    // FR-016: event order is irrelevant. The child is adopted before its origin.
    let dir = tempfile::tempdir().unwrap();
    let (projects, settings, project) = origin_paths(dir.path());
    let mut catalog = empty_project_catalog(&projects, &settings, &project);
    let child = adopt_into(&mut catalog, &project, "w");
    let parent = SessionId::from_uuid(Uuid::from_u128(0xA1));

    assert!(catalog.record_origin(child, parent, true).unwrap());
    assert_eq!(origin_of(&catalog, &project, child), Some(parent));
    assert_eq!(catalog.settle_pending_origins(&project).unwrap(), 0);

    // The origin appears in the same worktree: the full check passes and nothing changes.
    appear(&mut catalog, &project, "w", parent);
    assert_eq!(catalog.settle_pending_origins(&project).unwrap(), 0);
    assert_eq!(origin_of(&catalog, &project, child), Some(parent));
    assert!(
        !catalog.record_origin(child, parent, true).unwrap(),
        "written once"
    );
}

#[test]
fn a_pending_origin_that_fails_the_full_check_is_cleared_once_and_never_recorded_again() {
    // R4: the origin appears in another worktree. The stored origin is cleared, `origin_rejected`
    // is persisted, and neither a later settle nor a later report brings it back.
    let dir = tempfile::tempdir().unwrap();
    let (projects, settings, project) = origin_paths(dir.path());
    let mut catalog = empty_project_catalog(&projects, &settings, &project);
    let child = adopt_into(&mut catalog, &project, "w");
    let pending = SessionId::from_uuid(Uuid::from_u128(0xB1));
    assert!(catalog.record_origin(child, pending, true).unwrap());
    appear(&mut catalog, &project, "other", pending);

    assert_eq!(catalog.settle_pending_origins(&project).unwrap(), 1);
    assert_eq!(origin_of(&catalog, &project, child), None);
    assert_eq!(catalog.settle_pending_origins(&project).unwrap(), 0);
    assert!(!catalog.record_origin(child, pending, true).unwrap());
    assert!(
        catalog
            .origin_candidates(&project)
            .iter()
            .all(|c| c.id != child),
        "discovery skips a session whose origin was rejected"
    );

    drop(catalog);
    let restarted = load_catalog(&projects, &settings);
    assert_eq!(origin_of(&restarted, &project, child), None);
    assert!(restarted
        .origin_candidates(&project)
        .iter()
        .all(|c| c.id != child));
}

#[test]
fn a_reported_origin_that_fails_at_once_is_not_asked_for_again() {
    // The provider names a session of another worktree: rejected now, remembered, never re-recorded.
    let dir = tempfile::tempdir().unwrap();
    let (projects, settings, project) = origin_paths(dir.path());
    let mut catalog = empty_project_catalog(&projects, &settings, &project);
    let child = adopt_into(&mut catalog, &project, "w");
    let elsewhere = adopt_into(&mut catalog, &project, "other");

    assert!(!catalog.record_origin(child, elsewhere, true).unwrap());
    assert_eq!(origin_of(&catalog, &project, child), None);
    assert!(catalog
        .origin_candidates(&project)
        .iter()
        .all(|c| c.id != child));
    drop(catalog);
    let restarted = load_catalog(&projects, &settings);
    assert!(restarted
        .origin_candidates(&project)
        .iter()
        .all(|c| c.id != child));
}

#[test]
fn only_open_sessions_without_an_origin_are_candidates_for_a_provider_report() {
    let dir = tempfile::tempdir().unwrap();
    let (projects, settings, project) = origin_paths(dir.path());
    let mut catalog = empty_project_catalog(&projects, &settings, &project);
    let top = adopt_into(&mut catalog, &project, "w");
    let child = adopt_into(&mut catalog, &project, "w");
    let closed = adopt_into(&mut catalog, &project, "w");
    assert!(catalog.record_origin(child, top, true).unwrap());
    catalog.archive_session(closed).unwrap();

    let ids: Vec<SessionId> = catalog
        .origin_candidates(&project)
        .iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(ids, vec![top]);
}

// --- Feature 776: adoption keeps one session per location (FR-012, T025) -----------------------

fn found(id: u128, location: SessionLocation) -> Session {
    Session::restored(
        SessionId::from_uuid(Uuid::from_u128(id)),
        location,
        SessionLabel::Pending,
        TerminalMode::AiCli,
        AiCli::ClaudeCode,
    )
}

#[test]
fn adoption_takes_at_most_one_session_per_location_and_none_where_one_exists() {
    let (_dir, mut catalog, project, existing) = catalog_with_one_session();
    let worktree = || SessionLocation::Worktree("w".into());

    let adopted = catalog.adopt_discovered_sessions(
        &project,
        vec![
            found(0xA1, SessionLocation::Default), // occupied by the catalogued session
            found(0xA2, worktree()),
            found(0xA3, worktree()), // second for the same free location
        ],
    );

    assert_eq!(adopted, 1, "only the first session of the free location");
    let ids: Vec<Uuid> = catalog.workspace().sessions[&project]
        .iter()
        .map(|s| s.id.0)
        .collect();
    assert!(ids.contains(&existing.0));
    assert!(ids.contains(&Uuid::from_u128(0xA2)));
    assert!(
        !ids.contains(&Uuid::from_u128(0xA1)),
        "the occupied location"
    );
    assert!(
        !ids.contains(&Uuid::from_u128(0xA3)),
        "the location's second"
    );
}
