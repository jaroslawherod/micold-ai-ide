//! The `Edge` controller (#2051, FR-005, research R6): lists the `Edge` resources of the
//! orchestrator's own namespace, tells [`EdgeRegistry`] which exist, and writes the registry's view
//! back as each resource's `status` with server-side apply under the field manager
//! `micold-orchestrator`. Nobody else writes status: a foreign value is overwritten at the next pass.
//! Started only with `--edge-controller`, so a control site without the chart's role never calls
//! the Kubernetes API (Principle IV).

use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use micold_core::fleet::edge::crd::{EdgeStatus, Phase, GROUP, KIND, PLURAL, VERSION};
use micold_core::fleet::edge::EdgeName;

use super::edge_registry::{EdgeRegistry, EdgeState};

/// The field manager of every status write.
pub const FIELD_MANAGER: &str = "micold-orchestrator";
/// `lastSeen` is written at most this often while nothing else changes.
pub const LAST_SEEN_EVERY: u64 = 15;
/// How often the resources are listed when nothing woke the controller.
const RESYNC: Duration = Duration::from_secs(5);

/// One `Edge` resource as the controller reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeObject {
    /// `metadata.name`.
    pub name: EdgeName,
    /// `metadata.generation`.
    pub generation: Option<i64>,
    /// `status` as found; none when absent or not ours to read.
    pub status: Option<EdgeStatus>,
}

/// The Kubernetes API as the controller uses it; tests supply an in-memory one.
pub trait EdgeApi: Send + Sync {
    /// The `Edge` resources of the namespace.
    fn list(&self) -> BoxFuture<'_, Result<Vec<EdgeObject>, String>>;
    /// Apply `status` to the `Edge` `name`, forcing the field manager's ownership.
    fn apply_status<'a>(
        &'a self,
        name: &'a EdgeName,
        status: &'a EdgeStatus,
    ) -> BoxFuture<'a, Result<(), String>>;
}

/// Unix seconds as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn rfc3339(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil date from the day count (Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3_600,
        rem % 3_600 / 60,
        rem % 60
    )
}

/// The inverse of [`rfc3339`]; none for any other shape.
pub fn parse_rfc3339(text: &str) -> Option<u64> {
    let b = text.as_bytes();
    if b.len() != 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[19] != b'Z' {
        return None;
    }
    let num = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (h, m, s) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || h > 23 || m > 59 || s > 60 {
        return None;
    }
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86_400 + h * 3_600 + m * 60 + s).ok()
}

fn desired(state: &EdgeState, generation: Option<i64>) -> EdgeStatus {
    EdgeStatus {
        phase: if state.online {
            Phase::Online
        } else {
            Phase::Offline
        },
        last_seen: state.last_seen.map(rfc3339),
        reason: (!state.online).then_some(state.reason),
        observed_generation: generation,
    }
}

/// Whether `found` is already what `want` says, `lastSeen` aside, which may lag by up to
/// [`LAST_SEEN_EVERY`] seconds.
fn up_to_date(found: &EdgeStatus, want: &EdgeStatus) -> bool {
    let mut same = found.clone();
    same.last_seen = want.last_seen.clone();
    if same != *want {
        return false;
    }
    match (&found.last_seen, &want.last_seen) {
        (a, b) if a == b => true,
        (Some(old), Some(new)) => matches!(
            (parse_rfc3339(old), parse_rfc3339(new)),
            (Some(old), Some(new)) if new.saturating_sub(old) < LAST_SEEN_EVERY
        ),
        _ => false,
    }
}

/// One pass: sync the registry's known edges with the resources, then write every status that is
/// not what the registry says. Returns how many were written.
pub async fn reconcile(api: &dyn EdgeApi, registry: &EdgeRegistry) -> Result<usize, String> {
    let objects = api.list().await?;
    let names: Vec<EdgeName> = objects.iter().map(|o| o.name.clone()).collect();
    registry.set_known(&names);
    let view = registry.view();
    let mut written = 0;
    let known = objects.iter().filter_map(|object| {
        let (_, state) = view.iter().find(|(name, _)| *name == object.name)?;
        Some((object, state))
    });
    for (object, state) in known {
        let want = desired(state, object.generation);
        if object
            .status
            .as_ref()
            .is_some_and(|found| up_to_date(found, &want))
        {
            continue;
        }
        match api.apply_status(&object.name, &want).await {
            Ok(()) => written += 1,
            Err(error) => tracing::warn!(edge = %object.name, %error, "edge status not written"),
        }
    }
    Ok(written)
}

/// Reconcile until the process ends: on every registry change and every few seconds.
pub async fn run(api: Arc<dyn EdgeApi>, registry: Arc<EdgeRegistry>) {
    let mut changed = registry.subscribe();
    let mut every = tokio::time::interval(RESYNC);
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        if let Err(error) = reconcile(api.as_ref(), &registry).await {
            tracing::warn!(%error, "edge resources not listed");
        }
        tokio::select! {
            _ = every.tick() => {}
            _ = changed.changed() => {
                // A burst of link events is one pass.
                tokio::time::sleep(Duration::from_millis(200)).await;
                changed.mark_unchanged();
            }
        }
    }
}

/// The in-cluster API over `kube`.
pub struct KubeEdges {
    api: kube::Api<kube::api::DynamicObject>,
}

impl KubeEdges {
    /// Build the client from the pod's service account, for the namespace it runs in (the Kubernetes API, not a daemon: FR-008 scans for `connect`).
    pub async fn in_cluster() -> Result<Self, String> {
        let client = kube::Client::try_default()
            .await
            .map_err(|e| format!("no Kubernetes API: {e}"))?;
        let namespace = std::env::var("MICOLD_EDGE_NAMESPACE")
            .ok()
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| client.default_namespace().to_owned());
        Ok(Self::with_client(client, &namespace))
    }

    /// The API over an already-built `client`, for `namespace`.
    pub fn with_client(client: kube::Client, namespace: &str) -> Self {
        let gvk = kube::api::GroupVersionKind::gvk(GROUP, VERSION, KIND);
        let resource = kube::api::ApiResource::from_gvk_with_plural(&gvk, PLURAL);
        Self {
            api: kube::Api::namespaced_with(client, namespace, &resource),
        }
    }
}

impl EdgeApi for KubeEdges {
    fn list(&self) -> BoxFuture<'_, Result<Vec<EdgeObject>, String>> {
        Box::pin(async move {
            let list = self
                .api
                .list(&kube::api::ListParams::default())
                .await
                .map_err(|e| e.to_string())?;
            Ok(list
                .items
                .into_iter()
                .filter_map(|object| {
                    let name = object.metadata.name.as_deref()?.parse().ok()?;
                    let status = object
                        .data
                        .get("status")
                        .and_then(|s| serde_json::from_value(s.clone()).ok());
                    Some(EdgeObject {
                        name,
                        generation: object.metadata.generation,
                        status,
                    })
                })
                .collect())
        })
    }

    fn apply_status<'a>(
        &'a self,
        name: &'a EdgeName,
        status: &'a EdgeStatus,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let body = serde_json::json!({
                "apiVersion": format!("{GROUP}/{VERSION}"),
                "kind": KIND,
                "status": status,
            });
            let params = kube::api::PatchParams::apply(FIELD_MANAGER).force();
            self.api
                .patch_status(name.as_str(), &params, &kube::api::Patch::Apply(&body))
                .await
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
    }
}

/// Start the controller against the cluster this process runs in.
pub async fn start_in_cluster(registry: Arc<EdgeRegistry>) -> Result<(), String> {
    let api: Arc<dyn EdgeApi> = Arc::new(KubeEdges::in_cluster().await?);
    tokio::spawn(run(api, registry));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use micold_core::fleet::edge::crd::Reason;

    #[test]
    fn rfc3339_round_trips_and_matches_known_instants() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_781_000_000), "2026-06-09T10:13:20Z");
        for secs in [0, 59, 86_399, 951_782_400, 1_781_000_000, 4_102_444_799] {
            assert_eq!(parse_rfc3339(&rfc3339(secs)), Some(secs));
        }
        assert_eq!(parse_rfc3339("yesterday"), None);
    }

    #[test]
    fn a_status_is_current_within_the_last_seen_window_only() {
        let online = |secs| EdgeStatus {
            phase: Phase::Online,
            last_seen: Some(rfc3339(secs)),
            reason: None,
            observed_generation: Some(1),
        };
        assert!(up_to_date(&online(100), &online(114)));
        assert!(!up_to_date(&online(100), &online(115)));
        let mut offline = online(100);
        offline.phase = Phase::Offline;
        offline.reason = Some(Reason::LinkClosed);
        assert!(!up_to_date(&online(100), &offline));
    }
}
