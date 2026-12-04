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
            if started.elapsed() >= within {
                panic!(
                    "{what} did not happen within {within:?}\n{}",
                    self.diagnostics()
                );
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }

    /// What explains a timeout: the daemon's and the fake GitHub's logs and the requests the fake
    /// saw (method, path, whether it carried an `Authorization` header; never its value).
    fn diagnostics(&self) -> String {
        let tail = |text: String| {
            let lines: Vec<&str> = text.lines().collect();
            lines[lines.len().saturating_sub(40)..].join("\n")
        };
        let daemon = self
            .cluster
            .logs("daemon-0", false)
            .map_or_else(|e| format!("unavailable: {e}"), tail);
        let fake_log = self
            .cluster
            .kubectl(["logs", FAKE_TARGET, "--tail=40"])
            .output()
            .map_or_else(
                |e| format!("unavailable: {e}"),
                |o| {
                    format!(
                        "{}{}",
                        String::from_utf8_lossy(&o.stdout),
                        String::from_utf8_lossy(&o.stderr)
                    )
                },
            );
        let requests = self.fake_requests().map_or_else(
            |e| format!("unavailable: {e}"),
            |rows| {
                rows.iter()
                    .map(|r| {
                        let auth = r["authorization"].as_str().is_some_and(|a| !a.is_empty());
                        format!(
                            "{} {} authorization={}",
                            r["method"].as_str().unwrap_or("?"),
                            r["path"].as_str().unwrap_or("?"),
                            if auth { "present" } else { "none" }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            },
        );
        format!(
            "--- daemon-0 log (tail) ---\n{daemon}\n--- fake-github log (tail) ---\n{fake_log}\n--- fake-github /__requests ---\n{requests}"
        )
    }

    fn fake_requests(&self) -> Result<Vec<Value>, String> {
        let forward = self
            .cluster
            .port_forward(FAKE_TARGET, FAKE_PORT)
            .map_err(|e| e.to_string())?;
        let (status, body) = http_get(forward.addr, "/__requests").map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(format!("status {status}"));
        }
        serde_json::from_str(&body).map_err(|e| e.to_string())
    }

    /// The `Authorization` header of each request the fake GitHub saw on `path`, oldest first.
    pub fn fake_authorizations(&self, path: &str) -> Vec<String> {
        let rows = self.fake_requests().expect("the fake's log");
        rows.iter()
            .filter(|r| r["path"] == json!(path))
            .map(|r| r["authorization"].as_str().unwrap_or_default().to_owned())
            .collect()
    }
}
