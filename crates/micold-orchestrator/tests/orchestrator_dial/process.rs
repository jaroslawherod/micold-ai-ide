//! The wiring `server::run` does (#1725, T014), visible only from outside: the real
//! `micold-daemon --config` process, a real orchestrator in this process.

use std::time::{Duration, Instant};

use micold_core::fleet::connect::{connect, Connected};
use micold_core::fleet::endpoint::Endpoint;

use crate::daemon_process::start;
use crate::support::{record_when, Orchestrator, WITHIN};
use crate::FakeOrchestrator;

/// Wait until the daemon accepts a client: it is serving.
async fn serving(endpoint: &Endpoint) {
    let started = Instant::now();
    loop {
        if let Ok(Some(Connected::Ready(..))) = connect(endpoint, "dial-test").await {
            return;
        }
        assert!(started.elapsed() < WITHIN, "the daemon never served");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_process_with_the_link_enabled_is_listed_online() {
    let orchestrator = Orchestrator::start().await;
    let dir = tempfile::tempdir().unwrap();
    let (_daemon, endpoint) = start(
        dir.path(),
        &format!(
            "[orchestrator_link]\nenabled = true\nsocket = '{}'\n",
            orchestrator.socket.display()
        ),
    );

    let record = record_when(&orchestrator, "proc", |r| r["health"] == "online").await;
    assert_eq!(record["name"], "Process Host");
    serving(&endpoint).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_process_with_no_link_configured_never_dials() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("orchestrator.sock");
    let fake = FakeOrchestrator::bind(&socket);
    // The table is absent; `[orchestrator_link]` with `enabled = false` is the same.
    let (_daemon, endpoint) = start(
        dir.path(),
        &format!(
            "[orchestrator_link]\nenabled = false\nsocket = '{}'\n",
            socket.display()
        ),
    );
    serving(&endpoint).await;
    let dialled = tokio::time::timeout(Duration::from_secs(2), fake.accept()).await;
    assert!(dialled.is_err(), "a daemon with no link configured dialled");
}
