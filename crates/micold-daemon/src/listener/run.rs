//! The listener's loop (research D4, D5, FR-016): renew the Lease every [`RENEW_SECS`]; while it
//! leads, reconcile on every watch wake-up, when an instance asked to be requeued, and at least
//! every [`RESYNC`]. A follower only renews; it reconciles nothing.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Notify;
use tokio::time::Instant;

use super::executor::{Executor, RESYNC};
use super::lease::{try_lead, LeaseApi, RENEW_SECS};

/// One listener replica.
pub struct Listener {
    /// The reconciler.
    pub exec: Executor,
    /// The Lease that picks the one reconciler.
    pub lease: Arc<dyn LeaseApi>,
    /// This replica's holder identity (the pod name).
    pub identity: String,
    /// Woken by the instance watch.
    pub wake: Arc<Notify>,
}

/// The renew interval.
pub const RENEW: Duration = Duration::from_secs(RENEW_SECS);

impl Listener {
    /// One step at wall time `now_secs`: whether this replica leads, and when it should reconcile
    /// next (`None` when it does not lead). `due` says the pass is due; a leader that is not due
    /// only renews.
    pub async fn step(&self, now_secs: u64, due: bool) -> Option<Option<Duration>> {
        if !try_lead(self.lease.as_ref(), &self.identity, now_secs).await {
            return None;
        }
        if !due {
            return Some(None);
        }
        // Renew between instances: a pass longer than the lease must not outlive leadership.
        let pass = self
            .exec
            .reconcile_while(|| {
                let lease = self.lease.clone();
                let identity = self.identity.clone();
                let now = (self.exec.wall_secs)();
                Box::pin(async move { try_lead(lease.as_ref(), &identity, now).await })
            })
            .await;
        match pass {
            Ok(None) => None,
            Ok(Some(next)) => Some(Some(next)),
            Err(e) => {
                tracing::warn!("listener: reconcile failed: {e}");
                Some(Some(RENEW))
            }
        }
    }

    /// Runs until the process ends.
    pub async fn run(&self) {
        let mut next_pass = Instant::now();
        let mut woken = false;
        loop {
            let due = woken || Instant::now() >= next_pass;
            match self.step((self.exec.wall_secs)(), due).await {
                None => next_pass = Instant::now(),
                Some(Some(wait)) => next_pass = Instant::now() + wait.min(RESYNC),
                Some(None) => {}
            }
            let renew_at = Instant::now() + RENEW;
            woken = tokio::select! {
                () = tokio::time::sleep_until(renew_at.min(next_pass)) => false,
                () = self.wake.notified() => true,
            };
        }
    }
}
