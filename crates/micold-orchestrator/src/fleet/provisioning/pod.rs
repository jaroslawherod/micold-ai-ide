//! The Kubernetes pod provisioner (#1957, contracts/provisioner.md, research D1): start creates the
//! Secrets, the volume and the pod, waits for the pod to run and for its daemon to link. The daemon
//! dials the orchestrator itself with the enrollment token; nothing is copied or executed in the pod.
//! Stop deletes the pod and keeps the volume; remove deletes everything labelled for the daemon.

use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use micold_core::access::redact::scrub;
use micold_core::fleet::provisioning::pod::{
    self, EnrollInputs, PodInputs, DAEMON_LABEL, DEFAULT_HELPER_IMAGE, IDENTITY_CONTAINER,
    MANAGED_BY_LABEL, MANAGED_BY_VALUE,
};
use micold_core::fleet::provisioning::{
    validate, AllowedSecret, FailureCause, FieldError, KindSettings, ProvisionEvent,
    ProvisionFailure, ProvisionKind, Step,
};
use serde_json::Value;

use super::cluster::{Cluster, ClusterError, ObjectKind, ObjectView};
use super::{
    Availability, CreatedResource, Leftovers, MintError, Prepared, Provisioner, StartRun, Started,
    TargetState,
};
use crate::fleet::provisioned_store::ProvisionedRow;

/// How long each part of a start may take (FR-007).
#[derive(Debug, Clone, Copy)]
pub struct StepBounds {
    /// One cluster call.
    pub call: Duration,
    /// From the pod's creation until it runs.
    pub pod: Duration,
    /// From the pod running until its daemon linked.
    pub link: Duration,
    /// How long an unschedulable pod may stay so before the start fails.
    pub grace: Duration,
    /// Between two looks at the pod.
    pub poll: Duration,
}

impl Default for StepBounds {
    fn default() -> Self {
        Self {
            call: Duration::from_secs(30),
            pod: Duration::from_secs(240),
            link: Duration::from_secs(120),
            grace: Duration::from_secs(45),
            poll: Duration::from_secs(2),
        }
    }
}

/// What the pod provisioner is configured with.
pub struct PodConfig {
    /// The one sessions namespace.
    pub namespace: String,
    /// The in-cluster URL the daemon dials (FR-015).
    pub advertise_url: String,
    /// The orchestrator's enrollment URL, for a daemon whose certificate expired (#3064).
    pub enroll_url: String,
    /// The image of the `seed` and `clone` init containers.
    pub helper_image: String,
    /// The time bounds.
    pub bounds: StepBounds,
    /// Whether the kind is offered here.
    pub availability: Availability,
}

impl PodConfig {
    /// A configuration for `namespace` dialing `advertise_url` and enrolling at `enroll_url`, with the
    /// default bounds.
    pub fn new(
        namespace: &str,
        advertise_url: &str,
        enroll_url: &str,
        availability: Availability,
    ) -> Self {
        Self {
            namespace: namespace.to_owned(),
            advertise_url: advertise_url.to_owned(),
            enroll_url: enroll_url.to_owned(),
            helper_image: DEFAULT_HELPER_IMAGE.to_owned(),
            bounds: StepBounds::default(),
            availability,
        }
    }
}

/// The pod kind over a [`Cluster`].
pub struct PodProvisioner {
    cluster: Arc<dyn Cluster>,
    config: PodConfig,
}

/// Why a start without an image fails: the install names none.
const NO_IMAGE: &str = "no daemon image is configured: set MICOLD_PROVISION_POD_IMAGE, or \
                        pod_image in the [provisioning] table of the configuration file";

impl PodProvisioner {
    /// A provisioner over `cluster`.
    pub fn new(cluster: Arc<dyn Cluster>, config: PodConfig) -> Arc<Self> {
        Arc::new(Self { cluster, config })
    }

    async fn call<T>(
        &self,
        step: Step,
        cancel: &micold_core::platform::cancel::CancelToken,
        call: impl std::future::Future<Output = Result<T, ClusterError>>,
    ) -> Result<T, ProvisionFailure> {
        tokio::select! {
            () = cancel.cancelled() => Err(ProvisionFailure::new(step, FailureCause::Cancelled)),
            done = tokio::time::timeout(self.config.bounds.call, call) => match done {
                Ok(result) => result.map_err(|e| failure_of(step, e)),
                Err(_) => Err(ProvisionFailure::new(step, FailureCause::TimedOut { bound: self.config.bounds.call })),
            },
        }
    }

    /// Create one object and record it. A restart finds this daemon's own volume and secrets
    /// from the last start: the volume is kept as it is (and not recorded, so a rollback leaves
    /// it), a stale secret is replaced, and so is a pod that a start left which was cut off or was
    /// the orchestrator's own (#3074).
    async fn create(
        &self,
        run: &StartRun,
        step: Step,
        kind: ObjectKind,
        body: &Value,
    ) -> Result<ObjectView, ProvisionFailure> {
        let first = self.create_once(run, step, kind, body).await;
        let Err(failure) = first else { return first };
        let name = body["metadata"]["name"].as_str().unwrap_or_default();
        if failure.cause != FailureCause::NameClash
            || !matches!(kind, ObjectKind::Secret | ObjectKind::Pvc | ObjectKind::Pod)
        {
            return Err(failure);
        }
        let existing = self
            .call(step, &run.cancel, self.cluster.get(kind, name))
            .await?;
        match existing {
            Some(view) if is_ours(&view, &run.daemon.id) => {
                if kind == ObjectKind::Pvc {
                    return Ok(view);
                }
                self.call(
                    step,
                    &run.cancel,
                    self.delete_view(kind, &view, &run.daemon.id),
                )
                .await?;
                self.create_once(run, step, kind, body).await
            }
            _ => Err(failure),
        }
    }

    /// Create one object and record it, so a rollback removes exactly it.
    async fn create_once(
        &self,
        run: &StartRun,
        step: Step,
        kind: ObjectKind,
        body: &Value,
    ) -> Result<ObjectView, ProvisionFailure> {
        (run.events)(ProvisionEvent::Entered(step));
        let created = match self
            .call(step, &run.cancel, self.cluster.create(kind, body))
            .await
        {
            Ok(created) => created,
            Err(failure) => {
                // An abandoned request may still land: name it so the rollback looks for it.
                if matches!(
                    failure.cause,
                    FailureCause::Cancelled | FailureCause::TimedOut { .. }
                ) {
                    if let Some(name) = body["metadata"]["name"].as_str() {
                        run.ledger.record(kind.ledger_name(), name);
                    }
                }
                return Err(failure);
            }
        };
        run.ledger.record(kind.ledger_name(), &created.name);
        Ok(created)
    }

    /// Delete `name` (when it is this daemon's) and wait for it to go: a pod terminates
    /// gracefully and a claim waits for its pod, and the next start reuses the names.
    async fn delete_and_wait(
        &self,
        kind: ObjectKind,
        name: &str,
        daemon_id: &str,
    ) -> Result<(), ClusterError> {
        let Some(view) = self.cluster.get(kind, name).await? else {
            return Ok(());
        };
        // Only what this daemon's attempt made: never a same-named stranger.
        if !is_ours(&view, daemon_id) {
            return Err(ClusterError::Other("not ours".into()));
        }
        self.delete_view(kind, &view, daemon_id).await
    }

    /// Delete the listed `view` with its UID as the precondition and wait for it to go.
    async fn delete_view(
        &self,
        kind: ObjectKind,
        view: &ObjectView,
        daemon_id: &str,
    ) -> Result<(), ClusterError> {
        if !is_ours(view, daemon_id) {
            return Err(ClusterError::Other("not ours".into()));
        }
        self.cluster
            .delete(kind, &view.name, Some(&view.uid))
            .await?;
        let gone = async {
            while self.cluster.get(kind, &view.name).await?.is_some() {
                tokio::time::sleep(self.config.bounds.poll).await;
            }
            Ok::<(), ClusterError>(())
        };
        match tokio::time::timeout(self.config.bounds.pod, gone).await {
            Ok(result) => result,
            Err(_) => Err(ClusterError::Other("still terminating".into())),
        }
    }

    async fn await_pod(&self, run: &StartRun, name: &str) -> Result<(), ProvisionFailure> {
        let bounds = self.config.bounds;
        let started = tokio::time::Instant::now();
        let mut stuck_since: Option<tokio::time::Instant> = None;
        loop {
            let view = self
                .call(
                    Step::AwaitPod,
                    &run.cancel,
                    self.cluster.get(ObjectKind::Pod, name),
                )
                .await?;
            let Some(view) = view else {
                return Err(
                    ProvisionFailure::new(Step::AwaitPod, FailureCause::Internal)
                        .with_output("the pod disappeared while it was starting"),
                );
            };
            match classify_pod(&view.status) {
                PodProgress::Running => return Ok(()),
                PodProgress::Failed(failure) => return Err(failure),
                PodProgress::Stuck(failure) => {
                    let since = *stuck_since.get_or_insert_with(tokio::time::Instant::now);
                    if since.elapsed() >= bounds.grace {
                        return Err(failure);
                    }
                }
                PodProgress::Waiting => stuck_since = None,
            }
            if started.elapsed() >= bounds.pod {
                return Err(ProvisionFailure::new(
                    Step::AwaitPod,
                    FailureCause::TimedOut { bound: bounds.pod },
                ));
            }
            tokio::select! {
                () = run.cancel.cancelled() => return Err(ProvisionFailure::new(Step::AwaitPod, FailureCause::Cancelled)),
                () = tokio::time::sleep(bounds.poll) => {}
            }
        }
    }

    async fn start_pod(&self, run: StartRun) -> Result<Started, ProvisionFailure> {
        let settings = match &run.daemon.settings {
            KindSettings::Kubernetes(settings) => settings.clone(),
        };
        let id = run.daemon.id.clone();
        let names = pod::names(&id);
        (run.events)(ProvisionEvent::Entered(Step::CreateSecrets));
        if settings.image.trim().is_empty() {
            // Only the daemon that the orchestrator makes by itself can lack one (#3074).
            return Err(
                ProvisionFailure::new(Step::CreateSecrets, FailureCause::Internal)
                    .with_output(NO_IMAGE),
            );
        }
        // A sign-in secret the settings allow must exist before anything is created.
        for secret in &settings.allowed_secrets {
            if let AllowedSecret::SignIn { cli } = secret {
                let name = pod::sign_in_secret_name(cli);
                let found = self
                    .call(
                        Step::CreateSecrets,
                        &run.cancel,
                        self.cluster.get(ObjectKind::Secret, &name),
                    )
                    .await?;
                if found.is_none() {
                    return Err(ProvisionFailure::new(
                        Step::CreateSecrets,
                        FailureCause::SecretMissing { name },
                    ));
                }
            }
        }
        // A daemon that enrolled on an earlier start keeps its certificate on the kept volume: a
        // start after a stop runs it with no token (#2460 M1 C2).
        let grant = match run.minter.mint(&id).await {
            Ok(grant) => Some(grant),
            Err(MintError::Enrolled) => None,
            Err(e) => {
                return Err(
                    ProvisionFailure::new(Step::CreateSecrets, FailureCause::Internal)
                        .with_output(format!("no enrollment token: {e:?}")),
                )
            }
        };
        if grant.is_none() {
            // Made anew, its volume would hold no certificate (#3074).
            let volume = self.cluster.get(ObjectKind::Pvc, &names.pvc);
            let volume = self.call(Step::CreateVolume, &run.cancel, volume).await?;
            if volume.is_none() {
                return Err(ProvisionFailure::new(
                    Step::CreateVolume,
                    FailureCause::VolumeReplaced,
                ));
            }
        }
        // Register before the pod exists, so its link cannot be missed.
        let link = run.links.expect(&id);
        let manifest = pod::build(&PodInputs {
            daemon_id: &id,
            daemon_name: &run.daemon.name,
            namespace: &self.config.namespace,
            settings: &settings,
            advertise_url: &self.config.advertise_url,
            enroll_url: &self.config.enroll_url,
            helper_image: &self.config.helper_image,
            enrollment: grant.as_ref().map(|grant| EnrollInputs {
                enroll_url: &grant.enroll_url,
                ca_sha256: &grant.ca_sha256,
                token: grant.token.expose(),
            }),
            worker: false,
        });
        self.create(
            &run,
            Step::CreateSecrets,
            ObjectKind::Secret,
            &manifest.config_secret,
        )
        .await?;
        if let Some(enroll) = &manifest.enroll_secret {
            self.create(&run, Step::CreateSecrets, ObjectKind::Secret, enroll)
                .await?;
        }
        self.create(&run, Step::CreateVolume, ObjectKind::Pvc, &manifest.pvc)
            .await?;
        self.create(&run, Step::CreatePod, ObjectKind::Pod, &manifest.pod)
            .await?;
        (run.events)(ProvisionEvent::Entered(Step::AwaitPod));
        self.await_pod(&run, &names.pod).await?;
        (run.events)(ProvisionEvent::Entered(Step::AwaitLink));
        link.wait(self.config.bounds.link, &run.cancel).await?;
        (run.events)(ProvisionEvent::Entered(Step::VersionCheck));
        // The token is spent: the Secret holding it goes (a restart keeps the certificate).
        let _ = self
            .cluster
            .delete(ObjectKind::Secret, &names.enroll, None)
            .await;
        Ok(Started {
            target_ref: Some(names.pod),
        })
    }
}

pub(crate) enum PodProgress {
    Running,
    Waiting,
    /// A condition that may clear (scheduling, volume binding): fatal once it outlasts the grace.
    Stuck(ProvisionFailure),
    Failed(ProvisionFailure),
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// What a pod's `status` says about its start.
pub(crate) fn classify_pod(status: &Value) -> PodProgress {
    for init in status["initContainerStatuses"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let name = text(&init["name"]);
        // A restarting container reports the failed run under `lastState`.
        let terminated = if init["state"]["terminated"].is_object() {
            &init["state"]["terminated"]
        } else if text(&init["state"]["waiting"]["reason"]) == "CrashLoopBackOff" {
            &init["lastState"]["terminated"]
        } else {
            &Value::Null
        };
        let code = terminated["exitCode"].as_i64().unwrap_or(0);
        if code != 0 {
            let message = scrub(&format!(
                "init container {name} exited with {code}: {}",
                text(&terminated["message"])
            ));
            let cause = match name {
                "clone" => FailureCause::CloneFailed,
                // Its own exit code, not one of a container that was killed.
                IDENTITY_CONTAINER if code == 1 => FailureCause::VolumeReplaced,
                _ => FailureCause::Internal,
            };
            return PodProgress::Failed(
                ProvisionFailure::new(Step::AwaitPod, cause).with_output(message),
            );
        }
        let waiting = text(&init["state"]["waiting"]["reason"]);
        if matches!(
            waiting,
            "ErrImagePull" | "ImagePullBackOff" | "InvalidImageName"
        ) {
            let message = scrub(&format!(
                "init container {name}: {waiting} {}",
                text(&init["state"]["waiting"]["message"])
            ));
            return PodProgress::Failed(
                ProvisionFailure::new(Step::AwaitPod, FailureCause::Internal).with_output(message),
            );
        }
    }
    match text(&status["phase"]) {
        "Running" => return PodProgress::Running,
        "Failed" | "Succeeded" => {
            return PodProgress::Failed(
                ProvisionFailure::new(Step::AwaitPod, FailureCause::Internal)
                    .with_output(scrub(text(&status["message"]))),
            )
        }
        _ => {}
    }
    for condition in status["conditions"].as_array().into_iter().flatten() {
        if text(&condition["type"]) == "PodScheduled" && text(&condition["status"]) == "False" {
            let message = scrub(text(&condition["message"]));
            let lower = message.to_ascii_lowercase();
            let cause = if lower.contains("persistentvolumeclaim") || lower.contains("storageclass")
            {
                FailureCause::StorageClassMissing
            } else if lower.contains("quota") {
                FailureCause::QuotaExceeded
            } else {
                FailureCause::PodUnschedulable
            };
            return PodProgress::Stuck(
                ProvisionFailure::new(Step::AwaitPod, cause).with_output(message),
            );
        }
    }
    PodProgress::Waiting
}

/// The failure a refused cluster call is.
fn failure_of(step: Step, error: ClusterError) -> ProvisionFailure {
    match error {
        ClusterError::Forbidden { verb, resource } => {
            ProvisionFailure::new(step, FailureCause::RbacDenied { verb, resource })
        }
        ClusterError::Quota(message) => {
            ProvisionFailure::new(step, FailureCause::QuotaExceeded).with_output(scrub(&message))
        }
        ClusterError::AlreadyExists => ProvisionFailure::new(step, FailureCause::NameClash),
        ClusterError::Invalid(message) => {
            let lower = message.to_ascii_lowercase();
            let cause = if lower.contains("storageclass") || lower.contains("storage class") {
                FailureCause::StorageClassMissing
            } else {
                FailureCause::Internal
            };
            ProvisionFailure::new(step, cause).with_output(scrub(&message))
        }
        ClusterError::NotFound => {
            ProvisionFailure::new(step, FailureCause::Internal).with_output("not found")
        }
        ClusterError::Other(message) => {
            ProvisionFailure::new(step, FailureCause::Internal).with_output(scrub(&message))
        }
    }
}

/// The selector of every object of `daemon_id`.
fn selector_of(daemon_id: &str) -> String {
    pod::labels(daemon_id)
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn is_ours(view: &ObjectView, daemon_id: &str) -> bool {
    let value = pod::labels(daemon_id);
    [MANAGED_BY_LABEL, DAEMON_LABEL]
        .iter()
        .all(|k| view.labels.get(*k) == value.get(*k))
        && view.labels.get(MANAGED_BY_LABEL).map(String::as_str) == Some(MANAGED_BY_VALUE)
}

impl Provisioner for PodProvisioner {
    fn kind(&self) -> ProvisionKind {
        ProvisionKind::Kubernetes
    }

    fn availability(&self) -> Availability {
        self.config.availability.clone()
    }

    fn validate(&self, settings: &KindSettings) -> Result<(), Vec<FieldError>> {
        // The name is the service's to check; the settings are this kind's.
        match validate("daemon", settings) {
            Ok(()) => Ok(()),
            Err(errors) => {
                let errors: Vec<FieldError> =
                    errors.into_iter().filter(|e| e.field != "name").collect();
                if errors.is_empty() {
                    Ok(())
                } else {
                    Err(errors)
                }
            }
        }
    }

    fn create<'a>(
        &'a self,
        _daemon: &'a ProvisionedRow,
    ) -> BoxFuture<'a, Result<Prepared, ProvisionFailure>> {
        Box::pin(async { Ok(Prepared::default()) })
    }

    fn start(&self, run: StartRun) -> BoxFuture<'_, Result<Started, ProvisionFailure>> {
        Box::pin(self.start_pod(run))
    }

    fn stop<'a>(
        &'a self,
        daemon: &'a ProvisionedRow,
    ) -> BoxFuture<'a, Result<(), ProvisionFailure>> {
        Box::pin(async move {
            // The pod only: the volume stays for the next start (FR-020).
            let name = pod::names(&daemon.id).pod;
            self.delete_and_wait(ObjectKind::Pod, &name, &daemon.id)
                .await
                .map_err(|e| failure_of(Step::CreatePod, e))
        })
    }

    fn remove<'a>(
        &'a self,
        daemon: &'a ProvisionedRow,
    ) -> BoxFuture<'a, Result<Leftovers, ProvisionFailure>> {
        Box::pin(async move {
            let selector = selector_of(&daemon.id);
            let mut left = Vec::new();
            for (index, kind) in [ObjectKind::Pod, ObjectKind::Pvc, ObjectKind::Secret]
                .into_iter()
                .enumerate()
            {
                let listed = match tokio::time::timeout(
                    self.config.bounds.call,
                    self.cluster.list(kind, &selector),
                )
                .await
                {
                    Ok(Ok(listed)) => listed,
                    // The first look failing means the cluster cannot be reached at all.
                    Ok(Err(error)) if index == 0 => return Err(failure_of(Step::CreatePod, error)),
                    Err(_) if index == 0 => {
                        return Err(ProvisionFailure::new(
                            Step::CreatePod,
                            FailureCause::TimedOut {
                                bound: self.config.bounds.call,
                            },
                        ))
                    }
                    _ => {
                        left.push(format!("{} (not listed)", kind.plural()));
                        continue;
                    }
                };
                for view in listed {
                    if self.delete_view(kind, &view, &daemon.id).await.is_err() {
                        left.push(view.name);
                    }
                }
            }
            Ok(Leftovers(left))
        })
    }

    fn will_delete(&self, daemon: &ProvisionedRow) -> Vec<String> {
        let n = pod::names(&daemon.id);
        vec![
            format!("pod {}", n.pod),
            format!("volume {}", n.pvc),
            format!("secret {}", n.config),
            format!("secret {}", n.enroll),
        ]
    }

    fn state<'a>(&'a self, daemon: &'a ProvisionedRow) -> BoxFuture<'a, TargetState> {
        Box::pin(async move {
            let name = pod::names(&daemon.id).pod;
            match tokio::time::timeout(
                self.config.bounds.call,
                self.cluster.get(ObjectKind::Pod, &name),
            )
            .await
            {
                Ok(Ok(Some(view))) if is_ours(&view, &daemon.id) => TargetState::Present,
                Ok(Ok(_)) => TargetState::Absent,
                _ => TargetState::Unknown,
            }
        })
    }

    fn may_run<'a>(&'a self, daemon: &'a ProvisionedRow) -> BoxFuture<'a, bool> {
        Box::pin(async move {
            let name = pod::names(&daemon.id).pod;
            match self.cluster.get(ObjectKind::Pod, &name).await {
                Ok(view) => view.is_some_and(|view| is_ours(&view, &daemon.id) && !view.deleting),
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
            let mut ordered: Vec<(ObjectKind, &str)> = created
                .iter()
                .filter_map(|c| Some((ObjectKind::from_ledger(&c.kind)?, c.name.as_str())))
                .collect();
            ordered.sort_by_key(|(kind, _)| *kind);
            let mut left = Vec::new();
            for (kind, name) in ordered {
                let step = self.delete_and_wait(kind, name, &daemon.id);
                if !matches!(
                    tokio::time::timeout(self.config.bounds.pod, step).await,
                    Ok(Ok(()))
                ) {
                    left.push(name.to_owned());
                }
            }
            if left.is_empty() {
                Ok(())
            } else {
                Err(left)
            }
        })
    }
}

/// Whether the pod kind is offered: the chart switched the provisioner on (it names the sessions
/// namespace) and the pod has a ServiceAccount token. The SQL store is the service's own
/// precondition: without it there is no provisioning service at all.
pub fn availability(namespace: Option<&str>, has_service_account_token: bool) -> Availability {
    match (
        namespace.filter(|n| !n.is_empty()),
        has_service_account_token,
    ) {
        (None, _) => Availability::Unavailable(
            "the pod provisioner is not switched on in the chart (provisioner.enabled)".into(),
        ),
        (Some(_), false) => Availability::Unavailable(
            "the orchestrator has no service account token to create pods with".into(),
        ),
        (Some(_), true) => Availability::Offered,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_clone_in_crash_loop_backoff_fails_with_its_exit_code() {
        let status = json!({"initContainerStatuses": [{
            "name": "clone",
            "state": {"waiting": {"reason": "CrashLoopBackOff"}},
            "lastState": {"terminated": {"exitCode": 128, "message": "fatal: not found"}},
        }]});
        match classify_pod(&status) {
            PodProgress::Failed(failure) => {
                assert!(matches!(failure.cause, FailureCause::CloneFailed));
            }
            _ => panic!("expected a failed start"),
        }
    }

    #[test]
    fn a_running_pod_with_clean_init_containers_is_running() {
        let status = json!({"phase": "Running", "initContainerStatuses": [{
            "name": "clone", "state": {"terminated": {"exitCode": 0}}}]});
        assert!(matches!(classify_pod(&status), PodProgress::Running));
    }
}
