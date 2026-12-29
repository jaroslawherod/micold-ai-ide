//! A coordinator's dedicated pod (#2460, plan *Design* 4 and 6; FR-001, FR-004 to FR-014, US2,
//! US3): one task per coordinator feeds [`step`] with what it observes through [`PodPorts`] and
//! performs the effects it answers: the start (M2), then, while it runs, its loss and recovery
//! (M3), until the coordinator is `failed`, `removing` or `removed`. The ports are the orchestrator's records (the runtime row), the template, the
//! provisioned rows and their supervisor, and the daemon's link; the adapter over them is
//! `coordinator_hooks.rs`.

use std::collections::VecDeque;
use std::time::Duration;

use futures_util::future::BoxFuture;
use micold_core::coordination::coordinator_pod::{
    step, Bounds, BriefingKind, Effect, InstanceSeen, Observation, PodCause, PodRecord, PodState,
    SessionAnswer, TemplateSeen,
};

pub use super::coordinator_runtime::AreaSession;

/// What the start task reads and does; every call is the orchestrator's own state or an API it
/// already has, so a fake drives the task in tests.
pub trait PodPorts: Send + Sync {
    /// Unix seconds now.
    fn now(&self) -> i64;
    /// The coordinator's runtime row; `Err` when it could not be read (review A2 M3 F3: an
    /// unread row decides nothing).
    fn load<'a>(&'a self, coordinator: &'a str)
        -> BoxFuture<'a, Result<Option<PodRecord>, String>>;
    /// Store the coordinator's runtime row while the stored one is still in state `from`:
    /// `false`, and nothing written, when it is not (it was removed under the task).
    fn save<'a>(
        &'a self,
        record: &'a PodRecord,
        from: PodState,
    ) -> BoxFuture<'a, Result<bool, String>>;
    /// The template the instances are made from.
    fn template(&self) -> BoxFuture<'_, TemplateSeen>;
    /// Whether the coordinator may take a place of the template now (#2915 FR-015); `None` when
    /// that cannot be told.
    fn place<'a>(&'a self, coordinator: &'a str) -> BoxFuture<'a, Option<bool>>;
    /// Insert a provisioned row for the coordinator, not started yet: its id.
    fn insert_instance<'a>(
        &'a self,
        coordinator: &'a str,
    ) -> BoxFuture<'a, Result<String, InsertFailure>>;
    /// Start the row `id` (create or take over its instance).
    fn start_instance<'a>(&'a self, id: &'a str) -> BoxFuture<'a, ()>;
    /// Remove the row `id`: the listener deletes its pod, Secret and claim.
    fn remove_instance<'a>(&'a self, id: &'a str) -> BoxFuture<'a, ()>;
    /// The row `id` as a start sees it; `None` when it could not be read.
    fn instance<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Option<InstanceSeen>>;
    /// Whether the target of `id`, or what its volume held, is known to be gone (BUG-2829): `false`
    /// when it is there and when that cannot be told.
    fn gone<'a>(&'a self, id: &'a str) -> BoxFuture<'a, bool>;
    /// Whether the daemon `id` is linked now; `None` when that cannot be told.
    fn linked<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Option<bool>>;
    /// Whether a template change is replacing the pod of `id` (#2820); `None` when that cannot be
    /// told.
    fn rolling<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Option<bool>>;
    /// Whether the certificate of daemon `id` has expired (#3064); `false` when that cannot be told.
    fn expired<'a>(&'a self, id: &'a str) -> BoxFuture<'a, bool>;
    /// Whether linked `daemon` lists `session`; `None` when that cannot be told.
    fn session_listed<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Option<bool>>;
    /// Retire the lost instance `id` of `coordinator` (FR-010, FR-012): a start in flight on its
    /// row cancelled and the row removed, then its running units on it `stopped`. The briefing
    /// after the loss, built from the orchestrator's records only (FR-011), naming the units it
    /// stopped. `Err` when the row could not be removed: nothing else was done.
    fn retire<'a>(
        &'a self,
        coordinator: &'a str,
        id: &'a str,
    ) -> BoxFuture<'a, Result<Option<String>, String>>;
    /// Revoke the daemon id `id`, so a returning old daemon is refused at link (US3.4).
    fn revoke<'a>(&'a self, id: &'a str) -> BoxFuture<'a, ()>;
    /// Add the coordinator's projects on daemon `id` and start its session there with
    /// `briefing`; `prepared` is the briefing text stored for it, if any.
    fn start_session<'a>(
        &'a self,
        start: SessionStart<'a>,
    ) -> BoxFuture<'a, Result<Answered, String>>;
}

/// One coordinator session start asked of a daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionStart<'a> {
    /// The coordinator.
    pub coordinator: &'a str,
    /// The daemon.
    pub daemon: &'a str,
    /// Which briefing.
    pub briefing: BriefingKind,
    /// The briefing text stored for it (after a loss), if any.
    pub prepared: Option<&'a str>,
    /// Refuse a missing area instead of creating it.
    pub require_existing_area: bool,
}

/// A daemon's answer to a session start, with the briefing it was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answered {
    /// The answer.
    pub answer: SessionAnswer,
    /// The briefing sent.
    pub briefing: String,
}

/// Why no provisioned row was made for a coordinator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InsertFailure {
    /// What the row is made from could not be read now (the template, the coordinator): the next
    /// look tries again, and no attempt is used up.
    Transient(String),
    /// The row was refused: a failed attempt.
    Refused(String),
}

/// What a [`tick`] left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ticked {
    /// The record as stored after the tick.
    Stored(PodRecord),
    /// The record the tick reached and could not store: it is stored before anything else is
    /// done, since a look at the old row would do the tick's effects again; still conditional
    /// on the state the tick read.
    Unsaved(PodRecord, PodState),
    /// The record the tick reached after a session start's answer, and the instance whose
    /// retire it asked and could not do (review A2 M3 F2): the retire is done before the record
    /// is stored, so the session started and the attempt counted are not lost.
    Retiring(PodRecord, PodState, String),
    /// The runtime row could not be read: nothing was done, the next look reads it again.
    NotRead,
    /// Nothing more to do: the coordinator has no runtime row, or its state changed under the
    /// tick (it was removed).
    Ended,
}

/// One look at `coordinator` and the effects of [`step`]. Every write is conditional on the row
/// still in the state it was read in: a removal under the tick ends it and is never written over.
pub async fn tick(ports: &dyn PodPorts, coordinator: &str, bounds: &Bounds) -> Ticked {
    let record = match ports.load(coordinator).await {
        Ok(Some(record)) => record,
        Ok(None) => return Ticked::Ended,
        Err(error) => {
            tracing::warn!(coordinator, %error, "coordinator pod: the runtime row was not read");
            return Ticked::NotRead;
        }
    };
    let from = record.state;
    let seen = observe(ports, &record, bounds).await;
    let (mut next, effects) = step(&record, &seen, bounds);
    // The answer to a session start is stepped again; its effects join the queue (review A M3
    // F1: a restart answered `AreaMissing` is a loss, a third session end retires the instance).
    let mut effects: VecDeque<Effect> = effects.into();
    // Whether a session start was answered: what it did is kept from then on.
    let mut answered = false;
    while let Some(effect) = effects.pop_front() {
        match effect {
            // `step` asks for an instance only of a record without one, alone and unchanged.
            Effect::CreateInstance => match ports.insert_instance(coordinator).await {
                // The row is recorded before it starts: a restart finds and takes it over. A row
                // that cannot be recorded is removed unstarted, so no instance goes unrecorded.
                Ok(id) => {
                    next.instance = Some(id.clone());
                    let saved = ports.save(&next, from).await;
                    if saved != Ok(true) {
                        ports.remove_instance(&id).await;
                        return match saved {
                            Err(error) => {
                                tracing::warn!(coordinator, %error, "coordinator pod: the instance was not recorded");
                                Ticked::Stored(record)
                            }
                            _ => Ticked::Ended,
                        };
                    }
                    ports.start_instance(&id).await;
                }
                Err(InsertFailure::Transient(error)) => {
                    tracing::info!(coordinator, %error, "coordinator pod: no instance yet");
                    return Ticked::Stored(record);
                }
                Err(InsertFailure::Refused(error)) => {
                    next = next.failed_attempt(PodCause::Failed, Some(error), seen.now, bounds);
                }
            },
            Effect::ResumeInstance(id) => ports.start_instance(&id).await,
            Effect::RemoveInstance(id) => ports.remove_instance(&id).await,
            // The briefing after the loss is stored with the recovering record, so a restart
            // of the orchestrator mid-recovery briefs the new session the same (FR-011, FR-014).
            // A row that cannot be removed records no loss: the next look retires it (review A
            // M3 F3).
            Effect::Retire(id) => match ports.retire(coordinator, &id).await {
                Ok(briefing) => {
                    tracing::warn!(
                        coordinator,
                        instance = %id,
                        attempts = next.attempts,
                        seen = ?seen.instance,
                        "coordinator pod: the instance is retired"
                    );
                    retired(ports, &mut next, &id, briefing).await;
                }
                Err(error) => {
                    tracing::warn!(coordinator, %error, "coordinator pod: the lost instance was not retired");
                    // After an answer the session it started and the attempt it counted are
                    // kept: the retire is tried again first (review A2 M3 F2).
                    if answered {
                        return Ticked::Retiring(next, from, id);
                    }
                    return Ticked::Stored(record);
                }
            },
            Effect::StartSession {
                briefing,
                require_existing_area,
            } => {
                let daemon = next.instance.clone().unwrap_or_default();
                let prepared = next.last_briefing.clone();
                let start = SessionStart {
                    coordinator,
                    daemon: &daemon,
                    briefing,
                    prepared: prepared
                        .as_deref()
                        .filter(|_| briefing == BriefingKind::AfterLoss),
                    require_existing_area,
                };
                match ports.start_session(start).await {
                    Ok(started) => {
                        answered = true;
                        let is_new = matches!(started.answer, SessionAnswer::Started(_));
                        let answered = Observation {
                            answer: Some(started.answer),
                            ..seen.clone()
                        };
                        let (stepped, more) = step(&next, &answered, bounds);
                        // Otherwise silent, and a later loss can end the series on it (#2873).
                        if from == PodState::Running
                            && is_new
                            && (stepped.attempts, stepped.series_started_at)
                                != (next.attempts, next.series_started_at)
                        {
                            tracing::warn!(
                                coordinator,
                                attempts = stepped.attempts,
                                ended = ?next.session.as_deref().unwrap_or_default(),
                                after_relink = record.unlinked_since.is_some(),
                                "coordinator pod: the session ended and was restarted, counted"
                            );
                        }
                        next = stepped;
                        if is_new {
                            next.last_briefing = Some(started.briefing);
                        }
                        effects.extend(more);
                    }
                    // A running coordinator's daemon that refuses the restart of its session
                    // is asked again on the next look; nothing is counted.
                    Err(error) if from == PodState::Running => {
                        tracing::warn!(coordinator, %error, "coordinator pod: the session was not restarted");
                    }
                    // A refused start is a failed attempt: the instance is replaced, and the
                    // bound of FR-005 ends a daemon that never takes the session.
                    Err(error) => {
                        tracing::warn!(coordinator, %error, "coordinator pod: the session did not start");
                        let detail = format!("the session did not start: {error}");
                        next =
                            next.failed_attempt(PodCause::Failed, Some(detail), seen.now, bounds);
                        ports.remove_instance(&daemon).await;
                        if next.state == PodState::Failed {
                            tracing::warn!(coordinator, "coordinator pod: failed");
                        }
                    }
                }
            }
            Effect::WarnExpired(id) => {
                tracing::warn!(
                    coordinator,
                    instance = %id,
                    "coordinator pod: the daemon's certificate expired and it does not come back; \
                     its pod and volume are kept. See the daemon's log, or remove the coordinator"
                );
            }
            Effect::Fail(cause) => {
                tracing::warn!(coordinator, cause = cause.key(), "coordinator pod: failed");
            }
        }
    }
    if next == record {
        return Ticked::Stored(next);
    }
    store(ports, coordinator, next, from).await
}

/// A retired instance: the briefing after the loss kept with the record, the daemon revoked.
async fn retired(ports: &dyn PodPorts, next: &mut PodRecord, id: &str, briefing: Option<String>) {
    if briefing.is_some() {
        next.last_briefing = briefing;
    }
    ports.revoke(id).await;
}

/// Store `next` while the row is still in state `from`.
async fn store(ports: &dyn PodPorts, coordinator: &str, next: PodRecord, from: PodState) -> Ticked {
    match ports.save(&next, from).await {
        Ok(true) => Ticked::Stored(next),
        Ok(false) => Ticked::Ended,
        Err(error) => {
            tracing::warn!(coordinator, %error, "coordinator pod: not saved");
            Ticked::Unsaved(next, from)
        }
    }
}

/// The retire of `id` a tick could not do after an answer, then the record it reached (review A2
/// M3 F2). A row no longer in state `from` (removed under the task) ends it.
async fn retire_then_store(
    ports: &dyn PodPorts,
    coordinator: &str,
    mut next: PodRecord,
    from: PodState,
    id: String,
) -> Ticked {
    match ports.load(coordinator).await {
        Ok(Some(stored)) if stored.state == from => {}
        Ok(_) => return Ticked::Ended,
        Err(_) => return Ticked::Retiring(next, from, id),
    }
    match ports.retire(coordinator, &id).await {
        Ok(briefing) => retired(ports, &mut next, &id, briefing).await,
        Err(error) => {
            tracing::warn!(coordinator, %error, "coordinator pod: the lost instance is still not retired");
            return Ticked::Retiring(next, from, id);
        }
    }
    if next.state == PodState::Failed {
        tracing::warn!(coordinator, "coordinator pod: failed");
    }
    store(ports, coordinator, next, from).await
}

/// What [`step`] needs of `record`: the template only while an instance is to be made, the
/// instance's row and link otherwise, and of a running coordinator whether its daemon lists its
/// session (FR-008, FR-009). A row says `running` of an instance deleted under it, so where unlinked
/// daemons are kept the target itself is asked once one is past the relink bound (BUG-2829), and
/// likewise for one that is kept because its certificate expired (#3064).
async fn observe(ports: &dyn PodPorts, record: &PodRecord, bounds: &Bounds) -> Observation {
    let mut seen = Observation {
        template: TemplateSeen::NotRead,
        place: None,
        instance: None,
        linked: None,
        rolling: Some(false),
        expired: false,
        session_listed: None,
        answer: None,
        now: ports.now(),
    };
    if !watched(record.state) {
        return seen;
    }
    match &record.instance {
        None => {
            seen.template = ports.template().await;
            if seen.template == TemplateSeen::Ready {
                seen.place = ports.place(&record.coordinator).await;
            }
        }
        Some(id) => {
            seen.instance = ports.instance(id).await;
            if seen.instance == Some(InstanceSeen::Running) {
                seen.linked = ports.linked(id).await;
                // Dated by the link: an older time would count what went by meanwhile as unlinked.
                seen.now = ports.now();
                let away = record.state == PodState::Running && seen.linked == Some(false);
                seen.expired = away && !bounds.keep_unlinked && ports.expired(id).await;
                let kept =
                    bounds.keep_unlinked && bounds.relink_over(record.unlinked_since, seen.now);
                if away && (kept || seen.expired) && ports.gone(id).await {
                    seen.instance = Some(InstanceSeen::Absent);
                }
            } else if seen.instance.is_some() {
                // A row read and not running: its daemon is not linked.
                seen.linked = Some(false);
            }
            if let (Some(true), PodState::Running, Some(session)) =
                (seen.linked, record.state, &record.session)
            {
                seen.session_listed = ports.session_listed(id, session).await;
            }
            // Asked only where it decides something: a loss, a session's end or the rollout's mark.
            let marked = record.cause.as_deref() == Some(PodCause::Rollout.key());
            if record.state == PodState::Running
                && (marked || seen.linked == Some(false) || seen.session_listed == Some(false))
            {
                seen.rolling = ports.rolling(id).await;
            }
        }
    }
    seen
}

/// Whether a coordinator in `state` has a task: it starts, recovers or runs.
pub fn watched(state: PodState) -> bool {
    matches!(
        state,
        PodState::Starting | PodState::Recovering | PodState::Running
    )
}

/// Whether an orchestrator that starts gives a coordinator in `state` the whole relink bound again
/// (review A2 M3 F4). Not where unlinked daemons are kept: no bound runs there, and the clock is what
/// tells a session that ended with its daemon's restart from any other (BUG-2829).
pub fn resets_relink_clock(bounds: &Bounds, state: PodState) -> bool {
    !bounds.keep_unlinked && watched(state)
}

/// Uncounted restarts of a kept coordinator's session that make a crash loop: more than this many...
const RESTART_LOOP: usize = 3;
/// ...within this many seconds.
const RESTART_LOOP_WINDOW: i64 = 600;

/// The restarts of a kept coordinator's session that counted no attempt (BUG-2829), so that a pod
/// that crash-loops is seen: it is never retired there (FR-008), the log says so.
#[derive(Default)]
struct RestartWatch {
    last: Option<PodRecord>,
    at: Vec<i64>,
}

impl RestartWatch {
    /// Note `record`, the one just stored or kept; warn when restarts repeat.
    fn see(&mut self, coordinator: &str, record: &PodRecord, bounds: &Bounds) {
        let before = self.last.replace(record.clone());
        let Some(before) = before else { return };
        let restarted = bounds.keep_unlinked
            && before.state == PodState::Running
            && record.state == PodState::Running
            && before.session.is_some()
            && before.session != record.session
            && record.attempts <= before.attempts;
        if !restarted {
            return;
        }
        let now = record.updated_at;
        self.at
            .retain(|at| now.saturating_sub(*at) < RESTART_LOOP_WINDOW);
        self.at.push(now);
        if self.at.len() > RESTART_LOOP {
            tracing::warn!(
                coordinator,
                restarts = self.at.len(),
                "coordinator pod: its session keeps restarting and no attempt is counted where \
                 unlinked daemons are kept; stop or remove the coordinator if its pod crash-loops"
            );
        }
    }
}

/// Tick `coordinator` every `poll` while it starts, recovers or runs; a record a tick could not
/// store is stored first, every `poll`, before the next tick.
pub async fn run(ports: &dyn PodPorts, coordinator: &str, bounds: &Bounds, poll: Duration) {
    let mut restarts = RestartWatch::default();
    let mut ticked = tick(ports, coordinator, bounds).await;
    loop {
        if let Ticked::Stored(record) | Ticked::Unsaved(record, _) = &ticked {
            restarts.see(coordinator, record, bounds);
        }
        match ticked {
            Ticked::Ended => return,
            Ticked::Stored(record) if !watched(record.state) => return,
            Ticked::Stored(_) | Ticked::NotRead => {
                tokio::time::sleep(poll).await;
                ticked = tick(ports, coordinator, bounds).await;
            }
            Ticked::Retiring(record, from, id) => {
                tokio::time::sleep(poll).await;
                ticked = retire_then_store(ports, coordinator, record, from, id).await;
            }
            Ticked::Unsaved(record, from) => {
                tokio::time::sleep(poll).await;
                ticked = match ports.save(&record, from).await {
                    Ok(true) => Ticked::Stored(record),
                    Ok(false) => Ticked::Ended,
                    Err(error) => {
                        tracing::warn!(coordinator, %error, "coordinator pod: still not saved");
                        Ticked::Unsaved(record, from)
                    }
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    use micold_core::coordination::coordinator_pod::StartFailure;

    use super::*;

    const C: &str = "c1";

    /// Ports in memory: rows are `inst-<n>`, each read as `rows[id]` (absent: `Absent`).
    struct Fake {
        record: Mutex<Option<PodRecord>>,
        template: Mutex<TemplateSeen>,
        /// Whether there is a place.
        place: Mutex<Option<bool>>,
        rows: Mutex<BTreeMap<String, InstanceSeen>>,
        linked: Mutex<bool>,
        clock: Mutex<i64>,
        /// Seconds that go by while the next link is looked up.
        during_link: Mutex<i64>,
        expired: Mutex<bool>,
        rolling: Mutex<bool>,
        inserted: Mutex<u32>,
        started: Mutex<Vec<String>>,
        removed: Mutex<Vec<String>>,
        sessions: Mutex<Vec<String>>,
        refuse_sessions: Mutex<bool>,
        /// Saves to fail before the next one is stored.
        failing_saves: Mutex<u32>,
        /// What the next insert answers instead of a row.
        insert_failure: Mutex<Option<InsertFailure>>,
        /// The state the stored record is put in while the next insert runs (a removal under it).
        during_insert: Mutex<Option<PodState>>,
        /// What the probe says of the recorded session.
        listed: Mutex<Option<bool>>,
        /// What the next session start answers instead of `Started("s1")`.
        answer: Mutex<Option<SessionAnswer>>,
        /// Instances retired, and whether a retire cannot remove the row.
        retired: Mutex<Vec<String>>,
        /// Retires to refuse before the next one removes the row.
        refuse_retire: Mutex<u32>,
        /// Loads to fail before the next one reads the row.
        failing_loads: Mutex<u32>,
        /// Daemon ids revoked.
        revoked: Mutex<Vec<String>>,
    }

    impl Fake {
        fn new(template: TemplateSeen) -> Self {
            Self {
                expired: Mutex::new(false),
                rolling: Mutex::new(false),
                record: Mutex::new(Some(PodRecord::dedicated(C, 100))),
                template: Mutex::new(template),
                place: Mutex::new(Some(true)),
                rows: Mutex::default(),
                linked: Mutex::new(false),
                clock: Mutex::new(200),
                during_link: Mutex::new(0),
                inserted: Mutex::new(0),
                started: Mutex::default(),
                removed: Mutex::default(),
                sessions: Mutex::default(),
                refuse_sessions: Mutex::new(false),
                failing_saves: Mutex::new(0),
                insert_failure: Mutex::default(),
                during_insert: Mutex::default(),
                listed: Mutex::new(Some(true)),
                answer: Mutex::default(),
                retired: Mutex::default(),
                refuse_retire: Mutex::new(0),
                failing_loads: Mutex::new(0),
                revoked: Mutex::default(),
            }
        }

        /// A coordinator running session `s1` on the linked `inst-1`, in a fake whose `inst-1`
        /// reads `row`.
        fn running_on(row: InstanceSeen) -> Self {
            let fake = Self::new(TemplateSeen::NotRead);
            *fake.record.lock().unwrap() = Some(PodRecord {
                state: PodState::Running,
                instance: Some("inst-1".into()),
                running_since: Some(150),
                session: Some("s1".into()),
                last_briefing: Some("you are c1".into()),
                ..PodRecord::dedicated(C, 100)
            });
            fake.rows.lock().unwrap().insert("inst-1".into(), row);
            *fake.linked.lock().unwrap() = true;
            fake
        }

        fn record(&self) -> PodRecord {
            self.record.lock().unwrap().clone().unwrap()
        }

        /// Play the supervisor: the current instance's row reads `seen`.
        fn current_is(&self, seen: InstanceSeen) {
            let id = self.record().instance.expect("an instance");
            self.rows.lock().unwrap().insert(id, seen);
        }
    }

    impl PodPorts for Fake {
        fn now(&self) -> i64 {
            *self.clock.lock().unwrap()
        }
        fn load<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<Option<PodRecord>, String>> {
            let mut failing = self.failing_loads.lock().unwrap();
            let record = if *failing > 0 {
                *failing -= 1;
                Err("the store is down".to_owned())
            } else {
                Ok(self.record.lock().unwrap().clone())
            };
            Box::pin(async move { record })
        }
        fn save<'a>(
            &'a self,
            record: &'a PodRecord,
            from: PodState,
        ) -> BoxFuture<'a, Result<bool, String>> {
            let saved = {
                let mut failing = self.failing_saves.lock().unwrap();
                let mut stored = self.record.lock().unwrap();
                if *failing > 0 {
                    *failing -= 1;
                    Err("the store is down".to_owned())
                } else if stored.as_ref().map(|r| r.state) == Some(from) {
                    *stored = Some(record.clone());
                    Ok(true)
                } else {
                    Ok(false)
                }
            };
            Box::pin(async move { saved })
        }
        fn template(&self) -> BoxFuture<'_, TemplateSeen> {
            let template = *self.template.lock().unwrap();
            Box::pin(async move { template })
        }
        fn place<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Option<bool>> {
            let place = *self.place.lock().unwrap();
            Box::pin(async move { place })
        }
        fn insert_instance<'a>(
            &'a self,
            _: &'a str,
        ) -> BoxFuture<'a, Result<String, InsertFailure>> {
            if let Some(state) = self.during_insert.lock().unwrap().take() {
                if let Some(stored) = self.record.lock().unwrap().as_mut() {
                    stored.state = state;
                }
            }
            if let Some(failure) = self.insert_failure.lock().unwrap().take() {
                return Box::pin(async move { Err(failure) });
            }
            let mut n = self.inserted.lock().unwrap();
            *n += 1;
            let id = format!("inst-{n}");
            self.rows
                .lock()
                .unwrap()
                .insert(id.clone(), InstanceSeen::Starting);
            Box::pin(async move { Ok(id) })
        }
        fn start_instance<'a>(&'a self, id: &'a str) -> BoxFuture<'a, ()> {
            self.started.lock().unwrap().push(id.to_owned());
            self.rows
                .lock()
                .unwrap()
                .insert(id.to_owned(), InstanceSeen::Starting);
            Box::pin(async {})
        }
        fn remove_instance<'a>(&'a self, id: &'a str) -> BoxFuture<'a, ()> {
            self.removed.lock().unwrap().push(id.to_owned());
            self.rows.lock().unwrap().remove(id);
            Box::pin(async {})
        }
        fn instance<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Option<InstanceSeen>> {
            let seen = self.rows.lock().unwrap().get(id).cloned();
            Box::pin(async move { Some(seen.unwrap_or(InstanceSeen::Absent)) })
        }
        fn gone<'a>(&'a self, _: &'a str) -> BoxFuture<'a, bool> {
            Box::pin(async { false })
        }
        fn linked<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Option<bool>> {
            let linked = *self.linked.lock().unwrap();
            *self.clock.lock().unwrap() += std::mem::take(&mut *self.during_link.lock().unwrap());
            Box::pin(async move { Some(linked) })
        }
        fn rolling<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Option<bool>> {
            let rolling = *self.rolling.lock().unwrap();
            Box::pin(async move { Some(rolling) })
        }
        fn expired<'a>(&'a self, _: &'a str) -> BoxFuture<'a, bool> {
            let expired = *self.expired.lock().unwrap();
            Box::pin(async move { expired })
        }
        fn session_listed<'a>(&'a self, _: &'a str, _: &'a str) -> BoxFuture<'a, Option<bool>> {
            let listed = *self.listed.lock().unwrap();
            Box::pin(async move { listed })
        }
        fn retire<'a>(
            &'a self,
            _: &'a str,
            id: &'a str,
        ) -> BoxFuture<'a, Result<Option<String>, String>> {
            {
                let mut refused = self.refuse_retire.lock().unwrap();
                if *refused > 0 {
                    *refused -= 1;
                    return Box::pin(async { Err("the instance is busy".to_owned()) });
                }
            }
            self.removed.lock().unwrap().push(id.to_owned());
            self.retired.lock().unwrap().push(id.to_owned());
            self.rows.lock().unwrap().remove(id);
            Box::pin(async { Ok(Some("after the loss".to_owned())) })
        }
        fn revoke<'a>(&'a self, id: &'a str) -> BoxFuture<'a, ()> {
            self.revoked.lock().unwrap().push(id.to_owned());
            Box::pin(async {})
        }
        fn start_session<'a>(
            &'a self,
            start: SessionStart<'a>,
        ) -> BoxFuture<'a, Result<Answered, String>> {
            self.sessions.lock().unwrap().push(start.daemon.to_owned());
            let refused = *self.refuse_sessions.lock().unwrap();
            let answer = self.answer.lock().unwrap().take();
            Box::pin(async move {
                if refused {
                    return Err("occupied".to_owned());
                }
                Ok(Answered {
                    answer: answer.unwrap_or_else(|| SessionAnswer::Started("s1".to_owned())),
                    briefing: "you are c1".to_owned(),
                })
            })
        }
    }

    async fn tick_once(fake: &Fake) -> PodRecord {
        match tick(fake, C, &Bounds::default()).await {
            Ticked::Stored(record) => record,
            other => panic!("not stored: {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_created_coordinator_gets_one_instance_and_runs_after_link_and_session() {
        let fake = Fake::new(TemplateSeen::Ready);
        let record = tick_once(&fake).await;
        assert_eq!(record.instance.as_deref(), Some("inst-1"));
        assert_eq!(*fake.started.lock().unwrap(), ["inst-1"]);
        assert_eq!(tick_once(&fake).await.state, PodState::Starting);
        fake.current_is(InstanceSeen::Running);
        assert_eq!(
            tick_once(&fake).await.state,
            PodState::Starting,
            "not linked"
        );
        *fake.linked.lock().unwrap() = true;
        let running = tick_once(&fake).await;
        assert_eq!(running.state, PodState::Running);
        assert_eq!(running.session.as_deref(), Some("s1"));
        assert_eq!(running.last_briefing.as_deref(), Some("you are c1"));
        assert_eq!(*fake.sessions.lock().unwrap(), ["inst-1"]);
        assert_eq!(*fake.inserted.lock().unwrap(), 1);
        tick_once(&fake).await;
        assert_eq!(
            *fake.inserted.lock().unwrap(),
            1,
            "a running coordinator is left alone"
        );
    }

    /// #2820: the pod is replaced by a rollout: the instance is kept past the relink bound, and the
    /// session started on the new pod costs no attempt.
    #[tokio::test]
    async fn a_rolled_coordinator_keeps_its_instance_and_runs_again() {
        let fake = Fake::running_on(InstanceSeen::Running);
        *fake.rolling.lock().unwrap() = true;
        *fake.linked.lock().unwrap() = false;
        tick_once(&fake).await;
        *fake.clock.lock().unwrap() += 3_600;
        tick_once(&fake).await;
        assert!(fake.retired.lock().unwrap().is_empty());

        *fake.rolling.lock().unwrap() = false;
        *fake.linked.lock().unwrap() = true;
        *fake.listed.lock().unwrap() = Some(false);
        *fake.answer.lock().unwrap() = Some(SessionAnswer::Started("s2".into()));
        let record = tick_once(&fake).await;
        assert_eq!(
            (record.state, record.attempts, record.session.as_deref()),
            (PodState::Running, 0, Some("s2"))
        );
        assert_eq!(record.cause, None);
        assert_eq!(*fake.inserted.lock().unwrap(), 0);
    }

    /// #2915 FR-015: no row is made without a place, and one is made once there is one.
    #[tokio::test]
    async fn a_coordinator_makes_no_instance_before_it_has_a_place() {
        let fake = Fake::new(TemplateSeen::Ready);
        *fake.place.lock().unwrap() = Some(false);
        for _ in 0..5 {
            tick_once(&fake).await;
        }
        let waiting = fake.record();
        assert_eq!((waiting.attempts, waiting.instance), (0, None));
        assert_eq!(waiting.cause.as_deref(), Some("coordinator.pod.no_place"));
        *fake.place.lock().unwrap() = None;
        tick_once(&fake).await;
        assert_eq!(*fake.inserted.lock().unwrap(), 0);
        *fake.place.lock().unwrap() = Some(true);
        let record = tick_once(&fake).await;
        assert_eq!(
            (record.instance.as_deref(), record.cause),
            (Some("inst-1"), None)
        );
    }

    #[tokio::test]
    async fn a_never_enrolling_image_ends_failed_after_exactly_three_instances() {
        let fake = Fake::new(TemplateSeen::Ready);
        for _ in 0..10 {
            let record = tick_once(&fake).await;
            if record.state == PodState::Failed {
                break;
            }
            if record.instance.is_some() {
                fake.current_is(InstanceSeen::Failed(StartFailure::from_cause(
                    "link_timeout",
                    None,
                )));
            }
        }
        let record = fake.record();
        assert_eq!(record.state, PodState::Failed);
        assert_eq!(
            record.cause.as_deref(),
            Some("coordinator.pod.not_enrolled")
        );
        assert_eq!(*fake.inserted.lock().unwrap(), 3);
        assert_eq!(
            *fake.removed.lock().unwrap(),
            ["inst-1", "inst-2", "inst-3"]
        );
    }

    #[tokio::test]
    async fn a_daemon_that_refuses_the_session_is_a_bounded_failed_attempt() {
        let fake = Fake::new(TemplateSeen::Ready);
        *fake.refuse_sessions.lock().unwrap() = true;
        *fake.linked.lock().unwrap() = true;
        for _ in 0..20 {
            let record = tick_once(&fake).await;
            if record.state == PodState::Failed {
                break;
            }
            if record.instance.is_some() {
                fake.current_is(InstanceSeen::Running);
            }
        }
        let record = fake.record();
        assert_eq!(record.state, PodState::Failed);
        assert_eq!(record.cause.as_deref(), Some("coordinator.pod.failed"));
        assert!(record
            .cause_detail
            .as_deref()
            .is_some_and(|d| d.contains("occupied")));
        assert_eq!(*fake.inserted.lock().unwrap(), 3);
        assert_eq!(fake.sessions.lock().unwrap().len(), 3);
        assert_eq!(
            *fake.removed.lock().unwrap(),
            ["inst-1", "inst-2", "inst-3"]
        );
    }

    #[tokio::test]
    async fn a_keep_template_fails_with_no_instance() {
        let fake = Fake::new(TemplateSeen::Keep);
        let record = tick_once(&fake).await;
        assert_eq!(record.state, PodState::Failed);
        assert_eq!(
            record.cause.as_deref(),
            Some("coordinator.pod.retention_keep")
        );
        assert_eq!(*fake.inserted.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn a_listener_not_running_resumes_the_same_instance_uncounted() {
        let fake = Fake::new(TemplateSeen::Ready);
        tick_once(&fake).await;
        fake.current_is(InstanceSeen::Failed(StartFailure::ListenerNotRunning));
        let waiting = tick_once(&fake).await;
        assert_eq!(waiting.attempts, 0);
        assert_eq!(
            waiting.cause.as_deref(),
            Some("coordinator.pod.listener_not_running")
        );
        assert_eq!(*fake.started.lock().unwrap(), ["inst-1", "inst-1"]);
        assert_eq!(*fake.inserted.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn an_unread_template_waits_and_a_coordinator_without_a_row_ends_the_task() {
        let fake = Fake::new(TemplateSeen::NotRead);
        assert_eq!(tick_once(&fake).await.instance, None);
        assert_eq!(*fake.inserted.lock().unwrap(), 0);
        *fake.record.lock().unwrap() = None;
        assert_eq!(tick(&fake, C, &Bounds::default()).await, Ticked::Ended);
    }

    /// Review r1 A F1: a coordinator removed while a tick inserts its instance stays removed, and
    /// the instance nobody records is removed, never started.
    #[tokio::test]
    async fn a_coordinator_removed_under_a_tick_stays_removed_and_its_new_instance_goes() {
        let fake = Fake::new(TemplateSeen::Ready);
        *fake.during_insert.lock().unwrap() = Some(PodState::Removed);
        assert_eq!(tick(&fake, C, &Bounds::default()).await, Ticked::Ended);
        let stored = fake.record();
        assert_eq!((stored.state, stored.instance), (PodState::Removed, None));
        assert!(fake.started.lock().unwrap().is_empty());
        assert_eq!(*fake.removed.lock().unwrap(), ["inst-1"]);
    }

    /// Review r1 A F3: an instance whose row cannot be recorded is removed unstarted, uncounted,
    /// and the next tick makes another.
    #[tokio::test]
    async fn an_instance_that_cannot_be_recorded_is_removed_unstarted_and_made_again() {
        let fake = Fake::new(TemplateSeen::Ready);
        *fake.failing_saves.lock().unwrap() = 1;
        let record = tick_once(&fake).await;
        assert_eq!((record.instance, record.attempts), (None, 0));
        assert!(fake.started.lock().unwrap().is_empty());
        assert_eq!(*fake.removed.lock().unwrap(), ["inst-1"]);
        let record = tick_once(&fake).await;
        assert_eq!(
            (record.instance.as_deref(), record.attempts),
            (Some("inst-2"), 0)
        );
        assert_eq!(*fake.started.lock().unwrap(), ["inst-2"]);
    }

    /// Review r1 A F3: a running record the store did not take is stored before anything else, so
    /// the session is not started a second time on the same daemon.
    #[tokio::test]
    async fn a_record_not_stored_is_stored_before_the_session_is_started_again() {
        let fake = Fake::new(TemplateSeen::Ready);
        tick_once(&fake).await;
        fake.current_is(InstanceSeen::Running);
        *fake.linked.lock().unwrap() = true;
        *fake.failing_saves.lock().unwrap() = 2;
        // A running coordinator stays watched (M3): the task is stopped by the bound here.
        let bounds = Bounds::default();
        let watched = run(&fake, C, &bounds, Duration::from_millis(1));
        let _ = tokio::time::timeout(Duration::from_millis(200), watched).await;
        assert_eq!(fake.record().state, PodState::Running);
        assert_eq!(*fake.sessions.lock().unwrap(), ["inst-1"], "one session");
        assert!(fake.removed.lock().unwrap().is_empty());
    }

    /// Review r1 A F4: a template or coordinator not read when the row is made uses up no
    /// attempt; a refused row does.
    #[tokio::test]
    async fn an_unread_template_at_insert_uses_up_no_attempt_and_a_refused_row_does() {
        let fake = Fake::new(TemplateSeen::Ready);
        *fake.insert_failure.lock().unwrap() =
            Some(InsertFailure::Transient("the API is down".to_owned()));
        let record = tick_once(&fake).await;
        assert_eq!(
            (record.state, record.attempts, record.cause),
            (PodState::Starting, 0, None)
        );
        *fake.insert_failure.lock().unwrap() =
            Some(InsertFailure::Refused("the name is taken".to_owned()));
        let record = tick_once(&fake).await;
        assert_eq!((record.attempts, record.instance), (1, None));
        assert_eq!(*fake.inserted.lock().unwrap(), 0);
    }

    /// Review A M3 F1: the effects of the answer to a running coordinator's restart are done: an
    /// area gone with the volume retires the instance (and revokes its daemon) like any loss.
    #[tokio::test]
    async fn an_area_missing_answer_to_a_restart_retires_the_instance() {
        let fake = Fake::running_on(InstanceSeen::Running);
        *fake.listed.lock().unwrap() = Some(false);
        *fake.answer.lock().unwrap() = Some(SessionAnswer::AreaMissing);
        let lost = tick_once(&fake).await;
        assert_eq!(*fake.sessions.lock().unwrap(), ["inst-1"]);
        assert_eq!(*fake.retired.lock().unwrap(), ["inst-1"]);
        assert_eq!(*fake.revoked.lock().unwrap(), ["inst-1"], "US3.4");
        assert_eq!((lost.state, lost.instance), (PodState::Recovering, None));
        assert_eq!(lost.last_briefing.as_deref(), Some("after the loss"));
    }

    /// The lines logged on this thread while the guard lives.
    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for Log {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Log {
        fn capture(&self) -> tracing::subscriber::DefaultGuard {
            let log = self.clone();
            let subscriber = tracing_subscriber::fmt()
                .with_ansi(false)
                .with_writer(move || log.clone())
                .finish();
            tracing::subscriber::set_default(subscriber)
        }

        /// The first line with `text`, taken out with all before it.
        fn take(&self, text: &str) -> String {
            let mut bytes = self.0.lock().unwrap();
            let all = String::from_utf8_lossy(&bytes).into_owned();
            bytes.clear();
            all.lines()
                .find(|line| line.contains(text))
                .unwrap_or_else(|| panic!("no '{text}' in: {all}"))
                .to_owned()
        }
    }

    /// #2873: a restart that takes counts an attempt and said nothing, so a coordinator that ended
    /// `failed` on one later loss did not show what had used up its series.
    #[tokio::test]
    async fn each_counted_session_end_and_loss_is_logged_with_its_attempt() {
        let log = Log::default();
        let _capture = log.capture();
        let fake = Fake::running_on(InstanceSeen::Running);
        *fake.listed.lock().unwrap() = Some(false);
        *fake.answer.lock().unwrap() = Some(SessionAnswer::Started("s2".to_owned()));
        tick_once(&fake).await;
        let ended = log.take("the session ended and was restarted");
        assert!(ended.contains("attempts=1"), "{ended}");
        assert!(ended.contains("ended=\"s1\""), "{ended}");

        fake.current_is(InstanceSeen::Absent);
        tick_once(&fake).await;
        let lost = log.take("the instance is retired");
        assert!(lost.contains("attempts=2"), "{lost}");
        assert!(lost.contains("seen=Some(Absent)"), "{lost}");
    }

    /// Review A M3 F3: a lost instance whose row cannot be removed is no recorded loss: the
    /// record stays as it was, nothing is revoked, and the next look retires it.
    #[tokio::test]
    async fn a_retire_that_cannot_remove_the_row_records_no_loss() {
        let fake = Fake::running_on(InstanceSeen::Failed(StartFailure::Counted(
            PodCause::Failed,
            None,
        )));
        *fake.refuse_retire.lock().unwrap() = 1;
        let before = fake.record();
        assert_eq!(tick_once(&fake).await, before);
        assert_eq!(fake.record(), before);
        assert!(fake.revoked.lock().unwrap().is_empty());
        let lost = tick_once(&fake).await;
        assert_eq!(lost.state, PodState::Recovering);
        assert_eq!(*fake.revoked.lock().unwrap(), ["inst-1"]);
    }

    /// Review A2 M3 F2: a third session end whose retire fails keeps the session it started and
    /// the attempt it counted: the retire is tried again and the coordinator ends `failed`, the
    /// session not started a second time.
    #[tokio::test]
    async fn a_third_session_end_whose_retire_fails_is_retired_again_and_ends_failed() {
        let fake = Fake::running_on(InstanceSeen::Running);
        fake.record.lock().unwrap().as_mut().unwrap().attempts = 2;
        *fake.listed.lock().unwrap() = Some(false);
        *fake.answer.lock().unwrap() = Some(SessionAnswer::Started("s3".to_owned()));
        *fake.refuse_retire.lock().unwrap() = 2;
        let bounds = Bounds::default();
        let watched = run(&fake, C, &bounds, Duration::from_millis(1));
        tokio::time::timeout(Duration::from_secs(5), watched)
            .await
            .expect("a failed coordinator's task ends");
        let failed = fake.record();
        assert_eq!((failed.state, failed.attempts), (PodState::Failed, 3));
        assert_eq!(*fake.sessions.lock().unwrap(), ["inst-1"], "one restart");
        assert_eq!(*fake.retired.lock().unwrap(), ["inst-1"]);
        assert_eq!(*fake.revoked.lock().unwrap(), ["inst-1"]);
    }

    /// BUG-2829: three restarts of the stack in a row, each ending the coordinator's session with its pod,
    /// leave the instance (and so its volume and its workers' units) alone where unlinked daemons are kept.
    #[tokio::test]
    async fn restarts_of_a_kept_daemon_never_retire_its_instance() {
        let fake = Fake::running_on(InstanceSeen::Running);
        let bounds = Bounds {
            keep_unlinked: true,
            ..Bounds::default()
        };
        for n in 1..=3 {
            *fake.linked.lock().unwrap() = false;
            tick(&fake, C, &bounds).await;
            *fake.linked.lock().unwrap() = true;
            *fake.listed.lock().unwrap() = Some(false);
            // The first ask is refused, as one whose daemon went offline again is.
            *fake.refuse_sessions.lock().unwrap() = true;
            tick(&fake, C, &bounds).await;
            *fake.refuse_sessions.lock().unwrap() = false;
            *fake.answer.lock().unwrap() = Some(SessionAnswer::Started(format!("r{n}")));
            tick(&fake, C, &bounds).await;
            *fake.listed.lock().unwrap() = Some(true);
            tick(&fake, C, &bounds).await;
        }
        let record = fake.record();
        assert!(fake.retired.lock().unwrap().is_empty(), "{record:?}");
        assert_eq!((record.state, record.attempts), (PodState::Running, 0));
        assert_eq!(record.instance.as_deref(), Some("inst-1"));
        assert_eq!(record.session.as_deref(), Some("r3"));
    }

    /// #3064: in the `replace` mode a daemon that is away past the relink bound with an expired
    /// certificate keeps its instance and so its volume; one with a certificate in force is lost.
    #[tokio::test]
    async fn an_expired_daemon_keeps_its_instance_past_the_relink_bound() {
        for (expired, state) in [(true, PodState::Running), (false, PodState::Recovering)] {
            let fake = Fake::running_on(InstanceSeen::Running);
            *fake.linked.lock().unwrap() = false;
            *fake.expired.lock().unwrap() = expired;
            fake.record.lock().unwrap().as_mut().unwrap().unlinked_since = Some(1);
            assert_eq!(tick_once(&fake).await.state, state);
            assert_eq!(fake.retired.lock().unwrap().is_empty(), expired);
        }
    }

    /// Review A2 M3 F3: a runtime row that could not be read ends nothing: the task looks again
    /// and still watches the coordinator.
    #[tokio::test]
    async fn an_unread_row_keeps_the_coordinator_watched() {
        let fake = Fake::running_on(InstanceSeen::Absent);
        *fake.failing_loads.lock().unwrap() = 2;
        let bounds = Bounds::default();
        let watched = run(&fake, C, &bounds, Duration::from_millis(1));
        let _ = tokio::time::timeout(Duration::from_millis(200), watched).await;
        assert_eq!(
            *fake.retired.lock().unwrap(),
            ["inst-1"],
            "the loss is seen"
        );
    }

    /// BUG-2829: where unlinked daemons are kept, a start of the orchestrator leaves the relink clock set.
    #[test]
    fn a_start_resets_the_relink_clock_only_where_unlinked_daemons_are_replaced() {
        let keep = Bounds {
            keep_unlinked: true,
            ..Bounds::default()
        };
        assert!(resets_relink_clock(&Bounds::default(), PodState::Running));
        assert!(!resets_relink_clock(&keep, PodState::Running));
        assert!(!resets_relink_clock(&Bounds::default(), PodState::Failed));
    }

    /// FR-008: a kept coordinator is never retired for restarting, so a crash loop is logged instead:
    /// more than three uncounted restarts in ten minutes.
    #[test]
    fn restarts_that_count_no_attempt_repeat_only_past_three_in_ten_minutes() {
        let keep = Bounds {
            keep_unlinked: true,
            ..Bounds::default()
        };
        let at = |n: i64, now: i64| PodRecord {
            state: PodState::Running,
            session: Some(format!("s{n}")),
            updated_at: now,
            ..PodRecord::dedicated(C, 100)
        };
        let mut watch = RestartWatch::default();
        for n in 0..6 {
            watch.see(C, &at(n, 1_000 + 60 * n), &keep);
        }
        // The first look is no restart; five followed it, all within the window.
        assert_eq!(watch.at.len(), 5);
        watch.see(C, &at(9, 2_000), &keep);
        assert_eq!(watch.at, vec![2_000], "the window moved on");
        let mut replaced = RestartWatch::default();
        for n in 0..6 {
            replaced.see(C, &at(n, 1_000 + 60 * n), &Bounds::default());
        }
        assert!(replaced.at.is_empty(), "counted restarts are not watched");
    }

    /// #2968: the clock went on while the link was looked up (a leap, a host that slept). The daemon is
    /// unlinked since it was seen so, or a healthy one is replaced at the next look.
    #[tokio::test]
    async fn an_unlinked_daemon_is_unlinked_since_its_link_was_seen() {
        let fake = Fake::running_on(InstanceSeen::Running);
        *fake.linked.lock().unwrap() = false;
        *fake.during_link.lock().unwrap() = 3600;
        let bounds = Bounds::default();
        let seen = observe(&fake, &fake.record(), &bounds).await;
        let (unlinked, _) = step(&fake.record(), &seen, &bounds);
        assert_eq!(unlinked.unlinked_since, Some(3800));
        let seen = observe(&fake, &unlinked, &bounds).await;
        assert_eq!(step(&unlinked, &seen, &bounds).0.state, PodState::Running);
    }
}
