//! What the `tokens` suite shares: the client API through a port-forward and the fake GitHub's log.

use std::net::SocketAddr;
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
    pub fn until<T>(&self, what: &str, within: Duration, step: impl FnMut() -> Option<T>) -> T {
        self.until_explained(what, within, String::new, step)
    }

    /// [`Self::until`], with `explain` added to the panic: what the caller saw when it gave up.
    pub fn until_explained<T>(
        &self,
        what: &str,
        within: Duration,
        explain: impl Fn() -> String,
        mut step: impl FnMut() -> Option<T>,
    ) -> T {
        let started = Instant::now();
        loop {
            if let Some(v) = step() {
                return v;
            }
            if started.elapsed() >= within {
                panic!(
                    "{what} did not happen within {within:?}\n{}\n{}",
                    explain(),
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

/// The identity of the project cloned from `https://github.com/octo/repo` (the snapshot's rows
/// carry none: the daemon names it `remote:github.com/<owner>/<repo>`).
pub const IDENTITY: &str = "remote:github.com/octo/repo";

/// A reply that is not an `error`, or a panic naming `what`.
pub fn ok(reply: Value, what: &str) -> Value {
    assert_ne!(reply["type"], "error", "{what} was refused: {reply}");
    reply
}

/// The id of the first online daemon, once there is one.
pub fn online_daemon(api: &Api, ws: &mut Ws) -> String {
    api.until("an online daemon", Duration::from_secs(120), || {
        let reply = ws.ask(json!({"type":"list_daemons"})).ok()?;
        reply["rows"]
            .as_array()?
            .iter()
            .find(|d| d["status"] == "online")
            .map(|d| d["id"].as_str().unwrap_or_default().to_owned())
    })
}

/// The id of the project cloned from `https://github.com/octo/repo` on `daemon` (added here unless
/// an earlier test of the suite did), once its clone is done.
pub fn cloned_project(api: &Api, ws: &mut Ws, daemon: &str) -> String {
    let row_of = |api: &Api, matches: &dyn Fn(&str) -> bool| -> Option<Value> {
        // One subscribe per connection: a fresh one each time.
        let mut sub = api.connect();
        let reply = sub.ask(json!({"type":"subscribe"})).ok()?;
        reply["snapshot"]["projects"]
            .as_array()?
            .iter()
            .find(|p| p["id"].as_str().is_some_and(matches))
            .cloned()
    };
    let of_daemon =
        |id: &str| id.starts_with(daemon) && id.ends_with(":remote:github.com/octo/repo");
    let project = match row_of(api, &of_daemon) {
        Some(row) => row["id"].as_str().expect("a project id").to_owned(),
        None => {
            let added = ok(
                ws.ask(json!({"type":"add_project","daemon":daemon,"url":"https://github.com/octo/repo"}))
                    .expect("add_project"),
                "add_project",
            );
            assert_eq!(added["type"], "project_added", "{added}");
            added["project"].as_str().expect("a project id").to_owned()
        }
    };
    api.until("the clone to finish", Duration::from_secs(120), || {
        let row = row_of(api, &|id| id == project)?;
        assert_ne!(row["clone"]["state"], "failed", "the clone failed: {row}");
        row["clone"].is_null().then_some(())
    });
    project
}

impl Api {
    /// Every request the fake GitHub saw (and the fake upstream behind `/mcp/`), oldest first.
    pub fn fake_rows(&self) -> Vec<Value> {
        self.fake_requests().expect("the fake's log")
    }

    /// The pod's loopback port `port` (the daemon's relay listens there: the daemon is a sidecar of
    /// the orchestrator's pod), forwarded to this machine.
    pub fn pod_port(&self, port: u16) -> (PortForward, SocketAddr) {
        let pod = self
            .cluster
            .orchestrator_pod()
            .expect("the orchestrator pod");
        let forward = self
            .cluster
            .port_forward(&format!("pod/{pod}"), port)
            .expect("kubectl port-forward to the relay");
        let addr = forward.addr;
        (forward, addr)
    }
}
