//! What the `tokens` suite shares: the client API through a port-forward and the fake GitHub's log.

use std::time::{Duration, Instant};

use micold_e2e::cluster::{http_get, Cluster, PortForward};
use micold_e2e::ws::Ws;
use serde_json::{json, Value};

/// The orchestrator's client API, on the pod's loopback (`orchestrator.api.port`).
pub const API_TARGET: &str = "deployment/micold-orchestrator";
pub const API_PORT: u16 = 8730;
/// An origin `ci/tokens.yaml` allows.
pub const ORIGIN: &str = "http://127.0.0.1:8081";
/// The fake GitHub's Pod (`deploy/e2e/fake-github.yaml`).
const FAKE_TARGET: &str = "pod/fake-github";
const FAKE_PORT: u16 = 8080;

pub struct Api {
    cluster: Cluster,
    _forward: PortForward,
    addr: std::net::SocketAddr,
}

impl Api {
    pub fn open(cluster: &Cluster) -> Self {
        let forward = cluster
            .port_forward(API_TARGET, API_PORT)
            .expect("kubectl port-forward to the client API");
        let addr = forward.addr;
        Self {
            cluster: cluster.clone(),
            _forward: forward,
            addr,
        }
    }

    /// A new connection from the allowed origin.
    pub fn connect(&self) -> Ws {
        Ws::connect(self.addr, ORIGIN).expect("the client API accepts the upgrade")
    }

    /// Repeats `step` once a second until it gives a value, or panics after `within` naming `what`.
    pub fn until<T>(&self, what: &str, within: Duration, mut step: impl FnMut() -> Option<T>) -> T {
        let started = Instant::now();
        loop {
            if let Some(v) = step() {
                return v;
            }
            assert!(
                started.elapsed() < within,
                "{what} did not happen within {within:?}"
            );
            std::thread::sleep(Duration::from_secs(1));
        }
    }

    /// The `Authorization` header of each request the fake GitHub saw on `path`, oldest first.
    pub fn fake_authorizations(&self, path: &str) -> Vec<String> {
        let forward = self
            .cluster
            .port_forward(FAKE_TARGET, FAKE_PORT)
            .expect("kubectl port-forward to the fake GitHub");
        let (status, body) = http_get(forward.addr, "/__requests").expect("the fake's log");
        assert_eq!(status, 200, "{body}");
        let rows: Vec<Value> = serde_json::from_str(&body).expect("the fake's log is JSON");
        rows.iter()
            .filter(|r| r["path"] == json!(path))
            .map(|r| r["authorization"].as_str().unwrap_or_default().to_owned())
            .collect()
    }
}
