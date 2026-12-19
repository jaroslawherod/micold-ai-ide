//! The start of a coordinator's dedicated pod (#2460 M2, plan *Design* 4; FR-001, FR-004 to
//! FR-007, US2.4, US2.5): one task per coordinator feeds [`step`] with what it observes through
//! [`PodPorts`] and performs the effects it answers, until the coordinator is `running` or
//! `failed`. The ports are the orchestrator's records (the runtime row), the template, the
//! provisioned rows and their supervisor, and the daemon's link; the adapter over them is
//! `coordinator_hooks.rs`.

use std::time::Duration;

use futures_util::future::BoxFuture;
use micold_core::orchestrator::coordinator_pod::{
    step, Bounds, Effect, InstanceSeen, Observation, PodCause, PodRecord, PodState, TemplateSeen,
};

pub use super::coordinator_runtime::AreaSession;

/// What the start task reads and does; every call is the orchestrator's own state or an API it
/// already has, so a fake drives the task in tests.
pub trait PodPorts: Send + Sync {
    /// Unix seconds now.
    fn now(&self) -> i64;
    /// The coordinator's runtime row.
    fn load<'a>(&'a self, coordinator: &'a str) -> BoxFuture<'a, Option<PodRecord>>;
    /// Store the coordinator's runtime row.
    fn save<'a>(&'a self, record: &'a PodRecord) -> BoxFuture<'a, Result<(), String>>;
    /// The template the instances are made from.
    fn template(&self) -> BoxFuture<'_, TemplateSeen>;
    /// Insert a provisioned row for the coordinator, not started yet: its id.
    fn insert_instance<'a>(&'a self, coordinator: &'a str)
        -> BoxFuture<'a, Result<String, String>>;
    /// Start the row `id` (create or take over its instance).
    fn start_instance<'a>(&'a self, id: &'a str) -> BoxFuture<'a, ()>;
    /// Remove the row `id`: the listener deletes its pod, Secret and claim.
    fn remove_instance<'a>(&'a self, id: &'a str) -> BoxFuture<'a, ()>;
    /// The row `id` as a start sees it; `None` when it could not be read.
    fn instance<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Option<InstanceSeen>>;
    /// Whether the daemon `id` is linked now.
    fn linked<'a>(&'a self, id: &'a str) -> BoxFuture<'a, bool>;
    /// Add the coordinator's projects on daemon `id` and start its session there.
    fn start_session<'a>(
        &'a self,
        coordinator: &'a str,
        daemon: &'a str,
        require_existing_area: bool,
    ) -> BoxFuture<'a, Result<AreaSession, String>>;
}

/// One look at `coordinator` and the effects of [`step`]: the record after it, `None` when the
/// coordinator has no runtime row.
pub async fn tick(ports: &dyn PodPorts, coordinator: &str, bounds: &Bounds) -> Option<PodRecord> {
    let record = ports.load(coordinator).await?;
    let seen = observe(ports, &record).await;
    let (mut next, effects) = step(&record, &seen, bounds);
    for effect in effects {
        match effect {
            Effect::CreateInstance => match ports.insert_instance(coordinator).await {
                // The row is recorded before it starts: a restart finds and takes it over.
                Ok(id) => {
                    next.instance = Some(id.clone());
                    save(ports, &next).await;
                    ports.start_instance(&id).await;
                }
                Err(error) => {
                    next = next.failed_attempt(PodCause::Failed, Some(error), seen.now, bounds);
                }
            },
            Effect::ResumeInstance(id) => ports.start_instance(&id).await,
            Effect::RemoveInstance(id) => ports.remove_instance(&id).await,
            Effect::StartSession {
                require_existing_area,
                ..
            } => {
                let daemon = next.instance.clone().unwrap_or_default();
                match ports
                    .start_session(coordinator, &daemon, require_existing_area)
                    .await
                {
                    Ok(started) => {
                        let answered = Observation {
                            session: Some(started.session),
                            ..seen.clone()
                        };
                        next = step(&next, &answered, bounds).0;
                        next.last_briefing = Some(started.briefing);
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
            Effect::Fail(cause) => {
                tracing::warn!(coordinator, cause = cause.key(), "coordinator pod: failed");
            }
        }
    }
    if next != record {
        save(ports, &next).await;
    }
    Some(next)
}

/// What [`step`] needs of `record`: the template only while an instance is to be made, the
/// instance's row and link otherwise.
async fn observe(ports: &dyn PodPorts, record: &PodRecord) -> Observation {
    let mut seen = Observation {
        template: TemplateSeen::NotRead,
        instance: None,
        linked: false,
        session: None,
        now: ports.now(),
    };
    if record.state != PodState::Starting {
        return seen;
    }
    match &record.instance {
        None => seen.template = ports.template().await,
        Some(id) => {
            seen.instance = ports.instance(id).await;
            if seen.instance == Some(InstanceSeen::Running) {
                seen.linked = ports.linked(id).await;
            }
        }
    }
    seen
}

async fn save(ports: &dyn PodPorts, record: &PodRecord) {
    if let Err(error) = ports.save(record).await {
        tracing::warn!(coordinator = record.coordinator, %error, "coordinator pod: not saved");
    }
}

/// Tick `coordinator` every `poll` while it is `starting`.
pub async fn run(ports: &dyn PodPorts, coordinator: &str, bounds: &Bounds, poll: Duration) {
    while let Some(record) = tick(ports, coordinator, bounds).await {
        if record.state != PodState::Starting {
            break;
        }
        tokio::time::sleep(poll).await;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    use micold_core::orchestrator::coordinator_pod::StartFailure;

    use super::*;

    const C: &str = "c1";

    /// Ports in memory: rows are `inst-<n>`, each read as `rows[id]` (absent: `Absent`).
    struct Fake {
        record: Mutex<Option<PodRecord>>,
        template: Mutex<TemplateSeen>,
        rows: Mutex<BTreeMap<String, InstanceSeen>>,
        linked: Mutex<bool>,
        inserted: Mutex<u32>,
        started: Mutex<Vec<String>>,
        removed: Mutex<Vec<String>>,
        sessions: Mutex<Vec<String>>,
        refuse_sessions: Mutex<bool>,
    }

    impl Fake {
        fn new(template: TemplateSeen) -> Self {
            Self {
                record: Mutex::new(Some(PodRecord::dedicated(C, 100))),
                template: Mutex::new(template),
                rows: Mutex::default(),
                linked: Mutex::new(false),
                inserted: Mutex::new(0),
                started: Mutex::default(),
                removed: Mutex::default(),
                sessions: Mutex::default(),
                refuse_sessions: Mutex::new(false),
            }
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
            200
        }
        fn load<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Option<PodRecord>> {
            let record = self.record.lock().unwrap().clone();
            Box::pin(async move { record })
        }
        fn save<'a>(&'a self, record: &'a PodRecord) -> BoxFuture<'a, Result<(), String>> {
            *self.record.lock().unwrap() = Some(record.clone());
            Box::pin(async { Ok(()) })
        }
        fn template(&self) -> BoxFuture<'_, TemplateSeen> {
            let template = *self.template.lock().unwrap();
            Box::pin(async move { template })
        }
        fn insert_instance<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<String, String>> {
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
        fn linked<'a>(&'a self, _: &'a str) -> BoxFuture<'a, bool> {
            let linked = *self.linked.lock().unwrap();
            Box::pin(async move { linked })
        }
        fn start_session<'a>(
            &'a self,
            _: &'a str,
            daemon: &'a str,
            _: bool,
        ) -> BoxFuture<'a, Result<AreaSession, String>> {
            self.sessions.lock().unwrap().push(daemon.to_owned());
            let refused = *self.refuse_sessions.lock().unwrap();
            Box::pin(async move {
                if refused {
                    return Err("occupied".to_owned());
                }
                Ok(AreaSession {
                    session: "s1".to_owned(),
                    briefing: "you are c1".to_owned(),
                })
            })
        }
    }

    async fn tick_once(fake: &Fake) -> PodRecord {
        tick(fake, C, &Bounds::default()).await.unwrap()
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
        assert_eq!(tick(&fake, C, &Bounds::default()).await, None);
    }
}
