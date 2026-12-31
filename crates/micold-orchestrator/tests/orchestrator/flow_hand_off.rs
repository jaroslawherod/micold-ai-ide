//! The hand-off of a finished task (#3060 US6: T071), over a real orchestrator, a played listener and real
//! daemons: after the merge the worker gets one more turn in its conversation, settles the issue by the
//! flow of its start, and only then its pod goes.

use micold_core::coordination::hand_off::HandOffState;
use micold_core::coordination::unit::UnitState;
use micold_core::sessions::session::SessionId;
use micold_orchestrator::coordination::hand_offs_store::SqlHandOffsStore;

use super::flow_start::{publish, FLOW, LIGHT};
use super::flow_worker::{commits, events, names, put, Launched, WORKER};
use super::hold::SlowRead;
use super::*;

const LEFT_OPEN: &str = "issue_left_open";
const GIVEN_UP: &str = "hand_off_given_up";

/// A flow whose hand-off is a command that says `word` and leaves the issue as it is.
fn announces(word: &str) -> Vec<(&'static str, String)> {
    let own = format!("[actions.hand-off]\nreplace = {{ run = \"echo announced: {word}\" }}\n");
    vec![(FLOW, format!("{LIGHT}{own}"))]
}

impl Stand {
    /// The worker of `row` plans, commits a change, does the steps for it and reports pull request `number`, which
    /// is green.
    async fn builds(&self, row: &WorkerRecord, number: u64) {
        let plan = json!({"plan": "make it blue"});
        self.worker_says(row, "record_plan", plan).await.unwrap();
        let at = self.worktree(row);
        commits(&at, "blue.txt", "blue\n");
        Launched::last_in(&at).walks(&["at", "implement"]);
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

    /// Waits until the ends of the hand-offs are settled: their issues are read and the coordinator is told
    /// what there is to tell. The board does that on its own, also after the pod of the worker is gone.
    pub(super) async fn is_settled(&self) {
        let none_left = async || {
            let left = read(self.dir(), |db| {
                SqlHandOffsStore::new(db, TenantId::default()).unsettled()
            });
            left.await.unwrap().is_empty()
        };
        // An issue that was not read is read again only after a while of the clock.
        self.waits_over_time("its end is settled", none_left).await;
    }

    /// Waits until `holds`, and moves the clock on while it does not: for what is tried again after a while.
    async fn waits_over_time(&self, what: &str, holds: impl AsyncFn() -> bool) {
        for _ in 0..40 {
            for _ in 0..40 {
                if holds().await {
                    return;
                }
                tokio::time::sleep(LOOK).await;
            }
            self.passes(30).await;
        }
        panic!("not in time: {what}");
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
    assert_eq!(stand.task(&office, &task).await["phase"], "handoff");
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
    let report = json!({"prs_merged": true, "issue": "closed", "body": "- blue: holds, blue.txt is on main"});
    let of_another = stand.call(&office, "report_hand_off", report.clone()).await;
    let refused = of_another.unwrap_err();
    assert_eq!(refused.code, "coordinator_not_ready", "{refused:?}");
    let said = stand.worker_says(&row, "report_hand_off", report).await;
    assert!(said.unwrap()["task"].is_string());
    until("its pod went", async || {
        let left = stand.workers().await;
        left.iter().all(|w| w.unit == second.unit)
    })
    .await;
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Done);
    stand.is_settled().await;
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
    let report = json!({"prs_merged": true, "issue": "closed", "body": "announced"});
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
        let report = json!({"prs_merged": true, "issue": "closed", "body": "announced",
            "remaining": ["the second colour"]});
        let said = stand.worker_says(&row, "report_hand_off", report).await;
        said.unwrap();
        stand.nothing_left(&office).await;
        stand.passes(560).await;
        assert_eq!(stand.hand_off_events(&office).await, (vec![], vec![]));
        if back {
            github.issue_is("acme/a", issue, "closed");
            github.fail(&path, 200);
        } else {
            // A read just before the ten minutes, as a slow look of the board makes it: the next one is due
            // only after the clock of this test stops below.
            let reads = || {
                let all = github.requests();
                all.iter().filter(|r| r.path == path).count()
            };
            let before = reads();
            stand.leaps(35).await;
            until("it is read again", async || reads() > before).await;
        }
        // To 620 s after the report.
        stand.passes(if back { 60 } else { 25 }).await;
        stand.is_settled().await;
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
        // What the report names as left is not lost with the read (#3062).
        assert_eq!(told["remaining"], json!(["the second colour"]), "{told}");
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
    let report = json!({"prs_merged": true, "issue": "open", "remaining": ["the logo"], "body": "the logo is still red"});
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
    let (row, task) = stand.at_work(&office).await;
    // Its files outlive its pod, which goes while the task waits for a merge.
    let at = stand.worktree(&row);
    let asked = || {
        let told = crate::structured::stdin_lines(&at).join("\n");
        told.matches("report_hand_off(").count()
    };
    stand.makes_pull_request(&office, &row, &task, 7).await;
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
    assert_eq!(asked(), 0);
    stand.sql(merged(8)).await;
    // Looked at before it reports: after that its pod goes with its files.
    stand.is_asked(&row, 1).await;
    stand.some_looks().await;
    assert_eq!(asked(), 1);
    stand.hands_off(&row).await;
    stand.nothing_left(&office).await;
    stand.is_settled().await;
    assert_eq!(stand.hand_off_events(&office).await, (vec![], vec![]));
}

fn id_of(session: &str) -> SessionId {
    SessionId::from_uuid(session.parse().unwrap())
}

impl Stand {
    /// What the web client is answered.
    async fn web(&self, ask: Value) -> Value {
        self.api.client().await.ask(ask).await
    }

    /// The worker of `row` ends its hand-off, and its unit is closed.
    async fn reports_the_end(&self, row: &WorkerRecord) {
        let report = json!({"prs_merged": true, "issue": "closed", "body": "each line holds"});
        let said = self.worker_says(row, "report_hand_off", report).await;
        said.unwrap();
        until("its unit is closed", async || {
            self.unit(row).await.record.state == UnitState::Done
        })
        .await;
    }

    /// A finished worker that left the file `draft`, in whose pod a person runs the session: its row and
    /// the session.
    async fn with_a_person(&self, office: &Office) -> (WorkerRecord, String) {
        let (row, _) = self.at_work(office).await;
        std::fs::write(self.worktree(&row).join("draft"), "").unwrap();
        let session = self.session(&row).await;
        let done = json!({"outcome": "succeeded", "body": "nothing to change"});
        self.worker_says(&row, "report_done", done).await.unwrap();
        self.is_asked(&row, 1).await;
        until("its turn ended", async || !self.in_turn(&row)).await;
        self.reports_the_end(&row).await;
        self.is_put_away(&row).await;
        let start = json!({"id": 1, "type": "start_worker_session", "unit": row.unit});
        let started = self.web(start).await;
        assert_eq!(started["type"], "ok", "{started}");
        self.is_back(&row).await;
        (row, session)
    }

    async fn is_put_away(&self, row: &WorkerRecord) {
        let is_away = |w: &WorkerRecord| w.unit == row.unit && w.pod == PodAt::Away;
        // What could not be read in time is read again after a while.
        let away = async || self.workers().await.iter().any(is_away);
        self.waits_over_time("its files are kept without a pod", away)
            .await;
    }

    /// The pod of `row` is kept, with its session live and not parked, long after nothing ran in it.
    async fn stays_with_its_person(&self, row: &WorkerRecord) {
        for _ in 0..2 {
            self.leaps(700).await;
            self.passes(40).await;
        }
        let now = self
            .workers()
            .await
            .into_iter()
            .find(|w| w.unit == row.unit);
        let now = now.expect("its pod is there");
        assert_eq!((now.state, now.pod), (WorkerState::Kept, PodAt::Present));
        let unit = self.unit(row).await;
        assert!(unit.person_since.is_some() && !unit.is_parked(), "{unit:?}");
        let state = self.state_of(now.instance.as_ref().unwrap());
        assert!(state.structured_running(id_of(&unit.session_id.unwrap())));
    }
}

/// US6.6 to US6.9, FR-033 to FR-035, SC-007: what is sent during the hand-off reaches the worker, and what
/// it did not read is told. After it the coordinator and the user are told that the task is finished, also
/// while a person has the session. That session is theirs: it and its pod stay until they end it.
#[tokio::test(flavor = "multi_thread")]
async fn after_the_hand_off_a_message_is_refused_and_a_persons_session_runs_on() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    let at = stand.worktree(&row);
    std::fs::write(at.join("draft"), "").unwrap();
    let session = stand.session(&row).await;
    let done = json!({"outcome": "succeeded", "body": "nothing to change"});
    stand.worker_says(&row, "report_done", done).await.unwrap();
    stand.is_asked(&row, 1).await;
    until("its turn ended", async || !stand.in_turn(&row)).await;

    let send = |text: &str| json!({"session": session, "text": text});
    let sent = stand.call(&office, "send_session_input", send("and the logo"));
    sent.await.unwrap();
    until("it has the message", async || {
        stdin_of(&stand, &row).contains("and the logo")
    })
    .await;
    for request in ["q1", "q2"] {
        let ask = json!({"request_id": request, "subject": "which blue?"});
        stand
            .worker_says(&row, "ask_coordinator", ask)
            .await
            .unwrap();
    }
    let answer = |request: &str| json!({"request_id": request, "text": "navy"});
    let told = stand.call(&office, "answer_question", answer("q1")).await;
    told.unwrap();
    stand.reports_the_end(&row).await;
    until("the unread answer is told", async || {
        !events(stand.dir(), &office.coordinator, "answer_undelivered")
            .await
            .is_empty()
    })
    .await;
    let unread = events(stand.dir(), &office.coordinator, "answer_undelivered").await;
    let [unread] = &unread[..] else {
        panic!("once: {unread:?}")
    };
    assert_eq!(
        (&unread["request_id"], &unread["text"]),
        (&json!("q1"), &json!("navy"))
    );

    let refuses = async || {
        for (tool, args) in [
            ("send_session_input", send("one more")),
            ("answer_question", answer("q2")),
        ] {
            let refused = stand.call(&office, tool, args).await.unwrap_err();
            assert_eq!(refused.code, "task_finished", "{tool}: {refused:?}");
            assert!(refused.message.contains("new task"), "{refused:?}");
        }
        let ask = json!({"id": 1, "type": "answer_question", "request_id": "q2", "text": "navy"});
        let refused = stand.web(ask).await;
        assert_eq!(refused["reason"], "task_finished", "{refused}");
    };
    refuses().await;
    until("the kept draft is told", async || {
        stand.kept_told(&office).await.len() == 1
    })
    .await;

    // The person brings the pod back to save the draft.
    stand.is_put_away(&row).await;
    let start = json!({"id": 1, "type": "start_worker_session", "unit": row.unit});
    let started = stand.web(start).await;
    assert_eq!(started["type"], "ok", "{started}");
    stand.is_back(&row).await;
    refuses().await;
    assert_eq!(stand.task(&office, &task).await["phase"], "done");
    stand.stays_with_its_person(&row).await;
    std::fs::remove_file(at.join("draft")).unwrap();
    stand.stays_with_its_person(&row).await;
    let input = stdin_of(&stand, &row);
    assert!(
        !input.contains("one more") && !input.contains("navy"),
        "{input}"
    );

    let stop = json!({"id": 1, "type": "stop_session", "daemon": row.instance, "session": session});
    let stopped = stand.web(stop).await;
    assert_eq!(stopped["type"], "ok", "{stopped}");
    stand.passes(40).await;
    stand.nothing_left(&office).await;
}

/// US6.8: a session that a person started again while the hand-off ran is not stopped when that is over, and
/// its pod is kept without a word to the coordinator, for nothing in it is unsaved. It goes once the CLI
/// has ended by itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_started_by_hand_outlives_the_hand_off() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.at_work(&office).await;
    let session = stand.session(&row).await;
    let done = json!({"outcome": "succeeded", "body": "nothing to change"});
    stand.worker_says(&row, "report_done", done).await.unwrap();
    stand.is_asked(&row, 1).await;
    until("its turn ended", async || !stand.in_turn(&row)).await;
    let daemon = row.instance.clone().unwrap();
    let again = json!({"id": 1, "type": "restart_session", "daemon": daemon, "session": session});
    let started = stand.web(again).await;
    assert_eq!(started["type"], "ok", "{started}");
    stand.reports_the_end(&row).await;
    let kept = |w: &WorkerRecord| w.state == WorkerState::Kept;
    stand.worker_when("its pod is kept", kept).await;
    stand.stays_with_its_person(&row).await;
    assert!(stand.kept_told(&office).await.is_empty());

    // As when the CLI exits: nobody asked the runtime for it.
    let state = stand.state_of(&daemon);
    let ends = id_of(&session);
    tokio::task::spawn_blocking(move || state.stop_session(ends))
        .await
        .unwrap();
    // Once it is seen down, and still down for longer than a start may take. The board ticks each second and
    // looks at the sessions when the clock is at a full ten alone, so it stands still there for a tick.
    for _ in 0..20 {
        if stand.unit(&row).await.person_since.is_none() {
            break;
        }
        stand.passes(40 - stand.now().unsigned_abs() % 10).await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
    }
    assert_eq!(stand.unit(&row).await.person_since, None);
    stand.passes(40).await;
    stand.nothing_left(&office).await;
}

/// FR-035: a prompt of a person starts a worker that is down again, as **Start session** does, so its pod
/// stays with them too.
#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_of_a_person_starts_a_finished_worker_for_them() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, session) = stand.with_a_person(&office).await;
    let daemon = row.instance.clone().unwrap();
    let stop = json!({"id": 1, "type": "stop_session", "daemon": daemon, "session": session});
    let stopped = stand.web(stop).await;
    assert_eq!(stopped["type"], "ok", "{stopped}");
    assert_eq!(stand.unit(&row).await.person_since, None);
    let state = stand.state_of(&daemon);
    until("it is down", async || {
        !state.structured_running(id_of(&session))
    })
    .await;
    let prompt = json!({"id": 1, "type": "send_prompt", "daemon": daemon, "session": session,
                        "text": "commit the draft"});
    let sent = stand.web(prompt).await;
    assert_eq!(sent["type"], "ok", "{sent}");
    until("it has the prompt", async || {
        stdin_of(&stand, &row).contains("commit the draft")
    })
    .await;
    stand.stays_with_its_person(&row).await;
}

/// FR-035: a person who is done with a session whose daemon does not answer lets go of its pod all the same:
/// the files are kept without it.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_out_of_reach_that_its_person_ends_gives_its_pod_back() {
    for ends in ["stop_session", "end_session"] {
        // A check that has begun waits for the daemon first, as long as it may take.
        let (enrol, unsaved_wait) = (CrdBounds::default().enrol, Duration::from_secs(3));
        let stand = Stand::start_reading(enrol, Some(unsaved_wait)).await;
        let (stand, office) = stand.clean().await;
        let (row, session) = stand.with_a_person(&office).await;
        let daemon = row.instance.clone().unwrap();
        stand.listener.kill(&daemon);
        stand.goes_offline(&daemon).await;
        let is_away = |w: &WorkerRecord| w.unlinked_since.is_some();
        stand.worker_when("its pod is seen away", is_away).await;
        stand.passes(200).await;
        let rows = stand.workers().await;
        assert_eq!(rows[0].pod, PodAt::Present, "it may be back");
        let end = json!({"id": 1, "type": ends, "daemon": daemon, "session": session});
        let ended = stand.web(end).await;
        assert_eq!(ended["code"], "daemon_unreachable", "{ended}");
        assert_eq!(stand.unit(&row).await.person_since, None, "{ends}");
        stand.is_put_away(&row).await;
    }
}

// A worker that gave its pod back while its task waited for the merge (#2968 M2).

impl Stand {
    /// A worker of `office` without a pod, whose pull request `number` was merged since it was given back. The
    /// played GitHub is one for all tests of a process, so each has a number of its own.
    async fn merged_without_a_pod(&self, office: &Office, number: u64) -> WorkerRecord {
        self.is_merged_later(office, number, async || {}).await
    }

    /// [`Self::merged_without_a_pod`], with `then` done before the merge.
    async fn is_merged_later(
        &self,
        office: &Office,
        number: u64,
        then: impl AsyncFnOnce(),
    ) -> WorkerRecord {
        let (row, _) = self.by_flow(office, &[], None).await;
        self.builds(&row, number).await;
        self.is_put_away(&row).await;
        then().await;
        self.is_merged(office, &row, number).await;
        row
    }

    /// Where the hand-off of `row`'s task stands, and its tries.
    async fn hand_off_at(&self, row: &WorkerRecord) -> (HandOffState, u32) {
        let task = row.task.clone().unwrap();
        let of_task = move |db| {
            let store = SqlHandOffsStore::new(db, TenantId::default());
            store.get(&task).unwrap().expect("a hand-off")
        };
        let hand_off = read(self.dir(), of_task).await;
        (hand_off.state, hand_off.tries)
    }

    async fn waits_for_its_pod(&self, row: &WorkerRecord) {
        let waits = |w: &WorkerRecord| w.pod == PodAt::Away && w.wanted_since.is_some();
        self.row_that(&row.unit, "it waits for a place", waits)
            .await;
    }

    async fn is_gone(&self, row: &WorkerRecord) {
        until("nothing of it is left", async || {
            self.workers().await.iter().all(|w| w.unit != row.unit)
        })
        .await;
        assert_eq!(self.unit(row).await.record.state, UnitState::Done);
    }
}

/// FR-028, FR-030, over #2968 FR-004: the pod comes back for the hand-off, in the conversation of the task. When
/// every place is taken it waits for one, longer than both tries may take, and none is spent.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_without_a_pod_gets_it_back_for_its_hand_off() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    stand.places(2);
    let mut blocks = String::new();
    let takes_it = async || blocks = stand.takes_the_place(&office, "two").await.1;
    let row = stand.is_merged_later(&office, 690, takes_it).await;
    let session = stand.session(&row).await;
    stand.waits_for_its_pod(&row).await;
    for _ in 0..3 {
        stand.leaps(31 * 60).await;
        stand.some_looks().await;
    }
    assert_eq!(stand.hand_off_at(&row).await, (HandOffState::Due, 0));

    stand.order("hold_task", &blocks).await;
    let told = stand.is_asked(&row, 1).await;
    assert!(told.contains("make it blue"), "one conversation: {told}");
    assert_eq!(stand.session(&row).await, session);
    assert_eq!(stand.hand_off_at(&row).await, (HandOffState::Running, 1));
    until("its turn ended", async || !stand.in_turn(&row)).await;
    stand.reports_the_end(&row).await;
    stand.is_gone(&row).await;
    stand.is_settled().await;
    assert_eq!(stand.hand_off_events(&office).await, (vec![], vec![]));
}

/// FR-031: a worker that reads and reports nothing, whose pod came back for its hand-off, is asked twice and let
/// go: what it was sent before, as that IMPLEMENT is open, does not hold its place for the whole time of a try.
#[tokio::test(flavor = "multi_thread")]
async fn a_silent_worker_that_got_its_pod_back_does_not_hold_it() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.merged_without_a_pod(&office, 694).await;
    stand.is_asked(&row, 1).await;
    until("its turn ended", async || !stand.in_turn(&row)).await;
    stand.passes(40).await;
    stand.is_asked(&row, 2).await;
    stand.passes(40).await;
    stand.is_gone(&row).await;
}

/// FR-031, over #2968 FR-009: a pod that does not come back has three attempts in each of the two tries. Then the
/// hand-off is given up, told once, and nothing is left of the worker.
#[tokio::test(flavor = "multi_thread")]
async fn a_hand_off_whose_pod_does_not_come_back_is_given_up() {
    let (stand, office) = Stand::clean_with(Duration::from_secs(1)).await;
    let row = stand.merged_without_a_pod(&office, 691).await;
    let daemon = row.instance.clone().unwrap();
    stand.listener.play_for(&daemon, Play::HoldBack);
    let gave_up = |w: &WorkerRecord| w.pod == PodAt::Away && w.attempts == 3;
    stand.row_that(&row.unit, "it gave up", gave_up).await;
    let is_asked_again = |w: &WorkerRecord| w.wanted_since.is_some() && w.attempts < 3;
    stand
        .row_that(&row.unit, "it is asked for again", is_asked_again)
        .await;
    assert_eq!(stand.hand_off_at(&row).await, (HandOffState::Due, 1));
    stand.row_that(&row.unit, "it gave up again", gave_up).await;
    until("the coordinator is told", async || {
        !stand.hand_off_events(&office).await.1.is_empty()
    })
    .await;
    stand.is_gone(&row).await;
    let (open, given_up) = stand.hand_off_events(&office).await;
    assert!(open.is_empty(), "{open:?}");
    let [told] = &given_up[..] else {
        panic!("once: {given_up:?}")
    };
    assert_eq!(
        (&told["tries"], &told["task"]),
        (&json!(2), &json!(row.task))
    );
    assert_eq!(told["reason"], "its workspace did not come back");
}

/// FR-035: a person starts the session of a worker without a pod, and its hand-off ends before there is a place.
/// Their pod still comes, on files that were all saved, and stays with them.
#[tokio::test(flavor = "multi_thread")]
async fn a_persons_start_outlives_a_hand_off_that_ends_without_a_pod() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    stand.places(2);
    let mut blocks = String::new();
    let takes_it = async || blocks = stand.takes_the_place(&office, "two").await.1;
    let row = stand.is_merged_later(&office, 692, takes_it).await;
    let start = json!({"id": 1, "type": "start_worker_session", "unit": row.unit});
    let started = stand.web(start).await;
    assert_eq!(started["type"], "ok", "{started}");
    stand.waits_for_its_pod(&row).await;
    stand.close(&office, &row).await;
    let given_up = async || stand.hand_off_at(&row).await.0 == HandOffState::GivenUp;
    until("its hand-off is given up", given_up).await;
    stand.some_looks().await;

    stand.order("hold_task", &blocks).await;
    let back = stand.is_back(&row).await;
    assert_eq!(back.state, WorkerState::Kept);
    stand.stays_with_its_person(&row).await;
    assert!(stand.kept_told(&office).await.is_empty());
}

/// FR-035: a restart of a session whose pod is away is refused, and what was refused makes the session nobody's.
/// It takes nothing from a person who asked for the pod before it.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_restart_makes_a_session_without_a_pod_nobodys() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    stand.places(2);
    let takes_it = async || drop(stand.takes_the_place(&office, "two").await);
    let row = stand.is_merged_later(&office, 693, takes_it).await;
    stand.waits_for_its_pod(&row).await;
    let session = stand.session(&row).await;
    let again =
        json!({"id": 1, "type": "restart_session", "daemon": row.instance, "session": session});
    let refused = stand.web(again.clone()).await;
    assert_eq!(refused["type"], "error", "{refused}");
    assert_eq!(stand.unit(&row).await.person_since, None);

    let start = json!({"id": 1, "type": "start_worker_session", "unit": row.unit});
    let started = stand.web(start).await;
    assert_eq!(started["type"], "ok", "{started}");
    let since = stand.unit(&row).await.person_since;
    assert!(since.is_some());
    stand.leaps(5).await;
    let refused = stand.web(again).await;
    assert_eq!(refused["type"], "error", "{refused}");
    assert_eq!(stand.unit(&row).await.person_since, since);
}

/// FR-035: a person starts the session of a finished worker while what is unsaved in it is read for the last time:
/// its pod does not go for what that read finds.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_a_person_starts_during_the_last_read_keeps_its_pod() {
    let (stand, office) = Stand::with_slow_reads().await;
    let (row, _) = stand.at_work(&office).await;
    let session = stand.session(&row).await;
    let done = json!({"outcome": "succeeded", "body": "nothing to change"});
    stand.worker_says(&row, "report_done", done).await.unwrap();
    stand.is_asked(&row, 1).await;
    until("its turn ended", async || !stand.in_turn(&row)).await;
    let slow = SlowRead::of(&stand.worktree(&row));
    stand.listener.lingers(true);
    stand.reports_the_end(&row).await;
    slow.begins().await;
    let again =
        json!({"id": 1, "type": "restart_session", "daemon": row.instance, "session": session});
    let started = stand.web(again).await;
    assert_eq!(started["type"], "ok", "{started}");
    slow.ends().await;
    let kept = |w: &WorkerRecord| w.state == WorkerState::Kept;
    stand.row_that(&row.unit, "its pod is kept", kept).await;
    stand.stays_with_its_person(&row).await;
}
