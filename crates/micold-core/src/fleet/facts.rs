//! What a daemon tells its orchestrator about its headroom (#2452, M17 of #2286).
//!
//! [`DaemonFacts`] is the wire payload of `ClientMsg::DaemonFacts`. It carries the figures the
//! start gate compares ([`crate::sessions::start_gate`]), built by the one function [`DaemonFacts::from_readings`]
//! from the same [`Readings`] the gate reads, so a report cannot drift from what `decide` would say.
//! It carries no project and no daemon id: the orchestrator knows which link a frame came on.

use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::worker_report::WorkerReport;
use crate::platform::memory::Measured;
pub use crate::sessions::start_gate::MemoryFigures;
use crate::sessions::start_gate::{self, Readings, StartGate, COORDINATOR_HALVES, WORKER_HALVES};
use crate::workspaces::depth::Role;

/// The least time between two reports sent for a structural change.
pub const FACTS_MIN_INTERVAL: Duration = Duration::from_secs(1);
/// A daemon reports at least this often.
pub const FACTS_INTERVAL: Duration = Duration::from_secs(10);
/// Facts older than this read as stale: the daemon is not placeable on them.
pub const FACTS_STALE: Duration = Duration::from_secs(30);

/// One daemon's headroom, as it reported it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DaemonFacts {
    /// Absent on a host without cgroup files.
    pub memory: Option<MemoryFigures>,
    pub live_workers: u64,
    pub live_coordinators: u64,
    /// The workers the daemon holds by memory; absent when `memory` is.
    pub worker_cap: Option<u64>,
    /// The available memory below which the daemon refuses a start; absent when `memory` is.
    pub memory_floor_mib: Option<u64>,
    /// The one minute load above which the daemon refuses a start.
    pub load_limit: f64,
    /// The one minute load; absent when unreadable.
    pub load1: Option<f64>,
    pub cores: u64,
    /// The daemon's `[git] config_file` names a git author, name and email (#2816, FR-022). An older
    /// daemon does not say, which reads as none.
    #[serde(default)]
    pub git_author: bool,
    /// What it measured of its cgroup and volume (#2996).
    #[serde(flatten)]
    pub measured: Measured,
    /// What a worker's daemon says of the settings of its project (#2996).
    #[serde(flatten)]
    pub worker: WorkerReport,
}

// `ClientMsg` is `Eq`. The floats are finite by construction: `from_readings` drops a non-finite
// load, and a load limit comes from a configured number or a core count.
impl Eq for DaemonFacts {}

/// The part of [`DaemonFacts`] that makes a daemon send at once when it changes; `available_mib`
/// and `load1` move every second and only ride the periodic report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StructuralKey {
    live_workers: u64,
    live_coordinators: u64,
    worker_cap: Option<u64>,
    memory_floor_mib: Option<u64>,
    load_limit_bits: u64,
    has_memory: bool,
    git_author: bool,
    oom_kills: Option<u64>,
    resume_held: Option<bool>,
    /// The hash of the worker's report, which is long.
    worker: u64,
}

impl DaemonFacts {
    /// The report for these readings and this daemon's gate: the one builder.
    #[must_use]
    pub fn from_readings(readings: &Readings, gate: &StartGate) -> Self {
        let memory = readings.memory.map(|m| MemoryFigures {
            limit_mib: m.limit_mib,
            available_mib: m.available_mib.min(m.limit_mib),
        });
        Self {
            memory,
            live_workers: readings.live_workers,
            live_coordinators: readings.live_coordinators,
            worker_cap: memory.map(|m| start_gate::worker_cap(m.limit_mib, gate)),
            memory_floor_mib: memory.map(|m| start_gate::memory_floor_mib(m.limit_mib, gate)),
            load_limit: start_gate::load_limit(readings.cores, gate),
            load1: readings.load1.filter(|load| load.is_finite()),
            cores: readings.cores,
            git_author: false,
            measured: Measured::default(),
            worker: WorkerReport::default(),
        }
    }

    /// The halves of a worker the live sessions weigh.
    #[must_use]
    pub fn weighted_halves(&self) -> u64 {
        self.live_workers * start_gate::weight(Role::Worker)
            + self.live_coordinators * start_gate::weight(Role::Coordinator)
    }

    /// The halves the daemon holds, from its worker cap and one coordinator; absent without a cap.
    #[must_use]
    pub fn capacity_halves(&self) -> Option<u64> {
        self.worker_cap
            .map(|workers| workers * WORKER_HALVES + COORDINATOR_HALVES)
    }

    /// What a daemon compares to decide a change is worth sending now.
    #[must_use]
    pub fn structural_key(&self) -> StructuralKey {
        let mut worker = DefaultHasher::new();
        self.worker.hash(&mut worker);
        StructuralKey {
            live_workers: self.live_workers,
            live_coordinators: self.live_coordinators,
            worker_cap: self.worker_cap,
            memory_floor_mib: self.memory_floor_mib,
            load_limit_bits: self.load_limit.to_bits(),
            has_memory: self.memory.is_some(),
            git_author: self.git_author,
            oom_kills: self.measured.oom_kills,
            resume_held: self.measured.resume_held,
            worker: worker.finish(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB6: u64 = 13 * 1024 + 512; // 13.5 GiB: three workers at 4 GiB after the 1.5 GiB reserve

    fn readings(memory: Option<(u64, u64)>, load1: Option<f64>) -> Readings {
        Readings {
            memory: memory.map(|(limit_mib, available_mib)| MemoryFigures {
                limit_mib,
                available_mib,
            }),
            load1,
            cores: 4,
            live_workers: 2,
            live_coordinators: 1,
        }
    }

    fn facts() -> DaemonFacts {
        DaemonFacts::from_readings(
            &readings(Some((GIB6, 4000)), Some(0.5)),
            &StartGate::default(),
        )
    }

    /// US1.4: two workers and a coordinator on 13.5 GiB with the default gate.
    #[test]
    fn a_report_carries_the_gates_figures() {
        let got = facts();
        assert_eq!((got.live_workers, got.live_coordinators), (2, 1));
        assert_eq!(
            got.memory,
            Some(MemoryFigures {
                limit_mib: GIB6,
                available_mib: 4000
            })
        );
        assert_eq!(got.worker_cap, Some(3));
        assert_eq!(got.memory_floor_mib, Some(2073));
        assert!((got.load_limit - 4.0).abs() < f64::EPSILON);
        assert_eq!((got.load1, got.cores), (Some(0.5), 4));
        assert_eq!(got.weighted_halves(), 2 * 2 + 1);
        assert_eq!(got.capacity_halves(), Some(3 * 2 + 1));
    }

    /// US1.5: no cgroup files means no memory figure, no cap and no floor, not zeros.
    #[test]
    fn without_cgroup_files_the_memory_figures_are_absent_and_the_rest_kept() {
        let got = DaemonFacts::from_readings(&readings(None, Some(1.5)), &StartGate::default());
        assert_eq!(
            (
                got.memory,
                got.worker_cap,
                got.memory_floor_mib,
                got.capacity_halves()
            ),
            (None, None, None, None)
        );
        assert_eq!((got.live_workers, got.live_coordinators), (2, 1));
        assert!((got.load_limit - 4.0).abs() < f64::EPSILON);
        assert_eq!((got.load1, got.cores), (Some(1.5), 4));
    }

    #[test]
    fn available_is_clamped_to_the_limit_and_a_non_finite_load_is_dropped() {
        let high = DaemonFacts::from_readings(
            &readings(Some((GIB6, GIB6 + 99)), Some(f64::NAN)),
            &StartGate::default(),
        );
        assert_eq!(high.memory.unwrap().available_mib, GIB6);
        assert_eq!(high.load1, None);
        let inf = DaemonFacts::from_readings(
            &readings(Some((GIB6, 1)), Some(f64::INFINITY)),
            &StartGate::default(),
        );
        assert_eq!(inf.load1, None);
    }

    #[test]
    fn the_structural_key_ignores_available_memory_and_load_and_sees_the_rest() {
        let base = facts();
        let mut moved = base.clone();
        moved.memory = Some(MemoryFigures {
            limit_mib: GIB6,
            available_mib: 1,
        });
        moved.load1 = Some(3.9);
        assert_eq!(base.structural_key(), moved.structural_key());
        let changes: [fn(&mut DaemonFacts); 6] = [
            |f| f.live_workers += 1,
            |f| f.live_coordinators += 1,
            |f| f.worker_cap = Some(9),
            |f| f.memory_floor_mib = Some(1),
            |f| f.load_limit = 9.0,
            |f| f.memory = None,
        ];
        for (index, change) in changes.iter().enumerate() {
            let mut other = base.clone();
            change(&mut other);
            assert_ne!(
                base.structural_key(),
                other.structural_key(),
                "change {index}"
            );
        }
    }

    /// #2816: an older daemon's report has no author, and a new author is sent at once.
    #[test]
    fn the_author_is_false_when_unreported_and_part_of_the_structural_key() {
        let mut got = facts();
        got.git_author = true;
        assert_ne!(got.structural_key(), facts().structural_key());
        let mut report = serde_json::to_value(&got).unwrap();
        report.as_object_mut().unwrap().remove("git_author");
        assert!(
            !serde_json::from_value::<DaemonFacts>(report)
                .unwrap()
                .git_author
        );
    }

    #[test]
    fn a_report_round_trips_through_json() {
        let got = facts();
        let json = serde_json::to_string(&got).unwrap();
        assert_eq!(serde_json::from_str::<DaemonFacts>(&json).unwrap(), got);
    }

    /// #2996 FR-005: a kill is sent at once; the other measured values move all the time. An older
    /// daemon's report has none of them.
    #[test]
    fn the_measured_values_are_optional_and_only_a_kill_is_sent_at_once() {
        let mut got = facts();
        got.measured.memory_peak_mib = Some(3000);
        got.measured.cpu_use_milli = Some(900);
        assert_eq!(got.structural_key(), facts().structural_key());
        got.measured.oom_kills = Some(1);
        assert_ne!(got.structural_key(), facts().structural_key());
        let mut held = facts();
        held.measured.resume_held = Some(true);
        assert_ne!(held.structural_key(), facts().structural_key(), "at once");
        let mut ran = facts();
        ran.worker.not_in_effect = Some(Vec::new());
        assert_ne!(ran.structural_key(), facts().structural_key(), "at once");
        let report = serde_json::to_value(&got).unwrap();
        assert_eq!(
            (&report["memory_peak_mib"], &report["oom_kills"]),
            (&3000.into(), &1.into())
        );
        assert_eq!(serde_json::from_value::<DaemonFacts>(report).unwrap(), got);
        let old = serde_json::to_value(facts()).unwrap();
        assert!(old.get("oom_kills").is_none(), "{old}");
        assert_eq!(serde_json::from_value::<DaemonFacts>(old).unwrap(), facts());
    }
}
