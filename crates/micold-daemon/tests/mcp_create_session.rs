//! Feature 034 (contracts/mcp-tools.md `create_session`; US2 scenarios 3–5; FR-017; A9–A11,
//! U152–U162): an agent creates and starts a session, optionally typing its first prompt once the
//! new session's CLI is ready for it.
//!
//! Stand-in `claude`, `copilot` and `pi` on `PATH` record their launch, and append what is typed
//! into their terminal to `<bin>/<command>.input`. `claude` and `copilot` draw a prompt; `pi` draws
//! nothing and instead reports `session_start` through the activity component's log after
//! `<bin>/pi.delay` seconds, so only the component's event can make it ready.

// unix-only: the stand-in CLIs are `#!/bin/sh` scripts (Windows port is a recorded follow-up).
#![cfg(unix)]

#[path = "support/mcp.rs"]
mod mcp_support;
#[path = "support/stand_in_cli.rs"]
mod stand_in_cli;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mcp_support::*;
use micold_core::platform::mcp::submission::SETTLE_AFTER;
use micold_core::platform::protocol::messages::{ActivitySignal, CatalogSnapshot};
use micold_core::sessions::cli_reason::{self, AttemptDir, Place, SpawnEnv};
use micold_core::sessions::session::{AiCli, SessionId, TerminalMode};
use micold_core::workspaces::store::{FakeProjectStore, LoadOutcome, ProjectStore};
use micold_core::workspaces::workspace::Workspace;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::sessions::hooks::{self, HookReceiver};
use serde_json::{json, Value};
use stand_in_cli::{install_cli, trust_project, Env};

/// The tests change process-wide variables (`PATH`, `HOME`, …); one at a time.
static ENV: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// SC-003: a change reaches every window within this bound.
const WINDOW_BOUND: Duration = Duration::from_secs(2);

const PROMPT: &str = "print the branch name";

/// A project store that fails the write of any catalog holding a worktree parent link.
struct LinkRefusingStore(FakeProjectStore);

impl ProjectStore for LinkRefusingStore {
    fn load(&self) -> LoadOutcome {
        self.0.load()
    }

    fn save(&self, workspace: &Workspace) -> std::io::Result<()> {
        if workspace.worktree_parents.values().any(|l| !l.is_empty()) {
            return Err(std::io::Error::other("read-only data directory"));
        }
        self.0.save(workspace)
    }
}

/// A project store that is slow to save a catalog holding a worktree parent link, and then writes
/// how many links it holds to `<bin>/links.saved`. A stand-in CLI that reads that file as its first
/// act sees the newest link only when it was saved before the CLI was spawned (SC-004).
struct SlowLinkStore(FakeProjectStore, PathBuf);

impl ProjectStore for SlowLinkStore {
    fn load(&self) -> LoadOutcome {
        self.0.load()
    }

    fn save(&self, workspace: &Workspace) -> std::io::Result<()> {
        let links: usize = workspace.worktree_parents.values().map(|l| l.len()).sum();
        if links > 0 {
            std::thread::sleep(Duration::from_millis(400));
            std::fs::write(self.1.join("links.saved"), links.to_string())?;
        }
        self.0.save(workspace)
    }
}

/// How a [`Sandbox`]'s catalog store treats worktree parent links.
#[derive(Clone, Copy, PartialEq)]
enum Links {
    Plain,
    Unwritable,
    Slow,
    /// Plain, over a daemon whose orchestrator link is enabled (and whose start gate is open).
    Linked,
}

/// Stand-in CLIs on a `PATH` that holds nothing else of the user's, a fake home whose Claude and
/// Copilot records trust the project, a project with worktrees `b` and `gone` (whose directory has
/// been removed), S1 in the project root and S3 in `b`.
struct Sandbox {
    _env: Env,
    bin: tempfile::TempDir,
    home: tempfile::TempDir,
    project: tempfile::TempDir,
    store: tempfile::TempDir,
    state: Arc<DaemonState>,
    addr: std::net::SocketAddr,
}

impl Sandbox {
    async fn new() -> Self {
        Self::build(false).await
    }

    /// [`Self::new`] plus a session `sid(4)` in the caller's worktree whose provider-reported
    /// origin is the caller (feature 551).
    async fn with_child() -> Self {
        Self::build(true).await
    }

    async fn build(child: bool) -> Self {
        Self::build_over(child, Links::Plain).await
    }

    /// [`Self::new`] over a store that refuses every write holding a parent link.
    async fn with_unwritable_links() -> Self {
        Self::build_over(false, Links::Unwritable).await
    }

    /// [`Self::new`] over a store slow to save a link, with a `copilot` stand-in that records, as
    /// its first act, the link count the store had saved by then in `copilot.seen`.
    async fn with_slow_links() -> Self {
        let s = Self::build_over(false, Links::Slow).await;
        let dir = s.bin.path().display();
        let path = s.bin.path().join("copilot");
        std::fs::write(
            &path,
            format!(
                "#!/bin/sh\n(cat '{dir}/links.saved' 2>/dev/null || printf none) > '{dir}/copilot.seen'\n\
                 printf '%s\\n' \"$*\" >> '{dir}/copilot.launches'\nprintf 'ready> '\n\
                 exec cat >> '{dir}/copilot.input'\n"
            ),
        )
        .unwrap();
        s
    }

    async fn build_over(child: bool, links: Links) -> Self {
        Self::build_as(child, links, false).await
    }

    /// [`Self::new`] with a caller read back from storage as a coordinator, the way one can exist
    /// at all in spec 2414's first milestone.
    async fn with_coordinator_caller() -> Self {
        Self::build_as(false, Links::Plain, true).await
    }

    async fn build_as(child: bool, links: Links, coordinator: bool) -> Self {
        let bin = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        install_cli(bin.path(), "claude", true);
        install_cli(bin.path(), "copilot", true);
        install_cli(bin.path(), "pi", false);
        init_repo(project.path());
        add_worktree(project.path(), "b");
        // The caller and the seeded session each hold a worktree of their own: a location has at
        // most one session (feature 776), and the tests create into `b` and `default`.
        add_worktree(project.path(), "caller");
        add_worktree(project.path(), "seeded");
        add_worktree(project.path(), "b2");
        let gone = add_worktree(project.path(), "gone");
        std::fs::remove_dir_all(gone).unwrap();
        trust_project(home.path(), project.path());
        let mut path = vec![bin.path().to_path_buf()];
        path.extend(["/usr/bin", "/bin"].map(PathBuf::from));
        let env = Env::set(&[
            ("PATH", Some(std::env::join_paths(path).unwrap())),
            ("HOME", Some(home.path().into())),
            (
                "XDG_DATA_HOME",
                Some(home.path().join(".local/share").into()),
            ),
            ("CLAUDE_CONFIG_DIR", None),
            ("COPILOT_HOME", None),
            ("PI_CODING_AGENT_DIR", Some(home.path().join(".pi").into())),
            // The service runs on this computer, whatever started the test run (037, A14).
            ("MICOLD_IMAGE_REFERENCE", None),
        ]);
        let mut seeded = vec![
            session(
                sid(1),
                Some("seeded"),
                TerminalMode::AiCli,
                AiCli::ClaudeCode,
            ),
            session(
                sid(3),
                Some("caller"),
                TerminalMode::AiCli,
                AiCli::ClaudeCode,
            ),
        ];
        if coordinator {
            let standing = serde_json::from_value(json!({"role": "coordinator", "depth": 1}));
            seeded[1].standing = Some(standing.unwrap());
        }
        if child {
            let mut c = session(
                sid(4),
                Some("caller"),
                TerminalMode::AiCli,
                AiCli::ClaudeCode,
            );
            c.origin = Some(micold_core::sessions::origin::SessionOrigin {
                id: sid(3),
                status: micold_core::sessions::origin::OriginStatus::Known,
            });
            seeded.push(c);
        }
        let projects = vec![(project.path().to_path_buf(), true, seeded)];
        let state = match links {
            Links::Unwritable => {
                let fake = FakeProjectStore::loaded(workspace_over(projects));
                state_over_store(Box::new(LinkRefusingStore(fake)), store.path())
            }
            Links::Slow => {
                let fake = FakeProjectStore::loaded(workspace_over(projects));
                let slow = SlowLinkStore(fake, bin.path().to_path_buf());
                state_over_store(Box::new(slow), store.path())
            }
            Links::Plain => state_over(projects, store.path()),
            Links::Linked => {
                let state = state_over(projects, store.path());
                state.set_config(open_gate_config("[orchestrator_link]\nenabled = true\n"));
                state
            }
        };
        state.set_pi_activity_component(true).unwrap();
        let addr = serve_tool_server(&state, store.path().join("mcp")).await;
        Self {
            _env: env,
            bin,
            home,
            project,
            store,
            state,
            addr,
        }
    }

    async fn call(&self, tool: &str, args: Value) -> Value {
        call_tool_terminal(
            self.addr,
            &full_view_credential(&self.state, sid(3)),
            tool,
            args,
        )
        .await
    }

    async fn ok(&self, args: Value) -> Value {
        call_ok_terminal(
            self.addr,
            &full_view_credential(&self.state, sid(3)),
            "create_session",
            args,
        )
        .await
    }

    async fn err(&self, args: Value) -> Value {
        call_err_terminal(
            self.addr,
            &full_view_credential(&self.state, sid(3)),
            "create_session",
            args,
        )
        .await
    }

    /// What was typed into `command`'s terminal so far.
    fn typed(&self, command: &str) -> String {
        std::fs::read_to_string(self.bin.path().join(format!("{command}.input")))
            .unwrap_or_default()
    }

    /// Wait (up to 10 s) until `command`'s terminal received `expected`; the caller asserts.
    /// A delivered prompt reaches the PTY before `create_session` answers, and the stand-in
    /// copies it to its input file a moment later, so reading the file at once can race it.
    async fn settle_typed(&self, command: &str, expected: &str) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.typed(command) != expected && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    /// How many times `command` was launched.
    fn launches(&self, command: &str) -> usize {
        std::fs::read_to_string(self.bin.path().join(format!("{command}.launches")))
            .map(|body| body.lines().count())
            .unwrap_or(0)
    }

    /// Wait until `command` was launched `expected` times. `create_session` returns once the
    /// process is spawned; the stand-in writes its launch line a moment later, as its first act.
    async fn launched(&self, command: &str, expected: usize) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.launches(command) != expected {
            assert!(
                Instant::now() < deadline,
                "{command} was launched {} times, expected {expected}",
                self.launches(command)
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    /// Remove the Claude and Copilot trust records, so both would ask about every folder.
    fn distrust(&self) {
        std::fs::remove_file(self.home.path().join(".claude.json")).unwrap();
        std::fs::remove_file(self.home.path().join(".copilot/config.json")).unwrap();
    }

    fn set_pi_delay(&self, seconds: f64) {
        std::fs::write(self.bin.path().join("pi.delay"), seconds.to_string()).unwrap();
    }

    fn session_ids(&self) -> Vec<SessionId> {
        self.state
            .catalog_snapshot()
            .projects
            .iter()
            .flat_map(|p| p.sessions.iter().map(|s| s.id))
            .collect()
    }

    /// The session `create_session` answered with.
    fn created(out: &Value) -> SessionId {
        SessionId::from_uuid(out["session"].as_str().unwrap().parse().unwrap())
    }

    /// A second session in `first`'s worktree, as a catalog written before 776 holds one.
    async fn add_legacy_session_beside(&self, first: SessionId) -> SessionId {
        let snapshot = self.state.catalog_snapshot();
        let dir = session_in(&snapshot, first)
            .and_then(|s| s.worktree_dir.clone())
            .unwrap_or_default();
        add_session_beside(&self.state, self.project.path(), &dir, AiCli::ClaudeCode).await
    }

    fn kill_all(&self) {
        for id in self.session_ids() {
            if let Some(pty) = self.state.live_session(id) {
                let _ = pty.kill();
            }
        }
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        self.kill_all();
        let _ = &self.store;
    }
}

/// The first-prompt bound for tests whose CLI does become ready and must get its prompt (#617).
///
/// Readiness by the output-settled rule takes [`SETTLE_AFTER`] (1.5 s) of quiet after the CLI
/// starts, so a 3 s bound left a slow CI runner 1.5 s to create the worktree, spawn the CLI and
/// start reading it, and a busy macOS runner missed it. The call returns as soon as the CLI is
/// ready, so a generous bound costs a passing run nothing; it only caps how long a failure takes.
/// It stays well under the 30 s Pi delay `pi_without_its_event_is_ready_once_its_output_settles`
/// relies on, so that test still proves readiness came from the settled output.
const READY_BOUND: Duration = Duration::from_secs(15);

fn session_in(
    catalog: &CatalogSnapshot,
    id: SessionId,
) -> Option<&micold_core::platform::protocol::messages::SessionSummary> {
    catalog
        .projects
        .iter()
        .flat_map(|p| p.sessions.iter())
        .find(|s| s.id == id)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn create_worktree_then_create_session_types_the_first_prompt() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let mut window = fake_window(&s.state);
    let row = s.call("create_worktree", json!({"branch": "feat-x"})).await;
    assert_eq!(row["isError"], json!(false), "{row}");

    let out = s
        .ok(json!({"worktree": "feat-x", "ai_cli": "claude_code", "prompt": PROMPT}))
        .await;
    assert_eq!(out["prompt_delivered"], json!(true), "{out}");
    let id = Sandbox::created(&out);
    assert!(
        window_sees(&mut window, WINDOW_BOUND, |c| session_in(c, id)
            .is_some_and(|s| s.worktree_dir.as_deref() == Some("feat-x")))
        .await,
        "every window sees the new session (SC-003)"
    );
    s.settle_typed("claude", &format!("{PROMPT}\n")).await;
    assert_eq!(
        s.typed("claude"),
        format!("{PROMPT}\n"),
        "the prompt is the session's first input, submitted once"
    );
    let rows = s.call("list_sessions", json!({"worktree": "feat-x"})).await;
    assert_eq!(
        rows["structuredContent"]["sessions"][0]["ai_cli"],
        "claude_code"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_ai_cli_the_session_runs_the_default_cli_from_settings() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.state.set_default_ai_cli(AiCli::Copilot).unwrap();
    let out = s.ok(json!({"worktree": "b"})).await;
    let id = Sandbox::created(&out);
    let row = s
        .call("get_session", json!({"session": id.0.to_string()}))
        .await;
    assert_eq!(row["structuredContent"]["ai_cli"], "copilot", "{row}");
    s.launched("copilot", 1).await;
    assert_eq!(s.launches("claude"), 0);
}

/// The `{reason} {action}` an agent is told when `cli` would not be found in `cwd` (037, W4 U5).
fn refusal(cli: AiCli, env: SpawnEnv, cwd: &Path) -> String {
    let said = cli_reason::explain(&[cli], env, Place::ThisComputer, AttemptDir::Dir(cwd))
        .expect("one CLI is missing, so there is an explanation");
    format!("{} {}", said.reason, said.action)
}

/// A14 (037, FR-009a): `create_session` for a CLI the target directory's environment lacks is
/// refused with the reason for the state that environment is in, and leaves no session record.
///
/// It said `Pi is not installed where this session would run`, whatever had kept the CLI off the
/// session's `PATH`. With environment-include off, or with a script that failed, nothing has
/// established that, and an agent told so cannot tell the user what to change (FR-002).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cli_the_directorys_environment_lacks_is_refused_with_the_reason_and_no_record() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    std::fs::remove_file(s.bin.path().join("pi")).unwrap();
    let before = s.session_ids();

    // Environment-include off: sessions get only the service's own PATH.
    s.state.set_env_include(Some(false), None, None).unwrap();
    let worktree = s.project.path().join(".claude/worktrees/b");
    let error = s.err(json!({"worktree": "b", "ai_cli": "pi"})).await;
    assert_eq!(error["category"], "service_error", "{error}");
    let message = error["message"].as_str().unwrap();
    assert_eq!(
        message,
        refusal(AiCli::Pi, SpawnEnv::IncludeOff, &worktree),
        "{error}"
    );
    assert!(
        !message.contains("is not installed"),
        "nothing established that it is not installed (FR-009a): {error}"
    );
    assert_eq!(s.session_ids(), before, "no session record is left behind");

    // On, with a script that exits with an error: the reason is the directory's own attempt.
    let script = s.store.path().join("env-include.sh");
    std::fs::write(&script, "exit 3\n").unwrap();
    s.state
        .set_env_include(
            Some(true),
            Some(script.to_string_lossy().into_owned()),
            None,
        )
        .unwrap();
    let error = s.err(json!({"worktree": "default", "ai_cli": "pi"})).await;
    assert_eq!(error["category"], "service_error", "{error}");
    let message = error["message"].as_str().unwrap();
    assert_eq!(
        message,
        refusal(AiCli::Pi, SpawnEnv::ScriptFailed, s.project.path()),
        "{error}"
    );
    assert!(
        message.contains(&s.project.path().display().to_string()),
        "names the directory the script failed for (FR-004a): {error}"
    );
    assert_eq!(s.session_ids(), before, "no session record is left behind");
}

/// 037 M2 review B, F1 (D18): the refusal tells the agent what to fix, so the call made after the
/// fix has to look again.
///
/// The refusal was written from the directory's cached resolution and left it there. An agent
/// told to fix the script that fixed it and asked again was refused in the same words, until an
/// environment-include field was saved. A refused start in the pane already dropped it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn create_session_after_the_script_is_fixed_sources_it_again_and_starts() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    std::fs::remove_file(s.bin.path().join("pi")).unwrap();
    let before = s.session_ids();

    let script = s.store.path().join("env-include.sh");
    std::fs::write(&script, "exit 3\n").unwrap();
    s.state
        .set_env_include(
            Some(true),
            Some(script.to_string_lossy().into_owned()),
            None,
        )
        .unwrap();
    let error = s.err(json!({"worktree": "default", "ai_cli": "pi"})).await;
    assert_eq!(
        error["message"].as_str().unwrap(),
        refusal(AiCli::Pi, SpawnEnv::ScriptFailed, s.project.path()),
        "{error}"
    );

    // The fix the refusal asked for: the script now runs, and puts Pi on the PATH. No setting is
    // saved, so nothing but the refusal itself can have dropped the failed attempt.
    let extra = tempfile::tempdir().unwrap();
    install_cli(extra.path(), "pi", false);
    std::fs::write(
        &script,
        format!("export PATH='{}':\"$PATH\"\n", extra.path().display()),
    )
    .unwrap();

    let out = s.ok(json!({"worktree": "default", "ai_cli": "pi"})).await;
    let id = Sandbox::created(&out);
    assert!(!before.contains(&id), "a new session was created: {out}");
    assert!(s.session_ids().contains(&id), "{out}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_in_default_runs_in_the_project_root() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let out = s
        .ok(json!({"worktree": "default", "ai_cli": "copilot"}))
        .await;
    let id = Sandbox::created(&out);
    let summary = session_in(&s.state.catalog_snapshot(), id)
        .cloned()
        .unwrap();
    assert_eq!(summary.worktree_dir, None, "the project root");
}

/// Feature 776, FR-002/FR-003 (US1 s2, s4): a worktree with a session refuses a second with
/// category `conflict`, naming the existing one, and adds no record; the refusal comes before the
/// CLI is looked at, so it does not depend on what is installed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_second_session_in_a_worktree_is_a_conflict_naming_the_existing_one() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let first = Sandbox::created(
        &s.ok(json!({"worktree": "b", "ai_cli": "claude_code"}))
            .await,
    );
    let before = s.session_ids();

    for ai_cli in ["claude_code", "copilot"] {
        let error = s.err(json!({"worktree": "b", "ai_cli": ai_cli})).await;
        assert_eq!(error["category"], "conflict", "{error}");
        let message = error["message"].as_str().unwrap_or_default();
        assert!(
            message.starts_with("this worktree already has a main session: ")
                && message.contains(&format!("({})", first.0))
                && message.contains(&format!("start_session on {} brings it back", first.0)),
            "{message}"
        );
    }
    assert_eq!(s.session_ids(), before, "the catalog is unchanged");
}

/// Spec 2415, FR-001, FR-003, FR-006 (US1 s1, s2, s4, s5): the refusal of a second session names the
/// existing one and no flag; the flag from an agent is refused by policy whether the worktree is
/// taken or free, again on every later call, and the first session is left as it was.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_agent_cannot_put_a_second_session_in_a_worktree_with_the_flag() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let first = Sandbox::created(
        &s.ok(json!({"worktree": "b", "ai_cli": "claude_code"}))
            .await,
    );
    let error = s
        .err(json!({"worktree": "b", "ai_cli": "claude_code"}))
        .await;
    assert_eq!(error["category"], "conflict", "{error}");
    let message = error["message"].as_str().unwrap_or_default();
    assert!(
        message.contains(&first.0.to_string()) && !message.contains("allow_additional_session"),
        "{message}"
    );
    let before = session_in(&s.state.catalog_snapshot(), first)
        .cloned()
        .unwrap();
    let ids = s.session_ids();

    for worktree in ["b", "b2", "b"] {
        let error = s
            .err(json!({"worktree": worktree, "ai_cli": "claude_code",
                        "allow_additional_session": true}))
            .await;
        assert_eq!(
            error["category"], "refused_by_policy",
            "{worktree}: {error}"
        );
        assert_eq!(s.session_ids(), ids, "nothing is created in {worktree}");
    }
    assert_eq!(
        session_in(&s.state.catalog_snapshot(), first),
        Some(&before),
        "the first session is untouched"
    );
    s.kill_all();
}

/// Spec 2415, FR-001, FR-003 (US1 s3): `start_session` of a stopped session while another of its
/// worktree runs (a catalog written before 776) is a conflict naming the running one, with no flag
/// to offer; the flag from an agent is refused by policy and nothing is spawned.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn start_session_beside_a_running_one_is_a_conflict_the_flag_does_not_lift() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let first = Sandbox::created(
        &s.ok(json!({"worktree": "b", "ai_cli": "claude_code"}))
            .await,
    );
    let second = s.add_legacy_session_beside(first).await;
    assert!(
        micold_daemon::workspaces::ops::stop_session(&s.state, second)
            .await
            .unwrap()
    );
    let caller = full_view_credential(&s.state, sid(3));
    let error = call_err_terminal(
        s.addr,
        &caller,
        "start_session",
        json!({"session": second.0.to_string()}),
    )
    .await;
    assert_eq!(error["category"], "conflict", "{error}");
    let message = error["message"].as_str().unwrap_or_default();
    assert!(
        message.contains(&first.0.to_string()) && !message.contains("allow_additional_session"),
        "{message}"
    );
    assert!(
        s.state.live_session(second).is_none(),
        "nothing was spawned"
    );

    let error = call_err_terminal(
        s.addr,
        &caller,
        "start_session",
        json!({"session": second.0.to_string(), "allow_additional_session": true}),
    )
    .await;
    assert_eq!(error["category"], "refused_by_policy", "{error}");
    assert!(s.state.live_session(second).is_none(), "still not spawned");
    s.kill_all();
}

/// Spec 2415, FR-004, FR-005 (US2 s1 to s3): the session of a worktree keeps its binding through a
/// stop and a resume, and through a `/clear` (a new conversation of the same session): same id,
/// same worktree, one un-archived session there, and a `create_session` for the worktree is still
/// refused naming it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn resume_and_clear_keep_the_binding() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let first = Sandbox::created(
        &s.ok(json!({"worktree": "b", "ai_cli": "claude_code"}))
            .await,
    );
    let caller = full_view_credential(&s.state, sid(3));
    let bound = |s: &Sandbox| {
        let snapshot = s.state.catalog_snapshot();
        let in_b: Vec<_> = snapshot
            .projects
            .iter()
            .flat_map(|p| p.sessions.iter())
            .filter(|x| x.worktree_dir.as_deref() == Some("b"))
            .map(|x| x.id)
            .collect();
        in_b
    };
    let still_refused = |error: &Value| {
        assert_eq!(error["category"], "conflict", "{error}");
        let message = error["message"].as_str().unwrap_or_default();
        assert!(message.contains(&first.0.to_string()), "{message}");
    };
    assert_eq!(bound(&s), vec![first]);

    // Stop, then resume with start_session and no flag.
    assert!(
        micold_daemon::workspaces::ops::stop_session(&s.state, first)
            .await
            .unwrap()
    );
    still_refused(
        &s.err(json!({"worktree": "b", "ai_cli": "claude_code"}))
            .await,
    );
    call_ok_terminal(
        s.addr,
        &caller,
        "start_session",
        json!({"session": first.0.to_string()}),
    )
    .await;
    assert!(s.state.live_session(first).is_some(), "it runs again");
    assert_eq!(bound(&s), vec![first], "the same session, no second one");

    // `/clear`: the CLI reports a new conversation for the same session.
    assert!(s
        .state
        .follow_reported_conversation(first, uuid::Uuid::new_v4()));
    assert_eq!(bound(&s), vec![first], "a /clear adds no session");
    still_refused(
        &s.err(json!({"worktree": "b", "ai_cli": "claude_code"}))
            .await,
    );

    // And a resume after the `/clear` keeps it too.
    assert!(
        micold_daemon::workspaces::ops::stop_session(&s.state, first)
            .await
            .unwrap()
    );
    call_ok_terminal(
        s.addr,
        &caller,
        "start_session",
        json!({"session": first.0.to_string()}),
    )
    .await;
    assert_eq!(bound(&s), vec![first]);
    still_refused(
        &s.err(json!({"worktree": "b", "ai_cli": "claude_code"}))
            .await,
    );
    s.kill_all();
}

/// Spec 2415, FR-001 (US1 s4): with the flag a missing CLI is not even looked at, policy refuses
/// first and nothing is created; a non-boolean flag is an input error, decided before policy.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_flag_is_refused_before_the_cli_check_and_must_be_a_boolean() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let _ = Sandbox::created(
        &s.ok(json!({"worktree": "b", "ai_cli": "claude_code"}))
            .await,
    );
    let before = s.session_ids();
    // `codex` is not installed in the sandbox's PATH.
    let error = s
        .err(json!({"worktree": "b", "ai_cli": "codex", "allow_additional_session": true}))
        .await;
    assert_eq!(error["category"], "refused_by_policy", "{error}");
    assert_eq!(s.session_ids(), before, "nothing is created");

    let error = s
        .err(json!({"worktree": "b", "allow_additional_session": "yes"}))
        .await;
    assert_eq!(error["category"], "invalid_input", "{error}");
    assert_eq!(s.session_ids(), before);
    s.kill_all();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unknown_worktree_is_not_found_and_creates_no_record() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let before = s.session_ids();
    let error = s
        .err(json!({"worktree": "nope", "ai_cli": "copilot"}))
        .await;
    assert_eq!(error["category"], "not_found", "{error}");
    assert_eq!(s.session_ids(), before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_a_prompt_the_call_does_not_wait_for_readiness() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let asked = Instant::now();
    let out = s.ok(json!({"worktree": "b", "ai_cli": "copilot"})).await;
    assert_eq!(out["prompt_delivered"], Value::Null, "{out}");
    assert!(
        asked.elapsed() < SETTLE_AFTER,
        "returned before the CLI could have settled: {:?}",
        asked.elapsed()
    );
    assert!(out["lifecycle"].is_string(), "{out}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_ready_signal_inside_the_bound_delivers_the_prompt() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.state.set_first_prompt_bound(READY_BOUND);
    let out = s
        .ok(json!({"worktree": "b", "ai_cli": "copilot", "prompt": PROMPT}))
        .await;
    assert_eq!(out["prompt_delivered"], json!(true), "{out}");
    s.settle_typed("copilot", &format!("{PROMPT}\n")).await;
    assert_eq!(s.typed("copilot"), format!("{PROMPT}\n"));
    assert_eq!(
        out.get("prompt_reason"),
        None,
        "no reason when delivered: {out}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_ready_signal_by_the_bound_is_not_delivered_and_a_late_one_types_nothing() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.state.set_first_prompt_bound(Duration::from_secs(1));
    s.set_pi_delay(2.0);
    let asked = Instant::now();
    let out = s
        .ok(json!({"worktree": "b", "ai_cli": "pi", "prompt": PROMPT}))
        .await;
    assert_eq!(out["prompt_delivered"], json!(false), "{out}");
    assert!(
        out["prompt_reason"].as_str().unwrap().contains("ready"),
        "says why: {out}"
    );
    assert!(
        asked.elapsed() < Duration::from_secs(2),
        "answers at the bound, not at the late signal"
    );
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(
        s.typed("pi"),
        "",
        "a signal after the bound delivers nothing (FR-017)"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_that_fails_to_start_reports_the_prompt_undelivered() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let out = s
        .ok(json!({"worktree": "gone", "ai_cli": "copilot", "prompt": PROMPT}))
        .await;
    assert_eq!(out["prompt_delivered"], json!(false), "{out}");
    assert!(
        out["prompt_reason"]
            .as_str()
            .unwrap()
            .contains("did not start"),
        "says why: {out}"
    );
    assert_eq!(out["lifecycle"], "failed", "{out}");
}

/// Claude Code posts no `SessionStart` over an HTTP hook (quickstart §B3,
/// `evidence/m3-real-cli.md`), so with the hook receiver running it is still ready by the
/// output-settled rule, and a `SessionStart` post, should one come, moves nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_the_hook_receiver_running_claude_is_ready_once_its_output_settles() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let (receiver, listener) = HookReceiver::bind(s.store.path().join("hooks"))
        .await
        .unwrap();
    let registry = receiver.tokens();
    let hook_addr = listener.local_addr().unwrap();
    tokio::spawn(hooks::serve(
        listener,
        receiver.tokens(),
        Arc::clone(&s.state),
    ));
    s.state.set_hooks(receiver);

    let asked = Instant::now();
    let out = s
        .ok(json!({"worktree": "b", "ai_cli": "claude_code", "prompt": PROMPT}))
        .await;
    assert_eq!(out["prompt_delivered"], json!(true), "{out}");
    assert!(
        asked.elapsed() >= SETTLE_AFTER,
        "not before its output settled"
    );
    s.settle_typed("claude", &format!("{PROMPT}\n")).await;
    assert_eq!(s.typed("claude"), format!("{PROMPT}\n"));

    let id = Sandbox::created(&out);
    let token = registry
        .lock()
        .unwrap()
        .get(&id.0)
        .cloned()
        .expect("a claude session started with hooks has a token");
    let body = r#"{"hook_event_name":"SessionStart"}"#;
    let request = format!(
        "POST /hook/{} HTTP/1.1\r\nHost: {hook_addr}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        id.0,
        body.len()
    );
    let (status, _) = raw_request(hook_addr, request.as_bytes()).await;
    assert_eq!(status, 200);
    let summary = session_in(&s.state.catalog_snapshot(), id)
        .cloned()
        .unwrap();
    assert_eq!(
        summary.activity,
        ActivitySignal::Unknown,
        "SessionStart does not move the activity badge"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pi_session_start_event_makes_pi_ready() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.set_pi_delay(0.5);
    let out = s
        .ok(json!({"worktree": "b", "ai_cli": "pi", "prompt": PROMPT}))
        .await;
    assert_eq!(out["prompt_delivered"], json!(true), "{out}");
    s.settle_typed("pi", &format!("{PROMPT}\n")).await;
    assert_eq!(s.typed("pi"), format!("{PROMPT}\n"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn copilot_is_ready_once_its_output_settles() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let asked = Instant::now();
    let out = s
        .ok(json!({"worktree": "b", "ai_cli": "copilot", "prompt": PROMPT}))
        .await;
    assert_eq!(out["prompt_delivered"], json!(true), "{out}");
    assert!(
        asked.elapsed() >= SETTLE_AFTER,
        "not before its output has settled"
    );
    s.settle_typed("copilot", &format!("{PROMPT}\n")).await;
    assert_eq!(s.typed("copilot"), format!("{PROMPT}\n"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn claude_without_a_hook_receiver_is_ready_once_its_output_settles() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let asked = Instant::now();
    let out = s
        .ok(json!({"worktree": "b", "ai_cli": "claude_code", "prompt": PROMPT}))
        .await;
    assert_eq!(out["prompt_delivered"], json!(true), "{out}");
    assert!(asked.elapsed() >= SETTLE_AFTER);
    s.settle_typed("claude", &format!("{PROMPT}\n")).await;
    assert_eq!(s.typed("claude"), format!("{PROMPT}\n"));
}

/// A CLI that would first ask whether to trust the folder gets nothing typed: the prompt's Enter
/// would answer that question for the user (quickstart §B3, `evidence/m3-real-cli.md` finding 4).
/// The call says so at once instead of waiting, and the session keeps running at the question.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cli_that_would_ask_to_trust_the_folder_gets_no_first_prompt() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.distrust();
    // One worktree each: a location holds one session (feature 776).
    for (worktree, (cli, command, name)) in [
        ("b", ("claude_code", "claude", "Claude Code")),
        ("b2", ("copilot", "copilot", "GitHub Copilot")),
    ] {
        let asked = Instant::now();
        let out = s
            .ok(json!({"worktree": worktree, "ai_cli": cli, "prompt": PROMPT}))
            .await;
        assert_eq!(out["prompt_delivered"], json!(false), "{out}");
        let reason = out["prompt_reason"].as_str().unwrap_or_default();
        assert!(
            reason.contains("trust") && reason.contains(name),
            "names the CLI and the trust question: {out}"
        );
        assert!(
            asked.elapsed() < SETTLE_AFTER,
            "does not wait for a ready signal: {:?}",
            asked.elapsed()
        );
        assert_ne!(out["lifecycle"], "failed", "{out}");
        tokio::time::sleep(SETTLE_AFTER + Duration::from_millis(500)).await;
        assert_eq!(s.typed(command), "", "nothing is typed into {command}");
    }
}

/// Pi asks no trust question, so it gets its prompt without any trust record.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pi_gets_its_first_prompt_without_a_trust_record() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.distrust();
    let out = s
        .ok(json!({"worktree": "b", "ai_cli": "pi", "prompt": PROMPT}))
        .await;
    assert_eq!(out["prompt_delivered"], json!(true), "{out}");
    s.settle_typed("pi", &format!("{PROMPT}\n")).await;
    assert_eq!(s.typed("pi"), format!("{PROMPT}\n"));
}

/// The prompt goes to the session's primary process, and readiness is judged on its output, even
/// when the user opens a shell in the new session and attaches it while the call waits (U237).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_first_prompt_goes_to_the_primary_process_even_with_a_shell_attached() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.state.set_first_prompt_bound(READY_BOUND);
    let before = s.session_ids();
    let addr = s.addr;
    let credential = full_view_credential(&s.state, sid(3));
    let call = tokio::spawn(async move {
        call_ok_terminal(
            addr,
            &credential,
            "create_session",
            json!({"worktree": "b", "ai_cli": "copilot", "prompt": PROMPT}),
        )
        .await
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    let id = loop {
        let new = s.session_ids().into_iter().find(|id| !before.contains(id));
        if let Some(id) = new.filter(|id| s.state.live_session(*id).is_some()) {
            break id;
        }
        assert!(Instant::now() < deadline, "the new session never went live");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let shell = micold_core::sessions::session::ShellInstanceId(1);
    s.state.open_shell(id, shell).unwrap();
    s.state
        .attach_process(
            id,
            micold_core::platform::protocol::messages::SessionProcess::Shell(shell),
        )
        .unwrap();
    let out = call.await.unwrap();
    assert_eq!(out["prompt_delivered"], json!(true), "{out}");
    s.settle_typed("copilot", &format!("{PROMPT}\n")).await;
    assert_eq!(s.typed("copilot"), format!("{PROMPT}\n"));
}

/// Every window's connection learns that a session an agent created has gone live, so a window
/// already viewing it builds its stream then (U238).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_connection_hears_that_an_agent_created_session_went_live() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let mut started = s.state.subscribe_session_started();
    let out = s.ok(json!({"worktree": "b", "ai_cli": "copilot"})).await;
    let id = Sandbox::created(&out);
    let heard = tokio::time::timeout(Duration::from_secs(2), started.recv())
        .await
        .expect("announced")
        .unwrap();
    assert_eq!(heard, id);
}

/// A Pi session whose `session_start` never reaches the service is still ready once its output
/// settles, rather than waiting out the bound (U239).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pi_without_its_event_is_ready_once_its_output_settles() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    install_cli(s.bin.path(), "pi", true);
    s.set_pi_delay(30.0);
    s.state.set_first_prompt_bound(READY_BOUND);
    let out = s
        .ok(json!({"worktree": "b", "ai_cli": "pi", "prompt": PROMPT}))
        .await;
    assert_eq!(out["prompt_delivered"], json!(true), "{out}");
    s.settle_typed("pi", &format!("{PROMPT}\n")).await;
    assert_eq!(s.typed("pi"), format!("{PROMPT}\n"));
}

/// Feature 551 (FR-009, FR-013): a session the tool creates is never given an origin, and no input
/// names one: an origin is only what the session's provider reports.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_created_session_has_no_origin_and_no_input_names_one() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let error = s
        .err(json!({"worktree": "default", "ai_cli": "copilot", "origin": sid(1).0.to_string()}))
        .await;
    assert_eq!(error["category"], "invalid_input", "{error}");

    let out = s
        .ok(json!({"worktree": "default", "ai_cli": "copilot"}))
        .await;
    let id = Sandbox::created(&out);
    assert!(out.get("origin").is_none(), "{out}");
    let summary = session_in(&s.state.catalog_snapshot(), id)
        .cloned()
        .unwrap();
    assert_eq!(summary.origin, None);
}

/// Spec 2414 (A3, FR-001, FR-003): a session the tool creates is stored as a worker at the depth
/// of its location (here `b`, under the caller's worktree), whatever `role` and `depth` the call
/// carries.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_created_session_is_stored_as_a_worker_at_its_locations_depth() {
    use micold_core::workspaces::depth::{Depth, Standing};
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let in_root = Sandbox::created(
        &s.ok(json!({"worktree": "default", "ai_cli": "copilot", "role": "coordinator"}))
            .await,
    );
    let in_b = Sandbox::created(
        &s.ok(json!({"worktree": "b", "ai_cli": "claude_code", "depth": 9}))
            .await,
    );
    let stored = s.state.session_standings(s.project.path());
    assert_eq!(stored.get(&in_root), Some(&Standing::worker(Depth(0))));
    // The caller's own worktree is a child of `default` and the parent of every other one, so
    // `b` is at depth 2.
    assert_eq!(stored.get(&in_b), Some(&Standing::worker(Depth(2))));
}

/// Spec 2414 (FR-002, FR-003): a caller stored as a coordinator still creates workers, in a new
/// worktree and in a session, at the depth of the location.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_coordinator_caller_creates_workers() {
    use micold_core::workspaces::depth::{Depth, Standing};
    let _guard = ENV.lock().await;
    let s = Sandbox::with_coordinator_caller().await;
    assert_eq!(
        s.state
            .session_standings(s.project.path())
            .get(&sid(3))
            .map(|x| serde_json::to_value(x).unwrap()),
        Some(json!({"role": "coordinator", "depth": 1}))
    );
    let wt = s
        .worktree_ok(
            sid(3),
            json!({"branch": "made", "name": "made", "role": "coordinator"}),
        )
        .await;
    assert_eq!(wt["ref"], "made", "{wt}");
    let made = s.state.worktree_standings(s.project.path());
    assert_eq!(
        made.get("made"),
        Some(&Standing::worker(Depth(2))),
        "{made:?}"
    );
    let created = Sandbox::created(
        &s.ok(json!({"worktree": "b", "ai_cli": "claude_code"}))
            .await,
    );
    let stored = s.state.session_standings(s.project.path());
    assert_eq!(
        stored.get(&created),
        Some(&Standing::worker(Depth(2))),
        "{stored:?}"
    );
}

/// Feature 551 (FR-013): `get_session` and `list_sessions` rows carry `origin` and `origin_state`
/// for a session with a recorded origin and omit both for a top-level one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn session_rows_carry_the_origin_of_a_child_and_omit_it_otherwise() {
    let _guard = ENV.lock().await;
    let s = Sandbox::with_child().await;
    let caller = sid(3).0.to_string();
    let child = sid(4).0.to_string();
    let got = s.call("get_session", json!({"session": child})).await["structuredContent"].clone();
    assert_eq!(got["origin"], json!(caller), "{got}");
    assert_eq!(got["origin_state"], json!("known"), "{got}");

    let listed = s.call("list_sessions", json!({})).await["structuredContent"]["sessions"].clone();
    let row = |id: &str| {
        listed
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["ref"] == json!(id))
            .cloned()
            .expect("listed")
    };
    assert_eq!(row(&child)["origin"], json!(caller));
    let me = row(&caller);
    assert!(
        me.get("origin").is_none() && me.get("origin_state").is_none(),
        "{me}"
    );
}

/// #2479: a session the startup sweep left down says why in `list_sessions` and `get_session`; a
/// session with no recorded skip carries no `resume` field.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn session_rows_say_why_the_startup_sweep_left_a_session_down() {
    let _guard = ENV.lock().await;
    let s = Sandbox::with_child().await;
    let (caller, child) = (sid(3), sid(4));
    s.state.note_resume_skip(child, "no conversation to resume");

    let got = s
        .call("get_session", json!({"session": child.0.to_string()}))
        .await["structuredContent"]
        .clone();
    assert_eq!(
        got["resume"],
        json!("skipped: no conversation to resume"),
        "{got}"
    );
    let listed = s.call("list_sessions", json!({})).await["structuredContent"]["sessions"].clone();
    let rows = listed.as_array().unwrap();
    let row = |id: SessionId| rows.iter().find(|r| r["ref"] == json!(id.0.to_string()));
    assert_eq!(
        row(child).expect("listed")["resume"],
        json!("skipped: no conversation to resume")
    );
    assert!(row(caller).expect("listed").get("resume").is_none());
}

// --- Feature 776, US2: `create_worktree` defines the session at start (FR-006) -------------------

impl Sandbox {
    /// `create_worktree` as the caller, `Ok` payload.
    async fn worktree_ok(&self, caller: SessionId, args: Value) -> Value {
        call_ok_terminal(
            self.addr,
            &full_view_credential(&self.state, caller),
            "create_worktree",
            args,
        )
        .await
    }

    async fn worktree_err(&self, args: Value) -> Value {
        call_err_terminal(
            self.addr,
            &full_view_credential(&self.state, sid(3)),
            "create_worktree",
            args,
        )
        .await
    }

    /// The worktree directories on disk under the managed root.
    fn worktree_dirs(&self) -> Vec<String> {
        let mut names: Vec<String> =
            std::fs::read_dir(self.project.path().join(".claude/worktrees"))
                .unwrap()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
        names.sort();
        names
    }
}

/// US2 s2: a call with an AI CLI and a prompt creates the worktree and its one session, the session
/// runs in the new worktree and the reply names it, as `create_session` does.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn create_worktree_with_a_definition_creates_the_worktree_and_its_session() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.state.set_first_prompt_bound(READY_BOUND);
    let out = s
        .worktree_ok(
            sid(3),
            json!({"branch": "feat-x", "ai_cli": "copilot", "prompt": PROMPT}),
        )
        .await;
    assert_eq!(out["ref"], "feat-x", "the worktree row: {out}");
    assert_eq!(out["prompt_delivered"], json!(true), "{out}");
    assert!(out["lifecycle"].is_string(), "{out}");
    let id = Sandbox::created(&out);
    let summary = session_in(&s.state.catalog_snapshot(), id)
        .cloned()
        .unwrap();
    assert_eq!(summary.worktree_dir.as_deref(), Some("feat-x"));
    assert_eq!(summary.provider, AiCli::Copilot);
    s.settle_typed("copilot", &format!("{PROMPT}\n")).await;
    assert_eq!(s.typed("copilot"), format!("{PROMPT}\n"));
}

/// A prompt alone takes the user's default CLI; the derived form takes a definition too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_prompt_alone_takes_the_default_cli() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.state.set_default_ai_cli(AiCli::Copilot).unwrap();
    s.state.set_first_prompt_bound(READY_BOUND);
    let out = s
        .worktree_ok(
            sid(3),
            json!({"name": "dark mode", "type": "feat", "prompt": PROMPT}),
        )
        .await;
    let id = Sandbox::created(&out);
    let summary = session_in(&s.state.catalog_snapshot(), id)
        .cloned()
        .unwrap();
    assert_eq!(summary.provider, AiCli::Copilot, "{out}");
    assert_eq!(summary.worktree_dir.as_deref(), out["directory"].as_str());
}

/// US2 s5: without a definition the reply has no session fields and `create_session` then works.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn create_worktree_without_a_definition_has_no_session_and_create_session_then_works() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let out = s.worktree_ok(sid(3), json!({"branch": "feat-y"})).await;
    for key in ["session", "lifecycle", "prompt_delivered"] {
        assert_eq!(out.get(key), None, "{key} is absent: {out}");
    }
    let created = s
        .ok(json!({"worktree": "feat-y", "ai_cli": "claude_code"}))
        .await;
    let id = Sandbox::created(&created);
    assert_eq!(
        session_in(&s.state.catalog_snapshot(), id)
            .and_then(|s| s.worktree_dir.clone())
            .as_deref(),
        Some("feat-y")
    );
}

/// US2 s4: a CLI that is not available creates nothing: no worktree, no session.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_missing_cli_creates_no_worktree_and_no_session() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    std::fs::remove_file(s.bin.path().join("pi")).unwrap();
    let (sessions, dirs) = (s.session_ids(), s.worktree_dirs());
    let error = s
        .worktree_err(json!({"branch": "feat-z", "ai_cli": "pi", "prompt": PROMPT}))
        .await;
    assert_eq!(error["category"], "service_error", "{error}");
    assert_eq!(s.session_ids(), sessions, "no session record");
    assert_eq!(s.worktree_dirs(), dirs, "no worktree");
}

/// A caller running in the project root (Default) may create a worktree with a definition: the
/// session runs in the new worktree, never in the root (constitution III, research R6).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_default_caller_creates_the_worktree_and_its_session_in_it() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.state.set_first_prompt_bound(READY_BOUND);
    let plain = s.worktree_ok(sid(1), json!({"branch": "feat-p"})).await;
    assert_eq!(plain.get("session"), None, "{plain}");
    let out = s
        .worktree_ok(sid(1), json!({"branch": "feat-q", "ai_cli": "claude_code"}))
        .await;
    let id = Sandbox::created(&out);
    let summary = session_in(&s.state.catalog_snapshot(), id)
        .cloned()
        .unwrap();
    assert_eq!(summary.worktree_dir.as_deref(), Some("feat-q"));
}

// --- Feature 1945, US4: the parent link is recorded before the session starts (FR-009) ------------

/// A create with a session records the explicit parent link, and the worktree's own session runs
/// only after it (the link is in the catalog when `create_worktree` replies, with the session).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_create_with_a_session_records_the_parent_link() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.state.set_first_prompt_bound(READY_BOUND);
    let out = s
        .worktree_ok(
            sid(3),
            json!({"branch": "feat-l", "ai_cli": "copilot", "parent": "default"}),
        )
        .await;
    assert_eq!(out["parent"], "default", "{out}");
    let views = s.state.worktree_parent_views(s.project.path());
    let view = views.get("feat-l").expect("the link is recorded");
    assert_eq!(view.name, "default");
}

/// A create that fails before the worktree exists records no link and mints no id.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_create_that_fails_before_the_worktree_exists_records_no_link() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    std::fs::remove_file(s.bin.path().join("pi")).unwrap();
    let error = s
        .worktree_err(json!({
            "branch": "feat-n", "ai_cli": "pi", "prompt": PROMPT, "parent": "default"
        }))
        .await;
    assert_eq!(error["category"], "service_error", "{error}");
    assert!(!s
        .state
        .worktree_parent_views(s.project.path())
        .contains_key("feat-n"));
    assert!(!s
        .state
        .worktree_ids(s.project.path())
        .contains_key("feat-n"));
}

/// A parent link that cannot be written is reported naming the worktree, which stays without a
/// session: the agent never starts in a worktree without its link.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_link_that_cannot_be_written_names_the_worktree_and_starts_no_session() {
    let _guard = ENV.lock().await;
    let s = Sandbox::with_unwritable_links().await;
    let sessions = s.session_ids();
    let error = s
        .worktree_err(json!({
            "branch": "feat-u", "ai_cli": "copilot", "prompt": PROMPT, "parent": "default"
        }))
        .await;
    assert_eq!(error["category"], "service_error", "{error}");
    let message = error["message"].as_str().unwrap_or_default();
    assert!(message.contains("\"feat-u\""), "{error}");
    assert!(
        message.contains("parent link could not be recorded"),
        "{error}"
    );
    assert!(message.contains("read-only data directory"), "{error}");
    assert!(s.worktree_dirs().contains(&"feat-u".to_string()));
    assert_eq!(s.session_ids(), sessions, "no session started");
}

/// SC-004, US4.1: at the instant the new session's CLI starts, its parent link is already
/// recorded. The store is slow to save the link and the stand-in reads what was saved as its first
/// act, so a link recorded after the spawn would not be there yet.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_link_is_recorded_before_the_new_sessions_cli_starts() {
    let _guard = ENV.lock().await;
    let s = Sandbox::with_slow_links().await;
    s.state.set_first_prompt_bound(READY_BOUND);
    s.worktree_ok(
        sid(3),
        json!({"branch": "feat-s", "ai_cli": "copilot", "parent": "default"}),
    )
    .await;
    s.launched("copilot", 1).await;
    // The catalog holds links of its own before the create; the one this create records is the
    // last write, so what the CLI saw must be the final count.
    let seen = std::fs::read_to_string(s.bin.path().join("copilot.seen")).unwrap();
    let saved = std::fs::read_to_string(s.bin.path().join("links.saved")).unwrap();
    assert_eq!(seen, saved, "the CLI started before its link was saved");
    assert!(s
        .state
        .worktree_parent_views(s.project.path())
        .contains_key("feat-s"));
}

/// Spec 1945 D2: `default` is the project folder's name in every tool, so a worktree cannot take
/// it, by branch or by `name`; nothing is created and the message names the reservation.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_worktree_named_default_is_refused_naming_the_reservation() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let dirs = s.worktree_dirs();
    for args in [
        json!({"branch": "default"}),
        json!({"branch": "feat-d", "name": "default"}),
        json!({"branch": "feat-d", "name": "default", "ai_cli": "copilot"}),
    ] {
        let error = s.worktree_err(args.clone()).await;
        assert_eq!(error["category"], "invalid_input", "{args}: {error}");
        let message = error["message"].as_str().unwrap_or_default();
        assert!(message.contains("is reserved"), "{args}: {error}");
        assert!(message.contains("project folder"), "{args}: {error}");
    }
    assert_eq!(s.worktree_dirs(), dirs, "nothing created");
    assert_eq!(s.launches("copilot"), 0);
}

/// A create with no parent still retires a stale id and link under a reused directory name: the
/// new worktree is a different one, whatever the previous holder of the name was (spec 1857).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_create_without_a_parent_retires_the_stale_id_of_a_reused_name() {
    use micold_core::workspaces::naming::DerivedNames;
    use micold_core::workspaces::worktree::CreateMode;
    use micold_core::workspaces::worktree_parent::ParentChoice;
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let project = s.project.path();
    let placed = |choice| s.state.place_worktree(project, Some(choice)).unwrap();
    s.state
        .record_worktree_parent(project, "feat-r", placed(ParentChoice::Default).as_ref());
    s.state.record_worktree_parent(
        project,
        "feat-kid",
        placed(ParentChoice::Worktree("feat-r".into())).as_ref(),
    );
    let stale = s.state.worktree_ids(project)["feat-r"];
    let (_session, _typed, _setup) = micold_daemon::workspaces::ops::create_worktree_with_session(
        &s.state,
        project.to_path_buf(),
        DerivedNames {
            dir_name: "feat-r".into(),
            branch: "feat-r".into(),
        },
        CreateMode::NewBranch,
        None,
        micold_daemon::workspaces::ops::StartDefinition {
            cli: AiCli::Copilot,
            prompt: None,
            parent: None,
            parameters: None,
        },
    )
    .await
    .unwrap_or_else(|e| panic!("create failed: {e:?}"));
    assert_ne!(s.state.worktree_ids(project)["feat-r"], stale);
    assert!(
        !s.state
            .worktree_parent_views(project)
            .contains_key("feat-r"),
        "the stale link is gone"
    );
}

/// A create with no session and no parent (the app's and the runs' path) also retires the stale id
/// and link of a reused name, and a failing link write does not fail it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unparented_create_retires_the_stale_id_and_survives_a_failed_write() {
    use micold_core::workspaces::naming::DerivedNames;
    use micold_core::workspaces::worktree::CreateMode;
    use micold_core::workspaces::worktree_parent::ParentChoice;
    let _guard = ENV.lock().await;
    for refuse in [false, true] {
        let s = if refuse {
            Sandbox::with_unwritable_links().await
        } else {
            Sandbox::new().await
        };
        let project = s.project.path();
        let name = if refuse { "feat-w2" } else { "feat-w" };
        if !refuse {
            let placed = s
                .state
                .place_worktree(project, Some(ParentChoice::Default))
                .unwrap();
            s.state
                .record_worktree_parent(project, name, placed.as_ref());
        }
        let stale = s.state.worktree_ids(project).get(name).copied();
        micold_daemon::workspaces::ops::create_unparented_worktree(
            &s.state,
            project.to_path_buf(),
            DerivedNames {
                dir_name: name.into(),
                branch: name.into(),
            },
            CreateMode::NewBranch,
            None,
        )
        .await
        .unwrap_or_else(|e| panic!("create failed: {e:?}"));
        let now = s.state.worktree_ids(project).get(name).copied();
        assert!(now.is_some() && now != stale, "{name}: id not renewed");
        assert!(!s.state.worktree_parent_views(project).contains_key(name));
    }
}

/// A create with a session and no parent goes on when the record cannot be written.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_no_parent_create_with_a_session_survives_a_failed_link_write() {
    use micold_core::workspaces::naming::DerivedNames;
    use micold_core::workspaces::worktree::CreateMode;
    let _guard = ENV.lock().await;
    let s = Sandbox::with_unwritable_links().await;
    let (_session, _typed, _setup) = micold_daemon::workspaces::ops::create_worktree_with_session(
        &s.state,
        s.project.path().to_path_buf(),
        DerivedNames {
            dir_name: "feat-x".into(),
            branch: "feat-x".into(),
        },
        CreateMode::NewBranch,
        None,
        micold_daemon::workspaces::ops::StartDefinition {
            cli: AiCli::Copilot,
            prompt: None,
            parent: None,
            parameters: None,
        },
    )
    .await
    .unwrap_or_else(|e| panic!("create failed: {e:?}"));
}

/// BUG-2222: the project token a work order holds for a location's sessions (#2126 M6).
mod project_token {
    use super::*;
    use micold_core::access::scoped_credential::SecretToken;
    use micold_core::coordination::work_order::{HandedToken, TaskId};
    use micold_daemon::access::task_tokens::TASK_SOCK_ENV;
    use micold_daemon::coordination::work_orders::location_cwd;

    impl Sandbox {
        /// The orchestrator's `location` order for worktree `dir`: the project's token (`None`: the
        /// project has none mapped), as a create or a prompt from the web client holds it.
        fn hold_token(&self, dir: &str, token: Option<&str>) -> TaskId {
            self.hold_token_of(dir, "remote:github.com/o/r", token)
        }

        /// [`Self::hold_token`] for a task of `project`.
        fn hold_token_of(&self, dir: &str, project: &str, token: Option<&str>) -> TaskId {
            let task = TaskId::for_location(&format!("p#{dir}"));
            let handed = token.map(|v| HandedToken::new("probe", SecretToken::new(v)));
            let cwd = location_cwd(self.project.path(), dir);
            self.state
                .begin_location_task(99, &task, project, handed.as_ref(), &[], &[], None, &cwd)
                .unwrap();
            task
        }

        /// The token a session in worktree `dir` gets: what the task socket in its environment
        /// serves (its `gh` shim and git credential helper ask it), `None` with no socket.
        fn token_in(&self, dir: &str) -> Option<String> {
            let env = self
                .state
                .shell_env_for(&location_cwd(self.project.path(), dir));
            let sock = env.into_iter().find(|(k, _)| k == TASK_SOCK_ENV)?.1;
            micold_core::access::socket_peers::register(std::process::id(), Path::new(&sock));
            Some(
                match micold_daemon::access::task_tokens::ask(Path::new(&sock)) {
                    Ok(token) => token.expose().to_owned(),
                    Err(why) => format!("refused: {why}"),
                },
            )
        }
    }

    /// The fake GitHub serving the project's issues, with the project's remote pointing at it.
    fn on_fake_github(
        s: &Sandbox,
    ) -> (
        tempfile::TempDir,
        micold_e2e::trackers::fake_github::Running,
    ) {
        git(
            s.project.path(),
            &[
                "remote",
                "add",
                "origin",
                "https://github.com/octo/repo.git",
            ],
        );
        let repos = tempfile::tempdir().unwrap();
        let fake = micold_e2e::trackers::fake_github::start(repos.path(), false);
        s.state.set_github_api(fake.base.clone());
        (repos, fake)
    }

    /// A session an agent starts with `create_session`, or with `create_worktree` together with
    /// its worktree, gets the project's token its own location holds: before the fix it got
    /// none, so its `gh` was signed out and its git had no credential.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_session_an_agent_starts_gets_the_project_token_of_the_agents_location() {
        let _guard = ENV.lock().await;
        let s = Sandbox::new().await;
        s.hold_token("caller", Some("fake-good-agent"));
        s.ok(json!({"worktree": "b", "ai_cli": "claude_code"}))
            .await;
        assert_eq!(s.token_in("b").as_deref(), Some("fake-good-agent"));
        let row = s
            .call(
                "create_worktree",
                json!({"branch": "feat-t", "ai_cli": "claude_code"}),
            )
            .await;
        assert_eq!(row["isError"], json!(false), "{row}");
        assert_eq!(s.token_in("feat-t").as_deref(), Some("fake-good-agent"));
    }

    /// BUG-2626: a session resumed in a worktree after a daemon restart, when only the project's
    /// default location was handed its task back, still gets the project's token: before the fix
    /// its environment had no task socket, so its `gh` and git had no credential.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_session_resumed_in_a_worktree_gets_its_projects_token() {
        let _guard = ENV.lock().await;
        let s = Sandbox::new().await;
        s.hold_token("", Some("fake-good-root"));
        assert_eq!(s.token_in("seeded"), None, "nothing shared yet");
        s.state
            .start_session(sid(1), micold_core::sessions::terminal::LaunchMode::Resume)
            .unwrap();
        assert_eq!(s.token_in("seeded").as_deref(), Some("fake-good-root"));
    }

    /// BUG-2626: a start that is not a resume gets no share: a fresh start in a worktree with no
    /// task of its own does not take the project's, which no agent shared there.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_fresh_start_with_no_order_gets_no_share() {
        let _guard = ENV.lock().await;
        let s = Sandbox::new().await;
        s.hold_token("", Some("fake-good-root"));
        s.state
            .start_session(sid(1), micold_core::sessions::terminal::LaunchMode::Fresh)
            .unwrap();
        assert_eq!(s.token_in("seeded"), None);
    }

    /// BUG-2626: a child an agent in a worktree other than the project's default started gets, when
    /// resumed after a daemon restart, the task of that worktree (recorded when it was shared),
    /// not the project's default location's.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_child_of_a_non_default_parent_gets_the_parents_token_after_a_restart() {
        let _guard = ENV.lock().await;
        let s = Sandbox::new().await;
        let parent = s.hold_token("caller", Some("fake-good-parent"));
        s.hold_token("", Some("fake-good-root"));
        let out = s
            .ok(json!({"worktree": "b", "ai_cli": "claude_code"}))
            .await;
        let child = Sandbox::created(&out);
        assert_eq!(s.token_in("b").as_deref(), Some("fake-good-parent"));
        // The restart: the child's process and every task in memory are gone, and the
        // orchestrator's re-hold brings back the locations it ordered, not the child's.
        s.state.stop_session(child);
        s.state.end_task(&parent);
        s.hold_token("caller", Some("fake-good-parent"));
        assert_eq!(s.token_in("b"), None, "the restart dropped the share");
        s.state
            .start_session(child, micold_core::sessions::terminal::LaunchMode::Resume)
            .unwrap();
        assert_eq!(s.token_in("b").as_deref(), Some("fake-good-parent"));
    }

    /// The token is the caller's own location's, never one held for another location.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_token_held_only_for_another_location_does_not_reach_an_agents_session() {
        let _guard = ENV.lock().await;
        let s = Sandbox::new().await;
        s.hold_token("seeded", Some("fake-good-other"));
        s.ok(json!({"worktree": "b", "ai_cli": "claude_code"}))
            .await;
        assert_eq!(s.token_in("b"), None);
    }

    /// `create_worktree` with `github_issue` reads the issue with the caller's project token,
    /// not with the daemon's own `gh` (signed out on an orchestrator's daemon).
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_github_issue_read_uses_the_project_token_of_the_agents_location() {
        let _guard = ENV.lock().await;
        let s = Sandbox::new().await;
        let (_repos, fake) = on_fake_github(&s);
        s.hold_token("caller", Some("fake-good-issue"));
        let row = s
            .call("create_worktree", json!({"github_issue": 7, "type": "fix"}))
            .await;
        assert_eq!(row["isError"], json!(false), "{row}");
        assert_eq!(
            row["structuredContent"]["branch"], "fix/7_slow-start",
            "{row}"
        );
        let reads: Vec<String> = fake
            .requests()
            .into_iter()
            .filter(|r| r.path == "/graphql")
            .map(|r| r.authorization)
            .collect();
        assert!(!reads.is_empty(), "the issue was not read from GitHub");
        assert!(
            reads.iter().all(|a| a == "Bearer fake-good-issue"),
            "read with another credential: {reads:?}"
        );
    }

    /// Review A F4: a location whose project has no token mapped reads with the daemon's own
    /// `gh`, as before the fix; signed out, as on an orchestrator's daemon, the message names the
    /// project and says to map a token.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn an_issue_read_with_no_project_token_falls_back_to_the_daemons_gh() {
        let _guard = ENV.lock().await;
        let s = Sandbox::new().await;
        let (_repos, fake) = on_fake_github(&s);
        let asked = signed_out_gh(&s);
        s.hold_token("caller", None);
        let row = s
            .call("create_worktree", json!({"github_issue": 7, "type": "fix"}))
            .await;
        assert_eq!(row["isError"], json!(true), "{row}");
        assert!(asked.exists(), "the daemon's own gh was not asked: {row}");
        assert!(
            error_message(&row).contains(&format!("for project {}; map a token", identity(&s))),
            "{row}"
        );
        assert!(
            fake.requests().is_empty(),
            "GitHub was asked without a token"
        );
    }

    /// Review A F6: the token of a project that is not on github.com never goes to GitHub's API.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_token_of_a_project_off_github_com_is_not_sent_to_github() {
        let _guard = ENV.lock().await;
        let s = Sandbox::new().await;
        let (_repos, fake) = on_fake_github(&s);
        let _asked = signed_out_gh(&s);
        s.hold_token_of(
            "caller",
            "remote:ghe.example.com/o/r",
            Some("fake-good-ghe"),
        );
        let row = s
            .call("create_worktree", json!({"github_issue": 7, "type": "fix"}))
            .await;
        assert!(
            fake.requests()
                .iter()
                .all(|r| r.authorization != "Bearer fake-good-ghe"),
            "the GHE token went to GitHub: {row}"
        );
    }
}

/// A signed-out `gh` as the daemon's own, as on an orchestrator's daemon since #2126 M6; the path
/// returned exists once it was run.
fn signed_out_gh(s: &Sandbox) -> PathBuf {
    let asked = s.bin.path().join("gh.asked");
    let gh = s.bin.path().join("gh");
    std::fs::write(
        &gh,
        format!(
            "#!/bin/sh\ntouch '{}'\necho 'To get started with GitHub CLI, please run:  gh auth login' >&2\nexit 4\n",
            asked.display()
        ),
    )
    .unwrap();
    let mut mode = std::fs::metadata(&gh).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut mode, 0o755);
    std::fs::set_permissions(&gh, mode).unwrap();
    asked
}

/// The error message of a tool call's reply, empty when it has none.
fn error_message(row: &serde_json::Value) -> &str {
    row["structuredContent"]["error"]["message"]
        .as_str()
        .unwrap_or_default()
}

/// The identity of the sandbox's project.
fn identity(s: &Sandbox) -> String {
    s.state.catalog_snapshot().projects[0]
        .identity
        .as_str()
        .to_owned()
}

/// Review A F10 (BUG-2222): a caller whose location holds no task was handed no token to miss, so
/// even on an orchestrator's daemon it gets `gh`'s own words.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_linked_daemon_keeps_gh_s_own_message_for_a_caller_with_no_task() {
    let _guard = ENV.lock().await;
    let s = Sandbox::build_over(false, Links::Linked).await;
    git(
        s.project.path(),
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/octo/repo.git",
        ],
    );
    signed_out_gh(&s);
    let row = s
        .call("create_worktree", json!({"github_issue": 7, "type": "fix"}))
        .await;
    let message = error_message(&row);
    assert!(message.contains("gh auth login"), "{row}");
    assert!(!message.contains("no GitHub token reached"), "{row}");
}
