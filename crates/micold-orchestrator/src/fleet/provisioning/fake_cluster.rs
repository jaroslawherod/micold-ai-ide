//! A [`Cluster`] in memory for the pod provisioner's tests (#1957, T030): it keeps what was
//! created, can refuse a create and reports a scripted pod status. It also plays the Deployment
//! controller (#2794): before every call, each Deployment has `spec.replicas` pods named
//! `<deployment>-rs-<n>` (made and deleted without a call of their own) and a status that counts
//! them. A claim a pod uses is only marked deleted, and goes once none does (`pvc-protection`).

use std::collections::BTreeMap;
use std::sync::Mutex;

use futures_util::future::BoxFuture;
use serde_json::{json, Value};

use super::cluster::{Cluster, ClusterError, ObjectKind, ObjectView};

#[derive(Default)]
struct Inner {
    objects: BTreeMap<(ObjectKind, String), (ObjectView, Value)>,
    refuse: BTreeMap<ObjectKind, ClusterError>,
    refuse_delete: Vec<String>,
    pod_status: Option<Value>,
    pod_refused: Option<String>,
    calls: Vec<String>,
    next_uid: u64,
    down: bool,
    delay: std::time::Duration,
}

/// An in-memory cluster.
#[derive(Default)]
pub struct FakeCluster {
    inner: Mutex<Inner>,
}

impl FakeCluster {
    /// An empty cluster whose pods run.
    pub fn new() -> Self {
        Self::default()
    }

    /// The next create of `kind` fails with `error`.
    pub fn refuse_create(&self, kind: ObjectKind, error: ClusterError) {
        self.inner.lock().unwrap().refuse.insert(kind, error);
    }

    /// Deleting `name` fails.
    pub fn refuse_delete(&self, name: &str) {
        self.inner
            .lock()
            .unwrap()
            .refuse_delete
            .push(name.to_owned());
    }

    /// The `status` a created pod reports (default: running).
    pub fn set_pod_status(&self, status: Value) {
        self.inner.lock().unwrap().pod_status = Some(status);
    }

    /// No pod is made from now on: the ReplicaSet is refused with `message` (`None`: made again).
    pub fn refuse_pods(&self, message: Option<&str>) {
        self.inner.lock().unwrap().pod_refused = message.map(str::to_owned);
    }

    /// An object that exists before the orchestrator acts, with `labels`.
    pub fn seed(&self, kind: ObjectKind, name: &str, labels: &[(&str, &str)]) {
        let mut inner = self.inner.lock().unwrap();
        let view = Self::view(
            &mut inner,
            name,
            labels
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
            Value::Null,
        );
        inner
            .objects
            .insert((kind, name.to_owned()), (view, Value::Null));
    }

    /// `name` of `kind` is being deleted (`deletionTimestamp` set) but still there, as a pod in its
    /// termination grace period is.
    pub fn set_deleting(&self, kind: ObjectKind, name: &str) {
        let mut inner = self.inner.lock().unwrap();
        if let Some((view, _)) = inner.objects.get_mut(&(kind, name.to_owned())) {
            view.deleting = true;
        }
    }

    /// Names of the objects of `kind` that exist.
    pub fn names(&self, kind: ObjectKind) -> Vec<String> {
        let mut inner = self.inner.lock().unwrap();
        Self::converge(&mut inner);
        inner
            .objects
            .keys()
            .filter(|(k, _)| *k == kind)
            .map(|(_, n)| n.clone())
            .collect()
    }

    /// The body `name` was created with.
    pub fn body(&self, kind: ObjectKind, name: &str) -> Option<Value> {
        let mut inner = self.inner.lock().unwrap();
        Self::converge(&mut inner);
        inner
            .objects
            .get(&(kind, name.to_owned()))
            .map(|(_, b)| b.clone())
    }

    /// While `down`, every call fails as an unreachable cluster does.
    pub fn set_unreachable(&self, down: bool) {
        self.inner.lock().unwrap().down = down;
    }

    /// Every call takes `delay` first (the isolation probe's slow cluster).
    pub fn set_delay(&self, delay: std::time::Duration) {
        self.inner.lock().unwrap().delay = delay;
    }

    /// Wait the injected delay, then fail when the cluster is down.
    async fn gate(&self) -> Result<(), ClusterError> {
        let (down, delay) = {
            let inner = self.inner.lock().unwrap();
            (inner.down, inner.delay)
        };
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        if down {
            return Err(ClusterError::Other("the cluster is unreachable".into()));
        }
        Ok(())
    }

    /// The calls so far, `<verb> <resource> <name>`.
    pub fn calls(&self) -> Vec<String> {
        self.inner.lock().unwrap().calls.clone()
    }

    fn view(
        inner: &mut Inner,
        name: &str,
        labels: BTreeMap<String, String>,
        status: Value,
    ) -> ObjectView {
        inner.next_uid += 1;
        ObjectView {
            name: name.to_owned(),
            uid: format!("uid-{}", inner.next_uid),
            labels,
            status,
            generation: None,
            replicas: None,
            spec: Value::Null,
            deleting: false,
        }
    }

    /// Whether a pod uses the claim `name` (`kubernetes.io/pvc-protection` keeps it while one does).
    fn claim_in_use(inner: &Inner, name: &str) -> bool {
        inner.objects.iter().any(|((k, _), (_, body))| {
            *k == ObjectKind::Pod
                && body["spec"]["volumes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|v| v["persistentVolumeClaim"]["claimName"] == name)
        })
    }

    /// The Deployment controller's work: pods to match `spec.replicas`, orphans gone, status set.
    fn converge(inner: &mut Inner) {
        let deployments: Vec<(String, Value)> = inner
            .objects
            .iter()
            .filter(|((k, _), (_, body))| *k == ObjectKind::Deployment && body.is_object())
            .map(|((_, n), (_, body))| (n.clone(), body.clone()))
            .collect();
        let owner_of = |body: &Value| -> Option<String> {
            let owner = &body["metadata"]["ownerReferences"][0];
            (owner["kind"] == "ReplicaSet")
                .then(|| {
                    owner["name"]
                        .as_str()?
                        .strip_suffix("-rs")
                        .map(str::to_owned)
                })
                .flatten()
        };
        let orphans: Vec<(ObjectKind, String)> = inner
            .objects
            .iter()
            .filter(|((k, _), (_, body))| {
                *k == ObjectKind::Pod
                    && owner_of(body).is_some_and(|d| !deployments.iter().any(|(n, _)| *n == d))
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in orphans {
            inner.objects.remove(&key);
        }
        for (name, body) in deployments {
            let want = usize::try_from(body["spec"]["replicas"].as_i64().unwrap_or(1)).unwrap_or(0);
            let template = &body["spec"]["template"];
            // `Recreate`: a pod of an older template goes before the new one is made.
            let outdated: Vec<(ObjectKind, String)> = inner
                .objects
                .iter()
                .filter(|((k, _), (_, b))| {
                    *k == ObjectKind::Pod
                        && owner_of(b).as_deref() == Some(&name)
                        && (b["spec"] != template["spec"]
                            || b["metadata"]["annotations"] != template["metadata"]["annotations"])
                })
                .map(|(key, _)| key.clone())
                .collect();
            for key in outdated {
                inner.objects.remove(&key);
            }
            let mut pods: Vec<String> = inner
                .objects
                .iter()
                .filter(|((k, _), (_, b))| {
                    *k == ObjectKind::Pod && owner_of(b).as_deref() == Some(&name)
                })
                .map(|((_, n), _)| n.clone())
                .collect();
            while pods.len() > want {
                let gone = pods.pop().unwrap_or_default();
                inner.objects.remove(&(ObjectKind::Pod, gone));
            }
            while pods.len() < want && inner.pod_refused.is_none() {
                let pod_name = format!("{name}-rs-{}", inner.next_uid + 1);
                let pod_body = json!({
                    "apiVersion": "v1", "kind": "Pod",
                    "metadata": {"name": pod_name, "labels": template["metadata"]["labels"],
                        "annotations": template["metadata"]["annotations"],
                        "ownerReferences": [{"kind": "ReplicaSet", "name": format!("{name}-rs")}]},
                    "spec": template["spec"],
                });
                let status = inner
                    .pod_status
                    .clone()
                    .unwrap_or_else(|| json!({"phase": "Running"}));
                let mut view = Self::view(inner, &pod_name, labels_of(&pod_body), status);
                view.spec = pod_body["spec"].clone();
                inner
                    .objects
                    .insert((ObjectKind::Pod, pod_name.clone()), (view, pod_body));
                pods.push(pod_name);
            }
            let ready = pods
                .iter()
                .filter(|p| {
                    inner
                        .objects
                        .get(&(ObjectKind::Pod, (*p).clone()))
                        .is_some_and(|(v, _)| v.status["phase"] == "Running")
                })
                .count();
            let refused = inner.pod_refused.clone().filter(|_| pods.len() < want);
            if let Some((view, _)) = inner.objects.get_mut(&(ObjectKind::Deployment, name)) {
                view.status = json!({"observedGeneration": view.generation, "replicas": pods.len(),
                    "updatedReplicas": pods.len(), "readyReplicas": ready});
                if let Some(message) = refused {
                    view.status["conditions"] = json!([{"type": "ReplicaFailure",
                        "status": "True", "reason": "FailedCreate", "message": message}]);
                }
            }
        }
        // A deleted claim goes once no pod uses it.
        let released: Vec<(ObjectKind, String)> = inner
            .objects
            .iter()
            .filter(|((k, n), (v, _))| {
                *k == ObjectKind::Pvc && v.deleting && !Self::claim_in_use(inner, n)
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in released {
            inner.objects.remove(&key);
        }
    }
}

fn labels_of(body: &Value) -> BTreeMap<String, String> {
    body["metadata"]["labels"]
        .as_object()
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                .collect()
        })
        .unwrap_or_default()
}

/// `patch` merged into `target` (RFC 7386).
fn merge(target: &mut Value, patch: &Value) {
    let Some(fields) = patch.as_object() else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = json!({});
    }
    for (key, value) in fields {
        if value.is_null() {
            if let Some(map) = target.as_object_mut() {
                map.remove(key);
            }
        } else {
            merge(&mut target[key], value);
        }
    }
}

impl Cluster for FakeCluster {
    fn create<'a>(
        &'a self,
        kind: ObjectKind,
        body: &'a Value,
    ) -> BoxFuture<'a, Result<ObjectView, ClusterError>> {
        Box::pin(async move {
            self.gate().await?;
            let mut inner = self.inner.lock().unwrap();
            let name = body["metadata"]["name"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            inner.calls.push(format!("create {} {name}", kind.plural()));
            if let Some(error) = inner.refuse.remove(&kind) {
                return Err(error);
            }
            if inner.objects.contains_key(&(kind, name.clone())) {
                return Err(ClusterError::AlreadyExists);
            }
            let labels = labels_of(body);
            let status = if kind == ObjectKind::Pod {
                inner
                    .pod_status
                    .clone()
                    .unwrap_or_else(|| json!({"phase": "Running"}))
            } else {
                Value::Null
            };
            let mut view = Self::view(&mut inner, &name, labels, status);
            view.spec = body["spec"].clone();
            if kind == ObjectKind::Deployment {
                view.generation = Some(1);
                view.replicas = Some(body["spec"]["replicas"].as_i64().unwrap_or(1));
            }
            inner
                .objects
                .insert((kind, name.clone()), (view, body.clone()));
            Self::converge(&mut inner);
            Ok(inner.objects[&(kind, name)].0.clone())
        })
    }

    fn get<'a>(
        &'a self,
        kind: ObjectKind,
        name: &'a str,
    ) -> BoxFuture<'a, Result<Option<ObjectView>, ClusterError>> {
        Box::pin(async move {
            self.gate().await?;
            let mut inner = self.inner.lock().unwrap();
            Self::converge(&mut inner);
            inner.calls.push(format!("get {} {name}", kind.plural()));
            Ok(inner
                .objects
                .get(&(kind, name.to_owned()))
                .map(|(v, _)| v.clone()))
        })
    }

    fn delete<'a>(
        &'a self,
        kind: ObjectKind,
        name: &'a str,
        uid: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), ClusterError>> {
        Box::pin(async move {
            self.gate().await?;
            let mut inner = self.inner.lock().unwrap();
            inner.calls.push(format!("delete {} {name}", kind.plural()));
            if inner.refuse_delete.iter().any(|n| n == name) {
                return Err(ClusterError::Other("delete refused".into()));
            }
            Self::converge(&mut inner);
            let in_use = kind == ObjectKind::Pvc && Self::claim_in_use(&inner, name);
            let key = (kind, name.to_owned());
            match inner.objects.get_mut(&key) {
                None => Ok(()),
                Some((view, _)) if uid.is_some_and(|u| u != view.uid) => {
                    Err(ClusterError::Other("uid precondition failed".into()))
                }
                // `Terminating` until no pod uses it.
                Some((view, _)) if in_use => {
                    view.deleting = true;
                    Ok(())
                }
                Some(_) => {
                    inner.objects.remove(&key);
                    Ok(())
                }
            }
        })
    }

    fn patch<'a>(
        &'a self,
        kind: ObjectKind,
        name: &'a str,
        patch: &'a Value,
    ) -> BoxFuture<'a, Result<ObjectView, ClusterError>> {
        Box::pin(async move {
            self.gate().await?;
            let mut inner = self.inner.lock().unwrap();
            inner.calls.push(format!("patch {} {name}", kind.plural()));
            let key = (kind, name.to_owned());
            let (view, body) = inner.objects.get_mut(&key).ok_or(ClusterError::NotFound)?;
            let before = body["spec"].clone();
            merge(body, patch);
            view.labels = labels_of(body);
            view.spec = body["spec"].clone();
            if kind == ObjectKind::Deployment {
                if body["spec"] != before {
                    view.generation = Some(view.generation.unwrap_or(0) + 1);
                }
                view.replicas = Some(body["spec"]["replicas"].as_i64().unwrap_or(1));
            }
            Self::converge(&mut inner);
            Ok(inner.objects[&key].0.clone())
        })
    }

    fn list<'a>(
        &'a self,
        kind: ObjectKind,
        selector: &'a str,
    ) -> BoxFuture<'a, Result<Vec<ObjectView>, ClusterError>> {
        Box::pin(async move {
            self.gate().await?;
            let mut inner = self.inner.lock().unwrap();
            Self::converge(&mut inner);
            let wanted: Vec<(&str, &str)> = selector
                .split(',')
                .filter_map(|p| p.split_once('='))
                .collect();
            Ok(inner
                .objects
                .iter()
                .filter(|((k, _), _)| *k == kind)
                .map(|(_, (v, _))| v)
                .filter(|v| {
                    wanted
                        .iter()
                        .all(|(k, val)| v.labels.get(*k).map(String::as_str) == Some(*val))
                })
                .cloned()
                .collect())
        })
    }
}
