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
use std::time::{Duration, Instant};

use micold_core::platform::memory::{
    deltas, Measured, MemoryEvents, MemorySnapshot, MemorySource, Meter,
};
use micold_core::platform::protocol::messages::DaemonMsg;
use micold_core::platform::unix_time::unix_secs;

use crate::platform::state::DaemonState;

/// The file under the data directory holding the last `oom_kill` counter seen.
pub const LAST_FILE: &str = "memory-last.json";

/// The file in the pod's `tmp` volume that counts the starts of its daemon (#2996): the volume goes
/// with the pod, and stays when only the container starts again.
pub const STARTS_FILE: &str = "micold-daemon-starts";

/// The last sample the daemon holds, for a new client and for `MemoryRequest`.
#[derive(Debug)]
pub struct MemoryHub {
    /// `None` until the first sample; then the sample, itself `None` when unavailable.
    last: Mutex<Option<Option<MemorySnapshot>>>,
    /// What the daemon tells its orchestrator of it (#2996).
    measured: Mutex<Measured>,
}

impl Default for MemoryHub {
    /// The hub of a daemon whose process begins now.
    fn default() -> Self {
        Self {
            last: Mutex::default(),
            measured: Mutex::new(Measured {
                process_started_at: Some(unix_secs()),
                ..Measured::default()
            }),
        }
    }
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

    /// What was measured since the process began.
    #[must_use]
    pub fn measured(&self) -> Measured {
        *self.measured.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The daemon runs in a pod and has started there `starts` times.
    pub fn started_in_pod(&self, starts: Option<u64>) {
        let mut held = self.measured.lock().unwrap_or_else(PoisonError::into_inner);
        held.pod_starts = starts;
    }

    /// The daemon keeps its sessions from working, or no more (#2996).
    pub fn set_resume_held(&self, is: bool) {
        let mut held = self.measured.lock().unwrap_or_else(PoisonError::into_inner);
        held.resume_held = is.then_some(true);
    }

    /// Hold what a sample `measured`, beside what is known of the process itself.
    fn measure(&self, measured: Measured) {
        let mut held = self.measured.lock().unwrap_or_else(PoisonError::into_inner);
        *held = Measured {
            process_started_at: held.process_started_at,
            pod_starts: held.pod_starts,
            resume_held: held.resume_held,
            ..measured
        };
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

/// Count one more start of the daemon in the pod whose `tmp` volume is `tmp`: how many there are
/// now, or `None` when it cannot be kept.
#[must_use]
pub fn count_start(tmp: &Path) -> Option<u64> {
    let file = tmp.join(STARTS_FILE);
    let before = match std::fs::read_to_string(&file) {
        // One that cannot be understood was written by an earlier start.
        Ok(text) => text.trim().parse::<u64>().unwrap_or(1),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
        Err(_) => return None,
    };
    let starts = before.saturating_add(1);
    std::fs::write(&file, format!("{starts}\n")).ok()?;
    Some(starts)
}

/// The free space, in MiB, of the volume that holds `dir`.
fn free_mib(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt as _;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    // SAFETY: `path` is a NUL-terminated string and `stat` a zeroed `statvfs`, which the call fills
    // and keeps no pointer to; it is read only when the call succeeded.
    let stat = unsafe {
        let mut stat: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(path.as_ptr(), &mut stat) == 0).then_some(stat)?
    };
    Some((stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64) / (1024 * 1024))
}

/// One sampler: the source, the counters it last saw, and whether it has logged "unavailable".
pub struct Sampler {
    source: Box<dyn MemorySource>,
    state: Arc<DaemonState>,
    last_events: Option<MemoryEvents>,
    stored_kill: Option<u64>,
    dir: Option<PathBuf>,
    unavailable_logged: bool,
    meter: Meter,
    /// What [`Meter`] counts its intervals from.
    began: Instant,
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
            meter: Meter::default(),
            began: Instant::now(),
        }
    }

    /// Take one sample: log the deltas, push a changed state, persist the counter. Blocking (it
    /// reads files), so a caller on the runtime runs it off the async threads.
    pub fn tick(&mut self) {
        self.tick_at(self.began.elapsed(), unix_secs());
    }

    /// [`Self::tick`] at `at`, any monotonic time, which is `wall` in Unix seconds.
    pub fn tick_at(&mut self, at: Duration, wall: u64) {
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
        let cpu = self.source.cpu();
        let disk_free_mib = self.dir.as_deref().and_then(free_mib);
        self.state.memory().measure(Measured {
            disk_free_mib,
            ..self.meter.record(snapshot.as_ref(), cpu, at, wall)
        });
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
