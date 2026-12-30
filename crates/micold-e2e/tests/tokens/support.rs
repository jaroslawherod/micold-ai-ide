//! What the `tokens` suite shares: the client API through a port-forward and the fake GitHub's log.

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use micold_e2e::fleet::cluster::{http_get, Cluster, PortForward};
use micold_e2e::fleet::daemons;
pub use micold_e2e::fleet::daemons::DAEMONS;
use micold_e2e::platform::mcp_tools::{on_daemon, server_entry, Tools};
use micold_e2e::platform::ws::Ws;
use micold_e2e::trackers::fake_github::git_token;
use serde_json::{json, Value};

/// The orchestrator's client API, on the pod's loopback (`orchestrator.api.port`).
pub const API_TARGET: &str = "deployment/micold-orchestrator";
pub const API_PORT: u16 = 8730;
/// An origin `deploy/environments/e2e/tokens.yaml` allows.
pub const ORIGIN: &str = "http://127.0.0.1:8081";
/// The fake GitHub's Pod (`deploy/e2e/fake-github/`).
const FAKE_TARGET: &str = "pod/fake-github";
const FAKE_PORT: u16 = 8080;
/// Whose logs [`Api::diagnostics`] shows: the daemons the tests place work on.
const DAEMONS_READ: usize = 2;

pub struct Api {
    pub cluster: Cluster,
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
        // Links are single use: each socket of a suite signs in with a link of its own (#1733).
        let signed_in = self
            .cluster
            .sign_in(self.addr, ORIGIN, true)
            .expect("a local access link signs the owner in");
        Ws::connect(self.addr, ORIGIN, &signed_in.access_token)
            .expect("the client API accepts the upgrade")
    }

    /// [`Self::connect`], or `None` while the API does not answer (the orchestrator restarting).
    #[allow(dead_code)]
    pub fn try_connect(&self) -> Option<Ws> {
        let signed_in = self.cluster.sign_in(self.addr, ORIGIN, true).ok()?;
        Ws::connect(self.addr, ORIGIN, &signed_in.access_token).ok()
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
    pub fn diagnostics(&self) -> String {
        let tail = |text: String| {
            let lines: Vec<&str> = text.lines().collect();
            lines[lines.len().saturating_sub(40)..].join("\n")
        };
        let daemon = daemons::named()
            .iter()
            .take(DAEMONS_READ)
            .map(|d| {
                let log = daemons::logs(&self.cluster, d, false)
                    .map_or_else(|e| format!("unavailable: {e}"), tail);
                format!("--- {d} log (tail) ---\n{log}")
            })
            .collect::<Vec<_>>()
            .join("\n");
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
        let orchestrator = self
            .cluster
            .logs("orchestrator", false)
            .map_or_else(|e| format!("unavailable: {e}"), tail);
        let daemon = format!("{daemon}\n--- orchestrator log (tail) ---\n{orchestrator}");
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
            "{daemon}\n--- fake-github log (tail) ---\n{fake_log}\n--- fake-github /__requests ---\n{requests}"
        )
    }

    pub fn fake_requests(&self) -> Result<Vec<Value>, String> {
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

    /// A way to the fake GitHub from here.
    pub fn fake(&self) -> PortForward {
        self.cluster
            .port_forward(FAKE_TARGET, FAKE_PORT)
            .expect("port-forward to the fake GitHub")
    }

    /// `POST <path>` to the fake GitHub's control endpoints (`/__pr`, #2778 T072), or `GET` when
    /// `body` is `None`; the reply's JSON.
    #[allow(dead_code)] // the coordinator suite's; the tokens suite shares this file
    pub fn fake_control(&self, path: &str, body: Option<&Value>) -> Value {
        let forward = self.fake();
        let (status, text) = match body {
            Some(body) => {
                let reply = micold_e2e::fleet::cluster::http_post(
                    forward.addr,
                    path,
                    &[("Content-Type", "application/json")],
                    &body.to_string(),
                )
                .expect("the fake's control endpoint");
                (reply.status, reply.body)
            }
            None => http_get(forward.addr, path).expect("the fake's control endpoint"),
        };
        assert_eq!(status, 200, "{path}: {text}");
        serde_json::from_str(&text).unwrap_or(Value::Null)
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

impl Api {
    /// `reply` unless it is an error; an error panics with it and [`Self::diagnostics`].
    pub fn check(&self, reply: Value, what: &str) -> Value {
        assert_ne!(
            reply["type"],
            "error",
            "{what} was refused: {reply}\n{}",
            self.diagnostics()
        );
        reply
    }

    /// Waits until daemon `id` is listed `online`, and lets the sessions it starts from then on run
    /// a line for the tests ([`micold_e2e::sessions::session_runner`]).
    pub fn wait_online(&self, id: &str, within: Duration) {
        self.until(&format!("daemon {id} online"), within, || {
            let reply = self.connect().ask(json!({"type":"list_daemons"})).ok()?;
            reply["rows"]
                .as_array()?
                .iter()
                .any(|d| d["id"] == id && d["status"] == "online")
                .then_some(())
        });
        micold_e2e::sessions::session_runner::install(&self.cluster, id);
    }

    /// The tokens git presented to the fake GitHub for repository `owner/repo` (clone, fetch,
    /// push), one per request that carried one, oldest first.
    pub fn git_tokens(&self, repo: &str) -> Vec<String> {
        let prefix = format!("/{repo}.git/");
        let rows = self.fake_requests().expect("the fake's log");
        rows.iter()
            .filter(|r| r["path"].as_str().is_some_and(|p| p.starts_with(&prefix)))
            .filter_map(|r| git_token(r["authorization"].as_str().unwrap_or_default()))
            .collect()
    }

    /// Runs `command` on daemon `DAEMONS[index]` and returns its stdout.
    pub fn exec_daemon(&self, index: usize, command: &[&str]) -> String {
        let daemon = DAEMONS[index];
        let out = daemons::exec(&self.cluster, daemon, command)
            .unwrap_or_else(|e| panic!("exec {command:?} on {daemon}: {e}"));
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// Every process's argv and environment in daemon `index`, one entry per line.
    pub fn scan_processes(&self, index: usize) -> String {
        self.exec_daemon(
            index,
            &[
                "sh",
                "-c",
                "for p in /proc/[0-9]*; do cat $p/cmdline $p/environ 2>/dev/null | tr '\\0' '\\n'; done",
            ],
        )
    }
}

/// The identity of the project cloned from `https://github.com/octo/repo` (the snapshot's rows
/// carry none: the daemon names it `remote:github.com/<owner>/<repo>`).
/// Held by each test that runs a Claude Code session on `DAEMONS[0]`: they find the session's MCP
/// binding file by listing every running CLI's, so two at once would read each other's.
pub fn claude_sessions_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub const IDENTITY: &str = "remote:github.com/octo/repo";

/// A reply that is not an `error`, or a panic naming `what`.
pub fn ok(reply: Value, what: &str) -> Value {
    assert_ne!(reply["type"], "error", "{what} was refused: {reply}");
    reply
}

/// Removes the tokens declared for `owner` that an earlier test left: two of them would make the
/// project's token ambiguous (`github_token_ambiguous`).
pub fn forget_tokens_of(api: &Api, ws: &mut Ws, owner: &str) {
    let list = ws
        .ask(json!({"type":"list_github_tokens"}))
        .expect("list_github_tokens");
    for token in list["tokens"].as_array().expect("tokens") {
        if token["owner"] == owner {
            api.check(
                ws.ask(json!({"type":"remove_github_token","token":token["id"],"confirm":true}))
                    .expect("remove_github_token"),
                "remove_github_token",
            );
        }
    }
}

/// Maps project `identity` to `token` by the settings page's request. A project an earlier test
/// left (or the migration mapped to a daemon's token) keeps that mapping, which wins over the
/// owner's token, so a test that reads the token a project uses maps it first.
pub fn map_project(ws: &mut Ws, identity: &str, token: &str) {
    let mapped = ok(
        ws.ask(json!({"type":"update_project","project":identity,"patch":{"token":token}}))
            .expect("update_project"),
        "update_project",
    );
    assert_eq!(mapped["type"], "project_registry", "{mapped}");
}

pub fn token_id(list: &Value, name: &str) -> String {
    list["tokens"]
        .as_array()
        .unwrap_or_else(|| panic!("a token list: {list}"))
        .iter()
        .find(|t| t["name"] == name)
        .unwrap_or_else(|| panic!("token {name} is not listed: {list}"))["id"]
        .as_str()
        .expect("an id")
        .to_owned()
}

/// The id of the project cloned from `url` on `daemon` (added here unless an earlier test of the
/// suite did), once its clone is done.
pub fn cloned_project(api: &Api, ws: &mut Ws, daemon: &str, url: &str) -> String {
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
    let repo = url
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .trim_end_matches(".git");
    let identity = format!(":remote:{repo}");
    let of_daemon = |id: &str| id.starts_with(daemon) && id.ends_with(&identity);
    // A stateless daemon forgets its projects when it restarts (#2126 M9) while the view may still
    // list the row for a moment: the row counts only when the daemon itself still knows the
    // project, otherwise the add is asked again and fetches the clone already on the disk.
    let known = |api: &Api, id: &str| {
        let reply = api
            .connect()
            .ask(json!({"type":"list_branches","daemon":daemon,"project":id}))
            .ok();
        reply.is_some_and(|r| !(r["type"] == "error" && r["code"] == "not_found"))
    };
    // The test before may have replaced the orchestrator pod.
    wait_linked(api, daemon);
    let project = match row_of(api, &of_daemon)
        .filter(|row| known(api, row["id"].as_str().unwrap_or_default()))
    {
        Some(row) => row["id"].as_str().expect("a project id").to_owned(),
        None => {
            let added = api.check(
                ws.ask(json!({"type":"add_project","daemon":daemon,"url":url}))
                    .expect("add_project"),
                "add_project",
            );
            assert_eq!(added["type"], "project_added", "{added}");
            added["project"].as_str().expect("a project id").to_owned()
        }
    };
    api.until("the clone to finish", Duration::from_secs(120), || {
        let row = row_of(api, &|id| id == project)?;
        assert_ne!(
            row["clone"]["state"],
            "failed",
            "the clone failed: {row}\n{}",
            api.diagnostics()
        );
        row["clone"].is_null().then_some(())
    });
    project
}

/// How often kubelet has restarted `daemon`'s container.
fn restart_count(api: &Api, daemon: &str) -> Option<u64> {
    daemons::status(&api.cluster, daemon, "restartCount")
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// How long to wait for kubelet to restart a killed container. Each `kill -TERM` counts as a
/// failed container, so kubelet's restart backoff doubles (10s, 20s, ... `CrashLoopBackOff`) up to
/// its 5-minute cap and resets only after 10 minutes of running: by the 6th restart in the suite
/// the backoff alone is 160s. 330s covers the cap plus the container start.
const RESTART_WITHIN: Duration = Duration::from_secs(330);

/// Stops `daemon`'s process and waits until the new one answers through the orchestrator.
/// The proof of the restart is the container's `restartCount` passing its value from before the
/// kill, not the orchestrator listing the daemon offline: kubelet may restart the container
/// between two of the orchestrator's polls, so the drop is never listed. Nor is an `online` row
/// proof of the new process: it may be the orchestrator's row from before the kill, and
/// `list_daemons` carries no boot or link id. So the wait ends on a `list_providers` answer, which
/// the orchestrator asks the daemon for over its link: once the old process is gone, only the new
/// one can give it. Rows listed right after can still be the orchestrator's snapshot from before
/// the kill (`reachable: false`).
pub fn restart_daemon(api: &Api, daemon: &str) {
    let before = restart_count(api, daemon)
        .unwrap_or_else(|| panic!("the restart count of daemon {daemon}"));
    daemons::terminate(&api.cluster, daemon);
    api.until_explained(
        &format!("daemon {daemon} to restart (restartCount past {before})"),
        RESTART_WITHIN,
        || {
            let status = daemons::status(&api.cluster, daemon, "state")
                .unwrap_or_else(|e| format!("unavailable: {e}"));
            format!("--- {daemon} state ---\n{status}")
        },
        || restart_count(api, daemon).filter(|n| *n > before),
    );
    wait_linked(api, daemon);
}

/// Waits until daemon `daemon` answers over its link. It is unreachable for a while after it, or
/// the orchestrator, restarted: a provisioned daemon backs off before it dials again.
fn wait_linked(api: &Api, daemon: &str) {
    api.until(
        &format!("{daemon} to answer list_providers"),
        Duration::from_secs(180),
        || {
            let reply = api
                .connect()
                .ask(json!({"type":"list_providers","daemon":daemon}))
                .ok()?;
            (reply["type"] != "error").then_some(())
        },
    );
}

/// Waits for the orchestrator pod to be Ready; when it is not, panics with what says why: the
/// pods, their description and the tail of every container's log.
pub fn ready(cluster: &Cluster) {
    if cluster.wait_ready(Duration::from_secs(180)).is_ok() {
        return;
    }
    let show = |args: &[&str]| {
        cluster.kubectl(args).output().map_or_else(
            |e| format!("unavailable: {e}"),
            |o| {
                format!(
                    "{}{}",
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                )
            },
        )
    };
    panic!(
        "no Ready orchestrator pod within 180s\n--- pods ---\n{}\n--- describe ---\n{}\n--- logs ---\n{}",
        show(&["get", "pods", "-o", "wide"]),
        show(&["describe", "pods", "-l", "app.kubernetes.io/instance=micold,app.kubernetes.io/component=orchestrator"]),
        show(&["logs", "-l", "app.kubernetes.io/instance=micold,app.kubernetes.io/component=orchestrator", "--all-containers", "--prefix", "--tail=30"]),
    );
}

impl Api {
    /// Every request the fake GitHub saw (and the fake upstream behind `/mcp/`), oldest first.
    pub fn fake_rows(&self) -> Vec<Value> {
        self.fake_requests().expect("the fake's log")
    }

    /// The orchestrator pod's loopback port `port`, forwarded to this machine.
    pub fn pod_port(&self, port: u16) -> (PortForward, SocketAddr) {
        let pod = self
            .cluster
            .orchestrator_pod()
            .expect("the orchestrator pod");
        let forward = self
            .cluster
            .port_forward(&format!("pod/{pod}"), port)
            .expect("kubectl port-forward to the orchestrator pod");
        let addr = forward.addr;
        (forward, addr)
    }

    /// `daemon`'s loopback port `port`, where its MCP relay listens, forwarded to this machine.
    pub fn daemon_port(&self, daemon: &str, port: u16) -> (PortForward, SocketAddr) {
        let forward = daemons::port_forward(&self.cluster, daemon, port)
            .expect("kubectl port-forward to the relay");
        let addr = forward.addr;
        (forward, addr)
    }
}

/// The micold tool server as the AI CLI on the first daemon that was given the binding file `file`
/// reaches it.
pub fn tools_of(cluster: &Cluster, api: &Api, file: &str) -> (Tools, PortForward) {
    tools_in(cluster, api, DAEMONS[0], file)
}

/// The micold tool server as the AI CLI on `daemon` that was given the binding file `file` reaches
/// it.
pub fn tools_in(cluster: &Cluster, api: &Api, daemon: &str, file: &str) -> (Tools, PortForward) {
    try_tools_in(cluster, api, daemon, file).expect("the binding file")
}

/// [`tools_in`], or `None` when the file is gone, as it is once its session ended.
#[allow(dead_code)]
pub fn try_tools_in(
    cluster: &Cluster,
    api: &Api,
    daemon: &str,
    file: &str,
) -> Option<(Tools, PortForward)> {
    let binding = on_daemon(cluster, daemon, &format!("cat {file}"));
    if binding.is_empty() {
        return None;
    }
    let entry = server_entry(&binding, "micold");
    let (forward, addr) = api.daemon_port(daemon, entry.port);
    let tools = Tools {
        addr,
        path: entry.path,
        token: entry.token,
    };
    Some((tools, forward))
}
