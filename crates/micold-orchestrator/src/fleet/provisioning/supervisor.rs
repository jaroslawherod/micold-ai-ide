//! The `Supervisor`: one task per daemon, the only writer of provisioning state (contracts/
//! provisioner.md, *Concurrency and isolation*, FR-010, FR-011).

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::FutureExt as _;
use micold_core::access::redact::scrub;
use micold_core::fleet::provisioning::{
    FailureCause, FailureRecord, ProvisionEvent, ProvisionFailure, ProvisionKind, ProvisionState,
    Room, RoomWait, StateKind, Step, TransitionError,
};
use micold_core::fleet::store::StoreError;
use micold_core::fleet::upkeep::{CAUSE_CANCELLED, CAUSE_STOP_FAILED, CAUSE_VOLUME_REPLACED};
use micold_core::platform::cancel::CancelToken;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};
use tokio::task::JoinHandle;
use tokio_util::sync::{CancellationToken, DropGuard};
use tokio_util::task::TaskTracker;

use super::audit::BY_ITSELF;
use super::{
    Availability, CreatedResource, EnrollmentMinter, Ledger, LinkOutcomeSink, Provisioner,
    RoomPolicy, StartRun, Started, TargetState,
};
use crate::fleet::provisioned_store::{
    AttemptRow, Desired, MadeFor, ProvisionedRow, SqlProvisionedStore,
};

/// Unix seconds now.
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

/// What a request is refused for.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    /// No such daemon.
    Unknown,
    /// Nothing serves its kind here, or the kind is not offered.
    Unavailable(String),
    /// Another operation on the daemon is under way.
    Busy,
    /// The state table does not allow it.
    NotAllowed(TransitionError),
    /// A replace was asked of a daemon whose version is supported.
    NotMismatched,
    /// A replace was asked of a daemon that still runs sessions.
    HasSessions(Vec<String>),
    /// The store failed.
    Store(StoreError),
}

impl From<StoreError> for Refusal {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

/// What the start's sinks send to the task that writes it down.
pub(super) enum Update {
    Event(ProvisionEvent),
    Ledger(Vec<CreatedResource>),
    Done,
}

struct Inner {
    store: Arc<SqlProvisionedStore>,
    provisioners: HashMap<ProvisionKind, Arc<dyn Provisioner>>,
    minter: Arc<dyn EnrollmentMinter>,
    links: Arc<LinkOutcomeSink>,
    clock: Clock,
    /// The operations under way. Held only to insert or remove an entry.
    slots: Mutex<HashMap<String, CancelToken>>,
    /// The daemons whose target is still to be looked at after this orchestrator started, and made
    /// again when it is missing (BUG-2829).
    reinstating: Mutex<HashSet<String>>,
    /// The daemons whose reinstatement holds the slot now, for one try. Taken together with the
    /// slot, so an operation that finds the slot held knows whose it is.
    trying: Mutex<HashSet<String>>,
    /// Cancelled when the orchestrator stops serving.
    stopped: CancellationToken,
    /// Its tasks and its work on the store.
    tasks: TaskTracker,
}

/// Starts, stops and removes provisioned daemons, one task each.
#[derive(Clone)]
pub struct Supervisor(Arc<Inner>);

/// Removes the daemon's slot when its task ends, however it ends.
struct SlotGuard(Arc<Inner>, String);

impl Drop for SlotGuard {
    fn drop(&mut self) {
        self.0
            .slots
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&self.1);
    }
}

/// Ends the daemon's reinstatement when its task does, however it ends.
struct Reinstating(Arc<Inner>, String);

/// Ends the reinstatement's try when it ends, before the slot is given back.
struct Trying(Arc<Inner>, String);

impl Drop for Trying {
    fn drop(&mut self) {
        self.0
            .trying
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&self.1);
    }
}

impl Drop for Reinstating {
    fn drop(&mut self) {
        self.0
            .reinstating
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&self.1);
    }
}

impl Inner {
    /// Run `task` until it ends or the orchestrator stops serving, which gives `None`.
    fn spawn<T: Send + 'static>(
        &self,
        task: impl Future<Output = T> + Send + 'static,
    ) -> JoinHandle<Option<T>> {
        let stopped = self.stopped.clone();
        self.tasks
            .spawn(async move { stopped.run_until_cancelled_owned(task).await })
    }

    /// Reserves the slot for a reinstatement's try, and marks it as such in the same step.
    fn reserve_for_try(&self, id: &str) -> Option<CancelToken> {
        let mut trying = self.trying.lock().unwrap_or_else(|p| p.into_inner());
        let cancel = self.reserve(id)?;
        trying.insert(id.to_owned());
        Some(cancel)
    }

    fn is_trying(&self, id: &str) -> bool {
        self.trying
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains(id)
    }

    fn is_reinstating(&self, id: &str) -> bool {
        self.reinstating
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains(id)
    }

    /// [`Self::reserve`], waiting for a reinstatement's try to give the slot back: it is no
    /// operation of the owner's, so neither they nor a link outcome are turned away for it. Any
    /// other holder (an operation of the owner's, while the daemon waits for its next try) is still
    /// answered at once.
    async fn reserve_past_reinstate(&self, id: &str) -> Option<CancelToken> {
        loop {
            if let Some(cancel) = self.reserve(id) {
                return Some(cancel);
            }
            if !self.is_trying(id) {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    fn reserve(&self, id: &str) -> Option<CancelToken> {
        let mut slots = self.slots.lock().unwrap_or_else(|p| p.into_inner());
        if slots.contains_key(id) {
            return None;
        }
        let cancel = CancelToken::new();
        slots.insert(id.to_owned(), cancel.clone());
        Some(cancel)
    }

    fn release(&self, id: &str) {
        self.slots
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(id);
    }

    /// `work` on the store, off the async threads (the store blocks on its own runtime).
    async fn db<T: Send + 'static>(
        &self,
        work: impl FnOnce(&SqlProvisionedStore) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, StoreError> {
        let store = Arc::clone(&self.store);
        self.tasks
            .spawn_blocking(move || work(&store))
            .await
            .unwrap_or_else(|e| {
                Err(StoreError::Unavailable {
                    target: "provisioned daemons".into(),
                    reason: e.to_string(),
                })
            })
    }

    /// As [`Inner::db`], for a write whose failure only deserves a log line.
    async fn db_best_effort<T: Send + 'static>(
        &self,
        work: impl FnOnce(&SqlProvisionedStore) -> Result<T, StoreError> + Send + 'static,
    ) {
        if let Err(error) = self.db(work).await {
            tracing::warn!(%error, "provisioning: the store refused a write");
        }
    }

    fn provisioner(&self, kind: ProvisionKind) -> Result<Arc<dyn Provisioner>, Refusal> {
        let p = self
            .provisioners
            .get(&kind)
            .ok_or_else(|| Refusal::Unavailable(format!("no provisioner for {}", kind.as_str())))?;
        match p.availability() {
            Availability::Offered => Ok(Arc::clone(p)),
            Availability::Unavailable(reason) => Err(Refusal::Unavailable(reason)),
        }
    }

    fn now(&self) -> u64 {
        (self.clock)()
    }
}

/// What the start has done so far, written down as it goes.
struct Progress {
    step: Step,
    steps: Vec<Step>,
    tail: Vec<String>,
    created: Vec<CreatedResource>,
    waiting: Option<RoomWait>,
}

impl Progress {
    fn new(first: Step) -> Self {
        Self {
            step: first,
            steps: Vec::new(),
            tail: Vec::new(),
            created: Vec::new(),
            waiting: None,
        }
    }

    fn row(&self, attempt: u64, started_at: u64, finished: Option<(u64, &str)>) -> AttemptRow {
        AttemptRow {
            attempt,
            started_at,
            finished_at: finished.map(|(at, _)| at),
            steps: serde_json::to_string(&self.steps).unwrap_or_else(|_| "[]".into()),
            output_tail: scrub(&self.tail.join("\n")),
            created_resources: serde_json::to_string(&self.created).unwrap_or_else(|_| "[]".into()),
            outcome: finished
                .map_or("running", |(_, outcome)| outcome)
                .to_owned(),
        }
    }
}

/// Between the first tries to make a missing target again, doubled up to [`REINSTATE_AT_MOST`].
const REINSTATE_EVERY: Duration = Duration::from_secs(1);
const REINSTATE_AT_MOST: Duration = Duration::from_secs(30);
/// How long a target may take to answer what it holds; a try to make it again holds the daemon's
/// slot for as long.
const TARGET_DEADLINE: Duration = Duration::from_secs(10);

const TAIL_LINES: usize = 40;

fn first_step(kind: ProvisionKind) -> Step {
    match kind {
        ProvisionKind::Kubernetes => Step::CreateSecrets,
    }
}

/// The cause's short name, as the row stores it.
fn cause_name(cause: &FailureCause) -> &'static str {
    match cause {
        FailureCause::LinkRefused(_) => "link_refused",
        FailureCause::LinkTimeout => "link_timeout",
        FailureCause::RbacDenied { .. } => "rbac_denied",
        FailureCause::QuotaExceeded => "quota_exceeded",
        FailureCause::StorageClassMissing => "storage_class_missing",
        FailureCause::SecretMissing { .. } => "secret_missing",
        FailureCause::CloneFailed => "clone_failed",
        FailureCause::NameClash => "name_clash",
        FailureCause::PodUnschedulable => "pod_unschedulable",
        FailureCause::VersionMismatch { .. } => "version_mismatch",
        FailureCause::TimedOut { .. } => "timed_out",
        FailureCause::Interrupted => "interrupted",
        FailureCause::Cancelled => CAUSE_CANCELLED,
        FailureCause::Unsupported => "unsupported",
        FailureCause::Internal => "internal",
        FailureCause::ListenerNotRunning => "listener_not_running",
        FailureCause::ImagePull => "image_pull",
        FailureCause::StorageFailed => "storage_failed",
        FailureCause::VolumeReplaced => CAUSE_VOLUME_REPLACED,
        FailureCause::NoRoom(Room::Place) => "no_room_place",
        FailureCause::NoRoom(Room::Node) => "no_room_node",
        FailureCause::NoRoom(Room::Quota) => "no_room_quota",
    }
}

fn failure_record(
    failure: &ProvisionFailure,
    leftovers: &[String],
    began: Instant,
) -> FailureRecord {
    let mut reason = scrub(&failure.reason());
    if !leftovers.is_empty() {
        reason.push_str(&format!(
            "\nleft behind and not removed: {}",
            leftovers.join(", ")
        ));
    }
    FailureRecord {
        step: failure.step,
        cause: cause_name(&failure.cause).to_owned(),
        reason,
        elapsed_ms: u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX),
    }
}

/// Run `fut` so that a panic in it is a value, not an unwinding task.
async fn caught<T>(fut: impl Future<Output = T>) -> Option<T> {
    AssertUnwindSafe(fut).catch_unwind().await.ok()
}

impl Supervisor {
    /// A supervisor over `store` with one provisioner per kind.
    pub fn new(
        store: Arc<SqlProvisionedStore>,
        provisioners: Vec<Arc<dyn Provisioner>>,
        minter: Arc<dyn EnrollmentMinter>,
        links: Arc<LinkOutcomeSink>,
        clock: Clock,
    ) -> Self {
        Self(Arc::new(Inner {
            store,
            provisioners: provisioners.into_iter().map(|p| (p.kind(), p)).collect(),
            minter,
            links,
            clock,
            slots: Mutex::default(),
            reinstating: Mutex::default(),
            trying: Mutex::default(),
            stopped: CancellationToken::new(),
            tasks: TaskTracker::new(),
        }))
    }

    /// Its tasks end where they are when the guard is dropped, as they would with the process: a
    /// start that went on would write over what the next orchestrator stores.
    pub fn serving_guard(&self) -> DropGuard {
        self.0.stopped.clone().drop_guard()
    }

    /// Resolves once nothing of it runs or writes after the [`Self::serving_guard`] was dropped: work
    /// on the store that is under way then is carried out.
    pub async fn ended(&self) {
        self.0.tasks.close();
        self.0.tasks.wait().await;
    }

    /// Run [`Self::restore`] in the background.
    pub fn restore_in_background(&self) {
        let supervisor = self.clone();
        self.0.spawn(async move {
            if let Err(error) = supervisor.restore().await {
                tracing::warn!(%error, "provisioning: restoring daemons failed");
            }
        });
    }

    /// Start daemon `id`: claim the attempt, mark it `Starting` and run the start in its own task.
    /// The attempt number. Concurrent calls give one run (FR-010).
    pub async fn start(&self, id: &str) -> Result<u64, Refusal> {
        self.start_as(id, false).await
    }

    /// [`Self::start`] by the orchestrator itself (#3074 FR-012, FR-027): however it ends, the volume
    /// of a daemon that enrolled stays, and the last failure is shown until this start ends.
    pub async fn start_by_itself(&self, id: &str) -> Result<u64, Refusal> {
        self.start_as(id, true).await
    }

    async fn start_as(&self, id: &str, by_itself: bool) -> Result<u64, Refusal> {
        let inner = &self.0;
        let cancel = inner.reserve(id).ok_or(Refusal::Busy)?;
        match self.begin_start(id, by_itself).await {
            Ok((provisioner, row, started_at)) => {
                let attempt = row.attempt;
                let (supervisor, id) = (self.clone(), id.to_owned());
                inner.spawn(async move {
                    let inner = Arc::clone(&supervisor.0);
                    let run = run_start(inner, provisioner, row, started_at, cancel, by_itself);
                    // Its daemon may have linked while the failed start was being closed: that link
                    // found the slot taken (FR-013).
                    if !run.await && by_itself && supervisor.0.links.take_early(&id) {
                        supervisor.linked(&id).await;
                    }
                });
                Ok(attempt)
            }
            Err(refusal) => {
                inner.release(id);
                Err(refusal)
            }
        }
    }

    async fn begin_start(
        &self,
        id: &str,
        by_itself: bool,
    ) -> Result<(Arc<dyn Provisioner>, ProvisionedRow, u64), Refusal> {
        let inner = &self.0;
        let owned = id.to_owned();
        let mut row = inner
            .db(move |s| s.get(&owned))
            .await?
            .ok_or(Refusal::Unknown)?;
        let provisioner = inner.provisioner(row.kind)?;
        row.state
            .check_transition(StateKind::Starting)
            .map_err(|e| match e {
                TransitionError::AlreadyStarting => Refusal::Busy,
                other => Refusal::NotAllowed(other),
            })?;
        let last_failure = match &row.state {
            ProvisionState::Failed { failure } => Some(failure.clone()),
            _ => None,
        };
        // After these the instance stays, and its daemon may link before this start. The orchestrator's
        // own start asks: what failed may have been a person's, and that is undone.
        let resumed = match &last_failure {
            Some(failure) => {
                let kept = ["interrupted", "listener_not_running"];
                kept.contains(&failure.cause.as_str())
                    || (by_itself && self.may_run(provisioner.as_ref(), &row).await)
            }
            None => false,
        };
        if !resumed {
            inner.links.forget(id);
        }
        let now = inner.now();
        let (owned, expected) = (id.to_owned(), row.attempt);
        let attempt = inner
            .db(move |s| s.claim_attempt(&owned, expected, now))
            .await?
            .ok_or(Refusal::Busy)?;
        row.attempt = attempt;
        row.state = ProvisionState::Starting {
            step: first_step(row.kind),
            since: now,
            waiting: None,
        };
        row.failure = last_failure.filter(|_| by_itself);
        let (owned, state, shown) = (id.to_owned(), row.state.clone(), row.failure.clone());
        let fresh = Progress::new(first_step(row.kind)).row(attempt, now, None);
        inner
            .db(move |s| {
                // In this order: `Starting` and not wanted is a start that a person stopped.
                s.set_desired(&owned, Desired::Running, now)?;
                s.set_state(&owned, &state, shown.as_ref(), now)?;
                s.save_attempt(&owned, &fresh)?;
                Ok(())
            })
            .await?;
        Ok((provisioner, row, now))
    }

    /// [`Provisioner::may_run`], within the time a target has to answer.
    async fn may_run(&self, provisioner: &dyn Provisioner, row: &ProvisionedRow) -> bool {
        tokio::time::timeout(TARGET_DEADLINE, provisioner.may_run(row))
            .await
            .unwrap_or(true)
    }

    /// Cancel the start (or other operation) under way on `id`; `false` when none is.
    pub fn cancel(&self, id: &str) -> bool {
        let slots = self.0.slots.lock().unwrap_or_else(|p| p.into_inner());
        slots.get(id).map(CancelToken::cancel).is_some()
    }

    /// Whether an operation is under way on `id`.
    pub fn is_busy(&self, id: &str) -> bool {
        self.0
            .slots
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains_key(id)
    }

    /// Resolves once no operation is under way on `id`.
    pub async fn idle(&self, id: &str) {
        while self.is_busy(id) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    /// Stop daemon `id`. A start under way is cancelled instead, and that is stored before the
    /// answer: a restart carries it out ([`Self::restore`]).
    pub async fn stop(&self, id: &str) -> Result<(), Refusal> {
        let row = self.row(id).await?;
        if row.state.kind() == StateKind::Starting && self.cancel(id) {
            let (id, now) = (id.to_owned(), self.0.now());
            let stored = self.0.db(move |s| {
                let row = s.get(&id)?;
                if row.is_some_and(|row| row.state.kind() == StateKind::Starting) {
                    s.set_desired(&id, Desired::Stopped, now)?;
                }
                Ok(())
            });
            return Ok(stored.await?);
        }
        row.state
            .check_transition(StateKind::Stopping)
            .map_err(Refusal::NotAllowed)?;
        self.begin_op(row, Op::Stop).await.map(|_| ())
    }

    /// Remove daemon `id` from its target and then from the store, and wait for it. The names
    /// left on the target are the answer (FR-021).
    pub async fn remove(&self, id: &str) -> Result<Vec<String>, Refusal> {
        let row = self.row(id).await?;
        row.state
            .check_transition(StateKind::Removing)
            .map_err(Refusal::NotAllowed)?;
        let done = self.begin_op(row, Op::Remove).await?;
        Ok(done.await.ok().flatten().unwrap_or_default())
    }

    /// What a remove of `id` deletes, for the owner to confirm (FR-006).
    pub async fn will_delete(&self, id: &str) -> Result<Vec<String>, Refusal> {
        let row = self.row(id).await?;
        Ok(self.0.provisioner(row.kind)?.will_delete(&row))
    }

    /// The daemon of `id` linked running a version this orchestrator does not support
    /// (FR-007a): a `Running` row shows it, nothing else changes.
    pub async fn version_mismatch(&self, id: &str, found: &str, supported: &[String]) {
        let state = ProvisionState::VersionMismatch {
            daemon_version: found.to_owned(),
            supported: supported.to_vec(),
        };
        self.move_from(id, StateKind::Running, state).await;
    }

    /// The daemon of `id` linked and is accepted: a mismatch is over, and so is a failure of a user's
    /// daemon, unless a person stopped its start, or it was undone and its pod dials once more while
    /// it goes (#3074 FR-013).
    pub async fn linked(&self, id: &str) {
        let Ok(asked) = self.row(id).await else {
            return;
        };
        // Before the slot is taken: a slow target turns no operation away.
        if asked.state.kind() == StateKind::Failed && asked.made_for == MadeFor::Owner {
            let Ok(provisioner) = self.0.provisioner(asked.kind) else {
                return;
            };
            if !self.may_run(provisioner.as_ref(), &asked).await {
                return;
            }
        }
        self.move_when(id, ProvisionState::Running, |row| match &row.state {
            ProvisionState::VersionMismatch { .. } => true,
            ProvisionState::Failed { failure } => {
                // Another start may have failed since.
                let same = (row.attempt, &row.state) == (asked.attempt, &asked.state);
                same && row.made_for == MadeFor::Owner && failure.cause != CAUSE_CANCELLED
            }
            _ => false,
        })
        .await;
    }

    async fn move_from(&self, id: &str, from: StateKind, to: ProvisionState) {
        self.move_when(id, to, |row| row.state.kind() == from).await;
    }

    async fn move_when(
        &self,
        id: &str,
        to: ProvisionState,
        may: impl FnOnce(&ProvisionedRow) -> bool,
    ) {
        // Hold the slot across the check and the write, so a stop or remove that begins in
        // between cannot have its state overwritten.
        if self.0.reserve_past_reinstate(id).await.is_none() {
            return;
        }
        let _slot = SlotGuard(Arc::clone(&self.0), id.to_owned());
        let Ok(row) = self.row(id).await else { return };
        if !may(&row) {
            return;
        }
        let wanted_again = to == ProvisionState::Running && row.desired != Desired::Running;
        let (id, now) = (id.to_owned(), self.0.now());
        self.0
            .db_best_effort(move |s| {
                if wanted_again {
                    s.set_desired(&id, Desired::Running, now)?;
                }
                s.set_state(&id, &to, None, now).map(|_| ())
            })
            .await;
    }

    /// Replace a daemon whose version is not supported: stop it (its pod goes, its volume
    /// stays) and start it again, so the pod runs the image that is now configured. The caller
    /// has checked that it runs no sessions.
    pub async fn replace(&self, id: &str) -> Result<u64, Refusal> {
        let row = self.row(id).await?;
        if row.state.kind() != StateKind::VersionMismatch {
            return Err(Refusal::NotMismatched);
        }
        row.state
            .check_transition(StateKind::Stopping)
            .map_err(Refusal::NotAllowed)?;
        let stopped = self.begin_op(row, Op::Stop).await?.await;
        // Start only from a clean stop: a failed stop (the pod would still be there) ends here.
        let now = self.row(id).await?;
        if !matches!(stopped, Ok(Some(_))) || now.state.kind() != StateKind::Stopped {
            return Err(Refusal::NotAllowed(TransitionError::NotAllowed {
                from: now.state.kind(),
                to: StateKind::Starting,
            }));
        }
        self.start(id).await
    }

    async fn row(&self, id: &str) -> Result<ProvisionedRow, Refusal> {
        let owned = id.to_owned();
        self.0
            .db(move |s| s.get(&owned))
            .await?
            .ok_or(Refusal::Unknown)
    }

    async fn begin_op(
        &self,
        mut row: ProvisionedRow,
        op: Op,
    ) -> Result<JoinHandle<Option<Vec<String>>>, Refusal> {
        let inner = &self.0;
        let provisioner = inner.provisioner(row.kind)?;
        inner
            .reserve_past_reinstate(&row.id)
            .await
            .ok_or(Refusal::Busy)?;
        let now = inner.now();
        row.state = op.state();
        let (id, state) = (row.id.clone(), row.state.clone());
        let marked = inner
            .db(move |s| {
                s.set_state(&id, &state, None, now)?;
                s.set_desired(&id, Desired::Stopped, now)
            })
            .await;
        if let Err(error) = marked {
            inner.release(&row.id);
            return Err(error.into());
        }
        Ok(inner.spawn(run_op(Arc::clone(inner), provisioner, row, op)))
    }

    /// At orchestrator start (FR-022): a start that was under way is `Failed {interrupted}` with
    /// its ledger intact, or `Failed {cancelled}` and then stopped when a person had stopped it
    /// (#3074 FR-009); a stop or remove under way resumes; a `Running` daemon re-links by itself,
    /// and its target is made again only when it is not there (BUG-2829), in the background.
    pub async fn restore(&self) -> Result<(), StoreError> {
        let inner = &self.0;
        let rows = inner.db(|s| s.list()).await?;
        let now = inner.now();
        for row in rows {
            match &row.state {
                ProvisionState::Starting { step, since, .. } => {
                    let held = row.made_for == MadeFor::Owner && row.desired == Desired::Stopped;
                    let (cause, reason) = if held {
                        (CAUSE_CANCELLED, FailureCause::Cancelled.text())
                    } else {
                        let reason = "the orchestrator restarted while the start was under way";
                        ("interrupted", reason.to_owned())
                    };
                    let record = FailureRecord {
                        step: *step,
                        cause: cause.to_owned(),
                        reason,
                        elapsed_ms: now.saturating_sub(*since).saturating_mul(1000),
                    };
                    let (id, attempt) = (row.id.clone(), row.attempt);
                    inner
                        .db(move |s| {
                            s.set_state(
                                &id,
                                &ProvisionState::Failed {
                                    failure: record.clone(),
                                },
                                Some(&record),
                                now,
                            )?;
                            s.set_desired(&id, Desired::Stopped, now)?;
                            if let Some(mut last) =
                                s.attempts(&id)?.into_iter().find(|a| a.attempt == attempt)
                            {
                                last.outcome = cause.to_owned();
                                last.finished_at = Some(now);
                                s.save_attempt(&id, &last)?;
                            }
                            Ok(())
                        })
                        .await?;
                    if held {
                        let _ = self.resume(row, Op::Stop).await;
                    }
                }
                ProvisionState::Stopping => {
                    let _ = self.resume(row, Op::Stop).await;
                }
                ProvisionState::Removing => {
                    let _ = self.resume(row, Op::Remove).await;
                }
                ProvisionState::Running | ProvisionState::VersionMismatch { .. } => {
                    let mut pending = inner.reinstating.lock().unwrap_or_else(|p| p.into_inner());
                    pending.insert(row.id.clone());
                    drop(pending);
                    inner.spawn(self.clone().reinstate(row.id));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Make the target of `id` again when it is missing, asking until the target answers. Each
    /// try holds the daemon's slot and reads its row again, so one stopped or removed meanwhile
    /// is not brought back.
    async fn reinstate(self, id: String) {
        let _pending = Reinstating(Arc::clone(&self.0), id.clone());
        let mut wait = REINSTATE_EVERY;
        loop {
            if self.0.reserve_for_try(&id).is_some() {
                let _slot = SlotGuard(Arc::clone(&self.0), id.clone());
                let _try = Trying(Arc::clone(&self.0), id.clone());
                match self.reinstate_once(&id).await {
                    Ok(made) => {
                        if made {
                            tracing::info!(id, "provisioning: a missing instance was made again");
                        }
                        return;
                    }
                    Err(error) => {
                        tracing::warn!(id, error, "provisioning: an instance was not checked");
                    }
                }
            }
            tokio::time::sleep(wait).await;
            wait = (wait * 2).min(REINSTATE_AT_MOST);
        }
    }

    /// What the target holds for `id` now: `Unknown` while the daemon's reinstatement has not looked
    /// yet, so an instance about to be made again does not read as gone.
    pub async fn target(&self, id: &str) -> TargetState {
        if self.0.is_reinstating(id) {
            return TargetState::Unknown;
        }
        let row = match self.row(id).await {
            Ok(row) => row,
            Err(Refusal::Unknown) => return TargetState::Absent,
            Err(_) => return TargetState::Unknown,
        };
        let Ok(provisioner) = self.0.provisioner(row.kind) else {
            return TargetState::Unknown;
        };
        tokio::time::timeout(TARGET_DEADLINE, provisioner.state(&row))
            .await
            .unwrap_or(TargetState::Unknown)
    }

    /// The volume of `id` holds no certificate, so it never links again (#3156): the row says so
    /// for good, and then its pod goes. The volume stays. One whose state or target moved meanwhile
    /// is left; a write or a stop that failed is made again while the target says the volume is
    /// empty. `true`: the row was written.
    pub async fn give_up_emptied(&self, id: &str) -> bool {
        if self.0.reserve(id).is_none() {
            return false;
        }
        let _slot = SlotGuard(Arc::clone(&self.0), id.to_owned());
        let Ok(row) = self.row(id).await else {
            return false;
        };
        if !matches!(
            row.state.kind(),
            StateKind::Running | StateKind::VersionMismatch | StateKind::Failed
        ) {
            return false;
        }
        let Ok(provisioner) = self.0.provisioner(row.kind) else {
            return false;
        };
        // What the caller saw is older than the slot.
        if self.target(id).await != TargetState::Emptied {
            return false;
        }
        let marked = row.desired == Desired::Stopped
            && matches!(&row.state, ProvisionState::Failed { failure } if failure.cause == CAUSE_VOLUME_REPLACED);
        if !marked {
            let record = FailureRecord {
                step: Step::AwaitLink,
                cause: CAUSE_VOLUME_REPLACED.to_owned(),
                reason: "the volume holds no certificate of this daemon".to_owned(),
                elapsed_ms: 0,
            };
            let (owned, now) = (id.to_owned(), self.0.now());
            let written = self
                .0
                .db(move |s| {
                    let state = ProvisionState::Failed {
                        failure: record.clone(),
                    };
                    s.set_state(&owned, &state, Some(&record), now)?;
                    s.set_desired(&owned, Desired::Stopped, now).map(|_| ())
                })
                .await;
            // Without its pod the target no longer reads as emptied, so nothing would come back.
            if let Err(error) = written {
                tracing::warn!(id, %error, "provisioning: an emptied volume was not recorded; its pod stays");
                return false;
            }
        }
        let stopped = tokio::time::timeout(TARGET_DEADLINE, provisioner.stop(&row))
            .await
            .map_err(|_| "no answer in time".to_owned())
            .and_then(|stopped| stopped.map_err(|failure| failure.reason()));
        if let Err(reason) = stopped {
            tracing::warn!(id, %reason, "provisioning: the pod of an emptied volume was not stopped");
        }
        !marked
    }

    /// [`Provisioner::rolling`] of daemon `id`, within the time a target has to answer: `false` for
    /// no such row, `None` when that cannot be told.
    pub async fn rolling(&self, id: &str) -> Option<bool> {
        let row = match self.row(id).await {
            Ok(row) => row,
            Err(Refusal::Unknown) => return Some(false),
            Err(_) => return None,
        };
        let provisioner = self.0.provisioner(row.kind).ok()?;
        tokio::time::timeout(TARGET_DEADLINE, provisioner.rolling(&row))
            .await
            .unwrap_or(None)
    }

    async fn reinstate_once(&self, id: &str) -> Result<bool, String> {
        let row = match self.row(id).await {
            Ok(row) => row,
            Err(Refusal::Unknown) => return Ok(false),
            Err(refusal) => return Err(format!("{refusal:?}")),
        };
        if !matches!(
            row.state,
            ProvisionState::Running | ProvisionState::VersionMismatch { .. }
        ) {
            return Ok(false);
        }
        let Ok(provisioner) = self.0.provisioner(row.kind) else {
            return Ok(false);
        };
        tokio::time::timeout(TARGET_DEADLINE, provisioner.reinstate(&row))
            .await
            .unwrap_or_else(|_| Err("no answer in time".to_owned()))
    }

    async fn resume(&self, row: ProvisionedRow, op: Op) -> Result<(), Refusal> {
        let provisioner = self.0.provisioner(row.kind)?;
        self.0.reserve(&row.id).ok_or(Refusal::Busy)?;
        self.0
            .spawn(run_op(Arc::clone(&self.0), provisioner, row, op));
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Op {
    Stop,
    Remove,
}

impl Op {
    fn state(self) -> ProvisionState {
        match self {
            Op::Stop => ProvisionState::Stopping,
            Op::Remove => ProvisionState::Removing,
        }
    }
}

/// Run a stop or remove; the names a remove left on the target.
async fn run_op(
    inner: Arc<Inner>,
    provisioner: Arc<dyn Provisioner>,
    row: ProvisionedRow,
    op: Op,
) -> Vec<String> {
    let _slot = SlotGuard(Arc::clone(&inner), row.id.clone());
    let began = Instant::now();
    let outcome = caught(async {
        match op {
            Op::Stop => provisioner.stop(&row).await.map(|()| Vec::new()),
            Op::Remove => provisioner.remove(&row).await.map(|left| left.0),
        }
    })
    .await
    .unwrap_or_else(|| {
        Err(ProvisionFailure::new(
            Step::CreatePod,
            FailureCause::Internal,
        ))
    });
    let (id, now) = (row.id.clone(), inner.now());
    match (outcome, op) {
        (Ok(_), Op::Stop) => {
            inner
                .db_best_effort(move |s| {
                    s.set_state(&id, &ProvisionState::Stopped, None, now)
                        .map(|_| ())
                })
                .await;
            Vec::new()
        }
        // A remove succeeds in the registry even when the target cannot be reached (FR-021): the
        // names the target may still hold are the leftovers.
        (outcome, Op::Remove) => {
            let leftovers = outcome.unwrap_or_else(|failure| {
                tracing::warn!(daemon = %id, reason = %failure.reason(), "provisioning: remove could not reach the target");
                provisioner.will_delete(&row)
            });
            inner.minter.revoke_unused(&id).await;
            inner
                .db_best_effort(move |s| s.delete(&id).map(|_| ()))
                .await;
            leftovers
        }
        (Err(failure), Op::Stop) => {
            let mut record = failure_record(&failure, &[], began);
            record.cause = CAUSE_STOP_FAILED.to_owned();
            let state = ProvisionState::Failed {
                failure: record.clone(),
            };
            inner
                .db_best_effort(move |s| s.set_state(&id, &state, Some(&record), now).map(|_| ()))
                .await;
            Vec::new()
        }
    }
}

/// Write down what the start reports, in order, until [`Update::Done`].
async fn forward(
    inner: Arc<Inner>,
    row: ProvisionedRow,
    started_at: u64,
    mut updates: UnboundedReceiver<Update>,
) -> Progress {
    let mut progress = Progress::new(first_step(row.kind));
    while let Some(update) = updates.recv().await {
        let now = inner.now();
        match update {
            Update::Done => break,
            Update::Event(ProvisionEvent::Entered(step)) => {
                progress.step = step;
                progress.steps.push(step);
                progress.waiting = None;
            }
            Update::Event(ProvisionEvent::Waiting(wait)) => progress.waiting = Some(wait),
            Update::Ledger(created) => progress.created = created,
        }
        let state = ProvisionState::Starting {
            step: progress.step,
            since: started_at,
            waiting: progress.waiting.clone(),
        };
        let saved = progress.row(row.attempt, started_at, None);
        let (id, shown) = (row.id.clone(), row.failure.clone());
        inner
            .db_best_effort(move |s| {
                s.set_state(&id, &state, shown.as_ref(), now)?;
                s.save_attempt(&id, &saved)
            })
            .await;
    }
    progress
}

/// Run the start of `row` to its end; whether its daemon runs.
async fn run_start(
    inner: Arc<Inner>,
    provisioner: Arc<dyn Provisioner>,
    row: ProvisionedRow,
    started_at: u64,
    cancel: CancelToken,
    by_itself: bool,
) -> bool {
    let _slot = SlotGuard(Arc::clone(&inner), row.id.clone());
    let began = Instant::now();
    let (tx, rx) = unbounded_channel();
    let writer = inner.spawn(forward(Arc::clone(&inner), row.clone(), started_at, rx));
    let events_tx = tx.clone();
    let run = StartRun {
        room: RoomPolicy::of(&row.made_for),
        daemon: row.clone(),
        cancel: cancel.clone(),
        events: Arc::new(move |event| {
            let _ = events_tx.send(Update::Event(event));
        }),
        minter: Arc::clone(&inner.minter),
        links: Arc::clone(&inner.links),
        ledger: Ledger::new(tx.clone()),
        by_itself,
    };
    let result = caught(async { provisioner.start(run).await }).await;
    let _ = tx.send(Update::Done);
    let mut progress = writer
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| Progress::new(first_step(row.kind)));
    let result: Result<Started, ProvisionFailure> =
        result.unwrap_or_else(|| Err(ProvisionFailure::new(progress.step, FailureCause::Internal)));
    let (id, now) = (row.id.clone(), inner.now());
    match result {
        Ok(started) => {
            tracing::info!(daemon = %id, attempt = row.attempt, "provisioning: start finished ok");
            let saved = progress.row(row.attempt, started_at, Some((now, "ok")));
            inner
                .db_best_effort(move |s| {
                    s.save_attempt(&id, &saved)?;
                    // A stop that came too late for this start stored that it is not wanted.
                    s.set_desired(&id, Desired::Running, now)?;
                    if let Some(target) = &started.target_ref {
                        s.set_target_ref(&id, Some(target), now)?;
                    }
                    s.set_state(&id, &ProvisionState::Running, None, now)
                        .map(|_| ())
                })
                .await;
            true
        }
        Err(mut failure) => {
            let listener_down = failure.cause == FailureCause::ListenerNotRunning;
            let mut leftovers = Vec::new();
            if !by_itself && !progress.created.is_empty() {
                let rolled = caught(provisioner.rollback(&row, &progress.created)).await;
                leftovers = match rolled {
                    Some(Ok(())) => Vec::new(),
                    Some(Err(left)) => left,
                    None => progress.created.iter().map(|c| c.name.clone()).collect(),
                };
                progress.created.retain(|c| leftovers.contains(&c.name));
            }
            if !by_itself {
                inner.minter.revoke_unused(&id).await;
            }
            // Asked only now: a stop is accepted also while the start is rolled back.
            let cancelled = cancel.is_cancelled() || failure.cause == FailureCause::Cancelled;
            if cancelled {
                // A person stopped it, whatever it failed of at that moment (#3074 FR-009).
                failure.cause = FailureCause::Cancelled;
            }
            let mut record = failure_record(&failure, &leftovers, began);
            let words = last_line(&failure.output)
                .filter(|words| by_itself && !record.reason.contains(words));
            if let Some(words) = words {
                // Nobody asked for this start, so nobody looks at its attempt: the row says it.
                record.reason.push_str(&format!(": {words}"));
            }
            tracing::info!(
                daemon = %id, attempt = row.attempt, step = ?record.step, cause = %record.cause,
                reason = %record.reason, "provisioning: start failed"
            );
            let outcome = if cancelled { "cancelled" } else { "failed" };
            let lines: Vec<&str> = failure.output.lines().collect();
            progress.tail = lines[lines.len().saturating_sub(TAIL_LINES)..]
                .iter()
                .map(|line| (*line).to_owned())
                .collect();
            let saved = progress.row(row.attempt, started_at, Some((now, outcome)));
            let state = ProvisionState::Failed {
                failure: record.clone(),
            };
            // #2689 FR-009: the listener being down uses up no attempt; the next start reuses it. The
            // first one of a daemon that the orchestrator made stays: 0 says that nobody started it
            // yet, and a person's stop would be undone (#3074 FR-009).
            let kept = row.created_by == BY_ITSELF && row.attempt == 1;
            let release = (listener_down && !kept).then_some(row.attempt);
            // A failed start of the orchestrator's own is tried again, so the daemon is still wanted:
            // it is let back in with an expired certificate (`runtime.rs::returning`).
            let desired = if by_itself && !cancelled {
                Desired::Running
            } else {
                Desired::Stopped
            };
            let of_a_user = row.made_for == MadeFor::Owner;
            inner
                .db_best_effort(move |s| {
                    s.save_attempt(&id, &saved)?;
                    if let Some(claimed) = release {
                        s.release_attempt(&id, claimed, now)?;
                    }
                    // The listener's endpoint may have written that the daemon is lost, meanwhile.
                    let lost =
                        of_a_user && s.get(&id)?.is_some_and(|row| volume_replaced(&row.state));
                    if !lost {
                        s.set_state(&id, &state, Some(&record), now)?;
                    }
                    // After the state: `Starting` and not wanted is a start that a person stopped.
                    s.set_desired(&id, desired, now)?;
                    Ok(())
                })
                .await;
            if by_itself {
                close_own_start(&inner, provisioner.as_ref(), &row, cancelled, listener_down).await;
            }
            false
        }
    }
}

/// The last line of `output`, in at most 300 characters and with no secret.
fn last_line(output: &str) -> Option<String> {
    let line = output.lines().rev().find(|line| !line.trim().is_empty())?;
    Some(scrub(line.trim()).chars().take(300).collect())
}

fn volume_replaced(state: &ProvisionState) -> bool {
    matches!(state, ProvisionState::Failed { failure } if failure.cause == CAUSE_VOLUME_REPLACED)
}

/// What becomes of the target after a start of the orchestrator's own failed (#3074 FR-027). The row
/// is no longer `Starting`, so the listener gets no new token; with the last one revoked, whether
/// the daemon enrolled is final. One that did keeps its volume, whose certificate is the only one it
/// will ever have, and what is left of its start is taken over by the next. One that did not is
/// removed, so that a claim of a wrong storage class does not outlive the setting. One whose volume is
/// lost is not tried again: its pod goes, and what volume there is stays.
async fn close_own_start(
    inner: &Inner,
    provisioner: &dyn Provisioner,
    row: &ProvisionedRow,
    cancelled: bool,
    listener_down: bool,
) {
    inner.minter.revoke_unused(&row.id).await;
    let closed = if inner.minter.enrolled(&row.id).await {
        let id = row.id.clone();
        let now = inner.db(move |s| s.get(&id)).await.ok().flatten();
        if !cancelled && !now.is_some_and(|row| volume_replaced(&row.state)) {
            return;
        }
        provisioner.stop(row).await
    } else if listener_down && !cancelled {
        // The listener makes the pod when it is back.
        return;
    } else {
        provisioner.remove(row).await.map(|_| ())
    };
    if let Err(failure) = closed {
        tracing::warn!(daemon = %row.id, reason = %failure.reason(), "provisioning: a failed start was not cleaned up");
    }
}
