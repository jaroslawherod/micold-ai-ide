//! Editing a provisioned daemon through the service (#1957, T036): allowed only while it is
//! stopped or failed, owner only, settings validated, one audit entry per request.

#[path = "orchestrator/store_support.rs"]
mod store_support;

use std::sync::Arc;
use std::time::Duration;

use micold_core::access::audit::AuditStore;
use micold_core::access::audit::MemoryAuditStore;
use micold_core::access::auth::Role;
use micold_core::fleet::provisioning::{
    KindSettings, KubernetesSettings, ProvisionState, StateKind,
};
use micold_core::fleet::record::TenantId;
use micold_core::platform::client_api::messages::{ErrorCode, RequestBody, ServerBody};
use micold_orchestrator::fleet::provisioned_store::SqlProvisionedStore;
use micold_orchestrator::fleet::provisioning::fake_cluster::FakeCluster;
use micold_orchestrator::fleet::provisioning::pod::{PodConfig, PodProvisioner, StepBounds};
use micold_orchestrator::fleet::provisioning::{
    Availability, FakeMinter, LinkOutcomeSink, Provisioner, ProvisioningService,
};
use store_support::SqliteBackend;

struct Rig {
    rt: tokio::runtime::Runtime,
    _db: SqliteBackend,
    store: Arc<SqlProvisionedStore>,
    cluster: Arc<FakeCluster>,
    audit: Arc<MemoryAuditStore>,
    service: ProvisioningService,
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
        link: Duration::from_millis(100),
        grace: Duration::ZERO,
        poll: Duration::from_millis(5),
    };
    let provisioner: Arc<dyn Provisioner> = PodProvisioner::new(cluster.clone(), config);
    let service = ProvisioningService::new(
        Arc::clone(&store),
        vec![provisioner],
        FakeMinter::new(),
        Arc::new(LinkOutcomeSink::new()),
        Arc::clone(&audit) as Arc<dyn AuditStore>,
        Arc::new(|| 1_000),
    );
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
        service,
    }
}

fn settings(image: &str) -> KindSettings {
    KindSettings::Kubernetes(KubernetesSettings {
        image: image.to_owned(),
        storage_size: "10Gi".to_owned(),
        storage_class: None,
        cpu_milli: 1000,
        cpu_limit_milli: None,
        memory_bytes: 1 << 30,
        memory_limit_bytes: None,
        allowed_secrets: Vec::new(),
        project_repo: None,
    })
}

impl Rig {
    fn ask(
        &self,
        role: Role,
        body: RequestBody,
    ) -> Result<ServerBody, micold_orchestrator::fleet::directory::ApiError> {
        self.rt.block_on(self.service.handle(role, "owner", body))
    }

    /// A stopped daemon added by the owner.
    fn added(&self, name: &str) -> String {
        match self
            .ask(
                Role::Owner,
                RequestBody::AddProvisionedDaemon {
                    name: name.to_owned(),
                    settings: settings("registry.example/daemon:1"),
                },
            )
            .unwrap()
        {
            ServerBody::ProvisionedDaemon { row } => row.id,
            other => panic!("{other:?}"),
        }
    }

    fn edit(&self, role: Role, id: &str, image: &str) -> Result<ServerBody, ApiRefusal> {
        self.ask(
            role,
            RequestBody::EditProvisionedDaemon {
                daemon: id.to_owned(),
                settings: settings(image),
            },
        )
        .map_err(|e| ApiRefusal(e.code, e.reason.unwrap_or_default()))
    }

    fn image(&self, id: &str) -> String {
        match self.store.get(id).unwrap().unwrap().settings {
            KindSettings::Kubernetes(pod) => pod.image,
        }
    }

    fn edit_entries(&self) -> Vec<(String, String)> {
        self.audit
            .recent(100, None)
            .unwrap()
            .into_iter()
            .filter(|e| e.action == "provision.edit")
            .map(|e| (e.target, e.detail))
            .collect()
    }
}

#[derive(Debug, PartialEq)]
struct ApiRefusal(ErrorCode, String);

fn refusal(reply: Result<ServerBody, ApiRefusal>) -> ApiRefusal {
    reply.expect_err("the edit is refused")
}

#[test]
fn the_owner_edits_a_stopped_daemon_and_the_new_settings_are_stored_and_audited() {
    let rig = rig();
    let id = rig.added("box");
    let reply = rig.edit(Role::Owner, &id, "registry.example/daemon:2");
    assert!(
        matches!(reply, Ok(ServerBody::ProvisionedDaemon { .. })),
        "{reply:?}"
    );
    assert_eq!(rig.image(&id), "registry.example/daemon:2");
    assert_eq!(rig.edit_entries(), [(id, "allowed".to_owned())]);
}

#[test]
fn a_failed_daemon_can_be_edited_and_stays_failed() {
    let rig = rig();
    let id = rig.added("box");
    rig.rt.block_on(async {
        rig.service
            .handle(
                Role::Owner,
                "owner",
                RequestBody::StartProvisionedDaemon { daemon: id.clone() },
            )
            .await
            .unwrap();
        rig.service.supervisor().idle(&id).await;
    });
    let state = rig.store.get(&id).unwrap().unwrap().state;
    assert_eq!(state.kind(), StateKind::Failed, "{state:?}");
    assert!(matches!(
        rig.edit(Role::Owner, &id, "registry.example/fixed:1"),
        Ok(ServerBody::ProvisionedDaemon { .. })
    ));
    assert_eq!(rig.image(&id), "registry.example/fixed:1");
    assert_eq!(
        rig.store.get(&id).unwrap().unwrap().state.kind(),
        StateKind::Failed
    );
}

#[test]
fn an_edit_while_the_daemon_is_starting_is_refused_and_changes_nothing() {
    let rig = rig();
    let id = rig.added("box");
    rig.cluster.set_delay(Duration::from_millis(200));
    rig.ask(
        Role::Owner,
        RequestBody::StartProvisionedDaemon { daemon: id.clone() },
    )
    .unwrap();
    assert!(matches!(
        rig.store.get(&id).unwrap().unwrap().state,
        ProvisionState::Starting { .. }
    ));
    assert_eq!(
        refusal(rig.edit(Role::Owner, &id, "registry.example/daemon:2")),
        ApiRefusal(ErrorCode::Refused, "not_stopped".to_owned())
    );
    assert_eq!(rig.image(&id), "registry.example/daemon:1");
    rig.service.supervisor().cancel(&id);
    rig.rt.block_on(rig.service.supervisor().idle(&id));
}

#[test]
fn a_running_or_mismatched_daemon_is_not_edited() {
    let rig = rig();
    let id = rig.added("box");
    for state in [
        ProvisionState::Running,
        ProvisionState::VersionMismatch {
            daemon_version: "0.0.1".to_owned(),
            supported: vec!["1.0.0".to_owned()],
        },
    ] {
        rig.store.set_state(&id, &state, None, 20).unwrap();
        assert_eq!(
            refusal(rig.edit(Role::Owner, &id, "registry.example/daemon:2")),
            ApiRefusal(ErrorCode::Refused, "not_stopped".to_owned()),
            "{state:?}"
        );
    }
    assert_eq!(rig.image(&id), "registry.example/daemon:1");
}

#[test]
fn a_non_owner_cannot_edit_and_the_refusal_is_audited() {
    let rig = rig();
    let id = rig.added("box");
    assert_eq!(
        refusal(rig.edit(Role::Operator, &id, "registry.example/daemon:2")),
        ApiRefusal(ErrorCode::Forbidden, String::new())
    );
    assert_eq!(rig.image(&id), "registry.example/daemon:1");
    assert_eq!(rig.edit_entries(), [(id, "not_permitted".to_owned())]);
}

#[test]
fn edited_settings_are_validated_and_an_invalid_edit_stores_nothing() {
    let rig = rig();
    let id = rig.added("box");
    let reply = rig.edit(Role::Owner, &id, "   ");
    match reply {
        Ok(ServerBody::InvalidSettings { fields }) => {
            assert_eq!(fields[0].field, "image", "{fields:?}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(rig.image(&id), "registry.example/daemon:1");
}

#[test]
fn editing_an_unknown_daemon_is_refused() {
    let rig = rig();
    assert_eq!(
        refusal(rig.edit(Role::Owner, "nope", "registry.example/daemon:2")),
        ApiRefusal(ErrorCode::Refused, "unknown_daemon".to_owned())
    );
}
