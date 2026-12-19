//! Spec 2449 (M4 of #2286): the start gate over the real tool server. With `[session.start_gate]`
//! at `block`, a daemon short of memory refuses `create_session` and `create_worktree` with a
//! session as `no_capacity` and a reason, and creates nothing; in `warn` mode, the default until
//! M5 (owner decision D7), the start goes through. This is the one daemon test that runs the gate
//! with its defaults (every other test pins it open, see `open_gate_config`). The figures are the
//! daemon's own cgroup sample, held as the sampler holds it.

use serde_json::json;

use micold_core::memory::{MemoryEvents, MemorySnapshot};

use super::mcp_depth_limit::{set_session_config, Fixture, DEFAULT};
use super::mcp_support::host_config;

pub(crate) fn sample(limit_mib: u64, available_mib: u64) -> MemorySnapshot {
    MemorySnapshot {
        limit_mib,
        current_mib: limit_mib.saturating_sub(available_mib),
        reclaimable_mib: 0,
        available_mib,
        percent_used: 0,
        events: MemoryEvents::default(),
        taken_at: 0,
    }
}

/// An explicit block mode, and a load bar no test host reaches.
pub(crate) const BLOCK: &str = "[session.start_gate]\nmode = \"block\"\nmax_load = 1000000.0\n";

fn assert_no_capacity(error: &serde_json::Value) {
    assert_eq!(error["code"], "no_capacity", "{error}");
    assert_eq!(error["category"], "service_error", "{error}");
    let message = error["message"].as_str().unwrap_or_default();
    assert!(message.starts_with("no_capacity: "), "{error}");
    assert!(
        message.contains("MiB"),
        "the reason names the figures: {error}"
    );
    assert!(
        !error["next"].as_str().unwrap_or_default().is_empty(),
        "{error}"
    );
}

#[tokio::test]
async fn a_daemon_short_of_memory_refuses_to_start_a_session_and_creates_nothing() {
    let f = Fixture::unconfigured().await;
    set_session_config(&f.state, BLOCK);
    f.state.memory().replace(&Some(sample(6144, 500)));
    let error = f
        .err(DEFAULT, "create_session", json!({"worktree": "default"}))
        .await;
    assert_no_capacity(&error);
    let error = f.refused(DEFAULT, "g1", json!({"prompt": "go"})).await;
    assert_no_capacity(&error);
    f.assert_nothing_of("g1");
}

/// Owner decision D7: with no `[session.start_gate]` setting at all the mode is `warn` until M5
/// of #2286 switches it to `block`, so a short daemon still starts the session (the gate only
/// logs what it would refuse).
#[tokio::test]
async fn with_no_setting_the_default_mode_is_warn_and_a_short_daemon_starts_the_session() {
    let f = Fixture::unconfigured().await;
    f.state.set_config(host_config(""));
    f.state.memory().replace(&Some(sample(6144, 500)));
    let result = f.attempt(DEFAULT, "g0", json!({"prompt": "go"})).await;
    assert_passed_the_gate(&f, "g0", &result);
}

/// The gate let the start through: the call may still fail later (a test host has no Claude
/// Code), but never for capacity; a call that succeeds created the worktree.
fn assert_passed_the_gate(f: &Fixture, dir: &str, result: &serde_json::Value) {
    let code = &result["structuredContent"]["error"]["code"];
    assert_ne!(code, "no_capacity", "{result}");
    if result["isError"] == false {
        assert!(
            f.state.worktree_ids(f.path()).contains_key(dir),
            "{dir} was created: {result}"
        );
    }
}

#[tokio::test]
async fn an_explicit_warn_lets_a_short_daemon_start_the_session() {
    let f = Fixture::unconfigured().await;
    set_session_config(&f.state, "[session.start_gate]\nmode = \"warn\"\n");
    f.state.memory().replace(&Some(sample(6144, 500)));
    let result = f.attempt(DEFAULT, "g2", json!({"prompt": "go"})).await;
    assert_passed_the_gate(&f, "g2", &result);
}

/// A configuration is set once, so block mode with room needs its own daemon.
#[tokio::test]
async fn block_mode_with_room_lets_the_start_through() {
    let f = Fixture::unconfigured().await;
    set_session_config(&f.state, BLOCK);
    f.state.memory().replace(&Some(sample(6144, 5000)));
    let result = f.attempt(DEFAULT, "g3", json!({"prompt": "go"})).await;
    assert_passed_the_gate(&f, "g3", &result);
}
