//! The listener's decision for one instance (FR-003, FR-008, FR-010, FR-017): from the instance,
//! its template and what the cluster holds, the actions to take. Pure; the listener's executor
//! runs the actions and stamps `lastTransitionTime`.

use std::time::Duration;

use super::retry;
use super::spec::{
    settings_for, DaemonInstanceSpec, DaemonInstanceStatus, DaemonTemplateSpec, Phase, Reason,
    Retention, Role,
};
use crate::orchestrator::provisioning::KubernetesSettings;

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
    /// Failed or stuck for `Reason` (image pull, unschedulable, crash loop, storage).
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
    /// The pod.
    pub pod: PodState,
    /// Whether any of the instance's Secrets exist.
    pub secrets: bool,
    /// Whether the instance's volume claim exists.
    pub pvc: bool,
}

/// One step for the executor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Add the listener's finalizer.
    AddFinalizer,
    /// Create the Secrets, the volume claim when absent, and the pod from `settings`.
    Create {
        /// The pod's settings, from the template only (FR-005).
        settings: KubernetesSettings,
        /// Whether the volume claim must be created (absent) or reused.
        pvc: bool,
    },
    /// Delete the pod; Secrets and the volume stay.
    DeletePod,
    /// Delete the pod and Secrets, and the volume claim unless `keep_pvc`.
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
        let leftovers =
            observed.pod != PodState::Absent || observed.secrets || (observed.pvc && !keep_pvc);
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
        return out;
    }
    if spec.role == Role::Worker {
        set(
            &mut out,
            DaemonInstanceStatus::new(Phase::Pending).with_reason(Reason::Unsupported),
        );
        return out;
    }
    if spec.suspended {
        if observed.pod != PodState::Absent {
            out.push(Action::DeletePod);
        }
        set(&mut out, carry(&prev, Phase::Suspended, None));
        return out;
    }
    match observed.pod {
        PodState::Running => set(&mut out, carry(&prev, Phase::Ready, None)),
        PodState::Pending => {
            set(&mut out, carry(&prev, Phase::Starting, None));
            out.push(Action::RequeueAfter(STARTING_POLL));
        }
        PodState::Failing(reason) => {
            let mut next = carry(&prev, Phase::Creating, Some(reason));
            next.attempts = prev.attempts + 1;
            if retry::exhausted(next.attempts) {
                next.phase = Phase::Failed;
                set(&mut out, next);
            } else {
                let wait = retry::backoff(next.attempts);
                out.push(Action::DeletePod);
                set(&mut out, next);
                out.push(Action::RequeueAfter(wait));
            }
        }
        PodState::Absent => create(spec, &prev, observed, &mut out, &mut set),
    }
    out
}

fn create(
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
    out.push(Action::Create {
        settings: settings_for(template, spec.role),
        pvc: !observed.pvc,
    });
    let mut next = carry(prev, Phase::Creating, None);
    next.pod_name = Some(super::names::instance_name(&spec.daemon_id));
    next.template_generation = Some(generation);
    set(out, next);
    out.push(Action::RequeueAfter(STARTING_POLL));
}

/// `prev` moved to `phase` with `reason`, keeping the pod, generation and attempts.
fn carry(
    prev: &DaemonInstanceStatus,
    phase: Phase,
    reason: Option<Reason>,
) -> DaemonInstanceStatus {
    let base = DaemonInstanceStatus {
        pod_name: prev.pod_name.clone(),
        template_generation: prev.template_generation,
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
    use crate::daemon_instance::spec::{ParentRef, TemplateRef};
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
            pod: PodState::Absent,
            secrets: false,
            pvc: false,
        }
    }

    fn status(phase: Phase) -> DaemonInstanceStatus {
        DaemonInstanceStatus {
            pod_name: Some("micold-d1".into()),
            template_generation: Some(3),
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

    fn creates(actions: &[Action]) -> Option<bool> {
        actions.iter().find_map(|a| match a {
            Action::Create { pvc, .. } => Some(*pvc),
            _ => None,
        })
    }

    #[test]
    fn a_new_instance_gets_the_finalizer_and_its_objects() {
        let t = template();
        let mut o = observed(&t);
        o.has_finalizer = false;
        let actions = plan(&spec(), None, &o);
        assert_eq!(actions[0], Action::AddFinalizer);
        assert_eq!(creates(&actions), Some(true));
        assert_eq!(phase_set(&actions), Some((Phase::Creating, None)));
        let Some(Action::SetStatus(s)) = actions.iter().find(|a| matches!(a, Action::SetStatus(_)))
        else {
            panic!("{actions:?}")
        };
        assert_eq!(s.pod_name.as_deref(), Some("micold-d1"));
        assert_eq!(s.template_generation, Some(3));
    }

    #[test]
    fn the_phase_follows_the_pod() {
        let t = template();
        let mut o = observed(&t);
        o.pod = PodState::Pending;
        let a = plan(&spec(), Some(&status(Phase::Creating)), &o);
        assert_eq!(phase_set(&a), Some((Phase::Starting, None)));
        assert!(a.contains(&Action::RequeueAfter(STARTING_POLL)));
        let a = plan(&spec(), Some(&status(Phase::Starting)), &o);
        assert_eq!(a, vec![Action::RequeueAfter(STARTING_POLL)]);
        o.pod = PodState::Running;
        let a = plan(&spec(), Some(&status(Phase::Starting)), &o);
        assert_eq!(phase_set(&a), Some((Phase::Ready, None)));
        assert!(plan(&spec(), Some(&status(Phase::Ready)), &o).is_empty());
    }

    #[test]
    fn a_ready_instance_whose_pod_is_gone_is_repaired_on_the_same_volume() {
        let t = template();
        let mut o = observed(&t);
        o.pvc = true;
        o.secrets = true;
        let a = plan(&spec(), Some(&status(Phase::Ready)), &o);
        assert_eq!(creates(&a), Some(false));
        assert_eq!(phase_set(&a), Some((Phase::Creating, None)));
    }

    #[test]
    fn suspend_deletes_the_pod_and_resume_reuses_the_volume() {
        let t = template();
        let mut o = observed(&t);
        o.pod = PodState::Running;
        o.pvc = true;
        let mut s = spec();
        s.suspended = true;
        let a = plan(&s, Some(&status(Phase::Ready)), &o);
        assert!(a.contains(&Action::DeletePod));
        assert!(creates(&a).is_none());
        assert_eq!(phase_set(&a), Some((Phase::Suspended, None)));
        o.pod = PodState::Absent;
        s.suspended = false;
        let a = plan(&s, Some(&status(Phase::Suspended)), &o);
        assert_eq!(creates(&a), Some(false));
    }

    #[test]
    fn a_worker_is_unsupported_and_creates_nothing() {
        let t = template();
        let mut s = spec();
        s.role = Role::Worker;
        s.parent = Some(ParentRef {
            name: "micold-c".into(),
        });
        let a = plan(&s, None, &observed(&t));
        assert!(creates(&a).is_none());
        assert_eq!(
            phase_set(&a),
            Some((Phase::Pending, Some(Reason::Unsupported)))
        );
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
        assert_eq!(creates(&plan(&spec(), Some(&waiting), &o)), Some(true));
        assert!(creates(&a).is_none());
        let a = plan(&spec(), Some(&status(Phase::Ready)), &o);
        assert!(creates(&a).is_some(), "a counted instance is repaired");
    }

    #[test]
    fn a_missing_or_invalid_template_holds_creation_and_leaves_a_running_pod() {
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
        o.pod = PodState::Running;
        assert!(plan(&spec(), Some(&status(Phase::Ready)), &o).is_empty());
        let t = template();
        let mut changed = observed(&t);
        changed.template = Some((&t, 9));
        changed.pod = PodState::Running;
        assert!(
            plan(&spec(), Some(&status(Phase::Ready)), &changed).is_empty(),
            "a template change leaves the running pod"
        );
    }

    #[test]
    fn delete_releases_everything_then_drops_the_finalizer() {
        let t = template();
        let mut o = observed(&t);
        o.deleting = true;
        o.pod = PodState::Running;
        o.secrets = true;
        o.pvc = true;
        let a = plan(&spec(), Some(&status(Phase::Ready)), &o);
        assert!(a.contains(&Action::DeleteOwned { keep_pvc: false }));
        assert_eq!(phase_set(&a), Some((Phase::Terminating, None)));
        o.pod = PodState::Absent;
        o.secrets = false;
        o.pvc = false;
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
    fn a_failing_pod_is_retried_with_backoff_then_failed() {
        let t = template();
        let mut o = observed(&t);
        o.pod = PodState::Failing(Reason::ImagePull);
        let a = plan(&spec(), Some(&status(Phase::Starting)), &o);
        assert!(a.contains(&Action::DeletePod));
        assert!(a.contains(&Action::RequeueAfter(Duration::from_secs(5))));
        assert_eq!(
            phase_set(&a),
            Some((Phase::Creating, Some(Reason::ImagePull)))
        );
        let mut last = status(Phase::Starting);
        last.attempts = 4;
        let a = plan(&spec(), Some(&last), &o);
        assert_eq!(
            phase_set(&a),
            Some((Phase::Failed, Some(Reason::ImagePull)))
        );
        assert!(!a.contains(&Action::DeletePod));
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
