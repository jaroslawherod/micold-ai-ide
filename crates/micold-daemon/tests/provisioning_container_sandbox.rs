//! The container provisioner against a real container runtime (#1957, T024): a daemon added and
//! started through the supervisor links and is online; a start that fails leaves no container,
//! state directory or usable token.
//!
//! The link is reported by the test (the orchestrator's link layer is not under test here): the
//! container's daemon is really started over SSH, the sink is told when it has been.
//!
//! Behind `sandbox-real-runtime` (the default suite needs nothing installed); run by
//! `mise run test-sandbox`, which selects `sandbox_real_*`.

#![cfg(all(feature = "sandbox-real-runtime", unix))]

#[path = "orchestrator/store_support.rs"]
mod store_support;
mod sandbox_real_support;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use micold_core::orchestrator::provisioning::{
    ImageSelection, KindSettings, ProvisionKind, ProvisionState, ResourceLimits,
};
use micold_core::orchestrator::TenantId;
use micold_daemon::orchestrator::db::provisioned::{Desired, ProvisionedRow, SqlProvisionedStore};
use micold_daemon::orchestrator::provisioning::container::{
    ContainerConfig, ContainerProvisioner,
};
use micold_daemon::orchestrator::provisioning::{
    FakeMinter, LinkOutcome, LinkOutcomeSink, Supervisor,
};
use sandbox_real_support::{containers_named, runtime_kind};
use store_support::SqliteBackend;

struct Rig {
    rt: tokio::runtime::Runtime,
    _db: SqliteBackend,
    root: tempfile::TempDir,
    store: Arc<SqlProvisionedStore>,
    minter: Arc<FakeMinter>,
    links: Arc<LinkOutcomeSink>,
    supervisor: Supervisor,
}

fn rig() -> Rig {
    let db = SqliteBackend::new();
    let store = Arc::new(SqlProvisionedStore::new(db.handle(), TenantId::default()));
    let root = tempfile::tempdir().unwrap();
    let provisioner = ContainerProvisioner::detect_kind(
        runtime_kind(),
        ContainerConfig {
            root: root.path().join("provisioning"),
            advertise_url: None,
            host_home: PathBuf::from(std::env::var_os("HOME").expect("HOME")),
        },
    )
    .expect("a container runtime answers");
    let minter = FakeMinter::new();
    let links = Arc::new(LinkOutcomeSink::new());
    let supervisor = Supervisor::new(
        Arc::clone(&store),
        vec![Arc::new(provisioner)],
        minter.clone(),
        Arc::clone(&links),
        Arc::new(|| 1_000),
    );
    Rig {
        rt: tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap(),
        _db: db,
        root,
        store,
        minter,
        links,
        supervisor,
    }
}

impl Rig {
    fn add(&self, id: &str, image: ImageSelection) {
        self.store
            .insert(&ProvisionedRow {
                id: id.to_owned(),
                name: format!("daemon {id}"),
                kind: ProvisionKind::Container,
                settings: KindSettings::Container {
                    image,
                    limits: ResourceLimits::default(),
                    ai_clis: Vec::new(),
                    credential_shares: Vec::new(),
                },
                desired: Desired::Stopped,
                state: ProvisionState::Stopped,
                attempt: 0,
                failure: None,
                target_ref: None,
                created_by: "owner".to_owned(),
                created_at: 10,
                updated_at: 10,
            })
            .unwrap();
    }

    fn state(&self, id: &str) -> ProvisionState {
        self.store.get(id).unwrap().unwrap().state
    }

    fn container(id: &str) -> String {
        format!("micold-prov-{id}")
    }
}

#[test]
fn sandbox_real_provisioned_container_links_and_is_online() {
    let rig = rig();
    let id = "prov-ok";
    rig.add(id, ImageSelection::Basic);
    rig.rt.block_on(async {
        rig.supervisor.start(id).await.unwrap();
        // The daemon is started over SSH; report its link once the start waits for it.
        let links = Arc::clone(&rig.links);
        let reporter = tokio::spawn(async move {
            for _ in 0..600 {
                if links.report("prov-ok", LinkOutcome::Accepted) {
                    return true;
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            false
        });
        rig.supervisor.idle(id).await;
        assert!(reporter.await.unwrap(), "the start waited for the link");
    });
    assert_eq!(rig.state(id), ProvisionState::Running);
    assert_eq!(containers_named(&Rig::container(id)), 1);
    assert!(rig.minter.revoked().is_empty(), "the token was used");
    // Leave nothing behind.
    let _ = std::process::Command::new(runtime_kind().program())
        .args(["rm", "-f", &Rig::container(id)])
        .output();
}

#[test]
fn sandbox_real_failed_container_start_leaves_nothing() {
    let rig = rig();
    let id = "prov-bad";
    rig.add(
        id,
        ImageSelection::Reference {
            reference: "localhost/micold-no-such-image:none".to_owned(),
        },
    );
    rig.rt.block_on(async {
        rig.supervisor.start(id).await.unwrap();
        rig.supervisor.idle(id).await;
    });
    assert!(
        matches!(rig.state(id), ProvisionState::Failed { .. }),
        "{:?}",
        rig.state(id)
    );
    assert_eq!(containers_named(&Rig::container(id)), 0);
    assert!(!rig.root.path().join("provisioning").join(id).exists());
    assert!(rig.minter.revoked().contains(&id.to_owned()));
}
