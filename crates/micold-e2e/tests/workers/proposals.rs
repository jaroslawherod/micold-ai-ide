//! A project's values (#2996) from both sides: what a coordinator reads and proposes, what the user answers over the client API, and
//! what the cluster has then.

use std::time::Duration;

use micold_e2e::fleet::cluster::{in_node, Cluster};
use micold_e2e::fleet::daemons::sessions;
use serde_json::{json, Value};

use crate::crew::{kubectl, Crew};
use crate::rows::{patch_template, restarts, RESUMED};
use crate::support::{ok, Api, IDENTITY};

/// The largest memory of a worker in deploy/environments/e2e/workers.yaml: the chart's default.
const LARGEST: &str = "12Gi";
const LISTENER: &str = "deployment/micold-listener";

/// `output` of `kubectl` as JSON.
pub(crate) fn read(cluster: &Cluster, args: &[&str]) -> Value {
    serde_json::from_str(&kubectl(cluster, args)).expect("JSON")
}

const TEMPLATE: [&str; 5] = ["get", "daemontemplate", "default", "-o", "json"];

/// The release with another largest memory. The next test needs the limit, the sizes of the roles, the listener and a project
/// without values.
pub(crate) struct Tuned<'a> {
    cluster: &'a Cluster,
    /// The template's as they were, which a test may change.
    pub(crate) roles: Value,
}

impl<'a> Tuned<'a> {
    pub(crate) fn with_largest(api: &Api, cluster: &'a Cluster, max: &str) -> Self {
        let roles = read(cluster, &TEMPLATE)["spec"]["roles"].clone();
        let tuned = Self { cluster, roles };
        patch_template(api, json!({"workerLimits": {"memory": {"max": max}}}));
        tuned
    }
}

impl Drop for Tuned<'_> {
    fn drop(&mut self) {
        let limits = json!({"memory": {"max": LARGEST}});
        let spec = json!({"workerLimits": limits, "roles": self.roles});
        let patch = json!({ "spec": spec }).to_string();
        let template = ["patch", "daemontemplate", "default", "--type=merge", "-p"];
        let all = sessions(self.cluster);
        let _ = all.kubectl(template).arg(&patch).output();
        let _ = all.kubectl(["delete", "workersettings", "--all"]).output();
        let up = ["scale", LISTENER, "--replicas=1"];
        let _ = self.cluster.kubectl(up).output();
    }
}

/// `kubectl` in the namespace of the release; a command that fails panics.
fn in_release(cluster: &Cluster, args: &[&str]) -> String {
    let out = cluster.kubectl(args).output().expect("kubectl runs");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "kubectl {args:?}: {said}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// Runs `replicas` listeners, once there are so many.
pub(crate) fn listeners(api: &Api, replicas: u8) {
    let cluster = &api.cluster;
    in_release(
        cluster,
        &["scale", LISTENER, &format!("--replicas={replicas}")],
    );
    let selector = "app.kubernetes.io/component=listener";
    let pods = ["get", "pods", "-l", selector, "-o", "name"];
    let what = format!("{replicas} listener pods");
    api.until(&what, Duration::from_secs(90), || {
        let there = in_release(cluster, &pods).lines().count();
        (there == usize::from(replicas)).then_some(())
    });
    rolled_out(cluster);
}

fn rolled_out(cluster: &Cluster) {
    in_release(cluster, &["rollout", "status", LISTENER, "--timeout=120s"]);
}

/// Another listener process.
pub(crate) fn restart_listener(cluster: &Cluster) {
    in_release(cluster, &["rollout", "restart", LISTENER]);
    rolled_out(cluster);
}

/// A node whose kubelet is stopped: its containers run on, and the cluster can neither end nor start one. Started again when
/// this is dropped.
pub(crate) struct LostNode(String);

impl LostNode {
    pub(crate) fn of(node: &str) -> Self {
        let lost = Self(node.to_owned());
        in_node(node, "systemctl stop kubelet").expect("the kubelet stops");
        lost
    }
}

impl Drop for LostNode {
    fn drop(&mut self) {
        if let Err(error) = in_node(&self.0, "systemctl start kubelet") {
            eprintln!("the kubelet of {} was not started again: {error}", self.0);
        }
    }
}

/// The memory limit of `pod`'s container in bytes.
pub(crate) fn memory_of(pod: &Value) -> u64 {
    bytes(&pod["spec"]["containers"][0]["resources"]["limits"]["memory"])
}

/// What `pod`'s container requests of memory, and its limit, in bytes.
pub(crate) fn both_of(pod: &Value) -> (u64, u64) {
    let request = &pod["spec"]["containers"][0]["resources"]["requests"]["memory"];
    (bytes(request), memory_of(pod))
}

/// `quantity` of memory in bytes, which is written back as the API server likes it.
pub(crate) fn bytes(quantity: &Value) -> u64 {
    let text = quantity.as_str().expect("a quantity of memory");
    let (number, unit) = match text.find(|c: char| !c.is_ascii_digit()) {
        Some(at) => text.split_at(at),
        None => (text, ""),
    };
    let unit = match unit {
        "" => 1,
        "Mi" => 1 << 20,
        "Gi" => 1 << 30,
        other => panic!("{other} of {text}"),
    };
    number.parse::<u64>().expect("a number") * unit
}

/// `count` GiB in bytes.
pub(crate) const fn gib(count: u64) -> u64 {
    count << 30
}

/// A quota on the memory that the pods of the sessions namespace request, as much as they do now. It refuses a pod with a
/// container that names none, as the init containers are, so a `LimitRange` stands beside it. Both go with this.
pub(crate) struct FullQuota<'a>(&'a Cluster);

impl<'a> FullQuota<'a> {
    pub(crate) fn of(api: &'a Api, requested: u64) -> Self {
        let cluster = &api.cluster;
        let unnamed = json!({"type": "Container", "defaultRequest": {"memory": "64Mi"}, "default": {"memory": "1Gi"}});
        let range = json!({"apiVersion": "v1", "kind": "LimitRange", "metadata": {"name": "unnamed"},
            "spec": {"limits": [unnamed]}});
        let full = Self(cluster);
        create(cluster, "limitrange", &range);
        let hard = format!("--hard=requests.memory={requested}");
        kubectl(cluster, &["create", "quota", "memory", &hard]);
        // Until it has counted what is there, it refuses every pod.
        api.until("the quota to count", Duration::from_secs(60), || {
            let quota = ["get", "resourcequota", "memory", "-o", "json"];
            let used = read(cluster, &quota)["status"]["used"]["requests.memory"].clone();
            (used.is_string() && bytes(&used) == requested).then_some(())
        });
        full
    }
}

impl Drop for FullQuota<'_> {
    fn drop(&mut self) {
        for each in ["resourcequota/memory", "limitrange/unnamed"] {
            let _ = sessions(self.0)
                .kubectl(["delete", each, "--ignore-not-found"])
                .output();
        }
    }
}

/// Creates `object` from a file that `name` tells from another test's.
pub(crate) fn create(cluster: &Cluster, name: &str, object: &Value) {
    let id = std::process::id();
    let file = std::env::temp_dir().join(format!("micold-e2e-{name}-{id}.json"));
    std::fs::write(&file, object.to_string()).expect("a file");
    kubectl(cluster, &["create", "-f", file.to_str().expect("a path")]);
    let _ = std::fs::remove_file(&file);
}

impl Crew<'_> {
    /// Every pod of `daemon`, one that is being deleted too.
    pub(crate) fn pods(&self, daemon: &str) -> Vec<Value> {
        let selector = format!("micold.dev/daemon={daemon}");
        let all = ["get", "pods", "-l", &selector, "-o", "json"];
        let mut all = read(&self.api.cluster, &all);
        let items = all["items"].as_array_mut().map(std::mem::take);
        items.unwrap_or_default()
    }

    /// The project's values and every pod, as far as a proposal could change them.
    pub(crate) fn in_the_cluster(&self) -> Vec<Value> {
        let all = ["get", "workersettings,pods", "-o", "json"];
        let all = read(&self.api.cluster, &all);
        let items = all["items"].as_array().expect("a list");
        let of = |item: &Value| {
            let starts = item["status"]["containerStatuses"][0]["restartCount"].clone();
            json!([
                item["metadata"]["name"],
                item["metadata"]["uid"],
                item["spec"],
                starts
            ])
        };
        items.iter().map(of).collect()
    }

    /// The memory of the project's object in the cluster; null while it has none.
    pub(crate) fn stored_memory(&self) -> Value {
        let all = ["get", "workersettings", "-o", "json"];
        let all = read(&self.api.cluster, &all);
        let items = all["items"].as_array().expect("a list");
        assert_eq!(items.len(), 1, "one object for one project: {all}");
        items[0]["spec"]["memory"].clone()
    }

    /// What the coordinator reads of the project's values.
    pub(crate) fn values(&self) -> Value {
        let project = json!({"project": "repo"});
        self.tools.call("list_worker_settings", project)
    }

    /// The project's memory as the coordinator reads it.
    pub(crate) fn memory(&self) -> Value {
        self.setting("memory")
    }

    /// `setting` of the project as the coordinator reads it.
    pub(crate) fn setting(&self, setting: &str) -> Value {
        let values = self.values();
        let all = values["settings"].as_array().expect("settings");
        let row = all.iter().find(|s| s["setting"] == setting);
        row.expect(setting).clone()
    }

    pub(crate) fn diagnostics(&self, unit: &str) -> Value {
        let unit = json!({ "unit": unit });
        self.tools.call("get_worker_diagnostics", unit)
    }

    /// The record that a worker of this coordinator ran out of memory.
    pub(crate) fn evidence(&self) -> Option<String> {
        let values = self.values();
        let mut all = values["evidence"].as_array()?.iter();
        let own = all.find(|e| e["kind"] == "out_of_memory" && e["unit"].is_string());
        own?["id"].as_str().map(str::to_owned)
    }

    /// Proposes `what`, which stays open: the answer.
    pub(crate) fn propose(&self, mut what: Value) -> Value {
        what["project"] = json!("repo");
        what["reason"] = json!("its tests need it");
        let made = self.tools.call("propose_worker_setting", what);
        assert_eq!(made["state"], "open", "{made}");
        made
    }

    /// The user writes `text` in the coordinator's chat.
    pub(crate) fn writes(&self, text: &str) {
        let session = self.runtime()["session"].clone();
        let prompt = json!({"type": "send_prompt", "daemon": self.daemon, "session": session,
            "text": text});
        self.as_user(prompt, "the user's prompt");
    }

    /// The user's questions that are proposals and wait for an answer.
    pub(crate) fn asked(&self) -> Vec<Value> {
        let listed = self.as_user(json!({"type": "list_questions"}), "the questions");
        let all = listed["questions"].as_array().expect("questions");
        let open = |q: &&Value| q["status"] == "pending" && q["proposal"].is_object();
        all.iter().filter(open).cloned().collect()
    }

    /// The user confirms the proposal `made`.
    pub(crate) fn confirm(&self, made: &Value) {
        let answer = json!({"type": "answer_worker_proposal", "proposal": made["proposal"],
            "answer": "confirm"});
        let answered = self.as_user(answer, "the confirmation");
        assert_eq!(answered["outcome"]["outcome"], "confirmed", "{answered}");
    }

    /// The user asks for the memory `value` and confirms it.
    pub(crate) fn gives(&self, value: &str) -> Value {
        self.writes(&format!("give the workers {value} of memory"));
        let what = json!({"setting": "memory", "value": value, "user_asked": true});
        let made = self.propose(what);
        self.confirm(&made);
        assert_eq!(self.stored_memory()["value"], value);
        made
    }

    /// The changes of the project as the user sees them, the newest first.
    pub(crate) fn changes(&self) -> Vec<Value> {
        let ask = json!({"type": "worker_settings", "project": IDENTITY});
        let shown = self.as_user(ask, "the project's settings");
        let changes = shown["settings"]["changes"].as_array();
        changes.expect("changes").clone()
    }

    /// The user takes the change `id` back.
    pub(crate) fn revert(&self, id: &Value) {
        let ask = json!({"type": "revert_worker_change", "change": id});
        let done = self.as_user(ask, "the revert");
        assert_eq!(done["outcome"]["outcome"], "reverted", "{done}");
    }

    fn as_user(&self, ask: Value, what: &str) -> Value {
        ok(self.api.connect().ask(ask).expect(what), what)
    }

    /// Waits until `daemon` is in another pod than `was`, with `memory`, where `conversation` goes on: that pod.
    pub(crate) fn goes_on_with(&self, daemon: &str, was: &str, memory: u64, talk: &str) -> String {
        let what = format!("{talk} to go on in another pod than {was} with {memory} bytes");
        self.api.until(&what, RESUMED, || {
            let name = self.pod(daemon).filter(|pod| pod != was)?;
            let pods = self.pods(daemon);
            let sized = pods.len() == 1 && memory_of(&pods[0]) == memory;
            (sized && self.resumed(daemon, talk)).then_some(())?;
            assert_eq!(restarts(self, daemon), 0, "with it from its first start");
            Some(name)
        })
    }

    /// What [`crate::rows::DRAFT`] left on `daemon` is unchanged.
    pub(crate) fn has_its_draft(&self, daemon: &str) {
        let draft = self.in_worktree(daemon, "cat draft.txt");
        assert_eq!(draft.trim(), "kept-words", "on {daemon}");
    }
}
