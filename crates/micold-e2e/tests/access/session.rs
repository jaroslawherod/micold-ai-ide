//! A project with its access configured, and commands run inside a worker's session
//! ([`micold_e2e::sessions::session_runner`]).

use micold_e2e::fleet::cluster::{Cluster, ForwardsClosed};
use micold_e2e::sessions::session_runner::{self, In};
use serde_json::json;

use crate::rig::{Running, Worker};
use crate::support::{claude_sessions_lock, forget_tokens_of, ok, Api, IDENTITY};

pub(crate) use crate::rig::{set_token, AUTHOR};

/// Held by each test: the only one that runs sessions, and it fails if it leaves a port-forward
/// running. The check is first: it runs before the next test gets the lock.
pub(crate) fn alone() -> (ForwardsClosed, std::sync::MutexGuard<'static, ()>) {
    let lock = claude_sessions_lock();
    (ForwardsClosed::check(), lock)
}

/// Saves `author` as the project's git author, or clears it.
pub(crate) fn set_author(api: &Api, author: Option<(&str, &str)>) {
    crate::rig::set_author(api, IDENTITY, author);
}

/// Leaves the project with no token: none of its owner, none mapped.
pub(crate) fn clear_token(api: &Api) {
    let mut ws = api.connect();
    forget_tokens_of(api, &mut ws, "octo");
    ok(
        ws.ask(json!({"type":"update_project","project":IDENTITY,"patch":{"token":null}}))
            .expect("update_project"),
        "no token",
    );
}

/// Seconds since the epoch: what makes this run's names its own.
pub(crate) fn stamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("a clock past 1970")
        .as_secs()
}

/// A task of the project `repo` in `coordinator`'s queue: its id.
pub(crate) fn enqueue(coordinator: &Running<'_>, title: &str) -> String {
    coordinator.tools.call(
        "enqueue_task",
        json!({"project":"repo","title":title,"brief":"say hello"}),
    )["id"]
        .as_str()
        .expect("a task id")
        .to_owned()
}

/// What `line` printed in `worker`'s session, and whether it succeeded.
#[track_caller]
pub(crate) fn run_in(cluster: &Cluster, worker: &Worker, line: &str) -> (bool, String) {
    session_runner::run(cluster, &worker.daemon, In::Binding(&worker.binding), line)
}

/// A further repository of the project; taken away when the test ends.
pub(crate) struct Repository<'a> {
    api: &'a Api,
    id: String,
    removed: bool,
}

impl<'a> Repository<'a> {
    pub(crate) fn add(api: &'a Api, url: &str, label: &str) -> Self {
        let reply = ok(
            api.connect()
                .ask(json!({"type":"add_project_repository","project":IDENTITY,"url":url}))
                .expect("add_project_repository"),
            "add_project_repository",
        );
        let id = reply["projects"]
            .as_array()
            .and_then(|rows| rows.iter().find(|p| p["identity"] == json!(IDENTITY)))
            .and_then(|p| p["repositories"].as_array())
            .and_then(|rows| rows.iter().find(|r| r["label"] == json!(label)))
            .and_then(|r| r["id"].as_str())
            .unwrap_or_else(|| panic!("the repository {label} is not listed: {reply}"))
            .to_owned();
        Self {
            api,
            id,
            removed: false,
        }
    }

    /// Takes it away over `api`, when the one it was added over went with its orchestrator.
    pub(crate) fn remove(mut self, api: &Api) {
        self.removed = true;
        ok(self.ask(api).expect("remove_project_repository"), "remove");
    }

    fn ask(&self, api: &Api) -> std::io::Result<serde_json::Value> {
        api.connect().ask(
            json!({"type":"remove_project_repository","project":IDENTITY,"repository":self.id}),
        )
    }
}

impl Drop for Repository<'_> {
    fn drop(&mut self) {
        // A test that failed after the restart: its connection is gone, and so is the suite's use of it.
        if self.removed || (std::thread::panicking() && self.api.try_connect().is_none()) {
            return;
        }
        let reply = self.ask(self.api);
        if !std::thread::panicking() {
            ok(reply.expect("remove_project_repository"), "remove");
        }
    }
}

/// The `token.handed` rows of the orchestrator's audit log, as `(actor, token name, project)`.
pub(crate) fn handed(cluster: &Cluster) -> Vec<(String, String, String)> {
    audited(cluster, "token.handed")
}

/// The rows of the orchestrator's audit log for `action`, as `(actor, target, detail)`.
pub(crate) fn audited(cluster: &Cluster, action: &str) -> Vec<(String, String, String)> {
    let query = format!(
        "SELECT actor, target, detail FROM audit_log WHERE action = '{action}' ORDER BY seq"
    );
    let out = cluster
        .kubectl([
            "exec",
            "micold-postgres-0",
            "-c",
            "postgres",
            "--",
            "psql",
            "-U",
            "micold",
            "-d",
            "micold",
            "-tAF",
            "|",
            "-c",
            query.as_str(),
        ])
        .output()
        .expect("kubectl exec into postgres");
    assert!(
        out.status.success(),
        "the audit log: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, '|').map(str::to_owned);
            Some((fields.next()?, fields.next()?, fields.next()?))
        })
        .collect()
}
