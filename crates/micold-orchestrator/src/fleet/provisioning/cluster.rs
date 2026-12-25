//! The port the pod provisioner talks to the cluster through (#1957, research D6): create, get,
//! patch, delete and list-by-label on pods, volume claims, Secrets and (the listener's, #2794)
//! Deployments in the one sessions namespace.
//! `cluster_rest.rs` is the production adapter, `fake_cluster.rs` the test double.

use std::collections::BTreeMap;

use futures_util::future::BoxFuture;
use serde_json::Value;

/// What the orchestrator may touch (FR-018).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectKind {
    /// A pod.
    Pod,
    /// A persistent volume claim.
    Pvc,
    /// A Secret.
    Secret,
    /// A Deployment (`apps/v1`), the listener's workload of an instance (#2794).
    Deployment,
}

impl ObjectKind {
    /// The resource's plural, as the API and the Role name it.
    pub fn plural(self) -> &'static str {
        match self {
            Self::Pod => "pods",
            Self::Pvc => "persistentvolumeclaims",
            Self::Secret => "secrets",
            Self::Deployment => "deployments",
        }
    }

    /// The API path of the resource's group and version.
    pub fn api(self) -> &'static str {
        match self {
            Self::Deployment => "apis/apps/v1",
            Self::Pod | Self::Pvc | Self::Secret => "api/v1",
        }
    }

    /// The word the ledger records.
    pub fn ledger_name(self) -> &'static str {
        match self {
            Self::Pod => "pod",
            Self::Pvc => "pvc",
            Self::Secret => "secret",
            Self::Deployment => "deployment",
        }
    }

    /// The kind a ledger word names.
    pub fn from_ledger(word: &str) -> Option<Self> {
        [Self::Pod, Self::Pvc, Self::Secret, Self::Deployment]
            .into_iter()
            .find(|k| k.ledger_name() == word)
    }
}

/// What the cluster says about one object: never its data.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ObjectView {
    /// Its name.
    pub name: String,
    /// Its UID.
    pub uid: String,
    /// Its labels.
    pub labels: BTreeMap<String, String>,
    /// Its annotations.
    pub annotations: BTreeMap<String, String>,
    /// When it was made, Unix seconds.
    pub created: u64,
    /// Its `status`, as the cluster reports it (`null` when it has none).
    pub status: Value,
    /// Its `metadata.generation`, when the kind has one.
    pub generation: Option<i64>,
    /// Its `spec.replicas`, for a workload.
    pub replicas: Option<i64>,
    /// Its `spec` (`null` when it has none; a Secret's data is never here).
    pub spec: Value,
    /// Whether `metadata.deletionTimestamp` is set: a claim a pod still uses stays, `Terminating`.
    pub deleting: bool,
    /// When it has to be gone, Unix seconds: that timestamp, which has a pod's grace period in it.
    pub gone_by: Option<u64>,
}

/// Why a cluster call failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClusterError {
    /// The ServiceAccount may not do this.
    Forbidden {
        /// The verb.
        verb: String,
        /// The resource.
        resource: String,
    },
    /// A quota refused it.
    Quota(String),
    /// An object of that name exists.
    AlreadyExists,
    /// The object does not exist.
    NotFound,
    /// The cluster refused the object as invalid (named storage class, size, ...).
    Invalid(String),
    /// The cluster could not be reached or answered something else.
    Other(String),
}

/// The cluster, bound to the one sessions namespace by its adapter.
pub trait Cluster: Send + Sync {
    /// Create `body`.
    fn create<'a>(
        &'a self,
        kind: ObjectKind,
        body: &'a Value,
    ) -> BoxFuture<'a, Result<ObjectView, ClusterError>>;
    /// The object, or `None` when there is none.
    fn get<'a>(
        &'a self,
        kind: ObjectKind,
        name: &'a str,
    ) -> BoxFuture<'a, Result<Option<ObjectView>, ClusterError>>;
    /// Merge `patch` (a JSON merge patch, RFC 7386) into the object; `NotFound` when absent.
    fn patch<'a>(
        &'a self,
        kind: ObjectKind,
        name: &'a str,
        patch: &'a Value,
    ) -> BoxFuture<'a, Result<ObjectView, ClusterError>>;
    /// Delete the object, only when its UID is `uid` when given. A missing object is `Ok`.
    fn delete<'a>(
        &'a self,
        kind: ObjectKind,
        name: &'a str,
        uid: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), ClusterError>>;
    /// The objects matching `selector` (`a=b,c=d`).
    fn list<'a>(
        &'a self,
        kind: ObjectKind,
        selector: &'a str,
    ) -> BoxFuture<'a, Result<Vec<ObjectView>, ClusterError>>;
}
