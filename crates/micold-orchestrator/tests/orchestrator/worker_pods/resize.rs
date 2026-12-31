//! A worker that ran out of memory gets a pod with the memory in force after its turn, and one whose
//! larger pod finds no room waits for it (#2996 T061, T062, FR-028 to FR-030): the listener and the
//! kubelet are played, the worker's daemon is a real one.

use micold_core::coordination::worker_resize::Resize;
use micold_core::fleet::daemon_instance::worker_settings::{effective_memory, effective_request};
use micold_core::fleet::daemon_instance::{AppliedSettings, EndReason, Termination};
use micold_core::platform::local_time::rfc3339_utc;
use micold_core::sessions::session::SessionId;

use super::away::blocks;
use super::worker_tuning_proposals::{memory, request, roomy};
use super::worker_tuning_write::{newest, revert};
use super::*;

/// The pod that a played worker has at first.
pub(super) const FIRST: &str = "micold-prov-1-abc";
pub(super) const NEXT: &str = "micold-prov-1-def";

/// A pod's size with `memory` and one core.
pub(super) fn sized(memory: &str) -> Option<AppliedSettings> {
    Some(AppliedSettings {
        settings_hash: memory.into(),
        memory: memory.into(),
        memory_request: None,
        cpu: "1".into(),
        cpu_request: None,
    })
}

/// `pod` is up with `memory`.
pub(super) fn up(pod: &str, memory: &str) -> DaemonInstanceStatus {
    DaemonInstanceStatus {
        pod_name: Some(pod.into()),
        applied: sized(memory),
        ..DaemonInstanceStatus::new(Phase::Ready)
    }
}

/// `status` with the container of [`FIRST`] ended at `at`, having started again `restarts` times.
pub(super) fn after(
    status: DaemonInstanceStatus,
    (reason, code): (EndReason, i32),
    restarts: u32,
    at: i64,
) -> DaemonInstanceStatus {
    DaemonInstanceStatus {
        last_termination: Some(Termination {
            reason,
            exit_code: Some(code),
            finished_at: rfc3339_utc(at),
            memory_limit: "4Gi".into(),
            memory_request: None,
            for_memory: false,
            pod_name: FIRST.into(),
            restart_count: restarts,
        }),
        ..status
    }
}

pub(super) const KILLED: (EndReason, i32) = (EndReason::OutOfMemory, 137);

/// The next pod asks for `memory` and is there or not, and has no node or no quota.
pub(super) fn without_room(memory: &str, reason: Reason) -> DaemonInstanceStatus {
    let pod = (reason == Reason::Unschedulable).then(|| NEXT.to_owned());
    DaemonInstanceStatus {
        pod_name: pod,
        applied: sized("4Gi"),
        wanted: sized(memory),
        ..waits(reason)
    }
}

impl Stand {
    pub(super) fn is_suspended(&self, row: &WorkerRecord) -> bool {
        let name = instance_name(row.instance.as_ref().unwrap());
        let instance = self.listener.instances.instance(&name);
        instance.is_some_and(|view| view.spec.suspended)
    }

    /// A process of `row`'s worker is killed under 4Gi, and its pod stays up.
    pub(super) fn is_killed(&self, row: &WorkerRecord) {
        self.says(row, after(up(FIRST, "4Gi"), KILLED, 0, self.now()));
    }

    /// The suspended instance of `row` has no pod any more.
    pub(super) async fn pod_ends(&self, row: &WorkerRecord) {
        let daemon = row.instance.as_ref().unwrap();
        self.listener.kill(daemon);
        let gone = DaemonInstanceStatus {
            applied: sized("4Gi"),
            ..DaemonInstanceStatus::new(Phase::Suspended)
        };
        self.says(row, gone);
        self.goes_offline(daemon).await;
    }

    /// The next pod of `row` runs with `memory`, on its volume.
    pub(super) async fn pod_comes(&self, row: &WorkerRecord, memory: &str) {
        self.says(row, up(NEXT, memory));
        self.listener.revive(row.instance.as_ref().unwrap()).await;
    }

    pub(super) async fn resizes(&self, row: &WorkerRecord, to: Resize) -> WorkerRecord {
        let unit = row.unit.clone();
        until(&format!("it is {to:?}"), async || {
            let rows = self.workers().await;
            rows.iter().any(|w| w.unit == unit && w.resize == to)
        })
        .await;
        self.row_of(row).await
    }

    async fn row_of(&self, row: &WorkerRecord) -> WorkerRecord {
        let mut rows = self.workers().await.into_iter();
        rows.find(|w| w.unit == row.unit).unwrap()
    }

    /// Long enough for what must not happen to have happened.
    pub(super) async fn some_looks(&self) {
        tokio::time::sleep(LOOK * 25).await;
    }
}

/// FR-028, FR-029: the killed worker gets a new pod with the memory in force, whatever step the
/// orchestrator is stopped at, goes on in its conversation and is told as back; no attempt is spent
/// and it is not started again after that.
#[tokio::test(flavor = "multi_thread")]
async fn a_killed_worker_gets_a_new_pod_also_over_a_restart_at_each_step() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    let before = stand.unit(&row).await;
    let at = stand.worktree(&row);
    stand.project_has("8Gi", None);
    stand.some_looks().await;
    assert!(
        !stand.is_suspended(&row),
        "a value alone starts nothing again"
    );

    stand.is_killed(&row);
    let asked = stand.resizes(&row, Resize::Suspending).await;
    until("it is suspended", async || stand.is_suspended(&row)).await;
    assert_eq!(asked.resize_memory.as_deref(), Some("8Gi"));
    let daemon = row.instance.as_ref().unwrap();
    assert!(
        stand.state_of(daemon).turns_held(),
        "no turn begins any more"
    );

    let stand = stand.restart().await;
    stand.settle().await;
    stand.some_looks().await;
    until("it is suspended again", async || stand.is_suspended(&row)).await;
    stand.pod_ends(&row).await;
    stand.resizes(&row, Resize::Starting).await;
    until("its next pod may come", async || !stand.is_suspended(&row)).await;
    stand.says(&row, DaemonInstanceStatus::new(Phase::Starting));

    let stand = stand.restart().await;
    stand.settle().await;
    let waits = stand.resizes(&row, Resize::Starting).await;
    assert_eq!(waits.state, WorkerState::Running);
    let shown = stand.diagnostics(&office, &row.unit).await;
    assert_eq!(shown["status"]["state"], "starting", "{shown}");
    assert_eq!(shown["resize_memory"], "8Gi", "{shown}");
    assert_eq!(shown["resize_cpu"], "100m", "{shown}");
    stand.pod_comes(&row, "8Gi").await;
    let back = stand.resizes(&row, Resize::None).await;
    assert_eq!((back.state, back.attempts), (WorkerState::Running, 0));
    assert_eq!((back.unlinked_since, back.resize_memory), (None, None));

    let stand = stand.restart().await;
    stand.settle().await;
    stand.some_looks().await;
    assert!(!stand.is_suspended(&row), "once is enough");
    assert_eq!(
        stand.unit(&row).await.record,
        before.record,
        "no attempt is spent"
    );
    assert_eq!(crate::structured::starts(&at), 2, "resumed once");
    let told = stand.told_since(&office).await;
    let events: Vec<&str> = told.iter().map(|(event, _)| event.as_str()).collect();
    assert_eq!(events, ["worker_failed", "worker_back"]);
    assert!(told[1].1["next"].as_str().unwrap().contains("goes on"));
    assert!(blocks(&stand.task(&office, &task).await).is_empty());
}

/// FR-028: a turn is not cut off, also over a restart of the orchestrator; the value that is taken back meanwhile ends the restart, and a
/// worker that was not killed goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_waits_for_the_turn_and_leaves_the_others_alone() {
    let (stand, office) = Stand::with_office().await;
    let turn = crate::structured::fixture("text-turn.jsonl");
    let script = format!("on-message-gated {}\n", turn.display());
    stand.listener.seed("acme/a", &script);
    let killed = stand.worker(&office, "feat/killed").await;
    let args = json!({"project": A, "branch": "feat/other"});
    stand.call(&office, "create_worktree", args).await.unwrap();
    let other = async || {
        let rows = stand.workers().await.into_iter();
        let mut rows = rows.filter(|w| w.branch == "feat/other" && w.state == WorkerState::Running);
        rows.next()
    };
    until("the other runs", async || other().await.is_some()).await;
    let other = other().await.unwrap();
    for row in [&killed, &other] {
        let say = json!({"session": stand.session(row).await, "text": "go"});
        stand
            .call(&office, "send_session_input", say)
            .await
            .unwrap();
        until("it is in a turn", async || stand.in_turn(row)).await;
        stand.says(row, up(FIRST, "4Gi"));
    }

    stand.project_has("8Gi", None);
    stand.is_killed(&killed);
    stand.resizes(&killed, Resize::Holding).await;
    stand.some_looks().await;
    assert!(!stand.is_suspended(&killed), "its turn goes on");
    stand.project_has("4Gi", None);
    stand.resizes(&killed, Resize::None).await;
    let daemon = killed.instance.as_ref().unwrap();
    until("it may go on", async || {
        !stand.state_of(daemon).turns_held()
    })
    .await;

    stand.project_has("8Gi", None);
    stand.resizes(&killed, Resize::Holding).await;
    let stand = stand.restart().await;
    stand.settle().await;
    stand.some_looks().await;
    let still = stand.resizes(&killed, Resize::Holding).await;
    assert_eq!(still.state, WorkerState::Running);
    assert!(!stand.is_suspended(&killed), "its turn goes on");
    std::fs::write(stand.worktree(&killed).join("turn-1"), "").unwrap();
    stand.resizes(&killed, Resize::Suspending).await;
    until("it is suspended", async || stand.is_suspended(&killed)).await;
    stand.pod_ends(&killed).await;
    until("its next pod may come", async || {
        !stand.is_suspended(&killed)
    })
    .await;
    assert!(!stand.is_suspended(&other));
    assert!(stand.in_turn(&other));
    let now = stand.row_of(&other).await;
    assert_eq!(
        (now.state, now.resize),
        (WorkerState::Running, Resize::None)
    );
}

/// A unit that is closed while its pod is away for a new one: the pod comes up, is looked at for
/// unsaved work, and goes.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_that_is_closed_in_between_is_not_left_suspended() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.at_work(&office).await;
    let at = stand.worktree(&row);
    stand.push(&at);
    stand.project_has("8Gi", None);
    stand.is_killed(&row);
    until("it is suspended", async || stand.is_suspended(&row)).await;
    let daemon = row.instance.as_ref().unwrap();
    stand.listener.kill(daemon);
    stand.goes_offline(daemon).await;
    stand.close(&office, &row).await;
    until("its pod may come", async || !stand.is_suspended(&row)).await;
    let over = stand.row_of(&row).await;
    assert!(matches!(
        over.state,
        WorkerState::Checking | WorkerState::Kept
    ));
    stand.pod_comes(&row, "8Gi").await;
    stand.leaps(601).await;
    stand.nothing_left(&office).await;
}

/// FR-030: a next pod that asks for more and finds no room is told once, as that and not as
/// unreachable; its item is blocked for it and gets its phase back with the pod.
#[tokio::test(flavor = "multi_thread")]
async fn a_larger_pod_without_room_is_told_once_and_blocks_its_item() {
    for reason in [Reason::Unschedulable, Reason::QuotaExceeded] {
        let (stand, office) = Stand::with_clean_office(Turns::End).await;
        let (row, task) = stand.at_work(&office).await;
        let phase = stand.task(&office, &task).await["phase"].clone();
        stand.project_has("8Gi", None);
        stand.goes_away(&row).await;
        stand.says(&row, without_room("8Gi", reason));
        stand.some_looks().await;
        assert_eq!(stand.events_since(&office).await, Vec::<String>::new());
        stand.leaps(181).await;
        let waits = stand.resizes(&row, Resize::WaitingForRoom).await;
        assert_eq!(waits.state, WorkerState::Unreachable);
        let told = stand.told_since(&office).await;
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0].0, "worker_waiting_for_room");
        assert_eq!(told[0].1["task"], json!(task));
        assert!(
            told[0].1["cause"].as_str().unwrap().contains("8Gi"),
            "{told:?}"
        );
        let item = stand.task(&office, &task).await;
        assert_eq!(blocks(&item), ["waiting_for_room"], "{item}");
        assert_eq!(item["phase"], phase, "{item}");
        assert_eq!(item["worker"]["state"], "waiting_for_room", "{item}");
        let shown = stand.diagnostics(&office, &row.unit).await;
        assert_eq!(
            shown["waiting_for_room"],
            json!({"memory": "8Gi", "cpu": "1"})
        );
        assert_eq!(stand.blocked_told(&office).await, 0, "one message");

        let stand = stand.restart().await;
        stand.settle().await;
        stand.leaps(1000).await;
        assert_eq!(stand.row_of(&row).await, waits, "for as long as it takes");
        stand.pod_comes(&row, "8Gi").await;
        let back = stand.resizes(&row, Resize::None).await;
        assert_eq!((back.state, back.attempts), (WorkerState::Running, 0));
        let events = ["worker_waiting_for_room", "worker_back"];
        assert_eq!(stand.events_since(&office).await, events);
        let item = stand.task(&office, &task).await;
        assert_eq!((blocks(&item), &item["phase"]), (vec![], &phase), "{item}");
    }
}

/// FR-030: a pod that is larger without a value of the project, as by a changed template, is
/// unreachable as before.
#[tokio::test(flavor = "multi_thread")]
async fn a_pod_that_is_larger_by_the_template_is_unreachable_without_room() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.at_work(&office).await;
    stand.goes_away(&row).await;
    stand.says(&row, without_room("8Gi", Reason::Unschedulable));
    stand.leaps(181).await;
    stand
        .worker_when("it is unreachable", |w| {
            w.state == WorkerState::Unreachable && !w.waits_for_room()
        })
        .await;
    assert_eq!(stand.events_since(&office).await, ["worker_unreachable"]);
}

/// A worker that waits for room may be discarded as any that is away, on which it is lost.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_that_waits_for_room_is_discarded() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    stand.project_has("8Gi", None);
    stand.goes_away(&row).await;
    stand.says(&row, without_room("8Gi", Reason::Unschedulable));
    stand.leaps(181).await;
    stand.resizes(&row, Resize::WaitingForRoom).await;
    let mut ws = stand.api.client().await;
    let children = ws
        .ask(json!({"id":1,"type":"list_children","coordinator":office.coordinator}))
        .await;
    let pod = &children["children"][0]["pod"];
    assert_eq!(pod["can_discard"], true, "{children}");
    let discard = |id: u32, seen: &Value| json!({"id":id,"type":"discard_worker_pod","unit":row.unit,"seen":seen});
    let shown = ws.ask(discard(2, &json!(""))).await;
    assert_eq!(shown["type"], "loss_confirmation", "{shown}");
    let done = ws.ask(discard(3, &shown["workers"][0]["digest"])).await;
    assert_eq!(done["type"], "ok", "{done}");
    stand.nothing_left(&office).await;
    let events = ["worker_waiting_for_room", "worker_lost"];
    assert_eq!(stand.events_since(&office).await, events);
    let item = stand.task(&office, &task).await;
    assert_eq!(blocks(&item), ["workspace_lost"], "{item}");
    assert_eq!(stand.audited("worker.discarded").await.len(), 1);
}

/// FR-030: a revert reaches the pod that waits; what keeps it away after that is told as before.
#[tokio::test(flavor = "multi_thread")]
async fn a_reverted_value_ends_the_wait_for_room() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    stand.project_has("8Gi", None);
    stand.goes_away(&row).await;
    stand.says(&row, without_room("8Gi", Reason::Unschedulable));
    stand.leaps(181).await;
    stand.resizes(&row, Resize::WaitingForRoom).await;
    stand.says(&row, without_room("4Gi", Reason::Unschedulable));
    stand.resizes(&row, Resize::Starting).await;
    assert!(blocks(&stand.task(&office, &task).await).is_empty());
    stand.leaps(181).await;
    stand
        .worker_when("it is unreachable", |w| {
            w.state == WorkerState::Unreachable && !w.waits_for_room()
        })
        .await;
    let events = ["worker_waiting_for_room", "worker_unreachable"];
    assert_eq!(stand.events_since(&office).await, events);
    let item = stand.task(&office, &task).await;
    assert_eq!(blocks(&item), ["unreachable"], "{item}");
}

/// The size of a pod with these two memory values.
fn sized_with(limit: &str, request: &str) -> Option<AppliedSettings> {
    let request = (request != limit).then(|| request.to_owned());
    sized(limit).map(|size| AppliedSettings {
        memory_request: request,
        ..size
    })
}

/// #3110 FR-008, SC-008: a change of the request starts no worker again, also not one that was killed;
/// the pod that a larger limit brings has both values.
#[tokio::test(flavor = "multi_thread")]
async fn a_changed_request_starts_no_worker_again() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.at_work(&office).await;
    stand.project_has("4Gi", None);
    stand.is_killed(&row);
    until("the kill is known", async || {
        stand.health(&row).await.failure.is_some()
    })
    .await;
    stand.project_requests("2Gi", "c1");
    stand.some_looks().await;
    assert_eq!(stand.row_of(&row).await.resize, Resize::None);
    assert!(!stand.is_suspended(&row));
    stand.project_has("8Gi", None);
    stand.project_requests("2Gi", "c1");
    let goes = stand.resizes(&row, Resize::Suspending).await;
    assert_eq!(goes.resize_memory.as_deref(), Some("8Gi"), "its limit");
}

/// #3110 FR-009, SC-008: the wait names the request that found no room, or the limit under a quota that
/// counts it, and a smaller value ends it.
#[tokio::test(flavor = "multi_thread")]
async fn a_wait_for_room_names_the_request_or_the_limit_that_a_quota_counts() {
    let quota = "exceeded quota: q, requested: limits.memory=10Gi, used: limits.memory=0, \
                 limited: limits.memory=8Gi";
    for (wanted, message, waits_for) in [
        (("8Gi", "6Gi"), None, "6Gi"),
        (("10Gi", "2Gi"), Some(quota), "10Gi"),
    ] {
        let (stand, office) = Stand::with_clean_office(Turns::End).await;
        let (row, _) = stand.at_work(&office).await;
        stand.project_has(wanted.0, None);
        stand.project_requests(wanted.1, "c1");
        stand.goes_away(&row).await;
        let reason = if message.is_some() {
            Reason::QuotaExceeded
        } else {
            Reason::Unschedulable
        };
        let status = |wanted: (&str, &str)| DaemonInstanceStatus {
            applied: sized_with("8Gi", "2Gi"),
            wanted: sized_with(wanted.0, wanted.1),
            message: message.map(str::to_owned),
            ..without_room("8Gi", reason)
        };
        stand.says(&row, status(wanted));
        stand.leaps(181).await;
        stand.resizes(&row, Resize::WaitingForRoom).await;
        let shown = stand.diagnostics(&office, &row.unit).await;
        assert_eq!(
            shown["waiting_for_room"],
            json!({"memory": waits_for, "cpu": "1"})
        );
        let told = stand.told_since(&office).await;
        let cause = told[0].1["cause"].as_str().unwrap();
        assert!(cause.contains(waits_for), "{told:?}");
        // What a revert or a confirmed smaller value makes of the next pod.
        stand.says(&row, status(("8Gi", "2Gi")));
        let ended = stand.resizes(&row, Resize::Starting).await;
        assert_eq!(ended.resize_memory.as_deref(), Some("8Gi"));
    }
}

/// #3110 SC-008: a worker that waits for the room of its request goes on once a smaller one is
/// confirmed, or the larger one is reverted, and without another action. What its next pod asks for
/// is made of the values that are stored then, as the listener does it.
#[tokio::test(flavor = "multi_thread")]
async fn a_confirmed_and_a_reverted_request_each_end_the_wait_for_room() {
    for reverts in [false, true] {
        let (stand, office) = Stand::proposing().await;
        let mut ws = stand.api.client().await;
        let (row, task) = stand.at_work(&office).await;
        stand.ran_out("e1", stand.now() - 10).await;
        let limit = memory("10Gi", &["e1"]);
        stand.confirmed(&office, &mut ws, limit).await;
        let lower = request(Some("4Gi"), &[]);
        stand.confirmed(&office, &mut ws, lower.clone()).await;
        let next_pod = || {
            let values = stand.values();
            let limit = effective_memory(values.as_ref(), &roomy()).unwrap().size;
            let request = effective_request(values.as_ref(), &roomy()).unwrap().size;
            sized_with(&limit.to_string(), &request.to_string())
        };
        let had = next_pod();
        stand.was_evicted("e2").await;
        let higher = request(Some("8Gi"), &["e2"]);
        stand.confirmed(&office, &mut ws, higher).await;
        let larger = newest(&mut ws).await;
        stand.goes_away(&row).await;
        let refused = || DaemonInstanceStatus {
            applied: had.clone(),
            wanted: next_pod(),
            ..without_room("8Gi", Reason::Unschedulable)
        };
        stand.says(&row, refused());
        stand.leaps(181).await;
        let waits = stand.resizes(&row, Resize::WaitingForRoom).await;
        assert_eq!(waits.resize_memory.as_deref(), Some("8Gi"));

        if reverts {
            let done = revert(&mut ws, &larger).await;
            assert_eq!(done["outcome"], json!({"outcome": "reverted"}), "{done}");
        } else {
            stand.confirmed(&office, &mut ws, lower).await;
        }
        assert_eq!(next_pod(), had, "4Gi again");
        stand.says(&row, refused());
        let ended = stand.resizes(&row, Resize::Starting).await;
        assert_eq!(ended.resize_memory.as_deref(), Some("10Gi"), "its limit");
        assert!(blocks(&stand.task(&office, &task).await).is_empty());
        let placed = DaemonInstanceStatus {
            applied: next_pod(),
            ..up(NEXT, "10Gi")
        };
        stand.says(&row, placed);
        stand.listener.revive(row.instance.as_ref().unwrap()).await;
        let back = stand.resizes(&row, Resize::None).await;
        assert_eq!((back.state, back.attempts), (WorkerState::Running, 0));
        let mut told = stand.events_since(&office).await;
        told.retain(|event| event != "worker_proposal_answered");
        assert_eq!(told, ["worker_waiting_for_room", "worker_back"]);
    }
}

/// #3080: a session that its new pod does not resume by itself, here one that had stopped before the
/// old pod was replaced, is started in its conversation; when that fails, why is told.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_its_new_pod_left_down_is_started_in_its_conversation() {
    for kept in [true, false] {
        let (stand, office) = Stand::with_clean_office(Turns::End).await;
        let (row, task) = stand.at_work(&office).await;
        let at = stand.worktree(&row);
        let daemon = row.instance.clone().unwrap();
        let session = SessionId::from_uuid(stand.session(&row).await.parse().unwrap());
        let state = stand.state_of(&daemon);
        tokio::task::spawn_blocking(move || state.stop_session(session))
            .await
            .unwrap();
        if !kept {
            // Without its directory it cannot be started again.
            std::fs::remove_dir_all(&at).unwrap();
        }
        stand.project_has("8Gi", None);
        stand.goes_away(&row).await;
        stand.says(&row, without_room("8Gi", Reason::Unschedulable));
        stand.leaps(181).await;
        stand.resizes(&row, Resize::WaitingForRoom).await;
        stand.pod_comes(&row, "8Gi").await;
        stand
            .worker_when("its new pod is linked", |w| w.online_at.is_some())
            .await;
        stand.leaps(61).await;
        let back = stand.resizes(&row, Resize::None).await;
        assert_eq!(back.state, WorkerState::Running);
        let told = stand.told_since(&office).await;
        let (event, body) = told.last().unwrap();
        assert_eq!(event, "worker_back", "{told:?}");
        let next = body["next"].as_str().unwrap();
        if kept {
            assert_eq!(crate::structured::starts(&at), 2, "resumed once");
            assert!(next.contains("goes on"), "{next}");
            assert_eq!(back.cause, None);
            assert!(blocks(&stand.task(&office, &task).await).is_empty());
        } else {
            assert!(next.contains("did not resume ("), "{next}");
            assert_eq!(back.cause.as_deref(), Some("worker.pod.not_resumed"));
            assert!(back.cause_detail.is_some());
        }
    }
}
