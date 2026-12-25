//! #1957 T047 (FR-022, SC-007, US3 scenario 2): an orchestrator restarted over the same data lists
//! the daemons it provisioned with their last known state, and does nothing to their target: a
//! running daemon is neither started again nor stopped, and a stopped one stays stopped. The daemon
//! links back by itself through the generic daemon reconnect loop, which needs a real daemon: the kind
//! `provisioner` shard (scripts/e2e/e2e-kind.sh) restarts the orchestrator and checks that the pod is kept
//! and re-links (SC-007). In-process over a fake target.

mod provisioning_rig;

use std::time::{Duration, Instant};

use provisioning_rig::{pod_settings, wait_for_state, Orchestrator};
use serde_json::{json, Value};

/// SC-007: the owner sees the daemon back within this long, with no action.
const BACK_WITHIN: Duration = Duration::from_secs(60);

fn add(ws: &mut micold_e2e::platform::ws::Ws, name: &str) -> String {
    let added = ws
        .ask(json!({"type": "add_provisioned_daemon", "name": name, "settings": pod_settings()}))
        .unwrap();
    added["row"]["id"].as_str().unwrap().to_owned()
}

fn start_to_running(ws: &mut micold_e2e::platform::ws::Ws, id: &str) {
    let started = ws
        .ask(json!({"type": "start_provisioned_daemon", "daemon": id}))
        .unwrap();
    assert_eq!(started["type"], "ok", "{started}");
    assert_eq!(
        wait_for_state(ws, "running", Duration::from_secs(10)),
        "running"
    );
}

fn rows(ws: &mut micold_e2e::platform::ws::Ws) -> Vec<Value> {
    let listed = ws.ask(json!({"type": "list_provisioned_daemons"})).unwrap();
    listed["rows"].as_array().unwrap().clone()
}

#[test]
fn a_running_provisioned_daemon_is_listed_running_after_a_restart_and_its_target_is_untouched() {
    let rig = Orchestrator::start();
    let mut ws = rig.connect();
    let id = add(&mut ws, "build box");
    start_to_running(&mut ws, &id);
    let calls_before = rig.fake.calls();
    assert_eq!(rig.fake.start_count(), 1);
    drop(ws);

    let began = Instant::now();
    let rig = rig.restart();
    let mut ws = rig.connect();
    let state = wait_for_state(&mut ws, "running", BACK_WITHIN);
    assert_eq!(
        state, "running",
        "the daemon is not running after a restart"
    );
    assert!(began.elapsed() < BACK_WITHIN);
    let listed = rows(&mut ws);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0]["id"], id.as_str(), "{listed:?}");
    // No re-provision, and no call of any kind to its target (FR-022).
    assert_eq!(
        rig.fake.start_count(),
        1,
        "a restart started the daemon again"
    );
    assert_eq!(
        rig.fake.calls(),
        calls_before,
        "a restart touched the target"
    );
}

#[test]
fn a_daemon_the_owner_stopped_stays_stopped_after_a_restart() {
    let rig = Orchestrator::start();
    let mut ws = rig.connect();
    let id = add(&mut ws, "idle box");
    start_to_running(&mut ws, &id);
    let stopped = ws
        .ask(json!({"type": "stop_provisioned_daemon", "daemon": id, "confirm": true}))
        .unwrap();
    assert_eq!(stopped["type"], "ok", "{stopped}");
    assert_eq!(
        wait_for_state(&mut ws, "stopped", Duration::from_secs(10)),
        "stopped"
    );
    let calls_before = rig.fake.calls();
    drop(ws);

    let rig = rig.restart();
    let mut ws = rig.connect();
    assert_eq!(
        wait_for_state(&mut ws, "stopped", Duration::from_secs(10)),
        "stopped"
    );
    assert_eq!(
        rig.fake.start_count(),
        1,
        "a restart started a stopped daemon"
    );
    assert_eq!(
        rig.fake.calls(),
        calls_before,
        "a restart touched the target"
    );
}
