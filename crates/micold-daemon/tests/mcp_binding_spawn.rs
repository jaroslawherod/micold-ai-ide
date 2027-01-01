//! Feature 034 (contracts/binding.md §4–§6; US1 scenarios 1, 4, 5; A1, A4, A5, U59–U70): what a
//! session is actually started with.
//!
//! Stand-in `claude`, `copilot` and `pi` on `PATH` record their arguments, and the test reads that
//! record — then uses the binding file it names to call the tool server exactly as the CLI would.

// The owner-only check reads Unix modes, and the user's configuration is redirected through
// `HOME`/`XDG_DATA_HOME`, which the Windows known folders ignore.
// unix-only: the stand-in CLIs are `#!/bin/sh` scripts (Windows port is a recorded follow-up).
#![cfg(unix)]

#[path = "support/conn.rs"]
mod conn;
#[path = "support/mcp.rs"]
mod mcp_support;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mcp_support::*;
use micold_core::platform::mcp::binding::BindingNotice;
use micold_core::platform::mcp::command::{AGENT_TEXT, BINDING_VAR};
use micold_core::platform::settings::{JsonFileSettingsStore, Settings, SettingsStore};
use micold_core::sessions::auto_compact::COMPACTION_VARS;
use micold_core::sessions::session::{AiCli, Session, SessionId, SessionLifecycle, TerminalMode};
use micold_core::sessions::terminal::LaunchMode;
use micold_daemon::platform::state::DaemonState;
use serde_json::{json, Value};

/// The tests change process-wide variables (`PATH`, `HOME`, …); one at a time.
static ENV: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Every variable a test changes, restored on drop.
struct Env {
    saved: Vec<(&'static str, Option<OsString>)>,
}

impl Env {
    fn set(vars: &[(&'static str, Option<OsString>)]) -> Self {
        let saved = vars
            .iter()
            .map(|(name, value)| {
                let previous = std::env::var_os(name);
                match value {
                    Some(value) => std::env::set_var(name, value),
                    None => std::env::remove_var(name),
                }
                (*name, previous)
            })
            .collect();
        Self { saved }
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        for (name, previous) in self.saved.drain(..) {
            match previous {
                Some(value) => std::env::set_var(name, value),
                None => std::env::remove_var(name),
            }
        }
    }
}

/// A sandbox: stand-in CLIs on `PATH`, a fake home holding the user's configuration, a project
/// repository with worktree `b`, and a store directory for the binding files.
struct Sandbox {
    _env: Env,
    bin: tempfile::TempDir,
    home: tempfile::TempDir,
    project: tempfile::TempDir,
    store: tempfile::TempDir,
}

impl Sandbox {
    fn new() -> Self {
        log();
        let bin = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        for cli in [AiCli::ClaudeCode, AiCli::Copilot, AiCli::Pi] {
            install_recording_cli(bin.path(), cli.provider().command());
        }
        init_repo(project.path());
        add_worktree(project.path(), "b");
        let mut path = vec![bin.path().to_path_buf()];
        path.extend(
            std::env::var_os("PATH")
                .iter()
                .flat_map(std::env::split_paths),
        );
        let mut vars = vec![
            ("PATH", Some(std::env::join_paths(path).unwrap())),
            ("HOME", Some(home.path().into())),
            (
                "XDG_DATA_HOME",
                Some(home.path().join(".local/share").into()),
            ),
            ("CLAUDE_CONFIG_DIR", None),
            ("COPILOT_HOME", None),
            ("COPILOT_CUSTOM_INSTRUCTIONS_DIRS", None),
            (BINDING_VAR, None),
            ("PI_CODING_AGENT_DIR", Some(home.path().join(".pi").into())),
        ];
        vars.extend(COMPACTION_VARS.map(|name| (name, None)));
        Self {
            _env: Env::set(&vars),
            bin,
            home,
            project,
            store,
        }
    }

    fn repo(&self) -> &Path {
        self.project.path()
    }

    fn binding_dir(&self) -> PathBuf {
        self.store.path().join("mcp")
    }

    fn state(&self, sessions: Vec<Session>) -> Arc<DaemonState> {
        let state = state_over(
            vec![(self.repo().to_path_buf(), true, sessions)],
            self.store.path(),
        );
        state
    }

    /// The `n`th launch of `cli`, as its arguments.
    async fn launch(&self, cli: AiCli, n: usize) -> Vec<String> {
        let record = self
            .bin
            .path()
            .join(format!("{}.launches", cli.provider().command()));
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(line) = std::fs::read_to_string(&record)
                .ok()
                .and_then(|body| body.lines().nth(n).map(str::to_string))
            {
                return line
                    .split('\t')
                    .map(|arg| arg.replace('\u{1f}', "\n"))
                    .collect();
            }
            assert!(
                Instant::now() < deadline,
                "launch {n} never reached {cli:?}"
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }
}

impl Sandbox {
    /// What the `n`th launch of `cli` found: `MICOLD_TOOLS_BINDING`,
    /// `COPILOT_CUSTOM_INSTRUCTIONS_DIRS` and the program that `micold` names.
    async fn launched_env(&self, cli: AiCli, n: usize) -> [String; 3] {
        let line = self.env_line(cli, n).await;
        line[..3].to_vec().try_into().unwrap()
    }

    /// The compaction variables the `n`th launch of `cli` had, each as `NAME=value`.
    async fn compaction(&self, cli: AiCli, n: usize) -> Vec<String> {
        let mut line = self.env_line(cli, n).await.split_off(3);
        line.retain(|var| !var.is_empty());
        line
    }

    async fn env_line(&self, cli: AiCli, n: usize) -> Vec<String> {
        self.launch(cli, n).await;
        let file = format!("{}.env", cli.provider().command());
        let body = std::fs::read_to_string(self.bin.path().join(file)).unwrap();
        let line = body.lines().nth(n).unwrap();
        line.split('\t').map(Into::into).collect()
    }

    /// Where the daemon writes the `micold` command.
    fn command(&self) -> PathBuf {
        self.home
            .path()
            .join(".local/share/micold-ai-ide/bin/micold")
    }
}

/// A CLI that appends its arguments, tab separated, to `<bin>/<command>.launches`, then waits on
/// its terminal so it is still a live session when the record is read. A line break within an
/// argument is recorded as US (0x1f), so a launch is one line. Before that it appends what it finds
/// in its environment ([`Sandbox::launched_env`], [`Sandbox::compaction`]) to `<bin>/<command>.env`.
fn install_recording_cli(bin: &Path, command: &str) {
    let path = bin.join(command);
    // `NAME=value` when it is set, also to nothing; else empty.
    let compaction = COMPACTION_VARS.map(|name| format!("\"${{{name}+{name}=${name}}}\""));
    std::fs::write(
        &path,
        format!(
            "#!/bin/sh\nIFS=\"$(printf '\\t')\"\n\
             printf '%s\\t%s\\t%s\\t%s\\t%s\\t%s\\t%s\\n' \"$MICOLD_TOOLS_BINDING\" \
             \"$COPILOT_CUSTOM_INSTRUCTIONS_DIRS\" \"$(command -v micold)\" {} >> '{}'\n\
             line=$(printf '%s' \"$*\" | tr '\\n' '\\037')\n\
             printf '%s\\n' \"$line\" >> '{}'\ncat > /dev/null\n",
            compaction.join(" "),
            bin.join(format!("{command}.env")).display(),
            bin.join(format!("{command}.launches")).display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn kill(state: &DaemonState, id: SessionId) {
    if let Some(session) = state.primary_pty(id) {
        let _ = session.kill();
    }
}

/// The skip lines logged for `id`.
fn skip_lines(id: SessionId) -> Vec<String> {
    log_lines_for(id)
        .into_iter()
        .filter(|line| line.contains("no tool server"))
        .collect()
}

/// The URL and bearer credential a binding file names.
fn binding_of(file: &Path) -> (String, String) {
    let doc: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    let entry = &doc["mcpServers"]["micold"];
    let bearer = entry["headers"]["Authorization"]
        .as_str()
        .unwrap()
        .strip_prefix("Bearer ")
        .unwrap()
        .to_string();
    (entry["url"].as_str().unwrap().to_string(), bearer)
}

fn claude(n: u128, worktree: Option<&str>) -> Session {
    session(sid(n), worktree, TerminalMode::AiCli, AiCli::ClaudeCode)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_claude_session_is_bound_and_answers_whoami_with_its_own_credential() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let state = sandbox.state(vec![claude(1, None), claude(3, Some("b"))]);
    let addr = serve_tool_server(&state, sandbox.binding_dir()).await;

    state.start_session(sid(3), LaunchMode::Fresh).unwrap();
    let args = sandbox.launch(AiCli::ClaudeCode, 0).await;
    kill(&state, sid(3));

    let file = sandbox.binding_dir().join(format!("{}.json", sid(3).0));
    let file_arg = file.display().to_string();
    assert_eq!(
        args[args.len() - 5..],
        [
            "--mcp-config",
            file_arg.as_str(),
            "--allowedTools",
            "mcp__micold",
            "Bash(micold:*)"
        ],
        "the binding comes last: {args:?}"
    );
    assert_eq!(args[..2], ["--session-id", sid(3).0.to_string().as_str()]);
    assert_eq!(
        std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        std::fs::metadata(sandbox.binding_dir())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );

    let (url, bearer) = binding_of(&file);
    assert_eq!(url, format!("http://{addr}/mcp"));
    let list = json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}).to_string();
    let (status, body) = post_mcp(addr, Some(&bearer), &list).await;
    assert_eq!(status, 200);
    let tools: Value = serde_json::from_str(&body).unwrap();
    let mut names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    names.sort_unstable();
    let mut expected = [
        "whoami",
        "list_worktrees",
        "list_branches",
        "list_sessions",
        "get_session",
        "list_resumable_sessions",
        "read_session_output",
        "neighbourhood",
        "start_capacity",
        "create_worktree",
        "rename_worktree",
        "delete_worktree",
        "adopt_worktree",
        "create_session",
        "start_session",
        "stop_session",
        "interrupt_session",
        "send_session_input",
        "report_review_comment",
        "send_parent_input",
        "delete_session",
        // The messaging tools (#2778 M3): offered to every session, served by the orchestrator.
        "ask_coordinator",
        "report_done",
        "read_inbox",
        "answer_question",
        "escalate_question",
        "close_unit",
        "enqueue_task",
        "list_queue",
        "get_worker_diagnostics",
        "list_worker_settings",
        "propose_worker_setting",
        "withdraw_worker_proposal",
        "start_task",
        "reorder_task",
        "set_task_after",
        "cancel_task",
        "hold_task",
        "resume_task",
        "run_task_first",
        "clear_task_first",
        "record_plan",
        "report_not_ready",
        "report_hand_off",
        "report_plan_invalid",
        "report_pr",
        "watch_pr",
        "list_prs",
        "get_pr",
        "list_issues",
        "get_issue",
        "create_issue",
        "comment_on_issue",
    ];
    expected.sort_unstable();
    assert_eq!(names, expected, "tools/list names the full catalog");
    let who = call_ok(addr, &bearer, "whoami", json!({})).await;
    assert_eq!(who["session"], sid(3).0.to_string());
    assert_eq!(who["worktree"], "b");
    assert!(skip_lines(sid(3)).is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_service_keeps_binding_files_under_its_own_data_directory() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let dir = micold_daemon::platform::mcp::server::default_binding_dir();
    assert!(
        dir.starts_with(sandbox.home.path()),
        "under the data directory: {dir:?}"
    );
    assert_eq!(dir.file_name().unwrap(), "mcp");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_copilot_session_ends_with_the_additional_mcp_config_arguments() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let state = sandbox.state(vec![session(
        sid(2),
        None,
        TerminalMode::AiCli,
        AiCli::Copilot,
    )]);
    let addr = serve_tool_server(&state, sandbox.binding_dir()).await;

    state.start_session(sid(2), LaunchMode::Fresh).unwrap();
    let args = sandbox.launch(AiCli::Copilot, 0).await;
    kill(&state, sid(2));

    let file = sandbox.binding_dir().join(format!("{}.json", sid(2).0));
    let file_arg = format!("@{}", file.display());
    assert_eq!(
        args[args.len() - 6..],
        [
            "--additional-mcp-config",
            file_arg.as_str(),
            "--allow-tool",
            "micold",
            "--allow-tool",
            "shell(micold:*)"
        ]
    );
    let (_, bearer) = binding_of(&file);
    let who = call_ok(addr, &bearer, "whoami", json!({})).await;
    assert_eq!(who["ai_cli"], "copilot");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_pi_session_spawns_without_a_tool_server_argument_and_with_one_skip_line() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let pi = sid(0x34_0005);
    let state = sandbox.state(vec![session(pi, None, TerminalMode::AiCli, AiCli::Pi)]);
    serve_tool_server(&state, sandbox.binding_dir()).await;

    state.start_session(pi, LaunchMode::Fresh).unwrap();
    let args = sandbox.launch(AiCli::Pi, 0).await;
    kill(&state, pi);

    assert_eq!(args[..2], ["--session-id", pi.0.to_string().as_str()]);
    // Only the activity component follows: nothing about a tool server.
    assert!(args.len() == 4 && args[2] == "-e", "{args:?}");
    // #2630 U5: the session says why it has no tools, not only the log.
    assert!(
        matches!(
            state.binding_notice(pi),
            Some(BindingNotice::Unsupported { ref reason }) if reason == "Pi has no MCP support"
        ),
        "{:?}",
        state.binding_notice(pi)
    );
    let lines = skip_lines(pi);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("INFO") && lines[0].contains("no tool server: Pi has no MCP support"),
        "{lines:?}"
    );
    assert!(!sandbox
        .binding_dir()
        .join(format!("{}.json", pi.0))
        .exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bound_spawns_leave_every_user_configuration_file_byte_identical() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let home = sandbox.home.path();
    let other = r#"{"mcpServers":{"other":{"type":"http","url":"http://127.0.0.1:1/mcp"}}}"#;
    let fixtures: Vec<PathBuf> = vec![
        home.join(".claude.json"),
        home.join(".claude/settings.json"),
        sandbox.repo().join(".mcp.json"),
        home.join(".copilot/mcp-config.json"),
    ];
    for file in &fixtures {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, other).unwrap();
    }
    let before: BTreeMap<PathBuf, Vec<u8>> = fixtures
        .iter()
        .map(|f| (f.clone(), std::fs::read(f).unwrap()))
        .collect();

    let ids: Vec<(SessionId, AiCli)> = (0..20u128)
        .map(|n| {
            let cli = if n % 2 == 0 {
                AiCli::ClaudeCode
            } else {
                AiCli::Copilot
            };
            (sid(0x34_0100 + n), cli)
        })
        .collect();
    let state = sandbox.state(
        ids.iter()
            .map(|(id, cli)| session(*id, None, TerminalMode::AiCli, *cli))
            .collect(),
    );
    serve_tool_server(&state, sandbox.binding_dir()).await;
    for (n, (id, cli)) in ids.iter().enumerate() {
        state
            .start_session_gated(
                *id,
                LaunchMode::Fresh,
                micold_core::sessions::occupancy::Additional::Yes,
            )
            .unwrap();
        let args = sandbox.launch(*cli, n / 2).await;
        kill(&state, *id);
        assert!(
            args.iter()
                .any(|a| a == "--mcp-config" || a == "--additional-mcp-config"),
            "spawn {n} was bound: {args:?}"
        );
    }

    for (file, bytes) in before {
        assert_eq!(std::fs::read(&file).unwrap(), bytes, "{file:?} changed");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bound_spawns_create_no_user_configuration_file_that_was_absent() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let home = sandbox.home.path();
    let absent = [
        home.join(".claude.json"),
        home.join(".claude/settings.json"),
        sandbox.repo().join(".mcp.json"),
        home.join(".copilot/mcp-config.json"),
    ];
    let claude = sid(0x34_0200);
    let copilot = sid(0x34_0201);
    let state = sandbox.state(vec![
        session(claude, None, TerminalMode::AiCli, AiCli::ClaudeCode),
        session(copilot, None, TerminalMode::AiCli, AiCli::Copilot),
    ]);
    serve_tool_server(&state, sandbox.binding_dir()).await;
    for (id, cli) in [(claude, AiCli::ClaudeCode), (copilot, AiCli::Copilot)] {
        state
            .start_session_gated(
                id,
                LaunchMode::Fresh,
                micold_core::sessions::occupancy::Additional::Yes,
            )
            .unwrap();
        let args = sandbox.launch(cli, 0).await;
        kill(&state, id);
        assert!(
            args.iter()
                .any(|a| a == "--mcp-config" || a == "--additional-mcp-config"),
            "{cli:?} was bound: {args:?}"
        );
    }

    for file in absent {
        assert!(!file.exists(), "{file:?} was created");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_name_collision_spawns_unbound_and_logs_the_colliding_file() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let taken = sandbox.home.path().join(".claude.json");
    std::fs::write(&taken, r#"{"mcpServers":{"micold":{"command":"mine"}}}"#).unwrap();
    let id = sid(0x34_0063);
    let state = sandbox.state(vec![claude(0x34_0063, None)]);
    serve_tool_server(&state, sandbox.binding_dir()).await;

    state.start_session(id, LaunchMode::Fresh).unwrap();
    let args = sandbox.launch(AiCli::ClaudeCode, 0).await;
    kill(&state, id);

    assert_eq!(args, ["--session-id", id.0.to_string().as_str()]);
    let lines = skip_lines(id);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let expected = format!(
        "no tool server: a server named \"micold\" is already configured in {}",
        taken.display()
    );
    assert!(lines[0].contains(&expected), "{lines:?}");
    // #2630 U5 (FR-010): the app shows the same reason, naming the file.
    assert_eq!(
        state.binding_notice(id),
        Some(BindingNotice::NameTaken {
            file: taken.display().to_string()
        })
    );
}

/// Turns the environment-include script on, with `text` as its content.
fn include_script(sandbox: &Sandbox, text: &str) {
    let script = sandbox.home.path().join("env-include.sh");
    std::fs::write(&script, text).unwrap();
    JsonFileSettingsStore::at(sandbox.store.path().join("settings.json"))
        .save(&Settings {
            env_include_enabled: true,
            env_include_script_path: script.to_string_lossy().into_owned(),
            ..Settings::default()
        })
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_collision_in_the_copilot_home_the_session_environment_sets_is_found() {
    // The environment-include script relocates Copilot's store for this session only; the
    // service's own environment does not name it, so only the session's view finds the collision.
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let relocated = sandbox.home.path().join("relocated-copilot");
    std::fs::create_dir_all(&relocated).unwrap();
    let taken = relocated.join("mcp-config.json");
    std::fs::write(&taken, r#"{"mcpServers":{"micold":{"command":"mine"}}}"#).unwrap();
    include_script(
        &sandbox,
        &format!("export COPILOT_HOME='{}'\n", relocated.display()),
    );
    let id = sid(0x34_0064);
    let state = sandbox.state(vec![session(id, None, TerminalMode::AiCli, AiCli::Copilot)]);
    serve_tool_server(&state, sandbox.binding_dir()).await;

    state.start_session(id, LaunchMode::Fresh).unwrap();
    let args = sandbox.launch(AiCli::Copilot, 0).await;
    kill(&state, id);

    assert!(
        !args.iter().any(|a| a == "--additional-mcp-config"),
        "{args:?}"
    );
    let lines = skip_lines(id);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains(&taken.display().to_string()), "{lines:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_crash_respawn_reuses_the_credential_and_rewrites_the_file() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x34_0064);
    let state = sandbox.state(vec![claude(0x34_0064, None)]);
    let addr = serve_tool_server(&state, sandbox.binding_dir()).await;
    let file = sandbox.binding_dir().join(format!("{}.json", id.0));

    state.start_session(id, LaunchMode::Fresh).unwrap();
    sandbox.launch(AiCli::ClaudeCode, 0).await;
    let (_, first) = binding_of(&file);
    std::fs::remove_file(&file).unwrap();

    // The CLI dies under it; supervision respawns it (`Restarting`).
    let pty = state.primary_pty(id).unwrap();
    pty.kill().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while pty.is_alive() {
        assert!(Instant::now() < deadline, "the stand-in never exited");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    state.supervise_exited_sessions();
    let args = sandbox.launch(AiCli::ClaudeCode, 1).await;
    kill(&state, id);

    assert_eq!(args[..2], ["--resume", id.0.to_string().as_str()]);
    assert_eq!(args[args.len() - 5], "--mcp-config");
    assert!(file.exists(), "the respawn rewrote the binding file");
    let (_, second) = binding_of(&file);
    assert_eq!(second, first, "the same credential");
    let session = state
        .catalog_snapshot()
        .projects
        .remove(0)
        .sessions
        .into_iter()
        .find(|s| s.id == id)
        .unwrap();
    assert!(
        matches!(
            session.lifecycle,
            micold_core::platform::protocol::messages::WireLifecycle::Restarting { .. }
        ),
        "{:?}",
        session.lifecycle
    );
    let who = call_ok(addr, &second, "whoami", json!({})).await;
    assert_eq!(who["session"], id.0.to_string());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_started_after_a_service_restart_gets_a_new_credential() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x34_0066);
    let file = sandbox.binding_dir().join(format!("{}.json", id.0));

    let before = sandbox.state(vec![claude(0x34_0066, None)]);
    serve_tool_server(&before, sandbox.binding_dir()).await;
    before.start_session(id, LaunchMode::Fresh).unwrap();
    sandbox.launch(AiCli::ClaudeCode, 0).await;
    kill(&before, id);
    let (_, old) = binding_of(&file);

    let mut interrupted = claude(0x34_0066, None);
    interrupted.lifecycle = SessionLifecycle::InterruptedResumable;
    let after = sandbox.state(vec![interrupted]);
    let addr = serve_tool_server(&after, sandbox.binding_dir()).await;
    after.start_session(id, LaunchMode::Fresh).unwrap();
    sandbox.launch(AiCli::ClaudeCode, 1).await;
    kill(&after, id);
    let (_, new) = binding_of(&file);

    assert_ne!(new, old);
    let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    assert_eq!(post_mcp(addr, Some(&old), ping).await.0, 401);
    assert_eq!(post_mcp(addr, Some(&new), ping).await.0, 200);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_regular_terminal_session_gets_no_binding_and_no_log_line() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x34_0067);
    let state = sandbox.state(vec![session(
        id,
        None,
        TerminalMode::Regular,
        AiCli::ClaudeCode,
    )]);
    serve_tool_server(&state, sandbox.binding_dir()).await;

    state.start_session(id, LaunchMode::Fresh).unwrap();
    kill(&state, id);

    assert!(!sandbox
        .binding_dir()
        .join(format!("{}.json", id.0))
        .exists());
    assert!(skip_lines(id).is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_a_tool_server_a_session_starts_unbound_and_says_so_once() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x34_0068);
    let state = sandbox.state(vec![claude(0x34_0068, None)]);

    state.start_session(id, LaunchMode::Fresh).unwrap();
    let args = sandbox.launch(AiCli::ClaudeCode, 0).await;
    kill(&state, id);

    assert_eq!(args, ["--session-id", id.0.to_string().as_str()]);
    let lines = skip_lines(id);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("no tool server: tool server unavailable"),
        "{lines:?}"
    );
    assert_eq!(
        state.binding_notice(id),
        Some(BindingNotice::ServerUnavailable)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unwritable_binding_starts_the_session_unbound_and_says_so_once() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x34_0069);
    let state = sandbox.state(vec![claude(0x34_0069, None)]);
    // A regular file where the binding directory's parent should be: nothing can be created in it.
    let blocker = sandbox.store.path().join("blocker");
    std::fs::write(&blocker, b"").unwrap();
    serve_tool_server(&state, blocker.join("mcp")).await;

    state.start_session(id, LaunchMode::Fresh).unwrap();
    let args = sandbox.launch(AiCli::ClaudeCode, 0).await;
    kill(&state, id);

    assert_eq!(args, ["--session-id", id.0.to_string().as_str()]);
    let lines = skip_lines(id);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("no tool server: could not write the binding: "),
        "{lines:?}"
    );
    assert!(
        matches!(
            state.binding_notice(id),
            Some(BindingNotice::WriteFailed { .. })
        ),
        "{:?}",
        state.binding_notice(id)
    );
}

/// Kill `id`'s process and let supervision respawn it (`Restarting`), returning once it has exited.
async fn crash(state: &DaemonState, id: SessionId) {
    let pty = state.primary_pty(id).unwrap();
    pty.kill().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while pty.is_alive() {
        assert!(Instant::now() < deadline, "the stand-in never exited");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    state.supervise_exited_sessions();
}

/// The user quits the CLI (Ctrl-D ends the stand-in's `cat` with status 0): a clean exit, so the
/// session stops rather than being respawned, and the next start is a new one.
async fn quit(state: &DaemonState, id: SessionId) {
    let pty = state.primary_pty(id).unwrap();
    pty.write_input(b"\x04").unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while pty.is_alive() {
        assert!(Instant::now() < deadline, "the stand-in never exited");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    state.supervise_exited_sessions();
}

/// U222 (FR-004). The reverse: a session started unbound does not gain the tools because it crashed
/// once the tool server runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_crash_respawn_stays_unbound_once_the_tool_server_runs() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x34_0075);
    let state = sandbox.state(vec![claude(0x34_0075, None)]);
    state.start_session(id, LaunchMode::Fresh).unwrap();
    sandbox.launch(AiCli::ClaudeCode, 0).await;
    serve_tool_server(&state, sandbox.binding_dir()).await;
    crash(&state, id).await;
    let args = sandbox.launch(AiCli::ClaudeCode, 1).await;
    kill(&state, id);

    assert_eq!(
        args,
        ["--resume", id.0.to_string().as_str()],
        "a session started unbound stays unbound across a crash"
    );
    // #2630 U7 (US3 AS3): the notice says why it stays unbound.
    assert_eq!(
        state.binding_notice(id),
        Some(BindingNotice::UnboundAtStart)
    );
}

/// #2630 U6 (FR-010, US3 AS4): a fully bound start clears the notice an unbound one left, and the
/// session's summary carries it while it is there.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bound_start_clears_the_notice_an_unbound_one_left() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x34_0076);
    let state = sandbox.state(vec![claude(0x34_0076, None)]);
    state.start_session(id, LaunchMode::Fresh).unwrap();
    sandbox.launch(AiCli::ClaudeCode, 0).await;
    assert_eq!(
        state.binding_notice(id),
        Some(BindingNotice::ServerUnavailable)
    );
    let summary = |state: &DaemonState| {
        state
            .catalog_snapshot()
            .projects
            .into_iter()
            .flat_map(|p| p.sessions)
            .find(|s| s.id == id)
            .and_then(|s| s.binding_notice)
    };
    assert_eq!(summary(&state), Some(BindingNotice::ServerUnavailable));
    quit(&state, id).await;

    serve_tool_server(&state, sandbox.binding_dir()).await;
    state.start_session(id, LaunchMode::Fresh).unwrap();
    sandbox.launch(AiCli::ClaudeCode, 1).await;
    assert_eq!(
        state.binding_notice(id),
        None,
        "a fully bound start clears it"
    );
    assert_eq!(summary(&state), None);
    quit(&state, id).await;
}

/// #2630 U7 (FR-012): the server's delete route removes a session through `remove_session`, which
/// drops the notice too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn removing_a_session_drops_its_binding_notice() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x34_0077);
    let state = sandbox.state(vec![claude(0x34_0077, None)]);
    state.start_session(id, LaunchMode::Fresh).unwrap();
    sandbox.launch(AiCli::ClaudeCode, 0).await;
    assert_eq!(
        state.binding_notice(id),
        Some(BindingNotice::ServerUnavailable)
    );
    for pty in state.remove_session(id) {
        let _ = pty.kill();
    }
    assert_eq!(
        state.binding_notice(id),
        None,
        "a removed session leaves no notice"
    );
}

/// #2630 U7 (FR-012): the exited-session sweep that drops a session whose CLI quit drops its notice.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_the_exit_sweep_drops_leaves_no_binding_notice() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x34_0078);
    let state = sandbox.state(vec![claude(0x34_0078, None)]);
    state.start_session(id, LaunchMode::Fresh).unwrap();
    sandbox.launch(AiCli::ClaudeCode, 0).await;
    assert_eq!(
        state.binding_notice(id),
        Some(BindingNotice::ServerUnavailable)
    );
    quit(&state, id).await;
    assert_eq!(
        state.binding_notice(id),
        None,
        "the sweep that drops a quit session drops its notice"
    );
}

// --- #2894: the role prompt of a coordinator or worker session ---

/// A session with `standing`, which the role prompt reads.
fn with_standing(
    mut session: Session,
    standing: micold_core::workspaces::depth::Standing,
) -> Session {
    session.standing = Some(standing);
    session
}

/// A project extension that replaces the template with one line, so the recorded launch is one
/// line and the test can find it.
fn write_role_file(dir: &Path, file: &str, text: &str) {
    let dir = dir.join(".micold/prompts");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(file),
        format!("<!-- micold: replace -->\n{text}\n"),
    )
    .unwrap();
}

/// The text after `--append-system-prompt` in a launch's arguments, without what the agent of a
/// bound session is told of the `micold` command at its end (#3180).
fn role_prompt_of(args: &[String]) -> Option<&str> {
    let text = system_prompt_of(args)?;
    match text.strip_suffix(AGENT_TEXT) {
        Some("") => None,
        Some(role) => role.strip_suffix("\n\n"),
        None => Some(text),
    }
}

/// The whole text after `--append-system-prompt`.
fn system_prompt_of(args: &[String]) -> Option<&str> {
    let at = args.iter().position(|a| a == "--append-system-prompt")?;
    args.get(at + 1).map(String::as_str)
}

fn coordinator_standing() -> micold_core::workspaces::depth::Standing {
    micold_core::workspaces::depth::Standing::coordinator_area()
}

fn worker_standing() -> micold_core::workspaces::depth::Standing {
    micold_core::workspaces::depth::Standing::worker(micold_core::workspaces::depth::Depth(1))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_coordinator_session_starts_with_its_role_prompt_before_the_binding() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x0028_9401);
    write_role_file(sandbox.repo(), "coordinator.md", "COORDINATOR ROLE");
    let state = sandbox.state(vec![with_standing(
        claude(0x0028_9401, None),
        coordinator_standing(),
    )]);
    serve_tool_server(&state, sandbox.binding_dir()).await;
    // #3141: a launch is noted when somebody collects token use.
    let (token_use, _taps) = micold_daemon::sessions::token_use::collector::Handle::spied();
    state.use_token_use(token_use);

    state.start_session(id, LaunchMode::Fresh).unwrap();
    let args = sandbox.launch(AiCli::ClaudeCode, 0).await;
    kill(&state, id);

    assert_eq!(role_prompt_of(&args), Some("COORDINATOR ROLE"), "{args:?}");
    // #3141: the launch note counts what was passed, no more and no less.
    let note = state
        .launch_note(id)
        .expect("a launch of Claude Code is noted");
    let noted: u64 = note.pieces.iter().map(|piece| piece.bytes).sum();
    let passed = system_prompt_of(&args).expect("a system prompt");
    assert!(passed.starts_with("COORDINATOR ROLE"), "{passed}");
    assert_eq!(noted, passed.len() as u64);
    assert_eq!(note.role, "coordinator");
    assert!(!note.tools.is_empty());
    let flag = args
        .iter()
        .position(|a| a == "--append-system-prompt")
        .unwrap();
    let binding = args.iter().position(|a| a == "--mcp-config").unwrap();
    assert!(flag < binding, "the binding stays last: {args:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_resumed_coordinator_session_carries_the_role_prompt_again() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x0028_9402);
    write_role_file(sandbox.repo(), "coordinator.md", "COORDINATOR ROLE");
    let state = sandbox.state(vec![with_standing(
        claude(0x0028_9402, None),
        coordinator_standing(),
    )]);
    serve_tool_server(&state, sandbox.binding_dir()).await;

    state.start_session(id, LaunchMode::Resume).unwrap();
    let args = sandbox.launch(AiCli::ClaudeCode, 0).await;
    kill(&state, id);

    assert_eq!(args[..2], ["--resume", id.0.to_string().as_str()]);
    assert_eq!(role_prompt_of(&args), Some("COORDINATOR ROLE"), "{args:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_crash_respawn_of_a_coordinator_carries_the_role_prompt_once() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x0028_9403);
    write_role_file(sandbox.repo(), "coordinator.md", "COORDINATOR ROLE");
    let state = sandbox.state(vec![with_standing(
        claude(0x0028_9403, None),
        coordinator_standing(),
    )]);
    serve_tool_server(&state, sandbox.binding_dir()).await;

    state.start_session(id, LaunchMode::Fresh).unwrap();
    assert!(role_prompt_of(&sandbox.launch(AiCli::ClaudeCode, 0).await).is_some());
    crash(&state, id).await;
    let args = sandbox.launch(AiCli::ClaudeCode, 1).await;
    kill(&state, id);

    assert_eq!(args[..2], ["--resume", id.0.to_string().as_str()]);
    assert_eq!(role_prompt_of(&args), Some("COORDINATOR ROLE"), "{args:?}");
    assert_eq!(
        args.iter()
            .filter(|a| *a == "--append-system-prompt")
            .count(),
        1,
        "{args:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_worker_session_of_a_task_gets_the_worker_prompt_on_start_resume_and_respawn() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x0028_9404);
    write_role_file(sandbox.repo(), "worker.md", "WORKER ROLE");
    let state = sandbox.state(vec![with_standing(
        claude(0x0028_9404, None),
        worker_standing(),
    )]);
    serve_tool_server(&state, sandbox.binding_dir()).await;
    state
        .begin_session_task(
            &micold_core::coordination::work_order::TaskId::generate(),
            "p",
            None,
            &[],
            &[],
            None,
            sandbox.repo(),
        )
        .unwrap();

    state.start_session(id, LaunchMode::Fresh).unwrap();
    let fresh = sandbox.launch(AiCli::ClaudeCode, 0).await;
    crash(&state, id).await;
    let respawn = sandbox.launch(AiCli::ClaudeCode, 1).await;
    kill(&state, id);

    assert_eq!(role_prompt_of(&fresh), Some("WORKER ROLE"), "{fresh:?}");
    assert_eq!(role_prompt_of(&respawn), Some("WORKER ROLE"), "{respawn:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_shipped_template_is_the_role_prompt_without_a_project_file() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x0028_9405);
    let state = sandbox.state(vec![with_standing(
        claude(0x0028_9405, None),
        coordinator_standing(),
    )]);
    serve_tool_server(&state, sandbox.binding_dir()).await;

    state.start_session(id, LaunchMode::Fresh).unwrap();
    let args = sandbox.launch(AiCli::ClaudeCode, 0).await;
    kill(&state, id);

    // The stand-in records its arguments one line each, so only the first line is compared.
    let first = micold_core::coordination::role_prompt::COORDINATOR_TEMPLATE
        .lines()
        .next()
        .unwrap();
    let role = args
        .iter()
        .find(|a| a.starts_with(first))
        .expect("the template is passed");
    assert!(role.starts_with("# Your role: coordinator"), "{role}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_with_no_role_gets_no_role_prompt() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    write_role_file(sandbox.repo(), "worker.md", "WORKER ROLE");
    // A user's own session (a worker standing, but no task) and a CLI with no system-prompt flag.
    let state = sandbox.state(vec![
        with_standing(claude(0x0028_9406, Some("b")), worker_standing()),
        with_standing(
            session(sid(0x0028_9407), None, TerminalMode::AiCli, AiCli::Copilot),
            coordinator_standing(),
        ),
    ]);
    serve_tool_server(&state, sandbox.binding_dir()).await;

    state
        .start_session(sid(0x0028_9406), LaunchMode::Fresh)
        .unwrap();
    let plain = sandbox.launch(AiCli::ClaudeCode, 0).await;
    state
        .start_session(sid(0x0028_9407), LaunchMode::Fresh)
        .unwrap();
    let copilot = sandbox.launch(AiCli::Copilot, 0).await;
    kill(&state, sid(0x0028_9406));
    kill(&state, sid(0x0028_9407));

    assert_eq!(role_prompt_of(&plain), None, "{plain:?}");
    assert_eq!(role_prompt_of(&copilot), None, "{copilot:?}");
}

// --- #3229: the auto-compact setting of a coordinator session ---

const DEFAULT_WINDOW: &str = "CLAUDE_CODE_AUTO_COMPACT_WINDOW=180000";

fn coordinator(n: u128) -> Session {
    with_standing(claude(n, None), coordinator_standing())
}

/// US1.1 to US1.3 (FR-004, FR-007): with nothing configured, with and without a configuration.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_coordinator_in_a_terminal_has_the_default_window_at_every_launch() {
    let _guard = ENV.lock().await;
    for configured in [false, true] {
        let sandbox = Sandbox::new();
        let id = sid(0x3229_0001);
        let state = sandbox.state(vec![coordinator(0x3229_0001)]);
        if configured {
            state.set_config(host_config(""));
        }
        let had = compaction_at_every_launch(&sandbox, &state, AiCli::ClaudeCode, id, 0).await;
        for (launch, had) in had.iter().enumerate() {
            assert_eq!(
                *had,
                [DEFAULT_WINDOW],
                "launch {launch}, configured: {configured}"
            );
        }
    }
}

/// What `id` finds at a fresh start, at the respawn after a crash and at a resume. The `first` launch
/// of `cli` is the fresh start: the sessions of a sandbox share the record.
async fn compaction_at_every_launch(
    sandbox: &Sandbox,
    state: &DaemonState,
    cli: AiCli,
    id: SessionId,
    first: usize,
) -> [Vec<String>; 3] {
    state.start_session(id, LaunchMode::Fresh).unwrap();
    let fresh = sandbox.compaction(cli, first).await;
    // The crash first: a run that began as a resume is not respawned without its conversation.
    crash(state, id).await;
    let respawn = sandbox.compaction(cli, first + 1).await;
    quit(state, id).await;
    state.start_session(id, LaunchMode::Resume).unwrap();
    let resumed = sandbox.compaction(cli, first + 2).await;
    // Not `kill`: a killed session counts as running, and refuses another in its worktree.
    quit(state, id).await;
    [fresh, respawn, resumed]
}

/// US2.1 to US2.3 (FR-002, FR-003): each mode of `[session.coordinator_auto_compact]`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_coordinator_is_started_with_what_its_table_says() {
    let _guard = ENV.lock().await;
    for (table, expected) in [
        (
            "window_tokens = 250000",
            vec!["CLAUDE_CODE_AUTO_COMPACT_WINDOW=250000"],
        ),
        ("mode = \"off\"", vec!["DISABLE_AUTO_COMPACT=1"]),
        ("mode = \"default\"", vec![]),
    ] {
        let sandbox = Sandbox::new();
        let id = sid(0x3229_0002);
        let state = sandbox.state(vec![coordinator(0x3229_0002)]);
        state.set_config(host_config(&format!(
            "[session.coordinator_auto_compact]\n{table}\n"
        )));
        let had = compaction_at_every_launch(&sandbox, &state, AiCli::ClaudeCode, id, 0).await;
        for (launch, had) in had.iter().enumerate() {
            assert_eq!(*had, expected, "{table}, launch {launch}");
        }
    }
}

/// US2.6 (FR-010): a compaction variable of the user's is the only one, also when this setting would
/// add one of another name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_compaction_variable_of_the_user_reaches_a_coordinator_alone() {
    let _guard = ENV.lock().await;
    for (config, users) in [
        (
            "[[ai.cli]]\nid = \"claude_code\"\nenv = { CLAUDE_AUTOCOMPACT_PCT_OVERRIDE = \"70\" }\n",
            "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE=70",
        ),
        (
            "[session]\nenv_allowlist = [\"DISABLE_AUTO_COMPACT\"]\n",
            "DISABLE_AUTO_COMPACT=0",
        ),
    ] {
        let sandbox = Sandbox::new();
        let _own = Env::set(&[("DISABLE_AUTO_COMPACT", Some("0".into()))]);
        let id = sid(0x3229_0003);
        let state = sandbox.state(vec![coordinator(0x3229_0003)]);
        state.set_config(host_config(config));
        let had = compaction_at_every_launch(&sandbox, &state, AiCli::ClaudeCode, id, 0).await;
        for (launch, had) in had.iter().enumerate() {
            assert_eq!(*had, [users], "launch {launch}");
        }
    }
}

/// US2.6 (FR-010): a compaction variable from the environment-include script counts too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_compaction_variable_of_the_environment_include_script_reaches_a_coordinator_alone() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    include_script(&sandbox, "export CLAUDE_AUTOCOMPACT_PCT_OVERRIDE=70\n");
    let id = sid(0x3229_0008);
    let state = sandbox.state(vec![coordinator(0x3229_0008)]);
    let had = compaction_at_every_launch(&sandbox, &state, AiCli::ClaudeCode, id, 0).await;
    for (launch, had) in had.iter().enumerate() {
        assert_eq!(
            *had,
            ["CLAUDE_AUTOCOMPACT_PCT_OVERRIDE=70"],
            "launch {launch}"
        );
    }
}

/// #3252: `[session.env]` and `[session.secret_env]` reach a session at every launch, over the
/// daemon's own variables, the environment-include script's and `[[ai.cli]].env`; a compaction
/// variable there is the user's own, so the coordinator's setting stays out.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_variable_of_the_session_tables_reaches_a_session_over_the_weaker_sources() {
    let _guard = ENV.lock().await;
    for table in ["env", "secret_env"] {
        let sandbox = Sandbox::new();
        let _own = Env::set(&[("DISABLE_AUTO_COMPACT", Some("0".into()))]);
        include_script(&sandbox, "export CLAUDE_AUTOCOMPACT_PCT_OVERRIDE=70\n");
        let value = |name: &str, value: &str| {
            if table == "env" {
                return format!("{name} = \"{value}\"\n");
            }
            let file = sandbox.store.path().join(name);
            std::fs::write(&file, format!("{value}\n")).unwrap();
            format!("{name} = '{}'\n", file.display())
        };
        let config = format!(
            "[[ai.cli]]\nid = \"claude_code\"\nenv = {{ CLAUDE_AUTOCOMPACT_PCT_OVERRIDE = \"60\" }}\n\
             [session]\nenv_allowlist = [\"DISABLE_AUTO_COMPACT\"]\n[session.{table}]\n{}{}",
            value("CLAUDE_AUTOCOMPACT_PCT_OVERRIDE", "50"),
            value("DISABLE_AUTO_COMPACT", "1"),
        );
        let id = sid(0x3252_0001);
        let state = sandbox.state(vec![coordinator(0x3252_0001)]);
        state.set_config(host_config(&config));
        let had = compaction_at_every_launch(&sandbox, &state, AiCli::ClaudeCode, id, 0).await;
        for (launch, had) in had.iter().enumerate() {
            assert_eq!(
                *had,
                [
                    "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE=50",
                    "DISABLE_AUTO_COMPACT=1"
                ],
                "{table}, launch {launch}"
            );
        }
    }
}

/// US2.5 (FR-008): a changed setting leaves the running coordinator alone and is in force at its next
/// launch.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_setting_reaches_a_coordinator_at_its_next_launch() {
    use micold_daemon::platform::config_watch::{ConfigRuntime, Outcome};
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x3229_0004);
    let file = sandbox.store.path().join("daemon.toml");
    let write = |table: &str| {
        let head = "schema = 1\n[daemon]\nname = \"d\"\nkind = \"kubernetes\"\n";
        let text = format!("{head}[session.coordinator_auto_compact]\n{table}\n");
        std::fs::write(&file, text).unwrap();
    };
    write("window_tokens = 250000");
    let config = Arc::new(ConfigRuntime::open(&file).unwrap());
    let state = sandbox.state(vec![coordinator(0x3229_0004)]);
    state.set_config(Arc::clone(&config));

    state.start_session(id, LaunchMode::Fresh).unwrap();
    let before = sandbox.compaction(AiCli::ClaudeCode, 0).await;
    let running = state.primary_pty(id).unwrap();
    write("window_tokens = 300000");
    assert_eq!(config.check(Instant::now()), Outcome::Applied);
    state.supervise_exited_sessions();
    let still = state.primary_pty(id).unwrap();
    assert!(Arc::ptr_eq(&running, &still) && still.is_alive());
    quit(&state, id).await;
    state.start_session(id, LaunchMode::Resume).unwrap();
    let after = sandbox.compaction(AiCli::ClaudeCode, 1).await;
    kill(&state, id);

    assert_eq!(before, ["CLAUDE_CODE_AUTO_COMPACT_WINDOW=250000"]);
    assert_eq!(after, ["CLAUDE_CODE_AUTO_COMPACT_WINDOW=300000"]);
}

/// Both tables, with `coordinator` in the coordinator's one.
fn both_tables(coordinator: &str) -> String {
    format!(
        "[session.worker_auto_compact]\nmode = \"on\"\nthreshold_pct = 70\n\
         [session.coordinator_auto_compact]\n{coordinator}\n"
    )
}

const WORKERS: [&str; 2] = [
    "CLAUDE_CODE_AUTO_COMPACT_WINDOW=400000",
    "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE=70",
];

/// A task whose folder is `cwd`.
fn begin_task(state: &DaemonState, cwd: &Path) {
    let task = micold_core::coordination::work_order::TaskId::generate();
    state
        .begin_session_task(&task, "p", None, &[], &[], None, cwd)
        .unwrap();
}

/// US3.1, US3.2 (FR-001, FR-009, SC-003): no mode of the coordinator's setting reaches a worker, a
/// session the user opened in a task's worktree, or an ordinary session. The first two have the
/// workers' setting, also at the respawn after a crash (#3251).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_coordinator_setting_reaches_no_other_session() {
    let _guard = ENV.lock().await;
    let cli = AiCli::ClaudeCode;
    for table in [
        "window_tokens = 250000",
        "mode = \"off\"",
        "mode = \"default\"",
    ] {
        let sandbox = Sandbox::new();
        let task = add_worktree(sandbox.repo(), "task");
        let (worker, users, ordinary) = (sid(0x3229_0005), sid(0x3229_0006), sid(0x3229_0007));
        let state = sandbox.state(vec![
            with_standing(claude(0x3229_0005, Some("task")), worker_standing()),
            claude(0x3229_0006, Some("task")),
            with_standing(claude(0x3229_0007, Some("b")), worker_standing()),
        ]);
        state.set_config(host_config(&both_tables(table)));
        begin_task(&state, &task);

        for (n, id) in [worker, users].into_iter().enumerate() {
            let had = compaction_at_every_launch(&sandbox, &state, cli, id, 3 * n).await;
            for (launch, had) in had.iter().enumerate() {
                assert_eq!(*had, WORKERS, "{table}, {id:?}, launch {launch}");
            }
        }
        let had = compaction_at_every_launch(&sandbox, &state, cli, ordinary, 6).await;
        assert_eq!(had, [const { Vec::<String>::new() }; 3], "{table}");
    }
}

/// #3251: each mode of `[session.worker_auto_compact]` holds at every start of a worker's CLI.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_worker_has_what_its_table_says_after_a_crash_too() {
    let _guard = ENV.lock().await;
    for (table, expected) in [
        ("mode = \"on\"\nthreshold_pct = 70", WORKERS.to_vec()),
        ("mode = \"off\"", vec!["DISABLE_AUTO_COMPACT=1"]),
        ("mode = \"default\"", vec![]),
    ] {
        let sandbox = Sandbox::new();
        let task = add_worktree(sandbox.repo(), "task");
        let id = sid(0x3251_0001);
        let state = sandbox.state(vec![with_standing(
            claude(0x3251_0001, Some("task")),
            worker_standing(),
        )]);
        state.set_config(host_config(&format!(
            "[session.worker_auto_compact]\n{table}\n"
        )));
        begin_task(&state, &task);

        let had = compaction_at_every_launch(&sandbox, &state, AiCli::ClaudeCode, id, 0).await;
        for (launch, had) in had.iter().enumerate() {
            assert_eq!(*had, expected, "{table}, launch {launch}");
        }
    }
}

/// US3.1 (FR-001): in a task's folder a coordinator still has its own setting, not the workers'.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_coordinator_in_a_task_worktree_has_its_own_setting_only() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x3229_0008);
    let state = sandbox.state(vec![coordinator(0x3229_0008)]);
    state.set_config(host_config(&both_tables("window_tokens = 250000")));
    begin_task(&state, sandbox.repo());

    let had = compaction_at_every_launch(&sandbox, &state, AiCli::ClaudeCode, id, 0).await;
    for had in had {
        assert_eq!(had, ["CLAUDE_CODE_AUTO_COMPACT_WINDOW=250000"]);
    }
}

/// US3.3 (FR-011): a CLI without a control starts as before.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_copilot_coordinator_starts_without_a_compaction_variable() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x3229_0009);
    let state = sandbox.state(vec![with_standing(
        session(id, None, TerminalMode::AiCli, AiCli::Copilot),
        coordinator_standing(),
    )]);
    state.set_config(host_config(&both_tables("window_tokens = 250000")));

    state.start_session(id, LaunchMode::Fresh).unwrap();
    let had = sandbox.compaction(AiCli::Copilot, 0).await;
    kill(&state, id);
    assert!(had.is_empty(), "{had:?}");
}

// --- #3072: whether a worker fixes failed checks without asking ---

/// The orchestrator hands the project's checkout an order with nothing but `auto_fix`; `None` is the
/// order of an orchestrator that knows no such value.
async fn order_with_rule(client: &mut conn::Client, repo: &Path, auto_fix: Option<bool>) {
    use futures_util::{SinkExt, StreamExt};
    use micold_core::coordination::work_order::{build_location_order, TaskId};
    use micold_core::platform::protocol::codec::Frame;
    use micold_core::platform::protocol::messages::{ClientMsg, DaemonMsg};
    use micold_core::workspaces::project_identity::ProjectIdentity;
    use micold_core::workspaces::project_registry::{ProjectEntry, ProjectTokenChoice};

    let entry = ProjectEntry::new(ProjectIdentity::new("remote:github.com/acme/app").unwrap());
    let task = TaskId::for_location("d1:p#");
    let built = build_location_order(&entry, &ProjectTokenChoice::None, task, "").unwrap();
    let mut order = built.order;
    order.auto_fix = auto_fix;
    let order = ClientMsg::WorkOrder {
        req: 1,
        project: repo.to_path_buf(),
        order: Box::new(order),
    };
    client.send(Frame::Control(order)).await.unwrap();
    let answered = async {
        loop {
            match client.next().await.expect("stream open").unwrap() {
                Frame::Control(DaemonMsg::OperationOk { req: 1, .. }) => return,
                Frame::Control(DaemonMsg::OperationError {
                    req: 1, message, ..
                }) => panic!("refused: {message}"),
                _ => {}
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(10), answered)
        .await
        .expect("the order is answered");
}

/// US4, contracts/daemon-order.md: an order with only the rule is held, without a git environment of
/// its own, and each launch has the rule of the latest order: a start, a respawn and a resume. An
/// order without the value takes it back to ON.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_launch_of_a_worker_has_the_rule_of_the_latest_order() {
    const FIXES: &str = "fix failed checks and merge conflicts of your pull request without asking";
    const WAITS: &str = "do not fix failed checks or merge conflicts";
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x0030_7201);
    let origin = "https://github.com/acme/app.git";
    git(sandbox.repo(), &["remote", "add", "origin", origin]);
    write_role_file(sandbox.repo(), "worker.md", "RULE {{fix_rule}}");
    let state = sandbox.state(vec![with_standing(
        claude(0x0030_7201, None),
        worker_standing(),
    )]);
    serve_tool_server(&state, sandbox.binding_dir()).await;
    let mut client = conn::connect(&state).await;
    let says = async |n: usize, rule: &str, other: &str| {
        let args = sandbox.launch(AiCli::ClaudeCode, n).await;
        let role = role_prompt_of(&args).expect("a role prompt");
        assert!(role.starts_with("RULE "), "launch {n}: {role}");
        assert!(
            role.contains(rule) && !role.contains(other),
            "launch {n}: {role}"
        );
    };

    order_with_rule(&mut client, sandbox.repo(), Some(false)).await;
    let env = state.shell_env_for(sandbox.repo());
    assert!(
        !env.iter().any(|(name, _)| name.starts_with("GIT_CONFIG")),
        "{env:?}"
    );
    state.start_session(id, LaunchMode::Fresh).unwrap();
    says(0, WAITS, FIXES).await;

    order_with_rule(&mut client, sandbox.repo(), Some(true)).await;
    crash(&state, id).await;
    says(1, FIXES, WAITS).await;

    quit(&state, id).await;
    order_with_rule(&mut client, sandbox.repo(), Some(false)).await;
    state.start_session(id, LaunchMode::Resume).unwrap();
    says(2, WAITS, FIXES).await;

    // Quit and resume, not a second crash: supervision does not respawn again this soon.
    quit(&state, id).await;
    order_with_rule(&mut client, sandbox.repo(), None).await;
    state.start_session(id, LaunchMode::Resume).unwrap();
    says(3, FIXES, WAITS).await;
    kill(&state, id);
}

/// The `permissions.allow` of the settings file a launch with `args` was given.
fn allowed_by_settings(args: &[String]) -> Value {
    let at = args.iter().position(|a| a == "--settings").unwrap();
    let file: Value = serde_json::from_slice(&std::fs::read(&args[at + 1]).unwrap()).unwrap();
    file["permissions"]["allow"].clone()
}

/// A work order for a new worktree with a Claude Code session in it.
async fn order_a_worker(client: &mut conn::Client, repo: &Path) {
    use futures_util::{SinkExt, StreamExt};
    use micold_core::coordination::work_order::{build_work_order, OrderRequest, TaskId};
    use micold_core::platform::protocol::codec::Frame;
    use micold_core::platform::protocol::messages::{ClientMsg, DaemonMsg, SessionDefinition};
    use micold_core::workspaces::project_identity::ProjectIdentity;
    use micold_core::workspaces::project_registry::{ProjectEntry, ProjectTokenChoice};

    let entry = ProjectEntry::new(ProjectIdentity::new("remote:github.com/acme/app").unwrap());
    let request = OrderRequest {
        task_id: TaskId::new("t-3360"),
        branch: "task-3360".to_owned(),
        mode: micold_core::workspaces::worktree::CreateMode::NewBranch,
        issue: None,
        session: Some(SessionDefinition::new(AiCli::ClaudeCode, None)),
    };
    let order = build_work_order(&entry, &ProjectTokenChoice::None, request).unwrap();
    let order = ClientMsg::WorkOrder {
        req: 1,
        project: repo.to_path_buf(),
        order: Box::new(order.order),
    };
    client.send(Frame::Control(order)).await.unwrap();
    let answered = async {
        loop {
            match client.next().await.expect("stream open").unwrap() {
                Frame::Control(DaemonMsg::OperationOk { req: 1, .. }) => return,
                Frame::Control(DaemonMsg::OperationError {
                    req: 1, message, ..
                }) => panic!("refused: {message}"),
                _ => {}
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(10), answered)
        .await
        .expect("the order is answered");
}

/// #3360: the settings file of a worker in its worktree allows its publish commands, so auto mode's
/// classifier does not judge them; one in the project's checkout gets no such rule.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_workers_settings_file_allows_it_to_publish_its_own_branch_only() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let checkout = sid(0x0033_6001);
    let origin = "https://github.com/acme/app.git";
    git(sandbox.repo(), &["remote", "add", "origin", origin]);
    let state = sandbox.state(vec![with_standing(
        claude(0x0033_6001, None),
        worker_standing(),
    )]);
    let (hooks, _listener) =
        micold_daemon::sessions::hooks::HookReceiver::bind(sandbox.store.path().join("hooks"))
            .await
            .unwrap();
    state.set_hooks(hooks);
    serve_tool_server(&state, sandbox.binding_dir()).await;
    let mut client = conn::connect(&state).await;

    order_a_worker(&mut client, sandbox.repo()).await;
    let args = sandbox.launch(AiCli::ClaudeCode, 0).await;
    let publish = json!([
        "Bash(git push -u origin HEAD)",
        "Bash(git push origin HEAD)",
        "Bash(gh pr create:*)",
    ]);
    assert_eq!(allowed_by_settings(&args), publish);

    order_with_rule(&mut client, sandbox.repo(), None).await;
    state.start_session(checkout, LaunchMode::Fresh).unwrap();
    let args = sandbox.launch(AiCli::ClaudeCode, 1).await;
    kill(&state, checkout);
    assert_eq!(allowed_by_settings(&args), Value::Null);
}

// --- #2996: the harness additions of a project's workers ---

/// T089, T090 (FR-023): on a start and a respawn, of a worker of a task and of a session without a
/// role; the worktree has no file of them, and what the repository has by the name is reported.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_launch_gets_the_additions_and_the_worktree_stays_clean() {
    use micold_core::fleet::worker_file::WorkerFile;
    use micold_core::sessions::additions::Additions;
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let (worker, plain) = (sid(0x0029_9601), sid(0x0029_9602));
    let state = sandbox.state(vec![
        with_standing(claude(0x0029_9601, None), worker_standing()),
        claude(0x0029_9602, Some("b")),
    ]);
    let skill = sandbox.repo().join(".claude/skills/own");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(skill.join("SKILL.md"), "own").unwrap();
    write_role_file(sandbox.repo(), "worker.md", "WORKER ROLE");
    let git = |args: &[&str]| {
        let mut git = std::process::Command::new("git");
        let ran = git.args(args).current_dir(sandbox.repo()).output().unwrap();
        String::from_utf8(ran.stdout).unwrap()
    };
    git(&["add", "-A"]);
    let before = git(&["status", "--porcelain"]);
    let skills = ["own", "tests"].map(|name| (name.to_owned(), "Run them.".to_owned()));
    let additions = Additions {
        instructions: Some("BE SHORT".into()),
        skills: skills.into(),
        ..Additions::default()
    };
    state.worker_start().given(&WorkerFile {
        additions,
        ..WorkerFile::default()
    });
    serve_tool_server(&state, sandbox.binding_dir()).await;
    let task = micold_core::coordination::work_order::TaskId::generate();
    state
        .begin_session_task(&task, "p", None, &[], &[], None, sandbox.repo())
        .unwrap();

    // The recorded launch ends at the first line of the instructions, and goes on after them.
    let record = sandbox.bin.path().join("claude.launches");
    let ran = async |count: usize| {
        for _ in 0..400 {
            let text = std::fs::read_to_string(&record).unwrap_or_default();
            if text.matches("BE SHORT").count() == count && text.ends_with('\n') {
                return text;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("launch {count}: {:?}", std::fs::read_to_string(&record));
    };
    state.start_session(worker, LaunchMode::Fresh).unwrap();
    let first = ran(1).await;
    crash(&state, worker).await;
    let second = ran(2).await;
    kill(&state, worker);
    let plugin = micold_daemon::sessions::additions::dir_of(worker);
    let given = format!("--plugin-dir\t{}\t", plugin.display());
    for launch in [first.as_str(), &second[first.len()..]] {
        assert!(launch.contains(&given), "{launch}");
        assert!(
            launch.contains("WORKER ROLE\u{1f}\u{1f}## Added instructions\u{1f}"),
            "{launch}"
        );
        assert_eq!(launch.matches("--append-system-prompt").count(), 1);
        assert!(
            launch.find(&given) < launch.find("--mcp-config"),
            "{launch}"
        );
    }
    assert!(plugin.join("skills/tests/SKILL.md").exists());
    assert!(!plugin.starts_with(sandbox.repo()) && !plugin.join("skills/own").exists());
    assert_eq!(git(&["status", "--porcelain"]), before);
    let out = state.worker_start().report().not_in_effect.unwrap();
    let out: Vec<_> = out.iter().map(|one| one.setting.as_str()).collect();
    assert_eq!(out, ["skill:own"]);

    state.remove_session(worker);
    assert!(!plugin.exists(), "it goes with its session");
    state.end_task(&task);
    state.start_session(plain, LaunchMode::Fresh).unwrap();
    let third = ran(3).await;
    kill(&state, plain);
    let third = &third[second.len()..];
    assert!(
        third.contains("--append-system-prompt\t## Added instructions\u{1f}"),
        "{third}"
    );
}

// --- #3180: the `micold` command (contracts/command.md *Launch*) ---

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bound_claude_session_has_the_command_on_every_launch() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let id = sid(0x3180_0101);
    let state = sandbox.state(vec![claude(0x3180_0101, None)]);
    let addr = serve_tool_server(&state, sandbox.binding_dir()).await;
    let file = sandbox.binding_dir().join(format!("{}.json", id.0));

    state.start_session(id, LaunchMode::Fresh).unwrap();
    sandbox.launch(AiCli::ClaudeCode, 0).await;
    crash(&state, id).await;
    sandbox.launch(AiCli::ClaudeCode, 1).await;
    kill(&state, id);

    for n in [0, 1] {
        let args = sandbox.launch(AiCli::ClaudeCode, n).await;
        assert_eq!(args.last().map(String::as_str), Some("Bash(micold:*)"));
        assert_eq!(system_prompt_of(&args), Some(AGENT_TEXT));
        let [binding, copilot, command] = sandbox.launched_env(AiCli::ClaudeCode, n).await;
        assert_eq!(binding, file.display().to_string());
        assert_eq!(copilot, "", "nothing of Copilot's");
        assert_eq!(command, sandbox.command().display().to_string());
    }
    let (_, bearer) = binding_of(&file);
    let who = call_ok(addr, &bearer, "whoami", json!({})).await;
    assert_eq!(who["session"], id.0.to_string(), "the binding still works");
    let script = std::fs::read_to_string(sandbox.command()).unwrap();
    assert!(script.contains(" agent-tools \"$@\""), "{script}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bound_copilot_session_is_told_by_an_instructions_directory() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let own = Env::set(&[("COPILOT_CUSTOM_INSTRUCTIONS_DIRS", Some("/mine".into()))]);
    let copilot = |n| session(sid(n), None, TerminalMode::AiCli, AiCli::Copilot);
    let state = sandbox.state(vec![copilot(0x3180_0102)]);
    serve_tool_server(&state, sandbox.binding_dir()).await;
    let id = sid(0x3180_0102);
    let dir = sandbox
        .home
        .path()
        .join(".local/share/micold-ai-ide/agent-instructions");

    state.start_session(id, LaunchMode::Fresh).unwrap();
    let [binding, dirs, command] = sandbox.launched_env(AiCli::Copilot, 0).await;
    assert_eq!(dirs, format!("/mine,{}", dir.display()));
    assert_eq!(
        binding,
        sandbox
            .binding_dir()
            .join(format!("{}.json", id.0))
            .display()
            .to_string()
    );
    assert_eq!(command, sandbox.command().display().to_string());
    let file = dir.join(".github/instructions/micold.instructions.md");
    let text = std::fs::read_to_string(file).unwrap();
    assert!(text.starts_with("---\napplyTo: \"**\"\n---\n") && text.contains(AGENT_TEXT));

    crash(&state, id).await;
    drop(own);
    let [_, again, _] = sandbox.launched_env(AiCli::Copilot, 1).await;
    kill(&state, id);
    assert_eq!(again, format!("/mine,{}", dir.display()));
}

/// The configuration names directories, and so does an allowlisted variable of the daemon: the later
/// one is the session's, with the command as without it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_copilot_session_keeps_the_instructions_directories_it_would_have() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let _own = Env::set(&[("COPILOT_CUSTOM_INSTRUCTIONS_DIRS", Some("/allowed".into()))]);
    let id = sid(0x3180_0106);
    let state = sandbox.state(vec![session(id, None, TerminalMode::AiCli, AiCli::Copilot)]);
    state.set_config(open_gate_config(
        "[session]\nenv_allowlist = [\"COPILOT_CUSTOM_INSTRUCTIONS_DIRS\"]\n\
         [[ai.cli]]\nid = \"copilot\"\n\
         env = { COPILOT_CUSTOM_INSTRUCTIONS_DIRS = \"/configured\" }\n",
    ));

    // Not connected yet: what the session gets without the command.
    state.start_session(id, LaunchMode::Fresh).unwrap();
    let [_, before, _] = sandbox.launched_env(AiCli::Copilot, 0).await;
    assert_eq!(before, "/allowed");
    quit(&state, id).await;
    serve_tool_server(&state, sandbox.binding_dir()).await;
    state.start_session(id, LaunchMode::Fresh).unwrap();
    let [_, dirs, _] = sandbox.launched_env(AiCli::Copilot, 1).await;
    kill(&state, id);
    assert!(dirs.starts_with("/allowed,"), "{dirs}");
}

/// A daemon that starts again holds no rules of the coordinators it resumes. Their settings file has
/// them all the same: without the `ask` rules, `close_unit` would run unasked over MCP.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_coordinator_resumed_by_a_new_daemon_keeps_its_permission_rules() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let (coordinator, worker) = (sid(0x3180_0107), sid(0x3180_0108));
    let state = sandbox.state(vec![
        with_standing(claude(0x3180_0107, None), coordinator_standing()),
        with_standing(claude(0x3180_0108, Some("b")), worker_standing()),
    ]);
    state.set_config(open_gate_config(
        "[coordinator]\nask = [\"mcp__micold__close_unit\", \"mcp__micold__start_task\"]\n",
    ));
    let (hooks, _listener) =
        micold_daemon::sessions::hooks::HookReceiver::bind(sandbox.store.path().join("hooks"))
            .await
            .unwrap();
    state.set_hooks(hooks);
    serve_tool_server(&state, sandbox.binding_dir()).await;

    for (n, id) in [coordinator, worker].into_iter().enumerate() {
        state.start_session(id, LaunchMode::Resume).unwrap();
        let args = sandbox.launch(AiCli::ClaudeCode, n).await;
        kill(&state, id);
        let at = args.iter().position(|a| a == "--settings").unwrap();
        let file: Value = serde_json::from_slice(&std::fs::read(&args[at + 1]).unwrap()).unwrap();
        let ask = json!(["mcp__micold__close_unit", "mcp__micold__start_task"]);
        let expected = if id == coordinator { ask } else { Value::Null };
        assert_eq!(file["permissions"]["ask"], expected, "{file}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_that_is_not_connected_finds_the_command_and_is_not_told_of_it() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    let state = sandbox.state(vec![
        session(sid(0x3180_0103), None, TerminalMode::AiCli, AiCli::Pi),
        claude(0x3180_0104, Some("b")),
    ]);

    // No tool server yet: Claude Code starts unbound too.
    for (n, cli) in [(0x3180_0103, AiCli::Pi), (0x3180_0104, AiCli::ClaudeCode)] {
        state.start_session(sid(n), LaunchMode::Fresh).unwrap();
        let args = sandbox.launch(cli, 0).await;
        let env = sandbox.launched_env(cli, 0).await;
        kill(&state, sid(n));
        let command = sandbox.command().display().to_string();
        assert_eq!(env, [String::new(), String::new(), command]);
        let all = args.join(" ");
        assert!(
            !all.contains(AGENT_TEXT) && !all.contains("micold:*"),
            "{all}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bound_session_without_the_command_in_place_starts_as_before() {
    let _guard = ENV.lock().await;
    let sandbox = Sandbox::new();
    // A directory in its place: the script cannot be written.
    std::fs::create_dir_all(sandbox.command().join("x")).unwrap();
    let id = sid(0x3180_0105);
    let state = sandbox.state(vec![claude(0x3180_0105, None)]);
    serve_tool_server(&state, sandbox.binding_dir()).await;

    state.start_session(id, LaunchMode::Fresh).unwrap();
    let args = sandbox.launch(AiCli::ClaudeCode, 0).await;
    let [binding, ..] = sandbox.launched_env(AiCli::ClaudeCode, 0).await;
    kill(&state, id);

    assert_eq!(args.last().map(String::as_str), Some("mcp__micold"));
    assert_eq!(system_prompt_of(&args), None, "{args:?}");
    assert_eq!(binding, "");
}
