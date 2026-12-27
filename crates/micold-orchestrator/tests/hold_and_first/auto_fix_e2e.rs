//! #3072 end to end: failed checks and merge conflicts reach the worker by themselves, over the real
//! sockets and a scripted GitHub.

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
    assert!(next.starts_with(method), "{next}");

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
