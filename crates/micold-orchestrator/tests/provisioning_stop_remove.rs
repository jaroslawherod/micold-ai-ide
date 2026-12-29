//! Stop and remove of a provisioned daemon through the service (#1957, M4): the session
//! confirmation of a stop, the volume a stop keeps, the named list a remove confirms, a remove
//! that cannot reach the cluster and the owner check.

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
use micold_core::platform::client_api::messages::{ErrorCode, RequestBody, ServerBody};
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
    audit: Arc<MemoryAuditStore>,
    probe: Arc<FakeProbe>,
    minter: Arc<FakeMinter>,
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
    let minter = FakeMinter::new();
    let service = Arc::new(ProvisioningService::new(
        Arc::clone(&store),
        vec![provisioner as Arc<dyn Provisioner>],
        minter.clone(),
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
        audit,
        probe,
        minter,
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

fn stop(sessions: &[&str]) -> RequestBody {
    RequestBody::StopProvisionedDaemon {
        daemon: "d1".into(),
        confirm_sessions: sessions.iter().map(|s| (*s).to_owned()).collect(),
    }
}

fn remove(confirm: bool) -> RequestBody {
    RequestBody::RemoveProvisionedDaemon {
        daemon: "d1".into(),
        confirm,
    }
}

fn audit_of(rig: &Rig, action: &str) -> Vec<String> {
    rig.audit
        .recent(100, None)
        .unwrap()
        .into_iter()
        .filter(|e| e.action == action)
        .map(|e| e.detail)
        .collect()
}

#[test]
fn a_stop_with_active_sessions_asks_first_and_stops_nothing() {
    let rig = rig();
    rig.running("d1");
    rig.probe.set("d1", Some(vec!["s1", "s2"]));
    let before = rig.cluster.calls();
    let answer = rig.owner("d1", stop(&["s1"])).unwrap();
    match answer {
        ServerBody::ConfirmationRequired { sessions, .. } => assert_eq!(sessions, ["s1", "s2"]),
        _ => panic!("expected a confirmation request"),
    }
    assert_eq!(rig.state("d1"), ProvisionState::Running);
    assert_eq!(rig.cluster.names(ObjectKind::Pod), [names("d1").pod]);
    assert_eq!(rig.cluster.calls(), before);
}

#[test]
fn a_stop_of_a_daemon_that_cannot_be_asked_needs_the_unknown_session_confirmed() {
    let rig = rig();
    rig.running("d1");
    rig.probe.set("d1", None);
    match rig.owner("d1", stop(&[])).unwrap() {
        ServerBody::ConfirmationRequired { sessions, .. } => assert_eq!(sessions, ["unknown"]),
        _ => panic!("expected a confirmation request"),
    }
    assert_eq!(rig.state("d1"), ProvisionState::Running);
    assert!(matches!(
        rig.owner("d1", stop(&["unknown"])).unwrap(),
        ServerBody::Ok
    ));
}

#[test]
fn a_confirmed_stop_removes_the_pod_and_keeps_the_volume() {
    let rig = rig();
    rig.running("d1");
    rig.probe.set("d1", Some(vec!["s1", "s2"]));
    let answer = rig.owner("d1", stop(&["s1", "s2"])).unwrap();
    assert!(matches!(answer, ServerBody::Ok));
    assert_eq!(rig.state("d1"), ProvisionState::Stopped);
    assert_eq!(rig.cluster.names(ObjectKind::Pod), Vec::<String>::new());
    assert_eq!(rig.cluster.names(ObjectKind::Pvc), [names("d1").pvc]);
}

/// #2460 M1 C2: the daemon enrolled on its first start, so no new token can be minted for it; a
/// start after a stop runs it again from the kept volume, with no enrollment.
#[test]
fn a_start_after_a_stop_runs_the_enrolled_daemon_again_without_a_token() {
    let rig = rig();
    rig.running("d1");
    rig.minter.has_enrolled("d1");
    rig.probe.set("d1", Some(Vec::new()));
    assert!(matches!(
        rig.owner("d1", stop(&[])).unwrap(),
        ServerBody::Ok
    ));
    assert_eq!(rig.state("d1"), ProvisionState::Stopped);
    rig.link_when_the_pod_exists("d1");
    let start = RequestBody::StartProvisionedDaemon {
        daemon: "d1".into(),
    };
    rig.owner("d1", start).unwrap();
    assert_eq!(rig.state("d1"), ProvisionState::Running);
    let stored = rig.store.get("d1").unwrap().unwrap();
    assert_eq!(stored.desired, Desired::Running);
    assert!(!rig
        .cluster
        .names(ObjectKind::Secret)
        .contains(&names("d1").enroll));
    let pod = rig.cluster.body(ObjectKind::Pod, &names("d1").pod).unwrap();
    let inits: Vec<&str> = pod["spec"]["initContainers"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["name"].as_str())
        .collect();
    assert!(!inits.contains(&"enroll"), "init containers: {inits:?}");
}

#[test]
fn a_remove_without_confirmation_names_what_it_would_delete() {
    let rig = rig();
    rig.running("d1");
    let answer = rig.owner("d1", remove(false)).unwrap();
    let ServerBody::ConfirmationRequired { will_delete, .. } = answer else {
        panic!("expected a confirmation request");
    };
    let n = names("d1");
    for name in [&n.pod, &n.pvc, &n.config, &n.enroll] {
        assert!(
            will_delete.iter().any(|w| w.ends_with(name.as_str())),
            "{name} in {will_delete:?}"
        );
    }
    // Nothing was touched.
    assert!(rig.store.get("d1").unwrap().is_some());
    assert_eq!(rig.cluster.names(ObjectKind::Pod), [n.pod]);
    assert_eq!(rig.cluster.names(ObjectKind::Pvc), [n.pvc]);
}

#[test]
fn a_confirmed_remove_deletes_the_objects_and_the_row() {
    let rig = rig();
    rig.running("d1");
    let answer = rig.owner("d1", remove(true)).unwrap();
    match answer {
        ServerBody::Removed { leftovers } => assert_eq!(leftovers, Vec::<String>::new()),
        _ => panic!("expected Removed"),
    }
    for kind in [ObjectKind::Pod, ObjectKind::Pvc, ObjectKind::Secret] {
        assert_eq!(rig.cluster.names(kind), Vec::<String>::new(), "{kind:?}");
    }
    assert!(rig.store.get("d1").unwrap().is_none());
    // A clean remove adds no leftovers entry: only the request's own.
    assert_eq!(audit_of(&rig, "provision.remove"), ["allowed"]);
}

#[test]
fn a_remove_with_the_cluster_unreachable_drops_the_row_and_audits_the_leftovers() {
    let rig = rig();
    rig.running("d1");
    rig.cluster.set_unreachable(true);
    let answer = rig.owner("d1", remove(true)).unwrap();
    let ServerBody::Removed { leftovers } = answer else {
        panic!("expected Removed");
    };
    assert!(!leftovers.is_empty());
    assert!(rig.store.get("d1").unwrap().is_none());
    let details = audit_of(&rig, "provision.remove");
    assert_eq!(details.len(), 2, "{details:?}");
    assert!(
        details.iter().any(|d| d.starts_with("leftovers:")),
        "{details:?}"
    );
}

#[test]
fn only_the_owner_stops_or_removes() {
    let rig = rig();
    rig.running("d1");
    for role in [Role::Operator, Role::Viewer] {
        for body in [stop(&[]), remove(true)] {
            let refused = rig.request(role, "d1", body).err().unwrap();
            assert_eq!(refused.code, ErrorCode::Forbidden);
        }
    }
    assert_eq!(rig.state("d1"), ProvisionState::Running);
    assert_eq!(rig.cluster.names(ObjectKind::Pod), [names("d1").pod]);
    assert!(!audit_of(&rig, "provision.stop").contains(&"allowed".to_owned()));
    assert!(!audit_of(&rig, "provision.remove").contains(&"allowed".to_owned()));
    assert_eq!(audit_of(&rig, "provision.stop").len(), 2);
}

/// #3141 FR-003: the daemon is asked for its token use before anything of it is deleted.
#[test]
fn a_confirmed_remove_drains_the_daemon_first() {
    let rig = rig();
    rig.running("d1");
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let (cluster, at) = (Arc::clone(&rig.cluster), Arc::clone(&seen));
    rig.probe.on_drain(move |daemon| {
        let pods = cluster.names(ObjectKind::Pod).len();
        at.lock().unwrap().push((daemon.to_owned(), pods));
    });
    rig.owner("d1", remove(false)).unwrap();
    assert_eq!(
        *seen.lock().unwrap(),
        [],
        "nothing is asked before the confirmation"
    );
    rig.owner("d1", remove(true)).unwrap();
    assert_eq!(*seen.lock().unwrap(), [("d1".to_owned(), 1)]);
}

/// #3141 A2: a turn still open hands over nothing, so the sessions end before the drain.
#[test]
fn a_remove_ends_the_sessions_before_it_drains() {
    let rig = rig();
    rig.running("d1");
    rig.probe.set("d1", Some(vec!["s1"]));
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let (ended, drained) = (Arc::clone(&seen), Arc::clone(&seen));
    rig.probe
        .on_end(move |daemon| ended.lock().unwrap().push(format!("end {daemon}")));
    rig.probe
        .on_drain(move |daemon| drained.lock().unwrap().push(format!("drain {daemon}")));
    rig.owner("d1", remove(true)).unwrap();
    assert_eq!(*seen.lock().unwrap(), ["end d1", "drain d1"]);
}
