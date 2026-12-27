//! #2460 M1 (T005, data-model.md): the coordinator runtime store keeps both tables,
//! `coordinator_runtime` and `coordinator_areas`, on SQLite and on PostgreSQL, and a record reads
//! back after the store is opened again.

use std::sync::Arc;

use micold_core::coordination::coordinator::NewCoordinator;
use micold_core::coordination::coordinator_pod::{Placement, PodState};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::CoordinatorStore as _;
use micold_orchestrator::coordination::coordinator_runtime_store::{
    AreaRow, AreaState, BackupInfo, BackupRow, RuntimeRow, SqlCoordinatorRuntimeStore,
    BACKUP_OVER_CAP, BACKUP_RESTORE_FAILED,
};
use micold_orchestrator::coordination::coordinators_store::SqlCoordinatorStore;
use micold_orchestrator::platform::store::StoreHandle;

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

/// #2460 M2 review r1 (A F1, A F2): a conditional put writes only over the state it expects, so a
/// start task's write after a removal, or the second of two restarts, changes nothing.
#[test]
fn a_conditional_put_writes_only_over_the_expected_state() {
    let dir = tempfile::tempdir().unwrap();
    let db = StoreHandle::open_sqlite(dir.path()).unwrap();
    let c1 = created(&db, "api");
    let runtime = store(&db);
    let starting = RuntimeRow {
        placement: Placement::Dedicated,
        state: PodState::Starting,
        ..running(&c1)
    };
    assert!(
        !runtime.put_if(&starting, PodState::Failed).unwrap(),
        "no row yet"
    );
    assert_eq!(runtime.get(&c1).unwrap(), None);

    let failed = RuntimeRow {
        state: PodState::Failed,
        ..starting.clone()
    };
    runtime.put(&failed).unwrap();
    assert!(runtime.put_if(&starting, PodState::Failed).unwrap());
    assert!(
        !runtime.put_if(&starting, PodState::Failed).unwrap(),
        "the second restart loses"
    );
    let removed = RuntimeRow {
        state: PodState::Removed,
        ..starting.clone()
    };
    runtime.put(&removed).unwrap();
    let running = RuntimeRow {
        state: PodState::Running,
        updated_at: 200,
        ..starting
    };
    assert!(!runtime.put_if(&running, PodState::Starting).unwrap());
    assert_eq!(runtime.get(&c1).unwrap(), Some(removed));
}

/// #2460 M3 review r3 (A F1): the boot clear of `unlinked_since` writes that column only, and only
/// over the expected state, so a hook's newer session or briefing written after the boot read stays.
#[test]
fn clearing_unlinked_since_keeps_every_other_field() {
    let dir = tempfile::tempdir().unwrap();
    let db = StoreHandle::open_sqlite(dir.path()).unwrap();
    let c1 = created(&db, "api");
    let runtime = store(&db);
    assert!(
        !runtime
            .clear_unlinked_since(&c1, PodState::Running)
            .unwrap(),
        "no row yet"
    );
    let newer = RuntimeRow {
        placement: Placement::Dedicated,
        session: Some("s2".into()),
        last_briefing: Some("newer".into()),
        unlinked_since: Some(150),
        updated_at: 160,
        ..running(&c1)
    };
    runtime.put(&newer).unwrap();
    assert!(!runtime
        .clear_unlinked_since(&c1, PodState::Starting)
        .unwrap());
    assert_eq!(runtime.get(&c1).unwrap(), Some(newer.clone()));
    assert!(runtime
        .clear_unlinked_since(&c1, PodState::Running)
        .unwrap());
    assert_eq!(
        runtime.get(&c1).unwrap(),
        Some(RuntimeRow {
            unlinked_since: None,
            ..newer
        })
    );
}

/// #2460 M2 review r1 (A F5, B F1): a removed or removing coordinator owns no daemon, so its
/// dedicated daemon is the owner's to stop or remove again.
#[test]
fn a_removed_coordinator_owns_no_daemon() {
    let dir = tempfile::tempdir().unwrap();
    let db = StoreHandle::open_sqlite(dir.path()).unwrap();
    let c1 = created(&db, "api");
    let runtime = store(&db);
    let on_pd = RuntimeRow {
        placement: Placement::Dedicated,
        instance: Some("pd-1".into()),
        ..running(&c1)
    };
    runtime.put(&on_pd).unwrap();
    assert_eq!(runtime.dedicated_on("pd-1").unwrap(), Some(on_pd.clone()));
    for state in [PodState::Removing, PodState::Removed] {
        runtime
            .put(&RuntimeRow {
                state,
                ..on_pd.clone()
            })
            .unwrap();
        assert_eq!(runtime.dedicated_on("pd-1").unwrap(), None, "{state:?}");
    }
}

fn backup(coordinator: &str, head: &str, bundle: &[u8], at: i64) -> BackupRow {
    BackupRow {
        coordinator: coordinator.to_owned(),
        head: head.to_owned(),
        size: bundle.len() as u64,
        bundle: bundle.to_vec(),
        received_at: at,
    }
}

fn info(row: &BackupRow, cause: Option<&str>) -> BackupInfo {
    BackupInfo {
        head: row.head.clone(),
        size: row.size,
        received_at: row.received_at,
        cause: cause.map(str::to_owned),
    }
}

/// #2460 M4 (T037, FR-023): the latest bundle per coordinator, kept only from the daemon of its
/// current dedicated instance; an over-cap notice keeps the bytes and sets the cause, a later
/// bundle clears it; the row reads back after a reopen and goes on delete.
fn backups_round_trip(db: Arc<StoreHandle>, reopen: impl FnOnce() -> Arc<StoreHandle>) {
    let c1 = created(&db, "api");
    let runtime = store(&db);
    runtime
        .put(&RuntimeRow {
            placement: Placement::Dedicated,
            instance: Some("pd-1".into()),
            ..running(&c1)
        })
        .unwrap();
    assert_eq!(runtime.backup_info(&c1).unwrap(), None);

    let first = backup(&c1, "a1", &[0, 1, 2, 255], 200);
    assert!(
        !runtime.put_backup_from("pd-2", &first, 200).unwrap(),
        "another daemon's bundle is dropped"
    );
    assert_eq!(runtime.backup_info(&c1).unwrap(), None);
    assert!(
        !runtime.mark_over_cap_from("pd-1", &c1, 201).unwrap(),
        "a notice alone keeps nothing"
    );
    assert_eq!(runtime.backup_info(&c1).unwrap(), None);

    assert!(runtime.put_backup_from("pd-1", &first, 200).unwrap());
    let second = backup(&c1, "a2", &[9; 64], 210);
    assert!(runtime.put_backup_from("pd-1", &second, 210).unwrap());
    assert_eq!(runtime.backup(&c1).unwrap(), Some(second.clone()));

    assert!(runtime.mark_over_cap_from("pd-1", &c1, 220).unwrap());
    assert!(!runtime.mark_over_cap_from("pd-2", &c1, 221).unwrap());
    assert_eq!(
        runtime.backup_info(&c1).unwrap(),
        Some(info(&second, Some(BACKUP_OVER_CAP))),
        "the bytes kept, out of date"
    );
    assert_eq!(runtime.backup(&c1).unwrap(), Some(second.clone()));
    drop(runtime);
    drop(db);

    let db = reopen();
    let runtime = store(&db);
    assert_eq!(
        runtime.backup_info(&c1).unwrap(),
        Some(info(&second, Some(BACKUP_OVER_CAP)))
    );
    let third = backup(&c1, "a3", &[7; 8], 230);
    assert!(runtime.put_backup_from("pd-1", &third, 230).unwrap());
    assert_eq!(
        runtime.backup_info(&c1).unwrap(),
        Some(info(&third, None)),
        "a later bundle clears the cause"
    );

    // #2460 M5 (FR-024): a failed restore's cause outlives the next bundle and an over-cap
    // notice; only a restore that worked clears it.
    assert!(runtime.set_restore_failed(&c1, true, 240).unwrap());
    let fourth = backup(&c1, "a4", &[4; 8], 250);
    assert!(runtime.put_backup_from("pd-1", &fourth, 250).unwrap());
    assert!(!runtime.mark_over_cap_from("pd-1", &c1, 251).unwrap());
    assert_eq!(
        runtime.backup_info(&c1).unwrap(),
        Some(info(&fourth, Some(BACKUP_RESTORE_FAILED))),
        "the new area's bundle replaces the bytes, the cause stays"
    );
    assert!(runtime.set_restore_failed(&c1, false, 260).unwrap());
    assert_eq!(runtime.backup_info(&c1).unwrap(), Some(info(&fourth, None)));
    assert!(
        !runtime.set_restore_failed(&c1, false, 261).unwrap(),
        "no cause to clear"
    );
    runtime.delete_backup(&c1).unwrap();
    assert!(
        !runtime.set_restore_failed(&c1, true, 270).unwrap(),
        "no row"
    );
    assert_eq!(runtime.backup(&c1).unwrap(), None);
    runtime.delete_backup(&c1).unwrap();
}

#[test]
fn backups_round_trip_on_sqlite_and_survive_a_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_owned();
    backups_round_trip(StoreHandle::open_sqlite(&path).unwrap(), move || {
        StoreHandle::open_sqlite(&path).unwrap()
    });
}

#[test]
#[cfg_attr(not(micold_postgres), ignore = "needs MICOLD_TEST_POSTGRES_URL")]
fn backups_round_trip_on_postgres_and_survive_a_reopen() {
    let Some(database) = PostgresDatabase::create() else {
        return;
    };
    backups_round_trip(database.open(), || database.open());
}

/// #2460 M4 (FR-023): a removing or removed coordinator, or one not on a dedicated pod, keeps no
/// new backup, even from the daemon it names.
#[test]
fn only_a_live_dedicated_coordinator_keeps_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let db = StoreHandle::open_sqlite(dir.path()).unwrap();
    let c1 = created(&db, "api");
    let runtime = store(&db);
    let bundle = backup(&c1, "a1", &[1], 200);
    assert!(
        !runtime.put_backup_from("pd-1", &bundle, 200).unwrap(),
        "no row"
    );
    let on_pd = RuntimeRow {
        placement: Placement::Dedicated,
        instance: Some("pd-1".into()),
        ..running(&c1)
    };
    for row in [
        RuntimeRow {
            placement: Placement::None,
            ..on_pd.clone()
        },
        RuntimeRow {
            state: PodState::Removing,
            ..on_pd.clone()
        },
        RuntimeRow {
            state: PodState::Removed,
            ..on_pd.clone()
        },
    ] {
        runtime.put(&row).unwrap();
        assert!(
            !runtime.put_backup_from("pd-1", &bundle, 200).unwrap(),
            "{row:?}"
        );
    }
    assert_eq!(runtime.backup(&c1).unwrap(), None);
}
