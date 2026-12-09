//! The client API's provisioning requests (#1957, contracts/client-api.md): owner check, audit,
//! validation, the store and the `Supervisor`, behind one `handle` call.

use std::sync::Arc;

use micold_core::client_api::messages::{
    ErrorCode, ProvisionedSummary, ProvisionerKind, RequestBody, ServerBody, StartStepRow,
};
use micold_core::orchestrator::provisioning::settings;
use micold_core::orchestrator::provisioning::{
    FailureRecord, FieldError, KindSettings, ProvisionKind, ProvisionState, StateKind,
};
use micold_core::orchestrator::{AuditStore, Role, StoreError};
use micold_core::provision::failure::Step;
use tokio::sync::Notify;

use super::audit::{authorize_request, ProvisionAction, RequestRefusal};
use super::supervisor::{Clock, Refusal};
use super::{Availability, EnrollmentMinter, LinkOutcomeSink, Provisioner, Supervisor};
use crate::orchestrator::authz::NOT_PERMITTED;
use crate::orchestrator::db::provisioned::{Desired, Insert, ProvisionedRow, SqlProvisionedStore};
use crate::orchestrator::directory::ApiError;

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
}

fn internal(error: &StoreError) -> ApiError {
    tracing::warn!(%error, "provisioning: the store failed");
    ApiError::new(ErrorCode::Internal, "the provisioning store failed")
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
    let (step, copy_percent) = match &row.state {
        ProvisionState::Starting {
            step, copy_percent, ..
        } => (Some(*step), *copy_percent),
        _ => (None, None),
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
        copy_percent,
        failure,
        daemon_version,
        supported_versions,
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

    /// Resolves when a request changed a row (the feed polls at once).
    pub async fn changed(&self) {
        self.changed.notified().await;
    }

    /// Every provisioned daemon, as the snapshot lists it.
    pub async fn rows(&self) -> Result<Vec<ProvisionedSummary>, StoreError> {
        let rows = self.db(SqlProvisionedStore::list).await?;
        Ok(rows.iter().map(summary_of).collect())
    }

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
            other => return self.not_yet_supported(role, actor, other).await,
        };
        self.changed.notify_one();
        Ok(answer)
    }

    /// Stop, remove, replace and the host key requests: owner-checked and audited, then refused.
    async fn not_yet_supported(
        &self,
        role: Role,
        actor: &str,
        body: RequestBody,
    ) -> Result<ServerBody, ApiError> {
        let (action, daemon) = match body {
            RequestBody::StopProvisionedDaemon { daemon, .. } => (ProvisionAction::Stop, daemon),
            RequestBody::RemoveProvisionedDaemon { daemon, .. } => {
                (ProvisionAction::Remove, daemon)
            }
            RequestBody::ReplaceProvisionedDaemon { daemon } => (ProvisionAction::Replace, daemon),
            RequestBody::ScanHostKey { daemon } => (ProvisionAction::ScanHostKey, daemon),
            RequestBody::ConfirmHostKey { daemon, .. } => (ProvisionAction::ConfirmHostKey, daemon),
            _ => return Err(refused("unsupported", "this request is not served here")),
        };
        self.authorize(role, actor, action, &daemon).await?;
        Err(refused(
            "not_yet_supported",
            "this provisioning request is not supported yet",
        ))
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
        let id = format!("prov-{}", uuid::Uuid::new_v4().simple());
        self.authorize(role, actor, ProvisionAction::Add, &id)
            .await?;
        self.require_offered(settings.kind())?;
        if let Err(fields) = self.check(&name, &settings) {
            return Ok(ServerBody::InvalidSettings { fields });
        }
        let now = (self.clock)();
        let row = ProvisionedRow {
            id: id.clone(),
            name,
            kind: settings.kind(),
            settings,
            desired: Desired::Stopped,
            state: ProvisionState::Stopped,
            attempt: 0,
            failure: None,
            target_ref: None,
            created_by: actor.to_owned(),
            created_at: now,
            updated_at: now,
        };
        let stored = row.clone();
        match self
            .db(move |s| s.insert(&stored))
            .await
            .map_err(|e| internal(&e))?
        {
            Insert::Inserted => Ok(ServerBody::ProvisionedDaemon {
                row: summary_of(&row),
                public_key: None,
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
            public_key: None,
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
                output_tail: Vec::new(),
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
        Ok(ServerBody::StartAttempt {
            steps,
            output_tail: latest.output_tail.lines().map(str::to_owned).collect(),
            failure,
        })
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
        _ if !crate::orchestrator::authz::may_provision(role) => Err(ApiError::new(
            ErrorCode::Forbidden,
            format!("only the orchestrator's owner provisions daemons ({NOT_PERMITTED})"),
        )),
        _ => Err(refused("kind_unavailable", DISABLED)),
    }
}
