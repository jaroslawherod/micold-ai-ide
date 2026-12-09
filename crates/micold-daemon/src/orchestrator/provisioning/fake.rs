//! A scripted [`Provisioner`] and [`EnrollmentMinter`] for the supervisor's tests (#1957, T016).
//! Nothing here touches a target: a start emits the steps, records what it "created" in the
//! ledger and then does what its [`Behavior`] says.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use micold_core::orchestrator::provisioning::{FieldError, KindSettings, ProvisionKind};
use micold_core::orchestrator::redact::Secret;
use micold_core::provision::failure::{FailureCause, ProvisionFailure, Step};
use micold_core::provision::ProvisionEvent;
use tokio::sync::Semaphore;

use super::{
    Availability, CreatedResource, EnrollmentGrant, EnrollmentMinter, Leftovers, MintError,
    Prepared, Provisioner, StartRun, Started, TargetState,
};
use crate::orchestrator::db::provisioned::ProvisionedRow;

/// What a fake start does after it created its "container".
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
}

/// A [`Provisioner`] that records what it was asked and does what it was told.
pub struct FakeProvisioner {
    kind: ProvisionKind,
    default: Mutex<Behavior>,
    per_daemon: Mutex<HashMap<String, Behavior>>,
    install_lines: Mutex<Vec<String>>,
    calls: Mutex<Vec<String>>,
    starts: AtomicUsize,
    rollbacks: Mutex<Vec<Vec<CreatedResource>>>,
    rollback_leaves: Mutex<Vec<String>>,
}

impl FakeProvisioner {
    /// A fake of `kind` whose starts succeed.
    pub fn new(kind: ProvisionKind) -> Arc<Self> {
        Arc::new(Self {
            kind,
            default: Mutex::new(Behavior::Succeed),
            per_daemon: Mutex::default(),
            install_lines: Mutex::default(),
            calls: Mutex::default(),
            starts: AtomicUsize::new(0),
            rollbacks: Mutex::default(),
            rollback_leaves: Mutex::default(),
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

    /// Installer output lines every start reports.
    pub fn install_lines(&self, lines: Vec<String>) {
        *self.install_lines.lock().unwrap() = lines;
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
            self.note("start", &run.daemon);
            self.starts.fetch_add(1, Ordering::SeqCst);
            let id = run.daemon.id.clone();
            let behavior = self
                .per_daemon
                .lock()
                .unwrap()
                .get(&id)
                .cloned()
                .unwrap_or_else(|| self.default.lock().unwrap().clone());
            (run.events)(ProvisionEvent::Entered(Step::Acquire));
            (run.events)(ProvisionEvent::Entered(Step::CreateContainer));
            for line in self.install_lines.lock().unwrap().iter() {
                (run.events)(ProvisionEvent::InstallLine(line.clone()));
            }
            run.ledger.record("container", &format!("ctr-{id}"));
            match behavior {
                Behavior::Succeed => {}
                Behavior::Fail(failure) => return Err(failure),
                Behavior::Panic => panic!("the fake start panics"),
                Behavior::Gate(gate) => {
                    let _permit = gate.acquire().await;
                }
                Behavior::WaitForCancel => {
                    run.cancel.cancelled().await;
                    return Err(failed(Step::CreateContainer));
                }
            }
            Ok(Started {
                target_ref: Some(format!("ctr-{id}")),
            })
        })
    }

    fn stop<'a>(
        &'a self,
        daemon: &'a ProvisionedRow,
    ) -> BoxFuture<'a, Result<(), ProvisionFailure>> {
        Box::pin(async move {
            self.note("stop", daemon);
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

    fn state<'a>(&'a self, daemon: &'a ProvisionedRow) -> BoxFuture<'a, TargetState> {
        Box::pin(async move {
            self.note("state", daemon);
            TargetState::Present
        })
    }

    fn rollback<'a>(
        &'a self,
        daemon: &'a ProvisionedRow,
        created: &'a [CreatedResource],
    ) -> BoxFuture<'a, Result<(), Vec<String>>> {
        Box::pin(async move {
            self.note("rollback", daemon);
            self.rollbacks.lock().unwrap().push(created.to_vec());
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
}

impl EnrollmentMinter for FakeMinter {
    fn mint<'a>(
        &'a self,
        _daemon_id: &'a str,
    ) -> BoxFuture<'a, Result<EnrollmentGrant, MintError>> {
        Box::pin(async {
            Ok(EnrollmentGrant {
                url: "https://orchestrator.test".into(),
                enroll_url: "https://orchestrator.test/v1/enroll".into(),
                ca_sha256: "00".repeat(32),
                token: Secret::new("mce_fake".into()),
            })
        })
    }

    fn revoke_unused<'a>(&'a self, daemon_id: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.revoked.lock().unwrap().push(daemon_id.to_owned());
        })
    }
}
