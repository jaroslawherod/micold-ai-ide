//! BUG-2936: from the bounce limit back to CI, over the real sockets: an orchestrator, a daemon linked
//! to it, the agents' tools over the daemon's tool server, the user over `/api/ws` and a scripted
//! GitHub. Its own target: the variables below hold for the whole process.
// unix-only: the link is a Unix socket.
#![cfg(unix)]

#[path = "support/linked_daemon.rs"]
mod linked_daemon;
#[path = "../../micold-daemon/tests/support/mcp.rs"]
mod mcp;
#[path = "orchestrator/support.rs"]
mod support;
#[path = "orchestrator/ws_support.rs"]
mod ws_support;

use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use micold_core::coordination::coordinator_pod::{Placement, PodState};
use micold_core::coordination::unit::{CoordinatorId, NewUnit};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::UnitStore;
use micold_core::sessions::session::{AiCli, SessionId, TerminalMode};
use micold_daemon::trackers::github_http::API_URL_ENV;
use micold_e2e::trackers::fake_github;
use micold_orchestrator::coordination::board::record_plan;
use micold_orchestrator::coordination::coordinator_runtime_store::{
    RuntimeRow, SqlCoordinatorRuntimeStore,
};
use micold_orchestrator::coordination::messages_store::SqlMessageStore;
use micold_orchestrator::coordination::operations::start_task::claim;
use micold_orchestrator::coordination::outbox::Outbox;
use micold_orchestrator::coordination::pr_watch::POLL_ENV;
use micold_orchestrator::coordination::queue::{serve, QueueEnv};
use micold_orchestrator::coordination::queue_store::{SqlQueueStore, StoredTask};
use micold_orchestrator::coordination::task_flows_store::FixedFlow;
use micold_orchestrator::coordination::units_store::SqlUnitStore;
use micold_orchestrator::platform::store::StoreHandle;
use serde_json::{json, Value};

use linked_daemon::Daemon;
use support::within;
use ws_support::{fast, http_post, Api, Ws};

const REPO: &str = "octo/repo";
const PROJECT: &str = "remote:github.com/octo/repo";
/// What the user answers. The worker reads it word for word.
const ANSWER: &str = "Go on. The test needs a longer timeout.";

/// The address of this process's fake GitHub; the orchestrators here read it every second.
fn github() -> SocketAddr {
    static AT: OnceLock<SocketAddr> = OnceLock::new();
    *AT.get_or_init(|| {
        // It serves until the process ends, so nothing could remove a directory of its own. No test
        // here reads a repository.
        let base = fake_github::start(Path::new("/nowhere"), true).base;
        std::env::set_var(API_URL_ENV, &base);
        std::env::set_var(POLL_ENV, "1");
        base.trim_start_matches("http://").parse().unwrap()
    })
}

/// The stores of the running orchestrator's data directory.
struct Stores {
    queue: SqlQueueStore,
    messages: SqlMessageStore,
    units: SqlUnitStore,
    runtime: SqlCoordinatorRuntimeStore,
    outbox: Outbox,
}

impl Stores {
    fn open(data: &Path) -> Self {
        let (db, tenant) = (StoreHandle::open_sqlite(data).unwrap(), TenantId::default);
        Self {
            queue: SqlQueueStore::new(db.clone(), tenant()),
            messages: SqlMessageStore::new(db.clone(), tenant()),
            units: SqlUnitStore::new(db.clone(), tenant()),
            runtime: SqlCoordinatorRuntimeStore::new(db, tenant()),
            outbox: Outbox::default(),
        }
    }

    fn env(&self) -> QueueEnv<'_> {
        QueueEnv {
            queue: &self.queue,
            messages: &self.messages,
            units: &self.units,
            outbox: &self.outbox,
            now: 1_700_000_000,
            yields_to: None,
        }
    }

    /// The coordinator runs in `session`, and the worker of one planned task of it in `worker`; the
    /// task's id.
    fn seed(&self, coordinator: &str, session: SessionId, worker: SessionId) -> String {
        self.runtime
            .put(&RuntimeRow {
                coordinator: coordinator.to_owned(),
                placement: Placement::None,
                state: PodState::Running,
                cause: None,
                cause_detail: None,
                instance: None,
                attempts: 0,
                series_started_at: 100,
                running_since: Some(101),
                session: Some(session.0.to_string()),
                last_briefing: None,
                unlinked_since: None,
                updated_at: 101,
            })
            .unwrap();
        let (env, projects) = (self.env(), [PROJECT.to_owned()]);
        let (made, _) = serve(
            &env,
            coordinator,
            &projects,
            &|p| Some(p.to_owned()),
            &|_| vec![REPO.to_owned()],
            "enqueue_task",
            &json!({"project": PROJECT, "title": "Fix the login", "brief": "go"}).to_string(),
        )
        .unwrap();
        let task = made["id"].as_str().unwrap().to_owned();
        claim(
            &env,
            coordinator,
            &projects,
            &task,
            false,
            FixedFlow::of_a_test(),
        )
        .unwrap();
        let unit = NewUnit::new(PROJECT, "fix/login", "d1")
            .unwrap()
            .for_coordinator(CoordinatorId::new(coordinator))
            .with_session(worker.0.to_string());
        let unit = self.units.start_unit(unit).unwrap().record.id;
        self.queue.link_unit(&task, unit.as_str()).unwrap();
        record_plan(&env, unit.as_str(), "first this, then that").unwrap();
        task
    }
}

/// One coordinator with one worker, whose item is about pull request `number`.
struct Rig {
    api: Api,
    daemon: Daemon,
    tools: SocketAddr,
    _home: tempfile::TempDir,
    coordinator: SessionId,
    worker: SessionId,
    task: String,
    number: u64,
}

impl Rig {
    async fn start(number: u64) -> Self {
        github();
        let api = Api::start_with_tokens(fast(), |_, _| {}).await;
        let mut ws = api.client().await;
        let tokens = ws
            .ask(json!({"id": 1, "type": "add_github_token", "name": "org",
                "value": "fake-good-org", "owner": "octo"}))
            .await;
        let saved = ws
            .ask(
                json!({"id": 2, "type": "update_project", "project": PROJECT,
                "patch": {"token": tokens["tokens"][0]["id"]}}),
            )
            .await;
        assert_eq!(saved["type"], "project_registry", "{saved}");
        let made = ws
            .ask(json!({"id": 3, "type": "create_coordinator", "name": "api", "projects": [PROJECT]}))
            .await;
        let id = made["coordinator"]["id"].as_str().unwrap().to_owned();

        let (coordinator, worker) = (mcp::sid(1), mcp::sid(2));
        let home = tempfile::tempdir().unwrap();
        let sessions = [coordinator, worker]
            .map(|s| mcp::session(s, None, TerminalMode::Regular, AiCli::ClaudeCode));
        let state = mcp::state_over(
            vec![(home.path().join("p"), false, sessions.to_vec())],
            home.path(),
        );
        let tools = mcp::serve_tool_server(&state, home.path().join("bind")).await;
        let daemon = Daemon::link_state(&api.orchestrator, "d1", state);
        daemon.listed_online(&api.orchestrator).await;
        within("the gateway is installed", async {
            while daemon.state.peer_gateway().is_none() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
        let task = stored(&api, move |s| s.seed(&id, coordinator, worker)).await;
        Self {
            api,
            daemon,
            tools,
            _home: home,
            coordinator,
            worker,
            task,
            number,
        }
    }

    fn bearer(&self, session: SessionId) -> String {
        mcp::credential(&self.daemon.state, session)
    }

    /// Scripts the pull request at `head`, whose one check ends as `conclusion` (still runs for none).
    async fn checks(&self, head: &str, conclusion: Option<&str>) {
        let status = conclusion.map_or("IN_PROGRESS", |_| "COMPLETED");
        let script = json!({"repo": REPO, "number": self.number, "head": head, "checks": [
            {"name": "build", "status": status, "conclusion": conclusion, "started": head,
             "url": "https://ci/1"}]});
        let (status, _, body) = http_post(github(), "/__pr", None, &script.to_string()).await;
        assert_eq!(status, 200, "{body}");
    }

    /// The worker reports its pull request.
    async fn report(&self) -> Value {
        let args = json!({"number": self.number});
        mcp::call_ok(self.tools, &self.bearer(self.worker), "report_pr", args).await
    }

    async fn item(&self) -> StoredTask {
        let task = self.task.clone();
        stored(&self.api, move |s| s.queue.get(&task).unwrap().unwrap()).await
    }

    /// Waits until the item is in `phase` after `bounces` returns with `blocks`.
    async fn item_is(&self, phase: &str, bounces: u32, blocks: &[&str]) {
        let mut last = String::new();
        for _ in 0..200 {
            let t = self.item().await;
            let marks: Vec<_> = t.blocks().into_iter().map(|b| b.as_str()).collect();
            if (t.phase_text(), t.bounces, &*marks) == (phase, bounces, blocks) {
                return;
            }
            last = format!("{} {} {marks:?}", t.phase_text(), t.bounces);
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("the item is {last}, not {phase} {bounces} {blocks:?}");
    }

    /// The user's client, connected now: one that sends nothing for two heartbeats is released, and the
    /// way to the limit may take longer on a busy machine.
    async fn user(&self) -> Ws {
        self.api.client().await
    }

    /// The questions that wait for an answer, as the user's client reads them.
    async fn waiting(&self) -> Vec<Value> {
        let ask = json!({"id": 90, "type": "list_questions", "status": "pending"});
        let reply = self.user().await.ask(ask).await;
        reply["questions"]
            .as_array()
            .unwrap_or_else(|| panic!("{reply}"))
            .clone()
    }

    /// Three failed runs of the checks: the item is blocked, and the user's one question.
    async fn at_the_limit(&self) -> Value {
        for n in 1..=3 {
            let head = format!("h{n}");
            self.checks(&head, None).await;
            self.report().await;
            self.item_is("ci", n - 1, &[]).await;
            self.checks(&head, Some("FAILURE")).await;
            let marks: &[&str] = if n == 3 { &["bounce_limit"] } else { &[] };
            self.item_is("implement", n, marks).await;
        }
        // The item is stored first, its question right after.
        let mut questions = self.waiting().await;
        for _ in 0..200 {
            if !questions.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
            questions = self.waiting().await;
        }
        assert_eq!(questions.len(), 1, "{questions:?}");
        assert_eq!(questions[0]["user_only"], true, "{questions:?}");
        questions.remove(0)
    }
}

/// `read` over the stores of `api`, off the async runtime.
async fn stored<T: Send + 'static>(
    api: &Api,
    read: impl FnOnce(&Stores) -> T + Send + 'static,
) -> T {
    let dir = Arc::clone(&api.orchestrator.dir);
    tokio::task::spawn_blocking(move || read(&Stores::open(dir.path())))
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_users_answer_clears_the_mark_and_reaches_the_worker() {
    let rig = Rig::start(12).await;
    let question = rig.at_the_limit().await;
    let answered = rig
        .user()
        .await
        .ask(
            json!({"id": 5, "type": "answer_question", "request_id": question["request_id"],
            "text": ANSWER}),
        )
        .await;
    assert_eq!(answered["type"], "question", "{answered}");
    rig.item_is("implement", 0, &[]).await;
    assert_eq!(rig.waiting().await, Vec::<Value>::new());
    let worker = rig.bearer(rig.worker);
    let inbox = mcp::call_ok(rig.tools, &worker, "read_inbox", json!({})).await;
    assert!(inbox.to_string().contains(ANSWER), "{inbox}");
}

#[tokio::test(flavor = "multi_thread")]
async fn green_checks_of_a_new_report_lift_the_mark_without_an_answer() {
    let rig = Rig::start(13).await;
    rig.at_the_limit().await;
    rig.checks("h4", None).await;
    let answer = rig.report().await;
    assert_eq!(answer["phase"], "implement", "{answer}");
    assert_eq!(answer["blocks"], json!(["bounce_limit"]), "{answer}");
    let next = answer["next"].as_str().unwrap();
    assert!(next.contains("the user is asked"), "{answer}");
    assert!(next.contains("Green checks"), "{answer}");
    rig.checks("h4", Some("SUCCESS")).await;
    rig.item_is("review_ship", 0, &[]).await;
    assert_eq!(rig.waiting().await, Vec::<Value>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_coordinators_answer_is_refused_and_says_where_the_user_answers() {
    let rig = Rig::start(14).await;
    let question = rig.at_the_limit().await;
    let args = json!({"request_id": question["request_id"], "text": ANSWER});
    let coordinator = rig.bearer(rig.coordinator);
    let refused = mcp::call_err(rig.tools, &coordinator, "answer_question", args).await;
    assert_eq!(refused["code"], "user_only", "{refused}");
    let message = refused["message"].as_str().unwrap();
    assert!(message.contains("under Chat or Needs you"), "{refused}");
    rig.item_is("implement", 3, &["bounce_limit"]).await;
    assert_eq!(rig.waiting().await.len(), 1);
}
