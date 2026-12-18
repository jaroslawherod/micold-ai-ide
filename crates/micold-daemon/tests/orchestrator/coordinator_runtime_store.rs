//! #2460 M1 (T005, data-model.md): the coordinator runtime store keeps both tables,
//! `coordinator_runtime` and `coordinator_areas`, on SQLite and on PostgreSQL, and a record reads
//! back after the store is opened again.

use std::sync::Arc;

use micold_core::orchestrator::coordinator_pod::{Placement, PodState};
use micold_core::orchestrator::{CoordinatorStore as _, NewCoordinator, TenantId};
use micold_daemon::orchestrator::db::coordinator_runtime::{
    AreaRow, AreaState, RuntimeRow, SqlCoordinatorRuntimeStore,
};
use micold_daemon::orchestrator::db::coordinators::SqlCoordinatorStore;
use micold_daemon::orchestrator::db::StoreHandle;

use crate::store_support::PostgresDatabase;

/// A coordinator named `name` created in `db`, for the foreign keys: its id.
fn created(db: &Arc<StoreHandle>, name: &str) -> String {
    SqlCoordinatorStore::new(Arc::clone(db), TenantId::default())
        .create(NewCoordinator::new(name, vec![]).unwrap(), "client:owner")
        .unwrap()
        .id
        .to_string()
}

fn store(db: &Arc<StoreHandle>) -> SqlCoordinatorRuntimeStore {
    SqlCoordinatorRuntimeStore::new(Arc::clone(db), TenantId::default())
}

fn running(coordinator: &str) -> RuntimeRow {
    RuntimeRow {
        coordinator: coordinator.to_owned(),
        placement: Placement::None,
        state: PodState::Running,
        cause: None,
        cause_detail: None,
        instance: None,
        attempts: 0,
        series_started_at: 100,
        running_since: Some(101),
        session: Some("s1".into()),
        last_briefing: Some("You are the coordinator \"api\".".into()),
        unlinked_since: None,
        updated_at: 101,
    }
}

fn area(coordinator: &str, daemon: &str, state: AreaState) -> AreaRow {
    AreaRow {
        coordinator: coordinator.to_owned(),
        daemon: daemon.to_owned(),
        state,
        created_at: 102,
    }
}

/// Both tables through one store on `db`, then on `reopen()`'s second handle on the same data.
fn round_trip(db: Arc<StoreHandle>, reopen: impl FnOnce() -> Arc<StoreHandle>) {
    let c1 = created(&db, "api");
    let c2 = created(&db, "web");
    let runtime = store(&db);
    assert_eq!(runtime.get(&c1).unwrap(), None);

    runtime.put(&running(&c1)).unwrap();
    // A second put replaces the row: the state and every optional field as given.
    let failed = RuntimeRow {
        placement: Placement::Dedicated,
        state: PodState::Failed,
        cause: Some("coordinator.pod.not_enrolled".into()),
        cause_detail: Some("the pod did not enrol".into()),
        instance: Some("pd-7".into()),
        attempts: 3,
        running_since: None,
        unlinked_since: Some(150),
        updated_at: 160,
        ..running(&c2)
    };
    runtime.put(&failed).unwrap();
    runtime
        .put(&RuntimeRow {
            state: PodState::Removed,
            session: None,
            updated_at: 170,
            ..running(&c1)
        })
        .unwrap();

    runtime
        .put_area(&area(&c1, "d1", AreaState::Present))
        .unwrap();
    runtime
        .put_area(&area(&c1, "d2", AreaState::Present))
        .unwrap();
    runtime
        .put_area(&area(&c2, "d2", AreaState::Present))
        .unwrap();
    // The same key again replaces the state.
    runtime
        .put_area(&area(&c1, "d2", AreaState::RemovePending))
        .unwrap();
    runtime.delete_area(&c2, "d2").unwrap();
    drop(runtime);
    drop(db);

    let db = reopen();
    let runtime = store(&db);
    assert_eq!(
        runtime.get(&c1).unwrap(),
        Some(RuntimeRow {
            state: PodState::Removed,
            session: None,
            updated_at: 170,
            ..running(&c1)
        })
    );
    assert_eq!(runtime.get(&c2).unwrap(), Some(failed));
    assert_eq!(
        runtime.areas_of(&c1).unwrap(),
        vec![
            area(&c1, "d1", AreaState::Present),
            area(&c1, "d2", AreaState::RemovePending),
        ]
    );
    assert_eq!(runtime.areas_of(&c2).unwrap(), vec![]);
    assert_eq!(
        runtime.pending_on("d2").unwrap(),
        vec![area(&c1, "d2", AreaState::RemovePending)]
    );
    assert_eq!(runtime.pending_on("d1").unwrap(), vec![]);
}

#[test]
fn both_tables_round_trip_on_sqlite_and_survive_a_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_owned();
    round_trip(StoreHandle::open_sqlite(&path).unwrap(), move || {
        StoreHandle::open_sqlite(&path).unwrap()
    });
}

#[test]
#[cfg_attr(not(micold_postgres), ignore = "needs MICOLD_TEST_POSTGRES_URL")]
fn both_tables_round_trip_on_postgres_and_survive_a_reopen() {
    let Some(database) = PostgresDatabase::create() else {
        return;
    };
    round_trip(database.open(), || database.open());
}

/// A runtime row or an area of a coordinator that does not exist is refused: both tables carry a
/// foreign key to `coordinators` (data-model.md).
#[test]
fn rows_of_an_unknown_coordinator_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let db = StoreHandle::open_sqlite(dir.path()).unwrap();
    let runtime = store(&db);
    assert!(runtime.put(&running("ghost")).is_err());
    assert!(runtime
        .put_area(&area("ghost", "d1", AreaState::Present))
        .is_err());
}
