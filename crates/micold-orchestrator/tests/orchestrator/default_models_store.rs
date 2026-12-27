//! #2992 T005 (FR-001): the two default models as the store keeps them, on SQLite and on PostgreSQL.

use std::sync::Arc;

use micold_core::coordination::coordinator::{DefaultModels, SessionPicks};
use micold_core::fleet::record::TenantId;
use micold_core::platform::client_api::messages::DefaultModelRole::{Coordinator, Worker};
use micold_core::sessions::structured::model::ModelChoice;
use micold_orchestrator::coordination::default_models_store::SqlDefaultModelsStore;
use micold_orchestrator::platform::store::StoreHandle;

use crate::store_support::dialect_handles;

fn model(name: &str) -> ModelChoice {
    SessionPicks::stored(Some(name.to_owned()), None).model
}

fn pair(coordinator: Option<&str>, worker: Option<&str>) -> DefaultModels {
    DefaultModels::stored(coordinator.map(str::to_owned), worker.map(str::to_owned))
}

fn store(db: &Arc<StoreHandle>, tenant: &str) -> SqlDefaultModelsStore {
    SqlDefaultModelsStore::new(Arc::clone(db), TenantId::new(Some(tenant)))
}

fn exec(db: &StoreHandle, sql: &'static str) {
    db.block_on(async { sqlx::query(sql).execute(db.pool()).await.map(|_| ()) })
        .unwrap()
        .unwrap();
}

#[test]
fn default_models_without_a_row_or_with_null_read_as_default() {
    for (dialect, db, _keep) in dialect_handles() {
        let store = store(&db, "default");
        assert_eq!(store.read().unwrap(), DefaultModels::default(), "{dialect}");
        exec(
            &db,
            "INSERT INTO default_models (tenant_id, role, model) VALUES \
             ('default','coordinator',NULL), ('default','worker','a b')",
        );
        assert_eq!(store.read().unwrap(), DefaultModels::default(), "{dialect}");
    }
}

#[test]
fn default_models_are_set_one_role_at_a_time_and_survive_a_reopen() {
    for (dialect, db, _keep) in dialect_handles() {
        let (first, again) = (store(&db, "default"), store(&db, "default"));
        let made = first.set(Coordinator, model("opus")).unwrap();
        assert_eq!(made, (ModelChoice::Default, model("opus")), "{dialect}");
        assert_eq!(again.read().unwrap(), pair(Some("opus"), None), "{dialect}");
        first.set(Worker, model("haiku")).unwrap();
        let both = pair(Some("opus"), Some("haiku"));
        assert_eq!(again.read().unwrap(), both, "{dialect}");
        let changed = again.set(Worker, ModelChoice::Default).unwrap();
        assert_eq!(changed, (model("haiku"), ModelChoice::Default), "{dialect}");
        assert_eq!(first.read().unwrap(), pair(Some("opus"), None), "{dialect}");
    }
    let dir = tempfile::tempdir().unwrap();
    let open = || StoreHandle::open_sqlite(dir.path()).unwrap();
    store(&open(), "default")
        .set(Worker, model("haiku"))
        .unwrap();
    let reopened = store(&open(), "default").read().unwrap();
    assert_eq!(reopened, pair(None, Some("haiku")));
}

#[test]
fn default_models_of_two_tenants_are_apart() {
    for (dialect, db, _keep) in dialect_handles() {
        let (one, two) = (store(&db, "default"), store(&db, "other"));
        one.set(Worker, model("haiku")).unwrap();
        assert_eq!(two.read().unwrap(), DefaultModels::default(), "{dialect}");
        two.set(Worker, model("opus")).unwrap();
        assert_eq!(one.read().unwrap(), pair(None, Some("haiku")), "{dialect}");
    }
}
