//! FR-023, SC-005 (#1957, T019): after a provisioned daemon's token and credential were used,
//! nothing the orchestrator keeps or says holds them: not the rows, the attempts, the audit trail
//! or the captured log lines.

#[path = "orchestrator/store_support.rs"]
mod store_support;

use std::io::Write;
use std::sync::{Arc, Mutex};

use micold_core::access::audit::{AuditStore as _, MemoryAuditStore};
use micold_core::access::auth::Role;
use micold_core::fleet::provisioning::{
    FailureCause, KindSettings, KubernetesSettings, ProvisionFailure, ProvisionKind,
    ProvisionState, Step,
};
use micold_core::fleet::record::TenantId;
use micold_orchestrator::fleet::provisioned_store::{
    Desired, MadeFor, ProvisionedRow, SqlProvisionedStore,
};
use micold_orchestrator::fleet::provisioning::audit::{authorize_request, ProvisionAction};
use micold_orchestrator::fleet::provisioning::{
    Behavior, FakeMinter, FakeProvisioner, LinkOutcomeSink, Supervisor,
};
use store_support::SqliteBackend;

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Captured {
    type Writer = Self;

    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

const KEY_BODY: &str = "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW";
const TOKEN: &str = "mce_0123456789abcdef0123456789abcdef";
const BEARER: &str = "Authorization: Bearer abcdef0123456789abcdef";
const CREDENTIAL: &str = "ghp_0123456789abcdefghijklmnopqrstuvwxyz";

fn settings() -> KindSettings {
    KindSettings::Kubernetes(KubernetesSettings {
        image: "registry.example/daemon:1".to_owned(),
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

fn assert_clean(what: &str, text: &str) {
    for secret in [KEY_BODY, TOKEN, CREDENTIAL, "abcdef0123456789abcdef"] {
        assert!(!text.contains(secret), "{what} holds {secret}: {text}");
    }
    assert!(!text.contains("PRIVATE KEY"), "{what} holds a private key");
}

#[test]
fn nothing_the_orchestrator_keeps_or_says_holds_a_secret() {
    let logs = Captured::default();
    tracing::subscriber::set_global_default(
        tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .with_writer(logs.clone())
            .finish(),
    )
    .unwrap();
    let db = SqliteBackend::new();
    let store = Arc::new(SqlProvisionedStore::new(db.handle(), TenantId::default()));
    let audit = MemoryAuditStore::new(TenantId::default());
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let supervisor = Supervisor::new(
        Arc::clone(&store),
        vec![fake.clone()],
        FakeMinter::new(),
        Arc::new(LinkOutcomeSink::new()),
        Arc::new(|| 1_000),
    );
    let pem = format!(
        "-----BEGIN OPENSSH PRIVATE KEY-----\n{KEY_BODY}\n-----END OPENSSH PRIVATE KEY-----\n"
    );

    store
        .insert(&ProvisionedRow {
            made_for: MadeFor::Owner,
            id: "d1".into(),
            name: "box".into(),
            kind: ProvisionKind::Kubernetes,
            settings: settings(),
            desired: Desired::Stopped,
            state: ProvisionState::Stopped,
            attempt: 0,
            failure: None,
            target_ref: None,
            created_by: "owner".into(),
            created_at: 1,
            updated_at: 1,
        })
        .unwrap();
    // A start whose failing tool output carries every kind of secret.
    fake.default_behavior(Behavior::Fail(
        ProvisionFailure::new(Step::CreatePod, FailureCause::CloneFailed)
            .with_output(format!("{pem}\n{BEARER}\npassword={CREDENTIAL}\n{TOKEN}")),
    ));
    authorize_request(
        &audit,
        Role::Owner,
        "owner",
        ProvisionAction::Start,
        "d1",
        1,
    )
    .unwrap();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        supervisor.start("d1").await.unwrap();
        supervisor.idle("d1").await;
    });

    let mut seen = vec![
        format!("{:?}", store.list().unwrap()),
        format!("{:?}", store.attempts("d1").unwrap()),
        format!("{:?}", audit.recent(100, None).unwrap()),
    ];
    let log = String::from_utf8_lossy(&logs.0.lock().unwrap()).into_owned();
    assert!(
        log.contains("provisioning: start failed"),
        "real log lines: {log}"
    );
    seen.push(log);
    for (index, text) in seen.iter().enumerate() {
        assert_clean(&format!("output {index}"), text);
    }
    assert!(seen[0].contains("clone_failed"));
}
