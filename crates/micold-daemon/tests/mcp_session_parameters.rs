//! #2226 (FR-006..FR-014; SC-001..SC-004): `create_session` and `create_worktree` start a session on
//! the model, effort and permission mode the agent picked, refuse bad input before anything is
//! created, and audit the picks.
//!
//! The stand-in `claude` of `support/structured.rs` records its argv in its working directory, one
//! argument per line; the daemon's own view of the session is read from the state.

// unix-only: the stand-in CLI is a POSIX program on `PATH`.
#![cfg(unix)]

#[path = "support/conn.rs"]
mod conn;
#[path = "support/mcp.rs"]
mod mcp_support;
#[path = "support/stand_in_cli.rs"]
mod stand_in_cli;
#[path = "support/structured.rs"]
mod structured;

use micold_core::workspaces::depth::{Depth, Standing};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use mcp_support::*;
use micold_core::sessions::session::{AiCli, PermissionMode, SessionId, SessionKind, TerminalMode};
use micold_core::sessions::structured::effort::EffortChoice;
use micold_core::sessions::structured::model::ModelChoice;
use micold_daemon::platform::state::{DaemonState, ModelPick};
use serde_json::{json, Value};
use stand_in_cli::{trust_project, Env};

/// The tests change process-wide variables (`PATH`, `HOME`, ...); one at a time.
static ENV: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Sandbox {
    _env: Env,
    project: tempfile::TempDir,
    _home: tempfile::TempDir,
    _store: tempfile::TempDir,
    state: Arc<DaemonState>,
    addr: std::net::SocketAddr,
    caller: SessionId,
}

impl Sandbox {
    async fn new() -> Self {
        log();
        structured::fake_stream_cli();
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        init_repo(project.path());
        add_worktree(project.path(), "caller");
        trust_project(home.path(), project.path());
        let env = Env::set(&[
            ("HOME", Some(home.path().into())),
            (
                "XDG_DATA_HOME",
                Some(home.path().join(".local/share").into()),
            ),
            ("CLAUDE_CONFIG_DIR", Some(home.path().join("claude").into())),
            ("MICOLD_IMAGE_REFERENCE", None),
        ]);
        let caller = sid(3);
        let state = state_over(
            vec![(
                project.path().to_path_buf(),
                true,
                vec![session(
                    caller,
                    Some("caller"),
                    TerminalMode::AiCli,
                    AiCli::ClaudeCode,
                )],
            )],
            store.path(),
        );
        let addr = serve_tool_server(&state, store.path().join("mcp")).await;
        Self {
            _env: env,
            project,
            _home: home,
            _store: store,
            state,
            addr,
            caller,
        }
    }

    /// A worktree `dir` whose stand-in stays up, reading its input, once started.
    fn worktree(&self, dir: &str) -> PathBuf {
        let path = add_worktree(self.project.path(), dir);
        self.state.refresh_worktrees(self.project.path());
        self.script(&path);
        path
    }

    fn script(&self, cwd: &Path) {
        structured::stream_script(cwd, "on-message\n");
    }

    fn credential(&self) -> String {
        full_view_credential(&self.state, self.caller)
    }

    async fn call(&self, tool: &str, args: Value) -> Value {
        call_ok(self.addr, &self.credential(), tool, args).await
    }

    async fn refused(&self, tool: &str, args: Value) -> Value {
        call_err(self.addr, &self.credential(), tool, args).await
    }

    /// `create_session` in `dir` as Claude Code with `extra` added.
    fn session_args(dir: &str, extra: Value) -> Value {
        let mut args = json!({"worktree": dir, "ai_cli": "claude_code"});
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        args
    }

    fn sessions(&self) -> usize {
        self.state
            .catalog_snapshot()
            .projects
            .iter()
            .map(|p| p.sessions.len())
            .sum()
    }

    fn worktree_dirs(&self) -> Vec<String> {
        let root = self.project.path().join(".claude/worktrees");
        let mut dirs: Vec<String> = std::fs::read_dir(root)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        dirs.sort();
        dirs
    }

    /// Every stand-in start in any worktree.
    fn starts(&self) -> usize {
        self.worktree_dirs()
            .iter()
            .map(|d| structured::starts(&self.project.path().join(".claude/worktrees").join(d)))
            .sum()
    }
}

fn session_id(reply: &Value) -> SessionId {
    SessionId::from_uuid(reply["session"].as_str().unwrap().parse().unwrap())
}

/// The stand-in's argv, one argument per line.
fn argv(cwd: &Path) -> Vec<String> {
    structured::record(cwd, "argv-record")
        .lines()
        .map(str::to_owned)
        .collect()
}

fn count(args: &[String], flag: &str) -> usize {
    args.iter().filter(|a| *a == flag).count()
}

fn value_of(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1).cloned())
}

/// US1, FR-008, SC-001: each of the five modes is the daemon's stored mode and the exact launch
/// flag; `default` launches none.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn each_permission_mode_is_stored_and_launched() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    for (n, (name, mode, flag)) in [
        ("auto", PermissionMode::Auto, Some("auto")),
        ("default", PermissionMode::Default, None),
        (
            "accept_edits",
            PermissionMode::AcceptEdits,
            Some("acceptEdits"),
        ),
        ("plan", PermissionMode::Plan, Some("plan")),
        ("bypass", PermissionMode::Bypass, Some("bypassPermissions")),
    ]
    .into_iter()
    .enumerate()
    {
        let dir = format!("m{n}");
        let cwd = s.worktree(&dir);
        let mut extra = json!({"permission_mode": name});
        if name == "bypass" {
            extra["confirm_bypass"] = json!(true);
        }
        let out = s
            .call("create_session", Sandbox::session_args(&dir, extra))
            .await;
        let id = session_id(&out);
        assert_eq!(
            s.state.session_kind(id),
            Some(SessionKind::Structured),
            "{name}"
        );
        assert_eq!(s.state.session_picks(id).unwrap().0, mode, "{name}");
        assert_eq!(out["permission_mode"], json!(name), "{out}");
        let args = argv(&cwd);
        assert_eq!(
            value_of(&args, "--permission-mode").as_deref(),
            flag,
            "{name}: {args:?}"
        );
        assert_eq!(
            count(&args, "--permission-mode"),
            usize::from(flag.is_some()),
            "{name}"
        );
        assert_eq!(
            count(&args, "--model") + count(&args, "--effort"),
            0,
            "{name}"
        );
    }
}

/// US2, FR-009, SC-002: the daemon holds model and effort and each flag appears exactly once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn model_and_effort_are_held_and_launched_once() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let cwd = s.worktree("me");
    let out = s
        .call(
            "create_session",
            Sandbox::session_args("me", json!({"model": "haiku", "effort": "high"})),
        )
        .await;
    let id = session_id(&out);
    let (mode, model, effort) = s.state.session_picks(id).unwrap();
    assert_eq!(
        mode,
        PermissionMode::Auto,
        "FR-011: structured defaults to Auto"
    );
    assert_eq!(model.cli_value(), "haiku");
    assert_eq!(effort.to_string(), "high");
    assert_eq!(
        (
            out["model"].as_str(),
            out["effort"].as_str(),
            out["permission_mode"].as_str()
        ),
        (Some("haiku"), Some("high"), Some("auto")),
        "{out}"
    );
    let args = argv(&cwd);
    assert_eq!(count(&args, "--model"), 1, "{args:?}");
    assert_eq!(value_of(&args, "--model").as_deref(), Some("haiku"));
    assert_eq!(count(&args, "--effort"), 1, "{args:?}");
    assert_eq!(value_of(&args, "--effort").as_deref(), Some("high"));
}

/// US2 s3, FR-008: all three at once; `default` model and effort launch no flag.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn all_three_together_and_default_picks() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let cwd = s.worktree("all");
    let out = s
        .call(
            "create_session",
            Sandbox::session_args(
                "all",
                json!({"model": "haiku", "effort": "low", "permission_mode": "plan"}),
            ),
        )
        .await;
    let args = argv(&cwd);
    assert_eq!(
        value_of(&args, "--permission-mode").as_deref(),
        Some("plan")
    );
    assert_eq!(value_of(&args, "--model").as_deref(), Some("haiku"));
    assert_eq!(value_of(&args, "--effort").as_deref(), Some("low"));
    assert_eq!(
        s.state.session_picks(session_id(&out)).unwrap().0,
        PermissionMode::Plan
    );

    let cwd = s.worktree("dflt");
    let out = s
        .call(
            "create_session",
            Sandbox::session_args("dflt", json!({"model": "default", "effort": "default"})),
        )
        .await;
    let (_, model, effort) = s.state.session_picks(session_id(&out)).unwrap();
    assert_eq!(
        (model, effort),
        (ModelChoice::Default, EffortChoice::Default)
    );
    let args = argv(&cwd);
    assert_eq!(
        count(&args, "--model") + count(&args, "--effort"),
        0,
        "{args:?}"
    );
}

/// US2 s4: `create_worktree` with the parameters starts its session with them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn create_worktree_with_start_carries_the_parameters() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let cwd = s.project.path().join(".claude/worktrees/feat-p");
    let out = s
        .call(
            "create_worktree",
            json!({"branch": "feat-p", "ai_cli": "claude_code", "model": "haiku",
                   "effort": "max", "permission_mode": "accept_edits"}),
        )
        .await;
    let id = session_id(&out);
    let (mode, model, effort) = s.state.session_picks(id).unwrap();
    assert_eq!(mode, PermissionMode::AcceptEdits);
    assert_eq!(
        (model.cli_value(), effort.to_string().as_str()),
        ("haiku", "max")
    );
    assert_eq!(out["permission_mode"], json!("accept_edits"), "{out}");
    let args = argv(&cwd);
    assert_eq!(
        value_of(&args, "--permission-mode").as_deref(),
        Some("acceptEdits")
    );
    assert_eq!(count(&args, "--model"), 1, "{args:?}");
    assert_eq!(count(&args, "--effort"), 1, "{args:?}");
    assert_eq!(value_of(&args, "--model").as_deref(), Some("haiku"));
    assert_eq!(value_of(&args, "--effort").as_deref(), Some("max"));
}

/// US3, FR-005..FR-007, SC-003: every refusal leaves no session, no process and no worktree.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn refusals_create_nothing() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.worktree("free");
    let (sessions, dirs, starts) = (s.sessions(), s.worktree_dirs(), s.starts());
    let bad = [
        json!({"permission_mode": "yolo"}),
        json!({"effort": "ultra"}),
        json!({"model": "  "}),
        json!({"permission_mode": "bypass"}),
        json!({"permission_mode": "bypass", "confirm_bypass": false}),
    ];
    for extra in bad {
        let err = s
            .refused(
                "create_session",
                Sandbox::session_args("free", extra.clone()),
            )
            .await;
        assert_eq!(err["category"], json!("invalid_input"), "{extra}: {err}");
        let err = s
            .refused(
                "create_worktree",
                Sandbox::session_args("ignored", extra.clone())
                    .as_object()
                    .map(|a| {
                        let mut a = a.clone();
                        a.remove("worktree");
                        a.insert("branch".into(), json!("feat-bad"));
                        Value::Object(a)
                    })
                    .unwrap(),
            )
            .await;
        assert_eq!(err["category"], json!("invalid_input"), "{extra}: {err}");
    }
    let err = s
        .refused(
            "create_session",
            json!({"worktree": "free", "permission_mode": "bypass"}),
        )
        .await;
    assert!(
        err["message"].as_str().unwrap().contains("confirm_bypass"),
        "{err}"
    );
    let err = s
        .refused(
            "create_session",
            json!({"worktree": "free", "effort": "ultra"}),
        )
        .await;
    assert!(err["message"].as_str().unwrap().contains("xhigh"), "{err}");
    // A CLI with no structured mode.
    let err = s
        .refused(
            "create_session",
            json!({"worktree": "free", "ai_cli": "copilot", "permission_mode": "plan"}),
        )
        .await;
    assert!(
        err["message"].as_str().unwrap().contains("structured"),
        "{err}"
    );
    let err = s
        .refused(
            "create_worktree",
            json!({"branch": "feat-cp", "ai_cli": "copilot", "model": "haiku"}),
        )
        .await;
    assert!(
        err["message"].as_str().unwrap().contains("structured"),
        "{err}"
    );
    assert_eq!(s.sessions(), sessions);
    assert_eq!(s.worktree_dirs(), dirs);
    assert_eq!(s.starts(), starts);
}

/// US4, FR-011, FR-012, SC-004: `confirm_bypass` alone is no parameter: the kind, the mode and
/// the launch are those of a call without it. #2225 T014 (FR-002 (6), FR-008): that call is a
/// structured session in Auto, launched with `--permission-mode auto` and no model or effort.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_parameter_and_confirm_bypass_alone_start_structured_in_auto() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    for (dir, extra) in [
        ("plain", json!({})),
        ("confirm", json!({"confirm_bypass": true})),
    ] {
        let cwd = s.worktree(dir);
        let out = s
            .call("create_session", Sandbox::session_args(dir, extra))
            .await;
        let id = session_id(&out);
        for field in ["permission_mode", "model", "effort"] {
            assert!(out.get(field).is_none(), "{dir}: {field} in {out}");
        }
        let args = argv(&cwd);
        for flag in ["--model", "--effort"] {
            assert_eq!(count(&args, flag), 0, "{dir}: {flag} in {args:?}");
        }
        assert_eq!(
            value_of(&args, "--permission-mode").as_deref(),
            Some("auto"),
            "{dir}: {args:?}"
        );
        assert_eq!(s.state.session_picks(id).unwrap().0, PermissionMode::Auto);
        assert_eq!(
            s.state.session_kind(id),
            Some(SessionKind::Structured),
            "{dir}"
        );
    }
}

/// #2225 T014 (FR-002 (6)(7), FR-007): `structured: false` gives a terminal session in Default from
/// `create_session` and `create_worktree`; `create_worktree` with `structured` omitted (a lone
/// `ai_cli`) starts a structured one in Auto.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn structured_false_is_terminal_and_omitted_is_structured_for_both_tools() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.worktree("term");
    let out = s
        .call(
            "create_session",
            Sandbox::session_args("term", json!({"structured": false})),
        )
        .await;
    let id = session_id(&out);
    assert_eq!(s.state.session_kind(id), Some(SessionKind::Terminal));
    assert_eq!(
        s.state.session_picks(id).unwrap().0,
        PermissionMode::Default
    );

    for (branch, extra, kind, mode) in [
        (
            "feat-omitted",
            json!({}),
            SessionKind::Structured,
            PermissionMode::Auto,
        ),
        (
            "feat-term",
            json!({"structured": false}),
            SessionKind::Terminal,
            PermissionMode::Default,
        ),
    ] {
        let mut args = json!({"branch": branch, "ai_cli": "claude_code"});
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let id = session_id(&s.call("create_worktree", args).await);
        assert_eq!(s.state.session_kind(id), Some(kind), "{branch}");
        assert_eq!(s.state.session_picks(id).unwrap().0, mode, "{branch}");
    }
}

/// #2225 T014 (FR-007): a non-boolean `structured`, or `false` beside a structured pick, is refused
/// as invalid input with the reason, and nothing is created.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_bad_structured_is_refused_and_creates_nothing() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.worktree("free");
    let (sessions, dirs) = (s.sessions(), s.worktree_dirs());
    for (extra, word) in [
        (json!({"structured": "yes"}), "structured must be a boolean"),
        (
            json!({"structured": false, "model": "haiku"}),
            "structured: false",
        ),
    ] {
        let err = s
            .refused(
                "create_session",
                Sandbox::session_args("free", extra.clone()),
            )
            .await;
        assert_eq!(err["category"], json!("invalid_input"), "{extra}: {err}");
        assert!(err["message"].as_str().unwrap().contains(word), "{err}");
        let mut args = extra.clone();
        args["branch"] = json!("feat-bad");
        let err = s.refused("create_worktree", args).await;
        assert_eq!(err["category"], json!("invalid_input"), "{extra}: {err}");
    }
    let err = s
        .refused(
            "create_session",
            json!({"worktree": "free", "ai_cli": "copilot", "structured": true}),
        )
        .await;
    assert!(
        err["message"].as_str().unwrap().contains("structured"),
        "{err}"
    );
    assert_eq!(s.sessions(), sessions);
    assert_eq!(s.worktree_dirs(), dirs);
}

/// #2225 (M1 review): Auto is picked before the CLI says whether it has it; a CLI whose `init`
/// reports `default` makes the MCP-created session Default with the #2206 notice flag.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_mcp_session_whose_cli_lacks_auto_falls_back_with_the_notice() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    // The daemon's server runs this; the test's tool server alone does not.
    micold_daemon::platform::server::spawn_mode_reports(Arc::clone(&s.state));
    let cwd = add_worktree(s.project.path(), "fallback");
    s.state.refresh_worktrees(s.project.path());
    structured::stream_script(
        &cwd,
        "{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"s-2225\",\"permissionMode\":\"default\"}\non-message\n",
    );
    let id = session_id(
        &s.call(
            "create_session",
            Sandbox::session_args("fallback", json!({})),
        )
        .await,
    );
    let flagged = || {
        s.state
            .catalog_snapshot()
            .projects
            .iter()
            .flat_map(|p| p.sessions.iter())
            .any(|row| row.id == id && row.auto_unavailable)
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !flagged() {
        assert!(
            std::time::Instant::now() < deadline,
            "the fallback was never flagged"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(
        s.state.session_picks(id).unwrap().0,
        PermissionMode::Default
    );
}

/// FR-013: the audit line names the parameters and values, marks Bypass, and never holds the prompt.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_audit_line_names_the_parameters_and_marks_bypass() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.worktree("a1");
    s.worktree("a2");
    s.call(
        "create_session",
        Sandbox::session_args(
            "a1",
            json!({"model": "haiku", "effort": "low", "permission_mode": "plan",
                   "prompt": "secret-prompt-text"}),
        ),
    )
    .await;
    s.call(
        "create_session",
        Sandbox::session_args(
            "a2",
            json!({"permission_mode": "bypass", "confirm_bypass": true}),
        ),
    )
    .await;
    let line_for = |target: &str| -> Vec<String> {
        log_lines_for(s.caller)
            .into_iter()
            .filter(|l| {
                l.contains(" micold::mcp:")
                    && l.contains("op=create_session ")
                    && l.contains(&format!("target={target} "))
            })
            .collect()
    };
    let lines = [line_for("a1"), line_for("a2")].concat();
    assert_eq!(lines.len(), 2, "{lines:?}");
    let field = |line: &str, name: &str| {
        let key = format!("{name}=");
        line.split_whitespace()
            .find_map(|w| w.strip_prefix(key.as_str()))
            .map(|v| v.trim_matches('"').to_owned())
    };
    assert_eq!(
        field(&lines[0], "model").as_deref(),
        Some("haiku"),
        "{}",
        lines[0]
    );
    assert_eq!(field(&lines[0], "effort").as_deref(), Some("low"));
    assert_eq!(field(&lines[0], "permission_mode").as_deref(), Some("plan"));
    assert_eq!(field(&lines[0], "bypass"), None);
    assert!(!lines[0].contains("secret-prompt-text"));
    assert_eq!(
        field(&lines[1], "permission_mode").as_deref(),
        Some("bypass")
    );
    assert_eq!(
        field(&lines[1], "bypass").as_deref(),
        Some("true"),
        "{}",
        lines[1]
    );
}

/// Plan, design 2: a model or effort pick on a session that never started stores the pick and sends
/// no control request: nothing is launched for it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pick_on_a_never_started_session_sends_no_control_request() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let cwd = s.worktree("idle");
    let id = s
        .state
        .create_session_in_mode(
            s.project.path(),
            "idle",
            AiCli::ClaudeCode,
            SessionKind::Structured,
            PermissionMode::Auto,
            micold_core::sessions::occupancy::Additional::No,
            Standing::worker(Depth(0)),
        )
        .unwrap();
    let model = ModelChoice::Named(
        micold_core::sessions::structured::model::ModelName::parse("haiku").unwrap(),
    );
    match s.state.pick_model(id, model.clone()) {
        ModelPick::Answered(Ok(())) => {}
        ModelPick::Answered(Err(why)) => panic!("refused: {why}"),
        ModelPick::Asked(_) => panic!("a control request was written for a never-started session"),
    }
    let effort = EffortChoice::Level(
        micold_core::sessions::structured::effort::EffortLevel::parse("low").unwrap(),
    );
    assert!(
        !matches!(
            s.state.pick_effort(id, effort.clone()),
            micold_daemon::platform::state::EffortPick::Asked(_)
        ),
        "a control request was written for a never-started session"
    );
    let (_, kept_model, kept_effort) = s.state.session_picks(id).unwrap();
    assert_eq!((kept_model, kept_effort), (model, effort));
    assert_eq!(structured::starts(&cwd), 0, "nothing was launched");
    assert!(s.state.live_session(id).is_none());
}

/// #2225 D23: the session tools reach a structured session. `send_session_input` delivers the text
/// as one user message, and `read_session_output` gives the transcript's last lines as plain
/// text: the message and the answer the CLI streamed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn send_and_read_drive_a_structured_session() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.state
        .set_cross_session_access(micold_core::platform::mcp::policy::CrossSessionAccess::Auto)
        .unwrap();
    let cwd = s.worktree("driven");
    structured::stream_script(
        &cwd,
        &format!(
            "on-message {}\n",
            structured::fixture("text-turn.jsonl").display()
        ),
    );
    let id = session_id(
        &s.call("create_session", Sandbox::session_args("driven", json!({})))
            .await,
    );
    assert_eq!(s.state.session_kind(id), Some(SessionKind::Structured));
    let target = id.0.to_string();
    s.call(
        "send_session_input",
        json!({"session": target, "text": "What colour is the sky?"}),
    )
    .await;
    assert!(
        wait_until(std::time::Duration::from_secs(10), || {
            structured::stdin_lines(&cwd)
                .iter()
                .any(|l| l.contains("\"type\":\"user\"") && l.contains("What colour is the sky?"))
        })
        .await,
        "the stand-in never got the message: {:?}",
        structured::stdin_lines(&cwd)
    );
    let mut lines = Vec::new();
    for _ in 0..200 {
        let out = s
            .call(
                "read_session_output",
                json!({"session": target, "lines": 50}),
            )
            .await;
        lines = out["lines"]
            .as_array()
            .unwrap_or_else(|| panic!("no `lines` in {out}"))
            .iter()
            .map(|l| l.as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        if lines
            .iter()
            .any(|l| l.contains("A clear daytime sky is blue."))
        {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let all = lines.join("\n");
    assert!(all.contains("What colour is the sky?"), "{all}");
    assert!(all.contains("A clear daytime sky is blue."), "{all}");
    let _ = s.state.stop_session(id);
}

/// #2225 D23: `interrupt_session` on a structured session in a turn, once allowed in a window,
/// writes the CLI's `interrupt` control request, not a Ctrl-C byte, and the session keeps running.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn interrupt_reaches_a_structured_session_in_a_turn() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.state
        .set_cross_session_access(micold_core::platform::mcp::policy::CrossSessionAccess::Auto)
        .unwrap();
    let cwd = s.worktree("busy");
    structured::stream_script(
        &cwd,
        &format!(
            "on-interrupt {}\n",
            structured::fixture("interrupt-turn.jsonl").display()
        ),
    );
    let id = session_id(
        &s.call("create_session", Sandbox::session_args("busy", json!({})))
            .await,
    );
    let target = id.0.to_string();
    s.call(
        "send_session_input",
        json!({"session": target, "text": "count to a million"}),
    )
    .await;
    assert!(
        wait_until(std::time::Duration::from_secs(10), || {
            structured::stdin_lines(&cwd)
                .iter()
                .any(|l| l.contains("\"type\":\"user\"") && l.contains("count to a million"))
        })
        .await,
        "the stand-in never got the message: {:?}",
        structured::stdin_lines(&cwd)
    );
    let mut rx = fake_window(&s.state);
    let st = Arc::clone(&s.state);
    tokio::spawn(async move {
        while let Some(frame) = rx.recv().await {
            if let micold_core::platform::protocol::codec::Frame::Control(
                micold_core::platform::protocol::messages::DaemonMsg::ConfirmationRequested {
                    id,
                    ..
                },
            ) = frame
            {
                st.answer_confirmation(id, true);
            }
        }
    });
    s.call("interrupt_session", json!({"session": target}))
        .await;
    assert!(
        wait_until(std::time::Duration::from_secs(10), || {
            structured::stdin_lines(&cwd)
                .iter()
                .any(|l| l.contains("\"control_request\"") && l.contains("\"interrupt\""))
        })
        .await,
        "no interrupt request: {:?}",
        structured::stdin_lines(&cwd)
    );
    assert!(s.state.is_hosted(id), "the session keeps running");
    let _ = s.state.stop_session(id);
}

/// A structured session created and then stopped: no process, the transcript of one turn kept.
async fn stopped_structured(s: &Sandbox, dir: &str) -> (SessionId, String) {
    let cwd = s.worktree(dir);
    structured::stream_script(
        &cwd,
        &format!(
            "on-message {}\n",
            structured::fixture("text-turn.jsonl").display()
        ),
    );
    let id = session_id(
        &s.call("create_session", Sandbox::session_args(dir, json!({})))
            .await,
    );
    let target = id.0.to_string();
    s.call(
        "send_session_input",
        json!({"session": target, "text": "What colour is the sky?"}),
    )
    .await;
    let mut seen = false;
    for _ in 0..200 {
        let out = s
            .call("read_session_output", json!({"session": target}))
            .await;
        seen = out.to_string().contains("A clear daytime sky is blue.");
        if seen {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(seen, "the answer never reached the transcript");
    let _ = s.state.stop_session(id);
    (id, target)
}

/// #2225 D23: a structured session with no process is the not-running Conflict for a send and an
/// interrupt, and its saved transcript is still readable.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stopped_structured_session_conflicts_but_reads() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.state
        .set_cross_session_access(micold_core::platform::mcp::policy::CrossSessionAccess::Auto)
        .unwrap();
    let (_, target) = stopped_structured(&s, "stopped").await;
    for (tool, args) in [
        (
            "send_session_input",
            json!({"session": target, "text": "again"}),
        ),
        ("interrupt_session", json!({"session": target})),
    ] {
        let err = s.refused(tool, args).await;
        assert_eq!(err["category"], json!("conflict"), "{tool}: {err}");
    }
    let out = s
        .call("read_session_output", json!({"session": target}))
        .await;
    let text = out.to_string();
    assert!(text.contains("What colour is the sky?"), "{out}");
    assert!(text.contains("A clear daytime sky is blue."), "{out}");
}

/// #2225 D23: interrupting a running structured session with no open turn is a Conflict, and
/// nobody is asked.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn interrupt_with_no_open_turn_conflicts_without_asking() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.state
        .set_cross_session_access(micold_core::platform::mcp::policy::CrossSessionAccess::Auto)
        .unwrap();
    let (id, target) = {
        let cwd = s.worktree("quiet");
        structured::stream_script(&cwd, "on-message\n");
        let id = session_id(
            &s.call("create_session", Sandbox::session_args("quiet", json!({})))
                .await,
        );
        (id, id.0.to_string())
    };
    let mut rx = fake_window(&s.state);
    let err = s
        .refused("interrupt_session", json!({"session": target}))
        .await;
    assert_eq!(err["category"], json!("conflict"), "{err}");
    while let Ok(frame) = rx.try_recv() {
        assert!(
            !matches!(
                frame,
                micold_core::platform::protocol::codec::Frame::Control(
                    micold_core::platform::protocol::messages::DaemonMsg::ConfirmationRequested { .. }
                )
            ),
            "the user was asked about a refused interrupt"
        );
    }
    let _ = s.state.stop_session(id);
}
