//! FR-012 (#1725, US5): the link status is observable on the daemon. `status.json` carries the
//! `link` object: the state and the refusal reason.

use std::sync::Arc;
use std::time::Duration;

use micold_core::fleet::announce::{LinkVerdict, RefuseReason};
use micold_core::fleet::dial::LinkStatus;
use micold_core::fleet::endpoint::Endpoint;
use micold_core::platform::protocol::version::PROTOCOL_VERSION;
use micold_daemon::fleet::orchestrator_link::spawn;
use micold_daemon::fleet::runtime_status;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;
use tokio::net::UnixListener;

use crate::support::within;
use crate::{link_to, FakeOrchestrator};

const MESSAGE: &str = "daemon hostbox speaks protocol version 1; this orchestrator speaks 2";

/// A daemon endpoint in `dir`: something accepts on its socket and its lock file names this
/// process.
fn live_endpoint(dir: &std::path::Path) -> (Endpoint, UnixListener) {
    let endpoint = Endpoint {
        socket_path: dir.join("d.sock"),
        lock_path: dir.join("d.lock"),
    };
    let listener = UnixListener::bind(&endpoint.socket_path).unwrap();
    std::fs::write(&endpoint.lock_path, format!("{}\n", std::process::id())).unwrap();
    (endpoint, listener)
}

/// `status.json` as JSON, once it is written and `ready` holds.
async fn status_json_when(
    endpoint: &Endpoint,
    ready: impl Fn(&serde_json::Value) -> bool,
) -> serde_json::Value {
    within("status.json is written", async {
        loop {
            let parsed = std::fs::read_to_string(runtime_status::path(endpoint))
                .ok()
                .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
            if let Some(value) = parsed.filter(|v| ready(v)) {
                return value;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
}

/// The link object in `status.json` (#1725 FR-012).
#[tokio::test]
async fn status_json_carries_the_link_state_and_the_refusal_reason() {
    let dir = tempfile::tempdir().unwrap();
    let (endpoint, _listener) = live_endpoint(dir.path());
    let socket = dir.path().join("orchestrator.sock");
    let fake = FakeOrchestrator::bind(&socket);
    let handle = spawn(&link_to(&socket)).unwrap();
    let state = Arc::new(DaemonState::new(Catalog::ephemeral()));
    runtime_status::spawn(state, endpoint.clone(), Some(handle.watch()));

    let mut incoming = fake.accept().await;
    incoming
        .verdict(&LinkVerdict::Refused {
            reason: RefuseReason::VersionMismatch,
            orchestrator_version: PROTOCOL_VERSION,
            daemon_version: PROTOCOL_VERSION,
            message: MESSAGE.into(),
        })
        .await;

    let status = status_json_when(&endpoint, |v| {
        v["link"]["state"] == "refused-version-mismatch"
    })
    .await;
    assert_eq!(status["link"]["detail"], MESSAGE);
    assert!(
        status["link"]["since"]
            .as_u64()
            .is_some_and(|since| since > 0),
        "{status}"
    );
    assert_eq!(
        handle.status(),
        LinkStatus::Refused(RefuseReason::VersionMismatch)
    );
}

#[tokio::test]
async fn a_daemon_with_no_link_writes_no_link_object_to_status_json() {
    let dir = tempfile::tempdir().unwrap();
    let (endpoint, _listener) = live_endpoint(dir.path());
    let state = Arc::new(DaemonState::new(Catalog::ephemeral()));
    runtime_status::spawn(state, endpoint.clone(), None);

    let status = status_json_when(&endpoint, |_| true).await;
    assert!(status.get("link").is_none(), "{status}");
}
