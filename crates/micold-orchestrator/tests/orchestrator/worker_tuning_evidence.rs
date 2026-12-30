//! What a worker failed of, as its coordinator is told and as the project's evidence keeps it
//! (#2996 T027): the listener's words come from the played one, the worker's daemon is a real one.

use micold_core::coordination::message::{MessageState, StatePatch, StoredMessage};
use micold_core::coordination::worker_tuning::{EvidenceKind, EvidenceRecord, Health};
use micold_core::fleet::daemon_instance::{EndReason, Termination};
use micold_core::platform::local_time::rfc3339_utc;
use micold_orchestrator::coordination::worker_evidence_store::SqlWorkerEvidenceStore;

use super::resize::{after, up, FIRST, KILLED};
use super::*;

/// In this time the unit supervision, which looks every five seconds, has seen every session.
const SUPERVISED: Duration = Duration::from_secs(6);

/// A status in `phase` whose container ended for `reason` at `at`, under a limit of 4Gi.
fn ended(phase: Phase, reason: EndReason, code: i32, at: i64) -> DaemonInstanceStatus {
    DaemonInstanceStatus {
        last_termination: Some(Termination {
            reason,
            exit_code: Some(code),
            finished_at: rfc3339_utc(at),
            memory_limit: "4294967296".into(),
            memory_request: None,
            for_memory: false,
            pod_name: "micold-prov-1-abc".into(),
            restart_count: 1,
        }),
        pod_name: Some("micold-prov-1-abc".into()),
        ..DaemonInstanceStatus::new(phase)
    }
}

impl Stand {
    pub(super) async fn evidence(&self) -> Vec<EvidenceRecord> {
        let now = self.now();
        read(self.dir(), move |db| {
            let store = SqlWorkerEvidenceStore::new(db, TenantId::default());
            store.of_project(A, now).unwrap()
        })
        .await
    }

    pub(super) async fn health(&self, row: &WorkerRecord) -> Health {
        let unit = row.unit.clone();
        read(self.dir(), move |db| {
            let store = SqlWorkerEvidenceStore::new(db, TenantId::default());
            store
                .health(&unit)
                .unwrap()
                .expect("the worker has its row")
        })
        .await
    }

    /// The `worker_failed` messages, each with its state.
    async fn failed_told(&self, office: &Office) -> Vec<(StoredMessage, MessageState)> {
        let id = office.coordinator.clone();
        let mut all = read(self.dir(), move |db| {
            let store = SqlMessageStore::new(db, TenantId::default());
            store.list(&id).unwrap()
        })
        .await;
        all.retain(|(m, _)| m.message.event_type.as_deref() == Some("worker_failed"));
        all
    }

    /// The listener says `status` of `row`'s instance from now on: written once from here, its next
    /// look would replace one that is not `Ready`.
    fn listener_says(&self, row: &WorkerRecord, status: DaemonInstanceStatus) {
        let daemon = row.instance.as_ref().unwrap();
        self.listener.play_for(daemon, Play::Refuse(status.into()));
    }

    /// A worker whose pod goes in the middle of a turn that the unit supervision has seen; and what it was killed for, told now by the listener.
    async fn killed_in_its_turn(&self, office: &Office, phase: Phase) -> (WorkerRecord, String) {
        let (row, task) = self.in_its_turn(office).await;
        tokio::time::sleep(SUPERVISED).await;
        self.goes_away(&row).await;
        self.listener_says(&row, ended(phase, EndReason::OutOfMemory, 137, self.now()));
        until("it is seen", async || {
            self.health(&row).await.failure.is_some()
        })
        .await;
        (row, task)
    }

    /// Each attempt of the one start fails in its turn, its container ended for its reason.
    async fn attempts_end(&self, reasons: [Option<EndReason>; 3]) {
        for (n, reason) in (0u32..).zip(reasons) {
            let row = self
                .worker_when("the attempt has its pod", |w| {
                    w.attempts == n && w.step == Some(StartStep::Pod)
                })
                .await;
            let status = match reason {
                Some(reason) => ended(Phase::Failed, reason, 137, self.now() + i64::from(n))
                    .with_reason(Reason::CrashLoop),
                None => DaemonInstanceStatus::new(Phase::Failed),
            };
            self.listener_says(&row, status);
        }
    }

    /// Wait until the evidence holds one record with `count` repeats.
    async fn counted(&self, count: u32) -> EvidenceRecord {
        until("it is counted", async || {
            self.evidence().await.iter().any(|r| r.count == count)
        })
        .await;
        let mut all = self.evidence().await;
        assert_eq!(all.len(), 1, "{all:?}");
        all.remove(0)
    }
}

/// US1.1, FR-005, FR-040: one message that names the task and says "out of memory" with the limit;
/// a repeat only counts while it is unread, and is told once it was read. A restart tells nothing
/// again.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_killed_for_want_of_memory_is_told_once_and_kept_as_evidence() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.briefed(&office).await;
    let first = stand.now();
    let killed = |at| ended(Phase::Ready, EndReason::OutOfMemory, 137, at);
    stand.listener_says(&row, killed(first));
    let record = stand.counted(1).await;
    assert_eq!(record.last.kind, EvidenceKind::OutOfMemory);
    assert_eq!(
        (record.last.value_in_force.as_str(), record.last.at),
        ("4Gi", first)
    );
    assert_eq!(
        (&record.unit, record.task.as_ref()),
        (&row.unit, Some(&task))
    );
    assert_eq!(record.coordinator, office.coordinator);

    let told = stand.failed_told(&office).await;
    assert_eq!(told.len(), 1, "in the transaction of the evidence");
    assert_eq!(told[0].0.message.unit.as_ref(), Some(&row.unit));
    let body = stand.told_since(&office).await.remove(0).1;
    assert_eq!(body["unit"], *row.unit);
    assert_eq!(body["task"], *task);
    assert_eq!(
        (&body["reason"], &body["limit"]),
        (&json!("out_of_memory"), &json!("4Gi"))
    );
    assert_eq!(body["exit_code"], 137);
    let text = body.to_string();
    assert!(text.contains("out of memory"), "{text}");
    assert!(text.contains("get_worker_diagnostics"), "{text}");

    stand.leaps(5).await;
    stand.listener_says(&row, killed(first + 5));
    assert_eq!(stand.counted(2).await.last.at, first + 5);
    assert_eq!(stand.failed_told(&office).await.len(), 1, "it is unread");

    let read_it = told[0].0.id.clone();
    read(stand.dir(), move |db| {
        let store = SqlMessageStore::new(db, TenantId::default());
        let patch = StatePatch {
            acked_at: Some(1),
            ..StatePatch::default()
        };
        assert!(store.patch(&read_it, &patch).unwrap());
    })
    .await;
    stand.leaps(5).await;
    stand.listener_says(&row, killed(first + 10));
    stand.counted(3).await;
    assert_eq!(stand.failed_told(&office).await.len(), 2);

    let stand = stand.restart().await;
    stand.settle().await;
    tokio::time::sleep(LOOK * 20).await;
    assert_eq!(stand.counted(3).await.count, 3);
    assert_eq!(stand.failed_told(&office).await.len(), 2);
}

/// US1.2: an error and an eviction are told too; an end without an error is none.
#[tokio::test(flavor = "multi_thread")]
async fn a_good_end_is_no_failure_and_an_error_and_an_eviction_are() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.briefed(&office).await;
    let at = stand.now();
    stand.listener_says(&row, ended(Phase::Ready, EndReason::Other, 0, at));
    until("the end is seen", async || {
        stand.health(&row).await.measurements.last_end == Some(at)
    })
    .await;
    assert_eq!(stand.health(&row).await.failure, None);
    assert_eq!(stand.evidence().await, []);
    for (n, (reason, code, said)) in [
        (EndReason::Error, 3, "error"),
        (EndReason::Evicted, 137, "evicted"),
    ]
    .into_iter()
    .enumerate()
    {
        stand.leaps(5).await;
        stand.listener_says(&row, ended(Phase::Ready, reason, code, stand.now()));
        until("it is told", async || {
            stand.failed_told(&office).await.len() == n + 1
        })
        .await;
        let body = stand.told_since(&office).await.remove(n).1;
        assert_eq!(
            (&body["reason"], &body["exit_code"]),
            (&json!(said), &json!(code))
        );
        let failure = stand.health(&row).await.failure.unwrap();
        assert_eq!(
            (failure.kind.as_str(), failure.exit_code),
            (said, Some(code))
        );
    }
}

/// #3110 FR-018: an eviction for want of memory is evidence of its own with the request of its pod; its
/// coordinator reads the same reason, and what it was for.
#[tokio::test(flavor = "multi_thread")]
async fn an_eviction_for_want_of_memory_is_evidence_with_the_request() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.briefed(&office).await;
    let mut status = ended(Phase::Ready, EndReason::Evicted, 137, stand.now());
    let end = status.last_termination.as_mut().unwrap();
    (end.for_memory, end.memory_request) = (true, Some("2147483648".into()));
    stand.listener_says(&row, status);
    until("it is told", async || {
        stand.failed_told(&office).await.len() == 1
    })
    .await;
    let body = stand.told_since(&office).await.remove(0).1;
    assert_eq!(body["reason"], "evicted", "{body}");
    let cause = body["cause"].as_str().unwrap();
    assert!(cause.contains("for want of memory"), "{body}");
    let of = &stand.evidence().await[0].last;
    assert_eq!(of.kind, EvidenceKind::EvictedForMemory);
    assert_eq!(of.value_in_force, "4Gi");
    assert_eq!(of.request_in_force.as_deref(), Some("2Gi"));
    let last = stand.diagnostics(&office, &row.unit).await["last_failure"].clone();
    assert_eq!(last["reason"], "evicted", "{last}");
}

/// A pod that is killed and does not come back: its end is told at once, and `worker_unreachable`,
/// which follows after the relink bound, carries the reason. The last measured values stay.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_that_stays_away_after_a_kill_is_unreachable_with_the_reason() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.briefed(&office).await;
    stand.leaps(31).await;
    let started = |health: &Health| health.measurements.measured.process_started_at;
    until("its values are stored", async || {
        started(&stand.health(&row).await).is_some()
    })
    .await;
    stand.goes_away(&row).await;
    let had = started(&stand.health(&row).await);
    let killed = ended(Phase::Starting, EndReason::OutOfMemory, 137, stand.now());
    stand.listener_says(&row, killed);
    until("it is told", async || {
        !stand.failed_told(&office).await.is_empty()
    })
    .await;
    stand.leaps(181).await;
    stand
        .worker_when("it is unreachable", |w| w.state == WorkerState::Unreachable)
        .await;
    let told = stand.told_since(&office).await;
    let events: Vec<&str> = told.iter().map(|(event, _)| event.as_str()).collect();
    assert_eq!(events, ["worker_failed", "worker_unreachable"]);
    let cause = told[1].1["cause"].as_str().unwrap();
    assert!(
        cause.contains("ran out of memory") && cause.contains("4Gi"),
        "{cause}"
    );
    assert_eq!(started(&stand.health(&row).await), had, "FR-003");
}

/// Without a reason the text of `worker_unreachable` is what it was, and nobody is told a failure.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_that_is_away_without_a_known_reason_is_only_unreachable() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.briefed(&office).await;
    stand.stays_away(&row).await;
    let told = stand.told_since(&office).await;
    assert_eq!(told.len(), 1, "{told:?}");
    let cause = "its workspace does not answer; nothing in it is lost";
    assert_eq!(
        (told[0].0.as_str(), &told[0].1["cause"]),
        ("worker_unreachable", &json!(cause))
    );
    assert_eq!(stand.evidence().await, []);
}

/// Two failures of one look are two messages, and one pointer tells the coordinator of both.
#[tokio::test(flavor = "multi_thread")]
async fn two_failures_of_one_look_type_one_pointer() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let _ = stand.briefed(&office).await;
    let typed = stand.typed_to(&office);
    stand.listener.kill(&office.daemon);
    stand.goes_offline(&office.daemon).await;
    stand.listener.revive(&office.daemon).await;
    stand.settle().await;
    // Its coordinator is told once that it is idle, which would come between.
    until("it is idle", async || {
        stand.passes(8).await;
        let told = stand.told(&office).await;
        told.iter().any(|(event, _)| event == "worker_idle")
    })
    .await;
    // What is typed of the messages before has its time.
    tokio::time::sleep(Duration::from_secs(3)).await;
    stand.all_read().await;
    let before = typed();
    // As a start leaves them that lost a process and then its container.
    stand
        .sql(
            r#"UPDATE worker_pods SET measurements = '{"untold":[
            {"kind":"out_of_memory","at":1,"source":"kills:1:1","attempt":0,"told":false},
            {"kind":"error","at":2,"source":"end:2","attempt":0,"told":false}]}'"#,
        )
        .await;
    until("both are told", async || {
        stand.failed_told(&office).await.len() == 2
    })
    .await;
    stand.sql(A_MINUTE_AGO).await;
    until("a pointer is typed", async || typed() > before).await;
    // Longer than two looks at the coordinators.
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(typed(), before + 1);
}

/// The first look after a restart of the orchestrator counts the absence anew, so it tells no
/// `worker_unreachable`, and what it finds is told by itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_failure_found_in_the_first_look_after_a_restart_is_told() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.briefed(&office).await;
    stand.goes_away(&row).await;
    let killed = ended(Phase::Starting, EndReason::OutOfMemory, 137, stand.now());
    let (dir, listener, templates) = stand.stop().await;
    let sql = "UPDATE worker_pods SET unlinked_since = unlinked_since - 1000";
    run_sql(dir.path(), sql).await;
    listener.play_for(
        row.instance.as_ref().unwrap(),
        Play::Refuse(killed.clone().into()),
    );
    let name =
        micold_core::fleet::daemon_instance::names::instance_name(row.instance.as_ref().unwrap());
    listener.instances.set_status(&name, killed);
    let stand = Stand::on(dir, listener, templates).await;
    until("it is seen", async || !stand.evidence().await.is_empty()).await;
    assert_eq!(stand.events_since(&office).await, ["worker_failed"]);
}

/// FR-005: the one message of a start that failed carries the reason; there is no `worker_failed`.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_that_ran_out_of_memory_says_so_in_its_own_message() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    stand.listener.play(Play::HoldBack);
    let task = stand.enqueue(&office, "one").await;
    let start = json!({"task": task});
    stand.call(&office, "start_task", start).await.unwrap();
    stand
        .attempts_end([EndReason::Error, EndReason::Evicted, EndReason::OutOfMemory].map(Some))
        .await;
    until("the start failed", async || {
        !stand.told(&office).await.is_empty()
    })
    .await;
    let told = stand.told(&office).await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].0, "worker_start_failed");
    let cause = told[0].1["cause"].as_str().unwrap();
    assert!(
        cause.contains("ran out of memory") && cause.contains("4Gi"),
        "{cause}"
    );
    stand.nothing_left(&office).await;
    let kept = stand.evidence().await;
    assert_eq!(kept.len(), 3, "FR-040: it outlives the worker: {kept:?}");
    assert!(
        !cause.contains("evicted") && !cause.contains("an error"),
        "{cause}"
    );
}

/// FR-005: what ended an attempt is told once the next one runs, by one message.
#[tokio::test(flavor = "multi_thread")]
async fn a_kill_that_ended_an_attempt_is_told_once_the_next_one_runs() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    stand.listener.play(Play::HoldBack);
    let task = stand.enqueue(&office, "one").await;
    let start = json!({"task": task});
    stand.call(&office, "start_task", start).await.unwrap();
    let first = stand
        .worker_when("the attempt has its pod", |w| {
            w.step == Some(StartStep::Pod)
        })
        .await;
    let killed = ended(Phase::Failed, EndReason::OutOfMemory, 137, stand.now());
    stand.listener_says(&first, killed.with_reason(Reason::CrashLoop));
    stand.listener.play(Play::Run);
    let row = stand.worker_when("it has its brief", |w| w.briefed).await;
    assert_eq!(row.attempts, 1);
    until("it is told", async || {
        !stand.failed_told(&office).await.is_empty()
    })
    .await;
    stand.passes(8).await;
    let told = stand.told_since(&office).await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        (told[0].0.as_str(), &told[0].1["reason"]),
        ("worker_failed", &json!("out_of_memory"))
    );
}

/// An attempt that ended without a known reason has none, whatever ended the one before it.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_does_not_name_the_reason_of_an_earlier_attempt() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    stand.listener.play(Play::HoldBack);
    let task = stand.enqueue(&office, "one").await;
    let start = json!({"task": task});
    stand.call(&office, "start_task", start).await.unwrap();
    let ends = [Some(EndReason::Error), Some(EndReason::OutOfMemory), None];
    stand.attempts_end(ends).await;
    until("the start failed", async || {
        !stand.told(&office).await.is_empty()
    })
    .await;
    let told = stand.told(&office).await;
    assert_eq!((told.len(), told[0].0.as_str()), (1, "worker_start_failed"));
    let cause = told[0].1["cause"].as_str().unwrap();
    assert!(!cause.contains("out of memory"), "{cause}");
    assert_eq!(stand.evidence().await.len(), 2);
}

/// FR-005: the kill that cuts off a worker's turn is told by the one message of #2995 for the cut-off
/// turn, which carries the reason; no `worker_failed` goes beside it, not even later.
#[tokio::test(flavor = "multi_thread")]
async fn a_kill_that_cuts_off_a_turn_is_told_by_the_message_of_the_cut_off_turn() {
    let (stand, office) = Stand::with_clean_office(Turns::Hang).await;
    let (row, task) = stand.killed_in_its_turn(&office, Phase::Ready).await;
    assert_eq!(stand.events_since(&office).await, Vec::<String>::new());
    stand.listener.revive(row.instance.as_ref().unwrap()).await;
    until("it is marked", async || {
        stand.task(&office, &task).await["worker"]["interrupted"] == true
    })
    .await;
    // Its thirty seconds count from when it is seen, and are over before the failure is told by itself.
    tokio::time::sleep(SUPERVISED).await;
    stand.passes(32).await;
    until("it is told", async || {
        !stand.events_since(&office).await.is_empty()
    })
    .await;
    let stand = stand.restart().await;
    stand.settle().await;
    stand.passes(60).await;
    let told = stand.told_since(&office).await;
    assert_eq!(told.len(), 1, "{told:?}");
    let (event, body) = &told[0];
    assert_eq!(event, "worker_interrupted");
    assert_eq!(body["task"], json!(task));
    assert_eq!(
        (&body["reason"], &body["limit"], &body["exit_code"]),
        (&json!("out_of_memory"), &json!("4Gi"), &json!(137))
    );
    let cause = body["cause"].as_str().unwrap();
    assert!(cause.contains("ran out of memory"), "{cause}");
    let next = body["next"].as_str().unwrap();
    assert!(next.contains("send_session_input"), "{next}");
    assert!(next.contains("get_worker_diagnostics"), "{next}");
}

/// FR-005: a worker that is not back in time is told as failed within the minute; its cut-off turn is
/// then told without the reason, which is not said twice.
#[tokio::test(flavor = "multi_thread")]
async fn a_kill_in_a_turn_is_told_within_a_minute_when_the_worker_is_not_back() {
    let (stand, office) = Stand::with_clean_office(Turns::Hang).await;
    let (row, _) = stand.killed_in_its_turn(&office, Phase::Starting).await;
    let at = stand.health(&row).await.failure.unwrap().at;
    until("it is told", async || {
        stand.leaps(5).await;
        !stand.events_since(&office).await.is_empty()
    })
    .await;
    let after = stand.now() - at;
    assert!((30..60).contains(&after), "told after {after} s");
    assert_eq!(stand.events_since(&office).await, ["worker_failed"]);
    stand.listener.revive(row.instance.as_ref().unwrap()).await;
    until("its cut-off turn is told", async || {
        stand.passes(8).await;
        stand.events_since(&office).await.len() > 1
    })
    .await;
    let told = stand.told_since(&office).await;
    assert_eq!((told.len(), told[1].0.as_str()), (2, "worker_interrupted"));
    assert_eq!(told[1].1.get("reason"), None, "{}", told[1].1);
}

/// The container of a worker in its turn is killed, and the listener tells of it only after the session
/// is back and was cut off for as long as its message waits. The cluster's clock is `ahead` seconds.
async fn the_reason_comes_late(ahead: i64) {
    let (stand, office) = Stand::with_clean_office(Turns::Hang).await;
    let (row, task) = stand.in_its_turn(&office).await;
    tokio::time::sleep(SUPERVISED).await;
    stand.project_has("4Gi", None);
    stand.says(&row, up(FIRST, "4Gi"));
    stand.goes_away(&row).await;
    let killed = stand.now();
    stand
        .listener
        .starts_again(row.instance.as_ref().unwrap(), 2);
    stand.settle().await;
    until("it is marked", async || {
        stand.task(&office, &task).await["worker"]["interrupted"] == true
    })
    .await;
    tokio::time::sleep(SUPERVISED).await;
    stand.passes(32).await;
    tokio::time::sleep(SUPERVISED).await;
    assert!(stand.now() - killed < 48, "{} s", stand.now() - killed);
    assert_eq!(stand.events_since(&office).await, Vec::<String>::new());

    let status = after(up(FIRST, "4Gi"), KILLED, 1, killed + ahead);
    stand.says(&row, status);
    until("it is told", async || {
        !stand.events_since(&office).await.is_empty()
    })
    .await;
    let id = office.coordinator.clone();
    read(stand.dir(), move |db| {
        let store = SqlMessageStore::new(db, TenantId::default());
        let read_it = StatePatch {
            acked_at: Some(1),
            ..StatePatch::default()
        };
        for (told, _) in store.list(&id).unwrap() {
            assert!(store.patch(&told.id, &read_it).unwrap());
        }
    })
    .await;
    stand.passes(60).await;
    let told = stand.told_since(&office).await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        (told[0].0.as_str(), &told[0].1["reason"]),
        ("worker_interrupted", &json!("out_of_memory"))
    );
}

/// FR-005: the listener can be half a minute late, so the message of the cut-off turn waits for it.
#[tokio::test(flavor = "multi_thread")]
async fn the_message_of_the_cut_off_turn_waits_for_a_reason_that_comes_late() {
    the_reason_comes_late(0).await;
}

/// FR-005: which failure was told does not hang on the clocks of the cluster and the orchestrator.
#[tokio::test(flavor = "multi_thread")]
async fn a_failure_told_by_a_read_message_is_not_told_again_when_the_clock_of_the_cluster_is_ahead()
{
    the_reason_comes_late(55).await;
}
