//! Each worker of a coordinator in a pod of its own (#2915), end to end without a cluster: a real
//! orchestrator over the `crd` backend, and for every instance it creates a real daemon with a
//! fresh home over a real socket (research R14).
// unix-only: the fixtures run `git` and a fake CLI.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use micold_core::daemon_instance::names::instance_name;
use micold_core::daemon_instance::spec::{settings_for, Role as InstanceRole};
use micold_core::daemon_instance::{DaemonInstanceStatus, DaemonTemplateSpec, Phase, Reason};
use micold_core::orchestrator::coordinator_pod::PodState;
use micold_core::orchestrator::message::MessageStore as _;
use micold_core::orchestrator::provisioning::{
    KindSettings, ProvisionKind, ProvisionState, StateKind,
};
use micold_core::orchestrator::worker_pod::{StartStep, WorkerRecord, WorkerState};
use micold_core::orchestrator::TenantId;
use micold_core::orchestrator::{StoredUnit, UnitStore as _};
use micold_core::protocol::messages::CoordinatorCallError;
use micold_core::settings::JsonFileSettingsStore;
use micold_core::store::JsonFileStore;
use micold_daemon::catalog::Catalog;
use micold_daemon::listener::lease::{LeaseApi, LeaseRecord, MemoryLease};
use micold_daemon::orchestrator::config::OnUnlinked;
use micold_daemon::orchestrator::db::coordinator_runtime::{
    RuntimeRow, SqlCoordinatorRuntimeStore,
};
use micold_daemon::orchestrator::db::messages::SqlMessageStore;
use micold_daemon::orchestrator::db::projects::SqlProjectStore;
use micold_daemon::orchestrator::db::provisioned::{
    Desired, MadeFor, ProvisionedRow, SqlProvisionedStore,
};
use micold_daemon::orchestrator::db::units::SqlUnitStore;
use micold_daemon::orchestrator::db::worker_pods::SqlWorkerPodStore;
use micold_daemon::orchestrator::db::SqlAuditStore;
use micold_daemon::orchestrator::provisioning::crd::{CrdBounds, CrdProvisioner, InstanceApi as _};
use micold_daemon::orchestrator::provisioning::fake_instances::{FakeInstances, FakeTemplates};
use micold_daemon::orchestrator::provisioning::{
    CoordinatorTemplate, FakeMinter, LinkOutcomeSink, ProvisioningService,
};
use micold_daemon::orchestrator::ws::ApiOptions;
use micold_daemon::orchestrator_link::{announcement, spawn_with};
use micold_daemon::state::DaemonState;
use serde_json::{json, Value};

use crate::coordinator_pods::{create, read, runtime_when};
use crate::linked_daemon::{config, Daemon as LinkedDaemon};
use crate::mcp::github_bare;
use crate::support::within;
use crate::ws_coordinators::register;
use crate::ws_support::{fast, Api};

const TEMPLATE: &str = "default";
/// The project that workers work on; the played remotes have it.
const A: &str = "remote:github.com/acme/a";

/// How often the played listener and the provisioner look.
const LOOK: Duration = Duration::from_millis(20);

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
    Refuse(DaemonInstanceStatus),
}

/// The status of an instance that waits for `reason`.
fn waits(reason: Reason) -> DaemonInstanceStatus {
    DaemonInstanceStatus::new(Phase::Pending).with_reason(reason)
}

/// The pod of one instance: its volume and, while it is up, its daemon.
struct Pod {
    home: tempfile::TempDir,
    daemon: Option<LinkedDaemon>,
}

/// Plays the listener and the kubelet: a daemon per instance on `socket`, whose clones come from
/// local bare repositories. It outlives an orchestrator that is started again on the same socket.
struct PlayedListener {
    instances: Arc<FakeInstances>,
    lease: Arc<MemoryLease>,
    socket: PathBuf,
    /// The bare repositories, and the base their URLs start with.
    remotes: tempfile::TempDir,
    base: String,
    plays: Mutex<(Play, BTreeMap<String, Play>)>,
    pods: Mutex<BTreeMap<String, Pod>>,
}

impl PlayedListener {
    /// A listener that runs every instance of the orchestrator on `socket`.
    async fn start(socket: PathBuf) -> Arc<Self> {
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
        let listener = Arc::new(Self {
            instances: Arc::new(FakeInstances::new()),
            lease,
            socket,
            remotes,
            base,
            plays: Mutex::default(),
            pods: Mutex::default(),
        });
        let weak = Arc::downgrade(&listener);
        tokio::spawn(async move {
            while let Some(listener) = weak.upgrade() {
                listener.look();
                drop(listener);
                tokio::time::sleep(LOOK).await;
            }
        });
        listener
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

    /// One look: pods for new instances, none for those that are gone.
    fn look(&self) {
        let wanted = self.instances.all();
        let mut pods = self.pods.lock().unwrap();
        pods.retain(|daemon, _| {
            wanted
                .iter()
                .any(|(_, view)| view.spec.daemon_id == *daemon)
        });
        for (name, view) in wanted {
            let daemon = view.spec.daemon_id;
            let play = {
                let plays = self.plays.lock().unwrap();
                plays.1.get(&daemon).unwrap_or(&plays.0).clone()
            };
            let status = match play {
                Play::Refuse(status) => status,
                Play::Silent => continue,
                Play::HoldBack => DaemonInstanceStatus::new(Phase::Starting),
                // An instance that was made again over a pod that is up has no status yet.
                Play::Run if pods.contains_key(&daemon) => {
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
                        },
                    );
                    DaemonInstanceStatus::new(Phase::Ready)
                }
            };
            self.instances.set_status(&name, status);
        }
    }

    /// The daemon `id` on the volume `home`, linking.
    fn boot(&self, id: &str, home: &Path) -> LinkedDaemon {
        let (data, clones) = (home.join("data"), home.join("projects"));
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&clones).unwrap();
        let mut catalog = Catalog::load(
            Box::new(JsonFileStore::at(data.join("projects.json"))),
            Box::new(JsonFileSettingsStore::at(data.join("settings.json"))),
        );
        catalog.set_daemon_id(id.parse().unwrap());
        let state = Arc::new(DaemonState::new(catalog));
        state.set_pasted_data_dir(data);
        state.recover_clones(None, Some(&clones));
        state.with_clones(|clones, _| clones.set_base(self.base.clone()));
        let config = config(id, &self.socket);
        let link = spawn_with(&config, announcement(&config), Some(Arc::clone(&state)))
            .expect("the link is enabled");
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

    /// The Deployment makes the pod of `daemon` again, on its volume.
    fn revive(&self, daemon: &str) {
        let mut pods = self.pods.lock().unwrap();
        let pod = pods.get_mut(daemon).expect("the daemon has a pod");
        pod.daemon = Some(self.boot(daemon, pod.home.path()));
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
}

impl Stand {
    async fn start() -> Self {
        let dir = Arc::new(tempfile::tempdir().unwrap());
        let listener = PlayedListener::start(dir.path().join("orchestrator.sock")).await;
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
        let made = Arc::new(OnceLock::new());
        let slot = Arc::clone(&made);
        let provisioner = Arc::new(CrdProvisioner::new(
            Arc::clone(&listener.instances) as _,
            Arc::clone(&listener.lease) as _,
            TEMPLATE,
            CrdBounds {
                poll: LOOK,
                listener: Duration::from_secs(2),
                ..CrdBounds::default()
            },
            Arc::new(|| 1_700_000_000),
        ));
        let api_templates = Arc::clone(&templates);
        let instances = Arc::clone(&listener.instances);
        let options = ApiOptions {
            pod_poll: LOOK,
            ..fast()
        };
        let api = Api::start_provisioning_in(dir, options, move |handle| {
            let tenant = TenantId::default();
            let service = Arc::new(ProvisioningService::new(
                Arc::new(SqlProvisionedStore::new(Arc::clone(handle), tenant.clone())),
                vec![provisioner],
                FakeMinter::new(),
                Arc::new(LinkOutcomeSink::new()),
                Arc::new(SqlAuditStore::new(Arc::clone(handle), tenant)),
                Arc::new(|| 1_700_000_000),
            ));
            service.set_coordinator_template(CoordinatorTemplate {
                api: api_templates,
                instances,
                name: TEMPLATE.to_owned(),
                relink_secs: 180,
                on_unlinked: OnUnlinked::Replace,
            });
            let _ = slot.set(Arc::clone(&service));
            service
        })
        .await;
        let service = Arc::clone(made.get().expect("the orchestrator built its provisioning"));
        Self {
            api,
            service,
            listener,
            templates,
        }
    }

    /// [`Self::restart`] with `sql` run on the store in between.
    async fn restart_after(self, sql: &'static str) -> Self {
        let dir = self.api.stop().await;
        run_sql(dir.path(), sql).await;
        Self::on(dir, self.listener, self.templates).await
    }

    /// The orchestrator stopped and started again on its data; the pods live on.
    async fn restart(self) -> Self {
        let dir = self.api.stop().await;
        Self::on(dir, self.listener, self.templates).await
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

/// The played listener itself (T002): a real daemon per instance, held back, refused, killed, made
/// again on its volume, and gone with its instance.
#[tokio::test(flavor = "multi_thread")]
async fn the_played_listener_runs_a_real_daemon_for_every_instance() {
    let stand = Stand::start().await;
    let row = |id: &str| ProvisionedRow {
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
    };
    let state = async |id: &str| stand.service.row(id).await.unwrap().unwrap().state.kind();
    stand.listener.play_for("p2", Play::HoldBack);
    for id in ["p1", "p2"] {
        stand.service.insert(row(id)).await.unwrap();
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
    stand.listener.revive("p1");
    until("p1 is back", async || online(&stand, "p1").await).await;
    assert!(home.join("projects/work").exists(), "its volume stays");
    stand.listener.kill("p1");
    stand.listener.empty("p1");
    stand.listener.revive("p1");
    let home = stand.listener.home("p1").unwrap();
    assert!(!home.join("projects/work").exists(), "its volume was lost");

    // What its links began a moment ago may still be on its way out.
    until("p1 is removed", async || {
        stand.service.supervisor().remove("p1").await.is_ok()
    })
    .await;
    until("p1's pod goes with its instance", async || {
        stand.listener.home("p1").is_none()
    })
    .await;
    assert!(!home.exists());

    let failed = DaemonInstanceStatus::new(Phase::Failed).with_reason(Reason::StorageFailed);
    stand.listener.play(Play::Refuse(failed));
    stand.service.insert(row("p3")).await.unwrap();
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

/// GitHub that nobody answers for: what a token may do is not verified, and nothing leaves the test.
fn no_github() {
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
        crate::structured::fake_stream_cli();
        no_github();
        let stand = Self::start().await;
        let mut ws = stand.api.client().await;
        register(&mut ws, &[A]).await;
        let token = ws
            .ask(json!({"id":2,"type":"add_github_token","name":"acme","value":"ghp_x","owner":"acme"}))
            .await["tokens"][0]["id"]
            .clone();
        let saved = ws
            .ask(json!({"id":3,"type":"update_project","project":A,"patch":{
                "token":token,"git_identity":{"name":"Ada","email":"ada@example.com"}}}))
            .await;
        assert_eq!(saved["type"], "project_registry", "{saved}");
        let coordinator = create(&mut ws, 4, "release", &[A]).await;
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
        let state = {
            let pods = self.listener.pods.lock().unwrap();
            let pod = pods.get(&office.daemon).unwrap().daemon.as_ref();
            Arc::clone(&pod.unwrap().state)
        };
        let gateway = state.peer_gateway().expect("a linked daemon");
        let asked =
            gateway.coordinator_call(office.session.clone(), tool.to_owned(), args.to_string());
        asked.await.map(|text| serde_json::from_str(&text).unwrap())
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

    /// The one worker once `holds` holds of it.
    async fn worker_when(&self, what: &str, holds: impl Fn(&WorkerRecord) -> bool) -> WorkerRecord {
        until(what, async || self.workers().await.iter().any(&holds)).await;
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
            .filter(|(event, _)| event.starts_with("worker_"))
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

async fn run_sql(dir: &Path, sql: &'static str) {
    read(dir, move |db| {
        let done = db.block_on(async { sqlx::query(sql).execute(db.pool()).await });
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
    keep.storage.retention = micold_core::daemon_instance::spec::Retention::Keep;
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
        let listener = Arc::clone(&stand.listener);
        let dir = stand.api.stop().await;
        if sql.starts_with("DELETE") {
            let name = instance_name(first.instance.as_ref().unwrap());
            listener.instances.delete(&name).await.unwrap();
        }
        run_sql(dir.path(), sql).await;
        stand = Stand::on(dir, listener, stand.templates).await;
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
    stand.listener.play(Play::Refuse(failed));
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
