//! A coordinator's runtime as the orchestrator stores it (#2460, data-model.md): where its
//! session runs and how far it got. Milestone 1 uses `Placement::None` (a session started on a
//! chosen daemon) with the `Running` and `Removed` states; milestone 2 adds the dedicated pod:
//! [`step`] is the pure transition of its start (plan *Design* 3 and 4, FR-004, FR-005), and
//! milestone 3 its loss and recovery (plan *Design* 6, FR-008, FR-009), fed with what the
//! orchestrator observed and answering the effects to perform. No I/O here.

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

pub(crate) use crate::platform::text_enum::text_enum;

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

    /// The record while there is no room, for `cause` (#2915 FR-015). No attempt is spent, and
    /// `updated_at` stays: a recovery's turn in the queue for places is counted from its loss.
    #[must_use]
    fn waiting(&self, cause: PodCause, detail: Option<String>) -> Self {
        Self {
            cause: Some(cause.key().to_owned()),
            cause_detail: detail,
            ..self.clone()
        }
    }

    /// The record once there is room: a wait's cause is over, a failed attempt's stays.
    #[must_use]
    fn placed(&self) -> Self {
        let waited = matches!(
            self.cause.as_deref().and_then(PodCause::parse),
            Some(PodCause::NoPlace | PodCause::Unschedulable | PodCause::QuotaExceeded)
        );
        if !waited {
            return self.clone();
        }
        Self {
            cause: None,
            cause_detail: None,
            ..self.clone()
        }
    }

    /// The record after one failed attempt for `cause` (FR-005): counted in the current series,
    /// or the first of a new one when the coordinator had been `running` for at least
    /// `bounds.stable`; the third of a series is `failed`. The instance is forgotten: its row is
    /// removed before the next is created (research R6). A recovery stays a recovery.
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
            } else if self.state == PodState::Recovering {
                PodState::Recovering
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
            unlinked_since: None,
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
    /// Every place of the template is taken (#2915 FR-015): it waits, nothing is counted.
    NoPlace,
    /// The template is missing or cannot make pods.
    NoTemplate,
    /// Its pod was lost (milestone 3).
    Lost,
    /// Its session ended (milestone 3).
    SessionEnded,
    /// A template change is replacing its pod (#2820): nothing is counted, and it stays `running`.
    Rollout,
}

text_enum!(PodCause {
    Failed => "coordinator.pod.failed",
    NotEnrolled => "coordinator.pod.not_enrolled",
    ListenerNotRunning => "coordinator.pod.listener_not_running",
    RetentionKeep => "coordinator.pod.retention_keep",
    QuotaExceeded => "coordinator.pod.quota_exceeded",
    Unschedulable => "coordinator.pod.unschedulable",
    NoPlace => "coordinator.pod.no_place",
    NoTemplate => "coordinator.pod.no_template",
    Lost => "coordinator.pod.lost",
    SessionEnded => "coordinator.pod.session_ended",
    Rollout => "coordinator.pod.rollout",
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
            "link_timeout" | "image_pull" | "storage_failed" => counted(PodCause::NotEnrolled),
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
    /// The cluster has no room for its pod yet (#2915 FR-015), with the cluster's own words.
    Waiting(PodCause, Option<String>),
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
    /// Whether it may take a place of the template now (#2915 FR-015), asked with a `Ready`
    /// template; `None` when that could not be told: wait.
    pub place: Option<bool>,
    /// The current instance; `None` when the record names none.
    pub instance: Option<InstanceSeen>,
    /// Whether the instance's daemon is linked now; `None` when that could not be told (a store
    /// or directory read failed): nothing is decided on it.
    pub linked: Option<bool>,
    /// Of a `running` coordinator: whether a template change is rolling out to its instance, so its
    /// pod is being replaced on the same volume (#2820). `None` when that could not be told. Read only
    /// where it decides something; `Some(false)` otherwise.
    pub rolling: Option<bool>,
    /// Of a `running` coordinator whose daemon is not linked: whether its certificate has expired, so
    /// it cannot link until it is let back in (#3064).
    pub expired: bool,
    /// Of a `running` coordinator whose daemon is linked: whether the daemon lists its recorded
    /// session; `None` when not asked.
    pub session_listed: Option<bool>,
    /// The daemon's answer to the [`Effect::StartSession`] just sent.
    pub answer: Option<SessionAnswer>,
    /// Unix seconds now.
    pub now: i64,
}

/// Which briefing a session start carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BriefingKind {
    /// The first session of a coordinator (`Briefing::first`).
    First,
    /// The first session on a new pod after a loss (`Briefing::after_loss`, FR-011).
    AfterLoss,
    /// A new session in the kept area after the last one ended (`Briefing::after_session_end`).
    AfterSessionEnd,
}

/// What a daemon answered a coordinator session start (contracts/link-protocol.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionAnswer {
    /// It started this session.
    Started(String),
    /// The area already holds this session (FR-018): it is the coordinator's own.
    Occupied(String),
    /// The start required the area and it is not there: the volume is new (R9).
    AreaMissing,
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
    /// Retire a lost instance (FR-010, FR-012): its coordinator's running units on it `stopped`,
    /// its row removed, its daemon id revoked so a returning daemon is refused at link (US3.4).
    Retire(String),
    /// Add the selected projects by URL and start the coordinator session on the daemon.
    StartSession {
        /// Its briefing.
        briefing: BriefingKind,
        /// Refuse a missing area instead of creating it (milestone 3).
        require_existing_area: bool,
    },
    /// Say that this instance is kept past the relink bound although its daemon does not link: its
    /// certificate expired and it has not come back (#3064).
    WarnExpired(String),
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
    /// Seconds a daemon may stay unlinked before it is lost (FR-008): lost past it.
    pub relink: i64,
    /// Past [`Self::relink`] a daemon is not lost for being unlinked, only when its instance is
    /// found gone, and a session that ended while it was unlinked is no failed attempt (BUG-2829).
    pub keep_unlinked: bool,
}

impl Bounds {
    /// Whether a daemon unlinked since `since` is past the relink bound at `now`.
    pub fn relink_over(&self, since: Option<i64>, now: i64) -> bool {
        since.is_some_and(|since| now.saturating_sub(since) > self.relink)
    }
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            stable: 600,
            relink: 180,
            keep_unlinked: false,
        }
    }
}

/// The next record of a dedicated coordinator and what to do, from `record` and what was
/// observed. A coordinator with no dedicated pod, or `failed`, `removing` or `removed`, is left as
/// it is: a removal is the removal path's alone (plan *Design* 7).
pub fn step(record: &PodRecord, seen: &Observation, bounds: &Bounds) -> (PodRecord, Vec<Effect>) {
    if record.placement != Placement::Dedicated {
        return (record.clone(), Vec::new());
    }
    match record.state {
        PodState::Starting | PodState::Recovering => start(record, seen, bounds),
        PodState::Running => running(record, seen, bounds),
        PodState::Failed | PodState::Removing | PodState::Removed => (record.clone(), Vec::new()),
    }
}

/// A start, or a recovery's start on a new instance (FR-004, FR-005, FR-011).
fn start(record: &PodRecord, seen: &Observation, bounds: &Bounds) -> (PodRecord, Vec<Effect>) {
    let unchanged = (record.clone(), Vec::new());
    let now = seen.now;
    let Some(instance) = record.instance.clone() else {
        return match seen.template {
            TemplateSeen::NotRead => unchanged,
            TemplateSeen::Ready => match seen.place {
                None => unchanged,
                Some(false) => (record.waiting(PodCause::NoPlace, None), Vec::new()),
                Some(true) => (record.placed(), vec![Effect::CreateInstance]),
            },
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
        None => unchanged,
        Some(InstanceSeen::Starting) => (record.placed(), Vec::new()),
        Some(InstanceSeen::Waiting(cause, detail)) => {
            (record.waiting(*cause, detail.clone()), Vec::new())
        }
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
        Some(InstanceSeen::Running) if seen.linked != Some(true) => unchanged,
        Some(InstanceSeen::Running) => match &seen.answer {
            None => {
                let briefing = if record.state == PodState::Recovering {
                    BriefingKind::AfterLoss
                } else {
                    BriefingKind::First
                };
                (
                    record.clone(),
                    vec![Effect::StartSession {
                        briefing,
                        require_existing_area: false,
                    }],
                )
            }
            // An area that already holds a session holds the coordinator's own: a start the
            // orchestrator was stopped in after the daemon took it (FR-014, drift-M2.md).
            Some(SessionAnswer::Started(session) | SessionAnswer::Occupied(session)) => {
                (running_on(record, session, now), Vec::new())
            }
            Some(SessionAnswer::AreaMissing) => counted(
                record,
                PodCause::Failed,
                Some("the state area was not made".to_owned()),
                now,
                bounds,
                Some(instance),
            ),
        },
    }
}

/// `record` running `session` since `now`.
fn running_on(record: &PodRecord, session: &str, now: i64) -> PodRecord {
    PodRecord {
        state: PodState::Running,
        cause: None,
        cause_detail: None,
        running_since: Some(now),
        session: Some(session.to_owned()),
        unlinked_since: None,
        updated_at: now,
        ..record.clone()
    }
}

/// A running coordinator: its loss (FR-008) or its session's end (FR-009).
fn running(record: &PodRecord, seen: &Observation, bounds: &Bounds) -> (PodRecord, Vec<Effect>) {
    let now = seen.now;
    let Some(instance) = record.instance.clone() else {
        return lost(record, now, bounds, None);
    };
    match &seen.instance {
        Some(InstanceSeen::Absent | InstanceSeen::Failed(StartFailure::Counted(..))) => {
            return lost(record, now, bounds, Some(instance));
        }
        // The listener, or this orchestrator, stopped under a start of the same row: take it
        // over, nothing counted (FR-014).
        Some(InstanceSeen::Failed(
            StartFailure::Interrupted | StartFailure::ListenerNotRunning,
        )) => {
            return (record.clone(), vec![Effect::ResumeInstance(instance)]);
        }
        // The row could not be read: nothing is decided on it (review A M3 F5).
        None => return (record.clone(), Vec::new()),
        _ => {}
    }
    let Some(linked) = seen.linked else {
        return (record.clone(), Vec::new());
    };
    let rolled = record.cause.as_deref() == Some(PodCause::Rollout.key());
    if !linked {
        match seen.rolling {
            None => return (record.clone(), Vec::new()),
            // Its pod is being replaced on the same volume (#2820): not a loss, however long the new
            // image takes. `unlinked_since` moves along, so the relink bound runs from the rollout's end.
            Some(true) => {
                let held = PodRecord {
                    unlinked_since: Some(now),
                    updated_at: now,
                    ..record.waiting(PodCause::Rollout, None)
                };
                return (held, Vec::new());
            }
            Some(false) => {}
        }
        // Its volume is not given up for the expiry: the bound runs from when it could link again. The
        // record is not changed otherwise while it is away, so `updated_at` says since when: told
        // once, as that passes the bound.
        if seen.expired && !bounds.keep_unlinked {
            let since = record.unlinked_since.map_or(now, |_| record.updated_at);
            let over = |at| bounds.relink_over(Some(since), at);
            let told = record.unlinked_since.is_some_and(over);
            let expired = PodRecord {
                unlinked_since: Some(now),
                updated_at: since,
                ..record.clone()
            };
            let effects = if over(now) && !told {
                vec![Effect::WarnExpired(instance)]
            } else {
                Vec::new()
            };
            return (expired, effects);
        }
        return match record.unlinked_since {
            None => {
                let unlinked = PodRecord {
                    unlinked_since: Some(now),
                    updated_at: now,
                    ..record.clone()
                };
                (unlinked, Vec::new())
            }
            since if !bounds.keep_unlinked && bounds.relink_over(since, now) => {
                lost(record, now, bounds, Some(instance))
            }
            Some(_) => (record.clone(), Vec::new()),
        };
    }
    // Where unlinked daemons are kept, the clock stays until the session's fate is known: an end that came
    // with the daemon's restart is told from any other by it (BUG-2829).
    let settled =
        !bounds.keep_unlinked || seen.session_listed == Some(true) || seen.answer.is_some();
    let relinked = if settled && record.unlinked_since.is_some() {
        PodRecord {
            unlinked_since: None,
            updated_at: now,
            ..record.clone()
        }
    } else {
        record.clone()
    };
    // The old pod may still be linked when its session ends under a rollout.
    let rolling = seen.rolling == Some(true);
    let marked = if rolling && seen.session_listed == Some(false) {
        relinked.waiting(PodCause::Rollout, None)
    } else {
        relinked.clone()
    };
    match &seen.answer {
        // The session a rollout ended (#2820): neither a failure nor a fresh start.
        Some(SessionAnswer::Started(session)) if rolled || rolling => {
            let kept = PodRecord {
                running_since: record.running_since,
                ..running_on(record, session, now)
            };
            (kept, Vec::new())
        }
        // The session ended with a restart of its kept daemon: not a failed attempt, or a few restarts
        // of the stack in a row would retire the instance with its volume (BUG-2829).
        Some(SessionAnswer::Started(session))
            if bounds.keep_unlinked && record.unlinked_since.is_some() =>
        {
            // The credit of the time it ran stays: a restart is neither a failure nor a fresh start.
            let kept = PodRecord {
                running_since: record.running_since,
                ..running_on(record, session, now)
            };
            (kept, Vec::new())
        }
        // The new session is the restart: counted by the series rule (FR-005, FR-009).
        Some(SessionAnswer::Started(session)) => {
            let next = record.failed_attempt(PodCause::SessionEnded, None, now, bounds);
            if next.state == PodState::Failed {
                return (
                    next,
                    vec![
                        // Its units are stopped and its daemon retired, as on a loss (FR-012).
                        Effect::Retire(instance),
                        Effect::Fail(PodCause::SessionEnded),
                    ],
                );
            }
            let restarted = PodRecord {
                instance: Some(instance),
                ..running_on(&next, session, now)
            };
            (restarted, Vec::new())
        }
        // The session is there after all (US3.3): recorded, nothing counted.
        Some(SessionAnswer::Occupied(session)) => {
            let kept = PodRecord {
                session: Some(session.clone()),
                updated_at: now,
                ..relinked
            };
            (kept, Vec::new())
        }
        // The daemon relinked without the area: its volume is new (R9, D10).
        Some(SessionAnswer::AreaMissing) => lost(record, now, bounds, Some(instance)),
        None if seen.session_listed == Some(false) => (
            marked,
            vec![Effect::StartSession {
                briefing: BriefingKind::AfterSessionEnd,
                require_existing_area: true,
            }],
        ),
        // The session outlived the rollout, or there was nothing to restart.
        None if rolled && seen.session_listed == Some(true) && seen.rolling == Some(false) => {
            let over = PodRecord {
                cause: None,
                cause_detail: None,
                updated_at: now,
                ..relinked
            };
            (over, Vec::new())
        }
        None => (relinked, Vec::new()),
    }
}

/// A loss (FR-008, FR-010): counted by the series rule, the old instance retired, and a recovery
/// on a new one, or `failed` at the end of the series.
fn lost(
    record: &PodRecord,
    now: i64,
    bounds: &Bounds,
    instance: Option<String>,
) -> (PodRecord, Vec<Effect>) {
    let mut next = record.failed_attempt(PodCause::Lost, None, now, bounds);
    if next.state == PodState::Starting {
        next.state = PodState::Recovering;
    }
    // The last session's briefing is not the one after this loss: `Retire` stores that one, and
    // a recovery without it builds it from the records (FR-011).
    next.last_briefing = None;
    let mut effects: Vec<Effect> = instance.into_iter().map(Effect::Retire).collect();
    if next.state == PodState::Failed {
        effects.push(Effect::Fail(PodCause::Lost));
    }
    (next, effects)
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
            place: Some(true),
            instance,
            linked: Some(false),
            rolling: Some(false),
            expired: false,
            session_listed: None,
            answer: None,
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
                relink: 180,
                keep_unlinked: false
            }
        );
    }

    #[test]
    fn a_starting_coordinator_with_no_instance_creates_one_from_a_deleting_template() {
        let (next, effects) = run(&starting(), &seen(TemplateSeen::Ready, None, NOW));
        assert_eq!(effects, vec![Effect::CreateInstance]);
        assert_eq!(next, starting());
    }

    /// #2915 US3.5, US3.6: without a place it waits however long, spends no attempt and keeps its
    /// turn; with one it goes on by itself.
    #[test]
    fn a_coordinator_without_a_place_waits_uncounted_and_keeps_its_turn() {
        for state in [PodState::Starting, PodState::Recovering] {
            let mut record = PodRecord {
                state,
                attempts: 2,
                ..starting()
            };
            for minutes in [0, 10, 600] {
                let full = Observation {
                    place: Some(false),
                    ..seen(TemplateSeen::Ready, None, NOW + minutes * 60)
                };
                let (next, effects) = run(&record, &full);
                assert!(effects.is_empty(), "{effects:?}");
                assert_eq!((next.state, next.attempts), (state, 2));
                assert_eq!(next.cause.as_deref(), Some("coordinator.pod.no_place"));
                assert_eq!(next.updated_at, record.updated_at, "its turn");
                record = next;
            }
            let untold = Observation {
                place: None,
                ..seen(TemplateSeen::Ready, None, NOW)
            };
            assert_eq!(run(&record, &untold), (record.clone(), vec![]));
            let (next, effects) = run(&record, &seen(TemplateSeen::Ready, None, NOW));
            assert_eq!(effects, vec![Effect::CreateInstance]);
            assert_eq!(next.cause, None);
        }
    }

    /// #2915 US3.7: a pod the cluster has no room for is a wait with the cluster's words.
    #[test]
    fn a_pod_without_room_in_the_cluster_waits_uncounted_until_it_is_placed() {
        let record = PodRecord {
            state: PodState::Recovering,
            attempts: 1,
            ..with_instance(&starting(), "d1")
        };
        let words = Some("0/3 nodes: insufficient cpu".to_owned());
        for cause in [
            PodCause::NoPlace,
            PodCause::Unschedulable,
            PodCause::QuotaExceeded,
        ] {
            let wait = InstanceSeen::Waiting(cause, words.clone());
            let look = seen(TemplateSeen::NotRead, Some(wait), NOW + 600);
            let (next, effects) = run(&record, &look);
            assert!(effects.is_empty(), "{effects:?}");
            assert_eq!((next.state, next.attempts), (PodState::Recovering, 1));
            assert_eq!(next.instance.as_deref(), Some("d1"));
            assert_eq!(next.cause.as_deref(), Some(cause.key()));
            assert_eq!(next.cause_detail, words);
            let look = seen(
                TemplateSeen::NotRead,
                Some(InstanceSeen::Starting),
                NOW + 700,
            );
            let (placed, effects) = run(&next, &look);
            assert!(effects.is_empty());
            assert_eq!((placed.cause, placed.cause_detail), (None, None));
        }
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
            linked: Some(true),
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
            answer: Some(SessionAnswer::Started("s1".into())),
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

    /// A coordinator running session `s1` on `d1` since `NOW`, after `attempts` failures.
    fn running(attempts: u32) -> PodRecord {
        PodRecord {
            state: PodState::Running,
            attempts,
            running_since: Some(NOW),
            session: Some("s1".into()),
            ..with_instance(&starting(), "d1")
        }
    }

    fn up(listed: Option<bool>, answer: Option<SessionAnswer>, now: i64) -> Observation {
        Observation {
            linked: Some(true),
            expired: false,
            session_listed: listed,
            answer,
            ..seen(TemplateSeen::NotRead, Some(InstanceSeen::Running), now)
        }
    }

    fn down(now: i64) -> Observation {
        seen(TemplateSeen::NotRead, Some(InstanceSeen::Running), now)
    }

    fn rolling(observed: Observation) -> Observation {
        Observation {
            rolling: Some(true),
            ..observed
        }
    }

    /// #2820: a template rollout replaces the pod on the same volume. However long the new image
    /// takes, the instance is kept and nothing is counted; the relink bound runs from its end.
    #[test]
    fn a_daemon_unlinked_by_a_rollout_is_not_lost_until_the_bound_after_it() {
        let (first, effects) = run(&running(2), &rolling(down(NOW + 10)));
        assert!(effects.is_empty());
        assert_eq!(first.cause.as_deref(), Some("coordinator.pod.rollout"));
        let (held, effects) = run(&first, &rolling(down(NOW + 3_600)));
        assert!(effects.is_empty());
        assert_eq!(
            (held.state, held.attempts, held.unlinked_since),
            (PodState::Running, 2, Some(NOW + 3_600))
        );
        let (kept, effects) = run(&held, &down(NOW + 3_600 + 179));
        assert!(effects.is_empty());
        let (lost, effects) = run(&kept, &down(NOW + 3_600 + 181));
        assert_eq!(effects, vec![Effect::Retire("d1".into())]);
        assert_eq!(lost.cause.as_deref(), Some("coordinator.pod.lost"));
    }

    #[test]
    fn an_unlinked_daemon_whose_rollout_cannot_be_told_is_left_as_it_is() {
        let record = PodRecord {
            unlinked_since: Some(NOW),
            ..running(2)
        };
        let unknown = Observation {
            rolling: None,
            ..down(NOW + 3_600)
        };
        assert_eq!(run(&record, &unknown), (record.clone(), vec![]));
    }

    #[test]
    fn the_session_restarted_after_a_rollout_spends_no_attempt() {
        let (marked, _) = run(&running(2), &rolling(down(NOW + 10)));
        let (restart, effects) = run(&marked, &up(Some(false), None, NOW + 60));
        assert_eq!(
            effects,
            vec![Effect::StartSession {
                briefing: BriefingKind::AfterSessionEnd,
                require_existing_area: true,
            }]
        );
        let started = up(
            Some(false),
            Some(SessionAnswer::Started("s2".into())),
            NOW + 60,
        );
        let (next, effects) = run(&restart, &started);
        assert!(effects.is_empty());
        assert_eq!(
            (next.state, next.attempts, next.session.as_deref()),
            (PodState::Running, 2, Some("s2"))
        );
        assert_eq!(
            (next.cause, next.running_since, next.unlinked_since),
            (None, Some(NOW), None),
            "the mark is gone and the time it ran stays"
        );
    }

    /// The old pod is still linked when its session ends under the rollout.
    #[test]
    fn a_session_that_ends_under_a_rollout_while_linked_spends_no_attempt() {
        let ended = rolling(up(
            Some(false),
            Some(SessionAnswer::Started("s2".into())),
            NOW + 10,
        ));
        let (next, effects) = run(&running(2), &ended);
        assert!(effects.is_empty());
        assert_eq!((next.state, next.attempts), (PodState::Running, 2));
    }

    #[test]
    fn the_rollout_mark_stays_while_it_runs_and_goes_when_the_session_is_still_there() {
        let (marked, _) = run(&running(0), &rolling(down(NOW + 10)));
        let (still, _) = run(&marked, &rolling(up(Some(true), None, NOW + 20)));
        assert_eq!(still.cause.as_deref(), Some("coordinator.pod.rollout"));
        let (over, effects) = run(&still, &up(Some(true), None, NOW + 30));
        assert!(effects.is_empty());
        assert_eq!((over.cause, over.unlinked_since), (None, None));
    }

    #[test]
    fn an_unlinked_daemon_is_kept_at_179_seconds_and_lost_at_181() {
        let (first, effects) = run(&running(0), &down(NOW + 10));
        assert!(effects.is_empty());
        assert_eq!(first.unlinked_since, Some(NOW + 10));
        let (kept, effects) = run(&first, &down(NOW + 10 + 179));
        assert!(effects.is_empty());
        assert_eq!(kept, first);
        let (lost, effects) = run(&first, &down(NOW + 10 + 181));
        assert_eq!(effects, vec![Effect::Retire("d1".into())]);
        assert_eq!(lost.state, PodState::Recovering);
        assert_eq!(lost.cause.as_deref(), Some("coordinator.pod.lost"));
        assert_eq!(
            (lost.instance, lost.session, lost.unlinked_since),
            (None, None, None)
        );
    }

    /// BUG-2829: where unlinked daemons are kept an instance that exists is never lost for being unlinked, and
    /// one that is gone still is.
    #[test]
    fn a_kept_unlinked_daemon_is_never_lost_but_a_gone_one_is() {
        let keep = Bounds {
            keep_unlinked: true,
            ..Bounds::default()
        };
        let (first, _) = step(&running(0), &down(NOW + 10), &keep);
        assert_eq!(first.unlinked_since, Some(NOW + 10));
        let year = NOW + 365 * 86_400;
        let (kept, effects) = step(&first, &down(year), &keep);
        assert_eq!((kept, effects), (first.clone(), vec![]));
        let (back, effects) = step(&first, &up(Some(true), None, year), &keep);
        assert!(effects.is_empty());
        assert_eq!((back.state, back.unlinked_since), (PodState::Running, None));
        let gone = seen(TemplateSeen::NotRead, Some(InstanceSeen::Absent), year);
        let (lost, effects) = step(&first, &gone, &keep);
        assert_eq!(effects, vec![Effect::Retire("d1".into())]);
        assert_eq!(lost.state, PodState::Recovering);
    }

    /// BUG-2829: where unlinked daemons are kept, a session that ended with its daemon's restart is no failed
    /// attempt, however often the stack restarts: three in ten minutes retired the instance, its volume with
    /// it, and stopped its workers' units. One that ends while the daemon stays linked is still counted, and
    /// so is every one under `replace`.
    #[test]
    fn a_kept_daemons_restarts_never_end_the_series_but_its_session_ends_do() {
        let keep = Bounds {
            keep_unlinked: true,
            ..Bounds::default()
        };
        let restart = |record: &PodRecord, now: i64, bounds: &Bounds| {
            let (unlinked, _) = step(record, &down(now), bounds);
            // Linked, the sessions not read yet: that tells nothing.
            let (back, _) = step(&unlinked, &up(None, None, now + 5), bounds);
            let (asked, effects) = step(&back, &up(Some(false), None, now + 10), bounds);
            assert_eq!(effects.len(), 1, "one start: {effects:?}");
            let started = SessionAnswer::Started(format!("s{now}"));
            step(&asked, &up(Some(false), Some(started), now + 10), bounds)
        };
        let mut record = running(0);
        for n in 1..=4 {
            let now = NOW + 60 * n;
            let (next, effects) = restart(&record, now, &keep);
            assert!(effects.is_empty(), "restart {n}: {effects:?}");
            assert_eq!((next.state, next.attempts), (PodState::Running, 0));
            assert_eq!(next.instance.as_deref(), Some("d1"));
            assert_eq!(next.session, Some(format!("s{now}")));
            assert_eq!(next.unlinked_since, None);
            record = next;
        }
        let ended = up(
            Some(false),
            Some(SessionAnswer::Started("s9".into())),
            NOW + 300,
        );
        assert_eq!(step(&record, &ended, &keep).0.attempts, 1);
        let (replaced, _) = restart(&running(0), NOW + 60, &Bounds::default());
        assert_eq!(replaced.attempts, 1);
    }

    /// #3064: a daemon whose certificate expired is not lost for being unlinked: the bound runs from
    /// when it could link again.
    #[test]
    fn an_expired_daemon_is_not_lost_until_it_could_link_again() {
        let bounds = Bounds::default();
        let mut record = running(0);
        for (now, told) in [
            (NOW + 100, false),
            (NOW + 100 + bounds.relink, false),
            (NOW + 101 + bounds.relink, true),
            (NOW + 1_000, false),
            (NOW + 100_000, false),
        ] {
            let expired = Observation {
                expired: true,
                ..down(now)
            };
            let (next, effects) = step(&record, &expired, &bounds);
            let instance = record.instance.clone().unwrap();
            let warned = effects == [Effect::WarnExpired(instance)];
            assert_eq!((next.state, warned), (PodState::Running, told), "{now}");
            assert_eq!(effects.len(), usize::from(told));
            record = next;
        }
        let (waits, effects) = step(&record, &down(NOW + 100_000 + bounds.relink), &bounds);
        assert_eq!((waits.state, effects), (PodState::Running, vec![]));
        let (lost, _) = step(&waits, &down(NOW + 100_001 + bounds.relink), &bounds);
        assert_eq!(lost.state, PodState::Recovering);
    }

    /// A restart under `keep` keeps the stability credit: a coordinator that ran for hours with two attempts
    /// in its series, restarted with the stack, is not retired by one session end three minutes later.
    #[test]
    fn a_kept_restart_keeps_the_stability_credit_of_a_long_running_coordinator() {
        let keep = Bounds {
            keep_unlinked: true,
            ..Bounds::default()
        };
        let hours = NOW + 5 * 3600;
        let long = running(2);
        let (unlinked, _) = step(&long, &down(hours), &keep);
        let (back, _) = step(&unlinked, &up(None, None, hours + 5), &keep);
        let started = SessionAnswer::Started("s2".into());
        let (kept, effects) = step(&back, &up(Some(false), Some(started), hours + 10), &keep);
        assert!(effects.is_empty(), "{effects:?}");
        assert_eq!((kept.state, kept.attempts), (PodState::Running, 2));
        let ended = up(
            Some(false),
            Some(SessionAnswer::Started("s3".into())),
            hours + 190,
        );
        let (next, effects) = step(&kept, &ended, &keep);
        assert!(effects.is_empty(), "no retire: {effects:?}");
        assert_eq!((next.state, next.attempts), (PodState::Running, 1));
    }

    #[test]
    fn a_relink_within_the_bound_clears_the_clock_and_a_listed_session_sends_nothing() {
        let unlinked = PodRecord {
            unlinked_since: Some(NOW),
            ..running(0)
        };
        let (next, effects) = run(&unlinked, &up(Some(true), None, NOW + 170));
        assert!(effects.is_empty(), "the session is there: {effects:?}");
        assert_eq!(next.unlinked_since, None);
        assert_eq!(next.state, PodState::Running);
        assert_eq!(next.session.as_deref(), Some("s1"));
    }

    #[test]
    fn a_missing_session_sends_one_start_that_requires_the_area() {
        let (next, effects) = run(&running(0), &up(Some(false), None, NOW + 5));
        assert_eq!(
            effects,
            vec![Effect::StartSession {
                briefing: BriefingKind::AfterSessionEnd,
                require_existing_area: true
            }]
        );
        assert_eq!(next, running(0), "nothing counted before the answer");
    }

    #[test]
    fn area_missing_is_one_loss() {
        let (next, effects) = run(
            &running(0),
            &up(Some(false), Some(SessionAnswer::AreaMissing), NOW + 5),
        );
        assert_eq!(effects, vec![Effect::Retire("d1".into())]);
        assert_eq!((next.state, next.attempts), (PodState::Recovering, 1));
    }

    #[test]
    fn a_started_answer_is_one_session_end_on_the_same_instance() {
        let (next, effects) = run(
            &running(0),
            &up(
                Some(false),
                Some(SessionAnswer::Started("s2".into())),
                NOW + 5,
            ),
        );
        assert!(effects.is_empty());
        assert_eq!(next.state, PodState::Running);
        assert_eq!(next.attempts, 1);
        assert_eq!(next.session.as_deref(), Some("s2"));
        assert_eq!(next.instance.as_deref(), Some("d1"));
        assert_eq!(next.running_since, Some(NOW + 5));
        let (ended, effects) = run(
            &running(2),
            &up(
                Some(false),
                Some(SessionAnswer::Started("s3".into())),
                NOW + 5,
            ),
        );
        // Review A M3 F7: the units on it are stopped and its daemon retired, as on a loss.
        assert_eq!(
            effects,
            vec![
                Effect::Retire("d1".into()),
                Effect::Fail(PodCause::SessionEnded)
            ]
        );
        assert_eq!(ended.state, PodState::Failed);
    }

    /// Review A M3 F5: a row or link that could not be read is no unlinked daemon: the relink
    /// clock neither starts nor runs out on it.
    #[test]
    fn an_unread_row_or_link_moves_no_relink_clock() {
        let unread_row = seen(TemplateSeen::NotRead, None, NOW + 10);
        let unread_link = Observation {
            linked: None,
            ..down(NOW + 10)
        };
        for unread in [unread_row, unread_link] {
            let (next, effects) = run(&running(0), &unread);
            assert!(effects.is_empty(), "{effects:?}");
            assert_eq!(next, running(0));
            let unlinked = PodRecord {
                unlinked_since: Some(NOW),
                ..running(0)
            };
            let late = Observation {
                now: NOW + 1_000,
                ..unread
            };
            let (next, effects) = run(&unlinked, &late);
            assert!(
                effects.is_empty(),
                "not lost on an unread look: {effects:?}"
            );
            assert_eq!(next, unlinked);
        }
    }

    /// Review A M3 F8: a loss forgets the last session's briefing, so a recovery never sends it
    /// when no briefing after the loss could be built.
    #[test]
    fn a_loss_forgets_the_last_briefing() {
        let briefed = PodRecord {
            last_briefing: Some("you are c1".into()),
            ..running(0)
        };
        let (lost, _) = run(&briefed, &down(NOW + 1));
        let (lost, effects) = run(&lost, &down(NOW + 1 + 181));
        assert_eq!(effects, vec![Effect::Retire("d1".into())]);
        assert_eq!(lost.last_briefing, None);
        let none = PodRecord {
            instance: None,
            ..briefed
        };
        let (lost, _) = run(&none, &down(NOW + 1));
        assert_eq!(
            (lost.state, lost.last_briefing),
            (PodState::Recovering, None)
        );
    }

    #[test]
    fn an_occupied_answer_keeps_the_instance_and_records_the_session_uncounted() {
        let (next, effects) = run(
            &running(1),
            &up(
                Some(false),
                Some(SessionAnswer::Occupied("s9".into())),
                NOW + 5,
            ),
        );
        assert!(effects.is_empty());
        assert_eq!(next.state, PodState::Running);
        assert_eq!(next.attempts, 1);
        assert_eq!(next.session.as_deref(), Some("s9"));
        assert_eq!(next.instance.as_deref(), Some("d1"));
    }

    #[test]
    fn a_gone_or_failed_instance_is_a_loss_and_an_interrupted_one_is_taken_over() {
        for instance in [InstanceSeen::Absent, timed_out()] {
            let (next, effects) = run(
                &running(0),
                &seen(TemplateSeen::NotRead, Some(instance), NOW + 1),
            );
            assert_eq!(effects, vec![Effect::Retire("d1".into())]);
            assert_eq!(next.state, PodState::Recovering);
        }
        let cut = InstanceSeen::Failed(StartFailure::Interrupted);
        let (next, effects) = run(
            &running(0),
            &seen(TemplateSeen::NotRead, Some(cut), NOW + 1),
        );
        assert_eq!(effects, vec![Effect::ResumeInstance("d1".into())]);
        assert_eq!(next, running(0));
    }

    #[test]
    fn a_loss_within_the_stable_window_counts_and_the_third_fails() {
        let (next, effects) = run(
            &running(2),
            &seen(TemplateSeen::NotRead, Some(InstanceSeen::Absent), NOW + 599),
        );
        assert_eq!(
            effects,
            vec![Effect::Retire("d1".into()), Effect::Fail(PodCause::Lost)]
        );
        assert_eq!((next.state, next.attempts), (PodState::Failed, 3));
        let (late, _) = run(
            &running(2),
            &seen(TemplateSeen::NotRead, Some(InstanceSeen::Absent), NOW + 600),
        );
        assert_eq!((late.state, late.attempts), (PodState::Recovering, 1));
    }

    #[test]
    fn a_recovery_starts_a_new_instance_briefed_after_the_loss_and_counts_the_fresh_volume_once() {
        let (lost, _) = run(
            &running(0),
            &up(Some(false), Some(SessionAnswer::AreaMissing), NOW + 5),
        );
        let (_, effects) = run(&lost, &seen(TemplateSeen::Ready, None, NOW + 6));
        assert_eq!(effects, vec![Effect::CreateInstance]);
        let recovering = with_instance(&lost, "d2");
        let linked = up(None, None, NOW + 7);
        let (_, effects) = run(&recovering, &linked);
        assert_eq!(
            effects,
            vec![Effect::StartSession {
                briefing: BriefingKind::AfterLoss,
                require_existing_area: false
            }]
        );
        let (back, effects) = run(
            &recovering,
            &Observation {
                answer: Some(SessionAnswer::Started("s2".into())),
                ..linked
            },
        );
        assert!(effects.is_empty());
        assert_eq!(back.state, PodState::Running);
        assert_eq!(
            back.attempts, 1,
            "the fresh volume counted once, as the loss"
        );
        assert_eq!(back.instance.as_deref(), Some("d2"));
    }

    #[test]
    fn a_failed_attempt_during_a_recovery_stays_a_recovery() {
        let recovering = PodRecord {
            state: PodState::Recovering,
            ..with_instance(&starting(), "d2")
        };
        let (next, _) = run(
            &recovering,
            &seen(TemplateSeen::NotRead, Some(timed_out()), NOW),
        );
        assert_eq!((next.state, next.attempts), (PodState::Recovering, 1));
    }

    #[test]
    fn an_occupied_answer_to_a_start_is_the_coordinators_own_session() {
        let record = with_instance(&starting(), "d1");
        let (next, effects) = run(
            &record,
            &up(None, Some(SessionAnswer::Occupied("s1".into())), NOW + 3),
        );
        assert!(effects.is_empty());
        assert_eq!(next.state, PodState::Running);
        assert_eq!(next.session.as_deref(), Some("s1"));
        assert_eq!(next.attempts, 0);
    }

    #[test]
    fn a_removing_or_failed_coordinator_is_left_to_its_own_path() {
        for state in [PodState::Removing, PodState::Removed, PodState::Failed] {
            let record = PodRecord {
                state,
                ..running(0)
            };
            let (next, effects) = run(&record, &down(NOW + 1_000));
            assert!(effects.is_empty());
            assert_eq!(next, record);
        }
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
            PodCause::NoPlace,
            PodCause::NoTemplate,
            PodCause::Lost,
            PodCause::SessionEnded,
        ] {
            assert!(cause.key().starts_with("coordinator.pod."));
            assert_eq!(PodCause::parse(cause.key()), Some(cause));
        }
    }
}
