//! Runs `reconcile::plan` for every instance (FR-003, FR-008, FR-010, FR-017): reads the
//! Deployment, its pod, Secrets and volume claim through the [`Cluster`] port, builds objects only
//! with `pod::build` from the template's settings (FR-005), the pod wrapped in the instance's
//! Deployment (#2794), and writes the status. One pass is [`reconcile_all`]; the listener runs it
//! on every watch wake-up and at least every [`RESYNC`].

use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;

use micold_core::daemon_instance::crd::{GROUP, INSTANCE_KIND, VERSION};
use micold_core::daemon_instance::reconcile::{plan, Action, Observed, PodState};
use micold_core::daemon_instance::{names, retry, workload};
use micold_core::daemon_instance::{DaemonInstanceStatus, Phase, Reason, TemplateEnv};
use micold_core::orchestrator::provisioning::pod::{self, EnrollInputs, PodInputs};
use micold_core::orchestrator::provisioning::{FailureCause, KubernetesSettings};
use serde_json::{json, Value};

use super::store::{InstanceObject, InstanceStore, TemplateObject};
use super::token_client::{TokenAnswer, TokenSource};
use crate::orchestrator::provisioning::cluster::{Cluster, ClusterError, ObjectKind, ObjectView};
use crate::orchestrator::provisioning::pod::{classify_pod, PodProgress};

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
    /// Unix seconds now, for `lastTransitionTime`.
    pub wall_secs: fn() -> u64,
}

/// Appends the template's environment (#2722) to the pod's `daemon` container, after the variables
/// the pod builder sets (`DaemonTemplateSpec::refusal` keeps those out of a template).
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
            list.extend(
                env.iter()
                    .map(|v| json!({"name": v.name, "value": v.value})),
            );
        }
    }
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
        PodProgress::Waiting | PodProgress::Stuck(_) => PodState::Pending,
        PodProgress::Failed(f) if f.output.contains("Image") => {
            PodState::Failing(Reason::ImagePull)
        }
        PodProgress::Failed(f) if f.cause == FailureCause::StorageClassMissing => {
            PodState::Failing(Reason::StorageFailed)
        }
        PodProgress::Failed(_) => PodState::Failing(Reason::CrashLoop),
    }
}

/// The state and name of the instance's current pod among `pods`: a failing one first, so its
/// reason is reported.
fn current_pod<'a>(pods: impl Iterator<Item = &'a ObjectView>) -> (PodState, Option<String>) {
    let mut found = (PodState::Absent, None);
    for view in pods {
        let state = pod_state(&view.status);
        if found.1.is_none() || matches!(state, PodState::Failing(_)) {
            found = (state, Some(view.name.clone()));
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
        let instances = self.store.instances().await?;
        let mut next = RESYNC;
        for (i, instance) in instances.iter().enumerate() {
            if i > 0 && !still_leading().await {
                return Ok(None);
            }
            let wait = match self.reconcile(instance, &instances, &templates).await {
                Ok(wait) => wait,
                Err(e) => {
                    tracing::warn!(instance = %instance.name, "listener: reconcile failed: {e}");
                    RETRY
                }
            };
            next = next.min(wait);
        }
        Ok(Some(next))
    }

    async fn exists(&self, kind: ObjectKind, name: &str, instance: &str) -> Result<bool, String> {
        let view = self
            .cluster
            .get(kind, name)
            .await
            .map_err(|e| format!("{e:?}"))?;
        Ok(view.is_some_and(|v| {
            v.labels.get(names::INSTANCE_LABEL).map(String::as_str) == Some(instance)
        }))
    }

    async fn reconcile(
        &self,
        instance: &InstanceObject,
        all: &[InstanceObject],
        templates: &[TemplateObject],
    ) -> Result<Duration, String> {
        let objects = pod::names(&instance.spec.daemon_id);
        let template = templates
            .iter()
            .find(|t| t.name == instance.spec.template_ref.name);
        let workload = self
            .cluster
            .get(ObjectKind::Deployment, &objects.pod)
            .await
            .map_err(|e| format!("{e:?}"))?
            .filter(|v| v.labels.get(names::INSTANCE_LABEL) == Some(&instance.name))
            .map(|v| workload::observe(v.generation, v.replicas, &v.status));
        let pods = self
            .cluster
            .list(ObjectKind::Pod, &names::selector(&instance.name))
            .await
            .map_err(|e| format!("{e:?}"))?;
        // #2689 named its bare pod like the instance; a Deployment's pods carry a suffix.
        let bare_pod = pods.iter().any(|p| p.name == objects.pod);
        let (pod, pod_name) = current_pod(pods.iter().filter(|p| p.name != objects.pod));
        let secrets = self
            .exists(ObjectKind::Secret, &objects.config, &instance.name)
            .await?
            || self
                .exists(ObjectKind::Secret, &objects.enroll, &instance.name)
                .await?;
        let pvc = self
            .exists(ObjectKind::Pvc, &objects.pvc, &instance.name)
            .await?;
        let others_counted = all
            .iter()
            .filter(|o| o.name != instance.name && !o.deleting)
            .filter(|o| o.spec.template_ref.name == instance.spec.template_ref.name)
            .filter(|o| o.status.as_ref().is_some_and(DaemonInstanceStatus::counts))
            .count() as u32;
        let observed = Observed {
            generation: instance.generation,
            deleting: instance.deleting,
            has_finalizer: instance.has_finalizer,
            template: template.map(|t| (&t.spec, t.generation)),
            others_counted,
            workload,
            pod,
            pod_name: pod_name.as_deref(),
            bare_pod,
            secrets,
            pvc,
        };
        let mut wait = RESYNC;
        for action in plan(&instance.spec, instance.status.as_ref(), &observed) {
            match action {
                Action::AddFinalizer => self.store.set_finalizer(&instance.name, true).await?,
                Action::RemoveFinalizer => self.store.set_finalizer(&instance.name, false).await?,
                Action::DeleteBarePod => self.delete(ObjectKind::Pod, &objects.pod).await,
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
                } => {
                    let env = template.map_or(&[][..], |t| t.spec.env.as_slice());
                    if let Err(reason) = self.apply(instance, &settings, env, pvc, replicas).await {
                        let attempts = instance.status.as_ref().map_or(0, |s| s.attempts) + 1;
                        let failed = DaemonInstanceStatus {
                            attempts,
                            observed_generation: Some(instance.generation),
                            ..DaemonInstanceStatus::new(Phase::Pending).with_reason(reason)
                        };
                        self.write_status(instance, failed).await?;
                        return Ok(retry::backoff(attempts));
                    }
                }
                Action::SetStatus(status) => self.write_status(instance, status).await?,
                Action::RequeueAfter(after) => wait = wait.min(after),
            }
        }
        Ok(wait)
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
                Some(crate::orchestrator::edge_controller::rfc3339((self
                    .wall_secs)(
                )));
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

    /// Make the Secrets, the claim when `pvc`, and the Deployment with `replicas`; `Err` names why
    /// not.
    async fn apply(
        &self,
        instance: &InstanceObject,
        settings: &KubernetesSettings,
        env: &[TemplateEnv],
        pvc: bool,
        replicas: u32,
    ) -> Result<(), Reason> {
        let answer = self
            .tokens
            .enrollment(&instance.spec.daemon_id)
            .await
            .map_err(|_| Reason::EnrollmentTokenUnavailable)?;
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
        if pvc {
            bodies.push((ObjectKind::Pvc, labelled(manifest.pvc)));
        }
        bodies.push((
            ObjectKind::Deployment,
            owned(workload::deployment(
                &manifest.pod,
                &instance.name,
                replicas,
            )),
        ));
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

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(pod_state(&json!({"phase": "Pending"})), PodState::Pending);
    }

    fn view(name: &str, status: Value) -> ObjectView {
        ObjectView {
            name: name.into(),
            uid: String::new(),
            labels: Default::default(),
            status,
            generation: None,
            replicas: None,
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
        assert_eq!(
            current_pod([running.clone()].iter()),
            (PodState::Running, Some("a".into()))
        );
        assert_eq!(
            current_pod([running, failing].iter()),
            (PodState::Failing(Reason::CrashLoop), Some("b".into()))
        );
    }
}
