//! Tasks on hold and first tasks where every worker has a pod of its own (#2956 FR-016, FR-029 to
//! FR-031): the worker of a held task gives its pod back and comes back on its files (#2968 US2).

use super::away::blocks;
use super::done::{shown, start_session};
use super::room::{no_node, ENROL};
use super::*;
use micold_core::sessions::occupancy::Additional;
use micold_core::sessions::session::AiCli;
use micold_core::workspaces::depth::{Depth, Standing};
use micold_daemon::workspaces::ops::{create_session_with_prompt, NewSession};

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

    pub(super) async fn start_of(&self, office: &Office, task: &str) {
        let args = json!({"task": task});
        self.call(office, "start_task", args).await.unwrap();
    }

    /// The row of the start of `task`, once `holds` holds of it.
    pub(super) async fn row_when(
        &self,
        task: &str,
        holds: impl Fn(&WorkerRecord) -> bool,
    ) -> WorkerRecord {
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

/// The first read of what is unsaved in a worktree waits from [`Self::begins`] until this is dropped;
/// every later one goes through. It waits in a clean filter, which `git status` runs for a file that
/// was written again.
pub(super) struct HeldRead {
    /// The git directory, where the filter leaves its marks.
    dir: PathBuf,
}

impl HeldRead {
    /// Of the worktree `at`.
    pub(super) fn of(at: &Path) -> Self {
        let common = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
        let dir = PathBuf::from(git(at, &common).trim());
        std::fs::write(at.join("filtered"), "").unwrap();
        git(at, &["add", "filtered"]);
        git(at, &["commit", "-qm", "filtered"]);
        let (begun, ends) = (dir.join("read-begun"), dir.join("read-ends"));
        // It ends with its volume too, which takes the marks away.
        let filter = format!(
            "if mkdir '{0}' 2>/dev/null; then while [ -d '{0}' ] && [ ! -e '{1}' ]; do sleep 0.02; done; fi; cat",
            begun.display(),
            ends.display()
        );
        git(at, &["config", "filter.held.clean", &filter]);
        std::fs::create_dir_all(dir.join("info")).unwrap();
        std::fs::write(dir.join("info/attributes"), "filtered filter=held\n").unwrap();
        // Another time of writing than the index has: `git status` compares the content.
        let file = std::fs::File::options()
            .write(true)
            .open(at.join("filtered"));
        file.unwrap()
            .set_modified(std::time::SystemTime::UNIX_EPOCH)
            .unwrap();
        Self { dir }
    }

    /// Wait until the held read is under way.
    pub(super) async fn begins(&self) {
        let begun = self.dir.join("read-begun");
        until("what is unsaved is read", async || begun.is_dir()).await;
    }
}

impl Drop for HeldRead {
    fn drop(&mut self) {
        let _ = std::fs::write(self.dir.join("read-ends"), "");
    }
}

/// What is unsaved in a worktree is read until [`Self::ends`]: `git status` opens two files of what is ignored, one
/// after the other, and waits at each for somebody who writes it. Nothing gives up on the read before,
/// in a stand of [`Stand::with_slow_reads`].
pub(super) struct SlowRead {
    /// `core.excludesFile`, which it opens first.
    first: PathBuf,
    /// `info/exclude`.
    second: PathBuf,
}

impl SlowRead {
    /// Of the worktree `at`, where the git of the test has nothing more to do.
    pub(super) fn of(at: &Path) -> Self {
        let common = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
        let info = Path::new(git(at, &common).trim()).join("info");
        std::fs::create_dir_all(&info).unwrap();
        let (first, second) = (info.join("exclude-first"), info.join("exclude"));
        git(
            at,
            &["config", "core.excludesFile", first.to_str().unwrap()],
        );
        for file in [&first, &second] {
            let _ = std::fs::remove_file(file);
            let made = std::process::Command::new("mkfifo").arg(file).status();
            assert!(made.unwrap().success());
        }
        Self { first, second }
    }

    /// Whoever opens `file` goes on, once somebody does.
    async fn opened(file: &Path) {
        use std::os::unix::fs::OpenOptionsExt as _;
        let mut open = std::fs::OpenOptions::new();
        // Refused while nobody reads.
        open.write(true).custom_flags(libc::O_NONBLOCK);
        until("what is unsaved is read", async || open.open(file).is_ok()).await;
    }

    /// Wait until the read is under way.
    pub(super) async fn begins(&self) {
        Self::opened(&self.first).await;
    }

    /// The read goes on, which was waiting since [`Self::begins`].
    pub(super) async fn ends(self) {
        Self::opened(&self.second).await;
    }
}

impl Drop for SlowRead {
    fn drop(&mut self) {
        for file in [&self.first, &self.second] {
            let mut open = std::fs::OpenOptions::new();
            let waits = open.read(true).write(true).open(file);
            let _ = std::fs::remove_file(file);
            let _ = std::fs::write(file, "");
            drop(waits);
        }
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

/// #2956 US5.1, US5.2, own US2.1: a held worker gives its place to another start, and 40 days later the same
/// conversation goes on in the same workspace. The links of the stand have no TLS: that a daemon whose
/// certificate expired links again is in `orchestrator_tls/returning.rs`.
#[tokio::test(flavor = "multi_thread")]
async fn held_worker_gives_its_place_and_resumes_on_its_files() {
    let (stand, office) = Stand::with_clean_office(Turns::Hang).await;
    stand.places(2);
    let (row, task) = stand.in_its_turn(&office).await;
    let session = stand.session(&row).await;
    let at = stand.worktree(&row);
    std::fs::write(at.join("mine"), "").unwrap();
    git(&at, &["add", "mine"]);
    git(&at, &["commit", "-qm", "mine"]);
    let head = git(&at, &["rev-parse", "HEAD"]);
    std::fs::write(at.join("later"), "").unwrap();
    git(&at, &["add", "later"]);
    git(&at, &["stash"]);
    std::fs::write(at.join("draft"), "").unwrap();
    let next = stand.enqueue(&office, "two").await;

    stand.order("hold_task", &task).await;
    let away = stand.is_away(&row).await;
    assert_eq!((away.state, away.over), (WorkerState::Running, None));
    assert_eq!(away.instance, row.instance);
    let unsaved = away.unsaved.unwrap();
    for left in ["draft", "mine", "stash"] {
        assert!(unsaved.contains(left), "{left}: {unsaved}");
    }
    let pod = shown(&stand, &office, &row.unit).await;
    assert_eq!(pod["without_pod"]["since"], json!(away.away_since), "{pod}");
    assert!(pod["without_pod"]["last_active"].is_i64(), "{pod}");
    assert_ne!(pod["can_discard"], true, "{pod}");
    let told = stand.task(&office, &task).await["worker"].clone();
    assert_eq!(told["pod"], "kept files, no place", "{told}");
    assert_eq!(told["state"], "stopped", "{told}");

    stand.start_of(&office, &next).await;
    let other = stand.row_when(&next, |w| w.briefed).await;
    stand.order("hold_task", &next).await;
    stand.is_away(&other).await;
    assert_eq!(stand.listener.there(), 1, "the coordinator's");

    std::fs::remove_file(at.join("argv-record")).unwrap();
    stand.leaps(40 * 24 * 3600).await;
    stand.order("resume_task", &task).await;
    let back = |w: &WorkerRecord| w.pod == PodAt::Present;
    let back = stand.row_that(&row.unit, "its pod is back", back).await;
    assert_eq!((back.wanted_since, back.away_since), (None, None));
    until("it works again", async || stand.in_turn(&row)).await;
    assert_eq!(stand.session(&row).await, session);
    let argv = crate::structured::record(&at, "argv-record");
    assert!(argv.contains("--resume"), "{argv}");
    assert!(at.join("draft").exists());
    assert_eq!(git(&at, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&at, &["stash", "list"]).lines().count(), 1);
    assert!(stand
        .events_since(&office)
        .await
        .iter()
        .all(|e| e == "worker_started"));
    assert!(stand.listener.most() <= 2, "{}", stand.listener.most());
}

impl Stand {
    /// The worker of `row` is parked no more: its session went on and was told why. The board looks at the
    /// sessions every few seconds and takes some looks for it, more than one wait of a test on a busy machine.
    pub(super) async fn is_parked_no_more(&self, row: &WorkerRecord) {
        let started = std::time::Instant::now();
        while self.unit(row).await.is_parked() {
            let waited = started.elapsed();
            assert!(
                waited < Duration::from_secs(90),
                "it does not go on: {:?}",
                self.unit(row).await
            );
            self.passes(6).await;
        }
    }

    /// A task whose worker runs in the only place that is left, beside the coordinator's.
    pub(super) async fn takes_the_place(
        &self,
        office: &Office,
        title: &str,
    ) -> (WorkerRecord, String) {
        let task = self.enqueue(office, title).await;
        self.start_of(office, &task).await;
        let row = self.row_when(&task, |w| w.briefed).await;
        until("its turn ended", async || !self.in_turn(&row)).await;
        (row, task)
    }

    /// The worker of `row`, whose `task` asks for it, waits for the place of its pod alone.
    async fn waits_for_place(&self, office: &Office, row: &WorkerRecord, task: &str) {
        let wanted = |w: &WorkerRecord| w.pod == PodAt::Away && w.wanted_since.is_some();
        let waits = self
            .row_that(&row.unit, "it waits for a place", wanted)
            .await;
        assert_eq!((waits.attempts, waits.by_hand), (0, false));
        let item = self.task(office, task).await;
        assert_eq!(item["waiting"], json!({"cause": "machine"}), "{item}");
        assert_eq!(item["worker"]["state"], "waiting_for_room", "{item}");
        let pod = shown(self, office, &row.unit).await;
        let back = &pod["without_pod"]["coming_back"];
        assert_eq!(back, "waiting_for_room", "{pod}");
    }
}

/// #2956 US5.3, US5.7: a resume without a free place waits for slot and place, spends no attempt, goes
/// after a coordinator that waits, and before a new start.
#[tokio::test(flavor = "multi_thread")]
async fn resume_without_a_place_waits_and_spends_no_attempt() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    stand.places(2);
    let (row, task) = stand.at_work(&office).await;
    stand.order("hold_task", &task).await;
    stand.is_away(&row).await;
    let (other, blocks_it) = stand.takes_the_place(&office, "two").await;
    let later = stand.enqueue(&office, "later").await;

    stand.order("resume_task", &task).await;
    stand.waits_for_place(&office, &row, &task).await;
    let item = stand.task(&office, &task).await;
    assert_eq!(
        item["holds_slot"], false,
        "neither without the other: {item}"
    );
    // The next place is a waiting coordinator's.
    let mut ws = stand.api.client().await;
    let second = super::create(&mut ws, 1, "second", &[A]).await;
    super::runtime_when(&mut ws, &second, |v| !v["cause"].is_null()).await;
    stand.order("hold_task", &blocks_it).await;
    stand.is_away(&other).await;
    super::runtime_when(&mut ws, &second, |v| v["state"] == "running").await;
    stand.waits_for_place(&office, &row, &task).await;

    stand.places(3);
    let refused = stand
        .call(&office, "start_task", json!({"task": later}))
        .await;
    if let Err(refused) = refused {
        assert_eq!(refused.code, "no_capacity");
    } else {
        panic!("a new start went before a worker that comes back");
    }
    stand.is_back(&row).await;
    until("its slot is there too", async || {
        stand.task(&office, &task).await["holds_slot"] == true
    })
    .await;
    assert!(stand.listener.most() <= 3, "{}", stand.listener.most());
}

/// #2968 FR-004: a worker that still starts keeps its slot and its pod with no free place left.
#[tokio::test(flavor = "multi_thread")]
async fn a_starting_worker_keeps_its_slot_without_a_free_place() {
    let (stand, office) = Stand::with_office().await;
    stand.places(2);
    let silent = NoAnswer::of(&stand);
    let task = stand.enqueue(&office, "one").await;
    stand.start_of(&office, &task).await;
    let clones = |w: &WorkerRecord| w.step == Some(StartStep::Clone);
    stand.row_when(&task, clones).await;
    stand.some_looks().await;
    let item = stand.task(&office, &task).await;
    assert_eq!(
        (&item["phase"], &item["holds_slot"]),
        (&json!("plan"), &json!(true))
    );
    drop(silent);
    stand.row_when(&task, |w| w.briefed).await;
}

/// #2956 US5.5, US5.6, FR-011: a task that is closed on hold ends without a pod: its unsaved work is kept
/// and told, and without any its volume goes.
#[tokio::test(flavor = "multi_thread")]
async fn closed_on_hold_keeps_and_reports_the_work() {
    for draft in [true, false] {
        let (stand, office) = Stand::with_clean_office(Turns::End).await;
        let (row, task) = stand.briefed(&office).await;
        let at = stand.worktree(&row);
        if draft {
            std::fs::write(at.join("draft"), "").unwrap();
        }
        stand.order("hold_task", &task).await;
        let away = stand.is_away(&row).await;
        assert_eq!(away.unsaved.is_some(), draft);
        let closed = stand.close(&office, &row).await;
        if draft {
            assert_eq!(closed["pod"], "kept", "{closed}");
            assert_eq!(stand.kept_told(&office).await.len(), 1);
            assert_eq!(stand.workers().await[0].pod, PodAt::Away);
            assert!(at.join("draft").exists());
        } else {
            stand.nothing_left(&office).await;
            assert!(!at.exists());
            assert!(stand.kept_told(&office).await.is_empty());
        }
    }
}

/// #2956 US5.5: removing the coordinator of a held worker shows its unsaved work first, and then
/// removes it with its files.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_worker_goes_with_its_coordinator_after_its_loss_is_shown() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.briefed(&office).await;
    let at = stand.worktree(&row);
    std::fs::write(at.join("draft"), "").unwrap();
    stand.order("hold_task", &task).await;
    stand.is_away(&row).await;
    let mut ws = stand.api.client().await;
    let mut remove = json!({"id":1,"type":"remove_coordinator","coordinator":office.coordinator,
        "accept_loss":[]});
    let shown = ws.ask(remove.clone()).await;
    assert_eq!(shown["type"], "loss_confirmation", "{shown}");
    assert!(shown["workers"][0]["unsaved"].to_string().contains("draft"));
    assert!(at.join("draft").exists());
    remove["accept_loss"] = json!([row.unit]);
    let removed = ws.ask(remove).await;
    assert_eq!(removed["type"], "coordinator_runtime", "{removed}");
    stand.all_removed().await;
    assert!(!at.exists());
}

/// US2.2, FR-004: the pod of a held worker that cannot be reached goes after the bound with what is
/// unsaved unknown, which marks no task and clears a mark, told once.
#[tokio::test(flavor = "multi_thread")]
async fn unreachable_held_worker_is_put_away_after_the_bound() {
    for told in [true, false] {
        let (stand, office) = Stand::with_clean_office(Turns::End).await;
        let (row, task) = stand.at_work(&office).await;
        let session = stand.session(&row).await;
        if told {
            stand.stays_away(&row).await;
            let item = stand.task(&office, &task).await;
            assert_eq!(blocks(&item), ["unreachable"], "{item}");
        } else {
            stand.goes_away(&row).await;
        }
        // The hold comes while nobody can stop the worker.
        stand.order("hold_task", &task).await;
        if !told {
            stand.some_looks().await;
            assert_eq!(stand.workers().await[0].pod, PodAt::Present, "not yet");
            stand.leaps(181).await;
        }
        let away = stand.is_away(&row).await;
        assert_eq!(away.state, WorkerState::Running);
        assert!(away.unsaved.unwrap().contains("unknown"));
        let item = stand.task(&office, &task).await;
        assert!(blocks(&item).is_empty(), "{item}");
        let both = ["worker_unreachable", "worker_put_away"];
        let events = stand.events_since(&office).await;
        assert_eq!(events, if told { &both[..] } else { &[] });
        until("it is parked", async || stand.unit(&row).await.is_parked()).await;

        stand.order("resume_task", &task).await;
        stand.is_back(&row).await;
        stand.is_parked_no_more(&row).await;
        assert_eq!(stand.session(&row).await, session);
    }
}

/// FR-009: after the third failed attempt a worker of an open task has neither slot nor place, its task
/// is BLOCKED and told once, and **Start session** brings it back with three new attempts.
#[tokio::test(flavor = "multi_thread")]
async fn third_failed_come_back_holds_neither_slot_nor_place() {
    let (stand, office) = Stand::clean_with(Duration::from_secs(1)).await;
    let (row, task) = stand.at_work(&office).await;
    let (daemon, session) = (row.instance.clone().unwrap(), stand.session(&row).await);
    stand.order("hold_task", &task).await;
    stand.is_away(&row).await;
    stand.listener.play_for(&daemon, Play::HoldBack);
    stand.order("resume_task", &task).await;
    let failed = |w: &WorkerRecord| w.pod == PodAt::Away && w.attempts == 3;
    let gave_up = stand.row_that(&row.unit, "it gave up", failed).await;
    assert_eq!(
        (gave_up.state, gave_up.wanted_since),
        (WorkerState::Running, None)
    );
    until("its task is blocked without a slot", async || {
        let item = stand.task(&office, &task).await;
        blocks(&item) == ["worker_failed"] && item["holds_slot"] == false
    })
    .await;
    stand.some_looks().await;
    assert_eq!(stand.unit(&row).await.record.state, UnitState::Failed);
    assert_eq!(stand.blocked_told(&office).await, 1);
    assert_eq!(
        stand.workers().await[0].pod,
        PodAt::Away,
        "nothing asks for it"
    );
    let pod = shown(&stand, &office, &row.unit).await;
    assert_eq!(pod["cause"], "worker.pod.not_online", "{pod}");

    let stand = stand.restart().await;
    stand.listener.play_for(&daemon, Play::Run);
    stand.settle().await;
    let started = start_session(&stand, &row.unit).await;
    assert_eq!(started["type"], "ok", "{started}");
    let back = stand.is_back(&row).await;
    assert_eq!((back.attempts, back.cause), (0, None));
    stand.is_parked_no_more(&row).await;
    let item = stand.task(&office, &task).await;
    assert!(
        blocks(&item).is_empty() && item["holds_slot"] == true,
        "{item}"
    );
    assert_eq!(stand.session(&row).await, session);
}

/// FR-006: the pods of held and of parked workers that an earlier version kept are given back.
#[tokio::test(flavor = "multi_thread")]
async fn held_and_parked_workers_of_before_give_their_pods_back() {
    for held in [true, false] {
        let (stand, office) = Stand::with_clean_office(Turns::End).await;
        let (row, before) = if held {
            let (row, _) = stand.at_work(&office).await;
            let hold = "UPDATE queue_tasks SET holds_slot = 0, on_hold_at = 1, \
                        on_hold_by = '{\"user\":\"u1\",\"name\":\"ann\"}', orders = 1";
            (row, hold)
        } else {
            // The pod that its user asked for, as if nobody had.
            let (row, _) = stand.with_pull_request(&office).await;
            stand.is_away(&row).await;
            start_session(&stand, &row.unit).await;
            stand.is_back(&row).await;
            (row, "UPDATE worker_pods SET by_hand = 0, active_at = NULL")
        };
        std::fs::write(stand.worktree(&row).join("draft"), "").unwrap();
        let stand = stand.restart_after(before).await;
        stand.settle().await;
        let away = stand.is_away(&row).await;
        assert_eq!(away.state, WorkerState::Running);
        assert!(away.unsaved.unwrap().contains("draft"));
    }
}

/// FR-004: a held worker whose task is resumed while what it has unsaved is still read works on in the pod
/// that it has.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_resumed_while_its_work_is_read_keeps_its_pod() {
    let (stand, office) = Stand::with_slow_reads().await;
    let (row, task) = stand.at_work(&office).await;
    let slow = SlowRead::of(&stand.worktree(&row));
    // A pod that is given back would be seen.
    stand.listener.lingers(true);
    stand.order("hold_task", &task).await;
    slow.begins().await;
    stand.order("resume_task", &task).await;
    until("it goes on", async || {
        let item = stand.task(&office, &task).await;
        item["on_hold"].is_null() && item["holds_slot"] == true
    })
    .await;
    slow.ends().await;
    stand.some_looks().await;
    assert_eq!(stand.workers().await[0].pod, PodAt::Present);
    stand.is_parked_no_more(&row).await;
    assert_eq!(stand.workers().await[0].pod, PodAt::Present);
    assert_eq!(stand.listener.there(), 2);
}

/// FR-004: a held worker with another session on its daemon, one that it started itself and that is quiet at
/// its prompt, gives its pod back too.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_worker_with_a_second_idle_session_gives_its_pod_back() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    let session = stand.session(&row).await;
    let state = stand.state_of(row.instance.as_ref().unwrap());
    let at = stand.worktree(&row);
    let project = state.catalog_snapshot().projects[0].path.clone();
    let new = NewSession {
        project: &project,
        worktree_dir: at.file_name().unwrap().to_str().unwrap(),
        cwd: &at,
        cli: AiCli::ClaudeCode,
        structured: Some(true),
        additional: Additional::Yes,
        parameters: None,
        standing: Standing::worker(Depth(1)),
    };
    let (_, typed) = create_session_with_prompt(&state, new, None).await.unwrap();
    typed.unwrap();
    state.broadcast_catalog();
    drop(state);
    until("both are quiet", async || {
        let mut feed = stand.api.client().await;
        let shown = feed.ask(json!({"id": 1, "type": "subscribe"})).await;
        let shown = shown["snapshot"]["sessions"].as_array().unwrap().clone();
        let own = shown.iter().find(|s| s["id"] == session.as_str());
        let at = own.map(|s| s["location_id"].clone());
        let quiet = |s: &&Value| {
            Some(&s["location_id"]) == at.as_ref()
                && (s["state"] == "idle" || s["state"] == "waiting")
        };
        shown.iter().filter(quiet).count() == 2
    })
    .await;

    stand.order("hold_task", &task).await;
    let away = stand.is_away(&row).await;
    assert_eq!(away.state, WorkerState::Running);
    assert_eq!(stand.listener.there(), 1, "the coordinator's");
}

/// Spec *Concurrency*: a hold and a resume in quick succession, also over a restart, never give two pods
/// on the same files, and the last order counts.
#[tokio::test(flavor = "multi_thread")]
async fn two_orders_in_quick_succession_never_give_two_pods() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    let daemon = row.instance.clone().unwrap();
    stand.listener.lingers(true);
    stand.order("hold_task", &task).await;
    let leaves = |w: &WorkerRecord| w.pod == PodAt::Suspending;
    stand.row_that(&row.unit, "its pod ends", leaves).await;
    stand.order("resume_task", &task).await;
    let stand = stand.restart().await;
    stand.settle().await;
    stand.some_looks().await;
    assert_eq!(
        stand.workers().await[0].pod,
        PodAt::Suspending,
        "its pod is still there"
    );
    let item = stand.task(&office, &task).await;
    assert_eq!(item["holds_slot"], false, "{item}");
    stand.listener.lingers(false);
    stand.is_back(&row).await;
    assert_eq!(stand.listener.there(), 2);

    // A hold during the come-back ends that.
    stand.order("hold_task", &task).await;
    stand.is_away(&row).await;
    stand.listener.play_for(&daemon, Play::HoldBack);
    stand.order("resume_task", &task).await;
    let comes = |w: &WorkerRecord| w.pod == PodAt::Resuming;
    stand.row_that(&row.unit, "it comes back", comes).await;
    stand.order("hold_task", &task).await;
    let away = stand.is_away(&row).await;
    assert_eq!((away.wanted_since, away.attempts), (None, 0));
    stand.some_looks().await;
    assert_eq!(stand.workers().await[0].pod, PodAt::Away);
    assert!(stand.listener.most() <= 2, "{}", stand.listener.most());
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
