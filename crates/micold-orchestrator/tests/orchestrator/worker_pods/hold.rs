//! Tasks on hold and first tasks where every worker has a pod of its own (#2956 FR-016, FR-031, FR-032).

use super::away::blocks;
use super::room::{no_node, ENROL};
use super::*;

impl Stand {
    /// A user's order about `task`.
    pub(super) async fn order(&self, kind: &str, task: &str) {
        let order = json!({"id": 1, "type": kind, "task": task, "hold": []});
        let answer = self.api.client().await.ask(order).await;
        assert_eq!(answer["type"], "task", "{answer}");
    }

    async fn quiet(&self) -> Option<i64> {
        read(self.dir(), |db| {
            let store = SqlWorkerPodStore::new(db, TenantId::default());
            store.quiet_until().unwrap()
        })
        .await
    }

    async fn start_of(&self, office: &Office, task: &str) {
        let args = json!({"task": task});
        self.call(office, "start_task", args).await.unwrap();
    }

    /// The row of the start of `task`, once `holds` holds of it.
    async fn row_when(&self, task: &str, holds: impl Fn(&WorkerRecord) -> bool) -> WorkerRecord {
        let found = async || {
            let rows = self.workers().await.into_iter();
            let mut of_task = rows.filter(|w| w.task.as_deref() == Some(task));
            of_task.find(&holds)
        };
        until("the worker is there", async || found().await.is_some()).await;
        found().await.unwrap()
    }
}

/// The played remote answers no clone until it is dropped.
struct NoAnswer {
    head: PathBuf,
    was: Vec<u8>,
}

impl NoAnswer {
    fn of(stand: &Stand) -> Self {
        let head = stand.listener.remotes.path().join("acme/a.git/HEAD");
        let was = std::fs::read(&head).unwrap();
        std::fs::remove_file(&head).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&head).status();
        assert!(made.unwrap().success());
        Self { head, was }
    }
}

impl Drop for NoAnswer {
    fn drop(&mut self) {
        // Whoever waits for it reads nothing.
        let mut open = std::fs::OpenOptions::new();
        drop(open.read(true).write(true).open(&self.head));
        let _ = std::fs::remove_file(&self.head);
        let _ = std::fs::write(&self.head, &self.was);
    }
}

/// FR-031: a hold while the pod starts or clones ends the start as a cancel does, and the task is back
/// in TODO, on hold, where it was.
#[tokio::test(flavor = "multi_thread")]
async fn a_hold_ends_a_start_and_the_task_waits_in_todo_on_hold() {
    let (stand, office) = Stand::with_office().await;
    let task = stand.enqueue(&office, "one").await;
    let later = stand.enqueue(&office, "two").await;
    let mut silent = None;
    for step in [StartStep::Pod, StartStep::Clone] {
        if step == StartStep::Pod {
            stand.listener.play(Play::HoldBack);
        } else {
            stand.listener.play(Play::Run);
            silent = Some(NoAnswer::of(&stand));
        }
        stand.start_of(&office, &task).await;
        let at = |w: &WorkerRecord| w.step == Some(step) && w.instance.is_some();
        stand.row_when(&task, at).await;
        stand.order("hold_task", &task).await;
        let item = stand.task(&office, &task).await;
        assert_eq!(item["phase"], "todo", "{step:?}");
        let next = stand.task(&office, &later).await;
        assert!(item["position"].as_u64() < next["position"].as_u64());
        until("its pod is gone", async || stand.workers().await.is_empty()).await;
        assert_eq!(stand.pods_of_workers(&office).len(), 0);
        assert!(stand.units().await.is_empty());
        let refused = stand
            .call(&office, "start_task", json!({"task": task}))
            .await;
        assert_eq!(refused.unwrap_err().code, "on_hold");
        stand.order("resume_task", &task).await;
    }
    drop(silent);
    stand.start_of(&office, &task).await;
    stand.row_when(&task, |w| w.briefed).await;
}

/// FR-032: a held worker's pod stays and keeps its place, and the same conversation goes on in it. One
/// that is closed on hold with unsaved work is kept as any other (#2915 FR-019).
#[tokio::test(flavor = "multi_thread")]
async fn a_held_workers_pod_stays_and_the_same_session_goes_on_in_it() {
    let (stand, office) = Stand::with_clean_office(Turns::Hang).await;
    let task = stand.enqueue(&office, "one").await;
    stand.start_of(&office, &task).await;
    let row = stand.row_when(&task, |w| w.briefed).await;
    until("it works", async || stand.in_turn(&row)).await;
    let session = stand.units().await[0].session_id.clone();

    stand.order("hold_task", &task).await;
    until("it stopped in its turn", async || {
        stand.units().await[0].is_parked() && !stand.in_turn(&row)
    })
    .await;
    stand.passes(60).await;
    let held = stand.row_when(&task, |_| true).await;
    assert_eq!(
        (&held.state, &held.instance),
        (&WorkerState::Running, &row.instance)
    );
    assert_eq!(stand.pods_of_workers(&office).len(), 1);
    assert!(stand.units().await[0].is_parked(), "nobody started it");

    stand.order("resume_task", &task).await;
    until("it works again", async || stand.in_turn(&row)).await;
    let units = stand.units().await;
    assert_eq!((units.len(), &units[0].session_id), (1, &session));

    stand.order("hold_task", &task).await;
    until("it stopped again", async || !stand.in_turn(&row)).await;
    std::fs::write(stand.worktree(&row).join("draft"), "").unwrap();
    let closed = stand.close(&office, &row).await;
    assert_eq!(closed["pod"], "kept", "{closed}");
}

/// FR-016: a first task that found no node is tried again as soon as a pod that had one goes, also one
/// whose worker never ran, and not before.
#[tokio::test(flavor = "multi_thread")]
async fn a_first_task_without_a_node_is_tried_again_once_a_pod_that_had_one_goes() {
    let (stand, office) = Stand::start_with(ENROL).await.furnished().await;
    let has = stand.enqueue(&office, "has").await;
    let silent = NoAnswer::of(&stand);
    stand.start_of(&office, &has).await;
    let clones = |w: &WorkerRecord| w.step == Some(StartStep::Clone);
    let placed = stand.row_when(&has, clones).await;
    assert!(placed.on_node);
    stand
        .listener
        .play_for(&placed.instance.unwrap(), Play::Run);

    stand.listener.play(no_node());
    let first = stand.enqueue(&office, "first").await;
    let creates = stand.listener.instances.creates();
    stand.order("run_task_first", &first).await;
    until("it found no node", async || stand.quiet().await.is_some()).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(stand.listener.instances.creates(), creates + 1, "quiet");
    assert_eq!(stand.task(&office, &first).await["phase"], "todo");

    stand.listener.play(Play::Run);
    drop(silent);
    stand.order("hold_task", &has).await;
    let runs = stand.row_when(&first, |w| w.briefed).await;
    assert!(runs.on_node);
    assert_eq!(stand.listener.instances.creates(), creates + 2);
}

/// #2915 FR-034: a held worker that cannot be reached keeps its pod, and once it is back it stays
/// stopped until its task is resumed; then the same conversation goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_worker_that_was_unreachable_stays_stopped_until_the_resume() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    let session = stand.session(&row).await;
    stand.stays_away(&row).await;
    // The hold comes while nobody can stop the worker.
    stand.order("hold_task", &task).await;
    stand.settle().await;
    let item = stand.task(&office, &task).await;
    assert_eq!(blocks(&item), ["unreachable"], "{item}");
    assert_eq!(stand.pods_of_workers(&office).len(), 1);

    stand.listener.revive(row.instance.as_ref().unwrap()).await;
    stand
        .worker_when("it is back", |w| w.state == WorkerState::Running)
        .await;
    until("it is parked", async || stand.unit(&row).await.is_parked()).await;
    stand.passes(60).await;
    assert!(stand.unit(&row).await.is_parked(), "nobody started it");
    let both = ["worker_unreachable", "worker_back"];
    assert_eq!(stand.events_since(&office).await, both);

    stand.order("resume_task", &task).await;
    // A resume that a busy machine lets run out is made again only as the clock goes on.
    until("it goes on", async || {
        stand.passes(6).await;
        !stand.unit(&row).await.is_parked()
    })
    .await;
    assert_eq!(stand.session(&row).await, session);
    assert!(blocks(&stand.task(&office, &task).await).is_empty());
}

/// #2915 FR-024: a held worker whose volume is gone is lost as any other: the board shows nothing left
/// to stop, and a resume does not make its unit run again.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_worker_that_is_lost_stays_lost_after_the_resume() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    let daemon = row.instance.clone().unwrap();
    stand.order("hold_task", &task).await;
    until("it is parked", async || stand.unit(&row).await.is_parked()).await;
    stand.listener.kill(&daemon);
    stand.volume_gone(&row);
    stand.goes_offline(&daemon).await;
    stand.nothing_left(&office).await;
    assert_eq!(stand.events_since(&office).await, ["worker_lost"]);
    // One socket, asked gently: a socket per look passes the limit of 60 upgrades a minute.
    let ws = tokio::sync::Mutex::new(stand.api.client().await);
    until("nothing is left to stop", async || {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let queue = json!({"id": 1, "type": "list_queue", "coordinator": office.coordinator});
        let shown = ws.lock().await.ask(queue).await;
        let shown = &shown["tasks"][0];
        assert_eq!(shown["blocks"][0]["cause"], "workspace_lost", "{shown}");
        shown["hold"].is_object() && shown["hold"]["stopping"].is_null()
    })
    .await;

    stand.order("resume_task", &task).await;
    // The looks of the board, which come every second or two, leave it as it is.
    for _ in 0..3 {
        stand.later(10);
        tokio::time::sleep(Duration::from_millis(2_100)).await;
    }
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Stopped);
    let item = stand.task(&office, &task).await;
    assert_eq!(blocks(&item), ["workspace_lost"], "{item}");
    assert_eq!(stand.events_since(&office).await, ["worker_lost"]);
    assert_eq!(stand.blocked_told(&office).await, 0);

    stand.close(&office, &row).await;
    until("its task ends", async || {
        stand.task(&office, &task).await["phase"] == "failed"
    })
    .await;
}

impl Stand {
    /// The unit of `row`, whose worktree was deleted, stays stopped through the looks of the board that
    /// follow the resume of `task`.
    async fn stays_stopped_after_the_resume(
        &self,
        office: &Office,
        row: &WorkerRecord,
        task: &str,
    ) {
        assert_eq!(self.unit(row).await.record.state, UnitState::Stopped);
        // Its driver stops a unit that runs again, so that it ran is seen in the store alone.
        self.sql(COUNT_REVIVED).await;
        self.order("resume_task", task).await;
        for _ in 0..3 {
            self.later(10);
            tokio::time::sleep(Duration::from_millis(2_100)).await;
        }
        assert_eq!(self.revived().await, 0, "it is stopped for good");
        assert_eq!(self.unit(row).await.record.state, UnitState::Stopped);
        let item = self.task(office, task).await;
        assert_eq!(blocks(&item), ["worker_stopped"], "{item}");
    }
}

/// #2915 FR-033: a held worker whose worktree was deleted is stopped for good: a resume does not make
/// its unit run again in the pod that its unsaved work keeps.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_worker_of_a_deleted_worktree_stays_stopped_after_the_resume() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    stand.order("hold_task", &task).await;
    until("it is parked", async || stand.unit(&row).await.is_parked()).await;
    let draft = stand.worktree(&row).join("draft");
    std::fs::write(&draft, "").unwrap();
    let args = json!({"session": row.unit});
    let kept = stand.call(&office, "delete_worktree", args).await.unwrap();
    assert_eq!(kept["state"], "kept", "{kept}");

    stand
        .stays_stopped_after_the_resume(&office, &row, &task)
        .await;
    assert_eq!(stand.workers().await[0].state, WorkerState::Kept);
    assert!(draft.exists());
}

/// The same once the pod is gone, with all that its worker could go on in.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_worker_whose_pod_was_deleted_stays_stopped_after_the_resume() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    stand.order("hold_task", &task).await;
    until("it is parked", async || stand.unit(&row).await.is_parked()).await;
    let args = json!({"session": row.unit});
    let gone = stand.call(&office, "delete_worktree", args).await.unwrap();
    assert_eq!(gone["state"], "released", "{gone}");
    stand.nothing_left(&office).await;

    stand
        .stays_stopped_after_the_resume(&office, &row, &task)
        .await;
}
