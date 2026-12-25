//! Spec 1857 (`contracts/mcp-parent.md`; quickstart Part A; FR-001 to FR-009, FR-011, FR-014):
//! `create_worktree` records the caller's worktree as the parent, `list_worktrees` and the session
//! tools report it, and the link survives renames and restarts and is tombstoned, never
//! re-adopted, when the parent goes.
//!
//! Fixture: a real repository with worktrees `w` (session S3) and `hand` (made by hand, so it has no
//! parent), and a session S1 in the project root.

use crate::mcp_support;

use std::path::Path;
use std::sync::Arc;

use mcp_support::*;
use micold_core::platform::settings::JsonFileSettingsStore;
use micold_core::sessions::session::{AiCli, SessionId, TerminalMode};
use micold_core::workspaces::project::{Availability, Project};
use micold_core::workspaces::store::{JsonFileStore, ProjectStore};
use micold_core::workspaces::workspace::Workspace;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::workspaces::ops;
use serde_json::{json, Value};

pub(crate) struct Fixture {
    pub(crate) state: Arc<DaemonState>,
    pub(crate) addr: std::net::SocketAddr,
    project: tempfile::TempDir,
    store: tempfile::TempDir,
}

impl Fixture {
    pub(crate) async fn new() -> Self {
        Self::configured("").await
    }

    /// The fixture under a host configuration whose only tables are `session_tables`.
    pub(crate) async fn configured(session_tables: &str) -> Self {
        let project = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        init_repo(project.path());
        add_worktree(project.path(), "w");
        add_worktree(project.path(), "hand");
        add_worktree(project.path(), "kid");
        let state = state_over_files(project.path(), store.path());
        state.set_config(open_gate_config(session_tables));
        let addr = serve_tool_server(&state, store.path().join("mcp")).await;
        Self {
            state,
            addr,
            project,
            store,
        }
    }

    pub(crate) fn path(&self) -> &Path {
        self.project.path()
    }

    pub(crate) async fn call(&self, caller: SessionId, tool: &str, args: Value) -> Value {
        call_ok(self.addr, &credential(&self.state, caller), tool, args).await
    }

    pub(crate) async fn err(&self, caller: SessionId, tool: &str, args: Value) -> Value {
        call_err(self.addr, &credential(&self.state, caller), tool, args).await
    }

    /// `list_worktrees` rows by ref, as `caller` sees them.
    async fn rows(&self, caller: SessionId, args: Value) -> Vec<Value> {
        let out = self.call(caller, "list_worktrees", args).await;
        out["worktrees"].as_array().unwrap().clone()
    }

    pub(crate) async fn row(&self, name: &str) -> Value {
        self.rows(sid(1), json!({}))
            .await
            .into_iter()
            .find(|r| r["ref"] == name)
            .unwrap_or_else(|| panic!("no row {name}"))
    }

    /// Create worktree `dir` (a literal branch of the same name) as `caller`.
    pub(crate) async fn create(&self, caller: SessionId, dir: &str, extra: Value) -> Value {
        let mut args = json!({"branch": dir});
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().cloned().unwrap_or_default());
        self.call(caller, "create_worktree", args).await
    }

    pub(crate) async fn delete(&self, dir: &str) {
        ops::delete_worktree(
            &self.state,
            self.path().to_path_buf(),
            dir.into(),
            true,
            false,
        )
        .await
        .expect("the delete succeeds");
    }

    fn refs(rows: &[Value]) -> Vec<String> {
        rows.iter()
            .map(|r| r["ref"].as_str().unwrap().to_string())
            .collect()
    }
}

fn catalog_over(store_dir: &Path, workspace: Option<Workspace>) -> Catalog {
    let store = JsonFileStore::at(store_dir.join("projects.json"));
    if let Some(workspace) = workspace {
        store.save(&workspace).unwrap();
    }
    Catalog::load(
        Box::new(store),
        Box::new(JsonFileSettingsStore::at(store_dir.join("settings.json"))),
    )
}

/// A daemon state over a real project store in `store_dir`, so a second one over the same directory
/// is a restart.
fn state_over_files(project: &Path, store_dir: &Path) -> Arc<DaemonState> {
    let mut workspace = Workspace {
        active: Some(project.to_path_buf()),
        projects: vec![Project::new(
            project.to_path_buf(),
            true,
            Availability::Available,
        )],
        ..Default::default()
    };
    workspace.sessions.insert(
        project.to_path_buf(),
        vec![
            session(sid(1), None, TerminalMode::AiCli, AiCli::ClaudeCode),
            session(sid(3), Some("w"), TerminalMode::AiCli, AiCli::ClaudeCode),
            session(sid(5), Some("kid"), TerminalMode::AiCli, AiCli::ClaudeCode),
        ],
    );
    Arc::new(DaemonState::new(catalog_over(store_dir, Some(workspace))))
}

pub(crate) fn restarted(f: &Fixture) -> Arc<DaemonState> {
    Arc::new(DaemonState::new(catalog_over(f.store.path(), None)))
}

pub(crate) fn parent_of(row: &Value) -> (Option<&str>, Option<&str>) {
    (row["parent"].as_str(), row["parent_state"].as_str())
}

// --- T004: ids and reconcile -----------------------------------------------------------------

#[tokio::test]
async fn the_first_refresh_mints_an_id_for_every_live_worktree_and_keeps_them() {
    let f = Fixture::new().await;
    assert!(f.state.worktree_ids(f.path()).is_empty());
    f.state.refresh_worktrees(f.path());
    let first = f.state.worktree_ids(f.path());
    assert_eq!(
        first.keys().cloned().collect::<Vec<_>>(),
        ["hand", "kid", "w"]
    );
    f.state.refresh_worktrees(f.path());
    assert_eq!(
        f.state.worktree_ids(f.path()),
        first,
        "ids are kept across refreshes"
    );
    ops::rename_worktree(&f.state, f.path(), "w", "Renamed").unwrap();
    f.state.refresh_worktrees(f.path());
    assert_eq!(f.state.worktree_ids(f.path()), first, "and across renames");
}

#[tokio::test]
async fn a_worktree_removed_outside_the_app_tombstones_its_children_at_the_next_refresh() {
    let f = Fixture::new().await;
    f.create(sid(3), "child", json!({})).await;
    git(
        f.path(),
        &["worktree", "remove", "--force", ".claude/worktrees/w"],
    );
    f.state.refresh_worktrees(f.path());
    assert_eq!(
        parent_of(&f.row("child").await),
        (Some("w"), Some("removed"))
    );
}

#[tokio::test]
async fn default_links_are_never_removed_and_an_unrelated_delete_changes_nothing() {
    let f = Fixture::new().await;
    f.create(sid(1), "root-child", json!({})).await;
    f.delete("hand").await;
    assert_eq!(
        parent_of(&f.row("root-child").await),
        (Some("default"), Some("known"))
    );
}

// --- US1: record, list, filter ---------------------------------------------------------------

#[tokio::test]
async fn a_root_session_records_default_and_an_app_made_worktree_has_none() {
    let f = Fixture::new().await;
    f.create(sid(1), "a", json!({})).await;
    f.create(sid(1), "b", json!({})).await;
    assert_eq!(
        parent_of(&f.row("a").await),
        (Some("default"), Some("known"))
    );
    assert_eq!(
        parent_of(&f.row("b").await),
        (Some("default"), Some("known"))
    );
    assert_eq!(parent_of(&f.row("hand").await), (None, None));
    assert_eq!(parent_of(&f.row("default").await), (None, None));
}

#[tokio::test]
async fn a_session_in_a_worktree_records_it_and_an_explicit_parent_overrides() {
    let f = Fixture::new().await;
    let made = f.create(sid(3), "c1", json!({})).await;
    assert_eq!(
        parent_of(&made),
        (Some("w"), Some("known")),
        "the create result carries it"
    );
    f.create(sid(3), "c2", json!({"parent": "c1"})).await;
    f.create(sid(1), "c3", json!({"parent": "w"})).await;
    assert_eq!(parent_of(&f.row("c1").await), (Some("w"), Some("known")));
    assert_eq!(parent_of(&f.row("c2").await), (Some("c1"), Some("known")));
    assert_eq!(parent_of(&f.row("c3").await), (Some("w"), Some("known")));
}

#[tokio::test]
async fn an_explicit_parent_that_is_not_live_is_refused_and_nothing_is_created() {
    let f = Fixture::new().await;
    f.state.refresh_worktrees(f.path());
    let ids_before = f.state.worktree_ids(f.path());
    let on_disk = std::fs::read_dir(f.path().join(".claude/worktrees"))
        .unwrap()
        .count();
    let error = f
        .err(
            sid(3),
            "create_worktree",
            json!({"branch": "nope-child", "parent": "nope"}),
        )
        .await;
    assert_eq!(error["category"], "invalid_input", "{error}");
    assert_eq!(
        std::fs::read_dir(f.path().join(".claude/worktrees"))
            .unwrap()
            .count(),
        on_disk
    );
    assert_eq!(
        f.state.worktree_ids(f.path()),
        ids_before,
        "no id was minted"
    );
}

#[tokio::test]
async fn the_parent_filter_returns_direct_children_only() {
    let f = Fixture::new().await;
    f.create(sid(3), "c1", json!({})).await;
    f.create(sid(3), "c2", json!({})).await;
    f.create(sid(1), "other", json!({})).await;
    let under_w = f.rows(sid(1), json!({"parent": "w"})).await;
    assert_eq!(Fixture::refs(&under_w), ["c1", "c2"]);
    let under_default = f.rows(sid(1), json!({"parent": "default"})).await;
    assert_eq!(Fixture::refs(&under_default), ["other"]);
    assert!(f.rows(sid(1), json!({"parent": "nope"})).await.is_empty());
}

#[tokio::test]
async fn an_unresolvable_caller_creates_an_unparented_worktree() {
    let f = Fixture::new().await;
    git(
        f.path(),
        &["worktree", "remove", "--force", ".claude/worktrees/w"],
    );
    f.state.refresh_worktrees(f.path());
    let made = f.create(sid(3), "orphan", json!({})).await;
    assert_eq!(parent_of(&made), (None, None));
}

// --- US2: rename, restart ---------------------------------------------------------------------

#[tokio::test]
async fn renaming_the_parent_keeps_the_link() {
    let f = Fixture::new().await;
    f.create(sid(3), "c1", json!({})).await;
    ops::rename_worktree(&f.state, f.path(), "w", "A new name").unwrap();
    assert_eq!(parent_of(&f.row("c1").await), (Some("w"), Some("known")));
}

#[tokio::test]
async fn a_restart_keeps_the_link() {
    let f = Fixture::new().await;
    f.create(sid(3), "c1", json!({})).await;
    f.create(sid(1), "c2", json!({})).await;
    let reloaded = restarted(&f);
    let views = reloaded.worktree_parent_views(f.path());
    assert_eq!(views["c1"].name, "w");
    assert_eq!(views["c1"].state.as_str(), "known");
    assert_eq!(views["c2"].name, "default");
    assert_eq!(
        reloaded.worktree_ids(f.path()),
        f.state.worktree_ids(f.path()),
        "ids survive too"
    );
}

/// #2478: the refresh that follows a restart reconciles the stored ids against what discovery
/// finds, and must not retire a link because the worktrees directory was unreadable at that moment.
#[tokio::test]
async fn a_restart_then_a_refresh_keeps_the_link() {
    let f = Fixture::new().await;
    f.create(sid(3), "c1", json!({})).await;
    f.create(sid(1), "c2", json!({})).await;
    let reloaded = restarted(&f);
    reloaded.refresh_worktrees(f.path());
    let views = reloaded.worktree_parent_views(f.path());
    assert_eq!(views["c1"].name, "w");
    assert_eq!(views["c1"].state.as_str(), "known");
    assert_eq!(views["c2"].name, "default");
}

/// #2478: a restart while the worktrees directory cannot be listed (not mounted yet) finds no
/// worktree at all; that is not their deletion, so the links stay.
#[tokio::test]
async fn a_refresh_that_cannot_see_the_worktrees_directory_keeps_the_links() {
    let f = Fixture::new().await;
    f.create(sid(3), "c1", json!({})).await;
    let reloaded = restarted(&f);
    let root = f.path().join(".claude/worktrees");
    let hidden = f.path().join(".claude/worktrees-hidden");
    let (meta, meta_hidden) = (
        f.path().join(".git/worktrees"),
        f.path().join(".git/wt-hidden"),
    );
    std::fs::rename(&root, &hidden).unwrap();
    std::fs::rename(&meta, &meta_hidden).unwrap();
    reloaded.refresh_worktrees(f.path());
    std::fs::rename(&hidden, &root).unwrap();
    std::fs::rename(&meta_hidden, &meta).unwrap();
    reloaded.refresh_worktrees(f.path());
    let views = reloaded.worktree_parent_views(f.path());
    assert_eq!(views["c1"].name, "w");
    assert_eq!(views["c1"].state.as_str(), "known");
}

/// #2600: a restart while the worktrees directory cannot be listed must retire nothing, even when
/// git still records another worktree, so discovery is not empty.
#[tokio::test]
async fn a_restart_retires_no_worktree_while_the_worktrees_directory_cannot_be_listed() {
    let f = Fixture::new().await;
    f.create(sid(3), "c1", json!({})).await;
    let ids = f.state.worktree_ids(f.path());
    let reloaded = restarted(&f);
    let root = f.path().join(".claude/worktrees");
    let hidden = f.path().join(".claude/worktrees-hidden");
    // Git keeps its records of `hand` and `kid`, and loses those of `w` and `c1`.
    let records = f.path().join(".git/worktrees");
    let moved = [
        (root, hidden),
        (records.join("w"), f.path().join(".git/w-hidden")),
        (records.join("c1"), f.path().join(".git/c1-hidden")),
    ];
    for (from, to) in &moved {
        std::fs::rename(from, to).unwrap();
    }
    reloaded.refresh_worktrees(f.path());
    assert_eq!(reloaded.worktree_ids(f.path()), ids);
    for (from, to) in &moved {
        std::fs::rename(to, from).unwrap();
    }
    reloaded.refresh_worktrees(f.path());
    let views = reloaded.worktree_parent_views(f.path());
    assert_eq!(views["c1"].name, "w");
    assert_eq!(views["c1"].state.as_str(), "known");
}

// --- US4: the catalog carries the parent for the sidebar --------------------------------------

/// The parent label the catalog snapshot gives worktree `dir`.
pub(crate) fn snapshot_parent(
    f: &Fixture,
    dir: &str,
) -> Option<micold_core::workspaces::worktree::ParentLabel> {
    let project = f.path();
    f.state
        .catalog_snapshot()
        .projects
        .into_iter()
        .find(|p| p.path == project)?
        .worktrees
        .into_iter()
        .find(|w| w.dir_name == dir)?
        .parent
}

#[tokio::test]
async fn the_snapshot_labels_a_child_with_its_parents_current_name_and_marks_a_removed_one() {
    let f = Fixture::new().await;
    f.create(sid(3), "c1", json!({})).await;
    f.create(sid(1), "c2", json!({})).await;
    let label = |name: &str, removed| {
        Some(micold_core::workspaces::worktree::ParentLabel {
            name: name.into(),
            removed,
        })
    };
    assert_eq!(snapshot_parent(&f, "c1"), label("w", false));
    assert_eq!(snapshot_parent(&f, "c2"), label("default", false));
    assert_eq!(snapshot_parent(&f, "hand"), None, "no parent, no label");
    ops::rename_worktree(&f.state, f.path(), "w", "A new name").unwrap();
    assert_eq!(snapshot_parent(&f, "c1"), label("A new name", false));
    f.delete("w").await;
    assert_eq!(
        snapshot_parent(&f, "c1"),
        label("A new name", true),
        "a removed parent keeps the last name it was shown by"
    );
}

// --- US3: removed parent ----------------------------------------------------------------------

#[tokio::test]
async fn deleting_the_parent_leaves_children_removed_and_a_same_name_worktree_adopts_none() {
    let f = Fixture::new().await;
    f.create(sid(3), "c1", json!({})).await;
    f.delete("w").await;
    assert_eq!(
        parent_of(&f.row("c1").await),
        (Some("w"), Some("removed")),
        "the child keeps the last name and no error is raised"
    );
    f.create(sid(1), "w", json!({"mode": "existing_local"}))
        .await;
    assert_eq!(parent_of(&f.row("c1").await), (Some("w"), Some("removed")));
    assert_eq!(
        parent_of(&f.row("w").await),
        (Some("default"), Some("known"))
    );
    assert!(
        f.rows(sid(1), json!({"parent": "w"})).await.is_empty(),
        "the recreated worktree has no children"
    );
}

#[tokio::test]
async fn deleting_a_child_drops_its_entries() {
    let f = Fixture::new().await;
    f.create(sid(3), "c1", json!({})).await;
    f.delete("c1").await;
    assert!(!f.state.worktree_ids(f.path()).contains_key("c1"));
    assert!(!f.state.worktree_parent_views(f.path()).contains_key("c1"));
}

// --- US5: sessions ----------------------------------------------------------------------------

#[tokio::test]
async fn session_rows_carry_the_worktrees_parent_independent_of_origin() {
    let f = Fixture::new().await;
    f.state.refresh_worktrees(f.path());
    let placed = f
        .state
        .place_worktree(
            f.path(),
            Some(micold_core::workspaces::worktree_parent::ParentChoice::Worktree("w".into())),
        )
        .unwrap();
    f.state
        .record_worktree_parent(f.path(), "kid", placed.as_ref());
    let sessions = f.call(sid(1), "list_sessions", json!({})).await;
    let rows = sessions["sessions"].as_array().unwrap();
    let of = |n: u128| {
        rows.iter()
            .find(|r| r["ref"] == sid(n).0.to_string())
            .unwrap()
            .clone()
    };
    assert_eq!(parent_of(&of(5)), (Some("w"), Some("known")));
    assert_eq!(parent_of(&of(3)), (None, None), "w is unparented");
    assert_eq!(parent_of(&of(1)), (None, None), "default has none");
    assert!(
        of(5).get("origin").is_none(),
        "origin is independent (FR-011)"
    );
    let one = f
        .call(
            sid(1),
            "get_session",
            json!({"session": sid(5).0.to_string()}),
        )
        .await;
    assert_eq!(parent_of(&one), (Some("w"), Some("known")));
}
