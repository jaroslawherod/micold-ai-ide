//! The facts each linked daemon pushed, kept in memory beside the registry (#2452, M17 of #2286).
//!
//! [`FactsBook`] holds the last [`DaemonFacts`] per daemon with the time the orchestrator received
//! them and the link they came on. [`FactsBook::views`] reads them against the registry: a daemon is
//! `placeable` only with a healthy record, an open transport, the capability announced, facts from
//! its current link and facts no older than [`FACTS_STALE`]. A [`FactsView`] has no serde and no
//! daemon id leaves the process through it: M18 reads it in process, and nothing here is on an
//! HTTP, MCP or agent path.

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};

use micold_core::orchestrator::facts::{DaemonFacts, FACTS_STALE};
use micold_core::orchestrator::record::Health;
use micold_core::orchestrator::registry::{LinkToken, Registry};
use micold_core::protocol::routing::WireDaemonId;
use micold_core::work_order::CAP_DAEMON_FACTS;

use super::Shared;

/// One daemon's last report.
#[derive(Debug, Clone, Copy)]
pub struct StoredFacts {
    pub facts: DaemonFacts,
    /// When the orchestrator received it, on its injected clock.
    pub received: Instant,
    /// The same moment in Unix seconds, for display.
    pub wall_secs: u64,
    /// The link it came on: a later link's facts replace it, a relink clears it.
    pub link: LinkToken,
}

/// What the orchestrator knows of one daemon's headroom.
#[derive(Debug, Clone)]
pub struct FactsView {
    pub daemon: WireDaemonId,
    /// The last facts; none for a daemon that never reported or did not announce the capability.
    pub facts: Option<DaemonFacts>,
    /// How long ago they were received.
    pub age: Option<Duration>,
    /// The registry's health of the record.
    pub health: Health,
    /// Whether M18 may place a unit on this daemon now.
    pub placeable: bool,
}

/// The last facts per daemon.
#[derive(Debug, Default)]
pub struct FactsBook {
    held: Mutex<BTreeMap<String, StoredFacts>>,
}

impl FactsBook {
    /// Keep `facts` of `daemon`, received on `link` at `now`, replacing its earlier entry.
    pub fn store(
        &self,
        daemon: &str,
        link: LinkToken,
        facts: DaemonFacts,
        now: Instant,
        wall: u64,
    ) {
        let _ = (daemon, link, facts, now, wall);
    }

    /// Forget what `daemon` reported.
    pub fn clear(&self, daemon: &str) {
        let _ = daemon;
    }

    /// One view per registry record, as of `now`.
    #[must_use]
    pub fn views(&self, registry: &Registry, now: Instant) -> Vec<FactsView> {
        let _ = (registry, now, &self.held, CAP_DAEMON_FACTS, FACTS_STALE);
        Vec::new()
    }
}

/// A handle onto a running orchestrator's facts, for a test and for M18's in-process read. It is
/// attached when the orchestrator starts, so the serve functions keep their signatures.
#[derive(Debug, Clone, Default)]
pub struct FactsProbe(std::sync::Arc<OnceLock<Weak<Shared>>>);

impl FactsProbe {
    /// The views of the orchestrator this probe is attached to; none before it starts.
    #[must_use]
    pub fn views(&self) -> Vec<FactsView> {
        let _ = (&self.0, PoisonError::<()>::into_inner);
        Vec::new()
    }

    /// The ids that hold a stored report, whatever the registry says: a test reads that a forgotten
    /// daemon's entry is gone, which no view can show.
    #[must_use]
    pub fn held(&self) -> Vec<String> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use micold_core::daemon_config::Kind;
    use micold_core::orchestrator::announce::LinkAnnouncement;
    use micold_core::orchestrator::facts::MemoryFigures;
    use micold_core::orchestrator::registry::Claim;
    use micold_core::protocol::version::PROTOCOL_VERSION;

    use super::*;

    fn facts(workers: u64) -> DaemonFacts {
        DaemonFacts {
            memory: Some(MemoryFigures {
                limit_mib: 6144,
                available_mib: 4000,
            }),
            live_workers: workers,
            live_coordinators: 0,
            worker_cap: Some(3),
            memory_floor_mib: Some(1536),
            load_limit: 4.0,
            load1: Some(0.5),
            cores: 4,
        }
    }

    fn announce(id: &str, facts_cap: bool) -> LinkAnnouncement {
        LinkAnnouncement {
            format: 1,
            id: WireDaemonId::new(id).unwrap(),
            kind: Kind::Host,
            name: id.to_owned(),
            protocol_version: PROTOCOL_VERSION,
            capabilities: if facts_cap {
                BTreeSet::from([CAP_DAEMON_FACTS.to_owned()])
            } else {
                BTreeSet::new()
            },
            tenant: None,
            streams: Vec::new(),
            boot_id: None,
            project_identities: Vec::new(),
        }
    }

    /// `id` linked and confirmed at `now`.
    fn link(registry: &mut Registry, id: &str, facts_cap: bool, now: Instant) -> LinkToken {
        let Claim::Reserved { link, .. } = registry.claim(&announce(id, facts_cap), now) else {
            panic!("not reserved");
        };
        registry.confirm(link, now, 100).unwrap();
        link
    }

    fn view(book: &FactsBook, registry: &Registry, now: Instant, id: &str) -> Option<FactsView> {
        book.views(registry, now)
            .into_iter()
            .find(|v| v.daemon.as_str() == id)
    }

    #[test]
    fn a_later_report_replaces_the_facts_and_their_time() {
        let t0 = Instant::now();
        let mut registry = Registry::new();
        let book = FactsBook::default();
        let a = link(&mut registry, "a", true, t0);
        book.store("a", a, facts(1), t0, 100);
        let later = t0 + Duration::from_secs(5);
        book.store("a", a, facts(2), later, 105);
        let seen = view(&book, &registry, later, "a").unwrap();
        assert_eq!(seen.facts, Some(facts(2)));
        assert_eq!(seen.age, Some(Duration::ZERO));
    }

    #[test]
    fn two_daemons_keep_their_own_facts_and_clear_forgets_one() {
        let t0 = Instant::now();
        let mut registry = Registry::new();
        let book = FactsBook::default();
        let a = link(&mut registry, "a", true, t0);
        let b = link(&mut registry, "b", true, t0);
        book.store("a", a, facts(1), t0, 100);
        book.store("b", b, facts(2), t0, 100);
        assert_eq!(
            view(&book, &registry, t0, "a").unwrap().facts,
            Some(facts(1))
        );
        assert_eq!(
            view(&book, &registry, t0, "b").unwrap().facts,
            Some(facts(2))
        );
        book.clear("a");
        let cleared = view(&book, &registry, t0, "a").unwrap();
        assert_eq!(
            (cleared.facts, cleared.age, cleared.placeable),
            (None, None, false)
        );
        assert!(view(&book, &registry, t0, "b").unwrap().placeable);
    }

    #[test]
    fn placeable_needs_health_a_live_link_and_facts_no_older_than_the_limit() {
        let t0 = Instant::now();
        let mut registry = Registry::new();
        let book = FactsBook::default();
        let a = link(&mut registry, "a", true, t0);
        book.store("a", a, facts(1), t0, 100);
        let at = |secs| t0 + Duration::from_secs(secs);
        assert!(view(&book, &registry, at(0), "a").unwrap().placeable);
        assert!(
            view(&book, &registry, at(30), "a").unwrap().placeable,
            "at the limit"
        );
        let stale = view(&book, &registry, at(31), "a").unwrap();
        assert!(!stale.placeable, "past the limit");
        assert_eq!(stale.facts, Some(facts(1)), "stale facts stay readable");
        assert_eq!(stale.health, Health::Online);
        // The transport ended: not placeable at once, the facts and their age stay readable.
        registry.ended(a);
        let ended = view(&book, &registry, at(1), "a").unwrap();
        assert!(!ended.placeable);
        assert_eq!(ended.facts, Some(facts(1)));
        assert_eq!(ended.age, Some(Duration::from_secs(1)));
        assert_eq!(ended.health, Health::Online);
    }

    #[test]
    fn facts_from_an_earlier_link_do_not_make_the_new_link_placeable() {
        let t0 = Instant::now();
        let mut registry = Registry::new();
        let book = FactsBook::default();
        let old = link(&mut registry, "a", true, t0);
        book.store("a", old, facts(1), t0, 100);
        registry.ended(old);
        let _new = link(&mut registry, "a", true, t0);
        assert!(!view(&book, &registry, t0, "a").unwrap().placeable);
    }

    #[test]
    fn a_daemon_without_the_capability_reads_unknown_and_an_unknown_daemon_is_ignored() {
        let t0 = Instant::now();
        let mut registry = Registry::new();
        let book = FactsBook::default();
        let old = link(&mut registry, "old", false, t0);
        book.store("old", old, facts(1), t0, 100);
        book.store("ghost", old, facts(1), t0, 100);
        let seen = view(&book, &registry, t0, "old").unwrap();
        assert_eq!((seen.facts, seen.age, seen.placeable), (None, None, false));
        assert!(view(&book, &registry, t0, "ghost").is_none());
        assert_eq!(book.views(&registry, t0).len(), 1);
    }
}
