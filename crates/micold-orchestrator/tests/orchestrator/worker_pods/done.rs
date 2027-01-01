//! The pod of a worker whose task is done, by whatever route (#2915 FR-035).

use super::room::{no_node, ENROL};
use super::*;
use micold_orchestrator::coordination::queue_store::SqlQueueStore;

impl Stand {
    /// A tool call of the worker of `row`; a refused one panics with the task's stored row (#3332).
    pub(super) async fn worker_calls(&self, row: &WorkerRecord, tool: &str, args: Value) {
        let called = self.try_worker_call(row, tool, args).await;
        called.unwrap_or_else(|refused| panic!("{refused}"));
    }

    /// [`Self::worker_calls`], with what a refused call says instead of a panic.
    async fn try_worker_call(
        &self,
        row: &WorkerRecord,
        tool: &str,
        args: Value,
    ) -> Result<(), String> {
        let (daemon, session) = (row.instance.as_ref().unwrap(), self.session(row).await);
        let Err(refused) = self.call_from(daemon, &session, tool, args).await else {
            return Ok(());
        };
        let unit = row.unit.clone();
        let task = read(self.dir(), move |db| {
            SqlQueueStore::new(db, TenantId::default()).of_unit(&unit)
        })
        .await;
        Err(format!("{tool}: {}\nits task: {task:#?}", refused.message))
    }

    /// A worker that committed a file and reported pull request 7 of its task, with the task.
    pub(super) async fn with_pull_request(&self, office: &Office) -> (WorkerRecord, String) {
        let (row, task) = self.at_work(office).await;
        self.makes_pull_request(office, &row, &task, 7).await;
        (row, task)
    }

    /// The worker of `row` commits a file and reports pull request `number` of its `task`.
    pub(super) async fn makes_pull_request(
        &self,
        office: &Office,
        row: &WorkerRecord,
        task: &str,
        number: u64,
    ) {
        self.commits(row);
        self.reports_pull_request(office, row, task, number).await;
    }

    /// The worker of `row` commits a file and pushes it.
    pub(super) fn commits(&self, row: &WorkerRecord) {
        let at = self.worktree(row);
        std::fs::write(at.join("mine"), "").unwrap();
        git(&at, &["add", "mine"]);
        git(&at, &["commit", "-qm", "work"]);
        self.push(&at);
    }

    /// The worker of `row` reports pull request `number` of its `task`, which then waits for its checks.
    pub(super) async fn reports_pull_request(
        &self,
        office: &Office,
        row: &WorkerRecord,
        task: &str,
        number: u64,
    ) {
        let plan = json!({"plan": "do it"});
        self.worker_calls(row, "record_plan", plan).await;
        until("its plan is taken", async || {
            self.task(office, task).await["phase"] == "implement"
        })
        .await;
        self.worker_calls(row, "report_pr", json!({"number": number}))
            .await;
        until("it waits for its checks", async || {
            self.task(office, task).await["phase"] == "ci"
        })
        .await;
    }

    /// Somebody merges pull request 7 on GitHub and the runtime reads it. The new version turns away a read that
    /// began before.
    async fn merged_on_github(&self) {
        self.github_reads_fail();
        self.sql(
            "UPDATE pr_monitors SET state = 'merged', ci = 'passing', read_at = created_at + 1, \
             version = version + 1",
        )
        .await;
    }
}

/// US2.12, FR-035: the conversation of a worker whose task waits for its checks is kept, without a pod
/// (#2968); once somebody merged its pull request on GitHub, its files go too, with no call of the
/// coordinator and no new pod (FR-011).
#[tokio::test(flavor = "multi_thread")]
async fn a_merge_on_github_removes_the_files_of_a_worker_without_a_pod() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.with_pull_request(&office).await;
    let at = stand.worktree(&row);
    let waits = stand.is_away(&row).await;
    assert_eq!((waits.state, waits.over), (WorkerState::Running, None));
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Running);
    assert!(at.exists());

    stand.merged_on_github().await;
    stand.hands_off(&row).await;
    stand.nothing_left(&office).await;
    assert!(!at.exists());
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
    stand.hands_off(&row).await;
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
    stand.hands_off(&row).await;
    stand.nothing_left(&office).await;
    assert_eq!(stand.task(&office, &task).await["phase"], "done");
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Done);
}

/// Every client's row of the worker `unit`.
pub(super) async fn shown(stand: &Stand, office: &Office, unit: &str) -> Value {
    let mut ws = stand.api.client().await;
    let ask = json!({"id":1,"type":"list_children","coordinator":office.coordinator});
    let children = ws.ask(ask).await;
    let children = children["children"].as_array().unwrap();
    let of_unit = children.iter().find(|child| child["unit"] == unit);
    of_unit.unwrap_or_else(|| panic!("{children:?}"))["pod"].clone()
}

/// The answer to `kind` for the worker `unit`, with what else it `takes`.
async fn asked(stand: &Stand, kind: &str, unit: &str, takes: Value) -> Value {
    let mut ask = json!({"id": 1, "type": kind, "unit": unit});
    ask.as_object_mut()
        .unwrap()
        .extend(takes.as_object().unwrap().clone());
    stand.api.client().await.ask(ask).await
}

pub(super) async fn start_session(stand: &Stand, unit: &str) -> Value {
    asked(stand, "start_worker_session", unit, json!({})).await
}

impl Stand {
    /// [`Stand::with_clean_office`] whose workers' turns end, with `enrol` as the bound of a start.
    pub(super) async fn clean_with(enrol: Duration) -> (Self, Office) {
        Self::start_with(enrol).await.clean().await
    }

    /// [`Stand::with_clean_office`] whose workers' turns end and where a test can hold the read of what is
    /// unsaved back ([`super::hold::SlowRead`]).
    pub(super) async fn with_slow_reads() -> (Self, Office) {
        let enrol = CrdBounds::default().enrol;
        let stand = Self::start_reading(enrol, Some(UNSAVED_WAIT)).await;
        stand.clean().await
    }

    /// The stand with an [`Office`] as in [`Self::clean_with`].
    pub(super) async fn clean(self) -> (Self, Office) {
        let (stand, office) = self.furnished().await;
        let turn = crate::structured::fixture("text-turn.jsonl");
        let script = format!("on-message {}\n", turn.display());
        stand.listener.seed("acme/a", &script);
        (stand, office)
    }

    /// The row of `unit` once `holds` holds of it.
    pub(super) async fn row_that(
        &self,
        unit: &str,
        what: &str,
        holds: impl Fn(&WorkerRecord) -> bool,
    ) -> WorkerRecord {
        self.until_row(what, |w| w.unit == unit && holds(w)).await;
        let mut rows = self.workers().await.into_iter();
        rows.find(|w| w.unit == unit).unwrap()
    }

    /// Close the unit of `row`, whose work is unsaved, and wait until its pod is kept: what `close_unit`
    /// answered. Its `pod` is `checking` when the check outlasts the answer, as on a loaded machine
    /// (#3331, #3393); its `unsaved` is then the row's.
    pub(crate) async fn close_kept(&self, office: &Office, row: &WorkerRecord) -> Value {
        let answer = self.close(office, row).await;
        self.kept_after(&row.unit, answer, "pod").await
    }

    /// [`Self::close_kept`] for `delete_worktree` of `session`, the worktree of `unit`; its `state` says
    /// what the `pod` of a close does.
    pub(super) async fn delete_kept(&self, office: &Office, session: &str, unit: &str) -> Value {
        let args = json!({"session": session});
        let answer = self.call(office, "delete_worktree", args).await.unwrap();
        self.kept_after(unit, answer, "state").await
    }

    async fn kept_after(&self, unit: &str, mut answer: Value, said: &str) -> Value {
        let state = answer[said].as_str().unwrap_or_default();
        assert!(["kept", "checking"].contains(&state), "{answer}");
        let kept = |w: &WorkerRecord| w.state == WorkerState::Kept && w.unsaved.is_some();
        let row = self.row_that(unit, "its pod is kept", kept).await;
        if answer[said] == "checking" {
            answer["unsaved"] = serde_json::from_str(&row.unsaved.unwrap()).unwrap();
        }
        answer
    }

    pub(super) async fn is_away(&self, row: &WorkerRecord) -> WorkerRecord {
        let away = |w: &WorkerRecord| w.pod == PodAt::Away;
        self.row_that(&row.unit, "its pod is given back", away)
            .await
    }

    /// The row of `row` when its pod was back, once its session is up and idle.
    pub(super) async fn is_back(&self, row: &WorkerRecord) -> WorkerRecord {
        let back = |w: &WorkerRecord| w.pod == PodAt::Present;
        let back = self.row_that(&row.unit, "its pod is back", back).await;
        // Its session counts as working while it starts, and the ten minutes begin once it was seen idle.
        until("its session is up", async || !self.in_turn(row)).await;
        self.some_looks().await;
        back
    }

    /// The next place that comes free goes to the pod of `row`: until it has that, `task` is not started.
    pub(super) async fn goes_before(&self, office: &Office, row: &WorkerRecord, task: &str) {
        until("it has the next place", async || {
            let start = json!({"task": task});
            let refused = self.call(office, "start_task", start).await;
            assert_eq!(refused.map_err(|e| e.code), Err("no_capacity".to_owned()));
            let rows = self.workers().await;
            let of_unit = rows.iter().find(|w| w.unit == row.unit).unwrap();
            of_unit.pod != PodAt::Away
        })
        .await;
    }

    /// A worker on `branch` whose unit is done and that left the file `draft`, without its pod.
    async fn put_away(&self, office: &Office, branch: &str) -> (WorkerRecord, PathBuf) {
        let args = json!({"project": A, "branch": branch});
        self.call(office, "create_worktree", args).await.unwrap();
        let briefed =
            |w: &WorkerRecord| w.branch == branch && w.state == WorkerState::Running && w.briefed;
        until("the worker runs", async || {
            self.workers().await.iter().any(briefed)
        })
        .await;
        let row = self.workers().await.into_iter().find(briefed).unwrap();
        let at = self.worktree(&row);
        std::fs::write(at.join("draft"), "").unwrap();
        self.close_kept(office, &row).await;
        (self.is_away(&row).await, at)
    }
}

/// US1.1, SC-001, SC-003, SC-004: a finished worker that left unsaved work takes no place once its
/// pod is gone, and none before: the place starts the next one, however many are kept.
#[tokio::test(flavor = "multi_thread")]
async fn kept_worker_gives_its_place_and_lists_its_work() {
    let (mut stand, office) = Stand::with_clean_office(Turns::End).await;
    stand.places(2);
    let row = stand.worker(&office, "feat/one").await;
    std::fs::write(stand.worktree(&row).join("draft"), "").unwrap();
    let next = stand.enqueue(&office, "next").await;
    stand.listener.lingers(true);
    stand.close_kept(&office, &row).await;
    let leaves = |w: &WorkerRecord| w.pod == PodAt::Suspending;
    stand.row_that(&row.unit, "its pod ends", leaves).await;
    // Also over a restart: a pod that has not ended has its place.
    stand = stand.restart().await;
    stand.settle().await;
    let start = json!({"task": next});
    let early = stand.call(&office, "start_task", start.clone()).await;
    assert_eq!(early.unwrap_err().code, "no_capacity");
    assert_eq!(stand.workers().await[0].pod, PodAt::Suspending);
    assert!(stand.announced(&office).await.is_empty());

    stand.listener.lingers(false);
    let away = stand.is_away(&row).await;
    assert_eq!((away.state, away.on_node), (WorkerState::Kept, false));
    assert!(away.away_since.is_some());
    stand.told_of(&office, 1, &[&next]).await;
    let pod = shown(&stand, &office, &row.unit).await;
    assert_eq!(pod["state"], "kept", "{pod}");
    assert!(pod["unsaved"].to_string().contains("draft"), "{pod}");
    assert_eq!(pod["without_pod"]["since"], json!(away.away_since));
    assert!(pod["without_pod"].get("coming_back").is_none(), "{pod}");
    let asked = json!({"unit": row.unit});
    let told = stand.call(&office, "get_worker_diagnostics", asked).await;
    let told = told.unwrap()["status"].clone();
    assert_eq!(told["pod"], "kept files, no place", "{told}");
    assert_eq!(told["state"], "stopped", "{told}");
    assert!(told["unsaved"].to_string().contains("draft"), "{told}");
    assert_eq!(
        (&told["waits"], &told["cause"]),
        (&Value::Null, &Value::Null)
    );

    let capacity = stand.call(&office, "start_capacity", json!({})).await;
    let capacity = capacity.unwrap();
    assert_eq!(capacity["places"], json!({"limit": 2, "taken": 1}));
    for branch in ["feat/two", "feat/three"] {
        stand.put_away(&office, branch).await;
    }
    stand.call(&office, "start_task", start).await.unwrap();
    until("the next one runs", async || {
        let rows = stand.workers().await;
        rows.iter()
            .any(|w| w.task.as_ref() == Some(&next) && w.briefed)
    })
    .await;
    assert_eq!(stand.workers().await.len(), 4);
    assert_eq!(stand.kept_told(&office).await.len(), 3, "each one once");
    assert!(stand.listener.most() <= 2, "{}", stand.listener.most());
}

/// US1.1, FR-005: the place that a finished worker gave back ends the quiet time after a start that
/// found no room, as a released one does.
#[tokio::test(flavor = "multi_thread")]
async fn a_pod_given_back_ends_the_quiet_time() {
    let (stand, office) = Stand::clean_with(ENROL).await;
    let row = stand.worker(&office, "feat/one").await;
    std::fs::write(stand.worktree(&row).join("draft"), "").unwrap();
    let daemon = row.instance.clone().unwrap();
    stand.listener.play_for(&daemon, Play::Run);
    stand.listener.play(no_node());
    let task = stand.enqueue(&office, "two").await;
    stand
        .call(&office, "start_task", json!({"task": task}))
        .await
        .unwrap();
    until("the start ended", async || {
        let told = stand.told(&office).await;
        told.iter().any(|(event, _)| event == "worker_no_room")
    })
    .await;
    assert!(stand.quiet_until().await.is_some());
    stand.close_kept(&office, &row).await;
    stand.is_away(&row).await;
    assert_eq!(stand.quiet_until().await, None);
}

/// US1.2, SC-004: a finished worker with nothing unsaved goes with its volume. One that was put away
/// with unsaved work goes with its coordinator, once that loss was confirmed.
#[tokio::test(flavor = "multi_thread")]
async fn clean_done_worker_is_removed_with_its_volume() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    let home = stand.listener.home(row.instance.as_ref().unwrap()).unwrap();
    assert_eq!(stand.close(&office, &row).await["pod"], "released");
    stand.nothing_left(&office).await;
    assert!(!home.exists(), "its volume is gone");

    // And without its coordinator: one that was put away goes with it, volume and all.
    let (row, at) = stand.put_away(&office, "feat/two").await;
    let mut ws = stand.api.client().await;
    let mut remove = json!({"id":1,"type":"remove_coordinator","coordinator":office.coordinator,
        "accept_loss":[]});
    let shown = ws.ask(remove.clone()).await;
    assert_eq!(shown["type"], "loss_confirmation", "{shown}");
    assert!(shown["workers"][0]["unsaved"].to_string().contains("draft"));
    remove["accept_loss"] = json!([row.unit]);
    let removed = ws.ask(remove).await;
    assert_eq!(removed["type"], "coordinator_runtime", "{removed}");
    stand.all_removed().await;
    assert!(!at.exists());
    let audit = stand.audited("coordinator.workers_removed").await;
    assert!(audit[0].1.contains("draft"), "{audit:?}");
}

/// #3141 FR-003: before a released worker's instance is deleted, what its daemon still holds is
/// asked for. One that hands everything over leaves its sessions whole; one that cannot be asked
/// leaves them incomplete.
#[tokio::test(flavor = "multi_thread")]
async fn a_released_workers_daemon_is_drained_first() {
    for old in [false, true] {
        let (stand, office) = Stand::with_clean_office(Turns::End).await;
        stand
            .listener
            .no_drain
            .store(old, std::sync::atomic::Ordering::SeqCst);
        let row = stand.worker(&office, "feat/one").await;
        let instance = row.instance.clone().unwrap();
        let session = format!(
            "INSERT INTO token_use_sessions (tenant_id, session_id, daemon_id, terminal, \
             first_at, last_at, at_least) VALUES ('default','s','{instance}',0,1,1,0)"
        );
        stand.sql(session.leak()).await;
        assert_eq!(stand.close(&office, &row).await["pod"], "released");
        stand.nothing_left(&office).await;
        let lost = read(stand.dir(), |db| {
            let sql = "SELECT COUNT(*) FROM token_use_sessions WHERE incomplete = 'lost'";
            db.block_on(async { sqlx::query_scalar::<_, i64>(sql).fetch_one(db.pool()).await })
                .unwrap()
                .unwrap()
        })
        .await;
        // The row written here and the worker's own session, of which nothing was heard.
        assert_eq!(lost, 2 * i64::from(old), "old daemon: {old}");
    }
}

/// US1.3, FR-002: work that cannot be read is asked for once more, and the pod goes with it as
/// unknown, whether the daemon does not answer or cannot be asked.
#[tokio::test(flavor = "multi_thread")]
async fn unreadable_work_is_retried_then_put_away_as_unknown() {
    for offline in [true, false] {
        let (stand, office) = Stand::with_clean_office(Turns::End).await;
        let row = stand.worker(&office, "feat/one").await;
        let daemon = row.instance.clone().unwrap();
        let old = &stand.listener.old;
        old.store(!offline, std::sync::atomic::Ordering::SeqCst);
        stand.listener.kill(&daemon);
        stand.goes_offline(&daemon).await;
        if !offline {
            stand.listener.revive(&daemon).await;
            until("it is back", async || online(&stand, &daemon).await).await;
        }
        let closed = stand.close(&office, &row).await;
        assert_eq!(closed["pod"], "checking", "not at once: {closed}");
        assert_eq!(stand.workers().await[0].pod, PodAt::Present);
        // A minute after the first try, and one more for a daemon that is away.
        for _ in 0..3 {
            stand.leaps(61).await;
            stand.some_looks().await;
        }
        let away = stand.is_away(&row).await;
        assert_eq!(away.state, WorkerState::Kept);
        let why = if offline { "offline" } else { "not_supported" };
        assert!(away.unsaved.unwrap().contains(why));
        let pod = shown(&stand, &office, &row.unit).await;
        assert_eq!(pod["unsaved"]["read"], "unknown", "{pod}");
        assert_eq!(stand.kept_told(&office).await.len(), 1);
    }
}

/// US1.4, FR-003: what the project got after its worker started is not its unsaved work; what it was
/// given and is not there any more cannot be known.
#[tokio::test(flavor = "multi_thread")]
async fn repository_added_later_is_not_unsaved_work() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    assert_eq!(row.received.as_deref(), Some(&["a".to_owned()][..]));
    github_bare(stand.listener.remotes.path(), "acme", "later");
    stand
        .sql(
            "INSERT INTO project_repositories (tenant_id, project, id, label, url, added_seq) \
             SELECT tenant_id, project, 'r-later', 'later', \
             'https://github.com/acme/later.git', 99 \
             FROM project_repositories",
        )
        .await;
    assert_eq!(stand.close(&office, &row).await["pod"], "released");
    stand.nothing_left(&office).await;

    stand
        .sql("DELETE FROM project_repositories WHERE id = 'r-later'")
        .await;

    // Its project left the registry: its files are all the same read.
    let row = stand.worker(&office, "feat/two").await;
    stand
        .sql(
            "PRAGMA foreign_keys = OFF; DELETE FROM project_repositories; \
             DELETE FROM project_registry; PRAGMA foreign_keys = ON",
        )
        .await;
    assert_eq!(stand.close(&office, &row).await["pod"], "released");
    until("it is gone", async || stand.workers().await.is_empty()).await;
}

/// FR-003: a repository that the worker was given and that is gone is no work that is saved.
#[tokio::test(flavor = "multi_thread")]
async fn a_received_repository_that_is_gone_is_unknown_work() {
    // Nor is anything known of one of which it is not known what it was given.
    for received in [
        "UPDATE worker_pods SET received = '[\"a\",\"gone\"]'",
        "UPDATE worker_pods SET received = '[]'",
        "UPDATE worker_pods SET received = NULL",
    ] {
        let (stand, office) = Stand::with_clean_office(Turns::End).await;
        let row = stand.worker(&office, "feat/one").await;
        stand.sql(received).await;
        let closed = stand.close(&office, &row).await;
        assert_eq!(closed["pod"], "checking", "{received}");
        stand.leaps(61).await;
        let away = stand.is_away(&row).await;
        assert_eq!(away.state, WorkerState::Kept, "{received}");
        assert!(away.unsaved.unwrap().contains("unknown"), "{received}");
    }
}

/// US1.5, FR-006, R6: pods that were kept before the upgrade are given back at the first start, and
/// what they received is taken from their project.
#[tokio::test(flavor = "multi_thread")]
async fn workers_kept_before_the_upgrade_give_their_pods_back() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let row = stand.worker(&office, "feat/one").await;
    std::fs::write(stand.worktree(&row).join("draft"), "").unwrap();
    until("its turn ended", async || !stand.in_turn(&row)).await;
    let stand = stand
        .restart_after(
            "UPDATE worker_pods SET state = 'kept', over = 'closed', over_at = 1, received = NULL, \
             unsaved = '{\"read\":\"unknown\",\"why\":\"offline\"}', checked_at = 1; \
             UPDATE units SET state = 'done'",
        )
        .await;
    stand.settle().await;
    // Its session goes on in its pod, as one that a user started may: it goes once it rests.
    // The ten minutes begin when it is first seen.
    let seen = |w: &WorkerRecord| w.by_hand;
    stand.row_that(&row.unit, "its session is seen", seen).await;
    stand.leaps(601).await;
    let away = stand.is_away(&row).await;
    assert_eq!(away.received.as_deref(), Some(&["a".to_owned()][..]));
    assert!(away.unsaved.unwrap().contains("draft"));
}

/// US3.1, US3.3, FR-008, SC-002: **Start session** brings the pod back on the files with the same
/// conversation, and once the work is saved pod and volume go.
#[tokio::test(flavor = "multi_thread")]
async fn start_session_brings_the_pod_back_on_the_files() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, at) = stand.put_away(&office, "feat/one").await;
    let session = stand.session(&row).await;
    // The volume still has what its first start was given.
    std::fs::remove_file(at.join("argv-record")).unwrap();
    // Longer than a certificate lasts, by the clock alone: the links of the stand have no TLS. That a daemon with an
    // expired one links again is in `orchestrator_tls/returning.rs`.
    stand.leaps(40 * 24 * 3600).await;
    let started = start_session(&stand, &row.unit).await;
    assert_eq!(started["type"], "ok", "{started}");
    let back = stand.is_back(&row).await;
    assert_eq!((back.state, back.by_hand), (WorkerState::Kept, true));
    assert_eq!((back.wanted_since, back.away_since), (None, None));
    assert_eq!(back.instance, row.instance);
    assert!(at.join("draft").exists());
    assert_eq!(stand.session(&row).await, session);
    let argv = crate::structured::record(&at, "argv-record");
    assert!(argv.contains("--resume"), "{argv}");
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Done);
    let pod = shown(&stand, &office, &row.unit).await;
    assert!(pod.get("without_pod").is_none(), "{pod}");

    // US3.3: once all is saved, everything goes by itself.
    std::fs::remove_file(at.join("draft")).unwrap();
    stand.passes(35).await;
    stand.nothing_left(&office).await;
    assert!(!at.exists());
    assert_eq!(stand.kept_told(&office).await.len(), 1);
}

/// US3.2, FR-007, FR-008: without a free place it waits for one with no further click, that place is
/// kept for it, two users ask for one come-back, and the first task goes before it.
#[tokio::test(flavor = "multi_thread")]
async fn start_session_without_a_place_waits_for_room() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    stand.places(2);
    let (row, _) = stand.put_away(&office, "feat/one").await;
    let args = json!({"project": A, "branch": "feat/two"});
    stand.call(&office, "create_worktree", args).await.unwrap();
    until("the place is taken", async || {
        stand.workers().await.len() == 2
    })
    .await;
    let other = |w: &WorkerRecord| w.unit != row.unit && w.state == WorkerState::Running;
    until("it runs", async || stand.workers().await.iter().any(other)).await;
    let other = stand.workers().await.into_iter().find(other).unwrap();

    for _ in 0..2 {
        let started = start_session(&stand, &row.unit).await;
        assert_eq!(started["type"], "ok", "{started}");
    }
    stand.some_looks().await;
    let pod = shown(&stand, &office, &row.unit).await;
    let back = &pod["without_pod"]["coming_back"];
    assert_eq!(back, "waiting_for_room", "{pod}");
    let asked = json!({"unit": row.unit});
    let told = stand.call(&office, "get_worker_diagnostics", asked).await;
    let told = told.unwrap()["status"].clone();
    assert_eq!(told["state"], "waiting_for_room", "{told}");
    assert_eq!(told["waits"], "for room", "{told}");

    // The place that comes free is its: a start that comes at the same time is refused.
    stand.listener.lingers(true);
    assert_eq!(stand.close(&office, &other).await["pod"], "released");
    let task = stand.enqueue(&office, "later").await;
    let start = json!({"task": task});
    let refused = stand.call(&office, "start_task", start).await.unwrap_err();
    assert_eq!(refused.code, "no_capacity", "{refused:?}");
    stand.listener.lingers(false);
    stand.goes_before(&office, &row, &task).await;
    stand.is_back(&row).await;
    assert_eq!(stand.workers().await.len(), 1);
    assert_eq!(stand.pods_of_workers(&office).len(), 1);
    assert!(stand.listener.most() <= 2, "{}", stand.listener.most());
}

/// FR-011: a unit that ends while its worker has no pod goes by what was read last. That found nothing
/// here, so the volume goes without a new pod. No finished worker gets there by itself; a held one does
/// (M2), so the row is written.
#[tokio::test(flavor = "multi_thread")]
async fn a_unit_that_ends_without_a_pod_removes_a_clean_volume() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, at) = stand.put_away(&office, "feat/one").await;
    // What was read last found nothing: the end of its task is enough.
    stand
        .sql("UPDATE worker_pods SET state = 'checking', unsaved = NULL, checked_at = 1")
        .await;
    let stand = stand.restart().await;
    stand.nothing_left(&office).await;
    assert!(!at.exists());
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Done);
}

/// US3.4, FR-010: work that is still not saved after ten minutes without a turn is put away again,
/// and nobody is told a second time.
#[tokio::test(flavor = "multi_thread")]
async fn left_unsaved_is_put_away_again_after_ten_idle_minutes() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, at) = stand.put_away(&office, "feat/one").await;
    start_session(&stand, &row.unit).await;
    stand.is_back(&row).await;
    std::fs::write(at.join("another"), "").unwrap();
    stand.leaps(500).await;
    stand.some_looks().await;
    assert_eq!(stand.workers().await[0].pod, PodAt::Present, "not yet");
    stand.leaps(601).await;
    let away = stand.is_away(&row).await;
    assert_eq!((away.by_hand, away.wanted_since), (false, None));
    assert!(away.unsaved.unwrap().contains("another"));
    assert_eq!(stand.kept_told(&office).await.len(), 1);
    let again = start_session(&stand, &row.unit).await;
    assert_eq!(again["type"], "ok", "{again}");
    stand.is_back(&row).await;
}

/// US3.5: a worker without a pod is discarded with what was seen of it, also while it waits for room,
/// and its worktree is deleted without its pod.
#[tokio::test(flavor = "multi_thread")]
async fn discard_needs_no_pod() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, at) = stand.put_away(&office, "feat/one").await;
    let discard = async |seen: Value| {
        asked(
            &stand,
            "discard_worker_pod",
            &row.unit,
            json!({"seen": seen}),
        )
        .await
    };
    let shown = discard(json!("")).await;
    assert_eq!(shown["type"], "loss_confirmation", "{shown}");
    assert!(shown["workers"][0]["unsaved"].to_string().contains("draft"));
    assert_eq!(stand.workers().await[0].pod, PodAt::Away, "it needs no pod");
    // While it waits for room: the coordinator has the only place.
    stand.places(1);
    start_session(&stand, &row.unit).await;
    stand.some_looks().await;
    let waits = self::shown(&stand, &office, &row.unit).await;
    let back = &waits["without_pod"]["coming_back"];
    assert_eq!(back, "waiting_for_room", "{waits}");
    let done = discard(shown["workers"][0]["digest"].clone()).await;
    assert_eq!(done["type"], "ok", "{done}");
    stand.nothing_left(&office).await;
    assert!(!at.exists());
    let late = start_session(&stand, &row.unit).await;
    assert_eq!(late["type"], "error", "{late}");
    let audit = stand.audited("worker.discarded").await;
    assert!(audit[0].1.contains("draft"), "{audit:?}");

    // `delete_worktree` answers from the row, and takes nothing that is unsaved.
    stand.places(4);
    stand.put_away(&office, "feat/two").await;
    let args = json!({"session": "a / feat/two"});
    let kept = stand.call(&office, "delete_worktree", args).await.unwrap();
    assert_eq!(kept["state"], "kept", "{kept}");
    assert!(kept["unsaved"].to_string().contains("draft"), "{kept}");
    assert_eq!(stand.workers().await[0].pod, PodAt::Away);
}

/// FR-009: a come-back that fails three times, or finds no room, leaves the files as they were, says
/// why, and may be asked for again; no room is no attempt.
#[tokio::test(flavor = "multi_thread")]
async fn failed_come_back_keeps_the_files() {
    let (stand, office) = Stand::clean_with(Duration::from_secs(1)).await;
    let (row, at) = stand.put_away(&office, "feat/one").await;
    let daemon = row.instance.clone().unwrap();
    stand.listener.play_for(&daemon, Play::HoldBack);
    start_session(&stand, &row.unit).await;
    let failed = |w: &WorkerRecord| w.pod == PodAt::Away && w.attempts == 3;
    let gave_up = stand.row_that(&row.unit, "it gave up", failed).await;
    assert_eq!(
        (gave_up.state, gave_up.wanted_since),
        (WorkerState::Kept, None)
    );
    assert_eq!(gave_up.cause.as_deref(), Some("worker.pod.not_online"));
    let pod = shown(&stand, &office, &row.unit).await;
    assert_eq!(pod["cause"], "worker.pod.not_online", "{pod}");
    assert!(pod["unsaved"].to_string().contains("draft"), "{pod}");
    assert!(at.join("draft").exists());

    // An orchestrator that starts again meanwhile goes on with it, with three new attempts.
    start_session(&stand, &row.unit).await;
    let stand = stand.restart().await;
    stand.listener.play_for(&daemon, Play::Run);
    stand.settle().await;
    let back = stand.is_back(&row).await;
    assert_eq!((back.attempts, back.cause), (0, None));

    // Its volume is gone while it has no pod: it is lost, and only the rest is released.
    stand.leaps(620).await;
    stand.is_away(&row).await;
    stand.volume_gone(&row);
    stand.nothing_left(&office).await;
}

/// FR-009, FR-007: a come-back that finds no node waits for room and spends no attempt.
#[tokio::test(flavor = "multi_thread")]
async fn a_come_back_without_room_spends_no_attempt() {
    let (stand, office) = Stand::clean_with(ENROL).await;
    let (row, _) = stand.put_away(&office, "feat/one").await;
    let daemon = row.instance.clone().unwrap();
    stand.listener.play_for(&daemon, no_node());
    start_session(&stand, &row.unit).await;
    let told = |w: &WorkerRecord| w.cause.as_deref() == Some("worker.pod.no_node");
    let waits = stand.row_that(&row.unit, "it finds no node", told).await;
    assert_eq!((waits.attempts, waits.by_hand), (0, true));
    let leaves = |w: &WorkerRecord| w.pod == PodAt::Suspending;
    let waits = stand
        .row_that(&row.unit, "it gives its place back", leaves)
        .await;
    assert_eq!(waits.attempts, 0);
    assert!(waits.wanted_since.is_some(), "its wish stays");
    let pod = shown(&stand, &office, &row.unit).await;
    assert_eq!(
        pod["without_pod"]["coming_back"], "waiting_for_room",
        "{pod}"
    );
    stand.listener.play_for(&daemon, Play::Run);
    stand.is_away(&row).await;
    stand.leaps(3600).await;
    stand.is_back(&row).await;
}

/// FR-009: a worker whose daemon was revoked does not come back, says why, and is discarded without its
/// pod.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_whose_daemon_was_revoked_says_so_and_is_discarded() {
    let (stand, office) = Stand::clean_with(Duration::from_secs(1)).await;
    let (row, at) = stand.put_away(&office, "feat/one").await;
    let daemon = row.instance.clone().unwrap();
    stand
        .sql(
            "INSERT INTO enrolled_daemons (tenant_id, daemon_id, enrolled_at, token_id, \
             current_serial, current_expires_at, revoked_at, revoke_reason) \
             SELECT tenant_id, instance, 1, 't', '0a1b2c3d', 9999999999, 2, 'by the owner' \
             FROM worker_pods",
        )
        .await;
    // It is refused, so nothing of it links.
    stand.listener.play_for(&daemon, Play::HoldBack);
    start_session(&stand, &row.unit).await;
    let failed = |w: &WorkerRecord| w.pod == PodAt::Away && w.attempts == 3;
    let gave_up = stand.row_that(&row.unit, "it gave up", failed).await;
    assert_eq!(gave_up.cause.as_deref(), Some("worker.pod.revoked"));
    let pod = shown(&stand, &office, &row.unit).await;
    assert_eq!(pod["cause"], "worker.pod.revoked", "{pod}");
    assert!(at.join("draft").exists());
    let discard = async |seen: &Value| {
        let seen = json!({"seen": seen});
        asked(&stand, "discard_worker_pod", &row.unit, seen).await
    };
    let shown = discard(&json!("")).await;
    let done = discard(&shown["workers"][0]["digest"]).await;
    assert_eq!(done["type"], "ok", "{done}");
    stand.nothing_left(&office).await;
}

/// FR-009: a daemon that turns out to have an unsupported version before its worker is back runs and is
/// of no use: each such attempt is stopped and counted, and after the third the place is free again.
#[tokio::test(flavor = "multi_thread")]
async fn a_come_back_in_an_unsupported_version_ends_and_frees_its_place() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, at) = stand.put_away(&office, "feat/one").await;
    let daemon = row.instance.clone().unwrap();
    // Its session does not start, so that it is not back while its daemon links.
    stand.sql("UPDATE units SET session_id = 'none'").await;
    let started = start_session(&stand, &row.unit).await;
    assert_eq!(started["type"], "ok", "{started}");
    for attempts in 0..3 {
        let comes = |w: &WorkerRecord| {
            w.pod == PodAt::Resuming && w.attempts == attempts && w.online_at.is_some()
        };
        stand.row_that(&row.unit, "its pod runs", comes).await;
        let supervisor = stand.service.supervisor();
        supervisor
            .version_mismatch(&daemon, "1", &["2".to_owned()])
            .await;
        let counted = |w: &WorkerRecord| w.attempts == attempts + 1;
        stand.row_that(&row.unit, "it is counted", counted).await;
    }
    let gave_up = stand.is_away(&row).await;
    assert_eq!((gave_up.attempts, gave_up.wanted_since), (3, None));
    assert_eq!(gave_up.cause.as_deref(), Some("worker.pod.failed"));
    let why = gave_up.cause_detail.unwrap();
    assert!(why.contains("version"), "{why}");
    assert!(at.join("draft").exists());
}

/// US3.2, FR-007: the task that runs first gets the place before a worker that comes back, which gets
/// the next one.
#[tokio::test(flavor = "multi_thread")]
async fn the_first_task_goes_before_a_come_back() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    stand.places(2);
    let (row, _) = stand.put_away(&office, "feat/one").await;
    let args = json!({"project": A, "branch": "feat/two"});
    stand.call(&office, "create_worktree", args).await.unwrap();
    let runs = |w: &WorkerRecord| w.unit != row.unit && w.state == WorkerState::Running;
    until("the place is taken", async || {
        stand.workers().await.iter().any(runs)
    })
    .await;
    let other = stand.workers().await.into_iter().find(runs).unwrap();
    assert_eq!(start_session(&stand, &row.unit).await["type"], "ok");
    let first = stand.enqueue(&office, "first").await;
    stand.order("run_task_first", &first).await;
    assert_eq!(stand.close(&office, &other).await["pod"], "released");
    let is_first = |w: &WorkerRecord| w.task.as_ref() == Some(&first) && w.briefed;
    stand.until_row("the first task runs", is_first).await;
    let waits = stand.is_away(&row).await;
    assert!(waits.wanted_since.is_some());

    let first = stand.workers().await.into_iter().find(is_first).unwrap();
    until("its turn ended", async || !stand.in_turn(&first)).await;
    stand.close(&office, &first).await;
    stand.is_back(&row).await;
    assert!(stand.listener.most() <= 2, "{}", stand.listener.most());
}

/// FR-008: the session of a task on hold is not started (#2956 FR-005). Once that task has ended, on hold
/// or not, its worker is one as any other.
#[tokio::test(flavor = "multi_thread")]
async fn a_task_that_ended_on_hold_has_its_session_started_again() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    std::fs::write(stand.worktree(&row).join("draft"), "").unwrap();
    stand.order("hold_task", &task).await;
    let refused = start_session(&stand, &row.unit).await;
    assert_eq!(refused["reason"], "on_hold", "{refused}");
    stand.close_kept(&office, &row).await;
    stand.is_away(&row).await;
    let started = start_session(&stand, &row.unit).await;
    assert_eq!(started["type"], "ok", "{started}");
    stand.is_back(&row).await;
}

/// #3332: the refusal of a worker call names the task's row, so that a failure that does not happen again on
/// request says where the task stood.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_worker_call_says_where_the_task_stood() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.with_pull_request(&office).await;
    let plan = json!({"plan": "again"});
    let refused = stand.try_worker_call(&row, "record_plan", plan).await;
    let refused = refused.unwrap_err();
    assert!(refused.starts_with("record_plan: "), "{refused}");
    assert!(refused.contains("a plan is recorded in PLAN"), "{refused}");
    assert!(refused.contains("StoredTask {"), "{refused}");
    assert!(refused.contains(&task), "{refused}");
}
