//! Which steps of a task ran, from a real worker to a client (#3061): a real orchestrator, a real daemon and
//! the flow program. What `claude` would do with the flow is done by the test, as in `flow_worker.rs`.

use super::flow_start::{publish, stored, FLOW, LIGHT};
use super::flow_worker::{commits, names, put, Launched};
use super::*;
use crate::ws_default_models::starts::{Rig, PROJECT};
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

/// The row of `task` on the board once `is_it` holds for it, read as a client reads it.
async fn on_board(
    ws: &mut Ws,
    office: &Office,
    task: &str,
    is_it: impl Fn(&Value) -> bool,
) -> Value {
    let queue = json!({"id": 1, "type": "list_queue", "coordinator": office.coordinator});
    let mut row = Value::Null;
    let found = async {
        loop {
            let said = ws.ask(queue.clone()).await;
            let rows = said["tasks"].as_array();
            let mut rows = rows.unwrap_or_else(|| panic!("{said}")).iter();
            row = rows.find(|row| row["id"] == *task).unwrap().clone();
            if is_it(&row) {
                return;
            }
            // A session may ask 20 times a second.
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    let found = tokio::time::timeout(Duration::from_secs(20), found).await;
    assert!(found.is_ok(), "{row}");
    row
}

/// The branch and the commit of the worktree `at`.
fn head_of(at: &Path) -> (String, String) {
    let branch = git(at, &["rev-parse", "--abbrev-ref", "HEAD"]);
    (branch, git(at, &["rev-parse", "HEAD"]))
}

impl Stand {
    /// The worker of `row` pushes its commit and reports pull request `number` of the repository `a`, which is of
    /// its branch and reads as `state` says beside that. The answer, and the commit.
    pub(super) async fn tries(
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
    pub(super) async fn at_its_steps(
        &self,
        office: &Office,
        own: &str,
    ) -> (WorkerRecord, Launched) {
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
pub(super) fn missing(said: Result<Value, CoordinatorCallError>) -> String {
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
    let task = row.task.clone().unwrap();
    let mut ws = stand.api.client().await;
    let begun = on_board(&mut ws, &office, &task, |row| {
        row["steps"]["standing"]["step"] == *build
    })
    .await;
    assert_eq!(begun["steps"]["known"], true, "{begun}");
    assert_eq!(begun["steps"]["standing"]["stopped"], false, "{begun}");
    assert!(begun.get("refused_reports").is_none(), "{begun}");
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
    let stands = |row: &Value| row["steps"]["standing"].is_null();
    let shown = on_board(&mut ws, &office, row.task.as_ref().unwrap(), stands).await;
    let review = json!({"action": "review", "id": "review/1", "name": "review", "known": {"kind": "never_ran"}});
    let refused = json!([{"repository": "a", "number": PULL, "commit": head, "missing": [review]}]);
    assert_eq!(shown["refused_reports"], refused);
    let passed = |row: &Value| row["steps"]["passed"].as_u64().unwrap();
    assert_eq!(passed(&shown), passed(&begun) + 2, "{shown}");
    assert_ne!(shown["steps"]["version"], begun["steps"]["version"]);
    assert_eq!(shown["steps"]["total"], begun["steps"]["total"]);

    // Green checks change nothing, also after some looks at GitHub.
    let green = json!({"checks": [{"name": "test", "conclusion": "SUCCESS"}]});
    let (said, _) = stand.tries(&row, PULL, green).await;
    missing(said);
    stand.stays(&office, &row).await;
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
    let shown = on_board(&mut ws, &office, row.task.as_ref().unwrap(), |row| {
        row["phase"] == "ci" && passed(row) == passed(&begun) + 3
    })
    .await;
    assert!(shown.get("refused_reports").is_none(), "{shown}");
}

/// A check of the project's own that passes.
pub(super) const CHECK: &str = "[actions.check]\nreplace = { run = \"echo it is fine\" }\n";

/// A pull request whose checks run.
pub(super) fn pending() -> Value {
    json!({"checks": [{"name": "test", "status": "IN_PROGRESS"}]})
}

fn has_all(said: &str, parts: &[&str]) {
    for part in parts {
        assert!(said.contains(part), "{part}: {said}");
    }
}

impl Stand {
    /// The numbers of the refused reports that stand for the task of `row`.
    async fn standing(&self, office: &Office, row: &WorkerRecord) -> Vec<Value> {
        let task = self.task(office, row.task.as_ref().unwrap()).await;
        let refused = task["refused_reports"].as_array().unwrap().iter();
        refused.map(|one| one["number"].clone()).collect()
    }

    async fn comes_to(&self, office: &Office, row: &WorkerRecord, phase: &str) {
        let what = format!("it is in {phase}");
        until(&what, async || self.phase(office, row).await == phase).await;
    }

    /// [`Self::comes_to`] by what GitHub says next. A busy machine can miss a read, and the clock stands still.
    async fn comes_by_github(&self, office: &Office, row: &WorkerRecord, phase: &str) {
        let what = format!("it is in {phase}");
        for _ in 0..3 {
            self.passes(45).await;
            if self.phase(office, row).await == phase {
                return;
            }
        }
        until(&what, async || self.phase(office, row).await == phase).await;
    }

    /// GitHub is read some times, and the task of `row` stays in IMPLEMENT.
    async fn stays(&self, office: &Office, row: &WorkerRecord) {
        self.passes(45).await;
        assert_eq!(self.phase(office, row).await, "implement");
    }

    /// What the coordinator was told of workers that ended their turn.
    async fn idle(&self, office: &Office) -> Vec<String> {
        let told = self.told(office).await.into_iter();
        let idle = told.filter(|(event, _)| event == "worker_idle");
        idle.map(|(_, body)| body.to_string()).collect()
    }
}

/// US1.3, US1.4, US1.11: a step that passed for another commit, that failed or stopped last, or that passed beside
/// an uncommitted file has not passed for the commit of the pull request, and the answer says which it was.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_report_says_what_is_known_of_each_missing_step() {
    const PULL: u64 = 700;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, launched) = stand.at_its_steps(&office, CHECK).await;
    let at = stand.worktree(&row);
    commits(&at, "blue.txt", "blue\n");
    launched.walks(&["next"]);
    let first = head_of(&at).1;
    commits(&at, "blue.txt", "bluer\n");
    let (said, second) = stand.tries(&row, PULL, pending()).await;
    let passed = format!("passed for another commit, {}", &first[..12]);
    let steps = ["step check/1", "step review/1", &second[..12]];
    let said = missing(said);
    has_all(&said, &steps);
    assert_eq!(said.matches(&passed).count(), 2, "{said}");

    launched.asks(&["returned", "changes"]);
    launched.walks_to("review/1");
    launched.asks(&["begin", "review/1"]);
    launched.asks(&["verdict", "review/1", "changes"]);
    let said = missing(stand.tries(&row, PULL, pending()).await.0);
    has_all(&said, &["step review/1", "failed: "]);
    assert!(!said.contains("check/1"), "{said}");
    for _ in 0..2 {
        launched.walks_to("review/1");
        launched.asks(&["begin", "review/1"]);
        launched.calls(&["verdict", "review/1", "changes"]);
    }
    let said = missing(stand.tries(&row, PULL, pending()).await.0);
    has_all(&said, &["step review/1", "stopped: "]);

    launched.asks(&["answered"]);
    std::fs::write(at.join("left.txt"), "forgotten\n").unwrap();
    commits_only(&at, "blue.txt", "bluest\n");
    launched.asks(&["returned", "changes"]);
    launched.walks_to("check/1");
    launched.asks(&["run", "check/1"]);
    let said = missing(stand.tries(&row, PULL, pending()).await.0);
    has_all(&said, &["step check/1", "passed with uncommitted files"]);
    assert_eq!(stand.standing(&office, &row).await, [json!(PULL)]);
    assert_eq!(stand.phase(&office, &row).await, "implement");
}

/// The worker commits the change of `name` and leaves everything else as it is.
fn commits_only(at: &Path, name: &str, text: &str) {
    std::fs::write(at.join(name), text).unwrap();
    git(at, &["add", name]);
    git(at, &["commit", "-qm", name]);
}

/// US1.5, US1.9: of a skipped review only the project's own steps around it are required, and a default step is
/// not when the one that replaces it passed.
#[tokio::test(flavor = "multi_thread")]
async fn a_skipped_or_replaced_review_does_not_hold_up_a_report() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let own = "[actions.review]\nskip = \"by hand\"\nbefore = [{ run = \"echo lint\" }]\n";
    let (row, launched) = stand.at_its_steps(&office, own).await;
    commits(&stand.worktree(&row), "blue.txt", "blue\n");
    let said = missing(stand.tries(&row, 710, pending()).await.0);
    has_all(&said, &["echo lint", "never ran"]);
    assert_eq!(said.matches("\n- ").count(), 1, "{said}");
    launched.walks(&["next"]);
    stand.tries(&row, 710, pending()).await.0.unwrap();
    stand.comes_to(&office, &row, "ci").await;

    let own = "[actions.review]\nreplace = { run = \"echo looked\", paths = [\"*.txt\"] }\n";
    let (row, launched) = stand.at_its_steps(&office, own).await;
    commits(&stand.worktree(&row), "blue.txt", "blue\n");
    let said = missing(stand.tries(&row, 711, pending()).await.0);
    has_all(&said, &["echo looked"]);
    let did = launched.walks(&["next"]);
    assert_eq!(names(&did), ["build", "echo looked", "open-pr"]);
    stand.tries(&row, 711, pending()).await.0.unwrap();
    stand.comes_to(&office, &row, "ci").await;
}

/// US1.10, US1.16: a step whose paths did not match for an older commit has not been looked at for the new one; one
/// after `open-pr` that failed holds up nothing, and its result can be read.
#[tokio::test(flavor = "multi_thread")]
async fn only_what_the_flow_found_for_the_commit_itself_counts() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let own = "[actions.check]\nreplace = { run = \"echo it is fine\" }\n\
               after = [{ run = \"echo docs\", paths = [\"docs/**\"] }]\n\
               [actions.open-pr]\nafter = [{ run = \"exit 1\" }]\n";
    let (row, launched) = stand.at_its_steps(&office, own).await;
    let at = stand.worktree(&row);
    commits(&at, "blue.txt", "blue\n");
    launched.walks_to("open-pr/1");
    let first = head_of(&at).1;
    commits(&at, "blue.txt", "bluer\n");
    let said = missing(stand.tries(&row, 720, pending()).await.0);
    let docs = said.lines().find(|line| line.contains("echo docs"));
    let docs = docs.unwrap_or_else(|| panic!("{said}"));
    let then = format!("did not apply for another commit, {}", &first[..12]);
    has_all(docs, &[&then]);

    launched.walks_to("open-pr/1");
    launched.asks(&["done", "open-pr/1"]);
    let (fails, _) = launched.step();
    launched.calls(&["run", &fails]);
    stand.tries(&row, 720, pending()).await.0.unwrap();
    stand.comes_to(&office, &row, "ci").await;
    let mut ws = stand.api.client().await;
    let task = row.task.as_ref().unwrap();
    let shown = once(&mut ws, task, |said| !that_are(said, "failed").is_empty()).await;
    assert_eq!(that_are(&shown, "failed"), ["exit 1"]);
}

/// US1.6, US1.12: the rule holds for the new commit of a task that came back from CI. Its accepted pull request stays
/// its own meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn a_task_that_came_back_needs_its_steps_for_the_new_commit() {
    const PULL: u64 = 730;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, launched) = stand.at_its_steps(&office, CHECK).await;
    let at = stand.worktree(&row);
    commits(&at, "blue.txt", "blue\n");
    launched.walks(&["next"]);
    stand.tries(&row, PULL, pending()).await.0.unwrap();
    stand.comes_to(&office, &row, "ci").await;
    let red = json!({"repo": "acme/a", "number": PULL, "branch": head_of(&at).0, "head": head_of(&at).1,
        "checks": [{"name": "test", "conclusion": "FAILURE"}]});
    stand.listener.github.pull("acme/a", PULL, red);
    stand.comes_by_github(&office, &row, "implement").await;
    let own = async || stand.task(&office, row.task.as_ref().unwrap()).await["prs"].clone();
    let before = own().await;

    commits(&at, "blue.txt", "bluer\n");
    let said = missing(stand.tries(&row, PULL, pending()).await.0);
    has_all(&said, &["step check/1", "step review/1"]);
    stand.stays(&office, &row).await;
    assert_eq!(
        own().await.as_array().map(Vec::len),
        before.as_array().map(Vec::len)
    );
    assert_eq!(own().await[0]["number"], before[0]["number"]);
    launched.walks(&["returned", "red"]);
    stand.tries(&row, PULL, pending()).await.0.unwrap();
    stand.comes_to(&office, &row, "ci").await;
}

/// US1.13: a refused newer commit keeps a task that waits for its place in CI from taking it.
#[tokio::test(flavor = "multi_thread")]
async fn a_task_that_waits_for_ci_does_not_go_there_with_a_refused_commit() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let mut ws = stand.api.client().await;
    let mut limit = async |ci: u32| {
        let kanban = json!({"limits": {"ci": ci}});
        let saved = ws
            .ask(json!({"id":1,"type":"update_project","project":A,"patch":{"kanban":kanban}}))
            .await;
        assert_eq!(saved["type"], "project_registry", "{saved}");
    };
    limit(1).await;
    let (first, launched) = stand.at_its_steps(&office, "").await;
    commits(&stand.worktree(&first), "blue.txt", "blue\n");
    launched.walks(&["next"]);
    stand.tries(&first, 740, pending()).await.0.unwrap();
    stand.comes_to(&office, &first, "ci").await;

    let (row, launched) = stand.at_its_steps(&office, "").await;
    let at = stand.worktree(&row);
    commits(&at, "red.txt", "red\n");
    launched.walks(&["next"]);
    stand.tries(&row, 741, pending()).await.0.unwrap();
    commits(&at, "red.txt", "redder\n");
    missing(stand.tries(&row, 741, pending()).await.0);
    limit(3).await;
    stand.stays(&office, &row).await;
    launched.walks(&["returned", "changes"]);
    stand.tries(&row, 741, pending()).await.0.unwrap();
    stand.comes_to(&office, &row, "ci").await;
}

/// US1.7, US1.8, US1.15: the refusal is in what the coordinator reads of the turn's end, once as before; its own
/// `watch_pr` is refused alike, and no request of a client ends it. With all passed the task waits for its checks
/// and for the owner's approval as before.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_waives_a_missing_step_and_ci_and_the_approval_stay() {
    const PULL: u64 = 750;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, launched) = stand.at_its_steps(&office, CHECK).await;
    let task = row.task.clone().unwrap();
    commits(&stand.worktree(&row), "blue.txt", "blue\n");
    launched.walks_to("review/1");
    let green = json!({"checks": [{"name": "test", "conclusion": "SUCCESS"}]});
    let (said, head) = stand.tries(&row, PULL, green.clone()).await;
    missing(said);
    let named = ["a#750", "review/1", "is under way"];
    // GitHub is not looked through for unreported pull requests here ([`no_github`]), so its coordinator is told.
    let mut told = Vec::new();
    for _ in 0..20 {
        // No faster than the runtime looks for a pull request before it tells.
        stand.passes(8).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        told = stand.idle(&office).await;
        if !told.is_empty() {
            break;
        }
    }
    has_all(told.last().expect("its coordinator is told"), &named);
    let times = told.len();
    stand.passes(80).await;
    assert_eq!(stand.idle(&office).await.len(), times, "{told:?}");

    let watch = json!({"project": A, "number": PULL, "task": task});
    let said = missing(stand.call(&office, "watch_pr", watch).await);
    has_all(&said, &["review/1 (review): is under way", "close_unit"]);

    let mut ws = stand.api.client().await;
    for asked in [
        json!({"type": "decide_task", "decision": "approve",
            "heads": [{"repository": "a", "number": PULL, "head": head}]}),
        json!({"type": "hold_task"}),
        json!({"type": "resume_task"}),
        json!({"type": "reorder_queue_task", "position": 0}),
    ] {
        let mut asked = asked;
        (asked["id"], asked["task"]) = (json!(7), json!(task));
        ws.ask(asked.clone()).await;
        assert_eq!(
            stand.standing(&office, &row).await,
            [json!(PULL)],
            "{asked}"
        );
    }
    stand.stays(&office, &row).await;

    // Read before CI: a worker that waits for its checks may have given its pod back.
    let (branch, head) = head_of(&stand.worktree(&row));
    launched.walks(&["next"]);
    stand.tries(&row, PULL, pending()).await.0.unwrap();
    stand.comes_to(&office, &row, "ci").await;
    stand.stays_in_ci(&office, &row).await;
    let green = json!({"repo": "acme/a", "number": PULL, "branch": branch, "head": head,
        "checks": green["checks"]});
    stand.listener.github.pull("acme/a", PULL, green);
    stand.passes(45).await;
    stand.is_merged(&office, &row, PULL).await;
}

impl Stand {
    async fn stays_in_ci(&self, office: &Office, row: &WorkerRecord) {
        self.passes(45).await;
        assert_eq!(self.phase(office, row).await, "ci");
    }
}

/// FR-010: a report counts what ran before it, also when the daemon's own telling of it has not arrived; and
/// so do a hand-off and a report that the task is not ready, after which nobody can be asked any more.
#[tokio::test(flavor = "multi_thread")]
async fn a_report_asks_for_the_steps_that_nobody_told_yet() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let no_push = &stand.listener.no_push;
    no_push.store(true, std::sync::atomic::Ordering::SeqCst);
    let mut ws = stand.api.client().await;
    let (row, launched) = stand.at_its_steps(&office, CHECK).await;
    let task = row.task.clone().unwrap();
    commits(&stand.worktree(&row), "blue.txt", "blue\n");
    launched.walks_to("review/1");
    assert!(asked(&mut ws, &task).await.is_err(), "it was told");
    let said = missing(stand.tries(&row, 760, pending()).await.0);
    has_all(&said, &["review/1 (review): is under way"]);
    assert!(!said.contains("check/1"), "{said}");
    launched.walks(&["next"]);
    let known = asked(&mut ws, &task).await.unwrap();
    assert!(!that_are(&known, "passed").contains(&"review"), "{known}");
    stand.tries(&row, 760, pending()).await.0.unwrap();
    let known = asked(&mut ws, &task).await.unwrap();
    assert!(that_are(&known, "passed").contains(&"review"), "{known}");

    // The last step of a task.
    let done = json!({"outcome": "succeeded", "body": "nothing to change"});
    let files = [(FLOW, LIGHT.to_owned())];
    let (row, _) = stand.by_flow(&office, &files, None).await;
    let task = row.task.clone().unwrap();
    stand.worker_says(&row, "report_done", done).await.unwrap();
    stand.is_asked(&row, 1).await;
    Launched::last_in(&stand.worktree(&row)).walks(&["at", "done"]);
    let report = json!({"prs_merged": true, "issue": "none", "body": "done"});
    let said = stand.worker_says(&row, "report_hand_off", report).await;
    said.unwrap();
    let known = asked(&mut ws, &task).await.unwrap();
    assert_eq!(that_are(&known, "passed"), ["hand-off"]);

    let (row, _) = stand.by_flow(&office, &files, Some(41)).await;
    let launched = Launched::last_in(&stand.worktree(&row));
    launched.walks_to("ready/1");
    launched.asks(&["failed", "ready/1", "no acceptance lines"]);
    let report = json!({"missing": ["acceptance lines"]});
    let said = stand.worker_says(&row, "report_not_ready", report).await;
    said.unwrap();
    let known = asked(&mut ws, row.task.as_ref().unwrap()).await.unwrap();
    let ready = all(&known).into_iter().find(|s| s["id"] == "ready/1");
    assert_eq!(ready.unwrap()["state"]["kind"], "failed", "{known}");
}

/// FR-011: a pull request whose commit GitHub does not tell is not accepted and not refused for a step; the same call
/// goes through once it answers. One that hangs ends in time, whatever the number of pull requests.
#[tokio::test(flavor = "multi_thread")]
async fn a_report_that_github_does_not_answer_stores_nothing_and_can_be_repeated() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, launched) = stand.at_its_steps(&office, "").await;
    commits(&stand.worktree(&row), "blue.txt", "blue\n");
    launched.walks(&["next"]);
    let github = &stand.listener.github;
    github.fail("/graphql", 502);
    let unread = stand.tries(&row, 770, pending()).await.0.unwrap_err();
    assert_eq!(unread.code, "pr_commit_unread", "{}", unread.message);
    has_all(
        &unread.message,
        &["a#770", "No step is known to be missing"],
    );

    for number in [771, 772] {
        let (branch, head) = head_of(&stand.worktree(&row));
        let script = json!({"repo": "acme/a", "number": number, "branch": branch, "head": head});
        github.pull("acme/a", number, script);
    }
    github.fail("/graphql", fake_github::NO_ANSWER);
    let prs = [770, 771, 772].map(|number| json!({ "number": number }));
    let done = json!({"outcome": "succeeded", "body": "blue", "prs": prs});
    let began = std::time::Instant::now();
    let unread = stand.worker_says(&row, "report_done", done.clone()).await;
    let unread = unread.unwrap_err();
    assert_eq!(unread.code, "pr_commit_unread", "{}", unread.message);
    assert!(
        began.elapsed() < Duration::from_secs(18),
        "{:?}",
        began.elapsed()
    );
    let task = stand.task(&office, row.task.as_ref().unwrap()).await;
    assert_eq!(
        (&task["phase"], &task["refused_reports"]),
        (&json!("implement"), &json!([]))
    );
    assert!(task["prs"].as_array().is_none_or(Vec::is_empty), "{task}");
    let told = stand.told(&office).await;
    assert!(
        told.iter().all(|(event, _)| event != "worker_done"),
        "{told:?}"
    );

    // A worker that gives up is heard all the same, and that is no report of what nobody could judge.
    github.fail("/graphql", 502);
    let mut gives_up = done.clone();
    gives_up["outcome"] = json!("failed");
    let said = stand.worker_says(&row, "report_done", gives_up).await;
    let said = said.unwrap();
    for pr in said["prs"].as_array().unwrap() {
        assert_eq!(pr["pr_link"], "not_linked", "{said}");
        has_all(pr["next"].as_str().unwrap(), &["stored", "report_pr"]);
    }
    let now = stored(stand.dir(), row.task.as_ref().unwrap()).await;
    assert_eq!(now.reported_at, None);

    github.fail("/graphql", 200);
    let said = stand.worker_says(&row, "report_done", done).await.unwrap();
    let linked = said["prs"].as_array().unwrap().iter();
    let linked: Vec<_> = linked.map(|pr| pr["pr_link"].clone()).collect();
    assert_eq!(linked, ["linked"; 3], "{said}");
}

/// US1.12: `report_done` names one whose steps are missing and one that another coordinator watches. The success is
/// stored and is no report: the task goes on once the refused one is accepted, or closed when it was named alone. One
/// that is only another's is no reason to wait, as before.
#[tokio::test(flavor = "multi_thread")]
async fn a_success_waits_for_the_refused_pull_requests_that_it_names() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    // Two coordinators and a worker for each case below: when an earlier pod is given back is not what this is
    // about, and a start must not depend on it (#3333).
    stand.places(6);
    let mut ws = stand.api.client().await;
    let other = create(&mut ws, 7, "docs", &[A]).await;
    runtime_when(&mut ws, &other, |v| v["state"] == "running").await;
    let other = stand.office(&other).await;
    stand.listener.play_for(&other.daemon, Play::Run);
    let script = json!({"repo": "acme/a", "number": 799, "branch": "docs", "head": "0ld0"});
    stand.listener.github.pull("acme/a", 799, script);
    let watch = json!({"project": A, "number": 799});
    stand.call(&other, "watch_pr", watch).await.unwrap();

    for (named, ends) in [
        (vec![795, 799], "accepted"),
        (vec![796], "closed"),
        (vec![797], "merged"),
        (vec![799], "at once"),
    ] {
        let (row, launched) = stand.at_its_steps(&office, CHECK).await;
        let task = row.task.clone().unwrap();
        let at = stand.worktree(&row);
        commits(&at, "blue.txt", "blue\n");
        launched.walks_to("review/1");
        stand.push(&at);
        let own = named[0];
        let (branch, head) = head_of(&at);
        let pull = |state: &str| {
            let mut script = pending();
            script["repo"] = json!("acme/a");
            script["number"] = json!(own);
            script["branch"] = json!(branch);
            script["head"] = json!(head);
            script["state"] = json!(state);
            stand.listener.github.pull("acme/a", own, script);
        };
        if ends != "at once" {
            pull("OPEN");
        }
        let prs: Vec<Value> = named.iter().map(|n| json!({ "number": n })).collect();
        let done = json!({"outcome": "succeeded", "body": "blue", "prs": prs});
        let said = stand.worker_says(&row, "report_done", done).await.unwrap();
        let last = said["prs"].as_array().unwrap().last().unwrap();
        if named.contains(&799) {
            assert_eq!(last["pr_link"], "not_linked", "{said}");
            assert!(last.get("missing").is_none(), "{said}");
        }
        if ends == "at once" {
            stand.comes_to(&office, &row, "handoff").await;
            continue;
        }
        let refused = &said["prs"][0];
        assert_eq!(refused["pr_link"], "refused", "{said}");
        let missing = refused["missing"].as_array().unwrap();
        assert_eq!(missing.len(), 1, "{said}");
        has_all(missing[0].as_str().unwrap(), &["review/1", "under way"]);
        has_all(refused["next"].as_str().unwrap(), &["stored", "report_pr"]);
        stand.stays(&office, &row).await;
        assert_eq!(stand.standing(&office, &row).await, [json!(own)]);
        let now = stored(stand.dir(), &task).await;
        assert_eq!(now.reported_at, None, "it is no report");
        match ends {
            "accepted" => {
                launched.walks(&["next"]);
                stand.tries(&row, own, pending()).await.0.unwrap();
                stand.comes_to(&office, &row, "ci").await;
            }
            state => {
                pull(&state.to_uppercase());
                stand.comes_by_github(&office, &row, "handoff").await;
            }
        }
        assert!(stand.standing(&office, &row).await.is_empty());
    }
}

/// FR-012: a worker whose daemon cannot tell its steps, or whose project replaced its instructions, reports as before.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_whose_steps_nobody_can_tell_reports_as_before() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let own = "<!-- micold: replace -->\nOnly this.\n".to_owned();
    let (row, _) = stand
        .by_flow(&office, &[(super::flow_worker::WORKER, own)], None)
        .await;
    let plan = json!({"plan": "do it"});
    stand.worker_says(&row, "record_plan", plan).await.unwrap();
    commits(&stand.worktree(&row), "blue.txt", "blue\n");
    stand.tries(&row, 780, pending()).await.0.unwrap();
    stand.comes_to(&office, &row, "ci").await;

    for older in [&stand.listener.no_steps, &stand.listener.no_push] {
        older.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    let (row, launched) = stand.at_its_steps(&office, CHECK).await;
    commits(&stand.worktree(&row), "blue.txt", "blue\n");
    launched.walks_to("review/1");
    stand.tries(&row, 781, pending()).await.0.unwrap();
    stand.comes_to(&office, &row, "ci").await;
    let mut ws = stand.api.client().await;
    assert!(asked(&mut ws, row.task.as_ref().unwrap()).await.is_err());
}

/// US1.14: a task with a pull request in each of two repositories waits until none of them is refused. It ends with the
/// closing of the refused one too, also when the accepted one was merged on GitHub meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn a_task_waits_for_the_refused_pull_request_of_its_other_repository() {
    for (closed, ends_in) in [(false, "ci"), (true, "ci"), (true, "handoff")] {
        let mut rig = Rig::start().await;
        let repos = rig.s._dir.path().join("repos");
        fake_github::seed_repo(&repos, "max-speed/web");
        publish(&repos, "max-speed/app", |root| {
            put(root, &[(FLOW, LIGHT.to_owned())]);
        });
        let c = rig.coordinator("api", Value::Null).await;
        let url = "https://github.com/max-speed/web";
        rig.ask(json!({"type":"add_project_repository","project":PROJECT,"url":url}))
            .await;
        rig.ask(json!({"type":"add_project","daemon":"d1","url":url}))
            .await;
        let main = ["update-ref", "refs/remotes/origin/main", "HEAD"];
        git(rig.s.home.path(), &main);
        let task = json!({"project":PROJECT,"title":"one","brief":"go"});
        let task = rig.call(&c, "enqueue_task", task).await["id"].clone();
        rig.call(&c, "start_task", json!({ "task": task })).await;
        let (session, root) = rig.workspace_session();
        let launched = Launched::last_in(&root);
        launched.walks(&["next"]);
        let plan = json!({"plan": "do it"});
        rig.once_from(&session, "record_plan", plan).await.unwrap();
        launched.asks(&["at", "implement"]);
        commits(&root.join("app"), "blue.txt", "blue\n");
        launched.walks(&["next"]);
        commits(&root.join("web"), "blue.txt", "blue\n");
        let script = |label: &str, number: u64, state: &str| {
            let (branch, head) = head_of(&root.join(label));
            let repo = format!("max-speed/{label}");
            let mut script = pending();
            script["repo"] = json!(repo);
            script["number"] = json!(number);
            script["branch"] = json!(branch);
            script["head"] = json!(head);
            script["state"] = json!(state);
            rig.s.forge.pull(&repo, number, script);
        };
        script("app", 790, "OPEN");
        script("web", 791, "OPEN");
        let report = |label: &str, number: u64| {
            let report = json!({"repository": label, "number": number});
            rig.once_from(&session, "report_pr", report)
        };
        missing(report("web", 791).await);
        let said = report("app", 790).await.unwrap();
        let next = said["next"].as_str().unwrap_or_default();
        has_all(next, &["web#791", "review/1"]);
        let shown = async || {
            let listed = rig.call(&c, "list_queue", json!({})).await;
            let tasks = listed["tasks"].as_array().unwrap();
            tasks.iter().find(|t| t["id"] == task).unwrap().clone()
        };
        if ends_in == "handoff" {
            script("app", 790, "MERGED");
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
        let now = shown().await;
        assert_eq!(now["phase"], "implement", "{now}");
        assert_eq!(now["refused_reports"][0]["repository"], "web", "{now}");

        if closed {
            script("web", 791, "CLOSED");
        } else {
            launched.walks(&["returned", "changes"]);
            report("web", 791).await.unwrap();
        }
        until("it goes on by itself", async || {
            shown().await["phase"] == ends_in
        })
        .await;
        assert_eq!(shown().await["refused_reports"], json!([]));
    }
}
