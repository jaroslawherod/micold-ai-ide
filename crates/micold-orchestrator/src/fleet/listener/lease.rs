//! One reconciler at a time (FR-016, research D5): a `coordination.k8s.io` Lease, 15 s duration,
//! renewed every 5 s. A listener reconciles only while it holds the lease; a failed renew ends
//! its leadership. The orchestrator reads the same Lease as the listener's liveness (FR-019).

use std::sync::Mutex;

use futures_util::future::BoxFuture;

/// How long a lease holds without a renew, seconds.
pub const DURATION_SECS: u64 = 15;
/// How often the holder renews, seconds.
pub const RENEW_SECS: u64 = 5;

/// A Lease's holder and last renew, with the version a write must match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaseRecord {
    /// `spec.holderIdentity`.
    pub holder: String,
    /// `spec.renewTime`, unix seconds.
    pub renewed_secs: u64,
    /// `metadata.resourceVersion`; `None` for a Lease not yet created.
    pub version: Option<String>,
}

/// Read and conditionally write the one Lease.
pub trait LeaseApi: Send + Sync {
    /// The Lease, when it exists.
    fn get(&self) -> BoxFuture<'_, Result<Option<LeaseRecord>, String>>;
    /// Write `record`, refused when the stored version is not `record.version`.
    fn put<'a>(&'a self, record: &'a LeaseRecord) -> BoxFuture<'a, Result<(), String>>;
}

/// Whether `identity` holds the lease after trying to take or renew it at `now_secs`.
pub async fn try_lead(api: &dyn LeaseApi, identity: &str, now_secs: u64) -> bool {
    let Ok(current) = api.get().await else {
        return false;
    };
    let free = match &current {
        None => true,
        Some(r) => r.holder == identity || now_secs >= r.renewed_secs + DURATION_SECS,
    };
    if !free {
        return false;
    }
    let record = LeaseRecord {
        holder: identity.to_owned(),
        renewed_secs: now_secs,
        version: current.and_then(|r| r.version),
    };
    api.put(&record).await.is_ok()
}

/// An in-memory Lease with the API server's version check.
#[derive(Default)]
pub struct MemoryLease {
    state: Mutex<Option<(LeaseRecord, u64)>>,
}

impl MemoryLease {
    /// The current holder.
    pub fn holder(&self) -> Option<String> {
        self.state
            .lock()
            .unwrap()
            .as_ref()
            .map(|(r, _)| r.holder.clone())
    }
}

impl LeaseApi for MemoryLease {
    fn get(&self) -> BoxFuture<'_, Result<Option<LeaseRecord>, String>> {
        let got = self
            .state
            .lock()
            .unwrap()
            .as_ref()
            .map(|(r, v)| LeaseRecord {
                version: Some(v.to_string()),
                ..r.clone()
            });
        Box::pin(async move { Ok(got) })
    }

    fn put<'a>(&'a self, record: &'a LeaseRecord) -> BoxFuture<'a, Result<(), String>> {
        let mut state = self.state.lock().unwrap();
        let stored = state.as_ref().map(|(_, v)| v.to_string());
        let done = if stored == record.version {
            let next = state.as_ref().map_or(1, |(_, v)| v + 1);
            *state = Some((record.clone(), next));
            Ok(())
        } else {
            Err("conflict".to_owned())
        };
        Box::pin(async move { done })
    }
}

/// The Lease `name` in the namespace, over `kube`.
pub struct KubeLease {
    api: kube::Api<k8s_openapi::api::coordination::v1::Lease>,
    name: String,
}

impl KubeLease {
    /// The Lease `name` over `client` in `namespace`.
    pub fn new(client: kube::Client, namespace: &str, name: &str) -> Self {
        Self {
            api: kube::Api::namespaced(client, namespace),
            name: name.to_owned(),
        }
    }
}

fn micro_time(secs: u64) -> k8s_openapi::apimachinery::pkg::apis::meta::v1::MicroTime {
    let at = k8s_openapi::jiff::Timestamp::from_second(secs as i64).unwrap_or_default();
    k8s_openapi::apimachinery::pkg::apis::meta::v1::MicroTime(at)
}

impl LeaseApi for KubeLease {
    fn get(&self) -> BoxFuture<'_, Result<Option<LeaseRecord>, String>> {
        Box::pin(async move {
            let lease = self
                .api
                .get_opt(&self.name)
                .await
                .map_err(|e| e.to_string())?;
            Ok(lease.map(|l| {
                let spec = l.spec.unwrap_or_default();
                let renewed_secs = spec.renew_time.map_or(0, |t| t.0.as_second().max(0) as u64);
                LeaseRecord {
                    holder: spec.holder_identity.unwrap_or_default(),
                    renewed_secs,
                    version: l.metadata.resource_version,
                }
            }))
        })
    }

    fn put<'a>(&'a self, record: &'a LeaseRecord) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            use k8s_openapi::api::coordination::v1::{Lease, LeaseSpec};
            let lease = Lease {
                metadata: kube::api::ObjectMeta {
                    name: Some(self.name.clone()),
                    resource_version: record.version.clone(),
                    ..Default::default()
                },
                spec: Some(LeaseSpec {
                    holder_identity: Some(record.holder.clone()),
                    lease_duration_seconds: Some(DURATION_SECS as i32),
                    renew_time: Some(micro_time(record.renewed_secs)),
                    ..Default::default()
                }),
            };
            let params = kube::api::PostParams::default();
            let done = if record.version.is_some() {
                self.api.replace(&self.name, &params, &lease).await
            } else {
                self.api.create(&params, &lease).await
            };
            done.map(|_| ()).map_err(|e| e.to_string())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn one_holder_until_it_stops_renewing() {
        let lease = MemoryLease::default();
        assert!(try_lead(&lease, "a", 100).await);
        assert!(!try_lead(&lease, "b", 105).await);
        assert!(try_lead(&lease, "a", 110).await);
        assert!(!try_lead(&lease, "b", 124).await);
        assert!(try_lead(&lease, "b", 125).await);
        assert_eq!(lease.holder().as_deref(), Some("b"));
        assert!(!try_lead(&lease, "a", 126).await);
    }

    #[tokio::test]
    async fn a_stale_version_loses_the_race() {
        let lease = MemoryLease::default();
        let stale = LeaseRecord {
            holder: "b".into(),
            renewed_secs: 1,
            version: None,
        };
        assert!(try_lead(&lease, "a", 1).await);
        assert!(lease.put(&stale).await.is_err());
    }
}
