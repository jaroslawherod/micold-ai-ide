//! #2905: CI on the default branch fails and is well again, over the real sockets: an orchestrator, a
//! daemon linked to it whose gateway serves the coordinator's tools, and a scripted GitHub. Its own
//! target: the variables below hold for the whole process.
// unix-only: the link is a Unix socket.
#![cfg(unix)]

#[path = "../../micold-daemon/tests/support/conn.rs"]
mod conn;
#[path = "support/linked_daemon.rs"]
mod linked_daemon;
#[path = "../../micold-daemon/tests/support/mcp.rs"]
mod mcp;
#[path = "orchestrator/support.rs"]
mod support;
#[path = "orchestrator/ws_support.rs"]
mod ws_support;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use micold_core::coordination::coordinator_pod::{Placement, PodState};
use micold_core::fleet::record::TenantId;
use micold_core::platform::local_time::rfc3339_utc;
use micold_daemon::trackers::github_http::API_URL_ENV;
use micold_e2e::trackers::fake_github;
use micold_orchestrator::coordination::coordinator_runtime_store::{
    RuntimeRow, SqlCoordinatorRuntimeStore,
};
use micold_orchestrator::coordination::pr_watch::POLL_ENV;
use micold_orchestrator::platform::store::StoreHandle;
use serde_json::{json, Value};

use linked_daemon::Daemon;
use ws_support::{fast, http_post, Api};

const PROJECT: &str = "remote:github.com/octo/repo";
/// The coordinator's session: no process stands behind it, the test calls its tools.
const SESSION: &str = "7b1f3a52-0000-4000-8000-000000000001";

/// One running coordinator with one project on the fake GitHub.
struct Rig {
    _api: Api,
    daemon: Daemon,
    github: SocketAddr,
    _home: tempfile::TempDir,
}

impl Rig {
    async fn start() -> Self {
        let home = tempfile::tempdir().unwrap();
        let repos = home.path().join("github");
        fake_github::seed_repo(&repos, "octo/repo");
        let base = fake_github::start(&repos, true).base;
        std::env::set_var(API_URL_ENV, &base);
        std::env::set_var(POLL_ENV, "1");
        let repo = home.path().join("p");
        std::fs::create_dir(&repo).unwrap();
        mcp::init_repo(&repo);
        let origin = "https://github.com/octo/repo.git";
        mcp::git(&repo, &["remote", "add", "origin", origin]);

        let api = Api::start_with_tokens(fast(), |_, _| {}).await;
        // The orchestrator's clock stands still by itself, and the cycles are counted on it.
        let clock = Arc::clone(&api.orchestrator.clock);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(1)).await;
                clock.advance(Duration::from_secs(1));
            }
        });
        let state = mcp::state_over(vec![(repo, true, vec![])], home.path());
        let daemon = Daemon::link_state(&api.orchestrator, "d1", state);
        daemon.listed_online(&api.orchestrator).await;
        until("the gateway is installed", async || {
            daemon.state.peer_gateway().is_some()
        })
        .await;
        let mut ws = api.client().await;
        let tokens = ws
            .ask(json!({"id": 2, "type": "add_github_token", "name": "org",
                "value": "fake-good-org", "owner": "octo"}))
            .await;
        let patch = json!({"token": tokens["tokens"][0]["id"]});
        let saved = ws
            .ask(json!({"id": 3, "type": "update_project", "project": PROJECT, "patch": patch}))
            .await;
        assert_eq!(saved["type"], "project_registry", "{saved}");
        let made = ws
            .ask(json!({"id": 1, "type": "create_coordinator", "name": "api",
                "projects": [PROJECT]}))
            .await;
        let coordinator = made["coordinator"]["id"].as_str().unwrap().to_owned();
        let dir = Arc::clone(&api.orchestrator.dir);
        let run = move || {
            let db = StoreHandle::open_sqlite(dir.path()).unwrap();
            let row = RuntimeRow {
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
            };
            SqlCoordinatorRuntimeStore::new(db, TenantId::default())
                .put(&row)
                .unwrap();
        };
        tokio::task::spawn_blocking(run).await.unwrap();
        Self {
            _api: api,
            daemon,
            github: base.trim_start_matches("http://").parse().unwrap(),
            _home: home,
        }
    }

    /// Run `id` of `workflow` (its id and name), whose `attempt` ended with `conclusion`.
    fn run(
        &self,
        (id, attempt): (u64, u64),
        (workflow, name): (u64, &str),
        (conclusion, jobs): (&str, Value),
    ) -> Value {
        // The orchestrator's clock began at this time.
        let created = rfc3339_utc(1_700_000_000 - 600 + i64::try_from(id).unwrap());
        json!({"id": id, "attempt": attempt, "workflow_id": workflow, "name": name, "number": id,
            "event": "push", "branch": "main", "status": "completed", "conclusion": conclusion,
            "sha": format!("{id:040}"), "created_at": created, "jobs": jobs})
    }

    /// The runs of the repository are `runs` from now on.
    async fn script(&self, runs: &[&Value]) {
        let script = json!({"repo": "octo/repo", "runs": runs});
        let (status, _, body) =
            http_post(self.github, "/__main_ci", None, &script.to_string()).await;
        assert_eq!(status, 200, "{body}");
    }

    /// The bodies of the events `kind` that the coordinator has to read. Reading takes none away.
    async fn events(&self, kind: &str) -> Vec<Value> {
        let gateway = self.daemon.state.peer_gateway().expect("a linked daemon");
        let (session, tool) = (SESSION.to_owned(), "read_inbox".to_owned());
        let read = gateway.coordinator_call(session, tool, "{}".to_owned());
        let read: Value = serde_json::from_str(&read.await.unwrap()).unwrap();
        let events = read["events"].as_array().unwrap();
        let of_kind = events.iter().filter(|m| m["type"] == kind);
        of_kind
            .map(|m| serde_json::from_str(m["body"].as_str().unwrap()).unwrap())
            .collect()
    }
}

async fn until(what: &str, mut done: impl AsyncFnMut() -> bool) {
    let end = std::time::Instant::now() + Duration::from_secs(60);
    while !done().await {
        assert!(std::time::Instant::now() < end, "not in 60 s: {what}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

const CI: (u64, &str) = (7, "CI");

#[tokio::test(flavor = "multi_thread")]
async fn a_failure_on_main_and_its_end_each_reach_the_inbox_once() {
    let rig = Rig::start().await;
    let failed = || {
        let jobs = json!([{"name": "lint", "conclusion": "failure"},
            {"name": "e2e", "conclusion": "success"}]);
        ("failure", jobs)
    };
    let first = rig.run((1, 1), CI, failed());
    rig.script(&[&first]).await;
    until("the coordinator is told", async || {
        !rig.events("main_ci_failed").await.is_empty()
    })
    .await;
    let told = &rig.events("main_ci_failed").await[0];
    assert_eq!(told["project"], PROJECT);
    assert_eq!(told["workflow"], "CI");
    assert_eq!(told["branch"], "main");
    let page = "https://github.com/octo/repo/actions/runs/1";
    assert_eq!(told["run"], json!({"number": 1, "url": page}));
    assert_eq!(told["commit"], format!("{:040}", 1));
    assert_eq!(told["failed_jobs"], json!([{"name": "lint", "new": true}]));

    // The run fails again, and a run of another workflow fails: one cycle reads both, so the second
    // event would come with a further one about CI.
    let again = rig.run((1, 2), CI, failed());
    let docs = rig.run((2, 1), (8, "Docs"), failed());
    rig.script(&[&again, &docs]).await;
    let of = async |workflow: &str| {
        let mut events = rig.events("main_ci_failed").await;
        events.retain(|e| e["workflow"] == workflow);
        events
    };
    until("the other workflow is told", async || {
        !of("Docs").await.is_empty()
    })
    .await;
    assert_eq!(of("CI").await.len(), 1, "the same failure");
    assert_eq!(rig.events("main_ci_recovered").await, [Value::Null; 0]);

    let good = json!([{"name": "lint", "conclusion": "success"},
        {"name": "e2e", "conclusion": "success"}]);
    let passed = rig.run((3, 1), CI, ("success", good));
    rig.script(&[&again, &docs, &passed]).await;
    until("the end is told", async || {
        !rig.events("main_ci_recovered").await.is_empty()
    })
    .await;
    let ends = rig.events("main_ci_recovered").await;
    assert_eq!(ends.len(), 1);
    assert_eq!(ends[0]["workflow"], "CI");
    assert_eq!(ends[0]["run"]["number"], 3);
    assert_eq!(of("CI").await.len(), 1);
    assert_eq!(of("Docs").await.len(), 1);
}
