//! #2450 (US1, US2): over `/api/ws` a structured session the orchestrator starts leaves a unit row
//! on its default SQLite store; a terminal, a start beside a live unit and a refused start leave
//! none; the row outlives a restart; and no result or record names the daemon.
// unix-only: the fixtures run a fake CLI.
#![cfg(unix)]

use std::path::Path;
use std::sync::Arc;

use micold_core::orchestrator::{StoredUnit, TenantId, UnitState, UnitStore};
use micold_daemon::orchestrator::db::units::SqlUnitStore;
use micold_daemon::orchestrator::db::StoreHandle;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::ws_session_control::project_and_root;
use crate::ws_support::{fast, Api, Ws};

fn store(data: &Path) -> SqlUnitStore {
    SqlUnitStore::new(StoreHandle::open_sqlite(data).unwrap(), TenantId::default())
}

/// The rows, read off the runtime's thread (the store blocks).
async fn rows(data: &Path) -> Vec<StoredUnit> {
    let data = data.to_path_buf();
    tokio::task::spawn_blocking(move || store(&data).units().unwrap())
        .await
        .unwrap()
}

async fn start(ws: &mut Ws, id: u64, project: &str, location: &str, kind: Value) -> Value {
    ws.ask(
        json!({"id":id,"type":"create_session","daemon":"d1","project":project,
        "location":location,"kind":kind,"structured":true}),
    )
    .await
}

fn claude() -> Value {
    json!({"provider":"claude_code"})
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_start_records_a_running_unit_keyed_by_the_root() {
    crate::structured::fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let created = start(&mut ws, 2, &project, &root, claude()).await;
    assert_eq!(created["type"], "session_created", "{created}");
    let read = rows(api.orchestrator.dir.path()).await;
    assert_eq!(read.len(), 1, "{read:?}");
    let unit = &read[0];
    assert_eq!(
        (
            unit.record.worktree.as_str(),
            unit.record.attempt,
            unit.record.state,
            unit.record.pr,
            unit.daemon.as_str()
        ),
        (".", 1, UnitState::Running, None, "d1")
    );
    assert_eq!(unit.record.coordinator.as_str(), "implicit");
    // A second structured session beside the live unit is that unit's: no row.
    let beside = start(&mut ws, 3, &project, &root, claude()).await;
    assert_eq!(beside["type"], "session_created", "{beside}");
    assert_eq!(rows(api.orchestrator.dir.path()).await.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ended_unit_makes_room_for_a_second_row() {
    crate::structured::fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    start(&mut ws, 2, &project, &root, claude()).await;
    let data = api.orchestrator.dir.path().to_path_buf();
    let first = rows(&data).await[0].record.id.clone();
    let ended = data.clone();
    tokio::task::spawn_blocking(move || store(&ended).set_state(&first, UnitState::Done).unwrap())
        .await
        .unwrap();
    start(&mut ws, 3, &project, &root, claude()).await;
    let read = rows(&data).await;
    assert_eq!(read.len(), 2, "{read:?}");
    assert_eq!(
        read.iter()
            .filter(|u| u.record.state == UnitState::Running)
            .count(),
        1
    );
    assert!(read.iter().all(|u| u.record.attempt == 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_and_a_refused_start_record_nothing() {
    crate::structured::fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let shell = ws
        .ask(
            json!({"id":2,"type":"create_session","daemon":"d1","project":project,
            "location":root,"kind":"terminal"}),
        )
        .await;
    assert_eq!(shell["type"], "session_created", "{shell}");
    let unknown = start(&mut ws, 3, "no-such-project", "no-such-project#", claude()).await;
    assert_eq!(unknown["type"], "error", "{unknown}");
    let provider = start(&mut ws, 4, &project, &root, json!({"provider":"nope"})).await;
    assert_eq!(provider["reason"], "unknown_provider", "{provider}");
    assert!(rows(api.orchestrator.dir.path()).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_unit_row_survives_an_orchestrator_restart() {
    crate::structured::fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    start(&mut ws, 2, &project, &root, claude()).await;
    drop(ws);
    let data = api.stop().await;
    let restarted = Api::start_tokens_in(Arc::clone(&data), fast(), |_, _| {}).await;
    let read = rows(data.path()).await;
    assert_eq!(read.len(), 1, "{read:?}");
    assert_eq!(read[0].record.state, UnitState::Running);
    drop(restarted);
}

/// US2: no result, no serialized record and no stored project names the daemon.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_the_start_returns_or_stores_names_the_daemon() {
    crate::structured::fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let created = start(&mut ws, 2, &project, &root, claude()).await;
    // The ids are random UUIDs, whose hex can hold "d1": search the other fields only.
    let mut reply = created.clone();
    reply.as_object_mut().unwrap().remove("session");
    assert!(!reply.to_string().contains("d1"), "{created}");
    let read = rows(api.orchestrator.dir.path()).await;
    let unit = &read[0];
    // A local project's identity (`local:<daemon>:<path>`) predates this record and names its
    // daemon by design; the record adds no daemon of its own.
    let mut json = serde_json::to_value(&unit.record).unwrap();
    json.as_object_mut().unwrap().remove("project");
    json.as_object_mut().unwrap().remove("id");
    let json = json.to_string();
    assert!(!json.contains("d1") && !json.contains("daemon"), "{json}");
}
