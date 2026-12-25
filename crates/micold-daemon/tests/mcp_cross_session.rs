//! Feature 034 (contracts/mcp-tools.md `read_session_output`, `send_session_input`; US4 scenarios
//! 1–5; FR-010, FR-012, FR-012a, FR-014, FR-015, FR-016; A19–A23, U198–U201): an agent reads a sibling
//! session's terminal and types into it, under the user's "Let agents read and type into other
//! sessions" option.
//!
//! S1, the caller, is a session in worktree `b`. S2 is created through `create_session` and runs a
//! stand-in `claude` that prints `<bin>/claude.lines` numbered lines (3 by default) and a coloured
//! prompt, then appends what is typed into its terminal to `<bin>/claude.input`. With
//! `<bin>/claude.raw` present it also turns bracketed paste on and puts its terminal in raw mode, as
//! a real CLI does, so the file holds the exact bytes the service wrote. A second project holds
//! session X and worktree `elsewhere`.
//!
//! At "Confirm each send" a fake window is shown the prompt and answers it, or leaves it until the
//! 60 s bound passes on a paused clock.

// unix-only: the stand-in CLI is a `#!/bin/sh` script (Windows port is a recorded follow-up).
#![cfg(unix)]

#[path = "support/mcp.rs"]
mod mcp_support;

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mcp_support::*;
use micold_core::platform::mcp::policy::CrossSessionAccess;
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{ConfirmOperation, DaemonMsg, SessionProcess};
use micold_core::sessions::session::{AiCli, SessionId, ShellInstanceId, TerminalMode};
use micold_core::workspaces::worktree_parent::ParentChoice;
use micold_daemon::platform::state::DaemonState;
use serde_json::{json, Value};

/// The tests change process-wide variables (`PATH`, `HOME`, …); one at a time.
static ENV: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// A stand-in CLI starts, and a write reaches its file, well within this.
const BOUND: Duration = Duration::from_secs(20);

/// The caller, in worktree `b`.
const S1: u128 = 3;
/// A session in the project root that is never started.
const IDLE: u128 = 1;
/// A session of the other project.
const X: u128 = 9;
/// A session no project has.
const UNKNOWN: u128 = 999;
/// A plain shell in worktree `b`, ahead of any session created there (only in [`Sandbox::with`]).
const SHELL: u128 = 20;

/// What an agent sends; it must reach S2 and nothing else.
const TEXT: &str = "run the tests";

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

struct Sandbox {
    _env: Env,
    bin: tempfile::TempDir,
    home: tempfile::TempDir,
    _project: tempfile::TempDir,
    _other: tempfile::TempDir,
    _store: tempfile::TempDir,
    state: Arc<DaemonState>,
    addr: std::net::SocketAddr,
}

impl Sandbox {
    async fn new() -> Self {
        Self::with(Vec::new()).await
    }

    /// [`Self::new`] with `extra` sessions after S1 in the project's catalog.
    async fn with(extra: Vec<micold_core::sessions::session::Session>) -> Self {
        let bin = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        install_cli(bin.path());
        init_repo(project.path());
        add_worktree(project.path(), "b");
        // The caller's own worktree: `b` is where S2 is created, and a location holds one session.
        add_worktree(project.path(), "caller");
        init_repo(other.path());
        add_worktree(other.path(), "elsewhere");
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
        ]);
        let state = state_over(
            vec![
                (
                    project.path().to_path_buf(),
                    true,
                    [
                        session(sid(IDLE), None, TerminalMode::AiCli, AiCli::ClaudeCode),
                        session(
                            sid(S1),
                            Some("caller"),
                            TerminalMode::AiCli,
                            AiCli::ClaudeCode,
                        ),
                    ]
                    .into_iter()
                    .chain(extra)
                    .collect(),
                ),
                (
                    other.path().to_path_buf(),
                    true,
                    vec![session(
                        sid(X),
                        None,
                        TerminalMode::AiCli,
                        AiCli::ClaudeCode,
                    )],
                ),
            ],
            store.path(),
        );
        let addr = serve_tool_server(&state, store.path().join("mcp")).await;
        Self {
            _env: env,
            bin,
            home,
            _project: project,
            _other: other,
            _store: store,
            state,
            addr,
        }
    }

    /// Call `tool` as S1; it must succeed.
    async fn ok(&self, tool: &str, args: Value) -> Value {
        call_ok_terminal(
            self.addr,
            &full_view_credential(&self.state, sid(S1)),
            tool,
            args,
        )
        .await
    }

    /// Call `tool` as S1; it must fail.
    async fn err(&self, tool: &str, args: Value) -> Value {
        call_err_terminal(
            self.addr,
            &full_view_credential(&self.state, sid(S1)),
            tool,
            args,
        )
        .await
    }

    /// How many numbered lines the stand-in prints before its prompt.
    fn set_lines(&self, lines: usize) {
        std::fs::write(self.bin.path().join("claude.lines"), lines.to_string()).unwrap();
    }

    /// Make the stand-in behave as a real CLI does: bracketed paste on, terminal in raw mode.
    fn set_raw(&self) {
        std::fs::write(self.bin.path().join("claude.raw"), "").unwrap();
    }

    /// Create S2 in worktree `b` and wait until its prompt is on its terminal.
    async fn start_s2(&self) -> SessionId {
        let out = self
            .ok(
                "create_session",
                json!({"worktree": "b", "ai_cli": "claude_code"}),
            )
            .await;
        let s2 = SessionId::from_uuid(out["session"].as_str().unwrap().parse().unwrap());
        self.ready(s2).await;
        s2
    }

    /// Wait until `session`'s prompt is on its terminal.
    async fn ready(&self, session: SessionId) {
        let deadline = Instant::now() + BOUND;
        while self.screen(session).last().map(String::as_str) != Some("ready>") {
            assert!(
                Instant::now() < deadline,
                "{session:?} never drew its prompt"
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    /// Call `tool` as S1 with the scope its recorded links give it (spec 1857, FR-015), not the
    /// full view of [`Self::ok`]; it must succeed.
    async fn child_ok(&self, tool: &str, args: Value) -> Value {
        call_ok_terminal(self.addr, &credential(&self.state, sid(S1)), tool, args).await
    }

    /// [`Self::child_ok`]; it must fail.
    async fn child_err(&self, tool: &str, args: Value) -> Value {
        call_err_terminal(self.addr, &credential(&self.state, sid(S1)), tool, args).await
    }

    /// Record `parent` as the parent of S1's worktree `caller`.
    fn link_caller_to(&self, parent: &str) {
        let project = self._project.path();
        let placed = self
            .state
            .place_worktree(project, Some(ParentChoice::Worktree(parent.into())))
            .unwrap();
        self.state
            .record_worktree_parent(project, "caller", placed.as_ref());
    }

    /// A started session in `worktree`, created by S1 as a child; `additional` beside another one.
    async fn start_in(&self, worktree: &str, additional: bool) -> SessionId {
        // An agent cannot ask for a session beside another (spec 2415, FR-001): the second one is
        // added the way a catalog written before 776 holds it.
        let session = if additional {
            add_session_beside(
                &self.state,
                self._project.path(),
                worktree,
                micold_core::sessions::session::AiCli::ClaudeCode,
            )
            .await
        } else {
            let out = self
                .child_ok(
                    "create_session",
                    json!({"worktree": worktree, "ai_cli": "claude_code"}),
                )
                .await;
            SessionId::from_uuid(out["session"].as_str().unwrap().parse().unwrap())
        };
        self.ready(session).await;
        session
    }

    /// How many lines of `session`'s terminal show [`TEXT`]: the terminal echoes what is typed.
    fn shown(&self, session: SessionId) -> usize {
        self.screen(session)
            .iter()
            .filter(|line| line.contains(TEXT))
            .count()
    }

    /// S2's primary terminal as the service holds it, read without the tool under test.
    fn screen(&self, session: SessionId) -> Vec<String> {
        let (Some(pty), Some(framer)) = (
            self.state.primary_pty(session),
            self.state.primary_framer(session),
        ) else {
            return Vec::new();
        };
        let framer = framer.lock().unwrap();
        framer.plain_tail(pty.term(), 2_000).0
    }

    /// What was typed into the stand-in's terminal so far.
    fn typed(&self) -> String {
        String::from_utf8_lossy(
            &std::fs::read(self.bin.path().join("claude.input")).unwrap_or_default(),
        )
        .into_owned()
    }

    /// Wait until what was typed is `expected`.
    async fn typed_becomes(&self, expected: &str) {
        let deadline = Instant::now() + BOUND;
        while self.typed() != expected {
            assert!(
                Instant::now() < deadline,
                "typed {:?}, expected {expected:?}",
                self.typed()
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    /// Give a write that must not happen the time to happen, then check it did not.
    async fn nothing_typed(&self) {
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(self.typed(), "", "S2 must be untouched");
    }

    /// The label the sidebar shows for `session`.
    fn label(&self, session: SessionId) -> String {
        self.state
            .catalog_snapshot()
            .projects
            .iter()
            .flat_map(|p| &p.sessions)
            .find(|s| s.id == session)
            .map(|s| s.title.display().to_string())
            .expect("the session is in the catalog")
    }

    /// Remove Claude Code's trust record, so it would ask about every folder.
    fn distrust(&self) {
        std::fs::remove_file(self.home.path().join(".claude.json")).unwrap();
    }

    /// Wait until the stand-in has put its terminal in raw mode.
    async fn raw_mode_is_on(&self) {
        let deadline = Instant::now() + BOUND;
        while !self.bin.path().join("claude.rawset").exists() {
            assert!(Instant::now() < deadline, "the stand-in never set raw mode");
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    fn set_access(&self, access: CrossSessionAccess) {
        self.state.set_cross_session_access(access).unwrap();
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        for project in self.state.catalog_snapshot().projects {
            for session in project.sessions {
                for pty in self.state.session_ptys(session.id) {
                    let _ = pty.kill();
                }
            }
        }
    }
}

/// Claude Code's own record that it trusts `project` (and so every worktree below it).
fn trust_project(home: &Path, project: &Path) {
    let claude = json!({"projects": {project.to_str().unwrap(): {"hasTrustDialogAccepted": true}}});
    std::fs::write(home.join(".claude.json"), claude.to_string()).unwrap();
}

/// The stand-in `claude` described in the module docs.
fn install_cli(bin: &Path) {
    let dir = bin.display();
    let path = bin.join("claude");
    std::fs::write(
        &path,
        format!(
            "#!/bin/sh\n\
             n=$(cat '{dir}/claude.lines' 2>/dev/null || echo 3)\n\
             i=1\n\
             while [ \"$i\" -le \"$n\" ]; do printf 'out%s\\n' \"$i\"; i=$((i + 1)); done\n\
             if [ -e '{dir}/claude.raw' ]; then printf '\\033[?2004h'; fi\n\
             printf '\\033[1;32mready>\\033[0m '\n\
             if [ -e '{dir}/claude.raw' ]; then stty raw -echo; : > '{dir}/claude.rawset'; fi\n\
             exec cat >> '{dir}/claude.input'\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A window that answers every prompt it is shown with `allow`; returns the prompts it was shown.
fn answering_window(state: &Arc<DaemonState>, allow: bool) -> Arc<Mutex<Vec<DaemonMsg>>> {
    let mut rx = fake_window(state);
    let shown = Arc::new(Mutex::new(Vec::new()));
    let (st, prompts) = (Arc::clone(state), Arc::clone(&shown));
    tokio::spawn(async move {
        while let Some(frame) = rx.recv().await {
            if let Frame::Control(msg @ DaemonMsg::ConfirmationRequested { .. }) = frame {
                let DaemonMsg::ConfirmationRequested { id, .. } = &msg else {
                    unreachable!()
                };
                let id = *id;
                prompts.lock().unwrap().push(msg);
                st.answer_confirmation(id, allow);
            }
        }
    });
    shown
}

/// The one prompt a window was shown must ask to type into the session labelled `target` from S1,
/// and carry no part of the text (FR-018: the prompt names the operation and its target only).
fn assert_one_send_prompt(shown: &Mutex<Vec<DaemonMsg>>, target: &str) {
    let shown = shown.lock().unwrap();
    let [DaemonMsg::ConfirmationRequested {
        caller,
        operation,
        target_label,
        ..
    }] = shown.as_slice()
    else {
        panic!("exactly one prompt, got {shown:#?}");
    };
    assert_eq!(*caller, sid(S1));
    assert_eq!(*operation, ConfirmOperation::SendInput);
    assert_eq!(target_label, target, "the prompt names the target");
    assert!(
        !format!("{shown:?}").contains(TEXT),
        "the text must not reach the prompt: {shown:#?}"
    );
}

fn reference(session: SessionId) -> String {
    session.0.to_string()
}

/// A tool and the arguments that aim it at a ref.
type TargetedTool = (&'static str, fn(&str) -> Value);

fn lines_of(out: &Value) -> Vec<String> {
    out["lines"]
        .as_array()
        .unwrap_or_else(|| panic!("no `lines` in {out}"))
        .iter()
        .map(|l| l.as_str().unwrap().to_string())
        .collect()
}

// ---------------------------------------------------------------------------------------
// read_session_output
// ---------------------------------------------------------------------------------------

/// A19 (US4 s1): at Auto and at Confirm each send, S1 reads S2's last lines as plain text. No
/// window is attached, so a read that asked for a confirmation would fail here.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn at_auto_and_at_confirm_each_send_s1_reads_s2s_last_lines_as_plain_text() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let s2 = s.start_s2().await;

    for access in [
        CrossSessionAccess::Auto,
        CrossSessionAccess::ConfirmEachSend,
    ] {
        s.set_access(access);
        let out = s
            .ok("read_session_output", json!({"session": reference(s2)}))
            .await;
        let lines = lines_of(&out);
        assert!(
            lines.ends_with(&["out1", "out2", "out3", "ready>"].map(String::from)),
            "{access:?}: {lines:?}"
        );
        assert!(lines.len() <= 200, "{access:?}: the default is 200 lines");
        assert!(
            lines.iter().all(|l| !l.chars().any(char::is_control)),
            "{access:?}: plain text, no escape sequences: {lines:?}"
        );
        assert_eq!(out["truncated"], json!(false), "{access:?}: {out}");

        let out = s
            .ok(
                "read_session_output",
                json!({"session": reference(s2), "lines": 2}),
            )
            .await;
        assert_eq!(lines_of(&out), ["out3", "ready>"], "{access:?}");
        assert_eq!(
            out["truncated"],
            json!(true),
            "{access:?}: older lines exist"
        );
    }

    s.nothing_typed().await;
}

/// U198: the primary terminal is read even while the user has a shell instance attached.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_primary_terminal_is_read_even_with_a_shell_instance_attached() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let s2 = s.start_s2().await;
    let shell = ShellInstanceId(1);
    s.state.open_shell(s2, shell).expect("a shell opens");
    assert!(
        s.state
            .attach_process(s2, SessionProcess::Shell(shell))
            .is_some(),
        "the shell instance is the attached process"
    );

    let out = s
        .ok(
            "read_session_output",
            json!({"session": reference(s2), "lines": 2}),
        )
        .await;
    assert_eq!(
        lines_of(&out),
        ["out3", "ready>"],
        "the AI CLI's terminal, not the shell's"
    );
}

/// #2816 (FR-017): a token handed to a session is masked in what another one reads of it, also when
/// the lines asked for begin inside it. The stand-in prints it as its terminal echoes what is typed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_token_on_the_terminal_is_masked_for_the_reader() {
    use micold_core::access::scoped_credential::SecretToken;
    use micold_core::coordination::work_order::{HandedToken, TaskId};
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let s2 = s.start_s2().await;
    let token = format!("ghp_{}", "abcdefghij".repeat(30));
    let handed = HandedToken::new("org", SecretToken::new(&*token));
    let at = s._project.path().join(".claude/worktrees/b");
    s.state
        .begin_session_task(
            &TaskId::new("t1"),
            "app",
            Some(&handed),
            &[],
            &[],
            None,
            &at,
        )
        .unwrap();
    s.state
        .primary_pty(s2)
        .unwrap()
        .write_input(token.as_bytes())
        .unwrap();
    let deadline = Instant::now() + BOUND;
    while !s.screen(s2).concat().contains(&token) {
        assert!(
            Instant::now() < deadline,
            "never echoed: {:?}",
            s.screen(s2)
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    for lines in [200, 1, 2] {
        let asked = json!({"session": reference(s2), "lines": lines});
        let read = lines_of(&s.ok("read_session_output", asked).await);
        assert!(read.len() <= lines, "{read:?}");
        let text = read.concat();
        assert!(text.contains("****"), "{text}");
        assert!(!text.contains("abcd"), "{lines}: {text}");
    }
}

/// U199 (EC-16): a count above the maximum is clamped to 2,000.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_line_count_above_the_maximum_returns_at_most_2000_lines() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.set_lines(2_500);
    let s2 = s.start_s2().await;

    let out = s
        .ok(
            "read_session_output",
            json!({"session": reference(s2), "lines": 5000}),
        )
        .await;
    let lines = lines_of(&out);
    assert_eq!(lines.len(), 2_000);
    assert_eq!(lines.last().map(String::as_str), Some("ready>"));
    assert_eq!(lines[lines.len() - 2], "out2500");
    assert_eq!(out["truncated"], json!(true), "older lines exist");
}

/// FR-012: a count below 1 is invalid input, under every option value.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_line_count_below_one_is_invalid_input() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let s2 = s.start_s2().await;
    for lines in [json!(0), json!(-3), json!("ten")] {
        let error = s
            .err(
                "read_session_output",
                json!({"session": reference(s2), "lines": lines.clone()}),
            )
            .await;
        assert_eq!(error["category"], "invalid_input", "{lines}: {error}");
    }
}

// ---------------------------------------------------------------------------------------
// send_session_input
// ---------------------------------------------------------------------------------------

/// A20 (US4 s2): at Auto the text reaches S2's primary process as typed, submitted once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn at_auto_the_text_is_typed_into_s2_and_submitted() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let s2 = s.start_s2().await;

    let out = s
        .ok(
            "send_session_input",
            json!({"session": reference(s2), "text": TEXT}),
        )
        .await;
    assert_eq!(out, json!({}), "an acknowledgement and nothing else");
    // The terminal is in its line mode here, so the closing carriage return reads as a newline.
    s.typed_becomes(&format!("{TEXT}\n")).await;

    // And S1 can read what S2's terminal shows of it.
    let deadline = Instant::now() + BOUND;
    loop {
        let out = s
            .ok("read_session_output", json!({"session": reference(s2)}))
            .await;
        if lines_of(&out).iter().any(|l| l.contains(TEXT)) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the typed text never showed: {out}"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// U200: two lines reach a CLI that has bracketed paste on as one bracketed submission ending in a
/// carriage return, so the line break inside does not submit the first line alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_two_line_text_is_one_bracketed_submission_ending_in_a_carriage_return() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.set_raw();
    let s2 = s.start_s2().await;
    // The stand-in sets raw mode after drawing its prompt; a write before that would be read in
    // line mode.
    s.raw_mode_is_on().await;

    s.ok(
        "send_session_input",
        json!({"session": reference(s2), "text": "line one\nline two\n"}),
    )
    .await;
    s.typed_becomes("\x1b[200~line one\nline two\x1b[201~\r")
        .await;
}

/// FR-012a: empty text is invalid input and types nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn empty_text_is_invalid_input() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let s2 = s.start_s2().await;
    for args in [
        json!({"session": reference(s2), "text": ""}),
        json!({"session": reference(s2)}),
        json!({"session": reference(s2), "text": 7}),
    ] {
        let error = s.err("send_session_input", args.clone()).await;
        assert_eq!(error["category"], "invalid_input", "{args}: {error}");
    }
    s.nothing_typed().await;
}

/// Text of line breaks only, or with a control character in it, is invalid input and types
/// nothing: not a bare Enter, and not a Ctrl-C that skips `interrupt_session`'s confirmation.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn line_breaks_alone_and_control_characters_are_invalid_input() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let s2 = s.start_s2().await;
    for text in ["\n", "\r\n", "\u{3}", "stop\u{3}", "up\u{1b}[A"] {
        let error = s
            .err(
                "send_session_input",
                json!({"session": reference(s2), "text": text}),
            )
            .await;
        assert_eq!(error["category"], "invalid_input", "{text:?}: {error}");
    }
    s.nothing_typed().await;
}

/// A CLI with no record that it trusts the folder may be showing its trust question, which the
/// submission's Enter would answer: nothing is typed and nobody is asked, as for the first prompt
/// of `create_session` (research R12).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cli_that_would_ask_to_trust_the_folder_gets_nothing_typed() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let s2 = s.start_s2().await;
    s.distrust();
    s.set_access(CrossSessionAccess::ConfirmEachSend);
    let shown = answering_window(&s.state, true);

    let error = s
        .err(
            "send_session_input",
            json!({"session": reference(s2), "text": TEXT}),
        )
        .await;
    assert_eq!(error["category"], "conflict", "{error}");
    let message = error["message"].as_str().unwrap();
    assert!(
        message.contains("trust") && message.contains("Claude Code"),
        "names the CLI and the trust question: {message}"
    );
    assert!(shown.lock().unwrap().is_empty(), "nobody is asked");
    s.nothing_typed().await;

    // Reading types nothing, so it still works.
    s.ok("read_session_output", json!({"session": reference(s2)}))
        .await;
}

/// A session that has no running process has no terminal to read and nothing to type into: a
/// conflict that names the way out, not a silent success.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_that_is_not_running_is_a_conflict_naming_start_session() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    for (tool, args) in [
        (
            "read_session_output",
            json!({"session": reference(sid(IDLE))}),
        ),
        (
            "send_session_input",
            json!({"session": reference(sid(IDLE)), "text": TEXT}),
        ),
    ] {
        let error = s.err(tool, args).await;
        assert_eq!(error["category"], "conflict", "{tool}: {error}");
        assert!(
            error["message"].as_str().unwrap().contains("start_session"),
            "{tool}: {error}"
        );
    }
}

// ---------------------------------------------------------------------------------------
// The option (FR-016), the caller's own session (FR-015), the project boundary (FR-010)
// ---------------------------------------------------------------------------------------

/// A22 (US4 s4): at Off both tools are refused by policy and S2 is untouched.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn at_off_both_tools_are_refused_by_policy_and_s2_is_untouched() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let s2 = s.start_s2().await;
    s.set_access(CrossSessionAccess::Off);

    for (tool, args) in [
        ("read_session_output", json!({"session": reference(s2)})),
        (
            "send_session_input",
            json!({"session": reference(s2), "text": TEXT}),
        ),
    ] {
        let error = s.err(tool, args).await;
        assert_eq!(error["category"], "refused_by_policy", "{tool}: {error}");
        assert!(
            error["message"].as_str().unwrap().contains("Settings"),
            "{tool}: the refusal says where the option is: {error}"
        );
    }
    s.nothing_typed().await;
}

/// A19 (US4 s1), with a window attached: a read at Confirm each send asks nobody.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn at_confirm_each_send_a_read_raises_no_confirmation() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let s2 = s.start_s2().await;
    s.set_access(CrossSessionAccess::ConfirmEachSend);
    let shown = answering_window(&s.state, false);

    let out = s
        .ok("read_session_output", json!({"session": reference(s2)}))
        .await;
    assert!(
        lines_of(&out).ends_with(&["ready>".to_string()]),
        "the read went ahead: {out}"
    );
    assert!(
        shown.lock().unwrap().is_empty(),
        "a read never asks the user: {:#?}",
        shown.lock().unwrap()
    );
}

/// A23 (US4 s5), allowed: the send waits for the window's answer, and Allow delivers the text as
/// at Auto. The prompt names the caller, the operation and the target, never the text.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn at_confirm_each_send_an_allowed_send_is_delivered() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let s2 = s.start_s2().await;
    s.set_access(CrossSessionAccess::ConfirmEachSend);
    let shown = answering_window(&s.state, true);

    let out = s
        .ok(
            "send_session_input",
            json!({"session": reference(s2), "text": TEXT}),
        )
        .await;
    assert_eq!(out, json!({}), "an acknowledgement and nothing else");
    s.typed_becomes(&format!("{TEXT}\n")).await;
    assert_one_send_prompt(&shown, &s.label(s2));
}

/// A23 (US4 s5), declined: the send is refused by policy and S2 is untouched.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn at_confirm_each_send_a_declined_send_is_refused_by_policy_and_s2_is_untouched() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let s2 = s.start_s2().await;
    s.set_access(CrossSessionAccess::ConfirmEachSend);
    let shown = answering_window(&s.state, false);

    let error = s
        .err(
            "send_session_input",
            json!({"session": reference(s2), "text": TEXT}),
        )
        .await;
    assert_eq!(error["category"], "refused_by_policy", "{error}");
    assert_one_send_prompt(&shown, &s.label(s2));
    let id = error["confirmation"]["id"]
        .as_u64()
        .expect("the request id");
    assert_eq!(
        error["confirmation"],
        json!({"outcome": "declined", "id": id}),
        "{error}"
    );
    assert_eq!(
        error["message"],
        format!("declined by the user (request {id})"),
        "{error}"
    );
    s.nothing_typed().await;
}

/// A23 (US4 s5), timed out: a window is shown the prompt and nobody answers; after the 60 s bound
/// the send fails as needing confirmation, still pending under the prompt's id, the prompt stays
/// answerable (feature 2349, SC-004) and S2 is untouched. The clock is paused only to step over the
/// bound, once the prompt is in the window.
#[tokio::test(flavor = "current_thread")]
async fn at_confirm_each_send_an_unanswered_send_needs_confirmation_and_s2_is_untouched() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let s2 = s.start_s2().await;
    s.set_access(CrossSessionAccess::ConfirmEachSend);
    let mut window = fake_window(&s.state);

    let bearer = full_view_credential(&s.state, sid(S1));
    left_pending(&s, &mut window, bearer, "send_session_input", to_s2(s2)).await;
    s.nothing_typed().await;
}

/// The window's next frame matching `pick`, within [`BOUND`].
async fn next_frame<T>(
    window: &mut Window,
    what: &str,
    mut pick: impl FnMut(DaemonMsg) -> Option<T>,
) -> T {
    tokio::time::timeout(BOUND, async {
        loop {
            if let Frame::Control(msg) = window.recv().await.expect("the window stays connected") {
                if let Some(found) = pick(msg) {
                    return found;
                }
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("the window never got {what}"))
}

/// The id of the next prompt the window is shown, with its operation and time left.
async fn next_prompt(window: &mut Window) -> (u64, ConfirmOperation, u32) {
    next_frame(window, "a prompt", |msg| match msg {
        DaemonMsg::ConfirmationRequested {
            id,
            operation,
            expires_in_ms,
            ..
        } => Some((id, operation, expires_in_ms)),
        _ => None,
    })
    .await
}

/// The id of the next prompt withdrawn from the window.
async fn next_withdrawn(window: &mut Window) -> u64 {
    next_frame(window, "a withdrawal", |msg| match msg {
        DaemonMsg::ConfirmationWithdrawn { id } => Some(id),
        _ => None,
    })
    .await
}

type Window = tokio::sync::mpsc::UnboundedReceiver<Frame<DaemonMsg>>;

/// Call `tool` with `args` under `bearer`, leave its prompt unanswered past the 60 s bound, and
/// check the call fails `pending` under the prompt's id while the prompt is announced again,
/// answerable for the retained period (feature 2349, contracts/mcp-follow-up.md). Returns the id.
async fn left_pending(
    s: &Sandbox,
    window: &mut Window,
    bearer: String,
    tool: &'static str,
    args: Value,
) -> u64 {
    let addr = s.addr;
    let call = tokio::spawn(async move { call_err_terminal(addr, &bearer, tool, args).await });
    let (prompt, operation, _) = next_prompt(window).await;
    assert_eq!(operation, ConfirmOperation::SendInput);

    tokio::time::pause();
    tokio::time::advance(micold_daemon::platform::mcp::confirm::CONFIRM_TIMEOUT).await;
    tokio::time::resume();

    let error = tokio::time::timeout(BOUND, call)
        .await
        .expect("the call returns once the bound passed")
        .unwrap();
    assert_eq!(error["category"], "needs_confirmation", "{error}");
    assert_eq!(
        error["confirmation"],
        json!({"outcome": "pending", "id": prompt}),
        "{error}"
    );
    assert_eq!(
        error["message"],
        format!(
            "no answer in an application window within 60 seconds; the user can still answer \
             request {prompt} for 10 minutes: repeat this call with \"confirmation_id\": {prompt} \
             to get the answer"
        ),
        "{error}"
    );
    let (again, operation, expires_in_ms) = next_prompt(window).await;
    assert_eq!((again, operation), (prompt, ConfirmOperation::SendInput));
    // The time left is counted when the prompt is announced again, a moment after the bound.
    assert!(
        (590_000..=600_000).contains(&expires_in_ms),
        "the prompt stays answerable for the retained period: {expires_in_ms} ms"
    );
    prompt
}

fn to_s2(s2: SessionId) -> Value {
    json!({"session": reference(s2), "text": TEXT})
}

/// `args` repeated for request `id`.
fn following_up(mut args: Value, id: u64) -> Value {
    args["confirmation_id"] = json!(id);
    args
}

/// The `expired` failure of a follow-up whose request `id` was already used.
fn assert_expired(error: &Value, id: u64) {
    assert_eq!(error["category"], "needs_confirmation", "{error}");
    assert_eq!(
        error["confirmation"],
        json!({"outcome": "expired", "id": id}),
        "{error}"
    );
    assert_eq!(
        error["message"],
        format!(
            "request {id} expired: it was not answered in time, or its answer was already used; \
             make the call again without confirmation_id to ask again"
        ),
        "{error}"
    );
}

/// Step the paused-then-resumed clock over `by`.
async fn advance_clock(by: Duration) {
    tokio::time::pause();
    tokio::time::advance(by).await;
    tokio::time::resume();
}

/// Feature 2349 US2 s2 (FR-012): the user declines after the 60 s bound; the follow-up fails
/// `declined` under the id and nothing is typed.
#[tokio::test(flavor = "current_thread")]
async fn follow_up_after_a_late_decline() {
    let _guard = ENV.lock().await;
    let (s, _window, s2, id) = s2_send_left_pending().await;
    s.state.answer_confirmation(id, false);

    let error = s
        .err("send_session_input", following_up(to_s2(s2), id))
        .await;
    assert_eq!(error["category"], "refused_by_policy", "{error}");
    assert_eq!(
        error["confirmation"],
        json!({"outcome": "declined", "id": id}),
        "{error}"
    );
    assert_eq!(
        error["message"],
        format!("declined by the user (request {id})"),
        "{error}"
    );
    s.nothing_typed().await;
}

/// Feature 2349 US2 s3 (FR-003, FR-012): nobody answers within the retained period; the prompt is
/// withdrawn and the follow-up fails `expired` with its own message.
#[tokio::test(flavor = "current_thread")]
async fn follow_up_after_the_retained_period() {
    let _guard = ENV.lock().await;
    let (s, mut window, s2, id) = s2_send_left_pending().await;
    advance_clock(micold_daemon::platform::mcp::confirm::RETAIN_PERIOD).await;
    assert_eq!(next_withdrawn(&mut window).await, id);

    let error = s
        .err("send_session_input", following_up(to_s2(s2), id))
        .await;
    assert_expired(&error, id);
    s.nothing_typed().await;
}

/// The `target_gone` failure under request `id`.
fn assert_target_gone(error: &Value, id: u64) {
    assert_eq!(error["category"], "not_found", "{error}");
    assert_eq!(
        error["confirmation"],
        json!({"outcome": "target_gone", "id": id}),
        "{error}"
    );
    assert_eq!(
        error["message"],
        format!(
            "the target or the calling session went away while waiting for confirmation \
             (request {id})"
        ),
        "{error}"
    );
}

/// Feature 2349 US2 s5 (FR-014): the target goes away while the first call waits.
#[tokio::test(flavor = "current_thread")]
async fn the_target_goes_away_while_the_first_call_waits() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let s2 = s.start_s2().await;
    s.set_access(CrossSessionAccess::ConfirmEachSend);
    let mut window = fake_window(&s.state);
    let (addr, bearer) = (s.addr, full_view_credential(&s.state, sid(S1)));
    let call = tokio::spawn(async move {
        call_err_terminal(addr, &bearer, "send_session_input", to_s2(s2)).await
    });
    let (id, _, _) = next_prompt(&mut window).await;

    s.state.confirmations_session_gone(s2);

    let error = tokio::time::timeout(BOUND, call).await.unwrap().unwrap();
    assert_target_gone(&error, id);
    assert_eq!(next_withdrawn(&mut window).await, id);
    s.nothing_typed().await;
}

/// Feature 2349 US2 s5 (FR-005, FR-014): a retained prompt whose target goes away is withdrawn and
/// a follow-up fails `target_gone` from the id check, whether or not the target still resolves.
#[tokio::test(flavor = "current_thread")]
async fn a_retained_prompts_target_goes_away() {
    let _guard = ENV.lock().await;
    let (s, mut window, s2, id) = s2_send_left_pending().await;

    s.state.confirmations_session_gone(s2);

    assert_eq!(next_withdrawn(&mut window).await, id);
    let error = s
        .err("send_session_input", following_up(to_s2(s2), id))
        .await;
    assert_target_gone(&error, id);
    s.nothing_typed().await;
}

/// Feature 2349 (FR-014): a retained prompt whose calling session is stopped is withdrawn.
#[tokio::test(flavor = "current_thread")]
async fn a_retained_prompts_caller_is_stopped() {
    let _guard = ENV.lock().await;
    let (s, mut window, s2, id) = s2_send_left_pending().await;

    s.state.confirmations_caller_stopped(sid(S1));

    assert_eq!(next_withdrawn(&mut window).await, id);
    let error = s
        .err("send_session_input", following_up(to_s2(s2), id))
        .await;
    assert_target_gone(&error, id);
}

/// Feature 2349 (FR-014): a follow-up waiting for the answer is woken `target_gone` when the
/// target goes away.
#[tokio::test(flavor = "current_thread")]
async fn a_waiting_follow_up_is_woken_when_the_target_goes_away() {
    let _guard = ENV.lock().await;
    let (s, mut window, s2, id) = s2_send_left_pending().await;
    let (addr, bearer) = (s.addr, full_view_credential(&s.state, sid(S1)));
    let call = tokio::spawn(async move {
        call_err_terminal(
            addr,
            &bearer,
            "send_session_input",
            following_up(to_s2(s2), id),
        )
        .await
    });
    tokio::time::sleep(Duration::from_millis(300)).await;

    s.state.confirmations_session_gone(s2);

    let error = tokio::time::timeout(BOUND, call).await.unwrap().unwrap();
    assert_target_gone(&error, id);
    assert_eq!(next_withdrawn(&mut window).await, id);
}

/// The `conflict` of a follow-up whose target changed since the prompt (FR-018).
fn assert_target_changed(error: &Value) {
    assert_eq!(error["category"], "conflict", "{error}");
    assert_eq!(
        error["message"],
        micold_daemon::platform::mcp::confirm::TARGET_CHANGED,
        "{error}"
    );
    assert!(error.get("confirmation").is_none(), "{error}");
}

/// A sandbox at Confirm each send with S2 running and a window that saw a send to S2 left pending.
async fn s2_send_left_pending() -> (Sandbox, Window, SessionId, u64) {
    let s = Sandbox::new().await;
    let s2 = s.start_s2().await;
    s.set_access(CrossSessionAccess::ConfirmEachSend);
    let mut window = fake_window(&s.state);
    let bearer = full_view_credential(&s.state, sid(S1));
    let id = left_pending(&s, &mut window, bearer, "send_session_input", to_s2(s2)).await;
    (s, window, s2, id)
}

/// Feature 2349 US1 s1: the user allows after the 60 s bound; the follow-up types the text once,
/// and a second follow-up finds the request used.
#[tokio::test(flavor = "current_thread")]
async fn confirm_each_send_follow_up() {
    let _guard = ENV.lock().await;
    let (s, _window, s2, id) = s2_send_left_pending().await;
    s.nothing_typed().await;
    s.state.answer_confirmation(id, true);

    let out = s
        .ok("send_session_input", following_up(to_s2(s2), id))
        .await;
    assert_eq!(out, json!({}), "an acknowledgement and nothing else");
    s.typed_becomes(&format!("{TEXT}\n")).await;

    let error = s
        .err("send_session_input", following_up(to_s2(s2), id))
        .await;
    assert_expired(&error, id);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(s.typed(), format!("{TEXT}\n"), "typed once");
}

/// Feature 2349 US1 s8 (FR-018): S2's process restarted while the request was retained; the
/// allow does not carry over to the new process: `conflict`, nothing typed, the allow spent.
#[tokio::test(flavor = "current_thread")]
async fn follow_up_target_restarted() {
    let _guard = ENV.lock().await;
    let (s, _window, s2, id) = s2_send_left_pending().await;
    s.state.answer_confirmation(id, true);

    let state = Arc::clone(&s.state);
    tokio::task::spawn_blocking(move || {
        assert!(state.stop_session(s2));
        state
            .start_session(s2, micold_core::sessions::terminal::LaunchMode::Resume)
            .expect("S2 starts again");
    })
    .await
    .unwrap();
    s.ready(s2).await;

    let error = s
        .err("send_session_input", following_up(to_s2(s2), id))
        .await;
    assert_target_changed(&error);
    s.nothing_typed().await;
    let error = s
        .err("send_session_input", following_up(to_s2(s2), id))
        .await;
    assert_expired(&error, id);
    s.nothing_typed().await;
}

/// Feature 2349 FR-018: `send_parent_input` resolves its parent anew at the follow-up; a parent
/// that moved to another worktree's session is `conflict`, nothing typed, the allow spent.
#[tokio::test(flavor = "current_thread")]
async fn follow_up_parent_moved() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    // A running session in `default`, the caller's parent until it is linked to `b`.
    s.child_ok("start_session", json!({"session": reference(sid(IDLE))}))
        .await;
    s.ready(sid(IDLE)).await;
    s.link_caller_to("b");
    s.start_in("b", false).await;
    s.set_access(CrossSessionAccess::ConfirmEachSend);
    let mut window = fake_window(&s.state);
    let bearer = credential(&s.state, sid(S1));
    let id = left_pending(&s, &mut window, bearer, "send_parent_input", to_parent()).await;
    s.state.answer_confirmation(id, true);

    let project = s._project.path();
    let placed = s
        .state
        .place_worktree(project, Some(ParentChoice::Default))
        .unwrap();
    s.state
        .record_worktree_parent(project, "caller", placed.as_ref());
    let error = s
        .child_err("send_parent_input", following_up(to_parent(), id))
        .await;
    assert_target_changed(&error);
    s.nothing_typed().await;

    s.link_caller_to("b");
    let error = s
        .child_err("send_parent_input", following_up(to_parent(), id))
        .await;
    assert_expired(&error, id);
    s.nothing_typed().await;
}

/// Feature 2349 FR-011 (research R4): an allow is bound to the text, not only to its length: a
/// follow-up with another text of the same length is `invalid_input`, and nothing is typed.
#[tokio::test(flavor = "current_thread")]
async fn follow_up_other_text() {
    let _guard = ENV.lock().await;
    let (s, _window, s2, id) = s2_send_left_pending().await;
    s.state.answer_confirmation(id, true);

    let other = "run the TESTS";
    assert_eq!(other.len(), TEXT.len());
    let error = s
        .err(
            "send_session_input",
            following_up(json!({"session": reference(s2), "text": other}), id),
        )
        .await;
    assert_eq!(error["category"], "invalid_input", "{error}");
    assert_eq!(
        error["message"],
        format!("no confirmation request {id} for this call"),
        "{error}"
    );
    s.nothing_typed().await;
}

/// Feature 2349 s5 (FR-005): at Off a follow-up is refused by the policy check, before the
/// confirmation step, so the allow is left unused: back at Confirm each send it is performed.
#[tokio::test(flavor = "current_thread")]
async fn follow_up_policy_off() {
    let _guard = ENV.lock().await;
    let (s, _window, s2, id) = s2_send_left_pending().await;
    s.state.answer_confirmation(id, true);

    s.set_access(CrossSessionAccess::Off);
    let error = s
        .err("send_session_input", following_up(to_s2(s2), id))
        .await;
    assert_eq!(error["category"], "refused_by_policy", "{error}");
    assert!(
        error["message"].as_str().unwrap().contains("Settings"),
        "the policy's refusal, not a confirmation outcome: {error}"
    );
    assert!(error.get("confirmation").is_none(), "{error}");
    s.nothing_typed().await;

    s.set_access(CrossSessionAccess::ConfirmEachSend);
    let out = s
        .ok("send_session_input", following_up(to_s2(s2), id))
        .await;
    assert_eq!(out, json!({}));
    s.typed_becomes(&format!("{TEXT}\n")).await;
}

/// Feature 2349 (FR-005, check order step 4): at Auto a follow-up needs no confirmation: it is
/// performed, the still-unanswered prompt is withdrawn, and the request is used up.
#[tokio::test(flavor = "current_thread")]
async fn follow_up_policy_auto() {
    let _guard = ENV.lock().await;
    let (s, mut window, s2, id) = s2_send_left_pending().await;

    s.set_access(CrossSessionAccess::Auto);
    let out = s
        .ok("send_session_input", following_up(to_s2(s2), id))
        .await;
    assert_eq!(out, json!({}));
    s.typed_becomes(&format!("{TEXT}\n")).await;
    assert_eq!(
        next_withdrawn(&mut window).await,
        id,
        "the prompt is withdrawn"
    );

    let error = s
        .err("send_session_input", following_up(to_s2(s2), id))
        .await;
    assert_expired(&error, id);
}

/// A23, the part that needs no window: at Confirm each send with no window attached, a send fails
/// as needing confirmation and S2 is untouched (FR-014's no-window refusal).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn at_confirm_each_send_with_no_window_a_send_needs_confirmation_and_s2_is_untouched() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let s2 = s.start_s2().await;
    s.set_access(CrossSessionAccess::ConfirmEachSend);

    let error = s
        .err(
            "send_session_input",
            json!({"session": reference(s2), "text": TEXT}),
        )
        .await;
    assert_eq!(error["category"], "needs_confirmation", "{error}");
    assert_eq!(
        error["confirmation"],
        json!({"outcome": "no_window"}),
        "{error}"
    );
    assert_eq!(
        error["message"], "no application window is open to confirm it",
        "{error}"
    );
    s.nothing_typed().await;
}

/// U201: a change of the option applies to the very next request of a session that is already
/// running, in both directions. (That `SettingsSet` reaches the service's copy is
/// `daemon_lifecycle.rs`; this is the service's copy reaching the next request.)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_change_of_the_option_applies_to_the_very_next_request() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let s2 = s.start_s2().await;
    let read = json!({"session": reference(s2), "lines": 1});
    let send = json!({"session": reference(s2), "text": TEXT});

    s.ok("read_session_output", read.clone()).await;

    s.set_access(CrossSessionAccess::Off);
    let error = s.err("read_session_output", read.clone()).await;
    assert_eq!(error["category"], "refused_by_policy", "{error}");
    let error = s.err("send_session_input", send.clone()).await;
    assert_eq!(error["category"], "refused_by_policy", "{error}");

    s.set_access(CrossSessionAccess::ConfirmEachSend);
    s.ok("read_session_output", read.clone()).await;
    s.nothing_typed().await;

    s.set_access(CrossSessionAccess::Auto);
    s.ok("send_session_input", send).await;
    s.typed_becomes(&format!("{TEXT}\n")).await;
}

/// FR-015: the caller's own session is invalid input for both tools, under every option value —
/// an agent reads its own terminal by other means and must not type into itself.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_callers_own_session_is_invalid_input_under_every_option_value() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    for access in CrossSessionAccess::ALL {
        s.set_access(access);
        for (tool, args) in [
            (
                "read_session_output",
                json!({"session": reference(sid(S1))}),
            ),
            (
                "send_session_input",
                json!({"session": reference(sid(S1)), "text": TEXT}),
            ),
        ] {
            let error = s.err(tool, args).await;
            assert_eq!(
                error["category"], "invalid_input",
                "{access:?} {tool}: {error}"
            );
        }
    }
}

/// A21 (US4 s3, EC-2): a session or worktree of another project fails exactly as one that does
/// not exist — same category, same words — under every option value, so nothing tells an agent
/// that the other project is there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn another_projects_session_or_worktree_is_not_found_like_an_unknown_ref() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    let session_tools: [TargetedTool; 7] = [
        ("get_session", |r| json!({"session": r})),
        ("start_session", |r| json!({"session": r})),
        ("read_session_output", |r| json!({"session": r})),
        (
            "send_session_input",
            |r| json!({"session": r, "text": "hello"}),
        ),
        ("stop_session", |r| json!({"session": r})),
        ("interrupt_session", |r| json!({"session": r})),
        ("delete_session", |r| json!({"session": r})),
    ];
    let worktree_tools: [TargetedTool; 5] = [
        ("list_sessions", |r| json!({"worktree": r})),
        (
            "rename_worktree",
            |r| json!({"worktree": r, "display_name": "Renamed"}),
        ),
        ("create_session", |r| json!({"worktree": r})),
        ("delete_worktree", |r| json!({"worktree": r})),
        (
            "delete_worktree",
            |r| json!({"worktree": r, "stop_sessions": true}),
        ),
    ];

    for access in CrossSessionAccess::ALL {
        s.set_access(access);
        let cases =
            session_tools
                .iter()
                .map(|(tool, args)| (*tool, *args, reference(sid(X)), reference(sid(UNKNOWN))))
                .chain(worktree_tools.iter().map(|(tool, args)| {
                    (*tool, *args, "elsewhere".to_string(), "nope".to_string())
                }));
        for (tool, args, theirs, unknown) in cases {
            let other = s.err(tool, args(&theirs)).await;
            let missing = s.err(tool, args(&unknown)).await;
            assert_eq!(other["category"], "not_found", "{access:?} {tool}: {other}");
            assert_eq!(
                missing["category"], "not_found",
                "{access:?} {tool}: {missing}"
            );
            assert_eq!(
                other["message"].as_str().unwrap().replace(&theirs, "<ref>"),
                missing["message"]
                    .as_str()
                    .unwrap()
                    .replace(&unknown, "<ref>"),
                "{access:?} {tool}: the two failures must read the same"
            );
        }
    }
    assert!(
        s.state.primary_pty(sid(X)).is_none(),
        "the other project's session was not started"
    );
    let theirs = s
        .state
        .catalog_snapshot()
        .projects
        .into_iter()
        .find(|p| p.sessions.iter().any(|s| s.id == sid(X)))
        .expect("the other project's session is still in the catalog");
    assert!(
        theirs.path.join(".claude/worktrees/elsewhere").is_dir(),
        "the other project's worktree was not deleted"
    );
}

// ---------------------------------------------------------------------------------------
// send_parent_input (spec 1945, contracts/mcp-neighbourhood.md; US3; FR-006..FR-008, SC-003)
// ---------------------------------------------------------------------------------------

fn to_parent() -> Value {
    json!({"text": TEXT})
}

/// The reply of a send that reached `session` in `parent`: `send_session_input`'s, plus both names.
fn reached(session: SessionId, parent: &str) -> Value {
    json!({"session": reference(session), "parent_worktree": parent})
}

/// US3 s1: the one session of the parent worktree gets the text, and the reply names it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn send_parent_input_types_into_the_one_session_of_the_parent_worktree() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.link_caller_to("b");
    let s2 = s.start_in("b", false).await;

    let out = s.child_ok("send_parent_input", to_parent()).await;
    assert_eq!(out, reached(s2, "b"));
    s.typed_becomes(&format!("{TEXT}\n")).await;
}

/// US3 s2: with two sessions in the parent worktree, both sends reach the first in catalog order.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_sends_to_a_parent_with_two_sessions_reach_the_same_first_session() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.link_caller_to("b");
    let first = s.start_in("b", false).await;
    let second = s.start_in("b", true).await;

    for _ in 0..2 {
        let out = s.child_ok("send_parent_input", to_parent()).await;
        assert_eq!(out, reached(first, "b"));
    }
    s.typed_becomes(&format!("{TEXT}\n{TEXT}\n")).await;
    assert!(
        wait_until(BOUND, || s.shown(first) == 2).await,
        "{:?}",
        s.screen(first)
    );
    assert_eq!(s.shown(second), 0, "{:?}", s.screen(second));
}

/// US3 s4: a worktree with no recorded parent reaches `default`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unparented_caller_reaches_its_implicit_parent_default() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.child_ok("start_session", json!({"session": reference(sid(IDLE))}))
        .await;
    s.ready(sid(IDLE)).await;

    let out = s.child_ok("send_parent_input", to_parent()).await;
    assert_eq!(out, reached(sid(IDLE), "default"));
    s.typed_becomes(&format!("{TEXT}\n")).await;
}

/// FR-008: at Off the send is refused by policy, as `send_session_input` is, and nothing is typed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn at_off_send_parent_input_is_refused_by_policy_and_nothing_is_typed() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.link_caller_to("b");
    s.start_in("b", false).await;
    s.set_access(CrossSessionAccess::Off);

    let error = s.child_err("send_parent_input", to_parent()).await;
    assert_eq!(error["category"], "refused_by_policy", "{error}");
    s.nothing_typed().await;
}

/// FR-008: at Confirm each send the user is asked about the parent session, by its label, and an
/// allowed send is delivered.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn at_confirm_each_send_the_parent_send_waits_for_the_user_and_names_the_target() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.link_caller_to("b");
    let s2 = s.start_in("b", false).await;
    s.set_access(CrossSessionAccess::ConfirmEachSend);
    let shown = answering_window(&s.state, true);

    let out = s.child_ok("send_parent_input", to_parent()).await;
    assert_eq!(out, reached(s2, "b"));
    s.typed_becomes(&format!("{TEXT}\n")).await;
    assert_one_send_prompt(&shown, &s.label(s2));
}

/// FR-008, SC-005: a running session outside the caller's scope is never the target, even when it
/// is the only running one; the refusal names the parent.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_running_session_outside_the_scope_is_never_reached() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    s.child_ok("start_session", json!({"session": reference(sid(IDLE))}))
        .await;
    s.ready(sid(IDLE)).await;
    // Now `default` is S1's grandparent: out of its scope.
    s.link_caller_to("b");

    let error = s.child_err("send_parent_input", to_parent()).await;
    assert_eq!(error["category"], "conflict", "{error}");
    assert!(
        error["message"].as_str().unwrap().contains("\"b\""),
        "{error}"
    );
    s.nothing_typed().await;
}

/// A sandbox whose caller's parent is `b`, holding one running plain shell, first in the catalog.
async fn with_a_running_shell_in_the_parent() -> Sandbox {
    with_a_running_shell_in_the_parent_beside(Vec::new()).await
}

/// [`with_a_running_shell_in_the_parent`], with `beside` sessions added after the shell.
async fn with_a_running_shell_in_the_parent_beside(
    beside: Vec<micold_core::sessions::session::Session>,
) -> Sandbox {
    let shell = session(
        sid(SHELL),
        Some("b"),
        TerminalMode::Regular,
        AiCli::ClaudeCode,
    );
    let s = Sandbox::with([shell].into_iter().chain(beside).collect()).await;
    s.link_caller_to("b");
    s.child_ok("start_session", json!({"session": reference(sid(SHELL))}))
        .await;
    let shell_runs = || {
        s.state
            .primary_pty(sid(SHELL))
            .is_some_and(|pty| pty.is_alive())
    };
    assert!(
        wait_until(BOUND, shell_runs).await,
        "the shell never started"
    );
    s
}

/// Research R3: a plain shell listed first in the parent worktree is never the target; the text
/// reaches the parent's AI CLI session, and nothing is typed into the shell (where Enter would run it).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_shell_ahead_of_the_parents_ai_cli_session_is_never_reached() {
    let _guard = ENV.lock().await;
    let s = with_a_running_shell_in_the_parent().await;
    let ai = s.start_in("b", true).await;

    let out = s.child_ok("send_parent_input", to_parent()).await;
    assert_eq!(out, reached(ai, "b"));
    s.typed_becomes(&format!("{TEXT}\n")).await;
    assert_eq!(s.shown(sid(SHELL)), 0, "{:?}", s.screen(sid(SHELL)));
}

/// A live worktree directory literally named `default` that is the recorded parent is that
/// worktree, never the project root: with only a root session running, nothing is typed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_parent_directory_named_default_is_not_the_project_root() {
    let _guard = ENV.lock().await;
    let s = Sandbox::new().await;
    add_worktree(s._project.path(), "default");
    s.state.refresh_worktrees(s._project.path());
    // The root is outside the caller's scope once linked (review A round 2, F1): start it with the
    // full view first, which relinks the caller to the root.
    s.ok("start_session", json!({"session": reference(sid(IDLE))}))
        .await;
    s.ready(sid(IDLE)).await;
    s.link_caller_to("default");

    let error = s.child_err("send_parent_input", to_parent()).await;
    assert_eq!(error["category"], "conflict", "{error}");
    assert!(
        error["message"].as_str().unwrap().contains("\"default\""),
        "{error}"
    );
    s.nothing_typed().await;
}

/// Review A round 2, F3: a parent running only a shell is refused as having no AI CLI session, so
/// the agent can tell the shell `neighbourhood` lists was passed over on purpose; nothing is typed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_parent_running_only_a_shell_is_refused_as_having_no_ai_cli_session() {
    let _guard = ENV.lock().await;
    let s = with_a_running_shell_in_the_parent().await;

    let error = s.child_err("send_parent_input", to_parent()).await;
    assert_eq!(error["category"], "conflict", "{error}");
    let message = error["message"].as_str().unwrap();
    assert!(
        message.contains("\"b\"")
            && message.contains("no running AI CLI session (only shell sessions)"),
        "{error}"
    );
    assert_eq!(s.shown(sid(SHELL)), 0, "{:?}", s.screen(sid(SHELL)));
}

/// Review A round 3 (a): a parent whose AI CLI session exists but is not running, beside a running
/// shell, is not "only shell sessions": the refusal says no AI CLI session is running.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_parent_with_a_stopped_ai_cli_session_is_not_described_as_only_shells() {
    let _guard = ENV.lock().await;
    let stopped = session(
        sid(SHELL + 1),
        Some("b"),
        TerminalMode::AiCli,
        AiCli::ClaudeCode,
    );
    let s = with_a_running_shell_in_the_parent_beside(vec![stopped]).await;

    let error = s.child_err("send_parent_input", to_parent()).await;
    assert_eq!(error["category"], "conflict", "{error}");
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("no running AI CLI session"), "{error}");
    assert!(!message.contains("only shell sessions"), "{error}");
    assert_eq!(s.shown(sid(SHELL)), 0, "{:?}", s.screen(sid(SHELL)));
}
