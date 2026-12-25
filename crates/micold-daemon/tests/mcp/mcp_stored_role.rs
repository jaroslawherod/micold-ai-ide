//! Spec 2414 M1 (`contracts/mcp-role.md`; US1, US2, FR-001 to FR-005, FR-007, FR-008): the daemon
//! stores a role and a depth when it creates a worktree or a session, always `worker` this
//! milestone whatever the agent passes, and `neighbourhood` reports the stored values.
//!
//! Fixture: the one of `mcp_depth_limit` (a real repository, a session in `default` and one in
//! each of the worktrees `a`, `b` and `c`).

use crate::mcp_depth_limit::{at, placed, set_max_depth, Fixture, DEFAULT, IN_A};
use crate::mcp_support::*;

use micold_core::platform::mcp::policy::CrossSessionAccess;
use micold_core::sessions::session::{AiCli, TerminalMode};
use micold_core::workspaces::depth::{Depth, Role, Standing};
use micold_core::workspaces::worktree::CreateMode;
use micold_daemon::workspaces::ops;
use serde_json::{json, Value};

fn worker_at(depth: u8) -> Standing {
    Standing::worker(Depth(depth))
}

/// A standing as read back from storage: the way a coordinator can exist at all this milestone.
fn stored(role: &str, depth: u8) -> Standing {
    serde_json::from_value(json!({"role": role, "depth": depth})).unwrap()
}

/// A1 (US1 s1): a worktree an agent in `default` creates is stored as a worker at depth 1.
#[tokio::test]
async fn a_worktree_created_from_default_is_stored_as_a_worker_at_depth_one() {
    let f = Fixture::new(None).await;
    f.create(DEFAULT, "a", json!({})).await;
    let standings = f.state.worktree_standings(f.path());
    assert_eq!(standings.get("a"), Some(&worker_at(1)), "{standings:?}");
}

/// A2 (US1 s2, FR-003): `role` and `depth` among the arguments are dropped: the answer and the
/// stored records are those of the call without them, and no error.
#[tokio::test]
async fn role_and_depth_passed_by_an_agent_are_ignored() {
    let plain = Fixture::new(None).await;
    let asked = Fixture::new(None).await;
    let plain_out = plain.create(DEFAULT, "a", json!({})).await;
    let asked_out = asked
        .create(DEFAULT, "a", json!({"role": "coordinator", "depth": 9}))
        .await;
    assert_eq!(asked_out["ref"], plain_out["ref"], "{asked_out}");
    assert_eq!(asked_out["parent"], plain_out["parent"], "{asked_out}");
    assert_eq!(
        asked.state.worktree_standings(asked.path()),
        plain.state.worktree_standings(plain.path()),
        "the stored records must not depend on a role or depth argument"
    );
    assert_eq!(
        asked.state.worktree_standings(asked.path()).get("a"),
        Some(&worker_at(1)),
        "a worktree created with role and depth arguments is still a worker at depth 1"
    );
}

/// A2 (US1 s2, FR-003): a deeper create by a session in `a`: the depth is the location's, not
/// the argument's.
#[tokio::test]
async fn a_depth_passed_by_an_agent_does_not_change_the_stored_depth() {
    let f = Fixture::new(None).await;
    f.create(DEFAULT, "a", json!({})).await;
    let b = f
        .create(IN_A, "b", json!({"role": "coordinator", "depth": 0}))
        .await;
    assert_eq!(b["ref"], "b", "{b}");
    assert_eq!(
        f.state.worktree_standings(f.path()).get("b"),
        Some(&worker_at(2)),
        "the depth is the location's (2), not the argument's (0)"
    );
}

/// A5 (US1 s5, FR-008): a create refused for depth records no role, depth or parent.
#[tokio::test]
async fn a_refused_create_records_no_standing() {
    let f = Fixture::new(None).await;
    f.chain_by_hand();
    let before = f.state.worktree_standings(f.path());
    let error = f
        .refused(DEFAULT, "d", json!({"parent": "c", "role": "coordinator"}))
        .await;
    assert_eq!(error["category"], "depth_limit", "{error}");
    f.assert_nothing_of("d");
    let after = f.state.worktree_standings(f.path());
    assert_eq!(
        after, before,
        "a refused create must change no stored standing"
    );
    assert!(!after.contains_key("d"), "{after:?}");
}

/// A4 (US1 s4, FR-004): a worktree made the way the app makes one (no parent named) is stored as
/// a worker at depth 1, and the session started in it as a worker at its depth.
#[tokio::test]
async fn a_worktree_made_by_the_app_is_stored_as_a_worker() {
    let f = Fixture::new(None).await;
    let created = ops::create_unparented_worktree(
        &f.state,
        f.path().to_path_buf(),
        micold_core::workspaces::naming::DerivedNames {
            dir_name: "made-by-app".into(),
            branch: "made-by-app".into(),
        },
        CreateMode::NewBranch,
        None,
    )
    .await;
    assert!(created.is_ok(), "{created:?}");
    assert_eq!(
        f.state.worktree_standings(f.path()).get("made-by-app"),
        Some(&worker_at(1)),
        "the app-made worktree is stored as a worker at depth 1"
    );
    assert_eq!(
        f.state.location_standing(f.path(), "made-by-app"),
        worker_at(1),
        "a session started in the app-made worktree is a worker at depth 1"
    );
    assert_eq!(
        f.state.location_standing(f.path(), ""),
        worker_at(0),
        "a session in default is a worker at depth 0"
    );
}

/// A6 (US2 s1): the caller's own `session` entry and its worktree carry the stored depth and
/// role of what an agent created.
#[tokio::test]
async fn neighbourhood_reports_the_stored_standing_of_a_created_worktree() {
    let f = Fixture::new(None).await;
    f.create(DEFAULT, "a", json!({})).await;
    f.create(IN_A, "b", json!({})).await;
    let out = f.near(IN_A).await;
    assert_eq!(
        out["session"],
        json!({"depth": 1, "role": "worker"}),
        "{out}"
    );
    assert_eq!(placed(&out["worktree"]), at("a", 1, "worker"), "{out}");
}

/// A7 (US2 s2, FR-004): a session in `default` reports depth 0 and role `worker`.
#[tokio::test]
async fn a_session_in_default_reports_depth_zero_and_worker() {
    let f = Fixture::new(None).await;
    let out = f.near(DEFAULT).await;
    assert_eq!(
        out["session"],
        json!({"depth": 0, "role": "worker"}),
        "{out}"
    );
    assert_eq!(out["max_depth"], 3, "{out}");
}

/// A8 (US2 s3, FR-005): every session row of an entry carries its own stored depth and role,
/// beside the entry's own.
#[tokio::test]
async fn every_entry_and_session_row_carries_depth_and_role() {
    let f = Fixture::new(None).await;
    f.chain_by_hand();
    let out = f.near(DEFAULT).await;
    let default_rows = out["worktree"]["sessions"].as_array().unwrap();
    assert!(!default_rows.is_empty(), "{out}");
    let a_rows = out["children"][0]["sessions"].as_array().unwrap();
    assert!(!a_rows.is_empty(), "{out}");
    for (row, depth) in default_rows
        .iter()
        .map(|r| (r, 0))
        .chain(a_rows.iter().map(|r| (r, 1)))
    {
        assert_eq!(row["depth"], depth, "{row}");
        assert_eq!(row["role"], "worker", "{row}");
    }
}

/// A9 (US2 s4): lowering `session.max_depth` changes only `max_depth`.
#[tokio::test]
async fn lowering_the_maximum_moves_no_stored_standing() {
    let f = Fixture::unconfigured().await;
    f.chain_by_hand();
    let before = f.state.worktree_standings(f.path());
    set_max_depth(&f.state, 1);
    assert_eq!(f.state.worktree_standings(f.path()), before);
    let out = f.near(DEFAULT).await;
    assert_eq!(out["max_depth"], 1, "{out}");
    assert_eq!(placed(&out["children"][0]), at("a", 1, "worker"), "{out}");
}

/// A10 (US2 s5, FR-007): a session record written before the feature, with no role or depth, is
/// loaded as a worker at the depth of its location and reported so.
#[tokio::test]
async fn a_session_record_without_standing_is_loaded_as_a_worker_at_its_locations_depth() {
    let f = Fixture::new(None).await;
    f.chain_by_hand();
    let stored = f.state.session_standings(f.path());
    assert!(
        Fixture::seeded_sessions()
            .iter()
            .all(|s| s.standing.is_none()),
        "the seeded session records carry no standing: the fill at load is what is proven"
    );
    assert_eq!(stored.get(&sid(DEFAULT)), Some(&worker_at(0)), "{stored:?}");
    assert_eq!(stored.get(&sid(IN_A)), Some(&worker_at(1)), "{stored:?}");
    let out = f.near(IN_A).await;
    assert_eq!(
        out["session"],
        json!({"depth": 1, "role": "worker"}),
        "{out}"
    );
}

/// FR-001, FR-005: what is stored is what is reported, not something derived: a stored
/// coordinator at a depth its location does not give is reported as stored.
#[tokio::test]
async fn neighbourhood_reports_the_role_and_depth_as_stored() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    let mut caller = session(sid(7), None, TerminalMode::AiCli, AiCli::ClaudeCode);
    caller.standing = Some(stored("coordinator", 2));
    let state = state_over(
        vec![(project.path().to_path_buf(), true, vec![caller])],
        store.path(),
    );
    state
        .set_cross_session_access(CrossSessionAccess::Auto)
        .unwrap();
    let addr = serve_tool_server(&state, store.path().join("mcp")).await;
    let out: Value = call_ok(
        addr,
        &credential(&state, sid(7)),
        "neighbourhood",
        json!({}),
    )
    .await;
    assert_eq!(
        out["session"],
        json!({"depth": 2, "role": "coordinator"}),
        "{out}"
    );
    assert_eq!(
        Role::Coordinator,
        state.session_standings(project.path())[&sid(7)].role()
    );
}

/// A8 (US2 s3, FR-005): a stored coordinator seen from another session appears in its worktree's
/// session row as `coordinator` at its stored depth, not as a constant `worker`.
#[tokio::test]
async fn a_stored_coordinator_appears_in_a_session_row_as_a_coordinator() {
    let project = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    init_repo(project.path());
    let caller = session(sid(7), None, TerminalMode::AiCli, AiCli::ClaudeCode);
    let mut lead = session(sid(8), None, TerminalMode::AiCli, AiCli::ClaudeCode);
    lead.standing = Some(stored("coordinator", 2));
    let state = state_over(
        vec![(project.path().to_path_buf(), true, vec![caller, lead])],
        store.path(),
    );
    state
        .set_cross_session_access(CrossSessionAccess::Auto)
        .unwrap();
    let addr = serve_tool_server(&state, store.path().join("mcp")).await;
    let out: Value = call_ok(
        addr,
        &credential(&state, sid(7)),
        "neighbourhood",
        json!({}),
    )
    .await;
    let rows = out["worktree"]["sessions"].as_array().unwrap();
    let row = rows
        .iter()
        .find(|r| r["ref"] == sid(8).0.to_string())
        .unwrap_or_else(|| panic!("no row for the coordinator: {out}"));
    assert_eq!(
        row["role"], "coordinator",
        "the row reports the stored role: {row}"
    );
    assert_eq!(row["depth"], 2, "the row reports the stored depth: {row}");
    let own = rows
        .iter()
        .find(|r| r["ref"] == sid(7).0.to_string())
        .unwrap_or_else(|| panic!("no row for the caller: {out}"));
    assert_eq!(
        own["role"], "worker",
        "the caller's own row is a worker: {own}"
    );
}
