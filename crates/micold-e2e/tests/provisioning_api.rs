//! #1957 T029: the provisioning client API against a real orchestrator (its `/api/ws` server, store
//! and supervisor) and a fake target: an owner adds and starts a pod daemon and it reaches
//! Running, and a second connection sees the add as one change. In-process, so it needs no cluster.

mod provisioning_rig;

use std::time::Duration;

use provisioning_rig::{pod_settings, wait_for_state, Orchestrator};
use serde_json::{json, Value};

#[test]
fn an_owner_adds_a_pod_daemon_and_starts_it_to_running() {
    let rig = Orchestrator::start();
    let mut ws = rig.connect();
    let added = ws
        .ask(
            json!({"type": "add_provisioned_daemon", "name": "build box",
            "settings": pod_settings()}),
        )
        .unwrap();
    assert_eq!(added["type"], "provisioned_daemon", "{added}");
    assert_eq!(added["row"]["state"], "stopped", "{added}");
    let id = added["row"]["id"].as_str().unwrap().to_owned();

    let started = ws
        .ask(json!({"type": "start_provisioned_daemon", "daemon": id}))
        .unwrap();
    assert_eq!(started["type"], "ok", "{started}");

    let state = wait_for_state(&mut ws, "running", Duration::from_secs(10));
    assert_eq!(state, "running");
    assert_eq!(rig.fake.start_count(), 1);
}

#[test]
fn a_second_connection_sees_one_change_for_an_added_daemon() {
    let rig = Orchestrator::start();
    let mut owner = rig.connect();
    let mut watcher = rig.connect();
    let subscribed = watcher.ask(json!({"type": "subscribe"})).unwrap();
    assert_eq!(subscribed["type"], "subscribed", "{subscribed}");

    let added = owner
        .ask(json!({"type": "add_provisioned_daemon", "name": "shared",
            "settings": pod_settings()}))
        .unwrap();
    let id = added["row"]["id"].as_str().unwrap();

    let frame = watcher.read_text().unwrap();
    let changes: Value = serde_json::from_str(&frame).unwrap();
    assert_eq!(changes["type"], "changes", "{changes}");
    let list = changes["changes"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{changes}");
    assert_eq!(list[0]["entity"]["type"], "provisioned", "{changes}");
    assert_eq!(list[0]["entity"]["value"]["id"], id, "{changes}");
}
