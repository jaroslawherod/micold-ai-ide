//! #2904 end to end (T024, T031): a real orchestrator and the worker's real daemon over their real
//! link. A worker that died gives its place up, and takes it back whichever way it runs again.

use micold_core::fleet::worker_file::WorkerFile;
use micold_core::sessions::occupancy::Additional;
use micold_core::sessions::session::SessionId;
use micold_core::sessions::terminal::LaunchMode;
use micold_daemon::workspaces::ops;

use super::away::blocks;
use super::worker_tuning_e2e::{daemon_process, processes_in};
use super::*;

/// How long a mark may take: two looks at the sessions, ten seconds apart, and a slow machine.
const LOOKS: Duration = Duration::from_secs(90);

impl Stand {
    /// The item of `task` once `holds` holds of it. The clock goes on as time does.
    async fn item_when(
        &self,
        office: &Office,
        task: &str,
        what: &str,
        holds: impl Fn(&Value) -> bool,
    ) -> Value {
        let started = std::time::Instant::now();
        loop {
            let item = self.task(office, task).await;
            if holds(&item) {
                return item;
            }
            assert!(started.elapsed() < LOOKS, "{what}: {item}");
            tokio::time::sleep(Duration::from_secs(1)).await;
            self.later(1);
        }
    }

    /// The item of `task` gives its place up fifteen minutes after `cause` marked it, and not before.
    async fn gives_its_place_up(&self, office: &Office, task: &str, cause: &str) {
        let marked = |item: &Value| blocks(item) == [cause];
        let item = self.item_when(office, task, cause, marked).await;
        assert_eq!(item["holds_slot"], true, "{item}");
        self.leaps(900).await;
        let released = |item: &Value| item["slot_released"] == true;
        let item = self.item_when(office, task, "released", released).await;
        assert_eq!(item["holds_slot"], false, "{item}");
        assert_eq!(blocks(&item), [cause], "{item}");
    }

    /// The item of `task` has no mark, and its place again.
    async fn has_its_place_again(&self, office: &Office, task: &str) {
        let back = |item: &Value| blocks(item).is_empty() && item["holds_slot"] == true;
        let item = self.item_when(office, task, "it is back", back).await;
        assert_eq!(item["slot_released"], false, "{item}");
    }

    /// Whether the run of the only worker's session is stored.
    async fn knows_a_run(&self) -> bool {
        read(self.dir(), |db| {
            let count = sqlx::query_scalar("SELECT COUNT(*) FROM units WHERE seen_run IS NOT NULL");
            let count: Result<i64, _> = db.block_on(count.fetch_one(db.pool())).unwrap();
            count.unwrap() == 1
        })
        .await
    }

    /// The unit of the only worker failed, as after its last restart.
    async fn fails(&self) {
        self.sql("UPDATE units SET state = 'failed'").await;
    }
}

/// US1 scenario 1, US2 scenario 1, US3 scenario 1: the session of a worker ends, and a user starts it
/// from its card.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_worker_frees_its_place_and_a_restart_from_its_card_takes_it_back() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    let at = stand.worktree(&row);
    let session = stand.session(&row).await;
    let state = stand.state_of(row.instance.as_ref().unwrap());
    let stopped = ops::stop_session(&state, SessionId::from_uuid(session.parse().unwrap()));
    assert!(stopped.await.unwrap());
    stand
        .gives_its_place_up(&office, &task, "worker_stopped")
        .await;

    let mut ws = stand.api.client().await;
    let ask = json!({"id": 1, "type": "start_worker_session", "unit": row.unit});
    let started = ws.ask(ask).await;
    assert_eq!(started["type"], "ok", "{started}");
    stand.has_its_place_again(&office, &task).await;
    assert_eq!(crate::structured::starts(&at), 2);
    assert_eq!(stand.session(&row).await, session);
}

/// US2 scenario 2: a failed worker that is started again on its daemon, between two looks at the
/// sessions, was never seen down. Its daemon tells the start.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_worker_restarted_on_its_daemon_unseen_loses_its_mark() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    let session = SessionId::from_uuid(stand.session(&row).await.parse().unwrap());
    stand.fails().await;
    stand
        .gives_its_place_up(&office, &task, "worker_failed")
        .await;

    let state = stand.state_of(row.instance.as_ref().unwrap());
    // The clock leapt over the time in which the orchestrator opens its watch on the daemon.
    // A client that stays is that watch; a single ask is over by then.
    until("its daemon is watched", async || {
        let there = state.client_count() > 0;
        tokio::time::sleep(Duration::from_secs(1)).await;
        there && state.client_count() > 0
    })
    .await;
    // The sessions are looked at in the first two of every ten seconds of the clock, which stands.
    let past = u64::try_from(stand.now() % 10).unwrap();
    stand.later((14 - past) % 10);
    assert!(ops::stop_session(&state, session).await.unwrap());
    let started = ops::start_session(&state, session, LaunchMode::Resume, Additional::No);
    assert!(started.await.unwrap());
    stand.has_its_place_again(&office, &task).await;
}

/// US2 scenario 2: the daemon of a failed worker is another process and resumed its session before it
/// linked, so nobody was told of a start.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_worker_resumed_by_a_new_daemon_process_loses_its_mark() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    let at = stand.worktree(&row);
    let daemon = row.instance.as_ref().unwrap();
    stand.fails().await;
    let marked = |item: &Value| blocks(item) == ["worker_failed"];
    stand.item_when(&office, &task, "failed", marked).await;

    stand.listener.kill(daemon);
    stand.goes_offline(daemon).await;
    let pod = tempfile::tempdir().unwrap();
    let _process = daemon_process(&stand, &row, pod.path(), &WorkerFile::of(None));
    until("it resumes by itself", async || {
        crate::structured::starts(&at) == 2
    })
    .await;
    stand.has_its_place_again(&office, &task).await;
}

/// #3266: a failed worker that is started again while no watch is open on its daemon, here while the
/// orchestrator is down, was told to nobody. Its session is another run when it is next seen.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_worker_restarted_while_no_watch_is_open_loses_its_mark() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    let session = SessionId::from_uuid(stand.session(&row).await.parse().unwrap());
    let state = stand.state_of(row.instance.as_ref().unwrap());
    // Its watch, which opens within moments of the start, has seen the run it is about to fail in.
    until("its run is noted", async || stand.knows_a_run().await).await;
    stand.fails().await;
    stand
        .gives_its_place_up(&office, &task, "worker_failed")
        .await;

    let clock = Arc::clone(&stand.clock);
    let (dir, listener, templates) = stand.stop().await;
    assert!(ops::stop_session(&state, session).await.unwrap());
    let started = ops::start_session(&state, session, LaunchMode::Resume, Additional::No);
    assert!(started.await.unwrap());
    let stand = Stand::on_clock(dir, listener, templates, None, clock).await;
    stand.has_its_place_again(&office, &task).await;
}

/// US3 scenarios 2 and 6: a failed worker may still have a live session, which the restart ends. Two
/// users who ask at once leave one.
#[tokio::test(flavor = "multi_thread")]
async fn two_users_who_restart_a_failed_worker_with_a_live_session_leave_one() {
    let (stand, office) = Stand::with_clean_office(Turns::End).await;
    let (row, task) = stand.at_work(&office).await;
    let at = std::fs::canonicalize(stand.worktree(&row)).unwrap();
    let one = processes_in(&at);
    assert!(!one.is_empty());
    stand.fails().await;
    let marked = |item: &Value| blocks(item) == ["worker_failed"];
    stand.item_when(&office, &task, "failed", marked).await;

    let (mut ann, mut ben) = (stand.api.client().await, stand.api.client().await);
    let ask = json!({"id": 1, "type": "start_worker_session", "unit": row.unit});
    let answers = tokio::join!(ann.ask(ask.clone()), ben.ask(ask));
    let answers = [answers.0, answers.1];
    assert!(answers.iter().any(|a| a["type"] == "ok"), "{answers:?}");
    stand.has_its_place_again(&office, &task).await;
    until("one session is left", async || {
        processes_in(&at).len() == one.len()
    })
    .await;
    let left = processes_in(&at);
    assert!(left.iter().all(|p| !one.contains(p)), "the old one runs on");
}
