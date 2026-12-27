//! The in-process orchestrator the provisioning suites share (#1957): its `/api/ws` server, an
//! SQLite store in a data directory, the supervisor and a fake target. No cluster is needed.
//! `restart` stops it and starts another on the same data directory and the same target, as a
//! process restart does.

// Each suite uses part of this rig.
#![allow(dead_code)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::access::audit::AuditStore;
use micold_core::access::audit::MemoryAuditStore;
use micold_core::access::auth::Role;
use micold_core::fleet::provisioning::ProvisionKind;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::MemoryRegistryStore;
use micold_core::platform::client_api::origin::OriginAllowList;
use micold_e2e::platform::ws::Ws;
use micold_orchestrator::access::authn::{StaticAuthenticator, STATIC_TOKEN};
use micold_orchestrator::fleet::provisioned_store::SqlProvisionedStore;
use micold_orchestrator::fleet::provisioning::{
    FakeMinter, FakeProvisioner, LinkOutcomeSink, ProvisioningService,
};
use micold_orchestrator::platform::runtime::{Detached, SystemClock};
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::platform::ws::{self, ApiOptions};
use serde_json::{json, Value};

pub const ORIGIN: &str = "http://127.0.0.1:8731";

/// The settings of a pod daemon the suites add.
pub fn pod_settings() -> Value {
    json!({"kind":"kubernetes","image":"registry.example/daemon:1","storage_size":"10Gi","cpu_milli":1000,"memory_bytes":1073741824})
}

/// The orchestrator serving on `addr`, and what keeps it alive.
pub struct Orchestrator {
    pub addr: SocketAddr,
    pub fake: Arc<FakeProvisioner>,
    runtime: tokio::runtime::Runtime,
    dir: tempfile::TempDir,
}

impl Orchestrator {
    pub fn start() -> Self {
        Self::on(
            tempfile::tempdir().unwrap(),
            FakeProvisioner::new(ProvisionKind::Kubernetes),
        )
    }

    /// Stop this orchestrator and start another on the same data and target: a restart.
    pub fn restart(self) -> Self {
        let Orchestrator {
            fake, runtime, dir, ..
        } = self;
        runtime.shutdown_background();
        Self::on(dir, fake)
    }

    fn on(dir: tempfile::TempDir, fake: Arc<FakeProvisioner>) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
        let audit = Arc::new(MemoryAuditStore::new(TenantId::default()));
        let target = fake.clone();
        let addr = runtime.block_on(async {
            let service = Arc::new(ProvisioningService::new(
                Arc::new(SqlProvisionedStore::new(handle, TenantId::default())),
                vec![target],
                FakeMinter::new(),
                Arc::new(LinkOutcomeSink::new()),
                audit as Arc<dyn AuditStore>,
                Arc::new(|| 1_000),
            ));
            // What a start-up does (FR-022): settle what a restart interrupted.
            service.supervisor().restore().await.unwrap();
            let detached = Detached::new(
                Arc::new(SystemClock),
                Arc::new(MemoryRegistryStore::default()),
            )
            .unwrap()
            .with_provisioning(service);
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
            addr
        });
        Orchestrator {
            addr,
            fake,
            runtime,
            dir,
        }
    }

    pub fn connect(&self) -> Ws {
        Ws::connect(self.addr, ORIGIN, STATIC_TOKEN).expect("sign in")
    }
}

/// The state of the first listed provisioned daemon, polled until it is `want` or `within` passes.
pub fn wait_for_state(ws: &mut Ws, want: &str, within: Duration) -> Value {
    let deadline = Instant::now() + within;
    let mut state = Value::Null;
    while Instant::now() < deadline {
        let listed = ws.ask(json!({"type": "list_provisioned_daemons"})).unwrap();
        state = listed["rows"][0]["state"].clone();
        if state == want {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    state
}
