//! Phase 4 (US2) — `ClientMsg::SessionStart` brings a durable session to life: the daemon spawns its
//! process from the catalog (cwd from the session's location, mode = which process) and adopts it
//! into the live registry, so a client can then view and drive it (FR-006, data-model §Session).
//!
//! Uses a Regular (shell) session so the test spawns the platform shell — no `claude` binary needed.
//! The AI-CLI spawn path is compile-covered by the same `start_session` code.

use micold_core::workspaces::depth::{Depth, Standing};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use micold_core::platform::protocol::messages::WireLifecycle;
use micold_core::platform::settings::{JsonFileSettingsStore, Settings, SettingsStore};
use micold_core::sessions::cli_reason::{self, AttemptDir, Place, SpawnEnv};
use micold_core::sessions::session::{
    AiCli, Session, SessionId, SessionLabel, SessionLocation, TerminalMode, MAX_RESTART_ATTEMPTS,
};
use micold_core::sessions::terminal::LaunchMode;
use micold_core::workspaces::project::{Availability, Project};
use micold_core::workspaces::store::{JsonFileStore, ProjectStore};
use micold_core::workspaces::workspace::Workspace;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::sessions::supervisor::PtySession;
use uuid::Uuid;

/// The visible screen as one string, for content assertions (mirrors `drive_loop.rs`'s helper).
fn visible_text(session: &PtySession) -> String {
    let term = session.term().lock();
    let grid = term.grid();
    let (cols, rows) = (grid.columns(), grid.screen_lines());
    let mut out = String::new();
    for line in 0..rows {
        for col in 0..cols {
            out.push(grid[Line(line as i32)][Column(col)].c);
        }
        out.push('\n');
    }
    out
}

fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    cond()
}

/// A catalog holding one Regular-mode session at the project root, whose path is a real directory so
/// the spawned shell can `cwd` into it.
fn catalog_with_shell_session(
    project_dir: &std::path::Path,
    store_dir: &std::path::Path,
) -> Catalog {
    let id = SessionId::from_uuid(Uuid::from_u128(0x5E55));
    let session = Session::restored(
        id,
        SessionLocation::Default,
        SessionLabel::Named("Shell".into()),
        TerminalMode::Regular,
        AiCli::ClaudeCode,
    );
    let mut sessions = BTreeMap::new();
    sessions.insert(project_dir.to_path_buf(), vec![session]);

    let workspace = Workspace {
        projects: vec![Project::new(
            project_dir.to_path_buf(),
            false,
            Availability::Available,
        )],
        active: Some(project_dir.to_path_buf()),
        sessions,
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

#[test]
fn session_start_spawns_and_registers_a_durable_session() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let id = SessionId::from_uuid(Uuid::from_u128(0x5E55));
    let state = DaemonState::new(catalog_with_shell_session(project.path(), store.path()));

    assert!(
        state.primary_pty(id).is_none(),
        "the session is not live until started"
    );

    state
        .start_session(id, micold_core::sessions::terminal::LaunchMode::Resume)
        .expect("start must spawn the shell session");

    let live = state
        .primary_pty(id)
        .expect("the session is now in the registry");
    assert!(
        wait_until(Duration::from_secs(5), || live.is_alive()),
        "the spawned shell process must be running"
    );

    // Idempotent: a second Start is a no-op, not a double-spawn.
    state
        .start_session(id, micold_core::sessions::terminal::LaunchMode::Resume)
        .expect("a redundant start is a no-op");
    assert!(state.primary_pty(id).is_some());

    // Test-owned process: stop it so nothing leaks.
    live.kill().expect("kill");
}

/// T110/FR-028a (BUG-006): the catalog snapshot must publish each live session's expected input
/// serial, so a client process that did not start the session can resume its counter there.
///
/// This is the wire half of the fix; `micold-core`'s `input_ordering` tests prove what a client does
/// with the number once it has it. Before the fix the field did not exist, a restarted UI stamped
/// `0` into a receiver already at `N`, and every keystroke was discarded as stale.
#[test]
fn the_snapshot_publishes_a_live_sessions_expected_input_serial() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    // The id `catalog_with_shell_session` records.
    let id = SessionId::from_uuid(Uuid::from_u128(0x5E55));
    let state = DaemonState::new(catalog_with_shell_session(project.path(), store.path()));

    let summary_for = |state: &DaemonState| {
        state
            .welcome_payload()
            .0
            .projects
            .into_iter()
            .flat_map(|p| p.sessions)
            .find(|s| s.id == id)
            .expect("the session is in the snapshot")
    };

    // Not yet hosted: no receiver exists, so the catalog's default stands — and it is the right
    // answer, since the daemon has accepted no input and a client starting at 0 is in step.
    assert_eq!(
        summary_for(&state).input_serial,
        0,
        "a session with no live entry reports 0"
    );

    state
        .start_session(id, micold_core::sessions::terminal::LaunchMode::Resume)
        .expect("start must spawn the shell session");
    let live = state.primary_pty(id).expect("registered");

    // Drive some input, exactly as a client would.
    for serial in 0..7 {
        state.session_input(id, serial, b"");
    }

    assert_eq!(
        summary_for(&state).input_serial,
        7,
        "the snapshot reports the receiver's high-water mark, not the durable record's"
    );

    // A stale serial is dropped and must not move the published mark — otherwise a client would
    // resume behind the daemon and lose input all over again.
    state.session_input(id, 2, b"");
    assert_eq!(summary_for(&state).input_serial, 7);

    live.kill().expect("kill");
}

/// BUG-003: a session the daemon spawns must see variables sourced from the configured
/// environment-include script (feature 011) — the same as a `micold-client`-spawned session would.
/// Before the fix, all three of the daemon's spawn sites (`start_session`, `respawn_primary`,
/// `open_shell`) hardcoded `env = vec![("TERM", ...)]` and never called
/// `micold_core::workspaces::env_include::resolve`, so no such variable could ever reach the spawned process
/// regardless of what the configured script exported.
#[test]
fn a_daemon_spawned_session_sees_env_include_resolved_variables() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();

    // A plain, unconditional export — no interactive guard (BUG-001), no directory-dependent hook
    // (BUG-002): the simplest case env-include is supposed to handle unconditionally. Windows
    // dot-sources the script in PowerShell, so there it is a PowerShell assignment.
    #[cfg(unix)]
    let (script_name, script) = (
        "env-include-script.sh",
        "export BUG003_MARKER=daemon_env_include_works\n",
    );
    let script_path = project.path().join(script_name);
    std::fs::File::create(&script_path)
        .unwrap()
        .write_all(script.as_bytes())
        .unwrap();

    JsonFileSettingsStore::at(store.path().join("settings.json"))
        .save(&Settings {
            env_include_enabled: true,
            env_include_script_path: script_path.to_string_lossy().into_owned(),
            ..Settings::default()
        })
        .unwrap();

    let id = SessionId::from_uuid(Uuid::from_u128(0x5E55));
    let state = DaemonState::new(catalog_with_shell_session(project.path(), store.path()));

    state
        .start_session(id, micold_core::sessions::terminal::LaunchMode::Resume)
        .expect("start must spawn the shell session");
    let live = state.primary_pty(id).expect("session is now live");
    assert!(
        wait_until(Duration::from_secs(5), || live.is_alive()),
        "the spawned shell process must be running"
    );

    // Drive the live shell to echo the variable back, proving it is actually in the spawned
    // process's own environment (not just resolvable in the abstract).
    // `cmd` expands `%NAME%` and takes Enter as a carriage return.
    #[cfg(unix)]
    let echo_marker: &[u8] = b"echo SEEN:$BUG003_MARKER\n";
    state.session_input(id, 0, echo_marker);
    assert!(
        wait_until(Duration::from_secs(5), || visible_text(&live)
            .contains("SEEN:daemon_env_include_works")),
        "the daemon-spawned session must see the env-include-resolved variable:\n{}",
        visible_text(&live)
    );

    live.kill().expect("kill");
}

#[test]
fn starting_an_unknown_session_is_an_error_not_a_panic() {
    let store = tempfile::tempdir().unwrap();
    let state = DaemonState::new(Catalog::load(
        Box::new(JsonFileStore::at(store.path().join("projects.json"))),
        Box::new(JsonFileSettingsStore::at(
            store.path().join("settings.json"),
        )),
    ));
    let err = state
        .start_session(
            SessionId::new(),
            micold_core::sessions::terminal::LaunchMode::Resume,
        )
        .expect_err("an unknown session cannot be started");
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
}

#[test]
fn create_session_adds_a_daemon_owned_session_to_the_catalog() {
    use micold_core::workspaces::project::{Availability, Project};
    use micold_core::workspaces::store::ProjectStore;
    use micold_core::workspaces::workspace::Workspace;

    let project = std::path::PathBuf::from("/repo/alpha");
    let store = tempfile::tempdir().unwrap();
    // Seed a catalog with a project but no sessions.
    let workspace = Workspace {
        projects: vec![Project::new(project.clone(), true, Availability::Available)],
        active: Some(project.clone()),
        sessions: BTreeMap::new(),
        worktree_names: BTreeMap::new(),
        ..Default::default()
    };
    let projects_path = store.path().join("projects.json");
    JsonFileStore::at(projects_path.clone())
        .save(&workspace)
        .unwrap();
    let state = DaemonState::new(Catalog::load(
        Box::new(JsonFileStore::at(projects_path)),
        Box::new(JsonFileSettingsStore::at(
            store.path().join("settings.json"),
        )),
    ));

    // The daemon assigns the id and records the session at the project root (empty worktree_dir).
    let id = state
        .create_session(
            &project,
            "",
            AiCli::ClaudeCode,
            Some(false),
            micold_core::sessions::occupancy::Additional::No,
            Standing::worker(Depth(0)),
        )
        .expect("create must succeed");

    let snapshot = state.welcome_payload().0;
    let proj = snapshot
        .projects
        .iter()
        .find(|p| p.path == project)
        .expect("project in snapshot");
    assert_eq!(proj.sessions.len(), 1, "the created session appears");
    assert_eq!(proj.sessions[0].id, id);
    assert_eq!(
        proj.sessions[0].worktree_dir, None,
        "an empty worktree_dir is the Default (root) location"
    );
}

/// BUG-003 (`006-real-terminal-emulator` FR-014/FR-014a): a size reported for a session that is not
/// live yet must be *remembered* and used to seed the spawn — not dropped.
///
/// Before the fix, `SessionResize` only walked `session_ptys`, which is empty until the process
/// exists, and every spawn site passed `initial_size: None`. So a session started right after the
/// client reported its pane size came up at the 100×30 seed and stayed there — the whole visible
/// symptom: a terminal occupying a fixed patch of an otherwise empty pane until the next window
/// resize happened to produce a fresh `SessionResize`.
#[test]
fn a_session_spawns_at_the_size_last_requested_for_it() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let id = SessionId::from_uuid(Uuid::from_u128(0x5E55));
    let state = DaemonState::new(catalog_with_shell_session(project.path(), store.path()));

    // The client reports the pane size while the session has no process at all.
    state.resize_session(id, 220, 60);

    state
        .start_session(id, micold_core::sessions::terminal::LaunchMode::Resume)
        .expect("start must spawn the shell session");
    let live = state.primary_pty(id).expect("registered");

    let (cols, rows) = {
        let term = live.term().lock();
        (term.grid().columns(), term.grid().screen_lines())
    };
    assert_eq!(
        (cols, rows),
        (220, 60),
        "the spawn must adopt the last requested size, not the 100×30 seed"
    );

    // A second terminal instance is displayed in the same pane, so it starts at the same size —
    // `open_shell` is the third spawn site and had the same hardcoded `None`.
    let instance = micold_core::sessions::session::ShellInstanceId(0);
    state
        .open_shell(id, instance)
        .expect("open a shell instance");
    for pty in state.session_ptys(id) {
        let term = pty.term().lock();
        assert_eq!(
            (term.grid().columns(), term.grid().screen_lines()),
            (220, 60),
            "every one of the session's processes starts at the recorded size"
        );
    }

    for pty in state.session_ptys(id) {
        pty.kill().expect("kill");
    }
    drop(live);
}

// ---------------------------------------------------------------------------------------
// BUG-011 — a session whose process the daemon has started must be reported as running.
//
// These sit at the seam nothing covered. Every existing lifecycle test drives the FSM directly
// (`session_lifecycle.rs`, `session_crash_restart.rs`, `supervision_restart.rs` all call `start()`
// and `mark_running()` themselves), which is why the state machine is provably correct and was
// provably unreached: `Session::start` had no production callers at all, and `mark_running` had one
// — `mark_running_if_restarting`, gated to `Restarting`. So they assert on **the snapshot a client
// would receive**, not on the record.
// ---------------------------------------------------------------------------------------

/// The reported lifecycle for `id`, as a connected client would read it.
fn reported_lifecycle(state: &DaemonState, id: SessionId) -> WireLifecycle {
    state
        .welcome_payload()
        .0
        .projects
        .into_iter()
        .flat_map(|p| p.sessions)
        .find(|s| s.id == id)
        .expect("the session is in the snapshot")
        .lifecycle
}

#[test]
fn the_snapshot_reports_a_started_session_as_running() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let id = SessionId::from_uuid(Uuid::from_u128(0x5E55));
    let state = DaemonState::new(catalog_with_shell_session(project.path(), store.path()));

    assert_ne!(
        reported_lifecycle(&state, id),
        WireLifecycle::Running,
        "nothing has been started yet"
    );

    state
        .start_session(id, micold_core::sessions::terminal::LaunchMode::Resume)
        .expect("start must spawn the shell session");
    let live = state.primary_pty(id).expect("registered");
    assert!(wait_until(Duration::from_secs(5), || live.is_alive()));

    assert_eq!(
        reported_lifecycle(&state, id),
        WireLifecycle::Running,
        "a session the daemon is hosting must be reported as running — before this, the durable \
         record kept whatever it held before the spawn, so the bar read `interrupted` (or \
         `starting…`) beside a live terminal and offered `restart` for a running agent"
    );

    live.kill().expect("kill");
}

#[test]
fn starting_a_session_announces_the_new_lifecycle_to_connected_clients() {
    use micold_core::platform::protocol::codec::Frame;
    use micold_core::platform::protocol::messages::DaemonMsg;

    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let id = SessionId::from_uuid(Uuid::from_u128(0x5E55));
    let state = DaemonState::new(catalog_with_shell_session(project.path(), store.path()));
    let (_client, mut rx) = state.register();

    state
        .start_session(id, micold_core::sessions::terminal::LaunchMode::Resume)
        .expect("start must spawn the shell session");
    let live = state.primary_pty(id).expect("registered");
    assert!(wait_until(Duration::from_secs(5), || live.is_alive()));

    // `SessionStart` carries no reply, and the only `broadcast_catalog` on that path used to sit
    // inside `if let Some(reply)` — so a resume changed the world and told nobody. A client that
    // never re-attaches would keep the stale value forever.
    let mut announced = None;
    while let Ok(frame) = rx.try_recv() {
        if let Frame::Control(DaemonMsg::CatalogChanged { catalog }) = frame {
            if let Some(summary) = catalog
                .projects
                .iter()
                .flat_map(|p| &p.sessions)
                .find(|s| s.id == id)
            {
                announced = Some(summary.lifecycle.clone());
            }
        }
    }
    assert_eq!(
        announced,
        Some(WireLifecycle::Running),
        "starting a session must broadcast the catalog, carrying the session as running"
    );

    live.kill().expect("kill");
}

/// The headline case, at the catalog level so it needs no `claude` on `PATH`: a session presented
/// as interrupted-resumable at service startup (FR-006a) must leave that state once the user's one
/// explicit action has actually started it. FR-006a said how a session *enters*; nothing said how
/// it leaves, which is the gap BUG-011 sits in.
#[test]
fn a_resumed_session_leaves_the_interrupted_resumable_state() {
    use micold_core::sessions::session::SessionLifecycle;

    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let id = SessionId::from_uuid(Uuid::from_u128(0xA11E));
    let session = Session::restored(
        id,
        SessionLocation::Default,
        SessionLabel::Named("Agent".into()),
        TerminalMode::AiCli,
        micold_core::sessions::session::AiCli::ClaudeCode,
    );
    let mut sessions = BTreeMap::new();
    sessions.insert(project.path().to_path_buf(), vec![session]);
    let workspace = Workspace {
        projects: vec![Project::new(
            project.path().to_path_buf(),
            false,
            Availability::Available,
        )],
        active: Some(project.path().to_path_buf()),
        sessions,
        worktree_names: BTreeMap::new(),
        ..Default::default()
    };
    let projects_path = store.path().join("projects.json");
    JsonFileStore::at(projects_path.clone())
        .save(&workspace)
        .unwrap();
    let mut catalog = Catalog::load(
        Box::new(JsonFileStore::at(projects_path)),
        Box::new(JsonFileSettingsStore::at(
            store.path().join("settings.json"),
        )),
    );

    // As the daemon does at startup for a session with a recorded conversation.
    assert_eq!(catalog.present_interrupted_resumable(|_, _, _, _| true), 1);
    let lifecycle_of = |catalog: &Catalog| {
        catalog
            .workspace()
            .sessions
            .values()
            .flatten()
            .find(|s| s.id == id)
            .expect("session")
            .lifecycle
            .clone()
    };
    assert_eq!(
        lifecycle_of(&catalog),
        SessionLifecycle::InterruptedResumable
    );

    let owner = catalog.mark_session_running(id);
    assert_eq!(
        owner,
        Some(project.path().to_path_buf()),
        "the transition names its project, so the caller knows what to broadcast"
    );
    assert_eq!(lifecycle_of(&catalog), SessionLifecycle::Running);

    // Already running: no transition, so nothing to announce. A steady `Running` must not
    // re-broadcast on every redundant start.
    assert_eq!(catalog.mark_session_running(id), None);
    assert_eq!(lifecycle_of(&catalog), SessionLifecycle::Running);

    // An unknown id is not a panic.
    assert_eq!(catalog.mark_session_running(SessionId::new()), None);
}
// Feature 026 (T024) — a created session runs the CLI the client asked for
// ---------------------------------------------------------------------------------------

/// What this can and cannot assert, stated plainly.
///
/// It cannot spawn either CLI. This file's own module doc says why it uses a Regular shell session:
/// CI runners have no `claude`, and adding `copilot` to that list would make the whole suite
/// dependent on two vendors' installers. The property "spawning uses `spec.provider`" is held
/// structurally instead — `PtySession::spawn_ai_cli` builds its `CommandBuilder` from
/// `spec.provider.provider().command()` and its arguments from `terminal::launch_args(spec)`, and
/// `micold-core/tests/terminal_backend.rs` pins what those produce for each provider.
///
/// What it *can* assert is the half that only exists here: the provider the client sent survives
/// the three hops from the wire to the durable record, and comes back out on the snapshot the
/// sidebar reads. That is where a `SessionCreate` carrying `Copilot` would have quietly become a
/// Claude session — the daemon's `create_session` used to name no provider at all.
#[test]
fn a_created_session_records_the_cli_the_client_chose() {
    let store = tempfile::tempdir().unwrap();
    let project = std::path::PathBuf::from("/repo/alpha");
    let workspace = Workspace {
        projects: vec![Project::new(project.clone(), true, Availability::Available)],
        active: Some(project.clone()),
        sessions: BTreeMap::new(),
        worktree_names: BTreeMap::new(),
        ..Default::default()
    };
    let projects_path = store.path().join("projects.json");
    JsonFileStore::at(projects_path.clone())
        .save(&workspace)
        .unwrap();
    let state = DaemonState::new(Catalog::load(
        Box::new(JsonFileStore::at(projects_path)),
        Box::new(JsonFileSettingsStore::at(
            store.path().join("settings.json"),
        )),
    ));

    let claude = state
        .create_session(
            &project,
            "",
            AiCli::ClaudeCode,
            Some(false),
            micold_core::sessions::occupancy::Additional::No,
            Standing::worker(Depth(0)),
        )
        .expect("create must succeed");
    let copilot = state
        .create_session(
            &project,
            "feat-x",
            AiCli::Copilot,
            Some(false),
            micold_core::sessions::occupancy::Additional::No,
            Standing::worker(Depth(0)),
        )
        .expect("create must succeed");

    let summaries = state.sessions_for(&project);
    let provider_of = |id: SessionId| {
        summaries
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.provider)
            .expect("session in the snapshot")
    };
    assert_eq!(provider_of(claude), AiCli::ClaudeCode);
    assert_eq!(
        provider_of(copilot),
        AiCli::Copilot,
        "the daemon recorded what the client resolved, and did not re-decide it"
    );

    // And the argv each record implies is that CLI's, through the same function the spawn uses.
    let argv = |id: SessionId, provider: AiCli| {
        micold_core::sessions::terminal::launch_args(&micold_core::sessions::terminal::LaunchSpec {
            cwd: project.clone(),
            session_id: id.0,
            resume_handle: id.0,
            provider,
            mode: micold_core::sessions::terminal::LaunchMode::Fresh,
            env: Vec::new(),
            model: Default::default(),
            effort: Default::default(),
            cli_args: Vec::new(),
            flow: None,
        })
    };
    assert_eq!(
        argv(claude, provider_of(claude)),
        vec!["--session-id".to_string(), claude.0.to_string()]
    );
    assert_eq!(
        argv(copilot, provider_of(copilot)),
        vec![
            "--session-id".to_string(),
            copilot.0.to_string(),
            "--no-remote".to_string()
        ],
        "the Copilot session would be spawned with Copilot's argv, `--no-remote` included"
    );
}

// ---------------------------------------------------------------------------------------
// T046 [US2] — resuming a conversation the CLI no longer has (Clarifications 2026-08-16)
// ---------------------------------------------------------------------------------------

/// Serialises the tests that reach for `PATH` and `COPILOT_HOME`.
///
/// Both are process-global and this binary runs its tests on threads, so two of them installing
/// stubs at once would restore each other's `PATH` on drop and leave the survivor looking at a
/// directory that no longer exists. Held for the lifetime of a [`StubOnPath`], which is also the
/// lifetime of the `COPILOT_HOME` each of these tests sets.
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A scratch `PATH` with the real one still behind it, plus a stub for one command.
///
/// The stub is there first of all so `AiCliProvider::is_available` says yes — `start_session`
/// checks that before anything else (FR-010), and on a runner with no `copilot` these tests would
/// be asserting the missing-CLI message instead of their own. It also **records the argv it was
/// given**, so a test can say what the daemon ran, how it ran it, and how many times. The real
/// `PATH` stays appended so the shell-session tests running beside these still find their shell.
///
/// `body` is written as a `sh` script on Unix and a batch file on Windows, so it has to be a line
/// both read the same way (`exit 1`, `echo … >&2`).
struct StubOnPath {
    _dir: tempfile::TempDir,
    previous: Option<std::ffi::OsString>,
    log: std::path::PathBuf,
    /// Dropped last (declaration order), after `Drop for StubOnPath` has put `PATH` back.
    _guard: std::sync::MutexGuard<'static, ()>,
}

impl StubOnPath {
    /// A stub that succeeds — for tests where what matters is that it was (or was not) run.
    fn new(command: &str) -> Self {
        Self::with_body(command, "exit 0")
    }

    /// A stub whose body is `body`, so a test can make the CLI refuse the way a real one would.
    fn with_body(command: &str, body: &str) -> Self {
        let guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("argv.log");
        write_stub(dir.path(), command, &log, body);
        let previous = std::env::var_os("PATH");
        let joined = std::env::join_paths(
            std::iter::once(dir.path().to_path_buf())
                .chain(previous.iter().flat_map(std::env::split_paths)),
        )
        .unwrap();
        std::env::set_var("PATH", joined);
        Self {
            _dir: dir,
            previous,
            log,
            _guard: guard,
        }
    }

    /// One line per invocation, in order. Empty if the stub was never run.
    fn invocations(&self) -> Vec<String> {
        match std::fs::read_to_string(&self.log) {
            Ok(text) => text.lines().map(str::to_string).collect(),
            Err(_) => Vec::new(),
        }
    }
}

/// Write an executable `command` into `dir` that appends its arguments to `log`, one line per
/// invocation, then runs `body`.
#[cfg(unix)]
fn write_stub(dir: &Path, command: &str, log: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    let stub = dir.join(command);
    std::fs::write(
        &stub,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> {}\n{body}\n",
            log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
}

impl Drop for StubOnPath {
    fn drop(&mut self) {
        match self.previous.take() {
            Some(value) => std::env::set_var("PATH", value),
            None => std::env::remove_var("PATH"),
        }
    }
}

/// Resuming a Copilot session whose conversation is gone reports it and starts **nothing**.
///
/// The clarification chose this over the alternative it was specified against: "a clearly-reported
/// failure *or* a fresh session". A fresh session is what `--session-id` would give — a brand-new,
/// empty conversation running under the old session's identity, behind a row whose recorded title
/// still describes the conversation that is not there. That is worse than an error, because nothing
/// about the row says what happened.
///
/// Reported through the path a missing CLI already takes (FR-010): a reason on the session's
/// summary, `attempts: 0`, and no spawn. The reason names the CLI in its **display** register —
/// this is a sentence a user reads, and "copilot no longer has…" reads as a shell error rather than
/// as something that happened to their conversation.
#[test]
fn resuming_a_conversation_the_cli_no_longer_has_reports_it_and_starts_nothing() {
    let _stub = StubOnPath::new("copilot");

    let home = tempfile::tempdir().unwrap();
    std::env::set_var("COPILOT_HOME", home.path());

    let store = tempfile::tempdir().unwrap();
    let project = std::path::PathBuf::from("/repo/alpha");
    let id = SessionId::from_uuid(Uuid::from_u128(0xC0FFEE));
    let mut sessions = BTreeMap::new();
    sessions.insert(
        project.clone(),
        vec![Session::restored(
            id,
            SessionLocation::Default,
            SessionLabel::Named("Refactor the parser".into()),
            TerminalMode::AiCli,
            AiCli::Copilot,
        )],
    );
    let projects_path = store.path().join("projects.json");
    JsonFileStore::at(projects_path.clone())
        .save(&Workspace {
            projects: vec![Project::new(project.clone(), true, Availability::Available)],
            active: Some(project.clone()),
            sessions,
            worktree_names: BTreeMap::new(),
            ..Default::default()
        })
        .unwrap();
    let state = DaemonState::new(Catalog::load(
        Box::new(JsonFileStore::at(projects_path)),
        Box::new(JsonFileSettingsStore::at(
            store.path().join("settings.json"),
        )),
    ));

    // The conversation exists first, and the application learns of it the way it really does — the
    // startup pass, asking Copilot. The order is the point: the edge case is a store entry that was
    // **removed**, and the refusal below applies only to a session the daemon has already judged
    // resumable. A session the daemon never saw a conversation for keeps FR-008's ordinary
    // behaviour — attempt the resume, and report whatever the CLI says (T046a).
    let session_dir = home.path().join("session-state").join(id.0.to_string());
    std::fs::create_dir_all(&session_dir).unwrap();
    std::fs::write(session_dir.join("events.jsonl"), "{}\n").unwrap();
    assert_eq!(
        state.present_interrupted_resumable_at_startup(),
        1,
        "the session is offered for resume — the state a user clicks Start from"
    );

    // …and then it is gone: `copilot` dropping the conversation, or a user clearing out their
    // Copilot home. Nothing tells the application; the row still reads "Refactor the parser".
    std::fs::remove_dir_all(&session_dir).unwrap();

    let result = state.start_session(id, micold_core::sessions::terminal::LaunchMode::Resume);

    assert!(
        result.is_err(),
        "the start has to fail: a caller that got `Ok` would tell the client the session is coming \
         up, and nothing is"
    );
    assert!(
        state.primary_pty(id).is_none(),
        "and nothing was spawned — not an empty terminal, and not a fresh conversation"
    );

    // FR-008a (BUG-1795): the row can never start, so the daemon removed it. Read from the
    // snapshot a client receives, and from the saved catalog, which is the restart.
    assert!(
        !state
            .catalog_snapshot()
            .projects
            .iter()
            .flat_map(|p| &p.sessions)
            .any(|s| s.id == id),
        "the session is gone from the catalog a client receives"
    );
    let reloaded = Catalog::load(
        Box::new(JsonFileStore::at(store.path().join("projects.json"))),
        Box::new(JsonFileSettingsStore::at(
            store.path().join("settings.json"),
        )),
    );
    assert!(
        reloaded
            .workspace()
            .find_session(id)
            .is_none_or(|(_, s)| s.archived),
        "and it stays gone after a restart"
    );

    // The negative that matters most: no conversation was begun under this id.
    // (The removal's durable archive marker, FR-015, may leave the directory; it holds no transcript.)
    assert!(
        !session_dir.join("events.jsonl").exists(),
        "resuming a conversation that is gone must not create one"
    );
}

/// The other half of the same rule: a session that never had a conversation is **not** told one is
/// gone.
///
/// The refusal above is gated on the record having been marked resumable — a conversation was found
/// for it at startup. Ungated, it would fire for every durable session a resume is asked of,
/// including one created and never used: no `events.jsonl` exists for that either, and the row
/// would report "GitHub Copilot no longer has this conversation" about a conversation that never
/// existed. A message that is false is worse than the CLI's own error, which at least describes
/// what actually happened.
///
/// So the gate is behaviour, not an optimisation, and this test is what says so — dropping
/// `plan.resumable` from the condition passes every other test in the workspace.
#[test]
fn a_session_that_never_recorded_a_conversation_is_not_told_its_conversation_is_gone() {
    let _stub = StubOnPath::new("copilot");

    // Empty, and it stays empty: this session was created and never used, which is exactly what
    // "no recorded conversation" looks like for a session that had nothing to lose.
    let home = tempfile::tempdir().unwrap();
    std::env::set_var("COPILOT_HOME", home.path());

    let store = tempfile::tempdir().unwrap();
    // A directory that exists, unlike the test above — this session gets as far as a real spawn.
    let project_dir = tempfile::tempdir().unwrap();
    let project = project_dir.path().to_path_buf();
    let id = SessionId::from_uuid(Uuid::from_u128(0xDECAF));
    let mut sessions = BTreeMap::new();
    sessions.insert(
        project.clone(),
        vec![Session::restored(
            id,
            SessionLocation::Default,
            SessionLabel::Pending,
            TerminalMode::AiCli,
            AiCli::Copilot,
        )],
    );
    let projects_path = store.path().join("projects.json");
    JsonFileStore::at(projects_path.clone())
        .save(&Workspace {
            projects: vec![Project::new(project.clone(), true, Availability::Available)],
            active: Some(project.clone()),
            sessions,
            worktree_names: BTreeMap::new(),
            ..Default::default()
        })
        .unwrap();
    let state = DaemonState::new(Catalog::load(
        Box::new(JsonFileStore::at(projects_path)),
        Box::new(JsonFileSettingsStore::at(
            store.path().join("settings.json"),
        )),
    ));

    // The startup pass finds nothing to offer — the record stays `Idle`, which is the state this
    // test is about.
    assert_eq!(
        state.present_interrupted_resumable_at_startup(),
        0,
        "there is no conversation to offer"
    );

    let result = state.start_session(id, micold_core::sessions::terminal::LaunchMode::Resume);

    assert!(
        result.is_ok(),
        "the spawn is attempted: whether `copilot` can resume this id is the CLI's answer to give, \
         not ours to pre-empt — got {result:?}"
    );
    let live = state.primary_pty(id).expect("the process was started");
    let summary = state
        .catalog_snapshot()
        .projects
        .into_iter()
        .find(|p| p.path == project)
        .expect("the project is still there")
        .sessions
        .into_iter()
        .find(|s| s.id == id)
        .expect("the session is still in the catalog");
    assert!(
        !matches!(summary.lifecycle, WireLifecycle::Failed { .. }),
        "nothing was reported about a conversation this session never had, got {:?}",
        summary.lifecycle
    );

    let _ = live.kill();
}

// ---------------------------------------------------------------------------------------
// T046a [US2] — a conversation another process may already hold (FR-008, amended 2026-08-18)
// ---------------------------------------------------------------------------------------

/// A Copilot session with a recorded conversation, in a real directory, already offered for resume.
///
/// The same shape as a session discovered under FR-014: the conversation is on disk, the record is
/// `InterruptedResumable`, and **nothing distinguishes it from one a `copilot` is attached to in
/// another terminal** — which is the whole difficulty the tests below are about.
fn offered_copilot_session(
    home: &Path,
    project: &Path,
    store: &Path,
    id: SessionId,
) -> DaemonState {
    let session_dir = home.join("session-state").join(id.0.to_string());
    std::fs::create_dir_all(&session_dir).unwrap();
    std::fs::write(session_dir.join("events.jsonl"), "{}\n").unwrap();

    let mut sessions = BTreeMap::new();
    sessions.insert(
        project.to_path_buf(),
        vec![Session::restored(
            id,
            SessionLocation::Default,
            SessionLabel::Named("Refactor the parser".into()),
            TerminalMode::AiCli,
            AiCli::Copilot,
        )],
    );
    let projects_path = store.join("projects.json");
    JsonFileStore::at(projects_path.clone())
        .save(&Workspace {
            projects: vec![Project::new(
                project.to_path_buf(),
                true,
                Availability::Available,
            )],
            active: Some(project.to_path_buf()),
            sessions,
            worktree_names: BTreeMap::new(),
            ..Default::default()
        })
        .unwrap();
    let state = DaemonState::new(Catalog::load(
        Box::new(JsonFileStore::at(projects_path)),
        Box::new(JsonFileSettingsStore::at(store.join("settings.json"))),
    ));
    assert_eq!(
        state.present_interrupted_resumable_at_startup(),
        1,
        "the conversation is there, so the session is offered"
    );
    state
}

/// Every path under `root`, so a test can say "nothing was written here" rather than "the one path
/// I thought to check is absent".
fn tree(root: &Path) -> std::collections::BTreeSet<std::path::PathBuf> {
    let mut out = std::collections::BTreeSet::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(tree(&path));
        }
        out.insert(path);
    }
    out
}

/// Resuming a conversation another terminal may already hold is attempted like any other resume.
///
/// The clarification (2026-08-18) settled this against the tempting alternative: check first, and
/// refuse if the conversation looks busy. Research found neither CLI writes a lock or a liveness
/// marker, so such a check could only be a guess — and a guess that says "in use" when it is not
/// blocks a resume the user is entitled to, with no way for them to override it.
///
/// So the assertions here are mostly negative, and they are the point of the test: the daemon runs
/// the CLI **once**, with the ordinary resume argv, and writes nothing of its own into the
/// provider's store on the way. No lock file, no sentinel, no second invocation to ask whether the
/// conversation is free.
#[test]
fn resuming_a_conversation_another_terminal_may_hold_is_attempted_like_any_other() {
    let stub = StubOnPath::new("copilot");

    let home = tempfile::tempdir().unwrap();
    std::env::set_var("COPILOT_HOME", home.path());
    let store = tempfile::tempdir().unwrap();
    let project_dir = tempfile::tempdir().unwrap();
    let project = project_dir.path().to_path_buf();
    let id = SessionId::from_uuid(Uuid::from_u128(0xB0A7));
    let state = offered_copilot_session(home.path(), &project, store.path(), id);

    let before = tree(home.path());
    state
        .start_session(id, micold_core::sessions::terminal::LaunchMode::Resume)
        .expect("the resume is attempted — whether the conversation is free is the CLI's answer");
    assert!(
        state.primary_pty(id).is_some(),
        "the process was started; nothing pre-empted it"
    );

    assert!(
        wait_until(Duration::from_secs(5), || !stub.invocations().is_empty()),
        "the CLI must actually run for the rest of this test to be testing anything"
    );
    assert_eq!(
        stub.invocations(),
        vec![format!("--resume={} --no-remote", id.0)],
        "run once, with the resume every Copilot session gets — not a probe run first, and not a \
         different command because the conversation might be busy"
    );
    assert_eq!(
        tree(home.path()),
        before,
        "and the daemon wrote nothing of its own into Copilot's store: no lock, no in-use marker, \
         nothing a second application would have to learn to respect"
    );
}

/// …and when the CLI refuses, that is reported and nothing is left running.
///
/// The other half of the same clarification. `copilot` here exits immediately with a message, which
/// is what a CLI that will not attach twice to one conversation does — the daemon cannot tell that
/// apart from any other immediate exit, and does not try to. It supervises the process it started
/// like any other, and the crash-loop policy settles `Failed` with the session's process dropped.
///
/// `Failed`'s `reason` is empty on this route, deliberately unasserted: the domain lifecycle is a
/// unit variant, and the message a user reads for an exiting process is the terminal's own output,
/// not a string the daemon invents. T046's route — a refusal the daemon itself decides — is the one
/// that carries a reason.
#[test]
fn a_cli_that_refuses_the_resume_is_reported_and_leaves_nothing_running() {
    let stub = StubOnPath::with_body("copilot", "echo 'session is in use' >&2\nexit 1");

    let home = tempfile::tempdir().unwrap();
    std::env::set_var("COPILOT_HOME", home.path());
    let store = tempfile::tempdir().unwrap();
    let project_dir = tempfile::tempdir().unwrap();
    let project = project_dir.path().to_path_buf();
    let id = SessionId::from_uuid(Uuid::from_u128(0xB0A8));
    let state = offered_copilot_session(home.path(), &project, store.path(), id);

    state
        .start_session(id, micold_core::sessions::terminal::LaunchMode::Resume)
        .expect(
            "the attempt is made: the refusal is the CLI's to give, and it gives it by exiting",
        );

    let lifecycle = || {
        state
            .sessions_for(&project)
            .into_iter()
            .find(|s| s.id == id)
            .map(|s| s.lifecycle)
    };
    let settled = wait_until(Duration::from_secs(20), || {
        state.supervise_exited_sessions();
        matches!(lifecycle(), Some(WireLifecycle::Failed { .. }))
    });
    assert!(
        settled,
        "a CLI that exits every time must end reported, not retried forever: {:?}",
        lifecycle()
    );
    assert!(
        state.primary_pty(id).is_none(),
        "and nothing is left running — a dead process kept in the registry would read as alive"
    );
    assert!(
        stub.invocations().len() > 1,
        "the refusal was taken as a crash and retried within the budget, which is exactly the \
         missing-detection posture: the daemon has no way to know this exit means `in use`"
    );
}

// ---------------------------------------------------------------------------------------
// T072 [US4] — starting a session whose AI CLI is not installed (FR-010)
// ---------------------------------------------------------------------------------------

/// A `PATH` with no AI CLI on it, whatever the machine running the tests has installed.
///
/// The inverse of [`StubOnPath`], and it takes the same lock for the same reason: `PATH` is
/// process-global, and a stub installed by another test on another thread would make the CLI
/// available again halfway through this one.
///
/// It removes the directories that hold an AI CLI rather than emptying `PATH`, because the
/// shell-session tests beside these spawn a real interactive shell and inherit whatever `PATH` is
/// set when they do. Narrowing it is enough to make `is_available` say no, and the constructor
/// checks that it did — a guard that quietly failed to hide anything would leave the tests below
/// asserting nothing on a developer machine with `claude` installed.
struct NoCliOnPath {
    previous: Option<std::ffi::OsString>,
    _guard: std::sync::MutexGuard<'static, ()>,
}

impl NoCliOnPath {
    fn new() -> Self {
        let guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let previous = std::env::var_os("PATH");
        let commands: Vec<&str> = AiCli::ALL
            .iter()
            .map(|cli| cli.provider().command())
            .collect();
        let kept: Vec<std::path::PathBuf> = previous
            .iter()
            .flat_map(std::env::split_paths)
            .filter(|dir| !commands.iter().any(|command| holds_command(dir, command)))
            .collect();
        std::env::set_var("PATH", std::env::join_paths(kept).unwrap());
        let hidden = Self {
            previous,
            _guard: guard,
        };
        for cli in AiCli::ALL {
            assert!(
                !cli.provider()
                    .is_available(&micold_core::sessions::provider::process_path()),
                "the guard has to actually hide {}, or the tests holding it prove nothing",
                cli.provider().command()
            );
        }
        hidden
    }
}

/// Whether `dir` holds `command`, under its bare name or any `PATHEXT` extension (Windows).
fn holds_command(dir: &Path, command: &str) -> bool {
    let extensions = std::env::var("PATHEXT").unwrap_or_default();
    std::iter::once(String::new())
        .chain(
            extensions
                .split(';')
                .filter(|ext| !ext.is_empty())
                .map(str::to_string),
        )
        .any(|ext| dir.join(format!("{command}{ext}")).is_file())
}

impl Drop for NoCliOnPath {
    fn drop(&mut self) {
        match self.previous.take() {
            Some(value) => std::env::set_var("PATH", value),
            None => std::env::remove_var("PATH"),
        }
    }
}

/// A catalog holding one AI-CLI session on `provider`, at the root of a real project directory.
///
/// Environment-include is **off** unless the test already wrote settings of its own. The default
/// sources the developer's own `~/.bashrc`, and since 029 BUG-001 the launch gate walks the `PATH`
/// that yields (FR-003b) — so on a machine whose `.bashrc` puts `pi` on `PATH`, a test holding
/// [`NoCliOnPath`] would no longer be describing a machine without the CLI.
fn catalog_with_ai_cli_session(
    provider: AiCli,
    project_dir: &Path,
    store_dir: &Path,
    id: SessionId,
) -> Catalog {
    let settings_path = store_dir.join("settings.json");
    if !settings_path.exists() {
        JsonFileSettingsStore::at(settings_path)
            .save(&Settings {
                env_include_enabled: false,
                ..Settings::default()
            })
            .unwrap();
    }
    let mut sessions = BTreeMap::new();
    sessions.insert(
        project_dir.to_path_buf(),
        vec![Session::restored(
            id,
            SessionLocation::Default,
            SessionLabel::Named("Refactor the parser".into()),
            TerminalMode::AiCli,
            provider,
        )],
    );
    let projects_path = store_dir.join("projects.json");
    JsonFileStore::at(projects_path.clone())
        .save(&Workspace {
            projects: vec![Project::new(
                project_dir.to_path_buf(),
                true,
                Availability::Available,
            )],
            active: Some(project_dir.to_path_buf()),
            sessions,
            worktree_names: BTreeMap::new(),
            ..Default::default()
        })
        .unwrap();
    Catalog::load(
        Box::new(JsonFileStore::at(projects_path)),
        Box::new(JsonFileSettingsStore::at(store_dir.join("settings.json"))),
    )
}

/// A CLI that is not offered (Antigravity, #2740) is refused at start, whatever is on `PATH`: the
/// guard runs before the missing-binary path, so the session stays idle with no reported failure.
#[test]
fn a_cli_that_is_not_offered_is_refused_at_start() {
    let _path = NoCliOnPath::new();

    for (index, cli) in AiCli::ALL
        .into_iter()
        .filter(|cli| !AiCli::offered().any(|offered| offered == *cli))
        .enumerate()
    {
        let store = tempfile::tempdir().unwrap();
        let project_dir = tempfile::tempdir().unwrap();
        let id = SessionId::from_uuid(Uuid::from_u128(0x0EE0 + index as u128));
        let state = DaemonState::new(catalog_with_ai_cli_session(
            cli,
            project_dir.path(),
            store.path(),
            id,
        ));

        let result = state.start_session(id, LaunchMode::Fresh);

        assert!(result.is_err(), "{cli:?}: a non-offered CLI must not start");
        assert!(
            state.primary_pty(id).is_none(),
            "{cli:?}: nothing was spawned"
        );
    }
}

/// Starting a session whose CLI is not installed says so, and starts nothing (FR-010).
///
/// Run for every CLI in `AiCli::offered()`, because the message is the provider's own and a check written
/// against one of them would pass this test on the other by accident.
///
/// Two things this holds apart, which are easy to conflate because they end up in the same variant.
/// The **reason** for *this* failure lives in the daemon's `start_failures` overlay rather than in
/// the session record — a start that never reached a first process is not the crash-loop give-up
/// `SessionLifecycle::Failed` means, even though both arrive as `WireLifecycle::Failed { reason,
/// attempts }`. So it is the wire form — what a client receives — that this reads. And the
/// **attempts** are zero: a binary that is not on `PATH` is not a crash loop, and
/// letting it climb toward `MAX_RESTART_ATTEMPTS` would spend three spawns on a problem no retry
/// can change, with the one sentence that would explain it arriving last instead of first.
#[test]
fn starting_a_session_whose_cli_is_absent_reports_it_and_spends_no_restart_budget() {
    let _path = NoCliOnPath::new();

    for (index, cli) in AiCli::offered().enumerate() {
        let provider = cli.provider();
        let store = tempfile::tempdir().unwrap();
        let project_dir = tempfile::tempdir().unwrap();
        let id = SessionId::from_uuid(Uuid::from_u128(0x0FF0 + index as u128));
        let state = DaemonState::new(catalog_with_ai_cli_session(
            cli,
            project_dir.path(),
            store.path(),
            id,
        ));

        let result = state.start_session(id, micold_core::sessions::terminal::LaunchMode::Fresh);

        assert!(
            result.is_err(),
            "{}: a caller that got `Ok` would tell the client the session is coming up, and \
             nothing is",
            provider.command()
        );
        assert!(
            state.primary_pty(id).is_none(),
            "{}: and nothing was spawned — not the missing binary, and not an empty terminal \
             standing in for it",
            provider.command()
        );

        let WireLifecycle::Failed { reason, attempts } = reported_lifecycle(&state, id) else {
            panic!(
                "{}: expected a reported failure, got {:?}",
                provider.command(),
                reported_lifecycle(&state, id)
            );
        };
        assert!(
            reason.contains(provider.display_name()),
            "the reason names the CLI in the register a sentence wants, got {reason:?}"
        );
        assert!(
            !reason.contains(provider.command()),
            "and not the executable register: {:?} reads as a shell error rather than as \
             something the user can go and install",
            provider.command()
        );
        assert_eq!(
            attempts,
            0,
            "{}: a missing binary is not a crash loop",
            provider.command()
        );
        assert!(
            attempts < MAX_RESTART_ATTEMPTS,
            "{}: and it must not be climbing toward the give-up budget either — three retries of \
             a `PATH` problem is noise, and it makes the reason arrive late",
            provider.command()
        );
    }
}

/// Sets `MICOLD_IMAGE_REFERENCE` the way a sandboxed service is started, and puts it back.
///
/// The variable is process-global, so it is only set under `ENV_LOCK`. This takes no lock of its
/// own: its constructors borrow the [`NoCliOnPath`] that holds it, so one cannot be made without
/// the lock or outlive it (037 M2 review F5).
struct ImageReference<'a> {
    previous: Option<std::ffi::OsString>,
    _env: &'a NoCliOnPath,
}

impl<'a> ImageReference<'a> {
    fn set(env: &'a NoCliOnPath, reference: &str) -> Self {
        let previous = std::env::var_os("MICOLD_IMAGE_REFERENCE");
        std::env::set_var("MICOLD_IMAGE_REFERENCE", reference);
        Self {
            previous,
            _env: env,
        }
    }

    fn unset(env: &'a NoCliOnPath) -> Self {
        let previous = std::env::var_os("MICOLD_IMAGE_REFERENCE");
        std::env::remove_var("MICOLD_IMAGE_REFERENCE");
        Self {
            previous,
            _env: env,
        }
    }
}

impl Drop for ImageReference<'_> {
    fn drop(&mut self) {
        match self.previous.take() {
            Some(value) => std::env::set_var("MICOLD_IMAGE_REFERENCE", value),
            None => std::env::remove_var("MICOLD_IMAGE_REFERENCE"),
        }
    }
}

/// How a test sets environment-include for the service it starts.
enum Include {
    /// Off: a session gets only the service's own `PATH`.
    Off,
    /// On, with a script of this body, sourced by `bash`.
    Script {
        unix: &'static str,
        timeout_secs: u64,
    },
    /// On, naming a script that does not exist (an image without `~/.bashrc`, #2190).
    MissingScript,
}

/// A script that exits with an error, so nothing it would add is applied.
const SCRIPT_FAILS: Include = Include::Script {
    unix: "exit 3\n",
    timeout_secs: 30,
};

/// A script that succeeds and leaves `PATH` alone: applied, and the CLI is still not there.
const SCRIPT_LACKS_THE_CLI: Include = Include::Script {
    unix: "export F037_UNRELATED=1\n",
    timeout_secs: 30,
};

/// A script that sleeps past a 1 s timeout.
const SCRIPT_TIMES_OUT: Include = Include::Script {
    unix: "sleep 5\n",
    timeout_secs: 1,
};

/// What one refused start of a session reported, and what a test needs to say what it should
/// have been.
struct RefusedStart {
    /// The reason a client is sent.
    reason: String,
    /// The session's directory: the one the start was attempted in.
    cwd: std::path::PathBuf,
    /// The state an availability answer for that directory carries (037 contract A3).
    answered: SpawnEnv,
}

/// The settings `include` stands for, with its script written into `store`. Not saved: a test may
/// change other fields first.
fn include_settings(store: &Path, include: &Include) -> Settings {
    match include {
        Include::Off => Settings {
            env_include_enabled: false,
            ..Settings::default()
        },
        Include::Script { unix, timeout_secs } => {
            let script = store.join("env-include-script.sh");
            std::fs::write(&script, unix).unwrap();
            Settings {
                env_include_enabled: true,
                env_include_script_path: script.to_string_lossy().into_owned(),
                env_include_timeout_secs: *timeout_secs,
                ..Settings::default()
            }
        }
        Include::MissingScript => Settings {
            env_include_enabled: true,
            env_include_script_path: store
                .join("no-such-startup-script")
                .to_string_lossy()
                .into_owned(),
            ..Settings::default()
        },
    }
}

/// Start a session on `cli` in a fresh project whose service has `include` for its
/// environment-include settings, and return what the refusal reported.
///
/// Only ever called while a [`NoCliOnPath`] is held, so the CLI is missing whatever `include` is.
fn refused_start(cli: AiCli, launch: LaunchMode, seed: u128, include: &Include) -> RefusedStart {
    let store = tempfile::tempdir().unwrap();
    let project_dir = tempfile::tempdir().unwrap();
    JsonFileSettingsStore::at(store.path().join("settings.json"))
        .save(&include_settings(store.path(), include))
        .unwrap();
    let id = SessionId::from_uuid(Uuid::from_u128(seed));
    let state = DaemonState::new(catalog_with_ai_cli_session(
        cli,
        project_dir.path(),
        store.path(),
        id,
    ));
    assert!(state.start_session(id, launch).is_err());
    let WireLifecycle::Failed { reason, attempts } = reported_lifecycle(&state, id) else {
        panic!(
            "expected a reported failure, got {:?}",
            reported_lifecycle(&state, id)
        );
    };
    assert_eq!(attempts, 0, "a missing binary is not a crash loop");
    // Asked after the start. The refusal dropped the attempt it read, so that a restart sources the
    // script again (037 M2 review F1); this is a second attempt under the same settings.
    let (available, answered) = state.availability_in(project_dir.path());
    assert!(
        !available.contains(&cli),
        "the availability answer for the directory agrees that {cli} is missing"
    );
    RefusedStart {
        reason,
        cwd: project_dir.path().to_path_buf(),
        answered,
    }
}

/// U64 (037, FR-009, FR-002): on the host with environment-include off, a refused start says what
/// is true, that sessions get only the login `PATH`, in exactly `cli_reason`'s words.
///
/// Before 037 every host refusal said `<CLI> isn't installed. Install it, or start this session on
/// another AI CLI.`, whatever had kept the CLI off the session's `PATH`. With the setting off that
/// claims a cause nobody checked: the CLI may be installed where the startup file would put it.
#[test]
fn with_environment_include_off_a_refused_start_says_sessions_get_only_the_login_path() {
    let path = NoCliOnPath::new();
    // On the host. `MICOLD_IMAGE_REFERENCE` is unset for a service started outside a container.
    let _host = ImageReference::unset(&path);

    for (index, cli) in AiCli::offered().enumerate() {
        for (step, launch) in [LaunchMode::Fresh, LaunchMode::Resume]
            .into_iter()
            .enumerate()
        {
            let seed = 0x1D00 + (index * 2 + step) as u128;
            let refused = refused_start(cli, launch, seed, &Include::Off);
            assert_eq!(
                refused.reason,
                cli_reason::start_refusal(
                    cli,
                    SpawnEnv::IncludeOff,
                    Place::ThisComputer,
                    AttemptDir::Dir(&refused.cwd),
                    launch,
                ),
                "{cli}, {launch:?}"
            );
            assert!(
                !refused.reason.contains("isn't installed"),
                "nothing established that it is not installed (FR-002); got {:?}",
                refused.reason
            );
            if launch == LaunchMode::Resume {
                assert!(
                    !refused.reason.contains("another AI CLI"),
                    "a conversation continues only in the CLI that holds it; got {:?}",
                    refused.reason
                );
            }
        }
    }
}

/// U65 (037, FR-009): a script that exits with an error leaves its `PATH` additions unapplied, and
/// a refused start says that, for the session's directory, instead of saying the CLI is missing.
#[test]
fn a_refused_start_after_the_script_failed_says_the_script_failed_for_the_directory() {
    let path = NoCliOnPath::new();
    let _host = ImageReference::unset(&path);

    for (step, launch) in [LaunchMode::Resume, LaunchMode::Fresh]
        .into_iter()
        .enumerate()
    {
        let refused = refused_start(AiCli::Copilot, launch, 0x1D30 + step as u128, &SCRIPT_FAILS);
        assert_eq!(
            refused.reason,
            cli_reason::start_refusal(
                AiCli::Copilot,
                SpawnEnv::ScriptFailed,
                Place::ThisComputer,
                AttemptDir::Dir(&refused.cwd),
                launch,
            ),
            "{launch:?}"
        );
        assert!(
            refused.reason.contains(&refused.cwd.display().to_string()),
            "the attempt is the directory's own, so the reason names it (FR-004a); got {:?}",
            refused.reason
        );
    }
}

/// A11 (037, Story 2 scenario 3): on the host, a script that succeeded without the CLI is the one
/// state in which "not found" is the reason. The refusal keeps the remedy it always had (install
/// it, or another AI CLI) and adds the one the script makes possible.
#[test]
fn a_refused_start_after_the_script_ran_says_the_cli_is_not_on_the_session_path() {
    let path = NoCliOnPath::new();
    let _host = ImageReference::unset(&path);

    let cli = AiCli::ClaudeCode;
    let refused = refused_start(cli, LaunchMode::Fresh, 0x1D40, &SCRIPT_LACKS_THE_CLI);

    assert_eq!(
        refused.reason,
        cli_reason::start_refusal(
            cli,
            SpawnEnv::Applied,
            Place::ThisComputer,
            AttemptDir::Dir(&refused.cwd),
            LaunchMode::Fresh,
        )
    );
    for expected in [
        format!(
            "{cli} was not found on the PATH sessions get for {}",
            refused.cwd.display()
        ),
        "Install it".to_string(),
        "make the script add its directory".to_string(),
        "another AI CLI".to_string(),
    ] {
        assert!(
            refused.reason.contains(&expected),
            "expected {expected:?} in {:?}",
            refused.reason
        );
    }
}

/// A10 (037, Story 2 scenario 2): resuming in a directory whose script timed out. The CLI may well
/// be installed, and the conversation cannot move, so the reason says neither "install" nor
/// "another AI CLI": it names what happened and tells the user to restart once it is fixed.
#[test]
fn a_resume_after_the_script_timed_out_says_to_fix_it_and_restart_this_session() {
    let path = NoCliOnPath::new();
    let _host = ImageReference::unset(&path);

    let cli = AiCli::Pi;
    let refused = refused_start(cli, LaunchMode::Resume, 0x1D50, &SCRIPT_TIMES_OUT);

    assert_eq!(
        refused.reason,
        cli_reason::start_refusal(
            cli,
            SpawnEnv::ScriptTimedOut,
            Place::ThisComputer,
            AttemptDir::Dir(&refused.cwd),
            LaunchMode::Resume,
        )
    );
    for expected in [
        cli.provider().display_name().to_string(),
        format!("timed out for {}", refused.cwd.display()),
        "raise \"Timeout\"".to_string(),
        "restart this session".to_string(),
    ] {
        assert!(
            refused.reason.contains(&expected),
            "expected {expected:?} in {:?}",
            refused.reason
        );
    }
    for wrong in ["install", "another AI CLI"] {
        assert!(
            !refused
                .reason
                .to_lowercase()
                .contains(&wrong.to_lowercase()),
            "{wrong:?} is not advice for a script that timed out; got {:?}",
            refused.reason
        );
    }
}

/// U66 (037, FR-012, contract A3): a refused start and an availability answer for the same
/// directory name the same state, in each state a test here can produce quickly.
///
/// The client writes its notes from the answer and the service writes the refusal. A refusal
/// drops the resolution it read (D18), so the answer asked for after it is a second attempt: the
/// two agree because both attempts ran under the same settings, not because they share one.
#[test]
fn a_refused_start_and_an_availability_answer_name_the_same_state() {
    let path = NoCliOnPath::new();
    let _host = ImageReference::unset(&path);

    for (index, (include, state)) in [
        (Include::Off, SpawnEnv::IncludeOff),
        (SCRIPT_FAILS, SpawnEnv::ScriptFailed),
        (SCRIPT_LACKS_THE_CLI, SpawnEnv::Applied),
    ]
    .into_iter()
    .enumerate()
    {
        let cli = AiCli::Pi;
        let refused = refused_start(cli, LaunchMode::Fresh, 0x1D60 + index as u128, &include);
        assert_eq!(
            refused.answered, state,
            "the availability answer names the state the settings produce"
        );
        assert_eq!(
            refused.reason,
            cli_reason::start_refusal(
                cli,
                refused.answered,
                Place::ThisComputer,
                AttemptDir::Dir(&refused.cwd),
                LaunchMode::Fresh,
            ),
            "and the refusal is the sentence for that same state ({state:?})"
        );
    }
}

/// A12 (037, Story 2 scenario 4): in a container whose script ran, the image is what lacks the
/// CLI, and the refusal is the sentence it was before 037, byte for byte.
///
/// A characterization: the strings are written out here, not taken from `cli_reason`, so a change
/// to that module cannot move this test with it. The advice has to work where sessions run and
/// for what is being started (`029` quickstart §D, finding 1): installing on this computer changes
/// nothing a container runs, and a conversation cannot move to another CLI.
#[test]
fn in_an_image_whose_script_ran_a_missing_cli_keeps_the_sentences_it_had() {
    let path = NoCliOnPath::new();
    let image = "registry.example/agents:7";
    let _image = ImageReference::set(&path, image);

    for (index, cli) in AiCli::offered().enumerate() {
        let name = cli.provider().display_name();
        let fresh = refused_start(
            cli,
            LaunchMode::Fresh,
            0x1D70 + index as u128,
            &SCRIPT_LACKS_THE_CLI,
        );
        assert_eq!(
            fresh.reason,
            format!(
                "{name} isn't in {image}, where sessions run. Choose an image that provides it, \
                 or start this session on another AI CLI."
            )
        );
        let resume = refused_start(
            cli,
            LaunchMode::Resume,
            0x1D80 + index as u128,
            &SCRIPT_LACKS_THE_CLI,
        );
        assert_eq!(
            resume.reason,
            format!(
                "{name} isn't in {image}, where sessions run, and this conversation can only \
                 continue in it. Choose an image that provides it, then restart this session."
            )
        );
        for reason in [&fresh.reason, &resume.reason] {
            assert!(
                !reason.contains("install"),
                "installing on this computer changes nothing a container runs; got {reason:?}"
            );
        }
    }
}

/// A13 (037, Story 2 scenario 5): in a container with environment-include off, nobody looked at
/// what the startup file would add, so the image is not blamed for lacking the CLI. The reason is
/// the `IncludeOff` one, and it still names the image as where sessions run.
#[test]
fn in_an_image_with_environment_include_off_the_refusal_does_not_blame_the_image() {
    let path = NoCliOnPath::new();
    let image = "registry.example/agents:7";
    let _image = ImageReference::set(&path, image);

    let mut seed = 0x1D90;
    for cli in AiCli::offered() {
        for launch in [LaunchMode::Fresh, LaunchMode::Resume] {
            seed += 1;
            let refused = refused_start(cli, launch, seed, &Include::Off);
            assert_eq!(
                refused.reason,
                cli_reason::start_refusal(
                    cli,
                    SpawnEnv::IncludeOff,
                    Place::Image(image),
                    AttemptDir::Dir(&refused.cwd),
                    launch,
                ),
                "{cli}, {launch:?}"
            );
            assert!(
                refused
                    .reason
                    .starts_with(&format!("A session in {image} would not find {cli}:")),
                "a sandboxed service names the image sessions run in; got {:?}",
                refused.reason
            );
            for wrong in ["isn't in", "isn't installed"] {
                assert!(
                    !refused.reason.contains(wrong),
                    "{wrong:?} claims a cause the setting ruled out checking (FR-002, SC-003); \
                     got {:?}",
                    refused.reason
                );
            }
            assert!(
                !refused.reason.contains("install"),
                "installing on this computer changes nothing a container runs; got {:?}",
                refused.reason
            );
            if launch == LaunchMode::Resume {
                assert!(
                    !refused.reason.contains("another AI CLI"),
                    "a conversation continues only in the CLI that holds it; got {:?}",
                    refused.reason
                );
            }
        }
    }
}

/// …and the refusal is scoped to sessions that need an AI CLI at all.
///
/// The check sits in `start_session`, in front of every launch; what keeps it off a Regular session
/// is one `mode == TerminalMode::AiCli` guard. Dropping that guard passes the test above and breaks
/// every shell session on a machine with no `claude` installed — a terminal that needs nothing but
/// `/bin/sh`, refused for the absence of something it never runs.
#[test]
fn a_shell_session_starts_with_no_ai_cli_installed_at_all() {
    let _path = NoCliOnPath::new();

    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let id = SessionId::from_uuid(Uuid::from_u128(0x5E55));
    let state = DaemonState::new(catalog_with_shell_session(project.path(), store.path()));

    state
        .start_session(id, micold_core::sessions::terminal::LaunchMode::Resume)
        .expect("a Regular session runs the platform shell — no AI CLI is involved");
    let live = state.primary_pty(id).expect("registered");
    assert!(
        wait_until(Duration::from_secs(5), || live.is_alive()),
        "and it is really running, not merely registered"
    );

    live.kill().expect("kill");
}

/// Starting a session whose working directory has been renamed away reports it, and the report
/// names the directory (`010` BUG-001, FR-012).
///
/// Before this, the spawn was refused at `ensure_cwd_exists` and the refusal returned with no
/// reason recorded. `spawn_session_start` broadcast the catalog, as it does for every failed start,
/// and the catalog still said `Starting` — the state the record was created in — so the row sat at
/// `starting…` for as long as anyone watched, with the one fact that explained it thrown away.
///
/// A shell session, so no AI CLI needs to be on `PATH`: the refusal is in the spawn both modes
/// share, and this is the Default entry quickstart step 11 renames out from under.
#[test]
fn starting_a_session_whose_directory_is_gone_reports_failed_with_the_directory() {
    let parent = tempfile::tempdir().unwrap();
    let project = parent.path().join("r10");
    std::fs::create_dir(&project).unwrap();
    let store = tempfile::tempdir().unwrap();
    let id = SessionId::from_uuid(Uuid::from_u128(0x5E55));
    let state = DaemonState::new(catalog_with_shell_session(&project, store.path()));

    // `mv r10 r10-moved`, outside the application.
    let moved = parent.path().join("r10-moved");
    std::fs::rename(&project, &moved).unwrap();

    let result = state.start_session(id, micold_core::sessions::terminal::LaunchMode::Fresh);

    assert!(result.is_err(), "there is no directory to start in");
    assert!(
        state.primary_pty(id).is_none(),
        "and nothing was spawned — not against `$HOME`, and not an empty terminal"
    );
    let WireLifecycle::Failed { reason, attempts } = reported_lifecycle(&state, id) else {
        panic!(
            "a start that can never succeed must not be reported as one still under way: a client \
             renders this as `starting…`, forever. Got {:?}",
            reported_lifecycle(&state, id)
        );
    };
    assert!(
        reason.contains(&project.display().to_string()),
        "the reason names the directory that is gone, so the user knows what to restore; got \
         {reason:?}"
    );
    assert_eq!(
        attempts, 0,
        "no process ever existed, so no crash-loop budget was spent"
    );

    // Put it back: the next start succeeds, and the failure no longer describes the session.
    std::fs::rename(&moved, &project).unwrap();
    state
        .start_session(id, micold_core::sessions::terminal::LaunchMode::Resume)
        .expect("the directory is back");
    let live = state.primary_pty(id).expect("registered");
    assert_eq!(
        reported_lifecycle(&state, id),
        WireLifecycle::Running,
        "a start that succeeds clears the recorded failure"
    );
    live.kill().expect("kill");
}

// ---------------------------------------------------------------------------------------
// 029 BUG-001 — the launch gate asks about the PATH the session is spawned with (FR-003b)
// ---------------------------------------------------------------------------------------

/// A2/U8: a CLI that only the environment-include `PATH` holds starts, rather than being refused
/// as missing — and it is that CLI that runs.
///
/// The service offers a CLI when a session in that directory would find it (FR-003b). The launch
/// gate re-checks at start (FR-010), and if it walked the service's own `PATH` it would refuse the
/// very CLI the service had just offered: a login-started service lacks the version manager's
/// directory that the session's environment has. The stub records its argv, so the test also
/// shows the spawn itself found the CLI on the session's `PATH`, which is what the gate promises.
#[test]
fn a_cli_only_on_the_env_include_path_starts_rather_than_being_reported_missing() {
    let _path = NoCliOnPath::new();
    let session_bin = tempfile::tempdir().unwrap();
    let launches = session_bin.path().join("argv.log");
    write_stub(
        session_bin.path(),
        AiCli::Pi.provider().command(),
        &launches,
        "exit 0",
    );
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();

    #[cfg(unix)]
    let (script_name, script) = (
        "env-include-script.sh",
        format!("export PATH=\"{}:$PATH\"\n", session_bin.path().display()),
    );
    let script_path = store.path().join(script_name);
    std::fs::write(&script_path, script).unwrap();
    JsonFileSettingsStore::at(store.path().join("settings.json"))
        .save(&Settings {
            env_include_enabled: true,
            env_include_script_path: script_path.to_string_lossy().into_owned(),
            save_terminal_history: false,
            ..Settings::default()
        })
        .unwrap();

    let id = SessionId::from_uuid(Uuid::from_u128(0x0029_B001));
    let state = DaemonState::new(catalog_with_ai_cli_session(
        AiCli::Pi,
        project.path(),
        store.path(),
        id,
    ));

    let result = state.start_session(id, micold_core::sessions::terminal::LaunchMode::Fresh);
    let ran = wait_until(Duration::from_secs(5), || {
        std::fs::read_to_string(&launches).is_ok_and(|log| !log.is_empty())
    });
    if let Some(live) = state.primary_pty(id) {
        let _ = live.kill();
    }

    assert!(
        result.is_ok(),
        "a CLI a session in this directory would find was offered for it, so starting it there \
         must not be refused as missing (FR-003b, SC-001a): {result:?}"
    );
    assert!(
        ran,
        "and the CLI that ran is the one on the session's PATH — the spawn resolves the command \
         with the environment-include PATH, as the gate assumed"
    );
}

// ---------------------------------------------------------------------------------------
// 037 M2 review: what a refused start leaves behind, and what is checked before the CLI
// ---------------------------------------------------------------------------------------

/// F1 (037 M2 review): the refusal says to fix the script and then restart this session, so the
/// restart has to source the script again.
///
/// The directory's resolution is cached, and editing the script clears nothing. Before this the
/// restart read the attempt the first start had made and was refused in the same words, whatever
/// the script had become.
#[test]
fn a_restart_after_the_script_is_fixed_sources_it_again_and_starts() {
    let path = NoCliOnPath::new();
    let _host = ImageReference::unset(&path);
    let cli = AiCli::Pi;
    let session_bin = tempfile::tempdir().unwrap();
    let launches = session_bin.path().join("argv.log");
    write_stub(
        session_bin.path(),
        cli.provider().command(),
        &launches,
        "exit 0",
    );
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let settings = Settings {
        save_terminal_history: false,
        ..include_settings(store.path(), &SCRIPT_FAILS)
    };
    JsonFileSettingsStore::at(store.path().join("settings.json"))
        .save(&settings)
        .unwrap();
    let id = SessionId::from_uuid(Uuid::from_u128(0x0037_F001));
    let state = DaemonState::new(catalog_with_ai_cli_session(
        cli,
        project.path(),
        store.path(),
        id,
    ));

    assert!(state.start_session(id, LaunchMode::Resume).is_err());
    let WireLifecycle::Failed { reason, .. } = reported_lifecycle(&state, id) else {
        panic!(
            "expected a reported failure, got {:?}",
            reported_lifecycle(&state, id)
        );
    };
    assert_eq!(
        reason,
        cli_reason::start_refusal(
            cli,
            SpawnEnv::ScriptFailed,
            Place::ThisComputer,
            AttemptDir::Dir(project.path()),
            LaunchMode::Resume,
        )
    );
    assert!(
        reason.contains("Then restart this session"),
        "the advice this test holds the service to; got {reason:?}"
    );

    // The user does what the sentence said: the script now works and puts the CLI on `PATH`.
    #[cfg(unix)]
    let fixed = format!("export PATH=\"{}:$PATH\"\n", session_bin.path().display());
    std::fs::write(&settings.env_include_script_path, fixed).unwrap();

    let restarted = state.start_session(id, LaunchMode::Resume);
    let ran = wait_until(Duration::from_secs(5), || {
        std::fs::read_to_string(&launches).is_ok_and(|log| !log.is_empty())
    });
    if let Some(live) = state.primary_pty(id) {
        let _ = live.kill();
    }

    assert!(
        restarted.is_ok(),
        "the script was fixed as the refusal asked, so the restart it asked for must read the \
         script as it is now and not the attempt that failed: {restarted:?}"
    );
    assert!(ran, "and the CLI the fixed script puts on PATH is what ran");
}

/// F2 (037 M2 review): an AI session whose folder is gone is told that, with environment-include
/// on as with it off.
///
/// The CLI is looked for on the `PATH` the directory's script yields, and the script cannot be
/// sourced in a directory that does not exist: the attempt comes back as timed out. Before this
/// the start was refused for a script that "timed out" for the folder, and the one fact the user
/// could act on, that the folder is gone, was never reached.
///
/// The CLI is hidden, as it is wherever only the script would have put it on `PATH`. A start that
/// does find the CLI is not refused here and reaches the same sentence at the spawn.
#[test]
fn an_ai_session_whose_folder_is_gone_is_told_that_and_not_that_the_script_timed_out() {
    let path = NoCliOnPath::new();
    let _host = ImageReference::unset(&path);
    let parent = tempfile::tempdir().unwrap();
    let project = parent.path().join("gone");
    std::fs::create_dir(&project).unwrap();
    let store = tempfile::tempdir().unwrap();
    JsonFileSettingsStore::at(store.path().join("settings.json"))
        .save(&include_settings(store.path(), &SCRIPT_LACKS_THE_CLI))
        .unwrap();
    let id = SessionId::from_uuid(Uuid::from_u128(0x0037_F002));
    let state = DaemonState::new(catalog_with_ai_cli_session(
        AiCli::ClaudeCode,
        &project,
        store.path(),
        id,
    ));

    // `rm -r gone`, outside the application.
    std::fs::remove_dir(&project).unwrap();

    let result = state.start_session(id, LaunchMode::Fresh);

    let err = result.expect_err("there is no directory to start in");
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    assert!(state.primary_pty(id).is_none(), "and nothing was spawned");
    let WireLifecycle::Failed { reason, attempts } = reported_lifecycle(&state, id) else {
        panic!(
            "expected a reported failure, got {:?}",
            reported_lifecycle(&state, id)
        );
    };
    assert_eq!(
        reason,
        format!(
            "This session's folder no longer exists: {}. Restore it, or close this session.",
            project.display()
        ),
        "the sentence a shell session gets for the same folder"
    );
    assert_eq!(attempts, 0, "no process ever existed");

    // Put it back. The attempt made while it was gone is not what the next start reads: the script
    // is sourced there now, and the refusal is the one for a script that ran without the CLI.
    std::fs::create_dir(&project).unwrap();
    assert!(state.start_session(id, LaunchMode::Fresh).is_err());
    let WireLifecycle::Failed { reason, .. } = reported_lifecycle(&state, id) else {
        panic!(
            "expected a reported failure, got {:?}",
            reported_lifecycle(&state, id)
        );
    };
    assert_eq!(
        reason,
        cli_reason::start_refusal(
            AiCli::ClaudeCode,
            SpawnEnv::Applied,
            Place::ThisComputer,
            AttemptDir::Dir(&project),
            LaunchMode::Fresh,
        ),
        "the folder is back, so the timed-out attempt made without it describes nothing"
    );
}

/// #2190: in an image, a startup script that is not there is not why the CLI is missing: the
/// image provides the CLI or nothing does. The refusal says the image lacks it, not that the
/// script was not found.
#[test]
fn in_an_image_with_no_startup_script_the_refusal_says_the_cli_is_not_installed() {
    let path = NoCliOnPath::new();
    let image = "registry.example/agents:7";
    let _image = ImageReference::set(&path, image);

    let mut seed = 0x2190_0000;
    for cli in AiCli::offered() {
        for launch in [LaunchMode::Fresh, LaunchMode::Resume] {
            seed += 1;
            let refused = refused_start(cli, launch, seed, &Include::MissingScript);
            assert_eq!(
                refused.reason,
                cli_reason::start_refusal_not_installed(cli, Place::Image(image), launch),
                "{cli}, {launch:?}"
            );
            assert!(
                !refused.reason.contains("not found"),
                "the missing script is not the cause in an image; got {:?}",
                refused.reason
            );
        }
    }
}

/// #2190 review: on the host a missing startup script can be exactly why the CLI is not on the
/// PATH (a minimal service PATH, the CLI in `~/.local/bin`), so the refusal keeps blaming it.
#[test]
fn on_the_host_with_no_startup_script_the_refusal_still_names_the_script() {
    let path = NoCliOnPath::new();
    let _host = ImageReference::unset(&path);

    let mut seed = 0x2190_1000;
    for cli in AiCli::offered() {
        for launch in [LaunchMode::Fresh, LaunchMode::Resume] {
            seed += 1;
            let refused = refused_start(cli, launch, seed, &Include::MissingScript);
            assert_eq!(
                refused.reason,
                cli_reason::start_refusal(
                    cli,
                    SpawnEnv::ScriptNotFound,
                    Place::ThisComputer,
                    AttemptDir::Dir(&refused.cwd),
                    launch,
                ),
                "{cli}, {launch:?}"
            );
        }
    }
}
