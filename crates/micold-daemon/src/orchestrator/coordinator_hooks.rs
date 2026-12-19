//! The adapter between M12a's coordinators and the start of their dedicated pods (#2460 M2,
//! research R1, plan *Design* 4): [`CoordinatorHooks`] is the one call `create_coordinator` makes
//! after its commit, and [`DedicatedPods`] is its implementation over the orchestrator's stores,
//! the provisioning service and the link directory, driving [`coordinator_pods::run`] through
//! [`PodPorts`]. [`Owners`] tells the provisioning service which daemon is a coordinator's
//! (FR-015). Everything here holds the token service and the directory weakly: the token
//! service holds the hooks.

use std::sync::{Arc, Weak};
use std::time::Duration;

use futures_util::future::BoxFuture;
use micold_core::client_api::messages::{DaemonStatus, ProvisionedCoordinator};
use micold_core::daemon_instance::spec::{settings_for, Role as InstanceRole};
use micold_core::github_url::RepoIdentity;
use micold_core::orchestrator::coordinator_pod::{
    Bounds, BriefingKind, InstanceSeen, PodCause, PodRecord, PodState, SessionAnswer, StartFailure,
    TemplateSeen,
};
use micold_core::orchestrator::enroll::EnrollmentService;
use micold_core::orchestrator::provisioning::{KindSettings, ProvisionKind, ProvisionState};
use micold_core::orchestrator::{Briefing, UnitRecord, UnitState, UnitStore as _};
use micold_core::orchestrator::{CoordinatorId, CoordinatorRecord, CoordinatorStore as _};
use micold_core::project_identity::ProjectIdentity;

use super::coordinator_pods::{self, Answered, InsertFailure, PodPorts, SessionStart};
use super::coordinator_runtime;
use super::db::provisioned::{Desired, Insert, ProvisionedRow};
use super::directory::LinkDirectory;
use super::provisioning::crd::read_template;
use super::provisioning::{
    CoordinatorOwners, CoordinatorTemplate as Template, ProvisioningService, Refusal,
};
use super::tokens::TokenService;

/// How often a starting coordinator is looked at.
pub const POLL: Duration = Duration::from_secs(2);

/// What the coordinator store tells the runtime (research R1).
pub trait CoordinatorHooks: Send + Sync {
    /// `create_coordinator` committed `coordinator`; called on the store's blocking thread.
    fn created(&self, coordinator: &str);
    /// `start_coordinator` began a new series for `coordinator`: drive it.
    fn restarted(&self, coordinator: &str);
    /// `remove_coordinator` wrote `removing`: release the dedicated instance `instance` (FR-007),
    /// cancelling a start in flight, and resolve once its row is gone or cannot be removed.
    fn release<'a>(&'a self, instance: &'a str) -> BoxFuture<'a, ()>;
}

/// How many times a release asks again while a start task's start is still being taken.
const RELEASE_TRIES: u32 = 20;

/// Dedicated pods for created coordinators, from the template `template` (FR-001, FR-003).
pub struct DedicatedPods {
    ports: Arc<Ports>,
    runtime: tokio::runtime::Handle,
    bounds: Bounds,
    poll: Duration,
}

impl DedicatedPods {
    /// The hooks of `tokens`, starting pods through `provisioning` from its coordinator template;
    /// installed in `tokens` and, as the owner lookup, in `provisioning`. Nothing is installed
    /// when the backend makes no dedicated pods (US1.4). Call it inside the runtime.
    pub fn install(
        tokens: &Arc<TokenService>,
        directory: Weak<dyn LinkDirectory>,
        provisioning: &Arc<ProvisioningService>,
        enrollment: Option<&Arc<EnrollmentService>>,
        poll: Duration,
    ) {
        let Some(template) = provisioning.coordinator_template() else {
            return;
        };
        let bounds = Bounds {
            relink: i64::try_from(template.relink_secs).unwrap_or(i64::MAX),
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
            runtime: tokio::runtime::Handle::current(),
            bounds,
            poll,
        });
        tokens.set_coordinator_hooks(Arc::clone(&hooks) as Arc<dyn CoordinatorHooks>);
        hooks.reconcile_on_start(Arc::clone(tokens));
        provisioning.set_owners(Arc::new(Owners {
            tokens: Arc::downgrade(tokens),
        }));
    }

    /// FR-014: every dedicated coordinator found starting, recovering or running when this
    /// orchestrator starts gets its task back; its instance is taken over by the task's first
    /// look (an interrupted start of the same row is started again, uncounted).
    fn reconcile_on_start(self: &Arc<Self>, tokens: Arc<TokenService>) {
        let hooks = Arc::clone(self);
        self.runtime.spawn(async move {
            let rows =
                tokio::task::spawn_blocking(move || tokens.coordinator_runtime.dedicated_live())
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

    fn drive(&self, coordinator: &str) {
        let (ports, coordinator, bounds, poll) = (
            Arc::clone(&self.ports),
            coordinator.to_owned(),
            self.bounds,
            self.poll,
        );
        self.runtime.spawn(async move {
            coordinator_pods::run(&*ports, &coordinator, &bounds, poll).await;
        });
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

    fn release<'a>(&'a self, instance: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let Ok(provisioning) = self.ports.provisioning() else {
                return;
            };
            let supervisor = provisioning.supervisor();
            // A start the task is taking under the removal is cancelled once it shows; the row
            // is removed once nothing runs on it.
            for _ in 0..RELEASE_TRIES {
                supervisor.cancel(instance);
                supervisor.idle(instance).await;
                match supervisor.remove(instance).await {
                    Ok(left) => {
                        if !left.is_empty() {
                            tracing::warn!(
                                instance,
                                ?left,
                                "coordinator removed: left on the cluster"
                            );
                        }
                        break;
                    }
                    Err(Refusal::Unknown) => break,
                    Err(refusal) => {
                        tracing::info!(
                            instance,
                            ?refusal,
                            "coordinator removal: the instance is busy"
                        );
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                }
            }
            provisioning.notify_changed();
        })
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
            (BriefingKind::AfterSessionEnd, _) => {
                let units = self.units_on(coordinator, daemon).await;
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
        let answer = match coordinator_runtime::start_in_area(
            &*directory,
            Arc::clone(&tokens),
            &record,
            daemon,
            start.require_existing_area,
            briefing,
        )
        .await
        {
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

    /// `coordinator`'s running units on `daemon`, with their ids.
    async fn units_on(&self, coordinator: &str, daemon: &str) -> Vec<(UnitRecord, String)> {
        let Ok(tokens) = self.tokens() else {
            return Vec::new();
        };
        let (coordinator, daemon) = (coordinator.to_owned(), daemon.to_owned());
        tokio::task::spawn_blocking(move || {
            let units = tokens.units.units().unwrap_or_else(|error| {
                tracing::warn!(%error, "coordinator pod: the units were not read");
                Vec::new()
            });
            units
                .into_iter()
                .filter(|unit| {
                    unit.daemon == daemon
                        && unit.record.coordinator.as_str() == coordinator
                        && unit.record.state == UnitState::Running
                })
                .map(|unit| {
                    let id = unit.record.id.to_string();
                    (unit.record, id)
                })
                .collect()
        })
        .await
        .unwrap_or_default()
    }

    /// Retire lost instance `id` (FR-010, FR-012, US3.4): its units `stopped` with the daemon
    /// kept on them, its row removed, its daemon id revoked; the briefing after the loss.
    async fn retire_lost(&self, coordinator: &str, id: &str) -> Option<String> {
        let live = self.units_on(coordinator, id).await;
        let mut stopped = Vec::with_capacity(live.len());
        if let Ok(tokens) = self.tokens() {
            let ids: Vec<String> = live.iter().map(|(_, unit)| unit.clone()).collect();
            let set = tokio::task::spawn_blocking(move || {
                for unit in ids {
                    let unit = micold_core::orchestrator::UnitId::new(unit);
                    if let Err(error) = tokens.units.set_state(&unit, UnitState::Stopped) {
                        tracing::warn!(%error, "coordinator pod: a unit was not stopped");
                    }
                }
            });
            let _ = set.await;
        }
        for (mut unit, _) in live {
            unit.state = UnitState::Stopped;
            stopped.push(unit);
        }
        PodPorts::remove_instance(self, id).await;
        self.revoke(id).await;
        let record = self.coordinator(coordinator).await.ok()?;
        Some(Briefing::after_loss(record.name, record.projects, stopped).render())
    }

    /// Revoke daemon `id`, so a returning old daemon is refused at link (US3.4).
    async fn revoke(&self, id: &str) {
        let Some(service) = self.enrollment.as_ref().and_then(Weak::upgrade) else {
            return;
        };
        let Ok(daemon) = id.parse::<micold_core::protocol::routing::WireDaemonId>() else {
            return;
        };
        let now = self.now().max(0).unsigned_abs();
        let revoked = tokio::task::spawn_blocking(move || {
            let actor = micold_core::orchestrator::UserId::new("coordinator")
                .map_err(|error| error.to_string())?;
            service
                .revoke_daemon(&actor, &daemon, "the coordinator's pod was lost", now)
                .map_err(|error| error.to_string())
        })
        .await;
        if let Ok(Err(error)) = revoked {
            tracing::warn!(id, %error, "coordinator pod: the lost daemon was not revoked");
        }
    }
}

/// What a start sees of a provisioned row's state.
fn seen(state: &ProvisionState) -> InstanceSeen {
    match state {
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

    fn load<'a>(&'a self, coordinator: &'a str) -> BoxFuture<'a, Option<PodRecord>> {
        Box::pin(async move {
            let tokens = self.tokens().ok()?;
            let coordinator = coordinator.to_owned();
            let loaded =
                tokio::task::spawn_blocking(move || tokens.coordinator_runtime.get(&coordinator))
                    .await
                    .ok()?;
            loaded.unwrap_or_else(|error| {
                tracing::warn!(%error, "coordinator pod: the runtime row was not read");
                None
            })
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
            Some(row.map_or(InstanceSeen::Absent, |row| seen(&row.state)))
        })
    }

    fn linked<'a>(&'a self, id: &'a str) -> BoxFuture<'a, bool> {
        Box::pin(async move {
            let Ok(directory) = self.directory() else {
                return false;
            };
            directory.list_daemon_details().await.is_ok_and(|daemons| {
                daemons
                    .iter()
                    .any(|d| d.id == id && d.status == DaemonStatus::Online)
            })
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

    fn retire<'a>(&'a self, coordinator: &'a str, id: &'a str) -> BoxFuture<'a, Option<String>> {
        Box::pin(self.retire_lost(coordinator, id))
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
