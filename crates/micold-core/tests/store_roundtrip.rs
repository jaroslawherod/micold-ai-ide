//! US2 tests: the JSON project store round-trips and degrades gracefully. Uses `tempfile`
//! — never the real user data directory (research R7/R8; storage-schema contract).

use micold_core::sessions::session::AiCli;
use micold_core::workspaces::project::{Availability, Project};
use micold_core::workspaces::store::{JsonFileStore, LoadStatus, ProjectStore};
use micold_core::workspaces::workspace::Workspace;
use std::path::{Path, PathBuf};
use tempfile::tempdir;

fn project(path: &str, name: &str, git: bool) -> Project {
    Project {
        path: PathBuf::from(path),
        display_name: name.to_string(),
        is_git_repo: git,
        availability: Availability::Available,
        area: None,
    }
}

#[test]
fn save_then_load_roundtrips() {
    let dir = tempdir().unwrap();
    let store = JsonFileStore::at(dir.path().join("projects.json"));

    let mut ws = Workspace::empty();
    ws.projects.push(project("/a/one", "one", true));
    ws.projects.push(project("/b/two", "Two", false));
    ws.active = Some(PathBuf::from("/b/two"));
    store.save(&ws).unwrap();

    let out = store.load();
    assert_eq!(out.status, LoadStatus::Loaded);
    assert_eq!(out.workspace.projects.len(), 2);
    assert_eq!(out.workspace.projects[0].path, PathBuf::from("/a/one"));
    assert_eq!(out.workspace.projects[0].display_name, "one");
    assert!(out.workspace.projects[0].is_git_repo);
    assert!(!out.workspace.projects[1].is_git_repo);
    assert_eq!(out.workspace.active, Some(PathBuf::from("/b/two")));
}

#[test]
fn missing_file_loads_empty() {
    let dir = tempdir().unwrap();
    let store = JsonFileStore::at(dir.path().join("does-not-exist.json"));

    let out = store.load();
    assert_eq!(out.status, LoadStatus::Missing);
    assert!(out.workspace.projects.is_empty());
    assert_eq!(out.workspace.active, None);
}

#[test]
fn corrupt_file_recovers_to_empty() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("projects.json");
    std::fs::write(&path, "this is not json").unwrap();
    let store = JsonFileStore::at(path);

    let out = store.load();
    assert_eq!(out.status, LoadStatus::Recovered);
    assert!(out.workspace.projects.is_empty());
    assert_eq!(out.workspace.active, None);
}

#[test]
fn dangling_last_active_loads_as_no_active() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("projects.json");
    let json = r#"{"schema_version":1,"last_active":"/gone",
                   "projects":[{"path":"/a","display_name":"a","is_git_repo":false}]}"#;
    std::fs::write(&path, json).unwrap();
    let store = JsonFileStore::at(path);

    let out = store.load();
    assert_eq!(out.workspace.projects.len(), 1);
    assert_eq!(out.workspace.active, None);
}

#[test]
fn unknown_fields_are_ignored() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("projects.json");
    let json = r#"{"schema_version":1,"extra":"ignored",
                   "projects":[{"path":"/a","display_name":"a","is_git_repo":true,"future":42}]}"#;
    std::fs::write(&path, json).unwrap();
    let store = JsonFileStore::at(path);

    let out = store.load();
    assert_eq!(out.workspace.projects.len(), 1);
    assert!(out.workspace.projects[0].is_git_repo);
}

#[test]
fn renamed_display_name_persists_across_save_and_load() {
    let dir = tempdir().unwrap();
    let store = JsonFileStore::at(dir.path().join("projects.json"));

    let mut ws = Workspace::empty();
    ws.projects.push(project("/a", "old-name", false));
    ws.rename(Path::new("/a"), "new-name").unwrap();
    store.save(&ws).unwrap();

    let out = store.load();
    assert_eq!(out.workspace.projects[0].display_name, "new-name");
}

#[test]
fn corrupt_file_is_preserved_as_backup() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("projects.json");
    std::fs::write(&path, "definitely not json").unwrap();
    let store = JsonFileStore::at(path.clone());

    let _ = store.load();

    // The corrupt file is moved aside (best-effort) before recovery (research R8).
    assert!(path.with_extension("json.bak").exists());
}

// --- 002 BUG-007: the recovery says where the unreadable file went (FR-012d) ---

/// The load reports the copy it made, so the launch can name it.
#[test]
fn a_recovered_catalog_reports_where_it_was_kept() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("projects.json");
    std::fs::write(&path, "{ \"projects\": [ ").unwrap();

    let out = JsonFileStore::at(path.clone()).load();

    assert_eq!(out.status, LoadStatus::Recovered);
    assert_eq!(out.preserved, Some(path.with_extension("json.bak")));
    assert_eq!(
        std::fs::read_to_string(path.with_extension("json.bak")).unwrap(),
        "{ \"projects\": [ "
    );
}

/// A second recovery never lands on the first one's copy: that copy is the list the first notice
/// told the user to restore from.
#[test]
fn a_second_recovery_keeps_the_first_copy() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("projects.json");
    let first = path.with_extension("json.bak");
    std::fs::write(&first, "the twenty projects the first notice pointed at").unwrap();
    std::fs::write(&path, "damaged again").unwrap();

    let out = JsonFileStore::at(path.clone()).load();

    let second = dir.path().join("projects.json.bak.2");
    assert_eq!(out.preserved, Some(second.clone()));
    assert_eq!(
        std::fs::read_to_string(&first).unwrap(),
        "the twenty projects the first notice pointed at",
        "the second recovery overwrote the first copy"
    );
    assert_eq!(std::fs::read_to_string(&second).unwrap(), "damaged again");
}

/// A file that cannot even be read as text is moved aside like a parse failure. Left in place,
/// the next save would write the empty catalog over the only copy of the list — and a `.bak` left
/// by an earlier recovery must not be reported as this file's copy.
#[test]
fn a_catalog_that_is_not_text_is_moved_aside_too() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("projects.json");
    std::fs::write(path.with_extension("json.bak"), "an older recovery").unwrap();
    std::fs::write(&path, [0x7b, 0xff, 0xfe, 0x7d]).unwrap();

    let out = JsonFileStore::at(path.clone()).load();

    assert_eq!(out.status, LoadStatus::Recovered);
    let kept = dir.path().join("projects.json.bak.2");
    assert_eq!(out.preserved, Some(kept.clone()));
    assert_eq!(std::fs::read(&kept).unwrap(), vec![0x7b, 0xff, 0xfe, 0x7d]);
    assert!(
        !path.exists(),
        "the unreadable file was left where a save would overwrite it"
    );
}

/// A clean load and a first run moved nothing.
#[test]
fn a_loaded_or_missing_catalog_reports_no_copy() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("projects.json");
    let store = JsonFileStore::at(path.clone());
    assert_eq!(store.load().preserved, None);
    assert!(store.is_missing());

    store.save(&Workspace::empty()).unwrap();
    assert_eq!(store.load().preserved, None);
    assert!(!store.is_missing());
}

// --- Feature 008 US3: per-worktree display-name override persistence ---

#[test]
fn worktree_display_name_override_roundtrips() {
    let dir = tempdir().unwrap();
    let store = JsonFileStore::at(dir.path().join("projects.json"));

    let mut ws = Workspace::empty();
    ws.projects.push(project("/repo", "repo", true));
    ws.active = Some(PathBuf::from("/repo"));
    ws.set_worktree_name("feat-abc-123_login-page", "My Login")
        .unwrap();
    store.save(&ws).unwrap();

    let out = store.load();
    assert_eq!(out.status, LoadStatus::Loaded);
    assert_eq!(out.workspace.active, Some(PathBuf::from("/repo")));
    assert_eq!(
        out.workspace.worktree_name("feat-abc-123_login-page"),
        Some("My Login")
    );
}

#[test]
fn missing_worktree_names_field_loads_without_override() {
    // An older file (no `worktree_display_names`) loads fine — no schema bump (FR-015).
    let dir = tempdir().unwrap();
    let path = dir.path().join("projects.json");
    let json = r#"{"schema_version":1,"last_active":"/repo",
                   "projects":[{"path":"/repo","display_name":"repo","is_git_repo":true}]}"#;
    std::fs::write(&path, json).unwrap();
    let store = JsonFileStore::at(path);

    let out = store.load();
    assert_eq!(out.status, LoadStatus::Loaded);
    assert_eq!(out.workspace.active, Some(PathBuf::from("/repo")));
    assert_eq!(out.workspace.worktree_name("feat-x"), None);
}

#[test]
fn a_file_holding_a_pre_552_hide_preference_loads_and_hides_nothing() {
    // 552 FR-010: the "Show agent worktrees" preference of 014 is gone; a file that still carries
    // its key, at either level, loads as an ordinary catalog, and the workspace has nothing that
    // could hide a worktree.
    let dir = tempdir().unwrap();
    let path = dir.path().join("projects.json");
    let json = r#"{"schema_version":1,"last_active":"/repo","show_agent_worktrees":false,
                   "projects":[{"path":"/repo","display_name":"repo","is_git_repo":true,
                                "show_agent_worktrees":false,"hide_agent_worktrees":true}]}"#;
    std::fs::write(&path, json).unwrap();
    let store = JsonFileStore::at(path);

    let out = store.load();

    assert_eq!(out.status, LoadStatus::Loaded);
    assert_eq!(out.workspace.projects.len(), 1);
    assert_eq!(out.workspace.active, Some(PathBuf::from("/repo")));
}

// T026 (010-root-dir-session, contracts/storage-schema.md backward-compatibility guarantee):
// a `projects.json` shaped exactly as it was before this feature — `worktree_dir` always a
// plain JSON string, across multiple sessions and multiple projects — loads unchanged, with
// zero `SessionLocation::Default` sessions inferred anywhere.
#[test]
fn pre_feature_010_catalog_with_multiple_sessions_loads_as_all_worktree_located() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("projects.json");
    let json = r#"{"schema_version":1,"last_active":"/repo-a","projects":[
        {"path":"/repo-a","display_name":"repo-a","is_git_repo":true,"sessions":[
            {"id":"11111111-1111-1111-1111-111111111111","worktree_dir":"feat-one","title":"One"},
            {"id":"22222222-2222-2222-2222-222222222222","worktree_dir":"feat-two","title":null}
        ]},
        {"path":"/repo-b","display_name":"repo-b","is_git_repo":true,"sessions":[
            {"id":"33333333-3333-3333-3333-333333333333","worktree_dir":"chore-cleanup","title":null}
        ]}
    ]}"#;
    std::fs::write(&path, json).unwrap();
    let store = JsonFileStore::at(path);

    let out = store.load();
    assert_eq!(out.status, LoadStatus::Loaded);

    use micold_core::sessions::session::SessionLocation;
    let all_sessions = out.workspace.sessions.values().flat_map(|list| list.iter());
    let mut count = 0;
    for session in all_sessions {
        count += 1;
        assert!(
            matches!(session.location, SessionLocation::Worktree(_)),
            "a pre-feature-010 session must never be misread as Default: {:?}",
            session.location
        );
    }
    assert_eq!(count, 3, "all three legacy sessions loaded");
}

// --- Feature 014: forgetting removes the catalog entry AND its per-project state file ---

#[test]
fn forgotten_project_does_not_reappear_and_survivors_stay_intact() {
    use micold_core::sessions::session::{AiCli, Session, SessionLocation};
    let dir = tempdir().unwrap();
    let store = JsonFileStore::at(dir.path().join("projects.json"));

    let mut ws = Workspace::empty();
    ws.projects.push(project("/keep", "keep", true));
    ws.projects.push(project("/drop", "drop", true));
    ws.active = Some(PathBuf::from("/keep"));
    ws.sessions.insert(
        PathBuf::from("/drop"),
        vec![Session::start_new(
            SessionLocation::Worktree("feat-x".to_string()),
            AiCli::ClaudeCode,
        )],
    );
    store.save(&ws).unwrap();
    // The dropped project's per-project state file exists after the initial save.
    assert!(store.project_state_path(Path::new("/drop")).exists());

    // Forget /drop: prune the catalog entry + metadata, then delete its state file.
    ws.forget(Path::new("/drop"));
    store.remove_project_state(Path::new("/drop")).unwrap();
    store.save(&ws).unwrap();

    let out = store.load();
    assert_eq!(out.workspace.projects.len(), 1);
    assert_eq!(out.workspace.projects[0].path, PathBuf::from("/keep"));
    assert_eq!(out.workspace.active, Some(PathBuf::from("/keep")));
    // FR-005/FR-012: no lingering per-project state, so no old sessions can be resurrected.
    assert!(!store.project_state_path(Path::new("/drop")).exists());
    assert!(!out.workspace.sessions.contains_key(Path::new("/drop")));
}

#[test]
fn remove_project_state_is_idempotent_and_ok_when_absent() {
    let dir = tempdir().unwrap();
    let store = JsonFileStore::at(dir.path().join("projects.json"));

    // Removing a never-written project's state file is success, not an error (idempotent).
    store
        .remove_project_state(Path::new("/never-existed"))
        .unwrap();
    store
        .remove_project_state(Path::new("/never-existed"))
        .unwrap();
}

#[test]
fn save_is_atomic_and_leaves_no_temp_file() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("projects.json");
    let store = JsonFileStore::at(path.clone());

    store.save(&Workspace::empty()).unwrap();

    assert!(path.exists());
    // The temp file used for the atomic write must be renamed away, not left behind.
    assert!(!path.with_extension("json.tmp").exists());
}

// --- Feature 025: the last-session memory ------------------------------------------------------
//
// The memory is one id per project, stored in that project's own state file beside its sessions —
// the same file, the same writer, the same deletion when a project is forgotten.

#[test]
fn the_last_session_memory_survives_save_and_load() {
    let dir = tempdir().unwrap();
    let store = JsonFileStore::at(dir.path().join("projects.json"));

    let mut ws = Workspace::empty();
    ws.projects.push(project("/a/one", "one", true));
    let session = micold_core::sessions::session::Session::start_new(
        micold_core::sessions::session::SessionLocation::Default,
        AiCli::ClaudeCode,
    );
    let id = session.id;
    ws.sessions.insert(PathBuf::from("/a/one"), vec![session]);
    ws.foreground_by_project.insert(PathBuf::from("/a/one"), id);

    store.save(&ws).unwrap();
    let loaded = store.load().workspace;

    assert_eq!(
        loaded.foreground_by_project.get(Path::new("/a/one")),
        Some(&id),
        "the whole feature: the session you were last on is still known after a restart"
    );
}

#[test]
fn a_project_with_no_memory_round_trips_as_none() {
    let dir = tempdir().unwrap();
    let store = JsonFileStore::at(dir.path().join("projects.json"));

    let mut ws = Workspace::empty();
    ws.projects.push(project("/a/one", "one", true));

    store.save(&ws).unwrap();
    let loaded = store.load().workspace;

    assert!(
        loaded.foreground_by_project.is_empty(),
        "absence is a real answer, not an id that happens to match nothing — a project nobody has \
         used a session in must load as having no memory at all"
    );
}

#[test]
fn a_state_file_written_before_this_feature_still_loads() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("projects.json");
    let store = JsonFileStore::at(root.clone());

    // Save a project the ordinary way, then rewrite its state file without the new field —
    // exactly the shape every existing installation has on disk today.
    let mut ws = Workspace::empty();
    ws.projects.push(project("/a/one", "one", true));
    ws.sessions.insert(
        PathBuf::from("/a/one"),
        vec![micold_core::sessions::session::Session::start_new(
            micold_core::sessions::session::SessionLocation::Default,
            AiCli::ClaudeCode,
        )],
    );
    store.save(&ws).unwrap();

    let state_dir = root.parent().unwrap().join("projects");
    let state_file = std::fs::read_dir(&state_dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "json"))
        .expect("the project's state file");
    let text = std::fs::read_to_string(&state_file).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    value.as_object_mut().unwrap().remove("last_session");
    std::fs::write(&state_file, serde_json::to_string(&value).unwrap()).unwrap();

    let loaded = store.load();

    assert_eq!(
        loaded.status,
        LoadStatus::Loaded,
        "a file written by a build that predates this feature must load normally, not as corrupt \
         — this is the claim that lets the field ship without a schema_version bump"
    );
    assert!(loaded.workspace.foreground_by_project.is_empty());
    assert_eq!(
        loaded
            .workspace
            .sessions
            .get(Path::new("/a/one"))
            .map(Vec::len),
        Some(1),
        "and the rest of the file is unaffected"
    );
}

#[test]
fn two_projects_remember_independently() {
    let dir = tempdir().unwrap();
    let store = JsonFileStore::at(dir.path().join("projects.json"));

    let mut ws = Workspace::empty();
    ws.projects.push(project("/a/one", "one", true));
    ws.projects.push(project("/a/two", "two", true));
    let a = micold_core::sessions::session::Session::start_new(
        micold_core::sessions::session::SessionLocation::Default,
        AiCli::ClaudeCode,
    );
    let b = micold_core::sessions::session::Session::start_new(
        micold_core::sessions::session::SessionLocation::Default,
        AiCli::ClaudeCode,
    );
    let (a_id, b_id) = (a.id, b.id);
    ws.sessions.insert(PathBuf::from("/a/one"), vec![a]);
    ws.sessions.insert(PathBuf::from("/a/two"), vec![b]);
    ws.foreground_by_project
        .insert(PathBuf::from("/a/one"), a_id);
    ws.foreground_by_project
        .insert(PathBuf::from("/a/two"), b_id);

    store.save(&ws).unwrap();
    let loaded = store.load().workspace;

    assert_eq!(
        loaded.foreground_by_project.get(Path::new("/a/one")),
        Some(&a_id)
    );
    assert_eq!(
        loaded.foreground_by_project.get(Path::new("/a/two")),
        Some(&b_id),
        "each project's memory lives in its own file, so one cannot overwrite the other"
    );
}

#[test]
fn closing_the_remembered_session_does_not_erase_the_memory() {
    let dir = tempdir().unwrap();
    let store = JsonFileStore::at(dir.path().join("projects.json"));

    let mut ws = Workspace::empty();
    ws.projects.push(project("/a/one", "one", true));
    let mut session = micold_core::sessions::session::Session::start_new(
        micold_core::sessions::session::SessionLocation::Default,
        AiCli::ClaudeCode,
    );
    let id = session.id;
    session.archive();
    ws.sessions.insert(PathBuf::from("/a/one"), vec![session]);
    ws.foreground_by_project.insert(PathBuf::from("/a/one"), id);

    store.save(&ws).unwrap();
    let loaded = store.load().workspace;

    assert_eq!(
        loaded.foreground_by_project.get(Path::new("/a/one")),
        Some(&id),
        "the memory still names it. Nothing is restored from it — a closed session cannot be — but \
         the memory is replaced only by another session becoming current, never erased by the \
         pointer going away (FR-005a, invariant I0)"
    );
}

// --- 016 BUG-002 (T077): the worktrees a project shows from elsewhere ---------------------------
//
// The one thing inclusion persists, in the same file, with the same writer and the same deletion
// on forget as everything else per project. Everything *about* those worktrees stays derived.

#[test]
fn included_worktrees_survive_save_and_load() {
    let dir = tempdir().unwrap();
    let store = JsonFileStore::at(dir.path().join("projects.json"));

    let mut ws = Workspace::empty();
    ws.projects.push(project("/a/one", "one", true));
    ws.included_worktrees.insert(
        PathBuf::from("/a/one"),
        vec![
            PathBuf::from("/elsewhere/worktrees/fix-olx"),
            PathBuf::from("/other/checkout"),
        ],
    );

    store.save(&ws).unwrap();
    let loaded = store.load().workspace;

    assert_eq!(
        loaded.included_worktrees.get(Path::new("/a/one")),
        Some(&vec![
            PathBuf::from("/elsewhere/worktrees/fix-olx"),
            PathBuf::from("/other/checkout"),
        ]),
        "the whole of FR-030: a worktree you asked the app to show is still shown after a restart"
    );
}

#[test]
fn included_worktrees_are_per_project() {
    let dir = tempdir().unwrap();
    let store = JsonFileStore::at(dir.path().join("projects.json"));

    let mut ws = Workspace::empty();
    ws.projects.push(project("/a/one", "one", true));
    ws.projects.push(project("/b/two", "two", true));
    ws.included_worktrees.insert(
        PathBuf::from("/a/one"),
        vec![PathBuf::from("/elsewhere/worktrees/fix-olx")],
    );

    store.save(&ws).unwrap();
    let loaded = store.load().workspace;

    assert!(
        !loaded.included_worktrees.contains_key(Path::new("/b/two")),
        "asking one project to show a worktree says nothing about any other project — the two are \
         different repositories and the path means nothing in the second"
    );
}

#[test]
fn a_project_that_included_nothing_loads_with_nothing() {
    let dir = tempdir().unwrap();
    let store = JsonFileStore::at(dir.path().join("projects.json"));

    let mut ws = Workspace::empty();
    ws.projects.push(project("/a/one", "one", true));

    store.save(&ws).unwrap();
    let loaded = store.load().workspace;

    assert!(
        loaded.included_worktrees.is_empty(),
        "every worktree comes from where it lives until someone says otherwise"
    );
}

#[test]
fn a_state_file_written_before_inclusion_still_loads() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("projects.json");
    let store = JsonFileStore::at(root.clone());

    let mut ws = Workspace::empty();
    ws.projects.push(project("/a/one", "one", true));
    ws.included_worktrees.insert(
        PathBuf::from("/a/one"),
        vec![PathBuf::from("/elsewhere/worktrees/fix-olx")],
    );
    store.save(&ws).unwrap();

    // Strip the field, which is the shape every installation has on disk today.
    let state_dir = root.parent().unwrap().join("projects");
    let state_file = std::fs::read_dir(&state_dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "json"))
        .expect("the project's state file");
    let text = std::fs::read_to_string(&state_file).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(
        value
            .as_object_mut()
            .unwrap()
            .remove("included_worktrees")
            .is_some(),
        "the field must actually be written, or the rest of this test proves nothing"
    );
    std::fs::write(&state_file, serde_json::to_string(&value).unwrap()).unwrap();

    let loaded = store.load();

    assert_eq!(
        loaded.status,
        LoadStatus::Loaded,
        "a file written before inclusion existed must load normally rather than as corrupt — this \
         is the claim that lets the field ship without a schema_version bump"
    );
    assert!(
        loaded.workspace.included_worktrees.is_empty(),
        "and absent means nothing included, which is exactly the behaviour that file was written by"
    );
}

#[test]
fn forgetting_a_project_forgets_what_it_included() {
    let mut ws = Workspace::empty();
    ws.projects.push(project("/a/one", "one", true));
    ws.included_worktrees.insert(
        PathBuf::from("/a/one"),
        vec![PathBuf::from("/elsewhere/worktrees/fix-olx")],
    );

    ws.forget(Path::new("/a/one"));

    assert!(
        ws.included_worktrees.is_empty(),
        "inclusion is metadata keyed by project path, so it goes when the project does (feature \
         014, FR-003/FR-005). Nothing on disk is touched either way (FR-028)"
    );
}
// ---------------------------------------------------------------------------------------
// Feature 026 (T036/T037) — the session's AI CLI survives, and an unknown one is a refusal
// ---------------------------------------------------------------------------------------

/// Save a workspace holding one session per provider and read it back.
///
/// Through the real store rather than by hand-writing JSON: the round-trip is what SC-003 is
/// about, and the mapping between `AiCli` and its persisted mirror is the part that could be
/// wired backwards while both directions still "worked" on the default variant alone.
#[test]
fn a_sessions_ai_cli_survives_save_and_load() {
    use micold_core::sessions::session::{AiCli, Session, SessionLocation};
    let dir = tempdir().unwrap();
    let store = JsonFileStore::at(dir.path().join("projects.json"));

    let repo = PathBuf::from("/repo");
    let claude = Session::start_new(SessionLocation::Default, AiCli::ClaudeCode);
    let copilot = Session::start_new(
        SessionLocation::Worktree("feat-x".to_string()),
        AiCli::Copilot,
    );

    let mut ws = Workspace::empty();
    ws.projects.push(project("/repo", "repo", true));
    ws.sessions
        .insert(repo.clone(), vec![claude.clone(), copilot.clone()]);
    store.save(&ws).unwrap();

    let out = store.load();
    assert_eq!(out.status, LoadStatus::Loaded);
    let sessions = &out.workspace.sessions[&repo];
    let provider_of = |id| {
        sessions
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.provider)
            .expect("session present")
    };
    assert_eq!(provider_of(claude.id), AiCli::ClaudeCode);
    assert_eq!(
        provider_of(copilot.id),
        AiCli::Copilot,
        "the Copilot session came back as a Copilot session — this and the load below are SC-003"
    );
}

#[test]
fn a_session_written_before_this_feature_loads_as_claude_code() {
    // FR-013. Hand-written at the previous shape, with no `provider` key anywhere, because that is
    // the file this has to load. Every session that existed before feature 026 ran Claude Code, so
    // the serde default *is* the migration — there is nothing to convert.
    use micold_core::sessions::session::AiCli;
    let dir = tempdir().unwrap();
    let path = dir.path().join("projects.json");
    std::fs::write(
        &path,
        r#"{"schema_version":1,"last_active":"/repo","projects":[
            {"path":"/repo","display_name":"repo","is_git_repo":true,"sessions":[
                {"id":"11111111-1111-1111-1111-111111111111","worktree_dir":"feat-one","title":"One","mode":"AiCli","archived":false}
            ]}
        ]}"#,
    )
    .unwrap();

    let out = JsonFileStore::at(path).load();
    assert_eq!(
        out.status,
        LoadStatus::Loaded,
        "an older file is not a corrupt one — the missing field is a default, not a recovery"
    );
    let session = out
        .workspace
        .sessions
        .values()
        .flatten()
        .next()
        .expect("the legacy session loaded");
    assert_eq!(session.provider, AiCli::ClaudeCode);
    assert_eq!(
        session.label,
        micold_core::sessions::session::SessionLabel::Named("One".to_string()),
        "and the rest of the record is intact, so the default did not arrive by the file being \
         discarded and rebuilt"
    );
}

#[test]
fn the_schema_version_does_not_move_for_this_field() {
    // Research R8. The field is additive and defaulted, exactly as `mode` and `archived` were
    // before it, so an older build reads a newer file and gets the right answer for every session
    // it has ever written. A bump would cost a migration path purely to express a default.
    use micold_core::sessions::session::{AiCli, Session, SessionLocation};
    let dir = tempdir().unwrap();
    let path = dir.path().join("projects.json");
    let store = JsonFileStore::at(path.clone());

    let mut ws = Workspace::empty();
    ws.projects.push(project("/repo", "repo", true));
    ws.sessions.insert(
        PathBuf::from("/repo"),
        vec![Session::start_new(SessionLocation::Default, AiCli::Copilot)],
    );
    store.save(&ws).unwrap();

    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(written["schema_version"], 1);
}

#[test]
fn an_unknown_provider_is_a_load_error_not_a_silent_fallback() {
    // The data-model's round-trip table, and the one place this feature deliberately chooses the
    // *less* forgiving behaviour.
    //
    // `#[serde(other)]` on the persisted enum would make a future `"Gemini"` load as `ClaudeCode`,
    // and the consequence is not a cosmetic mislabel: the next resume would start `claude` in that
    // worktree, against a conversation it has never seen. Declining to load is safer, and the
    // store's existing malformed-file recovery already knows what to do with a file it cannot
    // parse — it recovers to empty and preserves the original as a backup.
    let dir = tempdir().unwrap();
    let path = dir.path().join("projects.json");
    std::fs::write(
        &path,
        r#"{"schema_version":1,"last_active":"/repo","projects":[
            {"path":"/repo","display_name":"repo","is_git_repo":true,"sessions":[
                {"id":"11111111-1111-1111-1111-111111111111","worktree_dir":"feat-one","title":"One","provider":"Gemini"}
            ]}
        ]}"#,
    )
    .unwrap();

    let out = JsonFileStore::at(path.clone()).load();
    assert_eq!(
        out.status,
        LoadStatus::Recovered,
        "an unrecognised provider makes the file unparseable, which the existing recovery path \
         handles — rather than being quietly coerced to a CLI the session does not run"
    );
    assert!(
        out.workspace.sessions.is_empty(),
        "nothing was reconstructed under a guessed provider"
    );
    assert!(
        path.with_extension("json.bak").exists(),
        "and the unreadable original is moved aside rather than deleted — the same recovery the          store already applies to any file it cannot parse, which is exactly why declining to load          an unknown provider is a safe failure rather than a destructive one"
    );
}

// ---------------------------------------------------------------------------------------
// Feature 552 (T022): the 029 provenance keys are read and ignored, and dropped on the next save.
// ---------------------------------------------------------------------------------------

#[test]
fn legacy_provenance_keys_load_without_error_and_are_dropped_on_save() {
    let dir = tempdir().unwrap();
    let store = JsonFileStore::at(dir.path().join("projects.json"));

    let mut ws = Workspace::empty();
    ws.projects.push(project("/a", "a", true));
    store.save(&ws).unwrap();

    let path = store.project_state_path(Path::new("/a"));
    std::fs::write(
        &path,
        r#"{"schema_version":1,"sessions":[],"worktree_display_names":{"feat-x":"Feature X"},
            "worktree_provenance":["feat-x","fix-y"],"provenance_migrated":true}"#,
    )
    .unwrap();

    let out = store.load();
    assert_eq!(out.status, LoadStatus::Loaded);
    assert!(
        out.workspace.unreadable_projects.is_empty(),
        "legacy keys are not corruption"
    );
    assert_eq!(
        out.workspace
            .worktree_names
            .get(Path::new("/a"))
            .and_then(|n| n.get("feat-x"))
            .map(String::as_str),
        Some("Feature X"),
        "everything else in the file is read as before"
    );

    store.save(&out.workspace).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("worktree_provenance"), "{text}");
    assert!(!text.contains("provenance_migrated"), "{text}");
    assert!(text.contains("Feature X"), "{text}");
}

// --- 002 BUG-006: a stored document without its version number (FR-012c) ---

/// A `projects.json` that omits `schema_version` is a readable catalog, not a corrupt one: nothing
/// reads the number, so its absence must not cost the user their project list (FR-012c, FR-008).
#[test]
fn a_catalog_without_a_version_number_loads_its_projects() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("projects.json");
    let json = r#"{"last_active":"/b/two",
                   "projects":[{"path":"/a/one","display_name":"One","is_git_repo":true},
                               {"path":"/b/two","display_name":"Second","is_git_repo":false}]}"#;
    std::fs::write(&path, json).unwrap();
    let store = JsonFileStore::at(path.clone());

    let out = store.load();

    assert_eq!(
        out.status,
        LoadStatus::Loaded,
        "a catalog with no version number is read, not recovered as corrupt"
    );
    assert_eq!(out.workspace.projects.len(), 2);
    assert_eq!(out.workspace.projects[0].path, PathBuf::from("/a/one"));
    assert_eq!(out.workspace.projects[0].display_name, "One");
    assert!(out.workspace.projects[0].is_git_repo);
    assert_eq!(out.workspace.projects[1].path, PathBuf::from("/b/two"));
    assert_eq!(out.workspace.projects[1].display_name, "Second");
    assert!(!out.workspace.projects[1].is_git_repo);
    assert_eq!(out.workspace.active, Some(PathBuf::from("/b/two")));
    assert!(
        !path.with_extension("json.bak").exists(),
        "nothing is moved aside: the file was never corrupt"
    );

    // The next save writes the version the build knows, not the `0` the absent number read as.
    store.save(&out.workspace).unwrap();
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(written["schema_version"], 1);
    assert_eq!(store.load().workspace.projects.len(), 2);
}

// --- Feature 488: Codex and OpenCode sessions are remembered (FR-002) ------------------------

#[test]
fn every_provider_survives_a_save_and_load() {
    use micold_core::sessions::session::{Session, SessionLocation};
    let dir = tempdir().unwrap();
    let store = JsonFileStore::at(dir.path().join("projects.json"));
    let mut ws = Workspace::empty();
    ws.projects.push(project("/p", "p", true));
    ws.active = Some(PathBuf::from("/p"));
    ws.sessions.insert(
        PathBuf::from("/p"),
        AiCli::ALL
            .into_iter()
            .map(|cli| Session::start_new(SessionLocation::Worktree("feat".to_string()), cli))
            .collect(),
    );
    store.save(&ws).unwrap();

    let loaded = store.load().workspace;
    let providers: Vec<AiCli> = loaded.sessions[Path::new("/p")]
        .iter()
        .map(|session| session.provider)
        .collect();
    assert_eq!(providers, AiCli::ALL.to_vec());
}

#[test]
fn a_stored_origin_survives_save_and_load_and_a_file_without_it_is_top_level() {
    // FR-006, FR-015. The origin id is stored; its status is runtime and loads as known.
    use micold_core::sessions::origin::{OriginStatus, SessionOrigin};
    use micold_core::sessions::session::{AiCli, Session, SessionLocation};
    let dir = tempdir().unwrap();
    let store = JsonFileStore::at(dir.path().join("projects.json"));
    let repo = PathBuf::from("/repo");
    let origin = Session::start_new(SessionLocation::Default, AiCli::ClaudeCode);
    let mut child = Session::start_new(SessionLocation::Default, AiCli::ClaudeCode);
    child.origin = Some(SessionOrigin {
        id: origin.id,
        status: OriginStatus::Removed,
    });
    let mut rejected = Session::start_new(SessionLocation::Default, AiCli::ClaudeCode);
    rejected.origin_rejected = true;

    let mut ws = Workspace::empty();
    ws.projects.push(project("/repo", "repo", true));
    ws.sessions.insert(
        repo.clone(),
        vec![origin.clone(), child.clone(), rejected.clone()],
    );
    store.save(&ws).unwrap();

    let out = store.load();
    let sessions = &out.workspace.sessions[&repo];
    let find = |id| {
        sessions
            .iter()
            .find(|s| s.id == id)
            .expect("session present")
    };
    assert_eq!(
        find(child.id).origin,
        Some(SessionOrigin {
            id: origin.id,
            status: OriginStatus::Known
        })
    );
    assert_eq!(find(origin.id).origin, None);
    assert!(find(rejected.id).origin_rejected);
    assert!(!find(child.id).origin_rejected);
}

#[test]
fn a_catalog_written_before_origins_loads_every_session_top_level() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("projects.json");
    std::fs::write(
        &path,
        r#"{"schema_version":1,"last_active":"/repo","projects":[
            {"path":"/repo","display_name":"repo","is_git_repo":true,"sessions":[
                {"id":"11111111-1111-1111-1111-111111111111","worktree_dir":"feat-one","title":"One","mode":"AiCli","archived":false},
                {"id":"22222222-2222-2222-2222-222222222222","worktree_dir":"feat-one","title":"Two","mode":"AiCli","archived":false}
            ]}
        ]}"#,
    )
    .unwrap();
    let out = JsonFileStore::at(path).load();
    assert_eq!(out.status, LoadStatus::Loaded);
    let sessions: Vec<_> = out.workspace.sessions.values().flatten().collect();
    assert_eq!(sessions.len(), 2);
    assert!(sessions
        .iter()
        .all(|s| s.origin.is_none() && !s.origin_rejected));
}

// Feature 552, FR-005: agent runs ride on the stored session, additively.

mod agents {
    use micold_core::sessions::agent_run::{AgentRun, AgentRunState};
    use micold_core::sessions::session::{
        AiCli, Session, SessionLabel, SessionLocation, TerminalMode,
    };
    use micold_core::workspaces::store::{JsonFileStore, LoadStatus, ProjectStore};
    use std::path::PathBuf;
    use tempfile::tempdir;

    fn run(id: &str, state: AgentRunState) -> AgentRun {
        AgentRun {
            agent_id: id.into(),
            agent_type: Some("Explore".into()),
            transcript: Some("/t/a.jsonl".into()),
            state,
            provider: AiCli::ClaudeCode,
        }
    }

    fn saved_text(dir: &std::path::Path) -> String {
        let mut all = String::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for entry in std::fs::read_dir(d).unwrap().flatten() {
                let p = entry.path();
                if p.is_dir() {
                    stack.push(p);
                } else if let Ok(text) = std::fs::read_to_string(&p) {
                    all.push_str(&text);
                }
            }
        }
        all
    }

    fn workspace(agents: Vec<AgentRun>) -> super::Workspace {
        let mut ws = super::Workspace::empty();
        ws.projects.push(super::project("/a/one", "one", true));
        let mut s = Session::restored(
            micold_core::sessions::session::SessionId::new(),
            SessionLocation::Default,
            SessionLabel::Pending,
            TerminalMode::AiCli,
            AiCli::ClaudeCode,
        );
        s.agents = agents;
        ws.sessions.insert(PathBuf::from("/a/one"), vec![s]);
        ws
    }

    #[test]
    fn agents_round_trip_and_are_skipped_when_empty() {
        let dir = tempdir().unwrap();
        let store = JsonFileStore::at(dir.path().join("projects.json"));
        store.save(&workspace(Vec::new())).unwrap();
        assert!(!saved_text(dir.path()).contains("agents"));

        let runs = vec![run("a1", AgentRunState::Stopped)];
        store.save(&workspace(runs.clone())).unwrap();
        let text = saved_text(dir.path());
        assert!(text.contains("\"agents\"") && text.contains("a1"), "{text}");
        assert!(text.contains("\"schema_version\": 1") || text.contains("\"schema_version\":1"));
        let out = store.load();
        assert_eq!(out.status, LoadStatus::Loaded);
        let loaded = &out.workspace.sessions[&PathBuf::from("/a/one")][0];
        assert_eq!(loaded.agents, runs);
    }

    #[test]
    fn a_run_stored_as_running_loads_stopped() {
        let dir = tempdir().unwrap();
        let store = JsonFileStore::at(dir.path().join("projects.json"));
        store
            .save(&workspace(vec![run("a1", AgentRunState::Running)]))
            .unwrap();
        let out = store.load();
        let loaded = &out.workspace.sessions[&PathBuf::from("/a/one")][0];
        assert_eq!(loaded.agents[0].state, AgentRunState::Stopped);
    }

    #[test]
    fn an_older_file_without_agents_loads_with_none() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("projects.json");
        std::fs::write(
            &file,
            r#"{"schema_version":1,"last_active":null,"projects":[{"path":"/p","display_name":"p","is_git_repo":true,"sessions":[{"id":"00000000-0000-0000-0000-000000000001","worktree_dir":null,"title":null}]}]}"#,
        )
        .unwrap();
        let out = JsonFileStore::at(file).load();
        assert_eq!(out.status, LoadStatus::Loaded);
        assert!(out.workspace.sessions[&PathBuf::from("/p")][0]
            .agents
            .is_empty());
    }
}
