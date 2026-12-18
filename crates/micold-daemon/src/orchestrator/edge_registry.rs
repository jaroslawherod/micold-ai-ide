//! The control site's view of its edges (#2051, data-model.md): which `Edge` resources exist and
//! which of them has a live link. The controller ([`super::edge_controller`]) fills it from the
//! `Edge` resources and writes what it holds back as their status; the link task
//! ([`super::link`]) routes an `edge-mcp` announcement by it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use micold_core::edge::crd::Reason;
use micold_core::edge::EdgeName;
use micold_core::protocol::routing::WireDaemonId;
use tokio::sync::watch;

/// What the registry knows of one `Edge`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeState {
    /// A valid link is up.
    pub online: bool,
    /// Unix seconds of the last frame of the link, if one was ever up.
    pub last_seen: Option<u64>,
    /// Why it is offline, or the last refusal recorded on it.
    pub reason: Reason,
}

struct Entry {
    state: EdgeState,
    /// Counts links, so a link that ended after being replaced does not mark the new one down.
    generation: u64,
}

/// The `Edge` resources of this control site and their links.
pub struct EdgeRegistry {
    edges: Mutex<BTreeMap<EdgeName, Entry>>,
    changed: watch::Sender<u64>,
    /// Registry-wide link counter, so a recreated `Edge` never repeats a generation.
    links: std::sync::atomic::AtomicU64,
    proxy: Arc<super::edge_proxy::EdgeProxy>,
}

impl Default for EdgeRegistry {
    fn default() -> Self {
        Self {
            edges: Mutex::default(),
            changed: watch::channel(0).0,
            links: std::sync::atomic::AtomicU64::new(0),
            proxy: Arc::default(),
        }
    }
}

impl EdgeRegistry {
    /// The MCP calls over the edges' links (#2051, M2).
    pub fn proxy(&self) -> &Arc<super::edge_proxy::EdgeProxy> {
        &self.proxy
    }

    /// The names of the edges that exist.
    pub fn names(&self) -> Vec<EdgeName> {
        self.edges
            .lock()
            .expect("edge registry lock")
            .keys()
            .cloned()
            .collect()
    }

    fn edit<T>(&self, change: impl FnOnce(&mut BTreeMap<EdgeName, Entry>) -> T) -> T {
        let out = change(&mut self.edges.lock().expect("edge registry lock"));
        self.changed.send_modify(|n| *n += 1);
        out
    }

    /// Make the registry know exactly `names`: new ones start `Offline(NeverConnected)`, gone ones
    /// are forgotten (their link, if any, stays up until it drops; only a new link is checked against the resources).
    pub fn set_known(&self, names: &[EdgeName]) {
        let known = self.edges.lock().expect("edge registry lock");
        if known.len() == names.len() && names.iter().all(|n| known.contains_key(n)) {
            return;
        }
        drop(known);
        self.edit(|edges| {
            edges.retain(|name, _| names.contains(name));
            for name in names {
                edges.entry(name.clone()).or_insert(Entry {
                    state: EdgeState {
                        online: false,
                        last_seen: None,
                        reason: Reason::NeverConnected,
                    },
                    generation: 0,
                });
            }
        });
    }

    /// Whether an `Edge` named like `id` exists.
    pub fn is_edge(&self, id: &WireDaemonId) -> bool {
        id.as_str().parse::<EdgeName>().is_ok_and(|name| {
            self.edges
                .lock()
                .expect("edge registry lock")
                .contains_key(&name)
        })
    }

    /// Every edge with its state, by name.
    pub fn view(&self) -> Vec<(EdgeName, EdgeState)> {
        let edges = self.edges.lock().expect("edge registry lock");
        edges
            .iter()
            .map(|(name, entry)| (name.clone(), entry.state.clone()))
            .collect()
    }

    /// Resolves when the registry changed since the receiver last looked.
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    /// A link of edge `id` is up at `now` (Unix seconds); dropping the guard marks it down.
    /// `None` when no such `Edge` exists.
    pub fn link_up(self: &Arc<Self>, id: &WireDaemonId, now: u64) -> Option<EdgeLinkGuard> {
        let name: EdgeName = id.as_str().parse().ok()?;
        let generation = self.edit(|edges| {
            let entry = edges.get_mut(&name)?;
            entry.generation = self
                .links
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                + 1;
            entry.state = EdgeState {
                online: true,
                last_seen: Some(now),
                reason: entry.state.reason,
            };
            Some(entry.generation)
        })?;
        Some(EdgeLinkGuard {
            registry: Arc::clone(self),
            name,
            generation,
            closing: Mutex::new(Reason::LinkClosed),
        })
    }

    /// Record a refusal on the edge `id`, unless it has a live link (data-model.md States).
    pub fn refused(&self, id: &WireDaemonId, reason: Reason) {
        let Ok(name) = id.as_str().parse::<EdgeName>() else {
            return;
        };
        self.edit(|edges| {
            if let Some(entry) = edges.get_mut(&name).filter(|e| !e.state.online) {
                entry.state.reason = reason;
            }
        });
    }
}

/// A live edge link; dropping it marks the edge `Offline`.
pub struct EdgeLinkGuard {
    registry: Arc<EdgeRegistry>,
    name: EdgeName,
    generation: u64,
    closing: Mutex<Reason>,
}

impl EdgeLinkGuard {
    /// The link was heard at `now`.
    pub fn seen(&self, now: u64) {
        let mut edges = self.registry.edges.lock().expect("edge registry lock");
        if let Some(entry) = edges
            .get_mut(&self.name)
            .filter(|e| e.generation == self.generation)
        {
            // The controller reads at most every 15 s; waking it for every frame would only spin.
            entry.state.last_seen = Some(now);
        }
    }

    /// The reason the edge shows when this link ends (default `LinkClosed`).
    pub fn closing_because(&self, reason: Reason) {
        *self.closing.lock().expect("closing lock") = reason;
    }
}

impl EdgeLinkGuard {
    /// The link is lost: the edge shows offline now, not when the link's task ends after its
    /// deadline (FR-006).
    pub fn went_offline(&self) {
        let reason = *self.closing.lock().expect("closing lock");
        let generation = self.generation;
        self.registry.edit(|edges| {
            if let Some(entry) = edges
                .get_mut(&self.name)
                .filter(|e| e.generation == generation)
            {
                entry.state.online = false;
                entry.state.reason = reason;
            }
        });
    }
}

impl Drop for EdgeLinkGuard {
    fn drop(&mut self) {
        self.went_offline();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(text: &str) -> EdgeName {
        text.parse().unwrap()
    }

    fn id(text: &str) -> WireDaemonId {
        WireDaemonId::new(text).unwrap()
    }

    fn registry(names: &[&str]) -> Arc<EdgeRegistry> {
        let registry = Arc::new(EdgeRegistry::default());
        registry.set_known(&names.iter().map(|n| name(n)).collect::<Vec<_>>());
        registry
    }

    #[test]
    fn only_a_known_edge_is_an_edge() {
        let registry = registry(&["acme"]);
        assert!(registry.is_edge(&id("acme")));
        assert!(!registry.is_edge(&id("other")));
        registry.set_known(&[]);
        assert!(!registry.is_edge(&id("acme")));
    }

    #[test]
    fn a_new_edge_is_offline_never_connected() {
        let registry = registry(&["acme"]);
        let (_, state) = registry.view().remove(0);
        assert_eq!(
            state,
            EdgeState {
                online: false,
                last_seen: None,
                reason: Reason::NeverConnected
            }
        );
    }

    #[test]
    fn a_link_up_is_online_and_down_is_offline_link_closed() {
        let registry = registry(&["acme"]);
        let guard = registry.link_up(&id("acme"), 100).unwrap();
        guard.seen(130);
        let (_, state) = registry.view().remove(0);
        assert!(state.online);
        assert_eq!(state.last_seen, Some(130));
        drop(guard);
        let (_, state) = registry.view().remove(0);
        assert!(!state.online);
        assert_eq!(state.reason, Reason::LinkClosed);
        assert_eq!(state.last_seen, Some(130));
    }

    #[test]
    fn an_expired_certificate_is_the_reason_the_link_closed_with() {
        let registry = registry(&["acme"]);
        let guard = registry.link_up(&id("acme"), 1).unwrap();
        guard.closing_because(Reason::CertificateExpired);
        drop(guard);
        assert_eq!(registry.view()[0].1.reason, Reason::CertificateExpired);
    }

    #[test]
    fn a_replaced_link_ending_does_not_mark_the_new_one_down() {
        let registry = registry(&["acme"]);
        let old = registry.link_up(&id("acme"), 1).unwrap();
        let new = registry.link_up(&id("acme"), 2).unwrap();
        drop(old);
        assert!(registry.view()[0].1.online);
        drop(new);
        assert!(!registry.view()[0].1.online);
    }

    #[test]
    fn a_refusal_is_recorded_only_while_the_edge_has_no_live_link() {
        let registry = registry(&["acme"]);
        let guard = registry.link_up(&id("acme"), 1).unwrap();
        registry.refused(&id("acme"), Reason::DuplicateName);
        assert!(registry.view()[0].1.online);
        drop(guard);
        registry.refused(&id("acme"), Reason::DuplicateName);
        assert_eq!(registry.view()[0].1.reason, Reason::DuplicateName);
    }

    #[test]
    fn a_refusal_for_an_id_that_is_not_an_edge_name_is_ignored() {
        let registry = registry(&["acme"]);
        registry.refused(&id("a_b"), Reason::DuplicateName);
        assert_eq!(registry.view()[0].1.reason, Reason::NeverConnected);
    }

    #[test]
    fn a_replaced_link_hearing_the_edge_does_not_touch_the_new_one() {
        let registry = registry(&["acme"]);
        let old = registry.link_up(&id("acme"), 1).unwrap();
        let _new = registry.link_up(&id("acme"), 2).unwrap();
        old.seen(50);
        assert_eq!(registry.view()[0].1.last_seen, Some(2));
        registry.set_known(&[]);
        old.seen(60);
        assert!(registry.view().is_empty());
    }

    #[test]
    fn subscribers_see_link_and_known_set_changes() {
        let registry = registry(&["acme"]);
        let mut rx = registry.subscribe();
        rx.mark_unchanged();
        let guard = registry.link_up(&id("acme"), 1).unwrap();
        assert!(rx.has_changed().unwrap(), "link up");
        rx.mark_unchanged();
        registry.set_known(&[name("acme"), name("beta")]);
        assert!(rx.has_changed().unwrap(), "set_known");
        drop(guard);
    }

    #[test]
    fn no_link_without_an_edge() {
        assert!(registry(&[]).link_up(&id("acme"), 1).is_none());
    }
}
