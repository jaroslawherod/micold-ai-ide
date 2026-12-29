//! What this daemon reports about its own headroom (#2452, M17 of #2286): the readings the start
//! gate takes, read from the daemon's own state, and the `DaemonFacts` built from them with the
//! same builder the gate's drift test checks.

use micold_core::fleet::facts::DaemonFacts;
use micold_core::sessions::start_gate::{MemoryFigures, Readings, StartGate};

use crate::platform::state::DaemonState;

/// The one minute load from the text of `/proc/loadavg`.
#[must_use]
pub fn parse_loadavg(text: &str) -> Option<f64> {
    text.split_whitespace().next()?.parse().ok()
}

/// The cores this process may run on (its CPU affinity), at least 1.
#[must_use]
pub fn affinity_cores() -> u64 {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: `set` is a zeroed `cpu_set_t` of the size passed; `sched_getaffinity` writes
        // within it and reads nothing else.
        let counted = unsafe {
            let mut set: libc::cpu_set_t = std::mem::zeroed();
            (libc::sched_getaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &mut set) == 0)
                .then(|| libc::CPU_COUNT(&set))
        };
        if let Some(cores) = counted.and_then(|n| u64::try_from(n).ok()) {
            return cores.max(1);
        }
    }
    std::thread::available_parallelism().map_or(1, |n| n.get() as u64)
}

/// The start gate's settings for `state`: its own `[session.start_gate]`.
#[must_use]
pub fn gate(state: &DaemonState) -> StartGate {
    state
        .config_current()
        .map(|config| config.session.start_gate)
        .unwrap_or_default()
}

/// The readings `state` gives the start gate right now.
#[must_use]
pub fn readings(state: &DaemonState) -> Readings {
    readings_with_load(
        state,
        std::fs::read_to_string(state.loadavg_path())
            .ok()
            .as_deref(),
    )
}

/// [`readings`] with the text of `/proc/loadavg` given (`None`: it could not be read).
fn readings_with_load(state: &DaemonState, loadavg: Option<&str>) -> Readings {
    let (live_workers, live_coordinators) = state.live_session_counts();
    Readings {
        memory: state.memory().snapshot().map(|m| MemoryFigures {
            limit_mib: m.limit_mib,
            available_mib: m.available_mib,
        }),
        load1: loadavg.and_then(parse_loadavg),
        cores: affinity_cores(),
        live_workers,
        live_coordinators,
    }
}

/// The report `state` sends its orchestrator: its readings with its own `[session.start_gate]`.
#[must_use]
pub fn facts(state: &DaemonState) -> DaemonFacts {
    DaemonFacts {
        git_author: state.has_own_author(),
        measured: state.memory().measured(),
        worker: state.worker_start().report(),
        ..DaemonFacts::from_readings(&readings(state), &gate(state))
    }
}

#[cfg(test)]
mod tests {
    use micold_core::platform::memory::{MemoryEvents, MemorySnapshot};

    use super::*;
    use crate::platform::catalog::Catalog;

    #[test]
    fn the_one_minute_load_is_the_first_field_of_proc_loadavg() {
        assert_eq!(parse_loadavg("0.52 0.40 0.35 1/234 5678\n"), Some(0.52));
        assert_eq!(parse_loadavg("garbage"), None);
        assert_eq!(parse_loadavg(""), None);
    }

    #[test]
    fn the_cores_are_the_affinity_set_and_at_least_one() {
        let cores = affinity_cores();
        assert!(cores >= 1);
        let allowed = std::thread::available_parallelism().map_or(1, |n| n.get() as u64);
        assert!(cores >= allowed, "{cores} < {allowed}");
    }

    /// FR-002: the report's readings are the gate's: the memory hub's snapshot, the live counts,
    /// the load and the cores.
    #[test]
    fn the_readings_are_the_ones_the_start_gate_reads() {
        let state = DaemonState::new(Catalog::ephemeral());
        state.memory().replace(&Some(MemorySnapshot {
            limit_mib: 13824,
            current_mib: 2000,
            reclaimable_mib: 100,
            available_mib: 4244,
            percent_used: 32,
            events: MemoryEvents::default(),
            taken_at: 1,
        }));
        let got = readings(&state);
        assert_eq!(
            got.memory,
            Some(MemoryFigures {
                limit_mib: 13824,
                available_mib: 4244
            })
        );
        assert_eq!((got.live_workers, got.live_coordinators), (0, 0));
        assert_eq!(got.cores, affinity_cores());
        let report = facts(&state);
        assert_eq!(report.worker_cap, Some(3));
        assert_eq!(report.memory.map(|m| m.available_mib), Some(4244));
    }

    /// The load of the readings is the first field of the text given, nothing else.
    #[test]
    fn the_readings_load_is_the_one_minute_field_of_the_text_given() {
        let state = DaemonState::new(Catalog::ephemeral());
        let load = |text| readings_with_load(&state, text).load1;
        assert_eq!(load(Some("2.50 1.00 0.75 3/400 99\n")), Some(2.5));
        assert_eq!(load(Some("not a load")), None);
        assert_eq!(load(None), None);
    }
}
