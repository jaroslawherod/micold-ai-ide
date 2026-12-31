//! A worker that waits for room goes on at its last size once a user chooses that (#3079, US1),
//! over real sockets with fake instances.

use micold_core::coordination::last_size::Stage;
use micold_core::coordination::worker_resize::Resize;
use micold_orchestrator::fleet::provisioning::crd::InstanceApi;
use micold_orchestrator::fleet::provisioning::fake_instances::KeepFault;

use super::away::blocks;
use super::done::start_session;
use super::resize::{up, without_room, NEXT};
use super::*;

/// The worker of a stand that waits for room for 8Gi with a last pod of 4Gi, and its task.
async fn waiting() -> (Stand, Office, WorkerRecord, String) {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    stand.project_has("8Gi", None);
    stand.goes_away(&row).await;
    stand.says(&row, without_room("8Gi", Reason::Unschedulable));
    stand.leaps(181).await;
    let waits = stand.resizes(&row, Resize::WaitingForRoom).await;
    (stand, office, waits, task)
}

impl Stand {
    async fn choose(&self, unit: &str) -> Value {
        let request = json!({"id": 1, "type": "continue_at_last_size", "unit": unit});
        self.api.client().await.ask(request).await
    }

    fn instance_keeps(&self, row: &WorkerRecord) -> bool {
        let name = instance_name(row.instance.as_ref().unwrap());
        let instance = self.listener.instances.instance(&name);
        instance.is_some_and(|view| view.spec.keep_last_size)
    }

    async fn keeps(&self, row: &WorkerRecord, is: bool) {
        until("the instance is as the row says", async || {
            self.instance_keeps(row) == is
        })
        .await;
    }

    async fn stage(&self, row: &WorkerRecord) -> Option<Stage> {
        let rows = self.workers().await;
        let row = rows.iter().find(|w| w.unit == row.unit)?;
        Some(row.last_size.as_ref()?.choice.as_ref()?.stage)
    }

    /// The pod of the last size is up: the worker is back in it, with no attempt counted.
    async fn comes_back_at_the_last_size(&self, row: &WorkerRecord) {
        self.pod_comes(row, "4Gi").await;
        until("it is back", async || {
            self.stage(row).await == Some(Stage::Back)
        })
        .await;
        let back = self.resizes(row, Resize::None).await;
        assert_eq!((back.state, back.attempts), (WorkerState::Running, 0));
        self.keeps(row, false).await;
    }
}

fn refused(answer: &Value, reason: &str) {
    assert_eq!(answer["reason"], reason, "{answer}");
}

/// FR-001, FR-007, FR-008, FR-010, FR-015: the choice, made twice, is one; the worker is back at its
/// last size, its coordinator told once, and no project value changed.
#[tokio::test(flavor = "multi_thread")]
async fn the_choice_brings_the_worker_back_once_and_says_so() {
    let (stand, office, row, task) = waiting().await;
    let phase = stand.task(&office, &task).await["phase"].clone();
    let settings = stand.listener.settings.names();
    let spec = stand.listener.settings.spec(&settings[0]);

    let mut window = stand.api.client().await;
    let subscribed = window.ask(json!({"id": 2, "type": "subscribe"})).await;
    assert_ne!(subscribed["type"], "error", "{subscribed}");

    let (first, second) = tokio::join!(stand.choose(&row.unit), stand.choose(&row.unit));
    assert_eq!(
        (&first["type"], &second["type"]),
        (&json!("ok"), &json!("ok"))
    );
    assert_eq!(stand.choose(&row.unit).await["type"], "ok");
    stand.keeps(&row, true).await;
    let chosen = stand.workers().await.remove(0);
    assert_eq!(
        (chosen.state, chosen.resize),
        (WorkerState::Running, Resize::Starting)
    );
    // A second window is told of the choice without asking.
    let told = |change: &Value| change.to_string().contains("\"stage\":\"starting\"");
    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        while !window.changes().await.iter().any(told) {}
    })
    .await
    .expect("the choice is pushed");
    let by = chosen.choosing().expect("the choice").by.clone();
    let entries =
        crate::ws_coordinators::audited(stand.dir(), |action| action == "worker.last_size_chosen")
            .await;
    let entry = (
        by,
        "worker.last_size_chosen".to_owned(),
        row.unit.clone(),
        format!("{A}: last size 4Gi memory, 1 CPU, size in force 8Gi memory, 100m CPU"),
    );
    assert_eq!(entries, [entry]);
    let shown = stand.diagnostics(&office, &row.unit).await;
    assert_eq!(shown["status"]["state"], "starting", "{shown}");
    assert_eq!(shown["status"]["last_size"], true, "{shown}");
    let item = stand.task(&office, &task).await;
    assert_eq!(item["worker"]["last_size"], true, "{item}");

    stand.comes_back_at_the_last_size(&row).await;
    stand.some_looks().await;
    let told = stand.told_since(&office).await;
    let events: Vec<_> = told.iter().map(|(event, _)| event.as_str()).collect();
    assert_eq!(events, ["worker_waiting_for_room", "worker_back"]);
    let next = told[0].1["next"].as_str().unwrap();
    assert!(
        next.contains("a user can") && next.contains("in the app"),
        "{next}"
    );
    let cause = told[1].1["cause"].as_str().unwrap();
    for word in ["4Gi", "a user chose", "8Gi", "next workspace"] {
        assert!(cause.contains(word), "{cause}");
    }
    let item = stand.task(&office, &task).await;
    assert_eq!((blocks(&item), &item["phase"]), (vec![], &phase), "{item}");
    assert_eq!(item["worker"]["last_size"], Value::Null, "{item}");
    let shown = stand.diagnostics(&office, &row.unit).await;
    let memory = &shown["settings"][0];
    assert_eq!(memory["value"], "4Gi", "{shown}");
    assert_eq!(memory["waiting_value"], "8Gi", "{shown}");
    assert_eq!(stand.listener.settings.spec(&settings[0]), spec);
}

/// FR-009: the choice holds over a restart of the orchestrator before the worker is back, also past
/// the relink bound (FR-011), and after it.
#[tokio::test(flavor = "multi_thread")]
async fn the_choice_holds_over_restarts_and_past_the_relink_bound() {
    let (stand, _office, row, _) = waiting().await;
    assert_eq!(stand.choose(&row.unit).await["type"], "ok");
    let stand = stand.restart().await;
    stand.settle().await;
    stand.keeps(&row, true).await;
    stand.leaps(181).await;
    stand.some_looks().await;
    let late = stand.workers().await.remove(0);
    assert_eq!(late.state, WorkerState::Unreachable);
    assert_eq!(late.resize, Resize::Starting);
    stand.comes_back_at_the_last_size(&row).await;
    let stand = stand.restart().await;
    stand.settle().await;
    stand.some_looks().await;
    assert!(!stand.instance_keeps(&row));
}

/// FR-010: a larger pod that got a node first stays, and the message is today's.
#[tokio::test(flavor = "multi_thread")]
async fn a_larger_pod_that_has_room_meanwhile_stays() {
    let (stand, office, row, _) = waiting().await;
    assert_eq!(stand.choose(&row.unit).await["type"], "ok");
    stand.pod_comes(&row, "8Gi").await;
    stand.resizes(&row, Resize::None).await;
    assert_eq!(stand.stage(&row).await, Some(Stage::HadRoom));
    stand.keeps(&row, false).await;
    let told = stand.told_since(&office).await;
    let cause = told.last().unwrap().1["cause"].as_str().unwrap();
    assert!(!cause.contains("a user chose"), "{cause}");
}

/// FR-004, FR-005: each refusal says why and changes nothing. That a viewer is refused is in the
/// role table of the client API (`classify.rs`).
#[tokio::test(flavor = "multi_thread")]
async fn a_choice_that_cannot_be_made_is_refused_and_changes_nothing() {
    let (stand, _office, row, _) = waiting().await;
    let unchanged = async || {
        assert_eq!(stand.stage(&row).await, None);
        assert!(!stand.instance_keeps(&row));
        assert_eq!(stand.audited("worker.last_size_chosen").await, Vec::new());
    };
    refused(&stand.choose("no-such-unit").await, "not_waiting_for_room");

    // Its last size cannot be read.
    let waits = without_room("8Gi", Reason::Unschedulable);
    let unreadable = DaemonInstanceStatus {
        applied: None,
        ..waits.clone()
    };
    stand.says(&row, unreadable);
    refused(&stand.choose(&row.unit).await, "last_size_unknown");
    unchanged().await;

    stand.says(&row, waits);
    stand.listener.instances.set_down(true);
    refused(&stand.choose(&row.unit).await, "cluster_unavailable");
    stand.listener.instances.set_down(false);
    unchanged().await;

    // Its larger pod has a node. Last: the worker does not wait from here on.
    stand.says(&row, up(NEXT, "8Gi"));
    refused(&stand.choose(&row.unit).await, "has_room");
    unchanged().await;
}

/// FR-004: the value in force asks for no more than the last size.
#[tokio::test(flavor = "multi_thread")]
async fn a_value_in_force_that_asks_for_no_more_is_refused() {
    let (stand, _office, row, _) = waiting().await;
    stand.project_has("4Gi", None);
    refused(&stand.choose(&row.unit).await, "not_waiting_for_room");
    assert_eq!(stand.stage(&row).await, None);
    assert_eq!(stand.audited("worker.last_size_chosen").await, Vec::new());
}

/// FR-005: a held worker is in no wait for room: it has no pod to make at another size.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_worker_gets_no_choice() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    stand.order("hold_task", &task).await;
    stand.is_away(&row).await;
    refused(&stand.choose(&row.unit).await, "not_waiting_for_room");
    assert_eq!(stand.audited("worker.last_size_chosen").await, Vec::new());
}

/// A discard that comes first counts: the choice finds no worker that waits.
#[tokio::test(flavor = "multi_thread")]
async fn a_choice_after_a_discard_is_refused() {
    let (stand, _office, row, _) = waiting().await;
    let mut ws = stand.api.client().await;
    let discard =
        |seen: &Value| json!({"id":2,"type":"discard_worker_pod","unit":row.unit,"seen":seen});
    let shown = ws.ask(discard(&json!(""))).await;
    if shown["type"] != "ok" {
        let done = ws.ask(discard(&shown["workers"][0]["digest"])).await;
        assert_eq!(done["type"], "ok", "{done}");
    }
    refused(&stand.choose(&row.unit).await, "not_waiting_for_room");
    assert_eq!(stand.audited("worker.last_size_chosen").await, Vec::new());
}

/// Research R2: a definite refusal takes the row back to the wait, is told and audited; the choice
/// can be made again.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_flag_leaves_the_worker_waiting() {
    for (at, fault) in [KeepFault::Refused, KeepFault::Dropped]
        .into_iter()
        .enumerate()
    {
        let (stand, office, row, _) = waiting().await;
        stand.listener.instances.set_keep_fault(Some(fault));
        refused(&stand.choose(&row.unit).await, "not_stored");
        let waits = stand.workers().await.remove(0);
        assert_eq!(
            (waits.state, waits.resize),
            (WorkerState::Unreachable, Resize::WaitingForRoom),
            "{at}"
        );
        assert_eq!(stand.stage(&row).await, Some(Stage::NotStored));
        assert_eq!(stand.audited("worker.last_size_not_stored").await.len(), 1);
        stand.some_looks().await;
        let events = ["worker_waiting_for_room"];
        assert_eq!(stand.events_since(&office).await, events);
        stand.listener.instances.set_keep_fault(None);
        assert_eq!(stand.choose(&row.unit).await["type"], "ok");
        stand.comes_back_at_the_last_size(&row).await;
    }
}

/// Research R2: an unclear answer is `ok`; done or not done, the worker ends up back once at its
/// last size.
#[tokio::test(flavor = "multi_thread")]
async fn an_unclear_answer_ends_with_the_worker_back_at_its_last_size() {
    for fault in [KeepFault::LostDone, KeepFault::LostNotDone] {
        let (stand, office, row, _) = waiting().await;
        stand.listener.instances.set_keep_fault(Some(fault));
        assert_eq!(stand.choose(&row.unit).await["type"], "ok");
        stand.some_looks().await;
        assert_eq!(stand.stage(&row).await, Some(Stage::Asked));
        stand.listener.instances.set_keep_fault(None);
        stand.keeps(&row, true).await;
        stand.comes_back_at_the_last_size(&row).await;
        let events = ["worker_waiting_for_room", "worker_back"];
        assert_eq!(stand.events_since(&office).await, events);
    }
}

/// FR-015: a definite refusal that only the driver sees takes the choice back.
#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_that_the_driver_sees_takes_the_choice_back() {
    let (stand, _office, row, _) = waiting().await;
    let instances = &stand.listener.instances;
    instances.set_keep_fault(Some(KeepFault::LostNotDone));
    assert_eq!(stand.choose(&row.unit).await["type"], "ok");
    instances.set_keep_fault(Some(KeepFault::Refused));
    stand.resizes(&row, Resize::WaitingForRoom).await;
    assert_eq!(stand.stage(&row).await, Some(Stage::NotStored));
    assert_eq!(stand.audited("worker.last_size_not_stored").await.len(), 1);
}

/// Research R3: a flag that cannot be dropped is asked about until it is gone.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_drop_is_asked_again_until_the_flag_is_gone() {
    let (stand, _office, row, _) = waiting().await;
    assert_eq!(stand.choose(&row.unit).await["type"], "ok");
    stand.keeps(&row, true).await;
    stand
        .listener
        .instances
        .set_keep_fault(Some(KeepFault::Refused));
    stand.pod_comes(&row, "4Gi").await;
    let back = stand.resizes(&row, Resize::None).await;
    assert_eq!(back.state, WorkerState::Running);
    stand.some_looks().await;
    assert!(stand.instance_keeps(&row));
    stand.listener.instances.set_keep_fault(None);
    stand.keeps(&row, false).await;
}

/// Clarify D5: a worker that is brought back (#2968) and finds no room is in another wait: it gets
/// no choice.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_brought_back_gets_no_choice() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    std::fs::write(stand.worktree(&row).join("draft"), "").unwrap();
    assert_eq!(stand.close(&office, &row).await["pod"], "kept");
    stand.is_away(&row).await;
    stand.project_has("8Gi", None);
    assert_eq!(start_session(&stand, &row.unit).await["type"], "ok");
    stand.says(&row, without_room("8Gi", Reason::Unschedulable));
    stand.leaps(181).await;
    stand.some_looks().await;
    refused(&stand.choose(&row.unit).await, "not_waiting_for_room");
    assert_eq!(stand.stage(&row).await, None);
    assert!(!stand.instance_keeps(&row));
    assert_eq!(stand.audited("worker.last_size_chosen").await, Vec::new());
}

/// FR-010: the choice of a second user finds the first one's and changes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_users_choice_leaves_the_first_ones() {
    let (stand, _office, row, _) = waiting().await;
    assert_eq!(stand.choose(&row.unit).await["type"], "ok");
    // The row as if another user than the one of this socket had chosen.
    stand
        .sql(r#"UPDATE worker_pods SET last_size = replace(last_size, '"by":"', '"by":"other-')"#)
        .await;
    assert_eq!(stand.choose(&row.unit).await["type"], "ok");
    let rows = stand.workers().await;
    let choice = rows[0].choosing().expect("still the one choice");
    assert!(choice.by.starts_with("other-"), "{choice:?}");
    assert_eq!(stand.audited("worker.last_size_chosen").await.len(), 1);
}

/// Research R3: the flag of a worker that is kept meanwhile is dropped all the same, however long
/// the cluster refuses that.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_drop_is_asked_again_for_a_kept_worker() {
    let (stand, office, row, _) = waiting().await;
    assert_eq!(stand.choose(&row.unit).await["type"], "ok");
    stand.keeps(&row, true).await;
    stand
        .listener
        .instances
        .set_keep_fault(Some(KeepFault::Refused));
    stand.pod_comes(&row, "4Gi").await;
    let back = stand.resizes(&row, Resize::None).await;
    std::fs::write(stand.worktree(&back).join("draft"), "").unwrap();
    // The listener reports its pod again from here on, so it sees the pod end.
    let daemon = back.instance.as_ref().unwrap();
    stand.listener.play_for(daemon, Play::Run);
    assert_eq!(stand.close(&office, &back).await["pod"], "kept");
    let away = stand.is_away(&back).await;
    assert_eq!(away.state, WorkerState::Kept);
    stand.some_looks().await;
    assert!(stand.instance_keeps(&row));
    stand.listener.instances.set_keep_fault(None);
    stand.keeps(&row, false).await;
}

impl Stand {
    /// How many workers a proposal of `value` for the memory would start again.
    async fn restarts_of(&self, office: &Office, value: &str) -> Value {
        let args = json!({"project": A, "setting": "memory", "value": value,
            "reason": "its tests ran out", "evidence": ["e1"]});
        let made = self
            .call(office, "propose_worker_setting", args)
            .await
            .unwrap();
        let ask = json!({"id": 2, "type": "list_questions"});
        let listed = self.api.client().await.ask(ask).await;
        let all = listed["questions"].as_array().expect("questions");
        let asked = all.iter().find(|q| q["request_id"] == made["proposal"]);
        asked.expect("the proposal")["proposal"]["affects"]["restarts"].clone()
    }
}

/// FR-012, FR-013: a kill from before the choice starts the worker again only for a limit above the
/// one at the choice, also after a restart; its next pod without room waits again.
#[tokio::test(flavor = "multi_thread")]
async fn an_earlier_kill_counts_only_above_the_limit_of_the_choice() {
    let (stand, office, row, _) = waiting().await;
    stand
        .sql(
            "UPDATE worker_pods SET failure = '{\"kind\":\"out_of_memory\",\"at\":5,\
             \"limit\":\"4Gi\",\"source\":\"s\",\"attempt\":0,\"told\":true}', measurements = \
             '{\"at\":99999999999,\"memory_mib\":1,\"memory_limit_mib\":4096}'",
        )
        .await;
    assert_eq!(stand.choose(&row.unit).await["type"], "ok");
    stand.keeps(&row, true).await;
    stand.comes_back_at_the_last_size(&row).await;
    let stand = stand.restart().await;
    stand.settle().await;
    stand.some_looks().await;
    assert_eq!(stand.workers().await[0].resize, Resize::None);
    assert!(!stand.instance_keeps(&row));

    stand.project_has("6Gi", None);
    stand.ran_out("e1", stand.now() - 10).await;
    assert_eq!(stand.restarts_of(&office, "8Gi").await, 0);
    assert_eq!(stand.restarts_of(&office, "12Gi").await, 1);

    stand.project_has("8Gi", None);
    stand.goes_away(&row).await;
    stand.says(&row, without_room("8Gi", Reason::Unschedulable));
    stand.leaps(181).await;
    let waits = stand.resizes(&row, Resize::WaitingForRoom).await;
    assert_eq!(waits.choosing(), None);
}

impl Stand {
    /// The open proposal of `value` for the workers' memory, made by `office`.
    async fn proposal_of(&self, office: &Office, value: &str) -> String {
        let args = json!({"project": A, "setting": "memory", "value": value,
            "reason": "its tests ran out", "evidence": ["e1"]});
        let made = self
            .call(office, "propose_worker_setting", args)
            .await
            .unwrap();
        made["proposal"].as_str().unwrap().to_owned()
    }

    async fn room_of(&self, proposal: &str) -> Value {
        let request = json!({"id": 3, "type": "get_proposal_room", "proposal": proposal});
        self.api.client().await.ask(request).await
    }
}

fn answered(answer: &Value, room: &str) {
    assert_eq!(answer["type"], "proposal_room", "{answer}");
    assert_eq!(answer["answer"], room, "{answer}");
    assert!(answer["at"].as_i64().is_some_and(|at| at > 0), "{answer}");
}

/// FR-018 to FR-022: an open proposal for a larger size is told apart by what the waiting pod shows
/// and by what the workers that would start again give back; it is read, not stored.
#[tokio::test(flavor = "multi_thread")]
async fn a_proposal_for_a_larger_size_says_whether_there_is_room() {
    let (stand, office, row, _) = waiting().await;
    let message = "0/1 nodes are available: 1 Insufficient memory.";
    stand.says(
        &row,
        DaemonInstanceStatus {
            message: Some(message.into()),
            ..without_room("8Gi", Reason::Unschedulable)
        },
    );
    // Its kill starts it again for a larger limit, and its old pod gives back 4Gi.
    stand
        .sql(
            "UPDATE worker_pods SET failure = '{\"kind\":\"out_of_memory\",\"at\":5,\
             \"limit\":\"4Gi\",\"source\":\"s\",\"attempt\":0,\"told\":true}', measurements = \
             '{\"at\":99999999999,\"memory_mib\":1,\"memory_limit_mib\":4096}'",
        )
        .await;
    stand.ran_out("e1", stand.now() - 10).await;
    stand
        .sql("UPDATE worker_evidence SET value_in_force = '8Gi'")
        .await;

    let small = stand.proposal_of(&office, "10Gi").await;
    answered(&stand.room_of(&small).await, "unknown");
    let large = stand.proposal_of(&office, "12Gi").await;
    // A suspended instance has no pod that waits: what its status still shows is no lack.
    let instances = &stand.listener.instances;
    let name = instance_name(row.instance.as_ref().unwrap());
    let mut spec = instances.instance(&name).expect("the instance").spec;
    spec.suspended = true;
    // Its own daemon, which the played listener leaves alone: the status below stays.
    spec.daemon_id = "suspended-daemon".into();
    stand.listener.play_for(&spec.daemon_id, Play::Silent);
    instances.create("suspended", &spec).await.unwrap();
    let lacking = DaemonInstanceStatus {
        message: Some(message.into()),
        ..without_room("8Gi", Reason::Unschedulable)
    };
    instances.set_status("suspended", lacking.clone());
    stand.says(&row, without_room("8Gi", Reason::Unschedulable));
    answered(&stand.room_of(&large).await, "unknown");
    stand.says(&row, lacking);
    answered(&stand.room_of(&large).await, "no_room");
    refused(&stand.room_of(&small).await, "not_open");
    refused(&stand.room_of("no-such-proposal").await, "not_open");

    stand.listener.instances.set_down(true);
    answered(&stand.room_of(&large).await, "unknown");
    stand.listener.instances.set_down(false);

    // A list that is late: the answer is unknown, and the proposal is confirmed meanwhile.
    stand.listener.instances.set_silent(true);
    let (room, confirmed) = tokio::join!(stand.room_of(&large), async {
        let request = json!({"id": 4, "type": "answer_worker_proposal", "proposal": large,
            "answer": "confirm"});
        stand.api.client().await.ask(request).await
    });
    stand.listener.instances.set_silent(false);
    answered(&room, "unknown");
    assert_eq!(confirmed["outcome"]["outcome"], "confirmed", "{confirmed}");
    refused(&stand.room_of(&large).await, "not_open");

    let less = stand.proposal_of(&office, "2Gi").await;
    refused(&stand.room_of(&less).await, "not_a_larger_size");
    stand.listener.instances.set_down(true);
    refused(&stand.room_of(&less).await, "not_a_larger_size");
}
