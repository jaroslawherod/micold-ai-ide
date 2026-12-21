//! The instance's workload (#2794 M1): one Deployment, one replica, `Recreate`, whose pod template
//! is the pod `pod::build` makes. Pure: the listener's executor adds the owner reference and sends
//! it; [`observe`] reads what the Deployment controller reports back.

use serde_json::{json, Value};

use super::names::INSTANCE_LABEL;

/// How long Kubernetes keeps the old ReplicaSets of an instance.
pub const REVISION_HISTORY: u32 = 2;

/// What the instance's Deployment says, for `reconcile::plan`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Workload {
    /// `spec.replicas`: 1 when running, 0 when suspended.
    pub replicas: u32,
    /// The controller saw the current spec and every replica is updated and ready.
    pub ready: bool,
    /// `Progressing` is `False` with `ProgressDeadlineExceeded`.
    pub stalled: bool,
}

/// The Deployment of `instance` running `pod` (a `pod::build` pod) with `replicas`: the pod's
/// labels plus the instance label, selected by the instance label alone, `Recreate` so the old pod
/// lets go of the `ReadWriteOnce` claim before the new one starts.
pub fn deployment(pod: &Value, instance: &str, replicas: u32) -> Value {
    let mut labels = pod["metadata"]["labels"].clone();
    if !labels.is_object() {
        labels = json!({});
    }
    labels[INSTANCE_LABEL] = json!(instance);
    json!({
        "apiVersion": "apps/v1",
        "kind": "Deployment",
        "metadata": {
            "name": instance,
            "namespace": pod["metadata"]["namespace"],
            "labels": labels,
        },
        "spec": {
            "replicas": replicas,
            "strategy": {"type": "Recreate"},
            "revisionHistoryLimit": REVISION_HISTORY,
            "selector": {"matchLabels": {INSTANCE_LABEL: instance}},
            "template": {
                "metadata": {"labels": labels},
                "spec": pod["spec"],
            },
        },
    })
}

/// The workload from the Deployment's `metadata.generation`, `spec.replicas` and `status`.
pub fn observe(generation: Option<i64>, replicas: Option<i64>, status: &Value) -> Workload {
    let replicas = replicas.unwrap_or(1).max(0);
    let count = |key: &str| status[key].as_i64().unwrap_or(0);
    let seen = match (generation, status["observedGeneration"].as_i64()) {
        (Some(want), Some(have)) => have >= want,
        (None, _) => true,
        (Some(_), None) => false,
    };
    let ready = replicas > 0
        && seen
        && count("updatedReplicas") >= replicas
        && count("readyReplicas") >= replicas
        && count("replicas") <= replicas;
    let stalled = status["conditions"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|c| {
            c["type"] == "Progressing"
                && c["status"] == "False"
                && c["reason"] == "ProgressDeadlineExceeded"
        });
    Workload {
        replicas: u32::try_from(replicas).unwrap_or(u32::MAX),
        ready,
        stalled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pod() -> Value {
        json!({"apiVersion": "v1", "kind": "Pod",
            "metadata": {"name": "micold-d1", "namespace": "sessions",
                "labels": {"micold.dev/daemon": "d1", "app.kubernetes.io/managed-by": "micold"}},
            "spec": {"restartPolicy": "Always", "containers": [{"name": "daemon"}]}})
    }

    #[test]
    fn the_deployment_wraps_the_pod_with_one_replica_and_recreate() {
        let d = deployment(&pod(), "micold-d1", 1);
        assert_eq!(d["kind"], "Deployment");
        assert_eq!(d["apiVersion"], "apps/v1");
        assert_eq!(d["metadata"]["name"], "micold-d1");
        assert_eq!(d["metadata"]["namespace"], "sessions");
        assert_eq!(d["spec"]["replicas"], 1);
        assert_eq!(d["spec"]["strategy"]["type"], "Recreate");
        assert_eq!(
            d["spec"]["selector"]["matchLabels"],
            json!({"micold.dev/instance": "micold-d1"})
        );
        let template = &d["spec"]["template"];
        assert_eq!(template["spec"], pod()["spec"]);
        assert!(template["metadata"]["name"].is_null(), "{template}");
        for labels in [&template["metadata"]["labels"], &d["metadata"]["labels"]] {
            assert_eq!(labels["micold.dev/instance"], "micold-d1");
            assert_eq!(labels["micold.dev/daemon"], "d1");
        }
        assert_eq!(deployment(&pod(), "micold-d1", 0)["spec"]["replicas"], 0);
    }

    #[test]
    fn ready_needs_the_current_spec_seen_and_the_replica_updated_and_ready() {
        let ok = json!({"observedGeneration": 2, "replicas": 1, "updatedReplicas": 1, "readyReplicas": 1});
        assert!(observe(Some(2), Some(1), &ok).ready);
        assert!(!observe(Some(3), Some(1), &ok).ready, "a newer spec");
        let starting = json!({"observedGeneration": 2, "replicas": 1, "updatedReplicas": 1});
        assert!(!observe(Some(2), Some(1), &starting).ready);
        let two = json!({"observedGeneration": 2, "replicas": 2, "updatedReplicas": 1, "readyReplicas": 1});
        assert!(!observe(Some(2), Some(1), &two).ready, "an old pod is left");
        let suspended = observe(Some(2), Some(0), &json!({"observedGeneration": 2}));
        assert_eq!((suspended.replicas, suspended.ready), (0, false));
        assert_eq!(observe(None, None, &Value::Null).replicas, 1);
    }

    #[test]
    fn progress_deadline_exceeded_is_stalled() {
        let status = json!({"conditions": [
            {"type": "Available", "status": "False"},
            {"type": "Progressing", "status": "False", "reason": "ProgressDeadlineExceeded"}
        ]});
        assert!(observe(Some(1), Some(1), &status).stalled);
        let progressing = json!({"conditions": [{"type": "Progressing", "status": "True", "reason": "ReplicaSetUpdated"}]});
        assert!(!observe(Some(1), Some(1), &progressing).stalled);
    }
}
