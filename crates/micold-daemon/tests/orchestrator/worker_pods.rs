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
use micold_core::orchestrator::provisioning::{
    KindSettings, ProvisionKind, ProvisionState, StateKind,
};
use micold_core::orchestrator::TenantId;
use micold_core::settings::JsonFileSettingsStore;
use micold_core::store::JsonFileStore;
use micold_daemon::catalog::Catalog;
use micold_daemon::listener::lease::{LeaseApi, LeaseRecord, MemoryLease};
use micold_daemon::orchestrator::config::OnUnlinked;
use micold_daemon::orchestrator::db::provisioned::{
    Desired, MadeFor, ProvisionedRow, SqlProvisionedStore,
};
use micold_daemon::orchestrator::db::SqlAuditStore;
use micold_daemon::orchestrator::provisioning::crd::{CrdBounds, CrdProvisioner};
use micold_daemon::orchestrator::provisioning::fake_instances::{FakeInstances, FakeTemplates};
use micold_daemon::orchestrator::provisioning::{
    CoordinatorTemplate, FakeMinter, LinkOutcomeSink, ProvisioningService,
};
use micold_daemon::orchestrator::ws::ApiOptions;
use micold_daemon::orchestrator_link::{announcement, spawn_with};
use micold_daemon::state::DaemonState;
use serde_json::json;

use crate::linked_daemon::{config, Daemon as LinkedDaemon};
use crate::mcp::github_bare;
use crate::support::within;
use crate::ws_support::{fast, Api};

const TEMPLATE: &str = "default";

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
                Play::HoldBack => DaemonInstanceStatus::new(Phase::Starting),
                Play::Run if pods.contains_key(&daemon) => continue,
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
                ..CrdBounds::default()
            },
            Arc::new(|| 1_700_000_000),
        ));
        let api_templates = Arc::clone(&templates);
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

    stand.service.supervisor().remove("p1").await.unwrap();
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
