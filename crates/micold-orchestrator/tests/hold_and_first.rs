//! #2956: put a task on hold, resume it and run one task first, over the real sockets: an orchestrator,
//! a daemon linked to it that starts a real process per worker, and the user over `/api/ws`. Its own
//! target: the stand-in CLI and the variables below hold for the whole process.
// unix-only: the link is a Unix socket and the workers' processes are looked at by pid.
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

use micold_core::coordination::board::ItemState;
use micold_core::coordination::coordinator_pod::{Placement, PodState};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::UnitStore;
use micold_daemon::platform::state::DaemonState;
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
use ws_support::{fast, Api};

const PROJECT: &str = "remote:github.com/octo/repo";
/// The coordinator's session: no process stands behind it, the tests call its tools.
const SESSION: &str = "7b1f3a52-0000-4000-8000-000000000001";
/// The worker's turn: it runs a child process and never ends by itself.
const TURN: &str = "initialize\nawait-stdin\nrun sleep 3000 & echo $! > child-record; wait\n";

/// The address of this process's fake GitHub; the orchestrators here read it every second.
fn github() -> SocketAddr {
    static AT: OnceLock<SocketAddr> = OnceLock::new();
    *AT.get_or_init(|| {
        // It serves until the process ends, so its repository is kept for the next run.
        let repos = Path::new(env!("CARGO_TARGET_TMPDIR")).join("hold_and_first");
        fake_github::seed_repo(&repos, "octo/repo");
        let base = fake_github::start(&repos, true).base;
        std::env::set_var(API_URL_ENV, &base);
        std::env::set_var(POLL_ENV, "1");
        base.trim_start_matches("http://").parse().unwrap()
    })
}

/// One project with one coordinator, on one daemon with room.
struct Rig {
    api: Api,
    daemon: Daemon,
    home: tempfile::TempDir,
}

/// A worker's process and the child of its turn, as they recorded themselves.
#[derive(Debug, PartialEq, Eq)]
struct Pids(i32, i32);

impl Pids {
    fn read(dir: &Path) -> Option<Self> {
        let pid = |name| {
            let text = std::fs::read_to_string(dir.join(name)).ok()?;
            text.trim().parse().ok()
        };
        Some(Self(pid("pid-record")?, pid("child-record")?))
    }

    fn alive(&self) -> bool {
        [self.0, self.1].into_iter().any(runs)
    }
}

/// Whether process `pid` runs; one that ended and was not waited for does not.
fn runs(pid: i32) -> bool {
    let out = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .expect("ps runs");
    let stat = String::from_utf8_lossy(&out.stdout);
    !stat.trim().is_empty() && !stat.trim().starts_with('Z')
}

impl Rig {
    async fn start() -> Self {
        fake_stream_cli();
        github();
        let home = tempfile::tempdir().unwrap();
        let repo = home.path().join("p");
        std::fs::create_dir(&repo).unwrap();
        mcp::init_repo(&repo);
        structured::stream_script(&repo, TURN);
        mcp::git(&repo, &["add", "-f", ".fake-stream"]);
        mcp::git(&repo, &["commit", "-q", "-m", "the stand-in's turn"]);
        let origin = "https://github.com/octo/repo.git";
        mcp::git(&repo, &["remote", "add", "origin", origin]);

        let api = Api::start_with_tokens(fast(), |_, _| {}).await;
        let state = mcp::state_over(vec![(repo, true, vec![])], home.path());
        let daemon = link(&api, state).await;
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
        let made = ws
            .ask(json!({"id": 1, "type": "create_coordinator", "name": "api", "projects": [PROJECT]}))
            .await;
        let coordinator = made["coordinator"]["id"].as_str().unwrap().to_owned();
        let rig = Self { api, daemon, home };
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
        rig
    }

    /// `read` over the running orchestrator's database, off the async runtime.
    async fn stored<T: Send + 'static>(
        &self,
        read: impl FnOnce(Arc<StoreHandle>) -> T + Send + 'static,
    ) -> T {
        let dir = Arc::clone(&self.api.orchestrator.dir);
        tokio::task::spawn_blocking(move || read(StoreHandle::open_sqlite(dir.path()).unwrap()))
            .await
            .unwrap()
    }

    async fn call(&self, tool: &str, args: Value) -> Result<Value, String> {
        let gateway = self.daemon.state.peer_gateway().expect("a linked daemon");
        let answer = gateway
            .coordinator_call(SESSION.to_owned(), tool.to_owned(), args.to_string())
            .await;
        match answer {
            Ok(text) => Ok(serde_json::from_str(&text).unwrap()),
            Err(refused) => Err(format!("{}: {}", refused.code, refused.message)),
        }
    }

    async fn enqueue(&self, title: &str) -> String {
        let args = json!({"project": PROJECT, "title": title, "brief": "go"});
        let made = self.call("enqueue_task", args).await.unwrap();
        made["id"].as_str().unwrap().to_owned()
    }

    /// The coordinator starts `task`; the folder its worker runs in.
    async fn start_worker(&self, task: &str) -> PathBuf {
        let mut last = String::new();
        // The daemon's first facts are what gives it room.
        for _ in 0..200 {
            match self.call("start_task", json!({"task": task})).await {
                Ok(_) => return self.folder(task).await,
                Err(refused) => last = refused,
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("{task} was not started: {last}");
    }

    async fn item(&self, task: &str) -> StoredTask {
        let task = task.to_owned();
        self.stored(move |db| {
            let store = SqlQueueStore::new(db, TenantId::default());
            store.get(&task).unwrap().unwrap()
        })
        .await
    }

    /// The session of `task`'s worker.
    async fn session(&self, task: &str) -> String {
        let unit = self.item(task).await.unit.expect("a started task");
        self.stored(move |db| {
            let units = SqlUnitStore::new(db, TenantId::default()).units().unwrap();
            let unit = units.into_iter().find(|u| u.record.id.as_str() == unit);
            unit.unwrap().session_id.unwrap()
        })
        .await
    }

    async fn snapshot(&self) -> Value {
        let mut ws = self.api.client().await;
        ws.ask(json!({"id": 91, "type": "subscribe"})).await["snapshot"].clone()
    }

    async fn folder(&self, task: &str) -> PathBuf {
        let session = self.session(task).await;
        for _ in 0..200 {
            let snapshot = self.snapshot().await;
            let of = |list: &str, id: &Value| {
                let rows = snapshot[list].as_array().unwrap().iter();
                rows.clone().find(|row| row["id"] == *id).cloned()
            };
            let at =
                of("sessions", &json!(session)).and_then(|s| of("locations", &s["location_id"]));
            if let Some(branch) = at.and_then(|l| l["branch"].as_str().map(str::to_owned)) {
                return worktree(&self.home.path().join("p"), &branch);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the session of {task} is not listed");
    }

    /// The order `kind` of the user about `task`.
    async fn order(&self, kind: &str, task: &str) {
        let mut ws = self.api.client().await;
        let answer = ws.ask(json!({"id": 5, "type": kind, "task": task})).await;
        assert_ne!(answer["type"], "error", "{answer}");
    }
}

/// `state` linked as `d1`, with room for a worker however busy the machine of the test is: the start
/// gate reads the host's own load.
async fn link(api: &Api, state: Arc<DaemonState>) -> Daemon {
    let room = "id = \"d1\"\n[session.start_gate]\nmax_load = 1000000.0\n";
    state.set_config(mcp::host_config(room));
    let daemon = Daemon::link_state(&api.orchestrator, "d1", state);
    daemon.listed_online(&api.orchestrator).await;
    until("the gateway is installed", 10, async || {
        daemon.state.peer_gateway().is_some()
    })
    .await;
    daemon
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
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The processes of the worker in `dir`, once its turn runs.
async fn at_work(dir: &Path) -> Pids {
    until("the worker's turn runs its child", 30, async || {
        Pids::read(dir).is_some_and(|p| runs(p.0) && runs(p.1))
    })
    .await;
    Pids::read(dir).unwrap()
}

/// What the stand-in in `dir` was started with that names a conversation.
fn conversation(dir: &Path) -> String {
    let argv = structured::record(dir, "argv-record");
    let mut args = argv.lines();
    args.find(|a| matches!(*a, "--session-id" | "--resume"));
    args.next().expect("a conversation").to_owned()
}

fn holds_slot(item: &StoredTask) -> bool {
    matches!(&item.place, ItemState::Open(open) if open.holds_slot())
}

/// US1, E1: the held worker's turn is cut off with everything it runs, its slot is free, and a resume
/// goes on in the same conversation, once, with its files as they were.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_worker_stops_and_the_same_conversation_goes_on_after_the_resume() {
    let rig = Rig::start().await;
    let task = rig.enqueue("Fix the login").await;
    let dir = rig.start_worker(&task).await;
    let before = at_work(&dir).await;
    let talked = conversation(&dir);
    std::fs::write(dir.join("draft.txt"), "half a thought").unwrap();
    let phase = rig.item(&task).await.phase_text().to_owned();

    rig.order("hold_task", &task).await;
    assert!(!holds_slot(&rig.item(&task).await), "the count is free");
    until("the held worker's processes are gone", 30, async || {
        !before.alive()
    })
    .await;
    // Nothing starts it again: two looks at the sessions and more go by.
    tokio::time::sleep(Duration::from_secs(12)).await;
    assert_eq!(structured::starts(&dir), 1);
    let held = rig.item(&task).await;
    assert!(held.hold.is_some());
    assert_eq!(held.phase_text(), phase);

    std::fs::remove_file(dir.join("child-record")).unwrap();
    rig.order("resume_task", &task).await;
    let after = at_work(&dir).await;
    assert_ne!(after, before);
    assert_eq!(conversation(&dir), talked);
    assert_eq!(structured::starts(&dir), 2);
    let draft = std::fs::read_to_string(dir.join("draft.txt")).unwrap();
    assert_eq!(draft, "half a thought");
    let item = rig.item(&task).await;
    assert!(item.hold.is_none() && holds_slot(&item));
}
