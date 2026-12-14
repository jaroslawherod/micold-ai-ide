//! Spec 2286 M1 (`contracts/mcp-depth.md`; US1, FR-004 to FR-006, FR-009): `create_worktree` and
//! `create_session` refuse with `depth_limit` where the new worktree, or the worktree the session
//! would run in, is deeper than `session.max_depth`; nothing is created, and `start_session` of an
//! existing session is never refused for depth.
//!
//! Fixture: a real repository and a session in `default` (S1), plus one session in each of the
//! worktrees `a`, `b` and `c` (S2 to S4) and a shell session in `c` (S5); the worktrees themselves
//! are made by the test, through the tools or by hand.

use crate::mcp_support;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use mcp_support::*;
use micold_core::mcp::policy::CrossSessionAccess;
use micold_core::session::{AiCli, TerminalMode};
use micold_core::worktree_parent::ParentChoice;
use micold_daemon::config_load::LoadedFile;
use micold_daemon::config_watch::ConfigRuntime;
use micold_daemon::state::DaemonState;
use serde_json::{json, Value};

const DEFAULT: u128 = 1;
const IN_A: u128 = 2;
const IN_B: u128 = 3;
const IN_C: u128 = 4;
const SHELL_IN_C: u128 = 5;

struct Fixture {
    state: Arc<DaemonState>,
    addr: std::net::SocketAddr,
    project: tempfile::TempDir,
    _store: tempfile::TempDir,
}

impl Fixture {
    /// The fixture with `max` as `session.max_depth`, or no configuration file when `None`.
    async fn new(max: Option<u8>) -> Self {
        let project = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        init_repo(project.path());
        let ai = |id, dir| session(sid(id), dir, TerminalMode::AiCli, AiCli::ClaudeCode);
        let sessions = vec![
            ai(DEFAULT, None),
            ai(IN_A, Some("a")),
            ai(IN_B, Some("b")),
            ai(IN_C, Some("c")),
            session(
                sid(SHELL_IN_C),
                Some("c"),
                TerminalMode::Regular,
                AiCli::ClaudeCode,
            ),
        ];
        let state = state_over(
            vec![(project.path().to_path_buf(), true, sessions)],
            store.path(),
        );
        state
            .set_cross_session_access(CrossSessionAccess::Auto)
            .unwrap();
        if let Some(max) = max {
            set_max_depth(&state, max);
        }
        let addr = serve_tool_server(&state, store.path().join("mcp")).await;
        Self {
            state,
            addr,
            project,
            _store: store,
        }
    }

    fn path(&self) -> &Path {
        self.project.path()
    }

    /// `a` under `default`, `b` under `a` and `c` under `b`, made by hand and linked as
    /// `create_worktree` would link them (depths 1, 2 and 3).
    fn chain_by_hand(&self) {
        let mut parent = ParentChoice::Default;
        for dir in ["a", "b", "c"] {
            add_worktree(self.path(), dir);
            self.state.refresh_worktrees(self.path());
            let placed = self
                .state
                .place_worktree(self.path(), Some(parent))
                .unwrap();
            self.state
                .record_worktree_parent(self.path(), dir, placed.as_ref());
            parent = ParentChoice::Worktree(dir.into());
        }
    }

    async fn call(&self, caller: u128, tool: &str, args: Value) -> Value {
        call_ok(self.addr, &credential(&self.state, sid(caller)), tool, args).await
    }

    async fn err(&self, caller: u128, tool: &str, args: Value) -> Value {
        call_err(self.addr, &credential(&self.state, sid(caller)), tool, args).await
    }

    /// Create worktree `dir` on a branch of the same name as `caller`, with `extra` arguments.
    async fn create(&self, caller: u128, dir: &str, extra: Value) -> Value {
        self.call(caller, "create_worktree", literal(dir, extra))
            .await
    }

    async fn refused(&self, caller: u128, dir: &str, extra: Value) -> Value {
        self.err(caller, "create_worktree", literal(dir, extra))
            .await
    }

    /// Nothing of worktree `dir` exists: no branch, no directory, no recorded id or link.
    fn assert_nothing_of(&self, dir: &str) {
        let branches = std::process::Command::new("git")
            .current_dir(self.path())
            .args(["branch", "--list", dir])
            .output()
            .unwrap();
        assert!(branches.stdout.is_empty(), "branch {dir} exists");
        assert!(!self.path().join(".claude/worktrees").join(dir).exists());
        assert!(!self.state.worktree_ids(self.path()).contains_key(dir));
        assert!(!self
            .state
            .worktree_parent_views(self.path())
            .contains_key(dir));
    }
}

fn literal(dir: &str, extra: Value) -> Value {
    let mut args = json!({"branch": dir, "name": dir});
    args.as_object_mut()
        .unwrap()
        .extend(extra.as_object().cloned().unwrap_or_default());
    args
}

fn set_max_depth(state: &DaemonState, max: u8) {
    let text = format!(
        "schema = 1\n[daemon]\nname = \"d\"\nkind = \"host\"\n\n[session]\nmax_depth = {max}\n"
    );
    let config = micold_core::daemon_config::parse(&text, "test.toml").expect("a valid config");
    state.set_config(Arc::new(ConfigRuntime::new(LoadedFile {
        path: PathBuf::from("test.toml"),
        config,
        hash: "x".to_string(),
        warnings: Vec::new(),
    })));
}

fn message(error: &Value) -> &str {
    error["message"].as_str().unwrap_or_default()
}

/// A `depth_limit` refusal of worktree `what` (`worktree "<dir>"` or `a new worktree`) at depth
/// `depth` under maximum `max`, with the hand-up advice.
fn assert_worktree_refusal(error: &Value, what: &str, depth: u8, max: u8) {
    assert_eq!(error["category"], "depth_limit", "{error}");
    assert_eq!(
        message(error),
        format!(
            "creating {what} would put it at depth {depth}, deeper than the maximum depth {max} \
             set by session.max_depth; do not create it: hand this work to your parent session \
             (send_parent_input)"
        ),
        "{error}"
    );
}

/// A1, A2 (US1 s1, s2): the chain by each caller's own location grows to the maximum 3; the
/// session in `c` creating one more is refused and nothing of it exists.
#[tokio::test]
async fn a_chain_grows_to_the_maximum_and_the_next_create_is_refused() {
    let f = Fixture::new(None).await;
    f.create(DEFAULT, "a", json!({})).await;
    f.create(IN_A, "b", json!({})).await;
    let c = f.create(IN_B, "c", json!({})).await;
    assert_eq!(c["parent"], "b", "{c}");
    let error = f.refused(IN_C, "d", json!({})).await;
    assert_worktree_refusal(&error, "worktree \"d\"", 4, 3);
    f.assert_nothing_of("d");
}

/// A3 (US1 s3): `default` naming a depth-3 parent is refused the same way.
#[tokio::test]
async fn naming_a_parent_at_the_maximum_is_refused() {
    let f = Fixture::new(None).await;
    f.chain_by_hand();
    let error = f.refused(DEFAULT, "d", json!({"parent": "c"})).await;
    assert_worktree_refusal(&error, "worktree \"d\"", 4, 3);
    f.assert_nothing_of("d");
}

/// U25: the derived form, whose directory is not known yet, says `a new worktree`.
#[tokio::test]
async fn the_derived_form_refused_names_a_new_worktree() {
    let f = Fixture::new(None).await;
    f.chain_by_hand();
    let error = f
        .err(
            IN_C,
            "create_worktree",
            json!({"type": "feat", "name": "deeper still"}),
        )
        .await;
    assert_worktree_refusal(&error, "a new worktree", 4, 3);
}

/// A4 (US1 s4): under maximum 1, `default` still creates at depth 1.
#[tokio::test]
async fn default_creates_at_depth_one_under_maximum_one() {
    let f = Fixture::new(Some(1)).await;
    let a = f.create(DEFAULT, "a", json!({})).await;
    assert_eq!(a["ref"], "a", "{a}");
    assert!(f.state.worktree_ids(f.path()).contains_key("a"));
}

/// U26 (FR-009): under maximum 1 the session in `a` is refused a child: the limit binds every
/// caller.
#[tokio::test]
async fn under_maximum_one_a_worktree_session_is_refused_a_child() {
    let f = Fixture::new(Some(1)).await;
    f.create(DEFAULT, "a", json!({})).await;
    let error = f.refused(IN_A, "b", json!({})).await;
    assert_worktree_refusal(&error, "worktree \"b\"", 2, 1);
    f.assert_nothing_of("b");
}

/// U27: a hidden or unknown parent, and an invalid name at a too-deep parent, are `invalid_input`
/// (contract `mcp-depth.md`, order of checks).
#[tokio::test]
async fn parent_and_name_errors_win_over_the_depth_limit() {
    let f = Fixture::new(None).await;
    f.chain_by_hand();
    let unknown = f.refused(DEFAULT, "d", json!({"parent": "nope"})).await;
    assert_eq!(unknown["category"], "invalid_input", "{unknown}");
    // `a` is neither `c` itself, its parent, a sibling nor a child: hidden from `c`.
    let hidden = f.refused(IN_C, "d", json!({"parent": "a"})).await;
    assert_eq!(hidden["category"], "invalid_input", "{hidden}");
    let bad_name = f
        .err(
            IN_C,
            "create_worktree",
            json!({"branch": "d", "name": "../escape"}),
        )
        .await;
    assert_eq!(bad_name["category"], "invalid_input", "{bad_name}");
}

/// FR-005 boundary: under maximum 2 a session in `b`, at depth 2, is not refused for depth (the
/// call goes on to the later checks); one deeper, in `c`, is.
#[tokio::test]
async fn a_session_at_exactly_the_maximum_is_not_refused_for_depth() {
    let f = Fixture::new(None).await;
    f.chain_by_hand();
    set_max_depth(&f.state, 2);
    let at_max = f
        .err(DEFAULT, "create_session", json!({"worktree": "b"}))
        .await;
    assert_ne!(at_max["category"], "depth_limit", "{at_max}");
    let deeper = f
        .err(DEFAULT, "create_session", json!({"worktree": "c"}))
        .await;
    assert_eq!(deeper["category"], "depth_limit", "{deeper}");
}

/// A5 (US1 s5, FR-005): with `c` at depth 3 and the maximum lowered to 2, no new session may be
/// created in `c`, but its existing session still starts.
#[tokio::test]
async fn a_lowered_maximum_refuses_new_sessions_but_starts_existing_ones() {
    let f = Fixture::new(None).await;
    f.chain_by_hand();
    set_max_depth(&f.state, 2);
    let error = f
        .err(DEFAULT, "create_session", json!({"worktree": "c"}))
        .await;
    assert_eq!(error["category"], "depth_limit", "{error}");
    assert_eq!(
        message(&error),
        "worktree \"c\" is at depth 3, deeper than the maximum depth 2 set by \
         session.max_depth; no new session may be created there: hand this work to your parent \
         session (send_parent_input)",
        "{error}"
    );
    f.call(
        DEFAULT,
        "start_session",
        json!({"session": sid(SHELL_IN_C).0.to_string(), "allow_additional_session": true}),
    )
    .await;
}
