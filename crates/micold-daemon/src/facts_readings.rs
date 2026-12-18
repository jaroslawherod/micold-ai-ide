//! What this daemon reports about its own headroom (#2452, M17 of #2286): the readings the start
//! gate takes, read from the daemon's own state, and the `DaemonFacts` built from them with the
//! same builder the gate's drift test checks.

use micold_core::orchestrator::facts::DaemonFacts;
use micold_core::start_gate::{MemoryFigures, Readings, StartGate};

use crate::state::DaemonState;

/// The one minute load from the text of `/proc/loadavg`.
#[must_use]
pub fn parse_loadavg(text: &str) -> Option<f64> {
    let _ = text;
    None
}

/// The cores this process may run on (its CPU affinity), at least 1.
#[must_use]
pub fn affinity_cores() -> u64 {
    0
}

/// The readings `state` gives the start gate right now.
#[must_use]
pub fn readings(state: &DaemonState) -> Readings {
    let _ = (
        state,
        MemoryFigures {
            limit_mib: 0,
            available_mib: 0,
        },
    );
    Readings {
        memory: None,
        load1: None,
        cores: 0,
        live_workers: 0,
        live_coordinators: 0,
    }
}

/// The report `state` sends its orchestrator: its readings with its own `[session.start_gate]`.
#[must_use]
pub fn facts(state: &DaemonState) -> DaemonFacts {
    let gate = StartGate::default();
    DaemonFacts::from_readings(&readings(state), &gate)
}

#[cfg(test)]
mod tests {
    use micold_core::memory::{MemoryEvents, MemorySnapshot};

    use super::*;
    use crate::catalog::Catalog;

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
            limit_mib: 6144,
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
                limit_mib: 6144,
                available_mib: 4244
            })
        );
        assert_eq!(
            (got.live_workers, got.live_coordinators),
            state.live_session_counts()
        );
        assert_eq!(got.cores, affinity_cores());
        assert_eq!(
            got.load1.is_some(),
            std::fs::read_to_string("/proc/loadavg")
                .ok()
                .and_then(|t| parse_loadavg(&t))
                .is_some()
        );
        let report = facts(&state);
        assert_eq!(report.worker_cap, Some(3));
        assert_eq!(report.memory.map(|m| m.available_mib), Some(4244));
    }
}
