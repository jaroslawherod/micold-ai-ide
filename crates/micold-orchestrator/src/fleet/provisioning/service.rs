//! The client API's provisioning requests (#1957, contracts/client-api.md): owner check, audit,
//! validation, the store and the `Supervisor`, behind one `handle` call.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use micold_core::access::audit::AuditStore;
use micold_core::access::auth::Role;
use micold_core::coordination::coordinator_pod::OWNED_KEY;
use micold_core::fleet::provisioning::settings;
use micold_core::fleet::provisioning::{
    FailureRecord, FieldError, KindSettings, ProvisionKind, ProvisionState, StateKind, Step,
};
use micold_core::fleet::store::StoreError;
use micold_core::platform::client_api::messages::{
    ErrorCode, ProvisionedCoordinator, ProvisionedRole, ProvisionedSummary, ProvisionerKind,
    RequestBody, ServerBody, StartStepRow,
};
use tokio::sync::Notify;

use super::audit::{
    authorize_request, record_by_itself, record_leftovers, ProvisionAction, RequestRefusal,
};
use super::supervisor::{Clock, Refusal};
use super::{
    Availability, DaemonProbe, EnrollmentMinter, LinkOutcomeSink, Provisioner, Supervisor,
};
use crate::access::authz::NOT_PERMITTED;
use crate::fleet::directory::ApiError;
use crate::fleet::provisioned_store::{
    Desired, Insert, MadeFor, ProvisionedRow, SqlProvisionedStore,
};
use crate::platform::config::OnUnlinked;

/// The stand-in session name for a daemon that could not be asked.
const UNKNOWN_SESSION: &str = "unknown";

/// Why a kind is not offered when nothing serves it.
const NOT_SERVED: &str = "this orchestrator has no provisioner for this kind";
/// Why no kind is offered when provisioning is off.
const DISABLED: &str = "provisioning is not enabled on this orchestrator";

/// Everything the provisioning requests need.
pub struct ProvisioningService {
    store: Arc<SqlProvisionedStore>,
    supervisor: Supervisor,
    provisioners: Vec<Arc<dyn Provisioner>>,
    audit: Arc<dyn AuditStore>,
    links: Arc<LinkOutcomeSink>,
    clock: Clock,
    changed: Notify,
    probe: OnceLock<Arc<dyn DaemonProbe>>,
    owners: OnceLock<Arc<dyn CoordinatorOwners>>,
    coordinator_template: OnceLock<CoordinatorTemplate>,
    user_daemon: OnceLock<KindSettings>,
    lost: Mutex<BTreeSet<String>>,
}

/// Where a coordinator's dedicated daemon comes from: the `crd` backend's template (#2460).
#[derive(Clone)]
pub struct CoordinatorTemplate {
    /// Where templates are read.
    pub api: Arc<dyn super::crd::TemplateApi>,
    /// Where its instances are (#2915: a place is counted by the cluster too).
    pub instances: Arc<dyn super::crd::InstanceApi>,
    /// Where the projects' values for their workers are (#2996).
    pub settings: Arc<dyn super::worker_settings::WorkerSettingsApi>,
    /// The template's name.
    pub name: String,
    /// Seconds an instance's daemon may stay unlinked before the pod is lost (FR-008).
    pub relink_secs: u64,
    /// What a daemon unlinked for longer than that is (BUG-2829).
    pub on_unlinked: OnUnlinked,
}

fn internal(error: &StoreError) -> ApiError {
    tracing::warn!(%error, "provisioning: the store failed");
    ApiError::new(ErrorCode::Internal, "the provisioning store failed")
}

/// Run `work` on a blocking thread: the stores block.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, StoreError> + Send + 'static,
) -> Result<T, StoreError> {
    tokio::task::spawn_blocking(work).await.unwrap_or_else(|e| {
        Err(StoreError::Unavailable {
            target: "provisioned daemons".into(),
            reason: e.to_string(),
        })
    })
}

fn refused(reason: &str, message: impl Into<String>) -> ApiError {
    ApiError::refused(reason, message)
}

fn unknown() -> ApiError {
    refused("unknown_daemon", "no such provisioned daemon")
}

impl From<Refusal> for ApiError {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Unknown => unknown(),
            Refusal::Unavailable(reason) => refused("kind_unavailable", reason),
            Refusal::Busy => refused("already_starting", "another operation is under way"),
            Refusal::NotAllowed(error) => refused("not_allowed", format!("{error:?}")),
            Refusal::NotMismatched => refused(
                "not_mismatched",
                "only a daemon whose version is not supported is replaced",
            ),
            Refusal::HasSessions(sessions) => refused(
                "has_sessions",
                format!(
                    "the daemon still runs sessions ({}); end them first",
                    sessions.join(", ")
                ),
            ),
            Refusal::Store(error) => internal(&error),
        }
    }
}

/// `row` as the client lists it: no settings, no secret, no path.
pub fn summary_of(row: &ProvisionedRow) -> ProvisionedSummary {
    let state = serde_json::to_value(&row.state)
        .ok()
        .and_then(|v| v["state"].as_str().map(str::to_owned))
        .unwrap_or_default();
    let step = match &row.state {
        ProvisionState::Starting { step, .. } => Some(*step),
        _ => None,
    };
    let failure = match &row.state {
        ProvisionState::Failed { failure } => Some(failure.clone()),
        _ => row.failure.clone(),
    };
    let (daemon_version, supported_versions) = match &row.state {
        ProvisionState::VersionMismatch {
            daemon_version,
            supported,
        } => (Some(daemon_version.clone()), supported.clone()),
        _ => (None, Vec::new()),
    };
    ProvisionedSummary {
        id: row.id.clone(),
        name: row.name.clone(),
        kind: row.kind,
        desired: match row.desired {
            Desired::Running => "running",
            Desired::Stopped => "stopped",
        }
        .to_owned(),
        state,
        step,
        failure,
        daemon_version,
        supported_versions,
        coordinator: None,
        role: match row.made_for {
            MadeFor::Owner => None,
            MadeFor::Coordinator => Some(ProvisionedRole::Coordinator),
            MadeFor::Worker { .. } => Some(ProvisionedRole::Worker),
        },
        lost: false,
    }
}

/// Which coordinator owns a provisioned daemon (#2460, FR-015): its dedicated daemon is not the
/// owner's to stop, remove, replace, edit or start, and its row shows the coordinator's state.
pub trait CoordinatorOwners: Send + Sync {
    /// The coordinator whose current instance is `daemon`; blocks on the store.
    fn owner_of(&self, daemon: &str) -> Result<Option<ProvisionedCoordinator>, StoreError>;

    /// Coordinator `id` itself, whose worker a daemon was made for (#2915); blocks on the store.
    fn coordinator(&self, id: &str) -> Option<ProvisionedCoordinator>;
}

/// The daemon a provisioned-daemon request acts on, for the requests a coordinator's daemon
/// refuses (FR-015).
fn acted_on(body: &RequestBody) -> Option<&str> {
    match body {
        RequestBody::StopProvisionedDaemon { daemon, .. }
        | RequestBody::RemoveProvisionedDaemon { daemon, .. }
        | RequestBody::ReplaceProvisionedDaemon { daemon }
        | RequestBody::EditProvisionedDaemon { daemon, .. }
        | RequestBody::StartProvisionedDaemon { daemon } => Some(daemon),
        _ => None,
    }
}

impl ProvisioningService {
    /// A service over `store` with one provisioner per kind, auditing to `audit`.
    pub fn new(
        store: Arc<SqlProvisionedStore>,
        provisioners: Vec<Arc<dyn Provisioner>>,
        minter: Arc<dyn EnrollmentMinter>,
        links: Arc<LinkOutcomeSink>,
        audit: Arc<dyn AuditStore>,
        clock: Clock,
    ) -> Self {
        let supervisor = Supervisor::new(
            Arc::clone(&store),
            provisioners.clone(),
            minter,
            Arc::clone(&links),
            Arc::clone(&clock),
        );
        Self {
            store,
            supervisor,
            provisioners,
            audit,
            links,
            clock,
            changed: Notify::new(),
            probe: OnceLock::new(),
            owners: OnceLock::new(),
            coordinator_template: OnceLock::new(),
            user_daemon: OnceLock::new(),
            lost: Mutex::default(),
        }
    }

    /// Make created coordinators' dedicated daemons from `template` (#2460, FR-001): only the
    /// `crd` backend sets it; without it a coordinator gets no dedicated pod (US1.4).
    pub fn set_coordinator_template(&self, template: CoordinatorTemplate) {
        let _ = self.coordinator_template.set(template);
    }

    /// The template of coordinators' dedicated daemons, when this backend makes them.
    pub fn coordinator_template(&self) -> Option<CoordinatorTemplate> {
        self.coordinator_template.get().cloned()
    }

    /// Make and start the user's daemon by itself, with `settings` (#3074, FR-007, FR-011); without
    /// this the orchestrator makes none and starts none by itself.
    pub fn set_user_daemon(&self, settings: KindSettings) {
        let _ = self.user_daemon.set(settings);
    }

    /// The settings of the user's daemon that the orchestrator makes by itself, while its kind is
    /// offered.
    pub(crate) fn user_daemon(&self) -> Option<&KindSettings> {
        let settings = self.user_daemon.get()?;
        self.require_offered(settings.kind()).ok()?;
        Some(settings)
    }

    /// The user's daemons that can never link again (#3074, FR-015): the snapshot says so.
    pub fn set_lost(&self, lost: BTreeSet<String>) {
        let mut held = self.lost();
        if *held != lost {
            *held = lost;
            self.changed.notify_one();
        }
    }

    fn lost(&self) -> MutexGuard<'_, BTreeSet<String>> {
        self.lost.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Audit `action` on `target` as the orchestrator's own (#3074, FR-014).
    pub(crate) async fn audit_by_itself(
        &self,
        action: ProvisionAction,
        target: &str,
        detail: String,
    ) -> Result<(), StoreError> {
        let (audit, target, now) = (Arc::clone(&self.audit), target.to_owned(), self.now());
        blocking(move || record_by_itself(audit.as_ref(), action, &target, &detail, now)).await
    }

    /// The time on the clock of the rows, unix seconds.
    pub(crate) fn now(&self) -> u64 {
        (self.clock)()
    }

    /// How to tell a coordinator's dedicated daemon (#2460, FR-015); set once, at wiring.
    pub fn set_owners(&self, owners: Arc<dyn CoordinatorOwners>) {
        let _ = self.owners.set(owners);
    }

    /// The coordinator owning `daemon`, if any; none, with a line in the log, when that was not read.
    async fn owner_of(&self, daemon: &str) -> Option<ProvisionedCoordinator> {
        self.read_owner_of(daemon).await.unwrap_or_else(|error| {
            tracing::warn!(error, "the owner of a provisioned daemon was not read");
            None
        })
    }

    /// The coordinator owning `daemon`, if any; the error says why that was not read.
    pub(crate) async fn read_owner_of(
        &self,
        daemon: &str,
    ) -> Result<Option<ProvisionedCoordinator>, String> {
        let Some(owners) = self.owners.get().map(Arc::clone) else {
            return Ok(None);
        };
        let daemon = daemon.to_owned();
        tokio::task::spawn_blocking(move || owners.owner_of(&daemon))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
    }

    async fn coordinator(&self, id: &str) -> Option<ProvisionedCoordinator> {
        let owners = Arc::clone(self.owners.get()?);
        let id = id.to_owned();
        tokio::task::spawn_blocking(move || owners.coordinator(&id))
            .await
            .ok()
            .flatten()
    }

    /// The provisioned row `id`, as stored.
    pub async fn row(&self, id: &str) -> Result<Option<ProvisionedRow>, StoreError> {
        let id = id.to_owned();
        self.db(move |s| s.get(&id)).await
    }

    /// Insert `row`, not started (a coordinator's instance, #2460 R6).
    pub async fn insert(&self, row: ProvisionedRow) -> Result<Insert, StoreError> {
        let inserted = self.db(move |s| s.insert(&row)).await;
        self.changed.notify_one();
        inserted
    }

    /// Every row, as stored.
    pub(crate) async fn list(&self) -> Result<Vec<ProvisionedRow>, StoreError> {
        self.db(SqlProvisionedStore::list).await
    }

    /// Give `id` the settings of its next start.
    pub(crate) async fn set_settings(
        &self,
        id: &str,
        settings: KindSettings,
    ) -> Result<bool, StoreError> {
        let (id, now) = (id.to_owned(), self.now());
        self.db(move |s| s.set_settings(&id, &settings, now)).await
    }

    /// How to ask a daemon for its sessions; set once, when the registry exists.
    pub fn set_probe(&self, probe: Arc<dyn DaemonProbe>) {
        let _ = self.probe.set(probe);
    }

    /// The sessions of `daemon`; a daemon that cannot be asked counts as running one named
    /// `unknown`, which the owner must confirm for a stop and which blocks a replace.
    async fn sessions_or_unknown(&self, daemon: &str) -> Vec<String> {
        self.sessions_of(daemon)
            .await
            .unwrap_or_else(|| vec![UNKNOWN_SESSION.to_owned()])
    }

    async fn sessions_of(&self, daemon: &str) -> Option<Vec<String>> {
        match self.probe.get() {
            Some(probe) => probe.sessions(daemon).await,
            None => Some(Vec::new()),
        }
    }

    /// The sessions `daemon` runs or is about to (no ended ones); `None` when that cannot be
    /// told (no probe, or no answer).
    pub async fn sessions_probed(&self, daemon: &str) -> Option<Vec<String>> {
        self.probe.get()?.live_sessions(daemon).await
    }

    /// A daemon linked with a version this orchestrator does not support (FR-007a).
    pub async fn version_mismatch(&self, daemon: &str, found: &str, supported: &[String]) {
        self.supervisor
            .version_mismatch(daemon, found, supported)
            .await;
        self.changed.notify_one();
    }

    /// A daemon linked and is accepted.
    pub async fn linked(&self, daemon: &str) {
        self.supervisor.linked(daemon).await;
        self.changed.notify_one();
    }

    /// Why a new session on `daemon` is refused, when it is a provisioned daemon with a version
    /// mismatch (FR-007a): both versions are named.
    pub async fn refuse_session(&self, daemon: &str) -> Option<String> {
        let id = daemon.to_owned();
        let row = self.db(move |s| s.get(&id)).await.ok().flatten()?;
        match row.state {
            ProvisionState::VersionMismatch {
                daemon_version,
                supported,
            } => Some(format!(
                "the daemon runs version {daemon_version}; this orchestrator supports {}",
                supported.join(", ")
            )),
            _ => None,
        }
    }

    /// The sink the link layer reports each daemon's link to.
    pub fn links(&self) -> &Arc<LinkOutcomeSink> {
        &self.links
    }

    /// The supervisor, for the start-up restore of daemons a restart interrupted.
    pub fn supervisor(&self) -> &Supervisor {
        &self.supervisor
    }

    /// A row changed outside a request (a coordinator's start task): the feed polls at once.
    pub fn notify_changed(&self) {
        self.changed.notify_one();
    }

    /// Resolves when a request changed a row (the feed polls at once).
    pub async fn changed(&self) {
        self.changed.notified().await;
    }

    /// Every provisioned daemon, as the snapshot lists it.
    pub async fn rows(&self) -> Result<Vec<ProvisionedSummary>, StoreError> {
        let rows = self.list().await?;
        let lost = self.lost().clone();
        let mut summaries = Vec::with_capacity(rows.len());
        for row in &rows {
            let coordinator = match &row.made_for {
                MadeFor::Worker { coordinator } => self.coordinator(coordinator).await,
                MadeFor::Coordinator | MadeFor::Owner => self.owner_of(&row.id).await,
            };
            summaries.push(ProvisionedSummary {
                coordinator,
                lost: lost.contains(&row.id),
                ..summary_of(row)
            });
        }
        Ok(summaries)
    }

    /// The ids of the daemons that were made for workers.
    pub(crate) async fn of_workers(&self) -> Result<Vec<String>, StoreError> {
        let rows = self.list().await?.into_iter();
        let of_worker = |row: &ProvisionedRow| matches!(row.made_for, MadeFor::Worker { .. });
        Ok(rows.filter(of_worker).map(|row| row.id).collect())
    }

    /// The daemons whose instance is recorded as running.
    pub async fn with_an_instance(&self) -> Result<BTreeSet<String>, StoreError> {
        let rows = self.list().await?;
        Ok(rows
            .into_iter()
            .filter(|row| {
                matches!(
                    row.state.kind(),
                    StateKind::Running | StateKind::VersionMismatch
                )
            })
            .map(|row| row.id)
            .collect())
    }

    async fn db<T: Send + 'static>(
        &self,
        work: impl FnOnce(&SqlProvisionedStore) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, StoreError> {
        let store = Arc::clone(&self.store);
        blocking(move || work(&store)).await
    }

    fn provisioner(&self, kind: ProvisionKind) -> Option<&Arc<dyn Provisioner>> {
        self.provisioners.iter().find(|p| p.kind() == kind)
    }

    fn kinds(&self) -> Vec<ProvisionerKind> {
        ProvisionKind::ALL
            .into_iter()
            .map(|kind| {
                let availability = self.provisioner(kind).map_or_else(
                    || Availability::Unavailable(NOT_SERVED.into()),
                    |p| p.availability(),
                );
                match availability {
                    Availability::Offered => ProvisionerKind {
                        kind,
                        offered: true,
                        reason: None,
                    },
                    Availability::Unavailable(reason) => ProvisionerKind {
                        kind,
                        offered: false,
                        reason: Some(reason),
                    },
                }
            })
            .collect()
    }

    /// The owner check and the audit entry of one request.
    async fn authorize(
        &self,
        role: Role,
        actor: &str,
        action: ProvisionAction,
        target: &str,
    ) -> Result<(), ApiError> {
        let (audit, actor, target, now) = (
            Arc::clone(&self.audit),
            actor.to_owned(),
            target.to_owned(),
            (self.clock)(),
        );
        let outcome = tokio::task::spawn_blocking(move || {
            authorize_request(audit.as_ref(), role, &actor, action, &target, now)
        })
        .await
        .unwrap_or(Err(RequestRefusal::NotPermitted));
        match outcome {
            Ok(()) => Ok(()),
            Err(RequestRefusal::NotPermitted) => Err(ApiError::new(
                ErrorCode::Forbidden,
                "only the orchestrator's owner provisions daemons",
            )),
            Err(RequestRefusal::Audit(error)) => Err(internal(&error)),
        }
    }

    /// Serve provisioning request `body` of a user of `role` named `actor`.
    pub async fn handle(
        &self,
        role: Role,
        actor: &str,
        body: RequestBody,
    ) -> Result<ServerBody, ApiError> {
        if let Some(daemon) = acted_on(&body) {
            if let Some(owner) = self.owner_of(daemon).await {
                return Err(refused(
                    "coordinator_owned",
                    format!(
                        "this daemon belongs to coordinator {}; once the coordinator is \
                         removed it is yours to stop or remove ({OWNED_KEY})",
                        owner.name
                    ),
                ));
            }
        }
        let answer = match body {
            RequestBody::ListProvisioners => ServerBody::Provisioners {
                kinds: self.kinds(),
            },
            RequestBody::ListProvisionedDaemons => ServerBody::ProvisionedDaemons {
                rows: self.rows().await.map_err(|e| internal(&e))?,
            },
            RequestBody::AddProvisionedDaemon { name, settings } => {
                self.add(role, actor, name, settings).await?
            }
            RequestBody::EditProvisionedDaemon { daemon, settings } => {
                self.edit(role, actor, daemon, settings).await?
            }
            RequestBody::StartProvisionedDaemon { daemon } => {
                self.authorize(role, actor, ProvisionAction::Start, &daemon)
                    .await?;
                self.supervisor.start(&daemon).await?;
                ServerBody::Ok
            }
            RequestBody::GetStartAttempt { daemon } => self.attempt(daemon).await?,
            RequestBody::StopProvisionedDaemon {
                daemon,
                confirm_sessions,
            } => self.stop(role, actor, daemon, confirm_sessions).await?,
            RequestBody::RemoveProvisionedDaemon { daemon, confirm } => {
                self.remove(role, actor, daemon, confirm).await?
            }
            RequestBody::ReplaceProvisionedDaemon { daemon } => {
                self.authorize(role, actor, ProvisionAction::Replace, &daemon)
                    .await?;
                self.replace(&daemon).await?;
                ServerBody::Ok
            }
            _ => return Err(refused("unsupported", "this request is not served here")),
        };
        self.changed.notify_one();
        Ok(answer)
    }

    /// Stop: a daemon with sessions needs the owner to confirm them by name first (FR-006).
    async fn stop(
        &self,
        role: Role,
        actor: &str,
        daemon: String,
        confirmed: Vec<String>,
    ) -> Result<ServerBody, ApiError> {
        self.authorize(role, actor, ProvisionAction::Stop, &daemon)
            .await?;
        let sessions = self.sessions_or_unknown(&daemon).await;
        if sessions.iter().any(|s| !confirmed.contains(s)) {
            return Ok(ServerBody::ConfirmationRequired {
                sessions,
                will_delete: Vec::new(),
                unsaved: None,
            });
        }
        self.supervisor.stop(&daemon).await?;
        Ok(ServerBody::Ok)
    }

    /// Remove always confirms, naming what goes (FR-006); then it removes the row even when the
    /// cluster cannot be reached and names the leftovers (FR-021).
    async fn remove(
        &self,
        role: Role,
        actor: &str,
        daemon: String,
        confirm: bool,
    ) -> Result<ServerBody, ApiError> {
        self.authorize(role, actor, ProvisionAction::Remove, &daemon)
            .await?;
        if !confirm {
            let will_delete = self.supervisor.will_delete(&daemon).await?;
            let sessions = self.sessions_or_unknown(&daemon).await;
            return Ok(ServerBody::ConfirmationRequired {
                sessions,
                will_delete,
                unsaved: None,
            });
        }
        if let Some(probe) = self.probe.get() {
            probe.end_sessions(&daemon).await;
            probe.drain_token_use(&daemon).await;
        }
        let leftovers = self.supervisor.remove(&daemon).await?;
        if !leftovers.is_empty() {
            let (audit, actor, target, names, now) = (
                Arc::clone(&self.audit),
                actor.to_owned(),
                daemon,
                leftovers.clone(),
                (self.clock)(),
            );
            let noted = tokio::task::spawn_blocking(move || {
                record_leftovers(audit.as_ref(), &actor, &target, &names, now)
            })
            .await;
            if !matches!(noted, Ok(Ok(()))) {
                tracing::warn!("provisioning: the leftovers of a remove were not audited");
            }
        }
        Ok(ServerBody::Removed { leftovers })
    }

    /// Replace a mismatched daemon, only when it runs no sessions (FR-007a).
    async fn replace(&self, daemon: &str) -> Result<(), ApiError> {
        let sessions = self.sessions_or_unknown(daemon).await;
        if !sessions.is_empty() {
            return Err(Refusal::HasSessions(sessions).into());
        }
        self.supervisor.replace(daemon).await?;
        Ok(())
    }

    fn check(&self, name: &str, settings: &KindSettings) -> Result<(), Vec<FieldError>> {
        settings::validate(name, settings)?;
        match self.provisioner(settings.kind()) {
            Some(provisioner) => provisioner.validate(settings),
            None => Ok(()),
        }
    }

    fn require_offered(&self, kind: ProvisionKind) -> Result<(), ApiError> {
        match self.provisioner(kind).map(|p| p.availability()) {
            Some(Availability::Offered) => Ok(()),
            Some(Availability::Unavailable(reason)) => Err(refused("kind_unavailable", reason)),
            None => Err(refused("kind_unavailable", NOT_SERVED)),
        }
    }

    async fn add(
        &self,
        role: Role,
        actor: &str,
        name: String,
        settings: KindSettings,
    ) -> Result<ServerBody, ApiError> {
        let id = super::new_id();
        self.authorize(role, actor, ProvisionAction::Add, &id)
            .await?;
        self.require_offered(settings.kind())?;
        if let Err(fields) = self.check(&name, &settings) {
            return Ok(ServerBody::InvalidSettings { fields });
        }
        let row = ProvisionedRow::added(id, name, settings, actor, (self.clock)());
        let stored = row.clone();
        match self
            .db(move |s| s.insert(&stored))
            .await
            .map_err(|e| internal(&e))?
        {
            Insert::Inserted => Ok(ServerBody::ProvisionedDaemon {
                row: summary_of(&row),
            }),
            Insert::NameTaken { existing_id } => Ok(ServerBody::NameInUse {
                existing: existing_id,
            }),
        }
    }

    async fn edit(
        &self,
        role: Role,
        actor: &str,
        daemon: String,
        settings: KindSettings,
    ) -> Result<ServerBody, ApiError> {
        self.authorize(role, actor, ProvisionAction::Edit, &daemon)
            .await?;
        let id = daemon.clone();
        let row = self
            .db(move |s| s.get(&id))
            .await
            .map_err(|e| internal(&e))?
            .ok_or_else(unknown)?;
        if !matches!(row.state.kind(), StateKind::Stopped | StateKind::Failed) {
            return Err(refused(
                "not_stopped",
                "only a stopped daemon can be edited",
            ));
        }
        if settings.kind() != row.kind {
            return Err(refused("kind_changed", "a daemon's kind cannot be changed"));
        }
        if let Err(fields) = self.check(&row.name, &settings) {
            return Ok(ServerBody::InvalidSettings { fields });
        }
        let (id, stored, now) = (daemon, settings.clone(), (self.clock)());
        let changed = self
            .db(move |s| s.set_settings(&id, &stored, now))
            .await
            .map_err(|e| internal(&e))?;
        if !changed {
            return Err(unknown());
        }
        let mut row = row;
        row.settings = settings;
        Ok(ServerBody::ProvisionedDaemon {
            row: summary_of(&row),
        })
    }

    async fn attempt(&self, daemon: String) -> Result<ServerBody, ApiError> {
        let id = daemon.clone();
        let row = self
            .db(move |s| s.get(&id))
            .await
            .map_err(|e| internal(&e))?
            .ok_or_else(unknown)?;
        let mut attempts = self
            .db(move |s| s.attempts(&daemon))
            .await
            .map_err(|e| internal(&e))?;
        if attempts.is_empty() {
            return Ok(ServerBody::StartAttempt {
                steps: Vec::new(),
                failure: row.failure,
            });
        }
        let latest = attempts.remove(0);
        let done: Vec<Step> = serde_json::from_str(&latest.steps).unwrap_or_default();
        let mut steps: Vec<StartStepRow> = done
            .into_iter()
            .map(|step| StartStepRow {
                step,
                done: true,
                elapsed_ms: 0,
            })
            .collect();
        if let (ProvisionState::Starting { step, .. }, "running") =
            (&row.state, latest.outcome.as_str())
        {
            steps.push(StartStepRow {
                step: *step,
                done: false,
                elapsed_ms: 0,
            });
        }
        let failure: Option<FailureRecord> = row.failure.or(match row.state {
            ProvisionState::Failed { failure } => Some(failure),
            _ => None,
        });
        Ok(ServerBody::StartAttempt { steps, failure })
    }
}

/// Serve provisioning request `body` where this orchestrator may have no service: without one the
/// owner check still holds, every kind is not offered and nothing is listed (FR-024).
pub async fn handle(
    service: Option<&ProvisioningService>,
    role: Role,
    actor: &str,
    body: RequestBody,
) -> Result<ServerBody, ApiError> {
    if let Some(service) = service {
        return service.handle(role, actor, body).await;
    }
    match body {
        RequestBody::ListProvisioners => Ok(ServerBody::Provisioners {
            kinds: ProvisionKind::ALL
                .into_iter()
                .map(|kind| ProvisionerKind {
                    kind,
                    offered: false,
                    reason: Some(DISABLED.to_owned()),
                })
                .collect(),
        }),
        RequestBody::ListProvisionedDaemons => {
            Ok(ServerBody::ProvisionedDaemons { rows: Vec::new() })
        }
        _ if !crate::access::authz::may_provision(role) => Err(ApiError::new(
            ErrorCode::Forbidden,
            format!("only the orchestrator's owner provisions daemons ({NOT_PERMITTED})"),
        )),
        _ => Err(refused("kind_unavailable", DISABLED)),
    }
}
