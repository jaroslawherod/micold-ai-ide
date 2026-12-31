//! Room for workers' pods and what coordinators are told about it (#2915 US3).

use super::*;

impl Stand {
    /// The runtime row of `coordinator`.
    pub(super) async fn runtime(&self, coordinator: &str) -> RuntimeRow {
        let id = coordinator.to_owned();
        read(self.dir(), move |db| {
            let store = SqlCoordinatorRuntimeStore::new(db, TenantId::default());
            store.get(&id).unwrap().unwrap()
        })
        .await
    }

    /// The template gets places for `max` pods.
    pub(super) fn places(&self, max: u32) {
        self.templates.put(TEMPLATE, template(max));
    }

    /// The pod of `coordinator` is lost while the cluster plays `play` with a new one, and the one
    /// that replaces it is made.
    async fn lose(&self, office: &Office, play: Play) {
        self.listener.play(play);
        self.listener.kill(&office.daemon);
        // What it sent before it died may be read only after the clock went on.
        self.goes_offline(&office.daemon).await;
        until("the loss is seen", async || {
            let row = self.runtime(&office.coordinator).await;
            row.unlinked_since.is_some()
        })
        .await;
        self.settle().await;
        self.leaps(181).await;
        until("it is being replaced", async || {
            let row = self.runtime(&office.coordinator).await;
            row.state == PodState::Recovering && row.unlinked_since.is_none()
        })
        .await;
    }

    /// `seconds` go by at once, and the pods that are up are linked again after it: no coordinator
    /// but one whose pod is dead is unlinked for longer than one leap.
    pub(super) async fn leaps(&self, seconds: u64) {
        self.later(seconds);
        self.settle().await;
    }

    /// Wait until every pod that is up is linked. A leap makes its daemon silent, and it is asked
    /// again only once the clock goes on.
    pub(super) async fn settle(&self) {
        until("the pods that are up are linked", async || {
            // The link is looked at every second.
            for _ in 0..100 {
                if self.settled().await {
                    return true;
                }
                tokio::time::sleep(LOOK).await;
            }
            self.later(3);
            false
        })
        .await;
    }

    /// Whether every pod that is up answered just now, and its coordinator is not seen unlinked.
    async fn settled(&self) -> bool {
        let up = self.listener.up();
        let daemons = self.api.orchestrator.daemons().await;
        let heard = |id: &String| {
            daemons.iter().any(|d| {
                d["id"] == *id
                    && d["health"] == "online"
                    && d["last_seen"].as_i64().unwrap() >= self.now() - 2
            })
        };
        if !up.iter().all(heard) {
            return false;
        }
        let rows = read(self.dir(), |db| {
            let store = SqlCoordinatorRuntimeStore::new(db, TenantId::default());
            store.dedicated_live().unwrap()
        })
        .await;
        let mut unlinked = rows.iter().filter(|row| row.unlinked_since.is_some());
        !unlinked.any(|row| row.instance.as_ref().is_some_and(|id| up.contains(id)))
    }
}

/// US3.5, US3.6: a coordinator that is created while every place is taken waits, however long, with
/// that cause and no attempt; the next place is its, before any worker's.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_coordinator_waits_for_a_place_and_goes_before_the_workers() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    stand.places(2);
    let row = stand.worker(&office, "feat/one").await;
    let mut ws = stand.api.client().await;
    let second = create(&mut ws, 1, "second", &[A]).await;
    let waits = runtime_when(&mut ws, &second, |v| !v["cause"].is_null()).await;
    assert_eq!(waits["state"], "starting", "{waits}");
    assert_eq!(waits["cause"], "coordinator.pod.no_place");
    stand.passes(600).await;
    let waiting = stand.runtime(&second).await;
    assert_eq!(waiting.state, PodState::Starting);
    assert_eq!((waiting.attempts, waiting.instance), (0, None));

    // The worker's daemon too: one that is offline cannot be checked, so it would be kept.
    until("both daemons are online", async || {
        online(&stand, &office.daemon).await && online(&stand, row.instance.as_ref().unwrap()).await
    })
    .await;
    stand.places(1);
    let task = stand.enqueue(&office, "two").await;
    let start = json!({"task": task});
    let full = stand
        .call(&office, "start_task", start.clone())
        .await
        .unwrap_err();
    assert_eq!(full.code, "no_capacity");
    assert!(full.message.contains("all 1 places"), "{full:?}");
    stand.places(2);
    stand.close(&office, &row).await;
    runtime_when(&mut ws, &second, |v| v["state"] == "running").await;
    let full = stand.call(&office, "start_task", start).await.unwrap_err();
    assert!(full.message.contains("all 2 places"), "{full:?}");
    assert_eq!(stand.listener.instances.all().len(), 2);
}

/// US3.7, FR-015: a coordinator whose pod has to be replaced while no node has room stays
/// `recovering` with the cluster's words, and no worker is started meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn a_replaced_coordinator_without_a_node_waits_and_holds_the_workers_back() {
    let (stand, office) = Stand::with_office().await;
    let mut ws = stand.api.client().await;
    let second = create(&mut ws, 1, "second", &[A]).await;
    runtime_when(&mut ws, &second, |v| v["state"] == "running").await;
    let lost = stand.office(&second).await;
    let no_node = DaemonInstanceStatus {
        message: Some("0/3 nodes: insufficient cpu".into()),
        ..waits(Reason::Unschedulable)
    };
    stand.lose(&lost, Play::Refuse(no_node.into())).await;
    let told = runtime_when(&mut ws, &second, |v| {
        v["cause"] == "coordinator.pod.unschedulable"
    })
    .await;
    assert_eq!(told["state"], "recovering", "{told}");
    assert!(told["cause_detail"].as_str().unwrap().contains("cpu"));
    for _ in 0..4 {
        stand.leaps(150).await;
    }
    let waiting = stand.runtime(&second).await;
    assert_eq!(waiting.state, PodState::Recovering);
    assert_eq!(waiting.attempts, 1, "the loss alone");

    let task = stand.enqueue(&office, "one").await;
    let start = json!({"task": task});
    let held = stand
        .call(&office, "start_task", start.clone())
        .await
        .unwrap_err();
    assert_eq!(held.code, "no_capacity");
    assert!(
        held.message.contains("a coordinator is waiting"),
        "{held:?}"
    );
    assert!(!held.message.contains("second") && !held.message.contains(&second));
    assert!(stand.workers().await.is_empty());

    stand.listener.play(Play::Run);
    runtime_when(&mut ws, &second, |v| v["state"] == "running").await;
    stand.call(&office, "start_task", start).await.unwrap();
}

/// FR-015: the user removes a coordinator that waits, for a place or for the cluster's room.
#[tokio::test(flavor = "multi_thread")]
async fn a_waiting_coordinator_can_be_removed() {
    let (stand, _office) = Stand::with_office().await;
    let mut ws = stand.api.client().await;
    let quota = waits(Reason::QuotaExceeded);
    stand.listener.play(Play::Refuse(quota.into()));
    for (id, places, cause) in [(1, 1, "no_place"), (2, 4, "quota_exceeded")] {
        stand.places(places);
        let waiting = create(&mut ws, id, cause, &[A]).await;
        let key = format!("coordinator.pod.{cause}");
        runtime_when(&mut ws, &waiting, |v| v["cause"] == json!(key)).await;
        let ask = json!({"id":9,"type":"remove_coordinator","coordinator":waiting,
                         "accept_loss":[]});
        let removed = ws.ask(ask).await;
        assert_eq!(removed["type"], "coordinator_runtime", "{removed}");
        until("its pod is gone", async || {
            stand.listener.instances.all().len() == 1
        })
        .await;
        assert_eq!(stand.runtime(&waiting).await.state, PodState::Removed);
    }
}

/// The event that says what can be started.
const FREE: &str = "capacity_free";

impl Stand {
    /// The bodies of the events of type `kind` of `office`'s coordinator, oldest first.
    async fn events(&self, office: &Office, kind: &'static str) -> Vec<Value> {
        let id = office.coordinator.clone();
        let all = read(self.dir(), move |db| {
            let store = SqlMessageStore::new(db, TenantId::default());
            store.list(&id).unwrap()
        })
        .await;
        all.into_iter()
            .filter(|(m, _)| m.message.event_type.as_deref() == Some(kind))
            .map(|(m, _)| serde_json::from_str(&m.message.body).unwrap())
            .collect()
    }

    /// Project [`A`] starts its queued tasks by itself (#2910).
    async fn starts_by_itself(&self) {
        let mut ws = self.api.client().await;
        let rules = json!({"rules": {"auto_start": true}});
        let saved = ws
            .ask(json!({"id":1,"type":"update_project","project":A,"patch":{"kanban":rules}}))
            .await;
        assert_eq!(saved["type"], "project_registry", "{saved}");
    }

    /// The tasks that auto-start started, oldest first.
    async fn auto_started(&self, office: &Office) -> Vec<Value> {
        let all = self.events(office, "auto_started").await;
        all.into_iter().map(|body| body["task"].clone()).collect()
    }

    /// The tasks that each `capacity_free` of `office`'s coordinator names, oldest first.
    pub(super) async fn announced(&self, office: &Office) -> Vec<Vec<String>> {
        let all = self.events(office, FREE).await;
        all.into_iter()
            .map(|body| {
                let tasks = body["tasks"].as_array().unwrap().clone();
                tasks
                    .iter()
                    .map(|t| t["id"].as_str().unwrap().to_owned())
                    .collect()
            })
            .collect()
    }

    /// `office`'s coordinator was told `count` times by now, the last time of `tasks`.
    pub(super) async fn told_of(&self, office: &Office, count: usize, tasks: &[&String]) {
        // Past the pause between two looks: the last one may have come before the tasks.
        self.passes(10).await;
        until("the coordinator is told", async || {
            self.announced(office).await.len() >= count
        })
        .await;
        let told = self.announced(office).await;
        assert_eq!(told.len(), count, "{told:?}");
        let last: Vec<&String> = told.last().unwrap().iter().collect();
        assert_eq!(last, tasks);
        self.all_read().await;
    }

    /// How often the coordinator of `office` is told to read its inbox. Its turns end from now on:
    /// what is typed in one that does not is held back.
    pub(super) fn typed_to(&self, office: &Office) -> impl Fn() -> usize {
        let areas = self.listener.home(&office.daemon).unwrap();
        let areas = areas.join("data/coordinator-areas");
        let area = areas
            .join(&office.coordinator)
            .join(".claude/worktrees/state");
        let turn = crate::structured::fixture("text-turn.jsonl");
        crate::structured::stream_script(&area, &format!("on-message {}\n", turn.display()));
        move || {
            let lines = crate::structured::stdin_lines(&area);
            lines.iter().filter(|l| l.contains("read_inbox")).count()
        }
    }

    /// What waits for the coordinator of `office` is due while its daemon is away. The daemon links
    /// again, and only then is the coordinator told to read its inbox.
    async fn typed_when_it_links(&self, office: &Office) {
        let typed = self.typed_to(office);
        let before = typed();
        self.sql(A_MINUTE_AGO).await;
        // Longer than two looks at the coordinators.
        tokio::time::sleep(Duration::from_millis(2_500)).await;
        assert_eq!(typed(), before);
        self.listener.revive(&office.daemon).await;
        until("the message is typed", async || typed() > before).await;
    }

    /// Every message is read, so that none holds back the next.
    pub(super) async fn all_read(&self) {
        self.sql("UPDATE message_state SET acked_at = 1 WHERE acked_at IS NULL")
            .await;
    }

    /// The clock goes on by `minutes`, and a look follows with the coordinators online.
    async fn rests(&self, offices: &[&Office], minutes: u64) {
        // One that is seen unlinked as the clock leaps is unlinked for too long, and replaced.
        self.settle().await;
        self.later(minutes * 60);
        // The capacity watch ticks every 2 s.
        tokio::time::sleep(Duration::from_millis(2_500)).await;
        until("the coordinators are online", async || {
            for office in offices {
                if !online(self, &office.daemon).await {
                    return false;
                }
            }
            true
        })
        .await;
    }

    /// Another coordinator that runs in its own pod.
    pub(super) async fn second_office(&self) -> Office {
        let mut ws = self.api.client().await;
        let id = create(&mut ws, 1, "second", &[A]).await;
        runtime_when(&mut ws, &id, |v| v["state"] == "running").await;
        let office = self.office(&id).await;
        self.listener.play_for(&office.daemon, Play::Run);
        office
    }

    async fn start_task(&self, office: &Office, task: &str) -> Result<Value, CoordinatorCallError> {
        self.call(office, "start_task", json!({"task": task})).await
    }

    /// The end of `office`'s newest start, once `count` starts ended.
    async fn ended(&self, office: &Office, count: usize) -> (String, Value) {
        until("the start ended", async || {
            self.told(office).await.len() >= count && self.workers().await.is_empty()
        })
        .await;
        let told = self.told(office).await;
        assert_eq!(told.len(), count, "{told:?}");
        told.into_iter().last().unwrap()
    }

    /// Until when nothing is announced.
    pub(super) async fn quiet_until(&self) -> Option<i64> {
        read(self.dir(), |db| {
            let store = SqlWorkerPodStore::new(db, TenantId::default());
            store.quiet_until().unwrap()
        })
        .await
    }

    pub(super) fn now(&self) -> i64 {
        use micold_orchestrator::platform::runtime::Clock as _;
        i64::try_from(self.api.orchestrator.clock.wall_secs()).unwrap()
    }
}

/// How long a start waits for room in the cluster here.
pub(super) const ENROL: Duration = Duration::from_secs(4);

pub(super) fn no_node() -> Play {
    Play::Refuse(waits(Reason::Unschedulable).into())
}

/// US3.1, FR-012: without a free place a start is refused and nothing is made; `start_capacity`
/// shows the places, and says so of a coordinator that goes first and of a cluster that it cannot read.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_without_a_place_is_refused_and_the_places_are_shown() {
    let (stand, office) = Stand::with_office().await;
    let task = stand.enqueue(&office, "one").await;
    let capacity = async || {
        let args = json!({"project": A});
        stand.call(&office, "start_capacity", args).await.unwrap()
    };
    let free = capacity().await;
    assert_eq!(
        (&free["admit"], &free["reason"]),
        (&json!(true), &Value::Null),
        "{free}"
    );
    assert_eq!(free["places"], json!({"limit": 4, "taken": 1}));
    assert!(free.get("hold").is_none());

    stand.places(1);
    let refused = stand.start_task(&office, &task).await.unwrap_err();
    assert_eq!(refused.code, "no_capacity");
    assert!(refused.message.contains("all 1 places"), "{refused:?}");
    assert!(refused.message.contains("you are told"), "{refused:?}");
    assert_eq!(stand.task(&office, &task).await["phase"], "todo");
    assert!(stand.workers().await.is_empty());
    let full = capacity().await;
    assert_eq!(
        (&full["admit"], &full["reason"]),
        (&json!(false), &json!("no_capacity"))
    );
    assert_eq!(full["places"], json!({"limit": 1, "taken": 1}));

    let mut ws = stand.api.client().await;
    let second = create(&mut ws, 1, "second", &[A]).await;
    runtime_when(&mut ws, &second, |v| !v["cause"].is_null()).await;
    let held = capacity().await;
    assert_eq!(held["hold"], "a coordinator is waiting for room", "{held}");

    stand.listener.instances.set_down(true);
    let unread = capacity().await;
    assert_eq!(unread["reason"], "no_capacity", "{unread}");
    assert!(unread.get("places").is_none(), "{unread}");
    let refused = stand.start_task(&office, &task).await.unwrap_err();
    assert_eq!(refused.code, "no_capacity");
    assert!(refused.message.contains("could not be read"), "{refused:?}");
}

/// US3.4: of two starts at the same moment on one free place one is taken.
#[tokio::test(flavor = "multi_thread")]
async fn two_starts_at_once_take_one_place() {
    let (stand, office) = Stand::with_office().await;
    let other = stand.second_office().await;
    stand.places(3);
    let (one, two) = (
        stand.enqueue(&office, "one").await,
        stand.enqueue(&other, "two").await,
    );
    let (a, b) = tokio::join!(
        stand.start_task(&office, &one),
        stand.start_task(&other, &two)
    );
    assert!(a.is_ok() != b.is_ok(), "{a:?} {b:?}");
    let refused = a.err().or(b.err()).unwrap();
    assert_eq!(refused.code, "no_capacity");
    stand.worker_when("one runs", |w| w.briefed).await;
    assert_eq!(stand.listener.instances.all().len(), 3);
}

/// US3.3, FR-013, FR-014: a cluster without room ends the start with no failed attempt; the item is
/// back at its place, and nothing is announced for 5 minutes, then 10.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_without_room_in_the_cluster_goes_back_and_is_announced_after_a_quiet_time() {
    let (stand, office) = Stand::start_with(ENROL).await.furnished().await;
    let other = stand.second_office().await;
    // No place while they are queued, so that no look comes between two of them.
    stand.places(1);
    let (first, second) = (
        stand.enqueue(&office, "one").await,
        stand.enqueue(&office, "two").await,
    );
    let known = stand.enqueue(&other, "known").await;
    stand.places(4);
    stand.told_of(&office, 1, &[&first, &second]).await;
    stand.told_of(&other, 1, &[&known]).await;

    stand.listener.play(no_node());
    let creates = stand.listener.instances.creates();
    stand.start_task(&office, &first).await.unwrap();
    let waits = |w: &WorkerRecord| w.cause.as_deref() == Some("worker.pod.no_node");
    let row = stand.worker_when("it waits for a node", waits).await;
    assert_eq!((row.state, row.attempts), (WorkerState::Starting, 0));
    let (event, body) = stand.ended(&office, 1).await;
    assert_eq!(event, "worker_no_room");
    assert_eq!(body["task"], json!(first));
    assert!(
        body["cause"].as_str().unwrap().contains("no node"),
        "{body}"
    );
    assert_eq!(stand.listener.instances.creates() - creates, 1, "one pod");
    let item = stand.task(&office, &first).await;
    assert_eq!(item["phase"], "todo");
    let mut ws = stand.api.client().await;
    let queue = ws
        .ask(json!({"id":1,"type":"list_queue","coordinator":office.coordinator}))
        .await;
    let shown = queue["tasks"].as_array().unwrap();
    let shown = shown.iter().find(|t| t["id"] == json!(first)).unwrap();
    assert_eq!(
        shown["start_cause"],
        json!({"no_room": true, "cause": "worker.pod.no_node"})
    );
    assert!(item["position"].as_u64() < stand.task(&office, &second).await["position"].as_u64());
    assert_eq!(stand.quiet_until().await, Some(stand.now() + 300));

    let new = stand.enqueue(&other, "new").await;
    let both = [&office, &other];
    stand.rests(&both, 4).await;
    assert_eq!(stand.announced(&office).await.len(), 1, "quiet");
    assert_eq!(stand.announced(&other).await.len(), 1, "for the others too");
    stand.rests(&both, 2).await;
    stand.told_of(&office, 2, &[&first, &second]).await;
    stand.told_of(&other, 2, &[&known, &new]).await;
    stand.rests(&both, 60).await;
    assert_eq!(stand.announced(&office).await.len(), 2, "once");

    stand.start_task(&office, &first).await.unwrap();
    stand.ended(&office, 2).await;
    assert_eq!(stand.quiet_until().await, Some(stand.now() + 600));
    stand.rests(&both, 9).await;
    assert_eq!(stand.announced(&office).await.len(), 2);
    stand.rests(&both, 2).await;
    stand.told_of(&office, 3, &[&first, &second]).await;
    assert_eq!(
        stand.announced(&other).await.len(),
        2,
        "it knows both already"
    );
}

/// FR-014, research R7: the pod of a worker that has run is news, so its release ends the quiet
/// time; one that is placed only makes the next quiet time short again.
#[tokio::test(flavor = "multi_thread")]
async fn a_released_worker_ends_the_quiet_time() {
    let (stand, office) = Stand::start_with(ENROL).await.furnished().await;
    let running = stand.worker(&office, "feat/one").await;
    let task = stand.enqueue(&office, "two").await;
    stand.told_of(&office, 1, &[&task]).await;
    let daemon = running.instance.clone().unwrap();
    stand.listener.play_for(&daemon, Play::Run);
    stand.listener.play(no_node());
    stand.start_task(&office, &task).await.unwrap();
    until("the start ended", async || {
        let told = stand.told(&office).await;
        told.iter().any(|(event, _)| event == "worker_no_room")
    })
    .await;
    assert!(stand.quiet_until().await.is_some());
    stand.all_read().await;
    let args = json!({"project": A, "worktree": "feat/one", "ref": running.unit});
    stand.call(&office, "delete_worktree", args).await.unwrap();
    let discarded = async || stand.workers().await.is_empty();
    if !discarded().await {
        // What the stand-in left in the worktree is nobody's work.
        stand
            .sql("UPDATE worker_pods SET state = 'releasing', confirmed_by = 'ada'")
            .await;
        until("its pod is gone", discarded).await;
    }
    assert_eq!(stand.quiet_until().await, None);
    stand.rests(&[&office], 1).await;
    stand.told_of(&office, 2, &[&task]).await;
}

/// FR-015: an attempt that failed while a coordinator waits is not followed by another: the start
/// ends without room and without a quiet time, and the coordinator gets the place.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_makes_no_further_attempt_while_a_coordinator_waits() {
    let (stand, office) = Stand::with_office().await;
    stand.places(2);
    let task = stand.enqueue(&office, "one").await;
    stand.listener.play(Play::HoldBack);
    let creates = stand.listener.instances.creates();
    stand.start_task(&office, &task).await.unwrap();
    let made = |w: &WorkerRecord| w.instance.is_some() && w.step.is_some();
    let row = stand.worker_when("its pod is made", made).await;
    let mut ws = stand.api.client().await;
    let second = create(&mut ws, 1, "second", &[A]).await;
    runtime_when(&mut ws, &second, |v| !v["cause"].is_null()).await;
    let failed = DaemonInstanceStatus::new(Phase::Failed).with_reason(Reason::StorageFailed);
    stand
        .listener
        .play_for(&row.instance.unwrap(), Play::Refuse(failed.into()));
    stand.listener.play(Play::Run);
    let (event, body) = stand.ended(&office, 1).await;
    assert_eq!(event, "worker_no_room", "{body}");
    assert!(
        body["cause"].as_str().unwrap().contains("a coordinator"),
        "{body}"
    );
    assert_eq!(stand.quiet_until().await, None);
    runtime_when(&mut ws, &second, |v| v["state"] == "running").await;
    assert_eq!(stand.listener.instances.creates() - creates, 2);

    // US3.8: the place that is free now is told of once.
    stand.all_read().await;
    let before = stand.announced(&office).await.len();
    stand.places(3);
    stand.rests(&[&office], 1).await;
    stand.told_of(&office, before + 1, &[&task]).await;
}

/// US4.3, FR-014: a task whose start failed is not announced, however long; the place that its last
/// pod gave back is news for another coordinator's. Started again and refused, it is told again.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_task_is_announced_only_after_it_was_started_again() {
    let (stand, office) = Stand::with_office().await;
    let other = stand.second_office().await;
    stand.places(3);
    let (task, waits) = (
        stand.enqueue(&office, "one").await,
        stand.enqueue(&other, "two").await,
    );
    stand.told_of(&office, 1, &[&task]).await;
    stand.told_of(&other, 1, &[&waits]).await;
    let objects = stand.listener.remotes.path().join("acme/a.git/objects");
    let away = stand.listener.remotes.path().join("away");
    std::fs::rename(&objects, &away).unwrap();
    std::fs::create_dir(&objects).unwrap();
    stand.start_task(&office, &task).await.unwrap();
    let refused = stand.start_task(&other, &waits).await.unwrap_err();
    assert_eq!(refused.code, "no_capacity");
    let (event, body) = stand.ended(&office, 1).await;
    assert_eq!(
        (event.as_str(), &body["attempts"]),
        ("worker_start_failed", &json!(3))
    );
    stand.all_read().await;
    let both = [&office, &other];
    stand.rests(&both, 1).await;
    stand.told_of(&other, 2, &[&waits]).await;
    for _ in 0..3 {
        stand.rests(&both, 40).await;
    }
    assert_eq!(stand.announced(&office).await.len(), 1, "it failed");
    assert_eq!(stand.announced(&other).await.len(), 2, "once");

    stand.places(2);
    let refused = stand.start_task(&office, &task).await.unwrap_err();
    assert_eq!(refused.code, "no_capacity");
    stand.rests(&both, 1).await;
    assert_eq!(stand.announced(&office).await.len(), 1, "there is no room");
    stand.places(3);
    stand.rests(&both, 1).await;
    stand.told_of(&office, 2, &[&task]).await;
}

/// Research R7: a limit that was raised while the orchestrator was down is told once by the next one,
/// and what was told before a restart is not told again.
#[tokio::test(flavor = "multi_thread")]
async fn room_that_came_while_the_orchestrator_was_down_is_announced_once() {
    let (stand, office) = Stand::with_office().await;
    stand.places(1);
    let task = stand.enqueue(&office, "one").await;
    let refused = stand.start_task(&office, &task).await.unwrap_err();
    assert_eq!(refused.code, "no_capacity");
    stand.rests(&[&office], 1).await;
    assert!(stand.announced(&office).await.is_empty());
    let templates = Arc::clone(&stand.templates);
    templates.put(TEMPLATE, template(2));
    let stand = stand.restart().await;
    stand.told_of(&office, 1, &[&task]).await;
    let stand = stand.restart().await;
    stand.rests(&[&office], 1).await;
    assert_eq!(stand.announced(&office).await.len(), 1);
}

/// Review A F2, FR-014: a look that runs while the coordinator's daemon is not linked stores the
/// message, and it is typed once the daemon is there.
#[tokio::test(flavor = "multi_thread")]
async fn room_announced_before_the_daemon_links_is_typed_when_it_does() {
    let (stand, office) = Stand::with_office().await;
    stand.places(1);
    let task = stand.enqueue(&office, "one").await;
    stand.rests(&[&office], 1).await;
    assert!(stand.announced(&office).await.is_empty());
    stand.listener.kill(&office.daemon);
    stand.goes_offline(&office.daemon).await;
    // The room comes after the restart: a look of the stopped orchestrator may still be finishing,
    // and what it announces it parks in memory, which goes with it.
    let stand = stand.restart().await;
    stand.places(2);
    // Past the pause between two looks: the first one may have come before the room.
    stand.later(10);
    until("the look told it", async || {
        stand.announced(&office).await == [[task.clone()]]
    })
    .await;
    stand.typed_when_it_links(&office).await;
}

/// #2977: the prompt that waits for a daemon is not only in the memory of one orchestrator. One that
/// was stored before a restart is typed by the next, once the daemon is there.
#[tokio::test(flavor = "multi_thread")]
async fn a_prompt_that_waited_when_the_orchestrator_stopped_is_typed_after_the_restart() {
    let (stand, office) = Stand::with_office().await;
    stand.places(1);
    let task = stand.enqueue(&office, "one").await;
    stand.rests(&[&office], 1).await;
    stand.listener.kill(&office.daemon);
    stand.goes_offline(&office.daemon).await;
    stand.places(2);
    // Past the pause between two looks. Nobody reads it: `told_of` would mark it read.
    stand.later(10);
    until("the look told it", async || {
        stand.announced(&office).await == [[task.clone()]]
    })
    .await;
    let stand = stand.restart().await;
    stand.typed_when_it_links(&office).await;
}

/// #2977: also a coordinator with no item and no worker left, here after a `create_worktree` of its
/// own that failed, is told after the restart.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_start_that_left_nothing_is_typed_after_a_restart() {
    let (stand, office) = Stand::with_office().await;
    let failed = DaemonInstanceStatus::new(Phase::Failed).with_reason(Reason::StorageFailed);
    stand.listener.play(Play::Refuse(failed.into()));
    let args = json!({"project": A, "branch": "x"});
    stand.call(&office, "create_worktree", args).await.unwrap();
    stand.listener.kill(&office.daemon);
    stand.goes_offline(&office.daemon).await;
    until("the start failed", async || {
        !stand.told(&office).await.is_empty() && stand.workers().await.is_empty()
    })
    .await;
    assert_eq!(stand.told(&office).await[0].0, "worker_start_failed");
    let stand = stand.restart().await;
    stand.typed_when_it_links(&office).await;
}

/// Review A F3, FR-033: a cluster that does not answer is one that cannot be read. The start is
/// answered in time, gives its task back, and holds up no other.
#[tokio::test(flavor = "multi_thread")]
async fn a_cluster_that_does_not_answer_holds_up_no_start() {
    let (stand, office) = Stand::with_office().await;
    let task = stand.enqueue(&office, "one").await;
    stand.listener.instances.set_silent(true);
    let asked = tokio::time::timeout(Duration::from_secs(9), stand.start_task(&office, &task));
    let refused = asked.await.expect("answered in time").unwrap_err();
    assert_eq!(refused.code, "no_capacity", "{refused:?}");
    assert!(refused.message.contains("could not be read"), "{refused:?}");
    assert_eq!(stand.task(&office, &task).await["phase"], "todo");
    stand.listener.instances.set_silent(false);
    stand.start_task(&office, &task).await.unwrap();
}

/// Review A F6: the undo of a claim whose start got no place is tried again until it is stored.
#[tokio::test(flavor = "multi_thread")]
async fn a_claim_that_could_not_be_undone_is_undone_later() {
    let (stand, office) = Stand::with_office().await;
    let task = stand.enqueue(&office, "one").await;
    stand
        .sql(
            "CREATE TRIGGER no_undo BEFORE UPDATE ON queue_tasks \
             WHEN NEW.phase = 'todo' AND OLD.phase <> 'todo' \
             BEGIN SELECT RAISE(ABORT, 'the store is away'); END",
        )
        .await;
    stand.listener.instances.set_down(true);
    let refused = stand.start_task(&office, &task).await.unwrap_err();
    assert_eq!(refused.code, "no_capacity", "{refused:?}");
    assert_eq!(stand.task(&office, &task).await["phase"], "plan");
    stand.sql("DROP TRIGGER no_undo").await;
    until("the claim is undone", async || {
        stand.task(&office, &task).await["phase"] == "todo"
    })
    .await;
    stand.listener.instances.set_down(false);
    stand.start_task(&office, &task).await.unwrap();
}

/// Review A round 2, FR-012: the row of an earlier attempt, whose pod is not gone yet, does not
/// keep a task claimed whose next start got no place.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_without_a_place_goes_back_while_the_old_pod_is_still_there() {
    let (stand, office) = Stand::start_with(ENROL).await.furnished().await;
    let task = stand.enqueue(&office, "one").await;
    stand
        .sql(
            "CREATE TRIGGER stays BEFORE DELETE ON worker_pods \
             BEGIN SELECT RAISE(ABORT, 'the store is away'); END",
        )
        .await;
    stand.listener.play(no_node());
    stand.start_task(&office, &task).await.unwrap();
    let releasing = |w: &WorkerRecord| w.state == WorkerState::Releasing;
    stand.worker_when("the start ended", releasing).await;
    assert_eq!(stand.task(&office, &task).await["phase"], "todo");

    stand.places(1);
    let refused = stand.start_task(&office, &task).await.unwrap_err();
    assert!(refused.message.contains("all 1 places"), "{refused:?}");
    assert_eq!(stand.workers().await.len(), 1, "the old row");
    assert_eq!(stand.task(&office, &task).await["phase"], "todo");
    stand.sql("DROP TRIGGER stays").await;
    stand.nothing_left(&office).await;
}

/// Review A round 2, FR-012: the wait for another start's place takes nothing from the time that
/// the cluster has to answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_start_that_waited_for_another_still_has_time_to_read_the_places() {
    let (stand, office) = Stand::with_office().await;
    let other = stand.second_office().await;
    let (one, two) = (
        stand.enqueue(&office, "one").await,
        stand.enqueue(&other, "two").await,
    );
    stand.listener.instances.set_silent(true);
    let after = |ms| tokio::time::sleep(Duration::from_millis(ms));
    // The first gives up after 3 s; the second waits for that, and the cluster answers it later
    // than 3 s after it was asked.
    let second = async {
        after(1_500).await;
        let asked = std::time::Instant::now();
        let answer = stand.start_task(&other, &two).await;
        (answer, asked.elapsed())
    };
    let (first, (second, took), ()) =
        tokio::join!(stand.start_task(&office, &one), second, async {
            after(5_000).await;
            stand.listener.instances.set_silent(false);
        });
    assert_eq!(first.unwrap_err().code, "no_capacity");
    second.unwrap();
    assert!(took < Duration::from_secs(10), "{took:?}");
}

/// #2910 with #2915: auto-start makes a worker in a pod of its own, only when there is a place for it,
/// and no `capacity_free` names a task that it starts.
#[tokio::test(flavor = "multi_thread")]
async fn auto_start_takes_a_place_for_a_pod_and_nothing_else_is_announced() {
    let (stand, office) = Stand::with_office().await;
    stand.places(1);
    stand.starts_by_itself().await;
    let one = stand.enqueue(&office, "one").await;
    let two = stand.enqueue(&office, "two").await;
    let creates = stand.listener.instances.creates();
    for _ in 0..2 {
        stand.rests(&[&office], 1).await;
    }
    assert!(stand.workers().await.is_empty(), "no place");
    assert_eq!(stand.task(&office, &one).await["phase"], "todo");
    assert!(stand.auto_started(&office).await.is_empty());

    for (places, tasks) in [(2, vec![&one]), (3, vec![&one, &two])] {
        stand.places(places);
        stand.passes(10).await;
        until("the workers run", async || {
            let told = stand.events(&office, "worker_started").await;
            told.len() == tasks.len()
        })
        .await;
        stand.rests(&[&office], 1).await;
        assert_eq!(stand.workers().await.len(), tasks.len());
        assert_eq!(
            stand.auto_started(&office).await,
            json!(tasks).as_array().unwrap()[..]
        );
    }
    assert_eq!(stand.listener.instances.creates() - creates, 2);
    assert!(stand.announced(&office).await.is_empty());
}

/// #2910 with #2915: a start by auto-start that finds no node is made again only after the quiet
/// time, and one that fails is not made again until its coordinator moves the task.
#[tokio::test(flavor = "multi_thread")]
async fn auto_start_waits_out_the_quiet_time_and_leaves_a_failed_start_alone() {
    let (stand, office) = Stand::start_with(ENROL).await.furnished().await;
    stand.listener.play(no_node());
    stand.starts_by_itself().await;
    let task = stand.enqueue(&office, "one").await;
    stand.passes(10).await;
    assert_eq!(stand.ended(&office, 1).await.0, "worker_no_room");
    let creates = stand.listener.instances.creates();
    stand.rests(&[&office], 4).await;
    assert_eq!(stand.listener.instances.creates(), creates, "quiet");

    let failed = DaemonInstanceStatus::new(Phase::Failed).with_reason(Reason::StorageFailed);
    stand.listener.play(Play::Refuse(failed.into()));
    stand.rests(&[&office], 2).await;
    stand.passes(10).await;
    assert_eq!(stand.ended(&office, 2).await.0, "worker_start_failed");
    let creates = stand.listener.instances.creates();
    for _ in 0..2 {
        stand.rests(&[&office], 1).await;
    }
    assert_eq!(stand.listener.instances.creates(), creates, "it failed");
    assert_eq!(stand.task(&office, &task).await["phase"], "todo");
    assert!(stand.events(&office, "auto_start_failed").await.is_empty());
    assert!(stand.announced(&office).await.is_empty());

    stand.listener.play(Play::Run);
    let moved = json!({"task": task, "position": 0});
    stand.call(&office, "reorder_task", moved).await.unwrap();
    stand.passes(10).await;
    stand.worker_when("it starts again", |w| w.briefed).await;
}

// ---- offers that no longer hold, and offers that hold nothing new (#3230) ----

/// A quiet time that does not end by itself, and its end.
const QUIET: &str = "INSERT INTO room_backoff (tenant_id, step, quiet_until) \
     SELECT tenant_id, 1, 9999999999 FROM queue_tasks LIMIT 1";
const NOT_QUIET: &str = "DELETE FROM room_backoff";

impl Stand {
    /// An office with room for one worker.
    async fn with_room() -> (Self, Office) {
        let (stand, office) = Stand::with_office().await;
        stand.places(2);
        (stand, office)
    }

    /// `count` offers were made by now, the last of `tasks`; none is read.
    pub(super) async fn offered(&self, office: &Office, count: usize, tasks: &[&String]) {
        self.passes(10).await;
        until("the offer is made", async || {
            self.announced(office).await.len() >= count
        })
        .await;
        let told = self.announced(office).await;
        assert_eq!(told.len(), count, "{told:?}");
        let last: Vec<&String> = told.last().unwrap().iter().collect();
        assert_eq!(last, tasks);
    }

    /// Which offers of `office`'s coordinator are withdrawn, oldest first.
    async fn withdrawn(&self, office: &Office) -> Vec<bool> {
        let id = office.coordinator.clone();
        let all = read(self.dir(), move |db| {
            let store = SqlMessageStore::new(db, TenantId::default());
            store.list(&id).unwrap()
        })
        .await;
        all.into_iter()
            .filter(|(m, _)| m.message.event_type.as_deref() == Some(FREE))
            .map(|(_, s)| s.withdrawn_at.is_some())
            .collect()
    }

    /// The room for a worker goes, and comes back.
    pub(super) async fn room_goes_and_comes(&self, office: &Office) {
        self.places(1);
        self.rests(&[office], 1).await;
        self.places(2);
        self.rests(&[office], 1).await;
    }
}

/// FR-017, US4.9: an offer of which nothing can be started is withdrawn, and does not hold back the
/// next one.
#[tokio::test(flavor = "multi_thread")]
async fn an_offer_without_room_is_withdrawn_and_room_makes_a_new_one() {
    let (stand, office) = Stand::with_room().await;
    let task = stand.enqueue(&office, "one").await;
    stand.offered(&office, 1, &[&task]).await;
    stand.places(1);
    stand.rests(&[&office], 1).await;
    assert_eq!(stand.withdrawn(&office).await, [true]);
    stand.places(2);
    stand.rests(&[&office], 1).await;
    stand.offered(&office, 2, &[&task]).await;
}

/// FR-015, SC-006, US4.6 and US4.7: what was offered and left unused is not offered again, however
/// often its room goes and comes; with one more task the offer names all.
#[tokio::test(flavor = "multi_thread")]
async fn an_unused_offer_is_not_made_again_until_it_has_something_new() {
    let (stand, office) = Stand::with_room().await;
    let one = stand.enqueue(&office, "one").await;
    stand.told_of(&office, 1, &[&one]).await;
    for _ in 0..10 {
        stand.room_goes_and_comes(&office).await;
    }
    assert_eq!(stand.announced(&office).await.len(), 1);
    let two = stand.enqueue(&office, "two").await;
    stand.told_of(&office, 2, &[&one, &two]).await;
}

/// FR-017: an offer is judged in a quiet time too: with every task cancelled it is withdrawn.
#[tokio::test(flavor = "multi_thread")]
async fn an_offer_of_cancelled_tasks_is_withdrawn_in_a_quiet_time() {
    let (stand, office) = Stand::with_room().await;
    let task = stand.enqueue(&office, "one").await;
    stand.offered(&office, 1, &[&task]).await;
    stand.sql(QUIET).await;
    let args = json!({"task": task});
    stand.call(&office, "cancel_task", args).await.unwrap();
    stand.rests(&[&office], 1).await;
    assert_eq!(stand.withdrawn(&office).await, [true]);
}

/// FR-015: an acknowledgement while the room is unknown covers nothing.
#[tokio::test(flavor = "multi_thread")]
async fn an_offer_read_in_a_quiet_time_is_made_again() {
    let (stand, office) = Stand::with_room().await;
    let task = stand.enqueue(&office, "one").await;
    stand.offered(&office, 1, &[&task]).await;
    stand.sql(QUIET).await;
    stand.rests(&[&office], 1).await;
    assert_eq!(stand.withdrawn(&office).await, [false]);
    stand.all_read().await;
    stand.sql(NOT_QUIET).await;
    stand.room_goes_and_comes(&office).await;
    stand.offered(&office, 2, &[&task]).await;
}

/// Research R10: a task that was put on hold and released in a quiet time is offered again.
#[tokio::test(flavor = "multi_thread")]
async fn a_task_held_and_released_in_a_quiet_time_is_offered_again() {
    let (stand, office) = Stand::with_room().await;
    let task = stand.enqueue(&office, "one").await;
    stand.told_of(&office, 1, &[&task]).await;
    stand.sql(QUIET).await;
    let args = json!({"task": task});
    stand
        .call(&office, "hold_task", args.clone())
        .await
        .unwrap();
    stand.rests(&[&office], 1).await;
    stand.call(&office, "resume_task", args).await.unwrap();
    stand.rests(&[&office], 1).await;
    stand.sql(NOT_QUIET).await;
    stand.rests(&[&office], 1).await;
    stand.offered(&office, 2, &[&task]).await;
}

/// A transition of capacity leaves an offer alone that still holds: with pods only the look judges it.
#[tokio::test(flavor = "multi_thread")]
async fn an_offer_outlives_a_transition_of_capacity() {
    let (stand, office) = Stand::with_room().await;
    let task = stand.enqueue(&office, "one").await;
    stand.offered(&office, 1, &[&task]).await;
    stand
        .sql(
            "INSERT INTO capacity_versions (tenant_id, version) \
             SELECT tenant_id, 1 FROM queue_tasks LIMIT 1 \
             ON CONFLICT (tenant_id) DO UPDATE SET version = capacity_versions.version + 1",
        )
        .await;
    // The watch of the board ticks every 2 s.
    stand.rests(&[&office], 1).await;
    assert_eq!(stand.withdrawn(&office).await, [false]);
}

/// FR-015, US4.8: after the coordinator started a task, what is left of an offer is news again.
#[tokio::test(flavor = "multi_thread")]
async fn a_started_task_makes_the_rest_of_an_offer_news_again() {
    let (stand, office) = Stand::with_room().await;
    let one = stand.enqueue(&office, "one").await;
    stand.offered(&office, 1, &[&one]).await;
    stand.all_read().await;
    let two = stand.enqueue(&office, "two").await;
    stand.offered(&office, 2, &[&one, &two]).await;
    stand.all_read().await;
    stand.start_task(&office, &one).await.unwrap();
    // A look without room, then one with room again.
    stand.rests(&[&office], 1).await;
    stand.places(3);
    stand.rests(&[&office], 1).await;
    stand.offered(&office, 3, &[&two]).await;
}

/// FR-015, US4.8: after the coordinator was refused a start, an offer it read is made again.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_start_makes_an_offer_news_again() {
    let (stand, office) = Stand::with_room().await;
    let task = stand.enqueue(&office, "one").await;
    stand.offered(&office, 1, &[&task]).await;
    stand.all_read().await;
    stand.places(1);
    let refused = stand.start_task(&office, &task).await.unwrap_err();
    assert_eq!(refused.code, "no_capacity");
    stand.rests(&[&office], 1).await;
    stand.places(2);
    stand.rests(&[&office], 1).await;
    stand.offered(&office, 2, &[&task]).await;
}
