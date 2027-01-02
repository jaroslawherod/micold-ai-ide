//! Each worker of a coordinator in a pod of its own (#2915), end to end without a cluster: a real
//! orchestrator over the `crd` backend, and for every instance it creates a real daemon with a
//! fresh home over a real socket (research R14).
// unix-only: the fixtures run `git` and a fake CLI.
#![cfg(unix)]

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use micold_core::access::ca::{BuiltinCa, CertLifetime};
use micold_core::access::enroll::EnrollmentService;
use micold_core::coordination::coordinator_pod::PodState;
use micold_core::coordination::message::MessageStore as _;
use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::coordination::worker_place::PodAt;
use micold_core::coordination::worker_pod::{StartStep, WorkerRecord, WorkerState};
use micold_core::fleet::daemon_instance::names::instance_name;
use micold_core::fleet::daemon_instance::spec::{settings_for, Role as InstanceRole};
use micold_core::fleet::daemon_instance::{
    DaemonInstanceStatus, DaemonTemplateSpec, Phase, Reason,
};
use micold_core::fleet::provisioning::{KindSettings, ProvisionKind, ProvisionState, StateKind};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::UnitStore as _;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use micold_core::platform::settings::JsonFileSettingsStore;
use micold_core::workspaces::store::{JsonFileStore, ProjectStore as _};
use micold_daemon::fleet::orchestrator_link::{announcement, spawn_with};
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;
use micold_e2e::trackers::fake_github;
use micold_orchestrator::access::audit_store::SqlAuditStore;
use micold_orchestrator::access::auth_store::SqlAuthStore;
use micold_orchestrator::coordination::board::wall_ms;
use micold_orchestrator::coordination::coordinator_runtime_store::{
    RuntimeRow, SqlCoordinatorRuntimeStore,
};
use micold_orchestrator::coordination::messages_store::SqlMessageStore;
use micold_orchestrator::coordination::units_store::SqlUnitStore;
use micold_orchestrator::coordination::worker_pods_store::SqlWorkerPodStore;
use micold_orchestrator::fleet::listener::lease::{LeaseApi, LeaseRecord, MemoryLease};
use micold_orchestrator::fleet::provisioned_store::{
    Desired, MadeFor, ProvisionedRow, SqlProvisionedStore,
};
use micold_orchestrator::fleet::provisioning::crd::{
    CrdBounds, CrdProvisioner, InstanceApi as _, InstanceView,
};
use micold_orchestrator::fleet::provisioning::fake_instances::{
    FakeInstances, FakeTemplates, FakeWorkerSettings,
};
use micold_orchestrator::fleet::provisioning::{
    CoordinatorTemplate, FakeMinter, LinkOutcomeSink, ProvisioningService,
};
use micold_orchestrator::platform::config::OnUnlinked;
use micold_orchestrator::platform::ws::ApiOptions;
use micold_orchestrator::workspaces::projects_store::SqlProjectStore;
use serde_json::{json, Value};

use crate::coordinator_pods::{create, read, runtime_when};
use crate::linked_daemon::{config, relay, Daemon as LinkedDaemon};
use crate::mcp::github_bare;
use crate::support::{within, TestClock, WITHIN};
use crate::ws_coordinators::register;
use crate::ws_support::{fast, Api};

mod away;
#[path = "coordinator_wake.rs"]
mod coordinator_wake;
#[path = "dead_worker_e2e.rs"]
mod dead_worker_e2e;
mod done;
#[path = "flow_epic.rs"]
mod flow_epic;
#[path = "flow_feature.rs"]
mod flow_feature;
#[path = "flow_hand_off.rs"]
mod flow_hand_off;
#[path = "flow_named.rs"]
mod flow_named;
#[path = "flow_named_e2e.rs"]
mod flow_named_e2e;
#[path = "flow_refusal_e2e.rs"]
mod flow_refusal_e2e;
#[path = "flow_start.rs"]
pub(crate) mod flow_start;
#[path = "flow_steps.rs"]
mod flow_steps;
#[path = "flow_steps_e2e.rs"]
mod flow_steps_e2e;
#[path = "flow_worker.rs"]
mod flow_worker;
mod hold;
mod last_size;
mod merged;
mod pace;
#[path = "project_flow.rs"]
mod project_flow;
#[path = "project_flow_e2e.rs"]
mod project_flow_e2e;
mod resize;
mod room;
mod settings;
#[path = "token_use_e2e.rs"]
mod token_use_e2e;
#[path = "user_daemon_e2e.rs"]
mod user_daemon_e2e;
#[path = "worker_tuning_changes.rs"]
mod worker_tuning_changes;
#[path = "worker_tuning_choice.rs"]
mod worker_tuning_choice;
#[path = "worker_tuning_diagnostics.rs"]
mod worker_tuning_diagnostics;
#[path = "worker_tuning_e2e.rs"]
mod worker_tuning_e2e;
#[path = "worker_tuning_evidence.rs"]
mod worker_tuning_evidence;
#[path = "worker_tuning_proposals.rs"]
mod worker_tuning_proposals;
#[path = "worker_tuning_resume.rs"]
mod worker_tuning_resume;
#[path = "worker_tuning_script.rs"]
mod worker_tuning_script;
#[path = "worker_tuning_secrecy.rs"]
mod worker_tuning_secrecy;
#[path = "worker_tuning_write.rs"]
mod worker_tuning_write;

const TEMPLATE: &str = "default";
/// The project that workers work on; the played remotes have it.
const A: &str = "remote:github.com/acme/a";

/// How often a played daemon reads the transcripts (#3141).
const TOKEN_USE_LOOK: Duration = micold_daemon::sessions::token_use::collector::INTERVAL;

/// How often the played listener and the provisioner look.
const LOOK: Duration = Duration::from_millis(20);
/// How long the orchestrator's PR poller waits between reads. A test moves the clock and then waits for what
/// is due by it, which with the 20 s of production takes that long in real time (#3508).
const PR_POLL: Duration = Duration::from_millis(500);
/// How long what is unsaved may take to be read in a test that holds the read back ([`hold::SlowRead`]): longer
/// than any test, so that it decides when that ends. Every other test has the bounds in use, as a read of a daemon
/// that goes meanwhile ends by them alone.
const UNSAVED_WAIT: Duration = Duration::from_secs(600);
/// The CPUs that one test with a stand has for itself when tests run side by side. Others use the
/// machine too, so it is not one.
const CPUS_PER_STAND: usize = 4;

/// Waits until the machine has room for this test's stands, and keeps the room until the test ends.
///
/// A stand is an orchestrator, daemons with their CLIs and the check of each flow, and it costs seconds
/// of CPU. With more of them side by side than the CPUs carry, each one misses the deadlines it is there
/// to test: the harness's [`WITHIN`] and the product's limit for that check (#3430). The wait is here,
/// before any of those begins.
async fn takes_a_share() {
    use tokio::sync::{OwnedSemaphorePermit, Semaphore};
    static SHARES: OnceLock<Arc<Semaphore>> = OnceLock::new();
    // Of the test's thread, not of a stand: a test with two stands would wait for itself.
    thread_local!(static SHARE: OnceCell<OwnedSemaphorePermit> = const { OnceCell::new() });
    if SHARE.with(|share| share.get().is_some()) {
        return;
    }
    let shares = SHARES.get_or_init(|| {
        let cpus = std::thread::available_parallelism().map_or(1, usize::from);
        Arc::new(Semaphore::new((cpus / CPUS_PER_STAND).max(1)))
    });
    let share = Arc::clone(shares)
        .acquire_owned()
        .await
        .expect("never closed");
    SHARE.with(|held| held.set(share).expect("taken once by a test"));
}

/// What the played listener does with an instance.
#[derive(Debug, Clone, Default)]
enum Play {
    /// A daemon on a fresh home, which links.
    #[default]
    Run,
    /// The pod is placed and nothing in it comes up.
    HoldBack,
    /// The listener does not run: no status.
    Silent,
    /// The status that the listener writes instead of making the pod.
    Refuse(Box<DaemonInstanceStatus>),
    /// The pod is made and its daemon enrolls; then it ends as the status says, without a link.
    Enroll(Box<DaemonInstanceStatus>),
}

/// The status of an instance that waits for `reason`.
fn waits(reason: Reason) -> DaemonInstanceStatus {
    DaemonInstanceStatus::new(Phase::Pending).with_reason(reason)
}

/// The pod of one instance: its volume and, while it is up, its daemon.
struct Pod {
    home: tempfile::TempDir,
    daemon: Option<LinkedDaemon>,
    /// Its instance is suspended, so that nothing of it runs (#2968).
    suspended: bool,
    /// Nothing of it is left but its volume.
    ended: bool,
}

/// Delete the volume at `home` as far as it goes, as the storage of a cluster does: as root, for whom a
/// folder that its owner may not write to, such as that of a frozen flow, is no obstacle.
fn delete_volume(home: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    fn open(dir: &Path) {
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                open(&entry.path());
            }
        }
    }
    open(home);
    let _ = std::fs::remove_dir_all(home);
}

/// Plays the listener and the kubelet: a daemon per instance on `socket`, whose clones come from
/// local bare repositories. It outlives an orchestrator that is started again on the same socket.
struct PlayedListener {
    instances: Arc<FakeInstances>,
    settings: Arc<FakeWorkerSettings>,
    lease: Arc<MemoryLease>,
    socket: PathBuf,
    /// The bare repositories, and the base their URLs start with.
    remotes: tempfile::TempDir,
    /// GitHub, and the repositories that a start of a task reads there (#3060): its own, since a test may
    /// break the remotes.
    github: fake_github::Running,
    hub: tempfile::TempDir,
    base: Mutex<String>,
    plays: Mutex<(Play, BTreeMap<String, Play>)>,
    /// Its daemons are of a release that cannot be asked for unsaved work.
    old: std::sync::atomic::AtomicBool,
    /// Daemons linked from now on do not announce `token-use-drain/1` (#3141).
    no_drain: std::sync::atomic::AtomicBool,
    /// Its daemons are of a release that runs no flows (#3060).
    no_flows: std::sync::atomic::AtomicBool,
    /// Its daemons are of a release that cannot tell which steps ran (#3061).
    no_steps: std::sync::atomic::AtomicBool,
    /// What its daemons tell of the steps by themselves does not arrive; what they are asked for does.
    no_push: std::sync::atomic::AtomicBool,
    pods: Mutex<BTreeMap<String, Pod>>,
    /// The volumes whose instance is gone, until nothing of them is left.
    left: Mutex<Vec<tempfile::TempDir>>,
    /// The pod of a suspended instance does not end yet.
    lingers: std::sync::atomic::AtomicBool,
    /// The most pods that were there at one look, with those that end.
    most: std::sync::atomic::AtomicUsize,
    /// Where its daemons enroll, and who knows which did, as the store of a real orchestrator does.
    minter: Arc<FakeMinter>,
    /// How long the provisioner waits for a daemon, or for room for a worker's.
    enrol: Duration,
    /// How long what is unsaved may take to be read, when not as long as usual.
    unsaved_wait: Option<Duration>,
    /// Has the orchestrator check its links now, rather than at its next second (#3508).
    link_checks: tokio::sync::watch::Sender<()>,
}

impl PlayedListener {
    /// A listener that runs every instance of the orchestrator on `socket`.
    async fn start(socket: PathBuf, enrol: Duration, unsaved_wait: Option<Duration>) -> Arc<Self> {
        takes_a_share().await;
        let lease = Arc::new(MemoryLease::default());
        lease
            .put(&LeaseRecord {
                holder: "listener-0".into(),
                renewed_secs: u64::MAX,
                version: None,
            })
            .await
            .unwrap();
        let remotes = tempfile::tempdir().unwrap();
        let base = github_bare(remotes.path(), "acme", "a");
        let hub = tempfile::tempdir().unwrap();
        fake_github::seed_review_skipped(hub.path(), "acme/a");
        let listener = Arc::new(Self {
            instances: Arc::new(FakeInstances::new()),
            settings: Arc::new(FakeWorkerSettings::new()),
            lease,
            socket,
            github: fake_github::start(hub.path(), false),
            hub,
            remotes,
            base: Mutex::new(base),
            plays: Mutex::default(),
            old: Default::default(),
            no_drain: Default::default(),
            no_flows: Default::default(),
            no_steps: Default::default(),
            no_push: Default::default(),
            pods: Mutex::default(),
            left: Mutex::default(),
            lingers: Default::default(),
            most: Default::default(),
            minter: FakeMinter::new(),
            enrol,
            unsaved_wait,
            link_checks: Default::default(),
        });
        let weak = Arc::downgrade(&listener);
        tokio::spawn(async move {
            while let Some(listener) = weak.upgrade() {
                for daemon in listener.look() {
                    listener.revive(&daemon).await;
                }
                drop(listener);
                tokio::time::sleep(LOOK).await;
            }
        });
        listener
    }

    /// The stand-in `claude` runs `script` in the worktrees of the remote `name`, and leaves nothing
    /// that git shows.
    fn seed(&self, name: &str, script: &str) {
        let remotes = self.remotes.path();
        let folder = format!("seed-{}", name.replace('/', "-"));
        git(remotes, &["clone", "-q", &format!("{name}.git"), &folder]);
        let seed = remotes.join(folder);
        std::fs::write(seed.join(".gitignore"), "*-record\n").unwrap();
        crate::structured::stream_script(&seed, script);
        git(&seed, &["add", "."]);
        git(&seed, &["commit", "-qm", "seed"]);
        git(&seed, &["push", "-q", "origin", "HEAD"]);
    }

    /// What it does with every instance that has no play of its own.
    fn play(&self, play: Play) {
        self.plays.lock().unwrap().0 = play;
    }

    /// What it does with the instance of `daemon`.
    fn play_for(&self, daemon: &str, play: Play) {
        let mut plays = self.plays.lock().unwrap();
        plays.1.insert(daemon.to_owned(), play);
    }

    /// Whether the pods of suspended instances take their time to end.
    fn lingers(&self, lingers: bool) {
        self.lingers
            .store(lingers, std::sync::atomic::Ordering::SeqCst);
    }

    /// The most pods that were there at once.
    fn most(&self) -> usize {
        self.most.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The pods that are there now, with those that end.
    fn there(&self) -> usize {
        let pods = self.pods.lock().unwrap();
        pods.values().filter(|pod| !pod.ended).count()
    }

    /// What the listener says of the suspended instance of `daemon`, whose pod ends.
    fn suspend(&self, pods: &mut BTreeMap<String, Pod>, daemon: &str) -> DaemonInstanceStatus {
        let mut lingers = self.lingers.load(std::sync::atomic::Ordering::SeqCst);
        if let Some(pod) = pods.get_mut(daemon) {
            pod.suspended = true;
            pod.ended |= !lingers;
            lingers = !pod.ended;
            if let Some(ends) = pod.daemon.take() {
                ends.state.persist_attention();
                ends.drop_link();
            }
        }
        DaemonInstanceStatus {
            pod_left: Some(lingers),
            ..DaemonInstanceStatus::new(Phase::Suspended)
        }
    }

    /// Delete the pods, and then the volumes, whose instance is not `wanted` any more. What a daemon was
    /// writing may make a file while its volume is deleted, so a volume is deleted until it was not
    /// there any more at the next look.
    fn clear(&self, pods: &mut BTreeMap<String, Pod>, wanted: &[(String, InstanceView)]) {
        let is_wanted = |id: &str| wanted.iter().any(|(_, v)| v.spec.daemon_id == id);
        let gone: Vec<String> = pods.keys().filter(|id| !is_wanted(id)).cloned().collect();
        let mut left = self.left.lock().unwrap();
        for pod in gone.iter().filter_map(|daemon| pods.remove(daemon)) {
            if let Some(ends) = pod.daemon {
                ends.drop_link();
            }
            left.push(pod.home);
        }
        left.retain(|home| {
            let is_there = home.path().exists();
            delete_volume(home.path());
            is_there
        });
    }

    /// One look: pods for new instances, none for those that are gone or suspended. The daemons whose
    /// pods come back on their volumes.
    fn look(&self) -> Vec<String> {
        let wanted = self.instances.all();
        let mut pods = self.pods.lock().unwrap();
        self.clear(&mut pods, &wanted);
        let mut back = Vec::new();
        for (name, view) in wanted {
            let daemon = view.spec.daemon_id;
            let play = {
                let plays = self.plays.lock().unwrap();
                plays.1.get(&daemon).unwrap_or(&plays.0).clone()
            };
            let generation = view.generation;
            let status = match play {
                Play::Refuse(status) => *status,
                Play::Enroll(status) => {
                    pods.entry(daemon).or_insert_with_key(|daemon| {
                        self.minter.has_enrolled(daemon);
                        Pod {
                            home: tempfile::tempdir().unwrap(),
                            daemon: None,
                            suspended: false,
                            ended: false,
                        }
                    });
                    *status
                }
                Play::Silent => continue,
                _ if view.spec.suspended => DaemonInstanceStatus {
                    observed_generation: Some(generation),
                    ..self.suspend(&mut pods, &daemon)
                },
                Play::HoldBack => DaemonInstanceStatus::new(Phase::Starting),
                // An instance that was made again over a pod that is up has no status yet.
                Play::Run if pods.contains_key(&daemon) => {
                    let pod = pods.get_mut(&daemon).unwrap();
                    pod.ended = false;
                    if std::mem::take(&mut pod.suspended) {
                        back.push(daemon);
                    }
                    if view.status.is_some_and(|s| s.phase == Phase::Ready) {
                        continue;
                    }
                    DaemonInstanceStatus::new(Phase::Ready)
                }
                Play::Run => {
                    let home = tempfile::tempdir().unwrap();
                    let linked = self.boot(&daemon, home.path());
                    pods.insert(
                        daemon,
                        Pod {
                            home,
                            daemon: Some(linked),
                            suspended: false,
                            ended: false,
                        },
                    );
                    DaemonInstanceStatus::new(Phase::Ready)
                }
            };
            self.instances.set_status(&name, status);
        }
        let there = pods.values().filter(|pod| !pod.ended);
        self.most
            .fetch_max(there.count(), std::sync::atomic::Ordering::SeqCst);
        back
    }

    /// The daemon `id` on the volume `home`, linking.
    fn boot(&self, id: &str, home: &Path) -> LinkedDaemon {
        self.minter.has_enrolled(id);
        self.link(id, self.state_on(id, home))
    }

    /// What the daemon `id` is on the volume `home`, before it links.
    fn state_on(&self, id: &str, home: &Path) -> Arc<DaemonState> {
        let (data, clones) = (home.join("data"), home.join("projects"));
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&clones).unwrap();
        let mut catalog = Catalog::load(
            Box::new(JsonFileStore::at(data.join("projects.json"))),
            Box::new(JsonFileSettingsStore::at(data.join("settings.json"))),
        );
        catalog.set_daemon_id(id.parse().unwrap());
        let state = Arc::new(DaemonState::new(catalog));
        // Room for a session that comes back, however busy the machine of the test is.
        let room = format!("id = \"{id}\"\n[session.start_gate]\nmax_load = 1000000.0\n");
        state.set_config(crate::mcp::host_config(&room));
        super::support::keeps_flows(&state, &data);
        state.set_pasted_data_dir(data);
        if let Some(wait) = self.unsaved_wait {
            state.set_unsaved_deadline(wait);
        }
        state.recover_clones(None, Some(&clones));
        state.with_clones(|clones, _| {
            clones.set_base(self.base.lock().unwrap().clone());
            clones.set_helper(env!("CARGO_BIN_EXE_micold-daemon").into());
        });
        // It reads what its sessions use, as a daemon with an orchestrator does (#3141).
        state.start_token_use(&home.join("data"), TOKEN_USE_LOOK);
        // It follows the turns, as a daemon that serves does.
        micold_daemon::platform::server::spawn_input_driver(Arc::clone(&state));
        state
    }

    fn link(&self, id: &str, state: Arc<DaemonState>) -> LinkedDaemon {
        let mut socket = self.socket.clone();
        if self.no_push.load(std::sync::atomic::Ordering::SeqCst) {
            socket = socket.with_file_name(format!("{id}.sock"));
            relay(&socket, &self.socket, |said| {
                said.get("TaskSteps").is_none()
            });
        }
        let config = config(id, &socket);
        let mut announced = announcement(&config);
        if self.no_drain.load(std::sync::atomic::Ordering::SeqCst) {
            let new = micold_core::coordination::work_order::CAP_TOKEN_USE_DRAIN;
            announced.capabilities.retain(|c| c != new);
        }
        if self.old.load(std::sync::atomic::Ordering::SeqCst) {
            let new = micold_core::coordination::work_order::CAP_UNSAVED_WORK;
            announced.capabilities.retain(|c| c != new);
        }
        if self.no_flows.load(std::sync::atomic::Ordering::SeqCst) {
            let new = micold_core::coordination::work_order::CAP_TASK_FLOW;
            announced.capabilities.retain(|c| c != new);
        }
        if self.no_steps.load(std::sync::atomic::Ordering::SeqCst) {
            let new = micold_core::coordination::work_order::CAP_TASK_STEPS;
            announced.capabilities.retain(|c| c != new);
        }
        let link =
            spawn_with(&config, announced, Some(Arc::clone(&state))).expect("the link is enabled");
        LinkedDaemon {
            id: id.to_owned(),
            state,
            link,
        }
    }

    /// The volume of `daemon`'s pod.
    fn home(&self, daemon: &str) -> Option<PathBuf> {
        let pods = self.pods.lock().unwrap();
        Some(pods.get(daemon)?.home.path().to_path_buf())
    }

    /// Whether nothing is left of a pod or a volume whose instance is gone.
    fn is_cleared(&self) -> bool {
        let wanted = self.instances.all();
        let pods = self.pods.lock().unwrap();
        let of_one = |id: &String| wanted.iter().any(|(_, v)| v.spec.daemon_id == *id);
        pods.keys().all(of_one) && self.left.lock().unwrap().is_empty()
    }

    /// The daemon ids whose pod is up.
    fn up(&self) -> Vec<String> {
        let pods = self.pods.lock().unwrap();
        let up = pods.iter().filter(|(_, pod)| pod.daemon.is_some());
        up.map(|(daemon, _)| daemon.clone()).collect()
    }

    /// The pod of `daemon` dies; its volume and its instance stay.
    fn kill(&self, daemon: &str) {
        let mut pods = self.pods.lock().unwrap();
        let pod = pods.get_mut(daemon).expect("the daemon has a pod");
        if let Some(dead) = pod.daemon.take() {
            // A daemon that serves writes the begin and the end of a turn at once (#2995).
            dead.state.persist_attention();
            dead.drop_link();
        }
    }

    /// Everything on the volume of `daemon`'s dead pod is lost.
    fn empty(&self, daemon: &str) {
        let mut pods = self.pods.lock().unwrap();
        let pod = pods.get_mut(daemon).expect("the daemon has a pod");
        assert!(pod.daemon.is_none(), "only a dead pod's volume is emptied");
        pod.home = tempfile::tempdir().unwrap();
    }

    /// The Deployment makes the pod of `daemon` again, on its volume: its daemon resumes what ran
    /// there and links, in the order of `server.rs`.
    async fn revive(&self, daemon: &str) {
        use micold_daemon::sessions::resume::{launch_resume, startup, ResumeConfig};
        let Some(home) = self.home(daemon) else {
            return;
        };
        let state = self.state_on(daemon, &home);
        let started = Arc::clone(&state);
        let present = move || {
            started.present_interrupted_resumable_at_startup();
            started.remove_gone_sessions_at_startup();
        };
        tokio::task::spawn_blocking(present).await.unwrap();
        let memory = micold_core::platform::memory::NoSource;
        let launch = launch_resume(&state);
        startup(&state, ResumeConfig::default(), &memory, None, &launch).await;
        drop(launch);
        let linked = self.link(daemon, state);
        let mut pods = self.pods.lock().unwrap();
        // Its instance may have gone meanwhile.
        if let Some(pod) = pods.get_mut(daemon) {
            pod.daemon = Some(linked);
        }
    }
}

/// A template with places for `max` pods.
fn template(max: u32) -> DaemonTemplateSpec {
    serde_json::from_value(json!({
        "image": "micold-daemon:dev",
        "maxInstances": max,
        "roles": {
            "coordinator": {"cpu": {"requests": "250m"}, "memory": {"requests": "256Mi"}},
            "worker": {"cpu": {"requests": "100m"}, "memory": {"requests": "128Mi"}}
        },
        "storage": {"size": "1Gi"}
    }))
    .unwrap()
}

/// An orchestrator over the `crd` backend and what it is played against.
struct Stand {
    api: Api,
    service: Arc<ProvisioningService>,
    listener: Arc<PlayedListener>,
    templates: Arc<FakeTemplates>,
    /// The orchestrator's clock, kept over a restart.
    clock: Arc<TestClock>,
}

impl Stand {
    async fn start() -> Self {
        Self::start_with(CrdBounds::default().enrol).await
    }

    /// [`Self::start`] on a clock that goes with the system's.
    async fn start_running() -> Self {
        let dir = Arc::new(tempfile::tempdir().unwrap());
        let enrol = CrdBounds::default().enrol;
        let listener =
            PlayedListener::start(dir.path().join("orchestrator.sock"), enrol, None).await;
        let templates = Arc::new(FakeTemplates::new());
        templates.put(TEMPLATE, template(4));
        Self::on_clock(dir, listener, templates, None, TestClock::running()).await
    }

    /// [`Self::start`] with `enrol` as the bound of a start.
    async fn start_with(enrol: Duration) -> Self {
        Self::start_reading(enrol, None).await
    }

    /// [`Self::start_with`], where what is unsaved may take `unsaved_wait` to be read.
    async fn start_reading(enrol: Duration, unsaved_wait: Option<Duration>) -> Self {
        let dir = Arc::new(tempfile::tempdir().unwrap());
        let socket = dir.path().join("orchestrator.sock");
        let listener = PlayedListener::start(socket, enrol, unsaved_wait).await;
        let templates = Arc::new(FakeTemplates::new());
        templates.put(TEMPLATE, template(4));
        Self::on(dir, listener, templates).await
    }

    /// An orchestrator on the data in `dir`.
    async fn on(
        dir: Arc<tempfile::TempDir>,
        listener: Arc<PlayedListener>,
        templates: Arc<FakeTemplates>,
    ) -> Self {
        Self::on_with(dir, listener, templates, None).await
    }

    /// [`Self::on`], making the user's daemon with the settings `user_daemon` (#3074).
    async fn on_with(
        dir: Arc<tempfile::TempDir>,
        listener: Arc<PlayedListener>,
        templates: Arc<FakeTemplates>,
        user_daemon: Option<KindSettings>,
    ) -> Self {
        let clock = TestClock::new(1_700_000_000);
        Self::on_clock(dir, listener, templates, user_daemon, clock).await
    }

    /// [`Self::on_with`], on `clock`.
    async fn on_clock(
        dir: Arc<tempfile::TempDir>,
        listener: Arc<PlayedListener>,
        templates: Arc<FakeTemplates>,
        user_daemon: Option<KindSettings>,
        clock: Arc<TestClock>,
    ) -> Self {
        let start = clock.wall();
        let made = Arc::new(OnceLock::new());
        let slot = Arc::clone(&made);
        let provisioner = CrdProvisioner::new(
            Arc::clone(&listener.instances) as _,
            Arc::clone(&listener.lease) as _,
            TEMPLATE,
            CrdBounds {
                poll: LOOK,
                listener: Duration::from_secs(2),
                enrol: listener.enrol,
                ..CrdBounds::default()
            },
            Arc::new(move || start),
        );
        let api_templates = Arc::clone(&templates);
        let instances = Arc::clone(&listener.instances);
        let settings = Arc::clone(&listener.settings);
        let minter = Arc::clone(&listener.minter);
        let options = ApiOptions {
            pod_poll: LOOK * 5,
            upkeep_poll: LOOK,
            link_checks: Some(listener.link_checks.subscribe()),
            pr_poll: Some(PR_POLL),
            unsaved_wait: listener.unsaved_wait,
            // A client that waits for the clock to go on reads nothing meanwhile.
            idle: Duration::from_secs(600),
            github_api: listener.github.base.clone(),
            ..fast()
        };
        let api = Api::start_provisioning_on(Arc::clone(&clock), dir, options, move |handle| {
            let tenant = TenantId::default();
            let (ca, _) = BuiltinCa::generate(start).unwrap();
            let enrollment = Arc::new(EnrollmentService::new(
                tenant.clone(),
                Arc::new(SqlAuthStore::new(Arc::clone(handle), tenant.clone())),
                Arc::new(SqlAuditStore::new(Arc::clone(handle), tenant.clone())),
                Arc::new(ca),
                CertLifetime::default(),
            ));
            let of_worker = Arc::new(SqlWorkerPodStore::new(Arc::clone(handle), tenant.clone()));
            let service = Arc::new(ProvisioningService::new(
                Arc::new(SqlProvisionedStore::new(Arc::clone(handle), tenant.clone())),
                vec![Arc::new(provisioner.with_settings(of_worker))],
                minter,
                Arc::new(LinkOutcomeSink::new()),
                Arc::new(SqlAuditStore::new(Arc::clone(handle), tenant)),
                Arc::new(move || start),
            ));
            service.set_coordinator_template(CoordinatorTemplate {
                api: api_templates,
                instances,
                settings,
                name: TEMPLATE.to_owned(),
                relink_secs: 180,
                on_unlinked: OnUnlinked::Replace,
            });
            if let Some(settings) = user_daemon {
                service.set_user_daemon(settings);
            }
            let _ = slot.set(Arc::clone(&service));
            (service, Some(enrollment))
        })
        .await;
        let service = Arc::clone(made.get().expect("the orchestrator built its provisioning"));
        Self {
            api,
            service,
            listener,
            templates,
            clock,
        }
    }

    /// The orchestrator stopped as a process stops: no start of it goes on or writes any more.
    async fn stop(
        self,
    ) -> (
        Arc<tempfile::TempDir>,
        Arc<PlayedListener>,
        Arc<FakeTemplates>,
    ) {
        let dir = self.api.stop().await;
        let ended = self.service.supervisor().ended();
        within("its starts end with it", ended).await;
        (dir, self.listener, self.templates)
    }

    /// [`Self::restart`] with `sql` run on the store in between.
    async fn restart_after(self, sql: impl Into<String>) -> Self {
        let clock = Arc::clone(&self.clock);
        let (dir, listener, templates) = self.stop().await;
        run_sql(dir.path(), sql).await;
        Self::on_clock(dir, listener, templates, None, clock).await
    }

    /// The orchestrator stopped and started again on its data; the pods live on.
    async fn restart(self) -> Self {
        let clock = Arc::clone(&self.clock);
        let (dir, listener, templates) = self.stop().await;
        Self::on_clock(dir, listener, templates, None, clock).await
    }
}

/// Wait until `what` holds.
async fn until(what: &str, holds: impl AsyncFn() -> bool) {
    within(what, async {
        while !holds().await {
            tokio::time::sleep(LOOK).await;
        }
    })
    .await;
}

async fn online(stand: &Stand, id: &str) -> bool {
    let daemons = stand.api.orchestrator.daemons().await;
    daemons
        .iter()
        .any(|d| d["id"] == id && d["health"] == "online")
}

/// The row of a worker's daemon `id` that belongs to no worker.
fn provisioned(id: &str) -> ProvisionedRow {
    ProvisionedRow {
        made_for: MadeFor::Worker {
            coordinator: "c1".to_owned(),
        },
        id: id.to_owned(),
        name: format!("daemon {id}"),
        kind: ProvisionKind::Kubernetes,
        settings: KindSettings::Kubernetes(settings_for(&template(4), InstanceRole::Worker)),
        desired: Desired::Stopped,
        state: ProvisionState::Stopped,
        attempt: 0,
        failure: None,
        target_ref: None,
        created_by: "owner".to_owned(),
        created_at: 1,
        updated_at: 1,
    }
}

/// The played listener itself (T002): a real daemon per instance, held back, refused, killed, made
/// again on its volume, and gone with its instance.
#[tokio::test(flavor = "multi_thread")]
async fn the_played_listener_runs_a_real_daemon_for_every_instance() {
    let stand = Stand::start().await;
    let state = async |id: &str| stand.service.row(id).await.unwrap().unwrap().state.kind();
    stand.listener.play_for("p2", Play::HoldBack);
    for id in ["p1", "p2"] {
        stand.service.insert(provisioned(id)).await.unwrap();
        stand.service.supervisor().start(id).await.unwrap();
    }
    until("p1 runs", async || state("p1").await == StateKind::Running).await;
    assert!(online(&stand, "p1").await);
    assert_eq!(stand.listener.up(), ["p1"], "p2 is held back");
    assert_eq!(state("p2").await, StateKind::Starting);

    let home = stand.listener.home("p1").unwrap();
    std::fs::write(home.join("projects/work"), "work").unwrap();
    stand.listener.kill("p1");
    assert_eq!(stand.listener.up().len(), 0);
    stand.listener.revive("p1").await;
    until("p1 is back", async || online(&stand, "p1").await).await;
    assert!(home.join("projects/work").exists(), "its volume stays");
    stand.listener.kill("p1");
    stand.listener.empty("p1");
    stand.listener.revive("p1").await;
    let home = stand.listener.home("p1").unwrap();
    assert!(!home.join("projects/work").exists(), "its volume was lost");

    // What its links began a moment ago may still be on its way out.
    until("p1 is removed", async || {
        stand.service.supervisor().remove("p1").await.is_ok()
    })
    .await;
    stand.volumes_gone().await;
    assert!(!home.exists());

    let failed = DaemonInstanceStatus::new(Phase::Failed).with_reason(Reason::StorageFailed);
    stand.listener.play(Play::Refuse(failed.into()));
    stand.service.insert(provisioned("p3")).await.unwrap();
    stand.service.supervisor().start("p3").await.unwrap();
    until("p3 fails", async || state("p3").await == StateKind::Failed).await;

    let stand = stand.restart().await;
    let name = instance_name("p2");
    assert!(stand.listener.instances.instance(&name).is_some());
    assert_eq!(
        waits(Reason::Unschedulable).reason,
        Some(Reason::Unschedulable)
    );
    assert!(stand.listener.remotes.path().join("acme/a.git").exists());
}

/// #3298: a worker's pod has no daemon while it is away or comes back. Its files are on its volume meanwhile, and a
/// call of its session waits for the daemon.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_without_a_daemon_has_its_worktree_and_is_called_once_it_is_back() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    let daemon = row.instance.clone().unwrap();
    let at = stand.worktree(&row);
    stand.listener.kill(&daemon);
    assert_eq!(stand.worktree(&row), at);
    let call = stand.worker_says(&row, "read_inbox", json!({}));
    let (said, ()) = tokio::join!(call, stand.listener.revive(&daemon));
    said.unwrap();
}

/// GitHub that nobody answers for: what a token may do is not verified, and nothing leaves the test.
pub(crate) fn no_github() {
    static CLOSED: OnceLock<()> = OnceLock::new();
    CLOSED.get_or_init(|| std::env::set_var("MICOLD_GITHUB_API_URL", "http://127.0.0.1:9"));
}

/// A coordinator that runs in its own pod, over project [`A`], which has a token and an author.
struct Office {
    coordinator: String,
    session: String,
    daemon: String,
}

impl Stand {
    /// An orchestrator with an [`Office`].
    async fn with_office() -> (Self, Office) {
        Self::start().await.furnished().await
    }

    /// The stand with an [`Office`].
    async fn furnished(self) -> (Self, Office) {
        self.furnished_over(&[(A, "fake-good-x")]).await
    }

    /// The stand with a coordinator over `projects`, each with the token of its owner.
    async fn furnished_over(self, projects: &[(&str, &str)]) -> (Self, Office) {
        crate::structured::fake_stream_cli();
        no_github();
        let stand = self;
        let mut ws = stand.api.client().await;
        let identities: Vec<&str> = projects.iter().map(|(identity, _)| *identity).collect();
        register(&mut ws, &identities).await;
        for (n, (project, value)) in (10u64..).step_by(2).zip(projects) {
            let owner = project.split('/').nth(1).unwrap();
            let held = ws
                .ask(json!({"id":n,"type":"add_github_token","name":owner,"value":value,"owner":owner}))
                .await;
            let tokens = held["tokens"].as_array().unwrap();
            let token = tokens.iter().find(|t| t["name"] == owner).unwrap()["id"].clone();
            let saved = ws
                .ask(
                    json!({"id":n + 1,"type":"update_project","project":project,"patch":{
                    "token":token,"git_identity":{"name":"Ada","email":"ada@example.com"}}}),
                )
                .await;
            assert_eq!(saved["type"], "project_registry", "{saved}");
        }
        let coordinator = create(&mut ws, 4, "release", &identities).await;
        runtime_when(&mut ws, &coordinator, |v| v["state"] == "running").await;
        let office = stand.office(&coordinator).await;
        stand.listener.play_for(&office.daemon, Play::Run);
        (stand, office)
    }

    /// The running coordinator as it is stored.
    async fn office(&self, coordinator: &str) -> Office {
        let id = coordinator.to_owned();
        let row = read(self.dir(), move |db| {
            let store = SqlCoordinatorRuntimeStore::new(db, TenantId::default());
            store.get(&id).unwrap().unwrap()
        })
        .await;
        Office {
            coordinator: coordinator.to_owned(),
            session: row.session.unwrap(),
            daemon: row.instance.unwrap(),
        }
    }

    fn dir(&self) -> &Path {
        self.api.orchestrator.dir.path()
    }

    /// A tool call of the coordinator's session.
    async fn call(
        &self,
        office: &Office,
        tool: &str,
        args: Value,
    ) -> Result<Value, CoordinatorCallError> {
        self.call_from(&office.daemon, &office.session, tool, args)
            .await
    }

    /// A tool call of `session` on `daemon`.
    async fn call_from(
        &self,
        daemon: &str,
        session: &str,
        tool: &str,
        args: Value,
    ) -> Result<Value, CoordinatorCallError> {
        // A pod that comes back has no daemon yet, and the orchestrator shows a daemon online a moment before
        // the daemon knows that it is linked.
        let linked = || self.running(daemon).and_then(|state| state.peer_gateway());
        until("the daemon is linked", async || linked().is_some()).await;
        let gateway = linked().expect("a linked daemon");
        let asked = gateway.coordinator_call(session.to_owned(), tool.to_owned(), args.to_string());
        asked.await.map(|text| serde_json::from_str(&text).unwrap())
    }

    /// The daemon in the pod of `daemon`.
    fn state_of(&self, daemon: &str) -> Arc<DaemonState> {
        self.running(daemon).expect("the pod has a daemon")
    }

    /// [`Self::state_of`], when the pod has one: not while it is given back or comes back.
    fn running(&self, daemon: &str) -> Option<Arc<DaemonState>> {
        let pods = self.listener.pods.lock().unwrap();
        let linked = pods.get(daemon)?.daemon.as_ref()?;
        Some(Arc::clone(&linked.state))
    }

    /// [`Api::browser`] on the case of `spec`.
    fn browser(&self, spec: &str) -> tokio::process::Command {
        self.api.browser(spec)
    }

    /// A task of the coordinator's queue on project [`A`].
    async fn enqueue(&self, office: &Office, title: &str) -> String {
        let args = json!({"project": A, "title": title, "brief": format!("do {title}")});
        let made = self.call(office, "enqueue_task", args).await.unwrap();
        made["id"].as_str().unwrap().to_owned()
    }

    async fn task(&self, office: &Office, task: &str) -> Value {
        let listed = self.call(office, "list_queue", json!({})).await.unwrap();
        let tasks = listed["tasks"].as_array().unwrap();
        tasks.iter().find(|t| t["id"] == task).unwrap().clone()
    }

    /// The rows of workers' pods.
    async fn workers(&self) -> Vec<WorkerRecord> {
        read(self.dir(), |db| {
            SqlWorkerPodStore::new(db, TenantId::default())
                .list()
                .unwrap()
        })
        .await
    }

    /// Wait until `holds` holds of a worker's row. What there is instead is printed before it fails.
    async fn until_row(&self, what: &str, holds: impl Fn(&WorkerRecord) -> bool) {
        let late = async {
            tokio::time::sleep(WITHIN - Duration::from_secs(1)).await;
            let (rows, made) = (self.workers().await, self.service.rows().await);
            eprintln!("{what}: {rows:#?}\n{made:#?}");
            let told = read(self.dir(), |db| {
                SqlMessageStore::new(db, TenantId::default())
                    .list_all()
                    .unwrap()
            })
            .await;
            for (m, _) in told {
                eprintln!("told: {:?} {}", m.message.event_type, m.message.body);
            }
            std::future::pending::<()>().await;
        };
        tokio::select! {
            () = until(what, async || self.workers().await.iter().any(&holds)) => {}
            () = late => {}
        }
    }

    /// The one worker once `holds` holds of it.
    async fn worker_when(&self, what: &str, holds: impl Fn(&WorkerRecord) -> bool) -> WorkerRecord {
        self.until_row(what, holds).await;
        let rows = self.workers().await;
        assert_eq!(rows.len(), 1, "{rows:?}");
        rows.into_iter().next().unwrap()
    }

    async fn units(&self) -> Vec<StoredUnit> {
        read(self.dir(), |db| {
            SqlUnitStore::new(db, TenantId::default()).units().unwrap()
        })
        .await
    }

    /// The worker events of the coordinator: each one's type and body.
    async fn told(&self, office: &Office) -> Vec<(String, Value)> {
        let id = office.coordinator.clone();
        let all = read(self.dir(), move |db| {
            SqlMessageStore::new(db, TenantId::default())
                .list(&id)
                .unwrap()
        })
        .await;
        all.into_iter()
            .filter_map(|(m, _)| Some((m.message.event_type?, m.message.body)))
            .filter(|(event, _)| event.starts_with("worker_") && event != "worker_setting")
            .map(|(event, body)| (event, serde_json::from_str(&body).unwrap()))
            .collect()
    }

    /// Run `sql` on the store.
    async fn sql(&self, sql: &'static str) {
        run_sql(self.dir(), sql).await;
    }

    /// The state of the coordinator's runtime row becomes `state`.
    async fn coordinator_is(&self, state: PodState) {
        read(self.dir(), move |db| {
            let store = SqlCoordinatorRuntimeStore::new(db, TenantId::default());
            let row = store.live().unwrap().into_iter().next().unwrap();
            store.put(&RuntimeRow { state, ..row }).unwrap();
        })
        .await;
    }

    /// Everything of the workers is gone: rows, instances, provisioned rows and placements.
    async fn nothing_left(&self, office: &Office) {
        until("nothing is left of the worker", async || {
            self.workers().await.is_empty()
        })
        .await;
        assert_eq!(self.pods_of_workers(office), Vec::<String>::new());
        self.volumes_gone().await;
        let rows = self.service.rows().await.unwrap();
        assert_eq!(rows.len(), 1, "only the coordinator's daemon: {rows:?}");
        let placed = read(self.dir(), |db| {
            let rows = SqlProjectStore::new(db, TenantId::default())
                .list()
                .unwrap();
            rows.into_iter()
                .flat_map(|r| r.placements)
                .collect::<Vec<_>>()
        })
        .await;
        assert!(
            placed.iter().all(|(d, _)| *d == office.daemon),
            "{placed:?}"
        );
    }

    /// The volume of every instance that was deleted is gone.
    async fn volumes_gone(&self) {
        until("the volumes are gone", async || self.listener.is_cleared()).await;
    }

    /// The instances in the cluster that are not the coordinator's.
    fn pods_of_workers(&self, office: &Office) -> Vec<String> {
        let all = self.listener.instances.all().into_iter();
        all.map(|(_, view)| view.spec.daemon_id)
            .filter(|id| *id != office.daemon)
            .collect()
    }
}

/// US1.1, US1.2, FR-001, FR-005, FR-012: a start is answered while its pod is held back, the tools
/// that need the session say `starting`, and the worker then runs alone on a daemon of its own,
/// of which its coordinator is told once.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_runs_in_a_pod_of_its_own_and_its_start_is_answered_at_once() {
    let (stand, office) = Stand::with_office().await;
    stand.listener.play(Play::HoldBack);
    let asked = std::time::Instant::now();
    let args = json!({"project": A, "branch": "feat/one"});
    let answer = stand.call(&office, "create_worktree", args.clone()).await;
    assert!(asked.elapsed() < Duration::from_secs(10));
    assert_eq!(
        answer.unwrap(),
        json!({"ref": "a / feat/one", "state": "starting"})
    );
    let again = stand
        .call(&office, "create_worktree", args)
        .await
        .unwrap_err();
    assert_eq!(again.code, "worktree_exists");
    for tool in [
        "get_session",
        "read_session_output",
        "send_session_input",
        "start_session",
    ] {
        let args = json!({"session": "a / feat/one", "text": "go"});
        let refused = stand.call(&office, tool, args).await.unwrap_err();
        assert_eq!(refused.code, "starting", "{tool}");
    }
    let held = stand
        .worker_when("the pod is held back", |w| w.instance.is_some())
        .await;
    assert_eq!(held.step, Some(StartStep::Pod));
    assert!(stand.units().await.is_empty(), "no unit before it runs");
    assert!(stand.told(&office).await.is_empty());

    stand.listener.play(Play::Run);
    let running = stand
        .worker_when("the worker runs", |w| w.state == WorkerState::Running)
        .await;
    let units = stand.units().await;
    assert_eq!(units.len(), 1);
    assert_eq!(units[0].record.id.as_str(), running.unit);
    assert_eq!(Some(&units[0].daemon), running.instance.as_ref());
    assert_ne!(units[0].daemon, office.daemon);
    let made = stand.pods_of_workers(&office);
    assert_eq!(made, [units[0].daemon.clone()], "one pod, for it alone");
    let role = |daemon: &str| {
        let all = stand.listener.instances.all().into_iter();
        let mut its = all.filter(|(_, view)| view.spec.daemon_id == daemon);
        its.next().map(|(_, view)| view.spec.role)
    };
    // The template's entry for the role sets the limits.
    assert_eq!(role(&made[0]), Some(InstanceRole::Worker));
    assert_eq!(role(&office.daemon), Some(InstanceRole::Coordinator));
    let started = json!({"ref": "a / feat/one", "task": null});
    let want = [("worker_started".to_owned(), started)];
    assert_eq!(stand.told(&office).await, want);
    let home = stand.listener.home(&units[0].daemon).unwrap();
    let area = |home: &Path| home.join("data/coordinator-areas").exists();
    assert!(area(&stand.listener.home(&office.daemon).unwrap()));
    assert!(
        !area(&home),
        "a worker has no part of the coordinator's area"
    );
    let read = json!({"session": "a / feat/one"});
    stand.call(&office, "get_session", read).await.unwrap();
}

/// US1.3, FR-007: `start_task` moves the item into its phase at once; a second start of it is
/// refused; the worker gets the brief.
#[tokio::test(flavor = "multi_thread")]
async fn a_started_task_is_taken_at_once_and_its_worker_gets_the_brief() {
    let (stand, office) = Stand::with_office().await;
    let task = stand.enqueue(&office, "one").await;
    stand.listener.play(Play::HoldBack);
    let start = json!({"task": task});
    let answer = stand
        .call(&office, "start_task", start.clone())
        .await
        .unwrap();
    assert_eq!(answer["state"], "starting");
    assert_eq!(answer["task"], json!(task));
    assert_eq!(stand.task(&office, &task).await["phase"], "plan");
    let again = stand.call(&office, "start_task", start).await.unwrap_err();
    assert_eq!(again.code, "task_running");
    assert_eq!(stand.workers().await.len(), 1);

    stand.listener.play(Play::Run);
    let row = stand
        .worker_when("the worker has its brief", |w| w.briefed)
        .await;
    assert_eq!(row.state, WorkerState::Running);
    assert_eq!(stand.task(&office, &task).await["unit"], json!(row.unit));
    let read = json!({"session": answer["unit"]});
    until("the brief is in its session", async || {
        let output = stand
            .call(&office, "read_session_output", read.clone())
            .await;
        output.is_ok_and(|o| o.to_string().contains("do one"))
    })
    .await;
    assert_eq!(stand.told(&office).await.len(), 1);
}

/// Another project, of another owner with a token of its own.
const B: &str = "remote:github.com/other/b";

/// US1.5, FR-005: the session of a worker in its own pod commits as the project's author and pushes
/// with the token its daemon was handed, asks and is answered, and reports its pull requests and
/// that it is done. Its daemon holds the access of its own project alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_in_its_own_pod_pushes_asks_and_reports_with_its_own_projects_access_only() {
    const TOKEN_A: &str = "fake-good-token-of-a";
    const TOKEN_B: &str = "fake-good-token-of-b";
    let stand = Stand::start().await;
    let remotes = stand.listener.remotes.path().to_path_buf();
    github_bare(&remotes, "other", "b");
    fake_github::seed_review_skipped(stand.listener.hub.path(), "other/b");
    let turn = crate::structured::fixture("text-turn.jsonl");
    let script = format!(
        "run echo done > work.txt && git add work.txt && git commit -qm work && \
         git push -q origin HEAD && echo pushed\non-message {}\n",
        turn.display()
    );
    for name in ["acme/a", "other/b"] {
        stand.listener.seed(name, &script);
    }
    // From here on every repository is private, and served over HTTP.
    let forge = fake_github::start(&remotes, true);
    *stand.listener.base.lock().unwrap() = forge.base.clone();
    let projects = [(A, TOKEN_A), (B, TOKEN_B)];
    let (stand, office) = stand.furnished_over(&projects).await;

    for (n, (project, token)) in projects.into_iter().enumerate() {
        let args = json!({"project": project, "branch": "feat/work"});
        stand.call(&office, "create_worktree", args).await.unwrap();
        until("the worker runs", async || {
            let rows = stand.workers().await;
            let runs = |w: &&WorkerRecord| w.project == project && w.state == WorkerState::Running;
            rows.iter().filter(runs).count() == 1
        })
        .await;
        let rows = stand.workers().await;
        let row = rows.iter().find(|w| w.project == project).unwrap();
        let daemon = row.instance.clone().unwrap();
        let units = stand.units().await;
        let unit = units.iter().find(|u| u.record.id.as_str() == row.unit);
        let session = unit.unwrap().session_id.clone().unwrap();
        let at = stand.worktree(row);

        // It pushes from its session, with nothing but what the session's environment gives it.
        let ran = {
            let at = at.clone();
            let read = move || crate::structured::record(&at, "run-record");
            tokio::task::spawn_blocking(read).await.unwrap()
        };
        assert_eq!(ran, "pushed\n");
        let head = git(&at, &["rev-parse", "HEAD"]);
        let author = git(&at, &["log", "-1", "--format=%an <%ae> %cn <%ce>", "HEAD"]);
        assert_eq!(author, "Ada <ada@example.com> Ada <ada@example.com>");
        let name = project.strip_prefix("remote:github.com/").unwrap();
        let pushes = forge.pushes();
        assert_eq!(pushes.len(), n + 1, "{pushes:?}");
        let pushed = (
            name.to_owned(),
            "refs/heads/feat/work".to_owned(),
            head,
            token.to_owned(),
        );
        assert_eq!(pushes[n], pushed);

        // The access of its own project, and no other's.
        let state = stand.state_of(&daemon);
        let held = state.task_tokens().held();
        assert!(!held.is_empty());
        assert!(held.iter().all(|h| h.project == project), "{held:?}");
        let there = state.catalog_snapshot().projects;
        assert_eq!(there.len(), 1, "its project alone: {there:?}");

        let worker = async |tool: &str, args| {
            stand
                .call_from(&daemon, &session, tool, args)
                .await
                .unwrap()
        };
        let ask = json!({"subject": "Which port?", "request_id": format!("q{n}")});
        worker("ask_coordinator", ask).await;
        let inbox = stand.call(&office, "read_inbox", json!({})).await.unwrap();
        assert!(inbox.to_string().contains("Which port?"), "{inbox}");
        let answer = json!({"request_id": format!("q{n}"), "text": "Port 80."});
        let answered = stand.call(&office, "answer_question", answer).await;
        answered.unwrap();
        until("the worker is told of the answer", async || {
            let typed = crate::structured::stdin_lines(&at);
            typed.iter().any(|line| line.contains("read_inbox"))
        })
        .await;
        let inbox = worker("read_inbox", json!({})).await;
        assert!(inbox.to_string().contains("Port 80."), "{inbox}");
        worker("report_pr", json!({"number": 7 + n})).await;
        let listed = stand.call(&office, "list_prs", json!({})).await.unwrap();
        let mine = |p: &&Value| p["number"] == json!(7 + n);
        let listed = listed["prs"].as_array().unwrap().iter().find(mine).cloned();
        assert!(listed.is_some_and(|p| p.to_string().contains("feat/work")));
        let done = json!({"outcome": "succeeded", "prs": [{"number": 7 + n}]});
        worker("report_done", done).await;
        let inbox = stand.call(&office, "read_inbox", json!({})).await.unwrap();
        assert!(inbox.to_string().contains("done: succeeded"), "{inbox}");
    }
}

/// What was stored until now, was stored a second more than a minute earlier: a grouped event is due.
pub(crate) const A_MINUTE_AGO: &str = "UPDATE messages SET created_at = created_at - 61";

pub(crate) async fn run_sql(dir: &Path, sql: impl Into<String>) {
    let sql: &'static str = sql.into().leak();
    read(dir, move |db| {
        let done = db.block_on(async { sqlx::raw_sql(sql).execute(db.pool()).await });
        done.unwrap().unwrap();
    })
    .await;
}

/// `git init --bare` over the played remote of [`A`]: a repository without a commit.
fn empty_remote(stand: &Stand) {
    let bare = stand.listener.remotes.path().join("acme/a.git");
    std::fs::remove_dir_all(&bare).unwrap();
    let made = std::process::Command::new("git")
        .args(["init", "-q", "--bare"])
        .arg(&bare)
        .status();
    assert!(made.unwrap().success());
}

/// US1.6, US1.7, FR-032: what a start is refused for, without a claim, a row or an instance.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_is_refused_for_a_template_that_makes_no_workers_and_a_project_without_a_url() {
    let (stand, office) = Stand::with_office().await;
    let task = stand.enqueue(&office, "one").await;
    let mut invalid = template(4);
    invalid.image = String::new();
    let mut keep = template(4);
    keep.storage.retention = micold_core::fleet::daemon_instance::spec::Retention::Keep;
    let refused = async |code: &str| {
        let start = stand
            .call(&office, "start_task", json!({"task": task}))
            .await;
        assert_eq!(start.unwrap_err().code, code);
        let direct = json!({"project": A, "branch": "x"});
        let direct = stand.call(&office, "create_worktree", direct).await;
        assert_eq!(direct.unwrap_err().code, code);
        assert_eq!(stand.task(&office, &task).await["phase"], "todo");
        assert!(stand.workers().await.is_empty());
    };
    stand.templates.put(TEMPLATE, invalid);
    refused("no_template").await;
    stand.templates.put(TEMPLATE, keep);
    refused("retention_keep").await;
    stand.templates.set_down(true);
    refused("no_capacity").await;
    stand.templates.set_down(false);
    stand.templates.put(TEMPLATE, template(1));
    refused("no_capacity").await;
    stand.templates.put(TEMPLATE, template(4));
    stand
        .sql("UPDATE project_repositories SET url = 'https://gitlab.com/acme/a.git'")
        .await;
    let start = stand
        .call(&office, "start_task", json!({"task": task}))
        .await;
    let start = start.unwrap_err().code;
    assert!(
        ["no_repository_url", "several_repositories"].contains(&start.as_str()),
        "{start}"
    );
}

/// US1.7: a project that is not on github.com has no URL that a new daemon can clone.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_without_a_github_url_starts_no_worker() {
    let (stand, office) = Stand::with_office().await;
    let b = "remote:gitlab.com/acme/b";
    let mut ws = stand.api.client().await;
    register(&mut ws, &[b]).await;
    let saved = ws
        .ask(json!({"id":7,"type":"update_project","project":b,"patch":{
            "git_identity":{"name":"Ada","email":"ada@example.com"}}}))
        .await;
    assert_eq!(saved["type"], "project_registry", "{saved}");
    let set = ws
        .ask(json!({"id":8,"type":"set_coordinator_projects",
            "coordinator":office.coordinator,"projects":[A, b]}))
        .await;
    assert_ne!(set["type"], "error", "{set}");
    let args = json!({"project": b, "branch": "x"});
    let refused = stand
        .call(&office, "create_worktree", args)
        .await
        .unwrap_err();
    assert_eq!(refused.code, "no_repository_url");
    assert!(refused.message.contains("repository b"), "{refused:?}");
    assert!(stand.workers().await.is_empty());
}

/// Plan *Design* 2: a coordinator that is being removed, or was while its call was on its way,
/// starts nothing, and its item ends cancelled.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_coordinator_starts_nothing_and_its_item_is_cancelled() {
    let (stand, office) = Stand::with_office().await;
    let task = stand.enqueue(&office, "one").await;
    stand.coordinator_is(PodState::Removing).await;
    let start = stand
        .call(&office, "start_task", json!({"task": task}))
        .await;
    assert_eq!(start.unwrap_err().code, "removed");
    assert_eq!(stand.task(&office, &task).await["phase"], "cancelled");
    let args = json!({"project": A, "branch": "x"});
    let direct = stand.call(&office, "create_worktree", args).await;
    assert_eq!(direct.unwrap_err().code, "removed");
    assert!(stand.workers().await.is_empty());
}

/// Edge case of the spec: a coordinator without a pod of its own still gets one for its worker.
#[tokio::test(flavor = "multi_thread")]
async fn a_coordinator_without_a_pod_gets_one_for_its_worker() {
    let (stand, office) = Stand::with_office().await;
    stand
        .sql("UPDATE coordinator_runtime SET placement = 'none', instance = NULL")
        .await;
    let args = json!({"project": A, "branch": "x"});
    stand.call(&office, "create_worktree", args).await.unwrap();
    let row = stand
        .worker_when("the worker runs", |w| w.state == WorkerState::Running)
        .await;
    assert_ne!(row.instance.as_ref(), Some(&office.daemon));
}

/// T020, invariant 6: an orchestrator that stopped at any step of a start goes on with it: one
/// row, one instance, the item in its phase, the message once.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_goes_on_after_a_restart_at_every_step() {
    let (mut stand, office) = Stand::with_office().await;
    let task = stand.enqueue(&office, "one").await;
    stand.listener.play(Play::HoldBack);
    let start = json!({"task": task});
    stand.call(&office, "start_task", start).await.unwrap();
    let first = stand
        .worker_when("the instance is asked for", |w| w.instance.is_some())
        .await;
    // While it waits for its pod, and with the instance not made yet.
    for sql in [
        "UPDATE worker_pods SET cause = NULL",
        "DELETE FROM provision_attempts; DELETE FROM provisioned_daemons \
         WHERE id = (SELECT instance FROM worker_pods)",
    ] {
        let (dir, listener, templates) = stand.stop().await;
        if sql.starts_with("DELETE") {
            let name = instance_name(first.instance.as_ref().unwrap());
            // The row can be stored before its instance is made: then there is nothing to delete.
            let _ = listener.instances.delete(&name).await;
        }
        run_sql(dir.path(), sql).await;
        stand = Stand::on(dir, listener, templates).await;
        assert_eq!(stand.workers().await[0].instance, first.instance);
    }
    stand.listener.play(Play::Run);
    let runs = |w: &WorkerRecord| w.briefed;
    let row = stand.worker_when("the worker runs", runs).await;
    assert_eq!(row.instance, first.instance, "made under the stored id");
    // The world is ahead of the row: each step finds what is there and takes it over.
    let session = stand.units().await[0].session_id.clone();
    for step in ["clone", "workspace", "session"] {
        let back = Box::leak(
            format!(
                "UPDATE worker_pods SET state = 'starting', step = '{step}', briefed = 0, \
                 running_since = NULL, online_at = 1700000000; \
                 UPDATE queue_tasks SET unit_id = NULL; \
                 DELETE FROM message_state; DELETE FROM messages; DELETE FROM units"
            )
            .into_boxed_str(),
        );
        stand = stand.restart_after(back).await;
        let row = stand.worker_when(step, runs).await;
        assert_eq!(row.instance, first.instance, "{step}: {row:?}");
        let units = stand.units().await;
        assert_eq!(units.len(), 1, "{step}");
        assert_eq!(
            units[0].session_id, session,
            "{step}: the session is taken over"
        );
        assert_eq!(stand.told(&office).await.len(), 1, "{step}");
        until("its daemons are back", async || {
            online(&stand, &office.daemon).await
        })
        .await;
        assert_eq!(stand.task(&office, &task).await["phase"], "plan", "{step}");
    }
    assert_eq!(stand.pods_of_workers(&office).len(), 1);
}

/// Plan *Design* 2: a crash between the claim and the row leaves a task that the boot puts back.
#[tokio::test(flavor = "multi_thread")]
async fn a_claim_without_a_row_is_undone_at_boot() {
    let (stand, office) = Stand::with_office().await;
    let task = stand.enqueue(&office, "one").await;
    stand.listener.play(Play::HoldBack);
    let start = json!({"task": task});
    stand.call(&office, "start_task", start).await.unwrap();
    let stand = stand.restart_after("DELETE FROM worker_pods").await;
    until("the coordinator is back", async || {
        online(&stand, &office.daemon).await
    })
    .await;
    assert_eq!(stand.task(&office, &task).await["phase"], "todo");
}

/// The one start of `task` that failed, as its coordinator is told.
async fn the_failure(stand: &Stand, office: &Office) -> Value {
    until("the coordinator is told", async || {
        !stand.told(office).await.is_empty()
    })
    .await;
    let told = stand.told(office).await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].0, "worker_start_failed");
    told[0].1.clone()
}

/// US4.1, FR-009, SC-006: three pods are made and removed one after the other, then the start
/// fails: the item is back in TODO, its coordinator is told once, nothing is left.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_fails_after_three_pods_and_leaves_nothing() {
    let (stand, office) = Stand::with_office().await;
    let (first, second) = (
        stand.enqueue(&office, "one").await,
        stand.enqueue(&office, "two").await,
    );
    let creates = stand.listener.instances.creates();
    let failed = DaemonInstanceStatus::new(Phase::Failed).with_reason(Reason::StorageFailed);
    stand.listener.play(Play::Refuse(failed.into()));
    let start = json!({"task": first});
    stand
        .call(&office, "start_task", start.clone())
        .await
        .unwrap();
    until("the start failed", async || {
        let pods = stand.pods_of_workers(&office);
        assert!(pods.len() < 2, "never two pods for one worker: {pods:?}");
        !stand.told(&office).await.is_empty()
    })
    .await;
    assert_eq!(stand.listener.instances.creates() - creates, 3);
    let body = the_failure(&stand, &office).await;
    assert_eq!(
        (&body["task"], &body["attempts"]),
        (&json!(first), &json!(3))
    );
    assert!(body["cause"].as_str().unwrap().contains("volume"), "{body}");
    assert!(
        !body.to_string().contains("prov-"),
        "no daemon is named: {body}"
    );
    stand.nothing_left(&office).await;
    let item = stand.task(&office, &first).await;
    assert_eq!(item["phase"], "todo");
    assert!(item["position"].as_u64() < stand.task(&office, &second).await["position"].as_u64());

    stand.listener.play(Play::Run);
    stand.call(&office, "start_task", start).await.unwrap();
    stand.worker_when("it starts again", |w| w.briefed).await;
}

/// US4.2: a repository without a commit ends the start at once.
#[tokio::test(flavor = "multi_thread")]
async fn a_clone_that_another_pod_does_not_cure_ends_the_start_at_once() {
    let (stand, office) = Stand::with_office().await;
    let creates = stand.listener.instances.creates();
    empty_remote(&stand);
    let args = json!({"project": A, "branch": "x"});
    stand.call(&office, "create_worktree", args).await.unwrap();
    let body = the_failure(&stand, &office).await;
    assert!(body["cause"].as_str().unwrap().contains("empty"), "{body}");
    assert_eq!(stand.listener.instances.creates() - creates, 1);
    stand.nothing_left(&office).await;
}

/// FR-009: a clone that broke off is tried again in a new pod.
#[tokio::test(flavor = "multi_thread")]
async fn a_clone_that_broke_off_is_a_failed_attempt() {
    let (stand, office) = Stand::with_office().await;
    let creates = stand.listener.instances.creates();
    let objects = stand.listener.remotes.path().join("acme/a.git/objects");
    let away = stand.listener.remotes.path().join("away");
    std::fs::rename(&objects, &away).unwrap();
    std::fs::create_dir(&objects).unwrap();
    let args = json!({"project": A, "branch": "x"});
    stand.call(&office, "create_worktree", args).await.unwrap();
    let row = stand
        .worker_when("an attempt failed", |w| w.attempts > 0)
        .await;
    assert_eq!(row.cause.as_deref(), Some("worker.pod.clone_broken_off"));
    std::fs::remove_dir(&objects).unwrap();
    std::fs::rename(&away, &objects).unwrap();
    let ends = |w: &WorkerRecord| w.state != WorkerState::Starting;
    let row = stand.worker_when("the start ended", ends).await;
    assert_eq!(row.state, WorkerState::Running, "{row:?}");
    assert!(stand.listener.instances.creates() - creates > 1);
}

/// FR-009: without the listener nothing is counted, and the start goes on once it is back.
#[tokio::test(flavor = "multi_thread")]
async fn a_listener_that_is_not_running_costs_no_attempt() {
    let (stand, office) = Stand::with_office().await;
    stand.listener.play(Play::Silent);
    let args = json!({"project": A, "branch": "x"});
    stand.call(&office, "create_worktree", args).await.unwrap();
    let waits = |w: &WorkerRecord| w.cause.as_deref() == Some("worker.pod.listener_not_running");
    let row = stand.worker_when("it waits for the listener", waits).await;
    assert_eq!((row.state, row.attempts), (WorkerState::Starting, 0));
    stand.listener.play(Play::Run);
    let runs = |w: &WorkerRecord| w.state == WorkerState::Running;
    let ran = stand.worker_when("it runs", runs).await;
    assert_eq!((ran.instance, ran.attempts), (row.instance, 0));
}

/// Who cancels a start.
#[derive(Debug, Clone, Copy, PartialEq)]
enum By {
    Task,
    User,
    Close,
    Delete,
}

/// US4.3, FR-011: a start that is cancelled by `cancel_task`, the user, `close_unit` or
/// `delete_worktree` leaves nothing, its item is cancelled, and only a user's cancel is told.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_start_leaves_nothing() {
    let (stand, office) = Stand::with_office().await;
    let mut told = 0;
    for by in [By::Task, By::User, By::Close, By::Delete] {
        let task = stand.enqueue(&office, "one").await;
        stand.listener.play(Play::HoldBack);
        let started = stand
            .call(&office, "start_task", json!({"task": task}))
            .await;
        let unit = started.unwrap()["unit"].clone();
        stand
            .worker_when("the pod is held back", |w| w.instance.is_some())
            .await;
        let mut ws = stand.api.client().await;
        let deleted = ws
            .ask(json!({"id":1,"type":"delete_project","project":A}))
            .await;
        assert_eq!(deleted["reason"], "still_placed", "{deleted}");
        match by {
            By::User => {
                let done = ws
                    .ask(json!({"id":2,"type":"cancel_queue_task","task":task}))
                    .await;
                assert_ne!(done["type"], "error", "{done}");
                told += 1;
            }
            By::Task => {
                let args = json!({"task": task});
                stand.call(&office, "cancel_task", args).await.unwrap();
            }
            By::Close | By::Delete => {
                let tool = if by == By::Close {
                    "close_unit"
                } else {
                    "delete_worktree"
                };
                let args = json!({"session": unit});
                let done = stand.call(&office, tool, args).await.unwrap();
                assert_eq!(done["state"], "cancelled", "{done}");
            }
        }
        assert_eq!(
            stand.task(&office, &task).await["phase"],
            "cancelled",
            "{by:?}"
        );
        stand.nothing_left(&office).await;
        let all = stand.told(&office).await;
        assert_eq!(all.len(), told, "{by:?}: {all:?}");
    }
    let body = the_failure(&stand, &office).await;
    assert_eq!(body["cause"], "cancelled by the user");
}

/// FR-011: the worker of a coordinator that is removed while it starts goes with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_ends_when_its_coordinator_is_removed() {
    let (stand, office) = Stand::with_office().await;
    let task = stand.enqueue(&office, "one").await;
    stand.listener.play(Play::HoldBack);
    let start = json!({"task": task});
    stand.call(&office, "start_task", start).await.unwrap();
    stand
        .worker_when("the pod is held back", |w| w.instance.is_some())
        .await;
    stand.coordinator_is(PodState::Removing).await;
    stand.nothing_left(&office).await;
    assert_eq!(stand.task(&office, &task).await["phase"], "cancelled");
    assert!(stand.told(&office).await.is_empty());
}

/// Plan *Design* 3: a start that ended while the orchestrator was stopped, or whose release was
/// cut off, is released by the next one, and told once.
#[tokio::test(flavor = "multi_thread")]
async fn a_release_goes_on_after_a_restart() {
    let (stand, office) = Stand::with_office().await;
    stand.listener.play(Play::HoldBack);
    let args = json!({"project": A, "branch": "x"});
    stand.call(&office, "create_worktree", args).await.unwrap();
    stand
        .worker_when("the pod is held back", |w| w.instance.is_some())
        .await;
    let stand = stand
        .restart_after("UPDATE worker_pods SET state = 'releasing', step = NULL")
        .await;
    stand.nothing_left(&office).await;
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        // A clone names github.com as its origin: nothing here may reach it.
        .env("GIT_ALLOW_PROTOCOL", "file")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "git {args:?}: {said}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// What the stand-in `claude` does with a message in a worktree of [`A`].
#[derive(Clone, Copy)]
enum Turns {
    /// It answers, and the turn ends.
    End,
    /// The turn begins and does not end.
    Hang,
}

impl Stand {
    /// [`Self::with_office`] over a repository whose worktrees show nothing of the stand-in
    /// `claude`, which does `turns`.
    async fn with_clean_office(turns: Turns) -> (Self, Office) {
        let (stand, office) = Self::with_office().await;
        stand.seeded(office, turns)
    }

    /// [`Self::with_clean_office`] on a clock that goes with the system's (#3141).
    async fn with_office_now(turns: Turns) -> (Self, Office) {
        let (stand, office) = Self::start_running().await.furnished().await;
        stand.seeded(office, turns)
    }

    /// [`Self::with_office_now`] over a repository whose stand-in does `script`.
    async fn with_office_scripted(script: &str) -> (Self, Office) {
        let (stand, office) = Self::start_running().await.furnished().await;
        stand.listener.seed("acme/a", script);
        (stand, office)
    }

    /// The stand with `office`, its repository showing nothing of the stand-in `claude`.
    fn seeded(self, office: Office, turns: Turns) -> (Self, Office) {
        let stand = self;
        let script = match turns {
            Turns::End => {
                let turn = crate::structured::fixture("text-turn.jsonl");
                format!("on-message {}\n", turn.display())
            }
            Turns::Hang => "await-stdin\n".repeat(50),
        };
        stand.listener.seed("acme/a", &script);
        (stand, office)
    }

    /// A worker of `office` on `branch`, once it runs.
    async fn worker(&self, office: &Office, branch: &str) -> WorkerRecord {
        let args = json!({"project": A, "branch": branch});
        self.call(office, "create_worktree", args).await.unwrap();
        self.worker_when("the worker runs", |w| {
            w.state == WorkerState::Running && w.briefed
        })
        .await
    }

    /// The worktree of `row`. It is read from the volume, which stays while the pod is given back (#3298): one
    /// whose task has no work for it comes back by nothing that a test could wait for.
    fn worktree(&self, row: &WorkerRecord) -> PathBuf {
        let home = self.listener.home(row.instance.as_ref().unwrap()).unwrap();
        let catalog = JsonFileStore::at(home.join("data/projects.json")).load();
        let project = catalog.workspace.projects[0].path.clone();
        let listed = git(&project, &["worktree", "list", "--porcelain"]);
        let mut at = None;
        for line in listed.lines() {
            if let Some(path) = line.strip_prefix("worktree ") {
                at = Some(PathBuf::from(path));
            }
            if line == format!("branch refs/heads/{}", row.branch) {
                return at.unwrap();
            }
        }
        panic!("no worktree of {}: {listed}", row.branch);
    }

    /// Whether a session on `row`'s daemon is in a turn.
    fn in_turn(&self, row: &WorkerRecord) -> bool {
        let pods = self.listener.pods.lock().unwrap();
        let daemon = pods[row.instance.as_ref().unwrap()].daemon.as_ref();
        daemon.is_some_and(|daemon| !daemon.state.sessions_in_turn().is_empty())
    }

    /// The worker of `row` was asked for its hand-off (#3060) for the `times`th time: all it was told so far.
    async fn is_asked(&self, row: &WorkerRecord, times: usize) -> String {
        // One without a pod gets it back first (#2968).
        until("its pod is there", async || {
            let pods = self.listener.pods.lock().unwrap();
            let pod = pods.get(row.instance.as_ref().unwrap());
            pod.is_some_and(|pod| pod.daemon.is_some())
        })
        .await;
        let at = self.worktree(row);
        let told = || crate::structured::stdin_lines(&at).join("\n");
        until("it is asked for its hand-off", async || {
            told().matches("report_hand_off(").count() == times
        })
        .await;
        told()
    }

    /// The worker of `row` is asked for its hand-off and reports it.
    async fn hands_off(&self, row: &WorkerRecord) {
        self.is_asked(row, 1).await;
        let (daemon, session) = (row.instance.as_ref().unwrap(), self.session(row).await);
        let report = json!({"prs_merged": true, "issue": "closed", "body": "each line holds"});
        let said = self.call_from(daemon, &session, "report_hand_off", report);
        assert!(said.await.unwrap()["task"].is_string());
    }

    /// GitHub answers no more reads of pull requests: what a test writes of one into the store stands.
    fn github_reads_fail(&self) {
        self.listener.github.fail("/graphql", 503);
    }

    /// Push the branch of `worktree` to the played remote.
    fn push(&self, worktree: &Path) {
        let base = self.listener.base.lock().unwrap().clone();
        let ours = format!("url.{base}/.insteadOf=https://github.com/");
        git(worktree, &["-c", &ours, "push", "-q", "origin", "HEAD"]);
    }

    /// The daemon of `row` answers and the driver of its pod knows that: one it has not heard for a
    /// minute gives its place, however soon it would answer.
    async fn is_seen(&self, row: &WorkerRecord) {
        self.settle().await;
        self.worker_when("its daemon is seen", |w| {
            w.unit == row.unit && w.unlinked_since.is_none()
        })
        .await;
    }

    async fn close(&self, office: &Office, row: &WorkerRecord) -> Value {
        let args = json!({"session": row.unit});
        self.call(office, "close_unit", args).await.unwrap()
    }

    /// Move the clock past the next check of a kept pod.
    fn later(&self, seconds: u64) {
        let clock = &self.api.orchestrator.clock;
        clock.advance(Duration::from_secs(seconds));
    }

    /// `seconds` go by, slowly enough that the daemons answer in time and stay online.
    async fn passes(&self, seconds: u64) {
        // A daemon is offline after 9 s without an answer, and is asked after 3 s: with one that is
        // at most 2 s old 6 s may go by, and 8 s after each new one.
        let (mut left, mut step) = (seconds, 6);
        let answer = async || until("the daemons answer", async || self.heard(2).await).await;
        answer().await;
        while left > 0 {
            let by = step.min(left);
            self.later(by);
            // No step is long enough to find a link silent, so asking at once only sends the ping.
            self.listener.link_checks.send_replace(());
            answer().await;
            (left, step) = (left - by, 8);
        }
        tokio::time::sleep(LOOK * 5).await;
    }

    /// Wait until the killed `daemon` is offline. A ping that was still answered needs another round.
    async fn goes_offline(&self, daemon: &str) {
        until("the daemon is offline", async || {
            // Little enough that its coordinator is not replaced meanwhile.
            self.later(10);
            // A check of the link may pass first.
            for _ in 0..100 {
                if !online(self, daemon).await {
                    return true;
                }
                tokio::time::sleep(LOOK).await;
            }
            false
        })
        .await;
    }

    /// Whether every daemon that is online answered within the last `seconds` of the clock. One whose pod
    /// went is still online until the clock moves on, and is not waited for: it never answers.
    async fn heard(&self, seconds: i64) -> bool {
        let daemons = self.api.orchestrator.daemons().await;
        let up = self.listener.up();
        let is_up = |d: &&Value| up.iter().any(|id| d["id"] == *id);
        let mut online = daemons
            .iter()
            .filter(|d| d["health"] == "online")
            .filter(is_up);
        online.all(|d| d["last_seen"].as_i64().unwrap() >= self.now() - seconds)
    }

    async fn kept_told(&self, office: &Office) -> Vec<Value> {
        let told = self.told(office).await.into_iter();
        let kept = told.filter(|(event, _)| event == "worker_kept");
        kept.map(|(_, body)| body).collect()
    }
}

/// US2.1, SC-004: a worker with nothing unsaved is released when its unit is closed, and its place
/// is free. Its session is ended by the driver, not by the look of the board.
#[tokio::test(flavor = "multi_thread")]
async fn a_closed_worker_with_nothing_unsaved_gives_its_pod_back() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let task = stand.enqueue(&office, "one").await;
    let start = json!({"task": task});
    let started = stand.call(&office, "start_task", start).await.unwrap();
    let row = stand.worker_when("it runs", |w| w.briefed).await;
    let at = stand.worktree(&row);
    std::fs::write(at.join("done"), "").unwrap();
    git(&at, &["add", "done"]);
    git(&at, &["commit", "-qm", "work"]);
    stand.push(&at);
    until("its turn ended", async || !stand.in_turn(&row)).await;
    // By the name the start gave it, as its coordinator does.
    let args = json!({"session": started["unit"]});
    let closed = stand.call(&office, "close_unit", args).await.unwrap();
    assert_eq!(
        (&closed["state"], &closed["pod"]),
        (&json!("done"), &json!("released"))
    );
    stand.nothing_left(&office).await;
    assert!(stand.kept_told(&office).await.is_empty());
}

/// US2.3, US2.5, FR-018, FR-019: what is not pushed keeps the worker, the coordinator is told of it
/// once, and it goes by itself once a session that a user started has pushed it (#2968: its pod is
/// given back before that).
#[tokio::test(flavor = "multi_thread")]
async fn unsaved_work_keeps_the_worker_until_it_is_pushed() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    let at = stand.worktree(&row);
    std::fs::write(at.join("mine"), "").unwrap();
    git(&at, &["add", "mine"]);
    git(&at, &["commit", "-qm", "not pushed"]);
    std::fs::write(at.join("draft"), "").unwrap();
    let closed = stand.close_kept(&office, &row).await;
    let left = &closed["unsaved"]["repositories"][0];
    assert!(left["files"].to_string().contains("draft"), "{left}");
    assert_eq!(left["commits"][0]["subject"], "not pushed");
    assert_eq!(stand.units().await[0].record.state, UnitState::Done);
    let told = stand.kept_told(&office).await;
    assert_eq!(told.len(), 1);
    assert_eq!(told[0]["ref"], "a / feat/one");
    assert_eq!(told[0]["unsaved"], closed["unsaved"]);

    stand.is_away(&row).await;
    done::start_session(&stand, &row.unit).await;
    stand.is_back(&row).await;

    // Nothing changed: the next check says the same and tells nobody.
    let first = stand.workers().await[0].checked_at;
    stand.later(31);
    let again = |w: &WorkerRecord| w.checked_at > first;
    let kept = stand.worker_when("it is checked again", again).await;
    assert_eq!(kept.state, WorkerState::Kept);
    assert_eq!(stand.close(&office, &row).await["pod"], "kept");
    assert_eq!(stand.kept_told(&office).await.len(), 1);

    std::fs::remove_file(at.join("draft")).unwrap();
    stand.push(&at);
    stand.later(31);
    stand.nothing_left(&office).await;
}

/// US2.2: a squash merge leaves commits on no remote; the head that GitHub showed covers them.
#[tokio::test(flavor = "multi_thread")]
async fn a_merged_pull_request_is_nothing_unsaved() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    let at = stand.worktree(&row);
    std::fs::write(at.join("mine"), "").unwrap();
    git(&at, &["add", "mine"]);
    git(&at, &["commit", "-qm", "squashed"]);
    let head = git(&at, &["rev-parse", "HEAD"]);
    stand.github_reads_fail();
    let monitor = format!(
        "INSERT INTO pr_monitors (id, tenant_id, coordinator_id, project, repository, number, state, \
         ci, review, head_sha, version, read_at, failing_checks, created_at) VALUES ('m1', 'default', '{}', '{A}', 'a', 7, \
         'merged', 'none', 'none', '{head}', 1, 1, '[]', 1)",
        office.coordinator
    );
    stand.sql(Box::leak(monitor.into_boxed_str())).await;
    // As the board closes it, with no call.
    stand
        .sql("UPDATE units SET state = 'done' WHERE id = (SELECT unit_id FROM worker_pods)")
        .await;
    stand.nothing_left(&office).await;
    assert!(stand.kept_told(&office).await.is_empty());
}

/// US2.6, #2968 FR-002: closed while its daemon cannot be reached, a worker is not given up at once:
/// it is checked when the daemon is back.
#[tokio::test(flavor = "multi_thread")]
async fn work_that_cannot_be_read_is_read_once_the_daemon_is_back() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    let daemon = row.instance.clone().unwrap();
    stand.listener.kill(&daemon);
    stand.goes_offline(&daemon).await;
    let closed = stand.close(&office, &row).await;
    assert_eq!(closed["pod"], "checking", "{closed}");
    stand.listener.revive(&daemon).await;
    until("its daemon is back", async || online(&stand, &daemon).await).await;
    stand.leaps(61).await;
    stand.nothing_left(&office).await;
    assert!(stand.kept_told(&office).await.is_empty());
}

/// US2.8, FR-017: the last turn may end within ten minutes; then the session is stopped and the
/// check runs.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_that_does_not_end_is_stopped_after_ten_minutes() {
    let (stand, office) = Stand::with_clean_office(Turns::Hang).await;
    let task = stand.enqueue(&office, "one").await;
    let start = json!({"task": task});
    stand.call(&office, "start_task", start).await.unwrap();
    let row = stand.worker_when("it has its brief", |w| w.briefed).await;
    until("it is in a turn", async || stand.in_turn(&row)).await;
    assert_eq!(stand.close(&office, &row).await["pod"], "checking");
    stand.passes(590).await;
    assert_eq!(stand.workers().await[0].state, WorkerState::Checking);
    assert!(stand.in_turn(&row), "its turn goes on");
    stand.passes(15).await;
    stand.nothing_left(&office).await;
}

/// US2.9, FR-033: the pod of a worker that failed stays until its unit is closed.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_worker_keeps_its_pod_until_it_is_closed() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    for state in ["failed", "stopped"] {
        let sql = format!("UPDATE units SET state = '{state}'");
        stand.sql(Box::leak(sql.into_boxed_str())).await;
        tokio::time::sleep(LOOK * 10).await;
        assert_eq!(stand.workers().await[0].state, WorkerState::Running);
    }
    assert_eq!(stand.close(&office, &row).await["pod"], "released");
    stand.nothing_left(&office).await;
}

/// US2.10, FR-033: `delete_worktree` ends the session at once, and takes no unsaved work with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_worktree_goes_with_its_pod_and_stays_with_unsaved_work() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    let args = json!({"session": "a / feat/one"});
    let deleted = stand
        .call(&office, "delete_worktree", args.clone())
        .await
        .unwrap();
    assert_eq!(deleted, json!({"ref": "a / feat/one", "state": "released"}));
    assert_eq!(stand.units().await[0].record.state, UnitState::Stopped);
    stand.nothing_left(&office).await;
    let gone = stand.call(&office, "delete_worktree", args.clone()).await;
    assert_eq!(gone.unwrap_err().code, "not_found");

    let second = stand.worker(&office, "feat/one").await;
    assert_ne!(second.unit, row.unit);
    let at = stand.worktree(&second);
    std::fs::write(at.join("draft"), "").unwrap();
    let kept = stand
        .delete_kept(&office, "a / feat/one", &second.unit)
        .await;
    assert!(kept["unsaved"].to_string().contains("draft"), "{kept}");
    assert!(at.join("draft").exists());
    let stopped = stand.units().await;
    assert!(stopped.iter().all(|u| u.record.state == UnitState::Stopped));
    assert_eq!(stand.kept_told(&office).await.len(), 1);
}

/// T030: a deletion that fails is tried again, and an orchestrator that stopped at any point of a
/// close goes on with it; so does one that was away while the unit was closed.
#[tokio::test(flavor = "multi_thread")]
async fn a_close_goes_on_after_a_restart_and_a_failed_deletion() {
    let (mut stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    let at = stand.worktree(&row);
    std::fs::write(at.join("draft"), "").unwrap();
    // Closed while no pods of workers are made; then cut off before and after each change. A finished
    // worker gives its pod back once its session is over (#2968): only the last one stays, whose
    // session goes on.
    for (back, stays) in [
        ("UPDATE units SET state = 'done'", false),
        (
            "UPDATE worker_pods SET state = 'checking', unsaved = NULL, checked_at = NULL, by_hand = 0",
            false,
        ),
        ("UPDATE worker_pods SET state = 'kept', by_hand = 0", true),
    ] {
        if stand.workers().await[0].pod == PodAt::Away {
            let started = done::start_session(&stand, &row.unit).await;
            assert_eq!(started["type"], "ok", "{started}");
            stand.is_back(&row).await;
        }
        stand = stand.restart_after(back).await;
        let kept = |w: &WorkerRecord| {
            w.state == WorkerState::Kept
                && w.unsaved.as_ref().is_some_and(|u| u.contains("draft"))
                && if stays { w.by_hand } else { w.pod == PodAt::Away }
        };
        stand.worker_when(back, kept).await;
        assert_eq!(stand.kept_told(&office).await.len(), 1, "{back}");
    }
    stand.is_seen(&row).await;
    stand.listener.instances.set_down(true);
    std::fs::remove_file(at.join("draft")).unwrap();
    stand.leaps(31).await;
    let releasing = |w: &WorkerRecord| w.state == WorkerState::Releasing;
    stand.worker_when("nothing is unsaved", releasing).await;
    tokio::time::sleep(LOOK * 10).await;
    assert_eq!(stand.workers().await.len(), 1, "the row stays");
    let mut stand = stand.restart().await;
    assert_eq!(stand.workers().await[0].state, WorkerState::Releasing);
    stand.listener.instances.set_down(false);
    stand.nothing_left(&office).await;
    stand = stand.restart().await;
    stand.nothing_left(&office).await;
}

/// FR-021, T033: a worker's daemon that belongs to no row is released when nothing in it is
/// unsaved, and else left where its owner sees it.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_daemon_without_a_worker_is_checked_and_released() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    let daemon = row.instance.clone().unwrap();
    let at = stand.worktree(&row);
    std::fs::write(at.join("draft"), "").unwrap();
    let stand = stand
        .restart_after("DELETE FROM worker_pods; UPDATE units SET state = 'done'")
        .await;
    until("its daemon is back", async || online(&stand, &daemon).await).await;
    tokio::time::sleep(LOOK * 40).await;
    assert_eq!(
        stand.pods_of_workers(&office),
        std::slice::from_ref(&daemon)
    );
    std::fs::remove_file(at.join("draft")).unwrap();
    until("it is released", async || {
        stand.pods_of_workers(&office).is_empty()
    })
    .await;
    stand.nothing_left(&office).await;
}

/// FR-018 (review A F1): a repository whose remote was removed is no remote project any more, and is
/// looked at all the same.
#[tokio::test(flavor = "multi_thread")]
async fn work_in_a_repository_without_a_remote_keeps_a_worker_daemon_without_a_worker() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    let daemon = row.instance.clone().unwrap();
    let at = stand.worktree(&row);
    std::fs::write(at.join("draft"), "").unwrap();
    git(&at, &["remote", "remove", "origin"]);
    stand.listener.kill(&daemon);
    let stand = stand
        .restart_after("DELETE FROM worker_pods; UPDATE units SET state = 'done'")
        .await;
    stand.listener.revive(&daemon).await;
    until("its daemon is back", async || online(&stand, &daemon).await).await;
    let state = stand.state_of(&daemon);
    let identity = state.catalog_snapshot().projects[0].identity.clone();
    assert!(identity.as_str().starts_with("local:"), "{identity:?}");
    tokio::time::sleep(LOOK * 60).await;
    assert_eq!(
        stand.pods_of_workers(&office),
        std::slice::from_ref(&daemon)
    );
    assert!(at.join("draft").exists());
    let mut ws = stand.api.client().await;
    let remove = json!({"id":1,"type":"remove_provisioned_daemon","daemon":daemon});
    let asked = ws.ask(remove).await;
    assert!(asked["unsaved"].to_string().contains("draft"), "{asked}");
}

/// FR-018 (review A F1, F7): a worker's daemon that lists no repository says nothing of its work and
/// nothing of its sessions, so it is kept.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_daemon_that_lists_nothing_is_kept() {
    let stand = Stand::start().await;
    stand.service.insert(provisioned("p1")).await.unwrap();
    stand.service.supervisor().start("p1").await.unwrap();
    until("p1 is online", async || online(&stand, "p1").await).await;
    tokio::time::sleep(LOOK * 60).await;
    assert_eq!(stand.listener.up(), ["p1"]);
}

/// Counts every stopped unit that runs again, for [`Stand::revived`].
const COUNT_REVIVED: &str = "CREATE TABLE revived (id TEXT); \
     CREATE TRIGGER revived AFTER UPDATE ON units \
     WHEN OLD.state = 'stopped' AND NEW.state = 'running' \
     BEGIN INSERT INTO revived VALUES (NEW.id); END";

impl Stand {
    /// How many stopped units ran again since [`COUNT_REVIVED`].
    async fn revived(&self) -> i64 {
        read(self.dir(), |db| {
            let count = sqlx::query_scalar("SELECT COUNT(*) FROM revived");
            db.block_on(async { count.fetch_one(db.pool()).await })
                .unwrap()
                .unwrap()
        })
        .await
    }
}

/// FR-033 (review A F4): the worker of a deleted worktree stays stopped, also when a user starts its
/// session in the kept pod to save the work.
#[tokio::test(flavor = "multi_thread")]
async fn the_worker_of_a_deleted_worktree_is_not_revived_by_its_session() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let task = stand.enqueue(&office, "one").await;
    let start = json!({"task": task});
    stand.call(&office, "start_task", start).await.unwrap();
    let row = stand.worker_when("it runs", |w| w.briefed).await;
    let at = stand.worktree(&row);
    std::fs::write(at.join("draft"), "").unwrap();
    stand.delete_kept(&office, &row.unit, &row.unit).await;
    stand.sql(COUNT_REVIVED).await;
    // At such a second every tick of the capacity watch looks at the sessions of ended workers.
    // The daemon is silent until it is asked after the leap.
    stand
        .leaps(10 - u64::try_from(stand.now() % 10).unwrap())
        .await;
    let mut ws = stand.api.client().await;
    let started = ws
        .ask(json!({"id":1,"type":"start_worker_session","unit":row.unit}))
        .await;
    assert_eq!(started["type"], "ok", "{started}");
    // Two looks at a session that runs take back a worker that was started again.
    tokio::time::sleep(Duration::from_secs(9)).await;
    assert_eq!(stand.revived().await, 0, "it is stopped for good");
    assert_eq!(stand.workers().await[0].state, WorkerState::Kept);
}

/// The upgrade: a worker that runs on its coordinator's daemon has no row, and closing it says
/// nothing of a pod.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_from_before_the_upgrade_is_closed_as_it_was() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let sql = format!(
        "UPDATE units SET daemon_id = '{}', state = 'running'; DELETE FROM worker_pods",
        office.daemon
    );
    let row = stand.worker(&office, "feat/one").await;
    let stand = stand.restart_after(Box::leak(sql.into_boxed_str())).await;
    until("the coordinator is back", async || {
        online(&stand, &office.daemon).await
    })
    .await;
    let closed = stand.close(&office, &row).await;
    assert_eq!(closed["state"], "done");
    assert!(closed.get("pod").is_none(), "{closed}");
    assert!(online(&stand, &office.daemon).await);
}

impl Stand {
    /// Everything of the workers and of the coordinator is gone.
    async fn all_removed(&self) {
        until("nothing is left of the workers", async || {
            self.workers().await.is_empty() && self.listener.instances.all().is_empty()
        })
        .await;
        self.volumes_gone().await;
    }

    /// The details of the audit entries of `action`.
    async fn audited(&self, action: &str) -> Vec<(String, String)> {
        let action = action.to_owned();
        read(self.dir(), move |db| {
            let rows = db.block_on(async {
                sqlx::query_as::<_, (String, String)>(
                    "SELECT actor, detail FROM audit_log WHERE action = $1",
                )
                .bind(action)
                .fetch_all(db.pool())
                .await
            });
            rows.unwrap().unwrap()
        })
        .await
    }
}

/// US2.7, FR-020, SC-008: a removal shows first which worker would lose what, takes nothing until
/// all of that is confirmed, and then takes every pod with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_coordinator_takes_its_workers_after_the_loss_was_confirmed() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let dirty = stand.worker(&office, "feat/one").await;
    let at = stand.worktree(&dirty);
    std::fs::write(at.join("draft"), "").unwrap();
    let args = json!({"project": A, "branch": "feat/two"});
    stand.call(&office, "create_worktree", args).await.unwrap();
    until("the second worker runs", async || {
        let rows = stand.workers().await;
        rows.iter()
            .filter(|w| w.state == WorkerState::Running)
            .count()
            == 2
    })
    .await;

    let mut ws = stand.api.client().await;
    let remove = |id: u32, accept: Value| {
        let mut ask = json!({"id":id,"type":"remove_coordinator","coordinator":office.coordinator});
        if !accept.is_null() {
            ask["accept_loss"] = accept;
        }
        ask
    };
    let old = ws.ask(remove(1, Value::Null)).await;
    assert_eq!(old["reason"], "unsaved_work", "{old}");
    let shown = ws.ask(remove(2, json!([]))).await;
    assert_eq!(shown["type"], "loss_confirmation", "{shown}");
    let workers = shown["workers"].as_array().unwrap();
    assert_eq!(workers.len(), 1, "the clean one is not shown: {shown}");
    assert_eq!(workers[0]["unit"], json!(dirty.unit));
    assert_eq!(workers[0]["branch"], "feat/one");
    assert!(workers[0]["unsaved"].to_string().contains("draft"));
    assert!(
        !shown.to_string().contains("prov-"),
        "no daemon is named: {shown}"
    );
    assert_eq!(stand.workers().await.len(), 2, "nothing was done");
    assert!(online(&stand, &office.daemon).await);

    let removed = ws.ask(remove(3, json!([dirty.unit]))).await;
    assert_eq!(removed["type"], "coordinator_runtime", "{removed}");
    stand.all_removed().await;
    let audit = stand.audited("coordinator.workers_removed").await;
    assert_eq!(audit.len(), 1, "{audit:?}");
    assert!(audit[0].1.contains("draft") && audit[0].1.contains(&dirty.unit));
    assert!(stand.kept_told(&office).await.is_empty(), "nothing is kept");
}

/// FR-020: a worker that starts goes with its coordinator unasked, one in a turn is asked for.
#[tokio::test(flavor = "multi_thread")]
async fn a_removal_asks_for_a_turn_and_not_for_a_start() {
    let (stand, office) = Stand::with_clean_office(Turns::Hang).await;
    let busy = stand.enqueue(&office, "one").await;
    let start = json!({"task": busy});
    stand.call(&office, "start_task", start).await.unwrap();
    let row = stand.worker_when("it has its brief", |w| w.briefed).await;
    until("it is in a turn", async || stand.in_turn(&row)).await;
    stand.listener.play(Play::HoldBack);
    let args = json!({"project": A, "branch": "feat/two"});
    stand.call(&office, "create_worktree", args).await.unwrap();
    let mut ws = stand.api.client().await;
    let mut ask = json!({"id":1,"type":"remove_coordinator","coordinator":office.coordinator,
        "accept_loss":[]});
    let shown = ws.ask(ask.clone()).await;
    let workers = shown["workers"].as_array().unwrap();
    assert_eq!(workers.len(), 1, "{shown}");
    assert_eq!(workers[0]["in_turn"], true);
    ask["accept_loss"] = json!([row.unit]);
    let removed = ws.ask(ask).await;
    assert_eq!(removed["type"], "coordinator_runtime", "{removed}");
    stand.all_removed().await;
}

/// US2.4, US2.5, US2.11, FR-019: a kept pod is discarded only with the content its user saw, and
/// its session can be started again to save the work, on which the pod goes by itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_kept_pod_is_discarded_as_it_was_seen_or_its_session_saves_the_work() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    let at = stand.worktree(&row);
    std::fs::write(at.join("draft"), "").unwrap();
    let mut ws = stand.api.client().await;
    let discard = |id: u32, seen: &Value| json!({"id":id,"type":"discard_worker_pod","unit":row.unit,"seen":seen});
    let early = ws.ask(discard(1, &json!(""))).await;
    assert_eq!(early["reason"], "not_kept", "{early}");
    stand.close_kept(&office, &row).await;
    let shown = ws.ask(discard(2, &json!(""))).await;
    assert_eq!(shown["type"], "loss_confirmation", "{shown}");
    let digest = shown["workers"][0]["digest"].clone();

    // The user starts the session again, in which more is left than was seen.
    stand.is_away(&row).await;
    let started = ws
        .ask(json!({"id":4,"type":"start_worker_session","unit":row.unit}))
        .await;
    assert_eq!(started["type"], "ok", "{started}");
    stand.is_back(&row).await;
    std::fs::write(at.join("another"), "").unwrap();
    let again = ws.ask(discard(3, &digest)).await;
    assert_eq!(again["type"], "loss_confirmation", "{again}");
    assert!(again.to_string().contains("another"));
    // Its turn ends with everything saved.
    let sessions = ws.ask(json!({"id":5,"type":"list_sessions"})).await;
    assert!(sessions.to_string().contains("draft") || sessions["type"] == "sessions");
    tokio::time::sleep(LOOK * 10).await;
    assert_eq!(stand.workers().await[0].state, WorkerState::Kept);
    std::fs::remove_file(at.join("draft")).unwrap();
    std::fs::remove_file(at.join("another")).unwrap();
    stand.passes(35).await;
    stand.nothing_left(&office).await;
    let gone = ws.ask(discard(6, &digest)).await;
    assert_eq!(gone["reason"], "not_kept", "{gone}");

    // One whose work cannot be read is shown as unknown.
    let row = stand.worker(&office, "feat/two").await;
    stand.listener.kill(row.instance.as_ref().unwrap());
    stand.goes_offline(row.instance.as_ref().unwrap()).await;
    assert_eq!(stand.close(&office, &row).await["pod"], "checking");
    let kept = |w: &WorkerRecord| w.state == WorkerState::Kept;
    stand.leaps(61).await;
    stand.worker_when("it is kept", kept).await;
    // And its daemon stays away: the minute runs from the first look that sees so.
    stand
        .worker_when("it is seen away", |w| w.unlinked_since.is_some())
        .await;
    stand.leaps(61).await;
    stand.is_away(&row).await;
    let mut ws = stand.api.client().await;
    let ask =
        |seen: &Value| json!({"id":7,"type":"discard_worker_pod","unit":row.unit,"seen":seen});
    let shown = ws.ask(ask(&json!(""))).await;
    assert_eq!(shown["workers"][0]["unsaved"]["read"], "unknown", "{shown}");
    let done = ws.ask(ask(&shown["workers"][0]["digest"])).await;
    assert_eq!(done["type"], "ok", "{done}");
    stand.nothing_left(&office).await;
    let audit = stand.audited("worker.discarded").await;
    assert_eq!(audit.len(), 1);
    assert!(audit[0].1.contains("could not be read"), "{audit:?}");
}

/// #3190: the pod of a kept worker is given back while a discard reads what is unsaved in it. The
/// stopped daemon answers nothing more, so the discard is judged by what was read last, at once.
#[tokio::test(flavor = "multi_thread")]
async fn a_discard_whose_pod_is_given_back_under_it_shows_what_was_read_last() {
    // No deadline ends a read here: only the end of the pod does.
    let (stand, office) = Stand::with_slow_reads().await;
    let row = stand.worker(&office, "feat/one").await;
    let at = stand.worktree(&row);
    std::fs::write(at.join("draft"), "").unwrap();
    stand.close_kept(&office, &row).await;
    stand.is_away(&row).await;
    let mut ws = stand.api.client().await;
    let started = ws
        .ask(json!({"id":1,"type":"start_worker_session","unit":row.unit}))
        .await;
    assert_eq!(started["type"], "ok", "{started}");
    stand.is_back(&row).await;

    let read = hold::HeldRead::of(&at);
    ws.send(json!({"id":2,"type":"discard_worker_pod","unit":row.unit,"seen":""}))
        .await;
    read.begins().await;
    // Nobody uses the session for ten minutes, so the pod is given back.
    stand.leaps(601).await;
    stand.is_away(&row).await;

    let shown = ws.reply(2).await;
    assert_eq!(shown["type"], "loss_confirmation", "{shown}");
    let unsaved = &shown["workers"][0]["unsaved"];
    assert_eq!(unsaved["read"], "read", "{shown}");
    assert!(unsaved.to_string().contains("draft"), "{shown}");
}

/// FR-028: what would change a worker's daemon is refused; one without a worker may be removed,
/// after its unsaved work was shown (FR-021).
#[tokio::test(flavor = "multi_thread")]
async fn a_workers_daemon_is_not_the_users_to_change() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    let daemon = row.instance.clone().unwrap();
    let at = stand.worktree(&row);
    std::fs::write(at.join("draft"), "").unwrap();
    let mut ws = stand.api.client().await;
    let coordinator = json!(office.coordinator);
    let refused = [
        json!({"type":"stop_provisioned_daemon","daemon":daemon}),
        json!({"type":"remove_provisioned_daemon","daemon":daemon,"confirm":true}),
        json!({"type":"replace_provisioned_daemon","daemon":daemon}),
        json!({"type":"start_provisioned_daemon","daemon":daemon}),
        json!({"type":"forget_daemon","daemon":daemon}),
        json!({"type":"revoke_daemon","daemon_id":daemon,"reason":"x"}),
        json!({"type":"forget_project","daemon":daemon,"project":"p"}),
        json!({"type":"create_session","daemon":daemon,"project":"p","location":"l","kind":"terminal"}),
        json!({"type":"start_coordinator_session","coordinator":coordinator,"daemon":daemon}),
        json!({"type":"update_project","project":A,"patch":{"placements":[]}}),
    ];
    for (n, mut ask) in refused.into_iter().enumerate() {
        ask["id"] = json!(n + 1);
        let answer = ws.ask(ask.clone()).await;
        assert_eq!(answer["reason"], "worker_daemon", "{ask}: {answer}");
    }
    assert_eq!(stand.workers().await[0].state, WorkerState::Running);
    let list = json!({"id":20,"type":"list_provisioned_daemons"});
    let rows = ws.ask(list).await;
    let of = |id: &str| {
        let all = rows["rows"].as_array().unwrap();
        all.iter().find(|r| r["id"] == *id).unwrap().clone()
    };
    assert_eq!(of(&daemon)["role"], "worker");
    assert_eq!(of(&daemon)["coordinator"]["id"], coordinator);
    assert_eq!(of(&office.daemon)["role"], "coordinator");

    let stand = stand
        .restart_after("DELETE FROM worker_pods; UPDATE units SET state = 'done'")
        .await;
    until("its daemon is back", async || online(&stand, &daemon).await).await;
    let mut ws = stand.api.client().await;
    let mut remove = json!({"id":1,"type":"remove_provisioned_daemon","daemon":daemon});
    let asked = ws.ask(remove.clone()).await;
    assert_eq!(asked["type"], "confirmation_required", "{asked}");
    assert!(asked["unsaved"].to_string().contains("draft"), "{asked}");
    remove["confirm"] = json!(true);
    let removed = ws.ask(remove).await;
    assert_eq!(removed["type"], "removed", "{removed}");
    stand.nothing_left(&office).await;
}

/// US1.3, US6, FR-027: the item and the children show how far the worker's pod is, pushed to every
/// client, and why the last start ended.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_sees_how_far_a_workers_pod_is() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let task = stand.enqueue(&office, "one").await;
    let mut ws = stand.api.client().await;
    let show = async |ws: &mut crate::ws_support::Ws| {
        let queue = ws
            .ask(json!({"id":1,"type":"list_queue","coordinator":office.coordinator}))
            .await;
        let children = ws
            .ask(json!({"id":2,"type":"list_children","coordinator":office.coordinator}))
            .await;
        let row = |list: &Value, key: &str| list[key].as_array().unwrap().first().cloned();
        (
            row(&queue, "tasks").unwrap(),
            row(&children, "children").unwrap_or_default(),
        )
    };
    let subscribed = ws.ask(json!({"id":3,"type":"subscribe"})).await;
    assert_ne!(subscribed["type"], "error", "{subscribed}");
    stand.listener.play(Play::HoldBack);
    let mut other = stand.api.client().await;
    let start = json!({"task": task});
    stand
        .call(&office, "start_task", start.clone())
        .await
        .unwrap();
    let pushed = |change: &Value| {
        let text = change.to_string();
        text.contains("\"pod\":{") && text.contains("\"starting\"")
    };
    while !ws.changes().await.iter().any(pushed) {}
    let (item, child) = show(&mut other).await;
    assert_eq!(item["phase"], "plan");
    assert_eq!(item["pod"]["state"], "starting", "{item}");
    assert_eq!(child["pod"]["state"], "starting", "{child}");
    stand.listener.play(Play::Run);
    let row = stand.worker_when("it runs", |w| w.briefed).await;
    let (item, child) = show(&mut other).await;
    assert_eq!(item["pod"], json!({"state": "running"}));
    assert_eq!(child["unit"], json!(row.unit));
    assert!(!child.to_string().contains("prov-"), "{child}");
    std::fs::write(stand.worktree(&row).join("draft"), "").unwrap();
    until("its turn ended", async || !stand.in_turn(&row)).await;
    stand.close_kept(&office, &row).await;
    let (_, child) = show(&mut other).await;
    assert_eq!(child["pod"]["state"], "kept", "{child}");
    assert_eq!(child["pod"]["can_discard"], true);
    assert!(child["pod"]["unsaved"].to_string().contains("draft"));

    let failed = DaemonInstanceStatus::new(Phase::Failed).with_reason(Reason::StorageFailed);
    stand
        .listener
        .play_for(row.instance.as_ref().unwrap(), Play::Run);
    stand.listener.play(Play::Refuse(failed.into()));
    let second = stand.enqueue(&office, "two").await;
    let start = json!({"task": second});
    stand.call(&office, "start_task", start).await.unwrap();
    until("the start failed", async || {
        let told = stand.told(&office).await;
        told.iter().any(|(event, _)| event == "worker_start_failed")
    })
    .await;
    let queue = other
        .ask(json!({"id":1,"type":"list_queue","coordinator":office.coordinator}))
        .await;
    let tasks = queue["tasks"].as_array().unwrap();
    let item = tasks.iter().find(|t| t["id"] == json!(second)).unwrap();
    assert_eq!(item["phase"], "todo");
    assert_eq!(
        item["start_cause"],
        json!({"no_room": false, "cause": "worker.pod.storage"})
    );
}

/// #2992 (FR-005, FR-007): a worker with a pod of its own takes the default in force when its start
/// was taken, by `create_worktree` and by `start_task`; a change while its pod comes up, or before it
/// is resumed, does not reach it.
#[tokio::test(flavor = "multi_thread")]
async fn default_models_of_a_worker_in_its_own_pod_are_those_when_it_was_asked_for() {
    use crate::ws_default_models::starts::{on, runs_on};
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let pick = async |model: &str| {
        let pick = json!({"id":1,"type":"set_default_model","role":"worker","model":model});
        let answer = stand.api.client().await.ask(pick).await;
        assert_eq!(answer["type"], "default_models", "{answer}");
    };
    pick("opus").await;
    stand.listener.play(Play::HoldBack);
    let args = json!({"project": A, "branch": "feat/one"});
    stand.call(&office, "create_worktree", args).await.unwrap();
    pick("haiku").await;
    stand.listener.play(Play::Run);
    let runs = |w: &WorkerRecord| w.state == WorkerState::Running && w.briefed;
    let row = stand.worker_when("the worker runs", runs).await;
    let at = stand.worktree(&row);
    assert_eq!(runs_on(&at), on("opus"));

    let session = stand.units().await[0].session_id.clone().unwrap();
    crate::ws_stateless_restart::leave_conversation(&at, session.parse().unwrap());
    stand.goes_away(&row).await;
    stand.listener.revive(row.instance.as_ref().unwrap()).await;
    until("it is resumed", async || {
        crate::structured::starts(&at) == 2
    })
    .await;
    let argv = crate::structured::record(&at, "argv-record");
    assert!(argv.contains("--resume"), "{argv}");
    assert_eq!(runs_on(&at), on("opus"), "{argv}");

    let task = stand.enqueue(&office, "two").await;
    let start = json!({"task": task});
    stand.listener.play(Play::HoldBack);
    stand.call(&office, "start_task", start).await.unwrap();
    pick("sonnet").await;
    stand.listener.play(Play::Run);
    let second = async || {
        let mut all = stand.workers().await.into_iter();
        all.find(|w| w.task.is_some() && runs(w))
    };
    until("the second runs", async || second().await.is_some()).await;
    let at = stand.worktree(&second().await.unwrap());
    assert_eq!(runs_on(&at), on("haiku"));
}

/// FR-024 (#3072): the first order of a worker in its own pod is built before its unit exists, and
/// carries the rule of its task; a change reaches it at work.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_in_its_own_pod_starts_with_the_rule_of_its_task() {
    let (stand, office) = Stand::with_clean_office(Turns::Hang).await;
    let task = stand.enqueue(&office, "one").await;
    let mut ws = stand.api.client().await;
    let set = async |ws: &mut crate::ws_support::Ws, value: &str| {
        let ask = json!({"id":2,"type":"set_task_auto_fix","task":task,"value":value});
        let answer = ws.ask(ask).await;
        assert_eq!(answer["type"], "task", "{answer}");
    };
    set(&mut ws, "off").await;
    let start = json!({ "task": task });
    stand.call(&office, "start_task", start).await.unwrap();
    let row = stand
        .worker_when("the worker has its brief", |w| w.briefed)
        .await;
    let argv = crate::structured::record(&stand.worktree(&row), "argv-record");
    let ask = "do not fix failed checks or merge conflicts of your";
    assert!(argv.contains(ask), "{argv}");

    let state = stand.state_of(row.instance.as_ref().unwrap());
    let held = state.task_tokens().held();
    let of_worker = held
        .into_iter()
        .map(|h| h.task_id)
        .find(|id| id.is_location())
        .expect("the worker's location holds the token");
    assert_eq!(state.held_fix_rules().of(&of_worker), Some(false));
    set(&mut ws, "on").await;
    until("the new rule", async || {
        state.held_fix_rules().of(&of_worker) == Some(true)
    })
    .await;
}

/// #3141 T045: on the running clock a message's times are those the system's clock gives, which
/// transcripts and `at_ms` carry too.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_sent_and_acknowledged_now_has_times_near_the_systems() {
    let (stand, office) = Stand::with_office_now(Turns::End).await;
    let row = stand.worker(&office, "feat/now").await;
    let ask = json!({"subject": "Which port?", "request_id": "now"});
    let (daemon, session) = (row.instance.as_ref().unwrap(), stand.session(&row).await);
    let asked = stand.call_from(daemon, &session, "ask_coordinator", ask);
    asked.await.unwrap();
    let inbox = stand.call(&office, "read_inbox", json!({})).await.unwrap();
    let lists = inbox.as_object().unwrap().values();
    let ids: Vec<&Value> = lists
        .filter_map(Value::as_array)
        .flatten()
        .filter(|e| e.to_string().contains("Which port?"))
        .map(|e| &e["id"])
        .collect();
    let ack = json!({ "ack": ids });
    stand.call(&office, "read_inbox", ack).await.unwrap();
    let now = wall_ms() / 1_000;
    let (sent, acked) = read(stand.dir(), |db| {
        db.block_on(async {
            sqlx::query_as::<_, (i64, i64)>(
                "SELECT m.created_at, s.acked_at FROM messages m JOIN message_state s \
                 ON s.tenant_id = m.tenant_id AND s.message_id = m.id \
                 WHERE m.subject = 'Which port?'",
            )
            .fetch_one(db.pool())
            .await
        })
        .unwrap()
        .unwrap()
    })
    .await;
    for at in [sent, acked] {
        assert!((now - at).abs() <= 2, "{at} is not near {now}");
    }
}
