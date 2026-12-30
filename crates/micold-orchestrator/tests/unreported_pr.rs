//! #2900, #2901: a worker ends its turn with a pull request it did not report, or with a question, over the real sockets: an
//! orchestrator, a daemon linked to it that starts a real process per worker, and a scripted GitHub.
//! Its own target: the stand-in CLI and the variables below hold for the whole process. Each test
//! waits out the real 30 s of the idle notice, so they run at the same time.
// unix-only: the link is a Unix socket.
#![cfg(unix)]

#[path = "../../micold-daemon/tests/support/conn.rs"]
mod conn;
#[path = "support/linked_daemon.rs"]
mod linked_daemon;
#[path = "../../micold-daemon/tests/support/mcp.rs"]
mod mcp;
#[path = "../../micold-daemon/tests/support/structured.rs"]
mod structured;
#[path = "orchestrator/support.rs"]
mod support;
#[path = "orchestrator/ws_support.rs"]
mod ws_support;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use micold_core::coordination::coordinator_pod::{Placement, PodState};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::UnitStore;
use micold_daemon::trackers::github_http::API_URL_ENV;
use micold_e2e::trackers::fake_github;
use micold_orchestrator::coordination::coordinator_runtime_store::{
    RuntimeRow, SqlCoordinatorRuntimeStore,
};
use micold_orchestrator::coordination::pr_watch::POLL_ENV;
use micold_orchestrator::coordination::queue_store::{SqlQueueStore, StoredTask};
use micold_orchestrator::coordination::units_store::SqlUnitStore;
use micold_orchestrator::platform::store::StoreHandle;
use serde_json::{json, Value};

use linked_daemon::Daemon;
use structured::fake_stream_cli;
use ws_support::{fast, http_post, Api};

const PROJECT: &str = "remote:github.com/octo/repo";
/// The coordinator's session: no process stands behind it, the test calls its tools.
const SESSION: &str = "7b1f3a52-0000-4000-8000-000000000001";

/// The address of this process's fake GitHub.
fn github() -> SocketAddr {
    static AT: OnceLock<SocketAddr> = OnceLock::new();
    *AT.get_or_init(|| {
        // Each test may be a process of its own, so each process seeds a repository of its own.
        let repos = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("unreported_pr-{}", std::process::id()));
        fake_github::seed_review_skipped(&repos, "octo/repo");
        let base = fake_github::start(&repos, true).base;
        std::env::set_var(API_URL_ENV, &base);
        std::env::set_var(POLL_ENV, "1");
        base.trim_start_matches("http://").parse().unwrap()
    })
}

/// One coordinator with one worker in IMPLEMENT whose first turn is still open.
struct Rig {
    api: Api,
    daemon: Daemon,
    home: tempfile::TempDir,
    task: String,
    worker: String,
    branch: String,
}

impl Rig {
    /// `answer` is the text with which each turn of the worker ends.
    async fn start(answer: &str) -> Self {
        fake_stream_cli();
        github();
        let home = tempfile::tempdir().unwrap();
        let repo = home.path().join("p");
        std::fs::create_dir(&repo).unwrap();
        mcp::init_repo(&repo);
        // No turn ends before the test makes `go`; then each message is one turn that ends at once.
        let mut lines = structured::fixture_lines("text-turn.jsonl");
        let mut end: Value = serde_json::from_str(&lines.pop().unwrap()).unwrap();
        end["result"] = json!(answer);
        lines.push(end.to_string());
        let turn = home.path().join("turn.jsonl");
        std::fs::write(&turn, lines.join("\n") + "\n").unwrap();
        let script = format!("initialize\nawait-file go\non-message {}\n", turn.display());
        structured::stream_script(&repo, &script);
        mcp::git(&repo, &["add", "-f", ".fake-stream"]);
        mcp::git(&repo, &["commit", "-q", "-m", "the stand-in's turns"]);
        let origin = "https://github.com/octo/repo.git";
        mcp::git(&repo, &["remote", "add", "origin", origin]);

        let api = Api::start_with_tokens(fast(), |_, _| {}).await;
        // The orchestrator's clock stands still by itself, and the idle notice waits for 30 s of it.
        let clock = Arc::clone(&api.orchestrator.clock);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(1)).await;
                clock.advance(Duration::from_secs(1));
            }
        });
        let state = mcp::state_over(vec![(repo, true, vec![])], home.path());
        let room = "id = \"d1\"\n[session.start_gate]\nmax_load = 1000000.0\n";
        state.set_config(mcp::host_config(room));
        support::keeps_flows(&state, home.path());
        // It reads what the workers' processes write, as the daemon's own server does.
        micold_daemon::platform::server::spawn_input_driver(Arc::clone(&state));
        let daemon = Daemon::link_state(&api.orchestrator, "d1", state);
        daemon.listed_online(&api.orchestrator).await;
        until("the gateway is installed", 10, async || {
            daemon.state.peer_gateway().is_some()
        })
        .await;
        let mut ws = api.client().await;
        let tokens = ws
            .ask(json!({"id": 2, "type": "add_github_token", "name": "org",
                "value": "fake-good-org", "owner": "octo"}))
            .await;
        let saved = ws
            .ask(
                json!({"id": 3, "type": "update_project", "project": PROJECT, "patch": {
                "token": tokens["tokens"][0]["id"],
                "git_identity": {"name": "Ada", "email": "ada@example.com"}}}),
            )
            .await;
        assert_eq!(saved["type"], "project_registry", "{saved}");
        let make = json!({"id": 1, "type": "create_coordinator", "name": "api",
            "projects": [PROJECT]});
        let made = ws.ask(make).await;
        let coordinator = made["coordinator"]["id"].as_str().unwrap().to_owned();

        let mut rig = Self {
            api,
            daemon,
            home,
            task: String::new(),
            worker: String::new(),
            branch: String::new(),
        };
        rig.stored(move |db| {
            SqlCoordinatorRuntimeStore::new(db, TenantId::default())
                .put(&RuntimeRow {
                    coordinator,
                    placement: Placement::None,
                    state: PodState::Running,
                    cause: None,
                    cause_detail: None,
                    instance: None,
                    attempts: 0,
                    series_started_at: 100,
                    running_since: Some(101),
                    session: Some(SESSION.to_owned()),
                    last_briefing: None,
                    unlinked_since: None,
                    updated_at: 101,
                })
                .unwrap();
        })
        .await;
        rig.work().await;
        rig
    }

    /// Enqueues and starts the task and records its plan.
    async fn work(&mut self) {
        let args = json!({"project": PROJECT, "title": "Fix the login", "brief": "go"});
        let made = self.call(SESSION, "enqueue_task", args).await.unwrap();
        self.task = made["id"].as_str().unwrap().to_owned();
        let mut last = String::new();
        let mut started = false;
        // The daemon's first facts are what gives it room.
        for _ in 0..200 {
            let task = json!({"task": self.task});
            match self.call(SESSION, "start_task", task).await {
                Ok(_) => {
                    started = true;
                    break;
                }
                Err(refused) => last = refused,
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(started, "not started: {last}");
        let unit = self.item().await.unit.expect("a started task");
        (self.worker, self.branch) = self
            .stored(move |db| {
                let units = SqlUnitStore::new(db, TenantId::default()).units().unwrap();
                let unit = units.into_iter().find(|u| u.record.id.as_str() == unit);
                let unit = unit.unwrap();
                (
                    unit.session_id.clone().unwrap(),
                    unit.record.worktree.clone(),
                )
            })
            .await;
        let plan = json!({"plan": "first this"});
        self.call(&self.worker, "record_plan", plan).await.unwrap();
    }

    async fn stored<T: Send + 'static>(
        &self,
        read: impl FnOnce(Arc<StoreHandle>) -> T + Send + 'static,
    ) -> T {
        let dir = Arc::clone(&self.api.orchestrator.dir);
        tokio::task::spawn_blocking(move || read(StoreHandle::open_sqlite(dir.path()).unwrap()))
            .await
            .unwrap()
    }

    /// The agent of `session` calls `tool`.
    async fn call(&self, session: &str, tool: &str, args: Value) -> Result<Value, String> {
        let gateway = self.daemon.state.peer_gateway().expect("a linked daemon");
        let answer = gateway
            .coordinator_call(session.to_owned(), tool.to_owned(), args.to_string())
            .await;
        match answer {
            Ok(text) => Ok(serde_json::from_str(&text).unwrap()),
            Err(refused) => Err(format!("{}: {}", refused.code, refused.message)),
        }
    }

    async fn item(&self) -> StoredTask {
        let task = self.task.clone();
        self.stored(move |db| {
            let store = SqlQueueStore::new(db, TenantId::default());
            store.get(&task).unwrap().unwrap()
        })
        .await
    }

    /// Scripts pull request `number` of the worker's branch.
    async fn pull_request(&self, number: u64, draft: bool) {
        let script = json!({"repo": "octo/repo", "number": number, "branch": self.branch,
            "draft": draft, "head": "h1", "checks": []});
        let (status, _, body) = http_post(github(), "/__pr", None, &script.to_string()).await;
        assert_eq!(status, 200, "{body}");
    }

    /// Ends the worker's turn, and every later one as soon as it starts.
    fn end_turns(&self) {
        let folder: PathBuf = worktree(&self.home.path().join("p"), &self.branch);
        std::fs::write(folder.join("go"), "").unwrap();
    }

    /// The events of kind `kind` that the agent of `session` has to read.
    async fn events(&self, session: &str, kind: &str) -> Vec<String> {
        let read = self.call(session, "read_inbox", json!({})).await.unwrap();
        read["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| m["type"] == kind)
            .map(|m| m["body"].as_str().unwrap_or_default().to_owned())
            .collect()
    }

    async fn monitored(&self, number: u64) -> bool {
        let args = json!({"project": PROJECT, "number": number});
        self.call(SESSION, "get_pr", args).await.is_ok()
    }
}

/// The worktree of `repo` on `branch`.
fn worktree(repo: &Path, branch: &str) -> PathBuf {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["worktree", "list", "--porcelain"])
        .output()
        .expect("git runs");
    let text = String::from_utf8(out.stdout).unwrap();
    let is = format!("branch refs/heads/{branch}");
    let found = text.split("\n\n").find(|w| w.lines().any(|l| l == is));
    let found = found.unwrap_or_else(|| panic!("no worktree on {branch}: {text}"));
    let path = found.lines().find_map(|l| l.strip_prefix("worktree "));
    PathBuf::from(path.unwrap())
}

async fn until(what: &str, secs: u64, mut done: impl AsyncFnMut() -> bool) {
    let end = std::time::Instant::now() + Duration::from_secs(secs);
    while !done().await {
        assert!(std::time::Instant::now() < end, "not in {secs} s: {what}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ready_pull_request_is_monitored_and_only_a_report_moves_the_task() {
    let rig = Rig::start("A clear daytime sky is blue.").await;
    rig.pull_request(41, false).await;
    rig.end_turns();
    until("the worker is told to report", 120, async || {
        !rig.events(&rig.worker, "unreported_pr").await.is_empty()
    })
    .await;
    assert!(rig.monitored(41).await);
    assert_eq!(rig.item().await.phase_text(), "implement");

    // It ignores the reminder: the coordinator is told, the worker not again.
    until("the coordinator is told", 120, async || {
        !rig.events(SESSION, "worker_idle").await.is_empty()
    })
    .await;
    assert_eq!(rig.events(&rig.worker, "unreported_pr").await.len(), 1);
    assert_eq!(rig.item().await.phase_text(), "implement");

    let report = json!({"number": 41});
    rig.call(&rig.worker, "report_pr", report).await.unwrap();
    until("the item is in CI", 30, async || {
        rig.item().await.phase_text() == "ci"
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_draft_is_monitored_without_a_word_to_the_worker() {
    let rig = Rig::start("A clear daytime sky is blue.").await;
    rig.pull_request(42, true).await;
    rig.end_turns();
    until("the coordinator is told", 120, async || {
        !rig.events(SESSION, "worker_idle").await.is_empty()
    })
    .await;
    assert!(rig.monitored(42).await);
    assert!(rig.events(&rig.worker, "unreported_pr").await.is_empty());
    assert_eq!(rig.item().await.phase_text(), "implement");
}

/// #2901: the question is told at once, and neither the idle notice nor the pull request after it.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_reaches_the_coordinator_at_once_and_alone() {
    let log = mcp::log();
    let question = "Should I also migrate the old records?";
    let rig = Rig::start(&format!("It is built.\n\n{question}")).await;
    rig.pull_request(43, false).await;
    rig.end_turns();
    // Reading takes nothing from the inbox: an event stays until it is acknowledged.
    until("the question is told", 10, async || {
        !rig.events(SESSION, "worker_question").await.is_empty()
    })
    .await;
    let told = rig.events(SESSION, "worker_question").await;
    let body: Value = serde_json::from_str(&told[0]).unwrap();
    assert_eq!(body["question"], json!(question));
    assert_eq!(body["task"], json!(rig.task));

    tokio::time::sleep(Duration::from_secs(40)).await;
    assert_eq!(rig.events(SESSION, "worker_question").await.len(), 1);
    assert!(rig.events(SESSION, "worker_idle").await.is_empty());
    assert!(rig.events(&rig.worker, "unreported_pr").await.is_empty());

    let answer = json!({"session": rig.worker, "text": "Yes, migrate them."});
    rig.call(SESSION, "send_session_input", answer)
        .await
        .unwrap();
    until("the next question is told", 10, async || {
        rig.events(SESSION, "worker_question").await.len() == 2
    })
    .await;
    let log = String::from_utf8_lossy(&log.lock().unwrap()).into_owned();
    assert!(!log.is_empty());
    assert!(!log.contains(question), "the question is in the log");
}
