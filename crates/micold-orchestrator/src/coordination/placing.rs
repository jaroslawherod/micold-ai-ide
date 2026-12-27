//! Where a start may go: the daemons as candidates, the room each has and what is said when none has
//! any.

use std::collections::BTreeMap;

use micold_core::coordination::board::Pool;
use micold_core::coordination::placement::{could_take, Candidate, HostSessions, PlacedRepository};
use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::fleet::facts::DaemonFacts;
use micold_core::fleet::store::UnitStore;
use micold_core::platform::protocol::messages::CoordinatorCallError;

use super::coordinator_calls::names_project;
use super::start_flow::NO_HOST_ROOM;
use crate::coordination::reservations_store::SqlReservationStore;
use crate::workspaces::projects_store::ProjectRow;

/// Fill each candidate's `headroom` and `load` (FR-012, SC-006): from the daemon's last fresh
/// facts (its start gate's cap, memory and load), the running units placed on it and the
/// reservations held on it, so concurrent starts see each other.
pub fn apply_room(
    candidates: &mut [Candidate],
    facts: &BTreeMap<String, DaemonFacts>,
    units: &dyn UnitStore,
    reservations: &SqlReservationStore,
    now: i64,
) -> Result<(), String> {
    let running = units.units().map_err(|e| e.to_string())?;
    for candidate in candidates {
        let (recorded, held) = taken_on(&candidate.daemon, &running, reservations, now)?;
        let room = micold_core::coordination::placement::room(
            facts.get(&candidate.daemon),
            recorded,
            held,
        );
        (candidate.headroom, candidate.load) = (room.headroom, room.load);
    }
    Ok(())
}

/// The running units on `daemon` that have a process, and the reservations held on it.
pub(crate) fn taken_on(
    daemon: &str,
    running: &[StoredUnit],
    reservations: &SqlReservationStore,
    now: i64,
) -> Result<(u64, u32), String> {
    let recorded = running
        .iter()
        .filter(|u| u.record.state == UnitState::Running && u.daemon == daemon)
        // A parked worker has no process, until its resume is claimed (#2814 FR-031).
        .filter(|u| !u.is_parked() || u.parking.resume_started_at.is_some())
        .count() as u64;
    let held = reservations.held(daemon, now).map_err(|e| e.to_string())?;
    Ok((recorded, held))
}

/// The sessions and limits of the hosts that could take work over `repositories` (#2937).
pub(crate) fn host_sessions(
    candidates: &[Candidate],
    repositories: &[PlacedRepository],
    facts: &BTreeMap<String, DaemonFacts>,
    units: &dyn UnitStore,
    reservations: &SqlReservationStore,
    now: i64,
) -> Result<HostSessions, String> {
    let running = units.units().map_err(|e| e.to_string())?;
    let mut hosts = HostSessions::default();
    for candidate in candidates.iter().filter(|c| could_take(c, repositories)) {
        let (recorded, held) = taken_on(&candidate.daemon, &running, reservations, now)?;
        hosts.add(facts.get(&candidate.daemon), recorded, held);
    }
    Ok(hosts)
}

/// `refused`, with the limit that the hosts hit when it is for want of room on all of them.
pub(crate) fn name_limit(
    mut refused: CoordinatorCallError,
    hosts: &HostSessions,
) -> CoordinatorCallError {
    if refused.message == NO_HOST_ROOM {
        if let Some(why) = hosts.why() {
            refused.message = format!("{NO_HOST_ROOM}: {why}");
        }
    }
    refused
}

/// Takes the machines whose next place is kept for a first task out of `candidates` (#2956 FR-017). The
/// title of that task when there was room but for it.
pub(crate) fn leave_kept(
    candidates: &mut [Candidate],
    kept: &BTreeMap<Pool, String>,
) -> Option<String> {
    let mut first = None;
    for candidate in candidates.iter_mut().filter(|c| c.headroom) {
        if let Some(title) = kept.get(&Pool::Machine(candidate.daemon.clone())) {
            candidate.headroom = false;
            first = Some(title.clone());
        }
    }
    first
}

/// `refused` for want of room is about the room that the task `first` keeps, when there is one.
pub(crate) fn or_kept(
    refused: CoordinatorCallError,
    first: Option<&str>,
    of_task: bool,
) -> CoordinatorCallError {
    match first {
        Some(title) if refused.code == "no_capacity" => super::queue::kept_refusal(title, of_task),
        _ => refused,
    }
}

/// The daemons' facts that are not stale, by daemon id: what a start's room is read from.
pub(crate) fn fresh_facts(
    shared: &crate::platform::runtime::Shared,
) -> BTreeMap<String, DaemonFacts> {
    shared
        .facts()
        .views(&shared.registry(), shared.now())
        .into_iter()
        .filter(|v| {
            v.age
                .is_some_and(|age| age <= micold_core::fleet::facts::FACTS_STALE)
        })
        .filter_map(|v| Some((v.daemon.as_str().to_owned(), v.facts?)))
        .collect()
}

/// The daemons that answer and speak the current protocol.
pub(crate) fn online_daemons(shared: &crate::platform::runtime::Shared) -> Vec<String> {
    use micold_core::fleet::record::Health;
    let current = micold_core::platform::protocol::version::PROTOCOL_VERSION;
    let daemons = shared.registry().list().into_iter();
    daemons
        .filter(|d| d.health == Health::Online && d.protocol_version == current)
        .map(|d| d.id.as_str().to_owned())
        .collect()
}

/// Whether the daemon `only` (#2814 FR-031), or with `None` some online daemon of the current
/// protocol, has room for one more worker: the start gate `start_task` meets (FR-062). **Blocking.**
pub(crate) fn room_on(
    shared: &crate::platform::runtime::Shared,
    coordination: &crate::coordination::service::CoordinationService,
    only: Option<&str>,
) -> bool {
    let mut candidates: Vec<Candidate> = online_daemons(shared)
        .into_iter()
        .filter(|d| only.is_none_or(|only| d == only))
        .map(|daemon| Candidate {
            daemon,
            healthy: true,
            current_version: true,
            headroom: true,
            load: 0,
            placements: Default::default(),
            clonable: Default::default(),
            git_author: Some(false),
        })
        .collect();
    let reservations = SqlReservationStore::new(
        std::sync::Arc::clone(&coordination.reservations_db),
        Default::default(),
    );
    let facts = fresh_facts(shared);
    let room = apply_room(
        &mut candidates,
        &facts,
        &*coordination.units,
        &reservations,
        coordination.now(),
    );
    room.is_ok() && candidates.iter().any(|c| c.headroom)
}

/// The id a repository is placed by: its own, or, with no URL, its project's identity, which is
/// what `project_holding` finds its placement by (R16).
pub(crate) fn placed_id(
    identity: &str,
    repo: &micold_core::workspaces::repository::Repository,
) -> String {
    if repo.url.is_none() {
        identity.to_owned()
    } else {
        repo.id.clone()
    }
}

/// Every daemon as a candidate for work on the project `named` (its room is [`apply_room`]'s).
pub(crate) fn candidates_for(
    shared: &crate::platform::runtime::Shared,
    rows: &[ProjectRow],
    named: &str,
) -> Vec<Candidate> {
    use micold_core::fleet::record::Health;
    use micold_core::workspaces::project_identity::ProjectIdentity;
    // The last report of the link counts, stale or not: an author does not go out of date (R3). A
    // daemon with no report yet (its link, or the orchestrator, is new) is not in it.
    let authors: BTreeMap<String, bool> = shared
        .facts()
        .views(&shared.registry(), shared.now())
        .into_iter()
        .filter_map(|v| Some((v.daemon.as_str().to_owned(), v.facts?.git_author)))
        .collect();
    shared
        .registry()
        .list()
        .into_iter()
        .map(|d| Candidate {
            daemon: d.id.as_str().to_owned(),
            healthy: d.health == Health::Online,
            current_version: d.protocol_version
                == micold_core::platform::protocol::version::PROTOCOL_VERSION,
            // The room is filled in below, where the store can be read off the runtime.
            headroom: true,
            load: 0,
            // A repository is placed where its URL's identity is held; one with no URL (a migrated
            // project) where its project has a placement (R16).
            placements: rows
                .iter()
                .filter(|r| names_project(&r.identity, &r.name, named))
                .flat_map(|r| r.repositories.iter().map(move |repo| (r, repo)))
                .filter(|(r, repo)| match repo.url.as_deref() {
                    Some(url) => ProjectIdentity::from_remote_url(url)
                        .is_some_and(|i| d.project_identities.contains(&i)),
                    None => r
                        .placements
                        .iter()
                        .any(|(daemon, _)| daemon == d.id.as_str()),
                })
                .map(|(r, repo)| placed_id(&r.identity, repo))
                .collect(),
            clonable: Default::default(),
            git_author: authors.get(d.id.as_str()).copied(),
        })
        .collect()
}

/// The repositories of `row` as placement needs them.
pub(crate) fn placed_of(row: &ProjectRow) -> Vec<PlacedRepository> {
    row.repositories
        .iter()
        .map(|repo| PlacedRepository {
            id: placed_id(&row.identity, repo),
            label: repo.label.clone(),
            url: repo.url.clone(),
        })
        .collect()
}

/// The row of the project a call `named`.
pub(crate) fn row_of<'a>(rows: &'a [ProjectRow], named: &str) -> Option<&'a ProjectRow> {
    rows.iter()
        .find(|r| names_project(&r.identity, &r.name, named))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2956 FR-017: what is short because of a first task says so, and what is just full does not.
    #[test]
    fn a_kept_place_of_a_machine_is_no_candidate_and_its_refusal_names_the_first_task() {
        let at = |daemon: &str, headroom| Candidate {
            daemon: daemon.to_owned(),
            healthy: true,
            current_version: true,
            headroom,
            load: 0,
            placements: Default::default(),
            clonable: Default::default(),
            git_author: Some(true),
        };
        let kept = |machine: &str| {
            let machine = Pool::Machine(machine.to_owned());
            BTreeMap::from([(machine, "Fix the checks".to_owned())])
        };
        let mut both = [at("d1", true), at("d2", true)];
        let first = leave_kept(&mut both, &kept("d1"));
        assert_eq!(both.map(|c| c.headroom), [false, true]);
        let refused = |first: Option<&str>| {
            let full = CoordinatorCallError::new("no_capacity", "full");
            or_kept(full, first, true)
        };
        let named = refused(first.as_deref());
        assert_eq!(named.code, "kept_for_first");
        assert!(named.message.contains("Fix the checks"));
        let first = leave_kept(&mut [at("d1", false)], &kept("d1"));
        assert_eq!(refused(first.as_deref()).code, "no_capacity");
    }

    #[test]
    fn a_repository_with_no_url_is_placed_by_its_projects_identity() {
        let repo = |url: Option<&str>| micold_core::workspaces::repository::Repository {
            id: "r1".into(),
            label: "demo".into(),
            url: url.map(str::to_owned),
            default_branch: None,
            harness: true,
        };
        assert_eq!(placed_id("local:x", &repo(None)), "local:x");
        assert_eq!(placed_id("local:x", &repo(Some("https://h/o/r"))), "r1");
    }
}
