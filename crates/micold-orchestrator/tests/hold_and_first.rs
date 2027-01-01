//! #2956: put a task on hold, resume it and run one task first, over the real sockets: an orchestrator,
//! a daemon linked to it that starts a real process per worker, and the user over `/api/ws`. Its own
//! target: the stand-in CLI and the variables below hold for the whole process.
// unix-only: the link is a Unix socket and the workers' processes are looked at by pid.
#![cfg(unix)]

#[path = "hold_and_first/auto_fix_e2e.rs"]
mod auto_fix_e2e;
#[path = "../../micold-daemon/tests/support/conn.rs"]
mod conn;
#[path = "support/linked_daemon.rs"]
mod linked_daemon;
#[path = "../../micold-daemon/tests/support/mcp.rs"]
mod mcp;
#[path = "hold_and_first/settings_e2e.rs"]
mod settings_e2e;
#[path = "../../micold-daemon/tests/support/structured.rs"]
mod structured;
#[path = "orchestrator/support.rs"]
mod support;
#[path = "orchestrator/ws_support.rs"]
mod ws_support;

use std::ffi::OsString;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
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
use ws_support::{fast, http_post, Api};

const PROJECT: &str = "remote:github.com/octo/repo";
/// The coordinator's session: no process stands behind it, the tests call its tools.
const SESSION: &str = "7b1f3a52-0000-4000-8000-000000000001";
/// The worker's turn: it runs a child process and never ends by itself.
const TURN: &str = "initialize\nawait-stdin\nrun sleep 3000 & echo $! > child-record; wait\n";

/// The address of this process's fake GitHub; the orchestrators here read it every second.
fn github() -> SocketAddr {
    static AT: OnceLock<SocketAddr> = OnceLock::new();
    *AT.get_or_init(|| {
        // Each test may be a process of its own, so each process seeds a repository of its own.
        let repos = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("hold_and_first-{}", std::process::id()));
        fake_github::seed_review_skipped(&repos, "octo/repo");
        let base = fake_github::start(&repos, true).base;
        std::env::set_var(API_URL_ENV, &base);
        std::env::set_var(POLL_ENV, "1");
        base.trim_start_matches("http://").parse().unwrap()
    })
}

/// The files of an orchestrator's database at this build's schema, made once per process. A rig
/// starts on a copy: when every rig applies the migrations itself, those that start side by side
/// hold each other up inside SQLite for longer than the harness waits for the socket (#3283).
fn migrated() -> &'static [(OsString, Vec<u8>)] {
    static FILES: OnceLock<Vec<(OsString, Vec<u8>)>> = OnceLock::new();
    FILES.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        // Closed at once, which writes the write-ahead log into the database.
        drop(StoreHandle::open_sqlite(dir.path()).unwrap());
        std::fs::read_dir(dir.path().join("orchestrator"))
            .unwrap()
            .map(|file| {
                let file = file.unwrap();
                (file.file_name(), std::fs::read(file.path()).unwrap())
            })
            .collect()
    })
}

/// Puts [`migrated`] into `data_dir`, which has no database yet.
fn seed_database(data_dir: &Path) {
    let dir = data_dir.join("orchestrator");
    micold_core::platform::owner_only::ensure_dir(&dir).unwrap();
    for (name, bytes) in migrated() {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
}

/// One project with one coordinator, on one daemon with room.
struct Rig {
    api: Api,
    daemon: Daemon,
    home: tempfile::TempDir,
    /// The number of this rig's pull request. The fake GitHub is one per process and knows a pull
    /// request by repository and number, so tests that run side by side must not share one (#3257).
    pull: u64,
    /// The test's own view of the orchestrator's database, opened at its first read and kept:
    /// [`until`] reads every 100 ms, and an open builds a runtime and a pool and checks every
    /// migration, which starved the rigs of the other tests of CPU (#3420).
    db: OnceLock<Arc<StoreHandle>>,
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

        let api = Api::start_with_tokens(fast(), |dir, _| seed_database(dir)).await;
        let state = mcp::state_over(vec![(repo, true, vec![])], home.path());
        support::keeps_flows(&state, home.path());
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
        static PULL: AtomicU64 = AtomicU64::new(1);
        let pull = PULL.fetch_add(1, Ordering::Relaxed);
        let rig = Self {
            api,
            daemon,
            home,
            pull,
            db: OnceLock::new(),
        };
        rig.coordinator("api", SESSION).await;
        rig
    }

    /// Makes the coordinator `name`, which runs in `session`.
    async fn coordinator(&self, name: &str, session: &str) -> String {
        let make = json!({"id": 1, "type": "create_coordinator", "name": name,
            "projects": [PROJECT]});
        let made = self.api.client().await.ask(make).await;
        let coordinator = made["coordinator"]["id"].as_str().unwrap().to_owned();
        self.runs(&coordinator, session, PodState::Running).await;
        coordinator
    }

    /// The runtime of `coordinator` is in `state`.
    async fn runs(&self, coordinator: &str, session: &str, state: PodState) {
        let (coordinator, session) = (coordinator.to_owned(), session.to_owned());
        self.stored(move |db| {
            SqlCoordinatorRuntimeStore::new(db, TenantId::default())
                .put(&RuntimeRow {
                    coordinator,
                    placement: Placement::None,
                    state,
                    cause: None,
                    cause_detail: None,
                    instance: None,
                    attempts: 0,
                    series_started_at: 100,
                    running_since: Some(101),
                    session: Some(session),
                    last_briefing: None,
                    unlinked_since: None,
                    updated_at: 101,
                })
                .unwrap();
        })
        .await;
    }

    /// Sets the project's own rules of the board.
    async fn kanban(&self, own: Value) {
        let mut ws = self.api.client().await;
        let patch = json!({"id": 4, "type": "update_project", "project": PROJECT,
            "patch": {"kanban": own}});
        let saved = ws.ask(patch).await;
        assert_eq!(saved["type"], "project_registry", "{saved}");
    }

    /// The user runs `task` first and holds `picks` for it.
    async fn run_first(&self, task: &str, picks: &[&str]) {
        let order = json!({"id": 5, "type": "run_task_first", "task": task, "hold": picks});
        let answer = self.api.client().await.ask(order).await;
        assert_eq!(answer["type"], "task", "{answer}");
    }

    /// The orchestrator ends and another one starts on the same data; the daemon links to it.
    async fn restart(self) -> Self {
        let Self {
            api,
            daemon,
            home,
            pull,
            ..
        } = self;
        let state = Arc::clone(&daemon.state);
        daemon.end().await;
        let dir = api.stop().await;
        let api = Api::start_tokens_in(dir, fast(), |_, _| {}).await;
        let daemon = link(&api, state).await;
        Self {
            api,
            daemon,
            home,
            pull,
            db: OnceLock::new(),
        }
    }

    /// `read` over the running orchestrator's database, off the async runtime.
    async fn stored<T: Send + 'static>(
        &self,
        read: impl FnOnce(Arc<StoreHandle>) -> T + Send + 'static,
    ) -> T {
        let (dir, kept) = (
            Arc::clone(&self.api.orchestrator.dir),
            self.db.get().cloned(),
        );
        let (db, answer) = tokio::task::spawn_blocking(move || {
            let db = kept.unwrap_or_else(|| StoreHandle::open_sqlite(dir.path()).unwrap());
            (Arc::clone(&db), read(db))
        })
        .await
        .unwrap();
        // Of two first reads side by side, one handle is kept and the other dropped.
        let _ = self.db.set(db);
        answer
    }

    /// The coordinator calls `tool`.
    async fn call(&self, tool: &str, args: Value) -> Result<Value, String> {
        self.call_as(SESSION, tool, args).await
    }

    /// The agent of `session` calls `tool`.
    async fn call_as(&self, session: &str, tool: &str, args: Value) -> Result<Value, String> {
        let gateway = self.daemon.state.peer_gateway().expect("a linked daemon");
        let answer = gateway
            .coordinator_call(session.to_owned(), tool.to_owned(), args.to_string())
            .await;
        match answer {
            Ok(text) => Ok(serde_json::from_str(&text).unwrap()),
            Err(refused) => Err(format!("{}: {}", refused.code, refused.message)),
        }
    }

    async fn enqueue(&self, title: &str) -> String {
        self.enqueue_as(SESSION, title).await
    }

    async fn enqueue_as(&self, session: &str, title: &str) -> String {
        let args = json!({"project": PROJECT, "title": title, "brief": "go"});
        let made = self.call_as(session, "enqueue_task", args).await.unwrap();
        made["id"].as_str().unwrap().to_owned()
    }

    /// The coordinator starts `task`; the folder its worker runs in.
    async fn start_worker(&self, task: &str) -> PathBuf {
        self.start_worker_as(SESSION, task).await
    }

    /// The coordinator of `session` starts `task`; the folder its worker runs in.
    async fn start_worker_as(&self, session: &str, task: &str) -> PathBuf {
        let mut last = String::new();
        // The daemon's first facts are what gives it room.
        for _ in 0..200 {
            let args = json!({"task": task});
            match self.call_as(session, "start_task", args).await {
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

    /// The messages of the worker of `task`, which it reads now: the event, none for an
    /// answer, and the body.
    async fn reads(&self, task: &str) -> Vec<(String, String)> {
        let session = self.session(task).await;
        let read = self.call_as(&session, "read_inbox", json!({})).await;
        let read = read.unwrap();
        let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        let of = |m: &Value| (text(&m["type"]), text(&m["body"]));
        let lists = ["answers", "events"].map(|list| read[list].as_array().unwrap());
        lists.into_iter().flatten().map(of).collect()
    }

    /// The bodies of the `resumed` messages that the worker of `task` has to read.
    async fn resumed(&self, task: &str) -> Vec<Value> {
        let read = self.reads(task).await.into_iter();
        read.filter(|(kind, _)| kind == "resumed")
            .map(|(_, body)| serde_json::from_str(&body).unwrap())
            .collect()
    }

    /// Waits until the worker of `task` is told once that its task goes on.
    async fn told_once(&self, task: &str) -> Value {
        until("the worker is told of the resume", 30, async || {
            !self.resumed(task).await.is_empty()
        })
        .await;
        let mut told = self.resumed(task).await;
        assert_eq!(told.len(), 1, "{told:?}");
        told.remove(0)
    }

    /// Scripts pull request `number` with `more` beside its head and its one check, which ends as
    /// `conclusion` (still runs for none).
    async fn checks(&self, number: u64, head: &str, conclusion: Option<&str>, more: Value) {
        let status = conclusion.map_or("IN_PROGRESS", |_| "COMPLETED");
        let mut script = json!({"repo": "octo/repo", "number": number, "head": head, "checks": [
            {"name": "build", "status": status, "conclusion": conclusion, "started": head,
             "url": "https://ci/1"}]});
        for (key, value) in more.as_object().into_iter().flatten() {
            script[key] = value.clone();
        }
        let (status, _, body) = http_post(github(), "/__pr", None, &script.to_string()).await;
        assert_eq!(status, 200, "{body}");
    }

    /// The worker of `task` plans, implements and reports pull request `number`: the item is in CI.
    async fn to_ci(&self, task: &str, number: u64) {
        let session = self.session(task).await;
        if self.item(task).await.phase_text() == "plan" {
            let plan = json!({"plan": "first this"});
            self.call_as(&session, "record_plan", plan).await.unwrap();
        }
        self.checks(number, "h1", None, Value::Null).await;
        let report = json!({"number": number});
        self.call_as(&session, "report_pr", report).await.unwrap();
        until("the item is in CI", 20, async || {
            self.item(task).await.phase_text() == "ci"
        })
        .await;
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

/// #3420: however often a test looks at the database, it opens it once.
#[tokio::test(flavor = "multi_thread")]
async fn a_rig_reads_its_database_through_one_handle() {
    let rig = Rig::start().await;
    let first = rig.stored(|db| db).await;
    let second = rig.stored(|db| db).await;
    assert!(
        Arc::ptr_eq(&first, &second),
        "each read opened the database"
    );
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
    let told = rig.told_once(&task).await;
    assert_eq!(told["cause"], "goes_on");
    assert_eq!(told["cut_off"], true);
}

/// US2, E1: the first task gets the room of the one that is held for it, before the others and without
/// auto-start, and the held one waits for a person's resume.
#[tokio::test(flavor = "multi_thread")]
async fn a_first_task_starts_in_the_place_of_the_held_one_which_stays_on_hold() {
    let rig = Rig::start().await;
    rig.kanban(json!({"limits": {"plan": 1, "implement": 1}}))
        .await;
    let a = rig.enqueue("Paging").await;
    let dir = rig.start_worker(&a).await;
    let before = at_work(&dir).await;
    let b = rig.enqueue("Search").await;
    let c = rig.enqueue("Fix the checks").await;

    let ask = json!({"id": 8, "type": "get_first_room", "task": c});
    let room = rig.api.client().await.ask(ask).await["room"].clone();
    assert_eq!(room["full"][0]["room"]["phase"], "plan", "{room}");
    assert_eq!(room["full"][0]["short"], 1, "{room}");
    assert_eq!(room["takers"][0]["task"], *a, "{room}");
    assert_eq!(room["takers"][0]["frees"], json!([0]), "{room}");

    rig.run_first(&c, &[&a]).await;
    until("the held worker's processes are gone", 30, async || {
        !before.alive()
    })
    .await;
    until("the first task's worker runs", 60, async || {
        rig.item(&c).await.unit.is_some()
    })
    .await;
    assert!(rig.item(&b).await.unit.is_none(), "it waits for its turn");
    at_work(&rig.folder(&c).await).await;

    rig.to_ci(&c, rig.pull).await;
    let held = rig.item(&a).await;
    assert_eq!(held.hold.unwrap().for_task.as_deref(), Some(&*c));
    assert_eq!(structured::starts(&dir), 1);
    std::fs::remove_file(dir.join("child-record")).unwrap();
    rig.order("resume_task", &a).await;
    at_work(&dir).await;
    assert!(holds_slot(&rig.item(&a).await));
}

/// US2, E3: a hold and a mark outlast the orchestrator, and the marked task starts once room frees.
#[tokio::test(flavor = "multi_thread")]
async fn a_hold_and_a_first_mark_survive_a_restart() {
    let rig = Rig::start().await;
    rig.kanban(json!({"limits": {"plan": 1}})).await;
    let a = rig.enqueue("Paging").await;
    let dir = rig.start_worker(&a).await;
    let before = at_work(&dir).await;
    rig.order("hold_task", &a).await;
    let b = rig.enqueue("Search").await;
    let taken = rig.start_worker(&b).await;
    let working = at_work(&taken).await;
    let c = rig.enqueue("Fix the checks").await;
    rig.run_first(&c, &[]).await;
    until("the held worker's processes are gone", 30, async || {
        !before.alive()
    })
    .await;

    let rig = rig.restart().await;
    tokio::time::sleep(Duration::from_secs(12)).await;
    assert!(rig.item(&a).await.hold.is_some());
    assert_eq!(structured::starts(&dir), 1, "nobody started it");
    let first = rig.item(&c).await;
    assert!(first.first.is_some() && first.unit.is_none());
    assert!(working.alive());
    rig.order("hold_task", &b).await;
    until("the first task's worker runs", 60, async || {
        rig.item(&c).await.unit.is_some()
    })
    .await;
    assert!(rig.item(&a).await.hold.is_some());
}

/// FR-018: what a first task lacks reaches a client that has the board open, also when no task moved.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_hears_of_a_change_of_what_a_first_task_lacks() {
    const OTHER: &str = "7b1f3a52-0000-4000-8000-000000000002";
    let rig = Rig::start().await;
    let web = rig.coordinator("web", OTHER).await;
    rig.kanban(json!({"limits": {"plan": 1}})).await;
    rig.start_worker(&rig.enqueue("Paging").await).await;
    let first = rig.enqueue_as(OTHER, "First").await;
    rig.run_first(&first, &[]).await;
    let mut ws = rig.api.client().await;
    let subscribe = json!({"id": 1, "type": "subscribe"});
    let seen = ws.ask(subscribe).await["snapshot"]["tasks"].clone();
    let row = seen.as_array().unwrap().iter().find(|t| t["id"] == *first);
    let mut row = row.cloned().unwrap_or_default();
    lacks(&mut ws, &first, &mut row, "room").await;

    rig.runs(&web, OTHER, PodState::Failed).await;
    lacks(&mut ws, &first, &mut row, "coordinator_stopped").await;
}

/// Waits until the board that `ws` holds says that `task`, whose row there is `row`, lacks `cause`.
/// A new subscriber's snapshot may be a list of the board from before the last call (the feed lists
/// by itself), so what it misses follows as changes.
async fn lacks(ws: &mut ws_support::Ws, task: &str, row: &mut Value, cause: &str) {
    let told = tokio::time::timeout(Duration::from_secs(5), async {
        while row["first"]["lacks"]["cause"] != cause {
            for change in ws.changes().await {
                let value = &change["entity"]["value"];
                if change["entity"]["type"] == "task" && value["id"] == task {
                    *row = value.clone();
                }
            }
        }
    });
    let told = told.await;
    assert!(told.is_ok(), "the client is not told of {cause}: {row}");
}

/// US2, E4: two coordinators that ask all the time and auto-start never get the room of a first task.
#[tokio::test(flavor = "multi_thread")]
async fn a_first_task_gets_the_room_before_every_coordinator_that_asks() {
    const OTHER: &str = "7b1f3a52-0000-4000-8000-000000000002";
    let rig = Rig::start().await;
    rig.coordinator("web", OTHER).await;
    rig.kanban(json!({"limits": {"plan": 1}, "rules": {"auto_start": true}}))
        .await;
    let mut has = rig.enqueue("Round 0").await;
    until("auto-start starts the only task", 30, async || {
        rig.item(&has).await.unit.is_some()
    })
    .await;
    let mine = rig.enqueue("Mine").await;
    let theirs = rig.enqueue_as(OTHER, "Theirs").await;
    let codes = std::sync::Mutex::new(std::collections::BTreeSet::new());
    let asks = async |session: &str, task: &str| loop {
        let refused = rig.call_as(session, "start_task", json!({"task": task}));
        let refused = refused.await.expect_err("the room is the first task's");
        let code = refused.split(':').next().unwrap_or_default().to_owned();
        codes.lock().unwrap().insert(code);
        tokio::time::sleep(Duration::from_millis(5)).await;
    };
    let rounds = async {
        for round in 1..=20 {
            let first = rig.enqueue(&format!("Round {round}")).await;
            rig.run_first(&first, &[&has]).await;
            until("the first task has its worker", 60, async || {
                rig.item(&first).await.unit.is_some()
            })
            .await;
            has = first;
        }
    };
    tokio::select! {
        () = asks(SESSION, &mine) => unreachable!(),
        () = asks(OTHER, &theirs) => unreachable!(),
        () = rounds => {}
    }
    for task in [&mine, &theirs] {
        assert!(rig.item(task).await.unit.is_none());
    }
    let mut codes = codes.into_inner().unwrap();
    // A loaded machine may not finish a check of the flow in time: such a start takes nothing either.
    codes.remove("flow_unreadable");
    let known = ["kept_for_first", "no_capacity"].map(str::to_owned);
    assert_eq!(codes, known.into());
}

/// US3, E2: checks that fail and a review that asks for changes during the hold start nobody and count
/// nothing; the resume brings the task back once, and one message says both.
#[tokio::test(flavor = "multi_thread")]
async fn a_failure_during_a_hold_brings_the_task_back_once_after_the_resume() {
    let rig = Rig::start().await;
    let task = rig.enqueue("Fix the login").await;
    let dir = rig.start_worker(&task).await;
    let before = at_work(&dir).await;
    rig.to_ci(&task, rig.pull).await;
    rig.order("hold_task", &task).await;
    until("the held worker's processes are gone", 30, async || {
        !before.alive()
    })
    .await;

    let url = format!("https://github.com/octo/repo/pull/{}#r1", rig.pull);
    let review = json!({"review": "CHANGES_REQUESTED", "reviews": [
        {"id": "r1", "state": "CHANGES_REQUESTED", "url": url,
         "submittedAt": "2026-01-01T00:00:00Z", "commit": {"oid": "h1"},
         "author": {"login": "ada"}}]});
    rig.checks(rig.pull, "h1", Some("FAILURE"), review).await;
    until("the board shows what was read", 20, async || {
        let ItemState::Open(open) = rig.item(&task).await.place else {
            panic!("the task is over");
        };
        open.want.is_some()
    })
    .await;
    tokio::time::sleep(Duration::from_secs(12)).await;
    let item = rig.item(&task).await;
    assert_eq!((item.phase_text(), item.bounces), ("ci", 0));
    assert_eq!(structured::starts(&dir), 1);
    let read = rig.reads(&task).await;
    let back = |(kind, _): &(String, String)| ["returned", "resumed"].contains(&&**kind);
    assert!(!read.iter().any(back), "{read:?}");
    let inbox = rig.call("read_inbox", json!({})).await.unwrap();
    assert!(!inbox.to_string().contains("ci_failed"), "{inbox}");

    std::fs::remove_file(dir.join("child-record")).unwrap();
    rig.order("resume_task", &task).await;
    at_work(&dir).await;
    let item = rig.item(&task).await;
    assert_eq!((item.phase_text(), item.bounces), ("implement", 1));
    let told = rig.told_once(&task).await;
    assert_eq!(told["bounces"], 1);
    assert_eq!(told["prs"][0]["checks"][0]["name"], "build", "{told}");
    assert_eq!(told["prs"][0]["review"], url, "{told}");
}

/// US3, E5: nobody drives a held worker by hand, and what is said to it is read once it goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_worker_is_driven_by_nobody_and_reads_later_what_was_said() {
    let rig = Rig::start().await;
    let task = rig.enqueue("Fix the login").await;
    let dir = rig.start_worker(&task).await;
    let before = at_work(&dir).await;
    let session = rig.session(&task).await;
    let question = json!({"subject": "which way", "request_id": "q-e5"});
    rig.call_as(&session, "ask_coordinator", question)
        .await
        .unwrap();
    let mut ws = rig.api.client().await;
    let snapshot = rig.snapshot().await;
    let mut sessions = snapshot["sessions"].as_array().unwrap().iter();
    let location = sessions.find(|s| s["id"] == json!(session)).unwrap()["location_id"].clone();
    let mut locations = snapshot["locations"].as_array().unwrap().iter();
    let project = locations.find(|l| l["id"] == location).unwrap()["project_id"].clone();
    // A message that waits when the hold comes (#3001 E8).
    let sent = ws
        .ask(
            json!({"id": 2, "type": "send_prompt", "daemon": "d1", "session": session,
            "text": "waits behind the turn"}),
        )
        .await;
    assert_eq!(sent["type"], "ok", "{sent}");
    rig.order("hold_task", &task).await;
    // Its last turn may not be over yet: what it says does not count.
    let done = json!({"outcome": "succeeded"});
    let refused = rig.call_as(&session, "report_done", done).await;
    assert!(refused.unwrap_err().starts_with("on_hold"));
    until("the held worker's processes are gone", 30, async || {
        !before.alive()
    })
    .await;

    let open = json!({"id": 3, "type": "open_transcript", "daemon": "d1", "project": project,
        "session": session});
    let held = ws.ask(open.clone()).await["input"].clone();
    assert_eq!(held["queue"][0]["text"], "waits behind the turn", "{held}");
    let entry = held["queue"][0]["id"].clone();
    for ask in [
        json!({"id": 5, "type": "send_review", "daemon": "d1", "project": project,
            "location": location}),
        json!({"id": 6, "type": "send_prompt", "daemon": "d1", "session": session,
            "text": "go", "images": []}),
        json!({"id": 7, "type": "restart_session", "daemon": "d1", "session": session}),
        json!({"id": 8, "type": "release_queue", "daemon": "d1", "session": session}),
        json!({"id": 9, "type": "edit_queued", "daemon": "d1", "session": session,
            "entry": entry, "text": "go", "keep": [], "pictures": 0}),
    ] {
        let answer = ws.ask(ask.clone()).await;
        assert_eq!(answer["type"], "error", "{ask}: {answer}");
        assert_eq!(answer["reason"], "on_hold", "{ask}: {answer}");
    }
    assert_eq!(ws.ask(open.clone()).await["input"], held);
    let removed = ws
        .ask(
            json!({"id": 10, "type": "remove_queued", "daemon": "d1", "session": session,
            "entry": entry}),
        )
        .await;
    assert_eq!(removed["type"], "ok", "{removed}");
    assert_eq!(ws.ask(open).await["input"]["queue"], json!([]));
    let worker = json!({"session": session, "text": "mind the tests"});
    let sent = rig.call("send_session_input", worker).await.unwrap();
    assert_eq!(sent["on_hold"], true, "{sent}");
    let answer = json!({"request_id": "q-e5", "text": "left"});
    let answered = rig.call("answer_question", answer).await.unwrap();
    assert_eq!(answered["on_hold"], true, "{answered}");
    tokio::time::sleep(Duration::from_secs(12)).await;
    assert_eq!(structured::starts(&dir), 1);

    std::fs::remove_file(dir.join("child-record")).unwrap();
    rig.order("resume_task", &task).await;
    at_work(&dir).await;
    rig.told_once(&task).await;
    assert_eq!(structured::starts(&dir), 2);
    let stdin = structured::stdin_lines(&dir).join("\n");
    assert!(!stdin.contains("waits behind the turn"), "{stdin}");
    let read = rig.reads(&task).await;
    let bodies: Vec<&str> = read.iter().map(|(_, body)| body.as_str()).collect();
    for said in ["mind the tests", "left"] {
        assert_eq!(bodies.iter().filter(|b| **b == said).count(), 1, "{read:?}");
    }
}

/// #3000: the web client's prompt and the agent tool that prompts the same session refuse alike,
/// with the daemon's own reason, for a prompt the daemon does not take.
#[tokio::test(flavor = "multi_thread")]
async fn the_web_client_and_the_agent_tools_refuse_a_prompt_alike() {
    let rig = Rig::start().await;
    let task = rig.enqueue("one").await;
    rig.start_worker(&task).await;
    let session = rig.session(&task).await;

    let mut ws = rig.api.client().await;
    let web = ws
        .ask(
            json!({"id": 8, "type": "send_prompt", "daemon": "d1", "session": session,
            "text": "/model"}),
        )
        .await;
    assert_eq!(web["reason"], "app_handled", "{web}");

    let agent = rig
        .call(
            "send_session_input",
            json!({"session": session, "text": "/model"}),
        )
        .await
        .unwrap_err();
    assert!(agent.starts_with("app_handled: "), "{agent}");
}

/// #3007: an order about a task or an answer to a question that cannot be is refused to a user in the
/// web client and to a coordinator alike: for the same reason, in the same words.
#[tokio::test(flavor = "multi_thread")]
async fn the_web_client_and_a_coordinator_are_refused_alike() {
    let rig = Rig::start().await;
    let running = rig.enqueue("runs").await;
    let session = rig.start_worker(&running).await;
    assert!(session.exists());
    let session = rig.session(&running).await;
    let over = rig.enqueue("over").await;
    rig.call("cancel_task", json!({"task": over}))
        .await
        .unwrap();
    let ask = json!({"subject": "Go on?", "request_id": "q1"});
    rig.call_as(&session, "ask_coordinator", ask).await.unwrap();
    let answer = json!({"request_id": "q1", "text": "yes"});
    rig.call("answer_question", answer.clone()).await.unwrap();

    let mut ws = rig.api.client().await;
    // Of the web client and of the coordinator's tools: the request, with the same arguments.
    for (web, tool, args, reason) in [
        (
            "cancel_queue_task",
            "cancel_task",
            json!({"task": running}),
            "task_running",
        ),
        (
            "reorder_queue_task",
            "reorder_task",
            json!({"task": running, "position": 0}),
            "task_running",
        ),
        (
            "cancel_queue_task",
            "cancel_task",
            json!({"task": over}),
            "task_finished",
        ),
        (
            "reorder_queue_task",
            "reorder_task",
            json!({"task": over, "position": 0}),
            "task_finished",
        ),
        (
            "hold_task",
            "hold_task",
            json!({"task": over}),
            "task_finished",
        ),
        (
            "resume_task",
            "resume_task",
            json!({"task": over}),
            "task_finished",
        ),
        (
            "clear_task_first",
            "clear_task_first",
            json!({"task": over}),
            "task_finished",
        ),
        (
            "run_task_first",
            "run_task_first",
            json!({"task": over, "hold": []}),
            "task_finished",
        ),
        (
            "run_task_first",
            "run_task_first",
            json!({"task": running, "hold": [running]}),
            "invalid_argument",
        ),
        (
            "answer_question",
            "answer_question",
            answer,
            "already_answered",
        ),
    ] {
        let mut request = args.clone();
        (request["id"], request["type"]) = (json!(9), json!(web));
        let told = ws.ask(request).await;
        assert_eq!(told["reason"], reason, "{web}: {told}");
        let message = told["message"].as_str().unwrap();
        let agent = rig.call(tool, args).await.unwrap_err();
        assert_eq!(agent, format!("{reason}: {message}"), "{tool}");
    }
}
