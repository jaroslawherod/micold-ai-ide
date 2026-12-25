//! The instance's workload (#2794 M1): one Deployment, one replica, `Recreate`, whose pod template
//! is the pod `pod::build` makes. Pure: the listener's executor adds the owner reference and sends
//! it; [`observe`] reads what the Deployment controller reports back.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::names::INSTANCE_LABEL;
use super::room::quota_refusal;
use super::spec::TemplateEnv;
use crate::fleet::provisioning::KubernetesSettings;

/// The pod template annotation holding [`template_hash`] (#2794 M2).
pub const TEMPLATE_HASH: &str = "micold.dev/template-hash";

/// The pod builder's own version, part of [`template_hash`]: bump it when `pod::build` or
/// [`deployment`] makes a different pod from the same inputs, so a listener upgrade rolls every
/// instance once; unchanged, a new listener leaves running pods alone.
pub const POD_BUILDER_VERSION: u32 = 1;

/// How long Kubernetes keeps the old ReplicaSets of an instance.
pub const REVISION_HISTORY: u32 = 2;

/// What the instance's Deployment says, for `reconcile::plan`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Workload {
    /// `spec.replicas`: 1 when running, 0 when suspended.
    pub replicas: u32,
    /// The controller saw the current spec and every replica is updated and ready.
    pub ready: bool,
    /// Its pod could not be made: the namespace's quota is used up.
    pub quota_refused: bool,
}

/// The hash of what a template gives an instance's pod: the settings `settings_for` makes (image,
/// role resources, allowed secrets), the template's env and [`POD_BUILDER_VERSION`]. Not the built
/// pod, whose enrol init container depends on a token grant; not the storage, which a claim never
/// takes after it is made. Same inputs, same hash: a listener restart rolls nothing out.
pub fn template_hash(settings: &KubernetesSettings, env: &[TemplateEnv]) -> String {
    let mut settings = serde_json::to_value(settings).unwrap_or(Value::Null);
    if let Some(fields) = settings.as_object_mut() {
        fields.remove("storage_size");
        fields.remove("storage_class");
    }
    let inputs = json!({"builder": POD_BUILDER_VERSION, "settings": settings, "env": env});
    let digest = Sha256::digest(inputs.to_string().as_bytes());
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// The Deployment of `instance` running `pod` (a `pod::build` pod) with `replicas`: the pod's
/// labels plus the instance label, selected by the instance label alone, `Recreate` so the old pod
/// lets go of the `ReadWriteOnce` claim before the new one starts. `hash` ([`template_hash`]) goes
/// on the pod template as [`TEMPLATE_HASH`].
pub fn deployment(pod: &Value, instance: &str, replicas: u32, hash: &str) -> Value {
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
                "metadata": {"labels": labels, "annotations": {TEMPLATE_HASH: hash}},
                "spec": pod["spec"],
            },
        },
    })
}

/// The [`TEMPLATE_HASH`] of a Deployment's `spec`, when it has one (an M1 Deployment has none).
pub fn hash_of(spec: &Value) -> Option<&str> {
    spec["template"]["metadata"]["annotations"][TEMPLATE_HASH].as_str()
}

/// The JSON merge patch (RFC 7386) that turns `old` into `new`: `new`'s values, with every object
/// key `old` has and `new` lacks set to `null` (a merge patch keeps keys it does not name, and
/// replaces arrays whole).
pub fn merge_patch(old: &Value, new: &Value) -> Value {
    match (old.as_object(), new.as_object()) {
        (Some(old), Some(new)) => {
            let mut patch = serde_json::Map::new();
            for key in old.keys().filter(|k| !new.contains_key(*k)) {
                patch.insert(key.clone(), Value::Null);
            }
            for (key, value) in new {
                patch.insert(key.clone(), merge_patch(&old[key.as_str()], value));
            }
            Value::Object(patch)
        }
        _ => new.clone(),
    }
}

/// The patch that replaces the pod template of a Deployment whose `spec` is `old_spec` with the
/// one of `deployment` (a [`deployment`]), leaving its replicas, selector and strategy.
pub fn template_patch(old_spec: &Value, deployment: &Value) -> Value {
    let template = &deployment["spec"]["template"];
    json!({"spec": {"template": merge_patch(&old_spec["template"], template)}})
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
    Workload {
        replicas: u32::try_from(replicas).unwrap_or(u32::MAX),
        ready,
        quota_refused: quota_refusal(status).is_some(),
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
        let d = deployment(&pod(), "micold-d1", 1, "abc");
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
        assert_eq!(
            deployment(&pod(), "micold-d1", 0, "abc")["spec"]["replicas"],
            0
        );
        assert_eq!(hash_of(&d["spec"]), Some("abc"));
        assert_eq!(hash_of(&json!({"template": {}})), None);
    }

    /// The settings of a template, mutated by `edit` first.
    fn settings(edit: impl FnOnce(&mut Value)) -> KubernetesSettings {
        let mut t = json!({
            "image": "micold-daemon:1",
            "roles": {
                "coordinator": {"cpu": {"requests": "250m"}, "memory": {"requests": "256Mi"}},
                "worker": {"cpu": {"requests": "100m"}, "memory": {"requests": "128Mi"}}
            },
            "storage": {"size": "1Gi"}
        });
        edit(&mut t);
        let t = serde_json::from_value(t).unwrap();
        super::super::spec::settings_for(&t, super::super::spec::Role::Coordinator)
    }

    #[test]
    fn the_hash_follows_image_resources_and_env_but_not_storage() {
        let base = template_hash(&settings(|_| {}), &[]);
        assert_eq!(base, template_hash(&settings(|_| {}), &[]), "stable");
        assert_eq!(base.len(), 16);
        let storage = settings(|t| t["storage"] = json!({"size": "9Gi", "className": "fast"}));
        assert_eq!(
            template_hash(&storage, &[]),
            base,
            "storage is never rolled out"
        );
        let limits = settings(|t| {
            t["workerLimits"] = json!({"memory": {"min": "2Gi", "max": "4Gi"}});
        });
        assert_eq!(
            template_hash(&limits, &[]),
            base,
            "a changed limit rolls nothing out"
        );
        let image = settings(|t| t["image"] = json!("micold-daemon:2"));
        let cpu = settings(|t| t["roles"]["coordinator"]["cpu"] = json!({"requests": "500m"}));
        let worker = settings(|t| t["roles"]["worker"]["cpu"] = json!({"requests": "500m"}));
        assert_eq!(
            template_hash(&worker, &[]),
            base,
            "another role's resources"
        );
        let env = [TemplateEnv {
            name: "A".into(),
            value: "1".into(),
        }];
        for other in [
            template_hash(&image, &[]),
            template_hash(&cpu, &[]),
            template_hash(&settings(|_| {}), &env),
        ] {
            assert_ne!(other, base);
        }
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
    fn the_template_patch_nulls_what_the_new_template_drops() {
        let mut with_init = pod();
        with_init["spec"]["initContainers"] = json!([{"name": "enroll"}]);
        with_init["spec"]["containers"] = json!([{"name": "daemon", "image": "a"}]);
        let old = deployment(&with_init, "micold-d1", 1, "old");
        let mut plain = pod();
        plain["spec"]["containers"] = json!([{"name": "daemon", "image": "b"}]);
        let new = deployment(&plain, "micold-d1", 1, "new");
        let patch = template_patch(&old["spec"], &new);
        assert!(patch["spec"].get("replicas").is_none(), "{patch}");
        let t = &patch["spec"]["template"];
        assert_eq!(t["spec"]["initContainers"], Value::Null);
        assert!(t["spec"]
            .as_object()
            .unwrap()
            .contains_key("initContainers"));
        assert_eq!(
            t["spec"]["containers"],
            json!([{"name": "daemon", "image": "b"}])
        );
        assert_eq!(hash_of(&patch["spec"]), Some("new"));
        assert_eq!(merge_patch(&Value::Null, &json!({"a": 1})), json!({"a": 1}));
    }

    /// #2915 R4: a used up quota is told from any other reason a Deployment has no ready pod.
    #[test]
    fn a_refused_pod_is_told_from_a_slow_one() {
        let refused = json!({"conditions": [
            {"type": "ReplicaFailure", "status": "True", "reason": "FailedCreate",
             "message": "pods \"a\" is forbidden: exceeded quota: sessions"}
        ]});
        assert!(observe(Some(1), Some(1), &refused).quota_refused);
        let slow = json!({"conditions": [
            {"type": "Progressing", "status": "False", "reason": "ProgressDeadlineExceeded"}
        ]});
        assert!(!observe(Some(1), Some(1), &slow).quota_refused);
    }
}
