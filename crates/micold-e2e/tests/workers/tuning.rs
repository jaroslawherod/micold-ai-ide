//! The project's values for its workers (#2996): what the chart installs for them, how a worker's instance refers to them (T1, T2),
//! steps 1 to 11 of specs/2996-coordinator-worker-tuning/quickstart.md (T3 to T6), and the memory request beside the limit, as
//! specs/3110-memory-request/quickstart.md has it (T7, T8).

use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::time::Duration;

use micold_e2e::fleet::cluster::Cluster;
use micold_e2e::fleet::daemons::sessions;
use micold_e2e::platform::env::cluster_or_skip;
use micold_e2e::platform::mcp_tools::{binding_files_in, on_daemon};
use serde_json::{json, Value};

use crate::crew::{delete, kubectl, Crew};
use crate::proposals::{
    both_of, bytes, create, gib, listeners, memory_of, read, restart_listener, FullQuota, LostNode,
    Tuned,
};
use crate::rig::refusal;
use crate::rows::{
    at_work, is_back, patch_template, ran_out, restarts, AtWork, DRAFT, FILLS_MEMORY, RELEASED,
    RESUMED, STARTS,
};
use crate::support::{claude_sessions_lock, Api};

/// What the API server says against `args`, which it has to refuse.
fn refused(cluster: &Cluster, args: &[&str]) -> String {
    let out = sessions(cluster)
        .kubectl(args)
        .output()
        .expect("kubectl runs");
    assert!(!out.status.success(), "kubectl {args:?} was accepted");
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// A project's values, written as an administrator does; gone with it, so that the next test has none.
struct Values<'a> {
    cluster: &'a Cluster,
    name: String,
}

impl<'a> Values<'a> {
    fn create(cluster: &'a Cluster, settings: &str, spec: &Value) -> Self {
        let object = json!({
            "apiVersion": "micold.dev/v1alpha1",
            "kind": "WorkerSettings",
            "metadata": {"name": settings},
            "spec": spec
        });
        let name = format!("workersettings/{settings}");
        let values = Self { cluster, name };
        create(cluster, settings, &object);
        values
    }
}

impl Drop for Values<'_> {
    fn drop(&mut self) {
        let _ = sessions(self.cluster)
            .kubectl(["delete", &self.name, "--ignore-not-found"])
            .output();
    }
}

/// The instance of `daemon`.
fn instance(cluster: &Cluster, daemon: &str) -> Value {
    let name = format!("micold-{daemon}");
    read(cluster, &["get", "daemoninstance", &name, "-o", "json"])
}

/// The name of the values that the instance of `daemon` refers to.
fn reference(cluster: &Cluster, daemon: &str) -> Option<String> {
    let instance = instance(cluster, daemon);
    let name = &instance["spec"]["workerSettingsRef"]["name"];
    name.as_str().map(str::to_owned)
}

/// T011: the installed CRD is accepted and keeps its rules, the template has the limits, and a worker's instance names its
/// project's object, once and for all.
#[test]
fn t1_the_values_of_a_project_have_a_place_that_its_workers_refer_to() {
    let Some(cluster) = cluster_or_skip("workers::t1") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);

    kubectl(
        &cluster,
        &[
            "wait",
            "--for=condition=Established",
            "crd/workersettings.micold.dev",
            "--timeout=30s",
        ],
    );
    let template = read(
        &cluster,
        &["get", "daemontemplate", "default", "-o", "json"],
    );
    assert_eq!(
        template["spec"]["workerLimits"],
        json!({"memory": {"min": "1Gi", "max": "12Gi"}, "cpu": {"min": "500m", "max": "8"}})
    );

    let crew = Crew::start(&api, "e2e-t1");
    let task = crew.enqueue("one");
    crew.start_task(&task);
    let daemon = crew.runs(&BTreeSet::new(), STARTS);
    let settings = reference(&cluster, &daemon).expect("the worker's instance names the values");
    assert!(settings.starts_with("project-"), "{settings}");
    assert_eq!(
        reference(&cluster, &crew.daemon),
        None,
        "a coordinator's names none"
    );
    let other = r#"{"spec":{"workerSettingsRef":{"name":"project-other"}}}"#;
    let instance = format!("daemoninstance/micold-{daemon}");
    let said = refused(&cluster, &["patch", &instance, "--type=merge", "-p", other]);
    assert!(said.contains("set once"), "{said}");

    // The project has no value yet, so the object is the test's own.
    let spec = json!({
        "project": "e2e",
        "memory": {"value": "2Gi"},
        "env": [{"name": "A", "value": "1"}],
        "changes": [{"setting": "memory", "id": "c1"}]
    });
    let values = Values::create(&cluster, &settings, &spec);
    let project = r#"{"spec":{"project":"p2"}}"#;
    let moved = refused(
        &cluster,
        &["patch", &values.name, "--type=merge", "-p", project],
    );
    assert!(moved.contains("never changes"), "{moved}");
    let stored = read(&cluster, &["get", &values.name, "-o", "json"]);
    assert_eq!(stored["spec"], spec);
}

/// How long nothing may happen to a pod before it counts as left alone: well over the listener's 2 seconds between two looks.
pub(crate) const LEFT_ALONE: Duration = Duration::from_secs(20);

/// T019: a worker starts past its gate. A value written while it runs does not touch its pod, and the pod that Kubernetes makes
/// after it has the value.
#[test]
fn t2_a_value_waits_for_the_next_pod_of_a_running_worker() {
    let Some(cluster) = cluster_or_skip("workers::t2") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let crew = Crew::start(&api, "e2e-t2");
    let task = crew.enqueue("one");
    crew.start_task(&task);
    let daemon = crew.runs(&BTreeSet::new(), STARTS);
    let running = |other_than: Option<&str>| {
        api.until("the worker's pod", STARTS, || {
            let name = crew.pod(&daemon)?;
            let pod = read(&cluster, &["get", "pod", &name, "-o", "json"]);
            let uid = pod["metadata"]["uid"].as_str()?.to_owned();
            (other_than != Some(uid.as_str())).then_some((uid, pod))
        })
    };
    // A quantity is written back as the API server likes it.
    let memory =
        |pod: &Value| pod["spec"]["containers"][0]["resources"]["limits"]["memory"].clone();
    let (uid, pod) = running(None);
    let gates = pod["spec"]["schedulingGates"].as_array();
    assert!(gates.is_none_or(Vec::is_empty), "{gates:?}");
    let (before, after) = (["1536Mi", "1610612736"], ["2Gi", "2147483648"]);
    assert!(before.contains(&memory(&pod).as_str().unwrap_or_default()));

    let settings = reference(&cluster, &daemon).expect("the worker's instance names the values");
    let spec = json!({"project": "e2e", "memory": {"value": "2Gi"}});
    let _values = Values::create(&cluster, &settings, &spec);
    std::thread::sleep(LEFT_ALONE);
    assert_eq!(running(None).0, uid, "the running pod is left alone");
    let status = instance(&cluster, &daemon)["status"].clone();
    assert_eq!(status["phase"], "Ready", "{status}");
    assert_eq!(status["applied"]["memory"], "1610612736", "{status}");

    delete(&cluster, "pods", &daemon);
    let (_, pod) = running(Some(&uid));
    let limit = memory(&pod);
    assert!(
        after.contains(&limit.as_str().unwrap_or_default()),
        "{limit}"
    );
    api.until("the applied value", Duration::from_secs(30), || {
        let status = instance(&cluster, &daemon)["status"].clone();
        (status["applied"]["memory"] == "2147483648").then_some(())
    });
}

/// How long a failure may take until its coordinator is told (SC-001).
const TOLD: Duration = Duration::from_secs(60);
/// Double what a worker has in this release, and the largest memory while the tests below run.
const DOUBLE: &str = "3Gi";

/// Steps 1 to 4: a worker runs out of memory, its coordinator is told once and proposes double, nothing changes until the user
/// confirms, and then the worker goes on in a larger pod while the other one ends its turn in its own.
#[test]
fn t3_a_worker_that_ran_out_of_memory_goes_on_with_what_the_user_confirmed() {
    let Some(cluster) = cluster_or_skip("workers::t3") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let _tuned = Tuned::with_largest(&api, &cluster, DOUBLE);
    let crew = Crew::start(&api, "e2e-t3");
    let tasks = ["one", "two"].map(|t| crew.enqueue(t));
    let (unit, hungry) = crew.run_task(&tasks[0], STARTS);
    let (second, busy) = crew.run_task(&tasks[1], STARTS);
    let conversation = crew.conversation(&hungry);
    let made = crew.in_worktree(&hungry, DRAFT);
    assert!(made.contains("made"), "{made}");
    // The CLI here is signed out and ends every turn at once, so it is stopped before it reads the prompt.
    crew.in_worktree(&busy, "kill -STOP ${p#/proc/}");
    let prompt = json!({"session": second, "text": "go on"});
    crew.tools.call("send_session_input", prompt);
    let is = |state: &'static str| {
        api.until(state, TOLD, || {
            (crew.worker(&tasks[1])?["state"] == state).then_some(())
        });
    };
    is("working");
    let was = [&hungry, &busy].map(|daemon| crew.pod(daemon).expect("a worker's pod"));

    crew.in_worktree(&hungry, FILLS_MEMORY);
    api.until("the limit to end it", Duration::from_secs(120), || {
        ran_out(&crew, &hungry).then_some(())
    });
    api.until("the coordinator told", TOLD, || {
        (crew.events("out_of_memory") > 0).then_some(())
    });
    api.until("the hungry worker to go on", RESUMED, || {
        is_back(&crew, &hungry, &conversation).then_some(())
    });
    let shown = api.until("its peak and its limit", TOLD, || {
        let shown = crew.diagnostics(&unit);
        let memory = &shown["memory"];
        (memory["limit"] == "1536Mi" && memory["peak"] != "unknown").then_some(shown)
    });
    assert_eq!(shown["last_failure"]["reason"], "out_of_memory", "{shown}");

    let evidence = api.until("the evidence", TOLD, || crew.evidence());
    // Its pod is ready again, so nothing but the proposal could change it from here on.
    api.until("its pod", TOLD, || crew.pod(&hungry));
    let before = crew.in_the_cluster();
    let made = crew.propose(json!({"setting": "memory", "value": DOUBLE, "evidence": [evidence]}));
    assert!(made["above_limit"].is_null(), "{made}");
    let asked = crew.asked();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0]["request_id"], made["proposal"]);
    assert_eq!(asked[0]["proposal"]["new_value"], DOUBLE, "{asked:?}");
    std::thread::sleep(LEFT_ALONE);
    assert_eq!(crew.in_the_cluster(), before, "before the user confirmed");

    crew.confirm(&made);
    crew.goes_on_with(&hungry, &was[0], gib(3), &conversation);
    crew.has_its_draft(&hungry);
    assert_eq!(crew.pod(&busy).as_ref(), Some(&was[1]), "the busy worker");
    assert_eq!(restarts(&crew, &busy), 0);
    is("working");
    crew.in_worktree(&busy, "kill -CONT ${p#/proc/}");
    is("idle");
    assert_eq!(crew.pod(&busy).as_ref(), Some(&was[1]), "after its turn");
    assert_eq!(crew.events("out_of_memory"), 1, "it was told once");
    assert_eq!(crew.asked(), Vec::<Value>::new());
}

/// Steps 5, 6, 7 and 10: a confirmed value and an open proposal outlive the orchestrator, the listener and the worker; the user can
/// go above the largest limit, take the value away and have it back. One worker is finished where the quickstart has two.
#[test]
fn t4_a_confirmed_value_outlives_restarts_and_workers_and_can_be_taken_back() {
    let Some(cluster) = cluster_or_skip("workers::t4") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    // Before the crew, which goes on over it.
    let later = OnceCell::new();
    let _tuned = Tuned::with_largest(&api, &cluster, DOUBLE);
    let mut crew = Crew::start(&api, "e2e-t4");
    let tasks = ["one", "two"].map(|t| crew.enqueue(t));
    let (unit, first) = crew.run_task(&tasks[0], STARTS);
    crew.gives(DOUBLE);

    let open = crew.propose(json!({"setting": "effort", "value": "high"}));
    let restarted = cluster.restart_orchestrator();
    restarted.expect("the orchestrator starts again");
    restart_listener(&cluster);
    crew.reopen(later.get_or_init(|| Api::open(&cluster)));
    let memory = crew.api.until("the project's memory", TOLD, || {
        let project = json!({"project": "repo"});
        let read = crew.tools.result("list_worker_settings", project);
        // Refused until the coordinator's daemon is linked again.
        (read["isError"] == false).then(|| crew.memory())
    });
    assert_eq!(memory["value"], DOUBLE, "{memory}");
    assert_eq!(memory["source"], "project", "{memory}");
    let asked = crew.asked();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0]["request_id"], open["proposal"], "it is still open");

    crew.tools.call("close_unit", json!({"session": unit}));
    crew.gone(&first, RELEASED);
    // `gone` selects by the daemon's label, which its instance does not carry: the instance goes after its pod.
    crew.api.until("its instance gone", RELEASED, || {
        crew.instances().is_empty().then_some(())
    });
    let (_, second) = crew.run_task(&tasks[1], STARTS);
    let was = crew.pod(&second).expect("the second worker's pod");
    assert_eq!(memory_of(&crew.pods(&second)[0]), gib(3));
    let conversation = crew.conversation(&second);

    let template = ["get", "daemontemplate", "default", "-o", "json"];
    let template = || read(&cluster, &template)["spec"].clone();
    let before = template();
    let above = crew.gives("6Gi");
    assert_eq!(above["above_limit"], DOUBLE, "{above}");
    let six = json!({"value": "6Gi", "aboveLimit": DOUBLE});
    assert_eq!(crew.stored_memory(), six);
    delete(&cluster, "pods", &second);
    crew.goes_on_with(&second, &was, gib(6), &conversation);
    assert_eq!(template(), before, "the template is the administrator's");

    let removal = crew.propose(json!({"setting": "memory", "remove": true}));
    crew.confirm(&removal);
    assert_eq!(crew.stored_memory(), Value::Null);
    assert_eq!(crew.memory()["source"], "template");
    let removed = crew.changes()[0].clone();
    assert_eq!(removed["in_force"], true, "{removed}");
    crew.revert(&removed["id"]);
    assert_eq!(crew.stored_memory(), six);
    let memory = crew.memory();
    assert_eq!(memory["source"], "project", "not the cluster's: {memory}");
    let changes = crew.changes();
    assert_eq!(changes[0]["reverts"], removed["id"], "{changes:?}");
    assert_eq!(changes[0]["in_force"], true, "{changes:?}");
    assert_eq!(changes[1]["id"], removed["id"], "{changes:?}");
}

/// Step 11: a worker runs out of memory while nobody can say why its container started again. It holds, for as long as that takes,
/// and goes on in the larger pod once the listener is back.
#[test]
fn t5_without_the_listener_a_killed_worker_holds_until_its_larger_pod() {
    let Some(cluster) = cluster_or_skip("workers::t5") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let _tuned = Tuned::with_largest(&api, &cluster, DOUBLE);
    let crew = Crew::start(&api, "e2e-t5");
    let AtWork {
        daemon,
        pod,
        conversation,
        child,
        ..
    } = at_work(&crew);
    let unit = child["unit"].as_str().expect("a unit");
    crew.gives(DOUBLE);
    listeners(&api, 0);

    crew.in_worktree(&daemon, FILLS_MEMORY);
    let soon = Duration::from_secs(120);
    api.until("the container up again", soon, || {
        (restarts(&crew, &daemon) > 0 && crew.pod(&daemon).as_ref() == Some(&pod)).then_some(())
    });
    api.until("the worker shown as held", soon, || {
        let shown = crew.diagnostics(unit);
        shown["resume_held"]["because"].is_string().then_some(())
    });
    for _ in 0..7 {
        assert_eq!(on_daemon(&cluster, &daemon, "echo up").trim(), "up");
        assert_eq!(binding_files_in(&cluster, &daemon), Vec::<String>::new());
        std::thread::sleep(Duration::from_secs(10));
    }
    assert_eq!(crew.pod(&daemon).as_ref(), Some(&pod), "no other pod");

    listeners(&api, 1);
    crew.goes_on_with(&daemon, &pod, gib(3), &conversation);
    crew.has_its_draft(&daemon);
    for event in ["worker_lost", "worker_unreachable"] {
        assert_eq!(crew.events_of_type(event), 0, "{event}");
    }
}

/// Steps 8 and 9: the pod that follows a deleted one has the value in force from its first start; so has the one that follows a
/// pod on a lost node, which nobody waits for although it is still listed. It stops the cluster's only kubelet, and ends once that
/// is back.
#[test]
fn t6_the_pod_after_one_on_a_lost_node_has_the_value_in_force() {
    let Some(cluster) = cluster_or_skip("workers::t6") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let later = OnceCell::new();
    let _tuned = Tuned::with_largest(&api, &cluster, DOUBLE);
    let mut crew = Crew::start(&api, "e2e-t6");
    let AtWork {
        daemon,
        pod,
        conversation,
        ..
    } = at_work(&crew);
    crew.gives(DOUBLE);
    delete(&cluster, "pods", &daemon);
    let second = crew.goes_on_with(&daemon, &pod, gib(3), &conversation);

    // Less than now needs no evidence and no word of the user.
    crew.confirm(&crew.propose(json!({"setting": "memory", "value": "2Gi"})));
    std::thread::sleep(LEFT_ALONE);
    assert_eq!(crew.pod(&daemon).as_ref(), Some(&second), "it waits");
    let node = crew.pods(&daemon)[0]["spec"]["nodeName"].clone();
    let lost = LostNode::of(node.as_str().expect("a node"));
    // Nothing but `kubectl get` and `kubectl delete` works until the kubelet is back.
    let now = ["delete", "pod", &second, "--grace-period=1", "--wait=false"];
    kubectl(&cluster, &now);
    // The listener looks at the pods every 30 s.
    api.until("a pod past its gate", Duration::from_secs(60), || {
        let pods = crew.pods(&daemon);
        let named = |pod: &&Value| pod["metadata"]["name"] == *second;
        let stuck = pods.iter().find(named).expect("the lost pod is listed");
        assert!(stuck["metadata"]["deletionTimestamp"].is_string());
        let next = pods
            .iter()
            .find(|pod| !named(pod) && memory_of(pod) == gib(2))?;
        let gates = next["spec"]["schedulingGates"].as_array();
        gates.is_none_or(Vec::is_empty).then_some(())
    });
    drop(lost);
    api.until("the kubelet back", Duration::from_secs(120), || {
        (on_daemon(&cluster, &crew.daemon, "echo up").trim() == "up").then_some(())
    });
    let ready = cluster.wait_ready(Duration::from_secs(120));
    ready.expect("the orchestrator pod is Ready");
    crew.reopen(later.get_or_init(|| Api::open(&cluster)));
    crew.goes_on_with(&daemon, &second, gib(2), &conversation);
    crew.has_its_draft(&daemon);
}

/// A worker's memory by deploy/environments/e2e/workers.yaml.
const WORKER: u64 = 1536 << 20;

/// #3110 SC-001, FR-021: a template gives both roles a limit above their request. Then a user confirms a larger limit and a
/// request below it for the project: the running worker keeps its pod, and the next one has both numbers.
#[test]
fn t7_a_request_and_a_larger_limit_reach_the_next_workers_pod() {
    let Some(cluster) = cluster_or_skip("workers::t7") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let tuned = Tuned::with_largest(&api, &cluster, DOUBLE);
    let apart = json!({"memory": {"requests": "1Gi", "limits": "1536Mi"}});
    patch_template(
        &api,
        json!({"roles": {"coordinator": apart, "worker": apart}}),
    );
    let mut crew = Crew::start(&api, "e2e-t7");
    let tasks = ["one", "two", "three"].map(|t| crew.enqueue(t));
    let (unit, first) = crew.run_task(&tasks[0], STARTS);
    for daemon in [&crew.daemon, &first] {
        assert_eq!(both_of(&crew.pods(daemon)[0]), (gib(1), WORKER), "{daemon}");
    }
    crew.tools.call("close_unit", json!({"session": unit}));
    crew.gone(&first, RELEASED);
    api.until("its instance gone", RELEASED, || {
        crew.instances().is_empty().then_some(())
    });

    // The coordinator's daemon takes the template's change at once, in another pod.
    patch_template(&api, json!({"roles": tuned.roles}));
    api.until("the coordinator's pod with equal numbers", STARTS, || {
        crew.pod(&crew.daemon)?;
        let pods = crew.pods(&crew.daemon);
        (pods.len() == 1 && both_of(&pods[0]) == (gib(1), gib(1))).then_some(())
    });
    crew.reopen(&api);
    let (_, running) = crew.run_task(&tasks[1], STARTS);
    assert_eq!(both_of(&crew.pods(&running)[0]), (WORKER, WORKER));
    let follows = crew.setting("memory_request");
    assert_eq!(follows["source"], "memory_limit", "{follows}");
    assert_eq!(follows["value"], crew.memory()["value"], "{follows}");

    let before = crew.in_the_cluster();
    let uid = |daemon: &str| crew.pods(daemon)[0]["metadata"]["uid"].clone();
    let uids = [uid(&running), uid(&crew.daemon)];
    crew.writes("give the workers a request of 1Gi and a limit of 3Gi");
    let request = json!({"setting": "memory_request", "value": "1Gi", "user_asked": true});
    let request = crew.propose(request);
    let limit = crew.propose(json!({"setting": "memory", "value": DOUBLE, "user_asked": true}));
    let above = json!({"project": "repo", "setting": "memory_request", "value": "2Gi",
        "reason": "its tests need it", "user_asked": true});
    let (code, says) = refusal(&crew.tools.result("propose_worker_setting", above));
    assert_eq!(code, "above_memory_limit", "{says}");
    let ids = |asked: Vec<Value>| -> BTreeSet<String> {
        let id = |q: &Value| q["request_id"].as_str().expect("an id").to_owned();
        asked.iter().map(id).collect()
    };
    let id = |made: &Value| made["proposal"].as_str().expect("an id").to_owned();
    assert_eq!(
        ids(crew.asked()),
        BTreeSet::from([id(&request), id(&limit)])
    );
    std::thread::sleep(LEFT_ALONE);
    assert_eq!(crew.in_the_cluster(), before, "before the user confirmed");

    crew.confirm(&limit);
    assert_eq!(ids(crew.asked()), BTreeSet::from([id(&request)]));
    crew.confirm(&request);
    assert_eq!(crew.setting("memory_request")["source"], "project");
    std::thread::sleep(LEFT_ALONE);
    assert_eq!([uid(&running), uid(&crew.daemon)], uids, "left alone");

    let (_, next) = crew.run_task(&tasks[2], STARTS);
    assert_eq!(both_of(&crew.pods(&next)[0]), (gib(1), gib(3)));
}

/// #3110 SC-008: room is counted by the request. A worker whose larger pod a quota refuses goes on once a smaller request is
/// confirmed, with the limit that it waited for.
#[test]
fn t8_a_worker_that_waits_for_room_goes_on_with_a_smaller_request() {
    let Some(cluster) = cluster_or_skip("workers::t8") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let _tuned = Tuned::with_largest(&api, &cluster, DOUBLE);
    let crew = Crew::start(&api, "e2e-t8");
    let AtWork {
        daemon,
        pod,
        conversation,
        ..
    } = at_work(&crew);
    let coordinator = crew.pod(&crew.daemon).expect("the coordinator's pod");
    let _full = FullQuota::of(&api, gib(1) + WORKER);
    crew.gives(DOUBLE);

    delete(&cluster, "pods", &daemon);
    let asked = gib(3).to_string();
    let wanted = api.until("the larger pod refused", RESUMED, || {
        let status = instance(&cluster, &daemon)["status"].clone();
        let refused = status["reason"] == "QuotaExceeded" && crew.pods(&daemon).is_empty();
        // First the pod of before may be refused, while the deleted one still counts.
        let larger = status["wanted"]["memory"] == asked;
        (refused && larger).then(|| status["wanted"].clone())
    });
    // Absent when it is the limit.
    assert!(wanted["memoryRequest"].is_null(), "{wanted}");

    crew.confirm(&crew.propose(json!({"setting": "memory_request", "value": "1Gi"})));
    crew.goes_on_with(&daemon, &pod, gib(3), &conversation);
    assert_eq!(both_of(&crew.pods(&daemon)[0]), (gib(1), gib(3)));
    crew.has_its_draft(&daemon);
    assert_eq!(crew.pod(&crew.daemon), Some(coordinator), "the only one");
}

/// #3143 T9, SC-009: a template that sets a worker's processor request below its limit is valid, and a worker's pod has exactly
/// both and is not held at its gate.
#[test]
fn t9_a_processor_limit_above_the_request_reaches_a_workers_pod() {
    let Some(cluster) = cluster_or_skip("workers::t9") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let _tuned = Tuned::with_largest(&api, &cluster, DOUBLE);
    patch_template(
        &api,
        json!({"roles": {"worker": {"cpu": {"requests": "250m", "limits": "1"}}}}),
    );
    let crew = Crew::start(&api, "e2e-t9");
    let task = crew.enqueue("one");
    let (_, worker) = crew.run_task(&task, STARTS);
    let pod = &crew.pods(&worker)[0];
    let resources = &pod["spec"]["containers"][0]["resources"];
    let cpu = [&resources["requests"]["cpu"], &resources["limits"]["cpu"]];
    assert_eq!(cpu, ["250m", "1"], "{pod}");
    assert!(pod["spec"]["schedulingGates"].is_null(), "{pod}");
}

/// `provisioner.crd.relinkSeconds` of deploy/environments/e2e/workers.yaml.
const RELINK: Duration = Duration::from_secs(900);

/// #3079 SC-001, FR-025: a worker that waits for room goes on at its last size once a user chooses it, with its files and
/// conversation; the project's value stays, and the next pod with room has it. The wait is shown only after the relink bound,
/// which is waited out here: no time alone ends it.
#[test]
fn t10_a_worker_that_waits_for_room_goes_on_at_its_last_size() {
    let Some(cluster) = cluster_or_skip("workers::t10") else {
        return;
    };
    let _alone = claude_sessions_lock();
    let api = Api::open(&cluster);
    let _tuned = Tuned::with_largest(&api, &cluster, DOUBLE);
    let crew = Crew::start(&api, "e2e-t10");
    let AtWork {
        child,
        daemon,
        pod,
        conversation,
        ..
    } = at_work(&crew);
    let resources =
        |daemon: &str| crew.pods(daemon)[0]["spec"]["containers"][0]["resources"].clone();
    let claims = || {
        let selector = format!("micold.dev/daemon={daemon}");
        let all = [
            "get",
            "persistentvolumeclaims",
            "-l",
            &selector,
            "-o",
            "name",
        ];
        kubectl(&cluster, &all)
    };
    let (before, claim) = (resources(&daemon), claims());
    let full = FullQuota::of(&api, gib(1) + WORKER);
    crew.gives(DOUBLE);
    let (value, changes) = (crew.memory()["value"].clone(), crew.changes());

    delete(&cluster, "pods", &daemon);
    let shown = api.until("the wait with both sizes", RELINK + RESUMED, || {
        let shown = crew.child()?["pod"]["last_size"].clone();
        (shown["can_choose"] == true).then_some(shown)
    });
    assert_eq!(shown["stage"], "waits", "{shown}");
    assert_eq!(bytes(&shown["size"]["memory"]), WORKER, "{shown}");
    assert_eq!(bytes(&shown["waits_for"]["memory"]), gib(3), "{shown}");
    std::thread::sleep(LEFT_ALONE);
    assert!(crew.pods(&daemon).is_empty(), "no choice, no pod");
    // What a refused choice is read from: the worker's row, its instance and the value in force.
    let seen = || {
        let status = instance(&cluster, &daemon)["status"].clone();
        let (child, memory) = (crew.child(), crew.memory());
        format!("child: {child:?}\ninstance status: {status}\nin force: {memory}")
    };
    let waits = crew.child().expect("the worker's row");
    let stage = &waits["pod"]["last_size"]["stage"];
    // Said first: what `seen` reads can fail on its own.
    eprintln!("t10 before the choice, stage: {stage}");
    assert_eq!(stage, "waits", "no time alone ends it\n{}", seen());
    let keeps = || instance(&cluster, &daemon)["spec"]["keepLastSize"].clone();
    assert_ne!(keeps(), true);

    crew.read_all();
    let choice = json!({"type": "continue_at_last_size", "unit": child["unit"]});
    let reply = api.connect().ask(choice).expect("the choice");
    eprintln!("t10 the choice: {reply}");
    assert_eq!(reply["type"], "ok", "{reply}\n{}", seen());
    let last = crew.goes_on_with(&daemon, &pod, WORKER, &conversation);
    assert_eq!(resources(&daemon), before);
    assert_eq!(claims(), claim, "the same volume");
    crew.has_its_draft(&daemon);
    assert_eq!(crew.memory()["value"], value);
    assert_eq!(crew.changes(), changes);
    api.until("its coordinator told once", TOLD, || {
        (crew.events_of_type("worker_back") == 1 && crew.events("which a user chose") == 1)
            .then_some(())
    });
    api.until("the flag dropped", TOLD, || (keeps() != true).then_some(()));

    drop(full);
    delete(&cluster, "pods", &daemon);
    crew.goes_on_with(&daemon, &last, gib(3), &conversation);
    assert_eq!(both_of(&crew.pods(&daemon)[0]), (gib(3), gib(3)));
    crew.has_its_draft(&daemon);
}
