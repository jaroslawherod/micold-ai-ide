//! Daemon provisioning in the orchestrator (#1957, contracts/provisioner.md): the `Provisioner`
//! trait, the `Supervisor` and one file per kind (the pod kind lands with M3). The pure types are in
//! `micold_core::fleet::provisioning`.

pub mod audit;
pub mod cluster;
pub mod cluster_rest;
pub mod crd;
pub mod fake;
pub mod fake_cluster;
pub mod fake_instances;
pub mod link_outcome;
pub mod pod;
pub mod service;
mod supervisor;
pub mod worker_settings;

use futures_util::future::BoxFuture;
use micold_core::fleet::provisioning::{
    EventSink, FieldError, KindSettings, ProvisionFailure, ProvisionKind,
};
use micold_core::platform::cancel::CancelToken;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::UnboundedSender;

use crate::fleet::provisioned_store::{MadeFor, ProvisionedRow};

pub use fake::{Behavior, FakeMinter, FakeProbe, FakeProvisioner};
pub use link_outcome::{
    EnrollmentGrant, EnrollmentMinter, LinkOutcome, LinkOutcomeSink, MintError, ServiceMinter,
};
pub use service::{CoordinatorOwners, CoordinatorTemplate, ProvisioningService};
pub use supervisor::{Clock, Refusal, Supervisor};

/// What the id of every provisioned daemon starts with, whoever it was made for: one with it and
/// without a row in `provisioned_daemons` is gone for good.
pub const PROVISIONED_ID_PREFIX: &str = "prov-";

/// The id of a daemon about to be added.
pub(crate) fn new_id() -> String {
    format!("{PROVISIONED_ID_PREFIX}{}", uuid::Uuid::new_v4().simple())
}

/// Asks a daemon which sessions it runs (stop confirmation, replace, FR-006, FR-007a).
pub trait DaemonProbe: Send + Sync {
    /// The ids of the sessions `daemon` runs; `None` when that cannot be told.
    fn sessions<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, Option<Vec<String>>>;

    /// The ids of the sessions `daemon` runs or is about to, without the ended ones (idle,
    /// failed, interrupted): the watch of a coordinator's session (#2460 FR-009). By default
    /// the same as [`DaemonProbe::sessions`].
    fn live_sessions<'a>(&'a self, daemon: &'a str) -> BoxFuture<'a, Option<Vec<String>>> {
        self.sessions(daemon)
    }

    /// Stop what `daemon` runs, before it is drained: an open turn hands over nothing.
    fn end_sessions<'a>(&'a self, _daemon: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }

    /// Have `daemon` hand over its token use, before it is deleted (#3141 FR-003).
    fn drain_token_use<'a>(&'a self, _daemon: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }
}

/// The probe of a deployment that cannot ask: no daemon is known to run a session.
pub struct NoProbe;

impl DaemonProbe for NoProbe {
    fn sessions<'a>(&'a self, _daemon: &'a str) -> BoxFuture<'a, Option<Vec<String>>> {
        Box::pin(async { Some(Vec::new()) })
    }
}

/// Whether a kind is offered on this orchestrator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Availability {
    /// The kind can be used.
    Offered,
    /// It cannot, and why (shown to the owner).
    Unavailable(String),
}

/// What a target holds for a daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetState {
    /// It exists.
    Present,
    /// It does not.
    Absent,
    /// It exists, on a volume that holds no identity: its daemon can never link (BUG-2829).
    Emptied,
    /// It could not be told.
    Unknown,
}

/// What `create` allocated before the first start.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Prepared {
    /// What identifies it on the target, when there is such a thing.
    pub target_ref: Option<String>,
}

/// What a start left running.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Started {
    /// The pod name; stored as the row's `target_ref`.
    pub target_ref: Option<String>,
}

/// What stays on the target after a remove that could not take everything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leftovers(pub Vec<String>);

/// One thing a start attempt created on the target, so a rollback removes exactly that.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatedResource {
    /// What it is (`pod`, `pvc`, `secret`).
    pub kind: String,
    /// Its name or id on the target.
    pub name: String,
}

/// Where a start attempt records what it creates. Each record is persisted with the attempt, so a
/// crash leaves the ledger for the next start of the orchestrator.
#[derive(Clone)]
pub struct Ledger {
    created: Arc<Mutex<Vec<CreatedResource>>>,
    persist: UnboundedSender<supervisor::Update>,
}

impl Ledger {
    fn new(persist: UnboundedSender<supervisor::Update>) -> Self {
        Self {
            created: Arc::default(),
            persist,
        }
    }

    /// A ledger whose records are kept in memory only (a backend's own tests).
    pub fn detached() -> Self {
        let (persist, _) = tokio::sync::mpsc::unbounded_channel();
        Self::new(persist)
    }

    /// This attempt created `kind` `name`.
    pub fn record(&self, kind: &str, name: &str) {
        let mut created = self.created.lock().unwrap_or_else(|p| p.into_inner());
        created.push(CreatedResource {
            kind: kind.to_owned(),
            name: name.to_owned(),
        });
        let _ = self
            .persist
            .send(supervisor::Update::Ledger(created.clone()));
    }

    /// What has been recorded so far.
    pub fn snapshot(&self) -> Vec<CreatedResource> {
        self.created
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }
}

/// How long a start waits for room in the cluster (#2915 research R5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomPolicy {
    /// As long as a daemon may take to enrol; then the start ends with no failed attempt.
    Bounded,
    /// Until there is room.
    Forever,
    /// Within the one bound of enrolling.
    WithinEnrol,
}

impl RoomPolicy {
    /// The policy of a daemon made for `made_for`.
    pub fn of(made_for: &MadeFor) -> Self {
        match made_for {
            MadeFor::Owner => Self::WithinEnrol,
            MadeFor::Coordinator => Self::Forever,
            MadeFor::Worker { .. } => Self::Bounded,
        }
    }
}

/// Everything a start gets (contracts/provisioner.md).
pub struct StartRun {
    /// How long it waits for room.
    pub room: RoomPolicy,
    /// The daemon to start.
    pub daemon: ProvisionedRow,
    /// Set when the owner cancels.
    pub cancel: CancelToken,
    /// Progress: the `Supervisor` stores it on the row.
    pub events: EventSink,
    /// Mints the enrollment token, at `StartLinked`.
    pub minter: Arc<dyn EnrollmentMinter>,
    /// Tells when the daemon linked (`AwaitLink`).
    pub links: Arc<LinkOutcomeSink>,
    /// What this attempt created.
    pub ledger: Ledger,
    /// The orchestrator starts it by itself (#3074 FR-027): nothing is undone here, however the
    /// start ends, and a daemon that is only slow is waited for longer.
    pub by_itself: bool,
}

/// One kind of target the orchestrator can provision a daemon on (FR-001). The `Supervisor` is the
/// only caller; it is the only place that writes state, audit and progress.
pub trait Provisioner: Send + Sync {
    /// The kind this serves.
    fn kind(&self) -> ProvisionKind;
    /// Whether the kind is offered here.
    fn availability(&self) -> Availability;
    /// Check `settings` for this kind.
    fn validate(&self, settings: &KindSettings) -> Result<(), Vec<FieldError>>;
    /// Allocate what exists before the first start.
    fn create<'a>(
        &'a self,
        daemon: &'a ProvisionedRow,
    ) -> BoxFuture<'a, Result<Prepared, ProvisionFailure>>;
    /// Run the start sequence on the target.
    fn start(&self, run: StartRun) -> BoxFuture<'_, Result<Started, ProvisionFailure>>;
    /// Stop the daemon, keeping what a later start reuses.
    fn stop<'a>(
        &'a self,
        daemon: &'a ProvisionedRow,
    ) -> BoxFuture<'a, Result<(), ProvisionFailure>>;
    /// Remove the daemon from the target.
    fn remove<'a>(
        &'a self,
        daemon: &'a ProvisionedRow,
    ) -> BoxFuture<'a, Result<Leftovers, ProvisionFailure>>;
    /// What a remove deletes, named for the owner's confirmation (FR-006). Also what is reported
    /// as left behind when the target cannot be reached (FR-021).
    fn will_delete(&self, _daemon: &ProvisionedRow) -> Vec<String> {
        Vec::new()
    }
    /// Make the target of `daemon`, recorded running, again when it is not there (BUG-2829: a new
    /// cluster); one that is there is left as it is. Whether it was made; `Err` when the target
    /// could not be asked.
    fn reinstate<'a>(&'a self, _daemon: &'a ProvisionedRow) -> BoxFuture<'a, Result<bool, String>> {
        Box::pin(async { Ok(false) })
    }
    /// Whether a template change is replacing what runs `daemon`, on the same volume (#2820);
    /// `None` when the target cannot be asked. A target with no templates never does.
    fn rolling<'a>(&'a self, _daemon: &'a ProvisionedRow) -> BoxFuture<'a, Option<bool>> {
        Box::pin(async { Some(false) })
    }
    /// What the target holds now.
    fn state<'a>(&'a self, daemon: &'a ProvisionedRow) -> BoxFuture<'a, TargetState>;
    /// Whether `daemon` may be running there: not when nothing is there, or when it is being taken
    /// down, so that its daemon may dial once more. `true` when the target does not say.
    fn may_run<'a>(&'a self, daemon: &'a ProvisionedRow) -> BoxFuture<'a, bool> {
        Box::pin(async move { self.state(daemon).await != TargetState::Absent })
    }
    /// Delete what a failed or cancelled attempt created. The names that could not be deleted are
    /// the error.
    fn rollback<'a>(
        &'a self,
        daemon: &'a ProvisionedRow,
        created: &'a [CreatedResource],
    ) -> BoxFuture<'a, Result<(), Vec<String>>>;
}
