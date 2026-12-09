//! The `Supervisor`: one task per daemon, the only writer of provisioning state (contracts/
//! provisioner.md, *Concurrency and isolation*, FR-010, FR-011).

use std::collections::HashMap;
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::FutureExt as _;
use micold_core::orchestrator::provisioning::{
    FailureRecord, KindSettings, ProvisionKind, ProvisionState, StateKind, TransitionError,
};
use micold_core::orchestrator::redact::scrub;
use micold_core::orchestrator::StoreError;
use micold_core::provision::attempt::CancelToken;
use micold_core::provision::failure::{FailureCause, ProvisionFailure, Step};
use micold_core::provision::ProvisionEvent;
use micold_core::ssh::{ClientPlatform, ReasonContext};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

use super::{
    Availability, CreatedResource, EnrollmentMinter, Ledger, LinkOutcomeSink, Provisioner,
    StartRun, Started,
};
use crate::orchestrator::db::provisioned::{
    AttemptRow, Desired, ProvisionedRow, SqlProvisionedStore,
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

impl Inner {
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
        tokio::task::spawn_blocking(move || work(&store))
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
    percent: Option<u8>,
    steps: Vec<Step>,
    tail: Vec<String>,
    created: Vec<CreatedResource>,
}

impl Progress {
    fn new(first: Step) -> Self {
        Self {
            step: first,
            percent: None,
            steps: Vec::new(),
            tail: Vec::new(),
            created: Vec::new(),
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

const TAIL_LINES: usize = 40;

fn first_step(kind: ProvisionKind) -> Step {
    match kind {
        ProvisionKind::Ssh => Step::Reach,
        ProvisionKind::Container | ProvisionKind::Kubernetes => Step::Acquire,
    }
}

/// The cause's short name, as the row stores it.
fn cause_name(cause: &FailureCause) -> &'static str {
    match cause {
        FailureCause::PullOrLoad { .. } => "pull_or_load",
        FailureCause::ContainerStart => "container_start",
        FailureCause::NoSshServer => "no_ssh_server",
        FailureCause::AuthRefused => "auth_refused",
        FailureCause::CopyFailed => "copy_failed",
        FailureCause::NoMatchingBuild { .. } => "no_matching_build",
        FailureCause::DaemonStart => "daemon_start",
        FailureCause::VersionMismatch { .. } => "version_mismatch",
        FailureCause::TimedOut { .. } => "timed_out",
        FailureCause::Cancelled => "cancelled",
        FailureCause::PostureBlocksDownload => "posture_blocks_download",
        FailureCause::LinkForward(_) => "link_forward",
        FailureCause::Ssh(_) => "ssh",
        FailureCause::HostKeyNotConfirmed => "host_key_not_confirmed",
        FailureCause::LinkRefused(_) => "link_refused",
        FailureCause::LinkTimeout => "link_timeout",
        FailureCause::NameClash => "name_clash",
        FailureCause::PlatformUnsupported { .. } => "platform_unsupported",
        FailureCause::CloneFailed => "clone_failed",
        FailureCause::RbacDenied { .. } => "rbac_denied",
        FailureCause::QuotaExceeded => "quota_exceeded",
        FailureCause::StorageClassMissing => "storage_class_missing",
    }
}

fn reason_context(settings: &KindSettings) -> ReasonContext {
    let (host, port) = match settings {
        KindSettings::Ssh { host, port, .. } => (host.clone(), u16::try_from(*port).unwrap_or(22)),
        _ => (String::new(), 22),
    };
    ReasonContext {
        host,
        port,
        timeout_secs: 15,
        platform: ClientPlatform::Linux,
    }
}

fn failure_record(
    row: &ProvisionedRow,
    failure: &ProvisionFailure,
    leftovers: &[String],
    began: Instant,
) -> FailureRecord {
    let mut reason = scrub(&failure.reason(&reason_context(&row.settings)));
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
        }))
    }

    /// Start daemon `id`: claim the attempt, mark it `Starting` and run the start in its own task.
    /// The attempt number. Concurrent calls give one run (FR-010).
    pub async fn start(&self, id: &str) -> Result<u64, Refusal> {
        let inner = &self.0;
        let cancel = inner.reserve(id).ok_or(Refusal::Busy)?;
        match self.begin_start(id).await {
            Ok((provisioner, row, started_at)) => {
                let attempt = row.attempt;
                let inner = Arc::clone(inner);
                tokio::spawn(run_start(inner, provisioner, row, started_at, cancel));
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
        let now = inner.now();
        let (owned, expected) = (id.to_owned(), row.attempt);
        let attempt = inner
            .db(move |s| s.claim_attempt(&owned, expected, now))
            .await?
            .ok_or(Refusal::Busy)?;
        row.attempt = attempt;
        row.state = ProvisionState::Starting {
            step: first_step(row.kind),
            copy_percent: None,
            since: now,
        };
        row.failure = None;
        let (owned, state) = (id.to_owned(), row.state.clone());
        let fresh = Progress::new(first_step(row.kind)).row(attempt, now, None);
        inner
            .db(move |s| {
                s.set_state(&owned, &state, None, now)?;
                s.set_desired(&owned, Desired::Running, now)?;
                s.save_attempt(&owned, &fresh)?;
                Ok(())
            })
            .await?;
        Ok((provisioner, row, now))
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

    /// Stop daemon `id`. A start under way is cancelled instead.
    pub async fn stop(&self, id: &str) -> Result<(), Refusal> {
        let row = self.row(id).await?;
        if row.state.kind() == StateKind::Starting && self.cancel(id) {
            return Ok(());
        }
        row.state
            .check_transition(StateKind::Stopping)
            .map_err(Refusal::NotAllowed)?;
        self.begin_op(row, Op::Stop).await
    }

    /// Remove daemon `id` from its target and then from the store.
    pub async fn remove(&self, id: &str) -> Result<(), Refusal> {
        let row = self.row(id).await?;
        row.state
            .check_transition(StateKind::Removing)
            .map_err(Refusal::NotAllowed)?;
        self.begin_op(row, Op::Remove).await
    }

    async fn row(&self, id: &str) -> Result<ProvisionedRow, Refusal> {
        let owned = id.to_owned();
        self.0
            .db(move |s| s.get(&owned))
            .await?
            .ok_or(Refusal::Unknown)
    }

    async fn begin_op(&self, mut row: ProvisionedRow, op: Op) -> Result<(), Refusal> {
        let inner = &self.0;
        let provisioner = inner.provisioner(row.kind)?;
        inner.reserve(&row.id).ok_or(Refusal::Busy)?;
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
        tokio::spawn(run_op(Arc::clone(inner), provisioner, row, op));
        Ok(())
    }

    /// At orchestrator start (FR-022): a start that was under way is `Failed {interrupted}` with
    /// its ledger intact; a stop or remove under way resumes; a `Running` daemon is left alone and
    /// not touched on its target, it re-links by itself.
    pub async fn restore(&self) -> Result<(), StoreError> {
        let inner = &self.0;
        let rows = inner.db(|s| s.list()).await?;
        let now = inner.now();
        for row in rows {
            match &row.state {
                ProvisionState::Starting { step, since, .. } => {
                    let record = FailureRecord {
                        step: *step,
                        cause: "interrupted".into(),
                        reason: "the orchestrator restarted while the start was under way".into(),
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
                                last.outcome = "interrupted".into();
                                last.finished_at = Some(now);
                                s.save_attempt(&id, &last)?;
                            }
                            Ok(())
                        })
                        .await?;
                }
                ProvisionState::Stopping => {
                    let _ = self.resume(row, Op::Stop).await;
                }
                ProvisionState::Removing => {
                    let _ = self.resume(row, Op::Remove).await;
                }
                _ => {}
            }
        }
        Ok(())
    }

    async fn resume(&self, row: ProvisionedRow, op: Op) -> Result<(), Refusal> {
        let provisioner = self.0.provisioner(row.kind)?;
        self.0.reserve(&row.id).ok_or(Refusal::Busy)?;
        tokio::spawn(run_op(Arc::clone(&self.0), provisioner, row, op));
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

async fn run_op(inner: Arc<Inner>, provisioner: Arc<dyn Provisioner>, row: ProvisionedRow, op: Op) {
    let _slot = SlotGuard(Arc::clone(&inner), row.id.clone());
    let began = Instant::now();
    let outcome = caught(async {
        match op {
            Op::Stop => provisioner.stop(&row).await,
            Op::Remove => provisioner.remove(&row).await.map(|_| ()),
        }
    })
    .await
    .unwrap_or_else(|| {
        Err(
            ProvisionFailure::new(Step::Start, FailureCause::DaemonStart)
                .with_output("the provisioning task failed unexpectedly"),
        )
    });
    let (id, now) = (row.id.clone(), inner.now());
    match (outcome, op) {
        (Ok(()), Op::Stop) => {
            inner
                .db_best_effort(move |s| {
                    s.set_state(&id, &ProvisionState::Stopped, None, now)
                        .map(|_| ())
                })
                .await;
        }
        (Ok(()), Op::Remove) => {
            inner.minter.revoke_unused(&id).await;
            inner
                .db_best_effort(move |s| s.delete(&id).map(|_| ()))
                .await;
        }
        (Err(failure), _) => {
            let record = failure_record(&row, &failure, &[], began);
            let state = ProvisionState::Failed {
                failure: record.clone(),
            };
            inner
                .db_best_effort(move |s| s.set_state(&id, &state, Some(&record), now).map(|_| ()))
                .await;
        }
    }
}

/// Write down what the start reports, in order, until [`Update::Done`].
async fn forward(
    inner: Arc<Inner>,
    id: String,
    attempt: u64,
    started_at: u64,
    first: Step,
    mut updates: UnboundedReceiver<Update>,
) -> Progress {
    let mut progress = Progress::new(first);
    while let Some(update) = updates.recv().await {
        let now = inner.now();
        match update {
            Update::Done => break,
            Update::Event(ProvisionEvent::Entered(step)) => {
                progress.step = step;
                progress.percent = None;
                progress.steps.push(step);
            }
            Update::Event(ProvisionEvent::CopyPercent(percent)) => {
                if progress.percent == Some(percent) {
                    continue;
                }
                progress.percent = Some(percent);
            }
            Update::Event(ProvisionEvent::InstallLine(line)) => {
                progress.tail.push(line);
                let excess = progress.tail.len().saturating_sub(TAIL_LINES);
                progress.tail.drain(..excess);
                continue;
            }
            Update::Event(_) => continue,
            Update::Ledger(created) => progress.created = created,
        }
        let state = ProvisionState::Starting {
            step: progress.step,
            copy_percent: progress.percent,
            since: started_at,
        };
        let saved = progress.row(attempt, started_at, None);
        let id = id.clone();
        inner
            .db_best_effort(move |s| {
                s.set_state(&id, &state, None, now)?;
                s.save_attempt(&id, &saved)
            })
            .await;
    }
    progress
}

async fn run_start(
    inner: Arc<Inner>,
    provisioner: Arc<dyn Provisioner>,
    row: ProvisionedRow,
    started_at: u64,
    cancel: CancelToken,
) {
    let _slot = SlotGuard(Arc::clone(&inner), row.id.clone());
    let began = Instant::now();
    let (tx, rx) = unbounded_channel();
    let writer = tokio::spawn(forward(
        Arc::clone(&inner),
        row.id.clone(),
        row.attempt,
        started_at,
        first_step(row.kind),
        rx,
    ));
    let events_tx = tx.clone();
    let run = StartRun {
        daemon: row.clone(),
        cancel: cancel.clone(),
        events: Arc::new(move |event| {
            let _ = events_tx.send(Update::Event(event));
        }),
        minter: Arc::clone(&inner.minter),
        links: Arc::clone(&inner.links),
        ledger: Ledger::new(tx.clone()),
    };
    let result = caught(async { provisioner.start(run).await }).await;
    let _ = tx.send(Update::Done);
    let mut progress = writer
        .await
        .unwrap_or_else(|_| Progress::new(first_step(row.kind)));
    let result: Result<Started, ProvisionFailure> = result.unwrap_or_else(|| {
        Err(
            ProvisionFailure::new(progress.step, FailureCause::DaemonStart)
                .with_output("the provisioning task failed unexpectedly"),
        )
    });
    let (id, now) = (row.id.clone(), inner.now());
    match result {
        Ok(started) => {
            tracing::info!(daemon = %id, attempt = row.attempt, "provisioning: start finished ok");
            let saved = progress.row(row.attempt, started_at, Some((now, "ok")));
            inner
                .db_best_effort(move |s| {
                    s.save_attempt(&id, &saved)?;
                    if let Some(target) = &started.target_ref {
                        s.set_target_ref(&id, Some(target), now)?;
                    }
                    s.set_state(&id, &ProvisionState::Running, None, now)
                        .map(|_| ())
                })
                .await;
        }
        Err(failure) => {
            let cancelled = cancel.is_cancelled() || failure.cause == FailureCause::Cancelled;
            let mut leftovers = Vec::new();
            if !progress.created.is_empty() {
                let rolled = caught(provisioner.rollback(&row, &progress.created)).await;
                leftovers = match rolled {
                    Some(Ok(())) => Vec::new(),
                    Some(Err(left)) => left,
                    None => progress.created.iter().map(|c| c.name.clone()).collect(),
                };
                progress.created.retain(|c| leftovers.contains(&c.name));
            }
            inner.minter.revoke_unused(&id).await;
            let record = failure_record(&row, &failure, &leftovers, began);
            tracing::info!(
                daemon = %id, attempt = row.attempt, step = ?record.step, cause = %record.cause,
                reason = %record.reason, "provisioning: start failed"
            );
            let outcome = if cancelled { "cancelled" } else { "failed" };
            let saved = progress.row(row.attempt, started_at, Some((now, outcome)));
            let state = ProvisionState::Failed {
                failure: record.clone(),
            };
            inner
                .db_best_effort(move |s| {
                    s.save_attempt(&id, &saved)?;
                    s.set_desired(&id, Desired::Stopped, now)?;
                    s.set_state(&id, &state, Some(&record), now).map(|_| ())
                })
                .await;
        }
    }
}
