//! The daemon's memory sampler (#2383, FR-012, FR-014).
//!
//! Every sample reads the cgroup through a [`MemorySource`], logs the non-zero deltas of the
//! `memory.events` counters under the target `crate::platform::memory`, pushes
//! [`DaemonMsg::Memory`] to every client when the state changed, and keeps the last `oom_kill`
//! counter in `<data_dir>/memory-last.json` so a restart can tell an OOM kill from a clean stop
//! (research D10). A host without cgroup files reports `None` and logs it once per process
//! lifetime. Nothing here holds the daemon's state lock while it reads a file.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use micold_core::platform::memory::{deltas, MemoryEvents, MemorySnapshot, MemorySource};
use micold_core::platform::protocol::messages::DaemonMsg;

use crate::platform::state::DaemonState;

/// The file under the data directory holding the last `oom_kill` counter seen.
pub const LAST_FILE: &str = "memory-last.json";

/// The last sample the daemon holds, for a new client and for `MemoryRequest`.
#[derive(Debug, Default)]
pub struct MemoryHub {
    /// `None` until the first sample; then the sample, itself `None` when unavailable.
    last: Mutex<Option<Option<MemorySnapshot>>>,
}

impl MemoryHub {
    /// The message that states the current memory, or `None` before the first sample.
    #[must_use]
    pub fn message(&self) -> Option<DaemonMsg> {
        let held = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        held.clone().map(|snapshot| DaemonMsg::Memory { snapshot })
    }

    /// The last sample held, `None` before the first one or when memory is unavailable (the start
    /// gate, spec 2449, reads this: it judges the cgroup the daemon itself runs in).
    #[must_use]
    pub fn snapshot(&self) -> Option<MemorySnapshot> {
        let held = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        held.clone().flatten()
    }

    /// Hold `next`; true when it differs in `percent_used`, `events` or availability from the one
    /// held (or none was held yet).
    pub fn replace(&self, next: &Option<MemorySnapshot>) -> bool {
        let mut held = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        let changed = match (&*held, next) {
            (None, _) => true,
            (Some(None), None) => false,
            (Some(Some(a)), Some(b)) => a.percent_used != b.percent_used || a.events != b.events,
            _ => true,
        };
        *held = Some(next.clone());
        changed
    }
}

/// One sampler: the source, the counters it last saw, and whether it has logged "unavailable".
pub struct Sampler {
    source: Box<dyn MemorySource>,
    state: Arc<DaemonState>,
    last_events: Option<MemoryEvents>,
    stored_kill: Option<u64>,
    dir: Option<PathBuf>,
    unavailable_logged: bool,
}

impl Sampler {
    /// A sampler reading `source` and pushing through `state`, keeping its counter under `dir`.
    #[must_use]
    pub fn new(
        source: Box<dyn MemorySource>,
        state: Arc<DaemonState>,
        dir: Option<PathBuf>,
    ) -> Self {
        let stored_kill = dir.as_deref().and_then(read_last);
        Self {
            source,
            state,
            last_events: None,
            stored_kill,
            dir,
            unavailable_logged: false,
        }
    }

    /// Take one sample: log the deltas, push a changed state, persist the counter. Blocking (it
    /// reads files), so a caller on the runtime runs it off the async threads.
    pub fn tick(&mut self) {
        let snapshot = match self.source.snapshot() {
            Ok(s) => Some(s),
            Err(e) => {
                if !self.unavailable_logged {
                    self.unavailable_logged = true;
                    tracing::info!(target: "micold_daemon::memory", reason = %e, "memory figures are unavailable");
                }
                None
            }
        };
        if let Some(s) = &snapshot {
            self.log_deltas(&s.events);
            self.keep_counter(s.events.oom_kill);
        }
        if self.state.memory().replace(&snapshot) {
            self.state.broadcast(DaemonMsg::Memory { snapshot });
        }
    }

    fn log_deltas(&mut self, now: &MemoryEvents) {
        let base = self.last_events.unwrap_or_else(|| MemoryEvents {
            oom_kill: self.stored_kill.unwrap_or(now.oom_kill),
            ..*now
        });
        if self.last_events.is_none() && self.stored_kill.is_some_and(|k| k > now.oom_kill) {
            tracing::info!(target: "micold_daemon::memory", "the oom_kill counter is below the stored one: the cgroup was recreated");
        }
        let d = deltas(&base, now);
        if d.oom != 0 || d.oom_kill != 0 || d.max != 0 {
            tracing::info!(
                target: "micold_daemon::memory",
                "oom={} oom_kill={} max={}",
                d.oom,
                d.oom_kill,
                d.max
            );
        }
        self.last_events = Some(*now);
    }

    fn keep_counter(&mut self, oom_kill: u64) {
        if self.stored_kill == Some(oom_kill) {
            return;
        }
        self.stored_kill = Some(oom_kill);
        if let Some(dir) = &self.dir {
            if let Err(e) = write_last(dir, oom_kill) {
                tracing::warn!(target: "micold_daemon::memory", error = %e, "the oom_kill counter could not be kept");
            }
        }
    }
}

/// The `oom_kill` counter kept by an earlier run, when the file is there and readable.
#[must_use]
pub fn read_last(dir: &Path) -> Option<u64> {
    let text = std::fs::read_to_string(dir.join(LAST_FILE)).ok()?;
    serde_json::from_str::<serde_json::Value>(&text)
        .ok()?
        .get("oom_kill")?
        .as_u64()
}

fn write_last(dir: &Path, oom_kill: u64) -> std::io::Result<()> {
    let tmp = dir.join(format!("{LAST_FILE}.tmp"));
    std::fs::write(&tmp, format!("{{\"oom_kill\":{oom_kill}}}\n"))?;
    std::fs::rename(&tmp, dir.join(LAST_FILE))
}

/// Run the sampler every `interval` until the daemon exits. The interval is the caller's to clamp
/// (`micold_core::platform::memory::sample_interval`).
pub fn spawn(mut sampler: Sampler, interval: Duration) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            let ran = tokio::task::spawn_blocking(move || {
                sampler.tick();
                sampler
            })
            .await;
            match ran {
                Ok(back) => sampler = back,
                Err(e) => {
                    tracing::warn!(target: "micold_daemon::memory", error = %e, "the memory sampler stopped");
                    return;
                }
            }
        }
    })
}
