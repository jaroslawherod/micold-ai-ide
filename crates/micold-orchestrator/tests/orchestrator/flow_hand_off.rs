//! The hand-off of a finished task (#3060 US6: T071), over a real orchestrator, a played listener and real
//! daemons: after the merge the worker gets one more turn in its conversation, settles the issue by the
//! flow of its start, and only then its pod goes.

use micold_core::coordination::unit::UnitState;
use micold_orchestrator::coordination::hand_offs_store::SqlHandOffsStore;

use super::flow_start::{publish, FLOW, LIGHT};
use super::flow_worker::{commits, events, names, put, Launched, WORKER};
use super::*;

const LEFT_OPEN: &str = "issue_left_open";
const GIVEN_UP: &str = "hand_off_given_up";

/// A flow whose hand-off is a command that says `word` and leaves the issue as it is.
fn announces(word: &str) -> Vec<(&'static str, String)> {
    let own = format!("[actions.hand-off]\nreplace = {{ run = \"echo announced: {word}\" }}\n");
    vec![(FLOW, format!("{LIGHT}{own}"))]
}

impl Stand {
    /// The worker of `row` plans, commits a change and reports pull request `number`, which is green.
    async fn builds(&self, row: &WorkerRecord, number: u64) {
        let plan = json!({"plan": "make it blue"});
        self.worker_says(row, "record_plan", plan).await.unwrap();
        let at = self.worktree(row);
        commits(&at, "blue.txt", "blue\n");
        // What the CLI leaves there is no work of its worker.
        let green = json!({"checks": [{"name": "test", "conclusion": "SUCCESS"}]});
        self.reports(row, number, green).await;
    }

    async fn hand_off_events(&self, office: &Office) -> (Vec<Value>, Vec<Value>) {
        (
            events(self.dir(), &office.coordinator, LEFT_OPEN).await,
            events(self.dir(), &office.coordinator, GIVEN_UP).await,
        )
    }
}

/// US6.1, US6.3, US2.10: the runtime merges, and the worker that waited for it is resumed in its
/// conversation, works through its hand-off and closes the issue. Meanwhile the task is Done, the next task
/// that waited for it starts, and its pod stays. Then the pod goes, and the coordinator is told nothing.
#[tokio::test(flavor = "multi_thread")]
async fn the_worker_settles_the_issue_after_the_merge_and_then_its_pod_goes() {
    const PULL: u64 = 670;
    const ISSUE: u64 = 671;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let files = [("words.txt", "# Blue\n".to_owned())];
    let (row, _) = stand.by_flow(&office, &files, Some(ISSUE)).await;
    let task = row.task.clone().unwrap();
    let next = json!({"project": A, "title": "two", "brief": "make it red", "after": task});
    let next = stand.call(&office, "enqueue_task", next).await.unwrap();
    stand.builds(&row, PULL).await;
    stand.is_merged(&office, &row, PULL).await;

    let told = stand.is_asked(&row, 1).await;
    assert!(told.contains("make it blue"), "one conversation: {told}");
    let at = stand.worktree(&row);
    let launched = Launched::last_in(&at);
    assert_eq!(stand.task(&office, &task).await["phase"], "done");
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Running);
    let (second, _) = stand.works_on(&office, next["id"].as_str().unwrap()).await;
    assert_ne!(second.unit, row.unit);
    assert_eq!(names(&launched.walks(&["at", "done"])), ["hand-off"]);
    assert!(launched
        .asks(&["next"])
        .0
        .starts_with("action done: hand-off"));

    let github = &stand.listener.github;
    github.issue_is("acme/a", ISSUE, "closed");
    let report = json!({"outcome": "finished", "body": "- blue: holds, blue.txt is on main"});
    let of_another = stand.call(&office, "report_hand_off", report.clone()).await;
    let refused = of_another.unwrap_err();
    assert_eq!(refused.code, "coordinator_not_ready", "{refused:?}");
    let said = stand.worker_says(&row, "report_hand_off", report).await;
    assert_eq!(said.unwrap()["hand_off"], "ended");
    until("its pod went", async || {
        let left = stand.workers().await;
        left.iter().all(|w| w.unit == second.unit)
    })
    .await;
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Done);
    let reads = github.requests();
    let read = reads
        .iter()
        .filter(|r| r.method == "GET" && r.path == format!("/repos/acme/a/issues/{ISSUE}"));
    assert!(read.count() >= 2, "at the start and after the report");
    assert_eq!(stand.hand_off_events(&office).await, (vec![], vec![]));
}

/// US6.2, US6.11, US3.4: the project replaced the hand-off with a step that leaves the issue open. It runs as
/// it was at the start, although the merged work changed it, and the coordinator is told once.
#[tokio::test(flavor = "multi_thread")]
async fn an_issue_that_a_projects_own_hand_off_leaves_open_is_told_once() {
    const PULL: u64 = 680;
    const ISSUE: u64 = 681;
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand
        .by_flow(&office, &announces("first"), Some(ISSUE))
        .await;
    stand.builds(&row, PULL).await;
    publish(stand.listener.hub.path(), "acme/a", |root| {
        put(root, &announces("second"))
    });
    stand.is_merged(&office, &row, PULL).await;
    stand.is_asked(&row, 1).await;
    let launched = Launched::last_in(&stand.worktree(&row));
    let did = launched.walks(&["at", "done"]);
    let [(_, printed)] = &did[..] else {
        panic!("one step: {did:?}")
    };
    assert!(printed.contains("announced: first"), "{printed}");
    let report = json!({"outcome": "finished", "body": "announced"});
    let said = stand.worker_says(&row, "report_hand_off", report).await;
    said.unwrap();
    stand.nothing_left(&office).await;
    until("the coordinator is told", async || {
        !stand.hand_off_events(&office).await.0.is_empty()
    })
    .await;
    stand.later(60);
    tokio::time::sleep(Duration::from_secs(2)).await;
    let (open, given_up) = stand.hand_off_events(&office).await;
    let [told] = &open[..] else {
        panic!("once: {open:?}")
    };
    assert_eq!(told["issue"], format!("acme/a#{ISSUE}"));
    assert_eq!(
        (&told["outcome"], &told["report"]),
        (&json!("finished"), &json!("announced"))
    );
    assert!(given_up.is_empty(), "{given_up:?}");
}

/// FR-029, D90: an issue that GitHub does not give after the report is read again for 10 minutes. Then the
/// coordinator is told once, with why nobody knows of it; and nothing when it was closed and is read in time.
#[tokio::test(flavor = "multi_thread")]
async fn an_issue_that_cannot_be_read_is_told_after_ten_minutes() {
    for (issue, back) in [(690, false), (691, true)] {
        let (stand, office) = Stand::with_clean_office(Turns::End).await;
        let (row, _) = stand.by_flow(&office, &announces("it"), Some(issue)).await;
        let done = json!({"outcome": "succeeded", "body": "nothing to change"});
        stand.worker_says(&row, "report_done", done).await.unwrap();
        stand.is_asked(&row, 1).await;
        let github = &stand.listener.github;
        let path = format!("/repos/acme/a/issues/{issue}");
        github.fail(&path, 503);
        let report = json!({"outcome": "finished", "body": "announced"});
        let said = stand.worker_says(&row, "report_hand_off", report).await;
        said.unwrap();
        stand.nothing_left(&office).await;
        stand.passes(560).await;
        assert_eq!(stand.hand_off_events(&office).await, (vec![], vec![]));
        if back {
            github.issue_is("acme/a", issue, "closed");
            github.fail(&path, 200);
        }
        stand.passes(60).await;
        until("its end is settled", async || {
            let left = read(stand.dir(), |db| {
                SqlHandOffsStore::new(db, TenantId::default()).unsettled()
            });
            left.await.unwrap().is_empty()
        })
        .await;
        stand.passes(60).await;
        let (open, given_up) = stand.hand_off_events(&office).await;
        assert!(given_up.is_empty(), "{given_up:?}");
        if back {
            assert!(open.is_empty(), "{open:?}");
            continue;
        }
        let [told] = &open[..] else {
            panic!("once: {open:?}")
        };
        assert_eq!(told["issue"], format!("acme/a#{issue}"));
        let why = told["unknown"].as_str().unwrap();
        assert!(why.contains("503"), "{why}");
    }
}

/// US6.4, FR-031, over a new pod too: a worker whose turn ends without a report is asked once more, then its
/// unit is closed and the coordinator is told once. The task stays Done.
#[tokio::test(flavor = "multi_thread")]
async fn a_hand_off_that_is_not_reported_is_given_up_and_told_once() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    let done = json!({"outcome": "succeeded", "body": "nothing to change"});
    stand.worker_says(&row, "report_done", done).await.unwrap();
    stand.is_asked(&row, 1).await;
    stand.passes(40).await;
    stand.is_asked(&row, 2).await;
    stand.passes(40).await;
    stand.nothing_left(&office).await;
    assert_eq!(stand.task(&office, &task).await["phase"], "done");
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Done);
    until("the coordinator is told", async || {
        !stand.hand_off_events(&office).await.1.is_empty()
    })
    .await;
    let (open, given_up) = stand.hand_off_events(&office).await;
    assert!(open.is_empty(), "{open:?}");
    let [told] = &given_up[..] else {
        panic!("once: {given_up:?}")
    };
    assert_eq!((&told["task"], &told["tries"]), (&json!(task), &json!(2)));
    assert_eq!(told["reason"], "its turn ended without a report");
}

/// US2.11: the project's text for its workers says nothing of a flow, so the prompt of the hand-off brings
/// what the worker has to know of it. A task without an issue whose worker says that something is left is
/// told as well.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_with_the_projects_own_instructions_gets_the_hand_off_with_its_prompt() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let own = [(WORKER, "<!-- micold: replace -->\nOnly this.\n".to_owned())];
    let (row, _) = stand.by_flow(&office, &own, None).await;
    let before = stdin_of(&stand, &row);
    assert!(!before.contains("hand-off"), "{before}");
    let done = json!({"outcome": "succeeded", "body": "nothing to change"});
    stand.worker_says(&row, "report_done", done).await.unwrap();
    let told = stand.is_asked(&row, 1).await;
    assert_eq!(told.matches("| done | `hand-off` | ").count(), 1, "{told}");
    // As the prompt has it: the variable names the program that the worker calls.
    let launched = Launched::last_in(&stand.worktree(&row));
    let program = launched.variable("MICOLD_FLOW_PROGRAM");
    assert_eq!(program, launched.program().to_string_lossy());
    assert_eq!(names(&launched.walks(&["at", "done"])), ["hand-off"]);
    let report = json!({"outcome": "left", "body": "the logo is still red"});
    let said = stand.worker_says(&row, "report_hand_off", report).await;
    said.unwrap();
    stand.nothing_left(&office).await;
    until("the coordinator is told", async || {
        !stand.hand_off_events(&office).await.0.is_empty()
    })
    .await;
    let told = &stand.hand_off_events(&office).await.0[0];
    assert_eq!(
        (&told["issue"], &told["outcome"]),
        (&Value::Null, &json!("left"))
    );
    assert_eq!(told["report"], "the logo is still red");
}

fn stdin_of(stand: &Stand, row: &WorkerRecord) -> String {
    crate::structured::stdin_lines(&stand.worktree(row)).join("\n")
}

/// Several pull requests of one task: the hand-off begins once, after the last one is merged.
#[tokio::test(flavor = "multi_thread")]
async fn several_pull_requests_of_a_task_have_one_hand_off() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.with_pull_request(&office).await;
    let second = json!({"number": 8});
    stand.worker_says(&row, "report_pr", second).await.unwrap();
    stand.github_reads_fail();
    // The new version turns away a read that began before.
    let merged = |number: u64| {
        let sql = format!(
            "UPDATE pr_monitors SET state = 'merged', ci = 'passing', read_at = created_at + 100000, \
             version = version + 1 WHERE number = {number}"
        );
        Box::leak(sql.into_boxed_str())
    };
    stand.sql(merged(7)).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_ne!(stand.task(&office, &task).await["phase"], "done");
    assert!(!stdin_of(&stand, &row).contains("report_hand_off("));
    stand.sql(merged(8)).await;
    stand.hands_off(&row).await;
    let told = stdin_of(&stand, &row);
    assert_eq!(told.matches("report_hand_off(").count(), 1, "{told}");
    stand.nothing_left(&office).await;
    assert_eq!(stand.hand_off_events(&office).await, (vec![], vec![]));
}
