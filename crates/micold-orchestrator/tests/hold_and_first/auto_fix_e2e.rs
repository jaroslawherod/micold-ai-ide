//! #3072 end to end: failed checks and merge conflicts reach the worker by themselves, over the real
//! sockets and a scripted GitHub.

use micold_core::coordination::board::BlockCause;
use micold_orchestrator::coordination::auto_fix::go_ahead_request;

use super::*;

const REQUEST: u64 = 3072;

impl Rig {
    /// Pull request [`REQUEST`] into `release/2` at `head`, with green checks, which GitHub calls
    /// `mergeable`.
    async fn release_pull(&self, head: &str, mergeable: &str) {
        let more = json!({"base": "release/2", "mergeable": mergeable});
        self.checks(REQUEST, head, Some("SUCCESS"), more).await;
    }

    /// The bodies of the `returned` messages that the worker of `task` has to read.
    async fn returned(&self, task: &str) -> Vec<Value> {
        let read = self.reads(task).await.into_iter();
        read.filter(|(kind, _)| kind == "returned")
            .map(|(_, body)| serde_json::from_str(&body).unwrap())
            .collect()
    }

    /// Orchestrator and daemon end, and others start on the same data.
    async fn restart_both(self) -> Self {
        let Self { api, daemon, home } = self;
        drop(daemon);
        let dir = api.stop().await;
        let api = Api::start_tokens_in(dir, fast(), |_, _| {}).await;
        let projects = vec![(home.path().join("p"), true, vec![])];
        let daemon = link(&api, mcp::state_over(projects, home.path())).await;
        Self { api, daemon, home }
    }

    /// The user sets the override of `task`.
    async fn sets(&self, task: &str, value: &str) {
        let set = json!({"id": 8, "type": "set_task_auto_fix", "task": task, "value": value});
        let set = self.api.client().await.ask(set).await;
        assert_eq!(set["task"]["auto_fix"]["value"], value, "{set}");
    }

    /// A task that is OFF, whose pull request has a failed check: it waits for the user, and its
    /// worker was told nothing.
    async fn waits_for_the_user(&self) -> String {
        let task = self.enqueue("Fix the login").await;
        self.sets(&task, "off").await;
        let dir = self.start_worker(&task).await;
        at_work(&dir).await;
        self.to_ci(&task, REQUEST).await;
        self.checks(REQUEST, "h1", Some("FAILURE"), Value::Null)
            .await;
        until("the task waits for the go-ahead", 30, async || {
            let blocks = self.item(&task).await.blocks();
            blocks.contains(&BlockCause::GoAhead)
        })
        .await;
        assert_eq!(self.item(&task).await.phase_text(), "ci");
        assert!(self.returned(&task).await.is_empty(), "nobody said go on");
        task
    }

    /// The user picks **Go on** in the first question about `task`.
    async fn goes_on(&self, task: &str) -> Value {
        let answer = json!({"id": 9, "type": "answer_question",
            "request_id": go_ahead_request(task, 1), "option": "Go on"});
        self.api.client().await.ask(answer).await
    }

    /// The task is back with its worker within a minute, told once of the failed check.
    async fn comes_back(&self, task: &str) {
        until("the task is back with its worker", 60, async || {
            !self.returned(task).await.is_empty()
        })
        .await;
        let item = self.item(task).await;
        assert_eq!(item.phase_text(), "implement");
        assert!(!item.blocks().contains(&BlockCause::GoAhead));
        assert_eq!(self.returned(task).await.len(), 1, "told once");
    }

    /// What the coordinator reads of `task` in its queue.
    async fn reads_auto_fix(&self, task: &str) -> Value {
        let queue = self.call("list_queue", json!({})).await.unwrap();
        let mut tasks = queue["tasks"].as_array().unwrap().iter();
        tasks.find(|t| t["id"] == task).unwrap()["auto_fix"].clone()
    }
}

/// US3, FR-005, FR-007: a user turns the coordinator OFF and one task on, its coordinator reads the
/// value in force of each task, and a restart of orchestrator and daemon changes neither.
#[tokio::test(flavor = "multi_thread")]
async fn both_values_are_set_in_the_app_read_by_the_coordinator_and_kept() {
    let rig = Rig::start().await;
    let own = rig.enqueue("Fix the login").await;
    let follows = rig.enqueue("Fix the logout").await;
    let on = json!({"in_force": "on", "override": "default"});
    assert_eq!(rig.reads_auto_fix(&own).await, on, "nobody set it");
    let coordinator = rig.item(&own).await.task.coordinator;

    let mut ws = rig.api.client().await;
    let set = json!({"id": 6, "type": "set_coordinator_auto_fix", "coordinator": coordinator, "on": false});
    let set = ws.ask(set).await;
    assert_eq!(set["coordinator"]["auto_fix"], false, "{set}");
    let set = json!({"id": 7, "type": "set_task_auto_fix", "task": own, "value": "on"});
    let set = ws.ask(set).await;
    assert_eq!(set["task"]["auto_fix"]["value"], "on", "{set}");
    drop(ws);

    let own_on = json!({"in_force": "on", "override": "on"});
    let off = json!({"in_force": "off", "override": "default"});
    assert_eq!(rig.reads_auto_fix(&own).await, own_on);
    assert_eq!(rig.reads_auto_fix(&follows).await, off);
    let rig = rig.restart_both().await;
    assert_eq!(rig.reads_auto_fix(&own).await, own_on);
    assert_eq!(rig.reads_auto_fix(&follows).await, off);
}

/// US1, SC-001: with nothing set, a conflict brings the task back and its worker reads how to resolve
/// it. A report without a new commit is refused, one with the conflict resolved goes to CI.
#[tokio::test(flavor = "multi_thread")]
async fn a_conflict_goes_back_to_the_worker_until_it_is_resolved() {
    let rig = Rig::start().await;
    let task = rig.enqueue("Fix the login").await;
    let dir = rig.start_worker(&task).await;
    at_work(&dir).await;
    rig.to_ci(&task, REQUEST).await;

    rig.release_pull("h1", "CONFLICTING").await;
    until("the worker is told of the conflict", 30, async || {
        !rig.returned(&task).await.is_empty()
    })
    .await;
    assert_eq!(rig.item(&task).await.phase_text(), "implement");
    let told = rig.returned(&task).await;
    let [told] = &told[..] else {
        panic!("one message: {told:?}")
    };
    assert_eq!(told["cause"], "conflict", "{told}");
    assert_eq!(told["prs"][0]["conflict"], true, "{told}");
    assert_eq!(told["prs"][0]["base"], "release/2", "{told}");
    let method = "merge origin/release/2 into your branch (no rebase, no force push)";
    let next = told["next"].as_str().unwrap();
    // By a flow it is part of a step (#3060).
    assert!(next.contains("micold-flow"), "{next}");
    assert!(next.contains(method), "{next}");

    let session = rig.session(&task).await;
    let report = json!({"number": REQUEST});
    let refused = rig.call_as(&session, "report_pr", report.clone()).await;
    let refused = refused.unwrap_err();
    assert!(refused.starts_with("conflict_not_resolved"), "{refused}");
    assert!(refused.contains(method), "{refused}");
    assert_eq!(rig.item(&task).await.phase_text(), "implement");

    rig.release_pull("h2", "MERGEABLE").await;
    rig.call_as(&session, "report_pr", report).await.unwrap();
    until("the resolved task leaves IMPLEMENT", 30, async || {
        rig.item(&task).await.phase_text() != "implement"
    })
    .await;
    assert_eq!(rig.returned(&task).await.len(), 1, "told once");
}

/// US2: with OFF a failed check asks the user, and **Go on** returns the task to its worker.
#[tokio::test(flavor = "multi_thread")]
async fn with_off_a_failed_check_asks_and_go_on_returns_the_task() {
    let rig = Rig::start().await;
    let task = rig.waits_for_the_user().await;
    let answered = rig.goes_on(&task).await;
    assert_ne!(answered["type"], "error", "{answered}");
    rig.comes_back(&task).await;
}

/// US5, SC-005: ON lets a task that waits go on, and nobody can answer its question any more.
#[tokio::test(flavor = "multi_thread")]
async fn on_returns_a_task_that_waits_and_closes_its_question() {
    let rig = Rig::start().await;
    let task = rig.waits_for_the_user().await;
    rig.sets(&task, "on").await;
    rig.comes_back(&task).await;
    let late = rig.goes_on(&task).await;
    assert_eq!(late["type"], "error", "{late}");
}

/// US4: a task that is OFF before its first start starts its worker with that rule, and one that is
/// turned ON has the other in its instructions when its session starts again.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_starts_with_the_rule_of_its_task() {
    let rig = Rig::start().await;
    let task = rig.enqueue("Fix the login").await;
    rig.sets(&task, "off").await;
    let dir = rig.start_worker(&task).await;
    let pids = at_work(&dir).await;
    let told = std::fs::read_to_string(dir.join("argv-record")).unwrap();
    let waits = "do not fix failed checks or merge conflicts";
    assert!(told.contains(waits), "{told}");

    rig.sets(&task, "on").await;
    rig.order("hold_task", &task).await;
    until("the worker's process ends", 30, async || !pids.alive()).await;
    rig.order("resume_task", &task).await;
    until(
        "the worker starts again with the new rule",
        30,
        async || {
            let told = std::fs::read_to_string(dir.join("argv-record")).unwrap_or_default();
            told.contains("fix failed checks and merge conflicts") && !told.contains(waits)
        },
    )
    .await;
}

/// US2, SC-004: the user picks **Go on** in the web client, in a browser. Needs Node, Chromium and the
/// export `apps/client/dist-e2e`, so `mise run client-e2e-real` runs it and not the gate.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a browser and the web export: mise run client-e2e-real"]
async fn a_user_goes_on_in_the_browser() {
    let rig = Rig::start().await;
    let task = rig.waits_for_the_user().await;
    let client = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/client");
    let mut browser = tokio::process::Command::new("npx");
    browser
        .args(["playwright", "test", "-c", "playwright.real.config.ts"])
        .arg("coordinator-auto-fix")
        .current_dir(client)
        .env("MICOLD_REAL_ORCHESTRATOR", rig.api.addr.to_string())
        .env(
            "MICOLD_REAL_TOKEN",
            micold_orchestrator::access::authn::STATIC_TOKEN,
        );
    let ran = browser.status().await.expect("npx runs");
    assert!(ran.success(), "the browser's part failed: {ran}");
    rig.comes_back(&task).await;
}
