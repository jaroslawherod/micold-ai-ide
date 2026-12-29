//! A coordinator in a pod of its own, its tools, and what the client API and the cluster say of its workers.

use std::collections::BTreeSet;
use std::time::Duration;

use micold_e2e::fleet::cluster::{Cluster, PortForward};
use micold_e2e::fleet::daemons::sessions;
use micold_e2e::platform::mcp_tools::{
    binding_files_in, on_daemon, record_conversation, Tools, EACH_SESSION_CLI,
};
use serde_json::{json, Value};

use crate::rig::{refusal, set_author, set_token, AUTHOR};
use crate::support::{ok, tools_in, Api, IDENTITY};

/// How many events of `inbox` are of `kind`.
fn of_type(inbox: &Value, kind: &str) -> usize {
    inbox["events"]
        .as_array()
        .map_or(0, |all| all.iter().filter(|e| e["type"] == kind).count())
}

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
        let (daemon, tools, forward) = office(api, &id, None);
        Self {
            api,
            tools,
            _forward: forward,
            id,
            daemon,
        }
    }

    /// Waits until the coordinator's session runs on another daemon than now and takes its tools.
    pub(crate) fn moves(&mut self) {
        let lost = self.daemon.clone();
        (self.daemon, self.tools, self._forward) = office(self.api, &self.id, Some(&lost));
    }

    /// Goes on over `api`, a new connection, with the coordinator's tools opened again: what was open ended with the
    /// orchestrator or with the kubelet.
    pub(crate) fn reopen(&mut self, api: &'a Api) {
        self.api = api;
        (self.daemon, self.tools, self._forward) = office(api, &self.id, None);
        // A pod that was made again has its binding file before its daemon is linked.
        api.until(
            "the coordinator's daemon linked",
            Duration::from_secs(120),
            || {
                let read = self
                    .tools
                    .result("list_worker_settings", json!({"project": "repo"}));
                (read["isError"] != true).then_some(())
            },
        );
    }

    /// What `get_coordinator_runtime` says of the coordinator; null while nothing answers.
    pub(crate) fn runtime(&self) -> Value {
        runtime(self.api, &self.id)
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

    /// What `list_queue` says of the worker of `task`; `None` while it has none.
    pub(crate) fn worker(&self, task: &str) -> Option<Value> {
        let listed = self.tools.call("list_queue", json!({}));
        let row = listed["tasks"].as_array()?.iter().find(|t| t["id"] == task);
        Some(row?["worker"].clone()).filter(|worker| !worker.is_null())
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

    /// How many unread events of the coordinator's inbox are of `kind`. What [`Self::events`] finds in another event's text,
    /// such as the absence that a `worker_back` ends, is not one.
    pub(crate) fn events_of_type(&self, kind: &str) -> usize {
        of_type(&self.tools.call("read_inbox", json!({})), kind)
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

    /// The pod of `daemon`, while it is the only one and is ready.
    pub(crate) fn pod(&self, daemon: &str) -> Option<String> {
        let selector = format!("micold.dev/daemon={daemon}");
        let all = kubectl(
            &self.api.cluster,
            &["get", "pods", "-l", &selector, "-o", "json"],
        );
        let all: Value = serde_json::from_str(&all).ok()?;
        let [pod] = all["items"].as_array()?.as_slice() else {
            return None;
        };
        let ready = pod["status"]["conditions"]
            .as_array()?
            .iter()
            .any(|c| c["type"] == "Ready" && c["status"] == "True");
        (ready && pod["metadata"]["deletionTimestamp"].is_null())
            .then(|| pod["metadata"]["name"].as_str().map(str::to_owned))?
    }

    /// Gives the one session on `daemon` a conversation that a restart resumes: its id.
    pub(crate) fn conversation(&self, daemon: &str) -> String {
        let cluster = &self.api.cluster;
        self.api
            .until("the session's record", Duration::from_secs(60), || {
                let binding = binding_files_in(cluster, daemon).into_iter().next()?;
                record_conversation(cluster, daemon, &binding)
            })
    }

    /// Whether the one session on `daemon` was resumed with `conversation`.
    pub(crate) fn resumed(&self, daemon: &str, conversation: &str) -> bool {
        let script = format!("{EACH_SESSION_CLI}tr '\\0' '\\n' <$p/cmdline; fi; done");
        on_daemon(&self.api.cluster, daemon, &script)
            .contains(&format!("--resume\n{conversation}\n"))
    }

    /// The one row of the children list.
    pub(crate) fn child(&self) -> Option<Value> {
        let mut rows = self.children();
        (rows.len() == 1).then(|| rows.remove(0))
    }

    /// Runs `script` in the directory of the one session on `daemon`.
    pub(crate) fn in_worktree(&self, daemon: &str, script: &str) -> String {
        let script = format!(
            "{EACH_SESSION_CLI}cd \"$(readlink $p/cwd)\" && {{ {script}; }}; fi; done 2>&1"
        );
        on_daemon(&self.api.cluster, daemon, &script)
    }
}

/// What `get_coordinator_runtime` says of coordinator `id`; null while nothing answers.
fn runtime(api: &Api, id: &str) -> Value {
    api.try_connect()
        .and_then(|mut ws| {
            ws.ask(json!({"type":"get_coordinator_runtime","coordinator":id}))
                .ok()
        })
        .map_or(Value::Null, |reply| reply["runtime"].clone())
}

/// Waits until the session of coordinator `id` runs in a pod of its own, not on `lost`: its daemon
/// and its tools.
fn office(api: &Api, id: &str, lost: Option<&str>) -> (String, Tools, PortForward) {
    let daemon = api.until(
        "the coordinator's session in a pod of its own",
        Duration::from_secs(240),
        || {
            if runtime(api, id)["state"] != "running" {
                return None;
            }
            let mut daemons = daemons_of(api, id, "coordinator").into_iter();
            daemons.find(|d| Some(d.as_str()) != lost)
        },
    );
    let binding = api.until(
        "the coordinator's MCP binding file",
        Duration::from_secs(60),
        || binding_files_in(&api.cluster, &daemon).into_iter().next(),
    );
    let (tools, forward) = tools_in(&api.cluster, api, &daemon, &binding);
    (daemon, tools, forward)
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

/// Deletes what `daemon` has of `kinds` without waiting for it.
pub(crate) fn delete(cluster: &Cluster, kinds: &str, daemon: &str) {
    let selector = format!("micold.dev/daemon={daemon}");
    kubectl(cluster, &["delete", kinds, "-l", &selector, "--wait=false"]);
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

/// #3200: the request id of a `worker_back` names the absence that it ends.
#[test]
fn a_worker_that_is_back_does_not_count_as_one_that_was_unreachable() {
    let inbox = json!({"events": [{
        "type": "worker_back",
        "request_id": "worker_unreachable:unit:7:back",
    }]});
    assert_eq!(of_type(&inbox, "worker_unreachable"), 0);
    assert_eq!(of_type(&inbox, "worker_back"), 1);
}
