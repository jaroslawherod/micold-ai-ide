//! Start-up wiring of the session domain into the server: when what was running resumes (#2383,
//! #2479, #2996).

use std::sync::Arc;

use crate::platform::server::memory_source;
use crate::platform::state::DaemonState;

/// What the structured sessions' stdout readers report to the input driver (#941, #3218).
pub(super) type InputFeed =
    crate::sessions::plan_usage::Feed<crate::sessions::structured::InputReport>;

/// Keep the sessions from resuming when this is another start in the same pod and the
/// configuration says to wait for the orchestrator (#2996).
pub(super) fn hold_resume_on_another_start(state: &DaemonState, starts: Option<u64>) {
    let settings = crate::platform::settings::current();
    let config = settings.config_path.as_deref();
    if config.is_some_and(|config| crate::sessions::resume_hold::holds(config, starts)) {
        tracing::info!("another start in this pod: the orchestrator says when to resume");
        state.hold_resume();
    }
}

/// The binary's entry point for `hook-guard` (#2996); returns the process exit status.
pub(super) fn hook_guard(args: &[std::ffi::OsString]) -> i32 {
    crate::sessions::hook_guard::main(args)
}

/// Hand `state` who keeps the flows of the tasks in the data directory `data` (#3060).
pub(super) fn keep_task_flows(state: &DaemonState, data: &std::path::Path) {
    let flows = crate::coordination::task_flows::StoredFlows::installed(data);
    state.set_task_flows(Arc::new(flows));
}

/// Collect the token use of `state`'s sessions in `<data>/token-use` (#3141).
pub(super) fn keep_token_use(state: &DaemonState, data: &std::path::Path) {
    state.start_token_use(data, crate::sessions::token_use::collector::INTERVAL);
}

/// The binary's entry point for `token-use-check` (#3141); returns the process exit status.
pub(super) fn token_use_check(args: &[std::ffi::OsString]) -> i32 {
    crate::sessions::token_use::check::main(args)
}

/// Start the start-up script of the project's workers, if the pod was made with one (#2996).
pub(super) fn begin_startup_script(state: &Arc<DaemonState>) {
    use crate::sessions::startup_script::{begin, worker_file, TIME_LIMIT};
    if let Some(config) = &crate::platform::settings::current().config_path {
        let file = worker_file(config);
        begin(state, file, TIME_LIMIT);
    }
}

/// The orchestrator said to go on: the held sessions work again.
pub(super) async fn release_held_resume(state: &Arc<DaemonState>) {
    crate::sessions::resume_hold::release(state).await;
}

/// The startup resume sweep (#2383, FR-010): resume what was running, and keep planning for the
/// sessions queued behind the memory gate until none waits.
pub(super) async fn resume_after_restart(state: Arc<DaemonState>) {
    let held = state.turns_held() || state.script_runs();
    let config =
        crate::sessions::resume::ResumeConfig::from_settings(&crate::platform::settings::current());
    let source = memory_source();
    let launch = crate::sessions::resume::launch_resume(&state);
    let data_dir = micold_core::platform::paths::data_dir();
    // At once also when the pass has to wait for the orchestrator (#2996): the sampler rewrites what
    // it reads.
    let begun =
        crate::sessions::resume::begin(&state, config, source.as_ref(), data_dir.as_deref());
    let Some(oom_lost) = begun else {
        return;
    };
    let all = state.sessions_for_resume().into_iter();
    let due: Vec<_> = all.filter(|s| s.was_running).map(|s| s.id).collect();
    state.resume_after_script(&due);
    let resuming = async move {
        use crate::sessions::resume::first_pass;
        let waiting = first_pass(&state, config, source.as_ref(), oom_lost, &launch).await;
        keep_waiting(state, config, source, waiting);
    };
    if held {
        // Not awaited: the link that brings the answer comes up after it, and tells of the script.
        tokio::spawn(resuming);
    } else {
        resuming.await;
    }
}

/// Plan again for the `waiting` sessions that are queued behind the memory gate, if any.
fn keep_waiting(
    state: Arc<DaemonState>,
    config: crate::sessions::resume::ResumeConfig,
    source: Box<dyn micold_core::platform::memory::MemorySource>,
    waiting: usize,
) {
    if waiting > 0 {
        tracing::info!(waiting, "sessions wait for memory before they resume");
        tokio::spawn(crate::sessions::resume::run_waiting(
            state,
            config,
            source,
            micold_core::platform::memory::sample_interval(None),
        ));
    }
}

/// The resume sweep for sessions restored after the startup one (#2479); those it queues behind the
/// memory gate are left to a loop of its own.
pub(super) async fn resume_restored(state: Arc<DaemonState>) {
    let config =
        crate::sessions::resume::ResumeConfig::from_settings(&crate::platform::settings::current());
    let source = memory_source();
    let launch = crate::sessions::resume::launch_resume(&state);
    let waiting =
        crate::sessions::resume::after_restore(&state, config, source.as_ref(), &launch).await;
    keep_waiting(state, config, source, waiting);
}
