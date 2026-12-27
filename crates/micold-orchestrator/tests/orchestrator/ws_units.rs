//! #2450 (US1, US2): over `/api/ws` a structured session the orchestrator starts leaves a unit row
//! on its default SQLite store; a terminal, a start beside a live unit and a refused start leave
//! none; the row outlives a restart; and no result or record names the daemon.
// unix-only: the fixtures run a fake CLI.
#![cfg(unix)]

use std::path::Path;
use std::sync::Arc;

use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::UnitStore;
use micold_orchestrator::coordination::units_store::SqlUnitStore;
use micold_orchestrator::platform::store::StoreHandle;
use serde_json::{json, Value};

use crate::history::catalog;
use crate::mcp::init_repo;
use crate::ws_session_control::{change_where, project_and_root};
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
    assert_eq!(unknown["code"], "not_found", "{unknown}");
    assert_eq!(
        unknown["message"], "no project no-such-project",
        "{unknown}"
    );
    let provider = start(&mut ws, 4, &project, &root, json!({"provider":"nope"})).await;
    assert_eq!(provider["reason"], "unknown_provider", "{provider}");
    assert!(rows(api.orchestrator.dir.path()).await.is_empty());
}

/// FR-003: only a structured session is a unit. A provider started as a plain terminal (`structured`
/// false) is not, even though its kind is a provider and not `terminal`.
#[tokio::test(flavor = "multi_thread")]
async fn a_non_structured_provider_start_records_nothing() {
    crate::structured::fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _daemon = api.daemon("d1", catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let created = ws
        .ask(
            json!({"id":2,"type":"create_session","daemon":"d1","project":project,
            "location":root,"kind":claude(),"structured":false}),
        )
        .await;
    assert_eq!(created["type"], "session_created", "{created}");
    assert!(rows(api.orchestrator.dir.path()).await.is_empty());
}

/// US1-5: a refusal by the daemon itself (here a project whose clone failed) reaches the caller
/// with its reason and leaves no row.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_refusal_reaches_the_caller_unchanged_and_records_nothing() {
    let home = tempfile::tempdir().unwrap();
    init_repo(home.path());
    let remote = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let api = Api::start().await;
    let base = format!("file://{}", remote.path().display());
    let clones = root.path().to_path_buf();
    let _daemon = api
        .daemon_with("d1", catalog(home.path(), vec![]), move |state| {
            state.recover_clones(None, Some(&clones));
            state.with_clones(|clones, _| clones.set_base(base));
        })
        .await;
    let mut ws = api.client().await;
    ws.ask(json!({"id":1,"type":"subscribe"})).await;
    let added = ws
        .ask(json!({"id":2,"type":"add_project","daemon":"d1","url":"https://github.com/o/gone"}))
        .await;
    let project = added["project"].as_str().unwrap().to_owned();
    change_where(&mut ws, |c| {
        c["kind"] == "upsert"
            && c["entity"]["type"] == "project"
            && c["entity"]["value"]["clone"]["state"] == "failed"
    })
    .await;
    let location = format!("{project}#");
    let refused = start(&mut ws, 3, &project, &location, claude()).await;
    assert_eq!(refused["reason"], "not_ready", "{refused}");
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

/// US2: no result, no event, no serialized record and no stored project names the daemon. The
/// daemon's id has letters outside hex, so a random UUID in an id cannot hold it by chance.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_the_start_returns_or_stores_names_the_daemon() {
    const DAEMON: &str = "zulu";
    crate::structured::fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _daemon = api.daemon(DAEMON, catalog(dir.path(), vec![])).await;
    let mut ws = api.client().await;
    let (project, root) = project_and_root(&mut ws).await;
    let (created, event) = ws
        .ask_seeing(
            json!({"id":2,"type":"create_session","daemon":DAEMON,"project":project,
            "location":root,"kind":claude(),"structured":true}),
            |c| c["entity"]["type"] == "session",
        )
        .await;
    assert_eq!(created["type"], "session_created", "{created}");
    let seen = |what: &Value| what.to_string().contains(DAEMON);
    assert!(!seen(&created), "{created}");
    // A session's `location_id` is `<daemon>:<project>#<dir>` by design (it predates the unit
    // record); nothing else of the event names the daemon.
    let mut event = event;
    let value = event["entity"]["value"].as_object_mut().unwrap();
    assert!(value
        .remove("location_id")
        .unwrap()
        .to_string()
        .contains(DAEMON));
    assert!(!seen(&event), "{event}");
    let read = rows(api.orchestrator.dir.path()).await;
    // A local project's identity (`local:<daemon>:<path>`) names its daemon by design and predates
    // this record; the record adds no daemon of its own.
    let mut json = serde_json::to_value(&read[0].record).unwrap();
    assert!(json
        .as_object_mut()
        .unwrap()
        .remove("project")
        .unwrap()
        .to_string()
        .contains(DAEMON));
    assert!(
        !seen(&json) && !json.to_string().contains("daemon"),
        "{json}"
    );
}
