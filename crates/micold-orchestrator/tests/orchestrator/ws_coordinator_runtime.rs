//! #2460 M1 (T011, US5, FR-017, FR-020, FR-021, SC-006): over `/api/ws` an owner starts a created
//! coordinator's session in its state area on a chosen daemon, reads its runtime and removes it.
//! The orchestrator refuses the implicit coordinator, a removed one, one with a dedicated pod and a
//! daemon that is offline or too old; a removal reaches an offline daemon when it links again.
// unix-only: the fixtures run `git` and a fake CLI.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use micold_core::coordination::briefing::NO_PROJECTS;
use micold_core::coordination::coordinator_pod::{Placement, PodState};
use micold_core::coordination::message::{MessageKind, MessageStore, NewMessage, Outcome};
use micold_core::coordination::unit::{CoordinatorId, NewUnit, UnitState};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::UnitStore;
use micold_core::sessions::session::SessionId;
use micold_daemon::coordination::state_area::StateArea;
use micold_daemon::platform::state::DaemonState;
use micold_orchestrator::coordination::coordinator_runtime_store::{
    AreaRow, AreaState, RuntimeRow, SqlCoordinatorRuntimeStore,
};
use micold_orchestrator::coordination::messages_store::SqlMessageStore;
use micold_orchestrator::coordination::units_store::SqlUnitStore;
use micold_orchestrator::platform::store::StoreHandle;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::history::catalog;
use crate::linked_daemon::Daemon as LinkedDaemon;
use crate::support::offline_after_drop;
use crate::ws_coordinators::register;
use crate::ws_support::{fast, Api, Ws};

const A: &str = "remote:github.com/acme/a";

pub(crate) fn runtime_store(data: &Path) -> SqlCoordinatorRuntimeStore {
    SqlCoordinatorRuntimeStore::new(StoreHandle::open_sqlite(data).unwrap(), TenantId::default())
}

/// The coordinator's area rows in the orchestrator's store, off the runtime's thread.
async fn areas(data: &Path, coordinator: &str) -> Vec<AreaRow> {
    let (data, coordinator) = (data.to_path_buf(), coordinator.to_owned());
    tokio::task::spawn_blocking(move || runtime_store(&data).areas_of(&coordinator).unwrap())
        .await
        .unwrap()
}

/// An orchestrator with daemon `d1` linked, its data directory (where state areas go) returned.
async fn stack() -> (Api, LinkedDaemon, PathBuf, tempfile::TempDir) {
    crate::structured::fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("daemon-data");
    std::fs::create_dir_all(&data).unwrap();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let at = data.clone();
    let daemon = api
        .daemon_with("d1", catalog(dir.path(), vec![]), move |s| {
            s.set_pasted_data_dir(at)
        })
        .await;
    (api, daemon, data, dir)
}

pub(crate) async fn create(ws: &mut Ws, id: u64, name: &str, projects: &[&str]) -> String {
    let made = ws
        .ask(json!({"id":id,"type":"create_coordinator","name":name,"projects":projects}))
        .await;
    assert_eq!(made["type"], "coordinator", "{made}");
    made["coordinator"]["id"].as_str().unwrap().to_owned()
}

pub(crate) async fn start(ws: &mut Ws, id: u64, coordinator: &str, daemon: &str) -> Value {
    ws.ask(
        json!({"id":id,"type":"start_coordinator_session","coordinator":coordinator,
        "daemon":daemon}),
    )
    .await
}

async fn remove(ws: &mut Ws, id: u64, coordinator: &str) -> Value {
    ws.ask(json!({"id":id,"type":"remove_coordinator","coordinator":coordinator}))
        .await
}

async fn runtime(ws: &mut Ws, id: u64, coordinator: &str) -> Value {
    let got = ws
        .ask(json!({"id":id,"type":"get_coordinator_runtime","coordinator":coordinator}))
        .await;
    assert_eq!(got["type"], "coordinator_runtime", "{got}");
    got["runtime"].clone()
}

fn refused(reply: &Value, reason: &str) {
    assert_eq!(reply["type"], "error", "{reply}");
    assert_eq!(reply["reason"], reason, "{reply}");
}

pub(crate) fn area_of(data: &Path, coordinator: &str) -> StateArea {
    StateArea::at(data, coordinator).unwrap()
}

/// US5.1, US5.5, FR-011 first start, FR-017, SC-006: the session runs in the area with the layout,
/// briefed that it has no projects; the answer and the stored runtime name no daemon.
#[tokio::test(flavor = "multi_thread")]
async fn a_started_session_runs_in_its_state_area_briefed_with_no_projects() {
    let (api, _d1, data, _dir) = stack().await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "release", &[]).await;

    let started = start(&mut ws, 2, &c1, "d1").await;
    assert_eq!(started["type"], "coordinator_runtime", "{started}");
    let view = &started["runtime"];
    assert_eq!(
        (
            &view["coordinator"],
            &view["name"],
            &view["placement"],
            &view["state"]
        ),
        (
            &json!(c1),
            &json!("release"),
            &json!("none"),
            &json!("running")
        ),
        "{view}"
    );
    assert!(view["session"].is_string(), "{view}");
    let briefing = view["briefing"].as_str().unwrap();
    assert!(briefing.contains("\"release\""), "{briefing}");
    assert!(briefing.contains(NO_PROJECTS), "{briefing}");
    let text = started.to_string();
    assert!(
        !text.contains("\"d1\"") && !text.contains("daemon"),
        "no daemon in {started}"
    );

    let area = area_of(&data, &c1);
    for file in [
        "memory.md",
        "decisions.md",
        "notes",
        "coordinator.toml",
        "ledger.md",
    ] {
        assert!(area.worktree().join(file).exists(), "{file} in the area");
    }
    let ledger = std::fs::read_to_string(area.worktree().join("ledger.md")).unwrap();
    assert!(ledger.contains("No units yet."), "{ledger}");

    assert_eq!(runtime(&mut ws, 3, &c1).await, *view);
    assert_eq!(
        areas(api.orchestrator.dir.path(), &c1).await,
        vec![AreaRow {
            coordinator: c1.clone(),
            daemon: "d1".into(),
            state: AreaState::Present,
            created_at: areas(api.orchestrator.dir.path(), &c1).await[0].created_at,
        }]
    );
    // M2's binding: a second session in the area is refused.
    refused(&start(&mut ws, 4, &c1, "d1").await, "occupied");
}

/// #3229, US1.1: end to end, a coordinator in the structured view starts with the default window of
/// auto-compact when nothing is configured.
#[tokio::test(flavor = "multi_thread")]
async fn a_started_coordinator_has_the_default_auto_compact_window() {
    let (api, _d1, data, _dir) = stack().await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "release", &[]).await;

    let started = start(&mut ws, 2, &c1, "d1").await;
    assert_eq!(started["type"], "coordinator_runtime", "{started}");
    let env = crate::structured::record(&area_of(&data, &c1).worktree(), "env-record");
    assert!(
        env.lines()
            .any(|var| var == "CLAUDE_CODE_AUTO_COMPACT_WINDOW=180000"),
        "{env}"
    );
}

/// FR-018 and the refusals of contracts/coordinator-api.md: the implicit coordinator, an unknown
/// one, a daemon too old to hold an area and one with a dedicated pod.
#[tokio::test(flavor = "multi_thread")]
async fn the_implicit_an_unknown_a_dedicated_coordinator_and_an_old_daemon_are_refused() {
    let (api, _d1, _data, dir) = stack().await;
    let _old = api
        .daemon_with_lacking(
            "d2",
            catalog(dir.path(), vec![]),
            micold_core::coordination::work_order::CAP_COORDINATOR_AREA,
            |_| {},
        )
        .await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "release", &[]).await;

    refused(
        &start(&mut ws, 2, "implicit", "d1").await,
        "implicit_coordinator",
    );
    refused(
        &remove(&mut ws, 3, "implicit").await,
        "implicit_coordinator",
    );
    let unknown = start(&mut ws, 4, "ghost", "d1").await;
    assert_eq!(unknown["code"], "not_found", "{unknown}");
    refused(&start(&mut ws, 5, &c1, "d2").await, "daemon_too_old");
    assert_eq!(runtime(&mut ws, 6, &c1).await["state"], "not_started");

    let (data, id) = (api.orchestrator.dir.path().to_path_buf(), c1.clone());
    tokio::task::spawn_blocking(move || {
        runtime_store(&data)
            .put(&RuntimeRow {
                coordinator: id,
                placement: Placement::Dedicated,
                state: PodState::Starting,
                cause: None,
                cause_detail: None,
                instance: None,
                attempts: 0,
                series_started_at: 1,
                running_since: None,
                session: None,
                last_briefing: None,
                unlinked_since: None,
                updated_at: 1,
            })
            .unwrap()
    })
    .await
    .unwrap();
    refused(&start(&mut ws, 7, &c1, "d1").await, "dedicated_pod");
}

/// FR-021: a coordinator created with a project and then emptied keeps running.
#[tokio::test(flavor = "multi_thread")]
async fn emptying_the_selection_of_a_running_coordinator_does_not_stop_it() {
    let (api, _d1, _data, _dir) = stack().await;
    let mut ws = api.client().await;
    register(&mut ws, &[A]).await;
    let c1 = create(&mut ws, 1, "release", &[A]).await;
    let started = start(&mut ws, 2, &c1, "d1").await;
    assert!(
        started["runtime"]["briefing"].as_str().unwrap().contains(A),
        "{started}"
    );
    let set = ws
        .ask(json!({"id":3,"type":"set_coordinator_projects","coordinator":c1,"projects":[]}))
        .await;
    assert_eq!(set["type"], "coordinator", "{set}");
    let view = runtime(&mut ws, 4, &c1).await;
    assert_eq!(view["state"], "running", "{view}");
    assert_eq!(view["session"], started["runtime"]["session"], "{view}");
}

/// FR-020: a removal deletes the area on an online daemon at once; the coordinator is `removed`
/// and every later request on it is refused.
#[tokio::test(flavor = "multi_thread")]
async fn removing_a_coordinator_deletes_its_area_on_an_online_daemon() {
    let (api, _d1, data, _dir) = stack().await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "release", &[]).await;
    assert_eq!(
        start(&mut ws, 2, &c1, "d1").await["type"],
        "coordinator_runtime"
    );
    assert!(area_of(&data, &c1).exists());

    let removed = remove(&mut ws, 3, &c1).await;
    assert_eq!(removed["type"], "coordinator_runtime", "{removed}");
    assert_eq!(removed["runtime"]["state"], "removed", "{removed}");
    assert!(!area_of(&data, &c1).repo().exists(), "the area is gone");
    assert_eq!(areas(api.orchestrator.dir.path(), &c1).await, vec![]);

    refused(&start(&mut ws, 4, &c1, "d1").await, "removed");
    refused(&remove(&mut ws, 5, &c1).await, "removed");
    assert_eq!(runtime(&mut ws, 6, &c1).await["state"], "removed");
    // A removed coordinator leaves the list, and so the snapshot and the feed built from it (#2989).
    let listed = ws.ask(json!({"id":7,"type":"list_coordinators"})).await;
    assert_eq!(listed["coordinators"], json!([]), "{listed}");
}

/// FR-020 (orchestrator side), US5 offline daemon: a removal while the area's daemon is offline
/// marks the area `remove_pending`, refuses a start there as offline, and sends the removal when
/// the daemon links again, which deletes the row.
#[tokio::test(flavor = "multi_thread")]
async fn a_removal_reaches_an_offline_daemon_when_it_links_again() {
    let (api, d1, data, _dir) = stack().await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "release", &[]).await;
    let c2 = create(&mut ws, 2, "other", &[]).await;
    assert_eq!(
        start(&mut ws, 3, &c1, "d1").await["type"],
        "coordinator_runtime"
    );

    d1.drop_link();
    offline_after_drop(&api.orchestrator, "d1").await;
    refused(&start(&mut ws, 4, &c2, "d1").await, "daemon_offline");

    let removed = remove(&mut ws, 5, &c1).await;
    assert_eq!(removed["runtime"]["state"], "removed", "{removed}");
    assert_eq!(
        areas(api.orchestrator.dir.path(), &c1).await[0].state,
        AreaState::RemovePending
    );
    assert!(area_of(&data, &c1).exists(), "the daemon was not reached");

    let state = Arc::clone(&d1.state);
    drop(d1);
    let again = LinkedDaemon::link_state(&api.orchestrator, "d1", state);
    again.listed_online(&api.orchestrator).await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while !areas(api.orchestrator.dir.path(), &c1).await.is_empty() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the pending removal was not sent"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(!area_of(&data, &c1).repo().exists(), "the area is gone");
}

/// Review A F3, FR-020: an area the daemon made is recorded even when the start then fails there
/// (here `occupied`: a session from a start whose answer was lost holds it), so a removal reaches it.
#[tokio::test(flavor = "multi_thread")]
async fn an_area_made_by_a_failed_start_is_recorded_and_removed() {
    let (api, d1, data, _dir) = stack().await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "release", &[]).await;
    let (state, id) = (Arc::clone(&d1.state), c1.clone());
    tokio::task::spawn_blocking(move || {
        state
            .start_coordinator_session(
                &id,
                "release",
                micold_core::sessions::session::AiCli::ClaudeCode,
                false,
            )
            .unwrap()
    })
    .await
    .unwrap();

    refused(&start(&mut ws, 2, &c1, "d1").await, "occupied");
    let rows = areas(api.orchestrator.dir.path(), &c1).await;
    assert_eq!(
        rows.iter()
            .map(|r| (r.daemon.as_str(), r.state))
            .collect::<Vec<_>>(),
        vec![("d1", AreaState::Present)]
    );
    assert_eq!(remove(&mut ws, 3, &c1).await["runtime"]["state"], "removed");
    assert!(!area_of(&data, &c1).repo().exists(), "the area is gone");
}

/// #2460 review A M3 F6, FR-009: a restart that requires the area replaces a session that no
/// longer runs there with a new one; a session that runs still holds the area.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_in_the_area_replaces_a_session_that_no_longer_runs() {
    let (api, d1, _data, _dir) = stack().await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "release", &[]).await;
    let start = |require_existing: bool| {
        let (state, id) = (Arc::clone(&d1.state), c1.clone());
        tokio::task::spawn_blocking(move || {
            state.start_coordinator_session(
                &id,
                "release",
                micold_core::sessions::session::AiCli::ClaudeCode,
                require_existing,
            )
        })
    };
    let first = start(false).await.unwrap().unwrap().session;
    let state = Arc::clone(&d1.state);
    tokio::task::spawn_blocking(move || state.stop_session(first))
        .await
        .unwrap();

    let second = start(true).await.unwrap().expect("a new session").session;
    assert_ne!(first, second);
    let again = start(true).await.unwrap();
    assert!(
        matches!(
            again,
            Err(micold_daemon::coordination::state_area::StartRefusal::Create(_))
        ),
        "the new session holds the area: {again:?}"
    );
}

/// Review A F4, FR-013: a coordinator running on one daemon is not started on another, so it never
/// has two live sessions.
#[tokio::test(flavor = "multi_thread")]
async fn a_running_coordinator_is_not_started_on_another_daemon() {
    let (api, _d1, data, dir) = stack().await;
    let other = dir.path().join("d2-data");
    std::fs::create_dir_all(&other).unwrap();
    let at = other.clone();
    let _d2 = api
        .daemon_with("d2", catalog(dir.path(), vec![]), move |s| {
            s.set_pasted_data_dir(at)
        })
        .await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "release", &[]).await;
    let started = start(&mut ws, 2, &c1, "d1").await;
    assert_eq!(started["type"], "coordinator_runtime", "{started}");

    refused(&start(&mut ws, 3, &c1, "d2").await, "running_elsewhere");
    assert!(!area_of(&other, &c1).repo().exists(), "nothing made on d2");
    assert!(area_of(&data, &c1).exists());
    assert_eq!(runtime(&mut ws, 4, &c1).await, started["runtime"]);
}

/// Review A round 2 F1: a failed first start on one daemon leaves its area recorded, but it does
/// not make the coordinator "running elsewhere": a start on the daemon it runs on gets past that check.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_start_elsewhere_does_not_block_a_restart_where_it_runs() {
    let (api, _d1, _data, dir) = stack().await;
    let other = dir.path().join("d2-data");
    std::fs::create_dir_all(&other).unwrap();
    let at = other.clone();
    let d2 = api
        .daemon_with("d2", catalog(dir.path(), vec![]), move |s| {
            s.set_pasted_data_dir(at)
        })
        .await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "release", &[]).await;
    let (state, id) = (Arc::clone(&d2.state), c1.clone());
    tokio::task::spawn_blocking(move || {
        state
            .start_coordinator_session(
                &id,
                "release",
                micold_core::sessions::session::AiCli::ClaudeCode,
                false,
            )
            .unwrap()
    })
    .await
    .unwrap();

    refused(&start(&mut ws, 2, &c1, "d2").await, "occupied");
    let first = start(&mut ws, 3, &c1, "d1").await;
    assert_eq!(first["type"], "coordinator_runtime", "{first}");
    // Past the running-elsewhere check: its live session on d1 is what refuses the second start.
    refused(&start(&mut ws, 4, &c1, "d1").await, "occupied");
}

/// Review A F5, R10: a coordinator being removed is not started again.
#[tokio::test(flavor = "multi_thread")]
async fn a_coordinator_being_removed_is_not_started() {
    let (api, _d1, data, _dir) = stack().await;
    let mut ws = api.client().await;
    let c1 = create(&mut ws, 1, "release", &[]).await;
    let (store, id) = (api.orchestrator.dir.path().to_path_buf(), c1.clone());
    tokio::task::spawn_blocking(move || {
        runtime_store(&store)
            .put(&RuntimeRow {
                coordinator: id,
                placement: Placement::None,
                state: PodState::Removing,
                cause: None,
                cause_detail: None,
                instance: None,
                attempts: 0,
                series_started_at: 1,
                running_since: None,
                session: None,
                last_briefing: None,
                unlinked_since: None,
                updated_at: 1,
            })
            .unwrap()
    })
    .await
    .unwrap();

    refused(&start(&mut ws, 2, &c1, "d1").await, "removed");
    assert!(!area_of(&data, &c1).repo().exists(), "no area made");
    assert_eq!(remove(&mut ws, 3, &c1).await["runtime"]["state"], "removed");
}

/// One tool call of `caller` as its MCP client makes it on `state`'s daemon: the result, or the
/// refusal's code.
async fn tool_call(
    state: &Arc<DaemonState>,
    caller: SessionId,
    tool: &str,
    session: &str,
) -> Result<Value, String> {
    let (done, _) = micold_daemon::platform::mcp::tools::call(
        Arc::clone(state),
        caller,
        tool.to_owned(),
        json!({ "session": session }),
        CancellationToken::new(),
    )
    .await;
    done.map_err(|error| {
        error
            .code
            .map_or_else(|| format!("{error}"), ToOwned::to_owned)
    })
}

/// The refusal's code of [`tool_call`], or `ok`.
async fn tool_code(
    state: &Arc<DaemonState>,
    caller: SessionId,
    tool: &str,
    session: &str,
) -> String {
    match tool_call(state, caller, tool, session).await {
        Ok(_) => "ok".to_owned(),
        Err(code) => code,
    }
}

/// A running coordinator on daemon `d1`: its id, its session and that daemon's state.
struct Coordinating {
    api: Api,
    _d1: LinkedDaemon,
    state: Arc<DaemonState>,
    ws: Ws,
    id: String,
    session: SessionId,
    dir: tempfile::TempDir,
}

async fn coordinating() -> Coordinating {
    crate::structured::fake_stream_cli();
    let dir = tempfile::tempdir().unwrap();
    let area = dir.path().join("daemon-data");
    std::fs::create_dir_all(&area).unwrap();
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let (_d1, state) = api
        .daemon_and_state("d1", catalog(dir.path(), vec![]))
        .await;
    state.set_pasted_data_dir(area);
    let mut ws = api.client().await;
    let id = create(&mut ws, 1, "release", &[]).await;
    let started = start(&mut ws, 2, &id, "d1").await;
    let session = started["runtime"]["session"].as_str().expect("a session");
    let session = SessionId::from_uuid(session.parse().unwrap());
    Coordinating {
        api,
        _d1,
        state,
        ws,
        id,
        session,
        dir,
    }
}

/// #2823: a worker whose daemon restarted and left its session interrupted is brought back by the
/// coordinator's `start_session`: its process runs before the answer says so, and its unit stays.
#[tokio::test(flavor = "multi_thread")]
async fn starting_an_interrupted_workers_session_resumes_it() {
    use micold_core::platform::protocol::messages::WireLifecycle;
    use micold_core::sessions::session::{
        AiCli, Session, SessionKind, SessionLabel, SessionLocation, TerminalMode,
    };
    let _quiet = crate::support::children_quiet().await;
    let c = coordinating().await;
    let worker = SessionId::new();
    let project = c.dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    crate::ws_stateless_restart::leave_running_session(
        &c.dir.path().join("volume"),
        &project,
        worker.0,
    );
    let session = Session::restored_of_kind(
        worker,
        SessionLocation::Default,
        SessionLabel::Pending,
        TerminalMode::AiCli,
        AiCli::ClaudeCode,
        SessionKind::Structured,
    );
    let (_d2, theirs) = c
        .api
        .daemon_and_state("d2", catalog(&project, vec![session]))
        .await;
    assert_eq!(theirs.present_interrupted_resumable_at_startup(), 1);
    let lifecycle = || {
        let snapshot = theirs.catalog_snapshot();
        let mut sessions = snapshot.projects.into_iter().flat_map(|p| p.sessions);
        sessions.find(|s| s.id == worker).unwrap().lifecycle
    };
    assert_eq!(lifecycle(), WireLifecycle::InterruptedResumable);
    let (data, coordinator) = (c.api.orchestrator.dir.path().to_path_buf(), c.id.clone());
    let units = tokio::task::spawn_blocking(move || {
        let units = SqlUnitStore::new(
            StoreHandle::open_sqlite(&data).unwrap(),
            TenantId::default(),
        );
        let new = NewUnit::new(A, "feat", "d2")
            .unwrap()
            .for_coordinator(CoordinatorId::new(coordinator.as_str()))
            .with_session(worker.to_string());
        units.start_unit(new).unwrap();
        units
    })
    .await
    .unwrap();

    let started = tool_call(&c.state, c.session, "start_session", &worker.to_string()).await;
    assert_eq!(started, Ok(json!({"lifecycle": "running"})));
    assert!(theirs.is_hosted(worker), "its process runs");
    assert_eq!(lifecycle(), WireLifecycle::Running);
    // One that runs is left as it is.
    let again = tool_call(&c.state, c.session, "start_session", &worker.to_string()).await;
    assert_eq!(again, Ok(json!({"lifecycle": "running"})));
    let kept = tokio::task::spawn_blocking(move || units.units().unwrap()[0].record.state)
        .await
        .unwrap();
    assert_eq!(kept, UnitState::Running);
    theirs.stop_session(worker);
}

/// #2286 M9, over a real orchestrator and a real daemon on real sockets: a worker whose session
/// goes silent is reported `stuck` at the first silent window and, at the second, stopped and started
/// again at the ladder's backoff, with nobody subscribed to the feed. The window is set in-process.
#[tokio::test(flavor = "multi_thread")]
async fn a_silent_worker_is_stopped_and_started_again_by_an_unattended_orchestrator() {
    use micold_core::platform::protocol::messages::WireLifecycle;
    use micold_core::sessions::session::{
        AiCli, Session, SessionKind, SessionLabel, SessionLocation, TerminalMode,
    };
    let _quiet = crate::support::children_quiet().await;
    std::env::set_var("MICOLD_UNIT_STUCK_AFTER_SECS", "3");
    let c = coordinating().await;
    std::env::remove_var("MICOLD_UNIT_STUCK_AFTER_SECS");
    let worker = SessionId::new();
    let project = c.dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    crate::ws_stateless_restart::leave_running_session(
        &c.dir.path().join("volume"),
        &project,
        worker.0,
    );
    let session = Session::restored_of_kind(
        worker,
        SessionLocation::Default,
        SessionLabel::Pending,
        TerminalMode::AiCli,
        AiCli::ClaudeCode,
        SessionKind::Structured,
    );
    let (_d2, theirs) = c
        .api
        .daemon_and_state("d2", catalog(&project, vec![session]))
        .await;
    let (data, coordinator) = (c.api.orchestrator.dir.path().to_path_buf(), c.id.clone());
    let _units = tokio::task::spawn_blocking(move || {
        let units = SqlUnitStore::new(
            StoreHandle::open_sqlite(&data).unwrap(),
            TenantId::default(),
        );
        let new = NewUnit::new(A, "feat", "d2")
            .unwrap()
            .for_coordinator(CoordinatorId::new(coordinator.as_str()))
            .with_session(worker.to_string());
        units.start_unit(new).unwrap();
        units
    })
    .await
    .unwrap();
    let started = tool_call(&c.state, c.session, "start_session", &worker.to_string()).await;
    assert_eq!(started, Ok(json!({"lifecycle": "running"})));

    let lifecycle = || {
        let snapshot = theirs.catalog_snapshot();
        let mut sessions = snapshot.projects.into_iter().flat_map(|p| p.sessions);
        sessions.find(|s| s.id == worker).unwrap().lifecycle
    };
    let wait_for = |want: fn(&WireLifecycle) -> bool, secs: u64| {
        let deadline = std::time::Instant::now() + Duration::from_secs(secs);
        async move {
            loop {
                if want(&lifecycle()) {
                    return true;
                }
                if std::time::Instant::now() >= deadline {
                    return false;
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
    };
    // The orchestrator's clock is a test's: bring it to the daemon's wall time, then past each silent
    // window of 3 s as the daemon's session says nothing.
    let real = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let clock = &c.api.orchestrator.clock;
    clock.advance(Duration::from_secs(real - 1_700_000_000 + 5));
    tokio::time::sleep(Duration::from_secs(7)).await;
    clock.advance(Duration::from_secs(5));
    assert!(
        wait_for(|l| *l != WireLifecycle::Running, 20).await,
        "the second silent window stops the session: {:?}",
        lifecycle()
    );
    assert!(
        wait_for(|l| *l == WireLifecycle::Running, 60).await,
        "and the ladder's backoff starts it again: {:?}",
        lifecycle()
    );
    theirs.stop_session(worker);
}

/// #2823: a coordinator's workers whose daemon is gone (its record too) end `stopped`; one that
/// reported done stays `running` for `close_unit` (FR-026) but is shown stopped. The coordinator's
/// `read_session_output` and `start_session` say the worker ended, never that there is no such one.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_whose_daemon_is_gone_ends_stopped_and_its_tools_say_so() {
    let Coordinating {
        api,
        _d1,
        state,
        mut ws,
        id: c1,
        session: caller,
        dir: _dir,
    } = coordinating().await;

    let sessions = [SessionId::new().to_string(), SessionId::new().to_string()];
    let data = api.orchestrator.dir.path().to_path_buf();
    let (coordinator, [lost, done], at) = (c1.clone(), sessions.clone(), data.clone());
    tokio::task::spawn_blocking(move || {
        let db = StoreHandle::open_sqlite(&at).unwrap();
        let units = SqlUnitStore::new(Arc::clone(&db), TenantId::default());
        let unit = |worktree: &str, session: &str| {
            let new = NewUnit::new(A, worktree, "d-gone")
                .unwrap()
                .for_coordinator(CoordinatorId::new(coordinator.as_str()))
                .with_session(session);
            units.start_unit(new).unwrap()
        };
        unit("lost", &lost);
        let finished = unit("done", &done);
        SqlMessageStore::new(db, TenantId::default())
            .insert(
                NewMessage {
                    coordinator: coordinator.clone(),
                    kind: MessageKind::Done,
                    from_session: done,
                    to_session: None,
                    unit: Some(finished.record.id.as_str().to_owned()),
                    request_id: "done".into(),
                    reply_to: None,
                    subject: String::new(),
                    body: "no pull request".into(),
                    options: vec![],
                    outcome: Some(Outcome::Succeeded),
                    prs: vec![],
                    event_type: None,
                },
                1,
            )
            .unwrap();
    })
    .await
    .unwrap();

    // Still listed running: the calls do not claim there is no such worker.
    for tool in ["read_session_output", "start_session"] {
        let code = tool_code(&state, caller, tool, &sessions[0]).await;
        assert!(
            ["unit_unreachable", "unit_ended"].contains(&code.as_str()),
            "{tool}: {code}"
        );
    }
    // The acceptance: within a minute.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    loop {
        let children = ws
            .ask(json!({"id":3,"type":"list_children","coordinator":c1}))
            .await;
        let rows = children["children"].as_array().expect("children");
        assert_eq!(rows.len(), 2, "{children}");
        if rows.iter().all(|r| r["state"] == "stopped") {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "{children}");
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let states = tokio::task::spawn_blocking(move || {
        let db = StoreHandle::open_sqlite(&data).unwrap();
        let units = SqlUnitStore::new(db, TenantId::default()).units().unwrap();
        units
            .into_iter()
            .map(|u| (u.record.worktree, u.record.state))
            .collect::<std::collections::BTreeMap<_, _>>()
    })
    .await
    .unwrap();
    let expected = [
        ("done".to_owned(), UnitState::Running),
        ("lost".to_owned(), UnitState::Stopped),
    ];
    assert_eq!(states, expected.into());
    for session in &sessions {
        for tool in ["read_session_output", "start_session"] {
            let code = tool_code(&state, caller, tool, session).await;
            assert_eq!(code, "unit_ended", "{tool}");
        }
    }
}
