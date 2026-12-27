//! Sessions started outside this application are discovered (feature 026, T042a — FR-014, FR-015).
//!
//! # This is the gate, and `micold-core/tests/session_reconciliation.rs` is not
//!
//! That file says so in its own module doc: it is a **mirror** of a client function that no longer
//! exists, kept as a cheap place to pin the rules. Counting it as coverage for FR-014 would mean
//! the requirement was satisfied by a test of a function nothing calls.
//!
//! The real entry point is here — `DaemonState::discover_external_sessions`, run from the
//! `Attach` arm in the same `spawn_blocking` hop that refreshes the project's worktrees (research
//! R15). The daemon is `projects.json`'s single writer, it already has the location list in hand,
//! and a catalog snapshot is about to be sent.
//!
//! # What is asserted, and why each one is here
//!
//! - **It runs on a reopen, not only a first open.** A first-open-only rule would never surface the
//!   second session a user starts outside the application, which is the ordinary case rather than
//!   an edge one (Clarifications 2026-08-18).
//! - **Each id is judged by the provider whose store it came from**, so a Claude Code conversation
//!   is never adopted as a Copilot one or the reverse.
//! - **A closed session stays closed**, on the durable marker alone.
//! - **~250 recorded conversations all survive** — nothing is capped or aged out.
//! - **The ordering R15 depends on**: the catalog's known ids are subtracted *before* any
//!   `is_archived` stat, so a location holding hundreds of already-known conversations does no
//!   per-conversation filesystem work.
//! - **It is idempotent**, because a discovered session's `SessionId` is the CLI's own uuid.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use micold_core::platform::settings::JsonFileSettingsStore;
use micold_core::sessions::session::{
    AiCli, Session, SessionId, SessionLabel, SessionLocation, TerminalMode,
};
use micold_core::workspaces::project::{Availability, Project};
use micold_core::workspaces::store::{JsonFileStore, ProjectStore};
use micold_core::workspaces::workspace::Workspace;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;
use uuid::Uuid;

/// Each scenario below gets its **own** project, and therefore its own working directory.
///
/// Not a tidiness choice. The provider stores are shared across the whole function (the
/// environment is process-global, see [`ProviderStores`]), and every conversation is filed under
/// the cwd it was had in — so two scenarios sharing a cwd share their conversations, and the second
/// one starts by finding everything the first one wrote. That is what a "closed session stays
/// closed" assertion looks like when it fails for the wrong reason.
fn project_for(scenario: &str) -> PathBuf {
    PathBuf::from(format!("/repo/{scenario}"))
}

/// Scratch provider stores, with `CLAUDE_CONFIG_DIR`, `COPILOT_HOME` and `PI_CODING_AGENT_DIR`
/// pointed at them.
///
/// Both are process-global and Rust runs tests on threads, so **every scenario in this file lives
/// inside one `#[test]` function** — the arrangement `session_archive_durable_marker.rs` already
/// uses, and for the same reason.
///
/// This was written as two functions first and both failed, in the way this kind of race does: one
/// saw the other's `claude` conversation and counted two sessions where one existed, and the other
/// had its `COPILOT_HOME` swapped mid-scenario and found nothing at all. Neither failure named the
/// environment; they read as discovery bugs.
struct ProviderStores {
    _base: tempfile::TempDir,
    claude: PathBuf,
    copilot: PathBuf,
    pi: PathBuf,
}

impl ProviderStores {
    fn new() -> Self {
        let base = tempfile::tempdir().unwrap();
        let claude = base.path().join("claude");
        let copilot = base.path().join("copilot");
        let pi = base.path().join("pi");
        std::env::set_var("CLAUDE_CONFIG_DIR", &claude);
        std::env::set_var("COPILOT_HOME", &copilot);
        std::env::set_var("PI_CODING_AGENT_DIR", &pi);
        Self {
            _base: base,
            claude,
            copilot,
            pi,
        }
    }

    /// Record a `claude` conversation for `cwd`, as `claude` itself would.
    fn claude_conversation(&self, cwd: &Path, id: Uuid) {
        let encoded: String = cwd
            .to_string_lossy()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let dir = self.claude.join("projects").join(encoded);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("{id}.jsonl")),
            r#"{"type":"ai-title","aiTitle":"Started elsewhere"}"#,
        )
        .unwrap();
    }

    /// Record the transcript `claude` writes after a `/clear` (BUG-904): a `mode` line and a
    /// snapshot line first, then the `/clear` command as the first user record. Not line 1.
    fn claude_clear_successor(&self, cwd: &Path, id: Uuid) {
        let encoded: String = cwd
            .to_string_lossy()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let dir = self.claude.join("projects").join(encoded);
        std::fs::create_dir_all(&dir).unwrap();
        let lines = [
            format!(r#"{{"type":"mode","mode":"normal","sessionId":"{id}"}}"#),
            r#"{"type":"file-history-snapshot","messageId":"m1","snapshot":{},"isSnapshotUpdate":false}"#
                .to_string(),
            format!(
                r#"{{"type":"user","sessionId":"{id}","message":{{"role":"user","content":"<command-name>/clear</command-name>\n<command-message>clear</command-message>\n<command-args></command-args>"}}}}"#
            ),
        ];
        std::fs::write(dir.join(format!("{id}.jsonl")), lines.join("\n") + "\n").unwrap();
    }

    /// Record Copilot conversations for `cwd`: the per-cwd index plus each session's event log.
    fn copilot_conversations(&self, cwd: &Path, ids: &[Uuid]) {
        let hashed =
            micold_core::platform::protocol::hashing::sha256_hex(cwd.to_string_lossy().as_bytes());
        let index_dir = self.copilot.join("sidebar-sessions-state");
        std::fs::create_dir_all(&index_dir).unwrap();
        let listed = ids
            .iter()
            .map(|id| format!("    \"{id}\""))
            .collect::<Vec<_>>()
            .join(",\n");
        std::fs::write(
            index_dir.join(format!("{hashed}.json")),
            format!(
                "{{\n  \"schemaVersion\": 1,\n  \"cwd\": {:?},\n  \"sessionIds\": [\n{listed}\n  ]\n}}\n",
                cwd.to_string_lossy()
            ),
        )
        .unwrap();
        for id in ids {
            let dir = self.copilot.join("session-state").join(id.to_string());
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("events.jsonl"), "{}\n").unwrap();
        }
    }

    /// Record a Pi conversation for `cwd`, as `pi` itself files it: one
    /// `<timestamp>_<id>.jsonl` in the cwd's `--encoded--` directory (contracts/pi-cli.md).
    fn pi_conversation(&self, cwd: &Path, id: Uuid) {
        let path = cwd.to_string_lossy();
        let encoded: String = path
            .trim_start_matches(['/', '\\'])
            .chars()
            .map(|c| {
                if matches!(c, '/' | '\\' | ':') {
                    '-'
                } else {
                    c
                }
            })
            .collect();
        let dir = self.pi.join("sessions").join(format!("--{encoded}--"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("2026-09-13T10-00-00-000Z_{id}.jsonl")),
            format!("{{\"type\":\"session\",\"id\":\"{id}\"}}\n"),
        )
        .unwrap();
    }
}

impl Drop for ProviderStores {
    fn drop(&mut self) {
        std::env::remove_var("CLAUDE_CONFIG_DIR");
        std::env::remove_var("COPILOT_HOME");
        std::env::remove_var("PI_CODING_AGENT_DIR");
    }
}

fn state_with(data_dir: &Path, project: &Path, sessions: Vec<Session>) -> DaemonState {
    let project_path = project.to_path_buf();
    let mut by_project = BTreeMap::new();
    by_project.insert(project_path.clone(), sessions);
    let workspace = Workspace {
        projects: vec![Project::new(
            project_path.clone(),
            true,
            Availability::Available,
        )],
        active: Some(project_path),
        sessions: by_project,
        worktree_names: BTreeMap::new(),
        ..Default::default()
    };
    let projects_path = data_dir.join("projects.json");
    JsonFileStore::at(projects_path.clone())
        .save(&workspace)
        .unwrap();
    DaemonState::new(Catalog::load(
        Box::new(JsonFileStore::at(projects_path)),
        Box::new(JsonFileSettingsStore::at(data_dir.join("settings.json"))),
    ))
}

/// The sessions the catalog holds for the project, as `(id, provider)`.
fn recorded(state: &DaemonState, project: &Path) -> Vec<(SessionId, AiCli)> {
    let mut out: Vec<(SessionId, AiCli)> = state
        .sessions_for(project)
        .into_iter()
        .map(|s| (s.id, s.provider))
        .collect();
    out.sort();
    out
}

#[test]
fn discovery_finds_what_the_clis_recorded_and_nothing_else() {
    let stores = ProviderStores::new();

    // --- A previously-unknown conversation is listed as the session of the CLI whose store it came from ---
    // One session per location (feature 776, FR-012): each CLI gets its own project here, because
    // a location catalogues at most one discovered session.
    for (scenario, cli) in [
        ("claude-only", AiCli::ClaudeCode),
        ("copilot-only", AiCli::Copilot),
    ] {
        // The project root — the `Default` location. Worktrees would come from the git cache, which
        // is empty for a state built without a real repository, so every scenario uses the root of
        // its own project.
        let project = project_for(scenario);
        let cwd = SessionLocation::Default.cwd(&project);
        let id = Uuid::from_u128(0xC1);
        match cli {
            AiCli::ClaudeCode => stores.claude_conversation(&cwd, id),
            _ => stores.copilot_conversations(&cwd, &[id]),
        }

        let data_dir = tempfile::tempdir().unwrap();
        let state = state_with(data_dir.path(), &project, Vec::new());

        assert_eq!(state.discover_external_sessions(&project), 1);
        assert_eq!(
            recorded(&state, &project),
            vec![(SessionId::from_uuid(id), cli)],
            "the id came back as a session of the CLI whose store it was found in"
        );

        // --- It runs on a reopen, and a reopen adds nothing ---
        assert_eq!(
            state.discover_external_sessions(&project),
            0,
            "a second pass finds the id already known: a discovered session's id IS the CLI's \
             own conversation uuid, so a reopen is a no-op rather than a duplicate"
        );

        // --- ...a conversation started between opens is not added beside it (FR-012) ---
        // The location is occupied, so the later conversation stays resumable, not catalogued.
        let later = Uuid::from_u128(0xC2);
        stores.copilot_conversations(&cwd, &[later]);
        assert_eq!(
            state.discover_external_sessions(&project),
            0,
            "an occupied location catalogues no second session"
        );
        assert_eq!(recorded(&state, &project).len(), 1);
    }

    // --- Two CLIs' conversations in one location catalogue only one session ---
    {
        let project = project_for("both-clis");
        let cwd = SessionLocation::Default.cwd(&project);
        stores.claude_conversation(&cwd, Uuid::from_u128(0xD1));
        stores.copilot_conversations(&cwd, &[Uuid::from_u128(0xD0)]);

        let data_dir = tempfile::tempdir().unwrap();
        let state = state_with(data_dir.path(), &project, Vec::new());

        assert_eq!(state.discover_external_sessions(&project), 1);
        assert_eq!(recorded(&state, &project).len(), 1);
        assert_eq!(state.discover_external_sessions(&project), 0);
    }

    // --- A Pi conversation had outside the application is listed as a Pi session (feature 029) ---
    {
        // T051 (FR-015, SC-006b). The same entry point, the third store: nothing in discovery
        // names Pi, so this is the test that the loop over providers reaches it at all. A Pi id is
        // a UUIDv7 when Pi chose it, which is the case for every conversation found this way.
        let project = project_for("pi");
        let cwd = SessionLocation::Default.cwd(&project);
        let first = Uuid::parse_str("01920000-0000-7000-8000-000000000001").unwrap();
        stores.pi_conversation(&cwd, first);

        let data_dir = tempfile::tempdir().unwrap();
        let state = state_with(data_dir.path(), &project, Vec::new());

        assert_eq!(state.discover_external_sessions(&project), 1);
        assert_eq!(
            recorded(&state, &project),
            vec![(SessionId::from_uuid(first), AiCli::Pi)],
            "the id came back as a session of the CLI whose store it was found in"
        );

        // A reopen adds nothing, and a conversation started between opens is not added beside it.
        assert_eq!(state.discover_external_sessions(&project), 0);
        let later = Uuid::parse_str("01920000-0000-7000-8000-000000000002").unwrap();
        stores.pi_conversation(&cwd, later);
        assert_eq!(state.discover_external_sessions(&project), 0);

        // The cost is one listing per location. Conversations whose ids are already known are
        // subtracted before anything else, so planting a marker for a known one changes nothing —
        // the same ordering the Copilot scenario below pins, reached through Pi's store.
        micold_core::sessions::provider::AiCliProvider::mark_archived(
            AiCli::Pi.provider(),
            &stores.pi,
            &cwd,
            first,
        )
        .unwrap();
        assert_eq!(state.discover_external_sessions(&project), 0);
        assert_eq!(recorded(&state, &project).len(), 1);
    }

    // --- A closed session stays closed, on the durable marker alone ---
    {
        let project = project_for("closed-stays-closed");
        let cwd = SessionLocation::Default.cwd(&project);
        let closed = Uuid::from_u128(0xDEAD);
        stores.copilot_conversations(&cwd, &[closed]);
        micold_core::sessions::provider::AiCliProvider::mark_archived(
            AiCli::Copilot.provider(),
            &stores.copilot,
            &cwd,
            closed,
        )
        .unwrap();

        // An entirely empty catalog: nothing in this application remembers the session was closed.
        // The provider-side sentinel alone has to suppress it (FR-015).
        let data_dir = tempfile::tempdir().unwrap();
        let state = state_with(data_dir.path(), &project, Vec::new());

        assert_eq!(state.discover_external_sessions(&project), 0);
        assert!(recorded(&state, &project).is_empty());
    }

    // --- A known session's provider is never re-derived from disk ---
    {
        let project = project_for("colliding-id");
        let cwd = SessionLocation::Default.cwd(&project);
        let shared = Uuid::from_u128(0xC011DE);
        stores.claude_conversation(&cwd, shared);
        stores.copilot_conversations(&cwd, &[shared]);

        let data_dir = tempfile::tempdir().unwrap();
        let known = Session::restored(
            SessionId::from_uuid(shared),
            SessionLocation::Default,
            SessionLabel::Named("Ours".to_string()),
            TerminalMode::AiCli,
            AiCli::Copilot,
        );
        let state = state_with(data_dir.path(), &project, vec![known]);

        assert_eq!(state.discover_external_sessions(&project), 0);
        assert_eq!(
            recorded(&state, &project),
            vec![(SessionId::from_uuid(shared), AiCli::Copilot)],
            "the same id exists in both stores; the persisted provider wins, so a live session's \
             CLI cannot be switched by what a scan happened to see last"
        );
    }

    // --- One provider unable to locate its store does not suppress the other ---
    {
        let project = project_for("unresolvable-store");
        let cwd = SessionLocation::Default.cwd(&project);
        // Each provider's `config_dir()` is resolved independently. `CLAUDE_CONFIG_DIR` points at
        // a directory that does not exist — so `claude` contributes nothing, exactly as it would on
        // a machine where it has never run — while Copilot's store is real and must still be read.
        //
        // The `config_dir() == None` arm proper needs the home directory itself to be unresolvable
        // and cannot be provoked portably; it is asserted through the injected-callback form in
        // `set_wide_provider_decisions.rs`.
        let restore = std::env::var_os("CLAUDE_CONFIG_DIR");
        std::env::set_var("CLAUDE_CONFIG_DIR", stores._base.path().join("nowhere"));

        let copilot_id = Uuid::from_u128(0xB0B);
        stores.copilot_conversations(&cwd, &[copilot_id]);

        let data_dir = tempfile::tempdir().unwrap();
        let state = state_with(data_dir.path(), &project, Vec::new());

        assert_eq!(state.discover_external_sessions(&project), 1);
        assert_eq!(
            recorded(&state, &project),
            vec![(SessionId::from_uuid(copilot_id), AiCli::Copilot)]
        );
        if let Some(value) = restore {
            std::env::set_var("CLAUDE_CONFIG_DIR", value);
        }
    }

    // --- A long history catalogues one session, and costs nothing per conversation ---
    {
        let project = project_for("long-history");
        let cwd = SessionLocation::Default.cwd(&project);
        let ids: Vec<Uuid> = (1000..1250).map(Uuid::from_u128).collect();
        stores.copilot_conversations(&cwd, &ids);

        let data_dir = tempfile::tempdir().unwrap();
        let state = state_with(data_dir.path(), &project, Vec::new());
        assert_eq!(
            state.discover_external_sessions(&project),
            1,
            "one session per location is catalogued (FR-012); the other 249 stay resumable"
        );

        // With the location occupied, a second pass catalogues nothing, and a marker planted for
        // the known session does not drop it: known ids are subtracted before any per-id probe.
        let known = recorded(&state, &project)[0].0;
        let known_uuid = ids
            .iter()
            .copied()
            .find(|u| SessionId::from_uuid(*u) == known)
            .unwrap();
        micold_core::sessions::provider::AiCliProvider::mark_archived(
            AiCli::Copilot.provider(),
            &stores.copilot,
            &cwd,
            known_uuid,
        )
        .unwrap();
        assert_eq!(state.discover_external_sessions(&project), 0);
        assert_eq!(recorded(&state, &project).len(), 1);
    }

    // --- A `/clear` successor is not a second session (BUG-904, FR-017) ---
    {
        let project = project_for("clear-successor");
        let cwd = SessionLocation::Default.cwd(&project);
        let original = Uuid::from_u128(0xA0);
        let successor = Uuid::from_u128(0xA1);
        stores.claude_conversation(&cwd, original);
        stores.claude_clear_successor(&cwd, successor);

        let data_dir = tempfile::tempdir().unwrap();
        let known = Session::restored(
            SessionId::from_uuid(original),
            SessionLocation::Default,
            SessionLabel::Named("Live".to_string()),
            TerminalMode::AiCli,
            AiCli::ClaudeCode,
        );
        let state = state_with(data_dir.path(), &project, vec![known]);

        assert_eq!(state.discover_external_sessions(&project), 0);
        assert_eq!(
            recorded(&state, &project),
            vec![(SessionId::from_uuid(original), AiCli::ClaudeCode)]
        );
        assert!(
            micold_core::sessions::provider::AiCliProvider::is_archived(
                AiCli::ClaudeCode.provider(),
                &stores.claude,
                &cwd,
                successor
            ),
            "the successor is marked archived so later passes skip it"
        );
        assert_eq!(state.discover_external_sessions(&project), 0);

        // An unknown id that is not a continuation is not treated as one: it is not marked
        // archived. It is still not adopted here, because the location already holds a session
        // and discovery catalogues at most one per location (FR-012, feature 776 M6).
        let unrelated = Uuid::from_u128(0xA2);
        stores.claude_conversation(&cwd, unrelated);
        assert_eq!(state.discover_external_sessions(&project), 0);
        assert!(
            !micold_core::sessions::provider::AiCliProvider::is_archived(
                AiCli::ClaudeCode.provider(),
                &stores.claude,
                &cwd,
                unrelated
            ),
            "only a /clear continuation is archived as handled"
        );
        assert_eq!(recorded(&state, &project).len(), 1);
    }

    // --- A `/clear` transcript where no session exists is adopted as before ---
    {
        let project = project_for("clear-no-session");
        let cwd = SessionLocation::Default.cwd(&project);
        let lone = Uuid::from_u128(0xB1);
        stores.claude_clear_successor(&cwd, lone);

        let data_dir = tempfile::tempdir().unwrap();
        let state = state_with(data_dir.path(), &project, Vec::new());
        assert_eq!(state.discover_external_sessions(&project), 1);
        assert_eq!(
            recorded(&state, &project),
            vec![(SessionId::from_uuid(lone), AiCli::ClaudeCode)]
        );
    }
}
