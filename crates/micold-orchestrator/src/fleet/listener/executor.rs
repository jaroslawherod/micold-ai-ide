//! Runs `reconcile::plan` for every instance (FR-003, FR-008, FR-010, FR-017): reads the
//! Deployment, its pod, Secrets and volume claim through the [`Cluster`] port, builds objects only
//! with `pod::build` from the template's settings (FR-005), the pod wrapped in the instance's
//! Deployment (#2794), and writes the status. One pass is [`reconcile_all`]; the listener runs it
//! on every watch wake-up and at least every [`RESYNC`].

use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;

use micold_core::fleet::daemon_instance::crd::{GROUP, INSTANCE_KIND, VERSION};
use micold_core::fleet::daemon_instance::reconcile::{plan, Action, Claim, Observed, PodState};
use micold_core::fleet::daemon_instance::spec::Role;
use micold_core::fleet::daemon_instance::{names, retry, room, workload};
use micold_core::fleet::daemon_instance::{DaemonInstanceStatus, Phase, Reason, TemplateEnv};
use micold_core::fleet::provisioning::pod::{self, EnrollInputs, PodInputs};
use micold_core::fleet::provisioning::{FailureCause, KubernetesSettings};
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

/// The state and view of the instance's current pod among the live `pods`: a failing one first,
/// so its reason is reported.
fn current_pod<'a>(
    pods: impl Iterator<Item = &'a ObjectView>,
) -> (PodState, Option<&'a ObjectView>) {
    let mut found = (PodState::Absent, None);
    for view in pods {
        let state = pod_state(&view.status);
        if found.1.is_none() || matches!(state, PodState::Failing(_)) {
            found = (state, Some(view));
        }
        if matches!(state, PodState::Failing(_)) {
            break;
        }
    }
    found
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
        // Why it is not on a node, or was not made at all, in the cluster's own words.
        let pod_detail = match (current, &deployment) {
            (Some(view), _) => room::unscheduled(&view.status).map(|(_, said)| said),
            (None, Some(made)) => room::quota_refusal(&made.status),
            (None, None) => None,
        };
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
            claim,
            pod,
            pod_detail: pod_detail.as_deref(),
            pod_name: current.map(|view| view.name.as_str()),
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
                } => {
                    let env = template.map_or(&[][..], |t| t.spec.env.as_slice());
                    let target = Target::Create { pvc, replicas };
                    if let Err(reason) = self.apply(instance, &settings, env, &hash, target).await {
                        return self
                            .apply_failed(instance, Phase::Pending, reason, written)
                            .await;
                    }
                }
                Action::UpdateWorkload { settings, hash } => {
                    let env = template.map_or(&[][..], |t| t.spec.env.as_slice());
                    let old = deployment.as_ref().map_or(&Value::Null, |v| &v.spec);
                    let target = Target::Update(old);
                    if let Err(reason) = self.apply(instance, &settings, env, &hash, target).await {
                        return self
                            .apply_failed(instance, Phase::Updating, reason, written)
                            .await;
                    }
                }
                Action::SetStatus(status) => {
                    self.write_status(instance, status.clone()).await?;
                    *written = Some(status);
                }
                Action::RequeueAfter(after) => wait = wait.min(after),
            }
        }
        Ok(wait)
    }

    /// An apply or update that failed for `reason`: the instance stays in `phase` with the reason,
    /// one more attempt counted, and is tried again after the backoff.
    async fn apply_failed(
        &self,
        instance: &InstanceObject,
        phase: Phase,
        reason: Reason,
        written: &mut Option<DaemonInstanceStatus>,
    ) -> Result<Duration, String> {
        let prev = instance.status.as_ref();
        let attempts = prev.map_or(0, |s| s.attempts) + 1;
        let failed = DaemonInstanceStatus {
            attempts,
            observed_generation: Some(instance.generation),
            workload_name: prev.and_then(|s| s.workload_name.clone()),
            template_generation: prev.and_then(|s| s.template_generation),
            template_hash: prev.and_then(|s| s.template_hash.clone()),
            ..DaemonInstanceStatus::new(phase).with_reason(reason)
        };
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
    /// Deployment's new pod template ([`Target::Update`]), labelled with `hash`; `Err` names why
    /// not.
    async fn apply(
        &self,
        instance: &InstanceObject,
        settings: &KubernetesSettings,
        env: &[TemplateEnv],
        hash: &str,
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
        let mut manifest = pod::build(&PodInputs {
            daemon_id: &instance.spec.daemon_id,
            daemon_name: &instance.spec.display_name,
            namespace: &self.namespace,
            settings,
            advertise_url: &self.advertise_url,
            helper_image: &self.helper_image,
            enrollment,
        });
        if instance.spec.role == Role::Worker {
            // #2915 FR-003. A coordinator's pod still only requests its processor.
            let resources = &mut manifest.pod["spec"]["containers"][0]["resources"];
            resources["limits"]["cpu"] = resources["requests"]["cpu"].clone();
        }
        add_template_env(&mut manifest.pod, env);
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
            hash,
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

    fn view(name: &str, status: Value) -> ObjectView {
        ObjectView {
            name: name.into(),
            uid: String::new(),
            labels: Default::default(),
            status,
            generation: None,
            replicas: None,
            spec: Value::Null,
            deleting: false,
        }
    }

    #[test]
    fn the_current_pod_is_a_failing_one_first() {
        assert_eq!(current_pod([].iter()), (PodState::Absent, None));
        let running = view("a", json!({"phase": "Running"}));
        let failing = view(
            "b",
            json!({"phase": "Pending", "containerStatuses": [{"state": {"waiting": {"reason": "CrashLoopBackOff"}}}]}),
        );
        let pods = [running, failing];
        assert_eq!(
            current_pod(pods[..1].iter()),
            (PodState::Running, Some(&pods[0]))
        );
        let crashing = PodState::Failing(Reason::CrashLoop);
        assert_eq!(current_pod(pods.iter()), (crashing, Some(&pods[1])));
    }
}
