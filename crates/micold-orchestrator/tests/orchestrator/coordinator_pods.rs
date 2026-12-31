//! #2460 M2 (T018, US1, US2) and M3 (T026, T027, T029: loss, restart, removal): tokens, provisioning and the coordinator hooks together. A created
//! coordinator gets one daemon of its own from the template, runs only once that daemon linked and
//! its session started, has its projects added by URL, and its record outlives the orchestrator
//! (FR-001, FR-002, FR-004, FR-006); units started there are its own (R8). An image that never
//! enrols ends `failed` after exactly three instances (FR-005, SC-002); without a template no
//! dedicated daemon is made (US1.4).
// unix-only: the fixtures run `git` and a fake CLI.
#![cfg(unix)]

use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use micold_core::coordination::briefing::AreaFate;
use micold_core::coordination::coordinator_pod::{Placement, PodState};
use micold_core::coordination::unit::UnitState;
use micold_core::fleet::daemon_instance::DaemonTemplateSpec;
use micold_core::fleet::provisioning::{
    FailureCause, ProvisionFailure, ProvisionKind, ProvisionState, Step,
};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::UnitStore as _;
use micold_core::platform::client_api::messages::ProvisionedSummary;
use micold_daemon::coordination::state_area::StateArea;
use micold_orchestrator::access::audit_store::SqlAuditStore;
use micold_orchestrator::coordination::coordinator_runtime_store::{
    RuntimeRow, SqlCoordinatorRuntimeStore,
};
use micold_orchestrator::coordination::units_store::SqlUnitStore;
use micold_orchestrator::fleet::provisioned_store::SqlProvisionedStore;
use micold_orchestrator::fleet::provisioning::fake_instances::{
    FakeInstances, FakeTemplates, FakeWorkerSettings,
};
use micold_orchestrator::fleet::provisioning::{
    Behavior, CoordinatorTemplate, FakeMinter, FakeProvisioner, LinkOutcomeSink,
    ProvisioningService, TargetState,
};
use micold_orchestrator::platform::config::OnUnlinked;
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::linked_daemon::Daemon as LinkedDaemon;
use crate::mcp::{github_bare, init_repo};
use crate::support::within;
use crate::ws_coordinators::register;
use crate::ws_support::{fast, Api, Ws};

const A: &str = "remote:github.com/acme/a";
const TEMPLATE: &str = "coordinator";
/// The relink bound the tests' template gives (FR-008).
const RELINK_SECS: u64 = 180;

/// A template that makes pods whose volumes go with them.
fn template() -> DaemonTemplateSpec {
    serde_json::from_value(json!({
        "image": "micold-daemon:dev",
        "roles": {
            "coordinator": {"cpu": {"requests": "250m"}, "memory": {"requests": "256Mi"}},
            "worker": {"cpu": {"requests": "100m"}, "memory": {"requests": "128Mi"}}
        },
        "storage": {"size": "1Gi"}
    }))
    .unwrap()
}

/// An orchestrator on a SQLite store in `dir` whose provisioner is `fake`; with `template` the
/// backend makes coordinators' dedicated daemons. Its provisioning service is handed back.
async fn stack(
    dir: Arc<tempfile::TempDir>,
    fake: Arc<FakeProvisioner>,
    template: bool,
) -> (Api, Arc<ProvisioningService>) {
    stack_relinking(dir, fake, template.then_some(OnUnlinked::Replace)).await
}

/// [`stack`] whose template's daemons unlinked past [`RELINK_SECS`] are `on_unlinked`; `None`: no
/// template.
async fn stack_relinking(
    dir: Arc<tempfile::TempDir>,
    fake: Arc<FakeProvisioner>,
    on_unlinked: Option<OnUnlinked>,
) -> (Api, Arc<ProvisioningService>) {
    let made = Arc::new(OnceLock::new());
    let slot = Arc::clone(&made);
    let options = ApiOptions {
        pod_poll: Duration::from_millis(50),
        ..fast()
    };
    let api = Api::start_provisioning_in(dir, options, move |handle| {
        let tenant = TenantId::default();
        let service = Arc::new(ProvisioningService::new(
            Arc::new(SqlProvisionedStore::new(Arc::clone(handle), tenant.clone())),
            vec![fake],
            FakeMinter::new(),
            Arc::new(LinkOutcomeSink::new()),
            Arc::new(SqlAuditStore::new(Arc::clone(handle), tenant)),
            Arc::new(|| 1_700_000_000),
        ));
        if let Some(on_unlinked) = on_unlinked {
            let templates = Arc::new(FakeTemplates::new());
            templates.put(TEMPLATE, self::template());
            service.set_coordinator_template(CoordinatorTemplate {
                api: templates,
                instances: Arc::new(FakeInstances::new()),
                settings: Arc::new(FakeWorkerSettings::new()),
                name: TEMPLATE.to_owned(),
                relink_secs: RELINK_SECS,
                on_unlinked,
            });
        }
        let _ = slot.set(Arc::clone(&service));
        service
    })
    .await;
    let service = Arc::clone(made.get().expect("the orchestrator built its provisioning"));
    (api, service)
}

pub(crate) async fn create(ws: &mut Ws, id: u64, name: &str, projects: &[&str]) -> String {
    let made = ws
        .ask(json!({"id":id,"type":"create_coordinator","name":name,"projects":projects}))
        .await;
    assert_eq!(made["type"], "coordinator", "{made}");
    made["coordinator"]["id"].as_str().unwrap().to_owned()
}

async fn runtime(ws: &mut Ws, id: u64, coordinator: &str) -> Value {
    let got = ws
        .ask(json!({"id":id,"type":"get_coordinator_runtime","coordinator":coordinator}))
        .await;
    assert_eq!(got["type"], "coordinator_runtime", "{got}");
    got["runtime"].clone()
}

/// The coordinator's runtime once `want` holds of it.
pub(crate) async fn runtime_when(
    ws: &mut Ws,
    coordinator: &str,
    want: impl Fn(&Value) -> bool,
) -> Value {
    within("the coordinator's runtime", async {
        for id in 100.. {
            let view = runtime(ws, id, coordinator).await;
            if want(&view) {
                return view;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        unreachable!()
    })
    .await
}

/// The provisioned daemons once `want` holds of them.
async fn rows_when(
    service: &ProvisioningService,
    what: &str,
    want: impl Fn(&[ProvisionedSummary]) -> bool,
) -> Vec<ProvisionedSummary> {
    within(what, async {
        loop {
            let rows = service.rows().await.unwrap();
            if want(&rows) {
                return rows;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
}

/// The provisioned daemons once there is at least one.
async fn rows_when_some(service: &ProvisioningService) -> Vec<ProvisionedSummary> {
    rows_when(service, "a provisioned daemon", |rows| !rows.is_empty()).await
}

/// The provisioned daemons once there are `count`, each naming its coordinator. A row is listed
/// before the coordinator's runtime row records it, and names no coordinator until then (#3315).
async fn rows_when_owned(service: &ProvisioningService, count: usize) -> Vec<ProvisionedSummary> {
    rows_when(service, "daemons that name their coordinators", |rows| {
        rows.len() >= count && rows.iter().all(|row| row.coordinator.is_some())
    })
    .await
}

/// Assert `reply` is refused for `reason` with a message that says `says`.
fn assert_refused(reply: &Value, reason: &str, says: &str) {
    assert_eq!(
        (&reply["code"], &reply["reason"]),
        (&json!("refused"), &json!(reason)),
        "{reply}"
    );
    assert!(
        reply["message"].as_str().unwrap_or("").contains(says),
        "{reply}"
    );
}

async fn start_coordinator(ws: &mut Ws, id: u64, coordinator: &str) -> Value {
    ws.ask(json!({"id":id,"type":"start_coordinator","coordinator":coordinator}))
        .await
}

/// Link the provisioned daemon `daemon` with a data directory for state areas and no project;
/// the directory goes with the returned guard.
async fn link_bare(api: &Api, daemon: &str) -> (LinkedDaemon, tempfile::TempDir) {
    let home = tempfile::tempdir().unwrap();
    init_repo(home.path());
    let data = home.path().join("daemon-data");
    std::fs::create_dir_all(&data).unwrap();
    let linked = api
        .daemon_with(daemon, catalog(home.path(), vec![]), move |state| {
            state.set_pasted_data_dir(data);
        })
        .await;
    (linked, home)
}

/// A linked daemon that clones project `A` by URL from a local bare repository; its directories
/// go with it.
struct Cloning {
    linked: LinkedDaemon,
    home: tempfile::TempDir,
    _remote: tempfile::TempDir,
    clones: tempfile::TempDir,
}

impl Cloning {
    /// Where the daemon keeps its state areas.
    fn data(&self) -> std::path::PathBuf {
        self.home.path().join("daemon-data")
    }
}

/// Link provisioned daemon `daemon` as a [`Cloning`] one.
async fn link_cloning(api: &Api, daemon: &str) -> Cloning {
    let home = tempfile::tempdir().unwrap();
    init_repo(home.path());
    let remote = tempfile::tempdir().unwrap();
    let base = github_bare(remote.path(), "acme", "a");
    let clones = tempfile::tempdir().unwrap();
    let data = home.path().join("daemon-data");
    std::fs::create_dir_all(&data).unwrap();
    let root = clones.path().to_path_buf();
    let linked = api
        .daemon_with(daemon, catalog(home.path(), vec![]), move |state| {
            state.set_pasted_data_dir(data);
            state.recover_clones(None, Some(&root));
            state.with_clones(|clones, _| clones.set_base(base));
        })
        .await;
    Cloning {
        linked,
        home,
        _remote: remote,
        clones,
    }
}

/// Start a structured session on `daemon` in its own project, or with `in_a` in project `A` once
/// it is listed (asks from `id` on).
async fn start_unit(ws: &mut Ws, id: u64, daemon: &str, in_a: bool) {
    let project = within("the unit's project", async {
        for ask in id.. {
            let snapshot = ws.ask(json!({"id":ask,"type":"subscribe"})).await;
            let found = snapshot["snapshot"]["projects"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|p| p["id"].as_str())
                .find(|id| id.ends_with(A) == in_a)
                .map(str::to_owned);
            if let Some(project) = found {
                return project;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        unreachable!()
    })
    .await;
    // The project is listed while its clone may still run: the start is refused `not_ready` until
    // the clone ends.
    let started = within("the unit's clone to be ready", async {
        loop {
            let started = ws
                .ask(
                    json!({"id":id + 1000,"type":"create_session","daemon":daemon,"project":project,
                    "location":format!("{project}#"),"kind":{"provider":"claude_code"},"structured":true}),
                )
                .await;
            if started["reason"] != "not_ready" {
                return started;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert_eq!(started["type"], "session_created", "{started}");
}

/// A coordinator that never got past `starting`: its first three instances never enrol.
async fn failed_coordinator(ws: &mut Ws) -> String {
    let c1 = create(ws, 1, "release", &[]).await;
    let view = runtime_when(ws, &c1, |v| v["state"] == "failed").await;
    assert_eq!(
        (&view["cause"], &view["attempts"]),
        (&json!("coordinator.pod.not_enrolled"), &json!(3)),
        "{view}"
    );
    c1
}

fn never_enrolling() -> Arc<FakeProvisioner> {
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    fake.default_behavior(Behavior::Fail(ProvisionFailure::new(
        Step::AwaitLink,
        FailureCause::LinkTimeout,
    )));
    fake
}

/// A few of the coordinator task's polls.
async fn some_polls() {
    tokio::time::sleep(Duration::from_millis(400)).await;
}

/// `T` read from the store in `data`, off the runtime's thread.
pub(crate) async fn read<T: Send + 'static>(
    data: &Path,
    read: impl FnOnce(Arc<StoreHandle>) -> T + Send + 'static,
) -> T {
    let data = data.to_path_buf();
    tokio::task::spawn_blocking(move || read(StoreHandle::open_sqlite(&data).unwrap()))
        .await
        .unwrap()
}

/// FR-001, FR-002, FR-004, FR-006, FR-015, R8: one daemon per created coordinator; `running` only
/// after that daemon linked and the session started in its area; its project cloned by URL; a
/// unit started there is the coordinator's; the record outlives the orchestrator.
#[tokio::test(flavor = "multi_thread")]
async fn a_created_coordinator_runs_on_its_own_daemon_after_link_and_session() {
    crate::structured::fake_stream_cli();
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    register(&mut ws, &[A]).await;
    let c1 = create(&mut ws, 1, "release", &[A]).await;

    let rows = rows_when_owned(&service, 1).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    let owner = rows[0]
        .coordinator
        .as_ref()
        .expect("the row names its coordinator");
    assert_eq!(
        (owner.id.as_str(), owner.name.as_str()),
        (c1.as_str(), "release")
    );
    let daemon = rows[0].id.clone();
    // The instance runs, but nothing linked yet: the coordinator is still starting.
    some_polls().await;
    let view = runtime(&mut ws, 2, &c1).await;
    assert_eq!(
        (&view["placement"], &view["state"]),
        (&json!("dedicated"), &json!("starting")),
        "{view}"
    );

    // The daemon the instance runs links, with clones by URL served from a local bare repository.
    let cloning = link_cloning(&api, &daemon).await;
    let (data, clones) = (cloning.data(), &cloning.clones);

    let view = runtime_when(&mut ws, &c1, |v| v["state"] == "running").await;
    assert!(view["session"].is_string(), "{view}");
    // US2.3: only a failed coordinator starts again.
    assert_refused(
        &start_coordinator(&mut ws, 5, &c1).await,
        "not_failed",
        "running",
    );
    assert!(
        view["briefing"].as_str().unwrap().contains("\"release\""),
        "{view}"
    );
    let area = StateArea::at(&data, &c1).unwrap();
    assert!(
        area.worktree().join("ledger.md").exists(),
        "the area holds the session"
    );
    within("the project is cloned by URL", async {
        while !clones.path().join("acme/a/.git").exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert_eq!(fake.start_count(), 1, "one instance per create");
    assert_eq!(service.rows().await.unwrap().len(), 1);

    // R8: a structured session started on the dedicated daemon is the coordinator's unit.
    start_unit(&mut ws, 3, &daemon, false).await;
    let units = read(dir.path(), |db| {
        SqlUnitStore::new(db, TenantId::default()).units().unwrap()
    })
    .await;
    assert_eq!(units.len(), 1, "{units:?}");
    assert_eq!(
        (
            units[0].record.coordinator.as_str(),
            units[0].daemon.as_str()
        ),
        (c1.as_str(), daemon.as_str())
    );

    // FR-006: the record outlives the orchestrator.
    let dir = api.stop().await;
    let stored = read(dir.path(), {
        let c1 = c1.clone();
        move |db| {
            SqlCoordinatorRuntimeStore::new(db, TenantId::default())
                .get(&c1)
                .unwrap()
        }
    })
    .await
    .expect("the runtime row");
    assert_eq!(
        (stored.placement, stored.state, stored.instance.as_deref()),
        (
            Placement::Dedicated,
            PodState::Running,
            Some(daemon.as_str())
        )
    );
}

/// FR-005, SC-002: an image whose daemon never enrols ends `failed`, cause
/// `coordinator.pod.not_enrolled`, after exactly three instances, and no fourth is made. US2.3:
/// `start_coordinator` begins a new series of three on the fixed image; a second is refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_never_enrolling_image_ends_failed_after_exactly_three_instances() {
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = never_enrolling();
    let (api, _service) = stack(dir, Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    let c1 = failed_coordinator(&mut ws).await;
    some_polls().await;
    assert_eq!(fake.start_count(), 3, "exactly three instances");

    fake.default_behavior(Behavior::Succeed);
    let restarted = start_coordinator(&mut ws, 2, &c1).await;
    assert_eq!(restarted["type"], "coordinator_runtime", "{restarted}");
    assert_eq!(
        (
            &restarted["runtime"]["state"],
            &restarted["runtime"]["attempts"]
        ),
        (&json!("starting"), &json!(0)),
        "{restarted}"
    );
    within("a fourth instance", async {
        while fake.start_count() < 4 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert_refused(
        &start_coordinator(&mut ws, 3, &c1).await,
        "not_failed",
        "starting",
    );
    some_polls().await;
    assert_eq!(fake.start_count(), 4, "one new instance");
}

/// Review r1 A F6: an orchestrator that cannot make dedicated daemons (no template, or the
/// cluster's client failed at boot) refuses to start a failed coordinator again and leaves it
/// `failed`, never `starting` with nothing to drive it.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_coordinator_is_not_started_where_no_daemon_can_be_made() {
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = never_enrolling();
    let (api, _service) = stack(dir, Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    let c1 = failed_coordinator(&mut ws).await;
    drop(ws);
    let dir = api.stop().await;

    let (api, _service) = stack(dir, Arc::clone(&fake), false).await;
    let mut ws = api.client().await;
    assert_refused(
        &start_coordinator(&mut ws, 2, &c1).await,
        "pods_unavailable",
        "",
    );
    assert_eq!(runtime(&mut ws, 3, &c1).await["state"], "failed");
}

/// US1 scenario 2: two coordinators of one user each get a daemon of their own and run there.
#[tokio::test(flavor = "multi_thread")]
async fn two_coordinators_each_run_on_a_daemon_of_their_own() {
    crate::structured::fake_stream_cli();
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "api", &[]).await;
    let c2 = create(&mut ws, 2, "web", &[]).await;

    let rows = rows_when_owned(&service, 2).await;
    let daemon_of = |coordinator: &str| {
        rows.iter()
            .find(|row| {
                row.coordinator
                    .as_ref()
                    .is_some_and(|c| c.id == coordinator)
            })
            .unwrap_or_else(|| panic!("no daemon of {coordinator}: {rows:?}"))
            .id
            .clone()
    };
    let (d1, d2) = (daemon_of(&c1), daemon_of(&c2));
    assert_ne!(d1, d2);
    let _linked = (link_bare(&api, &d1).await, link_bare(&api, &d2).await);

    for (coordinator, daemon) in [(&c1, &d1), (&c2, &d2)] {
        let view = runtime_when(&mut ws, coordinator, |v| v["state"] == "running").await;
        assert_eq!(view["placement"], "dedicated", "{view}");
        let stored = read(dir.path(), {
            let coordinator = coordinator.clone();
            move |db| {
                SqlCoordinatorRuntimeStore::new(db, TenantId::default())
                    .get(&coordinator)
                    .unwrap()
            }
        })
        .await
        .expect("the runtime row");
        assert_eq!(stored.instance.as_deref(), Some(daemon.as_str()));
    }
    assert_eq!(fake.start_count(), 2, "one instance each");
}

/// US1.4: a backend without a coordinator template makes no dedicated daemon; the coordinator is
/// created as before, with no placement.
#[tokio::test(flavor = "multi_thread")]
async fn without_a_template_no_dedicated_daemon_is_made() {
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let (api, service) = stack(dir, Arc::clone(&fake), false).await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "release", &[]).await;

    some_polls().await;
    assert!(service.rows().await.unwrap().is_empty());
    assert_eq!(fake.start_count(), 0);
    let view = runtime(&mut ws, 2, &c1).await;
    assert_eq!(view["placement"], "none", "{view}");
    // US2.3's refusals: no daemon of its own, then removed.
    assert_refused(
        &start_coordinator(&mut ws, 3, &c1).await,
        "no_dedicated_pod",
        "",
    );
    let removed = remove_coordinator(&mut ws, 4, &c1).await;
    assert_eq!(removed["runtime"]["state"], "removed", "{removed}");
    assert_refused(&start_coordinator(&mut ws, 5, &c1).await, "removed", "");
}

/// The coordinator's runtime row as stored in `data`.
async fn stored(data: &Path, coordinator: &str) -> RuntimeRow {
    let coordinator = coordinator.to_owned();
    read(data, move |db| {
        SqlCoordinatorRuntimeStore::new(db, TenantId::default())
            .get(&coordinator)
            .unwrap()
    })
    .await
    .expect("the runtime row")
}

/// The runtime row once it records `instance` and that instance's start was taken. A provisioned
/// row is listed a moment before the orchestrator has recorded and started it, and a stop in
/// between is not the mid-start or mid-recovery stop these tests mean (#2835).
async fn started(
    data: &Path,
    service: &ProvisioningService,
    coordinator: &str,
    instance: &str,
) -> RuntimeRow {
    within("the instance recorded and its start taken", async {
        loop {
            let row = stored(data, coordinator).await;
            let provisioned = service.row(instance).await.unwrap();
            if row.instance.as_deref() == Some(instance)
                && provisioned.is_some_and(|p| p.state != ProvisionState::Stopped)
            {
                return row;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
}

/// The provisioned daemons' ids.
async fn ids(service: &ProvisioningService) -> Vec<String> {
    let rows = service.rows().await.unwrap();
    rows.into_iter().map(|row| row.id).collect()
}

/// Let the clock pass the relink bound until a provisioned daemon other than `lost` is made: the
/// new instance's id (FR-008).
async fn replaced(api: &Api, service: &ProvisioningService, lost: &str) -> String {
    within("a new instance after the loss", async {
        loop {
            if let Some(id) = ids(service).await.into_iter().find(|id| id != lost) {
                return id;
            }
            api.orchestrator
                .clock
                .advance(Duration::from_secs(RELINK_SECS + 20));
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
}

/// A coordinator `release` running on its own daemon with project `A` and one running unit: the
/// coordinator, its daemon and the link.
async fn running_with_a_unit(
    api: &Api,
    ws: &mut Ws,
    service: &ProvisioningService,
) -> (String, String, Cloning) {
    register(ws, &[A]).await;
    let c1 = create(ws, 1, "release", &[A]).await;
    let daemon = rows_when_some(service).await[0].id.clone();
    let cloning = link_cloning(api, &daemon).await;
    runtime_when(ws, &c1, |v| v["state"] == "running").await;
    start_unit(ws, 2, &daemon, true).await;
    (c1, daemon, cloning)
}

/// BUG-2829: with `onUnlinked: keep` (the local stack) a daemon unlinked for a day
/// keeps its instance, and its coordinator and its unit stay running.
#[tokio::test(flavor = "multi_thread")]
async fn a_kept_pod_unlinked_for_a_day_keeps_its_instance_and_its_running_unit() {
    crate::structured::fake_stream_cli();
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let (api, service) =
        stack_relinking(Arc::clone(&dir), Arc::clone(&fake), Some(OnUnlinked::Keep)).await;
    let mut ws = api.client().await;
    let (c1, d1, cloning) = running_with_a_unit(&api, &mut ws, &service).await;

    cloning.linked.drop_link();
    // Several looks of the pod watch (50 ms) and of the exit watch's directory (10 s).
    for _ in 0..24 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        api.orchestrator.clock.advance(Duration::from_secs(3600));
    }
    assert_eq!(ids(&service).await, vec![d1.clone()]);
    assert_eq!(runtime(&mut ws, 900, &c1).await["state"], "running");
    let units = read(dir.path(), |db| {
        SqlUnitStore::new(db, TenantId::default()).units().unwrap()
    })
    .await;
    assert!(units
        .iter()
        .any(|u| u.daemon == d1 && u.record.state == UnitState::Running));
}

/// BUG-2829: with `onUnlinked: keep` a daemon whose `DaemonInstance` was deleted under the running
/// orchestrator, or is on a volume without its certificate, is lost once unlinked past the bound,
/// although its row says running; one the API cannot tell about is not.
#[tokio::test(flavor = "multi_thread")]
async fn a_kept_pod_whose_instance_or_volume_is_gone_is_lost_past_the_relink_bound() {
    for gone in [TargetState::Absent, TargetState::Emptied] {
        let dir = Arc::new(tempfile::tempdir().unwrap());
        let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
        let (api, service) = stack_relinking(dir, Arc::clone(&fake), Some(OnUnlinked::Keep)).await;
        let mut ws = api.client().await;
        let c1 = create(&mut ws, 1, "release", &[]).await;
        let d1 = rows_when_some(&service).await[0].id.clone();
        let (linked, _dir) = link_bare(&api, &d1).await;
        runtime_when(&mut ws, &c1, |v| v["state"] == "running").await;

        fake.target_is(TargetState::Unknown);
        linked.drop_link();
        for _ in 0..10 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            api.orchestrator
                .clock
                .advance(Duration::from_secs(RELINK_SECS));
        }
        assert_eq!(ids(&service).await, vec![d1.clone()], "not told: {gone:?}");
        fake.target_is(gone);
        let d2 = replaced(&api, &service, &d1).await;
        assert_eq!(ids(&service).await, vec![d2], "{gone:?}");
    }
}

/// US3.1, US3.4, FR-010 to FR-012, SC-006: a pod lost past the relink bound is retired: its row
/// removed, its running unit `stopped` with the daemon kept, a new instance made; the briefing
/// after the loss comes from the orchestrator's records alone (the old daemon is gone), names the
/// projects and the interrupted unit and no daemon id; the new session gets it.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_pod_is_retired_and_replaced_and_its_session_is_briefed_from_the_records() {
    crate::structured::fake_stream_cli();
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    let (c1, d1, cloning) = running_with_a_unit(&api, &mut ws, &service).await;

    cloning.linked.drop_link();
    let d2 = replaced(&api, &service, &d1).await;
    assert_eq!(
        ids(&service).await,
        vec![d2.clone()],
        "the lost row is removed"
    );
    let units = read(dir.path(), |db| {
        SqlUnitStore::new(db, TenantId::default()).units().unwrap()
    })
    .await;
    assert_eq!(units.len(), 1, "{units:?}");
    assert_eq!(
        (units[0].record.state, units[0].daemon.as_str()),
        (UnitState::Stopped, d1.as_str()),
        "the interrupted unit is stopped and keeps its daemon"
    );
    let view = runtime_when(&mut ws, &c1, |v| v["state"] == "recovering").await;
    let briefing = view["briefing"]
        .as_str()
        .expect("the briefing after the loss");
    assert!(briefing.contains("\"release\""), "{briefing}");
    assert!(briefing.contains(A), "{briefing}");
    assert!(
        briefing.contains(&units[0].record.worktree),
        "names the interrupted unit: {briefing}"
    );
    assert!(!briefing.contains(&d1), "no daemon id: {briefing}");

    let _new = link_cloning(&api, &d2).await;
    let view = runtime_when(&mut ws, &c1, |v| v["state"] == "running").await;
    // #2460 M5 (US5.4, US6.4): no backup was stored, so no restore went out, and the briefing ends
    // saying the area is gone.
    let started = view["briefing"].as_str().unwrap();
    assert!(started.starts_with(briefing), "{view}");
    assert!(started.contains("state area is gone"), "{started}");
    assert!(view["backup"].is_null(), "{view}");
    assert_eq!(view["attempts"], json!(1), "{view}");
    assert_eq!(
        stored(dir.path(), &c1).await.instance.as_deref(),
        Some(d2.as_str())
    );
}

// --- #2460 M5: the area restored on the new instance (FR-024, US6.2, US6.3) ---------------------

/// A bundle of an area of `coordinator` with `notes/old.md` committed, made under `dir`, and its
/// `state` head.
fn area_bundle(dir: &Path, coordinator: &str) -> (Vec<u8>, String) {
    let area = StateArea::at(dir, coordinator).unwrap();
    area.ensure("release").unwrap();
    std::fs::write(area.worktree().join("notes/old.md"), "kept").unwrap();
    assert!(area.commit_changes().unwrap());
    let bundle = area
        .bundle(micold_daemon::coordination::state_area::BUNDLE_CAP)
        .unwrap();
    (bundle.bytes.unwrap(), bundle.head)
}

/// Store `bundle` as `coordinator`'s backup from `daemon`, its current instance's; with
/// `over_cap`, then an over-cap notice, which keeps those bytes (US6.3).
async fn store_backup(
    data: &Path,
    coordinator: &str,
    daemon: &str,
    bundle: Vec<u8>,
    head: &str,
    over_cap: bool,
) {
    let (coordinator, daemon, head) = (coordinator.to_owned(), daemon.to_owned(), head.to_owned());
    read(data, move |db| {
        let store = SqlCoordinatorRuntimeStore::new(db, TenantId::default());
        let row = micold_orchestrator::coordination::coordinator_runtime_store::BackupRow {
            coordinator: coordinator.clone(),
            head,
            size: bundle.len() as u64,
            bundle,
            received_at: 1,
        };
        assert!(store.put_backup_from(&daemon, &row, 1).unwrap());
        if over_cap {
            assert!(store.mark_over_cap_from(&daemon, &coordinator, 2).unwrap());
        }
    })
    .await;
}

/// A coordinator running with a unit whose pod is then lost with `bundle` as its backup, stored
/// after the old daemon's link dropped (so no bundle of its own replaces it): the coordinator, the
/// new instance's daemon running it, and its view.
async fn recovered_with_backup(
    dir: &Arc<tempfile::TempDir>,
    api: &Api,
    ws: &mut Ws,
    service: &ProvisioningService,
    bundle: Vec<u8>,
    head: &str,
    over_cap: bool,
) -> (String, Cloning, Value) {
    let (c1, d1, cloning) = running_with_a_unit(api, ws, service).await;
    cloning.linked.drop_link();
    store_backup(dir.path(), &c1, &d1, bundle, head, over_cap).await;
    let d2 = replaced(api, service, &d1).await;
    let new = link_cloning(api, &d2).await;
    let view = runtime_when(ws, &c1, |v| v["state"] == "running").await;
    (c1, new, view)
}

/// The area of `coordinator` on `new` is the one [`area_bundle`] made, with the commit `head` in
/// its history, and `view`'s briefing says it was restored from the backup at `head`.
fn assert_restored(new: &Cloning, coordinator: &str, head: &str, view: &Value) {
    let area = StateArea::at(&new.data(), coordinator).unwrap();
    assert_eq!(
        std::fs::read_to_string(area.worktree().join("notes/old.md")).unwrap(),
        "kept"
    );
    let log = std::process::Command::new("git")
        .arg("-C")
        .arg(area.worktree())
        .args(["log", "--format=%H"])
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&log.stdout).contains(head),
        "its commit is in the history"
    );
    let briefing = view["briefing"].as_str().unwrap();
    assert!(
        briefing.contains("restored from its last backup"),
        "{briefing}"
    );
    assert!(briefing.contains(head), "{briefing}");
    assert!(!briefing.contains("is gone"), "{briefing}");
}

/// US6.2, US6.3, FR-024, SC-008 in-process: a pod lost with a backup (one marked over the cap,
/// its bytes kept) comes back with the backed-up area, history and all, on the new daemon before
/// its session starts there; the briefing says restored with the backup's head; the cause stays
/// clear and no attempt is counted.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_pod_with_a_backup_comes_back_with_its_area_restored() {
    crate::structured::fake_stream_cli();
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    let made = tempfile::tempdir().unwrap();
    // The coordinator's id is known only once it is created: the bundle is made for any id and
    // its directory name does not travel (the bundle holds branches only).
    let (bundle, head) = area_bundle(made.path(), "any");
    let (c1, new, view) =
        recovered_with_backup(&dir, &api, &mut ws, &service, bundle, &head, true).await;

    assert_restored(&new, &c1, &head, &view);
    assert_eq!(
        view["backup"]["cause"],
        json!("coordinator.backup.over_cap"),
        "{view}"
    );
    assert_eq!(
        view["attempts"],
        json!(1),
        "the recovery's own, as with no backup: {view}"
    );
}

/// FR-024: a backup the new daemon cannot verify gives a new area, briefed as gone, and the
/// backup's cause `coordinator.backup.restore_failed`; the coordinator runs, no attempt counted.
#[tokio::test(flavor = "multi_thread")]
async fn a_backup_that_does_not_verify_gives_a_new_area_and_the_restore_failed_cause() {
    crate::structured::fake_stream_cli();
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    let (c1, new, view) = recovered_with_backup(
        &dir,
        &api,
        &mut ws,
        &service,
        b"not a bundle".to_vec(),
        "h1",
        false,
    )
    .await;

    let briefing = view["briefing"].as_str().unwrap();
    assert!(briefing.contains("state area is gone"), "{briefing}");
    assert_eq!(view["cause"], Value::Null, "{view}");
    assert_eq!(
        view["attempts"],
        json!(1),
        "the recovery's own, as with no backup: {view}"
    );
    let view = runtime_when(&mut ws, &c1, |v| {
        v["backup"]["cause"] == "coordinator.backup.restore_failed"
    })
    .await;
    assert_eq!(view["state"], "running", "{view}");
    let area = StateArea::at(&new.data(), &c1).unwrap();
    assert!(area.exists() && !area.worktree().join("notes/old.md").exists());
}

/// US6.2, FR-024: a `failed` coordinator with a backup, started again by the user, gets its area
/// restored on the new instance, and its first briefing ends with the restored sentence.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_coordinator_started_again_gets_its_backup_restored() {
    crate::structured::fake_stream_cli();
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    let made = tempfile::tempdir().unwrap();
    let (bundle, head) = area_bundle(made.path(), "any");
    let (c1, d1, cloning) = running_with_a_unit(&api, &mut ws, &service).await;
    cloning.linked.drop_link();
    store_backup(dir.path(), &c1, &d1, bundle, &head, false).await;
    // The instances made after the loss never enrol: the coordinator ends `failed`.
    fake.default_behavior(Behavior::Fail(ProvisionFailure::new(
        Step::AwaitLink,
        FailureCause::LinkTimeout,
    )));
    within("the coordinator failed", async {
        while runtime(&mut ws, 3, &c1).await["state"] != "failed" {
            api.orchestrator
                .clock
                .advance(Duration::from_secs(RELINK_SECS + 20));
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await;
    let before = ids(&service).await;

    fake.default_behavior(Behavior::Succeed);
    let restarted = start_coordinator(&mut ws, 4, &c1).await;
    assert_eq!(restarted["type"], "coordinator_runtime", "{restarted}");
    let d2 = within("a new instance", async {
        loop {
            if let Some(id) = ids(&service)
                .await
                .into_iter()
                .find(|id| !before.contains(id))
            {
                return id;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    let new = link_cloning(&api, &d2).await;
    let view = runtime_when(&mut ws, &c1, |v| v["state"] == "running").await;
    assert_restored(&new, &c1, &head, &view);
    assert_eq!(view["backup"]["cause"], Value::Null, "{view}");
}

/// FR-024, FR-013: a backup stored before an orchestrator restart is restored after it, on the
/// instance made for the loss the restarted orchestrator finds.
#[tokio::test(flavor = "multi_thread")]
async fn a_backup_stored_before_an_orchestrator_restart_is_restored_after_it() {
    crate::structured::fake_stream_cli();
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    let made = tempfile::tempdir().unwrap();
    let (bundle, head) = area_bundle(made.path(), "any");
    let (c1, d1, cloning) = running_with_a_unit(&api, &mut ws, &service).await;
    cloning.linked.drop_link();
    store_backup(dir.path(), &c1, &d1, bundle, &head, false).await;
    drop(ws);
    let dir = api.stop().await;

    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    let d2 = replaced(&api, &service, &d1).await;
    let new = link_cloning(&api, &d2).await;
    let view = runtime_when(&mut ws, &c1, |v| v["state"] == "running").await;
    assert_restored(&new, &c1, &head, &view);
}

/// FR-013, FR-014, SC-004: an orchestrator restarted mid-start takes over the interrupted start on
/// the same row, uncounted; restarted mid-recovery it keeps the new instance and the briefing;
/// never two instances.
#[tokio::test(flavor = "multi_thread")]
async fn a_restarted_orchestrator_takes_over_starts_and_recoveries_without_a_second_instance() {
    crate::structured::fake_stream_cli();
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    fake.default_behavior(Behavior::WaitForCancel);
    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    register(&mut ws, &[A]).await;
    let c1 = create(&mut ws, 1, "release", &[A]).await;
    let d1 = rows_when_some(&service).await[0].id.clone();
    started(dir.path(), &service, &c1, &d1).await;
    drop(ws);
    let dir = api.stop().await;
    let before = stored(dir.path(), &c1).await;

    // Mid-start: the same row, taken over, nothing counted.
    fake.default_behavior(Behavior::Succeed);
    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    some_polls().await;
    assert_eq!(ids(&service).await, vec![d1.clone()], "never two instances");
    let cloning = link_cloning(&api, &d1).await;
    runtime_when(&mut ws, &c1, |v| v["state"] == "running").await;
    let after = stored(dir.path(), &c1).await;
    assert_eq!(
        (after.instance.as_deref(), after.attempts),
        (Some(d1.as_str()), before.attempts)
    );

    // Mid-recovery: the new instance and the briefing are kept.
    cloning.linked.drop_link();
    let d2 = replaced(&api, &service, &d1).await;
    let view = runtime_when(&mut ws, &c1, |v| v["state"] == "recovering").await;
    let lost = started(dir.path(), &service, &c1, &d2).await;
    drop(ws);
    let dir = api.stop().await;
    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    some_polls().await;
    assert_eq!(ids(&service).await, vec![d2.clone()], "never two instances");
    let _new = link_cloning(&api, &d2).await;
    let running = runtime_when(&mut ws, &c1, |v| v["state"] == "running").await;
    // The prepared briefing is kept across the restart; the start adds the area sentence (M5).
    let kept = view["briefing"].as_str().unwrap();
    assert_eq!(
        running["briefing"].as_str(),
        Some(AreaFate::Gone.append_to(kept.to_owned()).as_str()),
        "{running}"
    );
    let after = stored(dir.path(), &c1).await;
    assert_eq!(
        (after.instance.as_deref(), after.attempts),
        (Some(d2.as_str()), lost.attempts)
    );
}

/// #2835: what a stopped orchestrator was doing for a coordinator ends with it: it makes no
/// instance on the store the next orchestrator drives.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_orchestrator_makes_no_instance() {
    crate::structured::fake_stream_cli();
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    fake.default_behavior(Behavior::WaitForCancel);
    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "release", &[]).await;
    let d1 = rows_when_some(&service).await[0].id.clone();
    started(dir.path(), &service, &c1, &d1).await;
    drop(ws);
    let dir = api.stop().await;
    service.supervisor().ended().await;

    // The instance goes away: a driver still watching would count that and make another.
    read(dir.path(), move |db| {
        let rows = SqlProvisionedStore::new(db, TenantId::default());
        rows.delete(&d1).unwrap();
    })
    .await;
    some_polls().await;
    assert_eq!(ids(&service).await, Vec::<String>::new());
}

/// What an orchestrator stopped in the middle of starting an instance left (#2869): the row as
/// it was inserted (stopped, no attempt claimed), and with `recorded` the runtime row naming it.
async fn stopped_during_instance_start(recorded: bool) -> (Arc<tempfile::TempDir>, String, String) {
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    fake.default_behavior(Behavior::WaitForCancel);
    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    register(&mut ws, &[A]).await;
    let c1 = create(&mut ws, 1, "release", &[A]).await;
    let d1 = rows_when_some(&service).await[0].id.clone();
    started(dir.path(), &service, &c1, &d1).await;
    drop(ws);
    let dir = api.stop().await;
    let mut row = stored(dir.path(), &c1).await;
    if !recorded {
        row.instance = None;
    }
    let id = d1.clone();
    read(dir.path(), move |db| {
        SqlCoordinatorRuntimeStore::new(Arc::clone(&db), TenantId::default())
            .put(&row)
            .unwrap();
        let rows = SqlProvisionedStore::new(db, TenantId::default());
        let mut made = rows.get(&id).unwrap().unwrap();
        rows.delete(&id).unwrap();
        made.state = ProvisionState::Stopped;
        made.attempt = 0;
        made.failure = None;
        made.target_ref = None;
        rows.insert(&made).unwrap();
    })
    .await;
    (dir, c1, d1)
}

/// #2869: a stop between recording an instance and starting it: the next orchestrator starts that
/// instance, and no failed attempt is counted.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_before_the_instance_is_started_counts_no_attempt() {
    crate::structured::fake_stream_cli();
    let (dir, c1, d1) = stopped_during_instance_start(true).await;
    let before = stored(dir.path(), &c1).await;
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let (api, service) = stack(Arc::clone(&dir), fake, true).await;
    let mut ws = api.client().await;
    let _cloning = link_cloning(&api, &d1).await;
    runtime_when(&mut ws, &c1, |v| v["state"] == "running").await;
    assert_eq!(ids(&service).await, vec![d1.clone()]);
    let after = stored(dir.path(), &c1).await;
    assert_eq!(
        (after.instance.as_deref(), after.attempts),
        (Some(d1.as_str()), before.attempts)
    );
}

/// #2869: a stop between inserting an instance and recording it: the next orchestrator starts
/// that instance rather than making another, so none is left unused.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_before_the_instance_is_recorded_leaves_no_unused_instance() {
    crate::structured::fake_stream_cli();
    let (dir, c1, d1) = stopped_during_instance_start(false).await;
    let before = stored(dir.path(), &c1).await;
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let (api, service) = stack(Arc::clone(&dir), fake, true).await;
    let mut ws = api.client().await;
    let _cloning = link_cloning(&api, &d1).await;
    runtime_when(&mut ws, &c1, |v| v["state"] == "running").await;
    assert_eq!(ids(&service).await, vec![d1.clone()]);
    let after = stored(dir.path(), &c1).await;
    assert_eq!(
        (after.instance.as_deref(), after.attempts),
        (Some(d1.as_str()), before.attempts)
    );
}

/// Review A2 M3 F4, FR-008, FR-014: the relink bound counts only time this orchestrator watched.
/// A daemon last seen unlinked long before a restart is not lost on the restarted orchestrator's
/// first look: it gets the whole bound to link again.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_gives_an_unlinked_daemon_the_whole_relink_bound_again() {
    crate::structured::fake_stream_cli();
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    register(&mut ws, &[A]).await;
    let c1 = create(&mut ws, 1, "release", &[A]).await;
    let d1 = rows_when_some(&service).await[0].id.clone();
    let _cloning = link_cloning(&api, &d1).await;
    runtime_when(&mut ws, &c1, |v| v["state"] == "running").await;
    drop(ws);
    let dir = api.stop().await;
    // The last orchestrator saw the link down long ago, then was stopped.
    let mut row = stored(dir.path(), &c1).await;
    row.unlinked_since = Some(1_700_000_000 - 10 * RELINK_SECS as i64);
    read(dir.path(), move |db| {
        SqlCoordinatorRuntimeStore::new(db, TenantId::default())
            .put(&row)
            .unwrap()
    })
    .await;

    let (_api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    some_polls().await;
    assert_eq!(ids(&service).await, vec![d1.clone()], "not retired on boot");
    let after = stored(dir.path(), &c1).await;
    assert_eq!(
        (after.state, after.instance.as_deref(), after.attempts),
        (PodState::Running, Some(d1.as_str()), 0)
    );
}

/// US4, FR-007, SC-005: removing a coordinator whose start is in flight cancels it and leaves no
/// instance, never `running`; its area rows go and it is `removed`; a second removal is refused.
#[tokio::test(flavor = "multi_thread")]
async fn removal_cancels_a_start_in_flight_and_leaves_nothing() {
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    fake.default_behavior(Behavior::WaitForCancel);
    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "release", &[]).await;
    rows_when_some(&service).await;

    let removed = remove_coordinator(&mut ws, 2, &c1).await;
    assert_eq!(removed["runtime"]["state"], "removed", "{removed}");
    assert!(ids(&service).await.is_empty(), "no instance is left");
    some_polls().await;
    assert!(ids(&service).await.is_empty(), "and none is made");
    assert_eq!(fake.start_count(), 1);
    assert_eq!(stored(dir.path(), &c1).await.state, PodState::Removed);
    assert_refused(&remove_coordinator(&mut ws, 3, &c1).await, "removed", "");
}

/// US4, FR-007: a coordinator removed while it recovers gets no new instance after `removing`;
/// its area rows are deleted.
#[tokio::test(flavor = "multi_thread")]
async fn removal_during_recovery_makes_no_new_instance_and_deletes_the_areas() {
    crate::structured::fake_stream_cli();
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    let (c1, d1, cloning) = running_with_a_unit(&api, &mut ws, &service).await;
    cloning.linked.drop_link();
    let d2 = replaced(&api, &service, &d1).await;
    // The new instance's row is written before its start runs, so `made` read at the row alone
    // missed that start and counted it as one made after the removal (#2779).
    let start = format!("start {d2}");
    within("the new instance's start", async {
        while !fake.calls().contains(&start) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    let made = fake.start_count();

    let removed = remove_coordinator(&mut ws, 3, &c1).await;
    assert_eq!(removed["runtime"]["state"], "removed", "{removed}");
    for _ in 0..3 {
        api.orchestrator
            .clock
            .advance(Duration::from_secs(RELINK_SECS + 20));
        some_polls().await;
    }
    assert!(ids(&service).await.is_empty(), "no instance is left");
    assert_eq!(fake.start_count(), made, "none is made after removing");
    let areas = read(dir.path(), move |db| {
        SqlCoordinatorRuntimeStore::new(db, TenantId::default())
            .areas_of(&c1)
            .unwrap()
    })
    .await;
    assert!(areas.is_empty(), "{areas:?}");
}

/// FR-014: a removal the orchestrator did not finish is finished by the next one at boot.
#[tokio::test(flavor = "multi_thread")]
async fn a_removal_cut_by_a_restart_is_finished_on_boot() {
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "release", &[]).await;
    rows_when_some(&service).await;
    drop(ws);
    let dir = api.stop().await;
    // The last orchestrator wrote `removing` and stopped there.
    read(dir.path(), {
        let c1 = c1.clone();
        move |db| {
            SqlCoordinatorRuntimeStore::new(db, TenantId::default())
                .mark_removing(&c1, 1_700_000_001)
                .unwrap()
        }
    })
    .await;

    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    runtime_when(&mut ws, &c1, |v| v["state"] == "removed").await;
    assert!(ids(&service).await.is_empty(), "the instance is released");
}

/// Review A M3 F7, FR-012: removing a running coordinator stops its running units on its pod, the
/// daemon kept as their last placement.
#[tokio::test(flavor = "multi_thread")]
async fn removal_stops_the_units_on_the_coordinators_pod() {
    crate::structured::fake_stream_cli();
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    let (c1, d1, _cloning) = running_with_a_unit(&api, &mut ws, &service).await;

    let removed = remove_coordinator(&mut ws, 3, &c1).await;
    assert_eq!(removed["runtime"]["state"], "removed", "{removed}");
    let units = read(dir.path(), |db| {
        SqlUnitStore::new(db, TenantId::default()).units().unwrap()
    })
    .await;
    let placed: Vec<_> = units
        .iter()
        .map(|unit| (unit.record.state, unit.daemon.as_str()))
        .collect();
    assert_eq!(placed, vec![(UnitState::Stopped, d1.as_str())]);
}

async fn remove_coordinator(ws: &mut Ws, id: u64, coordinator: &str) -> Value {
    ws.ask(json!({"id":id,"type":"remove_coordinator","coordinator":coordinator}))
        .await
}

/// #2992 (FR-004, FR-007): a coordinator's start is handled when its session is started. A default
/// changed while its pod comes up is the one it runs on, and a recovery takes the one of its time.
#[tokio::test(flavor = "multi_thread")]
async fn default_models_of_a_coordinator_are_those_when_its_session_starts() {
    use crate::ws_default_models::starts::{on, runs_on};
    crate::structured::fake_stream_cli();
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let (api, service) = stack(Arc::clone(&dir), Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    let (mut setting, mut id) = (api.client().await, 0);
    let mut pick = async |model: &str| {
        id += 1;
        let pick = json!({"id":id,"type":"set_default_model","role":"coordinator","model":model});
        assert_eq!(setting.ask(pick).await["type"], "default_models");
    };
    pick("opus").await;
    let c1 = create(&mut ws, 1, "release", &[]).await;
    let d1 = rows_when_some(&service).await[0].id.clone();
    some_polls().await;
    pick("haiku").await;
    let first = link_cloning(&api, &d1).await;
    runtime_when(&mut ws, &c1, |v| v["state"] == "running").await;
    let area = |cloning: &Cloning| StateArea::at(&cloning.data(), &c1).unwrap();
    assert_eq!(runs_on(&area(&first).worktree()), on("haiku"));

    pick("sonnet").await;
    first.linked.drop_link();
    let d2 = replaced(&api, &service, &d1).await;
    let second = link_cloning(&api, &d2).await;
    runtime_when(&mut ws, &c1, |v| v["state"] == "running").await;
    assert_eq!(runs_on(&area(&second).worktree()), on("sonnet"));
    assert_eq!(
        runs_on(&area(&first).worktree()),
        on("haiku"),
        "never again"
    );
}
