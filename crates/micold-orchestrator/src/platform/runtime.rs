//! `micold-daemon orchestrator` (#1724): the second mode of this binary. It binds a local socket,
//! accepts daemon links, keeps a registry of them and lists it. It hosts no session: no
//! `DaemonState`, no supervisor, no PTY. Every decision lives in the pure
//! [`micold_core::fleet::registry::Registry`]; this module wires it to a socket and a clock.
//!
//! A listener only: nothing here dials out (FR-008). Since #1726 it also relays: a client session
//! ([`client`]) sends routed frames, which the [`hub`] carries to the owning daemon's link and back.

use crate::access::audit_log::AuditLog;
use crate::access::handovers_store::SqlHandoverStore;
use crate::access::upstreams::UpstreamService;
use crate::access::{
    auth_check, auth_cli, auth_http, authn, enroll_http, handovers, idp, user_ops,
};
use crate::coordination::daemons::Daemons;
use crate::coordination::operations::judge_report::NoFacts;
use crate::coordination::operations::monitor_unreported;
use crate::coordination::service::CoordinationService;
use crate::coordination::{
    area_backups, coordinator_hooks, main_ci_watch, messages, pr_watch, queue, task_book,
    unit_supervision, worker_pods, worker_proposals, worker_settings,
};
use crate::fleet::daemon_migrations_store::SqlMigrationStore;
use crate::fleet::directory::{ApiError, LinkDirectory};
use crate::fleet::{
    directory, edge_controller, edge_registry, facts, hub, link, link_listener, list, listener_api,
    provisioning, upkeep,
};
use crate::platform::{config, ops, shutdown, store as db, ws};
use crate::sessions::env_notices_store::SqlEnvNoticeStore;
use crate::trackers::host::TokenHolders;
use crate::trackers::replace_token::Replacement;
use crate::trackers::{remove_token, replace_token, tokens};
use crate::workspaces::host::WorkInHand;
use crate::workspaces::service::ProjectService;
use crate::workspaces::setup::SetupHandle;
use crate::workspaces::{map_project_token, update_project};
use std::collections::HashSet;
use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use interprocess::local_socket::traits::tokio::Listener as _;
use micold_core::access::enroll::EnrollmentService;
use micold_core::access::revocation::{NoRevocations, RevocationSource};
use micold_core::access::scoped_credential::SecretToken;
use micold_core::coordination::message::StoredMessage;
use micold_core::coordination::work_order::TaskId;
use micold_core::fleet::endpoint::Endpoint;
use micold_core::fleet::provisioning::settings::KubernetesSettings;
use micold_core::fleet::provisioning::KindSettings;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::registry::{Registry, Snapshot};
use micold_core::fleet::store::RegistryStore;
use micold_core::platform::backend::BindScope;
use micold_core::platform::client_api::messages::{
    GithubTokenRow, ProjectPatch, ProposalOutcome, RegistryProject, RequestBody, RevertOutcome,
    ServerBody, ServerMessage, WorkerSettingsView,
};
use micold_core::platform::daemon_config::DatabaseConfig;
use micold_core::platform::metrics::Metrics;
use micold_core::platform::protocol::messages::{CoordinatorCallError, SecretText};
use micold_core::trackers::github::GhRunner;
use tokio::sync::mpsc;

/// How often a replica reads the revocations other replicas made (#1729 FR-014: within 5 s).
const REVOCATION_POLL: std::time::Duration = std::time::Duration::from_secs(2);

use crate::platform::save::{SaveQueue, SaveWorker};
use crate::platform::state_lock::StateLock;

/// Which mode `micold-daemon` starts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The session daemon, as before.
    Daemon,
    /// The orchestrator.
    Orchestrator,
    /// The daemon listener (#2689).
    Listener,
}

/// The mode the arguments select from the first argument only: `orchestrator` or `listener`.
pub fn parse_mode(args: &[OsString]) -> Mode {
    match args.first().and_then(|arg| arg.to_str()) {
        Some("orchestrator") => Mode::Orchestrator,
        Some("listener") => Mode::Listener,
        _ => Mode::Daemon,
    }
}

/// The two clocks the rules need: a monotonic one for deadlines, the wall one for last seen.
pub trait Clock: Send + Sync {
    /// Monotonic now.
    fn now(&self) -> Instant;
    /// Unix seconds.
    fn wall_secs(&self) -> u64;
}

/// The system's clocks.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn wall_secs(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs())
    }
}

/// What every link task shares.
pub struct Shared {
    registry: Mutex<Registry>,
    clock: Arc<dyn Clock>,
    saves: Arc<SaveQueue>,
    hub: hub::Hub,
    /// Poked when the registry changes, so the client API's feed polls at once (research R8).
    changed: tokio::sync::Notify,
    /// [`ws::ApiOptions::link_checks`], where the orchestrator was started with one.
    link_checks: std::sync::OnceLock<tokio::sync::watch::Receiver<()>>,
    /// Asked at each TLS link handshake (#1730, FR-009); none set means the enrollment service's
    /// revocations (#1729), or [`NoRevocations`] without a CA.
    pub(crate) revocations: std::sync::OnceLock<Arc<dyn RevocationSource>>,
    /// Certificates at connect, renewal and revocation (#1729 M2); none without a CA.
    enrollment: std::sync::OnceLock<Arc<EnrollmentService>>,
    /// Provisioned daemons (#1957); none unless `[provisioning]` enables them.
    provisioning: std::sync::OnceLock<Arc<provisioning::ProvisioningService>>,
    /// The names each daemon reported it no longer passes to sessions (#2175, FR-046), by daemon
    /// id: one item per daemon, replaced by a later notice, never holding a value. Kept here only
    /// without a SQL store; with one, `env_notice_store` keeps them across a restart.
    env_notices: Mutex<std::collections::BTreeMap<String, Vec<String>>>,
    /// The store the notices are kept in until the owner dismisses them (A-F1): a notice is
    /// acknowledged to its daemon only once it is here.
    env_notice_store: std::sync::OnceLock<Arc<Services>>,
    /// The last memory state each daemon pushed (#2383, FR-012), by daemon id; a daemon that has
    /// no memory figures is absent. Held in memory only: a daemon pushes again when it links.
    memories:
        Mutex<std::collections::BTreeMap<String, micold_core::platform::memory::MemorySnapshot>>,
    /// The Claude sign-in state each daemon last reported (#1952), in memory only.
    claude_states: Mutex<
        std::collections::BTreeMap<String, micold_core::sessions::claude_state::ClaudeStateReport>,
    >,
    /// The tokens handed to daemons for work in hand (#2126 M5b, FR-010).
    handovers: handovers::Handovers,
    /// Held shared while a location order reads its token and is delivered, and exclusively while a
    /// token change is told to its holders: an order that read the old value reaches the daemon
    /// before the change does, never after it (#2780).
    pub(crate) token_changes: tokio::sync::RwLock<()>,
    /// The location tasks still to be sent their project's upstream holdings (#2680).
    owed_upstreams: Mutex<HashSet<(String, TaskId)>>,
    /// The tasks handed to daemons and what a daemon restart did to them (#2126 M9, FR-023).
    tasks: task_book::TaskBook,
    /// The `Edge` resources and their links (#2051).
    edges: Arc<edge_registry::EdgeRegistry>,
    /// The figures `/metrics` reports (#1742), shared with the ops and client API listeners.
    metrics: Arc<Metrics>,
    /// The drain every listener and connection task follows (#1742, FR-007).
    shutdown: shutdown::Shutdown,
    /// What each daemon last reported of its headroom (#2452), in memory only.
    facts: facts::FactsBook,
    /// The coordinators' area backups on their way to the store (#2460 M4).
    area_backups: area_backups::AreaBackups,
    /// The restart ladders of the running units (#2286 M9, M10).
    pub(crate) unit_supervision: Arc<unit_supervision::UnitSupervisor>,
}

impl Shared {
    pub(crate) fn new(
        clock: Arc<dyn Clock>,
        registry: Registry,
        saves: Arc<SaveQueue>,
        metrics: Arc<Metrics>,
    ) -> Self {
        Self {
            registry: Mutex::new(registry),
            clock,
            saves,
            hub: hub::Hub::default(),
            changed: tokio::sync::Notify::new(),
            link_checks: std::sync::OnceLock::new(),
            revocations: std::sync::OnceLock::new(),
            enrollment: std::sync::OnceLock::new(),
            provisioning: std::sync::OnceLock::new(),
            env_notices: Mutex::default(),
            env_notice_store: std::sync::OnceLock::new(),
            memories: Mutex::default(),
            claude_states: Mutex::default(),
            handovers: handovers::Handovers::default(),
            token_changes: tokio::sync::RwLock::new(()),
            owed_upstreams: Mutex::default(),
            tasks: task_book::TaskBook::default(),
            edges: Arc::default(),
            metrics,
            shutdown: shutdown::Shutdown::default(),
            facts: facts::FactsBook::default(),
            area_backups: area_backups::AreaBackups::default(),
            unit_supervision: Arc::default(),
        }
    }

    /// This orchestrator drains with `shutdown` (a test's own, or the process's).
    fn with_shutdown(mut self, shutdown: shutdown::Shutdown) -> Self {
        self.shutdown = shutdown;
        self
    }

    /// What says that a link is to be checked now, if anything does.
    pub(crate) fn link_checks(&self) -> Option<tokio::sync::watch::Receiver<()>> {
        self.link_checks.get().cloned()
    }

    /// The drain this orchestrator follows (#1742).
    pub(crate) fn shutdown(&self) -> &shutdown::Shutdown {
        &self.shutdown
    }

    /// The `Edge` resources and their links (#2051).
    pub(crate) fn edges(&self) -> &Arc<edge_registry::EdgeRegistry> {
        &self.edges
    }

    /// What each daemon last reported of its headroom (#2452).
    pub(crate) fn facts(&self) -> &facts::FactsBook {
        &self.facts
    }

    /// The coordinators' area backups not yet stored (#2460 M4).
    pub(crate) fn area_backups(&self) -> &area_backups::AreaBackups {
        &self.area_backups
    }

    /// The figures `/metrics` reports (#1742).
    pub(crate) fn metrics(&self) -> &Arc<Metrics> {
        &self.metrics
    }

    /// The tokens handed to daemons for work in hand.
    pub(crate) fn handovers(&self) -> &handovers::Handovers {
        &self.handovers
    }

    /// The location tasks, by daemon, still owed their upstream holdings (#2680).
    pub(crate) fn owed_upstreams(&self) -> std::sync::MutexGuard<'_, HashSet<(String, TaskId)>> {
        self.owed_upstreams
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The tasks handed to daemons (#2126 M9).
    pub(crate) fn tasks(&self) -> &task_book::TaskBook {
        &self.tasks
    }

    /// The domain services, once the orchestrator keeps its state in a store.
    pub(crate) fn services(&self) -> Option<&Arc<Services>> {
        self.env_notice_store.get()
    }

    /// A session summary read from `daemon` goes through the unit ladder (#2286 M9). Without a
    /// store there are no units, so nothing is done.
    pub(crate) fn observe_unit(
        &self,
        daemon: &str,
        summary: &micold_core::platform::protocol::messages::SessionSummary,
    ) -> unit_supervision::UnitAction {
        let Some(services) = self.services() else {
            return unit_supervision::UnitAction::None;
        };
        let env = messages::MessageEnv {
            messages: &*services.coordination.messages,
            units: &*services.coordination.units,
            now: services.coordination.now(),
        };
        let telling = unit_supervision::Telling {
            outbox: &services.coordination.outbox,
            about: &|unit| {
                let facts = self.facts().of(&unit.daemon);
                let starts = facts.and_then(|held| held.facts.measured.pod_starts);
                crate::coordination::queue::about(&services.coordination, unit, starts)
            },
            look_up: &|unit, key| {
                start_lookup(
                    Arc::clone(&self.unit_supervision),
                    Arc::clone(&services.coordination),
                    unit.clone(),
                    key.to_owned(),
                    LookupSources::of_github(),
                );
            },
            seen_down: &|unit| {
                if let Err(error) = services.coordination.queue.set_seen_down(unit, true) {
                    tracing::warn!(%unit, %error, "a new start of a failed worker was not noted");
                }
            },
            ran: &|unit, run| {
                let noted = services.coordination.queue.note_run(unit, run);
                if let Err(error) = &noted {
                    tracing::warn!(%unit, %error, "the run of a worker's session was not noted");
                }
                noted.is_ok()
            },
        };
        self.unit_supervision
            .observe(&env, &telling, daemon, summary)
    }

    /// Keep the notices in `tokens`' store from now on (#2175, FR-046). A second call changes
    /// nothing.
    pub(crate) fn keep_env_notices_in(&self, services: Arc<Services>) {
        let _ = self.env_notice_store.set(services);
    }

    /// Keep the names `daemon` reported until its owner dismisses them (FR-046), in the store
    /// when there is one. **Blocking**: the store is written. An error means the notice is not
    /// kept, so the daemon must not be told it was.
    pub(crate) fn note_env_notice(
        &self,
        daemon: &str,
        names: Vec<String>,
    ) -> Result<(), micold_core::fleet::store::StoreError> {
        match self.env_notice_store.get() {
            Some(services) => services.env_notices.put(daemon, &names),
            None => {
                self.env_notices
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .insert(daemon.to_owned(), names);
                Ok(())
            }
        }
    }

    /// The names each daemon reported and its owner has not dismissed. **Blocking.** A store
    /// that cannot be read is logged and shows none.
    pub(crate) fn env_notices(&self) -> std::collections::BTreeMap<String, Vec<String>> {
        match self.env_notice_store.get() {
            Some(services) => services.env_notices.all().unwrap_or_else(|e| {
                tracing::warn!(error = %e, "the environment notices could not be read");
                std::collections::BTreeMap::default()
            }),
            None => self
                .env_notices
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone(),
        }
    }

    /// Keep the memory state `daemon` pushed; `None` clears it (no figures on that host).
    pub(crate) fn note_memory(
        &self,
        daemon: &str,
        snapshot: Option<micold_core::platform::memory::MemorySnapshot>,
    ) {
        let mut held = self
            .memories
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match snapshot {
            Some(s) => {
                held.insert(daemon.to_owned(), s);
            }
            None => {
                held.remove(daemon);
            }
        }
    }

    /// Keep the Claude sign-in state `daemon` reported (#1952).
    pub(crate) fn note_claude_state(
        &self,
        daemon: &str,
        report: micold_core::sessions::claude_state::ClaudeStateReport,
    ) {
        self.claude_states
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(daemon.to_owned(), report);
    }

    /// The Claude sign-in state each daemon last reported.
    pub(crate) fn claude_states(
        &self,
    ) -> std::collections::BTreeMap<String, micold_core::sessions::claude_state::ClaudeStateReport>
    {
        self.claude_states
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// The memory state each daemon last pushed.
    pub(crate) fn memories(
        &self,
    ) -> std::collections::BTreeMap<String, micold_core::platform::memory::MemorySnapshot> {
        self.memories
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Forget the notice of `daemon`: its owner has seen it, or the daemon is forgotten.
    /// **Blocking.**
    pub(crate) fn dismiss_env_notice(
        &self,
        daemon: &str,
    ) -> Result<(), micold_core::fleet::store::StoreError> {
        match self.env_notice_store.get() {
            Some(services) => services.env_notices.dismiss(daemon),
            None => {
                self.env_notices
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .remove(daemon);
                Ok(())
            }
        }
    }

    /// The revocation source TLS links are checked against: the one a link listener set, else
    /// #1729's revocation store behind the enrollment service, else none.
    pub(crate) fn revocations(&self) -> &dyn RevocationSource {
        if let Some(source) = self.revocations.get() {
            return source.as_ref();
        }
        match self.enrollment.get() {
            Some(service) => service.as_ref(),
            None => &NoRevocations,
        }
    }

    /// Check certificates on links, renew them and close revoked daemons' links with `service`
    /// (#1729 M2). Spawns the 2 s revocation poll and the hub's revocation watch, which end when
    /// this orchestrator is dropped. A second call changes nothing.
    pub(crate) fn attach_enrollment(self: &Arc<Self>, service: Arc<EnrollmentService>) {
        if self.enrollment.set(Arc::clone(&service)).is_err() {
            return;
        }
        hub::watch_revocations(Arc::downgrade(self), service.revocations().subscribe());
        let weak = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut every = tokio::time::interval(REVOCATION_POLL);
            loop {
                every.tick().await;
                if weak.strong_count() == 0 {
                    return;
                }
                let service = Arc::clone(&service);
                let polled = tokio::task::spawn_blocking(move || service.poll_revocations()).await;
                if let Ok(Err(e)) = polled {
                    tracing::warn!(error = %e, "revocation poll failed");
                }
            }
        });
    }

    /// Serve provisioned daemons with `service`; a second call changes nothing.
    pub(crate) fn attach_provisioning(&self, service: Arc<provisioning::ProvisioningService>) {
        let _ = self.provisioning.set(service);
    }

    /// The provisioning service, when provisioning is enabled.
    pub(crate) fn provisioning(&self) -> Option<&Arc<provisioning::ProvisioningService>> {
        self.provisioning.get()
    }

    /// The enrollment service, when this orchestrator has a CA.
    pub(crate) fn enrollment(&self) -> Option<&Arc<EnrollmentService>> {
        self.enrollment.get()
    }

    /// Hand the snapshot a mutating registry call returned, after the lock is released, to the
    /// one saving thread, which writes the newest one it has and skips an older one. This never
    /// waits for the disk. A failure is logged to stderr there: the registry in memory stays right
    /// and the next change tries again (FR-004).
    pub(crate) fn save(&self, snapshot: Option<Snapshot>) {
        if let Some(snapshot) = snapshot {
            self.saves.offer(snapshot);
            self.changed.notify_one();
        }
    }

    /// [`Self::save`] without waking the client API's feed: for a change no client lists (the
    /// last-seen second, BUG-2213).
    pub(crate) fn save_quietly(&self, snapshot: Option<Snapshot>) {
        if let Some(snapshot) = snapshot {
            self.saves.offer(snapshot);
        }
    }

    /// Run a mutating registry call that returns `(answer, snapshot)`, then save the snapshot
    /// with the lock released.
    pub(crate) fn update<T>(&self, call: impl FnOnce(&mut Registry) -> (T, Option<Snapshot>)) -> T {
        let (answer, snapshot) = call(&mut self.registry());
        self.save(snapshot);
        answer
    }

    /// The registry. The guard is never held across an `.await`.
    pub(crate) fn registry(&self) -> MutexGuard<'_, Registry> {
        self.registry
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The routes and queues of the links and client sessions.
    pub(crate) fn hub(&self) -> &hub::Hub {
        &self.hub
    }

    /// Resolves once the registry changed since the last call returned.
    pub(crate) async fn changed(&self) {
        self.changed.notified().await;
    }

    pub(crate) fn now(&self) -> Instant {
        self.clock.now()
    }

    pub(crate) fn wall_secs(&self) -> u64 {
        self.clock.wall_secs()
    }
}

/// Run the orchestrator where `config` says until the process is stopped, on the store
/// `database` names (FR-009); with no `[database]` table that is the SQLite file under the data
/// directory.
pub async fn run(
    config: config::OrchestratorConfig,
    database: Option<DatabaseConfig>,
) -> io::Result<()> {
    // One set of figures for every listener (#1742): served by the ops listener only.
    let metrics = Arc::new(Metrics::default());
    // The first SIGTERM or SIGINT starts the drain; the handlers are installed now, before any
    // listener serves, so an early signal is held for it (#1742, FR-007).
    let shutdown = shutdown::Shutdown::default();
    let ops = match config.ops_addr {
        Some(addr) => Some(Ops::bind(addr, Arc::clone(&metrics)).await?),
        None => None,
    };
    let enroll_host = config.enroll_host();
    let enroll = match (config.enroll_listen, enroll_host) {
        (Some(addr), Some(host)) => Some(
            enroll_http::EnrollListener::bind(
                addr,
                enroll_http::EnrollSettings {
                    data_dir: config.data_dir.clone(),
                    host,
                    lifetime: config.cert_lifetime,
                    public_url: config.public_url.clone(),
                },
            )
            .await?,
        ),
        _ => None,
    };
    let api = match config.api_addr {
        Some(addr) => {
            let mut api = ApiListener::bind(addr, config.allow_origins).await?;
            api.options.metrics = Arc::clone(&metrics);
            api.options.limits = config.limits;
            Some(api)
        }
        None => None,
    };
    let link = match &config.link_listener {
        Some(settings) => Some(link_listener::LinkListener::bind(settings).await?),
        None => None,
    };
    let auth = AuthParts {
        settings: config.auth,
        data_dir: config.data_dir.clone(),
        provisioning: config.provisioning,
    };
    // The data lock is taken after the ops listener serves `/healthz` and before any state is
    // read (#2309, FR-015, research D3): a replacement waits here, not ready, for the process it
    // replaces to be gone.
    let data_dir = config.data_dir;
    let kanban = config.kanban;
    let opened = async move {
        let lock_path = data_dir.join(DATA_LOCK_FILE);
        let lock = tokio::task::spawn_blocking(move || {
            micold_daemon::platform::data_lock::DataLock::acquire(&lock_path)
        })
        .await
        .map_err(io::Error::other)??;
        let opened = open_store(
            database,
            data_dir,
            Arc::new(SystemClock),
            Some(StateLock::new(lock)),
        )
        .await?;
        // The board's defaults (#2814, FR-011), before anything reads a limit.
        opened.services.coordination.queue.set_kanban(kanban);
        Ok(opened)
    };
    if let Some(ops) = &ops {
        shutdown.report_to(Arc::clone(&ops.readiness), Arc::clone(&metrics));
    } else {
        shutdown.on_drain({
            let metrics = Arc::clone(&metrics);
            move || metrics.set_shutting_down()
        });
    }
    shutdown.watch_process()?;
    run_ops_first(
        config.endpoint,
        ops,
        api,
        enroll,
        link,
        auth,
        opened,
        shutdown,
    )
    .await
}

/// Set by `--edge-controller` (#2051): this orchestrator reads `Edge` resources and writes their status.
static EDGE_CONTROLLER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether `--edge-controller` is among `args`, and `args` without it, in order.
fn take_edge_flag(args: &[OsString]) -> (bool, Vec<OsString>) {
    let rest: Vec<OsString> = args
        .iter()
        .filter(|arg| *arg != "--edge-controller")
        .cloned()
        .collect();
    (rest.len() != args.len(), rest)
}

/// The client API's listener (#1732), bound, and who may use it.
pub struct ApiListener {
    /// The bound listener.
    pub listener: tokio::net::TcpListener,
    /// The origins allowed to open `/api/ws`.
    pub allow: micold_core::platform::client_api::origin::OriginAllowList,
    /// Its timings.
    pub options: ws::ApiOptions,
}

impl ApiListener {
    /// Bind `addr` for the origins `allow` names, with the default timings.
    pub async fn bind(
        addr: std::net::SocketAddr,
        allow: micold_core::platform::client_api::origin::OriginAllowList,
    ) -> io::Result<Self> {
        let listener = tokio::net::TcpListener::bind(addr).await.map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("cannot bind the client API listener on {addr}: {e}"),
            )
        })?;
        Ok(Self {
            listener,
            allow,
            options: ws::ApiOptions::default(),
        })
    }
}

/// Start the ops listener, then wait for `opened` and serve: a probe sees 200 on `/healthz` and
/// 503 on `/readyz` (rather than a hang or a refusal) while the store opens.
#[allow(clippy::too_many_arguments)] // the listeners `run` bound, each optional, and the drain
async fn run_ops_first(
    endpoint: Endpoint,
    ops: Option<Ops>,
    api: Option<ApiListener>,
    enroll: Option<enroll_http::EnrollListener>,
    link: Option<link_listener::LinkListener>,
    auth: AuthParts,
    opened: impl std::future::Future<Output = io::Result<Opened>>,
    shutdown: shutdown::Shutdown,
) -> io::Result<()> {
    let running = ops.map(Ops::start);
    let opened = opened.await?;
    let mut api = api;
    let _test_control = match api.as_mut() {
        Some(api) if api.options.authenticator.is_none() => {
            start_authn(api, &opened, &auth).await?
        }
        _ => None,
    };
    let listener_slot = enroll
        .as_ref()
        .map(enroll_http::EnrollListener::listener_slot);
    let returning_slot = enroll
        .as_ref()
        .map(enroll_http::EnrollListener::returning_slot);
    let enrollment = match enroll {
        Some(enroll) => Some(
            enroll
                .start(
                    Arc::clone(&opened.handle),
                    TenantId::default(),
                    shutdown.clone(),
                )
                .await?,
        ),
        None => None,
    };
    let provisioning = match (&enrollment, auth.provisioning.enabled) {
        (Some(service), true) => {
            build_provisioning(
                service,
                &opened.handle,
                &auth.provisioning,
                listener_slot,
                returning_slot,
            )
            .await
        }
        (None, true) => {
            tracing::warn!(
                "provisioning: enabled, but the orchestrator has no enrollment listener \
                 (--enroll-listen) to mint daemon tokens; no kind is offered"
            );
            None
        }
        _ => None,
    };
    let served = serve_all(
        endpoint,
        Arc::new(SystemClock),
        opened.store,
        running,
        api,
        Some(opened.services),
        enrollment,
        provisioning,
        link,
        shutdown.clone(),
    )
    .await;
    // After the last write (research R7): connections and the saving thread are done. Only now
    // does the watchdog stand down, so a write or the pool's close that hangs is still cut off at
    // the deadline.
    opened.handle.close().await;
    shutdown.finished();
    served
}

/// The provisioning service over the open store, for an orchestrator with a CA (#1957): its
/// enrollment tokens are minted through `enrollment`. The backend `settings.backend` names is the
/// only provisioner (#2689, FR-015); with the `crd` backend and a listener credential the
/// enrollment listener's `/listener/v1` is attached to `listener_slot`. The daemons it has rows of may
/// come back after an expiry (#3064), through `returning_slot`.
async fn build_provisioning(
    enrollment: &Arc<EnrollmentService>,
    handle: &Arc<db::StoreHandle>,
    settings: &config::ProvisioningSettings,
    listener_slot: Option<enroll_http::ListenerSlot>,
    returning_slot: Option<enroll_http::ReturningSlot>,
) -> Option<Arc<provisioning::ProvisioningService>> {
    let tenant = TenantId::default();
    let endpoints = enrollment.endpoints()?.clone();
    let clock: provisioning::Clock = Arc::new(|| SystemClock.wall_secs());
    let links = Arc::new(provisioning::LinkOutcomeSink::new());
    let actor = micold_core::access::auth::UserId::new("provisioning").ok()?;
    let minter: Arc<dyn provisioning::EnrollmentMinter> =
        Arc::new(provisioning::ServiceMinter::new(
            Arc::clone(enrollment),
            endpoints.clone(),
            actor,
            Arc::clone(&clock),
        ));
    let rows = Arc::new(crate::fleet::provisioned_store::SqlProvisionedStore::new(
        Arc::clone(handle),
        tenant.clone(),
    ));
    if let Some(slot) = returning_slot {
        let _ = slot.set(returning(&rows));
    }
    let of_worker = Arc::new(
        crate::coordination::worker_pods_store::SqlWorkerPodStore::new(
            Arc::clone(handle),
            tenant.clone(),
        ),
    );
    let provisioners: Vec<Arc<dyn provisioning::Provisioner>> = provisioner_for(
        settings,
        &endpoints.enroll_url,
        Arc::clone(&clock),
        of_worker,
    )
    .await
    .into_iter()
    .collect();
    let crd = settings.backend == config::Backend::Crd && !provisioners.is_empty();
    if settings.backend == config::Backend::Crd {
        attach_listener_api(settings, listener_slot, &rows, enrollment, &minter);
    }
    let service = Arc::new(provisioning::ProvisioningService::new(
        rows,
        provisioners,
        minter,
        links,
        Arc::new(crate::access::audit_store::SqlAuditStore::new(
            Arc::clone(handle),
            tenant,
        )),
        clock,
    ));
    // #3074: the orchestrator makes the user's daemon by itself.
    if let Some(made) = user_daemon(settings, e2e_switch(E2E_NO_USER_DAEMON)) {
        service.set_user_daemon(made);
    }
    // Created coordinators get a daemon of their own from the template (#2460, FR-001, R7).
    let namespace = settings.pod_namespace.as_deref();
    if let Some(namespace) = own_pods_namespace(crd, namespace, e2e_switch(E2E_SHARED_COORDINATORS))
    {
        if let Ok(client) = kube::Client::try_default().await {
            service.set_coordinator_template(provisioning::CoordinatorTemplate {
                api: Arc::new(provisioning::crd::KubeTemplates::new(
                    client.clone(),
                    namespace,
                )),
                instances: Arc::new(provisioning::crd::KubeInstances::new(
                    client.clone(),
                    namespace,
                )),
                settings: Arc::new(provisioning::worker_settings::KubeWorkerSettings::new(
                    client, namespace,
                )),
                name: settings.crd_template.clone(),
                relink_secs: settings.coordinator_relink_secs,
                on_unlinked: settings.coordinator_on_unlinked,
            });
        }
    }
    Some(service)
}

/// Who may come back after an expiry (#3064): a daemon with a row in `rows` that is asked to run. A
/// row that cannot be read is nobody's.
pub fn returning(
    rows: &Arc<crate::fleet::provisioned_store::SqlProvisionedStore>,
) -> Arc<enroll_http::Returning> {
    use crate::fleet::provisioned_store::Desired;
    let rows = Arc::clone(rows);
    Arc::new(move |id| matches!(rows.get(id), Ok(Some(row)) if row.desired == Desired::Running))
}

/// Where the daemons that coordinators and their workers get of their own run: the orchestrator's
/// namespace under the `crd` backend. `None` leaves both on the daemons there already are, as does
/// `shared` ([`E2E_SHARED_COORDINATORS`]).
fn own_pods_namespace(crd: bool, pod_namespace: Option<&str>, shared: bool) -> Option<&str> {
    pod_namespace.filter(|_| crd && !shared)
}

/// The settings of the daemon that the orchestrator makes by itself (#3074, FR-011): the install's
/// image and the sizes of the guide's example. The `crd` backend reads its template instead. `None`
/// with `none` ([`E2E_NO_USER_DAEMON`]).
fn user_daemon(settings: &config::ProvisioningSettings, none: bool) -> Option<KindSettings> {
    let made = KubernetesSettings {
        image: settings.pod_image.clone().unwrap_or_default(),
        storage_size: "10Gi".to_owned(),
        storage_class: None,
        cpu_milli: 2000,
        cpu_limit_milli: None,
        memory_bytes: 4 << 30,
        memory_limit_bytes: None,
        allowed_secrets: Vec::new(),
        project_repo: None,
    };
    (!none).then_some(KindSettings::Kubernetes(made))
}

/// The kind e2e's switch that leaves coordinators without a daemon of their own (#2838): its
/// coordinator suite starts each one on a daemon it chose.
const E2E_SHARED_COORDINATORS: &str = "MICOLD_E2E_SHARED_COORDINATORS";
/// The kind e2e's switch that leaves an install without the daemon it would make by itself (#3074):
/// its suites count daemons and a template's places.
const E2E_NO_USER_DAEMON: &str = "MICOLD_E2E_NO_USER_DAEMON";

/// Whether the kind e2e's switch `name` is set. Only an `auth-test-control` build, never a release
/// image, reads it.
fn e2e_switch(name: &str) -> bool {
    cfg!(feature = "auth-test-control") && std::env::var_os(name).is_some()
}

/// Serve `/listener/v1` on the enrollment listener when the chart mounted the listener
/// credential (FR-006); otherwise the listener gets no tokens and reports it on each instance.
fn attach_listener_api(
    settings: &config::ProvisioningSettings,
    slot: Option<enroll_http::ListenerSlot>,
    rows: &Arc<crate::fleet::provisioned_store::SqlProvisionedStore>,
    enrollment: &Arc<EnrollmentService>,
    minter: &Arc<dyn provisioning::EnrollmentMinter>,
) {
    let (Some(slot), Some(file)) = (slot, settings.listener_credential_file.as_ref()) else {
        tracing::warn!("provisioning: no listener credential, /listener/v1 is not served");
        return;
    };
    let credential = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) => {
            tracing::warn!(path = %file.display(), %error, "provisioning: cannot read the listener credential");
            return;
        }
    };
    let lookup = Arc::new(listener_api::StoreLookup::new(
        Arc::clone(rows),
        Arc::clone(enrollment),
    ));
    let api = listener_api::ListenerApi::new(&credential, lookup, Arc::clone(minter));
    let _ = slot.set(Arc::new(api));
}

/// The one provisioner of this deployment (FR-015): `crd` (default) over the in-cluster
/// `DaemonInstance` API, or `pod`; `None` when the cluster cannot be reached.
async fn provisioner_for(
    settings: &config::ProvisioningSettings,
    enroll_url: &str,
    clock: provisioning::Clock,
    of_worker: Arc<dyn provisioning::worker_settings::SettingsOfWorker>,
) -> Option<Arc<dyn provisioning::Provisioner>> {
    match settings.backend {
        config::Backend::Pod => pod_provisioner(settings, enroll_url),
        config::Backend::Crd => crd_provisioner(settings, clock, of_worker).await,
    }
}

/// The `crd` provisioner in the sessions namespace, over the in-cluster client.
async fn crd_provisioner(
    settings: &config::ProvisioningSettings,
    clock: provisioning::Clock,
    of_worker: Arc<dyn provisioning::worker_settings::SettingsOfWorker>,
) -> Option<Arc<dyn provisioning::Provisioner>> {
    use crate::fleet::provisioning::crd::{CrdBounds, CrdProvisioner, KubeInstances};
    let namespace = settings.pod_namespace.as_deref()?;
    let client = match kube::Client::try_default().await {
        Ok(client) => client,
        Err(error) => {
            tracing::warn!(%error, "provisioning: no cluster client, the crd kind is not offered");
            return None;
        }
    };
    let lease = crate::fleet::listener::lease::KubeLease::new(
        client.clone(),
        namespace,
        &settings.listener_lease,
    );
    let provisioner = CrdProvisioner::new(
        Arc::new(KubeInstances::new(client, namespace)),
        Arc::new(lease),
        &settings.crd_template,
        CrdBounds {
            enrol: std::time::Duration::from_secs(settings.crd_enrol_secs),
            ..CrdBounds::default()
        },
        clock,
    );
    Some(Arc::new(provisioner.with_settings(of_worker)))
}

/// The pod provisioner over the in-cluster API, when the settings name the sessions namespace and
/// the daemon's URL and the pod has a service account token (FR-024: otherwise none is offered).
fn pod_provisioner(
    settings: &config::ProvisioningSettings,
    enroll_url: &str,
) -> Option<Arc<dyn provisioning::Provisioner>> {
    use crate::fleet::provisioning::{cluster_rest::RestCluster, pod};
    let namespace = settings.pod_namespace.as_deref()?;
    let Some(advertise_url) = settings.advertise_url.as_deref() else {
        tracing::warn!("provisioning: no advertise URL, the pod kind is not offered");
        return None;
    };
    let cluster = RestCluster::in_cluster(namespace);
    let availability = pod::availability(Some(namespace), cluster.is_some());
    let Some(cluster) = cluster else {
        tracing::warn!(reason = ?availability, "provisioning: the pod kind is not offered");
        return None;
    };
    let config = pod::PodConfig::new(namespace, advertise_url, enroll_url, availability);
    Some(pod::PodProvisioner::new(Arc::new(cluster), config))
}

/// What [`run_ops_first`] needs to build the sign-in and provisioning services once the store is
/// open.
struct AuthParts {
    settings: config::AuthSettings,
    data_dir: PathBuf,
    provisioning: config::ProvisioningSettings,
}

/// Give `api` the production authenticator and the `/auth/*` service over `opened`'s store
/// (#1733): every socket then needs a token signed by this orchestrator. Returns what must stay
/// alive for the e2e hook, when it is enabled.
async fn start_authn(
    api: &mut ApiListener,
    opened: &Opened,
    auth: &AuthParts,
) -> io::Result<Option<tokio::task::JoinHandle<()>>> {
    use micold_core::access::audit::AuditStore;
    use micold_core::access::signin::TokenIssuer;

    let keys = auth.settings.signing_keys(&auth.data_dir)?;
    let issuer = Arc::new(TokenIssuer::new(
        keys,
        auth.settings.access_ttl,
        auth.settings.refresh_ttl,
    ));
    let store: Arc<dyn micold_core::access::auth::AuthStore> =
        Arc::new(crate::access::auth_store::SqlAuthStore::new(
            Arc::clone(&opened.handle),
            TenantId::default(),
        ));
    let audit: Arc<dyn AuditStore> = Arc::new(crate::access::audit_store::SqlAuditStore::new(
        Arc::clone(&opened.handle),
        TenantId::default(),
    ));
    let clock: Arc<dyn Fn() -> u64 + Send + Sync> = Arc::new(authn::unix_now);
    let authenticator = Arc::new(authn::TokenAuthenticator::new(
        Arc::clone(&issuer),
        Arc::clone(&store),
        Arc::clone(&clock),
    ));
    let loopback = api
        .listener
        .local_addr()
        .map(|addr| addr.ip().is_loopback())?;
    let mut providers = Vec::new();
    for provider in &auth.settings.providers {
        let callback = auth.settings.callback_url.clone().unwrap_or_default();
        providers.push(Arc::new(idp::IdpClient::new(provider.clone(), callback)?));
    }
    if !providers.is_empty() {
        arm_bootstrap(&store, auth.settings.bootstrap_code_file.as_deref()).await?;
    }
    let audit_hook = Arc::clone(&audit);
    let http = auth_http::AuthHttp::new(
        issuer,
        Arc::clone(&store),
        audit,
        api.allow.clone(),
        loopback,
        clock,
    )
    .with_sign_in(auth_http::SignIn {
        providers,
        redirect_uris: auth.settings.redirect_uris.clone(),
        flow_ttl: auth.settings.flow_ttl,
        rate_limit_per_minute: auth.settings.rate_limit_per_minute,
        trusted_proxies: auth.settings.trusted_proxies.clone(),
    })
    .with_metrics(Arc::clone(&api.options.metrics));
    // The web e2e stack (hook enabled) is plain http on 127.0.0.1, where WebKit drops `Secure`.
    #[cfg(feature = "auth-test-control")]
    let http = if std::env::var_os(auth_cli::test_control::ENV).is_some_and(|v| !v.is_empty()) {
        http.with_plain_loopback_cookie()
    } else {
        http
    };
    api.options.users = Some(Arc::new(user_ops::UserOps::new(
        Arc::clone(&store),
        Arc::clone(&audit_hook),
        Arc::clone(&authenticator),
    )));
    api.options.auth_http = Some(Arc::new(http));
    api.options.auth_timeout = auth.settings.socket_auth_timeout;
    api.options.trusted_proxies = auth.settings.trusted_proxies.clone();
    api.options.authenticator = Some(Arc::clone(&authenticator) as Arc<dyn authn::Authenticator>);
    #[cfg(feature = "auth-test-control")]
    {
        auth_cli::test_control::start(store, audit_hook, authenticator, auth.data_dir.clone()).await
    }
    #[cfg(not(feature = "auth-test-control"))]
    {
        let _ = (store, audit_hook, authenticator);
        Ok(None)
    }
}

/// Arm the first-owner bootstrap code at start-up (#1733, FR-013, US4): nothing while an owner
/// exists; else the code of the mounted Secret `file` (only its hash is stored); else a generated
/// code, shown once as the one log line marked `BOOTSTRAP-CODE-ONCE` (the single, marked exception
/// to "no secret in a log") and never again. Only an orchestrator with a sign-in provider arms it:
/// without one nobody could use it, and the local access link makes the owner instead.
async fn arm_bootstrap(
    store: &Arc<dyn micold_core::access::auth::AuthStore>,
    file: Option<&std::path::Path>,
) -> io::Result<()> {
    use micold_core::access::signin::Armed;
    let from_file = match file {
        Some(path) => Some(
            micold_core::platform::daemon_config::SecretPath::new(path)
                .read()
                .map_err(|e| {
                    io::Error::new(
                        e.kind(),
                        format!("auth.bootstrap_code_file {}: {e}", path.display()),
                    )
                })?
                .expose()
                .to_owned(),
        ),
        None => None,
    };
    let store = Arc::clone(store);
    let armed = tokio::task::spawn_blocking(move || {
        micold_core::access::signin::arm_bootstrap(
            store.as_ref(),
            from_file.as_deref(),
            authn::unix_now(),
        )
    })
    .await
    .map_err(io::Error::other)?
    .map_err(io::Error::other)?;
    match armed {
        Armed::Generated(code) => tracing::warn!(
            "BOOTSTRAP-CODE-ONCE {} (the one-time code that binds the first owner; valid 24 h; shown only now)",
            code.expose()
        ),
        Armed::FromFile => tracing::info!("bootstrap code armed from auth.bootstrap_code_file"),
        Armed::StillLive => tracing::info!("the bootstrap code generated earlier is still valid"),
        Armed::Consumed => tracing::warn!(
            "no owner exists and the bootstrap code was used; no new code is made (an offline reset arrives with #1733 M4)"
        ),
        Armed::OwnerExists => {}
    }
    Ok(())
}

/// The implicit configuration file: the user's `<data_dir>/daemon.toml`, unless a data directory
/// is given by `--data-dir` (`flag`) or its variable (`env`, empty meaning unset), so that a
/// container given its paths never reads `$HOME` (FR-024 of #1732).
pub(crate) fn implicit_config(
    flag: Option<&std::ffi::OsStr>,
    env: Option<&std::ffi::OsStr>,
    user_data_dir: Option<PathBuf>,
) -> Option<PathBuf> {
    let given = flag.is_some() || env.is_some_and(|value| !value.is_empty());
    if given {
        return None;
    }
    user_data_dir.map(|dir| dir.join("daemon.toml"))
}

/// The configuration file's `[database]` table and data directory: the file `--config` names,
/// else `default` (see [`implicit_config`]) when it exists, else none.
pub(crate) fn configured(
    file: Option<PathBuf>,
    default: Option<PathBuf>,
) -> io::Result<FileSettings> {
    let path = file.or_else(|| default.filter(|path| path.is_file()));
    let Some(path) = path else {
        return Ok(FileSettings::default());
    };
    let config = micold_daemon::platform::config_load::load_file(&path)
        .map_err(io::Error::other)?
        .config;
    Ok(FileSettings {
        database: config.database,
        // Only what the file says: a default here would win over the user's data directory.
        data_dir: config.daemon.data_dir,
        link_listener: config.link_listener,
        auth: config.auth,
        provisioning: config.provisioning,
        limits: config.limits,
        kanban: config.kanban,
    })
}

/// What the orchestrator reads of its configuration file.
#[derive(Default)]
pub(crate) struct FileSettings {
    pub(crate) database: Option<DatabaseConfig>,
    pub(crate) data_dir: Option<PathBuf>,
    link_listener: Option<micold_core::platform::daemon_config::LinkListenerConfig>,
    auth: Option<micold_core::platform::daemon_config::Auth>,
    provisioning: Option<micold_core::platform::daemon_config::ProvisioningConfig>,
    limits: Option<micold_core::platform::daemon_config::Limits>,
    kanban: Option<micold_core::coordination::kanban::KanbanFile>,
}

/// The defaults when neither a flag nor a variable gives a value: the configuration file's data
/// directory before the user's.
struct FileDefaults {
    data_dir: Option<PathBuf>,
}

impl config::Defaults for FileDefaults {
    fn data_dir(&self) -> io::Result<PathBuf> {
        match &self.data_dir {
            Some(dir) => Ok(dir.clone()),
            None => config::SystemDefaults.data_dir(),
        }
    }

    fn endpoint(&self) -> io::Result<Endpoint> {
        config::SystemDefaults.endpoint()
    }
}

/// Open the store for `database` and `data_dir` on a blocking thread, then import an earlier
/// version's `registry.json` into it once (FR-010), stamped `now`: opening connects and migrates,
/// which must not stall the runtime. The orchestrator listens on loopback only until #1732.
async fn open_store(
    database: Option<DatabaseConfig>,
    data_dir: PathBuf,
    clock: Arc<dyn Clock>,
    mut lock: Option<StateLock>,
) -> io::Result<Opened> {
    tokio::task::spawn_blocking(move || {
        let handle = db::open(database.as_ref(), BindScope::LoopbackOnly, &data_dir)?;
        // PostgreSQL's own fence, before anything is read or imported (research D3).
        if let Some(lock) = lock.as_mut() {
            lock.hold_postgres(&handle)?;
        }
        crate::platform::import::import_registry_json(&handle, &data_dir, clock.wall_secs())
            .map_err(io::Error::other)?;
        let services = Services::open(Arc::clone(&handle), &data_dir, clock)
            .map_err(|e| io::Error::other(e.to_string()))?;
        Ok::<_, io::Error>(Opened {
            store: Arc::new(crate::fleet::registry_store::SqlRegistryStore::new(
                Arc::clone(&handle),
            )),
            handle,
            services: Arc::new(services),
            _lock: lock,
        })
    })
    .await
    .map_err(io::Error::other)?
}

/// The review, tracker and workspace operations over this orchestrator's links, for the web client:
/// the use cases are the domains', and this is their wiring.
#[derive(Clone)]
pub struct Operations(Arc<directory::InProcess>);

impl std::fmt::Debug for Operations {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Operations")
    }
}

impl Operations {
    /// The operations over the daemons of `links`.
    pub fn new(links: Arc<directory::InProcess>) -> Self {
        Self(links)
    }

    /// The answer to the review request `body`.
    pub(crate) async fn review(&self, body: RequestBody) -> Result<ServerBody, ApiError> {
        crate::review::requests::answer(&self.0, body).await
    }

    /// `send_task_feedback` (#3178): `by` is the user's id and name.
    pub(crate) async fn task_feedback(
        &self,
        coordinating: Coordinating,
        by: (String, String),
        body: RequestBody,
    ) -> Result<ServerBody, ApiError> {
        crate::review::task_feedback::run(&self.0, coordinating, by, body).await
    }

    /// The answer to the tracker request `body`.
    pub(crate) async fn tracker(&self, body: RequestBody) -> Result<ServerBody, ApiError> {
        crate::trackers::requests::answer(&self.0, body).await
    }

    /// The answer to the workspace request `body`.
    pub(crate) async fn workspace(&self, body: RequestBody) -> Result<ServerBody, ApiError> {
        crate::workspaces::requests::answer(&self.0, body).await
    }

    /// Follow `location`'s latest setup run; what comes later goes to `sink` until the handle
    /// drops.
    pub(crate) async fn follow_setup(
        &self,
        daemon: &str,
        project: &str,
        location: &str,
        sink: mpsc::Sender<ServerMessage>,
    ) -> Result<(ServerBody, SetupHandle), ApiError> {
        crate::workspaces::follow_setup::run(&*self.0, daemon, project, location, sink).await
    }

    /// Name the daemons that cannot follow the tracker of each of `projects`.
    pub(crate) fn mark_lagging(&self, projects: &mut [RegistryProject]) {
        crate::trackers::lagging::mark(&*self.0, projects);
    }

    /// The operations that change the store and then the work in hand; `None` without a store.
    pub(crate) fn stored(&self) -> Option<Stored> {
        Some(Stored {
            services: self.0.services()?,
            links: Arc::clone(&self.0),
        })
    }
}

/// The store, and the links to the daemons whose work in hand follows it.
pub(crate) struct Stored {
    services: Arc<Services>,
    links: Arc<directory::InProcess>,
}

impl Stored {
    /// Replace the value of a GitHub token.
    pub(crate) async fn replace_token(
        &self,
        actor: &str,
        token: String,
        value: SecretText,
        owner: Option<String>,
    ) -> Result<Vec<GithubTokenRow>, tokens::TokenFailure> {
        let change = Replacement {
            token,
            value,
            owner,
        };
        replace_token::run(self, actor, change).await
    }

    /// Remove a GitHub token.
    pub(crate) async fn remove_token(
        &self,
        actor: &str,
        token: &str,
        confirm: bool,
    ) -> Result<Vec<GithubTokenRow>, tokens::TokenFailure> {
        remove_token::run(self, actor, token, confirm).await
    }

    /// Map a project to a GitHub token.
    pub(crate) async fn map_project_token(
        &self,
        actor: &str,
        project: &str,
        token: Option<String>,
    ) -> Result<Vec<GithubTokenRow>, tokens::TokenFailure> {
        map_project_token::run(self, actor, project, token).await
    }

    /// Change a registry project's settings.
    pub(crate) async fn update_project(
        &self,
        actor: &str,
        project: &str,
        patch: ProjectPatch,
    ) -> Result<Vec<RegistryProject>, tokens::TokenFailure> {
        update_project::run(self, actor, project, patch).await
    }

    /// `call` on the store off the runtime's thread.
    async fn on_store<T: Send + 'static>(
        &self,
        call: impl FnOnce(&Services) -> Result<T, tokens::TokenFailure> + Send + 'static,
    ) -> Result<T, tokens::TokenFailure> {
        let services = Arc::clone(&self.services);
        tokio::task::spawn_blocking(move || call(&services))
            .await
            .unwrap_or_else(|e| Err(tokens::TokenFailure::Store(e.to_string())))
    }
}

impl TokenHolders for Stored {
    async fn tell_holders(&self, token: &str, value: Option<SecretToken>) {
        self.links.tell_holders(token, value).await;
    }
}

impl WorkInHand for Stored {
    async fn hand_over_again(&self, identity: &str) {
        self.links.hand_over_again(identity).await;
    }
}

impl replace_token::ReplaceStore for Stored {
    async fn replace(
        &self,
        actor: &str,
        change: Replacement,
    ) -> Result<Vec<GithubTokenRow>, tokens::TokenFailure> {
        let actor = actor.to_owned();
        self.on_store(move |s| {
            let owner = change.owner.as_deref();
            s.tokens
                .replace(&actor, &change.token, &change.value, owner)
        })
        .await
    }
}

impl remove_token::RemoveStore for Stored {
    async fn remove(
        &self,
        actor: &str,
        token: &str,
        confirm: bool,
    ) -> Result<Vec<GithubTokenRow>, tokens::TokenFailure> {
        let (actor, token) = (actor.to_owned(), token.to_owned());
        self.on_store(move |s| s.tokens.remove(&actor, &token, confirm))
            .await
    }
}

impl map_project_token::MapStore for Stored {
    async fn map(
        &self,
        actor: &str,
        project: &str,
        token: Option<String>,
    ) -> Result<(Vec<GithubTokenRow>, bool), tokens::TokenFailure> {
        let (actor, project) = (actor.to_owned(), project.to_owned());
        self.on_store(move |s| s.projects.map_changed(&actor, &project, token.as_deref()))
            .await
    }
}

impl update_project::UpdateStore for Stored {
    async fn update(
        &self,
        actor: &str,
        project: &str,
        patch: ProjectPatch,
    ) -> Result<Vec<RegistryProject>, tokens::TokenFailure> {
        let (actor, project) = (actor.to_owned(), project.to_owned());
        self.on_store(move |s| s.update_project(&actor, &project, &patch))
            .await
    }
}

/// The coordinators and their work, with the daemons their operations ask (#3007): what the web
/// socket's requests about them run on.
pub struct Coordinating {
    pub(crate) coordination: Arc<CoordinationService>,
    pub(crate) daemons: Arc<dyn Daemons>,
    pub(crate) handle: tokio::runtime::Handle,
}

/// Every domain's service over the orchestrator's one database. This is the wiring: an operation
/// of one domain takes that domain's service, and only one that spans domains takes this.
pub struct Services {
    /// The GitHub tokens (#2126).
    pub tokens: Arc<tokens::TokenService>,
    /// The project registry.
    pub projects: Arc<ProjectService>,
    /// The coordinators and their work.
    pub coordination: Arc<CoordinationService>,
    /// The writer of the token use the daemons push (#3141).
    pub(crate) token_use: Arc<crate::sessions::token_use::TokenUse>,
    /// The upstream credentials of the MCP relay (#2175 M16).
    pub upstreams: Arc<UpstreamService>,
    /// Each daemon's migration into the registry (#2126 M6, migration 0008).
    pub(crate) migrations: SqlMigrationStore,
    /// One import at a time: two daemons on one repository read and extend the same placements.
    pub(crate) importing: std::sync::Mutex<()>,
    /// Each daemon's pending upgrade notice (#2175, FR-046).
    pub(crate) env_notices: SqlEnvNoticeStore,
    /// The handover notes of running tasks (#2309, migration 0014).
    pub(crate) handover_notes: Arc<SqlHandoverStore>,
    pub(crate) log: Arc<AuditLog>,
}

impl Services {
    /// The services over `db`, with token values under `data_dir`.
    pub fn open(
        db: Arc<db::StoreHandle>,
        data_dir: &std::path::Path,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, tokens::TokenFailure> {
        let tenant = TenantId::default();
        let log = Arc::new(AuditLog::open(Arc::clone(&db), Arc::clone(&clock)));
        let tokens = Arc::new(tokens::TokenService::logging_to(
            Arc::clone(&db),
            data_dir,
            Arc::clone(&log),
        )?);
        let upstreams = Arc::new(UpstreamService::open(Arc::clone(&db), data_dir, clock)?);
        let projects = Arc::new(ProjectService::open(
            Arc::clone(&db),
            data_dir,
            Arc::clone(&tokens),
            Arc::clone(&log),
        ));
        let coordination = Arc::new(CoordinationService::open(
            Arc::clone(&db),
            Arc::clone(&log),
        )?);
        coordination.read_from(Arc::clone(&projects), Arc::clone(&tokens));
        Ok(Self {
            tokens,
            projects,
            coordination,
            upstreams,
            token_use: Arc::new(crate::sessions::token_use::TokenUse::new(Arc::clone(&db))),
            migrations: SqlMigrationStore::new(Arc::clone(&db), tenant.clone()),
            importing: std::sync::Mutex::new(()),
            env_notices: SqlEnvNoticeStore::new(Arc::clone(&db), tenant.clone()),
            handover_notes: Arc::new(SqlHandoverStore::new(db, tenant)),
            log,
        })
    }

    /// Append one audit row ([`AuditLog::record`]).
    pub(crate) fn audit(&self, actor: &str, action: &str, target: &str, detail: &str) {
        self.log.record(actor, action, target, detail);
    }
}

/// The opened store: the registry and the services over it (#2126).
struct Opened {
    store: Arc<dyn RegistryStore>,
    /// The open database, for the enrollment endpoint's stores (#1729).
    handle: Arc<db::StoreHandle>,
    services: Arc<Services>,
    /// Held for the orchestrator's life (#2309, FR-015).
    _lock: Option<StateLock>,
}

/// The file under the data directory whose exclusive lock fences a terminating orchestrator
/// from its replacement (#2309).
pub const DATA_LOCK_FILE: &str = "orchestrator.lock";

/// [`run_configured_with_api`] on the SQLite store in `data_dir`, provisioning daemons with the
/// service `provisioning` makes over the open store (#2460 M2), and checking certificates with the
/// enrollment service beside it, if any: tests stand fakes in for the cluster, so tokens,
/// provisioning and coordinators' dedicated pods run together.
pub async fn run_configured_with_provisioning(
    socket: PathBuf,
    clock: Arc<dyn Clock>,
    data_dir: PathBuf,
    api: ApiListener,
    provisioning: impl FnOnce(
        &Arc<db::StoreHandle>,
    ) -> (
        Arc<provisioning::ProvisioningService>,
        Option<Arc<EnrollmentService>>,
    ),
) -> io::Result<()> {
    let opened = open_store(None, data_dir, Arc::clone(&clock), None).await?;
    let (service, enrollment) = provisioning(&opened.handle);
    let shutdown = api.options.shutdown.clone();
    let served = serve_all(
        config::endpoint_at(socket),
        clock,
        opened.store,
        None,
        Some(api),
        Some(opened.services),
        enrollment,
        Some(service),
        None,
        shutdown.clone(),
    )
    .await;
    shutdown.finished();
    served
}

/// Run the orchestrator on `socket` with `clock`, on the store `database` and `data_dir` name, as
/// [`run`] does after reading the configuration (tests pass their own).
pub async fn run_configured(
    socket: PathBuf,
    clock: Arc<dyn Clock>,
    database: Option<DatabaseConfig>,
    data_dir: PathBuf,
) -> io::Result<()> {
    let opened = open_store(database, data_dir, Arc::clone(&clock), None).await?;
    run_with(socket, clock, opened.store).await
}

/// [`run_configured`], serving the client API on `api` too, with the GitHub token store under
/// `data_dir` (#2126; tests bind their own).
pub async fn run_configured_with_api(
    socket: PathBuf,
    clock: Arc<dyn Clock>,
    database: Option<DatabaseConfig>,
    data_dir: PathBuf,
    api: ApiListener,
) -> io::Result<()> {
    let opened = open_store(database, data_dir, Arc::clone(&clock), None).await?;
    serve(
        config::endpoint_at(socket),
        clock,
        opened.store,
        None,
        Some(api),
        Some(opened.services),
        None,
    )
    .await
}

/// The `orchestrator` argument's whole run: `args` are the arguments after `orchestrator`
/// (`--data-dir`, `--socket`, each also settable by environment, and `--config`). Settings, a
/// runtime, then [`run`]. Returns only on an error.
pub fn main(args: &[OsString]) -> io::Result<()> {
    micold_daemon::fleet::carrier::tls_files::install_process_provider();
    // `auth <command>`: offline commands on the store (#1733).
    if args.first().is_some_and(|arg| arg == "auth") {
        return auth_cli::main(&args[1..]);
    }
    // `config check`: validate the `[auth]` table and the bind rule offline (#1733, FR-019).
    if args.first().is_some_and(|arg| arg == "config") {
        return auth_check::main(&args[1..]);
    }
    // `--edge-controller` takes no value, so it is taken out before the valued flags are parsed.
    let (edge_controller, args) = take_edge_flag(args);
    EDGE_CONTROLLER.store(edge_controller, std::sync::atomic::Ordering::Relaxed);
    let mut args = config::OrchestratorArgs::parse(&args)?;
    let env_data_dir = std::env::var_os(config::DATA_DIR_ENV);
    let default = implicit_config(
        args.data_dir.as_deref().map(std::path::Path::as_os_str),
        env_data_dir.as_deref(),
        micold_core::platform::paths::data_dir(),
    );
    let file = configured(args.config.clone(), default)?;
    // The same validator as `config check` (#1733, FR-019): every problem, each with its key.
    let problems = auth_check::check(file.auth.as_ref(), None);
    if !problems.is_empty() {
        let lines: Vec<String> = problems.iter().map(ToString::to_string).collect();
        return Err(io::Error::new(io::ErrorKind::InvalidData, lines.join("\n")));
    }
    args.link_listener_file = file.link_listener;
    args.auth_file = file.auth;
    args.provisioning_file = file.provisioning;
    args.limits_file = file.limits;
    args.kanban_file = file.kanban;
    let (database, file_data_dir) = (file.database, file.data_dir);
    let config = config::OrchestratorConfig::resolve(
        args,
        &|name| std::env::var_os(name),
        &FileDefaults {
            data_dir: file_data_dir,
        },
    )?;
    // Stderr only: the orchestrator keeps no log file. `try_init` so a second call is harmless.
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(io::stderr)
        .try_init();
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(run(config, database))
}

/// [`run_with`], accepting daemon links over TLS WebSocket on `link` too (#1730; tests bind their
/// own).
pub async fn run_with_link_listener(
    socket: PathBuf,
    clock: Arc<dyn Clock>,
    store: Arc<dyn RegistryStore>,
    link: link_listener::LinkListener,
) -> io::Result<()> {
    let shutdown = link.shutdown.clone();
    let served = serve_all(
        config::endpoint_at(socket),
        clock,
        store,
        None,
        None,
        None,
        None,
        None,
        Some(link),
        shutdown.clone(),
    )
    .await;
    shutdown.finished();
    served
}

/// Run the orchestrator on `socket` with `clock` and `store` (tests pass their own).
pub async fn run_with(
    socket: PathBuf,
    clock: Arc<dyn Clock>,
    store: Arc<dyn RegistryStore>,
) -> io::Result<()> {
    serve(
        config::endpoint_at(socket),
        clock,
        store,
        None,
        None,
        None,
        None,
    )
    .await
}

/// [`run_with`], serving the client API on `api` too (tests bind their own).
pub async fn run_with_api(
    socket: PathBuf,
    clock: Arc<dyn Clock>,
    store: Arc<dyn RegistryStore>,
    api: ApiListener,
) -> io::Result<()> {
    serve(
        config::endpoint_at(socket),
        clock,
        store,
        None,
        Some(api),
        None,
        None,
    )
    .await
}

/// The ops listener and the readiness it reports, served while the orchestrator runs.
struct Ops {
    listener: tokio::net::TcpListener,
    readiness: Arc<ops::Readiness>,
    metrics: Arc<Metrics>,
}

impl Ops {
    async fn bind(addr: std::net::SocketAddr, metrics: Arc<Metrics>) -> io::Result<Self> {
        let listener = tokio::net::TcpListener::bind(addr).await.map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("cannot bind the ops listener on {addr}: {e}"),
            )
        })?;
        Ok(Self {
            listener,
            readiness: Arc::default(),
            metrics,
        })
    }

    /// Serve the listener on its own task, until the returned guard is dropped.
    fn start(self) -> RunningOps {
        RunningOps {
            readiness: Arc::clone(&self.readiness),
            metrics: Arc::clone(&self.metrics),
            _task: AbortOnDrop(tokio::spawn(ops::serve_ops(
                self.listener,
                self.readiness,
                self.metrics,
            ))),
        }
    }
}

/// A served ops listener: the readiness to report, the figures it serves, and the task, aborted
/// on drop.
struct RunningOps {
    readiness: Arc<ops::Readiness>,
    metrics: Arc<Metrics>,
    _task: AbortOnDrop<io::Result<()>>,
}

/// The registry `store` holds, restored, and the saving thread that keeps it: what every link
/// task shares.
fn start(
    clock: Arc<dyn Clock>,
    store: Arc<dyn RegistryStore>,
) -> io::Result<(SaveWorker, Arc<Shared>)> {
    let registry = Registry::restore(store.load().map_err(io::Error::other)?);
    started(
        clock,
        store,
        registry,
        Arc::default(),
        shutdown::Shutdown::default(),
    )
}

/// [`start`] with the registry already restored.
fn started(
    clock: Arc<dyn Clock>,
    store: Arc<dyn RegistryStore>,
    registry: Registry,
    metrics: Arc<Metrics>,
    shutdown: shutdown::Shutdown,
) -> io::Result<(SaveWorker, Arc<Shared>)> {
    let (saving, saves) = SaveWorker::start(store)?;
    Ok((
        saving,
        Arc::new(Shared::new(clock, registry, saves, metrics).with_shutdown(shutdown)),
    ))
}

/// An orchestrator with no listener: the caller hands it each connection, which is served by the
/// same link task `run_with` spawns, on one shared registry. Tests use it for transports a socket
/// cannot produce, such as a pipe whose reader stops reading.
pub struct Detached {
    shared: Arc<Shared>,
    // Unlike `serve`'s link tasks, the futures `Detached::serve` returns can outlive this: once it
    // is dropped, a snapshot they hand over is no longer written.
    _saving: SaveWorker,
}

impl Detached {
    /// An orchestrator on `clock`, with the registry `store` holds.
    pub fn new(clock: Arc<dyn Clock>, store: Arc<dyn RegistryStore>) -> io::Result<Self> {
        let (saving, shared) = start(clock, store)?;
        Ok(Self {
            shared,
            _saving: saving,
        })
    }

    /// Check certificates, renew them and close revoked links with `service` (#1729 M2).
    pub fn with_enrollment(self, service: Arc<EnrollmentService>) -> Self {
        self.shared.attach_enrollment(service);
        self
    }

    /// Serve provisioned daemons with `service`, for a test that drives `/api/ws` over it (#1957).
    pub fn with_provisioning(self, service: Arc<provisioning::ProvisioningService>) -> Self {
        self.shared.attach_provisioning(service);
        self
    }

    /// The control site's `Edge` registry; the controller fills it, a test may too (#2051).
    pub fn edges(&self) -> Arc<edge_registry::EdgeRegistry> {
        Arc::clone(self.shared.edges())
    }

    /// The directory the client API serves from this orchestrator's links and enrollment
    /// service, for a test that drives `/api/ws` over it (#1729).
    pub fn directory(&self) -> Arc<directory::InProcess> {
        Arc::new(directory::InProcess::new(Arc::clone(&self.shared)))
    }

    /// Serve one connection until it ends, as an accepted one is.
    pub fn serve<S>(
        &self,
        stream: S,
    ) -> impl std::future::Future<Output = io::Result<()>> + Send + 'static
    where
        S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
    {
        link::serve_connection(Arc::clone(&self.shared), stream)
    }
}

async fn serve(
    endpoint: Endpoint,
    clock: Arc<dyn Clock>,
    store: Arc<dyn RegistryStore>,
    ops: Option<RunningOps>,
    api: Option<ApiListener>,
    services: Option<Arc<Services>>,
    enrollment: Option<Arc<EnrollmentService>>,
) -> io::Result<()> {
    let shutdown = api
        .as_ref()
        .map(|api| api.options.shutdown.clone())
        .unwrap_or_default();
    let served = serve_all(
        endpoint,
        clock,
        store,
        ops,
        api,
        services,
        enrollment,
        None,
        None,
        shutdown.clone(),
    )
    .await;
    // No pool to close here: the saving thread was joined when `serve_all` returned.
    shutdown.finished();
    served
}

/// How long a daemon has to say what is unsaved on it.
fn unsaved_wait(options: &super::ws::ApiOptions) -> std::time::Duration {
    let usual = crate::fleet::directory::UNSAVED_DEADLINE;
    options.unsaved_wait.unwrap_or(usual)
}

/// [`serve`], accepting daemon links over TLS WebSocket on `link` too (#1730).
#[allow(clippy::too_many_arguments)] // `serve`'s listeners, each optional
async fn serve_all(
    endpoint: Endpoint,
    clock: Arc<dyn Clock>,
    store: Arc<dyn RegistryStore>,
    ops: Option<RunningOps>,
    api: Option<ApiListener>,
    services: Option<Arc<Services>>,
    enrollment: Option<Arc<EnrollmentService>>,
    provisioning: Option<Arc<provisioning::ProvisioningService>>,
    link: Option<link_listener::LinkListener>,
    shutdown: shutdown::Shutdown,
) -> io::Result<()> {
    let (mut api, mut link) = (api, link);
    if let Some(api) = api.as_mut() {
        api.options.shutdown = shutdown.clone();
    }
    if let Some(link) = link.as_mut() {
        link.shutdown = shutdown.clone();
    }
    // Held until this future ends, so the ops listener closes with the orchestrator.
    let readiness = ops.as_ref().map(|ops| Arc::clone(&ops.readiness));
    // The ops listener's figures; else the client API's (a test serving `/metrics` itself).
    let metrics = ops
        .as_ref()
        .map(|ops| Arc::clone(&ops.metrics))
        .or_else(|| api.as_ref().map(|api| Arc::clone(&api.options.metrics)))
        .unwrap_or_default();
    let _ops = ops;
    // Before binding: a corrupt registry fails the start, naming the file, which stays as it is.
    // Declared before `links`, so dropped after them: when this future ends, the link tasks are
    // aborted first, then the saving thread writes what is still waiting and is joined. Nothing
    // writes the registry file after that.
    // The load runs on a blocking thread: a SQL store blocks on its own runtime.
    let loaded = tokio::task::spawn_blocking({
        let (store, now) = (Arc::clone(&store), clock.wall_secs());
        move || upkeep::load(&*store, now)
    })
    .await
    .map_err(io::Error::other)?
    .map_err(io::Error::other)?;
    let (_saving, shared) = started(
        clock,
        store,
        Registry::restore(loaded),
        metrics,
        shutdown.clone(),
    )?;
    if let Some(probe) = api.as_ref().and_then(|api| api.options.facts.as_ref()) {
        probe.attach(&shared);
    }
    if let Some(api) = &api {
        // Each daemon link is held to this many bytes a second in each direction (FR-005).
        shared
            .hub()
            .set_link_rate(api.options.limits.link_bytes_per_second);
    }
    if let Some(enrollment) = enrollment {
        shared.attach_enrollment(enrollment);
    }
    let pods = provisioning.clone();
    let _provisions = pods.as_ref().map(|pods| pods.supervisor().serving_guard());
    if let Some(service) = provisioning {
        shared.attach_provisioning(Arc::clone(&service));
        service.set_probe(Arc::new(SessionProbe(Arc::downgrade(&shared))));
        // What a restart interrupted is settled in the background.
        service.supervisor().restore_in_background();
    }
    if EDGE_CONTROLLER.load(std::sync::atomic::Ordering::Relaxed) {
        // Only with `--edge-controller`: no other orchestrator calls the Kubernetes API (R6).
        edge_controller::start_in_cluster(Arc::clone(shared.edges()))
            .await
            .map_err(io::Error::other)?;
    }
    let mut _exits = None;
    if let Some(services) = &services {
        shared.keep_env_notices_in(Arc::clone(services));
        let coordination = &services.coordination;
        if let Some(api) = &api {
            coordination.read_github_at(api.options.github_api.clone());
        }
        // A worker whose process exits by itself settles its unit and questions (#2778 FR-036).
        // The queue's boot (#2778 M5): a task left `running` without a unit is linked or requeued;
        // nothing starts.
        let booting = Arc::clone(coordination);
        let booted = tokio::task::spawn_blocking(move || queue::boot(&booting.queue_env()))
            .await
            .map_err(io::Error::other)?;
        if let Err(error) = booted {
            tracing::warn!(error = %error.message, "queue boot failed");
        }
        // BUG-2829: where an unlinked instance is kept for good, so are its units.
        let keeping = pods.as_ref().filter(|service| {
            service
                .coordinator_template()
                .is_some_and(|template| template.on_unlinked == config::OnUnlinked::Keep)
        });
        _exits = Some(AbortOnDrop(messages::watch_worker_exits(
            Arc::downgrade(&shared),
            Arc::clone(coordination),
            keeping.map(Arc::downgrade),
        )));
        // The shared PR poller (#2778 M6): its first cycle reconciles every open monitor once.
        let every = api.as_ref().and_then(|api| api.options.pr_poll);
        pr_watch::watch(Arc::downgrade(&shared), Arc::clone(coordination), every);
        // CI on the default branches (#2905).
        main_ci_watch::watch(Arc::downgrade(&shared), Arc::clone(coordination));
        // The task book is read back before any link is served (#2309, FR-006); the store blocks
        // on its own runtime, so on a blocking thread. A store that cannot be read starts empty.
        let store = Arc::clone(&coordination.task_book);
        let saved = tokio::task::spawn_blocking({
            let store = Arc::clone(&store);
            move || store.load()
        })
        .await
        .map_err(io::Error::other)?
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "the saved task book could not be read: starting with none");
            crate::coordination::task_book_store::SavedTaskBook::default()
        });
        // #3186: the owed marks are not saved, so a daemon may have missed a change while no
        // orchestrator remembered it: each saved location is owed its upstreams again.
        shared.owed_upstreams().extend(
            saved
                .rows
                .iter()
                .filter(|row| row.task.is_location())
                .map(|row| (row.daemon.clone(), row.task.clone())),
        );
        shared.tasks().attach(store, saved);
        // The handover notes of running tasks, likewise (FR-010).
        let store = Arc::clone(&services.handover_notes);
        let saved = tokio::task::spawn_blocking({
            let store = Arc::clone(&store);
            move || store.load()
        })
        .await
        .map_err(io::Error::other)?
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "the saved handover notes could not be read: starting with none");
            Vec::new()
        });
        shared.handovers().attach(store, saved);
    }
    // When this future ends (a stop), what the task book and the notes still have queued is
    // written first, whoever else still holds `shared` (A-F3): dropped after the serving tasks.
    let _flush_on_stop = services.as_ref().map(|_| FlushOnStop(Arc::clone(&shared)));
    // Served until this future ends.
    let mut _api = api.map(|api| {
        // Set before any link is served.
        if let Some(checks) = api.options.link_checks.clone() {
            let _ = shared.link_checks.set(checks);
        }
        let has_tokens = services.is_some();
        let (hooked, pod_poll) = (services.clone(), api.options.pod_poll);
        let directory = Arc::new(
            directory::InProcess::new(Arc::clone(&shared))
                .with_units(services.as_ref().map(|s| {
                    Arc::clone(&s.coordination.units)
                        as Arc<dyn micold_core::fleet::store::UnitStore>
                }))
                .with_services(services)
                .with_github_api(api.options.github_api.clone())
                .with_unsaved_wait(unsaved_wait(&api.options))
                .with_jira(api.options.jira.clone()),
        );
        // #2460 M2: a created coordinator starts its own daemon where the backend makes them.
        let driving = if let (Some(services), Some(service)) = (&hooked, &pods) {
            let weak: std::sync::Weak<directory::InProcess> = Arc::downgrade(&directory);
            let enrollment = shared.enrollment().cloned();
            // #2915: and each of its workers, where the queue's boot left the rows' tasks alone.
            let workers = worker_pods::WorkerPods::install(
                &shared,
                &services.coordination,
                weak.clone(),
                service,
                enrollment.as_ref(),
                pod_poll,
                unsaved_wait(&api.options),
            );
            let coordinators = coordinator_hooks::DedicatedPods::install(
                &services.coordination,
                weak,
                service,
                enrollment.as_ref(),
                pod_poll,
            );
            Some((workers, coordinators))
        } else {
            None
        };
        // #2126 M6: each linked daemon's projects and token migrate into the registry.
        // #2460 (FR-020): a coordinator area removal waiting for a daemon is sent when it links.
        let migrating = has_tokens.then(|| {
            let (migrate, areas) = (Arc::clone(&directory), Arc::clone(&directory));
            AbortOnDrop(tokio::spawn(async move {
                tokio::join!(migrate.migrate_linked(), areas.remove_areas_linked());
            }))
        });
        // #2286 M9: a live unit's daemon is watched even when no client is subscribed.
        let keeping = has_tokens.then(|| {
            let units = Arc::clone(&directory);
            AbortOnDrop(tokio::spawn(units.keep_units_watched()))
        });
        // #3074: the user's daemon is made and started, and stale daemons are forgotten.
        let upkeep = upkeep::Loop {
            shared: Arc::clone(&shared),
            directory: Arc::clone(&directory),
            service: pods.clone(),
            coordinators: hooked.map(|services| Arc::clone(&services.coordination)),
        };
        let upkeep = AbortOnDrop(tokio::spawn(upkeep.run(api.options.upkeep_poll)));
        let options = ws::ApiOptions {
            operations: Some(Operations::new(Arc::clone(&directory))),
            ..api.options
        };
        let serving = AbortOnDrop(tokio::spawn(ws::serve(
            api.listener,
            api.allow,
            directory,
            options,
        )));
        (serving, migrating, driving, keeping, upkeep)
    });
    // Served until this future ends.
    let mut _link = link.map(|link| AbortOnDrop(tokio::spawn(link.serve(Arc::clone(&shared)))));
    if let Some(readiness) = &readiness {
        readiness.set_registry_loaded();
    }
    let bound = match micold_daemon::platform::singleton::acquire(&endpoint).await? {
        micold_daemon::platform::singleton::Acquisition::Bound(bound) => bound,
        micold_daemon::platform::singleton::Acquisition::AlreadyRunning => {
            return Err(io::Error::new(
                io::ErrorKind::AddrInUse,
                format!(
                    "an orchestrator is already running on {}",
                    endpoint.socket_path.display()
                ),
            ))
        }
    };
    if let Some(readiness) = &readiness {
        readiness.set_link_bound();
    }
    let mut links = tokio::task::JoinSet::new();
    loop {
        while links.try_join_next().is_some() {}
        // One failed accept (a peer that left mid-accept, a full descriptor table) must not end
        // the registry and every link with it: log, back off, go on.
        let conn = tokio::select! {
            () = shutdown.token().cancelled() => break,
            accepted = bound.listener.accept() => match accepted {
                Ok(conn) => conn,
                Err(e) => {
                    tracing::warn!(error = %e, "orchestrator accept failed");
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    continue;
                }
            },
        };
        let shared = Arc::clone(&shared);
        links.spawn(shutdown.links_tracker().track_future(async move {
            if let Err(e) = link::serve_connection(shared, conn).await {
                tracing::warn!(error = %e, "orchestrator connection ended with an error");
            }
        }));
    }
    // The drain (research R7): stop accepting, wait for the tracked tasks (each finishes what it
    // has in hand and tells its peer to reconnect), then the pool closes in the caller, after the
    // saving thread has written what is queued. The watchdog forces the exit if this takes too long.
    drop(bound);
    // The accept loops of the client API and the TLS link listener end at the same signal; await
    // them, so a connection accepted just before is tracked before the wait begins (it would be
    // aborted unannounced when they drop).
    if let Some((serving, ..)) = &mut _api {
        let _ = (&mut serving.0).await;
    }
    if let Some(serving) = &mut _link {
        let _ = (&mut serving.0).await;
    }
    shutdown.wait_for_tasks().await;
    // The watchdog stands down in the caller, after the saving thread and the pool have finished.
    tracing::info!("drained");
    Ok(())
}

/// Writes the task book and the handover notes still queued when dropped.
struct FlushOnStop(Arc<Shared>);

impl Drop for FlushOnStop {
    fn drop(&mut self) {
        self.0.tasks().flush();
        self.0.handovers().flush();
    }
}

/// A task aborted when this is dropped.
struct AbortOnDrop<T>(tokio::task::JoinHandle<T>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Asks a linked daemon which sessions it runs, for a replace or a stop (#1957, FR-007a) and
/// whether a coordinator's session still runs (#2460 FR-009): a coordinator's own session counts.
struct SessionProbe(std::sync::Weak<Shared>);

impl provisioning::DaemonProbe for SessionProbe {
    fn end_sessions<'a>(&'a self, daemon: &'a str) -> futures_util::future::BoxFuture<'a, ()> {
        Box::pin(async move {
            let live = self.probe(daemon, list::Probed::Live).await;
            if let Some(shared) = self.0.upgrade() {
                for session in live.into_iter().flatten() {
                    crate::fleet::directory::stop_session(&shared, daemon, &session).await;
                }
            }
        })
    }

    fn drain_token_use<'a>(&'a self, daemon: &'a str) -> futures_util::future::BoxFuture<'a, ()> {
        Box::pin(async move {
            if let Some(shared) = self.0.upgrade() {
                crate::fleet::directory::drain_token_use(&shared, daemon).await;
            }
        })
    }

    fn sessions<'a>(
        &'a self,
        daemon: &'a str,
    ) -> futures_util::future::BoxFuture<'a, Option<Vec<String>>> {
        Box::pin(self.probe(daemon, list::Probed::Every))
    }

    fn live_sessions<'a>(
        &'a self,
        daemon: &'a str,
    ) -> futures_util::future::BoxFuture<'a, Option<Vec<String>>> {
        Box::pin(self.probe(daemon, list::Probed::Live))
    }
}

impl SessionProbe {
    async fn probe(&self, daemon: &str, probed: list::Probed) -> Option<Vec<String>> {
        let shared = self.0.upgrade()?;
        let id = micold_core::platform::protocol::routing::WireDaemonId::new(daemon).ok()?;
        let asked =
            tokio::time::timeout(list::LIST_DEADLINE, list::session_ids(&shared, &id, probed))
                .await;
        match asked {
            Ok(Ok(sessions)) => Some(sessions),
            // A daemon that is not linked (offline, or refused for its version) has no
            // route to ask: it is not known to run a session.
            Ok(Err(
                micold_core::platform::protocol::routing::MissingReason::Offline
                | micold_core::platform::protocol::routing::MissingReason::NeedsUpdate,
            )) => Some(Vec::new()),
            // Linked but silent, or an unexpected answer: cannot be told.
            _ => None,
        }
    }
}

// What the web socket asks of `coordination`, wired here (#2996).

/// The user `by` confirms proposal `id`: what came of it and the messages that were stored.
pub(super) async fn confirm_proposal(
    coordination: Arc<CoordinationService>,
    by: (String, String),
    id: String,
    note: Option<&str>,
) -> Result<(ProposalOutcome, Vec<StoredMessage>), CoordinatorCallError> {
    worker_proposals::confirm(coordination, by, id, note).await
}

/// How the workers of `project` run, for a user, with the changes before `before`.
pub(super) async fn worker_settings(
    coordination: &Arc<CoordinationService>,
    project: String,
    before: Option<String>,
) -> Result<WorkerSettingsView, CoordinatorCallError> {
    worker_settings::view(coordination, project, before).await
}

/// The user `by` takes the change `id` back.
pub(super) async fn revert_worker_change(
    coordination: Arc<CoordinationService>,
    by: (String, String),
    id: String,
) -> Result<RevertOutcome, CoordinatorCallError> {
    worker_settings::revert(coordination, by, id).await
}

/// Ends the lookup of a turn end however its job ends, so that the idle notice is never lost.
struct LookupOver {
    supervision: Arc<unit_supervision::UnitSupervisor>,
    coordination: Arc<CoordinationService>,
    unit: String,
    key: String,
}

impl Drop for LookupOver {
    fn drop(&mut self) {
        let now = self.coordination.now();
        self.supervision.lookup_ended(&self.unit, &self.key, now);
    }
}

/// Where a lookup reads: the repository and token of a repository label, and the runner of a token.
struct LookupSources {
    source_of: SourceOf,
    runner_of: RunnerOf,
}

/// The repository and token of a repository label of a project.
type SourceOf = Box<dyn Fn(&CoordinationService, &str, &str) -> pr_watch::Source + Send>;

/// What runs GitHub's requests with a token.
type RunnerOf = Box<
    dyn Fn(micold_core::access::scoped_credential::SecretToken) -> Box<dyn GhRunner> + Send + Sync,
>;

impl LookupSources {
    /// The registry's repositories, the stored tokens and GitHub.
    fn of_github() -> Self {
        let base = micold_daemon::trackers::github_http::base_url();
        Self {
            source_of: Box::new(|coordination, project, label| {
                let rows = coordination.projects().rows.list().unwrap_or_default();
                pr_watch::source_in(coordination, &rows, project, label)
            }),
            runner_of: Box::new(move |token| {
                Box::new(micold_daemon::trackers::github_http::HttpGh::new(
                    &base, token,
                ))
            }),
        }
    }
}

/// Looks for the pull requests that `unit` did not report at the turn end `key` (#2900), on a thread
/// of its own: it reads GitHub, and the caller reads a daemon's messages.
fn start_lookup(
    supervision: Arc<unit_supervision::UnitSupervisor>,
    coordination: Arc<CoordinationService>,
    unit: micold_core::coordination::unit::StoredUnit,
    key: String,
    sources: LookupSources,
) {
    let over = LookupOver {
        supervision,
        coordination,
        unit: unit.record.id.to_string(),
        key,
    };
    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        return;
    };
    handle.spawn_blocking(move || {
        let coordination = &over.coordination;
        let prs = pr_watch::PrEnv {
            prs: &coordination.prs,
            messages: &*coordination.messages,
            units: &*coordination.units,
            now: coordination.now(),
            facts: &NoFacts,
        };
        let lookup = monitor_unreported::Lookup {
            source_of: &|label| (sources.source_of)(coordination, &unit.record.project, label),
            runner_of: &*sources.runner_of,
            fit: &|| {
                let now = coordination.now();
                over.supervision.lookup_found(&over.unit, &over.key, now)
            },
            now: &|| coordination.now(),
        };
        match monitor_unreported::run(&prs, &coordination.queue_env(), &unit, &lookup) {
            Ok(looked) => {
                let now = coordination.now();
                coordination.outbox.park(now, looked.pointers);
                if looked.monitored {
                    coordination.prs_wake.notify_one();
                    coordination.messages_changed();
                }
            }
            Err(error) => {
                tracing::warn!(unit = over.unit, code = %error.code, "unreported pull request: the lookup failed");
            }
        }
    });
}

#[cfg(test)]
mod lookup_tests {
    use super::*;
    use micold_core::coordination::unit::NewUnit;
    use micold_core::fleet::store::UnitStore as _;
    use micold_core::platform::process::RunOutcome;
    use std::sync::mpsc;

    /// Answers once the test lets it.
    #[derive(Debug)]
    struct Held(Arc<Mutex<mpsc::Receiver<()>>>);

    impl GhRunner for Held {
        fn run(&self, _: Vec<String>, _: std::time::Duration) -> RunOutcome {
            let _ = self.0.lock().unwrap().recv();
            RunOutcome::TimedOut {
                stderr: String::new(),
            }
        }
    }

    #[tokio::test]
    async fn the_caller_does_not_wait_for_github() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_path_buf();
        let coordination =
            tokio::task::spawn_blocking(move || crate::coordination::service::alone(&path))
                .await
                .unwrap();
        let new = NewUnit::new("p", "w", "d1").unwrap();
        let store = Arc::clone(&coordination);
        let unit = tokio::task::spawn_blocking(move || {
            store.units.start_unit(new).unwrap();
            store.units.units().unwrap().remove(0)
        })
        .await
        .unwrap();
        let (release, held) = mpsc::channel();
        let held = Arc::new(Mutex::new(held));
        let sources = LookupSources {
            source_of: Box::new(|_, _, _| pr_watch::Source {
                repo: micold_core::trackers::github::GithubRepo::from_remote_url(
                    "https://github.com/octo/repo",
                ),
                token: Some(micold_core::access::scoped_credential::SecretToken::new(
                    "t",
                )),
            }),
            runner_of: Box::new(move |_| Box::new(Held(Arc::clone(&held)))),
        };
        let supervision = Arc::new(unit_supervision::UnitSupervisor::default());
        // Returns while the runner blocks: the release below comes after it.
        start_lookup(supervision, coordination, unit, "k".into(), sources);
        release.send(()).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::mpsc;
    use std::time::Duration;

    use micold_core::fleet::announce::LinkAnnouncement;
    use micold_core::fleet::record::{DaemonRecord, Health};
    use micold_core::fleet::registry::Claim;
    use micold_core::fleet::store::{MemoryRegistryStore, StoreError};
    use micold_core::platform::daemon_config::Kind;
    use micold_core::platform::protocol::routing::WireDaemonId;
    use micold_core::platform::protocol::version::PROTOCOL_VERSION;

    use super::*;

    #[test]
    fn the_edge_controller_flag_is_taken_out_and_the_other_args_kept_in_order() {
        let args = |list: &[&str]| list.iter().map(OsString::from).collect::<Vec<_>>();
        let (on, rest) = take_edge_flag(&args(&["--bind", "x", "--edge-controller", "--y"]));
        assert!(on);
        assert_eq!(rest, args(&["--bind", "x", "--y"]));
        let (on, rest) = take_edge_flag(&args(&["--bind", "x"]));
        assert!(!on);
        assert_eq!(rest, args(&["--bind", "x"]));
    }

    /// A file without `daemon.data_dir` gives none, so [`FileDefaults`] keeps the user's directory
    /// and the store stays where it was (#2492 review A, M6).
    #[test]
    fn a_file_without_a_data_dir_leaves_the_users_data_directory() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("daemon.toml");
        let head = "schema = 1\n[daemon]\nname = \"o\"\nkind = \"kubernetes\"\n";
        std::fs::write(&file, head).unwrap();
        assert_eq!(configured(Some(file.clone()), None).unwrap().data_dir, None);
        std::fs::write(&file, format!("{head}data_dir = \"/srv/o\"\n")).unwrap();
        assert_eq!(
            configured(Some(file), None).unwrap().data_dir,
            Some(PathBuf::from("/srv/o"))
        );
    }

    /// FR-024 (#1732 M5): with a data directory given by `--data-dir` or its variable, the user's
    /// `<data_dir>/daemon.toml` is never looked up, so a container never reads `$HOME`.
    #[test]
    fn a_given_data_dir_skips_the_users_daemon_toml() {
        let user = Some(PathBuf::from("/home/u/.local/share/micold"));
        let flag = OsString::from("/var/lib/micold");
        assert_eq!(
            implicit_config(Some(flag.as_os_str()), None, user.clone()),
            None
        );
        assert_eq!(
            implicit_config(None, Some(flag.as_os_str()), user.clone()),
            None
        );
        assert_eq!(
            implicit_config(None, None, user),
            Some(PathBuf::from("/home/u/.local/share/micold/daemon.toml"))
        );
        assert_eq!(
            implicit_config(None, Some(OsString::new().as_os_str()), None),
            None
        );
    }

    /// A store whose every save waits for the gate to open (or close), then records the
    /// `last_seen` of the snapshot it wrote: a slow disk under the orchestrator's control.
    struct GatedStore {
        gate: Mutex<mpsc::Receiver<()>>,
        written: Mutex<Vec<u64>>,
    }

    impl RegistryStore for GatedStore {
        fn load(&self) -> Result<Vec<DaemonRecord>, StoreError> {
            Ok(Vec::new())
        }

        fn save(&self, records: &[DaemonRecord]) -> Result<(), StoreError> {
            let _ = self.gate.lock().unwrap().recv();
            self.written
                .lock()
                .unwrap()
                .push(records.first().map_or(0, |record| record.last_seen));
            Ok(())
        }
    }

    fn gated() -> (Arc<GatedStore>, mpsc::Sender<()>) {
        let (open, gate) = mpsc::channel();
        let store = Arc::new(GatedStore {
            gate: Mutex::new(gate),
            written: Mutex::new(Vec::new()),
        });
        (store, open)
    }

    /// Snapshot `seq`, its one record last seen at `seq`, so the store shows which one it wrote.
    fn snapshot(seq: u64) -> Snapshot {
        let mut record = DaemonRecord::new(
            WireDaemonId::new("a").unwrap(),
            Kind::Kubernetes,
            "A",
            81,
            BTreeSet::new(),
            None,
        );
        record.last_seen = seq;
        Snapshot {
            seq,
            records: vec![record],
        }
    }

    #[test]
    fn a_save_returns_while_the_store_is_still_writing() {
        let (store, open) = gated();
        let (_saving, saves) = SaveWorker::start(store).unwrap();
        let shared = Arc::new(Shared::new(
            Arc::new(SystemClock),
            Registry::default(),
            saves,
            Arc::default(),
        ));
        let (returned, saved) = mpsc::channel();
        let saving = Arc::clone(&shared);
        std::thread::spawn(move || {
            saving.save(Some(snapshot(1)));
            let _ = returned.send(());
        });
        let result = saved.recv_timeout(Duration::from_secs(2));
        drop(open);
        assert!(result.is_ok(), "save blocked on the store's write");
    }

    /// BUG-2213: a quiet save keeps the snapshot but leaves the feed asleep; a plain one wakes it.
    #[tokio::test]
    async fn a_quiet_save_does_not_wake_the_feed() {
        let (store, open) = gated();
        drop(open);
        let (_saving, saves) = SaveWorker::start(store).unwrap();
        let shared = Shared::new(
            Arc::new(SystemClock),
            Registry::default(),
            saves,
            Arc::default(),
        );
        shared.save_quietly(Some(snapshot(1)));
        let asleep = tokio::time::timeout(Duration::from_millis(50), shared.changed()).await;
        assert!(asleep.is_err(), "a last-seen change woke the feed");
        shared.save(Some(snapshot(2)));
        tokio::time::timeout(Duration::from_secs(2), shared.changed())
            .await
            .expect("a health, link or record change wakes the feed");
    }

    #[test]
    fn snapshots_handed_over_during_a_write_are_coalesced_to_the_newest() {
        let (store, open) = gated();
        let (saving, saves) =
            SaveWorker::start(Arc::clone(&store) as Arc<dyn RegistryStore>).unwrap();
        saves.offer(snapshot(1));
        // The thread has taken 1 and waits in the store's write.
        let started = std::time::Instant::now();
        while saves.pending().snapshot.is_some() {
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "the write never started"
            );
            std::thread::yield_now();
        }
        for seq in [3, 2, 4] {
            saves.offer(snapshot(seq));
        }
        drop(open);
        drop(saving);
        assert_eq!(*store.written.lock().unwrap(), [1, 4]);
    }

    #[test]
    fn dropping_the_worker_writes_what_waits_and_then_nothing_more() {
        let (store, open) = gated();
        drop(open);
        let (saving, saves) =
            SaveWorker::start(Arc::clone(&store) as Arc<dyn RegistryStore>).unwrap();
        saves.offer(snapshot(7));
        drop(saving);
        saves.offer(snapshot(8));
        assert_eq!(*store.written.lock().unwrap(), [7]);
    }

    /// FR-004: a save that fails writes nothing, and the registry the links read is still right.
    #[test]
    fn a_failed_save_leaves_the_registry_in_memory_correct() {
        let store = Arc::new(MemoryRegistryStore::default());
        store.fail_saves(true);
        let (saving, saves) =
            SaveWorker::start(Arc::clone(&store) as Arc<dyn RegistryStore>).unwrap();
        let shared = Shared::new(
            Arc::new(SystemClock),
            Registry::default(),
            saves,
            Arc::default(),
        );
        let announcement = LinkAnnouncement {
            format: 1,
            id: WireDaemonId::new("a").unwrap(),
            kind: Kind::Kubernetes.into(),
            name: "A".to_owned(),
            protocol_version: PROTOCOL_VERSION,
            capabilities: BTreeSet::new(),
            tenant: None,
            streams: Vec::new(),
            boot_id: None,
            project_identities: Vec::new(),
        };

        let link = shared.update(
            |registry| match registry.claim(&announcement, shared.now()) {
                Claim::Reserved { link, snapshot } => (link, Some(snapshot)),
                other => panic!("expected a reservation, got {other:?}"),
            },
        );
        shared.update(|registry| {
            let confirmed = registry
                .confirm(link, shared.now(), 1_000)
                .expect("the reservation is current");
            ((), Some(confirmed.snapshot))
        });
        drop(saving);

        assert_eq!(store.saves(), 0, "every save failed");
        assert!(store.stored().is_empty());
        let listed = shared.registry().list();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].health, Health::Online);
        assert_eq!(listed[0].last_seen, 1_000);
    }

    /// A store whose load waits for the gate, or fails when the gate closes.
    struct SlowLoad(Mutex<mpsc::Receiver<()>>);

    impl RegistryStore for SlowLoad {
        fn load(&self) -> Result<Vec<DaemonRecord>, StoreError> {
            match self.0.lock().unwrap().recv() {
                Ok(()) => Ok(Vec::new()),
                Err(_) => Err(StoreError::Unavailable {
                    target: "db:5432".to_owned(),
                    reason: "store unreachable".to_owned(),
                }),
            }
        }

        fn save(&self, _records: &[DaemonRecord]) -> Result<(), StoreError> {
            Ok(())
        }
    }

    async fn ops_on_loopback() -> (Ops, std::net::SocketAddr) {
        let ops = Ops::bind("127.0.0.1:0".parse().unwrap(), Arc::default())
            .await
            .unwrap();
        let addr = ops.listener.local_addr().unwrap();
        (ops, addr)
    }

    /// FR-006: not ready while the store loads, ready once the link listener is bound.
    #[tokio::test(flavor = "multi_thread")]
    async fn serve_is_ready_only_after_load_and_bind() {
        let dir = tempfile::tempdir().unwrap();
        let (open, gate) = mpsc::channel();
        let store = Arc::new(SlowLoad(Mutex::new(gate)));
        let (ops, addr) = ops_on_loopback().await;
        let endpoint = config::endpoint_at(dir.path().join("o.sock"));
        let task = tokio::spawn(serve(
            endpoint,
            Arc::new(SystemClock),
            store,
            Some(ops.start()),
            None,
            None,
            None,
        ));
        assert!(ops::tests::get(addr, "/healthz")
            .await
            .starts_with("HTTP/1.1 200 "));
        assert!(ops::tests::get(addr, "/readyz")
            .await
            .starts_with("HTTP/1.1 503 "));
        open.send(()).unwrap();
        let started = Instant::now();
        while !ops::tests::get(addr, "/readyz")
            .await
            .starts_with("HTTP/1.1 200 ")
        {
            assert!(started.elapsed() < Duration::from_secs(10), "never ready");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        task.abort();
    }

    /// Review A r1: probes answer while the store is still opening.
    #[tokio::test(flavor = "multi_thread")]
    async fn probes_answer_while_the_store_opens() {
        let dir = tempfile::tempdir().unwrap();
        let (ops, addr) = ops_on_loopback().await;
        let endpoint = config::endpoint_at(dir.path().join("o.sock"));
        let never = std::future::pending::<io::Result<Opened>>();
        let task = tokio::spawn(run_ops_first(
            endpoint,
            Some(ops),
            None,
            None,
            None,
            AuthParts {
                settings: config::AuthSettings::default(),
                data_dir: PathBuf::new(),
                provisioning: config::ProvisioningSettings::default(),
            },
            never,
            shutdown::Shutdown::default(),
        ));
        assert!(ops::tests::get(addr, "/healthz")
            .await
            .starts_with("HTTP/1.1 200 "));
        assert!(ops::tests::get(addr, "/readyz")
            .await
            .starts_with("HTTP/1.1 503 "));
        task.abort();
    }

    /// US3-4: a store that cannot load ends `serve` with its error.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_failing_store_ends_serve_with_the_error() {
        let dir = tempfile::tempdir().unwrap();
        let (open, gate) = mpsc::channel::<()>();
        drop(open);
        let store = Arc::new(SlowLoad(Mutex::new(gate)));
        let (ops, _addr) = ops_on_loopback().await;
        let endpoint = config::endpoint_at(dir.path().join("o.sock"));
        let error = serve(
            endpoint,
            Arc::new(SystemClock),
            store,
            Some(ops.start()),
            None,
            None,
            None,
        )
        .await
        .unwrap_err();
        assert!(error.to_string().contains("store unreachable"), "{error}");
    }
}

#[cfg(test)]
mod own_daemons_tests {
    use super::*;

    /// #3074 FR-011, research R10: the image of the install, and sizes nobody is asked for.
    #[test]
    fn the_users_daemon_is_made_with_what_the_install_configures() {
        let settings = config::ProvisioningSettings {
            pod_image: Some("registry.example/daemon:1".to_owned()),
            ..Default::default()
        };
        let made = user_daemon(&settings, false);
        let Some(KindSettings::Kubernetes(made)) = made else {
            panic!("one is made: {made:?}")
        };
        assert_eq!(made.image, "registry.example/daemon:1");
        assert_eq!(
            (made.storage_size.as_str(), made.storage_class),
            ("10Gi", None)
        );
        assert_eq!((made.cpu_milli, made.memory_bytes), (2000, 4 << 30));
        assert_eq!(user_daemon(&settings, true), None, "the kind e2e's switch");
    }

    #[test]
    fn there_are_own_pods_only_under_crd_in_a_known_namespace() {
        let on = own_pods_namespace(true, Some("micold"), false);
        assert_eq!(on, Some("micold"));
        assert_eq!(own_pods_namespace(false, Some("micold"), false), None);
        assert_eq!(own_pods_namespace(true, None, false), None);
        let shared = own_pods_namespace(true, Some("micold"), true);
        assert_eq!(shared, None, "the kind tests' switch, for workers too");
    }
}
