//! A coordinator in a pod of its own, its tools, and what the client API and the cluster say of its workers.

use std::collections::BTreeSet;
use std::time::Duration;

use micold_e2e::fleet::cluster::{Cluster, PortForward};
use micold_e2e::fleet::daemons::sessions;
use micold_e2e::platform::mcp_tools::{binding_files_in, on_daemon, Tools, EACH_SESSION_CLI};
use serde_json::{json, Value};

use crate::rig::{refusal, set_author, set_token, AUTHOR};
use crate::support::{ok, tools_in, Api, IDENTITY};

/// The user of every kind release.
pub(crate) const TOKEN: &str = "fake-good-workers";

/// What a pod's daemon leaves in the cluster when it is not removed.
const KINDS: &str = "daemoninstances,deployments,pods,persistentvolumeclaims,secrets";

/// A coordinator with its session running in a pod of its own.
pub(crate) struct Crew<'a> {
    pub(crate) api: &'a Api,
    pub(crate) tools: Tools,
    _forward: PortForward,
    pub(crate) id: String,
    /// The daemon the coordinator runs on.
    pub(crate) daemon: String,
}

impl Drop for Crew<'_> {
    /// Removed with whatever its workers hold, so that the next test finds every place free.
    fn drop(&mut self) {
        if let Some(mut ws) = self.api.try_connect() {
            let units: Vec<Value> = self.children().iter().map(|c| c["unit"].clone()).collect();
            let _ = ws.ask(
                json!({"type":"remove_coordinator","coordinator":self.id,"accept_loss":units}),
            );
        }
        if !std::thread::panicking() {
            self.nothing_left(Duration::from_secs(120));
        }
    }
}

impl<'a> Crew<'a> {
    /// The project `octo/repo` with its token and author, and a coordinator that may use it.
    pub(crate) fn start(api: &'a Api, name: &str) -> Self {
        api.cluster
            .wait_ready(Duration::from_secs(180))
            .expect("the orchestrator pod is Ready");
        ok(
            api.connect()
                .ask(json!({"type":"update_project","project":IDENTITY,
                    "patch":{"default_branch":"main"}}))
                .expect("update_project"),
            "the project",
        );
        set_token(api, "workers", TOKEN);
        set_author(api, IDENTITY, Some(AUTHOR));
        let created = ok(
            api.connect()
                .ask(json!({"type":"create_coordinator","name":name,"projects":[IDENTITY]}))
                .expect("create_coordinator"),
            "create_coordinator",
        );
        let id = created["coordinator"]["id"]
            .as_str()
            .expect("an id")
            .to_owned();
        let daemon = api.until(
            "the coordinator's session in a pod of its own",
            Duration::from_secs(240),
            || {
                let runtime = api
                    .connect()
                    .ask(json!({"type":"get_coordinator_runtime","coordinator":id}))
                    .ok()?;
                if runtime["runtime"]["state"] != "running" {
                    return None;
                }
                daemons_of(api, &id, "coordinator").into_iter().next()
            },
        );
        let binding = api.until(
            "the coordinator's MCP binding file",
            Duration::from_secs(60),
            || binding_files_in(&api.cluster, &daemon).into_iter().next(),
        );
        let (tools, forward) = tools_in(&api.cluster, api, &daemon, &binding);
        Self {
            api,
            tools,
            _forward: forward,
            id,
            daemon,
        }
    }

    /// The daemons of this coordinator's workers.
    pub(crate) fn workers(&self) -> Vec<String> {
        daemons_of(self.api, &self.id, "worker")
    }

    /// Puts a task into the queue: its id.
    pub(crate) fn enqueue(&self, title: &str) -> String {
        let made = self.tools.call(
            "enqueue_task",
            json!({"project":"repo","title":title,"brief":"say hello"}),
        );
        made["id"].as_str().expect("a task id").to_owned()
    }

    /// Starts `task`, which is answered at once; its unit's ref.
    pub(crate) fn start_task(&self, task: &str) -> String {
        let asked = std::time::Instant::now();
        let started = self.tools.call("start_task", json!({"task":task}));
        assert!(
            asked.elapsed() < Duration::from_secs(15),
            "start_task took {:?}",
            asked.elapsed()
        );
        assert_eq!(started["state"], "starting", "{started}");
        started["unit"].as_str().expect("a unit ref").to_owned()
    }

    /// The code and message `start_task` of `task` is refused with.
    pub(crate) fn refused(&self, task: &str) -> (String, String) {
        refusal(&self.tools.result("start_task", json!({"task":task})))
    }

    /// Starts `task` and waits until its worker runs, on a daemon that `before` did not have.
    pub(crate) fn run_task(&self, task: &str, within: Duration) -> (String, String) {
        let before: BTreeSet<String> = self.workers().into_iter().collect();
        let unit = self.start_task(task);
        let daemon = self.runs(&before, within);
        (unit, daemon)
    }

    /// Waits until a worker runs a session on a daemon that is not in `before`.
    pub(crate) fn runs(&self, before: &BTreeSet<String>, within: Duration) -> String {
        self.api.until("a worker's session", within, || {
            self.workers()
                .into_iter()
                .filter(|d| !before.contains(d))
                .find(|d| binding_files_in(&self.api.cluster, d).len() == 1)
        })
    }

    /// The rows of the children list.
    pub(crate) fn children(&self) -> Vec<Value> {
        self.api
            .try_connect()
            .and_then(|mut ws| {
                ws.ask(json!({"type":"list_children","coordinator":self.id}))
                    .ok()
            })
            .and_then(|reply| reply["children"].as_array().cloned())
            .unwrap_or_default()
    }

    /// `task` as the board has it.
    pub(crate) fn task(&self, task: &str) -> Option<Value> {
        let reply = self
            .api
            .try_connect()?
            .ask(json!({"type":"subscribe"}))
            .ok()?;
        reply["snapshot"]["tasks"]
            .as_array()?
            .iter()
            .find(|t| t["id"] == json!(task))
            .cloned()
    }

    /// Waits until `task` is in TODO again with why its start made no worker.
    pub(crate) fn sent_back(&self, task: &str, within: Duration) -> Value {
        self.api.until("the task in TODO with a cause", within, || {
            let row = self.task(task)?;
            (row["phase"] == "todo" && !row["start_cause"].is_null())
                .then(|| row["start_cause"].clone())
        })
    }

    /// How many unread events of the coordinator's inbox contain `text`.
    pub(crate) fn events(&self, text: &str) -> usize {
        let inbox = self.tools.call("read_inbox", json!({}));
        inbox["events"].as_array().map_or(0, |all| {
            all.iter().filter(|e| e.to_string().contains(text)).count()
        })
    }

    /// Acknowledges every event of the coordinator's inbox.
    pub(crate) fn read_all(&self) {
        let inbox = self.tools.call("read_inbox", json!({}));
        let events = inbox["events"].as_array().cloned().unwrap_or_default();
        let ids: Vec<Value> = events.iter().map(|e| e["id"].clone()).collect();
        assert!(ids.iter().all(Value::is_string), "{inbox}");
        self.tools.call("read_inbox", json!({ "ack": ids }));
    }

    /// Waits until nothing of `daemon` is left in the cluster.
    pub(crate) fn gone(&self, daemon: &str, within: Duration) {
        let selector = format!("micold.dev/daemon={daemon}");
        self.api
            .until(&format!("nothing of {daemon} left"), within, || {
                kubectl(
                    &self.api.cluster,
                    &["get", KINDS, "-l", &selector, "-o", "name"],
                )
                .is_empty()
                .then_some(())
            });
    }

    /// Waits until no instance is left in the cluster, the coordinator's included.
    fn nothing_left(&self, within: Duration) {
        self.api.until("no instance left", within, || {
            kubectl(
                &self.api.cluster,
                &["get", KINDS, "-l", "micold.dev/daemon", "-o", "name"],
            )
            .is_empty()
            .then_some(())
        });
    }

    /// The names of the workers' instances in the cluster.
    pub(crate) fn instances(&self) -> Vec<String> {
        let all = kubectl(&self.api.cluster, &["get", "daemoninstances", "-o", "json"]);
        let all: Value = serde_json::from_str(&all).unwrap_or(Value::Null);
        all["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|i| i["spec"]["role"] == "worker")
            .filter_map(|i| i["metadata"]["name"].as_str().map(str::to_owned))
            .collect()
    }

    /// Runs `script` in the directory of the one session on `daemon`.
    pub(crate) fn in_worktree(&self, daemon: &str, script: &str) -> String {
        let script = format!(
            "{EACH_SESSION_CLI}cd \"$(readlink $p/cwd)\" && {{ {script}; }}; fi; done 2>&1"
        );
        on_daemon(&self.api.cluster, daemon, &script)
    }
}

/// The daemons in the owner's list that belong to `coordinator` in `role`.
fn daemons_of(api: &Api, coordinator: &str, role: &str) -> Vec<String> {
    let reply = api
        .try_connect()
        .and_then(|mut ws| ws.ask(json!({"type":"list_provisioned_daemons"})).ok())
        .unwrap_or(Value::Null);
    reply["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["coordinator"]["id"] == json!(coordinator) && r["role"] == json!(role))
        .filter_map(|r| r["id"].as_str().map(str::to_owned))
        .collect()
}

/// `kubectl` in the sessions namespace; its output, trimmed. A command that fails panics.
pub(crate) fn kubectl(cluster: &Cluster, args: &[&str]) -> String {
    let out = sessions(cluster)
        .kubectl(args)
        .output()
        .expect("kubectl runs");
    assert!(
        out.status.success(),
        "kubectl {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}
