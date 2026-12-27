//! #2452 US2.6: a daemon announces `daemon-facts/1`, but an orchestrator whose verdict does not list
//! it must never get a `DaemonFacts` frame (it would end the link), however long the link stays up.
//! The in-process orchestrator always lists the capability, so this runs against the scripted one.

use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::fleet::dial::LinkStatus;
use micold_core::platform::protocol::codec::Frame;
use micold_core::platform::protocol::messages::ClientMsg;
use micold_daemon::fleet::orchestrator_link::facts::FactsTiming;
use micold_daemon::fleet::orchestrator_link::{announcement, spawn_timed};
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;

use crate::{link_to, status_is, FakeOrchestrator};
use futures_util::StreamExt;

/// A report every 100 ms, so a daemon that would send one has sent several within the wait.
const TIMING: FactsTiming = FactsTiming {
    interval: Duration::from_millis(100),
    min_interval: Duration::from_millis(20),
};

#[tokio::test]
async fn a_daemon_sends_no_facts_to_an_orchestrator_that_does_not_list_the_capability() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("orchestrator.sock");
    let fake = FakeOrchestrator::bind(&socket);
    let config = link_to(&socket);
    let state = Arc::new(DaemonState::new(Catalog::ephemeral()));
    let handle = spawn_timed(&config, announcement(&config), Some(state), TIMING).unwrap();

    // `Incoming::accepted` sends a verdict with no capabilities.
    let mut wire = fake.accept().await.link().await;
    status_is(&handle, LinkStatus::Linked).await;

    let deadline = Instant::now() + Duration::from_millis(600);
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match tokio::time::timeout(left, wire.framed.next()).await {
            Err(_) => break,
            Ok(Some(Ok(Frame::Control(ClientMsg::DaemonFacts { facts })))) => {
                panic!(
                    "a facts frame to an orchestrator that did not list the capability: {facts:?}"
                )
            }
            Ok(Some(Ok(_))) => {}
            Ok(other) => panic!("the link ended: {other:?}"),
        }
    }
    assert_eq!(handle.status(), LinkStatus::Linked, "the link stays up");
}
