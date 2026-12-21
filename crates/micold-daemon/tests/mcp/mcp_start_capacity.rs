//! Spec 2449 FR-007, FR-008 (M2): `start_capacity` over the real tool server. It is read-only and
//! open to any caller, and its `admit` and `reason` are the decision `create_session` and
//! `create_worktree` refuse by, from the same readings; it creates nothing.

use serde_json::json;

use super::mcp_depth_limit::{set_session_config, Fixture, DEFAULT, IN_A};
use super::mcp_start_gate::{sample, BLOCK};
use super::mcp_support::host_config;

/// A daemon with room admits: the cap, the live counts and the free slots come from its cgroup.
#[tokio::test]
async fn a_daemon_with_room_reports_its_cap_and_admits() {
    let f = Fixture::unconfigured().await;
    set_session_config(&f.state, BLOCK);
    f.state.memory().replace(&Some(sample(6144, 5000)));
    let out = f.call(DEFAULT, "start_capacity", json!({})).await;
    assert_eq!(out["mode"], "block", "{out}");
    assert_eq!(out["cap"], 3, "{out}");
    assert_eq!(out["live_workers"], 0, "{out}");
    assert_eq!(out["live_coordinators"], 0, "{out}");
    assert_eq!(out["free_workers"], 3, "{out}");
    assert_eq!(out["admit"], true, "{out}");
    assert_eq!(out["reason"], json!(null), "{out}");
}

/// A daemon short of memory does not admit, and its `reason` is the refusal's own text: the view
/// and the refusal never disagree. Asking creates no worktree.
#[tokio::test]
async fn the_view_agrees_with_a_refusal_and_creates_nothing() {
    let f = Fixture::unconfigured().await;
    set_session_config(&f.state, BLOCK);
    f.state.memory().replace(&Some(sample(6144, 500)));
    let out = f.call(IN_A, "start_capacity", json!({})).await;
    assert_eq!(out["admit"], false, "{out}");
    let reason = out["reason"].as_str().unwrap_or_default().to_string();
    assert!(reason.contains("500 MiB"), "{out}");
    f.assert_nothing_of("s1");
    let refusal = f.refused(DEFAULT, "s1", json!({"prompt": "go"})).await;
    assert_eq!(refusal["code"], "no_capacity", "{refusal}");
    assert_eq!(
        refusal["message"],
        format!("no_capacity: {reason}"),
        "{refusal}"
    );
    f.assert_nothing_of("s1");
}

/// Owner decision D7: with no setting the view reports the default mode, `warn`.
#[tokio::test]
async fn with_no_setting_the_view_reports_the_default_mode_warn() {
    let f = Fixture::unconfigured().await;
    f.state.set_config(host_config(""));
    f.state.memory().replace(&Some(sample(6144, 5000)));
    let out = f.call(DEFAULT, "start_capacity", json!({})).await;
    assert_eq!(out["mode"], "warn", "{out}");
    assert_eq!(out["admit"], true, "{out}");
}

/// `warn` mode only changes what a start does: the view still says what the decision is.
#[tokio::test]
async fn warn_mode_reports_the_mode_and_the_verdict_a_start_would_get() {
    let f = Fixture::unconfigured().await;
    set_session_config(&f.state, "[session.start_gate]\nmode = \"warn\"\n");
    f.state.memory().replace(&Some(sample(6144, 500)));
    let out = f.call(DEFAULT, "start_capacity", json!({})).await;
    assert_eq!(out["mode"], "warn", "{out}");
    assert_eq!(out["admit"], false, "{out}");
    assert!(out["reason"].is_string(), "{out}");
}

/// No cgroup figures: no cap, and the view admits on what it can see.
#[tokio::test]
async fn without_a_cgroup_limit_the_cap_and_free_slots_are_null() {
    let f = Fixture::unconfigured().await;
    set_session_config(&f.state, BLOCK);
    f.state.memory().replace(&None);
    let out = f.call(DEFAULT, "start_capacity", json!({})).await;
    assert_eq!(out["cap"], json!(null), "{out}");
    assert_eq!(out["free_workers"], json!(null), "{out}");
    assert_eq!(out["admit"], true, "{out}");
}
