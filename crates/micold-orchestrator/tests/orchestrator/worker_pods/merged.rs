//! A worker whose pull request merged (#2967), or whose task waits for the checks, the review or the merge
//! of its pull request, or for another task (#2968 US2).

use super::away::blocks;
use super::done::{shown, start_session};
use super::hold::SlowRead;
use super::*;
use micold_orchestrator::coordination::pr_monitors_store::{Monitor, SqlPrStore};

/// The unit is closed after `report_done` with a merged pull request: its place on the host is free,
/// although the squashed commit is on no remote.
#[tokio::test(flavor = "multi_thread")]
async fn closing_a_done_worker_with_a_merged_pr_frees_its_place() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    let at = stand.worktree(&row);
    std::fs::write(at.join("mine"), "").unwrap();
    git(&at, &["add", "mine"]);
    git(&at, &["commit", "-qm", "squashed"]);
    let head = git(&at, &["rev-parse", "HEAD"]);
    stand.github_reads_fail();
    let monitor = format!(
        "INSERT INTO pr_monitors (id, tenant_id, coordinator_id, project, repository, number, state, \
         ci, review, head_sha, version, read_at, failing_checks, created_at) VALUES ('m1', 'default', '{}', '{A}', 'a', 7, \
         'merged', 'none', 'none', '{head}', 1, 1, '[]', 1)",
        office.coordinator
    );
    stand.sql(Box::leak(monitor.into_boxed_str())).await;
    until("its turn ended", async || !stand.in_turn(&row)).await;
    let daemon = row.instance.clone().unwrap();
    let units = stand.units().await;
    let unit = units.iter().find(|u| u.record.id.as_str() == row.unit);
    let session = unit.unwrap().session_id.clone().unwrap();
    let done = json!({"outcome": "succeeded", "prs": [{"number": 7}]});
    stand
        .call_from(&daemon, &session, "report_done", done)
        .await
        .unwrap();
    let closed = stand.close(&office, &row).await;
    assert_eq!(closed["state"], "done", "{closed}");
    stand.nothing_left(&office).await;
    assert!(stand.kept_told(&office).await.is_empty());
}

/// What GitHub says of pull request `number` from now on. The runtime reads it no more: every 20 seconds of real
/// time it would write over it what the played GitHub has, which is nothing.
async fn github_says(stand: &Stand, number: u64, facts: &str) {
    until("the pull request was read", async || {
        let prs = |db| SqlPrStore::new(db, TenantId::default()).list(None).unwrap();
        let read_once = |m: &Monitor| m.number == number && m.read_at > 0;
        read(stand.dir(), prs).await.iter().any(read_once)
    })
    .await;
    let sql = format!(
        "UPDATE pr_monitors SET {facts}, read_at = created_at + 1, facts_at = 9999999999999, \
         version = version + 1, ended_at = 1 WHERE number = {number}"
    );
    stand.sql(Box::leak(sql.into_boxed_str())).await;
}

const FAILED: &str =
    "ci = 'failing', failing_checks = '[\"build\"]', checks_at = '2026-12-28T10:00:00Z'";
const GREEN: &str = "ci = 'passing', failing_checks = '[]', mergeable = 'mergeable'";

impl Stand {
    async fn phase_is(&self, office: &Office, task: &str, phase: &str) {
        until(phase, async || {
            self.task(office, task).await["phase"] == phase
        })
        .await;
    }
}

/// US2.4, US2.5, FR-016: a task that waits for its checks gives the place to another one; its failed checks
/// bring its worker back to IMPLEMENT before a new start gets the next place, in the same conversation.
#[tokio::test(flavor = "multi_thread")]
async fn failed_checks_bring_it_back_before_a_new_start() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    stand.places(2);
    let (row, task) = stand.with_pull_request(&office).await;
    let (session, at) = (stand.session(&row).await, stand.worktree(&row));
    std::fs::write(at.join("draft"), "").unwrap();
    let away = stand.is_away(&row).await;
    assert_eq!(
        (away.state, away.wanted_since),
        (WorkerState::Running, None)
    );
    let item = stand.task(&office, &task).await;
    assert_eq!(
        (&item["phase"], &item["holds_slot"]),
        (&json!("ci"), &json!(true))
    );
    assert_ne!(item["waiting"]["cause"], "machine", "{item}");
    let (other, blocks_it) = stand.takes_the_place(&office, "two").await;
    let later = stand.enqueue(&office, "later").await;

    github_says(&stand, 7, FAILED).await;
    let wanted = |w: &WorkerRecord| w.pod == PodAt::Away && w.wanted_since.is_some();
    stand
        .row_that(&row.unit, "it waits for a place", wanted)
        .await;
    let item = stand.task(&office, &task).await;
    assert_eq!(item["waiting"], json!({"cause": "machine"}), "{item}");
    std::fs::remove_file(at.join("argv-record")).unwrap();

    stand.listener.lingers(true);
    stand.order("hold_task", &blocks_it).await;
    let leaves = |w: &WorkerRecord| w.pod == PodAt::Suspending;
    stand.row_that(&other.unit, "its pod ends", leaves).await;
    let start = json!({"task": later});
    let refused = stand.call(&office, "start_task", start).await;
    assert_eq!(refused.unwrap_err().code, "no_capacity");
    stand.listener.lingers(false);
    stand.goes_before(&office, &row, &later).await;
    stand.is_back(&row).await;
    let item = stand.task(&office, &task).await;
    assert_eq!(item["phase"], "implement", "{item}");
    assert_eq!(item["holds_slot"], true, "{item}");
    stand.is_parked_no_more(&row).await;
    assert_eq!(stand.session(&row).await, session);
    let argv = crate::structured::record(&at, "argv-record");
    assert!(argv.contains("--resume"), "{argv}");
    assert!(at.join("draft").exists());
    assert_eq!(stand.task(&office, &later).await["phase"], "todo");
    assert!(stand.listener.most() <= 2, "{}", stand.listener.most());
}

/// Spec *Concurrency*: checks that fail while the pod still goes bring the worker back once that is gone, so
/// there is one pod at a time.
#[tokio::test(flavor = "multi_thread")]
async fn checks_that_fail_while_its_pod_goes_bring_it_back_after_that() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    stand.places(2);
    stand.listener.lingers(true);
    let (row, task) = stand.with_pull_request(&office).await;
    let session = stand.session(&row).await;
    let leaves = |w: &WorkerRecord| w.pod == PodAt::Suspending;
    stand.row_that(&row.unit, "its pod ends", leaves).await;
    github_says(&stand, 7, FAILED).await;
    stand.some_looks().await;
    assert_eq!(stand.workers().await[0].pod, PodAt::Suspending);
    let item = stand.task(&office, &task).await;
    assert_eq!(item["phase"], "ci", "it waits for its pod: {item}");

    stand.listener.lingers(false);
    stand.is_back(&row).await;
    stand.phase_is(&office, &task, "implement").await;
    stand.is_parked_no_more(&row).await;
    assert_eq!(stand.session(&row).await, session);
    assert!(stand.listener.most() <= 2, "{}", stand.listener.most());
}

/// FR-004: the same while what is unsaved is still read: the pod does not go at all.
#[tokio::test(flavor = "multi_thread")]
async fn checks_that_fail_while_its_work_is_read_keep_its_pod() {
    let (stand, office) = Stand::with_slow_reads().await;
    let (row, task) = stand.at_work(&office).await;
    stand.commits(&row);
    let slow = SlowRead::of(&stand.worktree(&row));
    stand.listener.lingers(true);
    stand.reports_pull_request(&office, &row, &task, 7).await;
    slow.begins().await;
    github_says(&stand, 7, FAILED).await;
    stand.phase_is(&office, &task, "implement").await;
    slow.ends().await;
    stand.some_looks().await;
    assert_eq!(stand.workers().await[0].pod, PodAt::Present);
    stand.is_parked_no_more(&row).await;
    assert_eq!(stand.workers().await[0].pod, PodAt::Present);
}

/// FR-004: a worker that came back for its checks and reported again rests while GitHub cannot be read since: its
/// pod goes.
#[tokio::test(flavor = "multi_thread")]
async fn a_returned_worker_whose_report_is_not_read_yet_gives_its_pod_back() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.with_pull_request(&office).await;
    stand.is_away(&row).await;
    github_says(&stand, 7, FAILED).await;
    stand.is_back(&row).await;
    stand.phase_is(&office, &task, "implement").await;
    stand.is_parked_no_more(&row).await;
    until("its turn ended", async || !stand.in_turn(&row)).await;

    stand.github_reads_fail();
    // Read last before it reports again.
    let read_before = "UPDATE pr_monitors SET facts_at = 1, version = version + 1";
    stand.sql(read_before).await;
    stand
        .worker_calls(&row, "report_pr", json!({"number": 7}))
        .await;
    until("it is parked", async || stand.unit(&row).await.is_parked()).await;
    let away = stand.is_away(&row).await;
    assert_eq!(
        (away.state, away.wanted_since),
        (WorkerState::Running, None)
    );
    assert_eq!(stand.task(&office, &task).await["phase"], "implement");
}

/// US2.6, FR-016: green checks give a REVIEW/SHIP slot with no free place and no pod; a conflict then
/// brings the task back to IMPLEMENT with its worker.
#[tokio::test(flavor = "multi_thread")]
async fn green_checks_take_a_review_slot_without_a_pod() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    stand.places(2);
    let (row, task) = stand.with_pull_request(&office).await;
    stand.is_away(&row).await;
    let (_, blocks_it) = stand.takes_the_place(&office, "two").await;

    github_says(&stand, 7, GREEN).await;
    stand.phase_is(&office, &task, "review_ship").await;
    stand.some_looks().await;
    let item = stand.task(&office, &task).await;
    assert_eq!(item["holds_slot"], true, "{item}");
    let rests = stand.is_away(&row).await;
    assert_eq!(rests.wanted_since, None);
    assert_eq!(
        stand.listener.there(),
        2,
        "the coordinator's and the other's"
    );

    github_says(&stand, 7, "mergeable = 'conflicting'").await;
    let wanted = |w: &WorkerRecord| w.wanted_since.is_some();
    stand
        .row_that(&row.unit, "it waits for a place", wanted)
        .await;
    stand.order("hold_task", &blocks_it).await;
    stand.is_back(&row).await;
    let item = stand.task(&office, &task).await;
    assert_eq!(
        (&item["phase"], &item["holds_slot"]),
        (&json!("implement"), &json!(true))
    );
}

/// US2.3: the worker of a task that the board pauses for the task it comes after has no pod, and comes
/// back in its conversation when its task needs it.
#[tokio::test(flavor = "multi_thread")]
async fn paused_task_gives_its_place_and_returns_with_its_conversation() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    stand.places(2);
    let (before, first) = stand.with_pull_request(&office).await;
    stand.is_away(&before).await;
    let task = stand.enqueue(&office, "after").await;
    let edge = json!({"task": task, "after": first});
    stand.call(&office, "set_task_after", edge).await.unwrap();
    stand.start_of(&office, &task).await;
    let row = stand.row_when(&task, |w| w.briefed).await;
    until("its turn ended", async || !stand.in_turn(&row)).await;
    let (session, at) = (stand.session(&row).await, stand.worktree(&row));
    crate::ws_stateless_restart::leave_conversation(&at, session.parse().unwrap());
    std::fs::write(at.join("draft"), "").unwrap();
    stand.makes_pull_request(&office, &row, &task, 8).await;
    github_says(&stand, 8, GREEN).await;
    until("it is paused", async || {
        let item = stand.task(&office, &task).await;
        item["holds_slot"] == false && item["waiting"] == json!({"cause": "dependency"})
    })
    .await;
    let away = stand.is_away(&row).await;
    assert_eq!(away.wanted_since, None);
    let (other, _) = stand.takes_the_place(&office, "third").await;

    std::fs::remove_file(at.join("argv-record")).unwrap();
    github_says(&stand, 8, FAILED).await;
    let wanted = |w: &WorkerRecord| w.wanted_since.is_some();
    stand
        .row_that(&row.unit, "it waits for a place", wanted)
        .await;
    assert_eq!(stand.close(&office, &other).await["state"], "done");
    stand.is_back(&row).await;
    stand.phase_is(&office, &task, "implement").await;
    assert_eq!(stand.session(&row).await, session);
    let argv = crate::structured::record(&at, "argv-record");
    assert!(argv.contains("--resume"), "{argv}");
    assert!(at.join("draft").exists());
}

/// US2.7: a worker with an unanswered question to the user keeps its pod.
#[tokio::test(flavor = "multi_thread")]
async fn unanswered_question_keeps_the_pod() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    let question = json!({"subject": "Which one?", "request_id": "q1"});
    stand.worker_calls(&row, "ask_coordinator", question).await;
    until("it is blocked", async || {
        blocks(&stand.task(&office, &task).await) == ["question"]
    })
    .await;
    stand.leaps(700).await;
    stand.some_looks().await;
    let stays = &stand.workers().await[0];
    assert_eq!(
        (stays.pod, stays.state),
        (PodAt::Present, WorkerState::Running)
    );
}

/// FR-010: the session that a user starts for a parked worker brings its pod back and is left alone by
/// the board, until no turn ran in it for ten minutes.
#[tokio::test(flavor = "multi_thread")]
async fn start_session_on_a_parked_task_runs_then_goes_idle() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.with_pull_request(&office).await;
    let session = stand.session(&row).await;
    stand.is_away(&row).await;
    let started = start_session(&stand, &row.unit).await;
    assert_eq!(started["type"], "ok", "{started}");
    let back = stand.is_back(&row).await;
    assert_eq!((back.by_hand, back.state), (true, WorkerState::Running));
    for _ in 0..4 {
        stand.passes(10).await;
        stand.some_looks().await;
    }
    let child = shown(&stand, &office, &row.unit).await;
    assert!(child.get("without_pod").is_none(), "{child}");
    let mut ws = stand.api.client().await;
    let listed = ws.ask(json!({"id": 1, "type": "list_sessions"})).await;
    let mut sessions = listed["rows"].as_array().unwrap().iter();
    let live = sessions.find(|s| s["id"] == json!(session)).unwrap();
    assert_ne!(live["state"], "stopped", "{live}");
    assert!(stand.unit(&row).await.is_parked());
    assert_eq!(stand.task(&office, &task).await["phase"], "ci");

    stand.leaps(601).await;
    let away = stand.is_away(&row).await;
    assert_eq!((away.by_hand, away.wanted_since), (false, None));
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Running);
}

/// #2899: the answer to a worker whose task waits for its checks brings its pod back for that turn, in the
/// same conversation, and the pod goes again with no ten minutes of a session that a user started.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_brings_a_parked_worker_back_for_its_turn() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.with_pull_request(&office).await;
    let question = json!({"subject": "Which one?", "request_id": "q1"});
    stand.worker_calls(&row, "ask_coordinator", question).await;
    let session = stand.session(&row).await;
    stand.is_away(&row).await;

    let answer = json!({"request_id": "q1", "text": "Port 80."});
    stand
        .call(&office, "answer_question", answer)
        .await
        .unwrap();
    let back = |w: &WorkerRecord| w.pod == PodAt::Present;
    stand.row_that(&row.unit, "its pod is back", back).await;
    stand.is_parked_no_more(&row).await;
    assert_eq!(stand.session(&row).await, session);
    assert_eq!(stand.task(&office, &task).await["phase"], "ci");

    let away = stand.is_away(&row).await;
    assert_eq!((away.by_hand, away.wanted_since), (false, None));
    stand.some_looks().await;
    assert_eq!(
        stand.workers().await[0].wanted_since,
        None,
        "once for one answer"
    );
}

impl Stand {
    /// The worker of `row` reports pull request `number`, with `more_follows` when it is given.
    async fn reports_part(&self, row: &WorkerRecord, number: u64, more: Option<bool>) {
        let mut args = json!({ "number": number });
        if let Some(more) = more {
            args["more_follows"] = json!(more);
        }
        self.worker_calls(row, "report_pr", args).await;
    }

    /// The bodies of the `returned` events about parts that merged.
    async fn parts_told(&self, office: &Office) -> Vec<Value> {
        let id = office.coordinator.clone();
        let all = read(self.dir(), move |db| {
            SqlMessageStore::new(db, TenantId::default())
                .list(&id)
                .unwrap()
        })
        .await;
        let returned = |m: &micold_core::coordination::message::StoredMessage| {
            m.message.event_type.as_deref() == Some("returned")
        };
        let told = all.iter().map(|(m, _)| m).filter(|m| returned(m));
        told.map(|m| serde_json::from_str::<Value>(&m.message.body).unwrap())
            .filter(|body| body["cause"] == "part_merged")
            .collect()
    }

    /// The bodies of every `returned` and `resumed` event.
    async fn messages_of(&self, office: &Office) -> Vec<String> {
        let id = office.coordinator.clone();
        let all = read(self.dir(), move |db| {
            SqlMessageStore::new(db, TenantId::default())
                .list(&id)
                .unwrap()
        })
        .await;
        all.into_iter().map(|(m, _)| m.message.body).collect()
    }

    /// The types of the coordinator's events.
    async fn events_of(&self, office: &Office) -> Vec<String> {
        let id = office.coordinator.clone();
        let all = read(self.dir(), move |db| {
            SqlMessageStore::new(db, TenantId::default())
                .list(&id)
                .unwrap()
        })
        .await;
        all.into_iter()
            .filter_map(|(m, _)| m.message.event_type)
            .collect()
    }

    /// Whether `list_prs` calls a unit of pull request `number` ready to close.
    async fn ready_to_close(&self, office: &Office, number: u64) -> bool {
        let listed = self.call(office, "list_prs", json!({})).await.unwrap();
        let prs = listed["prs"].as_array().unwrap();
        let pr = prs.iter().find(|p| p["number"] == number).unwrap();
        let units = pr["units"].as_array().unwrap();
        units.iter().any(|u| u["ready_to_close"] == true)
    }

    /// A task whose first pull request, 7, merged with more to follow: the worker that goes on, and
    /// the task.
    async fn after_the_first_part(&self, office: &Office) -> (WorkerRecord, String) {
        let (row, task) = self.with_pull_request(office).await;
        self.reports_part(&row, 7, Some(true)).await;
        self.is_away(&row).await;
        github_says(self, 7, MERGED).await;
        self.phase_is(office, &task, "implement").await;
        (self.is_back(&row).await, task)
    }
}

const MERGED: &str = "state = 'merged', ci = 'passing'";

/// FR-039, SC-014: a task with two pull requests in a row goes back to its worker after the first and
/// is done after the second.
#[tokio::test(flavor = "multi_thread")]
async fn two_pull_requests_in_a_row_end_the_task_after_the_second() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.after_the_first_part(&office).await;
    let item = stand.task(&office, &task).await;
    assert_eq!(item["holds_slot"], true, "{item}");
    let told = stand.parts_told(&office).await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0]["prs"][0]["pr"], "a#7", "{told:?}");
    assert!(!stand.ready_to_close(&office, 7).await);

    // The merged one reported again, by its worker or the coordinator, changes nothing.
    let daemon = row.instance.clone().unwrap();
    let session = stand.session(&row).await;
    let again = json!({"number": 7, "more_follows": false});
    let answer = stand.call_from(&daemon, &session, "report_pr", again).await;
    let answer = answer.unwrap();
    let next = answer["next"].as_str().unwrap();
    assert!(next.contains("merged"), "{next}");
    let watched = json!({"project": A, "number": 7, "task": task});
    stand.call(&office, "watch_pr", watched).await.unwrap();
    stand.some_looks().await;
    assert_eq!(stand.task(&office, &task).await["phase"], "implement");

    stand.reports_part(&row, 8, None).await;
    stand.phase_is(&office, &task, "ci").await;
    github_says(&stand, 8, MERGED).await;
    stand.hands_off(&office, &row, &task).await;
    stand.phase_is(&office, &task, "done").await;
    assert_eq!(stand.parts_told(&office).await.len(), 1);
}

/// FR-039: the flag, and that a merge was handed back, outlive the orchestrator.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_between_two_pull_requests_keeps_the_task() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.with_pull_request(&office).await;
    stand.reports_part(&row, 7, Some(true)).await;
    let stand = stand.restart().await;
    github_says(&stand, 7, MERGED).await;
    stand.phase_is(&office, &task, "implement").await;
    let stand = stand.restart().await;
    stand.some_looks().await;
    assert_eq!(stand.task(&office, &task).await["phase"], "implement");
    assert_eq!(stand.parts_told(&office).await.len(), 1);
}

/// FR-039, FR-047: a part merged on GitHub goes on with and without required approval; only with it
/// is the task marked.
#[tokio::test(flavor = "multi_thread")]
async fn a_part_merged_outside_the_runtime_goes_on() {
    for required in [true, false] {
        let (stand, office) = Stand::with_clean_office(Turns::End).await;
        if !required {
            stand
                .sql("UPDATE project_registry SET require_approval = 0")
                .await;
        }
        stand.after_the_first_part(&office).await;
        let marked = async || {
            let told = stand.events_of(&office).await;
            told.iter().any(|event| event == "merged_without_approval")
        };
        if required {
            until("the merge is marked", marked).await;
        } else {
            stand.some_looks().await;
            assert!(!marked().await);
        }
    }
}

/// FR-039, #2956: a held task whose part merged stays on hold; it goes on with the resume.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_task_goes_on_with_its_next_part_after_the_resume() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.with_pull_request(&office).await;
    stand.reports_part(&row, 7, Some(true)).await;
    stand.order("hold_task", &task).await;
    github_says(&stand, 7, MERGED).await;
    stand.some_looks().await;
    let item = stand.task(&office, &task).await;
    assert_eq!(item["phase"], "ci", "{item}");
    assert!(stand.parts_told(&office).await.is_empty());

    stand.order("resume_task", &task).await;
    stand.phase_is(&office, &task, "implement").await;
    until("its worker was told", async || {
        let told = stand.messages_of(&office).await;
        told.iter().any(|body| body.contains("part_merged"))
    })
    .await;
    stand.some_looks().await;
    let told = stand.messages_of(&office).await;
    let of_the_part = told.iter().filter(|body| body.contains("part_merged"));
    assert_eq!(of_the_part.count(), 1, "one message: {told:?}");
}

/// FR-039: `done` with success says that nothing follows, after the first part and before its merge.
#[tokio::test(flavor = "multi_thread")]
async fn done_with_success_ends_a_task_with_all_its_parts_merged() {
    let done = json!({"outcome": "succeeded"});
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.after_the_first_part(&office).await;
    // Nothing more to merge: it says whether the task is complete (#3159).
    let answers = json!({"prs_merged": true, "issue": "none"});
    let handed = json!({"outcome": "succeeded", "handoff": answers});
    stand.worker_calls(&row, "report_done", handed).await;
    stand.phase_is(&office, &task, "done").await;

    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.with_pull_request(&office).await;
    stand.reports_part(&row, 7, Some(true)).await;
    stand.worker_calls(&row, "report_done", done).await;
    assert_eq!(stand.task(&office, &task).await["phase"], "ci");
    github_says(&stand, 7, MERGED).await;
    stand.hands_off(&office, &row, &task).await;
    stand.phase_is(&office, &task, "done").await;
}

/// FR-039: a unit closed before the last part ends the task failed.
#[tokio::test(flavor = "multi_thread")]
async fn closing_the_unit_between_two_parts_fails_the_task() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.after_the_first_part(&office).await;
    stand.close(&office, &row).await;
    stand.phase_is(&office, &task, "failed").await;
}
