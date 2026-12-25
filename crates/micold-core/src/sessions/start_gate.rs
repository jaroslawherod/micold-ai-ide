//! The start gate and cap (spec 2449, M4 of #2286): may this daemon start one more session now?
//!
//! The runtime's version of the former script gate (deleted in M3, specs/2449-start-gate): the cap is
//! [`crate::platform::memory::cap`] of the daemon's own cgroup, the memory check is the script's
//! `max(1536, 15% of the limit)` ([`crate::platform::memory::threshold_mib`]), the load check is the one
//! minute load against the core count. A coordinator weighs half of a worker (2 GiB against 4 GiB), and its weight
//! is added on top of the workers' cap, so a 13.5 GiB daemon with the default reserve and per-unit
//! memory holds 3 workers and the coordinator.
//!
//! Figures that could not be read (a host without cgroup files, no load average) skip their check:
//! the daemon cannot judge what it cannot see.

use serde::{Deserialize, Serialize};

use crate::platform::mcp::policy::RuleMode;
use crate::platform::memory::{cap, threshold_mib, DEFAULT_PER_UNIT_MIB, DEFAULT_RESERVE_MIB};
use crate::workspaces::depth::Role;

/// A worker's weight, in halves of a worker.
pub const WORKER_HALVES: u64 = 2;
/// A coordinator's weight, in halves of a worker.
pub const COORDINATOR_HALVES: u64 = 1;

/// The weight of a session of `role`, in halves of a worker.
#[must_use]
pub const fn weight(role: Role) -> u64 {
    match role {
        Role::Worker => WORKER_HALVES,
        Role::Coordinator => COORDINATOR_HALVES,
    }
}

/// `[session.start_gate]` (spec 2449 FR-003): the gate's mode and limits.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StartGate {
    /// `block` refuses a start with `no_capacity`; `warn` (the default until M5 of #2286 switches it to `block`, owner decision D7) logs what the gate would refuse and lets the start through.
    pub mode: RuleMode,
    /// Memory kept back for the daemon and the host, in MiB.
    pub reserve_mib: u64,
    /// Memory one worker needs, in MiB.
    pub per_unit_mib: u64,
    /// The available memory below which a start is refused; unset is `max(1536, 15% of the limit)`.
    pub min_available_mib: Option<u64>,
    /// The one minute load above which a start is refused; unset is the number of cores.
    pub max_load: Option<f64>,
}

impl Default for StartGate {
    fn default() -> Self {
        Self {
            mode: RuleMode::Warn,
            reserve_mib: DEFAULT_RESERVE_MIB,
            per_unit_mib: DEFAULT_PER_UNIT_MIB,
            min_available_mib: None,
            max_load: None,
        }
    }
}

/// What the daemon's cgroup says, in MiB; also the memory part of a `DaemonFacts` report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryFigures {
    pub limit_mib: u64,
    pub available_mib: u64,
}

/// What the gate looks at: everything is read by the caller, nothing here does I/O.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Readings {
    pub memory: Option<MemoryFigures>,
    /// The one minute load average.
    pub load1: Option<f64>,
    pub cores: u64,
    /// Live worker sessions in this daemon.
    pub live_workers: u64,
    /// Live coordinator sessions in this daemon.
    pub live_coordinators: u64,
}

/// Which check refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    Cap,
    Memory,
    Load,
}

/// A refusal: the check and a reason an agent can read (`no_capacity`, spec 2449 FR-004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub check: Check,
    pub reason: String,
}

/// The workers this daemon holds, by memory: `max(1, floor((limit - reserve) / per_unit))`.
#[must_use]
pub fn worker_cap(limit_mib: u64, gate: &StartGate) -> u64 {
    cap(limit_mib, gate.reserve_mib, gate.per_unit_mib)
}

/// The gate's view of this daemon (spec 2449 FR-007): the cap, the live counts, the free worker
/// slots, and the verdict a start of `new` gets. [`decide`] is its verdict, so a refusal and this
/// view never disagree for the same readings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capacity {
    /// The workers this daemon holds, by memory; `None` when the cgroup limit is unknown.
    pub cap: Option<u64>,
    pub live_workers: u64,
    pub live_coordinators: u64,
    /// The workers that still fit under the cap, the coordinator's reserved slot being part of the
    /// total; `None` with no `cap`. Only the cap is counted: `verdict` also weighs memory and load.
    pub free_workers: Option<u64>,
    /// May a session of the asked role start? The first check that fails, with its reason.
    pub verdict: Result<(), Refusal>,
}

/// The capacity view for a start of `new`: the cap first, then memory, then load, as the script did.
#[must_use]
pub fn capacity(readings: &Readings, gate: &StartGate, new: Role) -> Capacity {
    let used =
        readings.live_workers * WORKER_HALVES + readings.live_coordinators * COORDINATOR_HALVES;
    let cap = readings.memory.map(|m| worker_cap(m.limit_mib, gate));
    Capacity {
        cap,
        live_workers: readings.live_workers,
        live_coordinators: readings.live_coordinators,
        free_workers: cap
            .map(|workers| (workers * WORKER_HALVES + COORDINATOR_HALVES).saturating_sub(used))
            .map(|free_halves| free_halves / WORKER_HALVES),
        verdict: verdict(readings, gate, new, used),
    }
}

/// May a session of `new` start? See [`capacity`].
///
/// # Errors
/// The first check that fails, with its reason.
pub fn decide(readings: &Readings, gate: &StartGate, new: Role) -> Result<(), Refusal> {
    capacity(readings, gate, new).verdict
}

fn verdict(readings: &Readings, gate: &StartGate, new: Role, used: u64) -> Result<(), Refusal> {
    if let Some(memory) = readings.memory {
        let workers = worker_cap(memory.limit_mib, gate);
        let total = workers * WORKER_HALVES + COORDINATOR_HALVES;
        if used + weight(new) > total {
            return Err(Refusal {
                check: Check::Cap,
                reason: format!(
                    "{} workers and {} coordinators are running; this daemon holds {workers} workers and one coordinator ({} MiB limit, {} MiB reserve, {} MiB per worker)",
                    readings.live_workers,
                    readings.live_coordinators,
                    memory.limit_mib,
                    gate.reserve_mib,
                    gate.per_unit_mib
                ),
            });
        }
        let floor = memory_floor_mib(memory.limit_mib, gate);
        if memory.available_mib < floor {
            return Err(Refusal {
                check: Check::Memory,
                reason: format!(
                    "{} MiB of memory are available, at least {floor} MiB are needed ({} MiB limit)",
                    memory.available_mib, memory.limit_mib
                ),
            });
        }
    }
    if let Some(load) = readings.load1 {
        let max = load_limit(readings.cores, gate);
        if load > max {
            return Err(Refusal {
                check: Check::Load,
                reason: format!("the load is {load}, above {max}"),
            });
        }
    }
    Ok(())
}

/// The available memory below which `decide` refuses a start on a `limit_mib` cgroup.
#[must_use]
pub fn memory_floor_mib(limit_mib: u64, gate: &StartGate) -> u64 {
    gate.min_available_mib
        .unwrap_or_else(|| threshold_mib(limit_mib))
}

/// The one minute load above which `decide` refuses a start on `cores` cores.
#[must_use]
pub fn load_limit(cores: u64, gate: &StartGate) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    gate.max_load.unwrap_or(cores as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB6: u64 = 13 * 1024 + 512; // 13.5 GiB: (limit - 1536) / 4096 = 3 workers

    fn readings(workers: u64, coordinators: u64) -> Readings {
        Readings {
            memory: Some(MemoryFigures {
                limit_mib: GIB6,
                available_mib: GIB6,
            }),
            load1: Some(0.5),
            cores: 4,
            live_workers: workers,
            live_coordinators: coordinators,
        }
    }

    /// Spec 2449 SC-001: the table.
    #[test]
    fn thirteen_and_a_half_gib_holds_three_workers_and_the_coordinator() {
        let gate = StartGate::default();
        assert_eq!(worker_cap(GIB6, &gate), 3);
        let rows = [
            // (workers, coordinators, new role, admitted)
            (0, 0, Role::Worker, true),
            (2, 1, Role::Worker, true),
            (3, 0, Role::Coordinator, true),
            (3, 0, Role::Worker, false),
            (3, 1, Role::Worker, false),
            (3, 1, Role::Coordinator, false),
            (0, 10, Role::Coordinator, false),
            (1, 3, Role::Worker, true),
        ];
        for (workers, coordinators, new, admitted) in rows {
            let got = decide(&readings(workers, coordinators), &gate, new);
            assert_eq!(
                got.is_ok(),
                admitted,
                "{workers}w {coordinators}c {new:?}: {got:?}"
            );
            if let Err(refusal) = got {
                assert_eq!(refusal.check, Check::Cap);
                assert!(
                    refusal.reason.contains("3 workers and one coordinator"),
                    "{refusal:?}"
                );
            }
        }
    }

    /// #2964: a worker is given 4 GiB and a coordinator 2 GiB (half a worker), both from `per_unit_mib`.
    #[test]
    fn a_worker_weighs_four_gib_and_a_coordinator_two() {
        let gate = StartGate::default();
        assert_eq!(gate.per_unit_mib, 4096);
        assert_eq!(WORKER_HALVES * gate.per_unit_mib / WORKER_HALVES, 4096);
        assert_eq!(COORDINATOR_HALVES * gate.per_unit_mib / WORKER_HALVES, 2048);
        // 1.5 GiB reserve + 4 GiB worker + 2 GiB coordinator: one worker and the coordinator.
        assert_eq!(worker_cap(7680, &gate), 1);
        let custom = StartGate {
            per_unit_mib: 2048,
            ..StartGate::default()
        };
        assert_eq!(worker_cap(7680, &custom), 3);
    }

    #[test]
    fn a_tiny_limit_still_holds_one_worker() {
        let mut r = readings(0, 0);
        r.memory = Some(MemoryFigures {
            limit_mib: 1024,
            available_mib: 4096,
        });
        assert!(decide(&r, &StartGate::default(), Role::Worker).is_ok());
        r.live_workers = 1;
        assert!(decide(&r, &StartGate::default(), Role::Worker).is_err());
    }

    #[test]
    fn low_memory_refuses_with_the_figures() {
        let mut r = readings(0, 0);
        r.memory = Some(MemoryFigures {
            limit_mib: GIB6,
            available_mib: 1000,
        });
        let refusal = decide(&r, &StartGate::default(), Role::Worker).unwrap_err();
        assert_eq!(refusal.check, Check::Memory);
        assert!(refusal.reason.contains("1000 MiB"), "{refusal:?}");
        let gate = StartGate {
            min_available_mib: Some(500),
            ..StartGate::default()
        };
        assert!(decide(&r, &gate, Role::Worker).is_ok());
    }

    #[test]
    fn load_above_the_cores_refuses_and_a_setting_moves_the_bar() {
        let mut r = readings(0, 0);
        r.load1 = Some(4.5);
        let refusal = decide(&r, &StartGate::default(), Role::Worker).unwrap_err();
        assert_eq!(refusal.check, Check::Load);
        let gate = StartGate {
            max_load: Some(8.0),
            ..StartGate::default()
        };
        assert!(decide(&r, &gate, Role::Worker).is_ok());
    }

    /// Red proof (T005): the memory floor and the load bar are exclusive, as the script's were.
    #[test]
    fn memory_exactly_at_the_floor_and_load_exactly_at_the_bar_are_admitted() {
        let gate = StartGate {
            min_available_mib: Some(1000),
            max_load: Some(4.0),
            ..StartGate::default()
        };
        let mut r = readings(0, 0);
        r.memory = Some(MemoryFigures {
            limit_mib: GIB6,
            available_mib: 1000,
        });
        r.load1 = Some(4.0);
        assert!(decide(&r, &gate, Role::Worker).is_ok());
        r.memory = Some(MemoryFigures {
            limit_mib: GIB6,
            available_mib: 999,
        });
        assert_eq!(
            decide(&r, &gate, Role::Worker).unwrap_err().check,
            Check::Memory
        );
    }

    #[test]
    fn figures_that_cannot_be_read_skip_their_checks() {
        let r = Readings {
            memory: None,
            load1: None,
            cores: 4,
            live_workers: 50,
            live_coordinators: 9,
        };
        assert!(decide(&r, &StartGate::default(), Role::Worker).is_ok());
    }

    /// Spec 2449 FR-007 (T007): the capacity view reports the cap, the live counts and the free
    /// worker slots of the table, and its verdict admits or refuses each row as the table says.
    #[test]
    fn capacity_reports_the_cap_free_slots_and_the_same_verdict_as_decide() {
        let gate = StartGate::default();
        let rows = [
            // (workers, coordinators, free worker slots, worker admitted, coordinator admitted)
            (0, 0, 3, true, true),
            (2, 1, 1, true, true),
            (3, 0, 0, false, true),
            (3, 1, 0, false, false),
            (0, 10, 0, false, false),
            (1, 3, 1, true, true),
        ];
        for (workers, coordinators, free, worker_ok, coordinator_ok) in rows {
            let r = readings(workers, coordinators);
            for (role, admitted) in [
                (Role::Worker, worker_ok),
                (Role::Coordinator, coordinator_ok),
            ] {
                let view = capacity(&r, &gate, role);
                let at = format!("{workers}w {coordinators}c {role:?}");
                assert_eq!(view.cap, Some(3), "{at}");
                assert_eq!(view.free_workers, Some(free), "{at}");
                assert_eq!(view.live_workers, workers, "{at}");
                assert_eq!(view.live_coordinators, coordinators, "{at}");
                assert_eq!(view.verdict.is_ok(), admitted, "{at}: {:?}", view.verdict);
                if let Err(refusal) = view.verdict {
                    assert_eq!(refusal.check, Check::Cap, "{at}");
                    let counts =
                        format!("{workers} workers and {coordinators} coordinators are running");
                    assert!(refusal.reason.contains(&counts), "{at}: {refusal:?}");
                    assert!(
                        refusal.reason.contains("3 workers and one coordinator"),
                        "{at}: {refusal:?}"
                    );
                }
            }
        }
    }

    /// The view carries a memory or load refusal too, not only the cap's.
    #[test]
    fn capacity_carries_a_memory_refusal_as_its_verdict() {
        let mut r = readings(0, 0);
        r.memory = Some(MemoryFigures {
            limit_mib: GIB6,
            available_mib: 1000,
        });
        let view = capacity(&r, &StartGate::default(), Role::Worker);
        assert_eq!(view.free_workers, Some(3));
        assert_eq!(view.verdict.unwrap_err().check, Check::Memory);
    }

    #[test]
    fn capacity_without_a_cgroup_limit_has_no_cap_and_only_the_load_check() {
        let mut r = readings(50, 9);
        r.memory = None;
        let view = capacity(&r, &StartGate::default(), Role::Worker);
        assert_eq!((view.cap, view.free_workers), (None, None));
        assert!(view.verdict.is_ok());
        r.load1 = Some(9.0);
        assert_eq!(
            capacity(&r, &StartGate::default(), Role::Worker)
                .verdict
                .unwrap_err()
                .check,
            Check::Load
        );
    }

    #[test]
    fn the_floor_and_the_load_limit_are_the_ones_decide_uses() {
        let gate = StartGate::default();
        assert_eq!(memory_floor_mib(6 * 1024, &gate), 1536);
        assert_eq!(memory_floor_mib(20 * 1024, &gate), 3072);
        let set = StartGate {
            min_available_mib: Some(700),
            max_load: Some(2.5),
            ..StartGate::default()
        };
        assert_eq!(memory_floor_mib(6 * 1024, &set), 700);
        assert!((load_limit(4, &gate) - 4.0).abs() < f64::EPSILON);
        assert!((load_limit(4, &set) - 2.5).abs() < f64::EPSILON);
    }

    /// #2452 FR-002: over a table, `decide` refuses on memory or load exactly when the facts' own
    /// comparison does.
    #[test]
    fn decide_refuses_on_memory_or_load_exactly_when_the_facts_do() {
        use crate::fleet::facts::DaemonFacts;
        let gates = [
            StartGate::default(),
            StartGate {
                min_available_mib: Some(2000),
                max_load: Some(1.5),
                ..StartGate::default()
            },
        ];
        for gate in gates {
            for available in [0, 1535, 1536, 1999, 2000, 2001, GIB6] {
                for load in [None, Some(0.0), Some(1.5), Some(1.6), Some(4.0), Some(4.1)] {
                    let mut r = readings(0, 0);
                    r.memory = Some(MemoryFigures {
                        limit_mib: GIB6,
                        available_mib: available,
                    });
                    r.load1 = load;
                    let facts = DaemonFacts::from_readings(&r, &gate);
                    let facts_refuse = facts
                        .memory
                        .zip(facts.memory_floor_mib)
                        .is_some_and(|(m, floor)| m.available_mib < floor)
                        || facts.load1.is_some_and(|l| l > facts.load_limit);
                    let refused = matches!(
                        decide(&r, &gate, Role::Worker),
                        Err(Refusal {
                            check: Check::Memory | Check::Load,
                            ..
                        })
                    );
                    assert_eq!(refused, facts_refuse, "{available} MiB, load {load:?}");
                }
            }
        }
    }
}
