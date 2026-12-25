//! The project's values for its workers (#2996): what the chart installs for them, and how a worker's instance refers to them.

use std::collections::BTreeSet;
use std::time::Duration;

use micold_e2e::fleet::cluster::Cluster;
use micold_e2e::fleet::daemons::sessions;
use micold_e2e::platform::env::cluster_or_skip;
use serde_json::{json, Value};

use crate::crew::{kubectl, Crew};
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
    let reference = |daemon: &str| {
        let name = format!("micold-{daemon}");
        let instance = read(&cluster, &["get", "daemoninstance", &name, "-o", "json"]);
        instance["spec"]["workerSettingsRef"]["name"]
            .as_str()
            .map(str::to_owned)
    };
    let settings = reference(&daemon).expect("the worker's instance names the values");
    assert!(settings.starts_with("project-"), "{settings}");
    assert_eq!(reference(&crew.daemon), None, "a coordinator's names none");
    let other = r#"{"spec":{"workerSettingsRef":{"name":"project-other"}}}"#;
    let instance = format!("daemoninstance/micold-{daemon}");
    let said = refused(&cluster, &["patch", &instance, "--type=merge", "-p", other]);
    assert!(said.contains("set once"), "{said}");

    // The project has no value yet, so the object is the test's own.
    let file = std::env::temp_dir().join(format!("micold-e2e-t1-{}.json", std::process::id()));
    let object = json!({
        "apiVersion": "micold.dev/v1alpha1",
        "kind": "WorkerSettings",
        "metadata": {"name": settings},
        "spec": {
            "project": "e2e",
            "memory": {"value": "2Gi"},
            "env": [{"name": "A", "value": "1"}],
            "changes": [{"setting": "memory", "id": "c1"}]
        }
    });
    std::fs::write(&file, object.to_string()).expect("a file");
    let path = file.to_str().expect("a path");
    kubectl(&cluster, &["create", "-f", path]);
    let _ = std::fs::remove_file(&file);
    let name = format!("workersettings/{settings}");
    let moved = refused(
        &cluster,
        &[
            "patch",
            &name,
            "--type=merge",
            "-p",
            r#"{"spec":{"project":"p2"}}"#,
        ],
    );
    let stored = read(&cluster, &["get", &name, "-o", "json"]);
    kubectl(&cluster, &["delete", &name]);
    assert!(moved.contains("never changes"), "{moved}");
    assert_eq!(stored["spec"], object["spec"]);
}
