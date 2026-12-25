//! The project's values for its workers (#2996): what the chart installs for them, and how a worker's instance refers to them.

use std::collections::BTreeSet;
use std::time::Duration;

use micold_e2e::fleet::cluster::Cluster;
use micold_e2e::fleet::daemons::sessions;
use micold_e2e::platform::env::cluster_or_skip;
use serde_json::{json, Value};

use crate::crew::{delete, kubectl, Crew};
use crate::support::{claude_sessions_lock, Api};

/// How long a worker may take from its start until its session runs.
const STARTS: Duration = Duration::from_secs(180);

/// What the API server says against `args`, which it has to refuse.
fn refused(cluster: &Cluster, args: &[&str]) -> String {
    let out = sessions(cluster)
        .kubectl(args)
        .output()
        .expect("kubectl runs");
    assert!(!out.status.success(), "kubectl {args:?} was accepted");
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn read(cluster: &Cluster, args: &[&str]) -> Value {
    serde_json::from_str(&kubectl(cluster, args)).expect("JSON")
}

/// A project's values, written as an administrator does; gone with it, so that the next test has none.
struct Values<'a> {
    cluster: &'a Cluster,
    name: String,
}

impl<'a> Values<'a> {
    fn create(cluster: &'a Cluster, settings: &str, spec: &Value) -> Self {
        let id = std::process::id();
        let file = std::env::temp_dir().join(format!("micold-e2e-{settings}-{id}.json"));
        let object = json!({
            "apiVersion": "micold.dev/v1alpha1",
            "kind": "WorkerSettings",
            "metadata": {"name": settings},
            "spec": spec
        });
        std::fs::write(&file, object.to_string()).expect("a file");
        let name = format!("workersettings/{settings}");
        let values = Self { cluster, name };
        kubectl(cluster, &["create", "-f", file.to_str().expect("a path")]);
        let _ = std::fs::remove_file(&file);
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
const LEFT_ALONE: Duration = Duration::from_secs(20);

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
