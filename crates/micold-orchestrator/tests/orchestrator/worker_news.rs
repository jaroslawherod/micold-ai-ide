//! #2995 FR-037, FR-038, SC-013: what happens to the workers on a daemon that holds several is shown in
//! `list_queue`, told to their coordinator, which runs on another daemon, and wakes it once each. A real
//! orchestrator, two real daemons and a real process for every session.
// unix-only: the fixtures run `git` and a fake CLI, and kill it by pid.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use micold_core::coordination::message::{inbox, MessageStore as _};
use micold_core::fleet::record::TenantId;
use micold_core::sessions::session::SessionId;
use micold_daemon::platform::state::DaemonState;
use micold_e2e::trackers::fake_github;
use micold_orchestrator::coordination::coordinator_runtime_store::SqlCoordinatorRuntimeStore;
use micold_orchestrator::coordination::messages_store::SqlMessageStore;
use micold_orchestrator::platform::ws::ApiOptions;
use serde_json::{json, Value};

use crate::coordinator_pods::read;
use crate::history::catalog;
use crate::linked_daemon::Daemon;
use crate::support::{children_quiet, offline_after_drop, Orchestrator};
use crate::worker_pods::{run_sql, A_MINUTE_AGO};
use crate::ws_coordinator_runtime::{area_of, create, runtime_store, start};
use crate::ws_support::{fast, Api};
use crate::{mcp, structured};

pub(super) const PROJECT: &str = "remote:github.com/acme/a";
/// A worker's turn, which does not end.
const TURN: &str = "initialize\nawait-stdin\npause 3000000\n";
/// The silent window of these workers, in seconds: longer than all that goes before the last one.
const SILENT: u64 = 150;

/// A coordinator on `d1`, in no turn, and its workers on `d2`.
pub(super) struct Crew {
    pub(super) api: Api,
    d1: Daemon,
    pub(super) d2: Daemon,
    /// Where the coordinator's session runs.
    area: PathBuf,
    session: String,
    /// The project's folder on `d2`.
    repo: PathBuf,
    /// The test dropped the link of `d2`.
    d2_gone: AtomicBool,
    _dir: tempfile::TempDir,
}

pub(super) async fn until(what: &str, mut holds: impl AsyncFnMut() -> bool) {
    let end = std::time::Instant::now() + Duration::from_secs(90);
    while !holds().await {
        assert!(std::time::Instant::now() < end, "not in time: {what}");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// Room for a worker, however busy the machine of the test is.
async fn link(orchestrator: &Orchestrator, id: &str, state: Arc<DaemonState>) -> Daemon {
    let room = format!("id = \"{id}\"\n[session.start_gate]\nmax_load = 1000000.0\n");
    state.set_config(mcp::host_config(&room));
    let daemon = Daemon::link_state(orchestrator, id, state);
    daemon.listed_online(orchestrator).await;
    until("the gateway is installed", async || {
        daemon.state.peer_gateway().is_some()
    })
    .await;
    daemon
}

impl Crew {
    async fn start() -> Self {
        Self::start_with(TURN).await
    }

    /// A crew whose workers run `turn`, a script of the stand-in.
    pub(super) async fn start_with(turn: &str) -> Self {
        crate::worker_pods::no_github();
        structured::fake_stream_cli();
        let dir = tempfile::tempdir().unwrap();
        let (data, repo) = (dir.path().join("data"), dir.path().join("p"));
        for made in [&data, &repo] {
            std::fs::create_dir_all(made).unwrap();
        }
        mcp::init_repo(&repo);
        structured::stream_script(&repo, turn);
        mcp::git(&repo, &["add", "-f", ".fake-stream"]);
        mcp::git(&repo, &["commit", "-q", "-m", "the stand-in's turn"]);
        let origin = "https://github.com/acme/a.git";
        mcp::git(&repo, &["remote", "add", "origin", origin]);

        // A start of a task reads the project's flow there.
        let remotes = dir.path().join("remotes");
        fake_github::seed_repo(&remotes, "acme/a");
        let options = ApiOptions {
            github_api: fake_github::start(&remotes, false).base,
            ..fast()
        };
        let api = Api::start_with_tokens(options, |_, _| {}).await;
        // The orchestrator's clock is a test's; the workers' is the daemon's, which is the machine's.
        let wall = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
        let clock = &api.orchestrator.clock;
        clock.advance(Duration::from_secs(wall - 1_700_000_000));

        let mut own = catalog(dir.path(), vec![]);
        own.set_daemon_id("d1".parse().unwrap());
        let own = Arc::new(DaemonState::new(own));
        own.set_pasted_data_dir(data.clone());
        let d1 = link(&api.orchestrator, "d1", own).await;
        let theirs = mcp::state_over(vec![(repo.clone(), true, vec![])], dir.path());
        super::support::keeps_flows(&theirs, dir.path());
        micold_daemon::platform::server::spawn_supervisor(Arc::clone(&theirs));
        // It ends a turn that the stand-in answered.
        micold_daemon::platform::server::spawn_input_driver(Arc::clone(&theirs));
        let d2 = link(&api.orchestrator, "d2", theirs).await;

        let mut ws = api.client().await;
        let tokens = ws
            .ask(
                json!({"id": 10, "type": "add_github_token", "name": "acme", "value": "fake-good-x",
                "owner": "acme"}),
            )
            .await;
        let saved = ws
            .ask(
                json!({"id": 11, "type": "update_project", "project": PROJECT, "patch": {
                "default_branch": "main", "token": tokens["tokens"][0]["id"],
                "git_identity": {"name": "Ada", "email": "ada@example.com"}}}),
            )
            .await;
        assert_eq!(saved["type"], "project_registry", "{saved}");
        let id = create(&mut ws, 12, "release", &[PROJECT]).await;
        // Its session answers every line that is typed, and its turn ends.
        let area = area_of(&data, &id);
        area.ensure("release").unwrap();
        let area = area.worktree();
        let turn = structured::fixture("text-turn.jsonl");
        structured::stream_script(&area, &format!("on-message {}\n", turn.display()));
        let started = start(&mut ws, 13, &id, "d1").await;
        let session = started["runtime"]["session"].as_str();
        let session = session.unwrap_or_else(|| panic!("{started}")).to_owned();
        Self {
            api,
            d1,
            d2,
            area,
            session,
            repo,
            d2_gone: AtomicBool::new(false),
            _dir: dir,
        }
    }

    /// The coordinator calls `tool`.
    pub(super) async fn call(&self, tool: &str, args: Value) -> Result<Value, String> {
        Self::ask(&self.d1, self.session.clone(), tool, args).await
    }

    /// The worker in `session` calls `tool`.
    pub(super) async fn worker_calls(
        &self,
        session: SessionId,
        tool: &str,
        args: Value,
    ) -> Result<Value, String> {
        Self::ask(&self.d2, session.to_string(), tool, args).await
    }

    async fn ask(
        daemon: &Daemon,
        session: String,
        tool: &str,
        args: Value,
    ) -> Result<Value, String> {
        let gateway = daemon.state.peer_gateway().expect("a linked daemon");
        let asked = gateway.coordinator_call(session, tool.to_owned(), args.to_string());
        match asked.await {
            Ok(text) => Ok(serde_json::from_str(&text).unwrap()),
            Err(refused) => Err(format!("{}: {}", refused.code, refused.message)),
        }
    }

    /// Seconds go by, few enough that the daemons stay online.
    pub(super) async fn passes(&self, seconds: u64) {
        let clock = &self.api.orchestrator.clock;
        for _ in 0..seconds / 3 {
            clock.advance(Duration::from_secs(3));
            tokio::time::sleep(Duration::from_millis(150)).await;
            // A busy machine answers late: an unheard daemon would be told as unreachable.
            until("the daemons answer", async || self.heard(5).await).await;
        }
    }

    /// Whether every daemon that is still linked is online and was heard within the last `seconds`.
    async fn heard(&self, seconds: i64) -> bool {
        let orchestrator = &self.api.orchestrator;
        use micold_orchestrator::platform::runtime::Clock as _;
        let now = i64::try_from(orchestrator.clock.wall_secs()).unwrap();
        let daemons = orchestrator.daemons().await;
        // One taken for offline is waited for too: going on would leave it there, and its workers
        // would be told as unreachable.
        let gone = self.d2_gone.load(Ordering::Relaxed);
        let mut linked = daemons.iter().filter(|d| !(gone && d["id"] == "d2"));
        linked.all(|d| d["health"] == "online" && d["last_seen"].as_i64().unwrap() >= now - seconds)
    }

    /// A new task whose worker is in its turn: the task, the worker's session and its folder.
    pub(super) async fn at_work(&self, title: &str) -> (String, SessionId, PathBuf) {
        let args = json!({"project": PROJECT, "title": title, "brief": "go"});
        let made = self.call("enqueue_task", args).await.unwrap();
        let task = made["id"].as_str().unwrap().to_owned();
        let (sessions, worktrees) = (self.sessions(), self.worktrees());
        // The daemon's first facts are what gives it room.
        let mut last = Ok(Value::Null);
        for _ in 0..200 {
            last = self.call("start_task", json!({"task": task})).await;
            if last.is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        last.expect("a started task");
        let mut now = self.sessions().into_iter();
        let session = now.find(|s| !sessions.contains(s)).unwrap();
        let mut now = self.worktrees().into_iter();
        let at = now.find(|w| !worktrees.contains(w)).unwrap();
        until("it is in its turn", async || {
            self.worker(&task).await["state"] == "working"
        })
        .await;
        crate::ws_stateless_restart::leave_conversation(&at, session.to_string().parse().unwrap());
        (task, session, at)
    }

    /// The sessions on `d2`.
    fn sessions(&self) -> Vec<SessionId> {
        let projects = self.d2.state.catalog_snapshot().projects;
        let all = projects.into_iter().flat_map(|p| p.sessions);
        all.map(|s| s.id).collect()
    }

    /// The worktrees of the project.
    fn worktrees(&self) -> Vec<PathBuf> {
        let out = std::process::Command::new("git")
            .args(["worktree", "list", "--porcelain"])
            .current_dir(&self.repo)
            .output()
            .expect("git runs");
        let text = String::from_utf8(out.stdout).unwrap();
        let paths = text.lines().filter_map(|l| l.strip_prefix("worktree "));
        paths.map(PathBuf::from).collect()
    }

    /// `worker` of `task` in `list_queue`.
    pub(super) async fn worker(&self, task: &str) -> Value {
        let listed = self.call("list_queue", json!({})).await.unwrap();
        let mut tasks = listed["tasks"].as_array().unwrap().iter();
        tasks.find(|t| t["id"] == task).unwrap()["worker"].clone()
    }

    /// The unread events of the coordinator.
    async fn events(&self) -> Vec<Value> {
        let inbox = self.call("read_inbox", json!({})).await.unwrap();
        inbox["events"].as_array().unwrap().clone()
    }

    /// How many pointers were typed into the coordinator's session.
    fn pointers(&self) -> usize {
        let lines = structured::stdin_lines(&self.area);
        let pointer = |line: &&String| line.contains("call `read_inbox`");
        lines.iter().filter(pointer).count()
    }

    /// Whether a message waits for the coordinator. It reads nothing: what `read_inbox` returned wakes
    /// nobody any more.
    async fn is_told(&self) -> bool {
        read(self.api.orchestrator.dir.path(), |db| {
            let runtime = SqlCoordinatorRuntimeStore::new(Arc::clone(&db), TenantId::default());
            let messages = SqlMessageStore::new(db, TenantId::default());
            let live = runtime.live().unwrap();
            let mut all = live.iter().map(|c| messages.list(&c.coordinator).unwrap());
            all.any(|all| !inbox(&all, None).is_empty())
        })
        .await
    }

    /// Waits until the coordinator, which was typed `before` pointers, is told `event` of `task`, and
    /// alone that, and is typed one more, when a minute is over at the latest; it reads it. The body of
    /// the event.
    async fn woken_once(&self, before: usize, event: &str, task: &str, step: u64) -> Value {
        until(event, async || {
            self.passes(step).await;
            self.is_told().await
        })
        .await;
        run_sql(self.api.orchestrator.dir.path(), A_MINUTE_AGO).await;
        until("it is woken", async || self.pointers() > before).await;
        // The board looks every two seconds.
        tokio::time::sleep(Duration::from_secs(5)).await;
        let told = self.events().await;
        let types: Vec<&str> = told.iter().map(|e| e["type"].as_str().unwrap()).collect();
        assert_eq!(types, [event], "{told:?}");
        assert_eq!(self.pointers(), before + 1, "{event}");
        let body: Value = serde_json::from_str(told[0]["body"].as_str().unwrap()).unwrap();
        let of = body["task"]["id"].as_str().or(body["task"].as_str());
        assert_eq!(of, Some(task), "{body}");
        let ack = json!({"ack": [told[0]["id"]]});
        self.call("read_inbox", ack).await.unwrap();
        body
    }
}

/// The CLI in `dir` dies as by a crash.
fn crash(dir: &Path) {
    let pid = structured::record(dir, "pid-record");
    let killed = std::process::Command::new("kill")
        .args(["-9", pid.trim()])
        .status();
    assert!(killed.unwrap().success(), "{pid}");
}

/// SC-013: of three workers on one daemon one is cut off in its turn, one fails for good and one is
/// stopped, and at last the first is silent: each wakes the coordinator, which is in no turn, once.
#[tokio::test(flavor = "multi_thread")]
async fn what_happens_to_workers_on_one_daemon_wakes_their_coordinator_once_each() {
    let _quiet = children_quiet().await;
    std::env::set_var("MICOLD_UNIT_STUCK_AFTER_SECS", SILENT.to_string());
    let crew = Crew::start().await;
    std::env::remove_var("MICOLD_UNIT_STUCK_AFTER_SECS");
    let (cut, cut_session, cut_at) = crew.at_work("cut off").await;
    let (fails, _, fails_at) = crew.at_work("fails").await;
    let (stops, stops_session, _) = crew.at_work("stopped").await;
    assert_eq!(crew.pointers(), 0);
    assert!(crew.events().await.is_empty());

    crash(&cut_at);
    until("it is marked", async || {
        let now = crew.worker(&cut).await;
        now["interrupted"] == true && now["state"] == "idle"
    })
    .await;
    let body = crew.woken_once(0, "worker_interrupted", &cut, 6).await;
    let next = body["next"].as_str().unwrap();
    assert!(next.contains("send_session_input"), "{body}");
    assert_eq!(crew.worker(&fails).await["interrupted"], false);
    let on = json!({"session": cut_session.to_string(), "text": "go on"});
    // A loaded machine can be taken for one that does not answer, for a moment.
    until("the word is sent", async || {
        crew.call("send_session_input", on.clone()).await.is_ok()
    })
    .await;
    until("it works again", async || {
        let now = crew.worker(&cut).await;
        now["interrupted"] == false && now["state"] == "working"
    })
    .await;

    // Its CLI does not start any more, until the daemon gives up.
    structured::stream_script(&fails_at, "exit 1\n");
    crash(&fails_at);
    let body = crew.woken_once(1, "item_blocked", &fails, 0).await;
    assert_eq!(body["cause"], "worker_failed", "{body}");
    assert_eq!(crew.worker(&fails).await["state"], "stopped");

    crew.d2.state.stop_session(stops_session);
    let body = crew.woken_once(2, "item_blocked", &stops, 0).await;
    assert_eq!(body["cause"], "worker_stopped", "{body}");

    let body = crew.woken_once(3, "stuck", &cut, 30).await;
    assert!(body["next"].is_string(), "{body}");
    crew.d2.state.stop_session(cut_session);
}

/// FR-038: where the coordinator runs is what counts, not where a state area of it is: one that a
/// failed first start left on the workers' daemon silences nothing.
#[tokio::test(flavor = "multi_thread")]
async fn workers_that_cannot_be_reached_are_told_beside_a_state_area_that_was_left() {
    use micold_orchestrator::coordination::coordinator_runtime_store::{AreaRow, AreaState};
    let _quiet = children_quiet().await;
    let crew = Crew::start().await;
    let (task, _, _) = crew.at_work("away").await;
    let data = crew.api.orchestrator.dir.path().to_path_buf();
    tokio::task::spawn_blocking(move || {
        let store = runtime_store(&data);
        let [row] = &store.live().unwrap()[..] else {
            panic!("one coordinator")
        };
        let left = AreaRow {
            coordinator: row.coordinator.clone(),
            daemon: "d2".into(),
            state: AreaState::Present,
            created_at: 1,
        };
        store.put_area(&left).unwrap();
    })
    .await
    .unwrap();

    crew.d2.drop_link();
    crew.d2_gone.store(true, Ordering::Relaxed);
    offline_after_drop(&crew.api.orchestrator, "d2").await;
    until("it is told", async || {
        crew.passes(30).await;
        let told = crew.events().await;
        told.iter().any(|e| {
            let body: Value = serde_json::from_str(e["body"].as_str().unwrap()).unwrap();
            e["type"] == "worker_unreachable" && body["task"] == task.as_str()
        })
    })
    .await;
}

/// #2996 FR-002: where the orchestrator makes no worker pods, the diagnostics show what is known and
/// the rest as unavailable.
#[tokio::test(flavor = "multi_thread")]
async fn worker_tuning_diagnostics_without_worker_pods_say_what_is_known() {
    let _quiet = children_quiet().await;
    let crew = Crew::start().await;
    let (task, session, _) = crew.at_work("one").await;
    let read = crew.call("get_worker_diagnostics", json!({ "unit": session }));
    let read = read.await.unwrap();
    assert_eq!(read["status"], crew.worker(&task).await, "{read}");
    for (group, field) in [("memory", "now"), ("memory", "limit"), ("cpu", "use")] {
        assert_eq!(read[group][field], "unavailable", "{read}");
    }
    assert_eq!(read["restarts"], "unavailable");
    assert_eq!(read["disk_free"], "unavailable");
    let value = |setting: usize| read["settings"][setting]["value"].clone();
    assert_eq!(
        [value(0), value(1), value(2)],
        [0; 3].map(|_| json!("unavailable"))
    );
    assert_eq!(read["settings"][3]["setting"], "model");
    assert_ne!(value(3), "unavailable");

    let tasks = crew.call("list_queue", json!({})).await.unwrap();
    let project = tasks["tasks"][0]["project"].clone();
    let listed = crew.call("list_worker_settings", json!({ "project": project }));
    let listed = listed.await.unwrap();
    assert_eq!(listed["limits"], "unavailable", "{listed}");
    assert_eq!(listed["settings"][0]["value"], "unavailable");
    let more = json!({"project": project, "setting": "memory", "value": "8Gi", "reason": "r"});
    let refused = crew.call("propose_worker_setting", more).await.unwrap_err();
    assert!(refused.starts_with("no_worker_pods"), "{refused}");
}

/// The memory of a host that holds one worker.
fn one_worker() -> micold_core::platform::memory::MemorySnapshot {
    micold_core::platform::memory::MemorySnapshot {
        // Above the memory floor, and too little for a second worker.
        limit_mib: 2_000,
        current_mib: 0,
        reclaimable_mib: 0,
        available_mib: 2_000,
        percent_used: 0,
        events: Default::default(),
        taken_at: 0,
    }
}

/// #2937: the board has room and the host is at its session limit. The refusal names the limit and
/// where to change it, `start_capacity` shows the count, and `capacity_free` follows when a session
/// ends.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_refused_by_a_full_host_names_the_limit_and_is_told_when_it_frees() {
    let _quiet = children_quiet().await;
    let crew = Crew::start().await;
    // The workers' host holds one worker.
    crew.d2.state.memory().replace(&Some(one_worker()));
    // The coordinator's host has no memory for a worker.
    let mut full = one_worker();
    (full.limit_mib, full.available_mib) = (1_000, 1_000);
    crew.d1.state.memory().replace(&Some(full));
    let (first, _, _) = crew.at_work("first").await;
    // A changed limit is reported at most once a second.
    tokio::time::sleep(Duration::from_secs(3)).await;
    crew.events().await;
    let args = json!({"project": PROJECT, "title": "second", "brief": "go"});
    let made = crew.call("enqueue_task", args).await.unwrap();
    let second = made["id"].as_str().unwrap().to_owned();

    let refused = crew
        .call("start_task", json!({"task": second}))
        .await
        .unwrap_err();
    assert!(refused.starts_with("no_capacity: "), "{refused}");
    assert!(refused.contains("1 of 1 worker sessions"), "{refused}");
    assert!(refused.contains("[session.start_gate]"), "{refused}");
    let asked = crew
        .call("start_capacity", json!({"project": PROJECT}))
        .await;
    let room = asked.unwrap();
    assert_eq!(room["sessions"], json!({"limit": 1, "taken": 1}), "{room}");

    // A host that cannot take the project gets room: the refused coordinator is not told, since its
    // start would be refused again.
    let mut roomy = one_worker();
    (roomy.limit_mib, roomy.available_mib) = (100_000, 100_000);
    crew.d1.state.memory().replace(&Some(roomy));
    // The change of memory goes with the daemon's next report.
    tokio::time::sleep(micold_core::fleet::facts::FACTS_INTERVAL).await;
    for _ in 0..4 {
        crew.passes(3).await;
        let told = crew.events().await;
        assert!(
            !told.iter().any(|e| e["type"] == "capacity_free"),
            "{told:?}"
        );
    }

    let listed = crew.call("list_queue", json!({})).await.unwrap();
    let mut tasks = listed["tasks"].as_array().unwrap().iter();
    let unit = tasks.find(|t| t["id"] == first.as_str()).unwrap()["unit"].clone();
    crew.call("close_unit", json!({"session": unit}))
        .await
        .unwrap();
    // The event on the close may run ahead of the host's next report; one follows it then.
    until("capacity_free, then a start", async || {
        crew.passes(3).await;
        let told = crew.events().await;
        told.iter().any(|e| e["type"] == "capacity_free")
            && crew
                .call("start_task", json!({"task": second}))
                .await
                .is_ok()
    })
    .await;
}
