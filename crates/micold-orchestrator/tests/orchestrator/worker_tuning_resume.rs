//! What the orchestrator answers a daemon that started again in its pod and holds its resume (#2996
//! T060, FR-028, research R5), over their real link.

use micold_core::coordination::worker_resize::Resize;
use micold_core::fleet::daemon_instance::EndReason;
use micold_daemon::sessions::resume::{launch_resume, startup, ResumeConfig};

use super::resize::{after, up, FIRST, KILLED};
use super::*;

impl PlayedListener {
    /// The container of `daemon`'s pod starts again, for the `starts`th time: its daemon holds what
    /// it would resume, in the order of `server.rs`.
    pub(super) fn starts_again(&self, daemon: &str, starts: u64) {
        let home = self.home(daemon).expect("the daemon has a pod");
        let state = self.state_on(daemon, &home);
        state.present_interrupted_resumable_at_startup();
        state.memory().started_in_pod(Some(starts));
        state.hold_resume();
        let resuming = Arc::clone(&state);
        tokio::spawn(async move {
            let memory = micold_core::platform::memory::NoSource;
            let launch = launch_resume(&resuming);
            startup(&resuming, ResumeConfig::default(), &memory, None, &launch).await;
        });
        let linked = self.link(daemon, state);
        let mut pods = self.pods.lock().unwrap();
        pods.get_mut(daemon).expect("the daemon has a pod").daemon = Some(linked);
    }
}

impl Stand {
    /// The container of `row`'s pod ended and started again for the `starts`th time, while the
    /// listener says nothing new of its pod with 4Gi.
    async fn is_held(&self, row: &WorkerRecord, starts: u64) {
        self.says(row, up(FIRST, "4Gi"));
        self.goes_away(row).await;
        self.starts_again(row, starts).await;
    }

    async fn starts_again(&self, row: &WorkerRecord, starts: u64) {
        let daemon = row.instance.as_ref().unwrap();
        self.listener.starts_again(daemon, starts);
        self.settle().await;
    }

    fn holds(&self, row: &WorkerRecord) -> bool {
        self.state_of(row.instance.as_ref().unwrap()).turns_held()
    }

    /// It was told to go on: its session runs again in the same pod, without a word of it.
    async fn goes_on(&self, office: &Office, row: &WorkerRecord) {
        until("it may go on", async || !self.holds(row)).await;
        let at = self.worktree(row);
        until("its session runs", async || {
            crate::structured::starts(&at) == 2
        })
        .await;
        let back = self.resizes(row, Resize::None).await;
        assert_eq!(back.state, WorkerState::Running);
        self.some_looks().await;
        assert!(!self.is_suspended(row));
        let told = self.events_since(office).await;
        assert!(
            told.iter().all(|event| event == "worker_failed"),
            "{told:?}"
        );
    }
}

/// Rule 1: with the memory in force in its pod it goes on, whatever ended it, also for want of memory.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_worker_whose_pod_has_what_is_in_force_goes_on() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.at_work(&office).await;
    stand.project_has("4Gi", None);
    stand.is_held(&row, 2).await;
    stand.goes_on(&office, &row).await;
}

/// Rule 3, then rule 2: with a larger value waiting nobody lets it go while the reason is not known,
/// however long that takes and over a restart of the orchestrator; an end without a fault, once the
/// listener tells it, does.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_worker_waits_for_the_reason_without_a_time_limit() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    stand.project_has("8Gi", None);
    stand.is_held(&row, 2).await;
    let waits = stand.resizes(&row, Resize::Held).await;
    stand.leaps(500).await;
    let stand = stand.restart().await;
    stand.settle().await;
    stand.leaps(100_000).await;
    stand.some_looks().await;
    assert!(stand.holds(&row));
    let now = stand.workers().await.remove(0);
    assert_eq!((now.state, now.resize), (waits.state, Resize::Held));
    assert_eq!(stand.events_since(&office).await, Vec::<String>::new());
    assert!(super::away::blocks(&stand.task(&office, &task).await).is_empty());
    let shown = stand.diagnostics(&office, &row.unit).await;
    assert_eq!(shown["status"]["state"], "starting", "{shown}");
    let because = shown["resume_held"]["because"].as_str().unwrap();
    assert!(because.contains("not known yet why"), "{because}");

    let good = (EndReason::Other, 0);
    stand.says(&row, after(up(FIRST, "4Gi"), good, 1, stand.now()));
    stand.goes_on(&office, &row).await;
}

/// Rule 3: the end of an earlier restart says nothing of this one; a revert ends the wait.
#[tokio::test(flavor = "multi_thread")]
async fn a_reason_of_an_earlier_restart_does_not_count_and_a_revert_ends_the_wait() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.at_work(&office).await;
    stand.project_has("8Gi", None);
    stand.is_held(&row, 3).await;
    let fault = (EndReason::Error, 1);
    stand.says(&row, after(up(FIRST, "4Gi"), fault, 1, stand.now()));
    stand.resizes(&row, Resize::Held).await;
    stand.some_looks().await;
    assert!(stand.holds(&row));
    stand.project_has("4Gi", None);
    stand.goes_on(&office, &row).await;
}

/// Values that cannot be read decide nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_worker_waits_while_the_values_cannot_be_read() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.at_work(&office).await;
    stand.listener.settings.set_down(true);
    stand.is_held(&row, 2).await;
    stand.resizes(&row, Resize::Held).await;
    stand.some_looks().await;
    assert!(stand.holds(&row));
    let shown = stand.diagnostics(&office, &row.unit).await;
    let because = shown["resume_held"]["because"].as_str().unwrap();
    assert!(because.contains("could not be read"), "{because}");
    stand.listener.settings.set_down(false);
    stand.goes_on(&office, &row).await;
}

/// Rule 2: killed for want of memory while more is in force, it never resumes in that pod: it gets a
/// new one.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_worker_that_ran_out_of_memory_gets_a_new_pod() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.at_work(&office).await;
    let at = stand.worktree(&row);
    stand.project_has("8Gi", None);
    stand.is_held(&row, 2).await;
    stand.says(&row, after(up(FIRST, "4Gi"), KILLED, 1, stand.now()));
    until("it is suspended", async || stand.is_suspended(&row)).await;
    assert!(stand.holds(&row));
    assert_eq!(crate::structured::starts(&at), 1, "not in the old pod");
    stand.pod_ends(&row).await;
    until("its next pod may come", async || !stand.is_suspended(&row)).await;
    stand.pod_comes(&row, "8Gi").await;
    let back = stand.resizes(&row, Resize::None).await;
    assert_eq!(back.state, WorkerState::Running);
    assert_eq!(crate::structured::starts(&at), 2);
    let events = ["worker_failed", "worker_back"];
    assert_eq!(stand.events_since(&office).await, events);
}

/// A unit that is closed while its daemon holds, and a kept worker whose daemon starts again: nobody
/// decides about its size any more, so the daemon is released and its session can save the work.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_that_is_over_is_not_left_held() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, _) = stand.at_work(&office).await;
    std::fs::write(stand.worktree(&row).join("draft"), "").unwrap();
    stand.project_has("8Gi", None);
    stand.is_held(&row, 2).await;
    stand.resizes(&row, Resize::Held).await;
    assert_eq!(stand.close(&office, &row).await["pod"], "kept");
    until("it is released", async || !stand.holds(&row)).await;
    let kept = stand.resizes(&row, Resize::None).await;
    assert_eq!(kept.state, WorkerState::Kept);

    let daemon = row.instance.as_ref().unwrap();
    stand.listener.kill(daemon);
    stand.goes_offline(daemon).await;
    stand.starts_again(&row, 3).await;
    until("it is released again", async || !stand.holds(&row)).await;
    assert_eq!(stand.workers().await[0].state, WorkerState::Kept);
}

/// A daemon that starts again while its worker is still being made: it is released, and the start
/// goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_whose_daemon_holds_while_it_starts_gets_its_session() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    stand.listener.play(Play::HoldBack);
    let args = json!({"project": A, "branch": "feat/one"});
    stand.call(&office, "create_worktree", args).await.unwrap();
    let row = stand
        .worker_when("the pod is held back", |w| w.instance.is_some())
        .await;
    let daemon = row.instance.as_ref().unwrap();
    let pod = Pod {
        suspended: false,
        ended: false,
        home: tempfile::tempdir().unwrap(),
        daemon: None,
    };
    stand
        .listener
        .pods
        .lock()
        .unwrap()
        .insert(daemon.clone(), pod);
    stand.starts_again(&row, 2).await;
    stand.listener.play(Play::Run);
    let runs = stand
        .worker_when("the worker runs", |w| {
            w.state == WorkerState::Running && w.briefed
        })
        .await;
    assert_eq!((runs.attempts, runs.instance), (0, row.instance.clone()));
    assert!(!stand.holds(&row));
}

/// FR-029: a worker that the kill cut off in its turn gets its larger pod, is marked as cut off, and its
/// coordinator is told so once it is back and not while it waits; nothing takes the turn up again and
/// no attempt is spent.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_cut_off_by_a_kill_is_told_as_interrupted_once_it_has_its_larger_pod() {
    let (stand, office) = Stand::with_clean_office(Turns::Hang).await;
    let (row, task) = stand.in_its_turn(&office).await;
    stand.project_has("8Gi", None);
    stand.is_held(&row, 2).await;
    stand.says(&row, after(up(FIRST, "4Gi"), KILLED, 1, stand.now()));
    until("it is suspended", async || stand.is_suspended(&row)).await;
    stand.passes(40).await;
    assert_eq!(
        stand.events_since(&office).await,
        ["worker_failed"],
        "it is not back"
    );
    stand.pod_ends(&row).await;
    until("its next pod may come", async || !stand.is_suspended(&row)).await;
    stand.pod_comes(&row, "8Gi").await;
    let back = stand.resizes(&row, Resize::None).await;
    assert_eq!((back.state, back.attempts), (WorkerState::Running, 0));
    let worker = async || stand.task(&office, &task).await["worker"].clone();
    until("it is marked", async || {
        let now = worker().await;
        now["interrupted"] == true && now["state"] == "idle"
    })
    .await;
    let events = ["worker_failed", "worker_back", "worker_interrupted"];
    until("it is told", async || {
        stand.passes(8).await;
        stand.events_since(&office).await == events
    })
    .await;
    stand.passes(60).await;
    let told = stand.told_since(&office).await;
    assert_eq!(told.len(), 3, "{told:?}");
    assert_eq!(told[2].1["task"], json!(task));
    assert!(!stand.in_turn(&row), "nothing takes the turn up again");
    let shown = stand.diagnostics(&office, &row.unit).await;
    assert_eq!(shown["status"]["interrupted"], true, "{shown}");
}
