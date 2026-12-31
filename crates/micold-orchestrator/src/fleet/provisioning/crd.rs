//! The `crd` backend (#2689, FR-004, FR-009, FR-014, FR-019): the orchestrator gets, suspends and
//! releases a daemon by creating, patching (`spec.suspended`) and deleting a `DaemonInstance`
//! alone; the listener makes the pod. Online still means enrolled and linked: `start` returns only
//! after `run.links.wait`.
//!
//! Clocks: no status within [`CrdBounds::listener`] of the start, or a listener lease older than
//! that, is `ListenerNotRunning` (the instance is kept for the listener to resume). The
//! [`CrdBounds::enrol`] clock starts at the first status, and for a coordinator's and a worker's
//! instance at the first one that waits for no room (#2915 R4, R5); past it the instance is deleted
//! and the start fails `LinkTimeout` (the listener's `NotEnrolled`), or what kept the pod down. An
//! instance whose daemon's certificate has expired is suspended instead: its volume stays (#3064).

use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use micold_core::coordination::coordinator_pod::TemplateSeen;
use micold_core::fleet::daemon_instance::crd::{
    GROUP, INSTANCE_KIND, INSTANCE_PLURAL, TEMPLATE_KIND, TEMPLATE_PLURAL, VERSION,
};
use micold_core::fleet::daemon_instance::names::instance_name;
use micold_core::fleet::daemon_instance::{
    DaemonInstanceSpec, DaemonInstanceStatus, DaemonTemplateSpec, ParentRef, Phase, Reason,
    Retention, Role, TemplateRef, WorkerSettingsRef,
};
use micold_core::fleet::provisioning::{
    FailureCause, FieldError, KindSettings, ProvisionEvent, ProvisionFailure, ProvisionKind, Room,
    RoomWait, Step,
};

use super::supervisor::Clock;
use super::worker_settings::SettingsOfWorker;
use super::{
    Availability, CreatedResource, Leftovers, Prepared, Provisioner, RoomPolicy, StartRun, Started,
    TargetState,
};
use crate::fleet::listener::lease::LeaseApi;
use crate::fleet::provisioned_store::{MadeFor, ProvisionedRow};

/// One instance as the orchestrator sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceView {
    /// What was asked.
    pub spec: DaemonInstanceSpec,
    /// What the listener last wrote.
    pub status: Option<DaemonInstanceStatus>,
    /// `metadata.generation`: bumped by every spec change.
    pub generation: i64,
    /// Whether `metadata.deletionTimestamp` is set: the listener still takes its pod down.
    pub deleting: bool,
}

/// Why an instance call failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceError {
    /// An instance of the name exists.
    AlreadyExists,
    /// No instance of the name.
    NotFound,
    /// Anything else, as the API said it.
    Other(String),
}

/// Why `spec.keepLastSize` is not known to be set (#3079).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeepLastSizeError {
    /// The API server did not take it: nothing changed.
    Refused(String),
    /// No answer says whether it did.
    Unclear(String),
}

/// The orchestrator's rights on `DaemonInstance`s: create, get, list, patch, delete.
pub trait InstanceApi: Send + Sync {
    /// Create `name` with `spec`.
    fn create<'a>(
        &'a self,
        name: &'a str,
        spec: &'a DaemonInstanceSpec,
    ) -> BoxFuture<'a, Result<(), InstanceError>>;
    /// The instance `name`, if any.
    fn get<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<Option<InstanceView>, String>>;
    /// Patch `spec.suspended`.
    fn set_suspended<'a>(
        &'a self,
        name: &'a str,
        suspended: bool,
    ) -> BoxFuture<'a, Result<(), InstanceError>>;
    /// Patch `spec.workerSettingsRef`, which may be set once.
    fn set_worker_settings<'a>(
        &'a self,
        name: &'a str,
        settings: &'a WorkerSettingsRef,
    ) -> BoxFuture<'a, Result<(), InstanceError>>;
    /// Patch `spec.keepLastSize` (#3079).
    fn set_keep_last_size<'a>(
        &'a self,
        name: &'a str,
        keep: bool,
    ) -> BoxFuture<'a, Result<(), KeepLastSizeError>>;
    /// Delete `name`.
    fn delete<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<(), InstanceError>>;
    /// Every instance, by name.
    fn list(&self) -> BoxFuture<'_, Result<Vec<(String, InstanceView)>, String>>;
}

/// The field manager of the orchestrator's writes.
pub const FIELD_MANAGER: &str = "micold-orchestrator";

/// The objects of our API group's `kind` in `namespace`.
pub(super) fn objects_of(
    client: kube::Client,
    namespace: &str,
    kind: &str,
    plural: &str,
) -> kube::Api<kube::api::DynamicObject> {
    let gvk = kube::api::GroupVersionKind::gvk(GROUP, VERSION, kind);
    let resource = kube::api::ApiResource::from_gvk_with_plural(&gvk, plural);
    kube::Api::namespaced_with(client, namespace, &resource)
}

/// [`InstanceApi`] over `kube`.
pub struct KubeInstances {
    api: kube::Api<kube::api::DynamicObject>,
}

impl KubeInstances {
    /// The instances of `namespace`.
    pub fn new(client: kube::Client, namespace: &str) -> Self {
        Self {
            api: objects_of(client, namespace, INSTANCE_KIND, INSTANCE_PLURAL),
        }
    }
}

impl KubeInstances {
    /// Merge `spec` into the spec of `name`; the instance as the API server has it after that.
    async fn merge_spec(
        &self,
        name: &str,
        spec: serde_json::Value,
    ) -> Result<kube::api::DynamicObject, InstanceError> {
        self.patch_spec(name, spec).await.map_err(instance_error)
    }

    async fn patch_spec(
        &self,
        name: &str,
        spec: serde_json::Value,
    ) -> Result<kube::api::DynamicObject, kube::Error> {
        let body = serde_json::json!({ "spec": spec });
        self.api
            .patch(
                name,
                &kube::api::PatchParams::default(),
                &kube::api::Patch::Merge(&body),
            )
            .await
    }
}

fn instance_error(error: kube::Error) -> InstanceError {
    match &error {
        kube::Error::Api(status) if status.code == 409 => InstanceError::AlreadyExists,
        kube::Error::Api(status) if status.code == 404 => InstanceError::NotFound,
        _ => InstanceError::Other(error.to_string()),
    }
}

/// A 4xx other than a time-out or too many requests is the server's no; all else is unclear.
fn keep_error(error: kube::Error) -> KeepLastSizeError {
    match &error {
        kube::Error::Api(status)
            if (400..500).contains(&status.code) && ![408, 429].contains(&status.code) =>
        {
            KeepLastSizeError::Refused(error.to_string())
        }
        _ => KeepLastSizeError::Unclear(error.to_string()),
    }
}

fn view_of(object: &kube::api::DynamicObject) -> Option<InstanceView> {
    Some(InstanceView {
        spec: serde_json::from_value(object.data.get("spec")?.clone()).ok()?,
        status: object
            .data
            .get("status")
            .and_then(|s| serde_json::from_value(s.clone()).ok()),
        generation: object.metadata.generation.unwrap_or(0),
        deleting: object.metadata.deletion_timestamp.is_some(),
    })
}

impl InstanceApi for KubeInstances {
    fn create<'a>(
        &'a self,
        name: &'a str,
        spec: &'a DaemonInstanceSpec,
    ) -> BoxFuture<'a, Result<(), InstanceError>> {
        Box::pin(async move {
            let object: kube::api::DynamicObject = serde_json::from_value(serde_json::json!({
                "apiVersion": format!("{GROUP}/{VERSION}"),
                "kind": INSTANCE_KIND,
                "metadata": {"name": name},
                "spec": spec,
            }))
            .map_err(|e| InstanceError::Other(e.to_string()))?;
            let params = kube::api::PostParams {
                field_manager: Some(FIELD_MANAGER.to_owned()),
                ..Default::default()
            };
            self.api
                .create(&params, &object)
                .await
                .map(|_| ())
                .map_err(instance_error)
        })
    }

    fn get<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<Option<InstanceView>, String>> {
        Box::pin(async move {
            let object = self.api.get_opt(name).await.map_err(|e| e.to_string())?;
            // One that does not parse is there, so it is not reported as none.
            object
                .map(|o| view_of(&o).ok_or_else(|| format!("instance {name} does not parse")))
                .transpose()
        })
    }

    fn set_suspended<'a>(
        &'a self,
        name: &'a str,
        suspended: bool,
    ) -> BoxFuture<'a, Result<(), InstanceError>> {
        Box::pin(async move {
            let spec = serde_json::json!({ "suspended": suspended });
            self.merge_spec(name, spec).await.map(|_| ())
        })
    }

    fn set_worker_settings<'a>(
        &'a self,
        name: &'a str,
        settings: &'a WorkerSettingsRef,
    ) -> BoxFuture<'a, Result<(), InstanceError>> {
        Box::pin(async move {
            let reference = serde_json::json!(settings);
            let spec = serde_json::json!({ "workerSettingsRef": &reference });
            let patched = self.merge_spec(name, spec).await?;
            // The API server drops a field that the CRD does not have, and answers as for any patch.
            if patched.data["spec"]["workerSettingsRef"] != reference {
                return Err(InstanceError::Other(
                    "the DaemonInstance CRD has no workerSettingsRef: apply the CRDs of this release"
                        .to_owned(),
                ));
            }
            Ok(())
        })
    }

    fn set_keep_last_size<'a>(
        &'a self,
        name: &'a str,
        keep: bool,
    ) -> BoxFuture<'a, Result<(), KeepLastSizeError>> {
        Box::pin(async move {
            let spec = serde_json::json!({ "keepLastSize": keep });
            let patched = self.patch_spec(name, spec).await.map_err(keep_error)?;
            // As for `workerSettingsRef`; a field left out reads as false.
            if patched.data["spec"]["keepLastSize"]
                .as_bool()
                .unwrap_or(false)
                != keep
            {
                return Err(KeepLastSizeError::Refused(
                    "the DaemonInstance CRD has no keepLastSize: apply the CRDs of this release"
                        .to_owned(),
                ));
            }
            Ok(())
        })
    }

    fn delete<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<(), InstanceError>> {
        Box::pin(async move {
            self.api
                .delete(name, &kube::api::DeleteParams::default())
                .await
                .map(|_| ())
                .map_err(instance_error)
        })
    }

    fn list(&self) -> BoxFuture<'_, Result<Vec<(String, InstanceView)>, String>> {
        Box::pin(async move {
            let list = self
                .api
                .list(&kube::api::ListParams::default())
                .await
                .map_err(|e| e.to_string())?;
            Ok(list
                .items
                .iter()
                .filter_map(|o| Some((o.metadata.name.clone()?, view_of(o)?)))
                .collect())
        })
    }
}

/// The orchestrator's right on `DaemonTemplate`s: get (#2460, FR-003, FR-007).
pub trait TemplateApi: Send + Sync {
    /// The template `name`: `None` when there is none or its spec does not parse.
    fn get<'a>(
        &'a self,
        name: &'a str,
    ) -> BoxFuture<'a, Result<Option<DaemonTemplateSpec>, String>>;
}

/// What a coordinator start makes of the template `name`: [`TemplateSeen::Keep`] for storage
/// retention `keep` (FR-007), `Missing` for none or one that cannot make pods, `NotRead` when the
/// API failed (the start waits rather than spend an attempt).
pub async fn read_template(api: &dyn TemplateApi, name: &str) -> TemplateSeen {
    read_template_and_variables(api, name).await.0
}

/// [`read_template`], and the names of the variables that the pods of the template have beside those of
/// their image (#3060, FR-021).
pub async fn read_template_and_variables(
    api: &dyn TemplateApi,
    name: &str,
) -> (TemplateSeen, Vec<String>) {
    let spec = match api.get(name).await {
        Err(error) => {
            tracing::warn!(%error, template = name, "coordinator pod: the template was not read");
            return (TemplateSeen::NotRead, Vec::new());
        }
        Ok(spec) => spec,
    };
    let Some(spec) = spec.filter(|spec| spec.refusal().is_none()) else {
        return (TemplateSeen::Missing, Vec::new());
    };
    let seen = match spec.storage.retention {
        Retention::Keep => TemplateSeen::Keep,
        _ => TemplateSeen::Ready,
    };
    (seen, spec.env.into_iter().map(|one| one.name).collect())
}

/// [`TemplateApi`] over `kube`.
pub struct KubeTemplates {
    api: kube::Api<kube::api::DynamicObject>,
}

impl KubeTemplates {
    /// The templates of `namespace`.
    pub fn new(client: kube::Client, namespace: &str) -> Self {
        Self {
            api: objects_of(client, namespace, TEMPLATE_KIND, TEMPLATE_PLURAL),
        }
    }
}

impl TemplateApi for KubeTemplates {
    fn get<'a>(
        &'a self,
        name: &'a str,
    ) -> BoxFuture<'a, Result<Option<DaemonTemplateSpec>, String>> {
        Box::pin(async move {
            let object = self.api.get_opt(name).await.map_err(|e| e.to_string())?;
            Ok(object
                .and_then(|o| o.data.get("spec").cloned())
                .and_then(|spec| serde_json::from_value(spec).ok()))
        })
    }
}

/// The `crd` backend's clocks.
#[derive(Debug, Clone, Copy)]
pub struct CrdBounds {
    /// No status, or no lease renewal, for this long: the listener is not running (30 s).
    pub listener: Duration,
    /// From the first status until the daemon linked (120 s).
    pub enrol: Duration,
    /// The same for a start of the orchestrator's own, while the instance names no reason (15 min):
    /// a first pull of the image takes its time (#3074).
    pub unexplained: Duration,
    /// Between two looks at the instance.
    pub poll: Duration,
}

impl Default for CrdBounds {
    fn default() -> Self {
        Self {
            listener: Duration::from_secs(30),
            enrol: Duration::from_secs(120),
            unexplained: Duration::from_secs(15 * 60),
            poll: Duration::from_secs(2),
        }
    }
}

/// The `crd` [`Provisioner`].
pub struct CrdProvisioner {
    instances: Arc<dyn InstanceApi>,
    lease: Arc<dyn LeaseApi>,
    template: String,
    bounds: CrdBounds,
    clock: Clock,
    settings: Option<Arc<dyn SettingsOfWorker>>,
}

/// The cause the owner sees for a listener-written failure reason.
pub fn cause_of(reason: Option<Reason>) -> FailureCause {
    match reason {
        Some(Reason::QuotaExceeded) => FailureCause::QuotaExceeded,
        Some(Reason::Unschedulable) => FailureCause::PodUnschedulable,
        Some(Reason::Unsupported) => FailureCause::Unsupported,
        Some(Reason::NameClash) => FailureCause::NameClash,
        Some(Reason::ImagePull) => FailureCause::ImagePull,
        Some(Reason::StorageFailed) => FailureCause::StorageFailed,
        _ => FailureCause::Internal,
    }
}

/// The room an instance of `status` waits for, in the cluster's own words.
fn room_wait(status: &DaemonInstanceStatus) -> Option<RoomWait> {
    let room = match status.reason? {
        Reason::TemplateFull => Room::Place,
        Reason::Unschedulable => Room::Node,
        Reason::QuotaExceeded => Room::Quota,
        _ => return None,
    };
    Some(RoomWait {
        room,
        detail: status.message.clone(),
    })
}

/// The status, unless it answers an earlier generation (a `Failed` left from before a resume). A
/// worker's lost volume holds for every generation: the listener writes no status after it, also
/// when [`InstanceApi::set_worker_settings`] made a newer one (#2996).
fn current_status(view: InstanceView) -> Option<DaemonInstanceStatus> {
    let status = view.status?;
    let lost = status.phase == Phase::Failed && status.reason == Some(Reason::IdentityMissing);
    match status.observed_generation {
        Some(observed) if observed < view.generation && !lost => None,
        _ => Some(status),
    }
}

/// Whether the instance of `view` is suspended with nothing of its pod left, as the listener says of
/// its current generation (#2968).
pub fn is_away(view: InstanceView) -> bool {
    view.spec.suspended && current_status(view).is_some_and(|status| status.is_away())
}

/// Whether `reason` says why the daemon is not up: the other two are about its template.
fn keeps_down(reason: Reason) -> bool {
    !matches!(reason, Reason::RolloutPending | Reason::StorageDrift)
}

fn failed(step: Step, status: &DaemonInstanceStatus) -> ProvisionFailure {
    let failure = ProvisionFailure::new(step, cause_of(status.reason));
    match &status.message {
        Some(message) if status.reason.is_some() => failure.with_output(message.clone()),
        _ => failure,
    }
}

impl CrdProvisioner {
    /// Instances made from `template`, the listener's liveness read from `lease`, Unix seconds from
    /// `clock`.
    pub fn new(
        instances: Arc<dyn InstanceApi>,
        lease: Arc<dyn LeaseApi>,
        template: &str,
        bounds: CrdBounds,
        clock: Clock,
    ) -> Self {
        Self {
            instances,
            lease,
            template: template.to_owned(),
            bounds,
            clock,
            settings: None,
        }
    }

    /// Workers' instances refer to their project's values, as `settings` names them (#2996).
    pub fn with_settings(mut self, settings: Arc<dyn SettingsOfWorker>) -> Self {
        self.settings = Some(settings);
        self
    }

    /// The object with the values of the project that the worker of `daemon` works on. Not read is
    /// an error: an instance made without it would run with none of them, unnoticed.
    async fn settings_of(
        &self,
        daemon: &ProvisionedRow,
    ) -> Result<Option<WorkerSettingsRef>, String> {
        let (MadeFor::Worker { .. }, Some(settings)) = (&daemon.made_for, &self.settings) else {
            return Ok(None);
        };
        let (settings, id) = (Arc::clone(settings), daemon.id.clone());
        let name = tokio::task::spawn_blocking(move || settings.settings_of(&id))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        Ok(name.map(|name| WorkerSettingsRef { name }))
    }

    async fn spec_of(&self, daemon: &ProvisionedRow) -> Result<DaemonInstanceSpec, String> {
        let worker_settings_ref = self.settings_of(daemon).await?;
        let (role, parent) = match &daemon.made_for {
            MadeFor::Owner | MadeFor::Coordinator => (Role::Coordinator, None),
            // The coordinator's stable name: for people, never looked up (#2915 R3).
            MadeFor::Worker { coordinator } => (
                Role::Worker,
                Some(ParentRef {
                    name: format!("coordinator-{coordinator}"),
                }),
            ),
        };
        Ok(DaemonInstanceSpec {
            template_ref: TemplateRef {
                name: self.template.clone(),
            },
            role,
            parent,
            daemon_id: daemon.id.clone(),
            display_name: daemon.name.chars().take(80).collect(),
            worker_settings_ref,
            suspended: false,
            keep_last_size: false,
        })
    }

    /// Whether the listener lease was renewed within the bound.
    async fn lease_fresh(&self) -> bool {
        match self.lease.get().await {
            Ok(Some(record)) => {
                (self.clock)().saturating_sub(record.renewed_secs) <= self.bounds.listener.as_secs()
            }
            _ => false,
        }
    }

    /// Create the instance, or take over the one that exists (an orchestrator restart), resumed.
    async fn ensure(&self, daemon: &ProvisionedRow, name: &str) -> Result<(), ProvisionFailure> {
        let internal = |e: String| {
            ProvisionFailure::new(Step::CreatePod, FailureCause::Internal).with_output(e)
        };
        let spec = self.spec_of(daemon).await.map_err(internal)?;
        match self.instances.create(name, &spec).await {
            Ok(()) => Ok(()),
            Err(InstanceError::AlreadyExists) => {
                match self.instances.get(name).await.map_err(internal)? {
                    Some(view) if view.spec.daemon_id != daemon.id => Err(ProvisionFailure::new(
                        Step::CreatePod,
                        FailureCause::NameClash,
                    )),
                    Some(view) if view.spec.suspended => self
                        .instances
                        .set_suspended(name, false)
                        .await
                        .map_err(|e| internal(format!("{e:?}"))),
                    _ => Ok(()),
                }
            }
            Err(e) => Err(internal(format!("{e:?}"))),
        }
    }

    async fn start_instance(&self, run: StartRun) -> Result<Started, ProvisionFailure> {
        let daemon = &run.daemon;
        let name = instance_name(&daemon.id);
        (run.events)(ProvisionEvent::Entered(Step::CreatePod));
        let link = run.links.expect(&daemon.id);
        self.ensure(daemon, &name).await?;
        // Not in the ledger: a rollback must not delete an instance the listener is to resume
        // (FR-019). The enrol timeout and a cancel delete it here.
        (run.events)(ProvisionEvent::Entered(Step::AwaitPod));
        let started = tokio::time::Instant::now();
        let mut placed_since: Option<tokio::time::Instant> = None;
        let mut waiting_since: Option<tokio::time::Instant> = None;
        let mut waited_for: Option<RoomWait> = None;
        let mut named_since: Option<tokio::time::Instant> = None;
        let mut api_down_since: Option<tokio::time::Instant> = None;
        // The enrol clock is ours; the link wait only needs to outlive it.
        let waiting = link.wait(Duration::from_secs(24 * 3600), &run.cancel);
        tokio::pin!(waiting);
        loop {
            tokio::select! {
                linked = &mut waiting => {
                    let cancelled = matches!(&linked, Err(f) if f.cause == FailureCause::Cancelled);
                    if cancelled && !run.by_itself {
                        self.give_up(&run, &name).await;
                    }
                    return linked.map(|()| Started { target_ref: Some(name.clone()) });
                }
                () = tokio::time::sleep(self.bounds.poll) => {}
            }
            let now = tokio::time::Instant::now();
            let status = match self.instances.get(&name).await {
                Ok(view) => {
                    api_down_since = None;
                    view.and_then(current_status)
                }
                // An API that stays unreachable is ours to report, not the listener's.
                Err(e) => {
                    let since = *api_down_since.get_or_insert(now);
                    if now.duration_since(since) >= self.bounds.listener {
                        return Err(
                            ProvisionFailure::new(Step::AwaitPod, FailureCause::Internal)
                                .with_output(e),
                        );
                    }
                    continue;
                }
            };
            let listener_late = now.duration_since(started) >= self.bounds.listener;
            let status = match status {
                None if listener_late => {
                    return Err(ProvisionFailure::new(
                        Step::AwaitPod,
                        FailureCause::ListenerNotRunning,
                    ));
                }
                None => continue,
                Some(status) if status.phase == Phase::Failed => {
                    return Err(failed(Step::AwaitPod, &status));
                }
                Some(status) => status,
            };
            if listener_late && !self.lease_fresh().await {
                return Err(ProvisionFailure::new(
                    Step::AwaitPod,
                    FailureCause::ListenerNotRunning,
                ));
            }
            // A status that waits for room holds the enrol clock at zero (R4).
            let room = room_wait(&status).filter(|_| run.room != RoomPolicy::WithinEnrol);
            if let Some(wait) = room {
                placed_since = None;
                let since = *waiting_since.get_or_insert(now);
                if waited_for.as_ref() != Some(&wait) {
                    (run.events)(ProvisionEvent::Waiting(wait.clone()));
                    waited_for = Some(wait.clone());
                }
                if run.room == RoomPolicy::Bounded && now.duration_since(since) >= self.bounds.enrol
                {
                    self.give_up(&run, &name).await;
                    let failure =
                        ProvisionFailure::new(Step::AwaitPod, FailureCause::NoRoom(wait.room));
                    return Err(failure.with_output(wait.detail.unwrap_or_default()));
                }
                continue;
            }
            waited_for = None;
            let since = *placed_since.get_or_insert_with(|| {
                (run.events)(ProvisionEvent::Entered(Step::AwaitLink));
                now
            });
            if run.by_itself {
                // Nothing is undone here: the supervisor knows whether the volume must stay.
                if status.reason.is_some_and(keeps_down) {
                    let named = *named_since.get_or_insert(now);
                    if now.duration_since(named) >= self.bounds.enrol {
                        return Err(failed(Step::AwaitPod, &status));
                    }
                } else {
                    named_since = None;
                }
                if now.duration_since(since) >= self.bounds.unexplained.max(self.bounds.enrol) {
                    return Err(ProvisionFailure::new(
                        Step::AwaitLink,
                        FailureCause::LinkTimeout,
                    ));
                }
                continue;
            }
            if now.duration_since(since) >= self.bounds.enrol {
                // The volume of a daemon that only came too late to renew is not given up (#3064):
                // its pod is stopped, and the next start is on the same volume.
                if run.minter.expired(&daemon.id).await {
                    let _ = self.instances.set_suspended(&name, true).await;
                } else {
                    self.give_up(&run, &name).await;
                }
                // What the listener says keeps the pod down is the cause; else it never linked.
                return Err(match status.reason {
                    Some(Reason::ImagePull | Reason::StorageFailed) => {
                        failed(Step::AwaitPod, &status)
                    }
                    _ => ProvisionFailure::new(Step::AwaitLink, FailureCause::LinkTimeout),
                });
            }
        }
    }

    /// The start of `run` comes to nothing. A worker's volume may hold the only copy of its work
    /// unless its daemon certainly never enrolled, so its instance is suspended, not deleted (#2968).
    async fn give_up(&self, run: &StartRun, name: &str) {
        let is_worker = matches!(run.daemon.made_for, MadeFor::Worker { .. });
        let left = if is_worker && run.minter.enrolled(&run.daemon.id).await {
            self.instances.set_suspended(name, true).await
        } else {
            self.instances.delete(name).await
        };
        match left {
            Ok(()) | Err(InstanceError::NotFound) => {}
            Err(error) => {
                tracing::warn!(
                    name,
                    ?error,
                    "a start was given up and its instance is still there"
                );
            }
        }
    }

    async fn delete_instance(&self, name: &str) -> Result<(), String> {
        match self.instances.delete(name).await {
            Ok(()) | Err(InstanceError::NotFound) => Ok(()),
            Err(InstanceError::AlreadyExists) => Ok(()),
            Err(InstanceError::Other(e)) => Err(e),
        }
    }
}

impl Provisioner for CrdProvisioner {
    fn kind(&self) -> ProvisionKind {
        ProvisionKind::Kubernetes
    }

    fn availability(&self) -> Availability {
        Availability::Offered
    }

    fn validate(&self, _settings: &KindSettings) -> Result<(), Vec<FieldError>> {
        // The template, not the owner's settings, says what the pod is.
        Ok(())
    }

    fn create<'a>(
        &'a self,
        _daemon: &'a ProvisionedRow,
    ) -> BoxFuture<'a, Result<Prepared, ProvisionFailure>> {
        Box::pin(async { Ok(Prepared::default()) })
    }

    fn start(&self, run: StartRun) -> BoxFuture<'_, Result<Started, ProvisionFailure>> {
        Box::pin(self.start_instance(run))
    }

    fn reinstate<'a>(&'a self, daemon: &'a ProvisionedRow) -> BoxFuture<'a, Result<bool, String>> {
        Box::pin(async move {
            // The same id gives the same names, so the claim finds the directory it had, and the
            // listener builds the pod with no token: the daemon enrolled and holds its certificate
            // (one that does not is `TargetState::Emptied`).
            let name = instance_name(&daemon.id);
            let spec = self.spec_of(daemon).await?;
            match self.instances.create(&name, &spec).await {
                Ok(()) => Ok(true),
                Err(InstanceError::AlreadyExists) => Ok(false),
                Err(e) => Err(format!("{e:?}")),
            }
        })
    }

    fn stop<'a>(
        &'a self,
        daemon: &'a ProvisionedRow,
    ) -> BoxFuture<'a, Result<(), ProvisionFailure>> {
        Box::pin(async move {
            match self
                .instances
                .set_suspended(&instance_name(&daemon.id), true)
                .await
            {
                Ok(()) | Err(InstanceError::NotFound) => Ok(()),
                Err(e) => Err(
                    ProvisionFailure::new(Step::CreatePod, FailureCause::Internal)
                        .with_output(format!("{e:?}")),
                ),
            }
        })
    }

    fn remove<'a>(
        &'a self,
        daemon: &'a ProvisionedRow,
    ) -> BoxFuture<'a, Result<Leftovers, ProvisionFailure>> {
        Box::pin(async move {
            self.delete_instance(&instance_name(&daemon.id))
                .await
                .map(|()| Leftovers::default())
                .map_err(|e| {
                    ProvisionFailure::new(Step::CreatePod, FailureCause::Internal).with_output(e)
                })
        })
    }

    fn will_delete(&self, daemon: &ProvisionedRow) -> Vec<String> {
        vec![format!("daemon instance {}", instance_name(&daemon.id))]
    }

    fn rolling<'a>(&'a self, daemon: &'a ProvisionedRow) -> BoxFuture<'a, Option<bool>> {
        Box::pin(async move {
            let view = self.instances.get(&instance_name(&daemon.id)).await.ok()?;
            // One that waits its turn still runs the old pod: losing that one is a loss.
            Some(view.and_then(current_status).is_some_and(|status| {
                status.phase == Phase::Updating && status.reason != Some(Reason::RolloutPending)
            }))
        })
    }

    fn state<'a>(&'a self, daemon: &'a ProvisionedRow) -> BoxFuture<'a, TargetState> {
        Box::pin(async move {
            match self.instances.get(&instance_name(&daemon.id)).await {
                Ok(Some(view)) if view.spec.daemon_id == daemon.id => {
                    match current_status(view).and_then(|status| status.reason) {
                        Some(Reason::IdentityMissing) => TargetState::Emptied,
                        _ => TargetState::Present,
                    }
                }
                Ok(_) => TargetState::Absent,
                Err(_) => TargetState::Unknown,
            }
        })
    }

    fn may_run<'a>(&'a self, daemon: &'a ProvisionedRow) -> BoxFuture<'a, bool> {
        Box::pin(async move {
            match self.instances.get(&instance_name(&daemon.id)).await {
                Ok(view) => view.is_some_and(|view| {
                    view.spec.daemon_id == daemon.id && !view.deleting && !view.spec.suspended
                }),
                Err(_) => true,
            }
        })
    }

    fn rollback<'a>(
        &'a self,
        daemon: &'a ProvisionedRow,
        created: &'a [CreatedResource],
    ) -> BoxFuture<'a, Result<(), Vec<String>>> {
        Box::pin(async move {
            let name = instance_name(&daemon.id);
            if !created.iter().any(|c| c.name == name) {
                return Ok(());
            }
            self.delete_instance(&name).await.map_err(|_| vec![name])
        })
    }
}
