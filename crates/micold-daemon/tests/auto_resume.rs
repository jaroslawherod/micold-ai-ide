//! #2383 (FR-010, FR-011, SC-003): after a daemon restart the sessions that were running resume on
//! their own, bounded, throttled after an OOM kill, and flagged when an OOM kill took them.
//!
//! A "restart" is a new `DaemonState` over a catalog loaded from the files the previous one wrote,
//! with nothing shut down in between (the SIGKILL case): what survives is what reached the disk.
//! The launcher is a recorder, so no AI CLI is needed; the sweep, the planner, the durable attempt
//! counter and the run record are the real ones.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use micold_core::platform::memory::{MemoryError, MemoryEvents, MemorySnapshot, MemorySource};
use micold_core::platform::settings::JsonFileSettingsStore;
use micold_core::sessions::session::{AiCli, Session, SessionId, SessionLabel, SessionLifecycle};
use micold_core::sessions::session::{SessionLocation, TerminalMode};
use micold_core::workspaces::project::{Availability, Project};
use micold_core::workspaces::store::{JsonFileStore, ProjectStore};
use micold_core::workspaces::workspace::Workspace;
use micold_daemon::platform::catalog::Catalog;
use micold_daemon::platform::state::DaemonState;
use micold_daemon::sessions::resume::{
    any_waiting, launch_resume, pass, run_waiting, startup, Launch, LaunchFuture, ResumeConfig,
};

fn id(n: u128) -> SessionId {
    SessionId::from_uuid(uuid::Uuid::from_u128(n))
}

fn load(store: &Path) -> Catalog {
    Catalog::load(
        Box::new(JsonFileStore::at(store.join("projects.json"))),
        Box::new(JsonFileSettingsStore::at(store.join("settings.json"))),
    )
}

/// A store holding `ids` as AI-CLI sessions under `project`, each marked running (as a start does).
fn seed(store: &Path, project: &Path, ids: &[SessionId]) {
    let sessions: Vec<Session> = ids
        .iter()
        .map(|i| {
            Session::restored(
                *i,
                SessionLocation::Default,
                SessionLabel::Named("S".into()),
                TerminalMode::AiCli,
                AiCli::ClaudeCode,
            )
        })
        .collect();
    let mut by_project = BTreeMap::new();
    by_project.insert(project.to_path_buf(), sessions);
    JsonFileStore::at(store.join("projects.json"))
        .save(&Workspace {
            projects: vec![Project::new(
                project.to_path_buf(),
                false,
                Availability::Available,
            )],
            active: Some(project.to_path_buf()),
            sessions: by_project,
            worktree_names: BTreeMap::new(),
            ..Default::default()
        })
        .unwrap();
    let mut catalog = load(store);
    for i in ids {
        catalog.mark_session_running(*i);
    }
}

/// The restarted daemon: the catalog as the files hold it, presented as the startup does.
fn restart(store: &Path) -> Arc<DaemonState> {
    let mut catalog = load(store);
    catalog.present_interrupted_resumable(|_, _, _, _| true);
    Arc::new(DaemonState::new(catalog))
}

fn session(state: &DaemonState, i: SessionId) -> Session {
    state
        .sessions_for_resume()
        .into_iter()
        .find(|s| s.id == i)
        .expect("session")
}

struct Source(Option<MemorySnapshot>);

impl MemorySource for Source {
    fn snapshot(&self) -> Result<MemorySnapshot, MemoryError> {
        self.0.clone().ok_or(MemoryError::Unavailable)
    }
}

fn snap(available_mib: u64, oom_kill: u64) -> MemorySnapshot {
    MemorySnapshot {
        limit_mib: 6144,
        current_mib: 6144 - available_mib,
        reclaimable_mib: 0,
        available_mib,
        percent_used: 50,
        events: MemoryEvents {
            oom_kill,
            ..MemoryEvents::default()
        },
        taken_at: 0,
    }
}

/// A launcher that records what it was asked to start and reports it started.
fn recorder() -> (
    Arc<Mutex<Vec<SessionId>>>,
    impl Fn(SessionId) -> LaunchFuture + Sync,
) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    let launch = move |i: SessionId| {
        log.lock().unwrap().push(i);
        Box::pin(async { true }) as LaunchFuture
    };
    (seen, launch)
}

async fn sweep(
    state: &Arc<DaemonState>,
    config: ResumeConfig,
    source: &Source,
    dir: Option<&Path>,
    launch: Launch<'_>,
) -> (bool, usize) {
    startup(state, config, source, dir, launch).await
}

#[tokio::test]
async fn three_running_sessions_resume_with_the_same_ids_after_a_kill() {
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let ids = [id(3), id(1), id(2)];
    seed(store.path(), project.path(), &ids);
    let state = restart(store.path());
    let (seen, launch) = recorder();
    sweep(
        &state,
        ResumeConfig::default(),
        &Source(None),
        None,
        &launch,
    )
    .await;
    assert_eq!(*seen.lock().unwrap(), vec![id(1), id(2), id(3)]);
    // One launch is on disk for each, before anything else happened.
    for i in ids {
        assert_eq!(session(&restart(store.path()), i).resume_attempts, 1);
    }
}

#[tokio::test]
async fn a_user_stopped_session_is_not_resumed() {
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    seed(store.path(), project.path(), &[id(1), id(2)]);
    load(store.path()).mark_session_stopped(id(2));
    let state = restart(store.path());
    let (seen, launch) = recorder();
    sweep(
        &state,
        ResumeConfig::default(),
        &Source(None),
        None,
        &launch,
    )
    .await;
    assert_eq!(*seen.lock().unwrap(), vec![id(1)]);
}

#[tokio::test]
async fn a_planned_shutdown_resumes_too() {
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    seed(store.path(), project.path(), &[id(1)]);
    load(store.path())
        .mark_sessions_interrupted(&[id(1)])
        .unwrap();
    let state = restart(store.path());
    let (seen, launch) = recorder();
    sweep(
        &state,
        ResumeConfig::default(),
        &Source(None),
        None,
        &launch,
    )
    .await;
    assert_eq!(*seen.lock().unwrap(), vec![id(1)]);
}

#[tokio::test]
async fn a_restart_loop_stops_after_three_attempts_and_the_session_is_failed() {
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    seed(store.path(), project.path(), &[id(1)]);
    let (seen, launch) = recorder();
    for _ in 0..3 {
        let state = restart(store.path());
        sweep(
            &state,
            ResumeConfig::default(),
            &Source(None),
            None,
            &launch,
        )
        .await;
        // The daemon is killed right after the launch: nothing else is written.
    }
    assert_eq!(seen.lock().unwrap().len(), 3);
    let state = restart(store.path());
    sweep(
        &state,
        ResumeConfig::default(),
        &Source(None),
        None,
        &launch,
    )
    .await;
    assert_eq!(seen.lock().unwrap().len(), 3, "exactly three launches");
    assert!(matches!(
        session(&state, id(1)).lifecycle,
        SessionLifecycle::Failed { .. }
    ));
    // And the next restart does not try again.
    let state = restart(store.path());
    sweep(
        &state,
        ResumeConfig::default(),
        &Source(None),
        None,
        &launch,
    )
    .await;
    assert_eq!(seen.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn the_attempt_maximum_can_be_overridden() {
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    seed(store.path(), project.path(), &[id(1)]);
    let config = ResumeConfig {
        enabled: true,
        max_attempts: 1,
    };
    let (seen, launch) = recorder();
    for _ in 0..3 {
        sweep(&restart(store.path()), config, &Source(None), None, &launch).await;
    }
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn switched_off_the_sweep_resumes_nothing_and_the_default_is_on() {
    assert!(ResumeConfig::default().enabled);
    assert_eq!(ResumeConfig::default().max_attempts, 3);
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    seed(store.path(), project.path(), &[id(1)]);
    let config = ResumeConfig {
        enabled: false,
        max_attempts: 3,
    };
    let (seen, launch) = recorder();
    sweep(&restart(store.path()), config, &Source(None), None, &launch).await;
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_oom_kill_flags_the_sessions_and_the_flag_survives_a_restart_until_a_normal_end() {
    let (store, project, data) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    seed(store.path(), project.path(), &[id(1)]);
    std::fs::write(data.path().join("memory-last.json"), "{\"oom_kill\":1}\n").unwrap();
    let (_, launch) = recorder();
    let source = Source(Some(snap(4000, 2)));
    let (lost, _) = sweep(
        &restart(store.path()),
        ResumeConfig::default(),
        &source,
        Some(data.path()),
        &launch,
    )
    .await;
    assert!(lost);
    assert!(
        session(&restart(store.path()), id(1)).lost_to_oom,
        "survives a second restart"
    );
    // A normal end clears it.
    let mut catalog = load(store.path());
    catalog.supervise_session_exit(
        id(1),
        micold_daemon::sessions::supervision::ExitOutcome::Clean,
    );
    assert!(!session(&restart(store.path()), id(1)).lost_to_oom);
}

#[tokio::test]
async fn after_an_oom_kill_sessions_wait_for_memory_and_start_one_at_a_time() {
    let (store, project, data) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    seed(store.path(), project.path(), &[id(1), id(2)]);
    std::fs::write(data.path().join("memory-last.json"), "{\"oom_kill\":0}\n").unwrap();
    let state = restart(store.path());
    let (seen, launch) = recorder();
    // Under the threshold: nothing starts, both are queued and shown waiting.
    let low = Source(Some(snap(500, 1)));
    let (_, waiting) = sweep(
        &state,
        ResumeConfig::default(),
        &low,
        Some(data.path()),
        &launch,
    )
    .await;
    assert_eq!(waiting, 2);
    assert!(seen.lock().unwrap().is_empty());
    assert_eq!(
        session(&state, id(1)).lifecycle,
        SessionLifecycle::WaitingForMemory
    );
    // A later sampler tick with memory to spare admits one.
    let plenty = snap(4000, 1);
    let outcome = pass(&state, Some(&plenty), true, 3, &launch).await;
    assert_eq!(outcome.started, vec![id(1)]);
    assert_eq!(outcome.waiting, vec![id(2)]);
}

#[tokio::test]
async fn a_launch_that_does_not_start_is_not_counted_as_started() {
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    seed(store.path(), project.path(), &[id(1)]);
    let state = restart(store.path());
    let launch = |_: SessionId| Box::pin(async { false }) as LaunchFuture;
    let outcome = pass(&state, None, false, 3, &launch).await;
    assert!(outcome.started.is_empty());
    // The attempt was spent before the launch was asked for.
    assert_eq!(session(&state, id(1)).resume_attempts, 1);
}

#[tokio::test]
async fn any_waiting_is_true_only_while_a_running_session_waits_for_memory() {
    let (store, project, data) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    seed(store.path(), project.path(), &[id(1)]);
    let state = restart(store.path());
    assert!(!any_waiting(&state));
    std::fs::write(data.path().join("memory-last.json"), "{\"oom_kill\":0}\n").unwrap();
    let (_, launch) = recorder();
    let low = Source(Some(snap(500, 1)));
    sweep(
        &state,
        ResumeConfig::default(),
        &low,
        Some(data.path()),
        &launch,
    )
    .await;
    assert!(any_waiting(&state));
}

#[tokio::test]
async fn the_production_launcher_reports_a_start_that_failed() {
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    seed(store.path(), project.path(), &[id(1)]);
    let state = restart(store.path());
    // The project directory is gone, so the start cannot succeed.
    drop(project);
    let launch = launch_resume(&state);
    assert!(!launch(id(1)).await);
}

#[tokio::test]
async fn the_waiting_loop_ends_once_no_session_waits() {
    let (store, project, data) = (
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    seed(store.path(), project.path(), &[id(1)]);
    std::fs::write(data.path().join("memory-last.json"), "{\"oom_kill\":0}\n").unwrap();
    let state = restart(store.path());
    let (_, launch) = recorder();
    let low = Source(Some(snap(500, 1)));
    sweep(
        &state,
        ResumeConfig::default(),
        &low,
        Some(data.path()),
        &launch,
    )
    .await;
    assert!(any_waiting(&state));
    // Memory frees up; the production launcher cannot start here, so the budget runs out and the
    // session settles, which ends the loop.
    drop(project);
    let source: Box<dyn MemorySource> = Box::new(Source(Some(snap(4000, 1))));
    tokio::time::timeout(
        std::time::Duration::from_secs(30),
        run_waiting(
            Arc::clone(&state),
            ResumeConfig::default(),
            source,
            std::time::Duration::from_millis(1),
        ),
    )
    .await
    .expect("the loop ends");
    assert!(!any_waiting(&state));
}

#[test]
fn the_catalog_refuses_resume_changes_to_unknown_or_wrong_state_sessions() {
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    seed(store.path(), project.path(), &[id(1)]);
    let mut catalog = load(store.path());
    // Unknown session.
    assert!(!catalog.give_up_resume(id(9), "spent".into(), 3));
    assert!(!catalog.queue_resume(id(9)));
    assert_eq!(catalog.flag_lost_to_oom(&[id(9)]), 0);
    assert!(catalog.begin_resume_attempt(id(9)).is_none());
    // A session that is not interrupted-resumable is not queued.
    assert!(!catalog.queue_resume(id(1)));
}

#[test]
fn flagging_twice_changes_nothing_the_second_time_and_a_reset_is_written() {
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    seed(store.path(), project.path(), &[id(1)]);
    let mut catalog = load(store.path());
    assert_eq!(catalog.flag_lost_to_oom(&[id(1)]), 1);
    assert_eq!(catalog.flag_lost_to_oom(&[id(1)]), 0);
    let _ = catalog.begin_resume_attempt(id(1));
    catalog.give_up_resume(id(1), "spent".into(), 1);
    // A counter at 0 needs no write; a raised one goes back to 0 on disk.
    catalog.reset_resume_attempts(id(1));
    let state = restart(store.path());
    assert_eq!(session(&state, id(1)).resume_attempts, 0);
}

/// #2383 US4 scenario 3: the user dismisses the marker. The flag clears, survives no restart, and
/// dismissing an unflagged or unknown session changes nothing.
#[test]
fn dismissing_the_marker_clears_the_flag_durably_and_is_a_no_op_otherwise() {
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    seed(store.path(), project.path(), &[id(1), id(2)]);
    let state = restart(store.path());
    assert_eq!(state.flag_lost_to_oom(&[id(1)]), 1);
    assert!(session(&restart(store.path()), id(1)).lost_to_oom);

    assert!(!state.dismiss_lost_to_oom(id(2)), "never flagged");
    assert!(!state.dismiss_lost_to_oom(id(9)), "unknown session");
    assert!(state.dismiss_lost_to_oom(id(1)));
    assert!(!state.dismiss_lost_to_oom(id(1)), "second dismiss");
    assert!(!session(&restart(store.path()), id(1)).lost_to_oom);
}

/// The sidebar reads both facts off the catalog snapshot: the marker and the waiting lifecycle.
#[test]
fn the_catalog_snapshot_carries_the_marker_and_the_waiting_state() {
    use micold_core::platform::protocol::messages::WireLifecycle;
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    seed(store.path(), project.path(), &[id(1), id(2)]);
    let state = restart(store.path());
    state.flag_lost_to_oom(&[id(1)]);
    state.queue_resume(id(2));
    let snapshot = state.catalog_snapshot();
    let rows: Vec<_> = snapshot.projects.iter().flat_map(|p| &p.sessions).collect();
    let row = |n| rows.iter().find(|s| s.id == id(n)).unwrap();
    assert!(row(1).lost_to_oom && !row(2).lost_to_oom);
    assert_eq!(row(2).lifecycle, WireLifecycle::WaitingForMemory);
    assert_ne!(row(1).lifecycle, WireLifecycle::WaitingForMemory);
}

/// A dismissal whose write fails still clears the marker in memory and reports it (the warning is
/// the only trace): the projects file is made unwritable by replacing it with a directory.
#[test]
fn a_dismissal_that_cannot_be_saved_still_clears_the_marker() {
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    seed(store.path(), project.path(), &[id(1)]);
    let mut catalog = load(store.path());
    assert_eq!(catalog.flag_lost_to_oom(&[id(1)]), 1);
    let file = store.path().join("projects.json");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    assert!(catalog.persists() && file.is_dir());
    assert!(catalog.dismiss_lost_to_oom(id(1)));
    assert!(!catalog.dismiss_lost_to_oom(id(1)));
}

/// A restart whose presentation finds no conversation for `ids`: they stay `Idle`.
fn restart_without_conversations(store: &Path) -> Arc<DaemonState> {
    let mut catalog = load(store);
    catalog.present_interrupted_resumable(|_, _, _, _| false);
    Arc::new(DaemonState::new(catalog))
}

fn skip_of(state: &DaemonState, project: &Path, i: SessionId) -> Option<String> {
    state.resume_skips(project).get(&i).cloned()
}

#[tokio::test]
async fn a_running_session_left_down_says_why_no_conversation() {
    // #2479: it was running, the restart found nothing to resume, and nothing said so.
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    seed(store.path(), project.path(), &[id(1)]);
    let state = restart_without_conversations(store.path());
    let (seen, launch) = recorder();
    sweep(
        &state,
        ResumeConfig::default(),
        &Source(None),
        None,
        &launch,
    )
    .await;
    assert!(seen.lock().unwrap().is_empty());
    let why = skip_of(&state, project.path(), id(1)).expect("a reason");
    assert!(why.contains("conversation"), "{why}");
}

#[tokio::test]
async fn a_running_session_left_down_says_why_the_sweep_is_off() {
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    seed(store.path(), project.path(), &[id(1)]);
    let state = restart(store.path());
    let off = ResumeConfig {
        enabled: false,
        ..ResumeConfig::default()
    };
    let (_, launch) = recorder();
    sweep(&state, off, &Source(None), None, &launch).await;
    let why = skip_of(&state, project.path(), id(1)).expect("a reason");
    assert!(why.contains("auto_resume_on_restart"), "{why}");
}

#[tokio::test]
async fn a_resume_that_did_not_start_says_so_and_a_resumed_session_says_nothing() {
    let (store, project) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    seed(store.path(), project.path(), &[id(1), id(2)]);
    let state = restart(store.path());
    let launch = |i: SessionId| Box::pin(async move { i == id(2) }) as LaunchFuture;
    sweep(
        &state,
        ResumeConfig::default(),
        &Source(None),
        None,
        &launch,
    )
    .await;
    assert!(skip_of(&state, project.path(), id(1)).is_some());
    assert_eq!(skip_of(&state, project.path(), id(2)), None);
}
