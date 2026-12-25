//! A coordinator's start hands its worker what the project has (#2816, T004 and T018): the start
//! flow's own directory had no token store, so a worker got no token and no author. The project is
//! not on github.com, so nothing here asks GitHub; its token is mapped by hand.
// unix-only: the fixtures run `git`, a task socket and the POSIX stand-in CLI.
#![cfg(unix)]

use micold_core::coordination::coordinator_pod::{Placement, PodState};
use micold_core::fleet::record::TenantId;
use micold_orchestrator::coordination::coordinator_runtime_store::{
    RuntimeRow, SqlCoordinatorRuntimeStore,
};
use micold_orchestrator::platform::store::StoreHandle;
use serde_json::{json, Value};

use crate::structured::fake_stream_cli;
use crate::ws_clone_token::{add_org_token, daemon_with_room, stand, ORG_TOKEN};
use crate::ws_session_token::{eventually, project_of, with_origin};
use crate::ws_support::{fast, Api};

/// The project every test here starts work on, and its URL.
pub(crate) const PROJECT: &str = "remote:gitlab.com/max-speed/app";
pub(crate) const URL: &str = "https://gitlab.com/max-speed/app.git";
/// The coordinator's session.
pub(crate) const SESSION: &str = "7b1f3a52-0000-4000-8000-000000000001";

/// A project with a token and an author, and a coordinator over it whose session is [`SESSION`]:
/// the coordinator's id.
pub(crate) async fn coordinator_of_a_ready_project(api: &Api, project: &str) -> String {
    let mut ws = api.client().await;
    project_of(&mut ws, "max-speed/app").await;
    let token = add_org_token(&mut ws, "org", ORG_TOKEN).await;
    let saved = ws
        .ask(
            json!({"id":2,"type":"update_project","project":project,"patch":{
            "token":token,"git_identity":{"name":"Ada","email":"ada@example.com"}}}),
        )
        .await;
    assert_eq!(saved["type"], "project_registry", "{saved}");
    let made = ws
        .ask(json!({"id":3,"type":"create_coordinator","name":"api","projects":[project]}))
        .await;
    let coordinator = made["coordinator"]["id"].as_str().unwrap().to_owned();
    let (data, id) = (
        api.orchestrator.dir.path().to_path_buf(),
        coordinator.clone(),
    );
    tokio::task::spawn_blocking(move || {
        let store = StoreHandle::open_sqlite(&data).unwrap();
        SqlCoordinatorRuntimeStore::new(store, TenantId::default())
            .put(&RuntimeRow {
                coordinator: id,
                placement: Placement::None,
                state: PodState::Running,
                cause: None,
                cause_detail: None,
                instance: None,
                attempts: 0,
                series_started_at: 100,
                running_since: Some(101),
                session: Some(SESSION.into()),
                last_briefing: None,
                unlinked_since: None,
                updated_at: 101,
            })
            .unwrap();
    })
    .await
    .unwrap();
    coordinator
}

#[tokio::test(flavor = "multi_thread")]
async fn a_started_worker_is_handed_the_projects_token_in_the_coordinators_name() {
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), URL);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon_with_room(&api, &s).await;
    let coordinator = coordinator_of_a_ready_project(&api, PROJECT).await;

    let gateway = d.state.peer_gateway().expect("a linked daemon");
    let call = |tool: &str, args: Value| {
        gateway.coordinator_call(SESSION.to_owned(), tool.to_owned(), args.to_string())
    };
    // The daemon's first facts are what gives it room.
    let mut room = Value::Null;
    for _ in 0..200 {
        let asked = call("start_capacity", json!({ "project": PROJECT })).await;
        room = serde_json::from_str(&asked.unwrap()).unwrap();
        if room["admit"] == true {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(room["admit"], true, "{room}");
    assert_eq!(room["access"]["author"], "present", "{room}");
    let other = call("start_capacity", json!({"project":"elsewhere"})).await;
    assert_eq!(other.unwrap_err().code, "project_not_assigned");
    let worker = gateway
        .coordinator_call(
            "someone".to_owned(),
            "start_capacity".to_owned(),
            json!({ "project": PROJECT }).to_string(),
        )
        .await;
    assert_eq!(worker.unwrap_err().code, "worker_queue");

    call(
        "create_worktree",
        json!({"project":PROJECT,"branch":"feat"}),
    )
    .await
    .unwrap();
    eventually("the worker's location holds the token", || {
        let held = d.state.task_tokens().held();
        held.iter()
            .any(|r| r.token_name == "org" && r.task_id.to_string().starts_with("location:"))
    })
    .await;
    let audit = crate::ws_upstreams::audit_rows(api.orchestrator.dir.path());
    let handed: Vec<_> = audit
        .iter()
        .filter(|r| r.action == "token.handed")
        .map(|r| r.actor.clone())
        .collect();
    assert!(!handed.is_empty());
    let want = format!("coordinator:{coordinator}");
    assert!(handed.iter().all(|a| *a == want), "{handed:?}");
}

/// The kind control of #2816: the project's author is taken away, and the next session of a user on
/// a daemon that knew it must not commit as that author.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_author_is_forgotten_by_the_daemon_that_had_it() {
    let _quiet = crate::support::children_quiet().await;
    fake_stream_cli();
    let s = stand();
    with_origin(s.home.path(), URL);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let _d = daemon_with_room(&api, &s).await;
    let mut ws = api.client().await;
    let project = project_of(&mut ws, "max-speed/app").await;
    let record = s.home.path().join("env-record");
    let mut started_with = Vec::new();
    for author in [json!({"name":"Ada","email":"ada@example.com"}), Value::Null] {
        let saved = ws
            .ask(json!({"id":2,"type":"update_project","project":PROJECT,
                "patch":{"git_identity":author}}))
            .await;
        assert_eq!(saved["type"], "project_registry", "{saved}");
        let _ = std::fs::remove_file(&record);
        let made = ws
            .ask(
                json!({"id":4,"type":"create_session","daemon":"d1","project":project,
                "location":format!("{project}#"),"kind":{"provider":"claude_code"},
                "structured":true}),
            )
            .await;
        assert_eq!(made["type"], "session_created", "{made}");
        eventually("the session's environment", || {
            std::fs::read_to_string(&record).is_ok_and(|env| env.ends_with('\n'))
        })
        .await;
        started_with.push(std::fs::read_to_string(&record).unwrap());
        let ended = ws
            .ask(json!({"id":5,"type":"end_session","daemon":"d1","session":made["session"]}))
            .await;
        assert_eq!(ended["type"], "ok", "{ended}");
    }
    let ada = "ada@example.com";
    assert!(started_with[0].contains(ada), "{}", started_with[0]);
    assert!(!started_with[1].contains(ada), "{}", started_with[1]);
}
