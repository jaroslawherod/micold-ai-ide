//! The provisioned daemon store round trip on SQLite and PostgreSQL (#1957, T013): rows keyed by
//! tenant, a name unique per tenant that names the existing daemon, the compare-and-set on
//! `attempt`, and only the latest 5 attempts kept.

#[path = "orchestrator/store_support.rs"]
mod store_support;

use std::sync::Arc;

use micold_core::fleet::provisioning::{
    FailureRecord, KindSettings, KubernetesSettings, ProvisionKind, ProvisionState,
};
use micold_core::fleet::record::TenantId;
use micold_orchestrator::fleet::provisioned_store::{
    AttemptRow, Desired, Insert, MadeFor, ProvisionedRow, SqlProvisionedStore, ATTEMPTS_KEPT,
};
use micold_orchestrator::platform::store::StoreHandle;
use store_support::{PostgresDatabase, SqliteBackend};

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

fn row(id: &str, name: &str) -> ProvisionedRow {
    ProvisionedRow {
        made_for: MadeFor::Owner,
        id: id.to_owned(),
        name: name.to_owned(),
        kind: ProvisionKind::Kubernetes,
        settings: settings(),
        desired: Desired::Stopped,
        state: ProvisionState::Stopped,
        attempt: 0,
        failure: None,
        target_ref: None,
        created_by: "owner".to_owned(),
        created_at: 100,
        updated_at: 100,
    }
}

fn attempt(n: u64) -> AttemptRow {
    AttemptRow {
        attempt: n,
        started_at: 1000 + n,
        finished_at: None,
        steps: "[]".to_owned(),
        output_tail: format!("line {n}"),
        created_resources: "{}".to_owned(),
        outcome: "running".to_owned(),
    }
}

fn store(db: &Arc<StoreHandle>, tenant: &str) -> SqlProvisionedStore {
    SqlProvisionedStore::new(Arc::clone(db), TenantId::new(Some(tenant)))
}

/// #3064: only a daemon with a row that is asked to run may come back after its certificate expired.
#[test]
fn only_a_provisioned_daemon_that_is_to_run_may_come_back() {
    let backend = SqliteBackend::new();
    let rows = Arc::new(store(&backend.handle(), "acme"));
    let returning = micold_orchestrator::platform::runtime::returning(&rows);
    assert_eq!(rows.insert(&row("d1", "one")).unwrap(), Insert::Inserted);
    assert!(!returning("d1"), "it is asked to stop");
    assert!(rows.set_desired("d1", Desired::Running, 300).unwrap());
    assert!(returning("d1"));
    assert!(!returning("d2"), "it is not one of ours");
}

fn cases(db: Arc<StoreHandle>) {
    let acme = store(&db, "acme");
    let other = store(&db, "other");

    // Round trip, with every field.
    let mut first = row("d1", "build box");
    first.target_ref = Some("pod-1".to_owned());
    assert_eq!(acme.insert(&first).unwrap(), Insert::Inserted);
    assert_eq!(acme.get("d1").unwrap(), Some(first.clone()));
    assert_eq!(acme.list().unwrap(), vec![first.clone()]);

    // A name is unique per tenant and the refusal names the existing daemon; another tenant may use it.
    assert_eq!(
        acme.insert(&row("d2", "build box")).unwrap(),
        Insert::NameTaken {
            existing_id: "d1".to_owned()
        }
    );
    assert_eq!(acme.get("d2").unwrap(), None);
    assert_eq!(
        other.insert(&row("d2", "build box")).unwrap(),
        Insert::Inserted
    );
    assert_eq!(acme.list().unwrap().len(), 1);
    assert_eq!(other.get("d1").unwrap(), None);

    // The state and its failure are stored and read back.
    let failure = FailureRecord {
        step: micold_core::fleet::provisioning::Step::AwaitLink,
        cause: "boom".to_owned(),
        reason: "it broke".to_owned(),
        elapsed_ms: 12,
    };
    let failed = ProvisionState::Failed {
        failure: failure.clone(),
    };
    assert!(acme.set_state("d1", &failed, Some(&failure), 200).unwrap());
    let read = acme.get("d1").unwrap().unwrap();
    assert_eq!(
        (read.state, read.failure, read.updated_at),
        (failed, Some(failure), 200)
    );
    assert!(!acme
        .set_state("nope", &ProvisionState::Running, None, 1)
        .unwrap());

    // Desired and target are set on their own.
    assert!(acme.set_desired("d1", Desired::Running, 300).unwrap());
    assert!(acme.set_target_ref("d1", Some("pod-2"), 301).unwrap());
    let read = acme.get("d1").unwrap().unwrap();
    assert_eq!(
        (read.desired, read.target_ref.as_deref()),
        (Desired::Running, Some("pod-2"))
    );

    // The settings of the next start, in its own tenant only.
    let KindSettings::Kubernetes(mut later) = settings();
    later.image = "registry.example/daemon:2".to_owned();
    let later = KindSettings::Kubernetes(later);
    assert!(acme.set_settings("d1", &later, 302).unwrap());
    let read = acme.get("d1").unwrap().unwrap();
    assert_eq!((read.settings, read.updated_at), (later.clone(), 302));
    assert!(!other.set_settings("d1", &later, 303).unwrap());

    // The compare-and-set on `attempt`: one of two claims of the same attempt wins.
    assert_eq!(acme.claim_attempt("d1", 0, 400).unwrap(), Some(1));
    assert_eq!(acme.claim_attempt("d1", 0, 401).unwrap(), None);
    assert_eq!(acme.claim_attempt("d1", 1, 402).unwrap(), Some(2));
    assert_eq!(acme.get("d1").unwrap().unwrap().attempt, 2);

    // Only the latest attempts are kept, newest first; saving again updates in place.
    for n in 1..=8 {
        acme.save_attempt("d1", &attempt(n)).unwrap();
    }
    let mut done = attempt(8);
    done.finished_at = Some(2000);
    done.outcome = "ok".to_owned();
    done.created_resources = r#"{"created_pod":"pod-2"}"#.to_owned();
    acme.save_attempt("d1", &done).unwrap();
    let kept = acme.attempts("d1").unwrap();
    assert_eq!(ATTEMPTS_KEPT, 5);
    assert_eq!(
        kept.iter().map(|a| a.attempt).collect::<Vec<_>>(),
        vec![8, 7, 6, 5, 4]
    );
    assert_eq!(kept[0], done);
    assert!(other.attempts("d1").unwrap().is_empty());

    // Remove deletes the row and its attempts, in its own tenant only.
    assert!(!other.delete("d1").unwrap());
    assert!(acme.delete("d1").unwrap());
    assert_eq!(acme.get("d1").unwrap(), None);
    assert!(acme.attempts("d1").unwrap().is_empty());
    assert!(!acme.delete("d1").unwrap());
    assert_eq!(other.list().unwrap().len(), 1);
}

#[test]
fn the_sqlite_store_round_trips() {
    let backend = SqliteBackend::new();
    cases(backend.handle());
}

#[test]
fn the_sqlite_store_keeps_its_rows_over_a_restart() {
    let mut backend = SqliteBackend::new();
    let acme = store(&backend.handle(), "acme");
    acme.insert(&row("d1", "kept")).unwrap();
    drop(acme);
    store_support::Backend::reopen(&mut backend);
    assert_eq!(
        store(&backend.handle(), "acme")
            .get("d1")
            .unwrap()
            .unwrap()
            .name,
        "kept"
    );
}

#[test]
#[cfg_attr(not(micold_postgres), ignore = "needs MICOLD_TEST_POSTGRES_URL")]
fn the_postgres_store_round_trips() {
    // Created and dropped outside the store's runtime: both run their own.
    let Some(database) = PostgresDatabase::create() else {
        return;
    };
    cases(database.open());
}

/// #2689 (FR-006): the listener endpoint's lookup over the real rows: only a Starting row may
/// have a token minted; a stopped row, an unknown id and an invalid id are unknown.
#[test]
fn the_listener_lookup_reads_the_provisioned_rows() {
    use micold_core::fleet::provisioning::Step;
    use micold_orchestrator::fleet::listener_api::{DaemonLookup, DaemonStanding, StoreLookup};

    let backend = SqliteBackend::new();
    let rows = Arc::new(store(&backend.handle(), "acme"));
    let mut starting = row("d1", "one");
    starting.state = ProvisionState::Starting {
        step: Step::CreatePod,
        since: 100,
        waiting: None,
    };
    rows.insert(&starting).unwrap();
    rows.insert(&row("d2", "two")).unwrap();
    // The SQLite handle runs its own runtime: build it before entering another.
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async move {
        let rig = crate::provisioning_minter::enroll_rig::rig().await;
        let lookup = StoreLookup::new(rows, Arc::clone(&rig.service));
        assert_eq!(lookup.standing("d1").await, DaemonStanding::Starting);
        assert_eq!(lookup.standing("d2").await, DaemonStanding::Unknown);
        assert_eq!(lookup.standing("d3").await, DaemonStanding::Unknown);
        assert_eq!(
            lookup.standing("not a valid id!").await,
            DaemonStanding::Unknown
        );
    });
}

/// #2806: a daemon whose volume was replaced is recorded failed, so its owner replaces it.
#[test]
fn a_replaced_volume_marks_the_row_failed() {
    use micold_core::fleet::provisioning::ProvisionState;
    use micold_orchestrator::fleet::listener_api::{DaemonLookup, StoreLookup};

    let backend = SqliteBackend::new();
    let rows = Arc::new(store(&backend.handle(), "acme"));
    rows.insert(&row("d1", "one")).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let again = Arc::clone(&rows);
    runtime.block_on(async move {
        let rig = crate::provisioning_minter::enroll_rig::rig().await;
        let lookup = StoreLookup::new(again, Arc::clone(&rig.service));
        lookup.volume_replaced("d1").await;
        // An id with no row is left alone.
        lookup.volume_replaced("nobody").await;
    });
    let state = rows.get("d1").unwrap().unwrap().state;
    assert!(
        matches!(&state, ProvisionState::Failed { failure } if failure.cause == "volume_replaced"),
        "{state:?}"
    );
    assert!(rows.get("nobody").unwrap().is_none());
}
