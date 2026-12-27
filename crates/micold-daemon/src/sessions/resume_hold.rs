//! A worker's sessions kept from working (#2996 research R5): what a second start in the same pod
//! would resume waits for the orchestrator, and so does every turn once it asks for that. The pod may
//! be about to be replaced by one of another size. Nobody's setting passes through here (FR-037).

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use micold_core::coordination::work_order::CAP_WORKER_HOLD;

use crate::platform::config_load;
use crate::platform::state::DaemonState;

/// Whether the daemon of the configuration file `config`, which started `starts` times in its pod,
/// holds its resume: at a first start the pod has the values in force, since nothing lets it start
/// before (research R2), and without its count nobody could say what the start followed.
#[must_use]
pub fn holds(config: &Path, starts: Option<u64>) -> bool {
    starts.is_some_and(|starts| starts > 1) && config_load::worker_file(config).hold_resume
}

/// The daemon is linked to an orchestrator whose verdict `listed` its capabilities. One from before
/// #2996, as after a rollback, never answers a daemon that holds: its sessions go on at once.
pub async fn linked(state: &Arc<DaemonState>, listed: &BTreeSet<String>) {
    if state.turns_held() && !listed.contains(CAP_WORKER_HOLD) {
        tracing::info!("the orchestrator does not decide about held sessions: they go on");
        release(state).await;
    }
}

/// The sessions may work again.
pub async fn release(state: &Arc<DaemonState>) {
    let state = Arc::clone(state);
    let _ = tokio::task::spawn_blocking(move || state.release_turns()).await;
}
