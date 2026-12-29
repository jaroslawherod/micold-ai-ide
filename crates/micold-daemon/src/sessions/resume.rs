//! The startup resume sweep (#2383, FR-010, FR-011, `contracts/resume.md`).
//!
//! After a restart the sessions that were running (`was_running`) come back on their own: the sweep
//! flags the ones an OOM kill took, plans with [`micold_core::sessions::resume::plan_resume`], spends one
//! resume launch per session **durably** before launching it, and queues the rest
//! (`WaitingForMemory`) until the memory gate lets them through. Everything is a pass over the
//! catalog: [`pass`] is one planning round, [`startup`] the first, [`run_waiting`] the later ones.

use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use micold_core::platform::memory::{MemorySnapshot, MemorySource};
use micold_core::sessions::occupancy::Additional;
use micold_core::sessions::resume::{give_up_reason, plan_resume};
use micold_core::sessions::session::{
    Session, SessionId, SessionLifecycle, MAX_RESTART_ATTEMPTS, RESTART_STABLE_AFTER,
};
use micold_core::sessions::terminal::LaunchMode;

use crate::platform::state::DaemonState;

/// What the sweep may do, from `daemon.auto_resume_on_restart` and `daemon.resume_max_attempts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResumeConfig {
    /// Whether the sweep runs at all.
    pub enabled: bool,
    /// Launches per session before it settles `Failed`.
    pub max_attempts: u8,
}

impl Default for ResumeConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_attempts: MAX_RESTART_ATTEMPTS,
        }
    }
}

impl ResumeConfig {
    /// The installed settings' values, defaults where absent.
    #[must_use]
    pub fn from_settings(settings: &crate::platform::settings::DaemonSettings) -> Self {
        let default = Self::default();
        Self {
            enabled: settings.auto_resume_on_restart.unwrap_or(default.enabled),
            max_attempts: settings.resume_max_attempts.unwrap_or(default.max_attempts),
        }
    }
}

/// Why a session the sweep tried to resume is still down (`list_sessions`, `resume`).
pub const REASON_LAUNCH_FAILED: &str =
    "the resume launch did not start it (see the session's failure reason, or its location is busy)";
/// Why a session that was running is left down with the sweep switched off.
pub const REASON_SWITCHED_OFF: &str = "daemon.auto_resume_on_restart is off";
/// Why a session that was running is left down with no conversation to resume.
pub const REASON_NO_CONVERSATION: &str =
    "no recorded conversation found for it (or its AI CLI's config directory could not be resolved), so there is nothing to resume";

/// Why a session that was running waits: it runs by its task's flow over several repositories (#3060).
pub const REASON_NO_REPOSITORIES: &str =
    "this daemon does not know yet where the repositories of its task are: the orchestrator names them for the session that works on the task now, which resumes then; one that was replaced, or was started beside it, stays down";

/// Record why each session that was running (`was_running`) and is not queued for a resume is left
/// down: the sweep is off, or the presentation found no conversation (it stayed `Idle`) (#2479).
fn note_skipped(state: &DaemonState, enabled: bool) {
    for s in state.sessions_for_resume() {
        if !s.was_running {
            continue;
        }
        if !enabled {
            state.note_resume_skip(s.id, REASON_SWITCHED_OFF);
        } else if s.lifecycle == SessionLifecycle::Idle {
            state.note_resume_skip(s.id, REASON_NO_CONVERSATION);
        }
    }
}

/// What the sweeps of one daemon run share (#2479): whether the restart followed an `oom_kill`, so
/// the sessions a stateless daemon restores later are planned as the startup sweep planned, and one
/// pass at a time, so two passes never plan the same session.
#[derive(Debug, Default)]
pub struct Sweeps {
    after_oom: AtomicBool,
    pass: tokio::sync::Mutex<()>,
    /// Restored and presented since the last [`after_restore`] took them.
    restored: std::sync::Mutex<Vec<SessionId>>,
    /// Whether a [`run_waiting`] loop runs: one per daemon, so the gate admits one at a time.
    waiting_loop: AtomicBool,
}

impl Sweeps {
    /// Hand `ids`, restored and presented just now, to the next [`after_restore`].
    pub fn restored(&self, ids: Vec<SessionId>) {
        if let Ok(mut pending) = self.restored.lock() {
            pending.extend(ids);
        }
    }

    fn take_restored(&self) -> Vec<SessionId> {
        self.restored
            .lock()
            .map(|mut p| std::mem::take(&mut *p))
            .unwrap_or_default()
    }
}

/// What a launcher returns: true when the session started.
pub type LaunchFuture = Pin<Box<dyn Future<Output = bool> + Send>>;

/// Starts one session; true when it started. Production: [`launch_resume`].
pub type Launch<'a> = &'a (dyn Fn(SessionId) -> LaunchFuture + Sync);

/// What one pass did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Launched (the attempt was written and the start was asked for).
    pub started: Vec<SessionId>,
    /// Queued as `WaitingForMemory`.
    pub waiting: Vec<SessionId>,
    /// Settled `Failed`.
    pub gave_up: Vec<SessionId>,
}

/// Whether the counter rose from `previous` (kept by the earlier run) to `current`.
#[must_use]
pub fn oom_rose(previous: Option<u64>, current: Option<u64>) -> bool {
    matches!((previous, current), (Some(p), Some(c)) if c > p)
}

/// The launcher the daemon uses: start `id` with `resume` under its gate, as the user's start
/// does but without clearing the budget the sweep spends.
pub fn launch_resume(state: &Arc<DaemonState>) -> impl Fn(SessionId) -> LaunchFuture + Sync {
    let state = Arc::clone(state);
    move |id| {
        let state = Arc::clone(&state);
        Box::pin(async move {
            let _serialized = crate::workspaces::ops::queue_for_gate(&state, id).await;
            let started = crate::workspaces::ops::start_holding_gate(
                &state,
                id,
                LaunchMode::Resume,
                Additional::default(),
            )
            .await
            .is_ok();
            if started {
                forget_attempts_when_stable(state, id);
            }
            started
        })
    }
}

/// A resumed session that is still up after [`RESTART_STABLE_AFTER`] has recovered: its resume
/// counter goes back to 0 (research D7). A daemon killed before then keeps the count.
fn forget_attempts_when_stable(state: Arc<DaemonState>, id: SessionId) {
    tokio::spawn(async move {
        tokio::time::sleep(RESTART_STABLE_AFTER).await;
        if state.is_hosted(id) {
            let _ = tokio::task::spawn_blocking(move || state.reset_resume_attempts(id)).await;
        }
    });
}

/// One planning round over the catalog: settle the given-up, queue the waiting, launch the rest.
/// `snapshot` is the memory now (`None` without cgroup files); `oom_lost` whether this restart
/// followed an `oom_kill`.
pub async fn pass(
    state: &Arc<DaemonState>,
    snapshot: Option<&MemorySnapshot>,
    oom_lost: bool,
    max_attempts: u8,
    launch: Launch<'_>,
) -> Outcome {
    pass_where(state, snapshot, oom_lost, max_attempts, launch, |_| true).await
}

/// [`pass`] acting only on the sessions `only` accepts; the plan still counts every live session.
async fn pass_where(
    state: &Arc<DaemonState>,
    snapshot: Option<&MemorySnapshot>,
    oom_lost: bool,
    max_attempts: u8,
    launch: Launch<'_>,
    only: impl Fn(&Session) -> bool,
) -> Outcome {
    let _one_at_a_time = state.sweeps().pass.lock().await;
    // Out-of-scope candidates are left out of the plan; the live sessions still count for the cap.
    // So is one that could not start yet: a try that is known to fail would spend its budget.
    let planned = |s: &Session| {
        if !micold_core::sessions::resume::is_candidate(s) {
            return true;
        }
        if !only(s) {
            return false;
        }
        let waits = state.awaits_repositories(s.id);
        if waits {
            state.note_resume_skip(s.id, REASON_NO_REPOSITORIES);
        }
        !waits
    };
    let sessions: Vec<Session> = state
        .sessions_for_resume()
        .into_iter()
        .filter(planned)
        .collect();
    let plan = plan_resume(&sessions, snapshot, oom_lost, max_attempts);
    let mut outcome = Outcome::default();
    for id in plan.give_up {
        let attempts = sessions
            .iter()
            .find(|s| s.id == id)
            .map_or(max_attempts, |s| s.resume_attempts);
        tracing::warn!(session = %id.0, attempts, "resume budget spent; not resuming");
        settle(state, id, attempts, max_attempts).await;
        outcome.gave_up.push(id);
    }
    for id in plan.wait {
        state.queue_resume(id);
        outcome.waiting.push(id);
    }
    for id in plan.start_now {
        let spend = Arc::clone(state);
        let spent = tokio::task::spawn_blocking(move || spend.begin_resume_attempt(id)).await;
        if !matches!(spent, Ok(Ok(()))) {
            tracing::error!(session = %id.0, "could not record the resume attempt; not launching");
            continue;
        }
        if launch(id).await {
            tracing::info!(session = %id.0, "resumed after the daemon restarted");
            outcome.started.push(id);
        } else {
            tracing::warn!(session = %id.0, "resume after the daemon restarted did not start");
            state.note_resume_skip(id, REASON_LAUNCH_FAILED);
        }
    }
    outcome
}

async fn settle(state: &Arc<DaemonState>, id: SessionId, attempts: u8, max_attempts: u8) {
    let state = Arc::clone(state);
    let reason = give_up_reason(max_attempts);
    let _ = tokio::task::spawn_blocking(move || state.give_up_resume(id, reason, attempts)).await;
}

/// The sweep at startup: flag the sessions an OOM kill took (when the counter rose over the one the
/// earlier run kept in `data_dir`), then take the first pass. Returns whether this restart followed
/// an OOM kill and how many sessions still wait. A disabled sweep does nothing.
pub async fn startup(
    state: &Arc<DaemonState>,
    config: ResumeConfig,
    source: &dyn MemorySource,
    data_dir: Option<&Path>,
    launch: Launch<'_>,
) -> (bool, usize) {
    let Some(oom_lost) = begin(state, config, source, data_dir) else {
        return (false, 0);
    };
    let waiting = first_pass(state, config, source, oom_lost, launch).await;
    (oom_lost, waiting)
}

/// What [`startup`] does at once: it says which sessions stay down, and flags those that an OOM kill
/// took. Whether there was one; `None` when the sweep is off.
pub fn begin(
    state: &DaemonState,
    config: ResumeConfig,
    source: &dyn MemorySource,
    data_dir: Option<&Path>,
) -> Option<bool> {
    if !config.enabled {
        tracing::info!("resume after a restart is off (daemon.auto_resume_on_restart)");
        note_skipped(state, false);
        return None;
    }
    note_skipped(state, true);
    let snapshot = source.snapshot().ok();
    let previous = data_dir.and_then(crate::platform::memory::read_last);
    let oom_lost = oom_rose(previous, snapshot.as_ref().map(|s| s.events.oom_kill));
    state.sweeps().after_oom.store(oom_lost, Ordering::Relaxed);
    if oom_lost {
        let ids: Vec<SessionId> = state
            .sessions_for_resume()
            .iter()
            .filter(|s| s.was_running)
            .map(|s| s.id)
            .collect();
        let flagged = state.flag_lost_to_oom(&ids);
        tracing::info!(
            flagged,
            "the previous run ended with an oom_kill; sessions flagged"
        );
    }
    Some(oom_lost)
}

/// The first pass of [`startup`], once the sessions may work (#2996): how many wait for memory.
pub async fn first_pass(
    state: &Arc<DaemonState>,
    config: ResumeConfig,
    source: &dyn MemorySource,
    oom_lost: bool,
    launch: Launch<'_>,
) -> usize {
    state.turns_free().await;
    let snapshot = source.snapshot().ok();
    let max = config.max_attempts;
    let outcome = pass(state, snapshot.as_ref(), oom_lost, max, launch).await;
    outcome.waiting.len()
}

/// The sweep for the sessions a stateless daemon restored from their records once their project
/// was served, after [`startup`] ran on a catalog that did not hold them yet (#2479). Plans them as
/// the startup sweep would have, with its `oom_kill` verdict, leaving the sessions that already
/// wait for memory to [`run_waiting`]. Returns how many wait; a disabled sweep only says why.
pub async fn after_restore(
    state: &Arc<DaemonState>,
    config: ResumeConfig,
    source: &dyn MemorySource,
    launch: Launch<'_>,
) -> usize {
    note_skipped(state, config.enabled);
    state.turns_free().await;
    let ids = state.sweeps().take_restored();
    if !config.enabled || ids.is_empty() {
        return 0;
    }
    let oom_lost = state.sweeps().after_oom.load(Ordering::Relaxed);
    if oom_lost {
        state.flag_lost_to_oom(&ids);
    }
    let restored = |s: &Session| ids.contains(&s.id);
    let snapshot = source.snapshot().ok();
    let outcome = pass_where(
        state,
        snapshot.as_ref(),
        oom_lost,
        config.max_attempts,
        launch,
        restored,
    )
    .await;
    outcome.waiting.len()
}

/// Whether any session waits for memory.
#[must_use]
pub fn any_waiting(state: &DaemonState) -> bool {
    state
        .sessions_for_resume()
        .iter()
        .any(|s| s.was_running && s.lifecycle == SessionLifecycle::WaitingForMemory)
}

/// Plan again every `interval` (the sampler's) until no session waits (contract step 4).
pub async fn run_waiting(
    state: Arc<DaemonState>,
    config: ResumeConfig,
    source: Box<dyn MemorySource>,
    interval: Duration,
) {
    let flag = &state.sweeps().waiting_loop;
    let Some(mut held) = WaitingLoop::take(flag) else {
        return;
    };
    let launch = launch_resume(&state);
    loop {
        run_waiting_once(&state, config, source.as_ref(), interval, &launch).await;
        drop(held);
        // A session queued after the last check, while the flag was still up, is ours.
        if !any_waiting(&state) {
            return;
        }
        match WaitingLoop::take(flag) {
            Some(again) => held = again,
            None => return,
        }
    }
}

/// The one [`run_waiting`] loop's hold on its flag. Dropping it lowers the flag, so a loop that
/// panics or is cancelled does not keep every later loop out.
struct WaitingLoop<'a>(&'a AtomicBool);

impl<'a> WaitingLoop<'a> {
    fn take(flag: &'a AtomicBool) -> Option<Self> {
        (!flag.swap(true, Ordering::SeqCst)).then_some(Self(flag))
    }
}

impl Drop for WaitingLoop<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

async fn run_waiting_once(
    state: &Arc<DaemonState>,
    config: ResumeConfig,
    source: &dyn MemorySource,
    interval: Duration,
    launch: Launch<'_>,
) {
    while any_waiting(state) {
        tokio::time::sleep(interval).await;
        state.turns_free().await;
        let snapshot = source.snapshot().ok();
        pass(state, snapshot.as_ref(), true, config.max_attempts, launch).await;
    }
}
