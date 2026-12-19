//! The orchestrator's side of the coordinators' state-area backups (#2460 M4, FR-023, plan
//! *Design* 8, *storing*).
//!
//! The link hands each `CoordinatorAreaBundle` here without waiting on SQL. One pending slot per
//! sender and coordinator holds the latest frame not yet written (a newer frame replaces it), and
//! one orchestrator-wide writer task, woken by a `Notify`, writes the slots one at a time in the
//! order they were first filled. So a coordinator's frames are stored in the order they arrived,
//! never an older over a newer, and memory holds at most one bundle per coordinator and sender.
//! The writer keeps a bundle only from the daemon of the coordinator's current dedicated instance.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};

use super::db::coordinator_runtime::BackupRow;
use super::tokens::TokenService;

/// One frame as the link received it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Received {
    /// The sender's daemon id.
    pub daemon: String,
    /// The coordinator whose area it is.
    pub coordinator: String,
    /// The `state` commit.
    pub head: String,
    /// The bundle's size in bytes.
    pub size: u64,
    /// The bundle; `None` for an over-cap notice.
    pub bundle: Option<Vec<u8>>,
    /// When it arrived, unix seconds.
    pub received_at: i64,
}

/// Where a received frame is written. **Blocking**: it is called on a blocking thread.
pub trait BackupWriter: Send + Sync + 'static {
    /// Store `received` or drop it.
    fn write(&self, received: Received);
}

/// A pending slot's key: the sender and the coordinator.
type Slot = (String, String);

#[derive(Default)]
struct Pending {
    order: VecDeque<Slot>,
    frames: HashMap<Slot, Received>,
}

#[derive(Default)]
struct Inner {
    pending: Mutex<Pending>,
    wake: tokio::sync::Notify,
}

/// The pending backups and their one writer.
#[derive(Default)]
pub struct AreaBackups {
    inner: Arc<Inner>,
    writer: OnceLock<tokio::task::JoinHandle<()>>,
}

impl AreaBackups {
    /// Hand `received` to the writer: it replaces the frame still pending from the same sender for
    /// the same coordinator. The first call starts the writer task with `writer`; call it on the
    /// runtime.
    pub fn offer(&self, writer: &Arc<dyn BackupWriter>, received: Received) {
        {
            let mut pending = self.inner.pending.lock().unwrap_or_else(|e| e.into_inner());
            let slot = (received.daemon.clone(), received.coordinator.clone());
            if pending.frames.insert(slot.clone(), received).is_none() {
                pending.order.push_back(slot);
            }
        }
        self.writer
            .get_or_init(|| tokio::spawn(write_all(Arc::clone(&self.inner), Arc::clone(writer))));
        self.inner.wake.notify_one();
    }

    /// How many frames wait to be written.
    pub fn pending(&self) -> usize {
        self.inner
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .frames
            .len()
    }
}

impl Drop for AreaBackups {
    fn drop(&mut self) {
        if let Some(writer) = self.writer.get() {
            writer.abort();
        }
    }
}

/// The writer task: each pending frame, oldest slot first, one at a time.
async fn write_all(inner: Arc<Inner>, writer: Arc<dyn BackupWriter>) {
    loop {
        let next = {
            let mut pending = inner.pending.lock().unwrap_or_else(|e| e.into_inner());
            pending
                .order
                .pop_front()
                .and_then(|slot| pending.frames.remove(&slot))
        };
        match next {
            Some(received) => {
                let writer = Arc::clone(&writer);
                if let Err(e) = tokio::task::spawn_blocking(move || writer.write(received)).await {
                    tracing::warn!(error = %e, "a coordinator area backup was not written");
                }
            }
            None => inner.wake.notified().await,
        }
    }
}

impl BackupWriter for TokenService {
    fn write(&self, received: Received) {
        let store = &self.coordinator_runtime;
        let now = self.now();
        let written = match received.bundle {
            Some(bundle) => store.put_backup_from(
                &received.daemon,
                &BackupRow {
                    coordinator: received.coordinator.clone(),
                    head: received.head,
                    size: received.size,
                    bundle,
                    received_at: received.received_at,
                },
                now,
            ),
            None => store.mark_over_cap_from(&received.daemon, &received.coordinator, now),
        };
        match written {
            Ok(true) => {}
            Ok(false) => tracing::debug!(
                daemon = received.daemon,
                coordinator = received.coordinator,
                "an area backup not from the coordinator's current instance, dropped"
            ),
            Err(e) => tracing::warn!(
                coordinator = received.coordinator,
                error = %e,
                "a coordinator area backup was not stored"
            ),
        }
    }
}
