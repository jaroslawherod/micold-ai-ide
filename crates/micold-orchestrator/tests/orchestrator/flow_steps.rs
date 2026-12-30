//! Which steps of a task ran, from a real worker to a client (#3061): a real orchestrator, a real daemon and
//! the flow program. What `claude` would do with the flow is done by the test, as in `flow_worker.rs`.

use super::flow_start::{FLOW, LIGHT};
use super::flow_worker::{commits, names, Launched};
use super::*;
use crate::ws_support::Ws;

/// The steps of `task` as a client reads them, or the reason that it gets none.
async fn asked(ws: &mut Ws, task: &str) -> Result<Value, String> {
    let ask = json!({"id": 1, "type": "get_task_steps", "task": task});
    let said = ws.ask(ask).await;
    match said["type"].as_str() {
        Some("task_steps") => Ok(said),
        _ => Err(said["message"].as_str().unwrap_or_default().to_owned()),
    }
}

/// The steps in the order of the flow.
fn all(said: &Value) -> Vec<&Value> {
    let actions = said["steps"]["actions"].as_array().unwrap().iter();
    let steps = actions.flat_map(|action| action["steps"].as_array().unwrap());
    steps.collect()
}

/// The names of the steps whose state is `kind`.
fn that_are<'a>(said: &'a Value, kind: &str) -> Vec<&'a str> {
    let steps = all(said).into_iter();
    let steps = steps.filter(|step| step["state"]["kind"] == kind);
    steps.map(|step| step["name"].as_str().unwrap()).collect()
}

/// The steps of `task` once `is_it` holds for them.
async fn once(ws: &mut Ws, task: &str, is_it: impl Fn(&Value) -> bool) -> Value {
    let mut last = Err("not asked".to_owned());
    let found = async {
        loop {
            last = asked(ws, task).await;
            if last.as_ref().is_ok_and(&is_it) {
                return;
            }
            tokio::time::sleep(LOOK).await;
        }
    };
    let found = tokio::time::timeout(Duration::from_secs(20), found).await;
    assert!(found.is_ok(), "{last:?}");
    last.unwrap()
}

/// FR-001 to FR-003, FR-005, FR-018: a worker that follows its flow, and calls nothing for it but the flow
/// program, has each step on record. The record outlives the orchestrator, the pod and the journal.
#[tokio::test(flavor = "multi_thread")]
async fn each_step_that_a_worker_ran_can_be_asked_for() {
    const CHECK: &str = "echo it is fine";
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let own = format!("{LIGHT}[actions.check]\nreplace = {{ run = \"{CHECK}\" }}\n");
    let (row, stored) = stand.by_flow(&office, &[(FLOW, own)], None).await;
    let task = row.task.clone().unwrap();
    let at = stand.worktree(&row);
    let launched = Launched::last_in(&at);

    let mut ws = stand.api.client().await;
    let mut did = names(&launched.walks(&["next"]))
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let planned = once(&mut ws, &task, |said| that_are(said, "passed") == did).await;
    let plan = json!({"plan": "do it"});
    stand.worker_says(&row, "record_plan", plan).await.unwrap();
    launched.asks(&["at", "implement"]);
    let (build, _) = launched.step();
    let under_way = once(&mut ws, &task, |said| {
        said["steps"]["standing"]["step"] == *build
    })
    .await;
    assert_ne!(under_way["version"], planned["version"]);
    assert_eq!(that_are(&under_way, "under_way"), ["build"]);
    commits(&at, "blue.txt", "blue\n");
    did.extend(
        names(&launched.walks(&["next"]))
            .into_iter()
            .map(str::to_owned),
    );
    assert_eq!(did[2..], ["build", CHECK, "review", "open-pr"]);
    let done = once(&mut ws, &task, |said| that_are(said, "passed") == did).await;
    let head = git(&at, &["rev-parse", "HEAD"]);
    for step in all(&done) {
        assert!(step.get("found").is_none(), "{step}");
        if [CHECK, "review"].contains(&step["name"].as_str().unwrap()) {
            let commits = json!([{"repository": "a", "commit": head}]);
            assert_eq!(step["commits"], commits, "{step}");
            assert_eq!(step["clean"], true, "{step}");
        }
    }
    assert!(!that_are(&done, "left_out").is_empty(), "nothing came back");
    assert_eq!(that_are(&done, "not_reached"), ["hand-off"]);

    let same = |said: &Value| said["steps"] == done["steps"] && said["version"] == done["version"];
    let stand = stand.restart().await;
    let mut ws = stand.api.client().await;
    assert!(same(&asked(&mut ws, &task).await.unwrap()));
    stand.goes_on_in_a_new_pod(&row, || {}).await;
    assert!(same(&asked(&mut ws, &task).await.unwrap()));

    // The next pod has the flow and no journal: what was known last stays until the worker goes on.
    let kept = stand.data_of(&row).join("task-flows").join(&task);
    let journal = kept.join(format!("{}.journal.json", stored.digest));
    let lose = || std::fs::remove_file(&journal).unwrap();
    stand.goes_on_in_a_new_pod(&row, lose).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(same(&asked(&mut ws, &task).await.unwrap()));
    let again = Launched::last_in(&at);
    again.asks(&["at", "implement"]);
    assert_eq!(again.step().0, build);
    let anew = once(&mut ws, &task, |said| said["version"] != done["version"]).await;
    assert!(that_are(&anew, "passed").is_empty(), "{anew}");
}

/// FR-012: who asks for steps that nobody told gets an error, and no empty list.
#[tokio::test(flavor = "multi_thread")]
async fn steps_that_are_not_known_are_an_error() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let waits = stand.enqueue(&office, "one").await;
    let mut ws = stand.api.client().await;
    for task in [&*waits, "nobody"] {
        assert!(asked(&mut ws, task).await.is_err(), "{task}");
    }
}

/// The branch and the commit of the worktree `at`.
fn head_of(at: &Path) -> (String, String) {
    let branch = git(at, &["rev-parse", "--abbrev-ref", "HEAD"]);
    (branch, git(at, &["rev-parse", "HEAD"]))
}

impl Stand {
    /// The worker of `row` pushes its commit and reports pull request `number` of the repository `a`, which is of
    /// its branch and reads as `state` says beside that. The answer, and the commit.
    async fn tries(
        &self,
        row: &WorkerRecord,
        number: u64,
        state: Value,
    ) -> (Result<Value, CoordinatorCallError>, String) {
        let at = self.worktree(row);
        self.push(&at);
        let (branch, head) = head_of(&at);
        let mut script =
            json!({"repo": "acme/a", "number": number, "branch": branch, "head": head});
        for (name, value) in state.as_object().unwrap() {
            script[name] = value.clone();
        }
        self.listener.github.pull("acme/a", number, script);
        let report = json!({ "number": number });
        (self.worker_says(row, "report_pr", report).await, head)
    }

    /// A worker in IMPLEMENT by a flow with `own` after the light preset, before its first step there.
    async fn at_its_steps(&self, office: &Office, own: &str) -> (WorkerRecord, Launched) {
        let flow = format!("{LIGHT}{own}");
        let (row, _) = self.by_flow(office, &[(FLOW, flow)], None).await;
        let launched = Launched::last_in(&self.worktree(&row));
        launched.walks(&["next"]);
        let plan = json!({"plan": "do it"});
        self.worker_says(&row, "record_plan", plan).await.unwrap();
        launched.asks(&["at", "implement"]);
        (row, launched)
    }

    async fn phase(&self, office: &Office, row: &WorkerRecord) -> Value {
        self.task(office, row.task.as_ref().unwrap()).await["phase"].clone()
    }
}

/// The refusal of a report for a missing step.
fn missing(said: Result<Value, CoordinatorCallError>) -> String {
    let refused = said.unwrap_err();
    assert_eq!(refused.code, "steps_missing", "{}", refused.message);
    refused.message
}

/// FR-026, the acceptance line of the issue: a skipped review holds the task in IMPLEMENT and is named; once it
/// passed, the report is accepted and the task goes to CI.
#[tokio::test(flavor = "multi_thread")]
async fn a_pull_request_without_its_review_is_refused_until_the_review_passed() {
    const PULL: u64 = 3061;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let own = "[actions.check]\nreplace = { run = \"echo it is fine\" }\n";
    let (row, launched) = stand.at_its_steps(&office, own).await;
    let at = stand.worktree(&row);
    commits(&at, "blue.txt", "blue\n");
    let (build, _) = launched.step();
    launched.asks(&["done", &build]);
    let (check, _) = launched.step();
    launched.asks(&["run", &check]);
    assert_eq!(check, "check/1");

    // The worker leaves its flow here.
    let pending = json!({"checks": [{"name": "test", "status": "IN_PROGRESS"}]});
    let (said, head) = stand.tries(&row, PULL, pending.clone()).await;
    let said = missing(said);
    for part in [
        "a#3061",
        &head[..12],
        "review/1 (review): never ran",
        "stays in IMPLEMENT",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
    assert!(!said.contains("check/1"), "it passed: {said}");
    let task = stand.task(&office, row.task.as_ref().unwrap()).await;
    assert_eq!(task["phase"], "implement");
    let refused = &task["refused_reports"][0];
    assert_eq!(
        (&refused["number"], &refused["commit"]),
        (&json!(PULL), &json!(head))
    );
    assert_eq!(refused["missing"][0]["id"], "review/1");

    // Green checks change nothing, also after some looks at GitHub.
    let green = json!({"checks": [{"name": "test", "conclusion": "SUCCESS"}]});
    let (said, _) = stand.tries(&row, PULL, green).await;
    missing(said);
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(stand.phase(&office, &row).await, "implement");
    let changed = stand.listener.github.requests().into_iter();
    let changed = changed.filter(|r| r.method == "PUT" && r.path.contains("/pulls/3061"));
    assert_eq!(changed.count(), 0);

    let (review, _) = launched.step();
    assert_eq!(review, "review/1");
    launched.asks(&["begin", &review]);
    launched.asks(&["verdict", &review, "clean"]);
    let (said, _) = stand.tries(&row, PULL, pending).await;
    said.unwrap();
    until("it is in CI", async || {
        stand.phase(&office, &row).await == "ci"
    })
    .await;
    let task = stand.task(&office, row.task.as_ref().unwrap()).await;
    assert_eq!(task["refused_reports"], json!([]));
}
