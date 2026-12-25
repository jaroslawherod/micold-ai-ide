//! The listener's decision for one instance (FR-003, FR-008, FR-010, FR-017; #2794 M1): from the
//! instance, its template and what the cluster holds, the actions to take. Pure; the listener's
//! executor runs the actions and stamps `lastTransitionTime`. An instance runs as one Deployment
//! ([`super::workload`]); Kubernetes, not the listener, replaces its pod. A template change rolls
//! out by patching the Deployment's pod template, at most `rolloutConcurrency` instances of a
//! template at once (#2794 M2).

use std::time::Duration;

use super::spec::{
    settings_for, DaemonInstanceSpec, DaemonInstanceStatus, DaemonTemplateSpec, Phase, Reason,
    Retention, Role,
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
    /// The instance's volume claim as made, when it exists, for storage drift.
    pub claim: Option<Claim<'a>>,
    /// The Deployment's pod, only for failure reasons.
    pub pod: PodState,
    /// Why that pod is not up, in the cluster's own words, when it said so.
    pub pod_detail: Option<&'a str>,
    /// That pod's name.
    pub pod_name: Option<&'a str>,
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
    },
    /// Replace the Deployment's pod template with one built from `settings`: Kubernetes rolls the
    /// pod (`Recreate`). The Secrets are made again as for `ApplyWorkload`; the claim is kept.
    UpdateWorkload {
        /// The pod's settings, from the template only (FR-005).
        settings: KubernetesSettings,
        /// The template hash for the pod template.
        hash: String,
    },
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
    SetStatus(DaemonInstanceStatus),
    /// Look again after this long.
    RequeueAfter(Duration),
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
        if next.phase == prev.phase {
            next.last_transition_time = prev.last_transition_time.clone();
        }
        if status != Some(&next) {
            out.push(Action::SetStatus(next));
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
        return out;
    }
    // A worker's volume may hold the only copy of its work (#2915 FR-024): no empty one takes its
    // place, and `Failed` is where the listener stops, so the orchestrator finds the loss however
    // late it looks. Any phase but `Pending` says that the claim was made.
    if spec.role == Role::Worker
        && !observed.volumes_persist
        && (observed.pvc_deleting || (!observed.pvc && prev.phase != Phase::Pending))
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
    if workload.replicas == 0 {
        out.push(Action::ScaleWorkload { replicas: 1 });
        set(&mut out, carry(&prev, Phase::Starting, None));
        out.push(Action::RequeueAfter(STARTING_POLL));
        return out;
    }
    let usable = observed
        .template
        .filter(|(t, _)| t.refusal().is_none())
        .map(|(t, generation)| {
            let settings = settings_for(t, spec.role);
            let hash = template_hash(&settings, &t.env);
            (t, generation, settings, hash)
        });
    if let Some((t, generation, settings, hash)) = &usable {
        if observed.workload_hash != Some(hash.as_str()) {
            roll_out(
                &prev,
                observed,
                (t, *generation),
                settings,
                hash,
                &mut out,
                &mut set,
            );
            return out;
        }
    }
    let mut next = if workload.ready {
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
    if let Some((t, generation, _, hash)) = &usable {
        next.template_generation = Some(*generation);
        next.template_hash = Some(hash.clone());
        if let (None, Some(message)) = (next.reason, drift(t, observed.claim)) {
            next = next.with_reason(Reason::StorageDrift);
            next.message = Some(message);
        }
    }
    set(&mut out, next);
    if !workload.ready {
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
    (template, generation): (&DaemonTemplateSpec, i64),
    settings: &KubernetesSettings,
    hash: &str,
    out: &mut Vec<Action>,
    set: &mut impl FnMut(&mut Vec<Action>, DaemonInstanceStatus),
) {
    if observed.others_rolling >= template.rollout_concurrency {
        return set(
            out,
            carry(prev, Phase::Updating, Some(Reason::RolloutPending)),
        );
    }
    out.push(Action::UpdateWorkload {
        settings: settings.clone(),
        hash: hash.to_owned(),
    });
    let mut next = carry(prev, Phase::Updating, None);
    next.template_generation = Some(generation);
    next.template_hash = Some(hash.to_owned());
    set(out, next);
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
    if template.refusal().is_some() {
        return set(out, pending(Reason::TemplateInvalid));
    }
    if !prev.counts() && observed.others_counted >= template.max_instances {
        return set(out, pending(Reason::TemplateFull));
    }
    let settings = settings_for(template, spec.role);
    let hash = template_hash(&settings, &template.env);
    out.push(Action::ApplyWorkload {
        settings,
        pvc: !observed.pvc,
        replicas: 1,
        hash: hash.clone(),
    });
    let mut next = carry(prev, Phase::Creating, None);
    next.workload_name = Some(super::names::instance_name(&spec.daemon_id));
    next.template_generation = Some(generation);
    next.template_hash = Some(hash);
    set(out, next);
    out.push(Action::RequeueAfter(STARTING_POLL));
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
    use crate::fleet::daemon_instance::spec::{ParentRef, TemplateRef};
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
            claim: None,
            pod: PodState::Absent,
            pod_detail: None,
            pod_name: None,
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
            let again = plan(&s, said.as_ref(), &o);
            assert_eq!(again.contains(&Action::DeleteWorkload), drops, "{again:?}");
            assert!(phase_set(&again).is_none(), "{again:?}");
            o.workload = None;
            o.pvc = false;
            assert!(plan(&s, said.as_ref(), &o).is_empty(), "nothing after it");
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
}
