//! #2460 M2 (T018, US1, US2): tokens, provisioning and the coordinator hooks together. A created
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

use micold_core::client_api::messages::ProvisionedSummary;
use micold_core::daemon_instance::DaemonTemplateSpec;
use micold_core::orchestrator::coordinator_pod::{Placement, PodState};
use micold_core::orchestrator::provisioning::{
    FailureCause, ProvisionFailure, ProvisionKind, Step,
};
use micold_core::orchestrator::{TenantId, UnitStore as _};
use micold_daemon::orchestrator::db::coordinator_runtime::SqlCoordinatorRuntimeStore;
use micold_daemon::orchestrator::db::provisioned::SqlProvisionedStore;
use micold_daemon::orchestrator::db::units::SqlUnitStore;
use micold_daemon::orchestrator::db::{SqlAuditStore, StoreHandle};
use micold_daemon::orchestrator::provisioning::fake_instances::FakeTemplates;
use micold_daemon::orchestrator::provisioning::{
    Behavior, CoordinatorTemplate, FakeMinter, FakeProvisioner, LinkOutcomeSink,
    ProvisioningService,
};
use micold_daemon::orchestrator::ws::ApiOptions;
use micold_daemon::state_area::StateArea;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::linked_daemon::Daemon as LinkedDaemon;
use crate::mcp::{github_bare, init_repo};
use crate::support::within;
use crate::ws_coordinators::register;
use crate::ws_support::{fast, Api, Ws};

const A: &str = "remote:github.com/acme/a";
const TEMPLATE: &str = "coordinator";

/// A template that makes pods whose volumes go with them.
fn template() -> DaemonTemplateSpec {
    serde_json::from_value(json!({
        "image": "micold-daemon:dev",
        "roles": {
            "coordinator": {"cpuMilli": 250, "memoryBytes": 268435456},
            "worker": {"cpuMilli": 100, "memoryBytes": 134217728}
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
        if template {
            let templates = Arc::new(FakeTemplates::new());
            templates.put(TEMPLATE, self::template());
            service.set_coordinator_template(CoordinatorTemplate {
                api: templates,
                name: TEMPLATE.to_owned(),
            });
        }
        let _ = slot.set(Arc::clone(&service));
        service
    })
    .await;
    let service = Arc::clone(made.get().expect("the orchestrator built its provisioning"));
    (api, service)
}

async fn create(ws: &mut Ws, id: u64, name: &str, projects: &[&str]) -> String {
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
async fn runtime_when(ws: &mut Ws, coordinator: &str, want: impl Fn(&Value) -> bool) -> Value {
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

/// The provisioned daemons once there is at least one.
async fn rows_when_some(service: &ProvisioningService) -> Vec<ProvisionedSummary> {
    within("a provisioned daemon", async {
        loop {
            let rows = service.rows().await.unwrap();
            if !rows.is_empty() {
                return rows;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
}

/// A few of the coordinator task's polls.
async fn some_polls() {
    tokio::time::sleep(Duration::from_millis(400)).await;
}

/// `T` read from the store in `data`, off the runtime's thread.
async fn read<T: Send + 'static>(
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

    let rows = rows_when_some(&service).await;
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
    let home = tempfile::tempdir().unwrap();
    init_repo(home.path());
    let remote = tempfile::tempdir().unwrap();
    let base = github_bare(remote.path(), "acme", "a");
    let clones = tempfile::tempdir().unwrap();
    let data = home.path().join("daemon-data");
    std::fs::create_dir_all(&data).unwrap();
    let (root, at) = (clones.path().to_path_buf(), data.clone());
    let _linked: LinkedDaemon = api
        .daemon_with(&daemon, catalog(home.path(), vec![]), move |state| {
            state.set_pasted_data_dir(at);
            state.recover_clones(None, Some(&root));
            state.with_clones(|clones, _| clones.set_base(base));
        })
        .await;

    let view = runtime_when(&mut ws, &c1, |v| v["state"] == "running").await;
    assert!(view["session"].is_string(), "{view}");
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
    let snapshot = ws.ask(json!({"id":3,"type":"subscribe"})).await;
    let project = snapshot["snapshot"]["projects"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["id"].as_str())
        .find(|id| !id.ends_with(A))
        .expect("the daemon's own project")
        .to_owned();
    let started = ws
        .ask(
            json!({"id":4,"type":"create_session","daemon":daemon,"project":project,
            "location":format!("{project}#"),"kind":{"provider":"claude_code"},"structured":true}),
        )
        .await;
    assert_eq!(started["type"], "session_created", "{started}");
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
/// `coordinator.pod.not_enrolled`, after
/// exactly three instances, and no fourth is made.
#[tokio::test(flavor = "multi_thread")]
async fn a_never_enrolling_image_ends_failed_after_exactly_three_instances() {
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    fake.default_behavior(Behavior::Fail(ProvisionFailure::new(
        Step::AwaitLink,
        FailureCause::LinkTimeout,
    )));
    let (api, _service) = stack(dir, Arc::clone(&fake), true).await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "release", &[]).await;

    let view = runtime_when(&mut ws, &c1, |v| v["state"] == "failed").await;
    assert_eq!(
        (&view["cause"], &view["attempts"]),
        (&json!("coordinator.pod.not_enrolled"), &json!(3)),
        "{view}"
    );
    some_polls().await;
    assert_eq!(fake.start_count(), 3, "exactly three instances");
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
}
