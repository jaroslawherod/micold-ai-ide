//! A scripted [`Provisioner`] and [`EnrollmentMinter`] for the supervisor's tests (#1957, T016).
//! Nothing here touches a target: a start emits the steps, records what it "created" in the
//! ledger and then does what its [`Behavior`] says.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use micold_core::access::redact::Secret;
use micold_core::fleet::provisioning::{
    FailureCause, FieldError, KindSettings, ProvisionEvent, ProvisionFailure, ProvisionKind, Step,
};
use tokio::sync::Semaphore;

use super::{
    Availability, CreatedResource, EnrollmentGrant, EnrollmentMinter, Leftovers, MintError,
    Prepared, Provisioner, StartRun, Started, TargetState,
};
use crate::fleet::provisioned_store::ProvisionedRow;

/// What a fake start does after it created its "pod".
#[derive(Clone)]
pub enum Behavior {
    /// Succeed.
    Succeed,
    /// Fail with this.
    Fail(ProvisionFailure),
    /// Panic.
    Panic,
    /// Wait for a permit of the semaphore, then succeed.
    Gate(Arc<Semaphore>),
    /// Wait for the cancel, then fail as cancelled.
    WaitForCancel,
    /// Wait for the cancel, then fail with this: the two came together.
    FailOnCancel(ProvisionFailure),
    /// Wait for the daemon's link, for half a second.
    AwaitLink,
}

/// A [`Provisioner`] that records what it was asked and does what it was told.
pub struct FakeProvisioner {
    kind: ProvisionKind,
    default: Mutex<Behavior>,
    per_daemon: Mutex<HashMap<String, Behavior>>,
    calls: Mutex<Vec<String>>,
    starts: AtomicUsize,
    rollbacks: Mutex<Vec<Vec<CreatedResource>>>,
    rollback_leaves: Mutex<Vec<String>>,
    target: Mutex<TargetState>,
    targets: Mutex<HashMap<String, TargetState>>,
    reinstate: Mutex<Option<Arc<Semaphore>>>,
    stop: Mutex<Option<Arc<Semaphore>>>,
    rollback: Mutex<Option<Arc<Semaphore>>>,
}

impl FakeProvisioner {
    /// A fake of `kind` whose starts succeed.
    pub fn new(kind: ProvisionKind) -> Arc<Self> {
        Arc::new(Self {
            kind,
            default: Mutex::new(Behavior::Succeed),
            per_daemon: Mutex::default(),
            calls: Mutex::default(),
            starts: AtomicUsize::new(0),
            rollbacks: Mutex::default(),
            rollback_leaves: Mutex::default(),
            target: Mutex::new(TargetState::Present),
            targets: Mutex::default(),
            reinstate: Mutex::default(),
            stop: Mutex::default(),
            rollback: Mutex::default(),
        })
    }

    /// What starts do unless a daemon has its own.
    pub fn default_behavior(&self, behavior: Behavior) {
        *self.default.lock().unwrap() = behavior;
    }

    /// What `daemon_id`'s starts do.
    pub fn behavior_for(&self, daemon_id: &str, behavior: Behavior) {
        self.per_daemon
            .lock()
            .unwrap()
            .insert(daemon_id.to_owned(), behavior);
    }

    /// What the target holds for every daemon from now on.
    pub fn target_is(&self, state: TargetState) {
        *self.target.lock().unwrap() = state;
    }

    /// What the target holds for `daemon_id` from now on.
    pub fn target_of(&self, daemon_id: &str, state: TargetState) {
        let mut targets = self.targets.lock().unwrap();
        targets.insert(daemon_id.to_owned(), state);
    }

    /// Each reinstatement from now on waits for a permit of `gate`.
    pub fn gate_reinstate(&self, gate: Arc<Semaphore>) {
        *self.reinstate.lock().unwrap() = Some(gate);
    }

    /// Each stop from now on waits for a permit of `gate`.
    pub fn gate_stop(&self, gate: Arc<Semaphore>) {
        *self.stop.lock().unwrap() = Some(gate);
    }

    /// Each rollback from now on waits for a permit of `gate`.
    pub fn gate_rollback(&self, gate: Arc<Semaphore>) {
        *self.rollback.lock().unwrap() = Some(gate);
    }

    /// Resources a rollback cannot delete.
    pub fn rollback_leaves(&self, names: Vec<String>) {
        *self.rollback_leaves.lock().unwrap() = names;
    }

    /// The calls so far, `<verb> <daemon id>`.
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    /// How many starts ran.
    pub fn start_count(&self) -> usize {
        self.starts.load(Ordering::SeqCst)
    }

    /// What each rollback was asked to delete.
    pub fn rollbacks(&self) -> Vec<Vec<CreatedResource>> {
        self.rollbacks.lock().unwrap().clone()
    }

    fn note(&self, verb: &str, daemon: &ProvisionedRow) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("{verb} {}", daemon.id));
    }
}

fn failed(step: Step) -> ProvisionFailure {
    ProvisionFailure::new(step, FailureCause::Cancelled)
}

impl Provisioner for FakeProvisioner {
    fn kind(&self) -> ProvisionKind {
        self.kind
    }

    fn availability(&self) -> Availability {
        Availability::Offered
    }

    fn validate(&self, _settings: &KindSettings) -> Result<(), Vec<FieldError>> {
        Ok(())
    }

    fn create<'a>(
        &'a self,
        daemon: &'a ProvisionedRow,
    ) -> BoxFuture<'a, Result<Prepared, ProvisionFailure>> {
        Box::pin(async move {
            self.note("create", daemon);
            Ok(Prepared::default())
        })
    }

    fn start(&self, run: StartRun) -> BoxFuture<'_, Result<Started, ProvisionFailure>> {
        Box::pin(async move {
            // Counted before it is noted: a test that saw the note reads the count with it.
            self.starts.fetch_add(1, Ordering::SeqCst);
            self.note("start", &run.daemon);
            let id = run.daemon.id.clone();
            let behavior = self
                .per_daemon
                .lock()
                .unwrap()
                .get(&id)
                .cloned()
                .unwrap_or_else(|| self.default.lock().unwrap().clone());
            (run.events)(ProvisionEvent::Entered(Step::CreatePod));
            run.ledger.record("pod", &format!("pod-{id}"));
            match behavior {
                Behavior::Succeed => {}
                Behavior::Fail(failure) => return Err(failure),
                Behavior::Panic => panic!("the fake start panics"),
                Behavior::Gate(gate) => {
                    let _permit = gate.acquire().await;
                }
                Behavior::WaitForCancel => {
                    run.cancel.cancelled().await;
                    return Err(failed(Step::CreatePod));
                }
                Behavior::FailOnCancel(failure) => {
                    run.cancel.cancelled().await;
                    return Err(failure);
                }
                Behavior::AwaitLink => {
                    let bound = std::time::Duration::from_millis(500);
                    run.links.expect(&id).wait(bound, &run.cancel).await?;
                }
            }
            Ok(Started {
                target_ref: Some(format!("pod-{id}")),
            })
        })
    }

    fn stop<'a>(
        &'a self,
        daemon: &'a ProvisionedRow,
    ) -> BoxFuture<'a, Result<(), ProvisionFailure>> {
        let gate = self.stop.lock().unwrap().clone();
        Box::pin(async move {
            self.note("stop", daemon);
            if let Some(gate) = gate {
                gate.acquire()
                    .await
                    .map_err(|_| failed(Step::CreatePod))?
                    .forget();
            }
            Ok(())
        })
    }

    fn remove<'a>(
        &'a self,
        daemon: &'a ProvisionedRow,
    ) -> BoxFuture<'a, Result<Leftovers, ProvisionFailure>> {
        Box::pin(async move {
            self.note("remove", daemon);
            Ok(Leftovers::default())
        })
    }

    fn reinstate<'a>(&'a self, _daemon: &'a ProvisionedRow) -> BoxFuture<'a, Result<bool, String>> {
        let gate = self.reinstate.lock().unwrap().clone();
        Box::pin(async move {
            if let Some(gate) = gate {
                gate.acquire().await.map_err(|e| e.to_string())?.forget();
            }
            Ok(false)
        })
    }

    fn state<'a>(&'a self, daemon: &'a ProvisionedRow) -> BoxFuture<'a, TargetState> {
        Box::pin(async move {
            self.note("state", daemon);
            let own = self.targets.lock().unwrap().get(&daemon.id).copied();
            own.unwrap_or(*self.target.lock().unwrap())
        })
    }

    fn rollback<'a>(
        &'a self,
        daemon: &'a ProvisionedRow,
        created: &'a [CreatedResource],
    ) -> BoxFuture<'a, Result<(), Vec<String>>> {
        let gate = self.rollback.lock().unwrap().clone();
        Box::pin(async move {
            self.note("rollback", daemon);
            self.rollbacks.lock().unwrap().push(created.to_vec());
            if let Some(gate) = gate {
                gate.acquire().await.expect("an open gate").forget();
            }
            let leaves = self.rollback_leaves.lock().unwrap().clone();
            if leaves.is_empty() {
                Ok(())
            } else {
                Err(leaves)
            }
        })
    }
}

/// An [`EnrollmentMinter`] that mints a fixed fake token and records the revocations.
#[derive(Default)]
pub struct FakeMinter {
    revoked: Mutex<Vec<String>>,
    enrolled: Mutex<Vec<String>>,
    unreadable: std::sync::atomic::AtomicBool,
    expired: std::sync::atomic::AtomicBool,
    revoke: Mutex<Option<Arc<Semaphore>>>,
}

impl FakeMinter {
    /// A minter with nothing revoked.
    pub fn new() -> Arc<Self> {
        Arc::default()
    }

    /// The daemons whose unused token was revoked, in order.
    pub fn revoked(&self) -> Vec<String> {
        self.revoked.lock().unwrap().clone()
    }

    /// `daemon_id` has enrolled: a further mint for it is refused [`MintError::Enrolled`].
    pub fn has_enrolled(&self, daemon_id: &str) {
        self.enrolled.lock().unwrap().push(daemon_id.to_owned());
    }

    /// The store of the enrollments cannot be read (#2968).
    pub fn unreadable(&self) {
        self.unreadable
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// Each revocation from now on waits for a permit of `gate`.
    pub fn gate_revoke(&self, gate: Arc<Semaphore>) {
        *self.revoke.lock().unwrap() = Some(gate);
    }

    /// Every daemon's certificate has expired (#3064).
    pub fn all_expired(&self) {
        self.expired
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

impl EnrollmentMinter for FakeMinter {
    fn mint<'a>(&'a self, daemon_id: &'a str) -> BoxFuture<'a, Result<EnrollmentGrant, MintError>> {
        Box::pin(async move {
            if self.enrolled.lock().unwrap().iter().any(|d| d == daemon_id) {
                return Err(MintError::Enrolled);
            }
            Ok(EnrollmentGrant {
                url: "https://orchestrator.test".into(),
                enroll_url: "https://orchestrator.test/v1/enroll".into(),
                ca_sha256: "00".repeat(32),
                token: Secret::new("mce_fake".into()),
            })
        })
    }

    fn revoke_unused<'a>(&'a self, daemon_id: &'a str) -> BoxFuture<'a, ()> {
        let gate = self.revoke.lock().unwrap().clone();
        Box::pin(async move {
            if let Some(gate) = gate {
                let _ = gate.acquire().await.map(|permit| permit.forget());
            }
            self.revoked.lock().unwrap().push(daemon_id.to_owned());
        })
    }

    fn enrolled<'a>(&'a self, daemon_id: &'a str) -> BoxFuture<'a, bool> {
        let enrolled = self.enrolled.lock().unwrap().iter().any(|d| d == daemon_id);
        // One that cannot be told may have enrolled, as the real one says.
        let unreadable = self.unreadable.load(std::sync::atomic::Ordering::Relaxed);
        Box::pin(async move { enrolled || unreadable })
    }

    fn expired<'a>(&'a self, _: &'a str) -> BoxFuture<'a, bool> {
        let expired = self.expired.load(std::sync::atomic::Ordering::Relaxed);
        Box::pin(async move { expired })
    }
}

/// A [`DaemonProbe`] that answers what the test set.
#[derive(Default)]
pub struct FakeProbe {
    sessions: Mutex<HashMap<String, Option<Vec<String>>>>,
    on_drain: Mutex<Option<OnDrain>>,
    on_end: Mutex<Option<OnDrain>>,
}

type OnDrain = Box<dyn Fn(&str) + Send>;

impl FakeProbe {
    /// What happens when a daemon is drained.
    pub fn on_drain(&self, then: impl Fn(&str) + Send + 'static) {
        *self.on_drain.lock().unwrap_or_else(|p| p.into_inner()) = Some(Box::new(then));
    }

    /// What happens when a daemon's sessions are ended.
    pub fn on_end(&self, then: impl Fn(&str) + Send + 'static) {
        *self.on_end.lock().unwrap_or_else(|p| p.into_inner()) = Some(Box::new(then));
    }

    /// A probe where no daemon runs a session.
    pub fn new() -> Arc<Self> {
        Arc::default()
    }

    /// `daemon` runs `sessions`; `None` means it cannot be told.
    pub fn set(&self, daemon: &str, sessions: Option<Vec<&str>>) {
        let sessions = sessions.map(|s| s.into_iter().map(str::to_owned).collect());
        self.sessions
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(daemon.to_owned(), sessions);
    }
}

impl super::DaemonProbe for FakeProbe {
    fn end_sessions<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, ()> {
        if let Some(then) = &*self.on_end.lock().unwrap_or_else(|p| p.into_inner()) {
            then(daemon);
        }
        Box::pin(async {})
    }

    fn drain_token_use<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, ()> {
        if let Some(then) = &*self.on_drain.lock().unwrap_or_else(|p| p.into_inner()) {
            then(daemon);
        }
        Box::pin(async {})
    }

    fn sessions<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, Option<Vec<String>>> {
        let answer = self
            .sessions
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(daemon)
            .cloned()
            .unwrap_or_else(|| Some(Vec::new()));
        Box::pin(async move { answer })
    }
}
