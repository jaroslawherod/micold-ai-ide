//! Which daemon may start a session for a project (#2778, R5, FR-012, FR-087). Pure: the daemon
//! crate gathers each candidate's facts and reachability, this orders the eligible ones.

use std::collections::BTreeSet;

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

fn reaches(candidate: &Candidate, repository: &PlacedRepository) -> bool {
    candidate.placements.contains(&repository.id)
        || (repository.url.is_some() && candidate.clonable.contains(&repository.id))
}

/// The eligible daemons, least loaded first, ties by daemon id; or why there is none.
pub fn choose_daemon(
    candidates: &[Candidate],
    repositories: &[PlacedRepository],
) -> Result<Vec<String>, NoCandidate> {
    let mut eligible: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| c.healthy && c.current_version && c.headroom)
        .filter(|c| repositories.iter().all(|r| reaches(c, r)))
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
        }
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

    #[test]
    fn no_candidates_and_no_repositories() {
        assert_eq!(choose_daemon(&[], &[]), Err(NoCandidate::NoCapacity));
        assert_eq!(
            choose_daemon(&[daemon("d1", 0, &[], &[])], &[]),
            Ok(vec!["d1".into()])
        );
    }
}
