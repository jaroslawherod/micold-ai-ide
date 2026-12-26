//! Feature 034 (FR-018, SC-010; U202–U205): every mutating tool call writes exactly one `info` line
//! naming the caller, the operation, its target and the outcome, and never the text an agent sends.
//!
//! The mutating tools are read from `tools/list` (`readOnlyHint: false`), so a tool a later
//! milestone ships is covered as soon as it is listed: [`good_call`] and [`failing_call`] then name
//! the arguments for it, or the test fails saying which tool is missing.
//!
//! Each test calls as its own session, so the lines it counts are its own even though every test in
//! this binary shares one log.

// unix-only: `create_session` starts a stand-in `#!/bin/sh` CLI (Windows port is a follow-up).
#![cfg(unix)]

#[path = "support/mcp.rs"]
mod mcp_support;

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use alacritty_terminal::term::TermMode;
use mcp_support::*;
use micold_core::platform::mcp::errors::ErrorCategory;
use micold_core::platform::protocol::messages::{DaemonMsg, ReviewEditOp};
use micold_core::review::Side;
use micold_core::sessions::session::{AiCli, SessionId, TerminalMode};
use micold_daemon::platform::state::DaemonState;
use serde_json::{json, Value};

/// What a first prompt says; it must never reach the log.
const PROMPT_MARKER: &str = "prompt-marker-4c1d77";

/// What `send_session_input` types into a sibling; it must never reach the log either.
const TEXT_MARKER: &str = "text-marker-9e02b5";

/// The second session of a fixture: a sibling of `caller` in the same worktree, for the tools
/// that target another session.
fn sibling_of(caller: SessionId) -> SessionId {
    sid(caller.0.as_u128() + 1_000)
}

/// The six categories a failure may carry (contracts/mcp-tools.md).
const CATEGORIES: [ErrorCategory; 6] = [
    ErrorCategory::NotFound,
    ErrorCategory::InvalidInput,
    ErrorCategory::Conflict,
    ErrorCategory::RefusedByPolicy,
    ErrorCategory::NeedsConfirmation,
    ErrorCategory::ServiceError,
];

/// A stand-in `copilot` on `PATH` and a throwaway home, set once for the whole binary: the audit
/// tests start real sessions, and nothing they start may touch the user's own configuration.
fn sandbox_env() {
    static DIRS: OnceLock<(tempfile::TempDir, tempfile::TempDir)> = OnceLock::new();
    DIRS.get_or_init(|| {
        let bin = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let cli = bin.path().join("copilot");
        // Bracketed paste on, as a real AI CLI turns it on: a review send types only into a
        // terminal that accepts a pasted text.
        std::fs::write(
            &cli,
            "#!/bin/sh\nprintf '\\033[?2004hready> '\nexec cat > /dev/null\n",
        )
        .unwrap();
        std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut path = vec![bin.path().to_path_buf()];
        path.extend(["/usr/bin", "/bin"].map(PathBuf::from));
        std::env::set_var("PATH", std::env::join_paths(path).unwrap());
        std::env::set_var("HOME", home.path());
        std::env::set_var("XDG_DATA_HOME", home.path().join(".local/share"));
        std::env::remove_var("COPILOT_HOME");
        // Copilot's own record that it trusts every fixture's project (an ancestor counts):
        // `send_session_input` types nothing into a CLI that would ask about its folder.
        std::fs::create_dir_all(home.path().join(".copilot")).unwrap();
        let trusted = json!({"trustedFolders": [std::env::temp_dir()]});
        std::fs::write(
            home.path().join(".copilot/config.json"),
            trusted.to_string(),
        )
        .unwrap();
        (bin, home)
    });
}

struct Fixture {
    state: Arc<DaemonState>,
    addr: std::net::SocketAddr,
    _project: tempfile::TempDir,
    _store: tempfile::TempDir,
}

/// Sibling sessions of `caller` in worktree `b`: a shell the destructive tools act on, and one to
/// delete.
fn sibling(caller: SessionId, n: u128) -> SessionId {
    sid(caller.0.as_u128() + n)
}
const SHELL: u128 = 100;
const DOOMED: u128 = 200;
/// A session in the project root: the caller's parent `default` (spec 1945, `send_parent_input`).
const ROOT: u128 = 300;

/// A repository with worktrees `b` and `c` and a free branch `taken`; `caller` is a session in
/// `b` beside its [`sibling`]s and the AI sibling [`sibling_of`] names. A window answers every prompt with Allow.
async fn fixture(caller: SessionId) -> Fixture {
    fixture_answering(caller, true).await
}

/// [`fixture`], with a window that answers every prompt with `allow`.
async fn fixture_answering(caller: SessionId, allow: bool) -> Fixture {
    fixture_with(caller, Some(allow)).await
}

/// [`fixture`], with a window that answers every prompt with the given answer, or no answering
/// window at all (`None`: the test connects its own).
async fn fixture_with(caller: SessionId, answer: Option<bool>) -> Fixture {
    log();
    sandbox_env();
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    add_worktree(project.path(), "b");
    add_worktree(project.path(), "c");
    // A worktree with no session, for `create_session` (one session per location, feature 776).
    add_worktree(project.path(), "d");
    git(project.path(), &["branch", "taken"]);
    let state = state_over(
        vec![(
            project.path().to_path_buf(),
            true,
            vec![
                session(caller, Some("b"), TerminalMode::AiCli, AiCli::Copilot),
                session(
                    sibling(caller, SHELL),
                    Some("b"),
                    TerminalMode::Regular,
                    AiCli::Copilot,
                ),
                session(
                    sibling(caller, DOOMED),
                    Some("b"),
                    TerminalMode::Regular,
                    AiCli::Copilot,
                ),
                session(
                    sibling_of(caller),
                    Some("b"),
                    TerminalMode::AiCli,
                    AiCli::Copilot,
                ),
                session(
                    sibling(caller, ROOT),
                    None,
                    TerminalMode::AiCli,
                    AiCli::Copilot,
                ),
            ],
        )],
        store.path(),
    );
    let addr = serve_tool_server(&state, store.path().join("mcp")).await;
    if let Some(allow) = answer {
        answer_every_prompt(&state, allow);
    }
    Fixture {
        state,
        addr,
        _project: project,
        _store: store,
    }
}

/// A window that answers every prompt it is shown with `allow` (FR-014), so a destructive call
/// can succeed or be declined.
fn answer_every_prompt(state: &Arc<DaemonState>, allow: bool) {
    use micold_core::platform::protocol::codec::Frame;
    use micold_core::platform::protocol::messages::DaemonMsg;
    let mut rx = fake_window(state);
    let state = Arc::clone(state);
    tokio::spawn(async move {
        while let Some(frame) = rx.recv().await {
            if let Frame::Control(DaemonMsg::ConfirmationRequested { id, .. }) = frame {
                state.answer_confirmation(id, allow);
            }
        }
    });
}

impl Fixture {
    async fn call(&self, caller: SessionId, tool: &str, args: Value) -> Value {
        call_tool(
            self.addr,
            &full_view_credential(&self.state, caller),
            tool,
            args,
        )
        .await
    }

    /// What `good_call` for `tool` needs to be true first. `send_session_input` types into a
    /// running sibling and only a running session can be interrupted, so the target is started
    /// here, before the caller's lines are counted. `report_review_comment` needs a comment of
    /// the caller's worktree sent to it: added and sent here, and its report's arguments returned
    /// in place of `good_call`'s.
    async fn prepare(&self, tool: &str, caller: SessionId) -> Option<Value> {
        let target = match tool {
            "send_session_input" => sibling_of(caller),
            "interrupt_session" => sibling(caller, SHELL),
            "send_parent_input" => sibling(caller, ROOT),
            "report_review_comment" => return Some(self.sent_comment(caller).await),
            _ => return None,
        };
        // The fixture holds the caller and its sibling in one worktree, as a catalog written
        // before 776 does: no agent tool starts the second (spec 2415), the daemon's own start does.
        start_beside(&self.state, target).await;
        None
    }

    /// Wait until every running AI session of worktree `b` reports bracketed paste: the stand-in
    /// turns it on only after it starts, and a review send refuses a terminal that has not.
    async fn await_bracketed_paste(&self, caller: SessionId) {
        for id in [caller, sibling_of(caller)] {
            let ready = wait_until(std::time::Duration::from_secs(30), || {
                self.state
                    .primary_pty(id)
                    .filter(|pty| pty.is_alive())
                    .is_none_or(|pty| pty.term().lock().mode().contains(TermMode::BRACKETED_PASTE))
            })
            .await;
            assert!(ready, "session {} never turned bracketed paste on", id.0);
        }
    }

    /// Add a comment to worktree `b` and send it; the arguments of a report on it.
    async fn sent_comment(&self, caller: SessionId) -> Value {
        let project = self._project.path();
        self.state
            .review_edit(
                project,
                "b",
                ReviewEditOp::Add {
                    path: "src/a.rs".into(),
                    side: Side::New,
                    start: 1,
                    end: 1,
                    quote: vec!["line 1".into()],
                    text: "Audit me.".into(),
                    pr: None,
                },
            )
            .expect("a valid comment is accepted");
        self.await_bracketed_paste(caller).await;
        let sent = self.state.review_send(project, "b", &[], None).await;
        assert!(sent.is_ok(), "the send is delivered: {sent:?}");
        let reference = self
            .state
            .review_pushes_on_attach(project)
            .into_iter()
            .find_map(|msg| match msg {
                DaemonMsg::ReviewChanged {
                    worktree_dir,
                    comments,
                    ..
                } if worktree_dir == "b" => comments.first().map(|c| c.reference().to_string()),
                _ => None,
            })
            .expect("the sent comment is held");
        json!({"comment": reference, "outcome": "applied", "reply": TEXT_MARKER})
    }

    /// The names `tools/list` marks as not read-only.
    async fn mutating_tools(&self, caller: SessionId) -> Vec<String> {
        let request = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"});
        let (status, body) = post_mcp(
            self.addr,
            Some(&full_view_credential(&self.state, caller)),
            &request.to_string(),
        )
        .await;
        assert_eq!(status, 200, "{body}");
        let list: Value = serde_json::from_str(&body).unwrap();
        list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["annotations"]["readOnlyHint"] == json!(false))
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect()
    }
}

/// The messaging tools (#2778 M3), served by the orchestrator.
const MESSAGE_TOOLS: &[&str] = &[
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

/// Arguments with which `tool` succeeds for `caller`, a session in worktree `b`.
fn good_call(tool: &str, caller: SessionId) -> Value {
    match tool {
        "create_worktree" => json!({"branch": "audit-ok"}),
        "rename_worktree" => json!({"worktree": "b", "display_name": "Audited"}),
        "create_session" => json!({"worktree": "d", "ai_cli": "copilot"}),
        "start_session" => json!({"session": caller.0.to_string()}),
        // An idle session: a no-op success, asked of nobody.
        "stop_session" => json!({"session": sibling(caller, SHELL).0.to_string()}),
        // Running: `prepare` starts it.
        "interrupt_session" => json!({"session": sibling(caller, SHELL).0.to_string()}),
        "delete_session" => json!({"session": sibling(caller, DOOMED).0.to_string()}),
        "delete_worktree" => json!({"worktree": "c"}),
        "send_session_input" => {
            json!({"session": sibling_of(caller).0.to_string(), "text": TEXT_MARKER})
        }
        // The caller's parent is `default`, where `prepare` starts a session.
        "send_parent_input" => json!({"text": TEXT_MARKER}),
        other => panic!("no successful call for the mutating tool {other}: add one here"),
    }
}

/// The target an audit line names for `caller`'s successful call of `tool` with `args`: the
/// session, else the worktree, else the branch a new worktree is made from, else the reported
/// comment; for a send to the parent, the session the daemon chose (`default`'s, [`ROOT`]).
fn expected_target(tool: &str, caller: SessionId, args: &Value) -> String {
    if tool == "send_parent_input" {
        return sibling(caller, ROOT).0.to_string();
    }
    ["session", "worktree", "branch", "comment"]
        .iter()
        .find_map(|k| args[*k].as_str())
        .expect("every call names a session, a worktree, a branch or a comment")
        .to_string()
}

/// Arguments with which `tool` fails for `caller`, and the category it fails with.
fn failing_call(tool: &str, caller: SessionId) -> Vec<(Value, ErrorCategory)> {
    match tool {
        "create_worktree" => vec![
            (json!({}), ErrorCategory::InvalidInput),
            (json!({"branch": "taken"}), ErrorCategory::Conflict),
        ],
        "rename_worktree" => vec![
            (json!({"worktree": "b"}), ErrorCategory::InvalidInput),
            (
                json!({"worktree": "nope", "display_name": "X"}),
                ErrorCategory::NotFound,
            ),
        ],
        "create_session" => vec![(json!({"worktree": "nope"}), ErrorCategory::NotFound)],
        "start_session" => vec![(
            json!({"session": sid(99).0.to_string()}),
            ErrorCategory::NotFound,
        )],
        "delete_worktree" => vec![(json!({"worktree": "nope"}), ErrorCategory::NotFound)],
        "adopt_worktree" => vec![
            (json!({"worktree": "c"}), ErrorCategory::InvalidInput),
            (
                json!({"worktree": "c", "parent": "default"}),
                ErrorCategory::RefusedByPolicy,
            ),
        ],
        "stop_session" | "delete_session" => vec![(
            json!({"session": sid(99).0.to_string()}),
            ErrorCategory::NotFound,
        )],
        "interrupt_session" => vec![(
            json!({"session": caller.0.to_string()}),
            ErrorCategory::InvalidInput,
        )],
        "send_session_input" => vec![
            (
                json!({"session": sid(99).0.to_string()}),
                ErrorCategory::InvalidInput,
            ),
            (
                json!({"session": sid(99).0.to_string(), "text": TEXT_MARKER}),
                ErrorCategory::NotFound,
            ),
        ],
        // The parent `default` has a session, but nothing started it.
        "send_parent_input" => vec![
            (json!({}), ErrorCategory::InvalidInput),
            (json!({"text": TEXT_MARKER}), ErrorCategory::Conflict),
        ],
        "report_review_comment" => vec![
            (json!({"outcome": "applied"}), ErrorCategory::InvalidInput),
            (
                json!({"comment": "C-0000abcd", "outcome": "applied"}),
                ErrorCategory::NotFound,
            ),
        ],
        // Checked against the schema before the call leaves the daemon.
        message if MESSAGE_TOOLS.contains(&message) => {
            vec![(json!({"daemon": "d1"}), ErrorCategory::InvalidInput)]
        }
        other => panic!("no failing call for the mutating tool {other}: add one here"),
    }
}

/// The audit lines `caller`'s calls wrote.
fn audit_lines(caller: SessionId) -> Vec<String> {
    log_lines_for(caller)
        .into_iter()
        .filter(|line| line.contains(" micold::mcp:"))
        .collect()
}

fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=");
    line.split_whitespace()
        .find_map(|w| w.strip_prefix(key.as_str()))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_successful_mutating_call_writes_one_info_line() {
    let caller = sid(71);
    let f = fixture(caller).await;
    let tools = f.mutating_tools(caller).await;
    assert!(!tools.is_empty(), "M3 ships mutating tools");
    // The messaging tools succeed only against an orchestrator, which this daemon has none of;
    // their failures are counted below. An adoption succeeds only from `default`:
    // `a_default_callers_adopt_worktree_is_audited_once_allowed_or_declined`.
    for tool in tools
        .iter()
        .filter(|t| !MESSAGE_TOOLS.contains(&t.as_str()) && *t != "adopt_worktree")
    {
        let prepared = f.prepare(tool, caller).await;
        let before = audit_lines(caller).len();
        let args = prepared.unwrap_or_else(|| good_call(tool, caller));
        let result = f.call(caller, tool, args.clone()).await;
        assert_eq!(result["isError"], json!(false), "{tool}: {result}");
        let lines = audit_lines(caller);
        assert_eq!(
            lines.len(),
            before + 1,
            "exactly one line for {tool}: {lines:#?}"
        );
        let line = lines.last().unwrap();
        assert!(line.contains(" INFO "), "logged at info: {line}");
        assert_eq!(field(line, "op"), Some(tool.as_str()), "{line}");
        assert_eq!(field(line, "outcome"), Some("ok"), "{line}");
        assert_eq!(
            field(line, "target"),
            Some(expected_target(tool, caller, &args).as_str()),
            "the line names what {tool} acted on: {line}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_failed_mutating_call_writes_one_line_with_its_category() {
    let caller = sid(72);
    let f = fixture(caller).await;
    let tools = f.mutating_tools(caller).await;
    assert!(!tools.is_empty(), "M3 ships mutating tools");
    for tool in tools {
        for (args, category) in failing_call(&tool, caller) {
            let before = audit_lines(caller).len();
            let result = f.call(caller, &tool, args.clone()).await;
            assert_eq!(result["isError"], json!(true), "{tool} {args}: {result}");
            let lines = audit_lines(caller);
            assert_eq!(
                lines.len(),
                before + 1,
                "exactly one line for {tool} {args}"
            );
            let line = lines.last().unwrap();
            assert!(line.contains(" INFO "), "logged at info: {line}");
            assert_eq!(field(line, "op"), Some(tool.as_str()), "{line}");
            assert_eq!(field(line, "outcome"), Some(category.as_str()), "{line}");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_prompt_never_reaches_the_log() {
    let caller = sid(73);
    let f = fixture(caller).await;
    let result = f
        .call(
            caller,
            "create_session",
            json!({"worktree": "d", "ai_cli": "copilot", "prompt": PROMPT_MARKER}),
        )
        .await;
    assert_eq!(result["isError"], json!(false), "{result}");
    assert_eq!(audit_lines(caller).len(), 1);
    let logged = String::from_utf8_lossy(&log().lock().unwrap()).into_owned();
    assert!(
        !logged.contains(PROMPT_MARKER),
        "a prompt reached the log (FR-018)"
    );
}

/// FR-018 for `send_session_input`: one line naming the sibling as the target, and the text in no
/// line of the log, whether the send is delivered or refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sent_text_never_reaches_the_log() {
    use micold_core::platform::mcp::policy::CrossSessionAccess;

    let caller = sid(75);
    let f = fixture(caller).await;
    f.prepare("send_session_input", caller).await;
    let sibling = sibling_of(caller).0.to_string();
    let send = json!({"session": sibling, "text": TEXT_MARKER});

    let before = audit_lines(caller).len();
    let result = f.call(caller, "send_session_input", send.clone()).await;
    assert_eq!(result["isError"], json!(false), "{result}");
    f.state
        .set_cross_session_access(CrossSessionAccess::Off)
        .unwrap();
    let result = f.call(caller, "send_session_input", send).await;
    assert_eq!(result["isError"], json!(true), "{result}");

    let lines = audit_lines(caller);
    assert_eq!(lines.len(), before + 2, "one line per send: {lines:#?}");
    let [delivered, refused] = &lines[before..] else {
        unreachable!("two lines were just counted")
    };
    assert_eq!(field(delivered, "outcome"), Some("ok"), "{delivered}");
    assert_eq!(
        field(refused, "outcome"),
        Some("refused_by_policy"),
        "{refused}"
    );
    for line in [delivered, refused] {
        assert_eq!(field(line, "op"), Some("send_session_input"), "{line}");
        assert_eq!(field(line, "target"), Some(sibling.as_str()), "{line}");
    }
    let logged = String::from_utf8_lossy(&log().lock().unwrap()).into_owned();
    assert!(
        !logged.contains(TEXT_MARKER),
        "a sent text reached the log (FR-018)"
    );
}

/// FR-018 for `send_parent_input`: once the parent's session is chosen, the line names it and the
/// parent's ref, delivered or refused; a send refused before any session is chosen names only
/// `parent`. The text is in no line of the log.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_text_sent_to_the_parent_never_reaches_the_log_and_the_line_names_the_session() {
    use micold_core::platform::mcp::policy::CrossSessionAccess;

    let caller = sid(76);
    let f = fixture(caller).await;
    let send = json!({"text": TEXT_MARKER});
    let before = audit_lines(caller).len();
    // `default`'s session is not running yet: refused before a session is chosen.
    let result = f.call(caller, "send_parent_input", send.clone()).await;
    assert_eq!(result["isError"], json!(true), "{result}");
    f.prepare("send_parent_input", caller).await;
    let result = f.call(caller, "send_parent_input", send.clone()).await;
    assert_eq!(result["isError"], json!(false), "{result}");
    f.state
        .set_cross_session_access(CrossSessionAccess::Off)
        .unwrap();
    let result = f.call(caller, "send_parent_input", send).await;
    assert_eq!(result["isError"], json!(true), "{result}");

    let lines: Vec<String> = audit_lines(caller)
        .split_off(before)
        .into_iter()
        .filter(|line| field(line, "op") == Some("send_parent_input"))
        .collect();
    let [unchosen, delivered, refused] = lines.as_slice() else {
        panic!("one line per send: {lines:#?}")
    };
    assert_eq!(field(unchosen, "outcome"), Some("conflict"), "{unchosen}");
    assert_eq!(field(unchosen, "target"), Some("parent"), "{unchosen}");
    assert_eq!(field(unchosen, "parent"), None, "{unchosen}");
    assert_eq!(field(delivered, "outcome"), Some("ok"), "{delivered}");
    assert_eq!(
        field(refused, "outcome"),
        Some("refused_by_policy"),
        "{refused}"
    );
    let root = sibling(caller, ROOT).0.to_string();
    for line in [delivered, refused] {
        assert_eq!(field(line, "op"), Some("send_parent_input"), "{line}");
        assert_eq!(field(line, "target"), Some(root.as_str()), "{line}");
        assert_eq!(field(line, "parent"), Some("default"), "{line}");
    }
    let logged = String::from_utf8_lossy(&log().lock().unwrap()).into_owned();
    assert!(
        !logged.contains(TEXT_MARKER),
        "a text sent to the parent reached the log (FR-018)"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_logged_failure_carries_one_of_the_six_categories() {
    let caller = sid(74);
    let f = fixture(caller).await;
    let tools = f.mutating_tools(caller).await;
    assert!(!tools.is_empty(), "M3 ships mutating tools");
    // Each call, in order, with the category its failure must be logged under.
    let mut expected = Vec::new();
    for tool in tools {
        for (args, category) in failing_call(&tool, caller) {
            let result = f.call(caller, &tool, args.clone()).await;
            assert_eq!(result["isError"], json!(true), "{tool} {args}: {result}");
            expected.push((tool.clone(), category));
        }
        // Arguments of the wrong type.
        let result = f
            .call(caller, &tool, json!({"worktree": 7, "branch": 7}))
            .await;
        assert_eq!(result["isError"], json!(true), "{tool}: {result}");
        expected.push((tool.clone(), ErrorCategory::InvalidInput));
    }
    let lines = audit_lines(caller);
    assert_eq!(lines.len(), expected.len(), "one line per call: {lines:#?}");
    for (line, (tool, category)) in lines.iter().zip(&expected) {
        let outcome = field(line, "outcome").unwrap_or_default();
        assert!(
            CATEGORIES.iter().any(|c| c.as_str() == outcome),
            "an outcome outside the six categories: {line}"
        );
        assert_eq!(field(line, "op"), Some(tool.as_str()), "{line}");
        assert_eq!(outcome, category.as_str(), "{tool}: {line}");
    }
}

/// #1602 FR-011: a session stopping or deleting itself with no id writes one `ok` line naming
/// `self`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_self_stop_and_a_self_delete_are_audited_once() {
    let caller = sid(77);
    let f = fixture(caller).await;
    for (who, tool) in [
        (sibling(caller, SHELL), "stop_session"),
        (sibling(caller, DOOMED), "delete_session"),
    ] {
        let before = audit_lines(who).len();
        let result = f.call(who, tool, json!({})).await;
        assert_eq!(result["isError"], json!(false), "{tool}: {result}");
        let lines = audit_lines(who);
        assert_eq!(lines.len(), before + 1, "{tool}: {lines:#?}");
        let line = lines.last().unwrap();
        assert_eq!(field(line, "op"), Some(tool), "{line}");
        assert_eq!(field(line, "target"), Some("self"), "{line}");
        assert_eq!(field(line, "outcome"), Some("ok"), "{line}");
    }
}

/// #1602 FR-010: an accepted self-delete writes one `ok` line when the result is produced (the
/// decline is the generic refusal line), and, when its deferred removal then fails, one more with
/// outcome `error`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_accepted_self_delete_is_audited_and_a_failed_deferred_step_adds_an_error_line() {
    let caller = sid(78);
    let f = fixture(caller).await;
    // A locked worktree makes the deferred step fail for every user, root included.
    git(
        f._project.path(),
        &["worktree", "lock", ".claude/worktrees/b"],
    );
    let before = audit_lines(caller).len();
    let result = f
        .call(
            caller,
            "delete_worktree",
            json!({"worktree": "b", "stop_sessions": true}),
        )
        .await;
    assert_eq!(result["isError"], json!(false), "{result}");
    let first = audit_lines(caller)[before].clone();
    assert_eq!(field(&first, "op"), Some("delete_worktree"), "{first}");
    assert_eq!(field(&first, "outcome"), Some("ok"), "{first}");
    assert!(
        wait_until(std::time::Duration::from_secs(15), || audit_lines(caller)
            .len()
            > before + 1)
        .await,
        "the failed deferred step is audited"
    );
    let lines = audit_lines(caller);
    assert_eq!(lines.len(), before + 2, "{lines:#?}");
    assert_eq!(field(&lines[before + 1], "outcome"), Some("error"));
}

/// The one audit line `who`'s `tool` call with `args` writes, after asserting it is the only one
/// and names `who` and `target`.
async fn the_one_audit_line(
    f: &Fixture,
    who: SessionId,
    tool: &str,
    args: Value,
    target: &str,
) -> String {
    let before = audit_lines(who).len();
    f.call(who, tool, args).await;
    let lines = audit_lines(who);
    assert_eq!(lines.len(), before + 1, "{tool}: {lines:#?}");
    let line = lines.last().unwrap().clone();
    assert_eq!(field(&line, "caller"), Some(who.0.to_string().as_str()));
    assert_eq!(field(&line, "op"), Some(tool), "{line}");
    assert_eq!(field(&line, "target"), Some(target), "{line}");
    line
}

/// #2327 FR-008: a Default caller's allowed and declined `delete_worktree` each write one line
/// naming the caller and the worktree, as a worktree caller's do.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_default_callers_delete_worktree_is_audited_once_allowed_or_declined() {
    for (caller, allow, outcome) in [(sid(81), true, "ok"), (sid(82), false, "refused_by_policy")] {
        let f = fixture_answering(caller, allow).await;
        let root = sibling(caller, ROOT);
        let line =
            the_one_audit_line(&f, root, "delete_worktree", json!({"worktree": "c"}), "c").await;
        assert_eq!(field(&line, "outcome"), Some(outcome), "{line}");
    }
}

/// #2327 FR-008: a Default caller's rename writes one `ok` line naming the caller and the worktree.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_default_callers_rename_worktree_is_audited_once() {
    let caller = sid(83);
    let f = fixture(caller).await;
    let args = json!({"worktree": "c", "display_name": "Audited"});
    let line = the_one_audit_line(&f, sibling(caller, ROOT), "rename_worktree", args, "c").await;
    assert_eq!(field(&line, "outcome"), Some("ok"), "{line}");
}

/// BUG-2600 (spec 1857 FR-018): an adoption writes one line naming the caller, the worktree and what
/// the user answered.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_default_callers_adopt_worktree_is_audited_once_allowed_or_declined() {
    // An allow given while the call waits is its `ok`; only a follow-up's names the answer.
    for (caller, allow, outcome, answer) in [
        (sid(86), true, "ok", None),
        (sid(87), false, "refused_by_policy", Some("declined")),
    ] {
        let f = fixture_answering(caller, allow).await;
        let root = sibling(caller, ROOT);
        let args = json!({"worktree": "c", "parent": "default"});
        let line = the_one_audit_line(&f, root, "adopt_worktree", args, "c").await;
        assert_eq!(field(&line, "outcome"), Some(outcome), "{line}");
        assert_eq!(field(&line, "confirmation_outcome"), answer, "{line}");
    }
}

/// The request id in a failed call's structured error.
fn confirmation_id(result: &Value) -> u64 {
    result["structuredContent"]["error"]["confirmation"]["id"]
        .as_u64()
        .unwrap_or_else(|| panic!("a request id: {result}"))
}

/// Feature 2349 FR-016: a call that timed out carries the request id and `pending`; a follow-up
/// carries the id and `allowed`; `outcome=` keeps `ok` or the category, and the text never appears.
#[tokio::test(flavor = "current_thread")]
async fn a_late_confirmation_is_audited_with_its_request_id_and_outcome() {
    let caller = sid(84);
    let f = fixture_with(caller, None).await;
    let _window = fake_window(&f.state);
    let root = sibling(caller, ROOT);
    let args = json!({"worktree": "c"});

    let call = {
        let (addr, key, args) = (f.addr, full_view_credential(&f.state, root), args.clone());
        tokio::spawn(async move { call_tool(addr, &key, "delete_worktree", args).await })
    };
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    tokio::time::pause();
    tokio::time::advance(micold_daemon::platform::mcp::confirm::CONFIRM_TIMEOUT).await;
    tokio::time::resume();
    let result = call.await.unwrap();
    let id = confirmation_id(&result);
    let lines = audit_lines(root);
    let [line] = lines.as_slice() else {
        panic!("one line: {lines:#?}")
    };
    assert_eq!(field(line, "outcome"), Some("needs_confirmation"), "{line}");
    assert_eq!(
        field(line, "confirmation"),
        Some(id.to_string().as_str()),
        "{line}"
    );
    assert_eq!(
        field(line, "confirmation_outcome"),
        Some("pending"),
        "{line}"
    );

    f.state.answer_confirmation(id, true);
    let mut args = args;
    args["confirmation_id"] = json!(id);
    let result = f.call(root, "delete_worktree", args).await;
    assert_eq!(result["isError"], json!(false), "{result}");
    let lines = audit_lines(root);
    assert_eq!(lines.len(), 2, "{lines:#?}");
    let line = &lines[1];
    assert_eq!(field(line, "outcome"), Some("ok"), "{line}");
    assert_eq!(
        field(line, "confirmation"),
        Some(id.to_string().as_str()),
        "{line}"
    );
    assert_eq!(
        field(line, "confirmation_outcome"),
        Some("allowed"),
        "{line}"
    );
}

/// Feature 2349 FR-016: a declined confirmation is audited with its id and `declined`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_declined_confirmation_is_audited_with_its_request_id() {
    let caller = sid(85);
    let f = fixture_answering(caller, false).await;
    let root = sibling(caller, ROOT);
    let line = the_one_audit_line(&f, root, "delete_worktree", json!({"worktree": "c"}), "c").await;
    assert_eq!(field(&line, "outcome"), Some("refused_by_policy"), "{line}");
    assert_eq!(
        field(&line, "confirmation_outcome"),
        Some("declined"),
        "{line}"
    );
    assert!(
        field(&line, "confirmation").is_some_and(|id| id.parse::<u64>().is_ok()),
        "{line}"
    );
}
