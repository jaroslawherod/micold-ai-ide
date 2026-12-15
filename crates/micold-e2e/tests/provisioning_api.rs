//! #1957 T029: the provisioning client API against a real orchestrator (its `/api/ws` server, store
//! and supervisor) and a fake target: an owner adds and starts a pod daemon and it reaches
//! Running, and a second connection sees the add as one change. In-process, so it needs no cluster.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::client_api::origin::OriginAllowList;
use micold_core::orchestrator::audit::MemoryAuditStore;
use micold_core::orchestrator::provisioning::ProvisionKind;
use micold_core::orchestrator::{AuditStore, MemoryRegistryStore, Role, TenantId};
use micold_daemon::orchestrator::authn::{StaticAuthenticator, STATIC_TOKEN};
use micold_daemon::orchestrator::db::provisioned::SqlProvisionedStore;
use micold_daemon::orchestrator::db::StoreHandle;
use micold_daemon::orchestrator::provisioning::{
    FakeMinter, FakeProvisioner, LinkOutcomeSink, ProvisioningService,
};
use micold_daemon::orchestrator::ws::{self, ApiOptions};
use micold_daemon::orchestrator::{Detached, SystemClock};
use micold_e2e::ws::Ws;
use serde_json::{json, Value};

const ORIGIN: &str = "http://127.0.0.1:8731";

/// The orchestrator serving on `addr`, and what keeps it alive.
struct Orchestrator {
    addr: SocketAddr,
    fake: Arc<FakeProvisioner>,
    _runtime: tokio::runtime::Runtime,
    _dir: tempfile::TempDir,
}

fn orchestrator() -> Orchestrator {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let audit = Arc::new(MemoryAuditStore::new(TenantId::default()));
    let (addr, ()) = runtime.block_on(async {
        let service = ProvisioningService::new(
            Arc::new(SqlProvisionedStore::new(handle, TenantId::default())),
            vec![fake.clone()],
            FakeMinter::new(),
            Arc::new(LinkOutcomeSink::new()),
            audit as Arc<dyn AuditStore>,
            Arc::new(|| 1_000),
        );
        let detached = Detached::new(
            Arc::new(SystemClock),
            Arc::new(MemoryRegistryStore::default()),
        )
        .unwrap()
        .with_provisioning(Arc::new(service));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let directory = detached.directory();
        // The orchestrator serves through its directory: keep it alive with the server.
        std::mem::forget(detached);
        tokio::spawn(ws::serve(
            listener,
            OriginAllowList::new([ORIGIN]).unwrap(),
            directory,
            ApiOptions {
                authenticator: Some(StaticAuthenticator::new(Role::Owner)),
                poll: Duration::from_millis(50),
                ..ApiOptions::default()
            },
        ));
        (addr, ())
    });
    Orchestrator {
        addr,
        fake,
        _runtime: runtime,
        _dir: dir,
    }
}

fn connect(rig: &Orchestrator) -> Ws {
    Ws::connect(rig.addr, ORIGIN, STATIC_TOKEN).expect("sign in")
}

#[test]
fn an_owner_adds_a_pod_daemon_and_starts_it_to_running() {
    let rig = orchestrator();
    let mut ws = connect(&rig);
    let added = ws
        .ask(
            json!({"type": "add_provisioned_daemon", "name": "build box",
            "settings": {"kind":"kubernetes","image":"registry.example/daemon:1","storage_size":"10Gi","cpu_milli":1000,"memory_bytes":1073741824}}),
        )
        .unwrap();
    assert_eq!(added["type"], "provisioned_daemon", "{added}");
    assert_eq!(added["row"]["state"], "stopped", "{added}");
    let id = added["row"]["id"].as_str().unwrap().to_owned();

    let started = ws
        .ask(json!({"type": "start_provisioned_daemon", "daemon": id}))
        .unwrap();
    assert_eq!(started["type"], "ok", "{started}");

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut state = Value::Null;
    while Instant::now() < deadline {
        let listed = ws.ask(json!({"type": "list_provisioned_daemons"})).unwrap();
        state = listed["rows"][0]["state"].clone();
        if state == "running" {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(state, "running");
    assert_eq!(rig.fake.start_count(), 1);
}

#[test]
fn a_second_connection_sees_one_change_for_an_added_daemon() {
    let rig = orchestrator();
    let mut owner = connect(&rig);
    let mut watcher = connect(&rig);
    let subscribed = watcher.ask(json!({"type": "subscribe"})).unwrap();
    assert_eq!(subscribed["type"], "subscribed", "{subscribed}");

    let added = owner
        .ask(json!({"type": "add_provisioned_daemon", "name": "shared",
            "settings": {"kind":"kubernetes","image":"registry.example/daemon:1","storage_size":"10Gi","cpu_milli":1000,"memory_bytes":1073741824}}))
        .unwrap();
    let id = added["row"]["id"].as_str().unwrap();

    let frame = watcher.read_text().unwrap();
    let changes: Value = serde_json::from_str(&frame).unwrap();
    assert_eq!(changes["type"], "changes", "{changes}");
    let list = changes["changes"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{changes}");
    assert_eq!(list[0]["entity"]["type"], "provisioned", "{changes}");
    assert_eq!(list[0]["entity"]["value"]["id"], id, "{changes}");
}
