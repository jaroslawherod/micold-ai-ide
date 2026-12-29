//! What the drivers of coordinators' and of workers' pods both do with an instance (#2460, #2915
//! plan *Design* 3): insert its provisioned row, start and remove it, look at it, and revoke its
//! daemon. Everything is held weakly: the token service holds the hooks that hold this.

use std::future::Future;
use std::sync::{Arc, Weak};
use std::time::Duration;

use micold_core::access::enroll::EnrollmentService;
use micold_core::fleet::daemon_instance::spec::{settings_for, Role as InstanceRole};
use micold_core::fleet::provisioning::{KindSettings, ProvisionKind, ProvisionState};
use micold_core::platform::client_api::messages::DaemonStatus;

use super::coordinator_pods::InsertFailure;
use super::daemons::PodHost;
use super::worker_pods_store::Cluster;
use crate::coordination::service::CoordinationService;
use crate::fleet::provisioned_store::{Desired, Insert, MadeFor, ProvisionedRow};
use crate::fleet::provisioning::{
    CoordinatorTemplate as Template, ProvisioningService, Refusal, TargetState,
};

/// How many times a release asks again while a start task's start is still being taken.
const RELEASE_TRIES: u32 = 20;

/// Remove a provisioned row with `remove` (which cancels a start in flight on it first), asking
/// again while it is busy, at most [`RELEASE_TRIES`] times: whether the row is gone (review A M3
/// F3, F4). A row already gone is gone.
async fn released<F, Fut>(id: &str, mut remove: F) -> bool
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<Vec<String>, Refusal>>,
{
    for _ in 0..RELEASE_TRIES {
        match remove().await {
            Ok(left) => {
                if !left.is_empty() {
                    tracing::warn!(id, ?left, "coordinator pod released: left on the cluster");
                }
                return true;
            }
            Err(Refusal::Unknown) => return true,
            Err(refusal) => {
                tracing::info!(
                    id,
                    ?refusal,
                    "coordinator pod release: the instance is busy"
                );
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
    tracing::warn!(id, "coordinator pod: the instance could not be removed");
    false
}

/// Why a port could not act: the orchestrator is going away.
const GONE: &str = "the orchestrator is stopping";

/// An instance to insert.
pub(super) struct NewInstance {
    /// The id its daemon enrolls under.
    pub(super) id: String,
    /// Its name, unique per tenant.
    pub(super) name: String,
    /// For whom it is.
    pub(super) made_for: MadeFor,
    /// The user it is made for.
    pub(super) created_by: String,
}

/// The orchestrator as the drivers of pods use it.
pub(super) struct PodHands {
    coordination: Weak<CoordinationService>,
    directory: Weak<dyn PodHost>,
    provisioning: Weak<ProvisioningService>,
    /// Revokes the daemon id of an instance that is gone (#2460 US3.4); none without a CA.
    enrollment: Option<Weak<EnrollmentService>>,
    /// The template every instance is made from.
    pub(super) template: Template,
}

impl PodHands {
    /// The hands of `coordination` over `directory` and `provisioning`.
    pub(super) fn new(
        coordination: &Arc<CoordinationService>,
        directory: Weak<dyn PodHost>,
        provisioning: &Arc<ProvisioningService>,
        enrollment: Option<&Arc<EnrollmentService>>,
        template: Template,
    ) -> Arc<Self> {
        Arc::new(Self {
            coordination: Arc::downgrade(coordination),
            directory,
            provisioning: Arc::downgrade(provisioning),
            enrollment: enrollment.map(Arc::downgrade),
            template,
        })
    }

    pub(super) fn coordination(&self) -> Result<Arc<CoordinationService>, String> {
        self.coordination.upgrade().ok_or_else(|| GONE.to_owned())
    }

    pub(super) fn provisioning(&self) -> Result<Arc<ProvisioningService>, String> {
        self.provisioning.upgrade().ok_or_else(|| GONE.to_owned())
    }

    pub(super) fn directory(&self) -> Result<Arc<dyn PodHost>, String> {
        self.directory.upgrade().ok_or_else(|| GONE.to_owned())
    }

    /// The places of the template and its instances in the cluster now; the error is the log's.
    pub(super) async fn cluster(&self) -> Result<Cluster, String> {
        let template = &self.template;
        let spec = template.api.get(&template.name).await?;
        let limit = spec
            .ok_or_else(|| format!("the template {} is gone", template.name))?
            .max_instances;
        let all = template.instances.list().await?;
        let of_template = |view: &crate::fleet::provisioning::crd::InstanceView| {
            view.spec.template_ref.name == template.name && !view.spec.suspended
        };
        Ok(Cluster {
            limit,
            instances: all
                .into_iter()
                .filter(|(_, view)| of_template(view))
                .map(|(name, _)| name)
                .collect(),
        })
    }

    /// The row of a new instance, with the resources its role has in the template now. What cannot
    /// be read now is transient.
    pub(super) async fn insert_row(&self, new: NewInstance) -> Result<String, InsertFailure> {
        let role = match new.made_for {
            MadeFor::Worker { .. } => InstanceRole::Worker,
            MadeFor::Coordinator | MadeFor::Owner => InstanceRole::Coordinator,
        };
        let name = &self.template.name;
        let spec = self
            .template
            .api
            .get(name)
            .await
            .map_err(InsertFailure::Transient)?
            .ok_or_else(|| InsertFailure::Transient(format!("the template {name} is gone")))?;
        let provisioning = self.provisioning().map_err(InsertFailure::Transient)?;
        let now = self
            .coordination()
            .map_err(InsertFailure::Transient)?
            .now()
            .max(0)
            .unsigned_abs();
        let row = ProvisionedRow {
            made_for: new.made_for,
            id: new.id.clone(),
            name: new.name,
            kind: ProvisionKind::Kubernetes,
            settings: KindSettings::Kubernetes(settings_for(&spec, role)),
            desired: Desired::Stopped,
            state: ProvisionState::Stopped,
            attempt: 0,
            failure: None,
            target_ref: None,
            created_by: new.created_by,
            created_at: now,
            updated_at: now,
        };
        match provisioning.insert(row).await {
            Ok(Insert::Inserted) => Ok(new.id),
            Ok(Insert::NameTaken { existing_id }) => Err(InsertFailure::Refused(format!(
                "the daemon name is taken by {existing_id}"
            ))),
            Err(error) => Err(InsertFailure::Refused(error.to_string())),
        }
    }

    /// Start instance `id`, or take over the start that runs: whether this call started it.
    pub(super) async fn start_instance(&self, id: &str) -> bool {
        let Ok(provisioning) = self.provisioning() else {
            return false;
        };
        let started = provisioning.supervisor().start(id).await;
        if let Err(refusal) = &started {
            tracing::warn!(id, ?refusal, "a pod's start was refused");
        }
        provisioning.notify_changed();
        started.is_ok()
    }

    /// Stop instance `id`, or cancel its start: its pod goes and its volume stays (#2968). Asked again
    /// until it shows, so one that is stopping already is no failure.
    pub(super) async fn stop_instance(&self, id: &str) {
        let Ok(provisioning) = self.provisioning() else {
            return;
        };
        if let Err(refusal) = provisioning.supervisor().stop(id).await {
            tracing::debug!(id, ?refusal, "a pod is not stopped now");
        }
        provisioning.notify_changed();
    }

    /// Whether instance `id` is stopped and nothing of its pod is left, for certain; `None` when that
    /// cannot be read (#2968).
    pub(super) async fn away(&self, id: &str) -> Option<bool> {
        let row = self.provisioning().ok()?.row(id).await.ok()??;
        if row.state != ProvisionState::Stopped {
            return Some(false);
        }
        let name = micold_core::fleet::daemon_instance::names::instance_name(id);
        let view = self.template.instances.get(&name).await.ok()??;
        Some(crate::fleet::provisioning::crd::is_away(view))
    }

    /// Whether daemon `id` was revoked; `false` when that cannot be told.
    pub(super) async fn revoked(&self, id: &str) -> bool {
        let Some(service) = self.enrollment.as_ref().and_then(Weak::upgrade) else {
            return false;
        };
        let Ok(daemon) = id.parse() else {
            return false;
        };
        let asked = tokio::task::spawn_blocking(move || service.was_revoked(&daemon)).await;
        matches!(asked, Ok(Ok(true)))
    }

    /// Remove instance `id` and its row.
    pub(super) async fn remove_instance(&self, id: &str) {
        let Ok(provisioning) = self.provisioning() else {
            return;
        };
        if let Err(refusal) = provisioning.supervisor().remove(id).await {
            tracing::warn!(id, ?refusal, "a pod's removal was refused");
        }
        provisioning.notify_changed();
    }

    /// Whether the cluster has nothing of instance `id`, or no data in it.
    pub(super) async fn gone(&self, id: &str) -> bool {
        let Ok(provisioning) = self.provisioning() else {
            return false;
        };
        matches!(
            provisioning.supervisor().target(id).await,
            TargetState::Absent | TargetState::Emptied
        )
    }

    /// Whether a template change is replacing the pod of `id` (#2820); `None` when that cannot be
    /// told.
    pub(super) async fn rolling(&self, id: &str) -> Option<bool> {
        self.provisioning().ok()?.supervisor().rolling(id).await
    }

    /// Whether daemon `id` is linked; `None` when the directory cannot be read, which tells
    /// nothing (review A M3 F5).
    pub(super) async fn linked(&self, id: &str) -> Option<bool> {
        let daemons = self.directory().ok()?.list_daemon_details().await.ok()?;
        Some(
            daemons
                .iter()
                .any(|d| d.id == id && d.status == DaemonStatus::Online),
        )
    }

    /// Whether the certificate of daemon `id` has expired (#3064); `false` when that cannot be told.
    pub(super) async fn expired(&self, id: &str) -> bool {
        let Some(service) = self.enrollment.as_ref().and_then(Weak::upgrade) else {
            return false;
        };
        let (Ok(daemon), Ok(coordination)) = (id.parse(), self.coordination()) else {
            return false;
        };
        let now = coordination.now().max(0).unsigned_abs();
        let expired = tokio::task::spawn_blocking(move || service.is_expired(&daemon, now)).await;
        matches!(expired, Ok(Ok(true)))
    }

    /// Remove row `id`, a start in flight on it cancelled first (FR-007, review A M3 F3): whether
    /// it is gone.
    pub(super) async fn release_row(&self, id: &str) -> bool {
        let Ok(provisioning) = self.provisioning() else {
            return false;
        };
        if let Ok(directory) = self.directory() {
            directory.drain_token_use(id).await;
        }
        let supervisor = provisioning.supervisor();
        // A start the task is taking under the removal is cancelled once it shows; the row is
        // removed once nothing runs on it.
        let gone = released(id, || async move {
            supervisor.cancel(id);
            supervisor.idle(id).await;
            supervisor.remove(id).await
        })
        .await;
        provisioning.notify_changed();
        gone
    }

    /// Revoke daemon `id`, so a returning old daemon is refused at link (US3.4): whether nothing of
    /// it can link any more, which also holds when it never enrolled.
    pub(super) async fn revoke_daemon(&self, id: &str, why: &'static str) -> bool {
        let Some(service) = self.enrollment.as_ref().and_then(Weak::upgrade) else {
            return true;
        };
        let Ok(daemon) = id.parse::<micold_core::platform::protocol::routing::WireDaemonId>()
        else {
            return true;
        };
        let Ok(now) = self
            .coordination()
            .map(|coordination| coordination.now().max(0).unsigned_abs())
        else {
            return false;
        };
        let revoked = tokio::task::spawn_blocking(move || {
            let actor = micold_core::access::auth::UserId::new("coordinator")
                .map_err(|error| error.to_string())?;
            service
                .revoke_if_enrolled(&actor, &daemon, why, now)
                .map_err(|error| error.to_string())
        })
        .await;
        if let Ok(Err(error)) = &revoked {
            tracing::warn!(id, %error, "the daemon of a pod that is gone was not revoked");
        }
        matches!(revoked, Ok(Ok(_)))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    #[tokio::test(start_paused = true)]
    async fn a_row_that_stays_busy_is_not_released_and_a_gone_one_is() {
        let asked = AtomicU32::new(0);
        let busy = released("p1", || {
            asked.fetch_add(1, Ordering::Relaxed);
            async { Err(Refusal::Busy) }
        })
        .await;
        assert!(
            !busy,
            "review A M3 F4: the removal is left for the next try"
        );
        assert_eq!(asked.load(Ordering::Relaxed), RELEASE_TRIES);
        assert!(released("p1", || async { Err(Refusal::Unknown) }).await);
        assert!(released("p1", || async { Ok(Vec::new()) }).await);
    }
}
