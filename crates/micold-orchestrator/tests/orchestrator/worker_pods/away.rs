//! A worker whose pod restarts, cannot be reached, or is lost (#2915 US5).

use super::*;

/// The marks that block an item.
pub(super) fn blocks(item: &Value) -> Vec<&str> {
    let blocks = item["blocks"].as_array();
    let causes = blocks.into_iter().flatten();
    causes
        .map(|b| b.as_str().unwrap_or_else(|| panic!("{item}")))
        .collect()
}

impl Stand {
    /// A worker of `office` on a task of its own with its first turn over, and the task.
    pub(super) async fn briefed(&self, office: &Office) -> (WorkerRecord, String) {
        let task = self.enqueue(office, "one").await;
        let start = json!({"task": task});
        self.call(office, "start_task", start).await.unwrap();
        let row = self.worker_when("it has its brief", |w| w.briefed).await;
        until("its turn ended", async || !self.in_turn(&row)).await;
        (row, task)
    }

    /// [`Self::briefed`], with its conversation on its volume.
    pub(super) async fn at_work(&self, office: &Office) -> (WorkerRecord, String) {
        let (row, task) = self.briefed(office).await;
        let session = self.session(&row).await;
        crate::ws_stateless_restart::leave_conversation(
            &self.worktree(&row),
            session.parse().unwrap(),
        );
        (row, task)
    }

    /// A worker in the turn of its brief, which does not end by itself ([`Turns::Hang`]), with its
    /// conversation on its volume.
    pub(super) async fn in_its_turn(&self, office: &Office) -> (WorkerRecord, String) {
        let task = self.enqueue(office, "one").await;
        let start = json!({"task": task});
        self.call(office, "start_task", start).await.unwrap();
        let row = self.worker_when("it has its brief", |w| w.briefed).await;
        until("it is in its turn", async || self.in_turn(&row)).await;
        until("it is shown to work", async || {
            self.task(office, &task).await["worker"]["state"] == "working"
        })
        .await;
        let session = self.session(&row).await;
        let at = self.worktree(&row);
        crate::ws_stateless_restart::leave_conversation(&at, session.parse().unwrap());
        (row, task)
    }

    pub(super) async fn unit(&self, row: &WorkerRecord) -> StoredUnit {
        let units = self.units().await;
        let unit = units.into_iter().find(|u| u.record.id.as_str() == row.unit);
        unit.unwrap()
    }

    pub(super) async fn session(&self, row: &WorkerRecord) -> String {
        self.unit(row).await.session_id.unwrap()
    }

    /// The pod of `row` dies and its absence is seen.
    pub(super) async fn goes_away(&self, row: &WorkerRecord) {
        let daemon = row.instance.as_ref().unwrap();
        self.listener.kill(daemon);
        self.goes_offline(daemon).await;
        self.worker_when("its absence is seen", |w| w.unlinked_since.is_some())
            .await;
        self.settle().await;
    }

    /// The pod of `row` dies and stays away past the relink bound.
    pub(super) async fn stays_away(&self, row: &WorkerRecord) {
        self.goes_away(row).await;
        self.leaps(181).await;
        self.worker_when("it is unreachable", |w| w.state == WorkerState::Unreachable)
            .await;
    }

    /// The pod of the kept, closed `row` dies and its volume goes: it is released without a word.
    async fn released_in_silence(&self, office: &Office, row: &WorkerRecord) {
        let daemon = row.instance.as_ref().unwrap();
        self.listener.kill(daemon);
        self.goes_offline(daemon).await;
        self.volume_gone(row);
        self.nothing_left(office).await;
        assert_eq!(self.events_since(office).await, ["worker_kept"]);
        assert_eq!(self.unit(row).await.record.state, UnitState::Done);
    }

    /// The types of all worker events.
    async fn every_event(&self, office: &Office) -> Vec<String> {
        let told = self.told(office).await.into_iter();
        told.map(|(event, _)| event).collect()
    }

    /// The worker events after its start: each one's type and body. Without `worker_idle`, which the
    /// stand-in is told as whenever the clock moves on after its turn
    /// ([`a_worker_that_ends_its_turn_early_is_told_once`]).
    pub(super) async fn told_since(&self, office: &Office) -> Vec<(String, Value)> {
        let mut told = self.told(office).await;
        told.retain(|(event, _)| event != "worker_idle");
        assert_eq!(told.remove(0).0, "worker_started");
        for (_, body) in &told {
            let text = body.to_string();
            for word in ["prov-", "daemon", "pod"] {
                assert!(!text.contains(word), "names a {word}: {text}");
            }
        }
        told
    }

    /// The types of [`Self::told_since`].
    pub(super) async fn events_since(&self, office: &Office) -> Vec<String> {
        let told = self.told_since(office).await.into_iter();
        told.map(|(event, _)| event).collect()
    }

    /// What the board said of a blocked item by itself.
    pub(super) async fn blocked_told(&self, office: &Office) -> usize {
        let id = office.coordinator.clone();
        let all = read(self.dir(), move |db| {
            let store = SqlMessageStore::new(db, TenantId::default());
            store.list(&id).unwrap()
        })
        .await;
        let blocked = |event: &Option<String>| event.as_deref() == Some("item_blocked");
        let all = all.iter().filter(|(m, _)| blocked(&m.message.event_type));
        all.count()
    }

    /// The volume of `row`'s pod is gone, as the listener reports it.
    pub(super) fn volume_gone(&self, row: &WorkerRecord) {
        let gone = DaemonInstanceStatus {
            message: Some("the volume is gone".into()),
            ..DaemonInstanceStatus::new(Phase::Failed).with_reason(Reason::IdentityMissing)
        };
        let daemon = row.instance.as_ref().unwrap();
        self.listener.play_for(daemon, Play::Refuse(gone.into()));
    }
}

/// US5.1, FR-022, FR-023, SC-008: a pod that was deleted comes back on its volume, and its worker
/// goes on in the same conversation, with its files, without a failed attempt or a word.
#[tokio::test(flavor = "multi_thread")]
async fn a_restarted_pod_goes_on_with_its_files_and_its_conversation() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    let (at, before) = (stand.worktree(&row), stand.unit(&row).await);
    let session = before.session_id.clone().unwrap();
    std::fs::write(at.join("draft"), "half").unwrap();
    stand.goes_away(&row).await;
    stand.listener.revive(row.instance.as_ref().unwrap()).await;
    let back = stand
        .worker_when("it is back", |w| w.unlinked_since.is_none())
        .await;
    assert_eq!(back.state, WorkerState::Running);
    assert_eq!((back.attempts, &back.instance), (0, &row.instance));

    assert_eq!(std::fs::read_to_string(at.join("draft")).unwrap(), "half");
    assert_eq!(crate::structured::starts(&at), 2, "resumed once");
    let argv = crate::structured::record(&at, "argv-record");
    let resumed = format!("--resume\n{session}\n");
    assert!(argv.contains(&resumed), "the same conversation: {argv}");
    let after = stand.unit(&row).await;
    assert_eq!(after.record, before.record, "no attempt is spent");
    assert_eq!(after.session_id, before.session_id);
    assert_eq!(stand.events_since(&office).await, Vec::<String>::new());
    assert!(blocks(&stand.task(&office, &task).await).is_empty());
    // It takes part again.
    let say = json!({"session": session, "text": "go on"});
    stand
        .call(&office, "send_session_input", say)
        .await
        .unwrap();
    until("it reads", async || {
        let lines = crate::structured::stdin_lines(&at);
        lines.iter().any(|l| l.contains("go on"))
    })
    .await;
}

/// FR-022, FR-026: a worker whose session does not come back with its pod, since it had no
/// conversation yet, is given a minute before that is its end. The watch for ended sessions, which
/// looks every 10 s of the real time and wants to miss a session twice, leaves its unit alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_does_not_come_back_with_its_pod_ends_after_a_minute() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.briefed(&office).await;
    let before = stand.unit(&row).await;
    stand.goes_away(&row).await;
    stand.listener.revive(row.instance.as_ref().unwrap()).await;
    stand
        .worker_when("it is linked again", |w| w.online_at.is_some())
        .await;
    tokio::time::sleep(Duration::from_secs(25)).await;
    assert_eq!(stand.unit(&row).await, before);

    stand.leaps(60).await;
    until("its unit is stopped", async || {
        stand.unit(&row).await.record.state == UnitState::Stopped
    })
    .await;
    let [now] = &stand.workers().await[..] else {
        panic!("its pod stays")
    };
    assert_eq!(now.state, WorkerState::Running);
    assert_eq!(stand.pods_of_workers(&office).len(), 1);
    assert_eq!(stand.events_since(&office).await, Vec::<String>::new());
    let item = stand.task(&office, &task).await;
    assert_eq!(blocks(&item), ["worker_stopped"], "{item}");
}

/// FR-034, SC-008: a pod that is held back is told as unreachable once and as back once, however
/// long it takes. Nothing of it is released or stopped, and the same conversation goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_pod_that_is_held_back_is_unreachable_once_and_back_once() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    let at = stand.worktree(&row);
    let before = stand.unit(&row).await;
    stand.goes_away(&row).await;
    stand.leaps(100).await;
    assert_eq!(stand.workers().await[0].state, WorkerState::Running);
    assert_eq!(stand.events_since(&office).await, Vec::<String>::new());
    stand.leaps(81).await;
    let away = stand
        .worker_when("it is unreachable", |w| w.state == WorkerState::Unreachable)
        .await;
    assert_eq!(stand.events_since(&office).await, ["worker_unreachable"]);
    let item = stand.task(&office, &task).await;
    assert_eq!(blocks(&item), ["unreachable"], "{item}");

    // The watch for exited sessions looks at a daemon for the first time now, and again after an
    // absence for which it ends the units of other daemons. It looks every 10 s of the real time.
    tokio::time::sleep(Duration::from_secs(11)).await;
    stand.leaps(950).await;
    tokio::time::sleep(Duration::from_secs(11)).await;
    assert_eq!(stand.workers().await, std::slice::from_ref(&away));
    assert_eq!(stand.unit(&row).await, before);
    assert_eq!(stand.pods_of_workers(&office).len(), 1);
    assert_eq!(stand.events_since(&office).await, ["worker_unreachable"]);

    stand.listener.revive(row.instance.as_ref().unwrap()).await;
    stand
        .worker_when("it is back", |w| w.state == WorkerState::Running)
        .await;
    let argv = crate::structured::record(&at, "argv-record");
    assert!(argv.contains("--resume"), "{argv}");
    let events = ["worker_unreachable", "worker_back"];
    assert_eq!(stand.events_since(&office).await, events);
    let item = stand.task(&office, &task).await;
    assert!(blocks(&item).is_empty(), "{item}");
    assert_eq!(stand.unit(&row).await, before);
    assert_eq!(stand.blocked_told(&office).await, 0);

    // Another absence is told again.
    stand.stays_away(&row).await;
    let told = stand.events_since(&office).await;
    assert_eq!(told.len(), 3, "{told:?}");
}

/// US5.6, FR-034: what was stored for a worker while it was away for longer than a pointer is kept is
/// told to it when it is back, so that its conversation goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_that_is_back_is_told_of_the_answer_it_waits_for() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.at_work(&office).await;
    let (daemon, session) = (row.instance.clone().unwrap(), stand.session(&row).await);
    let ask = json!({"subject": "Which port?", "request_id": "q1"});
    let asked = stand.call_from(&daemon, &session, "ask_coordinator", ask);
    asked.await.unwrap();
    stand.stays_away(&row).await;
    let answer = json!({"request_id": "q1", "text": "Port 80."});
    stand
        .call(&office, "answer_question", answer)
        .await
        .unwrap();
    stand.leaps(700).await;
    // The board lets go of a pointer that waited too long at its next look, one a second.
    tokio::time::sleep(Duration::from_secs(3)).await;

    stand.listener.revive(&daemon).await;
    stand
        .worker_when("it is back", |w| w.state == WorkerState::Running)
        .await;
    let at = stand.worktree(&row);
    until("it is told of the answer", async || {
        let typed = crate::structured::stdin_lines(&at);
        typed.iter().any(|line| line.contains("read_inbox"))
    })
    .await;
}

/// FR-034: a worker whose session does not resume is reachable again, and its coordinator is not told
/// that its conversation goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_back_without_its_session_is_told_so() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.briefed(&office).await;
    stand.stays_away(&row).await;
    stand.listener.revive(row.instance.as_ref().unwrap()).await;
    stand
        .worker_when("it is linked again", |w| w.online_at.is_some())
        .await;
    stand.leaps(60).await;
    stand
        .worker_when("it is back", |w| w.state == WorkerState::Running)
        .await;
    let told = stand.told_since(&office).await;
    assert_eq!(told.len(), 2, "{told:?}");
    let (event, body) = &told[1];
    assert_eq!(event, "worker_back");
    let text = body.to_string();
    assert!(text.contains("did not resume"), "{text}");
    assert!(!text.contains("goes on"), "{text}");
}

/// US5.2, FR-024, SC-004, SC-008: the worker whose instance or volume is gone is lost: its unit
/// stops, its item is blocked, its coordinator is told once what is gone, and nothing is left.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_whose_volume_is_gone_is_lost_and_told_once() {
    for by in ["instance", "claim", "new volume"] {
        let (stand, office) = Stand::with_clean_office(Turns::End).await;
        let (row, task) = stand.at_work(&office).await;
        let daemon = row.instance.clone().unwrap();
        let ask = json!({"subject": "Which port?", "request_id": "q1"});
        let session = stand.session(&row).await;
        let asked = stand.call_from(&daemon, &session, "ask_coordinator", ask);
        asked.await.unwrap();
        until("the question blocks it", async || {
            blocks(&stand.task(&office, &task).await) == ["question"]
        })
        .await;
        stand.listener.kill(&daemon);
        match by {
            "instance" => {
                let instances = &stand.listener.instances;
                instances.delete(&instance_name(&daemon)).await.unwrap();
            }
            "claim" => stand.volume_gone(&row),
            _ => {
                use micold_core::fleet::provisioning::{FailureRecord, Step};
                let failure = FailureRecord {
                    step: Step::AwaitPod,
                    cause: "volume_replaced".into(),
                    reason: "the volume was replaced".into(),
                    elapsed_ms: 0,
                };
                let id = daemon.clone();
                read(stand.dir(), move |db| {
                    let store = SqlProvisionedStore::new(db, TenantId::default());
                    let failed = ProvisionState::Failed { failure };
                    store.set_state(&id, &failed, None, 1).unwrap();
                })
                .await;
            }
        }
        stand.goes_offline(&daemon).await;
        stand.nothing_left(&office).await;

        let told = stand.told_since(&office).await;
        assert_eq!(told.len(), 1, "{by}: {told:?}");
        let (event, body) = &told[0];
        assert_eq!(event, "worker_lost", "{by}");
        assert_eq!(body["branch"], json!(row.branch), "{body}");
        assert_eq!(body["task"], json!(task));
        assert!(body["ref"].as_str().unwrap().contains("a / "), "{body}");
        assert!(body["cause"].as_str().unwrap().contains("not pushed"));
        assert_eq!(stand.unit(&row).await.record.state, UnitState::Stopped);
        // The looks of the board leave the mark, now that the row is gone.
        for _ in 0..3 {
            stand.later(10);
            tokio::time::sleep(Duration::from_millis(2_100)).await;
        }
        let item = stand.task(&office, &task).await;
        assert_eq!(blocks(&item), ["workspace_lost"], "{by}: {item}");
        assert_eq!(stand.blocked_told(&office).await, 0, "{by}");

        let closed = stand.close(&office, &row).await;
        assert_ne!(closed["pod"], "kept", "{closed}");
        until("its task ends", async || {
            stand.task(&office, &task).await["phase"] == "failed"
        })
        .await;
    }
}

/// FR-024: of a worker whose unit is over only the rest is released, without a message.
#[tokio::test(flavor = "multi_thread")]
async fn a_kept_pod_whose_volume_is_gone_is_released_in_silence() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    std::fs::write(stand.worktree(&row).join("draft"), "").unwrap();
    stand.close_kept(&office, &row).await;
    stand.released_in_silence(&office, &row).await;
}

/// #3331: the check of what is unsaved outlasts the answer of `close_unit`, which says `checking`.
#[tokio::test(flavor = "multi_thread")]
async fn a_pod_kept_after_the_close_answered_is_released_in_silence() {
    // No deadline ends the read: it ends when the test lets it.
    let (stand, office) = Stand::with_slow_reads().await;
    let row = stand.worker(&office, "feat/one").await;
    let at = stand.worktree(&row);
    std::fs::write(at.join("draft"), "").unwrap();
    let read = super::hold::HeldRead::of(&at);
    let held = async {
        read.begins().await;
        // Longer than a close waits for the check.
        tokio::time::sleep(Duration::from_secs(9)).await;
        drop(read);
    };
    let (closed, ()) = tokio::join!(stand.close_kept(&office, &row), held);
    assert_eq!(closed["pod"], "checking", "{closed}");
    assert!(closed["unsaved"].to_string().contains("draft"), "{closed}");
    stand.released_in_silence(&office, &row).await;
}

/// #3393: the same of `delete_worktree`.
#[tokio::test(flavor = "multi_thread")]
async fn a_pod_kept_after_the_deletion_answered_is_waited_for() {
    let (stand, office) = Stand::with_slow_reads().await;
    let row = stand.worker(&office, "feat/one").await;
    let at = stand.worktree(&row);
    std::fs::write(at.join("draft"), "").unwrap();
    let read = super::hold::HeldRead::of(&at);
    let held = async {
        read.begins().await;
        // Longer than a deletion waits for the check.
        tokio::time::sleep(Duration::from_secs(9)).await;
        drop(read);
    };
    let deleted = stand.delete_kept(&office, &row.unit, &row.unit);
    let (deleted, ()) = tokio::join!(deleted, held);
    assert_eq!(deleted["state"], "checking", "{deleted}");
    assert!(
        deleted["unsaved"].to_string().contains("draft"),
        "{deleted}"
    );
}

/// #3185: the volume goes while what is unsaved in the kept pod is read. The dead daemon answers
/// nothing more, so the release does not wait for that read.
#[tokio::test(flavor = "multi_thread")]
async fn a_kept_pod_whose_volume_goes_under_a_read_is_released_at_once() {
    // No deadline ends a read here: only the loss of the volume does.
    let (stand, office) = Stand::with_slow_reads().await;
    let row = stand.worker(&office, "feat/one").await;
    let at = stand.worktree(&row);
    std::fs::write(at.join("draft"), "").unwrap();
    stand.close_kept(&office, &row).await;
    stand.is_away(&row).await;
    let mut ws = stand.api.client().await;
    let started = ws
        .ask(json!({"id":1,"type":"start_worker_session","unit":row.unit}))
        .await;
    assert_eq!(started["type"], "ok", "{started}");
    stand.is_back(&row).await;

    let read = super::hold::HeldRead::of(&at);
    // The kept pod in use is checked again after a while.
    stand.leaps(61).await;
    read.begins().await;
    let daemon = row.instance.as_ref().unwrap();
    stand.listener.kill(daemon);
    stand.goes_offline(daemon).await;
    stand.volume_gone(&row);
    stand.nothing_left(&office).await;
    assert_eq!(stand.events_since(&office).await, ["worker_kept"]);
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Done);
}

/// US5.7, FR-034: a user may discard an unreachable worker, on which it is lost; one that is back
/// first stays.
#[tokio::test(flavor = "multi_thread")]
async fn an_unreachable_worker_is_discarded_unless_it_is_back_first() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    let daemon = row.instance.as_ref().unwrap();
    stand.stays_away(&row).await;
    let mut ws = stand.api.client().await;
    let discard = |id: u32, seen: &Value| json!({"id":id,"type":"discard_worker_pod","unit":row.unit,"seen":seen});
    let children = ws
        .ask(json!({"id":1,"type":"list_children","coordinator":office.coordinator}))
        .await;
    let pod = &children["children"][0]["pod"];
    assert_eq!(pod["state"], "unreachable", "{children}");
    assert_eq!(pod["cause"], "worker.pod.unreachable");
    assert_eq!(pod["can_discard"], true);
    let shown = ws.ask(discard(2, &json!(""))).await;
    assert_eq!(shown["workers"][0]["unsaved"]["read"], "unknown", "{shown}");
    let digest = shown["workers"][0]["digest"].clone();

    // It is back before the user confirmed.
    stand.listener.revive(daemon).await;
    stand
        .worker_when("it is back", |w| w.state == WorkerState::Running)
        .await;
    let late = ws.ask(discard(3, &digest)).await;
    assert_eq!(late["reason"], "not_kept", "{late}");
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Running);

    stand.stays_away(&row).await;
    let mut ws = stand.api.client().await;
    let done = ws.ask(discard(4, &digest)).await;
    assert_eq!(done["type"], "ok", "{done}");
    stand.nothing_left(&office).await;
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Stopped);
    let told = stand.told_since(&office).await;
    let events: Vec<&str> = told.iter().map(|(event, _)| event.as_str()).collect();
    let all = [
        "worker_unreachable",
        "worker_back",
        "worker_unreachable",
        "worker_lost",
    ];
    assert_eq!(events, all);
    let cause = told[3].1["cause"].as_str().unwrap();
    assert!(cause.contains("a user discarded"), "{cause}");
    let item = stand.task(&office, &task).await;
    assert_eq!(blocks(&item), ["workspace_lost"]);
    assert_eq!(stand.audited("worker.discarded").await.len(), 1);
    assert_eq!(stand.blocked_told(&office).await, 0);
}

/// FR-030, SC-008: the orchestrator stops before or after each of the three transactions: the row,
/// the unit, the mark and the one message are there together, or none of them.
#[tokio::test(flavor = "multi_thread")]
async fn a_crash_around_each_change_tells_it_exactly_once() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    let daemon = row.instance.clone().unwrap();
    // The message is what a transaction writes last: without it nothing of the change is stored.
    const NOT_TOLD: &str = "CREATE TRIGGER no_word BEFORE INSERT ON messages \
         WHEN NEW.event_type IN ('worker_unreachable', 'worker_back', 'worker_lost') \
         BEGIN SELECT RAISE(ABORT, 'stopped here'); END";
    const TOLD: &str = "DROP TRIGGER no_word";

    stand.sql(NOT_TOLD).await;
    stand.goes_away(&row).await;
    stand.leaps(181).await;
    tokio::time::sleep(LOOK * 20).await;
    assert_eq!(stand.workers().await[0].state, WorkerState::Running);
    assert!(blocks(&stand.task(&office, &task).await).is_empty());
    let stand = stand.restart_after(TOLD).await;
    stand.settle().await;
    // The restarted one waits for the whole bound: it saw no daemon yet.
    assert_eq!(stand.workers().await[0].state, WorkerState::Running);
    stand.leaps(181).await;
    stand
        .worker_when("it is unreachable", |w| w.state == WorkerState::Unreachable)
        .await;
    let stand = stand.restart_after(NOT_TOLD).await;
    stand.settle().await;
    assert_eq!(stand.events_since(&office).await, ["worker_unreachable"]);
    assert_eq!(blocks(&stand.task(&office, &task).await), ["unreachable"]);

    stand.listener.revive(&daemon).await;
    until("its daemon is back", async || online(&stand, &daemon).await).await;
    tokio::time::sleep(LOOK * 20).await;
    assert_eq!(stand.workers().await[0].state, WorkerState::Unreachable);
    assert_eq!(blocks(&stand.task(&office, &task).await), ["unreachable"]);
    let stand = stand.restart_after(TOLD).await;
    stand
        .worker_when("it is back", |w| w.state == WorkerState::Running)
        .await;
    let stand = stand.restart_after(NOT_TOLD).await;
    stand.settle().await;
    let both = ["worker_unreachable", "worker_back"];
    assert_eq!(stand.events_since(&office).await, both);
    assert!(blocks(&stand.task(&office, &task).await).is_empty());

    stand.listener.kill(&daemon);
    stand.volume_gone(&row);
    stand.goes_offline(&daemon).await;
    tokio::time::sleep(LOOK * 20).await;
    assert_eq!(stand.workers().await[0].state, WorkerState::Running);
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Running);
    assert_eq!(stand.pods_of_workers(&office).len(), 1);
    stand.settle().await;
    let stand = stand.restart_after(TOLD).await;
    stand.nothing_left(&office).await;
    let stand = stand.restart().await;
    stand.settle().await;
    let all = ["worker_unreachable", "worker_back", "worker_lost"];
    assert_eq!(stand.events_since(&office).await, all);
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Stopped);
    let item = stand.task(&office, &task).await;
    assert_eq!(blocks(&item), ["workspace_lost"]);
    assert_eq!(stand.blocked_told(&office).await, 0);
}

/// #2995 FR-037, SC-012: a worker whose pod restarts in the middle of a turn is marked in `list_queue`
/// and told once, over a second restart and one of the orchestrator, until its next turn begins.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_cut_off_in_its_turn_is_marked_and_told_once() {
    let (stand, office) = Stand::with_clean_office(Turns::Hang).await;
    let (row, task) = stand.in_its_turn(&office).await;
    let worker = async |stand: &Stand| stand.task(&office, &task).await["worker"].clone();
    assert_eq!(worker(&stand).await["interrupted"], false);
    let session = stand.session(&row).await;
    let at = stand.worktree(&row);
    let daemon = row.instance.as_ref().unwrap();
    for starts in [2, 3] {
        stand.goes_away(&row).await;
        stand.listener.revive(daemon).await;
        stand
            .worker_when("it is back", |w| w.unlinked_since.is_none())
            .await;
        until("it is resumed", async || {
            crate::structured::starts(&at) == starts
        })
        .await;
        until("it is marked", async || {
            let now = worker(&stand).await;
            now["interrupted"] == true && now["state"] == "idle"
        })
        .await;
        assert!(!stand.in_turn(&row), "nothing takes the turn up again");
        until("it is told", async || {
            stand.passes(8).await;
            stand.events_since(&office).await == ["worker_interrupted"]
        })
        .await;
        stand.passes(40).await;
        assert_eq!(stand.events_since(&office).await, ["worker_interrupted"]);
    }
    let (_, body) = stand.told_since(&office).await.remove(0);
    assert_eq!(body["task"], json!(task));
    assert!(body["next"]
        .as_str()
        .unwrap()
        .contains("send_session_input"));

    let stand = stand.restart().await;
    stand.settle().await;
    stand.passes(40).await;
    assert_eq!(stand.events_since(&office).await, ["worker_interrupted"]);
    assert_eq!(worker(&stand).await["interrupted"], true);
    let on = json!({"session": session, "text": "go on"});
    stand.call(&office, "send_session_input", on).await.unwrap();
    until("it works again", async || {
        let now = worker(&stand).await;
        now["interrupted"] == false && now["state"] == "working"
    })
    .await;
}

/// #2995 FR-038, SC-013: a worker that ends its turn with its item unfinished is told once and wakes
/// its coordinator; one restarted between two turns is neither marked nor told as cut off.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_that_ends_its_turn_early_is_told_once() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    let inbox = stand.call(&office, "read_inbox", json!({})).await.unwrap();
    let ids: Vec<Value> = inbox["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].clone())
        .collect();
    let ack = json!({ "ack": ids });
    stand.call(&office, "read_inbox", ack).await.unwrap();
    let told = async || stand.every_event(&office).await;
    until("it is told", async || {
        stand.passes(8).await;
        told().await == ["worker_started", "worker_idle"]
    })
    .await;
    // The stand-in's coordinator is in a turn that does not end, so its daemon holds the line back.
    // The event is stored first, and marked only once a later look has typed its line.
    until("a pointer is made", async || {
        let id = office.coordinator.clone();
        let all = read(stand.dir(), move |db| {
            let store = SqlMessageStore::new(db, TenantId::default());
            store.list(&id).unwrap()
        })
        .await;
        all.iter().any(|(m, s)| {
            m.message.event_type.as_deref() == Some("worker_idle") && s.pointer_pending
        })
    })
    .await;
    let worker = stand.task(&office, &task).await["worker"].clone();
    let idle = json!({"state": "idle", "parked": false, "interrupted": false,
                      "interrupted_at": null});
    assert_eq!(worker, idle);
    stand.goes_away(&row).await;
    stand.listener.revive(row.instance.as_ref().unwrap()).await;
    stand
        .worker_when("it is back", |w| w.unlinked_since.is_none())
        .await;
    stand.passes(40).await;
    let worker = stand.task(&office, &task).await["worker"].clone();
    assert_eq!(worker["interrupted"], false);
    assert!(!told().await.contains(&"worker_interrupted".to_owned()));
}

/// #2995 FR-038: a coordinator whose own restart cuts it off between a pointer and its `read_inbox`
/// is typed one more, with no new message.
#[tokio::test(flavor = "multi_thread")]
async fn a_coordinator_that_is_back_is_told_again_of_what_it_did_not_read() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.at_work(&office).await;
    let area = coordinator_area(&stand, &office);
    crate::ws_stateless_restart::leave_conversation(&area, office.session.parse().unwrap());
    let (daemon, session) = (row.instance.as_ref().unwrap(), stand.session(&row).await);
    let ask = json!({"subject": "Which port?", "request_id": "q1"});
    stand
        .call_from(daemon, &session, "ask_coordinator", ask)
        .await
        .unwrap();
    // Its turn does not end, so its daemon holds the pointer back, and loses it with its process.
    let before = pointers(&stand, &office);
    stand.listener.kill(&office.daemon);
    stand.goes_offline(&office.daemon).await;
    let unlinked = async || stand.runtime(&office.coordinator).await.unlinked_since;
    until("the absence is seen", async || unlinked().await.is_some()).await;
    // The watch of the capacity looks every two seconds.
    tokio::time::sleep(Duration::from_secs(5)).await;
    stand.listener.revive(&office.daemon).await;
    until("it is back", async || unlinked().await.is_none()).await;
    until("it is woken again", async || {
        pointers(&stand, &office) > before
    })
    .await;
    assert_eq!(
        stand.runtime(&office.coordinator).await.session.as_deref(),
        Some(office.session.as_str())
    );
}

/// The state area of `office`'s coordinator.
fn coordinator_area(stand: &Stand, office: &Office) -> PathBuf {
    let home = stand.listener.home(&office.daemon).unwrap();
    home.join("data/coordinator-areas")
        .join(&office.coordinator)
        .join(".claude/worktrees/state")
}

/// How many pointers were typed into the coordinator's session.
fn pointers(stand: &Stand, office: &Office) -> usize {
    let lines = crate::structured::stdin_lines(&coordinator_area(stand, office));
    let pointer = |line: &&String| line.contains("call `read_inbox`");
    lines.iter().filter(pointer).count()
}

/// The coordinator's pod is lost and replaced: the new session, and what it is told first.
async fn replaced(stand: &Stand, office: &Office) -> (Office, String) {
    stand.listener.kill(&office.daemon);
    stand.goes_offline(&office.daemon).await;
    let runtime = async || stand.runtime(&office.coordinator).await;
    until("the loss is seen", async || {
        runtime().await.unlinked_since.is_some()
    })
    .await;
    stand.settle().await;
    stand.leaps(181).await;
    until("it is replaced", async || {
        let row = runtime().await;
        row.state == PodState::Running && row.instance.as_ref() != Some(&office.daemon)
    })
    .await;
    let anew = stand.office(&office.coordinator).await;
    let area = stand.listener.home(&anew.daemon).unwrap();
    let area = area
        .join("data/coordinator-areas")
        .join(&office.coordinator)
        .join(".claude/worktrees/state");
    let briefed = || crate::structured::stdin_lines(&area).join("\n");
    until("it is briefed", async || {
        briefed().contains("previous session was lost")
    })
    .await;
    let text = briefed();
    (anew, text)
}

/// #2995 FR-037: a coordinator whose new session starts after its worker was cut off is told so in the
/// briefing, whatever became of the event.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_session_is_briefed_on_the_worker_that_was_cut_off() {
    let (stand, office) = Stand::with_clean_office(Turns::Hang).await;
    let task = stand.enqueue(&office, "one").await;
    let start = json!({"task": task});
    stand.call(&office, "start_task", start).await.unwrap();
    let row = stand.worker_when("it has its brief", |w| w.briefed).await;
    until("it is in its turn", async || stand.in_turn(&row)).await;
    let session = stand.session(&row).await.parse().unwrap();
    crate::ws_stateless_restart::leave_conversation(&stand.worktree(&row), session);
    stand.goes_away(&row).await;
    stand.listener.revive(row.instance.as_ref().unwrap()).await;
    until("it is marked", async || {
        stand.task(&office, &task).await["worker"]["interrupted"] == true
    })
    .await;
    let (_, text) = replaced(&stand, &office).await;
    let line = format!(
        "in worktree {}, attempt 1: a restart cut off its last turn; send it on with send_session_input",
        row.worktree
    );
    assert!(text.contains(&line), "{text}");
}

/// US5.3, FR-025: the loss of the coordinator's pod touches no worker; the briefing of the new
/// session lists it as running, and what it reports reaches that session.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_coordinator_is_briefed_on_the_workers_that_go_on() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.at_work(&office).await;
    let before = stand.unit(&row).await;
    let (pods, starts) = (
        stand.pods_of_workers(&office),
        crate::structured::starts(&stand.worktree(&row)),
    );
    let (anew, text) = replaced(&stand, &office).await;
    let running = text.split_once("These units are running").expect(&text).1;
    let line = format!("in worktree {}, attempt 1", row.worktree);
    assert!(running.contains(&line), "{text}");
    assert!(!text.contains("now stopped"), "{text}");
    assert!(!text.contains("prov-"), "{text}");

    assert_eq!(stand.unit(&row).await, before);
    assert_eq!(stand.workers().await[0].state, WorkerState::Running);
    assert_eq!(stand.pods_of_workers(&anew), pods);
    assert_eq!(crate::structured::starts(&stand.worktree(&row)), starts);
    let ask = json!({"subject": "Which port?", "request_id": "q1"});
    let (daemon, session) = (row.instance.as_ref().unwrap(), before.session_id.unwrap());
    let asked = stand.call_from(daemon, &session, "ask_coordinator", ask);
    asked.await.unwrap();
    let inbox = stand.call(&anew, "read_inbox", json!({})).await.unwrap();
    assert!(inbox.to_string().contains("Which port?"), "{inbox}");
}
