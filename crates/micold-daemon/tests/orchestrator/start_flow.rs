//! The start flow's store (#2778 M2, T026): migration 0022 in both dialects. The service cases
//! (reservations, workspace all or nothing, `CoordinatorCall` authorization, token resolution)
//! follow with `start_flow.rs` (T029).

use std::sync::Arc;

use micold_daemon::orchestrator::db::StoreHandle;

fn exec(handle: &StoreHandle, sql: &'static str) -> Result<(), sqlx::Error> {
    handle
        .block_on(async { sqlx::query(sql).execute(handle.pool()).await.map(|_| ()) })
        .unwrap()
}

fn handles() -> Vec<(&'static str, Arc<StoreHandle>, Box<dyn std::any::Any>)> {
    let dir = tempfile::tempdir().unwrap();
    let mut out: Vec<(&'static str, Arc<StoreHandle>, Box<dyn std::any::Any>)> = vec![(
        "sqlite",
        StoreHandle::open_sqlite(dir.path()).unwrap(),
        Box::new(dir),
    )];
    if let Some(db) = super::store_support::PostgresDatabase::create() {
        let handle = StoreHandle::open_postgres(&db.url, None, 4).unwrap();
        out.push(("postgres", handle, Box::new(db)));
    }
    out
}

#[test]
fn migration_0022_adds_unit_session_and_workspace_reservations_and_warnings_in_both_dialects() {
    for (dialect, handle, _keep) in handles() {
        exec(
            &handle,
            "SELECT session_id, workspace FROM units WHERE 1 = 0",
        )
        .unwrap_or_else(|e| panic!("{dialect}: units columns: {e}"));
        exec(
            &handle,
            "INSERT INTO placement_reservations \
             (tenant_id, id, daemon_id, unit_key, created_at, expires_at) \
             VALUES ('t', 'r1', 'd1', 'c/p/w', 1, 121)",
        )
        .unwrap_or_else(|e| panic!("{dialect}: reservation: {e}"));
        assert!(
            exec(
                &handle,
                "INSERT INTO placement_reservations \
                 (tenant_id, id, daemon_id, unit_key, created_at, expires_at) \
                 VALUES ('t', 'r2', 'd2', 'c/p/w', 1, 121)",
            )
            .is_err(),
            "{dialect}: one open reservation per key"
        );
        exec(
            &handle,
            "INSERT INTO project_settings_warnings (tenant_id, project, key, kind, args, last_seen) \
             VALUES ('t', 'p', 'ignored:web:hooks', 'ignored_item', '{}', 1)",
        )
        .unwrap_or_else(|e| panic!("{dialect}: warning: {e}"));
    }
}
