//! A [`Cluster`] in memory for the pod provisioner's tests (#1957, T030): it keeps what was
//! created, can refuse a create and reports a scripted pod status. It also plays the Deployment
//! controller (#2794): before every call, each Deployment has `spec.replicas` pods named
//! `<deployment>-rs-<n>` (made and deleted without a call of their own) and a status that counts
//! them. A pod with a scheduling gate waits, on no node, until a patch takes the gate away (#2996).
//! A claim a pod uses is only marked deleted, and goes once none does (`pvc-protection`).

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
    lingers_until: Option<u64>,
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

    /// From now on a pod on a node stays `Terminating` when it is deleted, as on a lost node; it had
    /// to be gone by `gone_by` (Unix seconds).
    pub fn pods_linger(&self, gone_by: u64) {
        self.inner.lock().unwrap().lingers_until = Some(gone_by);
    }

    /// The pod `name` reports `status` from now on.
    pub fn set_status_of(&self, name: &str, status: Value) {
        let mut inner = self.inner.lock().unwrap();
        let key = (ObjectKind::Pod, name.to_owned());
        if let Some((view, _)) = inner.objects.get_mut(&key) {
            view.status = status;
        }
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

    /// [`Self::seed`] an object older than all others.
    pub fn seed_older(&self, kind: ObjectKind, name: &str, labels: &[(&str, &str)]) {
        self.seed(kind, name, labels);
        let mut inner = self.inner.lock().unwrap();
        if let Some((view, _)) = inner.objects.get_mut(&(kind, name.to_owned())) {
            view.created = MADE_FROM;
        }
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
            created: MADE_FROM + inner.next_uid,
            status,
            ..ObjectView::default()
        }
    }

    /// Put the pod on a node, unless a gate or the scripted status keeps it from one.
    fn schedule(pod_status: Option<&Value>, view: &mut ObjectView, body: &mut Value) {
        let gates = body["spec"]["schedulingGates"].as_array();
        if gates.is_some_and(|gates| !gates.is_empty()) {
            view.status = json!({"phase": "Pending", "conditions": [{
                "type": "PodScheduled", "status": "False", "reason": "SchedulingGated",
                "message": "Scheduling is blocked due to non-empty scheduling gates"}]});
        } else {
            let running = || json!({"phase": "Running"});
            view.status = pod_status.cloned().unwrap_or_else(running);
            let conditions = view.status["conditions"].as_array().into_iter().flatten();
            let refused = |c: &Value| c["type"] == "PodScheduled" && c["status"] == "False";
            if !conditions.into_iter().any(refused) {
                body["spec"]["nodeName"] = json!("node-1");
            }
        }
        view.spec = body["spec"].clone();
    }

    /// Delete the pod `key`: at once, or only marked where pods linger and it is on a node.
    fn remove_pod(inner: &mut Inner, key: &(ObjectKind, String)) {
        let until = inner.lingers_until;
        match (until, inner.objects.get_mut(key)) {
            (Some(until), Some((view, _))) if view.spec["nodeName"].is_string() => {
                view.deleting = true;
                view.gone_by = Some(until);
            }
            _ => {
                inner.objects.remove(key);
            }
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
            let annotations = &template["metadata"]["annotations"];
            let of_it = |b: &Value| {
                b["madeFrom"] == template["spec"] && b["metadata"]["annotations"] == *annotations
            };
            let owned = |inner: &Inner, chosen: &dyn Fn(&ObjectView, &Value) -> bool| {
                let all = inner.objects.iter();
                all.filter(|((k, _), (v, b))| {
                    *k == ObjectKind::Pod && owner_of(b).as_deref() == Some(&name) && chosen(v, b)
                })
                .map(|((_, n), _)| n.clone())
                .collect::<Vec<String>>()
            };
            // Both strategies let a pod of an older template go first; only `Recreate` then waits
            // until it is gone.
            // A pod that has ended stays listed and is counted by nobody.
            let active = |v: &ObjectView| {
                let ended = matches!(v.status["phase"].as_str(), Some("Failed" | "Succeeded"));
                !v.deleting && !ended
            };
            for outdated in owned(inner, &|v, b| active(v) && !of_it(b)) {
                Self::remove_pod(inner, &(ObjectKind::Pod, outdated));
            }
            let recreate = body["spec"]["strategy"]["type"] == "Recreate";
            let holds = |v: &ObjectView, b: &Value| !of_it(b) && (v.deleting || active(v));
            let held = recreate && !owned(inner, &holds).is_empty();
            let mut pods = owned(inner, &|v, _| active(v));
            while pods.len() > want {
                let gone = pods.pop().unwrap_or_default();
                Self::remove_pod(inner, &(ObjectKind::Pod, gone));
            }
            while pods.len() < want && inner.pod_refused.is_none() && !held {
                let pod_name = format!("{name}-rs-{}", inner.next_uid + 1);
                let mut pod_body = json!({
                    "apiVersion": "v1", "kind": "Pod",
                    "metadata": {"name": pod_name, "labels": template["metadata"]["labels"],
                        "annotations": annotations,
                        "ownerReferences": [{"kind": "ReplicaSet", "name": format!("{name}-rs")}]},
                    "spec": template["spec"],
                    "madeFrom": template["spec"],
                });
                let mut view = Self::view(inner, &pod_name, labels_of(&pod_body), Value::Null);
                view.annotations = texts_of(annotations);
                Self::schedule(inner.pod_status.as_ref(), &mut view, &mut pod_body);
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

/// When the first object was made, Unix seconds; each later one a second after it.
const MADE_FROM: u64 = 1_600_000_000;

fn labels_of(body: &Value) -> BTreeMap<String, String> {
    texts_of(&body["metadata"]["labels"])
}

fn texts_of(map: &Value) -> BTreeMap<String, String> {
    map.as_object()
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
                Some(_) if kind == ObjectKind::Pod => {
                    Self::remove_pod(&mut inner, &key);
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
            let pod_status = inner.pod_status.clone();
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
            if kind == ObjectKind::Pod && !view.spec["nodeName"].is_string() {
                Self::schedule(pod_status.as_ref(), view, body);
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
