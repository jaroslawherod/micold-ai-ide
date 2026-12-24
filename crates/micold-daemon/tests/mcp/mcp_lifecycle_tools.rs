//! Feature 034 (contracts/mcp-tools.md; US3; FR-009, FR-011, FR-012a, FR-014, FR-015) and #2327
//! (a Default session renames and deletes worktrees as any session does):
//! an agent starts, stops, interrupts and deletes sessions and renames and deletes worktrees
//! through `POST /mcp`, exactly as the sidebar would.
//!
//! Part 1 (M4; A12, U163–U167): `start_session`, `rename_worktree`. Part 2 (M5; A13–A18,
//! U168–U171, U186–U193): the destructive tools, each of which waits for a window's answer. A
//! test window answers every prompt it is shown ([`answering_window`]) and counts them, so "no
//! prompt was raised" is observable.
//!
//! The fixture is a real git repository with worktrees `b`, `c` and `d`, the caller S3 in `b`, S1
//! in the project root, shell sessions in `b` in each lifecycle the tools must handle, a shell
//! session in `c`, and nothing in `d`. Shell sessions start the platform shell, so no stand-in CLI
//! is needed.

use crate::mcp_support;

use crate::conn;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use conn::connect;
use futures_util::SinkExt;
use mcp_support::*;
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::{
    CatalogSnapshot, ClientMsg, ConfirmOperation, DaemonMsg, LossSummary, WireLifecycle,
};
use micold_core::platform::settings::{JsonFileSettingsStore, Settings, SettingsStore};
use micold_core::sessions::session::{AiCli, SessionId, SessionLifecycle, TerminalMode};
use micold_core::workspaces::worktree_parent::ParentChoice;
use micold_daemon::platform::state::DaemonState;
use serde_json::{json, Value};

/// SC-003: a change reaches every window within this bound.
const WINDOW_BOUND: Duration = Duration::from_secs(2);
/// A shell starts well within this.
const START_BOUND: Duration = Duration::from_secs(20);

const CALLER: u128 = 3;
const ROOT: u128 = 1;
const IDLE: u128 = 20;
const FAILED: u128 = 21;
const RESUMABLE: u128 = 22;
const STARTING: u128 = 23;
const RESTARTING: u128 = 24;
/// A Claude Code session marked resumable whose conversation no CLI has: its start fails before
/// anything is spawned, whether or not `claude` is installed.
const UNRESUMABLE: u128 = 25;
/// An idle shell session in worktree `c`.
const IN_C: u128 = 30;
/// An idle shell session in the project root (Default).
const DEFAULT_SHELL: u128 = 31;

struct Fixture {
    state: Arc<DaemonState>,
    addr: std::net::SocketAddr,
    _project: tempfile::TempDir,
    _store: tempfile::TempDir,
    _stub: Option<tempfile::TempDir>,
}

impl Fixture {
    async fn new() -> Self {
        Self::build(false).await
    }

    /// `claude_stub`: a `claude` is findable on the daemon's `PATH` (unix only; elsewhere a no-op).
    async fn build(claude_stub: bool) -> Self {
        let project = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        init_repo(project.path());
        add_worktree(project.path(), "b");
        add_worktree(project.path(), "c");
        add_worktree(project.path(), "d");
        // The unresumable session's own worktree: a start in `b` beside the live caller is a
        // conflict (spec 2415), and its start has to get as far as the missing conversation.
        add_worktree(project.path(), "u");
        let shell = |n: u128, lifecycle: SessionLifecycle| {
            let mut s = session(sid(n), Some("b"), TerminalMode::Regular, AiCli::ClaudeCode);
            s.lifecycle = lifecycle;
            s
        };
        let sessions = vec![
            session(sid(ROOT), None, TerminalMode::AiCli, AiCli::ClaudeCode),
            session(
                sid(CALLER),
                Some("b"),
                TerminalMode::AiCli,
                AiCli::ClaudeCode,
            ),
            shell(IDLE, SessionLifecycle::Idle),
            shell(
                FAILED,
                SessionLifecycle::Failed {
                    reason: "it crashed three times".into(),
                    attempts: 3,
                },
            ),
            shell(RESUMABLE, SessionLifecycle::InterruptedResumable),
            shell(STARTING, SessionLifecycle::Starting),
            shell(RESTARTING, SessionLifecycle::Restarting { attempts: 1 }),
            {
                let mut s = session(
                    sid(UNRESUMABLE),
                    Some("u"),
                    TerminalMode::AiCli,
                    AiCli::ClaudeCode,
                );
                s.lifecycle = SessionLifecycle::InterruptedResumable;
                s
            },
            session(
                sid(IN_C),
                Some("c"),
                TerminalMode::Regular,
                AiCli::ClaudeCode,
            ),
            session(
                sid(DEFAULT_SHELL),
                None,
                TerminalMode::Regular,
                AiCli::ClaudeCode,
            ),
        ];
        #[cfg(unix)]
        let stub = claude_stub.then(|| self::claude_stub(store.path()));
        let state = state_over(
            vec![(project.path().to_path_buf(), true, sessions)],
            store.path(),
        );
        // The caller's worktree `b` is a child of `default` and the parent of `c` and `d`, so
        // the caller sees every worktree and session below (spec 1857, FR-015).
        state.refresh_worktrees(project.path());
        for (dir, parent) in [
            ("b", ParentChoice::Default),
            ("c", ParentChoice::Worktree("b".into())),
            ("d", ParentChoice::Worktree("b".into())),
            ("u", ParentChoice::Worktree("b".into())),
        ] {
            let placed = state.place_worktree(project.path(), Some(parent)).unwrap();
            state.record_worktree_parent(project.path(), dir, placed.as_ref());
        }
        let addr = serve_tool_server(&state, store.path().join("mcp")).await;
        Self {
            state,
            addr,
            _project: project,
            _store: store,
            _stub: stub,
        }
    }

    async fn ok(&self, caller: u128, tool: &str, args: Value) -> Value {
        call_ok(self.addr, &credential(&self.state, sid(caller)), tool, args).await
    }

    async fn err(&self, caller: u128, tool: &str, args: Value) -> Value {
        call_err(self.addr, &credential(&self.state, sid(caller)), tool, args).await
    }

    async fn start(&self, target: u128) -> Value {
        self.ok(
            CALLER,
            "start_session",
            json!({"session": sid(target).0.to_string()}),
        )
        .await
    }

    /// `start` for a session of worktree `b`, where the caller and other sessions are live: the
    /// fixture is a catalog written before 776, so the session is started by the daemon's own
    /// start with the explicit request that no agent tool can make (spec 2415, FR-001, FR-008), and
    /// the tool then reports it.
    async fn start_live(&self, target: u128) -> Value {
        let id = sid(target);
        if self.state.live_session(id).is_none() {
            start_beside(&self.state, id).await;
        }
        self.start(target).await
    }

    async fn lifecycle_of(&self, target: u128) -> String {
        self.ok(
            CALLER,
            "get_session",
            json!({"session": sid(target).0.to_string()}),
        )
        .await["lifecycle"]
            .as_str()
            .unwrap()
            .to_string()
    }

    fn project(&self) -> &std::path::Path {
        self._project.path()
    }

    fn worktree_dir(&self, name: &str) -> std::path::PathBuf {
        self.project().join(".claude/worktrees").join(name)
    }

    fn has_branch(&self, name: &str) -> bool {
        let out = std::process::Command::new("git")
            .args(["branch", "--list", name])
            .current_dir(self.project())
            .output()
            .unwrap();
        !String::from_utf8_lossy(&out.stdout).trim().is_empty()
    }

    async fn worktree_refs(&self) -> Vec<String> {
        self.ok(CALLER, "list_worktrees", json!({})).await["worktrees"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["ref"].as_str().unwrap().to_string())
            .collect()
    }

    async fn display_name_of(&self, worktree: &str) -> String {
        let out = self.ok(CALLER, "list_worktrees", json!({})).await;
        out["worktrees"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["ref"] == worktree)
            .unwrap()["display_name"]
            .as_str()
            .unwrap()
            .to_string()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for n in [
            IDLE,
            FAILED,
            RESUMABLE,
            STARTING,
            RESTARTING,
            IN_C,
            DEFAULT_SHELL,
        ] {
            if let Some(pty) = self.state.live_session(sid(n)) {
                let _ = pty.kill();
            }
        }
    }
}

fn lifecycle_in(catalog: &CatalogSnapshot, id: SessionId) -> Option<WireLifecycle> {
    catalog
        .projects
        .iter()
        .flat_map(|p| p.sessions.iter())
        .find(|s| s.id == id)
        .map(|s| s.lifecycle.clone())
}

/// A12 (US3 s1): each startable session goes through `Starting` to `Running` in every window, and
/// the tool reports the running session.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn start_session_moves_an_idle_failed_or_resumable_session_through_starting_to_running() {
    let f = Fixture::new().await;
    for target in [IDLE, FAILED, RESUMABLE] {
        let mut window = fake_window(&f.state);
        let out = f.start_live(target).await;
        assert_eq!(out["lifecycle"], "running", "session {target}: {out}");
        assert!(
            f.state.live_session(sid(target)).is_some(),
            "session {target} has a process"
        );
        assert!(
            window_sees(&mut window, WINDOW_BOUND, |c| {
                lifecycle_in(c, sid(target)) == Some(WireLifecycle::Starting)
            })
            .await,
            "session {target}: every window saw it starting"
        );
        assert!(
            window_sees(&mut window, START_BOUND, |c| {
                lifecycle_in(c, sid(target)) == Some(WireLifecycle::Running)
            })
            .await,
            "session {target}: every window saw it running"
        );
    }
}

/// U163: a running session is left alone: the same process, reported running.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn start_session_on_a_running_session_reports_running_and_spawns_nothing() {
    let f = Fixture::new().await;
    f.start_live(IDLE).await;
    let before = f.state.live_session(sid(IDLE)).expect("started");
    let out = f.start_live(IDLE).await;
    assert_eq!(out["lifecycle"], "running");
    let after = f.state.live_session(sid(IDLE)).expect("still live");
    assert!(Arc::ptr_eq(&before, &after), "no second process");
}

/// U164, U165 (FR-012a): a session already starting or restarting succeeds unchanged.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn start_session_on_a_starting_or_restarting_session_succeeds_unchanged() {
    let f = Fixture::new().await;
    for (target, expected) in [(STARTING, "starting"), (RESTARTING, "restarting")] {
        let out = f.start(target).await;
        assert_eq!(out["lifecycle"], expected, "session {target}: {out}");
        assert_eq!(f.lifecycle_of(target).await, expected, "unchanged");
        assert!(
            f.state.live_session(sid(target)).is_none(),
            "session {target}: nothing was spawned"
        );
    }
}

/// A directory with a stub `claude` in it, and an environment-include script that appends the
/// directory to `PATH`: the start looks for the CLI before it looks for the conversation, so a
/// machine without it (CI) would refuse for the wrong reason. Appended last, so a real `claude`
/// still wins; it reaches the daemon through its resolved environment, not this process's.
#[cfg(unix)]
fn claude_stub(store: &std::path::Path) -> tempfile::TempDir {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let stub = dir.path().join("claude");
    std::fs::write(&stub, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
    let script = store.join("env-include.sh");
    std::fs::write(
        &script,
        format!("export PATH=\"$PATH:{}\"\n", dir.path().display()),
    )
    .unwrap();
    JsonFileSettingsStore::at(store.join("settings.json"))
        .save(&Settings {
            env_include_enabled: true,
            env_include_script_path: script.to_string_lossy().into_owned(),
            ..Settings::default()
        })
        .unwrap();
    dir
}

/// A start that fails ends `Starting`. Here it fails because the session's conversation is gone
/// (the fixture has no transcript for it), so the daemon removes the session (026 FR-008a,
/// BUG-1795): the call reports it unknown and every window sees the row go.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_start_whose_conversation_is_gone_removes_the_session() {
    let f = Fixture::build(true).await;
    let mut window = fake_window(&f.state);
    let error = f
        .err(
            CALLER,
            "start_session",
            json!({"session": sid(UNRESUMABLE).0.to_string()}),
        )
        .await;
    assert_eq!(error["category"], "not_found", "{error}");
    assert!(
        window_sees(&mut window, WINDOW_BOUND, |c| {
            lifecycle_in(c, sid(UNRESUMABLE)).is_none()
        })
        .await,
        "every window sees the session removed"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn start_session_on_an_unknown_session_is_not_found() {
    let f = Fixture::new().await;
    let error = f
        .err(
            CALLER,
            "start_session",
            json!({"session": sid(99).0.to_string()}),
        )
        .await;
    assert_eq!(error["category"], "not_found", "{error}");
}

/// U166 (SC-003): the new name is in the tool's row, in `list_worktrees`, and in every window.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rename_worktree_changes_the_display_name_and_every_window_sees_it() {
    let f = Fixture::new().await;
    let mut window = fake_window(&f.state);
    let row = f
        .ok(
            CALLER,
            "rename_worktree",
            json!({"worktree": "b", "display_name": "  Login fix "}),
        )
        .await;
    assert_eq!(row["ref"], "b");
    assert_eq!(row["display_name"], "Login fix");
    assert_eq!(f.display_name_of("b").await, "Login fix");
    assert!(
        window_sees(&mut window, WINDOW_BOUND, |c| {
            c.projects
                .iter()
                .flat_map(|p| p.worktrees.iter())
                .any(|w| w.dir_name == "b" && w.display_name == "Login fix")
        })
        .await,
        "every window receives the rename within 2 s"
    );
}

/// U167
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rename_worktree_on_an_unknown_worktree_is_not_found() {
    let f = Fixture::new().await;
    let error = f
        .err(
            CALLER,
            "rename_worktree",
            json!({"worktree": "nope", "display_name": "X"}),
        )
        .await;
    assert_eq!(error["category"], "not_found", "{error}");
}

/// #2327 (US2 s1–s2; FR-002, FR-004): a Default session renames a worktree with no dialog, and is
/// refused `default` and an empty name as any caller is; only the display name ever changes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_default_session_renames_a_worktree_without_a_dialog() {
    let f = Fixture::new().await;
    let asked = answering_window(&f.state, true);
    let mut window = fake_window(&f.state);

    let row = f
        .ok(
            ROOT,
            "rename_worktree",
            json!({"worktree": "b", "display_name": "Login fix"}),
        )
        .await;

    assert_eq!(row["display_name"], "Login fix", "{row}");
    assert_eq!(f.display_name_of("b").await, "Login fix");
    assert!(
        window_sees(&mut window, WINDOW_BOUND, |c| {
            c.projects
                .iter()
                .flat_map(|p| p.worktrees.iter())
                .any(|w| w.dir_name == "b" && w.display_name == "Login fix")
        })
        .await,
        "every window sees the new name"
    );
    assert!(f.worktree_dir("b").is_dir(), "the folder is unchanged");
    assert!(f.has_branch("b"), "the branch is unchanged");

    for args in [
        json!({"worktree": "default", "display_name": "X"}),
        json!({"worktree": "b", "display_name": ""}),
        json!({"worktree": "b", "display_name": "   "}),
    ] {
        let error = f.err(ROOT, "rename_worktree", args.clone()).await;
        assert_eq!(error["category"], "invalid_input", "{args}: {error}");
    }
    assert_eq!(f.display_name_of("b").await, "Login fix", "nothing changed");
    assert_eq!(asked.load(Ordering::SeqCst), 0, "a rename asks nobody");
}

// ---------------------------------------------------------------------------------------------
// Part 2 (M5): the destructive tools.
// ---------------------------------------------------------------------------------------------

fn target(n: u128) -> Value {
    json!({"session": sid(n).0.to_string()})
}

/// A window that answers every prompt it is shown with `allow`; returns how many it was shown.
fn answering_window(state: &Arc<DaemonState>, allow: bool) -> Arc<AtomicUsize> {
    let mut rx = fake_window(state);
    let shown = Arc::new(AtomicUsize::new(0));
    let (st, count) = (Arc::clone(state), Arc::clone(&shown));
    tokio::spawn(async move {
        while let Some(frame) = rx.recv().await {
            if let Frame::Control(DaemonMsg::ConfirmationRequested { id, .. }) = frame {
                count.fetch_add(1, Ordering::SeqCst);
                st.answer_confirmation(id, allow);
            }
        }
    });
    shown
}

/// The next prompt a window is shown, within 5 s.
async fn next_prompt(
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<Frame<DaemonMsg>>,
) -> (u64, DaemonMsg) {
    let wait = async {
        while let Some(frame) = rx.recv().await {
            if let Frame::Control(msg @ DaemonMsg::ConfirmationRequested { .. }) = frame {
                let DaemonMsg::ConfirmationRequested { id, .. } = &msg else {
                    unreachable!()
                };
                return (*id, msg);
            }
        }
        panic!("window closed");
    };
    tokio::time::timeout(Duration::from_secs(5), wait)
        .await
        .expect("a prompt within 5 s")
}

/// The platform shell's visible screen.
fn visible_text(pty: &micold_daemon::sessions::supervisor::PtySession) -> String {
    use alacritty_terminal::grid::Dimensions;
    use alacritty_terminal::index::{Column, Line};
    let term = pty.term().lock();
    let grid = term.grid();
    let mut out = String::new();
    for line in 0..grid.screen_lines() {
        for col in 0..grid.columns() {
            out.push(grid[Line(line as i32)][Column(col)].c);
        }
        out.push('\n');
    }
    out
}

async fn screen_shows(
    pty: &micold_daemon::sessions::supervisor::PtySession,
    pred: impl Fn(&str) -> bool,
) -> bool {
    for _ in 0..300 {
        if pred(&visible_text(pty)) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

/// A13 (US3 s2; U169, U170): an allowed stop ends the processes, every window shows the session
/// `Idle`, its credential still answers, and it can be started again.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_allowed_stop_session_ends_it_shows_idle_everywhere_and_it_stays_resumable() {
    let f = Fixture::new().await;
    f.start_live(IDLE).await;
    let key = credential(&f.state, sid(IDLE));
    let asked = answering_window(&f.state, true);
    let mut window = fake_window(&f.state);

    let out = f.ok(CALLER, "stop_session", target(IDLE)).await;

    assert_eq!(out["lifecycle"], "idle", "{out}");
    assert_eq!(asked.load(Ordering::SeqCst), 1, "the user was asked once");
    assert!(f.state.live_session(sid(IDLE)).is_none(), "no process left");
    assert!(
        window_sees(&mut window, WINDOW_BOUND, |c| {
            lifecycle_in(c, sid(IDLE)) == Some(WireLifecycle::Idle)
        })
        .await,
        "every window sees it idle within 2 s (SC-003)"
    );
    assert_eq!(
        f.state.tool_server().unwrap().session_for(&key),
        Some(sid(IDLE)),
        "a stopped session keeps its credential"
    );
    assert_eq!(
        f.start_live(IDLE).await["lifecycle"],
        "running",
        "it starts again"
    );
}

/// U186 (FR-012a, assumption A-5): stopping an idle session changes nothing and asks nobody.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_session_on_an_idle_session_succeeds_unchanged_without_a_prompt() {
    let f = Fixture::new().await;
    let asked = answering_window(&f.state, true);
    let out = f.ok(CALLER, "stop_session", target(IDLE)).await;
    assert_eq!(out["lifecycle"], "idle", "{out}");
    assert_eq!(asked.load(Ordering::SeqCst), 0, "no prompt for a no-op");
}

/// A14 (US3 s2): an allowed interrupt types `0x03` into the primary terminal and the session keeps
/// running. The shell is put where the byte is readable: no signal characters, no line buffering,
/// and `od` printing the one byte it reads.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_allowed_interrupt_session_types_ctrl_c_and_leaves_it_running() {
    let f = Fixture::new().await;
    f.start_live(IDLE).await;
    let pty = f.state.primary_pty(sid(IDLE)).expect("running");
    // The user's shell may take a while to read its startup files; wait until it runs commands.
    pty.write_input(b"echo ready-$((40+2))\r").unwrap();
    assert!(
        screen_shows(&pty, |s| s.contains("ready-42")).await,
        "the shell runs commands:\n{}",
        visible_text(&pty)
    );
    pty.write_input(b"stty -isig -icanon; dd bs=1 count=1 2>/dev/null | od -An -tx1\r")
        .unwrap();
    tokio::time::sleep(Duration::from_millis(1000)).await;
    let asked = answering_window(&f.state, true);

    let out = f.ok(CALLER, "interrupt_session", target(IDLE)).await;

    assert_eq!(out, json!({}));
    assert_eq!(asked.load(Ordering::SeqCst), 1, "the user was asked once");
    assert!(
        screen_shows(&pty, |s| s.lines().any(|l| l.trim_end().ends_with(" 03"))).await,
        "0x03 reached the terminal:\n{}",
        visible_text(&pty)
    );
    let still = f.state.primary_pty(sid(IDLE)).expect("still live");
    assert!(Arc::ptr_eq(&pty, &still), "the same process");
    assert_eq!(f.lifecycle_of(IDLE).await, "running");
}

/// Review A (M5): the approval is for the process the user was asked about. A session stopped and
/// started again while the prompt waits is another process, and the interrupt does not reach it.
// unix-only: the fixture's sessions are `#!/bin/sh` stand-ins.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_interrupt_allowed_after_the_process_was_replaced_is_a_conflict() {
    let f = Fixture::new().await;
    f.start_live(IDLE).await;
    let asked_about = f.state.primary_pty(sid(IDLE)).expect("running");
    let mut window = fake_window(&f.state);
    let (addr, key) = (f.addr, credential(&f.state, sid(CALLER)));
    let call =
        tokio::spawn(async move { call_err(addr, &key, "interrupt_session", target(IDLE)).await });
    let (id, _) = next_prompt(&mut window).await;

    assert!(f.state.stop_session(sid(IDLE)));
    f.start_live(IDLE).await;
    let replaced = f.state.primary_pty(sid(IDLE)).expect("running again");
    assert!(!Arc::ptr_eq(&asked_about, &replaced), "another process");
    f.state.answer_confirmation(id, true);

    let error = tokio::time::timeout(Duration::from_secs(5), call)
        .await
        .expect("a reply within 5 s")
        .unwrap();
    assert_eq!(error["category"], "conflict", "{error}");
    assert_eq!(f.lifecycle_of(IDLE).await, "running");
}

/// U187 (FR-012a): interrupting a session that is not running is a conflict, asked of nobody.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn interrupt_session_on_a_session_that_is_not_running_is_a_conflict() {
    let f = Fixture::new().await;
    let asked = answering_window(&f.state, true);
    let error = f.err(CALLER, "interrupt_session", target(IDLE)).await;
    assert_eq!(error["category"], "conflict", "{error}");
    assert_eq!(asked.load(Ordering::SeqCst), 0);
}

/// A15 (US3 s3; FR-009): a worktree with a live session is not deleted unless stopping it was
/// asked for; the refusal names the session, nobody is asked, and nothing changes.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn delete_worktree_with_live_sessions_and_no_stop_sessions_is_a_conflict_naming_them() {
    let f = Fixture::new().await;
    f.start(IN_C).await;
    let asked = answering_window(&f.state, true);

    let error = f
        .err(CALLER, "delete_worktree", json!({"worktree": "c"}))
        .await;

    assert_eq!(error["category"], "conflict", "{error}");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains(&sid(IN_C).0.to_string()),
        "names the live session: {error}"
    );
    assert_eq!(asked.load(Ordering::SeqCst), 0, "no prompt for a conflict");
    assert!(f.worktree_dir("c").is_dir(), "the worktree is still there");
    assert!(f.has_branch("c"), "its branch is still there");
    assert!(
        f.state.live_session(sid(IN_C)).is_some(),
        "its session runs"
    );
    assert!(f.worktree_refs().await.contains(&"c".to_string()));
}

/// U188, U189 (FR-009, FR-011): an allowed delete with `stop_sessions` stops the worktree's
/// sessions, removes it and, by default, its branch; every window sees it go.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_allowed_delete_worktree_stops_its_sessions_and_removes_it_and_its_branch() {
    let f = Fixture::new().await;
    f.start(IN_C).await;
    let asked = answering_window(&f.state, true);
    let mut window = fake_window(&f.state);

    let out = f
        .ok(
            CALLER,
            "delete_worktree",
            json!({"worktree": "c", "stop_sessions": true}),
        )
        .await;

    assert_eq!(out["removed"], "c", "{out}");
    assert_eq!(out["branch_deleted"], true, "{out}");
    assert_eq!(out["leftovers"], json!([]), "{out}");
    assert_eq!(asked.load(Ordering::SeqCst), 1, "the user was asked once");
    assert!(
        f.state.live_session(sid(IN_C)).is_none(),
        "its session stopped"
    );
    assert!(!f.worktree_dir("c").exists(), "the worktree is gone");
    assert!(!f.has_branch("c"), "its branch is gone");
    assert!(!f.worktree_refs().await.contains(&"c".to_string()));
    assert!(
        window_sees(&mut window, WINDOW_BOUND, |c| {
            c.projects
                .iter()
                .all(|p| p.worktrees.iter().all(|w| w.dir_name != "c"))
        })
        .await,
        "every window sees it gone"
    );
}

/// U190: `delete_branch: false` keeps the branch.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_allowed_delete_worktree_without_delete_branch_keeps_the_branch() {
    let f = Fixture::new().await;
    answering_window(&f.state, true);
    let out = f
        .ok(
            CALLER,
            "delete_worktree",
            json!({"worktree": "d", "delete_branch": false}),
        )
        .await;
    assert_eq!(out["removed"], "d", "{out}");
    assert_eq!(out["branch_deleted"], false, "{out}");
    assert!(!f.worktree_dir("d").exists());
    assert!(f.has_branch("d"), "the branch is kept");
}

/// U191, U192 (FR-006, EC-8): an allowed delete archives the session and its credential stops
/// answering.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_allowed_delete_session_archives_it_and_revokes_its_credential() {
    let f = Fixture::new().await;
    let key = credential(&f.state, sid(FAILED));
    let asked = answering_window(&f.state, true);
    let mut window = fake_window(&f.state);

    let out = f.ok(CALLER, "delete_session", target(FAILED)).await;

    assert_eq!(out, json!({}));
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    assert!(
        window_sees(&mut window, WINDOW_BOUND, |c| {
            lifecycle_in(c, sid(FAILED)).is_none()
        })
        .await,
        "every window sees it gone within 2 s (SC-003)"
    );
    let error = f.err(CALLER, "get_session", target(FAILED)).await;
    assert_eq!(error["category"], "not_found", "archived: {error}");
    let request = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}).to_string();
    let (status, _) = post_mcp(f.addr, Some(&key), &request).await;
    assert_eq!(status, 401, "the deleted session's credential is refused");
}

/// FR-006: an allowed delete of a RUNNING session ends its process, drops it from the catalog and
/// tells every window.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_allowed_delete_session_on_a_running_session_ends_its_process() {
    let f = Fixture::new().await;
    f.start_live(IDLE).await;
    let pty = f.state.primary_pty(sid(IDLE)).expect("running");
    assert!(pty.is_alive(), "the stand-in shell runs before the delete");
    let asked = answering_window(&f.state, true);
    let mut window = fake_window(&f.state);

    let out = f.ok(CALLER, "delete_session", target(IDLE)).await;

    assert_eq!(out, json!({}));
    assert_eq!(asked.load(Ordering::SeqCst), 1, "the user was asked once");
    assert!(f.state.live_session(sid(IDLE)).is_none(), "no process left");
    let mut ended = false;
    for _ in 0..100 {
        if !pty.is_alive() {
            ended = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(ended, "the process was killed");
    let error = f.err(CALLER, "get_session", target(IDLE)).await;
    assert_eq!(error["category"], "not_found", "gone: {error}");
    assert!(
        window_sees(&mut window, WINDOW_BOUND, |c| {
            lifecycle_in(c, sid(IDLE)).is_none()
        })
        .await,
        "every window sees it gone within 2 s (SC-003)"
    );
}

/// U193 (EC-4): of two agents deleting one worktree, the one asked second is told it is gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn of_two_agents_deleting_one_worktree_the_second_is_not_found() {
    let f = Fixture::new().await;
    let mut window = fake_window(&f.state);
    let args = json!({"worktree": "d"});
    let first = {
        let (addr, key, args) = (f.addr, credential(&f.state, sid(CALLER)), args.clone());
        tokio::spawn(async move { call_tool(addr, &key, "delete_worktree", args).await })
    };
    let (first_id, _) = next_prompt(&mut window).await;
    let second = {
        let (addr, key, args) = (f.addr, credential(&f.state, sid(IDLE)), args.clone());
        tokio::spawn(async move { call_tool(addr, &key, "delete_worktree", args).await })
    };
    let (_second_id, _) = next_prompt(&mut window).await;

    f.state.answer_confirmation(first_id, true);

    let first = first.await.unwrap();
    assert_eq!(first["isError"], json!(false), "{first}");
    let second = second.await.unwrap();
    assert_eq!(second["isError"], json!(true), "{second}");
    assert_eq!(
        second["structuredContent"]["error"]["category"], "not_found",
        "{second}"
    );
}

/// A16 (US3 s4; FR-014): each destructive tool on another target asks every window first, and
/// nothing changes while it waits or when the user declines.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_destructive_tool_waits_for_the_user_and_a_decline_changes_nothing() {
    let f = Fixture::new().await;
    f.start_live(IDLE).await;
    let running = f.state.primary_pty(sid(IDLE)).expect("running");
    // The label each prompt must name: the session's own label, or the worktree's display name.
    let label_of = |n: u128| {
        let f = &f;
        async move {
            let got = f
                .ok(
                    CALLER,
                    "get_session",
                    json!({"session": sid(n).0.to_string()}),
                )
                .await;
            got["label"].as_str().unwrap().to_string()
        }
    };
    let (idle_label, failed_label) = (label_of(IDLE).await, label_of(FAILED).await);
    let cases = [
        ("stop_session", target(IDLE), idle_label.clone()),
        ("interrupt_session", target(IDLE), idle_label),
        ("delete_session", target(FAILED), failed_label),
        (
            "delete_worktree",
            json!({"worktree": "d", "stop_sessions": true}),
            f.display_name_of("d").await,
        ),
    ];
    for (tool, args, label) in cases {
        let mut window = fake_window(&f.state);
        let call = {
            let (addr, key, args) = (f.addr, credential(&f.state, sid(CALLER)), args.clone());
            tokio::spawn(async move { call_tool(addr, &key, tool, args).await })
        };
        let (id, prompt) = next_prompt(&mut window).await;
        let DaemonMsg::ConfirmationRequested {
            caller,
            target_label,
            ..
        } = &prompt
        else {
            unreachable!()
        };
        assert_eq!(*caller, sid(CALLER), "{tool}: names the caller");
        assert_eq!(*target_label, label, "{tool}: names the target");
        // Waiting: nothing has changed yet.
        assert!(!call.is_finished(), "{tool} waits for the answer");
        assert!(f.state.live_session(sid(IDLE)).is_some(), "{tool}");
        f.state.answer_confirmation(id, false);
        let result = call.await.unwrap();
        assert_eq!(result["isError"], json!(true), "{tool}: {result}");
        let error = &result["structuredContent"]["error"];
        assert_eq!(error["category"], "refused_by_policy", "{tool}: {error}");
        assert_eq!(
            error["message"],
            format!("declined by the user (request {id})"),
            "{tool}"
        );
    }
    let still = f.state.primary_pty(sid(IDLE)).expect("still running");
    assert!(Arc::ptr_eq(&running, &still), "the same process");
    assert_eq!(f.lifecycle_of(FAILED).await, "failed", "not deleted");
    assert!(f.worktree_dir("d").is_dir(), "not deleted");
}

/// FR-014: with no window to ask, a destructive request needs confirmation and changes nothing.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_no_window_a_destructive_request_needs_confirmation() {
    let f = Fixture::new().await;
    f.start_live(IDLE).await;
    let error = f.err(CALLER, "stop_session", target(IDLE)).await;
    assert_eq!(error["category"], "needs_confirmation", "{error}");
    assert!(f.state.live_session(sid(IDLE)).is_some(), "still running");
}

/// A17 (US3 s5; FR-015, #1602 FR-011): a session may not interrupt, read or type into itself;
/// nobody is asked and nothing changes. (Its own stop and delete are allowed since #1602: see
/// `self_stop_*` and `self_delete_*`.)
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn self_targets_of_the_other_tools_are_refused_without_a_prompt() {
    let f = Fixture::new().await;
    let asked = answering_window(&f.state, true);
    for (tool, args) in [
        ("interrupt_session", target(CALLER)),
        ("read_session_output", target(CALLER)),
        (
            "send_session_input",
            json!({"session": sid(CALLER).0.to_string(), "text": "hi"}),
        ),
    ] {
        let error = f.err(CALLER, tool, args.clone()).await;
        assert_eq!(error["category"], "invalid_input", "{tool} {args}: {error}");
    }
    assert_eq!(asked.load(Ordering::SeqCst), 0, "no prompt for a refusal");
    assert!(f.worktree_dir("b").is_dir());
    assert_eq!(f.lifecycle_of(CALLER).await, "idle");
}

/// Wait until `f` no longer knows session `n` (deleted), within 5 s.
async fn gone_from_catalog(f: &Fixture, n: u128) -> bool {
    wait_until(Duration::from_secs(5), || {
        lifecycle_in(&f.state.catalog_snapshot(), sid(n)).is_none()
    })
    .await
}

/// Wait until session `n` has no live process, within 5 s.
async fn stopped(f: &Fixture, n: u128) -> bool {
    wait_until(Duration::from_secs(5), || {
        f.state.live_session(sid(n)).is_none()
    })
    .await
}

/// #1602 US4 s1 (FR-011): a session stops itself by an omitted id or its own; the prompt names it
/// as caller and target, the result says "scheduled", and then it is idle and resumable.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_accepted_self_stop_replies_scheduled_then_stops_the_session() {
    for args in [json!({}), target(IDLE)] {
        let f = Fixture::new().await;
        f.start_live(IDLE).await;
        let mut window = fake_window(&f.state);
        let st = Arc::clone(&f.state);
        let prompt = tokio::spawn(async move {
            let (id, msg) = next_prompt(&mut window).await;
            st.answer_confirmation(id, true);
            msg
        });

        let out = f.ok(IDLE, "stop_session", args).await;

        assert_eq!(out, json!({"scheduled": true}));
        let DaemonMsg::ConfirmationRequested { self_targeted, .. } = prompt.await.unwrap() else {
            unreachable!()
        };
        assert!(self_targeted, "the prompt says the session ends itself");
        assert!(stopped(&f, IDLE).await, "it was stopped");
        assert_eq!(f.lifecycle_of(IDLE).await, "idle");
        assert!(f.worktree_dir("b").is_dir(), "its worktree is untouched");
    }
}

/// #1602 US4 s2 (FR-011): a session deletes itself; the result comes first, then it is gone.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_accepted_self_delete_session_replies_scheduled_then_removes_the_session() {
    for args in [json!({}), target(IDLE)] {
        let f = Fixture::new().await;
        f.start_live(IDLE).await;
        answering_window(&f.state, true);

        let out = f.ok(IDLE, "delete_session", args).await;

        assert_eq!(out, json!({"scheduled": true}));
        assert!(gone_from_catalog(&f, IDLE).await, "the session is deleted");
        assert!(f.state.live_session(sid(IDLE)).is_none());
        assert!(f.worktree_dir("b").is_dir(), "its worktree is untouched");
    }
}

/// #1602 US4 s3: a decline and a missing window leave the session running.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_declined_or_unasked_self_stop_or_delete_keeps_the_session_running() {
    let f = Fixture::new().await;
    f.start_live(IDLE).await;
    for tool in ["stop_session", "delete_session"] {
        let none = f.err(IDLE, tool, json!({})).await;
        assert_eq!(none["category"], "needs_confirmation", "{none}");
    }
    let asked = answering_window(&f.state, false);
    for tool in ["stop_session", "delete_session"] {
        let declined = f.err(IDLE, tool, json!({})).await;
        assert_eq!(declined["category"], "refused_by_policy", "{declined}");
    }
    assert_eq!(asked.load(Ordering::SeqCst), 2);
    assert!(
        !wait_until(Duration::from_secs(1), || f
            .state
            .live_session(sid(IDLE))
            .is_none())
        .await,
        "a declined stop or delete must not stop the session later"
    );
    assert!(f.state.live_session(sid(IDLE)).is_some(), "still running");
    assert_eq!(f.lifecycle_of(IDLE).await, "running");
}

/// #1602 FR-016: a Default session stops itself; no worktree is touched.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_default_session_stops_itself_and_touches_no_worktree() {
    let f = Fixture::new().await;
    f.start(DEFAULT_SHELL).await;
    answering_window(&f.state, true);

    let out = f.ok(DEFAULT_SHELL, "stop_session", json!({})).await;

    assert_eq!(out, json!({"scheduled": true}));
    assert!(stopped(&f, DEFAULT_SHELL).await);
    for w in ["b", "c", "d"] {
        assert!(f.worktree_dir(w).is_dir(), "{w}");
    }
}

/// #2327 (US1 s1/s5; FR-001, FR-016): `ROOT`, a Default session, deletes `worktree` and the window
/// allows: the user was asked once, the folder, the branch and the catalog entry every window sees
/// are gone, exactly as for a worktree caller.
async fn assert_a_default_session_deletes(f: &Fixture, worktree: &str) {
    let asked = answering_window(&f.state, true);
    let mut window = fake_window(&f.state);

    let out = f
        .ok(ROOT, "delete_worktree", json!({"worktree": worktree}))
        .await;

    assert_eq!(out["removed"], worktree, "{out}");
    assert_eq!(out["branch_deleted"], true, "{out}");
    assert_eq!(asked.load(Ordering::SeqCst), 1, "the user was asked once");
    assert!(!f.worktree_dir(worktree).exists(), "the worktree is gone");
    assert!(!f.has_branch(worktree), "its branch is gone");
    assert!(
        window_sees(&mut window, WINDOW_BOUND, |c| {
            c.projects
                .iter()
                .all(|p| p.worktrees.iter().all(|w| w.dir_name != worktree))
        })
        .await,
        "every window sees it gone"
    );
}

/// #2327 (US1 s1; FR-001): a Default session deletes a worktree once the user allows it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_default_session_deletes_a_worktree_the_user_allows() {
    let f = Fixture::new().await;
    assert_a_default_session_deletes(&f, "d").await;
}

/// #2327 (US1 s5; FR-016): a worktree with no recorded parent, as one the user made by hand, gets
/// the same dialog and the same removal.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_default_session_deletes_a_worktree_with_no_recorded_parent() {
    let f = Fixture::new().await;
    add_worktree(f.project(), "e");
    f.state.refresh_worktrees(f.project());
    assert!(f.worktree_dir("e").is_dir());
    assert_a_default_session_deletes(&f, "e").await;
}

/// #2327 (US1 s2; FR-003): a declined or unanswered delete from a Default session changes nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_default_sessions_delete_declined_or_unanswered_leaves_the_worktree() {
    let untouched = |f: &Fixture| {
        assert!(f.worktree_dir("d").is_dir(), "the worktree is still there");
        assert!(f.has_branch("d"), "its branch is still there");
    };
    let f = Fixture::new().await;

    let error = f
        .err(ROOT, "delete_worktree", json!({"worktree": "d"}))
        .await;
    assert_eq!(error["category"], "needs_confirmation", "{error}");
    untouched(&f);

    let asked = answering_window(&f.state, false);
    let error = f
        .err(ROOT, "delete_worktree", json!({"worktree": "d"}))
        .await;
    assert_eq!(error["category"], "refused_by_policy", "{error}");
    assert_eq!(error["confirmation"]["outcome"], "declined", "{error}");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .starts_with("declined by the user (request "),
        "{error}"
    );
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    untouched(&f);
    assert!(f.worktree_refs().await.contains(&"d".to_string()));
}

/// #2327 (US1 s3; FR-004, FR-005): the live-session guard holds a Default caller as it holds a
/// worktree caller: a conflict without `stop_sessions`, nobody asked; with it, stop then remove.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_default_session_is_held_by_the_live_session_guard() {
    let f = Fixture::new().await;
    f.start(IN_C).await;
    let asked = answering_window(&f.state, true);

    let error = f
        .err(ROOT, "delete_worktree", json!({"worktree": "c"}))
        .await;

    assert_eq!(error["category"], "conflict", "{error}");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains(&sid(IN_C).0.to_string()),
        "names the live session: {error}"
    );
    assert_eq!(asked.load(Ordering::SeqCst), 0, "no prompt for a conflict");
    assert!(f.worktree_dir("c").is_dir(), "the worktree is still there");
    assert!(
        f.state.live_session(sid(IN_C)).is_some(),
        "its session runs"
    );

    let out = f
        .ok(
            ROOT,
            "delete_worktree",
            json!({"worktree": "c", "stop_sessions": true}),
        )
        .await;

    assert_eq!(out["removed"], "c", "{out}");
    assert_eq!(asked.load(Ordering::SeqCst), 1, "the user was asked once");
    assert!(
        f.state.live_session(sid(IN_C)).is_none(),
        "its session stopped"
    );
    assert!(!f.worktree_dir("c").exists(), "the worktree is gone");
}

/// #2327 (US1 s4; FR-004): `default` cannot be deleted by a Default caller either; nobody is asked.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_default_session_cannot_delete_default() {
    let f = Fixture::new().await;
    let asked = answering_window(&f.state, true);
    let error = f
        .err(ROOT, "delete_worktree", json!({"worktree": "default"}))
        .await;
    assert_eq!(error["category"], "invalid_input", "{error}");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("cannot be deleted"),
        "{error}"
    );
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    assert!(
        f.project().join(".git").exists(),
        "the project is untouched"
    );
    for w in ["b", "c", "d"] {
        assert!(f.worktree_dir(w).is_dir(), "{w}");
    }
}

/// #2327 (spec edge case; FR-014): two Default sessions delete one worktree; the first answer
/// removes it once, the other request is not found and its dialog is withdrawn.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_default_sessions_deleting_one_worktree_remove_it_once() {
    let f = Fixture::new().await;
    let mut window = fake_window(&f.state);
    let args = json!({"worktree": "d"});
    let call_from = |n: u128| {
        let (addr, key, args) = (f.addr, credential(&f.state, sid(n)), args.clone());
        tokio::spawn(async move { call_tool(addr, &key, "delete_worktree", args).await })
    };
    let first = call_from(ROOT);
    let (first_id, _) = next_prompt(&mut window).await;
    let second = call_from(DEFAULT_SHELL);
    let (second_id, _) = next_prompt(&mut window).await;

    f.state.answer_confirmation(first_id, true);

    let first = first.await.unwrap();
    assert_eq!(first["isError"], json!(false), "{first}");
    let second = second.await.unwrap();
    assert_eq!(second["isError"], json!(true), "{second}");
    assert_eq!(
        second["structuredContent"]["error"]["category"], "not_found",
        "{second}"
    );
    let withdrawn = async {
        while let Some(frame) = window.recv().await {
            if let Frame::Control(DaemonMsg::ConfirmationWithdrawn { id }) = frame {
                if id == second_id {
                    return;
                }
            }
        }
        panic!("window closed");
    };
    tokio::time::timeout(Duration::from_secs(5), withdrawn)
        .await
        .expect("the second dialog is withdrawn within 5 s");
    assert!(!f.worktree_dir("d").exists(), "removed");
    for w in ["b", "c"] {
        assert!(
            f.worktree_dir(w).is_dir(),
            "no other worktree is removed: {w}"
        );
    }
}

/// Scope (FR-010): an unknown target is not found before anybody is asked.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unknown_target_is_not_found_without_a_prompt() {
    let f = Fixture::new().await;
    let asked = answering_window(&f.state, true);
    for (tool, args) in [
        ("stop_session", target(99)),
        ("interrupt_session", target(99)),
        ("delete_session", target(99)),
        ("delete_worktree", json!({"worktree": "nope"})),
    ] {
        let error = f.err(CALLER, tool, args).await;
        assert_eq!(error["category"], "not_found", "{tool}: {error}");
    }
    assert_eq!(asked.load(Ordering::SeqCst), 0);
}

/// U168, U171: the protocol's `SessionStop` ends the processes and now tells every window the
/// session is `Idle`.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_protocol_session_stop_ends_the_processes_and_broadcasts_idle() {
    let f = Fixture::new().await;
    f.start_live(IDLE).await;
    let mut window = fake_window(&f.state);
    let mut client = connect(&f.state).await;

    client
        .send(Frame::Control(ClientMsg::SessionStop {
            session: sid(IDLE),
        }))
        .await
        .unwrap();

    assert!(
        window_sees(&mut window, WINDOW_BOUND, |c| {
            lifecycle_in(c, sid(IDLE)) == Some(WireLifecycle::Idle)
        })
        .await,
        "every window sees it idle"
    );
    assert!(f.state.live_session(sid(IDLE)).is_none(), "no process left");
    drop(client);
}

/// Review A: stopping a `Failed` session keeps it `Failed` with its reason, and stopping a deleted
/// (archived) session reports it unknown instead of reviving its lifecycle.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_keeps_a_failed_session_failed_and_does_not_touch_a_deleted_one() {
    let f = Fixture::new().await;

    assert!(
        f.state.stop_session(sid(FAILED)),
        "a failed session is known"
    );
    assert!(matches!(
        lifecycle_in(&f.state.catalog_snapshot(), sid(FAILED)),
        Some(WireLifecycle::Failed { .. })
    ));

    f.state.delete_session(sid(IDLE)).unwrap();
    assert!(
        !f.state.stop_session(sid(IDLE)),
        "a deleted session is not stopped"
    );
}

/// Poll until `path` no longer exists, up to 15 s.
async fn gone_within(path: &std::path::Path) -> bool {
    wait_until(Duration::from_secs(15), || !path.exists()).await
}

/// Poll until branch `name` no longer exists, up to 15 s: the removal deletes the directory first
/// and the branch a moment later, so a single check right after the directory goes is racy (#2576).
async fn branch_gone_within(f: &Fixture, name: &str) -> bool {
    wait_until(Duration::from_secs(15), || !f.has_branch(name)).await
}

/// #1602 US1 s1, s2 (SC-001, FR-003, FR-008): the caller deletes its own worktree; the prompt says
/// the asking session ends, the result says "scheduled", and afterwards the directory and branch
/// are gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_accepted_self_delete_replies_scheduled_then_removes_the_worktree_and_branch() {
    let f = Fixture::new().await;
    let mut window = fake_window(&f.state);
    let st = Arc::clone(&f.state);
    let prompt = tokio::spawn(async move {
        let (id, msg) = next_prompt(&mut window).await;
        st.answer_confirmation(id, true);
        msg
    });

    let out = f
        .ok(
            CALLER,
            "delete_worktree",
            json!({"worktree": "b", "stop_sessions": true}),
        )
        .await;

    assert_eq!(out["scheduled"], true, "{out}");
    assert_eq!(out["removed"], "b", "{out}");
    assert_eq!(out["branch_will_be_deleted"], true, "{out}");
    assert!(
        out["directory"].as_str().unwrap().ends_with('b'),
        "names the directory: {out}"
    );
    let DaemonMsg::ConfirmationRequested {
        self_targeted,
        operation,
        ..
    } = prompt.await.unwrap()
    else {
        unreachable!()
    };
    assert!(self_targeted, "the dialog says the asking session ends");
    assert!(matches!(
        operation,
        micold_core::platform::protocol::messages::ConfirmOperation::DeleteWorktree {
            stop_sessions: true,
            ..
        }
    ));
    assert!(gone_within(&f.worktree_dir("b")).await, "the worktree goes");
    assert!(branch_gone_within(&f, "b").await, "its branch goes");
}

/// #1602 US1 s3: `delete_branch: false` keeps the branch.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_accepted_self_delete_without_delete_branch_keeps_the_branch() {
    let f = Fixture::new().await;
    answering_window(&f.state, true);
    let out = f
        .ok(
            CALLER,
            "delete_worktree",
            json!({"worktree": "b", "stop_sessions": true, "delete_branch": false}),
        )
        .await;
    assert_eq!(out["branch_will_be_deleted"], false, "{out}");
    assert!(gone_within(&f.worktree_dir("b")).await);
    assert!(f.has_branch("b"), "the branch is kept");
}

/// #1602 US1 s4, s5 (SC-002): a decline and a missing window change nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_declined_or_unasked_self_delete_changes_nothing() {
    let f = Fixture::new().await;
    let args = json!({"worktree": "b", "stop_sessions": true});
    let none = f.err(CALLER, "delete_worktree", args.clone()).await;
    assert_eq!(none["category"], "needs_confirmation", "{none}");
    let asked = answering_window(&f.state, false);
    let declined = f.err(CALLER, "delete_worktree", args).await;
    assert_eq!(declined["category"], "refused_by_policy", "{declined}");
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    assert!(
        !wait_until(Duration::from_secs(1), || !f.worktree_dir("b").is_dir()).await,
        "a declined delete must not remove the worktree later"
    );
    assert!(f.worktree_dir("b").is_dir());
    assert!(f.has_branch("b"));
}

/// #1602 US1 s6: the caller is a live session of its worktree, so without `stop_sessions` the
/// call is the live-sessions conflict and nobody is asked.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_self_delete_without_stop_sessions_is_the_live_sessions_conflict() {
    let f = Fixture::new().await;
    f.start_live(IDLE).await;
    let asked = answering_window(&f.state, true);
    let error = f
        .err(CALLER, "delete_worktree", json!({"worktree": "b"}))
        .await;
    assert_eq!(error["category"], "conflict", "{error}");
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    assert!(f.worktree_dir("b").is_dir());
    if let Some(pty) = f.state.live_session(sid(IDLE)) {
        let _ = pty.kill();
    }
}

/// #1602 R6, SC-006: a file handle open inside the worktree, released 4 s after the accept (longer
/// than the removal's retry window of about 3 s), must not leave the directory behind. Only Windows
/// refuses to delete an open directory, so its CI job is the proof.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_self_delete_removes_the_worktree_although_a_handle_stays_open_for_four_seconds() {
    let f = Fixture::new().await;
    answering_window(&f.state, true);
    let held = std::fs::File::create(f.worktree_dir("b").join("held.txt")).unwrap();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(4)).await;
        drop(held);
    });
    let out = f
        .ok(
            CALLER,
            "delete_worktree",
            json!({"worktree": "b", "stop_sessions": true}),
        )
        .await;
    assert_eq!(out["scheduled"], true, "{out}");
    assert!(
        gone_within(&f.worktree_dir("b")).await,
        "the worktree is gone after the handle closes"
    );
}

/// Send a self-delete of worktree `b` as CALLER on a raw connection (with a shell of `b` running
/// and a window that allows it), returning the connection once the daemon has written its reply.
#[cfg(unix)]
fn self_delete_request(f: &Fixture) -> String {
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
        "name": "delete_worktree", "arguments": {"worktree": "b", "stop_sessions": true}}})
    .to_string();
    format!(
        "POST /mcp HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\n\
         Authorization: Bearer {}\r\nContent-Length: {}\r\n\r\n{body}",
        f.addr,
        credential(&f.state, sid(CALLER)),
        body.len()
    )
}

#[cfg(unix)]
async fn raw_self_delete(f: &Fixture) -> (tokio::net::TcpStream, String) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    f.start_live(IDLE).await;
    answering_window(&f.state, true);
    let request = self_delete_request(f);
    let mut stream = tokio::net::TcpStream::connect(f.addr).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    // The daemon half-closes after its reply, so this ends with the reply; our side stays open.
    let mut reply = Vec::new();
    stream.read_to_end(&mut reply).await.unwrap();
    (stream, String::from_utf8_lossy(&reply).into_owned())
}

/// #1602 FR-003 (R2): the reply is written first, and the daemon waits for the agent to close its
/// side (at most 2 s) before it stops the sessions.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_self_delete_stops_the_sessions_only_after_the_reply_and_the_peer_close() {
    let f = Fixture::new().await;
    let (stream, reply) = raw_self_delete(&f).await;
    assert!(reply.contains("scheduled"), "{reply}");
    assert!(
        !wait_until(Duration::from_secs(1), || {
            f.state.live_session(sid(IDLE)).is_none() || !f.worktree_dir("b").is_dir()
        })
        .await,
        "nothing is stopped while the agent has not closed its side"
    );
    drop(stream);
    assert!(gone_within(&f.worktree_dir("b")).await);
    assert!(
        wait_until(Duration::from_secs(15), || f
            .state
            .live_session(sid(IDLE))
            .is_none())
        .await
    );
}

/// #1602 R2: without a close, the daemon acts after the 2 s grace anyway.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_self_delete_runs_after_the_grace_when_the_agent_never_closes() {
    let f = Fixture::new().await;
    let (_stream, _reply) = raw_self_delete(&f).await;
    assert!(gone_within(&f.worktree_dir("b")).await, "{}", "after 2 s");
}

/// #1602 R2: an agent that hangs up after the user accepted, without reading, still has the
/// confirmed removal done.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hangup_after_the_accept_still_runs_the_removal() {
    use tokio::io::AsyncWriteExt;
    let f = Fixture::new().await;
    let mut window = fake_window(&f.state);
    let mut stream = tokio::net::TcpStream::connect(f.addr).await.unwrap();
    stream
        .write_all(self_delete_request(&f).as_bytes())
        .await
        .unwrap();
    let (id, _) = next_prompt(&mut window).await;
    f.state.answer_confirmation(id, true);
    drop(stream);
    assert!(gone_within(&f.worktree_dir("b")).await);
}

/// #1602 FR-005: the caller closes while the prompt is pending, so nothing is removed or stopped.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hangup_while_the_prompt_is_pending_removes_nothing() {
    use tokio::io::AsyncWriteExt;
    let f = Fixture::new().await;
    f.start_live(IDLE).await;
    let mut window = fake_window(&f.state);
    let mut stream = tokio::net::TcpStream::connect(f.addr).await.unwrap();
    stream
        .write_all(self_delete_request(&f).as_bytes())
        .await
        .unwrap();
    next_prompt(&mut window).await;
    drop(stream);
    let withdrawn = async {
        while let Some(frame) = window.recv().await {
            if matches!(
                frame,
                Frame::Control(DaemonMsg::ConfirmationWithdrawn { .. })
            ) {
                return;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(5), withdrawn)
        .await
        .expect("the pending prompt is withdrawn after the hangup");
    assert!(f.worktree_dir("b").is_dir() && f.has_branch("b"));
    assert!(f.state.live_session(sid(IDLE)).is_some());
}

/// Accept a self-delete of worktree `b` (stopping its sessions) and return the `DeferredActionFailed`
/// every window then gets as `(subject, reason)`.
async fn self_delete_failure(f: &Fixture) -> (String, String) {
    let mut window = fake_window(&f.state);
    let st = Arc::clone(&f.state);
    let notice = tokio::spawn(async move {
        let wait = async {
            while let Some(frame) = window.recv().await {
                match frame {
                    Frame::Control(DaemonMsg::ConfirmationRequested { id, .. }) => {
                        st.answer_confirmation(id, true)
                    }
                    Frame::Control(msg @ DaemonMsg::DeferredActionFailed { .. }) => return msg,
                    _ => {}
                }
            }
            panic!("window closed");
        };
        tokio::time::timeout(Duration::from_secs(15), wait)
            .await
            .expect("a failure notice within 15 s")
    });
    let out = f
        .ok(
            CALLER,
            "delete_worktree",
            json!({"worktree": "b", "stop_sessions": true}),
        )
        .await;
    assert_eq!(out["scheduled"], true, "{out}");
    let DaemonMsg::DeferredActionFailed {
        subject, reason, ..
    } = notice.await.unwrap()
    else {
        unreachable!()
    };
    (subject, reason)
}

/// #1602 FR-009 (R5): a deferred removal that fails is reported to every window, naming the
/// worktree and the reason, and leaves the worktree where it was. A locked worktree makes git
/// refuse the removal for every user, root included.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_deferred_removal_is_broadcast_to_every_window() {
    let f = Fixture::new().await;
    git(
        f.project(),
        &[
            "worktree",
            "lock",
            "--reason",
            "held",
            ".claude/worktrees/b",
        ],
    );

    let (subject, reason) = self_delete_failure(&f).await;

    assert_eq!(subject, "b");
    assert!(
        reason.starts_with("git failed to remove the worktree:") && reason.contains("lock"),
        "{reason}"
    );
    assert!(f.worktree_dir("b").is_dir(), "the worktree is still there");
}

/// #1602 FR-009 (T004): the worktree goes but its branch cannot be deleted (a stale ref lock), so
/// the windows are told, naming the worktree.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_self_delete_whose_branch_cannot_be_deleted_is_reported_to_every_window() {
    let f = Fixture::new().await;
    std::fs::write(f.project().join(".git/refs/heads/b.lock"), "").unwrap();

    let (subject, reason) = self_delete_failure(&f).await;

    assert_eq!(subject, "b");
    assert_eq!(
        reason,
        "the worktree was removed but its branch could not be deleted"
    );
    assert!(!f.worktree_dir("b").exists(), "the worktree is removed");
    assert!(f.has_branch("b"), "the branch stays");
}

// ---------------------------------------------------------------------------------------------
// M2 (#1602, FR-006, FR-013, SC-003): the delete prompt lists what would be lost.
// ---------------------------------------------------------------------------------------------

/// The loss the prompt of `delete_worktree` for `worktree` carries; the user declines.
async fn prompt_loss_for(
    f: &Fixture,
    worktree: &str,
    stop_sessions: bool,
) -> (ConfirmOperation, Option<LossSummary>) {
    let mut window = fake_window(&f.state);
    let (prompt, _) = tokio::join!(
        async {
            let (id, msg) = next_prompt(&mut window).await;
            f.state.answer_confirmation(id, false);
            msg
        },
        f.err(
            CALLER,
            "delete_worktree",
            json!({"worktree": worktree, "stop_sessions": stop_sessions}),
        )
    );
    let DaemonMsg::ConfirmationRequested {
        operation, loss, ..
    } = prompt
    else {
        unreachable!()
    };
    (operation, loss)
}

/// Mark every commit so far as pushed: a remote-tracking ref at `HEAD`, as a fetch leaves.
fn mark_pushed(f: &Fixture) {
    git(
        f.project(),
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
}

/// Scenarios 1, 2, 5 and the live-sessions line: another worktree's prompt lists its edited and
/// untracked files and its unpushed commits, and its operation says the sessions stop.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_prompt_lists_changed_files_and_unpushed_commits_of_another_worktree() {
    let f = Fixture::new().await;
    mark_pushed(&f);
    let d = f.worktree_dir("d");
    std::fs::write(d.join("untracked.txt"), "u").unwrap();
    std::fs::write(d.join("edited.txt"), "1").unwrap();
    git(&d, &["add", "edited.txt"]);
    git(&d, &["commit", "-q", "-m", "add edited"]);
    std::fs::write(d.join("edited.txt"), "2").unwrap();

    let (operation, loss) = prompt_loss_for(&f, "d", true).await;

    assert!(matches!(
        operation,
        ConfirmOperation::DeleteWorktree {
            stop_sessions: true,
            ..
        }
    ));
    let loss = loss.expect("a worktree delete carries its loss");
    let mut files = loss.files.clone();
    files.sort();
    assert_eq!(files, ["edited.txt", "untracked.txt"], "{loss:?}");
    assert_eq!(loss.commits.len(), 1, "{loss:?}");
    assert_eq!(loss.commits[0].subject, "add edited");
    assert!(!loss.unreadable);
    assert!(f.worktree_dir("d").exists(), "declining changed nothing");
}

/// Scenario 3: a clean, fully pushed worktree has an empty loss, which the dialog shows as nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_prompt_of_a_clean_pushed_worktree_lists_nothing() {
    let f = Fixture::new().await;
    mark_pushed(&f);
    let (_, loss) = prompt_loss_for(&f, "d", false).await;
    assert!(loss.expect("Some").is_empty());
}

/// SC-003: more than 50 files are bounded, with the rest counted.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_prompt_bounds_the_file_list_and_counts_the_rest() {
    let f = Fixture::new().await;
    mark_pushed(&f);
    for i in 0..53 {
        std::fs::write(f.worktree_dir("d").join(format!("f{i:02}.txt")), "x").unwrap();
    }
    let (_, loss) = prompt_loss_for(&f, "d", false).await;
    let loss = loss.expect("Some");
    assert_eq!((loss.files.len(), loss.files_more), (50, 3));
}

/// Scenario 4: allowing a prompt that lists work deletes as without a list.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn allowing_a_prompt_that_lists_work_deletes_the_worktree() {
    let f = Fixture::new().await;
    std::fs::write(f.worktree_dir("d").join("u.txt"), "x").unwrap();
    answering_window(&f.state, true);
    let out = f
        .ok(CALLER, "delete_worktree", json!({"worktree": "d"}))
        .await;
    assert_eq!(out["removed"], "d", "{out}");
    assert!(!f.worktree_dir("d").exists());
}

/// FR-006: when git cannot read the worktree (its `.git` link points nowhere), the prompt says the
/// state is unreadable instead of showing an empty loss.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_prompt_of_a_worktree_git_cannot_read_says_so() {
    let f = Fixture::new().await;
    std::fs::write(
        f.worktree_dir("d").join(".git"),
        "gitdir: /nonexistent/gitdir\n",
    )
    .unwrap();
    let (_, loss) = prompt_loss_for(&f, "d", false).await;
    assert!(loss.expect("Some").unreadable);
}
