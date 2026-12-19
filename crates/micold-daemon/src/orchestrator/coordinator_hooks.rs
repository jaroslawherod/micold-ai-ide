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
    Bounds, InstanceSeen, PodCause, PodRecord, PodState, StartFailure, TemplateSeen,
};
use micold_core::orchestrator::provisioning::{KindSettings, ProvisionKind, ProvisionState};
use micold_core::orchestrator::{CoordinatorId, CoordinatorRecord, CoordinatorStore as _};
use micold_core::project_identity::ProjectIdentity;

use super::coordinator_pods::{self, AreaSession, InsertFailure, PodPorts};
use super::coordinator_runtime;
use super::db::provisioned::{Desired, Insert, ProvisionedRow};
use super::directory::LinkDirectory;
use super::provisioning::crd::read_template;
use super::provisioning::{
    CoordinatorOwners, CoordinatorTemplate as Template, ProvisioningService,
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
}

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
        poll: Duration,
    ) {
        let Some(template) = provisioning.coordinator_template() else {
            return;
        };
        let ports = Arc::new(Ports {
            tokens: Arc::downgrade(tokens),
            directory,
            provisioning: Arc::downgrade(provisioning),
            template,
        });
        let hooks = Self {
            ports,
            runtime: tokio::runtime::Handle::current(),
            bounds: Bounds::default(),
            poll,
        };
        tokens.set_coordinator_hooks(Arc::new(hooks));
        provisioning.set_owners(Arc::new(Owners {
            tokens: Arc::downgrade(tokens),
        }));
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
}

/// [`PodPorts`] over the orchestrator.
struct Ports {
    tokens: Weak<TokenService>,
    directory: Weak<dyn LinkDirectory>,
    provisioning: Weak<ProvisioningService>,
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

    async fn session(
        &self,
        coordinator: &str,
        daemon: &str,
        require_existing_area: bool,
    ) -> Result<AreaSession, String> {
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
        let started = coordinator_runtime::start_in_area(
            &*directory,
            Arc::clone(&tokens),
            &record,
            daemon,
            require_existing_area,
        )
        .await
        .map_err(|error| error.message)?;
        coordinator_runtime::write_mirror(&*directory, tokens, &record, daemon).await;
        Ok(started)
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

    fn save<'a>(&'a self, record: &'a PodRecord) -> BoxFuture<'a, Result<bool, String>> {
        Box::pin(async move {
            let tokens = self.tokens()?;
            let record = record.clone();
            tokio::task::spawn_blocking(move || {
                tokens
                    .coordinator_runtime
                    .put_if(&record, PodState::Starting)
            })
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

    fn start_session<'a>(
        &'a self,
        coordinator: &'a str,
        daemon: &'a str,
        require_existing_area: bool,
    ) -> BoxFuture<'a, Result<AreaSession, String>> {
        Box::pin(self.session(coordinator, daemon, require_existing_area))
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
