//! A coordinator's runtime as the orchestrator stores it (#2460, data-model.md): where its
//! session runs and how far it got. Milestone 1 uses `Placement::None` (a session started on a
//! chosen daemon) with the `Running` and `Removed` states; milestone 2 adds the dedicated pod:
//! [`step`] is the pure transition of its start (plan *Design* 3 and 4, FR-004, FR-005), fed
//! with what the orchestrator observed and answering the effects to perform. No I/O here.

/// Where a coordinator's session runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// A daemon pod of its own (milestone 2).
    Dedicated,
    /// No dedicated pod: its session is started on a daemon the user chose (US1.4, US5).
    None,
}

/// How far a coordinator's runtime got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PodState {
    /// Its pod is being created or its session started.
    Starting,
    /// Its session runs.
    Running,
    /// Its pod or session was lost and is being replaced.
    Recovering,
    /// It gave up; the cause says why.
    Failed,
    /// It is being removed.
    Removing,
    /// It was removed: every later request on it is refused.
    Removed,
}

macro_rules! text_enum {
    ($ty:ty { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl $ty {
            /// The stored text.
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }

            /// The value stored as `text`; `None` for any other text.
            pub fn parse(text: &str) -> Option<Self> {
                match text { $($text => Some(Self::$variant),)+ _ => None }
            }
        }
    };
}

text_enum!(Placement { Dedicated => "dedicated", None => "none" });
text_enum!(PodState {
    Starting => "starting",
    Running => "running",
    Recovering => "recovering",
    Failed => "failed",
    Removing => "removing",
    Removed => "removed",
});

/// A coordinator's runtime row (data-model.md, `coordinator_runtime`). Not serializable:
/// `instance` names a daemon, which no agent-facing form may carry (SC-006).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PodRecord {
    /// The coordinator's id.
    pub coordinator: String,
    /// Where its session runs.
    pub placement: Placement,
    /// How far it got.
    pub state: PodState,
    /// The last failure's cause key (`coordinator.pod.*`, [`PodCause::key`]).
    pub cause: Option<String>,
    /// The cause in plain words; never a secret.
    pub cause_detail: Option<String>,
    /// The provisioned-daemon row of the current attempt (= its daemon id).
    pub instance: Option<String>,
    /// Failed attempts in the current series.
    pub attempts: u32,
    /// When the current series began, unix seconds.
    pub series_started_at: i64,
    /// When it last became `running`.
    pub running_since: Option<i64>,
    /// Its session on the current daemon.
    pub session: Option<String>,
    /// The first prompt of the last started session.
    pub last_briefing: Option<String>,
    /// When the current daemon's link was first seen down.
    pub unlinked_since: Option<i64>,
    /// When the row last changed, unix seconds.
    pub updated_at: i64,
}

impl PodRecord {
    /// A dedicated coordinator just created (FR-001): `starting`, a new series, no instance.
    pub fn dedicated(coordinator: &str, now: i64) -> Self {
        Self {
            coordinator: coordinator.to_owned(),
            placement: Placement::Dedicated,
            state: PodState::Starting,
            cause: None,
            cause_detail: None,
            instance: None,
            attempts: 0,
            series_started_at: now,
            running_since: None,
            session: None,
            last_briefing: None,
            unlinked_since: None,
            updated_at: now,
        }
    }

    /// `start_coordinator` of a `failed` coordinator (US2.3, FR-005): a fresh series of attempts.
    #[must_use]
    pub fn restarted(&self, now: i64) -> Self {
        Self {
            last_briefing: self.last_briefing.clone(),
            ..Self::dedicated(&self.coordinator, now)
        }
    }

    /// The record after one failed attempt for `cause` (FR-005): counted in the current series,
    /// or the first of a new one when the coordinator had been `running` for at least
    /// `bounds.stable`; the third of a series is `failed`. The instance is forgotten: its row is
    /// removed before the next is created (research R6).
    #[must_use]
    pub fn failed_attempt(
        &self,
        cause: PodCause,
        detail: Option<String>,
        now: i64,
        bounds: &Bounds,
    ) -> Self {
        let stable = self
            .running_since
            .is_some_and(|since| now.saturating_sub(since) >= bounds.stable);
        let (attempts, series_started_at) = if stable {
            (1, now)
        } else {
            (self.attempts.saturating_add(1), self.series_started_at)
        };
        Self {
            state: if attempts >= bounds.max_attempts {
                PodState::Failed
            } else {
                PodState::Starting
            },
            cause: Some(cause.key().to_owned()),
            cause_detail: detail,
            instance: None,
            attempts,
            series_started_at,
            running_since: None,
            session: None,
            updated_at: now,
            ..self.clone()
        }
    }
}

/// Why a coordinator's pod failed (data-model.md, *Cause keys*), each an i18n key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PodCause {
    /// Its instance failed for a reason with no key of its own.
    Failed,
    /// Its daemon did not enrol within the bound (US2.1).
    NotEnrolled,
    /// The listener is not running (US2.4); never counted.
    ListenerNotRunning,
    /// The template keeps volume claims (FR-007, US2.5); nothing is created.
    RetentionKeep,
    /// The namespace's quota refused the pod.
    QuotaExceeded,
    /// No node can take the pod.
    Unschedulable,
    /// The template is missing or cannot make pods.
    NoTemplate,
    /// Its pod was lost (milestone 3).
    Lost,
    /// Its session ended (milestone 3).
    SessionEnded,
}

text_enum!(PodCause {
    Failed => "coordinator.pod.failed",
    NotEnrolled => "coordinator.pod.not_enrolled",
    ListenerNotRunning => "coordinator.pod.listener_not_running",
    RetentionKeep => "coordinator.pod.retention_keep",
    QuotaExceeded => "coordinator.pod.quota_exceeded",
    Unschedulable => "coordinator.pod.unschedulable",
    NoTemplate => "coordinator.pod.no_template",
    Lost => "coordinator.pod.lost",
    SessionEnded => "coordinator.pod.session_ended",
});

impl PodCause {
    /// The i18n key.
    pub fn key(self) -> &'static str {
        self.as_str()
    }
}

/// The key of the refusal of a provisioned-daemon action on a coordinator's daemon (FR-015).
pub const OWNED_KEY: &str = "coordinator.pod.owned";

/// How a start attempt of an instance ended, read from its provisioned row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartFailure {
    /// The listener is not running: the instance is kept and resumed, nothing counted (US2.4).
    ListenerNotRunning,
    /// The orchestrator restarted during the start: taken over, nothing counted (FR-014).
    Interrupted,
    /// A failed attempt (FR-005), with its cause and plain words.
    Counted(PodCause, Option<String>),
}

impl StartFailure {
    /// The failure a provisioned row stored as `cause` (the supervisor's short cause name), with
    /// `reason` in plain words.
    pub fn from_cause(cause: &str, reason: Option<String>) -> Self {
        let counted = |key| Self::Counted(key, reason.clone());
        match cause {
            "listener_not_running" => Self::ListenerNotRunning,
            "interrupted" => Self::Interrupted,
            "link_timeout" => counted(PodCause::NotEnrolled),
            "quota_exceeded" => counted(PodCause::QuotaExceeded),
            "pod_unschedulable" => counted(PodCause::Unschedulable),
            "unsupported" => counted(PodCause::NoTemplate),
            _ => counted(PodCause::Failed),
        }
    }
}

/// The template the coordinator's instances are made from, when the next one is to be created.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateSeen {
    /// Not read this time, or it could not be: wait.
    NotRead,
    /// It makes pods whose claims are deleted with them.
    Ready,
    /// It keeps claims (FR-007): no instance may be made from it.
    Keep,
    /// It is missing or cannot make pods: a failed attempt.
    Missing,
}

/// The current instance, as its provisioned row says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceSeen {
    /// Its start is under way.
    Starting,
    /// Its daemon enrolled and linked.
    Running,
    /// Its start failed.
    Failed(StartFailure),
    /// Its row is gone.
    Absent,
}

/// What the orchestrator observed of one coordinator, for one [`step`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    /// The template, read only while an instance is to be created.
    pub template: TemplateSeen,
    /// The current instance; `None` when the record names none.
    pub instance: Option<InstanceSeen>,
    /// Whether the instance's daemon is linked now.
    pub linked: bool,
    /// The coordinator session the daemon just answered, after a [`Effect::StartSession`].
    pub session: Option<String>,
    /// Unix seconds now.
    pub now: i64,
}

/// Which briefing a session start carries (milestone 3 adds the recovery briefings).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BriefingKind {
    /// The first session of a coordinator (`Briefing::first`).
    First,
}

/// What [`step`] asks the orchestrator to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Create a provisioned row from the template and start it; record it as the instance.
    CreateInstance,
    /// Start the same row again: the listener came back, or a restart interrupted it.
    ResumeInstance(String),
    /// Remove the row: the listener deletes its pod, Secret and claim.
    RemoveInstance(String),
    /// Add the selected projects by URL and start the coordinator session on the daemon.
    StartSession {
        /// Its briefing.
        briefing: BriefingKind,
        /// Refuse a missing area instead of creating it (milestone 3).
        require_existing_area: bool,
    },
    /// The coordinator gave up for this cause.
    Fail(PodCause),
}

/// The bounds of FR-005 and FR-008.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    /// Failed attempts that end a series `failed`.
    pub max_attempts: u32,
    /// Seconds `running` after which a loss begins a new series.
    pub stable: i64,
    /// Seconds a daemon may stay unlinked before it is lost (milestone 3).
    pub relink: i64,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            stable: 600,
            relink: 180,
        }
    }
}

/// The next record of a dedicated coordinator and what to do, from `record` and what was
/// observed. A coordinator with no dedicated pod, or not starting, is left as it is.
pub fn step(record: &PodRecord, seen: &Observation, bounds: &Bounds) -> (PodRecord, Vec<Effect>) {
    let unchanged = (record.clone(), Vec::new());
    if record.placement != Placement::Dedicated || record.state != PodState::Starting {
        return unchanged;
    }
    let now = seen.now;
    let Some(instance) = record.instance.clone() else {
        return match seen.template {
            TemplateSeen::NotRead => unchanged,
            TemplateSeen::Ready => (record.clone(), vec![Effect::CreateInstance]),
            TemplateSeen::Keep => {
                let failed = PodRecord {
                    state: PodState::Failed,
                    cause: Some(PodCause::RetentionKeep.key().to_owned()),
                    cause_detail: None,
                    updated_at: now,
                    ..record.clone()
                };
                (failed, vec![Effect::Fail(PodCause::RetentionKeep)])
            }
            TemplateSeen::Missing => counted(record, PodCause::NoTemplate, None, now, bounds, None),
        };
    };
    match &seen.instance {
        None | Some(InstanceSeen::Starting) => unchanged,
        Some(InstanceSeen::Absent) => counted(record, PodCause::Failed, None, now, bounds, None),
        Some(InstanceSeen::Failed(StartFailure::Counted(cause, detail))) => {
            counted(record, *cause, detail.clone(), now, bounds, Some(instance))
        }
        Some(InstanceSeen::Failed(StartFailure::Interrupted)) => {
            (record.clone(), vec![Effect::ResumeInstance(instance)])
        }
        Some(InstanceSeen::Failed(StartFailure::ListenerNotRunning)) => {
            let waiting = PodRecord {
                cause: Some(PodCause::ListenerNotRunning.key().to_owned()),
                cause_detail: None,
                updated_at: now,
                ..record.clone()
            };
            (waiting, vec![Effect::ResumeInstance(instance)])
        }
        Some(InstanceSeen::Running) if !seen.linked => unchanged,
        Some(InstanceSeen::Running) => match &seen.session {
            None => (
                record.clone(),
                vec![Effect::StartSession {
                    briefing: BriefingKind::First,
                    require_existing_area: false,
                }],
            ),
            Some(session) => {
                let running = PodRecord {
                    state: PodState::Running,
                    cause: None,
                    cause_detail: None,
                    running_since: Some(now),
                    session: Some(session.clone()),
                    updated_at: now,
                    ..record.clone()
                };
                (running, Vec::new())
            }
        },
    }
}

/// One failed attempt: the instance (if any) removed, and `Fail` when it was the last.
fn counted(
    record: &PodRecord,
    cause: PodCause,
    detail: Option<String>,
    now: i64,
    bounds: &Bounds,
    instance: Option<String>,
) -> (PodRecord, Vec<Effect>) {
    let next = record.failed_attempt(cause, detail, now, bounds);
    let mut effects: Vec<Effect> = instance.into_iter().map(Effect::RemoveInstance).collect();
    if next.state == PodState::Failed {
        effects.push(Effect::Fail(cause));
    }
    (next, effects)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_and_placement_reads_back_from_its_text() {
        for state in [
            PodState::Starting,
            PodState::Running,
            PodState::Recovering,
            PodState::Failed,
            PodState::Removing,
            PodState::Removed,
        ] {
            assert_eq!(PodState::parse(state.as_str()), Some(state));
        }
        for placement in [Placement::Dedicated, Placement::None] {
            assert_eq!(Placement::parse(placement.as_str()), Some(placement));
        }
        assert_eq!(PodState::parse("gone"), None);
    }

    const NOW: i64 = 1_000;

    fn starting() -> PodRecord {
        PodRecord::dedicated("c1", NOW)
    }

    fn with_instance(record: &PodRecord, id: &str) -> PodRecord {
        PodRecord {
            instance: Some(id.to_owned()),
            ..record.clone()
        }
    }

    fn seen(template: TemplateSeen, instance: Option<InstanceSeen>, now: i64) -> Observation {
        Observation {
            template,
            instance,
            linked: false,
            session: None,
            now,
        }
    }

    fn run(record: &PodRecord, seen: &Observation) -> (PodRecord, Vec<Effect>) {
        step(record, seen, &Bounds::default())
    }

    fn timed_out() -> InstanceSeen {
        InstanceSeen::Failed(StartFailure::from_cause("link_timeout", None))
    }

    #[test]
    fn default_bounds_are_three_attempts_ten_minutes_and_three_minutes() {
        assert_eq!(
            Bounds::default(),
            Bounds {
                max_attempts: 3,
                stable: 600,
                relink: 180
            }
        );
    }

    #[test]
    fn a_starting_coordinator_with_no_instance_creates_one_from_a_deleting_template() {
        let (next, effects) = run(&starting(), &seen(TemplateSeen::Ready, None, NOW));
        assert_eq!(effects, vec![Effect::CreateInstance]);
        assert_eq!(next, starting());
    }

    #[test]
    fn an_unread_template_waits_and_creates_nothing() {
        let (next, effects) = run(&starting(), &seen(TemplateSeen::NotRead, None, NOW));
        assert!(effects.is_empty());
        assert_eq!(next, starting());
    }

    #[test]
    fn a_keeping_template_fails_the_coordinator_without_an_attempt() {
        let (next, effects) = run(&starting(), &seen(TemplateSeen::Keep, None, NOW + 1));
        assert_eq!(effects, vec![Effect::Fail(PodCause::RetentionKeep)]);
        assert_eq!(next.state, PodState::Failed);
        assert_eq!(
            next.cause.as_deref(),
            Some("coordinator.pod.retention_keep")
        );
        assert_eq!(next.attempts, 0);
        assert_eq!(next.instance, None);
    }

    #[test]
    fn a_missing_template_is_a_failed_attempt() {
        let (next, effects) = run(&starting(), &seen(TemplateSeen::Missing, None, NOW));
        assert!(effects.is_empty());
        assert_eq!(next.state, PodState::Starting);
        assert_eq!(next.attempts, 1);
        assert_eq!(next.cause.as_deref(), Some("coordinator.pod.no_template"));
    }

    #[test]
    fn an_instance_under_way_or_running_but_unlinked_waits() {
        let record = with_instance(&starting(), "d1");
        for instance in [InstanceSeen::Starting, InstanceSeen::Running] {
            let (next, effects) = run(&record, &seen(TemplateSeen::NotRead, Some(instance), NOW));
            assert!(effects.is_empty());
            assert_eq!(next, record);
        }
    }

    #[test]
    fn a_linked_daemon_gets_the_first_session_and_is_running_only_once_it_answers() {
        let record = with_instance(&starting(), "d1");
        let linked = Observation {
            linked: true,
            ..seen(TemplateSeen::NotRead, Some(InstanceSeen::Running), NOW + 5)
        };
        let (next, effects) = run(&record, &linked);
        assert_eq!(
            effects,
            vec![Effect::StartSession {
                briefing: BriefingKind::First,
                require_existing_area: false
            }]
        );
        assert_eq!(
            next.state,
            PodState::Starting,
            "not running before the session"
        );
        let answered = Observation {
            session: Some("s1".into()),
            ..linked
        };
        let (next, effects) = run(&record, &answered);
        assert!(effects.is_empty());
        assert_eq!(next.state, PodState::Running);
        assert_eq!(next.session.as_deref(), Some("s1"));
        assert_eq!(next.running_since, Some(NOW + 5));
        assert_eq!(next.cause, None);
        assert_eq!(next.instance.as_deref(), Some("d1"));
    }

    #[test]
    fn an_enrol_timeout_removes_the_instance_and_counts() {
        let record = with_instance(&starting(), "d1");
        let (next, effects) = run(
            &record,
            &seen(TemplateSeen::NotRead, Some(timed_out()), NOW),
        );
        assert_eq!(effects, vec![Effect::RemoveInstance("d1".into())]);
        assert_eq!(next.state, PodState::Starting);
        assert_eq!(next.attempts, 1);
        assert_eq!(next.instance, None);
        assert_eq!(next.cause.as_deref(), Some("coordinator.pod.not_enrolled"));
    }

    #[test]
    fn three_failed_attempts_end_failed_with_the_cause() {
        let mut record = starting();
        let mut created = 0;
        for n in 1..=3 {
            let (next, effects) = run(&record, &seen(TemplateSeen::Ready, None, NOW + n));
            assert_eq!(effects, vec![Effect::CreateInstance]);
            created += 1;
            let id = format!("d{n}");
            let (next, effects) = run(
                &with_instance(&next, &id),
                &seen(TemplateSeen::NotRead, Some(timed_out()), NOW + n),
            );
            assert!(effects.contains(&Effect::RemoveInstance(id)));
            record = next;
        }
        assert_eq!(created, 3);
        assert_eq!(record.state, PodState::Failed);
        assert_eq!(record.attempts, 3);
        assert_eq!(
            record.cause.as_deref(),
            Some("coordinator.pod.not_enrolled")
        );
        let (after, effects) = run(&record, &seen(TemplateSeen::Ready, None, NOW + 9));
        assert!(effects.is_empty(), "a failed coordinator creates nothing");
        assert_eq!(after, record);
    }

    #[test]
    fn the_third_failure_says_fail_with_its_cause() {
        let record = PodRecord {
            attempts: 2,
            ..with_instance(&starting(), "d3")
        };
        let failed = InstanceSeen::Failed(StartFailure::from_cause(
            "quota_exceeded",
            Some("quota".into()),
        ));
        let (next, effects) = run(&record, &seen(TemplateSeen::NotRead, Some(failed), NOW));
        assert_eq!(
            effects,
            vec![
                Effect::RemoveInstance("d3".into()),
                Effect::Fail(PodCause::QuotaExceeded)
            ]
        );
        assert_eq!(next.state, PodState::Failed);
        assert_eq!(next.cause_detail.as_deref(), Some("quota"));
    }

    #[test]
    fn listener_not_running_is_shown_resumed_and_never_counted() {
        let record = PodRecord {
            attempts: 2,
            ..with_instance(&starting(), "d1")
        };
        let down = InstanceSeen::Failed(StartFailure::from_cause("listener_not_running", None));
        let (next, effects) = run(&record, &seen(TemplateSeen::NotRead, Some(down), NOW));
        assert_eq!(effects, vec![Effect::ResumeInstance("d1".into())]);
        assert_eq!(next.attempts, 2);
        assert_eq!(next.state, PodState::Starting);
        assert_eq!(next.instance.as_deref(), Some("d1"));
        assert_eq!(
            next.cause.as_deref(),
            Some("coordinator.pod.listener_not_running")
        );
    }

    #[test]
    fn an_interrupted_start_is_taken_over_uncounted() {
        let record = PodRecord {
            attempts: 1,
            ..with_instance(&starting(), "d1")
        };
        let cut = InstanceSeen::Failed(StartFailure::from_cause("interrupted", None));
        let (next, effects) = run(&record, &seen(TemplateSeen::NotRead, Some(cut), NOW));
        assert_eq!(effects, vec![Effect::ResumeInstance("d1".into())]);
        assert_eq!(next, record);
    }

    #[test]
    fn a_vanished_instance_is_a_failed_attempt() {
        let record = with_instance(&starting(), "d1");
        let (next, effects) = run(
            &record,
            &seen(TemplateSeen::NotRead, Some(InstanceSeen::Absent), NOW),
        );
        assert!(effects.is_empty(), "nothing is left to remove");
        assert_eq!(next.attempts, 1);
        assert_eq!(next.instance, None);
    }

    #[test]
    fn a_failure_after_ten_stable_minutes_begins_a_new_series() {
        let bounds = Bounds::default();
        let running = PodRecord {
            state: PodState::Running,
            attempts: 2,
            running_since: Some(NOW),
            ..with_instance(&starting(), "d1")
        };
        let early = running.failed_attempt(PodCause::Lost, None, NOW + 599, &bounds);
        assert_eq!(early.attempts, 3);
        assert_eq!(early.state, PodState::Failed);
        let late = running.failed_attempt(PodCause::Lost, None, NOW + 600, &bounds);
        assert_eq!(late.attempts, 1);
        assert_eq!(late.series_started_at, NOW + 600);
        assert_eq!(late.state, PodState::Starting);
    }

    #[test]
    fn start_coordinator_resets_the_series() {
        let failed = PodRecord {
            state: PodState::Failed,
            attempts: 3,
            cause: Some(PodCause::NotEnrolled.key().into()),
            last_briefing: Some("brief".into()),
            ..starting()
        };
        let again = failed.restarted(NOW + 50);
        assert_eq!(again.state, PodState::Starting);
        assert_eq!(again.attempts, 0);
        assert_eq!(again.cause, None);
        assert_eq!(again.series_started_at, NOW + 50);
        assert_eq!(again.last_briefing.as_deref(), Some("brief"));
        let (_, effects) = run(&again, &seen(TemplateSeen::Ready, None, NOW + 51));
        assert_eq!(effects, vec![Effect::CreateInstance]);
    }

    #[test]
    fn a_coordinator_without_a_dedicated_pod_is_left_alone() {
        let none = PodRecord {
            placement: Placement::None,
            ..starting()
        };
        let (next, effects) = run(&none, &seen(TemplateSeen::Ready, None, NOW));
        assert!(effects.is_empty());
        assert_eq!(next, none);
    }

    #[test]
    fn every_cause_key_is_dotted_and_reads_back() {
        for cause in [
            PodCause::Failed,
            PodCause::NotEnrolled,
            PodCause::ListenerNotRunning,
            PodCause::RetentionKeep,
            PodCause::QuotaExceeded,
            PodCause::Unschedulable,
            PodCause::NoTemplate,
            PodCause::Lost,
            PodCause::SessionEnded,
        ] {
            assert!(cause.key().starts_with("coordinator.pod."));
            assert_eq!(PodCause::parse(cause.key()), Some(cause));
        }
    }
}
