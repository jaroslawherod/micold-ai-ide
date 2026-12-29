//! The version mismatch of a provisioned daemon (#1957, M4, FR-007a): a `Running` daemon whose
//! version is not supported shows it, refuses sessions naming both versions, and is replaced
//! only when it runs none.

#[path = "orchestrator/store_support.rs"]
mod store_support;

use std::sync::Arc;
use std::time::Duration;

use micold_core::access::audit::AuditStore;
use micold_core::access::audit::MemoryAuditStore;
use micold_core::access::auth::Role;
use micold_core::fleet::provisioning::pod::names;
use micold_core::fleet::provisioning::{
    KindSettings, KubernetesSettings, ProvisionKind, ProvisionState,
};
use micold_core::fleet::record::TenantId;
use micold_core::platform::client_api::messages::{RequestBody, ServerBody};
use micold_orchestrator::fleet::directory::ApiError;
use micold_orchestrator::fleet::provisioned_store::{
    Desired, MadeFor, ProvisionedRow, SqlProvisionedStore,
};
use micold_orchestrator::fleet::provisioning::cluster::ObjectKind;
use micold_orchestrator::fleet::provisioning::fake_cluster::FakeCluster;
use micold_orchestrator::fleet::provisioning::pod::{PodConfig, PodProvisioner, StepBounds};
use micold_orchestrator::fleet::provisioning::{
    Availability, FakeMinter, FakeProbe, LinkOutcome, LinkOutcomeSink, Provisioner,
    ProvisioningService,
};
use store_support::SqliteBackend;

struct Rig {
    rt: tokio::runtime::Runtime,
    _db: SqliteBackend,
    store: Arc<SqlProvisionedStore>,
    cluster: Arc<FakeCluster>,
    probe: Arc<FakeProbe>,
    service: Arc<ProvisioningService>,
}

fn rig() -> Rig {
    let db = SqliteBackend::new();
    let store = Arc::new(SqlProvisionedStore::new(db.handle(), TenantId::default()));
    let cluster = Arc::new(FakeCluster::new());
    let audit = Arc::new(MemoryAuditStore::new(TenantId::default()));
    let mut config = PodConfig::new(
        "sessions",
        "https://link.micold.svc:7443",
        "https://enroll.micold.svc:8444/v1/enroll",
        Availability::Offered,
    );
    config.bounds = StepBounds {
        call: Duration::from_secs(5),
        pod: Duration::from_secs(5),
        link: Duration::from_secs(5),
        grace: Duration::ZERO,
        poll: Duration::from_millis(5),
    };
    let provisioner = PodProvisioner::new(cluster.clone(), config);
    let service = Arc::new(ProvisioningService::new(
        Arc::clone(&store),
        vec![provisioner as Arc<dyn Provisioner>],
        FakeMinter::new(),
        Arc::new(LinkOutcomeSink::new()),
        Arc::clone(&audit) as Arc<dyn AuditStore>,
        Arc::new(|| 1_000),
    ));
    let probe = FakeProbe::new();
    service.set_probe(probe.clone());
    Rig {
        rt: tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap(),
        _db: db,
        store,
        cluster,
        probe,
        service,
    }
}

fn row(id: &str) -> ProvisionedRow {
    ProvisionedRow {
        made_for: MadeFor::Owner,
        id: id.to_owned(),
        name: format!("daemon {id}"),
        kind: ProvisionKind::Kubernetes,
        settings: KindSettings::Kubernetes(KubernetesSettings {
            image: "registry.example/daemon:1".to_owned(),
            storage_size: "10Gi".to_owned(),
            storage_class: None,
            cpu_milli: 1000,
            cpu_limit_milli: None,
            memory_bytes: 1 << 30,
            memory_limit_bytes: None,
            allowed_secrets: Vec::new(),
            project_repo: None,
        }),
        desired: Desired::Stopped,
        state: ProvisionState::Stopped,
        attempt: 0,
        failure: None,
        target_ref: None,
        created_by: "owner".to_owned(),
        created_at: 10,
        updated_at: 10,
    }
}

impl Rig {
    /// The daemon `id` links as soon as its pod exists (a start is then waiting for it).
    fn link_when_the_pod_exists(&self, id: &str) {
        let (cluster, service, id) = (
            Arc::clone(&self.cluster),
            Arc::clone(&self.service),
            id.to_owned(),
        );
        self.rt.spawn(async move {
            let pod = names(&id).pod;
            loop {
                if cluster.names(ObjectKind::Pod).contains(&pod)
                    && service.links().report(&id, LinkOutcome::Accepted)
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        });
    }

    /// A provisioned daemon `id` started and `Running` on the fake cluster.
    fn running(&self, id: &str) {
        self.store.insert(&row(id)).unwrap();
        self.link_when_the_pod_exists(id);
        self.rt.block_on(async {
            self.service.supervisor().start(id).await.unwrap();
            self.service.supervisor().idle(id).await;
        });
        assert_eq!(self.state(id), ProvisionState::Running);
    }

    fn state(&self, id: &str) -> ProvisionState {
        self.store.get(id).unwrap().unwrap().state
    }

    /// An owner's request, answered once the operation it began has finished.
    fn owner(&self, id: &str, body: RequestBody) -> Result<ServerBody, ApiError> {
        self.request(Role::Owner, id, body)
    }

    fn request(&self, role: Role, id: &str, body: RequestBody) -> Result<ServerBody, ApiError> {
        self.rt.block_on(async {
            let answer = self.service.handle(role, "owner", body).await;
            self.service.supervisor().idle(id).await;
            answer
        })
    }
}

fn supported() -> Vec<String> {
    vec!["0.2".to_owned(), "0.3".to_owned()]
}

fn mismatch(rig: &Rig, id: &str) {
    rig.rt.block_on(
        rig.service
            .supervisor()
            .version_mismatch(id, "0.1", &supported()),
    );
}

fn replace(rig: &Rig, id: &str) -> Result<ServerBody, ApiError> {
    rig.owner(
        id,
        RequestBody::ReplaceProvisionedDaemon {
            daemon: id.to_owned(),
        },
    )
}

#[test]
fn a_running_daemon_moves_to_version_mismatch_and_back_when_it_links() {
    let rig = rig();
    rig.running("d1");
    mismatch(&rig, "d1");
    assert_eq!(
        rig.state("d1"),
        ProvisionState::VersionMismatch {
            daemon_version: "0.1".to_owned(),
            supported: supported(),
        }
    );
    rig.rt.block_on(rig.service.supervisor().linked("d1"));
    assert_eq!(rig.state("d1"), ProvisionState::Running);
}

#[test]
fn only_a_running_daemon_moves_to_version_mismatch() {
    let rig = rig();
    rig.store.insert(&row("d1")).unwrap();
    mismatch(&rig, "d1");
    assert_eq!(rig.state("d1"), ProvisionState::Stopped);
    // And `linked` leaves a daemon that is not mismatched alone.
    rig.rt.block_on(rig.service.supervisor().linked("d1"));
    assert_eq!(rig.state("d1"), ProvisionState::Stopped);
}

#[test]
fn a_session_on_a_mismatched_daemon_is_refused_naming_both_versions() {
    let rig = rig();
    rig.running("d1");
    assert_eq!(rig.rt.block_on(rig.service.refuse_session("d1")), None);
    mismatch(&rig, "d1");
    let reason = rig
        .rt
        .block_on(rig.service.refuse_session("d1"))
        .expect("a mismatched daemon refuses sessions");
    assert!(reason.contains("0.1"), "{reason}");
    assert!(reason.contains("0.2") && reason.contains("0.3"), "{reason}");
    assert_eq!(rig.rt.block_on(rig.service.refuse_session("other")), None);
}

#[test]
fn a_replace_is_refused_while_the_daemon_runs_sessions_or_cannot_be_asked() {
    let rig = rig();
    rig.running("d1");
    mismatch(&rig, "d1");
    let before = rig.cluster.calls();
    for sessions in [Some(vec!["s1"]), None] {
        rig.probe.set("d1", sessions);
        let refused = replace(&rig, "d1").err().unwrap();
        assert_eq!(refused.reason.as_deref(), Some("has_sessions"));
    }
    assert!(matches!(
        rig.state("d1"),
        ProvisionState::VersionMismatch { .. }
    ));
    assert_eq!(rig.cluster.names(ObjectKind::Pod), [names("d1").pod]);
    assert_eq!(rig.cluster.calls(), before);
}

#[test]
fn a_replace_of_a_daemon_that_is_not_mismatched_is_refused() {
    let rig = rig();
    rig.running("d1");
    let refused = replace(&rig, "d1").err().unwrap();
    assert_eq!(refused.reason.as_deref(), Some("not_mismatched"));
    assert_eq!(rig.state("d1"), ProvisionState::Running);
}

#[test]
fn a_replace_without_sessions_stops_the_daemon_and_starts_it_again() {
    let rig = rig();
    rig.running("d1");
    mismatch(&rig, "d1");
    rig.link_when_the_pod_exists("d1");
    let answer = replace(&rig, "d1").unwrap();
    assert!(matches!(answer, ServerBody::Ok));
    assert_eq!(rig.state("d1"), ProvisionState::Running);
    let n = names("d1");
    let calls = rig.cluster.calls();
    let count = |prefix: String| calls.iter().filter(|c| **c == prefix).count();
    assert_eq!(count(format!("delete pods {}", n.pod)), 1, "{calls:?}");
    assert_eq!(count(format!("create pods {}", n.pod)), 2, "{calls:?}");
    // The volume was kept across the replace.
    assert_eq!(count(format!("delete persistentvolumeclaims {}", n.pvc)), 0);
    assert_eq!(rig.cluster.names(ObjectKind::Pod), [n.pod]);
}
