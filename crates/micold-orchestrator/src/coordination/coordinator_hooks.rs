//! The adapter between M12a's coordinators and the start of their dedicated pods (#2460 M2,
//! research R1, plan *Design* 4): [`CoordinatorHooks`] is the one call `create_coordinator` makes
//! after its commit, and [`DedicatedPods`] is its implementation over the orchestrator's stores,
//! the provisioning service and the link directory, driving [`coordinator_pods::run`] through
//! [`PodPorts`]. [`Owners`] tells the provisioning service which daemon is a coordinator's
//! (FR-015). Everything here holds the token service and the directory weakly: the token
//! service holds the hooks.

use std::collections::HashSet;
use std::future::Future;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use futures_util::future::BoxFuture;
use micold_core::access::enroll::EnrollmentService;
use micold_core::coordination::briefing::{AreaFate, Briefing};
use micold_core::coordination::coordinator::CoordinatorRecord;
use micold_core::coordination::coordinator_pod::{
    Bounds, BriefingKind, InstanceSeen, PodCause, PodRecord, PodState, SessionAnswer, StartFailure,
    TemplateSeen,
};
use micold_core::coordination::unit::CoordinatorId;
use micold_core::coordination::unit::{StoredUnit, UnitRecord, UnitState};
use micold_core::fleet::daemon_instance::spec::{settings_for, Role as InstanceRole};
use micold_core::fleet::provisioning::{KindSettings, ProvisionKind, ProvisionState};
use micold_core::fleet::store::CoordinatorStore as _;
use micold_core::fleet::store::UnitStore as _;
use micold_core::platform::client_api::messages::{DaemonStatus, ProvisionedCoordinator};
use micold_core::platform::protocol::messages::{ClientMsg, OperationResult};
use micold_core::trackers::github_url::RepoIdentity;
use micold_core::workspaces::project_identity::ProjectIdentity;
use tokio_util::sync::{CancellationToken, DropGuard};

use super::coordinator_pods::{self, Answered, InsertFailure, PodPorts, SessionStart};
use super::coordinator_runtime;
use crate::coordination::coordinator_runtime_store::BackupRow;
use crate::fleet::directory::{ApiError, LinkDirectory};
use crate::fleet::provisioned_store::{Desired, Insert, ProvisionedRow};
use crate::fleet::provisioning::crd::read_template;
use crate::fleet::provisioning::{
    CoordinatorOwners, CoordinatorTemplate as Template, ProvisioningService, Refusal, TargetState,
};
use crate::platform::config::OnUnlinked;
use crate::trackers::tokens::TokenService;

/// How often a starting coordinator is looked at.
pub const POLL: Duration = Duration::from_secs(2);

/// What the coordinator store tells the runtime (research R1).
pub trait CoordinatorHooks: Send + Sync {
    /// `create_coordinator` committed `coordinator`; called on the store's blocking thread.
    fn created(&self, coordinator: &str);
    /// `start_coordinator` began a new series for `coordinator`: drive it.
    fn restarted(&self, coordinator: &str);
    /// `remove_coordinator` wrote `removing`: release the dedicated instance `instance` (FR-007),
    /// cancelling a start in flight. Whether its row is gone; `false` leaves the removal for the
    /// next try.
    fn release<'a>(&'a self, instance: &'a str) -> BoxFuture<'a, bool>;
}

/// How many times a release asks again while a start task's start is still being taken.
const RELEASE_TRIES: u32 = 20;

/// Remove a provisioned row with `remove` (which cancels a start in flight on it first), asking
/// again while it is busy, at most [`RELEASE_TRIES`] times: whether the row is gone (review A M3
/// F3, F4). A row already gone is gone.
async fn released<F, Fut>(id: &str, mut remove: F) -> bool
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<Vec<String>, Refusal>>,
{
    for _ in 0..RELEASE_TRIES {
        match remove().await {
            Ok(left) => {
                if !left.is_empty() {
                    tracing::warn!(id, ?left, "coordinator pod released: left on the cluster");
                }
                return true;
            }
            Err(Refusal::Unknown) => return true,
            Err(refusal) => {
                tracing::info!(
                    id,
                    ?refusal,
                    "coordinator pod release: the instance is busy"
                );
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
    tracing::warn!(id, "coordinator pod: the instance could not be removed");
    false
}

/// The coordinators that have a start task now: one task each (review A M3 F2), whoever asks
/// for it (boot, `create_coordinator`, `start_coordinator`).
#[derive(Default)]
struct Driven(Mutex<HashSet<String>>);

impl Driven {
    /// Take `coordinator` for a new task: `false` when one has it.
    fn claim(&self, coordinator: &str) -> bool {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(coordinator.to_owned())
    }

    /// The task of `coordinator` ended.
    fn release(&self, coordinator: &str) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(coordinator);
    }
}

/// Dedicated pods for created coordinators, from the template `template` (FR-001, FR-003).
pub struct DedicatedPods {
    ports: Arc<Ports>,
    driven: Arc<Driven>,
    runtime: tokio::runtime::Handle,
    bounds: Bounds,
    poll: Duration,
    /// Cancelled when the orchestrator stops serving: its coordinators' tasks end with it (#2835).
    stopped: CancellationToken,
}

impl DedicatedPods {
    /// The hooks of `tokens`, starting pods through `provisioning` from its coordinator template;
    /// installed in `tokens` and, as the owner lookup, in `provisioning`. Nothing is installed
    /// when the backend makes no dedicated pods (US1.4). Call it inside the runtime. The
    /// coordinators' tasks end when the guard returned is dropped.
    pub fn install(
        tokens: &Arc<TokenService>,
        directory: Weak<dyn LinkDirectory>,
        provisioning: &Arc<ProvisioningService>,
        enrollment: Option<&Arc<EnrollmentService>>,
        poll: Duration,
    ) -> Option<DropGuard> {
        let template = provisioning.coordinator_template()?;
        let bounds = Bounds {
            relink: i64::try_from(template.relink_secs).unwrap_or(i64::MAX),
            keep_unlinked: template.on_unlinked == OnUnlinked::Keep,
            ..Bounds::default()
        };
        let ports = Arc::new(Ports {
            tokens: Arc::downgrade(tokens),
            directory,
            provisioning: Arc::downgrade(provisioning),
            enrollment: enrollment.map(Arc::downgrade),
            template,
        });
        let hooks = Arc::new(Self {
            ports,
            driven: Arc::default(),
            runtime: tokio::runtime::Handle::current(),
            bounds,
            poll,
            stopped: CancellationToken::new(),
        });
        let guard = hooks.stopped.clone().drop_guard();
        tokens.set_coordinator_hooks(Arc::clone(&hooks) as Arc<dyn CoordinatorHooks>);
        hooks.reconcile_on_start(Arc::clone(tokens));
        provisioning.set_owners(Arc::new(Owners {
            tokens: Arc::downgrade(tokens),
        }));
        Some(guard)
    }

    /// FR-014: every dedicated coordinator found starting, recovering or running when this
    /// orchestrator starts gets its task back; its instance is taken over by the task's first
    /// look (an interrupted start of the same row is started again, uncounted).
    fn reconcile_on_start(self: &Arc<Self>, tokens: Arc<TokenService>) {
        let hooks = Arc::clone(self);
        let bounds = self.bounds;
        self.runtime.spawn(async move {
            let rows = tokio::task::spawn_blocking(move || {
                let rows = tokens.coordinator_runtime.dedicated_live()?;
                // The relink bound counts only time this orchestrator watched (review A2 M3 F4):
                // a link last seen down before the restart gets the whole bound again. Only that
                // column is written (review A3 F1), and a failed clear leaves the others driven.
                // Where unlinked daemons are kept the clock stays: it tells a session that ended with
                // its daemon's restart from any other, and no bound runs on it (BUG-2829).
                for row in rows.iter().filter(|row| row.unlinked_since.is_some()) {
                    if !coordinator_pods::resets_relink_clock(&bounds, row.state) {
                        continue;
                    }
                    let store = &tokens.coordinator_runtime;
                    if let Err(error) = store.clear_unlinked_since(&row.coordinator, row.state) {
                        tracing::warn!(
                            %error,
                            coordinator = %row.coordinator,
                            "coordinator pods: the relink clock was not reset on start"
                        );
                    }
                }
                Ok::<_, micold_core::fleet::store::StoreError>(rows)
            })
            .await;
            let rows = match rows {
                Ok(Ok(rows)) => rows,
                Ok(Err(error)) => {
                    tracing::warn!(%error, "coordinator pods: the records were not read on start");
                    return;
                }
                Err(_) => return,
            };
            for row in rows {
                if coordinator_pods::watched(row.state) {
                    hooks.drive(&row.coordinator);
                } else if row.state == PodState::Removing {
                    hooks.finish_removal(row.coordinator);
                }
            }
        });
    }

    /// A removal the last orchestrator did not finish is done again (FR-014, T030).
    fn finish_removal(&self, coordinator: String) {
        let (Ok(tokens), Ok(directory)) = (self.ports.tokens(), self.ports.directory()) else {
            return;
        };
        self.runtime.spawn(async move {
            let actor = "orchestrator".to_owned();
            let finished =
                coordinator_runtime::remove(&*directory, tokens, actor, coordinator.clone()).await;
            if let Err(error) = finished {
                tracing::warn!(coordinator, error = %error.message, "coordinator removal not finished");
            }
        });
    }

    /// Start `coordinator`'s task unless it has one (review A M3 F2: the boot's reconcile and a
    /// create or restart in the same moment make one task, not two). A task that ends while it
    /// is asked for again goes on, so the ask is not lost.
    fn drive(&self, coordinator: &str) {
        if !self.driven.claim(coordinator) {
            return;
        }
        let (ports, driven, coordinator, bounds, poll) = (
            Arc::clone(&self.ports),
            Arc::clone(&self.driven),
            coordinator.to_owned(),
            self.bounds,
            self.poll,
        );
        let driving = async move {
            loop {
                coordinator_pods::run(&*ports, &coordinator, &bounds, poll).await;
                driven.release(&coordinator);
                // A row not read now is looked at again by the next task (review A2 M3 F3).
                let again = match ports.load(&coordinator).await {
                    Ok(Some(record)) => coordinator_pods::watched(record.state),
                    Ok(None) => false,
                    Err(_) => true,
                };
                if !again || !driven.claim(&coordinator) {
                    return;
                }
            }
        };
        let stopped = self.stopped.clone();
        self.runtime
            .spawn(async move { stopped.run_until_cancelled_owned(driving).await });
    }
}

impl CoordinatorHooks for DedicatedPods {
    fn created(&self, coordinator: &str) {
        let Some(tokens) = self.ports.tokens.upgrade() else {
            return;
        };
        let record = PodRecord::dedicated(coordinator, tokens.now());
        if let Err(error) = tokens.coordinator_runtime.put(&record) {
            tracing::warn!(coordinator, %error, "coordinator pod: the runtime row was not written");
            return;
        }
        self.drive(coordinator);
    }

    fn restarted(&self, coordinator: &str) {
        self.drive(coordinator);
    }

    fn release<'a>(&'a self, instance: &'a str) -> BoxFuture<'a, bool> {
        Box::pin(self.ports.release_row(instance))
    }
}

/// A coordinator's area backup on its way to a daemon (#2460 M5, contracts/link-protocol.md
/// *Milestone 5*).
#[derive(Debug, Clone)]
pub struct AreaRestore {
    /// The coordinator's id.
    pub coordinator: String,
    /// Its name, labelling the restored area's project.
    pub name: String,
    /// The backup's `state` commit.
    pub head: String,
    /// The backup's bundle.
    pub bundle: Vec<u8>,
}

impl AreaRestore {
    /// The `CoordinatorAreaRestore` requests carrying the bundle as `req`, in order, in parts of
    /// at most `part` bytes (an empty bundle is one empty part).
    #[must_use]
    pub fn into_messages(self, req: u64, part: usize) -> Vec<ClientMsg> {
        let part = part.max(1);
        let size = self.bundle.len() as u64;
        let mut chunks: Vec<&[u8]> = self.bundle.chunks(part).collect();
        if chunks.is_empty() {
            chunks.push(&[]);
        }
        chunks
            .into_iter()
            .enumerate()
            .map(|(i, chunk)| ClientMsg::CoordinatorAreaRestore {
                req,
                coordinator: self.coordinator.clone(),
                name: self.name.clone(),
                head: self.head.clone(),
                size,
                offset: (i * part) as u64,
                bundle: chunk.to_vec(),
            })
            .collect()
    }
}

/// What the restore before a session start came to (#2460 M5, plan *Design* 8).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Restoring {
    /// No backup is stored: nothing was sent.
    NoBackup,
    /// The daemon could not verify the bundle, or takes no restore: the area is new (FR-024).
    Unusable,
    /// The daemon answered; `backup` is the backup's head.
    Answered {
        restored: bool,
        head: String,
        backup: String,
    },
    /// No answer came (the deadline passed, the conversation failed): the session start decides.
    NoAnswer { backup: String },
}

impl Restoring {
    /// The outcome of sending the backup whose head is `backup`.
    fn of(backup: String, answer: Result<OperationResult, ApiError>) -> Self {
        match answer {
            Ok(OperationResult::CoordinatorAreaRestored { restored, head }) => Self::Answered {
                restored,
                head,
                backup,
            },
            Err(error)
                if matches!(
                    error.reason.as_deref(),
                    Some("bundle_invalid" | "daemon_too_old")
                ) =>
            {
                Self::Unusable
            }
            _ => Self::NoAnswer { backup },
        }
    }

    /// The area sentence a briefing ends with, `None` for none (FR-011, FR-024). With no answer it
    /// is the restored one, given to a start that needs the area the restore made.
    fn fate(&self, after_loss: bool) -> Option<AreaFate> {
        match self {
            Self::NoBackup => after_loss.then_some(AreaFate::Gone),
            Self::Unusable => Some(AreaFate::Gone),
            Self::Answered {
                restored: true,
                head,
                ..
            } => Some(AreaFate::Restored { head: head.clone() }),
            Self::Answered {
                restored: false,
                head,
                backup,
            } => (head == backup).then(|| AreaFate::Restored { head: head.clone() }),
            Self::NoAnswer { backup } => Some(AreaFate::Restored {
                head: backup.clone(),
            }),
        }
    }
}

/// Start the session after `restoring` (plan *Design* 8): `start(require_existing_area,
/// briefing)` once with the briefing `base` (rendered by `first` when there is none) plus the area
/// sentence. With no answer to the restore, the start first needs the area, which the daemon
/// checks only once any restore has finished; an area it does not find was not restored, and the
/// start that follows makes a new one, briefed as gone.
async fn start_after_restore<T, Fut>(
    restoring: &Restoring,
    after_loss: bool,
    base: Option<String>,
    first: impl Fn() -> String,
    mut start: impl FnMut(bool, Option<String>) -> Fut,
) -> Result<T, ApiError>
where
    Fut: Future<Output = Result<T, ApiError>>,
{
    let briefing = |fate: Option<AreaFate>| match fate {
        None => base.clone(),
        Some(fate) => Some(fate.append_to(base.clone().unwrap_or_else(&first))),
    };
    if matches!(restoring, Restoring::NoAnswer { .. }) {
        match start(true, briefing(restoring.fate(after_loss))).await {
            Err(error) if error.reason.as_deref() == Some("area_missing") => {}
            other => return other,
        }
        return start(false, briefing(Some(AreaFate::Gone))).await;
    }
    start(false, briefing(restoring.fate(after_loss))).await
}

/// The backup a read of the store gave, `None` for none stored (#2460 M5). A read that failed is
/// an error, never "none": the start then fails and is retried on the next tick, so a new empty
/// area never replaces the only good backup (review A M5 F1).
fn stored_backup<E: std::fmt::Debug>(
    coordinator: &str,
    stored: Result<Result<Option<BackupRow>, E>, tokio::task::JoinError>,
) -> Result<Option<BackupRow>, String> {
    match stored {
        Ok(Ok(backup)) => Ok(backup),
        other => {
            tracing::warn!(
                coordinator,
                ?other,
                "coordinator pod: the backup was not read"
            );
            Err(format!(
                "the backup of coordinator {coordinator} was not read"
            ))
        }
    }
}

/// [`PodPorts`] over the orchestrator.
struct Ports {
    tokens: Weak<TokenService>,
    directory: Weak<dyn LinkDirectory>,
    provisioning: Weak<ProvisioningService>,
    /// Revokes a lost instance's daemon id (US3.4); none without a CA.
    enrollment: Option<Weak<EnrollmentService>>,
    template: Template,
}

/// Why a port could not act: the orchestrator is going away.
const GONE: &str = "the orchestrator is stopping";

impl Ports {
    fn tokens(&self) -> Result<Arc<TokenService>, String> {
        self.tokens.upgrade().ok_or_else(|| GONE.to_owned())
    }

    fn provisioning(&self) -> Result<Arc<ProvisioningService>, String> {
        self.provisioning.upgrade().ok_or_else(|| GONE.to_owned())
    }

    fn directory(&self) -> Result<Arc<dyn LinkDirectory>, String> {
        self.directory.upgrade().ok_or_else(|| GONE.to_owned())
    }

    /// `coordinator`'s record, off the runtime's thread.
    async fn coordinator(&self, coordinator: &str) -> Result<CoordinatorRecord, String> {
        let tokens = self.tokens()?;
        let id = CoordinatorId::new(coordinator);
        tokio::task::spawn_blocking(move || tokens.coordinators.get(&id))
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "no such coordinator".to_owned())
    }

    /// A provisioned row for `coordinator`. What it is made from that cannot be read now (the
    /// template, which the next look reads again, or the coordinator) is transient.
    async fn insert(&self, coordinator: &str) -> Result<String, InsertFailure> {
        let spec = self
            .template
            .api
            .get(&self.template.name)
            .await
            .map_err(InsertFailure::Transient)?
            .ok_or_else(|| {
                InsertFailure::Transient(format!("the template {} is gone", self.template.name))
            })?;
        let record = self
            .coordinator(coordinator)
            .await
            .map_err(InsertFailure::Transient)?;
        let provisioning = self.provisioning().map_err(InsertFailure::Transient)?;
        // An instance a stopped orchestrator inserted and did not record is the one to start (#2869).
        if let Some(id) = unrecorded_instance(&provisioning, &record.name).await {
            return Ok(id);
        }
        let suffix = uuid::Uuid::new_v4().simple().to_string();
        let id = format!("prov-{suffix}");
        let now = self
            .tokens()
            .map_err(InsertFailure::Transient)?
            .now()
            .max(0)
            .unsigned_abs();
        let row = ProvisionedRow {
            id: id.clone(),
            name: format!("coordinator {} {}", record.name, &suffix[..8]),
            kind: ProvisionKind::Kubernetes,
            settings: KindSettings::Kubernetes(settings_for(&spec, InstanceRole::Coordinator)),
            desired: Desired::Stopped,
            state: ProvisionState::Stopped,
            attempt: 0,
            failure: None,
            target_ref: None,
            created_by: record.creator.unwrap_or_else(|| "coordinator".to_owned()),
            created_at: now,
            updated_at: now,
        };
        match provisioning.insert(row).await {
            Ok(Insert::Inserted) => Ok(id),
            Ok(Insert::NameTaken { existing_id }) => Err(InsertFailure::Refused(format!(
                "the daemon name is taken by {existing_id}"
            ))),
            Err(error) => Err(InsertFailure::Refused(error.to_string())),
        }
    }

    async fn session(&self, start: SessionStart<'_>) -> Result<Answered, String> {
        let (coordinator, daemon) = (start.coordinator, start.daemon);
        let record = self.coordinator(coordinator).await?;
        let directory = self.directory()?;
        // The projects come by repository URL, with the orchestrator's own credentials (FR-002).
        for project in &record.projects {
            let repo = ProjectIdentity::new(project.as_str())
                .ok()
                .and_then(|identity| RepoIdentity::from_project_identity(&identity));
            let Some(repo) = repo else {
                tracing::warn!(
                    coordinator,
                    project,
                    "coordinator pod: no URL to add a project by"
                );
                continue;
            };
            directory
                .add_project_url(daemon, &repo)
                .await
                .map_err(|error| format!("project {project} was not added: {}", error.message))?;
        }
        let tokens = self.tokens()?;
        let briefing = match (start.briefing, start.prepared) {
            (BriefingKind::First, _) => None,
            (BriefingKind::AfterLoss, Some(prepared)) => Some(prepared.to_owned()),
            (BriefingKind::AfterLoss, None) => Some(
                Briefing::after_loss(record.name.clone(), record.projects.clone(), Vec::new())
                    .render(),
            ),
            // Every running unit of the coordinator, on any daemon (review A2 M3 F5).
            (BriefingKind::AfterSessionEnd, _) => {
                let units = self.units_in(coordinator, None, UnitState::Running).await;
                let units = units.into_iter().map(|(unit, _)| unit).collect();
                Some(
                    Briefing::after_session_end(
                        record.name.clone(),
                        record.projects.clone(),
                        units,
                    )
                    .render(),
                )
            }
        };
        // #2460 M5: a start that may make the area restores it from the backup first (FR-024).
        let started = if start.require_existing_area {
            coordinator_runtime::start_in_area(
                &*directory,
                Arc::clone(&tokens),
                &record,
                daemon,
                true,
                briefing,
            )
            .await
        } else {
            // An unreadable backup fails the start (review A M5 F1): a Running pod's restart is
            // retried next tick; a pod not yet Running counts a failed attempt.
            let restoring = self.restore(&*directory, &tokens, &record, daemon).await?;
            start_after_restore(
                &restoring,
                matches!(start.briefing, BriefingKind::AfterLoss),
                briefing,
                || Briefing::first(record.name.clone(), record.projects.clone()).render(),
                |require, briefing| {
                    coordinator_runtime::start_in_area(
                        &*directory,
                        Arc::clone(&tokens),
                        &record,
                        daemon,
                        require,
                        briefing,
                    )
                },
            )
            .await
        };
        let answer = match started {
            Ok(started) => Answered {
                answer: SessionAnswer::Started(started.session),
                briefing: started.briefing,
            },
            // The area holds a session already: the daemon's answer names it (FR-018).
            Err(error) if error.reason.as_deref() == Some("occupied") => {
                let session = error.detail.ok_or(error.message)?;
                Answered {
                    answer: SessionAnswer::Occupied(session),
                    briefing: String::new(),
                }
            }
            Err(error) if error.reason.as_deref() == Some("area_missing") => Answered {
                answer: SessionAnswer::AreaMissing,
                briefing: String::new(),
            },
            Err(error) => return Err(error.message),
        };
        coordinator_runtime::write_mirror(&*directory, tokens, &record, daemon).await;
        Ok(answer)
    }

    /// Send `record`'s stored backup, if any, to `daemon` (#2460 M5, FR-024), and keep the
    /// backup's cause: set when the daemon could not use it, cleared when it was restored. A backup
    /// that could not be read is an error.
    async fn restore(
        &self,
        directory: &dyn LinkDirectory,
        tokens: &Arc<TokenService>,
        record: &CoordinatorRecord,
        daemon: &str,
    ) -> Result<Restoring, String> {
        let coordinator = record.id.to_string();
        let stored = {
            let (tokens, coordinator) = (Arc::clone(tokens), coordinator.clone());
            tokio::task::spawn_blocking(move || tokens.coordinator_runtime.backup(&coordinator))
                .await
        };
        let Some(backup) = stored_backup(&coordinator, stored)? else {
            return Ok(Restoring::NoBackup);
        };
        let restore = AreaRestore {
            coordinator: coordinator.clone(),
            name: record.name.clone(),
            head: backup.head.clone(),
            bundle: backup.bundle,
        };
        let answer = directory.restore_coordinator_area(daemon, restore).await;
        let restoring = Restoring::of(backup.head, answer);
        let failed = match &restoring {
            Restoring::Unusable => true,
            Restoring::Answered { restored: true, .. } => false,
            _ => return Ok(restoring),
        };
        tracing::info!(
            coordinator,
            failed,
            "coordinator pod: area restore answered"
        );
        let tokens = Arc::clone(tokens);
        let kept = tokio::task::spawn_blocking(move || {
            let now = tokens.now();
            tokens
                .coordinator_runtime
                .set_restore_failed(&coordinator, failed, now)
        })
        .await;
        if !matches!(kept, Ok(Ok(_))) {
            tracing::warn!(?kept, "coordinator pod: the backup's cause was not kept");
        }
        Ok(restoring)
    }

    /// Remove row `id`, a start in flight on it cancelled first (FR-007, review A M3 F3): whether
    /// it is gone.
    async fn release_row(&self, id: &str) -> bool {
        let Ok(provisioning) = self.provisioning() else {
            return false;
        };
        let supervisor = provisioning.supervisor();
        // A start the task is taking under the removal is cancelled once it shows; the row is
        // removed once nothing runs on it.
        let gone = released(id, || async move {
            supervisor.cancel(id);
            supervisor.idle(id).await;
            supervisor.remove(id).await
        })
        .await;
        provisioning.notify_changed();
        gone
    }

    /// `coordinator`'s units in `state` on daemon `on` (on any: `None`), with their ids.
    async fn units_in(
        &self,
        coordinator: &str,
        on: Option<&str>,
        state: UnitState,
    ) -> Vec<(UnitRecord, String)> {
        let Ok(tokens) = self.tokens() else {
            return Vec::new();
        };
        units_in(tokens, coordinator, on, state).await
    }

    /// Retire lost instance `id` (FR-010, FR-012): its row removed, a start in flight on it
    /// cancelled first, then its units `stopped` with the daemon kept on them; the briefing after
    /// the loss. Nothing is stopped while the row stays (review A M3 F3).
    async fn retire_lost(&self, coordinator: &str, id: &str) -> Result<Option<String>, String> {
        if !self.release_row(id).await {
            return Err(format!("the instance {id} could not be removed"));
        }
        let mut stopped = match self.tokens() {
            Ok(tokens) => stop_units_on(tokens, coordinator, id).await,
            Err(_) => Vec::new(),
        };
        // A retire done again (the orchestrator stopped before the loss was stored) names the
        // units the first one stopped on the lost daemon too (review A2 M3 F6).
        for (unit, _) in self
            .units_in(coordinator, Some(id), UnitState::Stopped)
            .await
        {
            if !stopped.iter().any(|known| known.id == unit.id) {
                stopped.push(unit);
            }
        }
        let Ok(record) = self.coordinator(coordinator).await else {
            return Ok(None);
        };
        Ok(Some(
            Briefing::after_loss(record.name, record.projects, stopped).render(),
        ))
    }

    /// Revoke daemon `id`, so a returning old daemon is refused at link (US3.4).
    async fn revoke_daemon(&self, id: &str) {
        let Some(service) = self.enrollment.as_ref().and_then(Weak::upgrade) else {
            return;
        };
        let Ok(daemon) = id.parse::<micold_core::platform::protocol::routing::WireDaemonId>()
        else {
            return;
        };
        let now = self.now().max(0).unsigned_abs();
        let revoked = tokio::task::spawn_blocking(move || {
            let actor = micold_core::access::auth::UserId::new("coordinator")
                .map_err(|error| error.to_string())?;
            service
                .revoke_daemon(&actor, &daemon, "the coordinator's pod was lost", now)
                .map_err(|error| error.to_string())
        })
        .await;
        if let Ok(Err(error)) = revoked {
            tracing::warn!(id, %error, "coordinator pod: the lost daemon was not revoked");
        }
        if let Ok(tokens) = self.tokens() {
            let lost = id.to_owned();
            let dropped =
                tokio::task::spawn_blocking(move || tokens.projects.drop_daemon(&lost)).await;
            if !matches!(dropped, Ok(Ok(_))) {
                tracing::warn!(
                    id,
                    "coordinator pod: the lost daemon's placements were not removed"
                );
            }
        }
    }
}

/// `coordinator`'s units in `state` on daemon `on` (on any: `None`), with their ids.
async fn units_in(
    tokens: Arc<TokenService>,
    coordinator: &str,
    on: Option<&str>,
    state: UnitState,
) -> Vec<(UnitRecord, String)> {
    let (coordinator, on) = (coordinator.to_owned(), on.map(str::to_owned));
    tokio::task::spawn_blocking(move || {
        let units = tokens.units.units().unwrap_or_else(|error| {
            tracing::warn!(%error, "coordinator pod: the units were not read");
            Vec::new()
        });
        units_of(units, &coordinator, on.as_deref(), state)
    })
    .await
    .unwrap_or_default()
}

/// The units among `units` of `coordinator` in `state` on daemon `on` (on any: `None`), with
/// their ids.
fn units_of(
    units: Vec<StoredUnit>,
    coordinator: &str,
    on: Option<&str>,
    state: UnitState,
) -> Vec<(UnitRecord, String)> {
    units
        .into_iter()
        .filter(|unit| {
            on.is_none_or(|daemon| unit.daemon == daemon)
                && unit.record.coordinator.as_str() == coordinator
                && unit.record.state == state
        })
        .map(|unit| {
            let id = unit.record.id.to_string();
            (unit.record, id)
        })
        .collect()
}

/// Set `coordinator`'s running units on `daemon` `stopped`, the daemon kept as their last
/// placement (FR-012): a lost, ended or removed coordinator's pod takes them with it. The units
/// as stopped.
pub(crate) async fn stop_units_on(
    tokens: Arc<TokenService>,
    coordinator: &str,
    daemon: &str,
) -> Vec<UnitRecord> {
    let live = units_in(
        Arc::clone(&tokens),
        coordinator,
        Some(daemon),
        UnitState::Running,
    )
    .await;
    let ids: Vec<String> = live.iter().map(|(_, unit)| unit.clone()).collect();
    let set = tokio::task::spawn_blocking(move || {
        for unit in ids {
            let unit = micold_core::coordination::unit::UnitId::new(unit);
            if let Err(error) = tokens.units.set_state(&unit, UnitState::Stopped) {
                tracing::warn!(%error, "coordinator pod: a unit was not stopped");
            }
        }
    });
    let _ = set.await;
    live.into_iter()
        .map(|(mut unit, _)| {
            unit.state = UnitState::Stopped;
            unit
        })
        .collect()
}

/// What a start sees of a provisioned row's state.
/// The id of a row made for a coordinator named `name` that no coordinator records and nothing
/// started: what an orchestrator stopped between inserting and recording an instance left.
async fn unrecorded_instance(provisioning: &ProvisioningService, name: &str) -> Option<String> {
    let prefix = format!("coordinator {name} ");
    let rows = provisioning.rows().await.ok()?;
    for summary in rows {
        let suffix = summary.name.strip_prefix(&prefix);
        let made_here = suffix.is_some_and(|s| s.len() == 8 && !s.contains(' '));
        if !made_here || summary.coordinator.is_some() || summary.state != "stopped" {
            continue;
        }
        let row = provisioning.row(&summary.id).await.ok()??;
        if row.attempt == 0 && row.state == ProvisionState::Stopped {
            return Some(summary.id);
        }
    }
    None
}

fn seen(row: &ProvisionedRow) -> InstanceSeen {
    // Inserted and never started (no attempt claimed): the orchestrator stopped before starting it
    // (#2869), so it is started, not counted as a failed attempt.
    if row.state == ProvisionState::Stopped && row.attempt == 0 {
        return InstanceSeen::Failed(StartFailure::Interrupted);
    }
    match &row.state {
        ProvisionState::Starting { .. } => InstanceSeen::Starting,
        ProvisionState::Running | ProvisionState::VersionMismatch { .. } => InstanceSeen::Running,
        ProvisionState::Failed { failure } => InstanceSeen::Failed(StartFailure::from_cause(
            &failure.cause,
            Some(failure.reason.clone()),
        )),
        // A start that did not take (refused, or stopped under it) is a failed attempt.
        ProvisionState::Stopped | ProvisionState::Stopping => {
            InstanceSeen::Failed(StartFailure::Counted(
                PodCause::Failed,
                Some("the daemon is not starting".to_owned()),
            ))
        }
        ProvisionState::Removing => InstanceSeen::Absent,
    }
}

impl PodPorts for Ports {
    fn now(&self) -> i64 {
        self.tokens.upgrade().map_or(0, |tokens| tokens.now())
    }

    fn load<'a>(
        &'a self,
        coordinator: &'a str,
    ) -> BoxFuture<'a, Result<Option<PodRecord>, String>> {
        Box::pin(async move {
            // An orchestrator shutting down has nothing more to watch.
            let Ok(tokens) = self.tokens() else {
                return Ok(None);
            };
            let coordinator = coordinator.to_owned();
            tokio::task::spawn_blocking(move || tokens.coordinator_runtime.get(&coordinator))
                .await
                .map_err(|error| error.to_string())?
                .map_err(|error| error.to_string())
        })
    }

    fn save<'a>(
        &'a self,
        record: &'a PodRecord,
        from: PodState,
    ) -> BoxFuture<'a, Result<bool, String>> {
        Box::pin(async move {
            let tokens = self.tokens()?;
            let record = record.clone();
            tokio::task::spawn_blocking(move || tokens.coordinator_runtime.put_if(&record, from))
                .await
                .map_err(|error| error.to_string())?
                .map_err(|error| error.to_string())
        })
    }

    fn template(&self) -> BoxFuture<'_, TemplateSeen> {
        Box::pin(read_template(&*self.template.api, &self.template.name))
    }

    fn insert_instance<'a>(
        &'a self,
        coordinator: &'a str,
    ) -> BoxFuture<'a, Result<String, InsertFailure>> {
        Box::pin(self.insert(coordinator))
    }

    fn start_instance<'a>(&'a self, id: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let Ok(provisioning) = self.provisioning() else {
                return;
            };
            if let Err(refusal) = provisioning.supervisor().start(id).await {
                tracing::warn!(id, ?refusal, "coordinator pod: the start was refused");
            }
            provisioning.notify_changed();
        })
    }

    fn remove_instance<'a>(&'a self, id: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let Ok(provisioning) = self.provisioning() else {
                return;
            };
            if let Err(refusal) = provisioning.supervisor().remove(id).await {
                tracing::warn!(id, ?refusal, "coordinator pod: the removal was refused");
            }
            provisioning.notify_changed();
        })
    }

    fn instance<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Option<InstanceSeen>> {
        Box::pin(async move {
            let row = self.provisioning().ok()?.row(id).await.ok()?;
            Some(row.map_or(InstanceSeen::Absent, |row| seen(&row)))
        })
    }

    fn gone<'a>(&'a self, id: &'a str) -> BoxFuture<'a, bool> {
        Box::pin(async move {
            let Ok(provisioning) = self.provisioning() else {
                return false;
            };
            matches!(
                provisioning.supervisor().target(id).await,
                TargetState::Absent | TargetState::Emptied
            )
        })
    }

    fn linked<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Option<bool>> {
        Box::pin(async move {
            // A directory that cannot be read tells nothing (review A M3 F5).
            let daemons = self.directory().ok()?.list_daemon_details().await.ok()?;
            Some(
                daemons
                    .iter()
                    .any(|d| d.id == id && d.status == DaemonStatus::Online),
            )
        })
    }

    fn session_listed<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Option<bool>> {
        Box::pin(async move {
            let sessions = self.provisioning().ok()?.sessions_probed(daemon).await?;
            Some(sessions.iter().any(|listed| listed == session))
        })
    }

    fn retire<'a>(
        &'a self,
        coordinator: &'a str,
        id: &'a str,
    ) -> BoxFuture<'a, Result<Option<String>, String>> {
        Box::pin(self.retire_lost(coordinator, id))
    }

    fn revoke<'a>(&'a self, id: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(self.revoke_daemon(id))
    }

    fn start_session<'a>(
        &'a self,
        start: SessionStart<'a>,
    ) -> BoxFuture<'a, Result<Answered, String>> {
        Box::pin(self.session(start))
    }
}

/// [`CoordinatorOwners`] over the coordinator runtime store (FR-015).
struct Owners {
    tokens: Weak<TokenService>,
}

impl CoordinatorOwners for Owners {
    fn owner_of(&self, daemon: &str) -> Option<ProvisionedCoordinator> {
        let tokens = self.tokens.upgrade()?;
        let row = tokens
            .coordinator_runtime
            .dedicated_on(daemon)
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "the owner of a provisioned daemon was not read");
                None
            })?;
        let name = tokens
            .coordinators
            .get(&CoordinatorId::new(row.coordinator.as_str()))
            .ok()
            .flatten()
            .map_or_else(|| row.coordinator.clone(), |record| record.name);
        Some(ProvisionedCoordinator {
            id: row.coordinator,
            name,
            state: row.state.as_str().to_owned(),
            cause: row.cause,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    /// Review A M5 F1: a store whose backup read errs fails the start, retried on the next tick,
    /// so a new empty area never replaces the only good backup.
    #[test]
    fn an_unreadable_backup_fails_the_start_and_none_stored_does_not() {
        let unreadable: Result<Result<Option<BackupRow>, &str>, _> = Ok(Err("database down"));
        assert!(stored_backup("c1", unreadable).is_err());
        let none: Result<Result<Option<BackupRow>, &str>, _> = Ok(Ok(None));
        assert_eq!(stored_backup("c1", none).map(|b| b.is_none()), Ok(true));
    }

    #[test]
    fn a_coordinator_is_driven_by_one_task_at_a_time() {
        let driven = Driven::default();
        assert!(driven.claim("c1"));
        assert!(!driven.claim("c1"), "a second task while one runs");
        assert!(driven.claim("c2"));
        driven.release("c1");
        assert!(driven.claim("c1"), "once it ended");
    }

    #[tokio::test(start_paused = true)]
    async fn a_row_that_stays_busy_is_not_released_and_a_gone_one_is() {
        let asked = AtomicU32::new(0);
        let busy = released("p1", || {
            asked.fetch_add(1, Ordering::Relaxed);
            async { Err(Refusal::Busy) }
        })
        .await;
        assert!(
            !busy,
            "review A M3 F4: the removal is left for the next try"
        );
        assert_eq!(asked.load(Ordering::Relaxed), RELEASE_TRIES);
        assert!(released("p1", || async { Err(Refusal::Unknown) }).await);
        assert!(released("p1", || async { Ok(Vec::new()) }).await);
    }

    fn unit(id: &str, coordinator: &str, daemon: &str, state: UnitState) -> StoredUnit {
        StoredUnit {
            record: UnitRecord {
                id: micold_core::coordination::unit::UnitId::new(id),
                project: "p".to_owned(),
                worktree: id.to_owned(),
                coordinator: CoordinatorId::new(coordinator),
                attempt: 1,
                state,
                pr: None,
            },
            daemon: daemon.to_owned(),
            session_id: None,
            workspace: None,
            parking: Default::default(),
        }
    }

    fn ids(units: Vec<(UnitRecord, String)>) -> Vec<String> {
        units.into_iter().map(|(_, id)| id).collect()
    }

    /// Review A2 M3 F5: the briefing after a session end names the coordinator's running units on
    /// every daemon (`None`), a loss only those on its lost pod; F6: a loss retired again names
    /// the units the first retire stopped there.
    #[test]
    fn units_are_picked_by_coordinator_daemon_and_state() {
        let units = || {
            vec![
                unit("u1", "c1", "pod", UnitState::Running),
                unit("u2", "c1", "worker", UnitState::Running),
                unit("u3", "c2", "worker", UnitState::Running),
                unit("u4", "c1", "pod", UnitState::Stopped),
            ]
        };
        assert_eq!(
            ids(units_of(units(), "c1", None, UnitState::Running)),
            ["u1", "u2"]
        );
        assert_eq!(
            ids(units_of(units(), "c1", Some("pod"), UnitState::Running)),
            ["u1"]
        );
        assert_eq!(
            ids(units_of(units(), "c1", Some("pod"), UnitState::Stopped)),
            ["u4"]
        );
    }

    // --- #2460 M5: the restore before a session start (plan Design 8, FR-011, FR-024) ---

    const BACKUP: &str = "b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0";

    #[test]
    fn a_restore_goes_in_parts_in_order_each_with_its_offset_and_the_whole_size() {
        let restore = AreaRestore {
            coordinator: "c1".into(),
            name: "Release".into(),
            head: BACKUP.into(),
            bundle: (0..10).collect(),
        };
        let parts: Vec<(u64, u64, Vec<u8>)> = restore
            .clone()
            .into_messages(7, 4)
            .into_iter()
            .map(|msg| match msg {
                ClientMsg::CoordinatorAreaRestore {
                    req: 7,
                    size,
                    offset,
                    bundle,
                    ..
                } => (size, offset, bundle),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            parts,
            vec![
                (10, 0, vec![0, 1, 2, 3]),
                (10, 4, vec![4, 5, 6, 7]),
                (10, 8, vec![8, 9]),
            ]
        );
        let empty = AreaRestore {
            bundle: Vec::new(),
            ..restore
        };
        assert_eq!(empty.into_messages(7, 4).len(), 1, "one empty part");
    }

    fn refused(reason: &str) -> Result<OperationResult, ApiError> {
        Err(ApiError::refused(reason, "no"))
    }

    fn answered(restored: bool, head: &str) -> Result<OperationResult, ApiError> {
        Ok(OperationResult::CoordinatorAreaRestored {
            restored,
            head: head.into(),
        })
    }

    #[test]
    fn the_answer_to_a_restore_picks_the_area_sentence() {
        let restored = Some(AreaFate::Restored {
            head: BACKUP.into(),
        });
        let of = |answer| Restoring::of(BACKUP.into(), answer);
        for after_loss in [true, false] {
            assert_eq!(of(answered(true, BACKUP)).fate(after_loss), restored);
            // An area that was there: restored only when it holds the backup's head (FR-024).
            assert_eq!(of(answered(false, BACKUP)).fate(after_loss), restored);
            assert_eq!(of(answered(false, "other")).fate(after_loss), None);
            for unusable in ["bundle_invalid", "daemon_too_old"] {
                assert_eq!(of(refused(unusable)), Restoring::Unusable);
                assert_eq!(Restoring::Unusable.fate(after_loss), Some(AreaFate::Gone));
            }
            assert_eq!(
                of(refused("timeout")),
                Restoring::NoAnswer {
                    backup: BACKUP.into()
                },
                "no answer is not a failed restore"
            );
        }
        assert_eq!(Restoring::NoBackup.fate(true), Some(AreaFate::Gone));
        assert_eq!(
            Restoring::NoBackup.fate(false),
            None,
            "a first start with no backup says nothing of the area"
        );
    }

    /// Each `start(require_existing_area, briefing)` the flow made, answering `area_missing` to a
    /// start that needs the area when `made` is false.
    async fn starts(restoring: Restoring, after_loss: bool, made: bool) -> Vec<(bool, String)> {
        let calls = Mutex::new(Vec::new());
        let base = after_loss.then(|| "after the loss\n".to_owned());
        let result: Result<(), ApiError> = start_after_restore(
            &restoring,
            after_loss,
            base,
            || "first\n".into(),
            |require, b| {
                calls.lock().unwrap().push((require, b.unwrap_or_default()));
                async move {
                    if require && !made {
                        Err(ApiError::refused("area_missing", "no area"))
                    } else {
                        Ok(())
                    }
                }
            },
        )
        .await;
        result.unwrap();
        calls.into_inner().unwrap()
    }

    #[tokio::test]
    async fn with_no_answer_the_start_that_needs_the_area_decides_restored_or_gone() {
        let no_answer = Restoring::NoAnswer {
            backup: BACKUP.into(),
        };
        let restored = AreaFate::Restored {
            head: BACKUP.into(),
        }
        .append_to("after the loss\n".into());
        assert_eq!(
            starts(no_answer.clone(), true, true).await,
            vec![(true, restored)],
            "the restore made the area"
        );
        assert_eq!(
            starts(no_answer, true, false).await,
            vec![
                (
                    true,
                    AreaFate::Restored {
                        head: BACKUP.into()
                    }
                    .append_to("after the loss\n".into())
                ),
                (false, AreaFate::Gone.append_to("after the loss\n".into())),
            ],
            "no area: a new one, briefed as gone"
        );
    }

    #[tokio::test]
    async fn a_first_start_that_tried_a_restore_is_briefed_with_the_area_sentence() {
        assert_eq!(
            starts(Restoring::Unusable, false, true).await,
            vec![(false, AreaFate::Gone.append_to("first\n".into()))]
        );
        assert_eq!(
            starts(Restoring::NoBackup, false, true).await,
            vec![(false, String::new())],
            "no restore tried: the runtime renders the first briefing as before"
        );
        assert_eq!(
            starts(Restoring::NoBackup, true, true).await,
            vec![(false, AreaFate::Gone.append_to("after the loss\n".into()))]
        );
    }
}
