//! The pod of a worker whose task is done, by whatever route (#2915 FR-035).

use super::*;

impl Stand {
    /// A tool call of the worker of `row`.
    async fn worker_calls(&self, row: &WorkerRecord, tool: &str, args: Value) {
        let (daemon, session) = (row.instance.as_ref().unwrap(), self.session(row).await);
        let called = self.call_from(daemon, &session, tool, args).await;
        called.unwrap_or_else(|e| panic!("{tool}: {}", e.message));
    }

    /// A worker that committed a file and reported pull request 7 of its task, with the task.
    async fn with_pull_request(&self, office: &Office) -> (WorkerRecord, String) {
        let (row, task) = self.at_work(office).await;
        let at = self.worktree(&row);
        std::fs::write(at.join("mine"), "").unwrap();
        git(&at, &["add", "mine"]);
        git(&at, &["commit", "-qm", "work"]);
        self.push(&at);
        let plan = json!({"plan": "do it"});
        self.worker_calls(&row, "record_plan", plan).await;
        until("its plan is taken", async || {
            self.task(office, &task).await["phase"] == "implement"
        })
        .await;
        self.worker_calls(&row, "report_pr", json!({"number": 7}))
            .await;
        until("it waits for its checks", async || {
            self.task(office, &task).await["phase"] == "ci"
        })
        .await;
        (row, task)
    }

    /// Somebody merges pull request 7 on GitHub and the runtime reads it.
    async fn merged_on_github(&self) {
        self.github_reads_fail();
        self.sql(
            "UPDATE pr_monitors SET state = 'merged', ci = 'passing', read_at = created_at + 1",
        )
        .await;
    }
}

/// US2.12, FR-035: a worker whose task waits for its checks keeps its pod and its conversation; once
/// somebody merged its pull request on GitHub, the pod goes with no call of the coordinator.
#[tokio::test(flavor = "multi_thread")]
async fn a_merge_on_github_gives_the_pod_back_and_waiting_for_checks_does_not() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.with_pull_request(&office).await;
    until("its worker is parked", async || {
        stand.unit(&row).await.is_parked()
    })
    .await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    let [waits] = &stand.workers().await[..] else {
        panic!("its pod stays while it waits")
    };
    assert_eq!((waits.state, waits.over), (WorkerState::Running, None));
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Running);

    stand.merged_on_github().await;
    stand.nothing_left(&office).await;
    assert_eq!(stand.task(&office, &task).await["phase"], "done");
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Done);
    assert!(stand.kept_told(&office).await.is_empty());
}

/// FR-018, FR-035: a merge on GitHub takes no unsaved work with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_merge_on_github_keeps_the_pod_that_holds_unsaved_work() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.with_pull_request(&office).await;
    std::fs::write(stand.worktree(&row).join("draft"), "").unwrap();
    stand.merged_on_github().await;
    let kept = stand
        .worker_when("it is kept", |w| w.state == WorkerState::Kept)
        .await;
    assert!(kept.unsaved.unwrap().contains("draft"));
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Done);
    assert_eq!(stand.kept_told(&office).await.len(), 1);
}

/// FR-017, FR-035: a task that is done without a pull request gives its pod back as well.
#[tokio::test(flavor = "multi_thread")]
async fn a_task_that_is_done_without_a_pull_request_gives_its_pod_back() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.briefed(&office).await;
    let done = json!({"outcome": "succeeded"});
    stand.worker_calls(&row, "report_done", done).await;
    stand.nothing_left(&office).await;
    assert_eq!(stand.task(&office, &task).await["phase"], "done");
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Done);
}
