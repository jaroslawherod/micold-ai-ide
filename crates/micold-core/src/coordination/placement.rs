//! Which daemon may start a session for a project (#2778, R5, FR-012, FR-087). Pure: the daemon
//! crate gathers each candidate's facts and reachability, this orders the eligible ones.

use std::collections::BTreeSet;

use crate::fleet::facts::DaemonFacts;
use crate::sessions::start_gate::{COORDINATOR_HALVES, WORKER_HALVES};

/// One daemon the orchestrator could place a session on, as the daemon crate observed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub daemon: String,
    pub healthy: bool,
    /// Runs the orchestrator's current version.
    pub current_version: bool,
    /// The start gate has room for one more session.
    pub headroom: bool,
    /// Live sessions; the least loaded wins.
    pub load: u64,
    /// Repository ids this daemon already holds a placement of.
    pub placements: BTreeSet<String>,
    /// Repository ids this daemon could clone with a token resolved for it.
    pub clonable: BTreeSet<String>,
    /// It has a complete git author of its own ([`DaemonFacts::git_author`]); none: it has not
    /// reported yet.
    pub git_author: Option<bool>,
}

/// A repository of the project to place, as far as placement needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedRepository {
    pub id: String,
    pub label: String,
    /// `None`: a migrated repository with no URL, reachable only through a placement (R16).
    pub url: Option<String>,
}

/// Why no daemon is eligible; never names a daemon (FR-007).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoCandidate {
    /// No daemon can reach this repository at all (its label).
    Unreachable(String),
    /// Every repository is reachable somewhere, but no healthy, current daemon with headroom
    /// reaches all of them.
    NoCapacity,
}

/// What a daemon has left for one more session (FR-012, SC-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
    /// The start gate would take one more worker, counting the starts in flight.
    pub headroom: bool,
    /// Sessions on it plus the starts in flight; the least loaded wins.
    pub load: u64,
    /// How many more workers the gate would take (#2956 research R5); `headroom` is one or more.
    pub places: u32,
}

/// The room of one daemon from its fresh `facts` (none: unreported or stale, which reads as room,
/// the daemon's own gate being the check), the `recorded` running units the orchestrator placed on
/// it (the facts lag a start by up to a report interval) and the `held` unexpired reservations.
/// The same cap, memory and load checks as the daemon's start gate ([`crate::sessions::start_gate::decide`]).
#[must_use]
pub fn room(facts: Option<&DaemonFacts>, recorded: u64, held: u32) -> Room {
    let Some(f) = facts else {
        return Room {
            headroom: true,
            load: recorded + u64::from(held),
            places: u32::MAX,
        };
    };
    let workers = f.live_workers.max(recorded) + u64::from(held);
    let by_cap = cap_places(f, workers);
    let by_memory = match (f.memory, f.memory_floor_mib) {
        (Some(m), Some(floor)) => m.available_mib >= floor,
        _ => true,
    };
    let by_load = f.load1.is_none_or(|l| l <= f.load_limit);
    let places = if by_memory && by_load { by_cap } else { 0 };
    Room {
        headroom: places > 0,
        load: workers + f.live_coordinators,
        places: u32::try_from(places).unwrap_or(u32::MAX),
    }
}

/// How many more workers the session limit of `f` takes beside `workers` and its coordinators.
fn cap_places(f: &DaemonFacts, workers: u64) -> u64 {
    let used = workers * WORKER_HALVES + f.live_coordinators * COORDINATOR_HALVES;
    f.capacity_halves()
        .map_or(u64::MAX, |total| total.saturating_sub(used) / WORKER_HALVES)
}

/// What the hosts that could take one more worker hold, to say why none does (#2937). Names no
/// host (FR-013).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HostSessions {
    /// Workers that run or start on the hosts whose limit is known.
    pub taken: u64,
    /// Their limit together; 0 when no host says one.
    pub limit: u64,
    /// Coordinator sessions on those hosts; each counts half a worker.
    pub coordinators: u64,
    /// A host's sessions leave no place under its limit.
    pub cap_hit: bool,
    /// A host's available memory is below its floor.
    pub memory_low: bool,
    /// A host's load is above its limit.
    pub load_high: bool,
}

impl HostSessions {
    /// Count one host, with what [`room`] reads.
    pub fn add(&mut self, facts: Option<&DaemonFacts>, recorded: u64, held: u32) {
        let Some(f) = facts else { return };
        if let Some(cap) = f.worker_cap {
            let workers = f.live_workers.max(recorded) + u64::from(held);
            self.limit += cap;
            self.taken += workers;
            self.coordinators += f.live_coordinators;
            self.cap_hit |= cap_places(f, workers) == 0;
        }
        if let (Some(m), Some(floor)) = (f.memory, f.memory_floor_mib) {
            self.memory_low |= m.available_mib < floor;
        }
        self.load_high |= f.load1.is_some_and(|l| l > f.load_limit);
    }

    /// The limits hit and where each is changed; none when nothing is known of one.
    #[must_use]
    pub fn why(&self) -> Option<String> {
        let mut hit = Vec::new();
        if self.cap_hit {
            let beside = match self.coordinators {
                0 => String::new(),
                n => format!(" and {n} coordinator sessions, which count half,"),
            };
            hit.push(format!(
                "{} of {} worker sessions run{beside} (a host holds (memory - reserve_mib) / \
                 per_unit_mib)",
                self.taken, self.limit
            ));
        }
        if self.memory_low {
            hit.push("available memory is below min_available_mib".to_owned());
        }
        if self.load_high {
            hit.push("the load is above max_load".to_owned());
        }
        (!hit.is_empty()).then(|| {
            format!(
                "{}; change it under [session.start_gate] in the host's daemon configuration",
                hit.join("; ")
            )
        })
    }
}

fn reaches(candidate: &Candidate, repository: &PlacedRepository) -> bool {
    candidate.placements.contains(&repository.id)
        || (repository.url.is_some() && candidate.clonable.contains(&repository.id))
}

/// Whether `candidate` passes every check but room for work over `repositories`.
#[must_use]
pub fn could_take(candidate: &Candidate, repositories: &[PlacedRepository]) -> bool {
    candidate.healthy
        && candidate.current_version
        && repositories.iter().all(|r| reaches(candidate, r))
}

/// What the daemons that could take the work have for a git author (#2816, FR-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DaemonAuthor {
    /// One of them has an author.
    Present,
    /// None of them has one.
    Missing,
    /// None of them is known to have one, and one has not reported yet.
    Unknown,
    /// No daemon could take the work, room aside.
    NoneEligible,
}

/// Whether a daemon that could take `repositories`, room aside, has a git author of its own.
#[must_use]
pub fn author(candidates: &[Candidate], repositories: &[PlacedRepository]) -> DaemonAuthor {
    let eligible: Vec<Option<bool>> = candidates
        .iter()
        .filter(|c| could_take(c, repositories))
        .map(|c| c.git_author)
        .collect();
    if eligible.is_empty() {
        DaemonAuthor::NoneEligible
    } else if eligible.contains(&Some(true)) {
        DaemonAuthor::Present
    } else if eligible.contains(&None) {
        DaemonAuthor::Unknown
    } else {
        DaemonAuthor::Missing
    }
}

/// `candidates` for a start whose author has to be the daemon's: those known to have one, so the order,
/// the room and what `no_capacity` means stay [`choose_daemon`]'s.
#[must_use]
pub fn with_author(candidates: Vec<Candidate>) -> Vec<Candidate> {
    candidates
        .into_iter()
        .filter(|c| c.git_author == Some(true))
        .collect()
}

/// The eligible daemons, least loaded first, ties by daemon id; or why there is none.
pub fn choose_daemon(
    candidates: &[Candidate],
    repositories: &[PlacedRepository],
) -> Result<Vec<String>, NoCandidate> {
    let mut eligible: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| c.headroom && could_take(c, repositories))
        .collect();
    if eligible.is_empty() {
        let unreachable = repositories
            .iter()
            .find(|r| !candidates.iter().any(|c| reaches(c, r)));
        return Err(match unreachable {
            Some(r) => NoCandidate::Unreachable(r.label.clone()),
            None => NoCandidate::NoCapacity,
        });
    }
    eligible.sort_by(|a, b| a.load.cmp(&b.load).then_with(|| a.daemon.cmp(&b.daemon)));
    Ok(eligible.into_iter().map(|c| c.daemon.clone()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(id: &str, url: bool) -> PlacedRepository {
        PlacedRepository {
            id: id.into(),
            label: format!("{id}-label"),
            url: url.then(|| format!("https://example.invalid/{id}")),
        }
    }

    fn daemon(id: &str, load: u64, placed: &[&str], clonable: &[&str]) -> Candidate {
        Candidate {
            daemon: id.into(),
            healthy: true,
            current_version: true,
            headroom: true,
            load,
            placements: placed.iter().map(|s| s.to_string()).collect(),
            clonable: clonable.iter().map(|s| s.to_string()).collect(),
            git_author: Some(false),
        }
    }

    fn facts(workers: u64, coordinators: u64, cap: u64) -> DaemonFacts {
        DaemonFacts {
            memory: Some(crate::sessions::start_gate::MemoryFigures {
                limit_mib: 6144,
                available_mib: 4000,
            }),
            live_workers: workers,
            live_coordinators: coordinators,
            worker_cap: Some(cap),
            memory_floor_mib: Some(1536),
            load_limit: 4.0,
            load1: Some(0.5),
            cores: 4,
            git_author: false,
            measured: Default::default(),
            worker: Default::default(),
        }
    }

    #[test]
    fn room_counts_live_sessions_recorded_units_and_reservations_against_the_cap() {
        // A cap of 3 workers and one coordinator.
        assert!(room(Some(&facts(2, 1, 3)), 0, 0).headroom);
        assert!(!room(Some(&facts(3, 1, 3)), 0, 0).headroom, "full");
        assert!(
            !room(Some(&facts(2, 1, 3)), 0, 1).headroom,
            "a start in flight takes the slot"
        );
        assert!(
            !room(Some(&facts(1, 1, 3)), 3, 0).headroom,
            "recorded units the facts lag"
        );
        assert_eq!(room(Some(&facts(2, 1, 3)), 0, 0).load, 3);
        assert_eq!(
            room(None, 2, 1),
            Room {
                headroom: true,
                load: 3,
                places: u32::MAX
            }
        );
        assert_eq!(room(Some(&facts(1, 1, 4)), 0, 1).places, 2);
        assert_eq!(room(Some(&facts(5, 1, 3)), 0, 0).places, 0);
    }

    #[test]
    fn host_sessions_name_each_limit_that_is_hit_and_nothing_otherwise() {
        let mut hosts = HostSessions::default();
        hosts.add(None, 3, 1);
        hosts.add(Some(&facts(1, 1, 3)), 0, 0);
        assert_eq!((hosts.taken, hosts.limit, hosts.why()), (1, 3, None));
        hosts.add(Some(&facts(1, 0, 1)), 2, 1);
        assert_eq!((hosts.taken, hosts.limit), (4, 4));
        let why = hosts.why().unwrap();
        assert!(why.starts_with("4 of 4 worker sessions run"), "{why}");
        assert!(
            !why.contains("memory is below") && !why.contains("max_load"),
            "{why}"
        );

        let mut short = facts(0, 0, 3);
        short.memory = Some(crate::sessions::start_gate::MemoryFigures {
            limit_mib: 6144,
            available_mib: 100,
        });
        short.load1 = Some(9.0);
        let mut hosts = HostSessions::default();
        hosts.add(Some(&short), 0, 0);
        let why = hosts.why().unwrap();
        assert!(why.contains("min_available_mib"), "{why}");
        assert!(why.contains("max_load"), "{why}");
        assert!(!why.contains("worker sessions run"), "{why}");
    }

    #[test]
    fn a_host_filled_by_coordinator_sessions_names_its_session_limit() {
        // A cap of 3 workers: 2 workers and 2 coordinators leave no whole place.
        assert_eq!(room(Some(&facts(2, 2, 3)), 0, 0).places, 0);
        let mut hosts = HostSessions::default();
        hosts.add(Some(&facts(2, 2, 3)), 0, 0);
        let why = hosts.why().expect("the session limit is hit");
        let named = "2 of 3 worker sessions run and 2 coordinator sessions";
        assert!(why.starts_with(named), "{why}");
    }

    #[test]
    fn room_refuses_on_memory_and_load_like_the_start_gate() {
        let mut low = facts(0, 0, 3);
        low.memory = Some(crate::sessions::start_gate::MemoryFigures {
            limit_mib: 6144,
            available_mib: 100,
        });
        assert!(!room(Some(&low), 0, 0).headroom);
        assert_eq!(room(Some(&low), 0, 0).places, 0);
        let mut busy = facts(0, 0, 3);
        busy.load1 = Some(9.0);
        assert!(!room(Some(&busy), 0, 0).headroom);
    }

    #[test]
    fn a_full_daemon_is_skipped_for_the_one_with_room() {
        let repos = [repo("a", true)];
        let mut first = daemon("d1", 0, &["a"], &[]);
        let r = room(Some(&facts(3, 1, 3)), 0, 0);
        (first.headroom, first.load) = (r.headroom, r.load);
        let mut second = daemon("d2", 0, &["a"], &[]);
        let r = room(Some(&facts(0, 1, 3)), 0, 0);
        (second.headroom, second.load) = (r.headroom, r.load);
        assert_eq!(
            choose_daemon(&[first, second], &repos),
            Ok(vec!["d2".into()])
        );
    }

    #[test]
    fn every_repository_must_be_reachable_by_placement_or_token() {
        let repos = [repo("a", true), repo("b", true)];
        let both = daemon("d1", 0, &["a"], &["b"]);
        let half = daemon("d2", 0, &["a"], &[]);
        assert_eq!(choose_daemon(&[both, half], &repos), Ok(vec!["d1".into()]));
    }

    #[test]
    fn unhealthy_old_version_or_no_headroom_is_not_eligible() {
        let repos = [repo("a", true)];
        let mut sick = daemon("d1", 0, &["a"], &[]);
        sick.healthy = false;
        let mut old = daemon("d2", 0, &["a"], &[]);
        old.current_version = false;
        let mut full = daemon("d3", 0, &["a"], &[]);
        full.headroom = false;
        assert_eq!(
            choose_daemon(&[sick, old, full], &repos),
            Err(NoCandidate::NoCapacity)
        );
    }

    #[test]
    fn least_loaded_first_then_id() {
        let repos = [repo("a", true)];
        let cands = [
            daemon("d3", 2, &["a"], &[]),
            daemon("d2", 1, &[], &["a"]),
            daemon("d1", 1, &["a"], &[]),
        ];
        assert_eq!(
            choose_daemon(&cands, &repos),
            Ok(vec!["d1".into(), "d2".into(), "d3".into()])
        );
    }

    #[test]
    fn unreachable_repository_is_named_by_label_never_a_daemon() {
        let repos = [repo("a", true), repo("b", true)];
        let cands = [daemon("d1", 0, &["a"], &[])];
        assert_eq!(
            choose_daemon(&cands, &repos),
            Err(NoCandidate::Unreachable("b-label".into()))
        );
    }

    #[test]
    fn null_url_repository_is_reachable_only_by_its_placement() {
        let repos = [repo("m", false)];
        // A token cannot clone a repository with no URL.
        let token_only = daemon("d1", 0, &[], &["m"]);
        assert_eq!(
            choose_daemon(std::slice::from_ref(&token_only), &repos),
            Err(NoCandidate::Unreachable("m-label".into()))
        );
        let placed = daemon("d2", 5, &["m"], &[]);
        assert_eq!(
            choose_daemon(&[token_only, placed], &repos),
            Ok(vec!["d2".into()])
        );
    }

    /// #2816 FR-022: every check but room; a full daemon's author counts, an ineligible one's does not.
    #[test]
    fn the_author_of_a_daemon_counts_when_it_could_take_the_work_room_aside() {
        let repos = [repo("a", true)];
        let with = |mut c: Candidate| {
            c.git_author = Some(true);
            c
        };
        let plain = daemon("d1", 0, &["a"], &[]);
        assert_eq!(
            author(std::slice::from_ref(&plain), &repos),
            DaemonAuthor::Missing
        );
        let mut full = with(daemon("d2", 0, &["a"], &[]));
        full.headroom = false;
        assert_eq!(
            author(&[plain.clone(), full.clone()], &repos),
            DaemonAuthor::Present
        );
        let mut sick = with(daemon("d3", 0, &["a"], &[]));
        sick.healthy = false;
        let mut old = with(daemon("d4", 0, &["a"], &[]));
        old.current_version = false;
        let elsewhere = with(daemon("d5", 0, &[], &[]));
        let ineligible = [sick, old, elsewhere];
        assert_eq!(author(&ineligible, &repos), DaemonAuthor::NoneEligible);
        let mut mixed = ineligible.to_vec();
        mixed.push(plain.clone());
        assert_eq!(author(&mixed, &repos), DaemonAuthor::Missing);

        // Linked and not reported yet (a restarted orchestrator): not known, and not offered.
        let mut silent = daemon("d7", 0, &["a"], &[]);
        silent.git_author = None;
        mixed.push(silent.clone());
        assert_eq!(author(&mixed, &repos), DaemonAuthor::Unknown);
        assert!(with_author(vec![silent]).is_empty());
        mixed.push(full.clone());
        assert_eq!(author(&mixed, &repos), DaemonAuthor::Present);

        // Only daemons with an author are offered; when they are full, that is what is said.
        assert_eq!(
            choose_daemon(&with_author(vec![plain.clone(), full]), &repos),
            Err(NoCandidate::NoCapacity)
        );
        let busy = with(daemon("d6", 9, &["a"], &[]));
        assert_eq!(
            choose_daemon(&with_author(vec![plain, busy]), &repos),
            Ok(vec!["d6".into()])
        );
    }

    #[test]
    fn no_candidates_and_no_repositories() {
        assert_eq!(choose_daemon(&[], &[]), Err(NoCandidate::NoCapacity));
        assert_eq!(
            choose_daemon(&[daemon("d1", 0, &[], &[])], &[]),
            Ok(vec!["d1".into()])
        );
    }
}
