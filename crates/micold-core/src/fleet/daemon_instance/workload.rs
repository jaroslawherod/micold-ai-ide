//! The instance's workload (#2794 M1): one Deployment, one replica, whose pod template is the
//! pod `pod::build` makes, a worker's with a scheduling gate (#2996). Pure: the listener's executor adds the owner reference and sends
//! it; [`observe`] reads what the Deployment controller reports back.

use serde_json::{json, Value};

use super::names::INSTANCE_LABEL;
use super::room::quota_refusal;
use super::spec::{apart, memory_bytes, parse_cpu_milli};
use super::spec::{AppliedSettings, TemplateEnv};
use super::worker_settings::{short_hash, PodValues};
use crate::fleet::provisioning::KubernetesSettings;
use crate::fleet::worker_file::WorkerFile;

/// The pod template annotation holding [`template_hash`] (#2794 M2).
pub const TEMPLATE_HASH: &str = "micold.dev/template-hash";

/// The scheduling gate of every worker pod (#2996): it is not placed until the listener has seen
/// that it is made from the values in force and that no other pod of the instance runs.
pub const SETTINGS_GATE: &str = "micold.dev/worker-settings";

/// The annotation of a worker's pod holding the hash of the values it is made from (#2996).
pub const SETTINGS_HASH: &str = "micold.dev/worker-settings-hash";

/// The annotation holding the hash of the same values before the cut to the limits (#2996).
pub const SETTINGS_SOURCE: &str = "micold.dev/worker-settings-source";

/// The pod builder's own version, part of [`template_hash`]: bump it when `pod::build` or
/// [`deployment`] makes a different pod from the same inputs, so a listener upgrade rolls every
/// instance once; unchanged, a new listener leaves running pods alone.
pub const POD_BUILDER_VERSION: u32 = 3;

impl From<&PodValues> for AppliedSettings {
    fn from(values: &PodValues) -> Self {
        Self {
            settings_hash: values.settings_hash.clone(),
            memory: values.memory_bytes.to_string(),
            memory_request: apart(Some(values.memory_request_bytes), values.memory_bytes)
                .map(|request| request.to_string()),
            cpu: format!("{}m", values.cpu_milli),
            cpu_request: apart(Some(values.cpu_request_milli), values.cpu_milli)
                .map(|request| format!("{request}m")),
        }
    }
}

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
    short_hash(&inputs)
}

/// The Deployment of `instance` running `pod` (a `pod::build` pod) with `replicas`: the pod's
/// labels plus the instance label, selected by the instance label alone, `Recreate` so the old pod
/// lets go of the `ReadWriteOnce` claim before the new one starts. `hash` ([`template_hash`]) goes
/// on the pod template as [`TEMPLATE_HASH`].
///
/// With a `worker`'s values (#2996) its pod waits at [`SETTINGS_GATE`] and says what it is made
/// from. That gate keeps two pods off the claim, so the Deployment is `RollingUpdate` without surge:
/// `Recreate` would make no pod while one of a lost node stays `Terminating`.
pub fn deployment(
    pod: &Value,
    instance: &str,
    replicas: u32,
    hash: &str,
    worker: Option<&PodValues>,
) -> Value {
    let mut labels = pod["metadata"]["labels"].clone();
    if !labels.is_object() {
        labels = json!({});
    }
    labels[INSTANCE_LABEL] = json!(instance);
    let mut strategy = json!({"type": "Recreate"});
    let mut annotations = json!({TEMPLATE_HASH: hash});
    let mut spec = pod["spec"].clone();
    if let Some(values) = worker {
        strategy = json!({"type": "RollingUpdate",
            "rollingUpdate": {"maxSurge": 0, "maxUnavailable": 1}});
        annotations[SETTINGS_HASH] = json!(values.settings_hash);
        annotations[SETTINGS_SOURCE] = json!(values.source_hash);
        spec["schedulingGates"] = json!([{"name": SETTINGS_GATE}]);
    }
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
            "strategy": strategy,
            "revisionHistoryLimit": REVISION_HISTORY,
            "selector": {"matchLabels": {INSTANCE_LABEL: instance}},
            "template": {
                "metadata": {"labels": labels, "annotations": annotations},
                "spec": spec,
            },
        },
    })
}

/// The [`TEMPLATE_HASH`] of a Deployment's `spec`, when it has one (an M1 Deployment has none).
pub fn hash_of(spec: &Value) -> Option<&str> {
    spec["template"]["metadata"]["annotations"][TEMPLATE_HASH].as_str()
}

/// What a worker's pod with these `annotations` and this pod `spec` is made from; `None` when it is
/// from before #2996, or no worker's.
pub fn settings_in(annotations: &Value, spec: &Value) -> Option<AppliedSettings> {
    let hash = annotations[SETTINGS_HASH].as_str()?;
    let containers = spec["containers"].as_array()?;
    let daemon = containers.iter().find(|c| c["name"] == "daemon")?;
    let limit = |key: &str| daemon["resources"]["limits"][key].as_str();
    let memory = memory_bytes(limit("memory")?)?;
    let request = daemon["resources"]["requests"]["memory"].as_str();
    let cpu = parse_cpu_milli(limit("cpu")?)?;
    let cpu_request = daemon["resources"]["requests"]["cpu"].as_str();
    // The API server may write a quantity another way than it got it.
    Some(AppliedSettings::from(&PodValues {
        memory_bytes: memory,
        // Without one the cluster takes the limit.
        memory_request_bytes: request.map_or(Some(memory), memory_bytes)?,
        cpu_milli: cpu,
        cpu_request_milli: cpu_request.map_or(Some(cpu), parse_cpu_milli)?,
        settings_hash: hash.to_owned(),
        source_hash: String::new(),
        file: WorkerFile::default(),
    }))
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
                patch.insert(
                    key.clone(),
                    merge_patch(old.get(key).unwrap_or(&Value::Null), value),
                );
            }
            Value::Object(patch)
        }
        _ => new.clone(),
    }
}

/// The patch that replaces the pod template of a Deployment whose `spec` is `old_spec` with the
/// one of `deployment` (a [`deployment`]), and its strategy, leaving its replicas and selector.
pub fn template_patch(old_spec: &Value, deployment: &Value) -> Value {
    let part = |key: &str| merge_patch(&old_spec[key], &deployment["spec"][key]);
    json!({"spec": {"strategy": part("strategy"), "template": part("template")}})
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
        let d = deployment(&pod(), "micold-d1", 1, "abc", None);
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
            deployment(&pod(), "micold-d1", 0, "abc", None)["spec"]["replicas"],
            0
        );
        assert_eq!(hash_of(&d["spec"]), Some("abc"));
        assert_eq!(hash_of(&json!({"template": {}})), None);
    }

    fn values() -> PodValues {
        PodValues {
            memory_bytes: 8 << 30,
            memory_request_bytes: 8 << 30,
            cpu_milli: 4000,
            cpu_request_milli: 4000,
            settings_hash: "settings".into(),
            source_hash: "source".into(),
            file: WorkerFile::default(),
        }
    }

    /// #2996 R2, R3: a worker's pod waits at the gate and says what it is made from; its Deployment
    /// does not wait for a pod that stays `Terminating`. A coordinator's is as it was.
    #[test]
    fn a_workers_pod_waits_at_the_gate_and_carries_both_hashes() {
        let d = deployment(&pod(), "micold-d1", 1, "abc", Some(&values()));
        assert_eq!(
            d["spec"]["strategy"],
            json!({"type": "RollingUpdate", "rollingUpdate": {"maxSurge": 0, "maxUnavailable": 1}})
        );
        let template = &d["spec"]["template"];
        assert_eq!(
            template["metadata"]["annotations"],
            json!({"micold.dev/template-hash": "abc",
                "micold.dev/worker-settings-hash": "settings",
                "micold.dev/worker-settings-source": "source"})
        );
        assert_eq!(
            template["spec"]["schedulingGates"],
            json!([{"name": "micold.dev/worker-settings"}])
        );
        let mut without = template["spec"].clone();
        without.as_object_mut().unwrap().remove("schedulingGates");
        assert_eq!(without, pod()["spec"]);

        let coordinator = deployment(&pod(), "micold-d1", 1, "abc", None);
        assert_eq!(coordinator["spec"]["strategy"], json!({"type": "Recreate"}));
        assert_eq!(coordinator["spec"]["template"]["spec"], pod()["spec"]);
    }

    /// The Deployment of a worker from before #2996 gets the strategy with its new pod template.
    #[test]
    fn the_template_patch_carries_the_strategy() {
        let old = deployment(&pod(), "micold-d1", 1, "old", None);
        let new = deployment(&pod(), "micold-d1", 1, "new", Some(&values()));
        let patch = template_patch(&old["spec"], &new);
        assert_eq!(patch["spec"]["strategy"], new["spec"]["strategy"]);
        let gates = &patch["spec"]["template"]["spec"]["schedulingGates"];
        assert_eq!(gates[0]["name"], SETTINGS_GATE, "a key the old pod lacks");
        let back = template_patch(&new["spec"], &old);
        assert_eq!(
            back["spec"]["strategy"],
            json!({"type": "Recreate", "rollingUpdate": null})
        );
    }

    #[test]
    fn what_a_pod_is_made_from_is_read_back_from_it() {
        let spec = json!({"containers": [{"name": "daemon",
            "resources": {"limits": {"cpu": "4", "memory": "8Gi"}}}]});
        let annotations = json!({"micold.dev/worker-settings-hash": "settings"});
        assert_eq!(
            settings_in(&annotations, &spec),
            Some(AppliedSettings::from(&values()))
        );
        assert_eq!(settings_in(&json!({}), &spec), None);
        assert_eq!(settings_in(&Value::Null, &Value::Null), None);
    }

    /// #3110: the request is told only when it is another one than the limit.
    #[test]
    fn both_memory_values_are_read_back_from_a_pod() {
        let annotations = json!({"micold.dev/worker-settings-hash": "settings"});
        let of = |resources: Value| {
            let spec = json!({"containers": [{"name": "daemon", "resources": resources}]});
            settings_in(&annotations, &spec).unwrap()
        };
        let apart = of(json!({"requests": {"cpu": "4", "memory": "2Gi"},
            "limits": {"cpu": "4", "memory": "8Gi"}}));
        let lower = PodValues {
            memory_request_bytes: 2 << 30,
            ..values()
        };
        assert_eq!(apart, AppliedSettings::from(&lower));
        let two = (2_u64 << 30).to_string();
        assert_eq!(apart.memory_request.as_deref(), Some(two.as_str()));
        assert_eq!(apart.memory, (8_u64 << 30).to_string());
        assert_eq!(json!(apart)["memoryRequest"], json!(two));
        let equal = of(json!({"requests": {"cpu": "4", "memory": "8192Mi"},
            "limits": {"cpu": "4", "memory": "8Gi"}}));
        assert_eq!(equal, AppliedSettings::from(&values()));
        assert!(json!(equal).get("memoryRequest").is_none(), "{equal:?}");
    }

    /// #3143: the processor request is told only when it is another one than the limit.
    #[test]
    fn both_processor_values_are_read_back_from_a_pod() {
        let annotations = json!({"micold.dev/worker-settings-hash": "settings"});
        let spec = json!({"containers": [{"name": "daemon", "resources":
            {"requests": {"cpu": "1"}, "limits": {"cpu": "4", "memory": "8Gi"}}}]});
        let apart = settings_in(&annotations, &spec).unwrap();
        let lower = PodValues {
            cpu_request_milli: 1000,
            ..values()
        };
        assert_eq!(apart, AppliedSettings::from(&lower));
        assert_eq!(apart.cpu, "4000m");
        assert_eq!(json!(apart)["cpuRequest"], "1000m");
        let equal = AppliedSettings::from(&values());
        assert!(json!(equal).get("cpuRequest").is_none(), "{equal:?}");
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
        let limit = settings(|t| {
            t["roles"]["coordinator"]["memory"] = json!({"requests": "256Mi", "limits": "1Gi"});
        });
        for other in [
            template_hash(&limit, &[]),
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
        let old = deployment(&with_init, "micold-d1", 1, "old", None);
        let mut plain = pod();
        plain["spec"]["containers"] = json!([{"name": "daemon", "image": "b"}]);
        let new = deployment(&plain, "micold-d1", 1, "new", None);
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
