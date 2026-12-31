//! The listener's decision for one instance (FR-003, FR-008, FR-010, FR-017; #2794 M1): from the
//! instance, its template and what the cluster holds, the actions to take. Pure; the listener's
//! executor runs the actions and stamps `lastTransitionTime`. An instance runs as one Deployment
//! ([`super::workload`]); Kubernetes, not the listener, replaces its pod. A template change rolls
//! out by patching the Deployment's pod template, at most `rolloutConcurrency` instances of a
//! template at once (#2794 M2). A worker's pod also has its project's values (#2996): a change of
//! them never touches a pod on a node; the next pod waits at its gate until it is made from them.

use std::time::Duration;

use super::spec::{
    apart, settings_for, AppliedSettings, DaemonInstanceSpec, DaemonInstanceStatus,
    DaemonTemplateSpec, Phase, Reason, Retention, Role,
};
use super::termination::{count, CountedPod, Termination};
use super::worker_settings::{
    kept_pod_values, pod_source, pod_values, PodValues, WorkerSettingsSpec,
};
use super::workload::template_hash;
pub use super::workload::Workload;
use crate::fleet::provisioning::KubernetesSettings;

/// How soon an instance whose pod is being made or starting is looked at again, so `Ready`
/// follows the pod within seconds rather than at the next resync.
pub const STARTING_POLL: Duration = Duration::from_secs(2);

/// How the instance's pod is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PodState {
    /// No pod.
    Absent,
    /// Scheduled or pulling; init containers running.
    Pending,
    /// Running, init containers done.
    Running,
    /// Failed or stuck for `Reason` (image pull, no node, crash loop, storage).
    Failing(Reason),
}

/// Where the instance's pod is: its newest one that is not being deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Not on a node: there is none, no node took it yet, or it has ended.
    Nowhere,
    /// Not on a node, and it waits at the gate of a worker's pod (#2996).
    Gated,
    /// Bound to a node, and not ended.
    Bound,
}

/// The project's values for a worker's pod (#2996), as they were read after its pods were: a pod
/// that is seen here is not newer than they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectValues<'a> {
    /// What the object says; `None` when there is no object.
    Known(Option<&'a WorkerSettingsSpec>),
    /// They could not be read, which is not "there are none".
    Unreadable,
}

/// What a pod says it was made from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PodStamp<'a> {
    /// The hash of the template's part.
    pub template: Option<&'a str>,
    /// The hash of the project's values in force.
    pub settings: Option<&'a str>,
    /// The hash of the same values before the cut to the limits.
    pub source: Option<&'a str>,
}

/// What the cluster holds for one instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observed<'a> {
    /// The instance's `metadata.generation`.
    pub generation: i64,
    /// Whether `metadata.deletionTimestamp` is set.
    pub deleting: bool,
    /// Whether the instance carries the listener's finalizer.
    pub has_finalizer: bool,
    /// The template and its generation, when it exists.
    pub template: Option<(&'a DaemonTemplateSpec, i64)>,
    /// Other instances of the template that count against `maxInstances`.
    pub others_counted: u32,
    /// Other instances of the template that are rolling out or not ready yet: `Creating`,
    /// `Starting`, or `Updating` without `RolloutPending`. Paces a rollout.
    pub others_rolling: u32,
    /// The instance's Deployment, when it exists.
    pub workload: Option<Workload>,
    /// The template hash on that Deployment's pod template (none on an M1 Deployment).
    pub workload_hash: Option<&'a str>,
    /// The hash of the project's values on that pod template (#2996; none for a coordinator).
    pub workload_settings: Option<&'a str>,
    /// What the next pod is made from, as that pod template says it.
    pub wanted: Option<AppliedSettings>,
    /// The project's values (a worker only).
    pub settings: ProjectValues<'a>,
    /// Where the pod is.
    pub place: Place,
    /// What the pod says it was made from.
    pub pod_stamp: PodStamp<'a>,
    /// What the pod is made from, when it is bound to a node, also after it has ended.
    pub applied: Option<AppliedSettings>,
    /// Whether another pod of the instance may still use the volume: it has not ended, and the
    /// time it had to go is not over.
    pub others_run: bool,
    /// Whether a pod of the instance is there that has not ended, one that terminates or is on a
    /// lost node included (#2968).
    pub pod_left: bool,
    /// The instance's volume claim as made, when it exists, for storage drift.
    pub claim: Option<Claim<'a>>,
    /// The Deployment's pod, only for failure reasons.
    pub pod: PodState,
    /// Why that pod is not up, in the cluster's own words, when it said so.
    pub pod_detail: Option<&'a str>,
    /// That pod's name.
    pub pod_name: Option<&'a str>,
    /// How often that pod's container started again.
    pub pod_restarts: u32,
    /// When that pod was made, in Unix seconds.
    pub pod_created: u64,
    /// The newest end of a container among all pods of the instance.
    pub last_end: Option<Termination>,
    /// A bare pod #2689 made (M7), which the Deployment replaces; a terminating one counts.
    pub bare_pod: bool,
    /// Whether that bare pod is already terminating.
    pub bare_pod_deleting: bool,
    /// Whether any of the instance's Secrets exist.
    pub secrets: bool,
    /// Whether the instance's volume claim exists.
    pub pvc: bool,
    /// Whether that claim is being deleted (`Terminating` while a pod still uses it).
    pub pvc_deleting: bool,
    /// Whether a claim that is made again finds the files of the last one (the local stack).
    pub volumes_persist: bool,
}

/// What an existing volume claim asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Claim<'a> {
    /// `spec.resources.requests.storage`.
    pub size: &'a str,
    /// `spec.storageClassName`.
    pub class_name: Option<&'a str>,
}

/// One step for the executor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Add the listener's finalizer.
    AddFinalizer,
    /// Create the Secrets, the volume claim when absent, and the Deployment from `settings`.
    ApplyWorkload {
        /// The pod's settings, from the template only (FR-005).
        settings: KubernetesSettings,
        /// Whether the volume claim must be created (absent) or reused.
        pvc: bool,
        /// The Deployment's replicas.
        replicas: u32,
        /// The template hash for the pod template.
        hash: String,
        /// A worker's values, for the marks on its pod template.
        values: Option<PodValues>,
    },
    /// Replace the Deployment's pod template with one built from `settings`: Kubernetes rolls the
    /// pod. The Secrets are made again as for `ApplyWorkload`; the claim is kept.
    UpdateWorkload {
        /// The pod's settings, from the template only (FR-005).
        settings: KubernetesSettings,
        /// The template hash for the pod template.
        hash: String,
        /// A worker's values, for the marks on its pod template.
        values: Option<PodValues>,
        /// The phase the instance is in until that is done.
        phase: Phase,
    },
    /// Let the instance's pod past its gate (#2996).
    OpenGate,
    /// Set the Deployment's replicas: 0 suspends, 1 resumes on the same claim.
    ScaleWorkload {
        /// The replicas.
        replicas: u32,
    },
    /// Delete the bare pod #2689 made; the claim and Secrets stay for the Deployment (migration).
    DeleteBarePod,
    /// Delete the Deployment only: its claim was deleted, and its pods would hold it.
    DeleteWorkload,
    /// Delete the Deployment, any bare pod and the Secrets, and the volume claim unless `keep_pvc`.
    DeleteOwned {
        /// Retention `keep`.
        keep_pvc: bool,
    },
    /// Remove the finalizer: everything is released.
    RemoveFinalizer,
    /// Write this status.
    SetStatus(Box<DaemonInstanceStatus>),
    /// Look again after this long.
    RequeueAfter(Duration),
}

impl PodStamp<'_> {
    /// Whether the pod is made from the template's part `hash` and `values`.
    fn is(&self, hash: &str, values: Option<&PodValues>) -> bool {
        self.template == Some(hash) && self.settings == values.map(|v| v.settings_hash.as_str())
    }
}

/// What the instance's pod is to be made from now.
struct Made<'a> {
    template: &'a DaemonTemplateSpec,
    generation: i64,
    settings: KubernetesSettings,
    /// Of the template's part alone: a project's value rolls nothing out (#2996 R3).
    hash: String,
    /// A worker's, when they are known.
    values: Option<PodValues>,
}

impl<'a> Made<'a> {
    /// From a `template` that is no [`DaemonTemplateSpec::refusal`], and for a worker the
    /// project's values, with the sizes of `kept` when it keeps its last size (#3079).
    fn of(
        (template, generation): (&'a DaemonTemplateSpec, i64),
        role: Role,
        project: ProjectValues<'_>,
        kept: Option<&AppliedSettings>,
    ) -> Self {
        let mut settings = settings_for(template, role);
        let hash = template_hash(&settings, &template.env);
        let values = match (role, project) {
            (Role::Worker, ProjectValues::Known(values)) => kept
                .and_then(|last| kept_pod_values(values, template, last))
                .or_else(|| pod_values(values, template)),
            _ => None,
        };
        if let Some(values) = &values {
            settings.memory_bytes = values.memory_request_bytes;
            settings.memory_limit_bytes =
                apart(Some(values.memory_bytes), values.memory_request_bytes);
            settings.cpu_milli = values.cpu_request_milli;
            settings.cpu_limit_milli = apart(Some(values.cpu_milli), values.cpu_request_milli);
        }
        Self {
            template,
            generation,
            settings,
            hash,
            values,
        }
    }

    /// Whether the Deployment's pod template is made from this.
    fn is_in(&self, observed: &Observed<'_>) -> bool {
        let there = PodStamp {
            template: observed.workload_hash,
            settings: observed.workload_settings,
            source: None,
        };
        there.is(&self.hash, self.values.as_ref())
    }

    fn update(&self, phase: Phase) -> Action {
        Action::UpdateWorkload {
            settings: self.settings.clone(),
            hash: self.hash.clone(),
            values: self.values.clone(),
            phase,
        }
    }

    /// `next` once the pod template is made from this.
    fn told(&self, mut next: DaemonInstanceStatus) -> DaemonInstanceStatus {
        next.template_generation = Some(self.generation);
        next.template_hash = Some(self.hash.clone());
        next.wanted = self.values.as_ref().map(AppliedSettings::from);
        next
    }
}

impl DaemonInstanceStatus {
    /// Take over what `prev` says of the ends and restarts of the instance's container, with what
    /// is `observed` now: every status has it, also one that says that a write failed (#2996).
    pub fn has_ended(&mut self, prev: Option<&Self>, observed: &Observed<'_>) {
        let known = prev.and_then(|p| p.last_termination.clone());
        self.last_termination = Termination::newest(known, observed.last_end.clone());
        let pod = observed.pod_name.map(|name| CountedPod {
            name: name.to_owned(),
            restarts: observed.pod_restarts,
            created: observed.pod_created,
        });
        let counted = prev.and_then(|p| p.counted_pod.clone());
        (self.restarts, self.counted_pod) = count(prev.and_then(|p| p.restarts), counted, pod);
    }
}

/// The sizes that the next pod keeps (#3079): those of the last pod on a node, for a worker that
/// is told to keep them.
fn kept_size<'a>(
    spec: &DaemonInstanceSpec,
    status: &'a DaemonInstanceStatus,
) -> Option<&'a AppliedSettings> {
    status.applied.as_ref().filter(|_| spec.keep_last_size)
}

/// The actions for `spec` with last `status`, given `observed`.
pub fn plan(
    spec: &DaemonInstanceSpec,
    status: Option<&DaemonInstanceStatus>,
    observed: &Observed<'_>,
) -> Vec<Action> {
    let prev = status
        .cloned()
        .unwrap_or_else(|| DaemonInstanceStatus::new(Phase::Pending));
    let mut out = Vec::new();
    let mut set = |out: &mut Vec<Action>, mut next: DaemonInstanceStatus| {
        next.observed_generation = Some(observed.generation);
        next.pod_name = observed.pod_name.map(str::to_owned);
        // A workload that is not at 0 replicas yet may make a pod at any moment.
        let may_make = observed.workload.is_some_and(|w| w.replicas != 0);
        next.pod_left = (spec.role == Role::Worker).then_some(observed.pod_left || may_make);
        next.applied = observed.applied.clone().or_else(|| prev.applied.clone());
        let waits = observed.place != Place::Bound && !spec.suspended && !observed.deleting;
        next.wanted = next
            .wanted
            .or_else(|| observed.wanted.clone())
            .filter(|_| waits);
        next.has_ended(Some(&prev), observed);
        if next.phase == prev.phase {
            next.last_transition_time = prev.last_transition_time.clone();
        }
        if status != Some(&next) {
            out.push(Action::SetStatus(Box::new(next)));
        }
    };

    if observed.deleting {
        let keep_pvc = observed
            .template
            .is_some_and(|(t, _)| t.storage.retention == Retention::Keep);
        let leftovers = observed.workload.is_some()
            || observed.bare_pod
            || observed.pod != PodState::Absent
            || observed.secrets
            || (observed.pvc && !keep_pvc);
        if leftovers {
            set(&mut out, carry(&prev, Phase::Terminating, None));
            out.push(Action::DeleteOwned { keep_pvc });
        } else if observed.has_finalizer {
            out.push(Action::RemoveFinalizer);
        }
        return out;
    }
    if !observed.has_finalizer {
        out.push(Action::AddFinalizer);
    }
    if prev.phase == Phase::Failed {
        // A lost worker's pod must not run on over a volume that is going: a deletion that failed is
        // made again (#2915 FR-024).
        let lost = spec.role == Role::Worker && prev.reason == Some(Reason::IdentityMissing);
        let volume_gone = observed.pvc_deleting || !observed.pvc;
        if lost && volume_gone && !observed.volumes_persist && observed.workload.is_some() {
            out.push(Action::DeleteWorkload);
            out.push(Action::RequeueAfter(STARTING_POLL));
        }
        return out;
    }
    // Migration (M7 to M1): the bare pod goes first and nothing else is done while it exists,
    // terminating included, so two pods of one daemon never share its identity or its
    // `ReadWriteOnce` claim; once it is gone the Deployment follows on the same claim and Secrets.
    if observed.bare_pod {
        if !observed.bare_pod_deleting {
            out.push(Action::DeleteBarePod);
        }
        out.push(Action::RequeueAfter(STARTING_POLL));
        return out;
    }
    if spec.suspended {
        if observed.workload.is_some_and(|w| w.replicas != 0) {
            out.push(Action::ScaleWorkload { replicas: 0 });
        }
        set(&mut out, carry(&prev, Phase::Suspended, None));
        let scaled = observed.workload.is_none_or(|w| w.replicas == 0);
        if spec.role == Role::Worker && (observed.pod_left || !scaled) {
            // Its place is free only once the pod is gone (#2968).
            out.push(Action::RequeueAfter(STARTING_POLL));
        }
        return out;
    }
    // A worker's volume may hold the only copy of its work (#2915 FR-024): no empty one takes its
    // place, and `Failed` is where the listener stops, so the orchestrator finds the loss however
    // late it looks. Any phase but `Pending` says that the claim was made, and so does a workload.
    let was_made = prev.phase != Phase::Pending || observed.workload.is_some();
    if spec.role == Role::Worker
        && !observed.volumes_persist
        && (observed.pvc_deleting || (!observed.pvc && was_made))
    {
        if observed.workload.is_some() {
            out.push(Action::DeleteWorkload);
        }
        let mut next = carry(&prev, Phase::Failed, Some(Reason::IdentityMissing));
        next.message = Some("the volume is gone".to_owned());
        set(&mut out, next);
        return out;
    }
    // The claim deleted under the instance (#2460 C7): Kubernetes would start the replacement pod
    // on the `Terminating` claim, which then stays, so the daemon came back on its old area. The
    // workload goes instead and the instance is made again on a new, empty claim once the old one
    // is gone, as the bare-pod listener did: the daemon's state is lost, the orchestrator rebuilds.
    if observed.pvc_deleting || (observed.workload.is_some() && !observed.pvc) {
        if observed.workload.is_some() {
            out.push(Action::DeleteWorkload);
        }
        let mut next = carry(&prev, Phase::Creating, Some(Reason::StorageFailed));
        next.message = Some(
            "the volume claim was deleted: the instance is made again on a new, empty claim once \
             the old one is gone"
                .to_owned(),
        );
        set(&mut out, next);
        out.push(Action::RequeueAfter(STARTING_POLL));
        return out;
    }
    let Some(workload) = observed.workload else {
        apply(spec, &prev, observed, &mut out, &mut set);
        return out;
    };
    let worker = spec.role == Role::Worker;
    // Not known is not "none": no pod is made and none is let go with the wrong values (#2996).
    let unreadable = worker && observed.settings == ProjectValues::Unreadable;
    let made = observed
        .template
        .filter(|(t, _)| t.refusal().is_none())
        .map(|t| Made::of(t, spec.role, observed.settings, kept_size(spec, &prev)));
    if workload.replicas == 0 {
        // One that gave its place back needs one again (#2968).
        let full = observed
            .template
            .is_some_and(|(t, _)| observed.others_counted >= t.max_instances);
        if worker && !prev.counts() && full {
            set(
                &mut out,
                carry(&prev, Phase::Pending, Some(Reason::TemplateFull)),
            );
            out.push(Action::RequeueAfter(STARTING_POLL));
            return out;
        }
        if unreadable {
            set(&mut out, unread(&prev, Phase::Starting));
            out.push(Action::RequeueAfter(STARTING_POLL));
            return out;
        }
        let mut next = carry(&prev, Phase::Starting, None);
        // A coordinator's pod has no gate: it starts as it was and rolls out in its turn.
        if let Some(made) = made.as_ref().filter(|m| worker && !m.is_in(observed)) {
            out.push(made.update(Phase::Starting));
            next = made.told(next);
        }
        out.push(Action::ScaleWorkload { replicas: 1 });
        set(&mut out, next);
        out.push(Action::RequeueAfter(STARTING_POLL));
        return out;
    }
    let placed = observed.place == Place::Bound;
    let rolls = made
        .as_ref()
        .is_some_and(|m| observed.workload_hash != Some(m.hash.as_str()));
    if let Some(made) = made.as_ref().filter(|_| !unreadable) {
        if worker && !placed && !made.is_in(observed) {
            // Nothing runs that this could disturb, so it needs no turn, and another worker's
            // failed rollout does not keep this one away (#2996).
            let phase = if prev.phase == Phase::Updating {
                Phase::Updating
            } else {
                Phase::Starting
            };
            out.push(made.update(phase));
            set(&mut out, made.told(carry(&prev, phase, None)));
            out.push(Action::RequeueAfter(STARTING_POLL));
            return out;
        }
        if rolls {
            roll_out(&prev, observed, made, &mut out, &mut set);
            return out;
        }
    }
    if unreadable && rolls && prev.reason == Some(Reason::RolloutPending) {
        out.push(Action::RequeueAfter(STARTING_POLL));
        return out;
    }
    let gated = worker && observed.place == Place::Gated;
    // Whether the pod at the gate is the one to let go.
    let right = match (&made, observed.settings) {
        (_, ProjectValues::Unreadable) => false,
        (Some(made), _) => observed.pod_stamp.is(&made.hash, made.values.as_ref()),
        // No limits and no pod can be made out: it comes back only as it was (#2996 R3).
        (None, ProjectValues::Known(values)) => {
            let source = pod_source(values, kept_size(spec, &prev).is_some());
            observed.pod_stamp.source == Some(source.as_str())
        }
    };
    if gated && made.is_none() && !unreadable && !right {
        let (reason, why) = match observed.template.and_then(|(t, _)| t.refusal()) {
            Some(rule) => (Reason::TemplateInvalid, invalid(&rule)),
            None => (
                Reason::TemplateMissing,
                Reason::TemplateMissing.message().to_owned(),
            ),
        };
        let mut next = carry(&prev, Phase::Starting, Some(reason));
        next.message = Some(format!(
            "{why}; the project's worker settings changed since the waiting pod was made, so it \
             waits until the template is repaired"
        ));
        set(&mut out, next);
        out.push(Action::RequeueAfter(STARTING_POLL));
        return out;
    }
    // The Deployment may still count a worker's pod that has just gone.
    let ready = workload.ready && (placed || !worker);
    let mut next = if ready {
        carry(&prev, Phase::Ready, None)
    } else {
        // Kubernetes retries a crash loop or a pull failure; the listener only names it, and
        // looks again soon so a recovery is seen before the resync.
        let reason = match observed.pod {
            PodState::Failing(reason) => Some(reason),
            _ if workload.quota_refused => Some(Reason::QuotaExceeded),
            _ => None,
        };
        let phase = if prev.phase == Phase::Updating {
            Phase::Updating
        } else {
            Phase::Starting
        };
        let mut next = carry(&prev, phase, reason);
        if let (Some(_), Some(detail)) = (reason, observed.pod_detail) {
            next.message = Some(detail.to_owned());
        }
        next
    };
    if let Some(made) = made.as_ref().filter(|_| !rolls) {
        next.template_generation = Some(made.generation);
        next.template_hash = Some(made.hash.clone());
        if let (None, Some(message)) = (next.reason, drift(made.template, observed.claim)) {
            next = next.with_reason(Reason::StorageDrift);
            next.message = Some(message);
        }
    }
    set(&mut out, next);
    if gated && right && !observed.others_run {
        out.push(Action::OpenGate);
    }
    if !ready || (unreadable && rolls) {
        out.push(Action::RequeueAfter(STARTING_POLL));
    }
    out
}

/// A template change for a running instance: its pod template is replaced now, or it waits
/// (`RolloutPending`) while `rolloutConcurrency` other instances of the template roll out or are
/// not ready. A failed rollout never becomes ready, so it holds the queue.
fn roll_out(
    prev: &DaemonInstanceStatus,
    observed: &Observed<'_>,
    made: &Made<'_>,
    out: &mut Vec<Action>,
    set: &mut impl FnMut(&mut Vec<Action>, DaemonInstanceStatus),
) {
    if observed.others_rolling >= made.template.rollout_concurrency {
        return set(
            out,
            carry(prev, Phase::Updating, Some(Reason::RolloutPending)),
        );
    }
    out.push(made.update(Phase::Updating));
    set(out, made.told(carry(prev, Phase::Updating, None)));
    out.push(Action::RequeueAfter(STARTING_POLL));
}

/// Why the template's storage is not the claim's, in plain words: a claim is never resized or
/// moved to another class by the listener, so the difference is only reported.
fn drift(template: &DaemonTemplateSpec, claim: Option<Claim<'_>>) -> Option<String> {
    let claim = claim?;
    let want = &template.storage;
    if want.size.trim() != claim.size {
        return Some(format!(
            "the template asks for storage.size {}, the volume claim has {}; a claim is not \
             resized: recreate the instance to apply it",
            want.size.trim(),
            claim.size
        ));
    }
    match want.class_name.as_deref() {
        Some(class) if Some(class) != claim.class_name => Some(format!(
            "the template asks for storage.className {class}, the volume claim has {}; a claim \
             is not moved: recreate the instance to apply it",
            claim.class_name.unwrap_or("the cluster default")
        )),
        _ => None,
    }
}

fn apply(
    spec: &DaemonInstanceSpec,
    prev: &DaemonInstanceStatus,
    observed: &Observed<'_>,
    out: &mut Vec<Action>,
    set: &mut impl FnMut(&mut Vec<Action>, DaemonInstanceStatus),
) {
    let pending = |reason| DaemonInstanceStatus {
        attempts: prev.attempts,
        ..DaemonInstanceStatus::new(Phase::Pending).with_reason(reason)
    };
    let Some((template, generation)) = observed.template else {
        return set(out, pending(Reason::TemplateMissing));
    };
    if let Some(rule) = template.refusal() {
        let mut next = pending(Reason::TemplateInvalid);
        next.message = Some(invalid(&rule));
        return set(out, next);
    }
    if !prev.counts() && observed.others_counted >= template.max_instances {
        return set(out, pending(Reason::TemplateFull));
    }
    if spec.role == Role::Worker && observed.settings == ProjectValues::Unreadable {
        // `Pending` says that no claim was ever made; one that was is not forgotten.
        let phase = if prev.phase == Phase::Pending {
            Phase::Pending
        } else {
            Phase::Creating
        };
        set(out, unread(prev, phase));
        return out.push(Action::RequeueAfter(STARTING_POLL));
    }
    let kept = kept_size(spec, prev);
    let made = Made::of((template, generation), spec.role, observed.settings, kept);
    let mut next = made.told(carry(prev, Phase::Creating, None));
    next.workload_name = Some(super::names::instance_name(&spec.daemon_id));
    out.push(Action::ApplyWorkload {
        settings: made.settings,
        pvc: !observed.pvc,
        replicas: 1,
        hash: made.hash,
        values: made.values,
    });
    set(out, next);
    out.push(Action::RequeueAfter(STARTING_POLL));
}

/// The status message for a template that breaks `rule` (#3139).
fn invalid(rule: &str) -> String {
    format!("{}: {rule}", Reason::TemplateInvalid.message())
}

/// `prev` moved to `phase`, where it waits for the project's values (#2996). Without a status the
/// orchestrator would take the listener for not running. `Internal`: a cluster whose CRDs are older
/// has no `WorkerSettings` to read, and would refuse a status with a reason it does not know.
fn unread(prev: &DaemonInstanceStatus, phase: Phase) -> DaemonInstanceStatus {
    let mut next = carry(prev, phase, Some(Reason::Internal));
    next.message = Some(
        "the project's worker settings cannot be read, so no pod is made; tried again".to_owned(),
    );
    next
}

/// `prev` moved to `phase` with `reason`, keeping the workload, generation and attempts.
fn carry(
    prev: &DaemonInstanceStatus,
    phase: Phase,
    reason: Option<Reason>,
) -> DaemonInstanceStatus {
    let base = DaemonInstanceStatus {
        workload_name: prev.workload_name.clone(),
        template_generation: prev.template_generation,
        template_hash: prev.template_hash.clone(),
        attempts: prev.attempts,
        ..DaemonInstanceStatus::new(phase)
    };
    match reason {
        Some(r) => base.with_reason(r),
        None => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::daemon_instance::spec::{ParentRef, ResourceQuantities, TemplateRef};
    use crate::fleet::daemon_instance::termination::EndReason;
    use serde_json::json;

    fn template() -> DaemonTemplateSpec {
        serde_json::from_value(json!({
            "image": "micold-daemon:1",
            "roles": {
                "coordinator": {"cpu": {"requests": "250m"}, "memory": {"requests": "256Mi"}},
                "worker": {"cpu": {"requests": "100m"}, "memory": {"requests": "128Mi"}}
            },
            "storage": {"size": "1Gi"},
            "maxInstances": 2
        }))
        .unwrap()
    }

    fn spec() -> DaemonInstanceSpec {
        DaemonInstanceSpec {
            template_ref: TemplateRef {
                name: "default".into(),
            },
            role: Role::Coordinator,
            parent: None,
            daemon_id: "d1".into(),
            display_name: "coord-1".into(),
            worker_settings_ref: None,
            suspended: false,
            keep_last_size: false,
        }
    }

    fn observed(t: &DaemonTemplateSpec) -> Observed<'_> {
        Observed {
            generation: 1,
            deleting: false,
            has_finalizer: true,
            template: Some((t, 3)),
            others_counted: 0,
            others_rolling: 0,
            workload: None,
            workload_hash: Some(hash(t)),
            workload_settings: None,
            wanted: None,
            settings: ProjectValues::Known(None),
            place: Place::Nowhere,
            pod_stamp: PodStamp::default(),
            applied: None,
            others_run: false,
            pod_left: false,
            claim: None,
            pod: PodState::Absent,
            pod_detail: None,
            pod_name: None,
            pod_restarts: 0,
            pod_created: 0,
            last_end: None,
            bare_pod: false,
            bare_pod_deleting: false,
            secrets: false,
            // A workload runs on its claim; a new instance's tests take it away.
            pvc: true,
            pvc_deleting: false,
            volumes_persist: false,
        }
    }

    /// The hash `t` gives a coordinator, as a running workload carries it.
    fn hash(t: &DaemonTemplateSpec) -> &'static str {
        let settings = settings_for(t, Role::Coordinator);
        Box::leak(template_hash(&settings, &t.env).into_boxed_str())
    }

    fn workload(replicas: u32, ready: bool) -> Option<Workload> {
        Some(Workload {
            replicas,
            ready,
            quota_refused: false,
        })
    }

    fn status(phase: Phase) -> DaemonInstanceStatus {
        DaemonInstanceStatus {
            workload_name: Some("micold-d1".into()),
            template_generation: Some(3),
            template_hash: Some(hash(&template()).into()),
            observed_generation: Some(1),
            ..DaemonInstanceStatus::new(phase)
        }
    }

    fn phase_set(actions: &[Action]) -> Option<(Phase, Option<Reason>)> {
        actions.iter().find_map(|a| match a {
            Action::SetStatus(s) => Some((s.phase, s.reason)),
            _ => None,
        })
    }

    fn applies(actions: &[Action]) -> Option<(bool, u32)> {
        actions.iter().find_map(|a| match a {
            Action::ApplyWorkload { pvc, replicas, .. } => Some((*pvc, *replicas)),
            _ => None,
        })
    }

    fn updates(actions: &[Action]) -> Option<&str> {
        actions.iter().find_map(|a| match a {
            Action::UpdateWorkload { hash, .. } => Some(hash.as_str()),
            _ => None,
        })
    }

    fn deletes_a_pod(actions: &[Action]) -> bool {
        actions
            .iter()
            .any(|a| matches!(a, Action::DeleteBarePod | Action::DeleteOwned { .. }))
    }

    #[test]
    fn a_new_instance_gets_the_finalizer_and_a_one_replica_workload() {
        let t = template();
        let mut o = observed(&t);
        o.has_finalizer = false;
        o.pvc = false;
        let actions = plan(&spec(), None, &o);
        assert_eq!(actions[0], Action::AddFinalizer);
        assert_eq!(applies(&actions), Some((true, 1)));
        assert_eq!(phase_set(&actions), Some((Phase::Creating, None)));
        let Some(Action::SetStatus(s)) = actions.iter().find(|a| matches!(a, Action::SetStatus(_)))
        else {
            panic!("{actions:?}")
        };
        assert_eq!(s.workload_name.as_deref(), Some("micold-d1"));
        assert_eq!(s.pod_name, None);
        assert_eq!(s.template_generation, Some(3));
    }

    #[test]
    fn the_phase_follows_the_workload_and_names_its_pod() {
        let t = template();
        let mut o = observed(&t);
        o.workload = workload(1, false);
        o.pod = PodState::Pending;
        let a = plan(&spec(), Some(&status(Phase::Creating)), &o);
        assert_eq!(phase_set(&a), Some((Phase::Starting, None)));
        assert!(a.contains(&Action::RequeueAfter(STARTING_POLL)));
        assert!(
            applies(&a).is_none(),
            "an existing workload is not applied again"
        );
        let a = plan(&spec(), Some(&status(Phase::Starting)), &o);
        assert_eq!(a, vec![Action::RequeueAfter(STARTING_POLL)]);
        o.workload = workload(1, true);
        o.pod = PodState::Running;
        o.pod_name = Some("micold-d1-7c9f-abcde");
        let a = plan(&spec(), Some(&status(Phase::Starting)), &o);
        let Some(Action::SetStatus(s)) = a.first() else {
            panic!("{a:?}")
        };
        assert_eq!((s.phase, s.reason), (Phase::Ready, None));
        assert_eq!(s.pod_name.as_deref(), Some("micold-d1-7c9f-abcde"));
        assert!(plan(&spec(), Some(s), &o).is_empty());
    }

    #[test]
    fn a_ready_instance_whose_pod_is_gone_waits_for_kubernetes() {
        let t = template();
        let mut o = observed(&t);
        o.pvc = true;
        o.secrets = true;
        o.workload = workload(1, false);
        let a = plan(&spec(), Some(&status(Phase::Ready)), &o);
        assert!(applies(&a).is_none());
        assert!(!deletes_a_pod(&a));
        assert_eq!(phase_set(&a), Some((Phase::Starting, None)));
    }

    #[test]
    fn a_missing_workload_is_applied_again_on_the_same_volume() {
        let t = template();
        let mut o = observed(&t);
        o.pvc = true;
        o.secrets = true;
        let a = plan(&spec(), Some(&status(Phase::Ready)), &o);
        assert_eq!(applies(&a), Some((false, 1)));
        assert_eq!(phase_set(&a), Some((Phase::Creating, None)));
    }

    /// #2460 C7: the claim deleted under a workload. The workload goes, so no pod holds the
    /// `Terminating` claim; once the claim is gone it is applied again on a new, empty one.
    #[test]
    fn a_deleted_claim_drops_the_workload_and_is_made_again_once_gone() {
        let t = template();
        let mut o = observed(&t);
        o.workload = workload(1, true);
        o.pod = PodState::Running;
        o.secrets = true;
        o.pvc = true;
        o.pvc_deleting = true;
        let a = plan(&spec(), Some(&status(Phase::Ready)), &o);
        assert!(a.contains(&Action::DeleteWorkload), "{a:?}");
        assert!(applies(&a).is_none() && updates(&a).is_none(), "{a:?}");
        assert_eq!(
            phase_set(&a),
            Some((Phase::Creating, Some(Reason::StorageFailed)))
        );
        assert!(a.contains(&Action::RequeueAfter(STARTING_POLL)));
        // The workload gone, the claim still going: nothing is applied on it.
        o.workload = None;
        o.pod = PodState::Absent;
        let a = plan(&spec(), Some(&status(Phase::Ready)), &o);
        assert!(
            applies(&a).is_none() && !a.contains(&Action::DeleteWorkload),
            "{a:?}"
        );
        // The claim gone: a new one with the workload.
        o.pvc = false;
        o.pvc_deleting = false;
        assert_eq!(
            applies(&plan(&spec(), Some(&status(Phase::Ready)), &o)),
            Some((true, 1))
        );
        // A workload whose claim is gone altogether is dropped the same way.
        o.workload = workload(0, false);
        let a = plan(&spec(), Some(&status(Phase::Suspended)), &o);
        assert!(a.contains(&Action::DeleteWorkload), "{a:?}");
        assert!(!a.contains(&Action::ScaleWorkload { replicas: 1 }), "{a:?}");
    }

    /// #2915 FR-024: a worker is not made again on an empty volume; the loss is said and stays said.
    #[test]
    fn a_workers_claim_that_is_gone_or_going_fails_the_instance_for_good() {
        let t = template();
        let mut s = spec();
        s.role = Role::Worker;
        let lost = Some((Phase::Failed, Some(Reason::IdentityMissing)));
        let cases = [
            (workload(1, true), true, true, Phase::Ready, true),
            (workload(1, false), false, false, Phase::Starting, true),
            (None, false, false, Phase::Ready, false),
            (None, false, false, Phase::Updating, false),
            (None, true, true, Phase::Creating, false),
        ];
        for (made, pvc, going, phase, drops) in cases {
            let mut o = observed(&t);
            o.workload = made;
            o.pvc = pvc;
            o.pvc_deleting = going;
            let a = plan(&s, Some(&status(phase)), &o);
            assert_eq!(phase_set(&a), lost, "{phase:?}: {a:?}");
            assert_eq!(a.contains(&Action::DeleteWorkload), drops, "{a:?}");
            assert!(applies(&a).is_none(), "{a:?}");
            let said = a.iter().find_map(|a| match a {
                Action::SetStatus(s) => Some(s.clone()),
                _ => None,
            });
            assert_eq!(
                said.as_ref().and_then(|s| s.message.as_deref()),
                Some("the volume is gone")
            );
            // A deletion of the workload that failed is made again, and nothing else is.
            let again = plan(&s, said.as_deref(), &o);
            assert_eq!(again.contains(&Action::DeleteWorkload), drops, "{again:?}");
            assert!(phase_set(&again).is_none(), "{again:?}");
            o.workload = None;
            o.pvc = false;
            assert!(plan(&s, said.as_deref(), &o).is_empty(), "nothing after it");
        }
        // One that was never made is made, and one whose files are still there is made again.
        let mut o = observed(&t);
        o.pvc = false;
        assert!(applies(&plan(&s, None, &o)).is_some());
        o.volumes_persist = true;
        assert!(applies(&plan(&s, Some(&status(Phase::Ready)), &o)).is_some());
        // A pod that is gone alone is made again on its claim.
        let mut o = observed(&t);
        o.secrets = true;
        assert_eq!(
            applies(&plan(&s, Some(&status(Phase::Ready)), &o)),
            Some((false, 1))
        );
    }

    #[test]
    fn suspend_scales_to_zero_and_resume_scales_back_on_the_volume() {
        let t = template();
        let mut o = observed(&t);
        o.workload = workload(1, true);
        o.pod = PodState::Running;
        o.pvc = true;
        let mut s = spec();
        s.suspended = true;
        let a = plan(&s, Some(&status(Phase::Ready)), &o);
        assert!(a.contains(&Action::ScaleWorkload { replicas: 0 }));
        assert!(!deletes_a_pod(&a), "no pod delete: {a:?}");
        assert!(applies(&a).is_none());
        assert_eq!(phase_set(&a), Some((Phase::Suspended, None)));
        o.workload = workload(0, false);
        o.pod = PodState::Absent;
        assert!(plan(&s, Some(&status(Phase::Suspended)), &o).is_empty());
        s.suspended = false;
        let a = plan(&s, Some(&status(Phase::Suspended)), &o);
        assert!(a.contains(&Action::ScaleWorkload { replicas: 1 }));
        assert!(applies(&a).is_none());
        assert_eq!(phase_set(&a), Some((Phase::Starting, None)));
    }

    #[test]
    fn a_bare_pod_is_deleted_before_the_workload_is_applied_once() {
        let t = template();
        let mut o = observed(&t);
        o.bare_pod = true;
        o.pod = PodState::Running;
        o.pvc = true;
        o.secrets = true;
        let mut m7 = status(Phase::Ready);
        m7.workload_name = None;
        m7.pod_name = Some("micold-d1".into());
        // The bare pod goes first; nothing is applied while it is there (one identity, RWO claim).
        let a = plan(&spec(), Some(&m7), &o);
        assert!(a.contains(&Action::DeleteBarePod), "{a:?}");
        assert!(a.contains(&Action::RequeueAfter(STARTING_POLL)), "{a:?}");
        assert!(
            applies(&a).is_none(),
            "no workload beside the bare pod: {a:?}"
        );
        // Terminating: not deleted again, and still no workload beside it.
        o.bare_pod_deleting = true;
        let a = plan(&spec(), Some(&m7), &o);
        assert!(!a.contains(&Action::DeleteBarePod), "{a:?}");
        assert!(a.contains(&Action::RequeueAfter(STARTING_POLL)), "{a:?}");
        assert!(applies(&a).is_none(), "{a:?}");
        // Gone: the workload is applied on the same claim.
        o.bare_pod = false;
        o.bare_pod_deleting = false;
        o.pod = PodState::Absent;
        let a = plan(&spec(), Some(&m7), &o);
        assert_eq!(applies(&a), Some((false, 1)), "the claim is reused");
        // Migrated: no bare pod, the workload runs; nothing is deleted again.
        o.bare_pod = false;
        o.workload = workload(1, true);
        let a = plan(&spec(), Some(&status(Phase::Creating)), &o);
        assert!(!deletes_a_pod(&a) && applies(&a).is_none(), "{a:?}");
        // A suspended M7 instance loses only its bare pod, if any.
        let mut s = spec();
        s.suspended = true;
        o.bare_pod = true;
        o.workload = None;
        let a = plan(&s, Some(&m7), &o);
        assert!(a.contains(&Action::DeleteBarePod));
        assert!(applies(&a).is_none());
    }

    /// A failing pod is looked at again soon, so its recovery is not left to the resync.
    #[test]
    fn a_failing_pod_is_polled_for_its_recovery() {
        let t = template();
        let mut o = observed(&t);
        o.workload = workload(1, false);
        o.pod = PodState::Failing(Reason::CrashLoop);
        for prev in [Phase::Starting, Phase::Updating] {
            let a = plan(&spec(), Some(&status(prev)), &o);
            assert_eq!(phase_set(&a), Some((prev, Some(Reason::CrashLoop))));
            assert!(a.contains(&Action::RequeueAfter(STARTING_POLL)), "{a:?}");
        }
    }

    #[test]
    fn a_worker_is_made_with_the_worker_settings_also_after_an_older_refusal() {
        let t = template();
        let mut s = spec();
        s.role = Role::Worker;
        s.parent = Some(ParentRef {
            name: "coordinator-c1".into(),
        });
        let mut o = observed(&t);
        o.pvc = false;
        let older = DaemonInstanceStatus::new(Phase::Pending).with_reason(Reason::Unsupported);
        for last in [None, Some(&older)] {
            let a = plan(&s, last, &o);
            assert_eq!(applies(&a), Some((true, 1)));
            let worker = a.iter().any(|a| {
                matches!(a, Action::ApplyWorkload { settings, .. }
                    if *settings == settings_for(&t, Role::Worker))
            });
            assert!(worker, "{a:?}");
        }
        o.others_counted = 2;
        let a = plan(&s, Some(&older), &o);
        let full = (Phase::Pending, Some(Reason::TemplateFull));
        assert_eq!(phase_set(&a), Some(full), "it held no place");
    }

    #[test]
    fn a_full_template_holds_a_new_instance_but_not_a_counted_one() {
        let t = template();
        let mut o = observed(&t);
        o.others_counted = 2;
        let a = plan(&spec(), None, &o);
        assert_eq!(
            phase_set(&a),
            Some((Phase::Pending, Some(Reason::TemplateFull)))
        );
        // Admitted but waiting on its token: it keeps its slot and is not turned away.
        let waiting = DaemonInstanceStatus::new(Phase::Pending)
            .with_reason(Reason::EnrollmentTokenUnavailable);
        assert!(applies(&plan(&spec(), Some(&waiting), &o)).is_some());
        assert!(applies(&a).is_none());
        let a = plan(&spec(), Some(&status(Phase::Ready)), &o);
        assert!(applies(&a).is_some(), "a counted instance is repaired");
    }

    #[test]
    fn a_missing_or_invalid_template_holds_creation_and_leaves_a_running_workload() {
        let mut bad = template();
        bad.image = String::new();
        let mut o = observed(&bad);
        let a = plan(&spec(), None, &o);
        assert_eq!(
            phase_set(&a),
            Some((Phase::Pending, Some(Reason::TemplateInvalid)))
        );
        o.template = None;
        let a = plan(&spec(), None, &o);
        assert_eq!(
            phase_set(&a),
            Some((Phase::Pending, Some(Reason::TemplateMissing)))
        );
        o.workload = workload(1, true);
        o.workload_hash = Some("old");
        assert!(
            plan(&spec(), Some(&status(Phase::Ready)), &o).is_empty(),
            "a missing template rolls nothing out"
        );
        o.template = Some((&bad, 4));
        assert!(
            plan(&spec(), Some(&status(Phase::Ready)), &o).is_empty(),
            "an invalid template rolls nothing out"
        );
    }

    #[test]
    fn a_changed_template_rolls_out_and_the_instance_is_updating_until_ready() {
        let mut t = template();
        t.image = "micold-daemon:2".into();
        let mut o = observed(&t);
        o.template = Some((&t, 4));
        o.workload = workload(1, true);
        o.pod = PodState::Running;
        o.workload_hash = Some(hash(&template()));
        let a = plan(&spec(), Some(&status(Phase::Ready)), &o);
        assert_eq!(updates(&a), Some(hash(&t)));
        let Some(Action::UpdateWorkload { settings, .. }) = a
            .iter()
            .find(|x| matches!(x, Action::UpdateWorkload { .. }))
        else {
            panic!("{a:?}")
        };
        assert_eq!(settings.image, "micold-daemon:2");
        assert!(applies(&a).is_none() && !deletes_a_pod(&a), "{a:?}");
        let Some(Action::SetStatus(s)) = a.iter().find(|x| matches!(x, Action::SetStatus(_)))
        else {
            panic!("{a:?}")
        };
        assert_eq!((s.phase, s.reason), (Phase::Updating, None));
        assert_eq!(s.template_generation, Some(4));
        assert_eq!(s.template_hash.as_deref(), Some(hash(&t)));
        assert!(a.contains(&Action::RequeueAfter(STARTING_POLL)));
        // Applied: the controller rolls the pod; the instance stays Updating, then Ready.
        let updating = s.clone();
        o.workload_hash = Some(hash(&t));
        o.workload = workload(1, false);
        o.pod = PodState::Pending;
        let a = plan(&spec(), Some(&updating), &o);
        assert!(updates(&a).is_none());
        assert_eq!(a, vec![Action::RequeueAfter(STARTING_POLL)]);
        o.pod = PodState::Failing(Reason::ImagePull);
        assert_eq!(
            phase_set(&plan(&spec(), Some(&updating), &o)),
            Some((Phase::Updating, Some(Reason::ImagePull)))
        );
        o.workload = workload(1, true);
        o.pod = PodState::Running;
        let a = plan(&spec(), Some(&updating), &o);
        assert_eq!(phase_set(&a), Some((Phase::Ready, None)));
    }

    #[test]
    fn unchanged_inputs_roll_nothing_out() {
        // A listener restart, a resync, a template edit outside the hash (maxInstances).
        let mut t = template();
        t.max_instances = 9;
        let mut o = observed(&t);
        o.template = Some((&t, 3));
        o.workload = workload(1, true);
        o.pod = PodState::Running;
        assert!(plan(&spec(), Some(&status(Phase::Ready)), &o).is_empty());
        // An M1 Deployment carries no hash: it rolls out once.
        o.workload_hash = None;
        assert!(updates(&plan(&spec(), Some(&status(Phase::Ready)), &o)).is_some());
    }

    #[test]
    fn a_rollout_waits_while_concurrency_others_roll_and_a_failed_one_holds_the_queue() {
        let mut t = template();
        t.image = "micold-daemon:2".into();
        let mut o = observed(&t);
        o.workload = workload(1, true);
        o.pod = PodState::Running;
        o.workload_hash = Some(hash(&template()));
        o.others_rolling = 1;
        let a = plan(&spec(), Some(&status(Phase::Ready)), &o);
        assert!(updates(&a).is_none(), "{a:?}");
        assert_eq!(
            phase_set(&a),
            Some((Phase::Updating, Some(Reason::RolloutPending)))
        );
        let Some(Action::SetStatus(pending)) = a.first() else {
            panic!("{a:?}")
        };
        assert_eq!(
            pending.template_hash,
            status(Phase::Ready).template_hash,
            "the hash it runs is kept until it rolls"
        );
        assert!(
            plan(&spec(), Some(pending), &o).is_empty(),
            "it waits quietly"
        );
        let mut wide = t.clone();
        wide.rollout_concurrency = 2;
        let mut o2 = o.clone();
        o2.template = Some((&wide, 3));
        assert!(updates(&plan(&spec(), Some(pending), &o2)).is_some());
        o.others_rolling = 0;
        let a = plan(&spec(), Some(pending), &o);
        assert!(updates(&a).is_some());
        assert_eq!(phase_set(&a), Some((Phase::Updating, None)));
    }

    #[test]
    fn a_storage_change_is_reported_not_rolled_out() {
        let mut t = template();
        t.storage.size = "2Gi".into();
        let mut o = observed(&t);
        o.workload = workload(1, true);
        o.pod = PodState::Running;
        o.pvc = true;
        o.claim = Some(Claim {
            size: "1Gi",
            class_name: Some("standard"),
        });
        let a = plan(&spec(), Some(&status(Phase::Ready)), &o);
        assert!(updates(&a).is_none() && applies(&a).is_none(), "{a:?}");
        let Some(Action::SetStatus(s)) = a.first() else {
            panic!("{a:?}")
        };
        assert_eq!(
            (s.phase, s.reason),
            (Phase::Ready, Some(Reason::StorageDrift))
        );
        let message = s.message.as_deref().unwrap_or_default();
        assert!(
            message.contains("2Gi") && message.contains("1Gi"),
            "{message}"
        );
        assert!(plan(&spec(), Some(s), &o).is_empty(), "reported once");
        let mut fast = template();
        fast.storage.class_name = Some("fast".into());
        let mut o = o.clone();
        o.template = Some((&fast, 3));
        let a = plan(&spec(), Some(s), &o);
        let message = match a.first() {
            Some(Action::SetStatus(s)) => s.message.clone().unwrap_or_default(),
            _ => panic!("{a:?}"),
        };
        assert!(message.contains("fast"), "{message}");
        let default_class = template();
        let mut o = o.clone();
        o.template = Some((&default_class, 3));
        assert_eq!(
            phase_set(&plan(&spec(), Some(s), &o)),
            Some((Phase::Ready, None)),
            "the cluster default class is no drift"
        );
    }

    #[test]
    fn delete_releases_everything_then_drops_the_finalizer() {
        let t = template();
        let mut o = observed(&t);
        o.deleting = true;
        o.workload = workload(1, true);
        o.secrets = true;
        o.pvc = true;
        let a = plan(&spec(), Some(&status(Phase::Ready)), &o);
        assert!(a.contains(&Action::DeleteOwned { keep_pvc: false }));
        assert_eq!(phase_set(&a), Some((Phase::Terminating, None)));
        o.workload = None;
        o.secrets = false;
        o.pvc = false;
        o.pod = PodState::Running;
        let a = plan(&spec(), Some(&status(Phase::Terminating)), &o);
        assert!(
            a.contains(&Action::DeleteOwned { keep_pvc: false }),
            "the workload's pod is still going"
        );
        o.pod = PodState::Absent;
        o.bare_pod = true;
        let a = plan(&spec(), Some(&status(Phase::Terminating)), &o);
        assert!(a.contains(&Action::DeleteOwned { keep_pvc: false }));
        o.bare_pod = false;
        let a = plan(&spec(), Some(&status(Phase::Terminating)), &o);
        assert_eq!(a, [Action::RemoveFinalizer]);
    }

    #[test]
    fn retention_keep_leaves_the_volume_and_still_releases() {
        let mut t = template();
        t.storage.retention = Retention::Keep;
        let mut o = observed(&t);
        o.deleting = true;
        o.pvc = true;
        o.secrets = true;
        let a = plan(&spec(), Some(&status(Phase::Ready)), &o);
        assert!(a.contains(&Action::DeleteOwned { keep_pvc: true }));
        o.secrets = false;
        let a = plan(&spec(), Some(&status(Phase::Terminating)), &o);
        assert_eq!(a, [Action::RemoveFinalizer]);
    }

    #[test]
    fn terminating_beats_suspended() {
        let t = template();
        let mut o = observed(&t);
        o.deleting = true;
        o.pvc = true;
        let mut s = spec();
        s.suspended = true;
        let a = plan(&s, Some(&status(Phase::Suspended)), &o);
        assert!(a.contains(&Action::DeleteOwned { keep_pvc: false }));
    }

    #[test]
    fn a_failing_pod_is_named_and_left_to_kubernetes() {
        let t = template();
        let mut o = observed(&t);
        o.workload = workload(1, false);
        o.pod = PodState::Failing(Reason::ImagePull);
        let mut last = status(Phase::Starting);
        last.attempts = 4;
        let a = plan(&spec(), Some(&last), &o);
        assert_eq!(
            phase_set(&a),
            Some((Phase::Starting, Some(Reason::ImagePull)))
        );
        assert!(!deletes_a_pod(&a) && applies(&a).is_none(), "{a:?}");
        let Some(Action::SetStatus(s)) = a.first() else {
            panic!("{a:?}")
        };
        assert_eq!(s.attempts, 4, "attempts count apply errors only");
        // #2915 R4: the quota's and the scheduler's own words are on the status.
        let said = |a: &[Action]| match a.first() {
            Some(Action::SetStatus(s)) => (s.reason, s.message.clone()),
            _ => panic!("{a:?}"),
        };
        o.pod = PodState::Absent;
        o.pod_detail = Some("exceeded quota: sessions");
        o.workload = Some(Workload {
            replicas: 1,
            ready: false,
            quota_refused: true,
        });
        let a = plan(&spec(), Some(&status(Phase::Starting)), &o);
        let quota = (
            Some(Reason::QuotaExceeded),
            Some("exceeded quota: sessions".to_owned()),
        );
        assert_eq!(said(&a), quota);
        o.workload = workload(1, false);
        o.pod = PodState::Failing(Reason::Unschedulable);
        o.pod_detail = Some("0/1 nodes are available");
        let a = plan(&spec(), Some(&status(Phase::Starting)), &o);
        let no_node = (
            Some(Reason::Unschedulable),
            Some("0/1 nodes are available".to_owned()),
        );
        assert_eq!(said(&a), no_node);
        o.pod_detail = None;
        o.workload = workload(1, true);
        o.pod = PodState::Running;
        let a = plan(&spec(), Some(&status(Phase::Starting)), &o);
        assert_eq!(phase_set(&a), Some((Phase::Ready, None)));
    }

    #[test]
    fn failed_stays_failed_when_suspended_flips() {
        let t = template();
        let o = observed(&t);
        let mut failed = status(Phase::Failed);
        failed.attempts = 5;
        let mut s = spec();
        s.suspended = true;
        assert!(plan(&s, Some(&failed), &o).is_empty());
        s.suspended = false;
        assert!(plan(&s, Some(&failed), &o).is_empty());
    }

    // #2996: one test per row of the listener's table (contracts/daemon-and-cluster.md).

    fn worker() -> DaemonInstanceSpec {
        DaemonInstanceSpec {
            role: Role::Worker,
            parent: Some(ParentRef {
                name: "coordinator-c1".into(),
            }),
            ..spec()
        }
    }

    /// The project's memory for its workers.
    fn memory(value: &str) -> WorkerSettingsSpec {
        serde_json::from_value(json!({"project": "p", "memory": {"value": value}})).unwrap()
    }

    /// What a worker's pod of one template and one set of values carries.
    struct Marks {
        template: String,
        values: PodValues,
    }

    impl Marks {
        fn of(t: &DaemonTemplateSpec, settings: Option<&WorkerSettingsSpec>) -> Self {
            Self {
                template: template_hash(&settings_for(t, Role::Worker), &t.env),
                values: pod_values(settings, t).unwrap(),
            }
        }

        fn stamp(&self) -> PodStamp<'_> {
            PodStamp {
                template: Some(&self.template),
                settings: Some(&self.values.settings_hash),
                source: Some(&self.values.source_hash),
            }
        }

        /// A worker of `t` whose Deployment and pod are made from this, the pod at `place`, while
        /// the project's values are `settings`.
        fn seen<'a>(
            &'a self,
            t: &'a DaemonTemplateSpec,
            settings: Option<&'a WorkerSettingsSpec>,
            place: Place,
        ) -> Observed<'a> {
            let of_pod = AppliedSettings::from(&self.values);
            Observed {
                workload: workload(1, place == Place::Bound),
                workload_hash: Some(&self.template),
                workload_settings: Some(&self.values.settings_hash),
                wanted: Some(of_pod.clone()),
                applied: (place == Place::Bound).then_some(of_pod),
                settings: ProjectValues::Known(settings),
                place,
                pod_stamp: self.stamp(),
                pod: if place == Place::Bound {
                    PodState::Running
                } else {
                    PodState::Pending
                },
                pod_name: Some("micold-d1-1"),
                ..observed(t)
            }
        }
    }

    /// What `phase` with everything of `seen` written looks like, so that nothing is left to say.
    fn told(o: &Observed<'_>, phase: Phase) -> DaemonInstanceStatus {
        DaemonInstanceStatus {
            template_hash: o.workload_hash.map(str::to_owned),
            pod_left: Some(true),
            pod_name: o.pod_name.map(str::to_owned),
            applied: o.applied.clone(),
            wanted: o.wanted.clone().filter(|_| o.place != Place::Bound),
            restarts: o.pod_name.map(|_| 0),
            counted_pod: o.pod_name.map(|name| CountedPod {
                name: name.to_owned(),
                restarts: 0,
                created: o.pod_created,
            }),
            ..status(phase)
        }
    }

    fn opens(actions: &[Action]) -> bool {
        actions.contains(&Action::OpenGate)
    }

    /// The values and the phase of a replaced pod template.
    fn replaced(actions: &[Action]) -> Option<(&KubernetesSettings, &PodValues, Phase)> {
        actions.iter().find_map(|a| match a {
            Action::UpdateWorkload {
                settings,
                values: Some(values),
                phase,
                ..
            } => Some((settings, values, *phase)),
            _ => None,
        })
    }

    fn written(actions: &[Action]) -> Option<&DaemonInstanceStatus> {
        actions.iter().find_map(|a| match a {
            Action::SetStatus(s) => Some(&**s),
            _ => None,
        })
    }

    const GIB: u64 = 1 << 30;

    #[test]
    fn a_new_worker_is_made_with_the_values_in_force() {
        let t = template();
        let eight = memory("8Gi");
        let marks = Marks::of(&t, Some(&eight));
        let mut o = observed(&t);
        o.pvc = false;
        o.settings = ProjectValues::Known(Some(&eight));
        let a = plan(&worker(), None, &o);
        let made = a.iter().find_map(|a| match a {
            Action::ApplyWorkload {
                settings,
                hash,
                values,
                ..
            } => Some((settings, hash, values)),
            _ => None,
        });
        let (settings, hash, values) = made.expect("a workload");
        assert_eq!((settings.memory_bytes, settings.cpu_milli), (8 * GIB, 100));
        assert_eq!(
            *hash, marks.template,
            "a value is no part of the template's hash"
        );
        assert_eq!(values.as_ref(), Some(&marks.values));
        assert_eq!(phase_set(&a), Some((Phase::Creating, None)));
        // A coordinator's pod is made from its template alone.
        let a = plan(&spec(), None, &o);
        let plain = a.iter().any(|a| {
            matches!(a, Action::ApplyWorkload { settings, values: None, .. }
                if *settings == settings_for(&t, Role::Coordinator))
        });
        assert!(plain, "{a:?}");
    }

    #[test]
    fn unreadable_values_make_no_pod_and_replace_and_open_nothing() {
        let t = template();
        let mut edited = template();
        edited.image = "micold-daemon:2".into();
        let marks = Marks::of(&t, None);
        let again = Action::RequeueAfter(STARTING_POLL);
        let quiet = |a: &[Action]| {
            !a.iter().any(|a| {
                matches!(
                    a,
                    Action::ApplyWorkload { .. }
                        | Action::UpdateWorkload { .. }
                        | Action::ScaleWorkload { .. }
                        | Action::OpenGate
                )
            })
        };
        let mut new = observed(&t);
        new.pvc = false;
        let mut resumed = marks.seen(&t, None, Place::Nowhere);
        resumed.workload = workload(0, false);
        for (mut o, last) in [
            (new, None),
            (resumed, Some(status(Phase::Suspended))),
            (
                marks.seen(&t, None, Place::Gated),
                Some(status(Phase::Starting)),
            ),
            (
                marks.seen(&edited, None, Place::Nowhere),
                Some(status(Phase::Starting)),
            ),
            (
                marks.seen(&edited, None, Place::Bound),
                Some(status(Phase::Ready)),
            ),
        ] {
            o.settings = ProjectValues::Unreadable;
            let a = plan(&worker(), last.as_ref(), &o);
            assert!(quiet(&a), "{a:?}");
            assert!(a.contains(&again), "tried again: {a:?}");
            // The same is done at once when they can be read.
            o.settings = ProjectValues::Known(None);
            assert!(!quiet(&plan(&worker(), last.as_ref(), &o)));
        }
        // A start that waits for them says so: a status that stays away reads as a listener that is
        // not running. A claim that was made once is not forgotten.
        let mut made_once = observed(&t);
        made_once.settings = ProjectValues::Unreadable;
        let mut new = made_once.clone();
        new.pvc = false;
        let mut resumed = marks.seen(&t, None, Place::Nowhere);
        resumed.workload = workload(0, false);
        resumed.settings = ProjectValues::Unreadable;
        for (o, last, phase) in [
            (&new, None, Phase::Pending),
            (&made_once, Some(Phase::Ready), Phase::Creating),
            (&resumed, Some(Phase::Suspended), Phase::Starting),
        ] {
            let a = plan(&worker(), last.map(status).as_ref(), o);
            assert_eq!(phase_set(&a), Some((phase, Some(Reason::Internal))));
            let said = written(&a).unwrap().clone();
            let why = said.message.as_deref().unwrap_or_default();
            assert!(why.contains("worker settings cannot be read"), "{why}");
            let a = plan(&worker(), Some(&said), o);
            assert!(written(&a).is_none(), "said once: {a:?}");
        }
        // What is not done yet is not said to be done.
        let mut o = marks.seen(&edited, None, Place::Bound);
        o.settings = ProjectValues::Unreadable;
        let last = told(&o, Phase::Ready);
        let a = plan(&worker(), Some(&last), &o);
        assert!(written(&a).is_none(), "{a:?}");
        let mut waits = told(&o, Phase::Updating).with_reason(Reason::RolloutPending);
        waits.template_hash = Some(marks.template.clone());
        let a = plan(&worker(), Some(&waits), &o);
        assert!(written(&a).is_none(), "it still waits its turn: {a:?}");
        // A coordinator has no such values.
        let mut o = observed(&t);
        o.settings = ProjectValues::Unreadable;
        assert!(applies(&plan(&spec(), None, &o)).is_some());
    }

    #[test]
    fn a_resumed_worker_gets_the_values_before_its_pod() {
        let t = template();
        let eight = memory("8Gi");
        let marks = Marks::of(&t, None);
        let mut o = marks.seen(&t, Some(&eight), Place::Nowhere);
        o.workload = workload(0, false);
        let a = plan(&worker(), Some(&status(Phase::Suspended)), &o);
        let (settings, _, phase) = replaced(&a).expect("a new pod template");
        assert_eq!(settings.memory_bytes, 8 * GIB);
        assert_eq!(phase, Phase::Starting);
        let at = |want: fn(&Action) -> bool| a.iter().position(want).unwrap();
        assert!(
            at(|a| matches!(a, Action::UpdateWorkload { .. }))
                < at(|a| matches!(a, Action::ScaleWorkload { replicas: 1 })),
            "{a:?}"
        );
        assert_eq!(phase_set(&a), Some((Phase::Starting, None)));
        // Up to date already, or no template to bring it up to date from: only the scale.
        o.settings = ProjectValues::Known(None);
        let same = plan(&worker(), Some(&status(Phase::Suspended)), &o);
        assert!(replaced(&same).is_none(), "{same:?}");
        assert!(same.contains(&Action::ScaleWorkload { replicas: 1 }));
        o.settings = ProjectValues::Known(Some(&eight));
        o.template = None;
        let blind = plan(&worker(), Some(&status(Phase::Suspended)), &o);
        assert!(replaced(&blind).is_none(), "{blind:?}");
        assert!(blind.contains(&Action::ScaleWorkload { replicas: 1 }));
    }

    #[test]
    fn without_a_template_a_gated_pod_of_the_same_values_comes_back() {
        let t = template();
        let eight = memory("8Gi");
        let marks = Marks::of(&t, Some(&eight));
        let mut invalid = template();
        invalid.image = String::new();
        for (bad, reason) in [
            (None, Reason::TemplateMissing),
            (Some((&invalid, 4)), Reason::TemplateInvalid),
        ] {
            let mut o = marks.seen(&t, Some(&eight), Place::Gated);
            o.template = bad;
            let last = told(&o, Phase::Starting);
            let a = plan(&worker(), Some(&last), &o);
            assert!(opens(&a), "{a:?}");
            assert!(written(&a).is_none(), "{a:?}");
            o.others_run = true;
            let a = plan(&worker(), Some(&last), &o);
            assert_eq!(a, [Action::RequeueAfter(STARTING_POLL)]);
            o.others_run = false;
            // Other values: it waits, and says for what.
            let ten = memory("10Gi");
            o.settings = ProjectValues::Known(Some(&ten));
            for phase in [Phase::Starting, Phase::Updating] {
                let a = plan(&worker(), Some(&told(&o, phase)), &o);
                assert!(!opens(&a) && replaced(&a).is_none(), "{a:?}");
                assert_eq!(phase_set(&a), Some((Phase::Starting, Some(reason))));
                let said = written(&a).unwrap();
                let message = said.message.as_deref().unwrap();
                assert!(message.starts_with(reason.message()), "{message}");
                assert!(message.contains("worker settings"), "{message}");
                assert!(a.contains(&Action::RequeueAfter(STARTING_POLL)));
                assert!(written(&plan(&worker(), Some(said), &o)).is_none(), "once");
                // The values are back, or the template is repaired: decided again.
                let mut back = o.clone();
                back.settings = ProjectValues::Known(Some(&eight));
                let a = plan(&worker(), Some(said), &back);
                assert!(opens(&a), "{a:?}");
                assert_eq!(phase_set(&a), Some((Phase::Starting, None)));
                let mut repaired = o.clone();
                repaired.template = Some((&t, 5));
                let a = plan(&worker(), Some(said), &repaired);
                assert_eq!(replaced(&a).unwrap().0.memory_bytes, 10 * GIB);
            }
            // Any other pod: as before, nothing.
            for place in [Place::Bound, Place::Nowhere] {
                let mut o = marks.seen(&t, Some(&ten), place);
                o.template = bad;
                let phase = if place == Place::Bound {
                    Phase::Ready
                } else {
                    Phase::Starting
                };
                let a = plan(&worker(), Some(&told(&o, phase)), &o);
                assert!(written(&a).is_none() && replaced(&a).is_none(), "{a:?}");
                assert!(!opens(&a), "{a:?}");
            }
        }
    }

    #[test]
    fn a_pod_that_is_not_placed_gets_the_template_and_values_of_now_without_a_slot() {
        let t = template();
        let mut edited = template();
        edited.image = "micold-daemon:2".into();
        let eight = memory("8Gi");
        let marks = Marks::of(&t, None);
        let wanted = AppliedSettings::from(&Marks::of(&edited, Some(&eight)).values);
        let no_room = PodState::Failing(Reason::Unschedulable);
        for (place, pod, name) in [
            (Place::Gated, PodState::Pending, Some("micold-d1-1")),
            (Place::Nowhere, no_room, Some("micold-d1-1")),
            (Place::Nowhere, PodState::Absent, None),
        ] {
            let mut o = marks.seen(&edited, Some(&eight), place);
            (o.pod, o.pod_name) = (pod, name);
            // Others at the limit, or a failed rollout, which holds the queue the same way.
            o.others_rolling = 5;
            for (last, phase) in [
                (told(&o, Phase::Ready), Phase::Starting),
                (told(&o, Phase::Starting), Phase::Starting),
                (
                    told(&o, Phase::Updating).with_reason(Reason::RolloutPending),
                    Phase::Updating,
                ),
            ] {
                let a = plan(&worker(), Some(&last), &o);
                let (settings, values, meanwhile) = replaced(&a).expect("at once");
                assert_eq!(settings.image, "micold-daemon:2");
                assert_eq!(settings.memory_bytes, 8 * GIB);
                assert_eq!(*values, Marks::of(&edited, Some(&eight)).values);
                assert_eq!(meanwhile, phase);
                assert_eq!(phase_set(&a), Some((phase, None)), "no RolloutPending");
                assert_eq!(written(&a).unwrap().wanted.as_ref(), Some(&wanted));
                assert!(!opens(&a), "the pod that goes stays where it is: {a:?}");
                assert!(a.contains(&Action::RequeueAfter(STARTING_POLL)));
            }
            // Only the values differ: the same.
            o.template = Some((&t, 3));
            let a = plan(&worker(), Some(&told(&o, Phase::Starting)), &o);
            assert_eq!(replaced(&a).unwrap().0.memory_bytes, 8 * GIB);
        }
    }

    #[test]
    fn a_template_change_of_a_placed_pod_waits_its_turn_and_brings_the_values() {
        let mut edited = template();
        edited.image = "micold-daemon:2".into();
        let eight = memory("8Gi");
        let marks = Marks::of(&template(), None);
        let mut o = marks.seen(&edited, Some(&eight), Place::Bound);
        o.others_rolling = 1;
        let a = plan(&worker(), Some(&told(&o, Phase::Ready)), &o);
        assert!(replaced(&a).is_none(), "{a:?}");
        let pending = Some((Phase::Updating, Some(Reason::RolloutPending)));
        assert_eq!(phase_set(&a), pending);
        o.others_rolling = 0;
        let a = plan(&worker(), Some(&told(&o, Phase::Ready)), &o);
        let (settings, values, phase) = replaced(&a).expect("its turn");
        assert_eq!(settings.memory_bytes, 8 * GIB);
        assert_eq!(*values, Marks::of(&edited, Some(&eight)).values);
        assert_eq!(phase, Phase::Updating);
    }

    /// #2968: a pod is left until none is seen and none can come any more.
    #[test]
    fn a_suspended_worker_says_whether_a_pod_is_left() {
        let t = template();
        let marks = Marks::of(&t, None);
        let suspended = DaemonInstanceSpec {
            suspended: true,
            ..worker()
        };
        for (replicas, pod_left, says) in [(1, false, true), (0, true, true), (0, false, false)] {
            let mut o = marks.seen(&t, None, Place::Nowhere);
            o.workload = workload(replicas, false);
            o.pod_left = pod_left;
            let a = plan(&suspended, Some(&told(&o, Phase::Ready)), &o);
            let status = written(&a).unwrap();
            assert_eq!(
                (status.phase, status.pod_left),
                (Phase::Suspended, Some(says))
            );
            assert_eq!(status.counts(), says);
            let again = a.contains(&Action::RequeueAfter(STARTING_POLL));
            assert_eq!(again, says, "looked at until it is gone: {a:?}");
        }
    }

    #[test]
    fn values_that_change_under_a_placed_pod_change_nothing() {
        let t = template();
        let eight = memory("8Gi");
        let marks = Marks::of(&t, None);
        let mut o = marks.seen(&t, Some(&eight), Place::Bound);
        o.others_rolling = 5;
        let ready = told(&o, Phase::Ready);
        assert!(plan(&worker(), Some(&ready), &o).is_empty());
        assert_eq!(ready.applied, Some(AppliedSettings::from(&marks.values)));
        // Busy with its start on the node, it is left alone too.
        o.workload = workload(1, false);
        let a = plan(&worker(), Some(&told(&o, Phase::Starting)), &o);
        assert_eq!(a, [Action::RequeueAfter(STARTING_POLL)]);
    }

    #[test]
    fn the_gate_opens_for_the_pod_made_from_the_values_in_force_when_no_other_runs() {
        let t = template();
        let eight = memory("8Gi");
        let marks = Marks::of(&t, Some(&eight));
        let mut o = marks.seen(&t, Some(&eight), Place::Gated);
        // The Deployment still counts the pod that just went.
        o.workload = workload(1, true);
        for phase in [Phase::Starting, Phase::Updating] {
            let last = told(&o, phase);
            let a = plan(&worker(), Some(&last), &o);
            assert_eq!(a, [Action::OpenGate, Action::RequeueAfter(STARTING_POLL)]);
            let mut held = o.clone();
            held.others_run = true;
            let a = plan(&worker(), Some(&last), &held);
            assert_eq!(a, [Action::RequeueAfter(STARTING_POLL)]);
        }
        // The Deployment is right already, and the pod seen is the one of before.
        let old = Marks::of(&t, None);
        let mut edited = t.clone();
        edited.image = "micold-daemon:0".into();
        let older = Marks::of(&edited, Some(&eight));
        for stale in [&old, &older] {
            let mut o = o.clone();
            o.pod_stamp = stale.stamp();
            let a = plan(&worker(), Some(&told(&o, Phase::Starting)), &o);
            assert_eq!(a, [Action::RequeueAfter(STARTING_POLL)]);
        }
        // Past its gate it goes as before.
        let mut o = marks.seen(&t, Some(&eight), Place::Nowhere);
        o.pod = PodState::Failing(Reason::Unschedulable);
        let a = plan(&worker(), Some(&told(&o, Phase::Starting)), &o);
        let no_node = Some((Phase::Starting, Some(Reason::Unschedulable)));
        assert_eq!(phase_set(&a), no_node);
        assert!(!opens(&a) && replaced(&a).is_none(), "{a:?}");
    }

    /// `applied` is the last pod on a node, `wanted` the next one while there is none.
    #[test]
    fn the_status_says_what_the_last_pod_had_and_what_the_next_one_gets() {
        let t = template();
        let eight = memory("8Gi");
        let (before, after) = (Marks::of(&t, None), Marks::of(&t, Some(&eight)));
        let had = Some(AppliedSettings::from(&before.values));
        let gets = Some(AppliedSettings::from(&after.values));
        let o = before.seen(&t, Some(&eight), Place::Bound);
        let a = plan(&worker(), Some(&status(Phase::Starting)), &o);
        let ready = written(&a).unwrap().clone();
        assert_eq!(
            (ready.phase, &ready.applied, &ready.wanted),
            (Phase::Ready, &had, &None)
        );
        // The next pod waits: refused by the quota, so there is none at all.
        let mut o = after.seen(&t, Some(&eight), Place::Nowhere);
        (o.pod, o.pod_name) = (PodState::Absent, None);
        let a = plan(&worker(), Some(&ready), &o);
        let waits = written(&a).unwrap().clone();
        assert_eq!((&waits.applied, &waits.wanted), (&had, &gets));
        let mut off = worker();
        off.suspended = true;
        let a = plan(&off, Some(&waits), &o);
        let off = written(&a).unwrap();
        assert_eq!(
            (&off.applied, &off.wanted),
            (&had, &None),
            "while suspended"
        );
        let o = after.seen(&t, Some(&eight), Place::Bound);
        let a = plan(&worker(), Some(&waits), &o);
        let runs = written(&a).unwrap();
        assert_eq!((&runs.applied, &runs.wanted), (&gets, &None));
    }

    /// The project's memory limit and request for its workers.
    fn both(limit: &str, request: &str) -> WorkerSettingsSpec {
        serde_json::from_value(json!({"project": "p", "memory": {"value": limit},
            "memoryRequest": {"value": request}}))
        .unwrap()
    }

    /// #3110 FR-001, FR-003: the pod is made with both numbers, a coordinator's with its template's.
    #[test]
    fn a_workload_is_made_with_both_memory_values() {
        let mut t = template();
        t.roles.coordinator.memory.limits = Some("1Gi".into());
        t.roles.worker.memory.limits = Some("4Gi".into());
        let made = |spec: &DaemonInstanceSpec, settings: Option<&WorkerSettingsSpec>| {
            let mut o = observed(&t);
            o.settings = ProjectValues::Known(settings);
            let memory = plan(spec, None, &o).iter().find_map(|a| match a {
                Action::ApplyWorkload { settings, .. } => {
                    Some((settings.memory_bytes, settings.memory_limit_bytes))
                }
                _ => None,
            });
            memory.expect("a workload")
        };
        assert_eq!(made(&spec(), None), (256 << 20, Some(GIB)));
        assert_eq!(made(&worker(), None), (128 << 20, Some(4 * GIB)));
        let project = both("8Gi", "2Gi");
        assert_eq!(made(&worker(), Some(&project)), (2 * GIB, Some(8 * GIB)));
        let equal = both("8Gi", "8Gi");
        assert_eq!(made(&worker(), Some(&equal)), (8 * GIB, None));
    }

    /// #3110 FR-008: only the request changes, up or down. A pod on a node stays; one that is not
    /// is made again at once.
    #[test]
    fn a_changed_memory_request_reaches_only_a_pod_that_is_not_placed() {
        let t = template();
        for (before, after) in [("4Gi", "2Gi"), ("2Gi", "4Gi")] {
            let (had, now) = (both("8Gi", before), both("8Gi", after));
            let marks = Marks::of(&t, Some(&had));
            let o = marks.seen(&t, Some(&now), Place::Bound);
            let ready = told(&o, Phase::Ready);
            assert!(plan(&worker(), Some(&ready), &o).is_empty());
            for place in [Place::Gated, Place::Nowhere] {
                let o = marks.seen(&t, Some(&now), place);
                let a = plan(&worker(), Some(&told(&o, Phase::Starting)), &o);
                let (settings, values, _) = replaced(&a).expect("at once");
                let want = Marks::of(&t, Some(&now)).values;
                assert_eq!(*values, want);
                assert_eq!(settings.memory_bytes, want.memory_request_bytes);
                assert_eq!(settings.memory_limit_bytes, Some(8 * GIB));
                let said = written(&a).unwrap().wanted.as_ref().unwrap();
                let request = want.memory_request_bytes.to_string();
                assert_eq!(said.memory_request.as_deref(), Some(request.as_str()));
            }
        }
        let equal = AppliedSettings::from(&Marks::of(&t, Some(&memory("8Gi"))).values);
        assert_eq!(equal.memory_request, None);
    }

    /// #2996 FR-002: how the last container ended and how often it started again outlive the pod,
    /// a suspension and a start that fails.
    #[test]
    fn the_last_end_and_the_restarts_are_kept_over_pods() {
        let t = template();
        let mut o = observed(&t);
        (o.workload, o.pod) = (workload(1, true), PodState::Running);
        (o.pod_name, o.pod_restarts) = (Some("a"), 1);
        let killed = Termination {
            reason: EndReason::OutOfMemory,
            exit_code: Some(137),
            finished_at: "2026-12-25T10:00:00Z".into(),
            memory_limit: "4Gi".into(),
            memory_request: None,
            for_memory: false,
            pod_name: "a".into(),
            restart_count: 1,
        };
        o.last_end = Some(killed.clone());
        let a = plan(&spec(), Some(&status(Phase::Ready)), &o);
        let first = written(&a).unwrap().clone();
        assert_eq!(first.last_termination.as_ref(), Some(&killed));
        assert_eq!(first.restarts, Some(1));

        let mut off = spec();
        off.suspended = true;
        (o.pod, o.pod_name, o.pod_restarts, o.last_end) = (PodState::Absent, None, 0, None);
        let a = plan(&off, Some(&first), &o);
        let off = written(&a).unwrap().clone();
        assert_eq!((off.phase, off.pod_name.as_ref()), (Phase::Suspended, None));
        assert_eq!(off.last_termination.as_ref(), Some(&killed));
        assert_eq!(off.restarts, Some(1));

        (o.pod, o.pod_name, o.pod_created) = (PodState::Running, Some("b"), 1);
        let a = plan(&spec(), Some(&off), &o);
        let next = written(&a).unwrap();
        assert_eq!(next.last_termination.as_ref(), Some(&killed));
        assert_eq!(next.restarts, Some(2), "the replaced pod counts too");
    }

    // #3079: the pod of the last size.

    fn kept() -> DaemonInstanceSpec {
        DaemonInstanceSpec {
            keep_last_size: true,
            ..worker()
        }
    }

    fn sizes(memory: &str, request: &str, cpu: &str) -> WorkerSettingsSpec {
        serde_json::from_value(json!({"project": "p", "memory": {"value": memory},
            "memoryRequest": {"value": request}, "cpu": {"value": cpu}}))
        .unwrap()
    }

    /// A status whose last pod on a node had the sizes of `last` in `t`.
    fn had(t: &DaemonTemplateSpec, last: &WorkerSettingsSpec) -> DaemonInstanceStatus {
        DaemonInstanceStatus {
            applied: Some(AppliedSettings::from(&pod_values(Some(last), t).unwrap())),
            ..status(Phase::Starting)
        }
    }

    fn numbers(v: &PodValues) -> (u64, u64, u32, u32) {
        (
            v.memory_bytes,
            v.memory_request_bytes,
            v.cpu_milli,
            v.cpu_request_milli,
        )
    }

    /// The values of the pod that replaces a waiting one, of a kept worker of `t` whose project
    /// has the values `now` and whose last pod had `applied`.
    fn remade(
        t: &DaemonTemplateSpec,
        now: Option<&WorkerSettingsSpec>,
        applied: &WorkerSettingsSpec,
        of: &DaemonTemplateSpec,
    ) -> PodValues {
        let marks = Marks::of(t, now);
        let mut o = marks.seen(t, now, Place::Nowhere);
        o.workload_settings = Some("another");
        let a = plan(&kept(), Some(&had(of, applied)), &o);
        replaced(&a).expect("a new pod template").1.clone()
    }

    #[test]
    fn a_kept_pod_has_the_last_sizes_and_all_else_of_the_values_in_force() {
        let t = template();
        let last = sizes("4Gi", "2Gi", "1");
        let mut now = sizes("10Gi", "8Gi", "2");
        now.startup_script = Some(serde_json::from_value(json!({"value": "make"})).unwrap());
        let in_force = Marks::of(&t, Some(&now));
        let mut edited = template();
        edited.image = "micold-daemon:2".into();
        for running in [true, false] {
            let mut o = in_force.seen(&edited, Some(&now), Place::Nowhere);
            o.pod = PodState::Failing(Reason::Unschedulable);
            if !running {
                (o.workload, o.pod, o.pod_name) = (None, PodState::Absent, None);
            }
            let a = plan(&kept(), Some(&had(&t, &last)), &o);
            let (settings, values) = a
                .iter()
                .find_map(|a| match a {
                    Action::UpdateWorkload {
                        settings,
                        values: Some(values),
                        ..
                    }
                    | Action::ApplyWorkload {
                        settings,
                        values: Some(values),
                        ..
                    } => Some((settings, values)),
                    _ => None,
                })
                .expect("a pod template");
            assert_eq!(numbers(values), (4 * GIB, 2 * GIB, 1000, 1000));
            assert_eq!(settings.memory_bytes, 2 * GIB);
            assert_eq!(settings.memory_limit_bytes, Some(4 * GIB));
            assert_eq!(settings.cpu_milli, 1000);
            assert_eq!(settings.image, "micold-daemon:2");
            assert_eq!(values.file, in_force.values.file);
            assert_ne!(values.settings_hash, in_force.values.settings_hash);
            assert_ne!(values.source_hash, in_force.values.source_hash);
            let wanted = written(&a).unwrap().wanted.clone().unwrap();
            assert_eq!(wanted, AppliedSettings::from(values));
        }
    }

    #[test]
    fn a_limit_lowered_since_cuts_the_last_size_and_nothing_else_does() {
        let mut lowered = template();
        lowered.worker_limits = serde_json::from_value(json!({
            "memory": {"min": "1Gi", "max": "4Gi"}, "cpu": {"min": "500m", "max": "1"}}))
        .unwrap();
        let t = template();
        let values = remade(&lowered, None, &sizes("8Gi", "6Gi", "2"), &t);
        assert_eq!(numbers(&values), (4 * GIB, 4 * GIB, 1000, 1000));

        // A template size above the limits.
        let mut large = template();
        large.roles.worker.memory = ResourceQuantities::both("16Gi");
        large.roles.worker.cpu = ResourceQuantities::both("10");
        let of_large = DaemonInstanceStatus {
            applied: Some(AppliedSettings::from(&pod_values(None, &large).unwrap())),
            ..status(Phase::Starting)
        };
        let marks = Marks::of(&large, None);
        let mut o = marks.seen(&large, None, Place::Nowhere);
        o.workload_settings = Some("another");
        let a = plan(&kept(), Some(&of_large), &o);
        let (_, values, _) = replaced(&a).expect("a new pod template");
        assert_eq!((values.memory_bytes, values.cpu_milli), (16 * GIB, 10_000));

        // A confirmed value above the limits, and no more than it.
        let confirmed: WorkerSettingsSpec = serde_json::from_value(json!({"project": "p",
            "memory": {"value": "16Gi", "aboveLimit": "12Gi"}}))
        .unwrap();
        let above: WorkerSettingsSpec = serde_json::from_value(json!({"project": "p",
            "memory": {"value": "20Gi", "aboveLimit": "12Gi"}}))
        .unwrap();
        for applied in [&confirmed, &above] {
            let values = remade(&t, Some(&confirmed), applied, &t);
            assert_eq!(values.memory_bytes, 16 * GIB);
        }
    }

    #[test]
    fn without_a_last_size_the_flag_does_nothing() {
        let t = template();
        let eight = memory("8Gi");
        let marks = Marks::of(&t, Some(&eight));
        for place in [Place::Gated, Place::Nowhere] {
            let mut o = marks.seen(&t, Some(&eight), place);
            o.workload_settings = Some("another");
            let last = status(Phase::Starting);
            assert_eq!(
                plan(&kept(), Some(&last), &o),
                plan(&worker(), Some(&last), &o)
            );
        }
    }

    #[test]
    fn a_kept_worker_leaves_a_placed_pod() {
        let t = template();
        let eight = memory("8Gi");
        let marks = Marks::of(&t, Some(&eight));
        let o = marks.seen(&t, Some(&eight), Place::Bound);
        let a = plan(&kept(), Some(&had(&t, &memory("2Gi"))), &o);
        assert!(replaced(&a).is_none(), "{a:?}");
    }

    #[test]
    fn without_a_template_the_gate_tells_a_kept_pod_from_the_larger_one() {
        let t = template();
        let (two, eight) = (memory("2Gi"), memory("8Gi"));
        let larger = Marks::of(&t, Some(&eight));
        let smaller = Marks {
            template: larger.template.clone(),
            values: remade(&t, Some(&eight), &two, &t),
        };
        let last = had(&t, &two);
        for (marks, spec, open) in [
            (&larger, worker(), true),
            (&larger, kept(), false),
            (&smaller, kept(), true),
            (&smaller, worker(), false),
        ] {
            let mut o = marks.seen(&t, Some(&eight), Place::Gated);
            o.template = None;
            let a = plan(&spec, Some(&last), &o);
            assert_eq!(opens(&a), open, "{spec:?} {a:?}");
        }
    }
}
