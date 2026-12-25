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
use micold_core::platform::mcp::policy::CrossSessionAccess;
use micold_core::sessions::session::{AiCli, Session, TerminalMode};
use micold_core::workspaces::worktree_parent::ParentChoice;
use micold_daemon::platform::config_watch::ConfigRuntime;
use micold_daemon::platform::state::DaemonState;
use serde_json::{json, Value};

pub(crate) const DEFAULT: u128 = 1;
pub(crate) const IN_A: u128 = 2;
pub(crate) const IN_B: u128 = 3;
const IN_C: u128 = 4;
const SHELL_IN_C: u128 = 5;

pub(crate) struct Fixture {
    pub(crate) state: Arc<DaemonState>,
    addr: std::net::SocketAddr,
    project: tempfile::TempDir,
    _store: tempfile::TempDir,
}

impl Fixture {
    /// The session records the fixture seeds: built as a record from before spec 2414 is, with
    /// no stored standing.
    pub(crate) fn seeded_sessions() -> Vec<Session> {
        let ai = |id, dir| session(sid(id), dir, TerminalMode::AiCli, AiCli::ClaudeCode);
        vec![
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
        ]
    }

    /// The fixture with `max` as `session.max_depth`, or no configuration file when `None`.
    pub(crate) async fn new(max: Option<u8>) -> Self {
        Self::build(max, true, Self::seeded_sessions()).await
    }

    /// A fixture with no configuration, for a test that puts its own in force later (a
    /// configuration is set once): the start gate then runs with its defaults.
    pub(crate) async fn unconfigured() -> Self {
        Self::build(None, false, Self::seeded_sessions()).await
    }

    /// A fixture whose session in `default` is stored as a coordinator.
    pub(crate) async fn with_a_coordinator() -> Self {
        let mut sessions = Self::seeded_sessions();
        let standing = serde_json::from_value(json!({"role": "coordinator", "depth": 1}));
        sessions[0].standing = Some(standing.unwrap());
        Self::build(None, false, sessions).await
    }

    async fn build(max: Option<u8>, pin_gate: bool, sessions: Vec<Session>) -> Self {
        let project = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        init_repo(project.path());
        let state = state_over(
            vec![(project.path().to_path_buf(), true, sessions)],
            store.path(),
        );
        state
            .set_cross_session_access(CrossSessionAccess::Auto)
            .unwrap();
        if let Some(max) = max {
            set_max_depth(&state, max);
        } else if pin_gate {
            set_session_config(&state, "");
        }
        let addr = serve_tool_server_as_is(&state, store.path().join("mcp")).await;
        Self {
            state,
            addr,
            project,
            _store: store,
        }
    }

    pub(crate) fn path(&self) -> &Path {
        self.project.path()
    }

    /// `a` under `default`, `b` under `a` and `c` under `b`, made by hand and linked as
    /// `create_worktree` would link them (depths 1, 2 and 3).
    pub(crate) fn chain_by_hand(&self) {
        let mut parent = ParentChoice::Default;
        for dir in ["a", "b", "c"] {
            add_worktree(self.path(), dir);
            self.state.refresh_worktrees(self.path());
            link(&self.state, self.path(), dir, parent);
            parent = ParentChoice::Worktree(dir.into());
        }
    }

    pub(crate) async fn call(&self, caller: u128, tool: &str, args: Value) -> Value {
        call_ok(self.addr, &credential(&self.state, sid(caller)), tool, args).await
    }

    pub(crate) async fn err(&self, caller: u128, tool: &str, args: Value) -> Value {
        call_err(self.addr, &credential(&self.state, sid(caller)), tool, args).await
    }

    /// Create worktree `dir` on a branch of the same name as `caller`, with `extra` arguments.
    pub(crate) async fn create(&self, caller: u128, dir: &str, extra: Value) -> Value {
        self.call(caller, "create_worktree", literal(dir, extra))
            .await
    }

    /// Call `create_worktree` for `dir` and return the raw result, success or not.
    pub(crate) async fn attempt(&self, caller: u128, dir: &str, extra: Value) -> Value {
        let bearer = credential(&self.state, sid(caller));
        call_tool(self.addr, &bearer, "create_worktree", literal(dir, extra)).await
    }

    pub(crate) async fn refused(&self, caller: u128, dir: &str, extra: Value) -> Value {
        self.err(caller, "create_worktree", literal(dir, extra))
            .await
    }

    /// Nothing of worktree `dir` exists: no branch, no directory, no recorded id or link.
    pub(crate) fn assert_nothing_of(&self, dir: &str) {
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

/// Place live worktree `dir` under `parent` and record the link, as `create_worktree` would.
pub(crate) fn link(state: &DaemonState, project: &Path, dir: &str, parent: ParentChoice) {
    let placed = state.place_worktree(project, Some(parent)).unwrap();
    state.record_worktree_parent(project, dir, placed.as_ref());
}

fn literal(dir: &str, extra: Value) -> Value {
    let mut args = json!({"branch": dir, "name": dir});
    args.as_object_mut()
        .unwrap()
        .extend(extra.as_object().cloned().unwrap_or_default());
    args
}

pub(crate) fn set_max_depth(state: &DaemonState, max: u8) {
    set_session_config(state, &format!("[session]\nmax_depth = {max}\n"));
}

/// Puts in force a host configuration whose only tables are `session_tables`.
/// The start gate stays pinned open unless `session_tables` sets `[session.start_gate]`.
pub(crate) fn set_session_config(state: &DaemonState, session_tables: &str) {
    state.set_config(open_gate_config(session_tables));
}

fn message(error: &Value) -> &str {
    error["message"].as_str().unwrap_or_default()
}

/// A `depth_limit` refusal of worktree `what` (`worktree "<dir>"` or `a new worktree`) at depth
/// `depth` under maximum `max`, with the hand-up advice.
fn assert_worktree_refusal(error: &Value, what: &str, depth: u8, max: u8) {
    assert_eq!(error["category"], "depth_limit", "{error}");
    assert_eq!(error["code"], "depth_limit", "{error}");
    assert!(
        !error["next"].as_str().unwrap_or_default().is_empty(),
        "{error}"
    );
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
    let near = f.near(IN_C).await;
    assert_eq!(placed(&near["worktree"]), at("c", 3, "worker"), "{near}");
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
    let f = Fixture::unconfigured().await;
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
    let f = Fixture::unconfigured().await;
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
        json!({"session": sid(SHELL_IN_C).0.to_string()}),
    )
    .await;
}

// ---------------------------------------------------------------------------------------
// `neighbourhood`: depth, role and `max_depth` (US2; contract `mcp-depth.md`; FR-007, FR-008)
// ---------------------------------------------------------------------------------------

/// The `(ref, depth, role)` of one `neighbourhood` entry.
pub(crate) fn placed(entry: &Value) -> (String, u64, String) {
    (
        entry["ref"].as_str().unwrap_or_default().to_string(),
        entry["depth"]
            .as_u64()
            .unwrap_or_else(|| panic!("no depth: {entry}")),
        entry["role"].as_str().unwrap_or_default().to_string(),
    )
}

pub(crate) fn at(dir: &str, depth: u64, role: &str) -> (String, u64, String) {
    (dir.to_string(), depth, role.to_string())
}

/// The placed entries of a list of `neighbourhood` entries, in order.
fn all_placed(entries: &Value) -> Vec<(String, u64, String)> {
    entries.as_array().unwrap().iter().map(placed).collect()
}

impl Fixture {
    pub(crate) async fn near(&self, caller: u128) -> Value {
        self.call(caller, "neighbourhood", json!({})).await
    }
}

/// A6, A7 (US2 s1, s2, SC-003): from `default`, depth 0 and the stored role `worker`, no parent,
/// and the maximum 3 in the same answer; its child `a` is a worker at depth 1.
#[tokio::test]
async fn default_is_a_worker_at_depth_zero_and_the_answer_reports_the_maximum() {
    let f = Fixture::new(None).await;
    f.chain_by_hand();
    let out = f.near(DEFAULT).await;
    assert_eq!(out["max_depth"], 3, "{out}");
    assert_eq!(
        placed(&out["worktree"]),
        at("default", 0, "worker"),
        "{out}"
    );
    assert_eq!(out["parent"], Value::Null, "{out}");
    assert_eq!(
        all_placed(&out["children"]),
        [at("a", 1, "worker")],
        "{out}"
    );
}

/// A6, A8 (US2 s1, s3; FR-005): along `default` → a → b → c under maximum 3, every worktree is a
/// worker at its own depth; each answer places the parent and child too.
#[tokio::test]
async fn a_chain_reports_the_stored_depth_and_a_worker_at_every_level() {
    let f = Fixture::new(None).await;
    f.chain_by_hand();
    let cases = [
        (
            IN_A,
            at("a", 1, "worker"),
            at("default", 0, "worker"),
            vec![at("b", 2, "worker")],
        ),
        (
            IN_B,
            at("b", 2, "worker"),
            at("a", 1, "worker"),
            vec![at("c", 3, "worker")],
        ),
        (IN_C, at("c", 3, "worker"), at("b", 2, "worker"), vec![]),
    ];
    for (caller, own, parent, children) in cases {
        let out = f.near(caller).await;
        assert_eq!(out["max_depth"], 3, "{out}");
        assert_eq!(placed(&out["worktree"]), own, "{out}");
        assert_eq!(placed(&out["parent"]), parent, "{out}");
        assert_eq!(all_placed(&out["children"]), children, "{out}");
    }
}

/// A9 (US2 s4): lowering the maximum changes only `max_depth`; no stored depth or role moves.
#[tokio::test]
async fn lowering_the_maximum_moves_no_stored_role() {
    let f = Fixture::unconfigured().await;
    f.chain_by_hand();
    let before = f.near(IN_B).await;
    set_max_depth(&f.state, 2);
    let mut after = f.near(IN_B).await;
    assert_eq!(after["max_depth"], 2, "{after}");
    assert_eq!(before["max_depth"], 3, "{before}");
    after["max_depth"] = json!(3);
    assert_eq!(
        before, after,
        "lowering the maximum must change nothing but max_depth"
    );
    assert_eq!(placed(&after["worktree"]), at("b", 2, "worker"), "{after}");
}

/// A8 (US2 s3): a sibling carries its own depth and role, like the caller.
#[tokio::test]
async fn a_sibling_carries_its_depth_and_role() {
    let f = Fixture::new(None).await;
    f.chain_by_hand();
    add_worktree(f.path(), "b2");
    f.state.refresh_worktrees(f.path());
    link(&f.state, f.path(), "b2", ParentChoice::Worktree("a".into()));
    let out = f.near(IN_B).await;
    assert_eq!(
        all_placed(&out["siblings"]),
        [at("b2", 2, "worker")],
        "{out}"
    );
}

// The cases below use the fixture of spec 1945's neighbourhood tests: `P` (no parent) with
// children `A` and `B`; `C` under `A`; `X` (no parent) with child `Y`.

use crate::mcp_worktree_parent_visibility as tree;

/// A8 (US2 s3, removed parent): `R` at depth 2 under the removed `Q` sees `Q` at depth 1, a
/// worker, still marked removed.
#[tokio::test]
async fn a_removed_parent_carries_the_depth_it_had() {
    let f = tree::Fixture::with(&[("Q", 16, true), ("R", 17, true)], &[("R", "Q")]).await;
    f.remove_worktree("Q");
    let out = f.call(17, "neighbourhood", json!({})).await;
    assert_eq!(placed(&out["worktree"]), at("R", 2, "worker"), "{out}");
    assert_eq!(placed(&out["parent"]), at("Q", 1, "worker"), "{out}");
    assert_eq!(out["parent"]["state"], "removed", "{out}");
}

/// A10 (US2 s5, FR-002, FR-007): an unparented worktree (no stored role: reads as worker) is at depth 1 under the implicit `default`, and its
/// children at depth 2.
#[tokio::test]
async fn an_unparented_worktree_is_at_depth_one() {
    let f = tree::Fixture::new().await;
    let out = f.call(tree::P, "neighbourhood", json!({})).await;
    assert_eq!(placed(&out["worktree"]), at("P", 1, "worker"), "{out}");
    assert_eq!(placed(&out["parent"]), at("default", 0, "worker"), "{out}");
    assert_eq!(
        all_placed(&out["siblings"]),
        [at("X", 1, "worker")],
        "{out}"
    );
    assert_eq!(
        all_placed(&out["children"]),
        [at("A", 2, "worker"), at("B", 2, "worker")],
        "{out}"
    );
}

/// U28 (FR-008): the answer for a worktree the daemon does not know still carries the maximum.
#[tokio::test]
async fn an_unknown_worktree_answer_carries_the_maximum() {
    let f = tree::Fixture::with(&[("late", 16, false)], &[("late", "P")]).await;
    add_worktree(f._project.path(), "late");
    let out = f.call(16, "neighbourhood", json!({})).await;
    assert_eq!(out["max_depth"], 3, "{out}");
    assert_eq!(out["worktree"], Value::Null, "{out}");
    // Spec 2414 FR-005: the caller's own stored standing is reported here too.
    assert_eq!(
        out["session"],
        json!({"depth": 1, "role": "worker"}),
        "the caller's stored standing is reported when the worktree is unknown: {out}"
    );
}

/// U29 (FR-002): a live directory named `default` is a worktree at depth 1, not the root, and a
/// child linked to it is at depth 2.
#[tokio::test]
async fn a_directory_named_default_is_at_depth_one() {
    let f = tree::Fixture::with(&[("default", 16, true), ("K", 17, true)], &[]).await;
    link(
        &f.state,
        f._project.path(),
        "K",
        ParentChoice::Worktree("default".into()),
    );
    let out = f.call(16, "neighbourhood", json!({})).await;
    assert_eq!(
        placed(&out["worktree"]),
        at("default", 1, "worker"),
        "{out}"
    );
    assert_eq!(
        all_placed(&out["children"]),
        [at("K", 2, "worker")],
        "{out}"
    );
}

/// U30 (FR-009): depth and role add no entry: every caller's answer names only worktrees its
/// `list_worktrees` shows, and every entry it names is placed.
#[tokio::test]
async fn depth_and_role_add_no_entry_beyond_the_callers_scope() {
    let f = tree::Fixture::new().await;
    for caller in [
        tree::DEFAULT,
        tree::P,
        tree::A,
        tree::B,
        tree::C,
        tree::X,
        tree::Y,
    ] {
        let out = f.call(caller, "neighbourhood", json!({})).await;
        let visible = f.worktrees(caller).await;
        assert_eq!(out["parent"].is_null(), caller == tree::DEFAULT, "{out}");
        let mut entries = vec![out["worktree"].clone()];
        entries.extend(Some(out["parent"].clone()).filter(|parent| !parent.is_null()));
        for list in ["siblings", "children"] {
            entries.extend(out[list].as_array().unwrap().iter().cloned());
        }
        for entry in &entries {
            let (dir, depth, role) = placed(entry);
            assert!(visible.contains(&dir), "{caller}: {dir} in {out}");
            let want_depth = match dir.as_str() {
                "default" => 0,
                "P" | "X" => 1,
                "A" | "B" | "Y" => 2,
                "C" => 3,
                other => panic!("{caller}: unexpected entry {other} in {out}"),
            };
            assert_eq!(depth, want_depth, "{caller}: {dir} in {out}");
            assert!(
                ["coordinator", "worker"].contains(&role.as_str()),
                "{caller}: {entry}"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------
// The operator edits `session.max_depth` on a running daemon (US3 s4 to s6; FR-001, SC-004)
// ---------------------------------------------------------------------------------------

/// A daemon over a real `daemon.toml` and its watcher, wired in with `set_config`.
struct Live {
    f: Fixture,
    file: PathBuf,
    runtime: Arc<ConfigRuntime>,
    _dir: tempfile::TempDir,
    _task: tokio::task::JoinHandle<()>,
}

fn daemon_toml(session: &str) -> String {
    // The start gate is pinned open: no test here may meet a cap or load refusal.
    format!(
        "schema = 1\n[daemon]\nname = \"d\"\nkind = \"kubernetes\"\n{session}\n[session.start_gate]\nmode = \"warn\"\n"
    )
}

/// What the application does: a temporary file in the same directory, then a rename.
fn replace_file(path: &Path, text: &str) {
    let part = path.with_extension("part");
    std::fs::write(&part, text).unwrap();
    std::fs::rename(&part, path).unwrap();
}

impl Drop for Live {
    fn drop(&mut self) {
        self._task.abort();
    }
}

impl Live {
    async fn new() -> Self {
        let f = Fixture::unconfigured().await;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("daemon.toml");
        std::fs::write(&file, daemon_toml("")).unwrap();
        let runtime = Arc::new(ConfigRuntime::open(&file).expect("a valid file opens"));
        f.state.set_config(runtime.clone());
        let task = runtime.spawn(micold_daemon::platform::config_watch::WatchMode::Full);
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        Self {
            f,
            file,
            runtime,
            _dir: dir,
            _task: task,
        }
    }

    /// Edit the file and wait up to 5 s (SC-004) until `done` holds of the runtime.
    async fn edit(&self, session: &str, done: impl Fn(&ConfigRuntime) -> bool) {
        replace_file(&self.file, &daemon_toml(session));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !done(&self.runtime) {
            assert!(
                std::time::Instant::now() < deadline,
                "the edit is not in force within 5 s"
            );
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    }
}

/// A15, A16 (US3 s5): lowering 3 to 2 on the running daemon refuses a create at depth 3 and
/// `neighbourhood` reports the new maximum and role; US3 s4: what is deeper stays listed.
#[tokio::test(flavor = "multi_thread")]
async fn max_depth_edit_in_the_file_is_in_force_within_five_seconds() {
    let l = Live::new().await;
    l.f.chain_by_hand();
    l.edit("[session]\nmax_depth = 2", |r| {
        r.current().session.max_depth().get() == 2
    })
    .await;
    let error =
        l.f.err(DEFAULT, "create_session", json!({"worktree": "c"}))
            .await;
    assert_eq!(error["category"], "depth_limit", "{error}");
    let out = l.f.near(IN_C).await;
    assert_eq!(out["max_depth"], 2, "{out}");
    assert_eq!(placed(&out["worktree"]), at("c", 3, "worker"), "{out}");
    // US3 s4: the worktree deeper than the new maximum and its session stay, and still start.
    assert_eq!(placed(&out["parent"]), at("b", 2, "worker"), "{out}");
    l.f.call(
        DEFAULT,
        "start_session",
        json!({"session": sid(SHELL_IN_C).0.to_string()}),
    )
    .await;
}

/// A17 (US3 s6): an out-of-range edit is ignored, 2 stays in force and `last_error` says V20.
#[tokio::test(flavor = "multi_thread")]
async fn an_invalid_max_depth_edit_is_kept_out_and_reported() {
    let l = Live::new().await;
    l.edit("[session]\nmax_depth = 2", |r| {
        r.current().session.max_depth().get() == 2
    })
    .await;
    l.edit("[session]\nmax_depth = 5", |r| {
        r.status().last_error.is_some()
    })
    .await;
    let error = l.runtime.status().last_error.unwrap();
    assert!(
        error.contains("`session.max_depth` must be a whole number from 1 to 4"),
        "{error}"
    );
    assert_eq!(l.f.state.max_depth().get(), 2);
    assert_eq!(l.f.near(DEFAULT).await["max_depth"], 2);
}
