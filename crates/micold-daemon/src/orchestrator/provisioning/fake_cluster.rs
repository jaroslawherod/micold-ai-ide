//! A [`Cluster`] in memory for the pod provisioner's tests (#1957, T030): it keeps what was
//! created, can refuse a create and reports a scripted pod status.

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

    /// Names of the objects of `kind` that exist.
    pub fn names(&self, kind: ObjectKind) -> Vec<String> {
        let inner = self.inner.lock().unwrap();
        inner
            .objects
            .keys()
            .filter(|(k, _)| *k == kind)
            .map(|(_, n)| n.clone())
            .collect()
    }

    /// The body `name` was created with.
    pub fn body(&self, kind: ObjectKind, name: &str) -> Option<Value> {
        self.inner
            .lock()
            .unwrap()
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
            let labels = body["metadata"]["labels"]
                .as_object()
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                        .collect()
                })
                .unwrap_or_default();
            let status = if kind == ObjectKind::Pod {
                inner
                    .pod_status
                    .clone()
                    .unwrap_or_else(|| json!({"phase": "Running"}))
            } else {
                Value::Null
            };
            let view = Self::view(&mut inner, &name, labels, status);
            inner
                .objects
                .insert((kind, name), (view.clone(), body.clone()));
            Ok(view)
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
            let key = (kind, name.to_owned());
            match inner.objects.get(&key) {
                None => Ok(()),
                Some((view, _)) if uid.is_some_and(|u| u != view.uid) => {
                    Err(ClusterError::Other("uid precondition failed".into()))
                }
                Some(_) => {
                    inner.objects.remove(&key);
                    Ok(())
                }
            }
        })
    }

    fn list<'a>(
        &'a self,
        kind: ObjectKind,
        selector: &'a str,
    ) -> BoxFuture<'a, Result<Vec<ObjectView>, ClusterError>> {
        Box::pin(async move {
            self.gate().await?;
            let inner = self.inner.lock().unwrap();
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
