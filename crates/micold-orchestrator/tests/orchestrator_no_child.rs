//! User Story 1, scenario 2 (FR-001) and US5.2: the orchestrator hosts no session, so its process
//! has no child. Its own test binary (#2666): [`support::child_count`] sees every child of the
//! process, so beside the tests of `orchestrator` that spawn sessions a count raced them.

#[path = "orchestrator/support.rs"]
mod support;

use micold_core::platform::protocol::messages::ClientMsg;
use serde_json::Value;

use support::{announcement, child_count, children_quiet, record_when, FakeDaemon, Orchestrator};

fn online(record: &Value) -> bool {
    record["health"] == "online"
}

#[tokio::test]
async fn no_child_process_is_spawned() {
    let _quiet = children_quiet().await;
    let orchestrator = Orchestrator::start().await;
    let mut link = FakeDaemon::link(&orchestrator, &announcement("box")).await;
    link.send(ClientMsg::Goodbye).await;
    drop(link);
    // The orchestrator builds no `DaemonState`, so nothing owns a PTY or a supervisor: its process
    // has no child after serving the link.
    assert_eq!(child_count(), 0);
    drop(orchestrator);
}

/// US5.2 and FR-009 (sessions keep running, intact when the link returns) hold by construction:
/// the orchestrator hosts no session and has no way to reach a daemon's state, so no test can
/// observe them from here. What is observable is that it starts no child process and writes only
/// its registry.
#[tokio::test]
async fn the_orchestrator_hosts_no_session_and_writes_only_its_registry() {
    let _quiet = children_quiet().await;
    let orchestrator = Orchestrator::start().await;
    let link = FakeDaemon::link(&orchestrator, &announcement("box")).await;
    record_when(&orchestrator, "box", online).await;
    drop(link);
    let restarted = orchestrator.restart().await;
    let _link = FakeDaemon::link(&restarted, &announcement("box")).await;
    record_when(&restarted, "box", online).await;

    assert_eq!(child_count(), 0);
    // Listed once stopped: the stop waits for the last save, so no write is half done.
    let registry_dir = restarted.registry_file().parent().unwrap().to_owned();
    let _dir = restarted.stop().await;

    let kept: Vec<_> = std::fs::read_dir(registry_dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(kept, ["registry.json"]);
}
