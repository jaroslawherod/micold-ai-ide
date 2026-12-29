//! Runs `reconcile::plan` for every instance (FR-003, FR-008, FR-010, FR-017): reads the
//! Deployment, its pod, Secrets and volume claim through the [`Cluster`] port, builds objects only
//! with `pod::build` from the template's settings (FR-005), the pod wrapped in the instance's
//! Deployment (#2794), and writes the status. One pass is [`reconcile_all`]; the listener runs it
//! on every watch wake-up and at least every [`RESYNC`].

use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;

use micold_core::fleet::daemon_instance::crd::{GROUP, INSTANCE_KIND, VERSION};
use micold_core::fleet::daemon_instance::reconcile::{
    plan, Action, Claim, Observed, Place, PodStamp, PodState, ProjectValues,
};
use micold_core::fleet::daemon_instance::spec::Role;
use micold_core::fleet::daemon_instance::termination::container_restarts;
use micold_core::fleet::daemon_instance::worker_settings::PodValues;
use micold_core::fleet::daemon_instance::{names, retry, room, workload};
use micold_core::fleet::daemon_instance::{
    DaemonInstanceStatus, Phase, Reason, TemplateEnv, Termination, WorkerSettingsSpec,
};
use micold_core::fleet::provisioning::pod::{self, EnrollInputs, PodInputs};
use micold_core::fleet::provisioning::{FailureCause, KubernetesSettings};
use micold_core::fleet::worker_file::WorkerFile;
use serde_json::{json, Value};

use super::store::{InstanceObject, InstanceStore, TemplateObject};
use super::token_client::{TokenAnswer, TokenSource};
use crate::fleet::provisioning::cluster::{Cluster, ClusterError, ObjectKind, ObjectView};
use crate::fleet::provisioning::pod::{classify_pod, PodProgress};

/// The longest wait between two full passes (research D4).
pub const RESYNC: Duration = Duration::from_secs(30);

/// How soon an instance whose reconcile failed is tried again.
pub const RETRY: Duration = Duration::from_secs(5);

/// What the executor needs besides the cluster.
pub struct Executor {
    /// The custom resources.
    pub store: Arc<dyn InstanceStore>,
    /// Deployments, pods, volume claims and Secrets.
    pub cluster: Arc<dyn Cluster>,
    /// Enrolment tokens.
    pub tokens: Arc<dyn TokenSource>,
    /// The sessions namespace.
    pub namespace: String,
    /// The in-cluster URL the daemon dials.
    pub advertise_url: String,
    /// The orchestrator's enrollment URL, for a daemon whose certificate expired (#3064).
    pub enroll_url: String,
    /// The image of the init containers.
    pub helper_image: String,
    /// The claims keep their directory when they are made again (the local stack, BUG-2829): a new
    /// claim is not told to the orchestrator as an emptied volume; the pod's `identity` init
    /// container finds out.
    pub volumes_persist: bool,
    /// Unix seconds now, for `lastTransitionTime`.
    pub wall_secs: fn() -> u64,
}

/// Appends the template's environment (#2722) to the pod's `daemon` container, after the variables
/// the pod builder sets (`DaemonTemplateSpec::refusal` keeps those out of a template). A name the
/// builder also sets (`LANG`) takes the template's value.
fn add_template_env(pod: &mut Value, env: &[TemplateEnv]) {
    if env.is_empty() {
        return;
    }
    let Some(containers) = pod["spec"]["containers"].as_array_mut() else {
        return;
    };
    for container in containers.iter_mut().filter(|c| c["name"] == "daemon") {
        if !container["env"].is_array() {
            container["env"] = json!([]);
        }
        if let Some(list) = container["env"].as_array_mut() {
            list.retain(|set| !env.iter().any(|v| set["name"] == v.name.as_str()));
            list.extend(
                env.iter()
                    .map(|v| json!({"name": v.name, "value": v.value})),
            );
        }
    }
}

/// Whether the check of the volume's certificate ran and failed (not: could not be pulled).
fn identity_missing(status: &Value) -> bool {
    let inits = status["initContainerStatuses"].as_array();
    inits.into_iter().flatten().any(|c| {
        // The run `classify_pod` looks at: the current one, or the failed one while the container
        // waits to restart (an earlier failure of a container that later passed is not it).
        let terminated = if c["state"]["terminated"].is_object() {
            &c["state"]["terminated"]
        } else if c["state"]["waiting"]["reason"] == "CrashLoopBackOff" {
            &c["lastState"]["terminated"]
        } else {
            &Value::Null
        };
        c["name"] == pod::IDENTITY_CONTAINER && terminated["exitCode"].as_i64().unwrap_or(0) == 1
    })
}

fn pod_state(status: &Value) -> PodState {
    for c in status["containerStatuses"].as_array().into_iter().flatten() {
        match c["state"]["waiting"]["reason"].as_str().unwrap_or_default() {
            "CrashLoopBackOff" => return PodState::Failing(Reason::CrashLoop),
            "ErrImagePull" | "ImagePullBackOff" | "InvalidImageName" => {
                return PodState::Failing(Reason::ImagePull)
            }
            _ => {}
        }
    }
    match classify_pod(status) {
        PodProgress::Running => PodState::Running,
        PodProgress::Waiting | PodProgress::Stuck(_) => {
            room::unscheduled(status).map_or(PodState::Pending, |(why, _)| PodState::Failing(why))
        }
        PodProgress::Failed(_) if identity_missing(status) => {
            PodState::Failing(Reason::IdentityMissing)
        }
        PodProgress::Failed(f) if f.output.contains("Image") => {
            PodState::Failing(Reason::ImagePull)
        }
        PodProgress::Failed(f) if f.cause == FailureCause::StorageClassMissing => {
            PodState::Failing(Reason::StorageFailed)
        }
        PodProgress::Failed(_) => PodState::Failing(Reason::CrashLoop),
    }
}

/// Whether the pod will not run again.
fn ended(view: &ObjectView) -> bool {
    matches!(view.status["phase"].as_str(), Some("Succeeded" | "Failed"))
}

/// Whether Kubernetes has not acted yet on the replicas that `deployment` asks for: a pod may come
/// that is not listed (#2968). One whose status names no generation yet was not looked at.
fn still_scaled(deployment: Option<&ObjectView>) -> bool {
    deployment.is_some_and(|view| {
        let seen = view.status["observedGeneration"].as_i64();
        let behind = view
            .generation
            .is_some_and(|is| seen.is_none_or(|seen| seen < is));
        behind || view.status["replicas"].as_i64().unwrap_or(0) > 0
    })
}

/// The state and view of the instance's current pod among the `pods` that are not being deleted:
/// the newest one (#2996 R2). Their times have whole seconds: of two in one, the one that lives.
fn current_pod<'a>(
    pods: impl Iterator<Item = &'a ObjectView>,
) -> (PodState, Option<&'a ObjectView>) {
    match pods.max_by_key(|view| (view.created, !ended(view))) {
        Some(view) => (pod_state(&view.status), Some(view)),
        None => (PodState::Absent, None),
    }
}

/// How long after the time a pod had to be gone by it is no longer waited for: on a live node it is
/// gone by then, on a lost one it stays `Terminating` (#2996 R2). It also has to cover how far this
/// clock is ahead of the API server's, which set that time.
const LOST_AFTER: u64 = 10;

/// Whether `pod` may still run at `now` (Unix seconds), and so still use the volume.
fn may_run(pod: &ObjectView, now: u64) -> bool {
    let lost = pod.gone_by.is_some_and(|at| now > at + LOST_AFTER);
    !ended(pod) && !lost
}

fn has_gate(gate: &Value) -> bool {
    gate["name"] == workload::SETTINGS_GATE
}

fn gates(pod: &ObjectView) -> &[Value] {
    let gates = pod.spec["schedulingGates"].as_array();
    gates.map_or(&[], Vec::as_slice)
}

fn on_node(pod: &ObjectView) -> bool {
    pod.spec["nodeName"].as_str().is_some_and(|n| !n.is_empty())
}

/// A pod that has ended (evicted) keeps its node's name, but nothing runs there.
fn place_of(pod: Option<&ObjectView>) -> Place {
    match pod.filter(|pod| !ended(pod)) {
        Some(pod) if on_node(pod) => Place::Bound,
        Some(pod) if gates(pod).iter().any(has_gate) => Place::Gated,
        _ => Place::Nowhere,
    }
}

fn end_of(pod: &ObjectView) -> Option<Termination> {
    Termination::of_pod(&pod.name, &pod.spec, &pod.status, pod.deleting)
}

fn stamp_of(pod: &ObjectView) -> PodStamp<'_> {
    let mark = |key: &str| pod.annotations.get(key).map(String::as_str);
    PodStamp {
        template: mark(workload::TEMPLATE_HASH),
        settings: mark(workload::SETTINGS_HASH),
        source: mark(workload::SETTINGS_SOURCE),
    }
}

fn reason_of(error: &ClusterError) -> Reason {
    match error {
        ClusterError::Quota(_) => Reason::QuotaExceeded,
        ClusterError::Invalid(m) if m.to_ascii_lowercase().contains("storage") => {
            Reason::StorageFailed
        }
        _ => Reason::Internal,
    }
}

impl Executor {
    /// One pass over every instance; the shortest requeue any asked for, capped at [`RESYNC`].
    pub async fn reconcile_all(&self) -> Result<Duration, String> {
        let pass = self.reconcile_while(|| Box::pin(async { true })).await?;
        Ok(pass.unwrap_or(RESYNC))
    }

    /// One pass that asks `still_leading` before every instance after the first, and stops
    /// (`Ok(None)`) when it says no. A failed instance is logged and retried soon; it does not end
    /// the pass. `Err` only when the instances or templates cannot be listed.
    pub async fn reconcile_while(
        &self,
        mut still_leading: impl FnMut() -> BoxFuture<'static, bool>,
    ) -> Result<Option<Duration>, String> {
        let templates = self.store.templates().await?;
        let mut instances = self.store.instances().await?;
        let mut next = RESYNC;
        for i in 0..instances.len() {
            if i > 0 && !still_leading().await {
                return Ok(None);
            }
            let mut written = None;
            let wait = match self
                .reconcile(&instances[i], &instances, &templates, &mut written)
                .await
            {
                Ok(wait) => wait,
                Err(e) => {
                    let name = &instances[i].name;
                    tracing::warn!(instance = %name, "listener: reconcile failed: {e}");
                    RETRY
                }
            };
            // Later instances of this pass see it: a rollout started here counts against
            // `rolloutConcurrency` at once.
            if written.is_some() {
                instances[i].status = written;
            }
            next = next.min(wait);
        }
        Ok(Some(next))
    }

    /// The object `name` of `kind`, when it exists and carries the label of `instance`.
    async fn owned(
        &self,
        kind: ObjectKind,
        name: &str,
        instance: &str,
    ) -> Result<Option<ObjectView>, String> {
        let view = self
            .cluster
            .get(kind, name)
            .await
            .map_err(|e| format!("{e:?}"))?;
        Ok(view
            .filter(|v| v.labels.get(names::INSTANCE_LABEL).map(String::as_str) == Some(instance)))
    }

    async fn exists(&self, kind: ObjectKind, name: &str, instance: &str) -> Result<bool, String> {
        Ok(self.owned(kind, name, instance).await?.is_some())
    }

    async fn reconcile(
        &self,
        instance: &InstanceObject,
        all: &[InstanceObject],
        templates: &[TemplateObject],
        written: &mut Option<DaemonInstanceStatus>,
    ) -> Result<Duration, String> {
        let objects = pod::names(&instance.spec.daemon_id);
        let template = templates
            .iter()
            .find(|t| t.name == instance.spec.template_ref.name);
        let deployment = self
            .owned(ObjectKind::Deployment, &objects.pod, &instance.name)
            .await?;
        let workload = deployment
            .as_ref()
            .map(|v| workload::observe(v.generation, v.replicas, &v.status));
        let pods = self
            .cluster
            .list(ObjectKind::Pod, &names::selector(&instance.name))
            .await
            .map_err(|e| format!("{e:?}"))?;
        // #2689 named its bare pod like the instance; a Deployment's pods carry a suffix.
        // A terminating one still counts: the Deployment waits until it is gone (one identity).
        let bare = pods.iter().find(|p| p.name == objects.pod);
        // A killed pod terminates while Kubernetes starts its replacement: only the live one is
        // the instance's pod (#2794 B2).
        let (pod, current) =
            current_pod(pods.iter().filter(|p| p.name != objects.pod && !p.deleting));
        // One that has ended no longer says why the daemon is away once the quota refuses the next.
        let refused = workload.is_some_and(|w| w.quota_refused);
        let replaced = refused && current.is_some_and(ended);
        let pod = if replaced { PodState::Absent } else { pod };
        // Why it is not on a node, or was not made at all, in the cluster's own words.
        let pod_detail = match (current.filter(|_| !replaced), &deployment) {
            (Some(view), _) => room::unscheduled(&view.status).map(|(_, said)| said),
            (None, Some(made)) => room::quota_refusal(&made.status),
            (None, None) => None,
        };
        // Read after the pods: a pod that is seen and was made after a value was confirmed is so
        // held against that value (#2996 FR-027).
        let settings = self.project_values(instance).await;
        let (place, now) = (place_of(current), (self.wall_secs)());
        let others_run = pods
            .iter()
            .filter(|p| current.is_none_or(|c| c.name != p.name))
            .any(|p| may_run(p, now));
        let next_pod = deployment.as_ref().map(|v| &v.spec["template"]);
        let secrets = self
            .exists(ObjectKind::Secret, &objects.config, &instance.name)
            .await?
            || self
                .exists(ObjectKind::Secret, &objects.enroll, &instance.name)
                .await?;
        let claim_view = self
            .owned(ObjectKind::Pvc, &objects.pvc, &instance.name)
            .await?;
        let claim = claim_view.as_ref().and_then(|v| {
            Some(Claim {
                size: v.spec["resources"]["requests"]["storage"].as_str()?,
                class_name: v.spec["storageClassName"].as_str(),
            })
        });
        let siblings = || {
            all.iter()
                .filter(|o| o.name != instance.name && !o.deleting)
                .filter(|o| o.spec.template_ref.name == instance.spec.template_ref.name)
                .filter_map(|o| o.status.as_ref())
        };
        let others_counted = siblings().filter(|s| s.counts()).count() as u32;
        let others_rolling = siblings().filter(|s| rolling(s)).count() as u32;
        let observed = Observed {
            generation: instance.generation,
            deleting: instance.deleting,
            has_finalizer: instance.has_finalizer,
            template: template.map(|t| (&t.spec, t.generation)),
            others_counted,
            others_rolling,
            workload,
            workload_hash: deployment.as_ref().and_then(|v| workload::hash_of(&v.spec)),
            workload_settings: next_pod
                .and_then(|pod| pod["metadata"]["annotations"][workload::SETTINGS_HASH].as_str()),
            wanted: next_pod.and_then(|pod| {
                workload::settings_in(&pod["metadata"]["annotations"], &pod["spec"])
            }),
            settings: match &settings {
                Ok(values) => ProjectValues::Known(values.as_ref()),
                Err(()) => ProjectValues::Unreadable,
            },
            place,
            pod_stamp: current.map(stamp_of).unwrap_or_default(),
            applied: current
                .filter(|pod| on_node(pod))
                .and_then(|pod| workload::settings_in(&json!(pod.annotations), &pod.spec)),
            others_run,
            pod_left: pods.iter().any(|p| !ended(p)) || still_scaled(deployment.as_ref()),
            claim,
            pod,
            pod_detail: pod_detail.as_deref(),
            pod_name: current.map(|view| view.name.as_str()),
            pod_restarts: current.map_or(0, |view| container_restarts(&view.status)),
            pod_created: current.map_or(0, |view| view.created),
            last_end: pods.iter().map(end_of).fold(None, Termination::newest),
            bare_pod: bare.is_some(),
            bare_pod_deleting: bare.is_some_and(|p| p.deleting),
            secrets,
            pvc: claim_view.is_some(),
            pvc_deleting: claim_view.as_ref().is_some_and(|v| v.deleting),
            volumes_persist: self.volumes_persist,
        };
        let mut wait = RESYNC;
        for action in plan(&instance.spec, instance.status.as_ref(), &observed) {
            match action {
                Action::AddFinalizer => self.store.set_finalizer(&instance.name, true).await?,
                Action::RemoveFinalizer => self.store.set_finalizer(&instance.name, false).await?,
                Action::DeleteBarePod => self.delete(ObjectKind::Pod, &objects.pod).await,
                Action::DeleteWorkload => {
                    self.delete(ObjectKind::Deployment, &objects.pod).await;
                    wait = wait.min(Duration::from_secs(2));
                }
                Action::DeleteOwned { keep_pvc } => {
                    self.delete(ObjectKind::Deployment, &objects.pod).await;
                    self.delete(ObjectKind::Pod, &objects.pod).await;
                    self.delete(ObjectKind::Secret, &objects.config).await;
                    self.delete(ObjectKind::Secret, &objects.enroll).await;
                    if !keep_pvc {
                        self.delete(ObjectKind::Pvc, &objects.pvc).await;
                    }
                    wait = wait.min(Duration::from_secs(2));
                }
                Action::OpenGate => {
                    let Some(pod) = current else { continue };
                    self.open_gate(pod).await?;
                }
                Action::ScaleWorkload { replicas } => {
                    let patch = json!({"spec": {"replicas": replicas}});
                    self.cluster
                        .patch(ObjectKind::Deployment, &objects.pod, &patch)
                        .await
                        .map_err(|e| format!("{e:?}"))?;
                }
                Action::ApplyWorkload {
                    settings,
                    pvc,
                    replicas,
                    hash,
                    values,
                } => {
                    let env = template.map_or(&[][..], |t| t.spec.env.as_slice());
                    let made = Made {
                        settings: &settings,
                        env,
                        hash: &hash,
                        values: values.as_ref(),
                    };
                    let target = Target::Create { pvc, replicas };
                    if let Err(reason) = self.apply(instance, &made, target).await {
                        return self
                            .apply_failed(instance, &observed, Phase::Pending, reason, written)
                            .await;
                    }
                }
                Action::UpdateWorkload {
                    settings,
                    hash,
                    values,
                    phase,
                } => {
                    let env = template.map_or(&[][..], |t| t.spec.env.as_slice());
                    let old = deployment.as_ref().map_or(&Value::Null, |v| &v.spec);
                    let made = Made {
                        settings: &settings,
                        env,
                        hash: &hash,
                        values: values.as_ref(),
                    };
                    let target = Target::Update(old);
                    if let Err(reason) = self.apply(instance, &made, target).await {
                        return self
                            .apply_failed(instance, &observed, phase, reason, written)
                            .await;
                    }
                }
                Action::SetStatus(status) => {
                    // A status is planned only when it changes: not said again on every pass.
                    if status.reason == Some(Reason::TemplateInvalid) {
                        let message = status.message.as_deref().unwrap_or_default();
                        let template = &instance.spec.template_ref.name;
                        tracing::warn!(instance = %instance.name, %template, "listener: {message}");
                    }
                    self.write_status(instance, (*status).clone()).await?;
                    *written = Some(*status);
                }
                Action::RequeueAfter(after) => wait = wait.min(after),
            }
        }
        Ok(wait)
    }

    /// The project's values for `instance`: none for one that names none. `Err` when they cannot be
    /// read, which is logged here.
    async fn project_values(
        &self,
        instance: &InstanceObject,
    ) -> Result<Option<WorkerSettingsSpec>, ()> {
        let Some(named) = &instance.spec.worker_settings_ref else {
            return Ok(None);
        };
        self.store.worker_settings(&named.name).await.map_err(|e| {
            let (instance, settings) = (&instance.name, &named.name);
            tracing::warn!(%instance, %settings, "listener: the worker settings cannot be read: {e}");
        })
    }

    /// Take the listener's gate from `pod`, and leave those of others.
    async fn open_gate(&self, pod: &ObjectView) -> Result<(), String> {
        let others: Vec<&Value> = gates(pod).iter().filter(|g| !has_gate(g)).collect();
        let patch = json!({"spec": {"schedulingGates": others}});
        match self.cluster.patch(ObjectKind::Pod, &pod.name, &patch).await {
            // It has gone since: its replacement is looked at in its turn.
            Ok(_) | Err(ClusterError::NotFound) => Ok(()),
            Err(e) => Err(format!("the gate of pod {} stays shut: {e:?}", pod.name)),
        }
    }

    /// An apply or update that failed for `reason`: the instance stays in `phase` with the reason,
    /// one more attempt counted, and is tried again after the backoff.
    async fn apply_failed(
        &self,
        instance: &InstanceObject,
        observed: &Observed<'_>,
        phase: Phase,
        reason: Reason,
        written: &mut Option<DaemonInstanceStatus>,
    ) -> Result<Duration, String> {
        let prev = instance.status.as_ref();
        let attempts = prev.map_or(0, |s| s.attempts) + 1;
        let mut failed = DaemonInstanceStatus {
            attempts,
            observed_generation: Some(instance.generation),
            workload_name: prev.and_then(|s| s.workload_name.clone()),
            template_generation: prev.and_then(|s| s.template_generation),
            template_hash: prev.and_then(|s| s.template_hash.clone()),
            applied: prev.and_then(|s| s.applied.clone()),
            wanted: prev.and_then(|s| s.wanted.clone()),
            ..DaemonInstanceStatus::new(phase).with_reason(reason)
        };
        failed.has_ended(prev, observed);
        self.write_status(instance, failed.clone()).await?;
        *written = Some(failed);
        Ok(retry::backoff(attempts))
    }

    async fn write_status(
        &self,
        instance: &InstanceObject,
        mut status: DaemonInstanceStatus,
    ) -> Result<(), String> {
        let changed = instance
            .status
            .as_ref()
            .is_none_or(|s| s.phase != status.phase);
        if changed || status.last_transition_time.is_none() {
            status.last_transition_time =
                Some(crate::fleet::edge_controller::rfc3339((self.wall_secs)()));
        }
        self.store.set_status(&instance.name, &status).await
    }

    async fn delete(&self, kind: ObjectKind, name: &str) {
        if let Err(e) = self.cluster.delete(kind, name, None).await {
            if e != ClusterError::NotFound {
                tracing::warn!(object = name, error = ?e, "listener: delete failed");
            }
        }
    }

    /// Make the Secrets, then the claim and the Deployment ([`Target::Create`]) or the
    /// Deployment's new pod template ([`Target::Update`]), from `made`; `Err` names why not.
    async fn apply(
        &self,
        instance: &InstanceObject,
        made: &Made<'_>,
        target: Target<'_>,
    ) -> Result<(), Reason> {
        // A claim made now is empty: an enrolled daemon has lost its certificate with the old one,
        // and a pod built without enrolment would crash for ever. The orchestrator is told, and
        // replaces the daemon; this instance is removed with it. Not where claims keep their
        // directory (`volumes_persist`): the pod's identity check says what the volume holds.
        let new_volume =
            !self.volumes_persist && matches!(target, Target::Create { pvc: true, .. });
        let answer = if new_volume {
            self.tokens
                .enrollment_on_new_volume(&instance.spec.daemon_id)
                .await
        } else {
            self.tokens.enrollment(&instance.spec.daemon_id).await
        }
        .map_err(|_| Reason::EnrollmentTokenUnavailable)?;
        if new_volume && answer == TokenAnswer::AlreadyEnrolled {
            return Err(Reason::EnrollmentTokenUnavailable);
        }
        let enrollment = match &answer {
            TokenAnswer::Grant {
                enroll_url,
                ca_sha256,
                token,
            } => Some(EnrollInputs {
                enroll_url,
                ca_sha256,
                token,
            }),
            TokenAnswer::AlreadyEnrolled => None,
        };
        let worker = instance.spec.role == Role::Worker;
        // Without its values there is still what every worker's daemon does.
        let file = made.values.map(|values| values.file.clone());
        let file = file.unwrap_or_else(|| WorkerFile::of(None));
        let mut manifest = pod::build(&PodInputs {
            daemon_id: &instance.spec.daemon_id,
            daemon_name: &instance.spec.display_name,
            namespace: &self.namespace,
            settings: made.settings,
            advertise_url: &self.advertise_url,
            enroll_url: &self.enroll_url,
            helper_image: &self.helper_image,
            enrollment,
            worker: worker.then_some(&file),
        });
        if worker {
            // #2915 FR-003: without a limit of its own, a worker's is its request. A coordinator's
            // pod only requests its processor, unless its template sets a limit above (#3143).
            let resources = &mut manifest.pod["spec"]["containers"][0]["resources"];
            if resources["limits"]["cpu"].is_null() {
                resources["limits"]["cpu"] = resources["requests"]["cpu"].clone();
            }
        }
        add_template_env(&mut manifest.pod, made.env);
        let labelled = |mut body: Value| {
            body["metadata"]["labels"][names::INSTANCE_LABEL] = json!(instance.name);
            body
        };
        let owned = |body: Value| {
            let mut body = labelled(body);
            body["metadata"]["ownerReferences"] = json!([{
                "apiVersion": format!("{GROUP}/{VERSION}"),
                "kind": INSTANCE_KIND,
                "name": instance.name,
                "uid": instance.uid,
            }]);
            body
        };
        let mut bodies = vec![(ObjectKind::Secret, owned(manifest.config_secret))];
        if let Some(enroll) = manifest.enroll_secret {
            bodies.push((ObjectKind::Secret, owned(enroll)));
        }
        // The claim gets no owner reference: the garbage collector would delete it with the
        // instance and break retention `keep` (US3.5). The finalizer deletes it under `delete`.
        let (pvc, replicas) = match target {
            Target::Create { pvc, replicas } => (pvc, replicas),
            Target::Update(_) => (false, 1),
        };
        if pvc {
            bodies.push((ObjectKind::Pvc, labelled(manifest.pvc)));
        }
        let deployment = owned(workload::deployment(
            &manifest.pod,
            &instance.name,
            replicas,
            made.hash,
            made.values,
        ));
        match target {
            Target::Create { .. } => bodies.push((ObjectKind::Deployment, deployment)),
            Target::Update(old) => {
                self.create_all(instance, bodies).await?;
                let patch = workload::template_patch(old, &deployment);
                return self
                    .cluster
                    .patch(ObjectKind::Deployment, &instance.name, &patch)
                    .await
                    .map(|_| ())
                    .map_err(|e| reason_of(&e));
            }
        }
        self.create_all(instance, bodies).await
    }

    /// Create `bodies` in order; an object of ours that exists is kept, except a Secret, which is
    /// made again (a new token).
    async fn create_all(
        &self,
        instance: &InstanceObject,
        bodies: Vec<(ObjectKind, Value)>,
    ) -> Result<(), Reason> {
        for (kind, body) in bodies {
            match self.cluster.create(kind, &body).await {
                Ok(_) => {}
                // Ours from an earlier pass, or someone else's: someone else's is never adopted,
                // overwritten or deleted. Our Secrets are made again (a new token); the rest kept.
                Err(ClusterError::AlreadyExists) => {
                    let name = body["metadata"]["name"].as_str().unwrap_or_default();
                    if !self
                        .exists(kind, name, &instance.name)
                        .await
                        .map_err(|_| Reason::Internal)?
                    {
                        return Err(Reason::NameClash);
                    }
                    if kind == ObjectKind::Secret {
                        self.delete(kind, name).await;
                        self.cluster
                            .create(kind, &body)
                            .await
                            .map_err(|e| reason_of(&e))?;
                    }
                }
                Err(e) => return Err(reason_of(&e)),
            }
        }
        Ok(())
    }
}

/// What [`Executor::apply`] makes the pod from.
struct Made<'a> {
    settings: &'a KubernetesSettings,
    env: &'a [TemplateEnv],
    /// The template hash.
    hash: &'a str,
    /// A worker's.
    values: Option<&'a PodValues>,
}

/// What [`Executor::apply`] does with the Deployment.
#[derive(Clone, Copy)]
enum Target<'a> {
    /// Create it (and the claim when `pvc`) with `replicas`.
    Create { pvc: bool, replicas: u32 },
    /// Replace the pod template of the Deployment whose `spec` this is.
    Update(&'a Value),
}

/// Whether `status` holds a rollout slot of its template: rolling out (a failed rollout too, which
/// never becomes ready), or starting without a failure. A start that fails (a crash loop) is not a
/// rollout and would otherwise block the template's queue.
fn rolling(status: &DaemonInstanceStatus) -> bool {
    match status.phase {
        Phase::Creating | Phase::Starting => {
            status.reason.is_none_or(|r| r == Reason::StorageDrift)
        }
        Phase::Updating => status.reason != Some(Reason::RolloutPending),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2968: "no pod is left" is said only of a Deployment that Kubernetes has looked at.
    #[test]
    fn a_deployment_that_was_not_looked_at_may_still_make_a_pod() {
        let of = |status: Value| {
            still_scaled(Some(&ObjectView {
                generation: Some(2),
                status,
                ..ObjectView::default()
            }))
        };
        assert!(!still_scaled(None));
        assert!(of(Value::Null), "nothing was observed yet");
        assert!(of(json!({"observedGeneration": 1})));
        assert!(of(json!({"observedGeneration": 2, "replicas": 1})));
        assert!(!of(json!({"observedGeneration": 2})));
    }

    #[test]
    fn a_templates_lang_replaces_the_pods() {
        let mut pod = json!({"spec": {"containers": [{"name": "daemon",
            "env": [{"name": "HOME", "value": "/h"}, {"name": "LANG", "value": "C.UTF-8"}]}]}});
        let lang = TemplateEnv {
            name: "LANG".into(),
            value: "de_DE.UTF-8".into(),
        };
        add_template_env(&mut pod, &[lang]);
        assert_eq!(
            pod["spec"]["containers"][0]["env"],
            json!([{"name": "HOME", "value": "/h"}, {"name": "LANG", "value": "de_DE.UTF-8"}])
        );
    }

    /// A crash-looping instance that is not rolling out does not hold its template's queue; a
    /// failed rollout does (it never becomes ready).
    #[test]
    fn only_a_healthy_start_or_a_rollout_holds_a_rollout_slot() {
        let s = |phase, reason: Option<Reason>| {
            let s = DaemonInstanceStatus::new(phase);
            match reason {
                Some(r) => s.with_reason(r),
                None => s,
            }
        };
        assert!(rolling(&s(Phase::Starting, None)));
        assert!(rolling(&s(Phase::Creating, None)));
        assert!(!rolling(&s(Phase::Starting, Some(Reason::CrashLoop))));
        assert!(!rolling(&s(Phase::Creating, Some(Reason::StorageFailed))));
        // #2996: a worker's pod at its gate, on its way or held by its template.
        assert!(!rolling(&s(Phase::Starting, Some(Reason::TemplateMissing))));
        assert!(!rolling(&s(Phase::Starting, Some(Reason::TemplateInvalid))));
        assert!(!rolling(&s(Phase::Starting, Some(Reason::Unschedulable))));
        assert!(rolling(&s(Phase::Updating, None)));
        assert!(rolling(&s(Phase::Updating, Some(Reason::CrashLoop))));
        assert!(!rolling(&s(Phase::Updating, Some(Reason::RolloutPending))));
        assert!(!rolling(&s(Phase::Ready, None)));
    }

    #[test]
    fn container_waiting_reasons_map_to_reasons() {
        let waiting = |r: &str| json!({"phase": "Pending", "containerStatuses": [{"state": {"waiting": {"reason": r}}}]});
        assert_eq!(
            pod_state(&waiting("CrashLoopBackOff")),
            PodState::Failing(Reason::CrashLoop)
        );
        assert_eq!(
            pod_state(&waiting("ImagePullBackOff")),
            PodState::Failing(Reason::ImagePull)
        );
        assert_eq!(pod_state(&json!({"phase": "Running"})), PodState::Running);
        // BUG-2829: the certificate check failed now, or failed last and waits for its next run.
        for state in [
            json!({"state": {"terminated": {"exitCode": 1}}}),
            json!({"state": {"waiting": {"reason": "CrashLoopBackOff"}}, "lastState": {"terminated": {"exitCode": 1}}}),
        ] {
            let mut check = state;
            check["name"] = json!("identity");
            assert_eq!(
                pod_state(&json!({"phase": "Pending", "initContainerStatuses": [check]})),
                PodState::Failing(Reason::IdentityMissing)
            );
        }
        assert_eq!(pod_state(&json!({"phase": "Pending"})), PodState::Pending);
    }

    /// An identity check that failed once and later passed does not make a later pod failure a
    /// missing identity: `lastState` counts only while the container waits to run again.
    #[test]
    fn a_passed_identity_check_is_not_a_missing_identity() {
        let passed = json!({"name": "identity", "state": {"terminated": {"exitCode": 0}},
            "lastState": {"terminated": {"exitCode": 1}}});
        let status = json!({"phase": "Failed", "initContainerStatuses": [passed]});
        assert!(!identity_missing(&status));
        assert_ne!(
            pod_state(&status),
            PodState::Failing(Reason::IdentityMissing)
        );
    }

    fn made(name: &str, created: u64, status: Value) -> ObjectView {
        ObjectView {
            name: name.into(),
            created,
            status,
            ..ObjectView::default()
        }
    }

    /// #2996 R2: the newest pod is the instance's, whatever an older one that is still listed says;
    /// of two made in one second, the one that has not ended.
    #[test]
    fn the_current_pod_is_the_newest() {
        assert_eq!(current_pod([].iter()), (PodState::Absent, None));
        let crash = json!({"phase": "Pending", "containerStatuses": [
            {"state": {"waiting": {"reason": "CrashLoopBackOff"}}}]});
        let old = made("a", 10, crash);
        let new = made("b", 11, json!({"phase": "Running"}));
        for pods in [[old.clone(), new.clone()], [new.clone(), old.clone()]] {
            assert_eq!(current_pod(pods.iter()), (PodState::Running, Some(&new)));
        }
        let crashing = PodState::Failing(Reason::CrashLoop);
        assert_eq!(current_pod([old.clone()].iter()), (crashing, Some(&old)));
        let evicted = made("c", 11, json!({"phase": "Failed"}));
        for pods in [[evicted.clone(), new.clone()], [new.clone(), evicted]] {
            assert_eq!(current_pod(pods.iter()).1, Some(&new));
        }
    }

    #[test]
    fn a_pod_holds_the_volume_until_it_ended_or_its_time_is_well_over() {
        let mut pod = made("a", 1, json!({"phase": "Running"}));
        assert!(may_run(&pod, 1_000));
        pod.deleting = true;
        assert!(may_run(&pod, 1_000), "without a time it is not known");
        pod.gone_by = Some(990);
        assert!(may_run(&pod, 1_000), "10 seconds are not over 10 seconds");
        assert!(!may_run(&pod, 1_001));
        pod.gone_by = Some(1_030);
        assert!(may_run(&pod, 1_001));
        for ended in ["Failed", "Succeeded"] {
            pod.status = json!({"phase": ended});
            assert!(!may_run(&pod, 1_000), "{ended}");
        }
    }
}
