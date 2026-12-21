//! The registry: a pure state machine (data-model.md). Every method takes the time it needs, so it
//! is tested with no socket and no clock. Shared behind one `Mutex` by the daemon crate, which
//! never holds the lock across an `.await`.

use std::collections::BTreeMap;
use std::time::Instant;

use super::announce::{LinkAnnouncement, RefuseReason};
use super::liveness::Heartbeat;
use super::record::{DaemonRecord, Health};
use crate::project_identity::ProjectIdentity;
use crate::protocol::keepalive::{KeepaliveAction, LIVENESS_DEADLINE};
use crate::protocol::routing::WireDaemonId;
use crate::protocol::version::{MIN_COMPATIBLE_PROTOCOL_VERSION, PROTOCOL_VERSION};

/// One accepted link, in memory only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LinkToken(u64);

/// The registry as it stands after a change, stamped so a saver can skip an older one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// Strictly increasing across mutating calls.
    pub seq: u64,
    /// Every record, sorted by id.
    pub records: Vec<DaemonRecord>,
}

/// The answer to [`Registry::claim`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Claim {
    /// The announcement is accepted; `Hello` is pending. No record changed.
    Reserved {
        /// The reservation.
        link: LinkToken,
        /// The registry after the call.
        snapshot: Snapshot,
    },
    /// Refused; no record changed.
    Refused(RefuseReason),
    /// Refused for its protocol version, and the id is now listed `needs-update`.
    NeedsUpdate {
        /// The registry after the call.
        snapshot: Snapshot,
    },
}

/// Why a reserved link ended before it was confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimFailure {
    /// `Hello` named a protocol version or schema this build does not speak.
    VersionMismatch {
        /// The protocol version the `Hello` named: the one the record lists.
        daemon_version: u32,
    },
    /// `Hello` came from another build of the same contract.
    BuildMismatch,
    /// `Hello` failed authentication.
    AuthRejected,
    /// No `Hello` came, or the connection closed.
    Dropped,
}

/// A confirmed link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirmed {
    /// The registry after the call.
    pub snapshot: Snapshot,
}

/// Why [`Registry::confirm`] changed nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmRefused {
    /// The token is replaced, released or unknown.
    Stale,
    /// Another link for the id is live.
    AlreadyLinked,
}

/// What a call about one link found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkAction {
    /// The token is replaced, released or unknown: nothing changed.
    Stale,
    /// The call applied; nothing is due.
    Idle,
    /// Send the daemon a `LinkPing` now.
    SendPing,
    /// The daemon has been silent past the deadline: its record is `offline`.
    Expired,
}

/// What [`Registry::forget`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forgotten {
    /// The record is gone, with its link slot.
    Removed,
    /// The daemon is linked (or linking): nothing changed.
    Online,
    /// No such record: nothing changed.
    Unknown,
}

/// Where an id's link is, derived from the registry's tables. An id with no entry is `Closed`: it
/// never linked, was restored, or its transport ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinkState {
    /// The preamble was accepted and `Hello` is pending.
    Reserved,
    /// Confirmed and answering.
    Live,
    /// Confirmed, open, past its deadline: the record is `offline`.
    Silent,
    /// No link.
    Closed,
}

/// A link whose preamble was accepted and whose `Hello` is pending.
#[derive(Debug, Clone)]
struct Reservation {
    link: LinkToken,
    /// When it was taken: it lasts at most [`LIVENESS_DEADLINE`] from then.
    at: Instant,
    announced: LinkAnnouncement,
}

/// One id's links: the confirmed one, and a reservation that may replace it once its `Hello`
/// is confirmed. The old token stays valid during the reservation.
#[derive(Debug, Clone, Default)]
struct Slot {
    confirmed: Option<LinkToken>,
    /// The confirmed link's transport has ended: it no longer holds the id.
    ended: bool,
    reserved: Option<Reservation>,
}

impl Slot {
    fn is_empty(&self) -> bool {
        self.confirmed.is_none() && self.reserved.is_none()
    }
}

/// The daemon registry.
#[derive(Debug, Default)]
pub struct Registry {
    records: BTreeMap<WireDaemonId, DaemonRecord>,
    /// Per id: its confirmed link and its pending reservation.
    links: BTreeMap<WireDaemonId, Slot>,
    /// The heartbeat of each confirmed link.
    beats: BTreeMap<LinkToken, Heartbeat>,
    next_token: u64,
    seq: u64,
}

impl Registry {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// The registry a restart starts from (FR-004): every saved record, listed `offline` with no
    /// link until its daemon links again. A saved `needs-update` is `offline` too: the mismatch is
    /// re-derived when the daemon relinks. Of two records with one id, the later wins.
    pub fn restore(records: impl IntoIterator<Item = DaemonRecord>) -> Self {
        let records = records
            .into_iter()
            .map(|record| {
                let record = DaemonRecord {
                    health: Health::Offline,
                    ..record
                };
                (record.id.clone(), record)
            })
            .collect();
        Self {
            records,
            ..Self::default()
        }
    }

    /// Take an announcement at `now`: reserve a link for its id, or refuse (FR-006, FR-007). A
    /// reservation (for at most [`LIVENESS_DEADLINE`]) or a live link refuses a rival
    /// `AlreadyLinked`, or `VersionMismatch` for a mismatched claim on a live id; neither changes a
    /// record. A current-version claim on a closed or silent link is reserved beside it; the old
    /// link is replaced at [`Registry::confirm`]. A mismatched claim on an id with no live link is
    /// refused and the id is recorded `needs-update`; a silent link on it is closed.
    pub fn claim(&mut self, announcement: &LinkAnnouncement, now: Instant) -> Claim {
        self.claim_within(
            announcement,
            now,
            MIN_COMPATIBLE_PROTOCOL_VERSION..=PROTOCOL_VERSION,
        )
    }

    /// [`Registry::claim`] with the accepted protocol versions given (#2126, research D13): an
    /// announcement inside `accepted` is current, one outside it mismatched. Tests pass a wider
    /// range than the production one to exercise it before any bump.
    pub fn claim_within(
        &mut self,
        announcement: &LinkAnnouncement,
        now: Instant,
        accepted: std::ops::RangeInclusive<u32>,
    ) -> Claim {
        self.expire_reservation(&announcement.id, now);
        let mismatched = !accepted.contains(&announcement.protocol_version);
        match (self.link_state(&announcement.id), mismatched) {
            (LinkState::Reserved, _) | (LinkState::Live, false) => {
                Claim::Refused(RefuseReason::AlreadyLinked)
            }
            (LinkState::Live, true) => Claim::Refused(RefuseReason::VersionMismatch),
            (LinkState::Silent | LinkState::Closed, true) => {
                self.close_confirmed(&announcement.id);
                self.record_needs_update(announcement);
                Claim::NeedsUpdate {
                    snapshot: self.snapshot(),
                }
            }
            (LinkState::Silent | LinkState::Closed, false) => {
                self.next_token += 1;
                let link = LinkToken(self.next_token);
                self.links
                    .entry(announcement.id.clone())
                    .or_default()
                    .reserved = Some(Reservation {
                    link,
                    at: now,
                    announced: announcement.clone(),
                });
                Claim::Reserved {
                    link,
                    snapshot: self.snapshot(),
                }
            }
        }
    }

    /// Release `id`'s reservation if it was taken [`LIVENESS_DEADLINE`] or more before `now`. No
    /// record changes; the expired token turns `Stale`.
    fn expire_reservation(&mut self, id: &WireDaemonId, now: Instant) {
        let expired = self.links.get(id).is_some_and(|slot| {
            slot.reserved.as_ref().is_some_and(|reservation| {
                now.saturating_duration_since(reservation.at) >= LIVENESS_DEADLINE
            })
        });
        if expired {
            self.take_reservation(id);
        }
    }

    fn link_state(&self, id: &WireDaemonId) -> LinkState {
        let Some(slot) = self.links.get(id) else {
            return LinkState::Closed;
        };
        match (&slot.reserved, slot.confirmed) {
            (Some(_), _) => LinkState::Reserved,
            (None, Some(_)) if slot.ended => LinkState::Closed,
            (None, Some(token)) if self.beats.get(&token).is_some_and(Heartbeat::is_silent) => {
                LinkState::Silent
            }
            (None, Some(_)) => LinkState::Live,
            (None, None) => LinkState::Closed,
        }
    }

    /// Whether `id`'s confirmed link is open and answering.
    fn confirmed_is_live(&self, id: &WireDaemonId) -> bool {
        self.links
            .get(id)
            .filter(|slot| !slot.ended)
            .and_then(|slot| slot.confirmed)
            .and_then(|token| self.beats.get(&token))
            .is_some_and(|beat| !beat.is_silent())
    }

    /// Whether `id` has a confirmed link whose transport is still open (#2452): false for an
    /// unknown id, a reservation only, or an ended transport.
    #[must_use]
    pub fn link_live(&self, id: &WireDaemonId) -> bool {
        self.links
            .get(id)
            .is_some_and(|slot| slot.confirmed.is_some() && !slot.ended)
    }

    /// Close `id`'s confirmed link: its token turns `Stale`.
    fn close_confirmed(&mut self, id: &WireDaemonId) {
        if let Some(slot) = self.links.get_mut(id) {
            if let Some(token) = slot.confirmed.take() {
                self.beats.remove(&token);
            }
            slot.ended = false;
        }
        self.drop_if_empty(id);
    }

    /// Remove and return `id`'s reservation.
    fn take_reservation(&mut self, id: &WireDaemonId) -> Option<Reservation> {
        let reservation = self.links.get_mut(id)?.reserved.take();
        self.drop_if_empty(id);
        reservation
    }

    fn drop_if_empty(&mut self, id: &WireDaemonId) {
        if self.links.get(id).is_some_and(Slot::is_empty) {
            self.links.remove(id);
        }
    }

    /// The id `link` holds a reservation for.
    fn reserved_id(&self, link: LinkToken) -> Option<WireDaemonId> {
        self.links
            .iter()
            .find(|(_, slot)| slot.reserved.as_ref().is_some_and(|r| r.link == link))
            .map(|(id, _)| id.clone())
    }

    /// The id `link` is the confirmed link of.
    fn confirmed_id(&self, link: LinkToken) -> Option<WireDaemonId> {
        self.links
            .iter()
            .find(|(_, slot)| slot.confirmed == Some(link))
            .map(|(id, _)| id.clone())
    }

    /// List `announced` as `needs-update`, keeping the last seen of the record it replaces.
    fn record_needs_update(&mut self, announced: &LinkAnnouncement) {
        let mut record = DaemonRecord::new(
            announced.id.clone(),
            announced.kind,
            &announced.name,
            announced.protocol_version,
            announced.capabilities.clone(),
            announced.tenant.as_deref(),
        );
        record.health = Health::NeedsUpdate;
        let earlier = self.records.get(&announced.id);
        record.last_seen = earlier.map_or(0, |earlier| earlier.last_seen);
        record.project_identities = merged_identities(&announced.project_identities, earlier);
        record.hidden_from_peers = announced.hidden_from_peers;
        self.records.insert(announced.id.clone(), record);
    }

    /// A reserved `link` ended without a confirmed `Hello`: the reservation is released. A
    /// `VersionMismatch` lists the id `needs-update` and closes a silent old link, as a mismatched
    /// claim does, unless the old link answered during the reservation; the other reasons change
    /// no record. A token that is not a reservation is `Stale` and changes nothing, so a live
    /// link's record is never touched.
    pub fn claim_failed(
        &mut self,
        link: LinkToken,
        reason: ClaimFailure,
    ) -> (LinkAction, Option<Snapshot>) {
        let Some(id) = self.reserved_id(link) else {
            return (LinkAction::Stale, None);
        };
        let reservation = self.take_reservation(&id).expect("found above");
        let ClaimFailure::VersionMismatch { daemon_version } = reason else {
            return (LinkAction::Idle, None);
        };
        if self.confirmed_is_live(&id) {
            return (LinkAction::Idle, None);
        }
        self.close_confirmed(&id);
        self.record_needs_update(&LinkAnnouncement {
            protocol_version: daemon_version,
            ..reservation.announced
        });
        (LinkAction::Idle, Some(self.snapshot()))
    }

    /// A good `Hello` arrived on `link` at `now`: upsert the record `online`, last seen
    /// `wall_secs`, start the link's heartbeat and close the link it replaces. If that old link
    /// answered during the reservation it is live again: the reservation is released and nothing
    /// else changes (`AlreadyLinked`).
    pub fn confirm(
        &mut self,
        link: LinkToken,
        now: Instant,
        wall_secs: u64,
    ) -> Result<Confirmed, ConfirmRefused> {
        let Some(id) = self.reserved_id(link) else {
            return Err(ConfirmRefused::Stale);
        };
        let reservation = self.take_reservation(&id).expect("found above");
        if self.confirmed_is_live(&id) {
            return Err(ConfirmRefused::AlreadyLinked);
        }
        self.close_confirmed(&id);
        let announced = reservation.announced;
        let identities = merged_identities(&announced.project_identities, self.records.get(&id));
        let mut record = DaemonRecord::new(
            announced.id,
            announced.kind,
            &announced.name,
            announced.protocol_version,
            announced.capabilities,
            announced.tenant.as_deref(),
        );
        record.project_identities = identities;
        record.hidden_from_peers = announced.hidden_from_peers;
        record.health = Health::Online;
        record.last_seen = wall_secs;
        self.records.insert(id.clone(), record);
        self.links.entry(id).or_default().confirmed = Some(link);
        self.beats.insert(link, Heartbeat::new(now));
        Ok(Confirmed {
            snapshot: self.snapshot(),
        })
    }

    /// A frame, of any kind, arrived on `link` at `now` (wall time `wall_secs`): the daemon is
    /// `online` and last seen then. Another daemon's record is never touched. A record that needs
    /// an update stays so: a reachable daemon of the wrong version is not usable.
    pub fn answered(
        &mut self,
        link: LinkToken,
        now: Instant,
        wall_secs: u64,
    ) -> (LinkAction, Option<Snapshot>) {
        let (action, snapshot, _) = self.answered_noting(link, now, wall_secs);
        (action, snapshot)
    }

    /// [`Self::answered`], and whether the daemon's health changed. A change of the last-seen
    /// second alone is saved but is nothing a client lists, so it wakes nobody (BUG-2213).
    pub fn answered_noting(
        &mut self,
        link: LinkToken,
        now: Instant,
        wall_secs: u64,
    ) -> (LinkAction, Option<Snapshot>, bool) {
        let Some(beat) = self.beats.get_mut(&link) else {
            return (LinkAction::Stale, None, false);
        };
        beat.answered(now);
        let record = self.record_of(link);
        let (changed, health_changed) = record.map_or((false, false), |record| {
            let before = (record.health, record.last_seen);
            if record.health == Health::Offline {
                record.health = Health::Online;
            }
            record.last_seen = wall_secs;
            (
                before != (record.health, record.last_seen),
                before.0 != record.health,
            )
        });
        (
            LinkAction::Idle,
            changed.then(|| self.snapshot()),
            health_changed,
        )
    }

    /// The link loop's timer fired at `now`: what is due. `Expired` turns an `online` record
    /// `offline` (its last seen stays the last answer's time) and returns the new snapshot.
    pub fn tick(&mut self, link: LinkToken, now: Instant) -> (LinkAction, Option<Snapshot>) {
        let Some(beat) = self.beats.get_mut(&link) else {
            return (LinkAction::Stale, None);
        };
        match beat.tick(now) {
            KeepaliveAction::Idle => (LinkAction::Idle, None),
            KeepaliveAction::SendPing => (LinkAction::SendPing, None),
            KeepaliveAction::Expired => {
                let went_offline = self.record_of(link).is_some_and(|record| {
                    let online = record.health == Health::Online;
                    if online {
                        record.health = Health::Offline;
                    }
                    online
                });
                (LinkAction::Expired, went_offline.then(|| self.snapshot()))
            }
        }
    }

    fn record_of(&mut self, link: LinkToken) -> Option<&mut DaemonRecord> {
        let id = self.confirmed_id(link)?;
        self.records.get_mut(&id)
    }

    /// The transport of the confirmed `link` ended: its id is free for a new claim at once
    /// (FR-007), but the record keeps its health and the link's heartbeat runs on, so the record
    /// turns `offline` at the deadline (a drop is silence) unless a new link replaces it first.
    pub fn ended(&mut self, link: LinkToken) -> (LinkAction, Option<Snapshot>) {
        let Some(slot) = self
            .links
            .values_mut()
            .find(|slot| slot.confirmed == Some(link))
        else {
            return (LinkAction::Stale, None);
        };
        slot.ended = true;
        (LinkAction::Idle, None)
    }

    /// The transport of `link` ended: its reservation or confirmed link is released. The record
    /// keeps its health; the link's own loop lets the deadline run out first.
    pub fn closed(&mut self, link: LinkToken) -> (LinkAction, Option<Snapshot>) {
        if let Some(id) = self.confirmed_id(link) {
            self.close_confirmed(&id);
        } else if let Some(id) = self.reserved_id(link) {
            self.take_reservation(&id);
        } else {
            return (LinkAction::Stale, None);
        }
        (LinkAction::Idle, Some(self.snapshot()))
    }

    /// Drop the record of `id` (#2061 M5g3a). Refused while a link is live or being made; a silent
    /// link is closed with it (its token turns `Stale`, so its loop ends). The daemon is a stateless
    /// worker outside local mode (#2126), so nothing else the orchestrator holds names it: its
    /// projects and sessions are listed from live links only.
    pub fn forget(&mut self, id: &WireDaemonId) -> (Forgotten, Option<Snapshot>) {
        let Some(record) = self.records.get(id) else {
            return (Forgotten::Unknown, None);
        };
        if record.health == Health::Online
            || matches!(self.link_state(id), LinkState::Live | LinkState::Reserved)
        {
            return (Forgotten::Online, None);
        }
        self.close_confirmed(id);
        self.records.remove(id);
        (Forgotten::Removed, Some(self.snapshot()))
    }

    /// The confirmed `link` is being reset on purpose (#2061 M5g3a): its record turns `offline` at
    /// once and the id is free for the daemon's next link, which the daemon dials by itself.
    pub fn reset(&mut self, link: LinkToken) -> (LinkAction, Option<Snapshot>) {
        let Some(id) = self.confirmed_id(link) else {
            return (LinkAction::Stale, None);
        };
        if let Some(record) = self.records.get_mut(&id) {
            if record.health == Health::Online {
                record.health = Health::Offline;
            }
        }
        self.close_confirmed(&id);
        (LinkAction::Idle, Some(self.snapshot()))
    }

    /// The link `id` is confirmed on now: a daemon that relinks has another, even when its record
    /// never showed offline in between (#2126 M7: a quick restart is not seen by a poll).
    pub fn confirmed_link(&self, id: &WireDaemonId) -> Option<LinkToken> {
        self.links.get(id).and_then(|slot| slot.confirmed)
    }

    /// Replace `id`'s stored project identities with those of a catalogue the orchestrator just
    /// read (#1727). Sorted and deduplicated; a snapshot when the stored set changed, so the store
    /// saves it. An unknown daemon changes nothing.
    pub fn set_project_identities(
        &mut self,
        id: &WireDaemonId,
        identities: impl IntoIterator<Item = ProjectIdentity>,
    ) -> Option<Snapshot> {
        let mut identities: Vec<ProjectIdentity> = identities.into_iter().collect();
        identities.sort();
        identities.dedup();
        let record = self.records.get_mut(id)?;
        if record.project_identities == identities {
            return None;
        }
        record.project_identities = identities;
        Some(self.snapshot())
    }

    /// The daemons whose stored identities hold `identity`, online or not, sorted by id (#1727).
    pub fn daemons_with_identity(&self, identity: &ProjectIdentity) -> Vec<WireDaemonId> {
        self.records
            .values()
            .filter(|record| record.project_identities.contains(identity))
            .map(|record| record.id.clone())
            .collect()
    }

    /// The daemons a call of `caller` about `identity` may reach (#1727, FR-004): `None` when the
    /// caller's own record does not hold `identity`; else the other daemons holding it, of the
    /// caller's tenant, sorted by id (the caller included). A daemon that announced
    /// `hidden_from_peers` is left out, online or not (FR-007), except for itself.
    pub fn peers_in_project(
        &self,
        caller: &WireDaemonId,
        identity: &ProjectIdentity,
    ) -> Option<Vec<WireDaemonId>> {
        let own = self.records.get(caller)?;
        if !own.project_identities.contains(identity) {
            return None;
        }
        Some(
            self.records
                .values()
                .filter(|r| {
                    r.tenant == own.tenant
                        && r.project_identities.contains(identity)
                        && (!r.hidden_from_peers || r.id == *caller)
                })
                .map(|r| r.id.clone())
                .collect(),
        )
    }

    /// Every record, sorted by id.
    pub fn list(&self) -> Vec<DaemonRecord> {
        self.records.values().cloned().collect()
    }

    fn snapshot(&mut self) -> Snapshot {
        self.seq += 1;
        Snapshot {
            seq: self.seq,
            records: self.list(),
        }
    }
}

/// The identities an announcement states, or, when it states none (an older daemon), the ones
/// already stored.
fn merged_identities(
    announced: &[ProjectIdentity],
    earlier: Option<&DaemonRecord>,
) -> Vec<ProjectIdentity> {
    if announced.is_empty() {
        earlier.map_or_else(Vec::new, |record| record.project_identities.clone())
    } else {
        let mut identities = announced.to_vec();
        identities.sort();
        identities.dedup();
        identities
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::time::Duration;

    use super::*;
    use crate::daemon_config::Kind;
    use crate::orchestrator::record::Health;
    use crate::protocol::version::{MIN_COMPATIBLE_PROTOCOL_VERSION, PROTOCOL_VERSION};

    fn ann(id: &str, name: &str) -> LinkAnnouncement {
        LinkAnnouncement {
            format: 1,
            id: WireDaemonId::new(id).unwrap(),
            kind: Kind::Host,
            name: name.to_owned(),
            protocol_version: PROTOCOL_VERSION,
            capabilities: BTreeSet::new(),
            tenant: None,
            streams: Vec::new(),
            boot_id: None,
            project_identities: Vec::new(),
            hidden_from_peers: false,
        }
    }

    fn t0() -> Instant {
        static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        *T0.get_or_init(Instant::now)
    }

    fn at(secs: u64) -> Instant {
        t0() + Duration::from_secs(secs)
    }

    fn online(registry: &mut Registry, id: &str, wall: u64) -> LinkToken {
        let (link, _) = reserve(registry, &ann(id, id));
        registry.confirm(link, t0(), wall).unwrap();
        link
    }

    fn ident(text: &str) -> ProjectIdentity {
        ProjectIdentity::new(text).unwrap()
    }

    #[test]
    fn announced_identities_survive_offline_and_a_restart_and_name_an_offline_daemon() {
        let mut registry = Registry::new();
        let announced = LinkAnnouncement {
            project_identities: vec![ident("remote:github.com/o/r")],
            ..ann("box", "box")
        };
        let (link, _) = reserve(&mut registry, &announced);
        registry.confirm(link, t0(), 1).unwrap();
        registry.tick(link, at(3600));
        assert_eq!(health(&registry, "box").0, Health::Offline);
        let found = registry.daemons_with_identity(&ident("remote:github.com/o/r"));
        assert_eq!(found, vec![WireDaemonId::new("box").unwrap()]);
        assert!(registry
            .daemons_with_identity(&ident("remote:github.com/o/x"))
            .is_empty());
        let restored = Registry::restore(registry.list());
        assert_eq!(
            restored
                .daemons_with_identity(&ident("remote:github.com/o/r"))
                .len(),
            1
        );
    }

    #[test]
    fn a_catalogue_refreshes_the_identities_and_a_relink_without_any_keeps_them() {
        let mut registry = Registry::new();
        let link = online(&mut registry, "box", 1);
        let id = WireDaemonId::new("box").unwrap();
        let snapshot = registry.set_project_identities(
            &id,
            [ident("local:/b"), ident("local:/a"), ident("local:/a")],
        );
        assert!(snapshot.is_some());
        assert!(registry
            .set_project_identities(&id, [ident("local:/a"), ident("local:/b")])
            .is_none());
        assert!(registry
            .set_project_identities(&WireDaemonId::new("nope").unwrap(), [ident("local:/a")])
            .is_none());
        registry.ended(link);
        online(&mut registry, "box", 2);
        assert_eq!(registry.daemons_with_identity(&ident("local:/b")), vec![id]);
    }

    #[test]
    fn a_hidden_daemon_is_no_peer_online_or_offline_but_still_reaches_the_others() {
        let mut registry = Registry::new();
        let r = ident("remote:github.com/o/r");
        let mut links = Vec::new();
        for (id, hidden) in [("a", false), ("b", true), ("c", false)] {
            let announced = LinkAnnouncement {
                project_identities: vec![r.clone()],
                hidden_from_peers: hidden,
                ..ann(id, id)
            };
            let (link, _) = reserve(&mut registry, &announced);
            registry.confirm(link, t0(), 1).unwrap();
            links.push(link);
        }
        let id = |text: &str| WireDaemonId::new(text).unwrap();
        // The hidden daemon is no peer of the others, online or after its link ended.
        assert_eq!(
            registry.peers_in_project(&id("a"), &r),
            Some(vec![id("a"), id("c")])
        );
        registry.ended(links[1]);
        assert_eq!(
            registry.peers_in_project(&id("c"), &r),
            Some(vec![id("a"), id("c")])
        );
        // It sees the others, and itself (the caller is never listed back to itself later).
        assert_eq!(
            registry.peers_in_project(&id("b"), &r),
            Some(vec![id("a"), id("b"), id("c")])
        );
        // Its announcement is current: a relink without the flag shows it again.
        let announced = LinkAnnouncement {
            project_identities: vec![r.clone()],
            ..ann("b", "b")
        };
        let (link, _) = reserve(&mut registry, &announced);
        registry.confirm(link, t0(), 2).unwrap();
        assert_eq!(registry.peers_in_project(&id("a"), &r).unwrap().len(), 3);
    }

    #[test]
    fn a_project_call_reaches_only_daemons_of_the_callers_tenant_and_needs_the_caller_to_hold_it() {
        let mut registry = Registry::new();
        let r = ident("remote:github.com/o/r");
        for (id, tenant, held) in [
            ("a", "t1", vec![r.clone()]),
            ("b", "t1", vec![r.clone()]),
            ("c", "t2", vec![r.clone()]),
            ("d", "t1", vec![]),
        ] {
            let announced = LinkAnnouncement {
                project_identities: held,
                tenant: Some(tenant.to_owned()),
                ..ann(id, id)
            };
            let (link, _) = reserve(&mut registry, &announced);
            registry.confirm(link, t0(), 1).unwrap();
        }
        let id = |text: &str| WireDaemonId::new(text).unwrap();
        assert_eq!(
            registry.peers_in_project(&id("a"), &r),
            Some(vec![id("a"), id("b")]),
            "another tenant's daemon is not a peer"
        );
        assert_eq!(
            registry.peers_in_project(&id("d"), &r),
            None,
            "the caller must hold it"
        );
        assert_eq!(registry.peers_in_project(&id("zz"), &r), None);
    }

    fn health(registry: &Registry, id: &str) -> (Health, u64) {
        let record = registry
            .list()
            .into_iter()
            .find(|record| record.id.to_string() == id)
            .unwrap();
        (record.health, record.last_seen)
    }

    fn reserve(registry: &mut Registry, a: &LinkAnnouncement) -> (LinkToken, Snapshot) {
        match registry.claim(a, t0()) {
            Claim::Reserved { link, snapshot } => (link, snapshot),
            other => panic!("not reserved: {other:?}"),
        }
    }

    #[test]
    fn claim_on_an_unknown_id_reserves_and_changes_no_record() {
        let mut registry = Registry::new();
        let (_, snapshot) = reserve(&mut registry, &ann("a", "A"));
        assert!(registry.list().is_empty());
        assert!(snapshot.records.is_empty());
    }

    #[test]
    fn confirm_upserts_the_record_online_with_the_wall_time() {
        let mut registry = Registry::new();
        let (link, _) = reserve(&mut registry, &ann("a", " A "));
        let confirmed = registry.confirm(link, t0(), 1234).unwrap();
        let [record] = &registry.list()[..] else {
            panic!()
        };
        assert_eq!(record.health, Health::Online);
        assert_eq!(record.last_seen, 1234);
        assert_eq!(record.name, "A");
        assert_eq!(confirmed.snapshot.records, registry.list());
    }

    #[test]
    fn a_relink_updates_the_record_in_place() {
        let mut registry = Registry::new();
        let (first, _) = reserve(&mut registry, &ann("a", "old"));
        registry.confirm(first, t0(), 1).unwrap();
        registry.closed(first);
        let mut again = ann("a", "new");
        again.capabilities.insert("cap".into());
        let (second, _) = reserve(&mut registry, &again);
        registry.confirm(second, t0(), 2).unwrap();
        let [record] = &registry.list()[..] else {
            panic!("duplicated")
        };
        assert_eq!(record.name, "new");
        assert!(record.capabilities.contains("cap"));
        assert_eq!(record.last_seen, 2);
    }

    #[test]
    fn forget_refuses_a_live_link_and_removes_an_offline_record() {
        let mut registry = Registry::new();
        let link = online(&mut registry, "a", 100);
        let id = WireDaemonId::new("a").unwrap();
        assert_eq!(registry.forget(&id), (Forgotten::Online, None));
        assert_eq!(registry.list().len(), 1);
        registry.tick(link, at(9));
        let (outcome, snapshot) = registry.forget(&id);
        assert_eq!(outcome, Forgotten::Removed);
        assert!(snapshot.unwrap().records.is_empty());
        assert!(registry.list().is_empty());
        // The silent link's loop ends: its token is stale.
        assert_eq!(registry.answered(link, at(10), 110).0, LinkAction::Stale);
        assert_eq!(registry.forget(&id), (Forgotten::Unknown, None));
    }

    #[test]
    fn reset_turns_the_record_offline_and_frees_the_id() {
        let mut registry = Registry::new();
        let link = online(&mut registry, "a", 100);
        let (action, snapshot) = registry.reset(link);
        assert_eq!(action, LinkAction::Idle);
        assert_eq!(snapshot.unwrap().records, registry.list());
        assert_eq!(health(&registry, "a"), (Health::Offline, 100));
        assert_eq!(registry.reset(link), (LinkAction::Stale, None));
        let (again, _) = reserve(&mut registry, &ann("a", "a"));
        assert!(registry.confirm(again, at(1), 101).is_ok());
    }

    #[test]
    fn list_is_sorted_by_id() {
        let mut registry = Registry::new();
        for id in ["zed", "alpha", "mid"] {
            let (link, _) = reserve(&mut registry, &ann(id, id));
            registry.confirm(link, t0(), 1).unwrap();
        }
        let ids: Vec<_> = registry.list().iter().map(|r| r.id.to_string()).collect();
        assert_eq!(ids, ["alpha", "mid", "zed"]);
        assert!(Registry::new().list().is_empty());
    }

    #[test]
    fn every_mutating_call_returns_a_strictly_newer_snapshot() {
        let mut registry = Registry::new();
        let (link, claimed) = reserve(&mut registry, &ann("a", "A"));
        let confirmed = registry.confirm(link, t0(), 1).unwrap().snapshot;
        let (_, closed) = registry.closed(link);
        let closed = closed.unwrap();
        assert!(claimed.seq < confirmed.seq && confirmed.seq < closed.seq);
    }

    #[test]
    fn confirm_with_an_unknown_token_is_stale_and_changes_nothing() {
        let mut registry = Registry::new();
        let (link, _) = reserve(&mut registry, &ann("a", "A"));
        registry.closed(link);
        assert_eq!(
            registry.confirm(link, t0(), 9).unwrap_err(),
            ConfirmRefused::Stale
        );
        assert!(registry.list().is_empty());
    }

    #[test]
    fn a_rival_claim_on_a_reserved_or_live_id_is_already_linked() {
        let mut registry = Registry::new();
        let (link, _) = reserve(&mut registry, &ann("a", "A"));
        assert_eq!(
            registry.claim(&ann("a", "B"), t0()),
            Claim::Refused(RefuseReason::AlreadyLinked)
        );
        registry.confirm(link, t0(), 1).unwrap();
        assert_eq!(
            registry.claim(&ann("a", "B"), t0()),
            Claim::Refused(RefuseReason::AlreadyLinked)
        );
    }

    #[test]
    fn closing_a_link_frees_the_id_and_keeps_the_record() {
        let mut registry = Registry::new();
        let (link, _) = reserve(&mut registry, &ann("a", "A"));
        registry.confirm(link, t0(), 1).unwrap();
        assert_eq!(registry.closed(link).0, LinkAction::Idle);
        assert_eq!(registry.closed(link).0, LinkAction::Stale);
        assert_eq!(registry.list().len(), 1);
        assert!(matches!(
            registry.claim(&ann("a", "A"), t0()),
            Claim::Reserved { .. }
        ));
    }

    #[test]
    fn a_silent_link_goes_offline_once_with_its_last_seen_unchanged() {
        let mut registry = Registry::new();
        let link = online(&mut registry, "a", 100);
        assert_eq!(registry.tick(link, at(1)), (LinkAction::Idle, None));
        assert_eq!(registry.tick(link, at(3)), (LinkAction::SendPing, None));
        let (action, snapshot) = registry.tick(link, at(9));
        assert_eq!(action, LinkAction::Expired);
        assert_eq!(snapshot.unwrap().records, registry.list());
        assert_eq!(health(&registry, "a"), (Health::Offline, 100));
        assert_eq!(registry.tick(link, at(10)), (LinkAction::Idle, None));
        assert_eq!(health(&registry, "a"), (Health::Offline, 100));
    }

    #[test]
    fn an_answer_brings_an_offline_daemon_back_and_advances_last_seen() {
        let mut registry = Registry::new();
        let link = online(&mut registry, "a", 100);
        registry.tick(link, at(9));
        let (action, snapshot) = registry.answered(link, at(12), 112);
        assert_eq!(action, LinkAction::Idle);
        assert!(snapshot.is_some());
        assert_eq!(health(&registry, "a"), (Health::Online, 112));
        assert_eq!(registry.tick(link, at(20)), (LinkAction::SendPing, None));
    }

    #[test]
    fn an_answer_on_an_online_daemon_only_moves_last_seen() {
        let mut registry = Registry::new();
        let link = online(&mut registry, "a", 100);
        registry.answered(link, at(2), 102);
        assert_eq!(health(&registry, "a"), (Health::Online, 102));
        assert_eq!(registry.answered(link, at(2), 102).1, None);
    }

    /// BUG-2213: a frame that only moves the last-seen second is saved but changes no health, so
    /// the client API's feed is not woken by it; a daemon coming back online is.
    #[test]
    fn only_a_health_change_is_noted_by_an_answer() {
        let mut registry = Registry::new();
        let link = online(&mut registry, "a", 100);
        let (_, snapshot, health_changed) = registry.answered_noting(link, at(2), 102);
        assert!(snapshot.is_some(), "last seen is still saved");
        assert!(!health_changed);
        registry.tick(link, at(30));
        let (_, snapshot, health_changed) = registry.answered_noting(link, at(12), 112);
        assert!(snapshot.is_some());
        assert!(health_changed);
    }

    #[test]
    fn closing_keeps_health_and_a_token_never_issued_changes_nothing() {
        let mut registry = Registry::new();
        let link = online(&mut registry, "a", 100);
        registry.closed(link);
        assert_eq!(health(&registry, "a"), (Health::Online, 100));
        assert_eq!(registry.tick(link, at(30)), (LinkAction::Stale, None));
        assert_eq!(
            registry.answered(link, at(30), 130),
            (LinkAction::Stale, None)
        );
        let (reserved, _) = reserve(&mut registry, &ann("b", "B"));
        assert_eq!(
            registry.answered(reserved, at(1), 5),
            (LinkAction::Stale, None)
        );
        assert_eq!(registry.tick(reserved, at(30)), (LinkAction::Stale, None));
        assert_eq!(health(&registry, "a"), (Health::Online, 100));
    }

    #[test]
    fn one_daemon_going_silent_leaves_the_others_unchanged() {
        let mut registry = Registry::new();
        let a = online(&mut registry, "a", 100);
        let b = online(&mut registry, "b", 100);
        registry.answered(b, at(8), 108);
        registry.tick(a, at(9));
        assert_eq!(registry.tick(b, at(9)), (LinkAction::SendPing, None));
        assert_eq!(health(&registry, "a"), (Health::Offline, 100));
        assert_eq!(health(&registry, "b"), (Health::Online, 108));
    }

    /// A daemon below the compatible range.
    fn old(id: &str) -> LinkAnnouncement {
        LinkAnnouncement {
            protocol_version: MIN_COMPATIBLE_PROTOCOL_VERSION - 1,
            ..ann(id, id)
        }
    }

    fn newer(id: &str) -> LinkAnnouncement {
        LinkAnnouncement {
            protocol_version: PROTOCOL_VERSION + 1,
            ..ann(id, id)
        }
    }

    fn record(registry: &Registry, id: &str) -> DaemonRecord {
        registry
            .list()
            .into_iter()
            .find(|record| record.id.to_string() == id)
            .unwrap()
    }

    #[test]
    fn a_claim_inside_the_accepted_range_is_reserved_and_outside_it_needs_update() {
        let wide = PROTOCOL_VERSION - 1..=PROTOCOL_VERSION;
        let mut registry = Registry::new();
        let previous = LinkAnnouncement {
            protocol_version: PROTOCOL_VERSION - 1,
            ..ann("a", "a")
        };
        assert!(matches!(
            registry.claim_within(&previous, at(0), wide.clone()),
            Claim::Reserved { .. }
        ));
        let older = LinkAnnouncement {
            protocol_version: PROTOCOL_VERSION - 2,
            ..ann("b", "b")
        };
        assert!(matches!(
            registry.claim_within(&older, at(0), wide.clone()),
            Claim::NeedsUpdate { .. }
        ));
        assert!(matches!(
            registry.claim_within(&newer("c"), at(0), wide),
            Claim::NeedsUpdate { .. }
        ));
    }

    #[test]
    fn the_production_range_still_links_a_daemon_one_version_behind() {
        // #2126 M5a (research D13): the work-order bump kept the minimum, so a daemon of M1-M4
        // links and is driven the old way.
        const { assert!(MIN_COMPATIBLE_PROTOCOL_VERSION < PROTOCOL_VERSION) };
        let mut registry = Registry::new();
        assert!(matches!(
            registry.claim(&ann("a", "a"), at(0)),
            Claim::Reserved { .. }
        ));
        let previous = LinkAnnouncement {
            protocol_version: PROTOCOL_VERSION - 1,
            ..ann("b", "b")
        };
        assert!(matches!(
            registry.claim(&previous, at(0)),
            Claim::Reserved { .. }
        ));
        assert!(matches!(
            registry.claim(&old("c"), at(0)),
            Claim::NeedsUpdate { .. }
        ));
    }

    #[test]
    fn a_relinked_daemon_has_another_confirmed_link() {
        let mut registry = Registry::new();
        let id = WireDaemonId::new("a").unwrap();
        assert_eq!(registry.confirmed_link(&id), None);
        let first = online(&mut registry, "a", 100);
        assert_eq!(registry.confirmed_link(&id), Some(first));
        registry.closed(first);
        let second = online(&mut registry, "a", 101);
        assert_eq!(registry.confirmed_link(&id), Some(second));
        assert_ne!(first, second);
    }

    #[test]
    fn an_older_or_newer_claim_with_no_link_is_refused_and_recorded_needs_update() {
        for announced in [old("a"), newer("a")] {
            let mut registry = Registry::new();
            let Claim::NeedsUpdate { snapshot } = registry.claim(&announced, t0()) else {
                panic!("not recorded needs-update")
            };
            let listed = record(&registry, "a");
            assert_eq!(listed.health, Health::NeedsUpdate);
            assert_eq!(listed.protocol_version, announced.protocol_version);
            assert_eq!(snapshot.records, registry.list());
            // Nothing is reserved: the id is free for a current-version claim.
            assert!(matches!(
                registry.claim(&ann("a", "a"), t0()),
                Claim::Reserved { .. }
            ));
        }
    }

    #[test]
    fn a_mismatched_claim_on_a_live_id_changes_neither_record_nor_link() {
        let mut registry = Registry::new();
        let link = online(&mut registry, "a", 100);
        let before = registry.list();
        assert_eq!(
            registry.claim(&old("a"), t0()),
            Claim::Refused(RefuseReason::VersionMismatch)
        );
        assert_eq!(registry.list(), before);
        assert_eq!(registry.answered(link, at(2), 102).0, LinkAction::Idle);
        assert_eq!(health(&registry, "a"), (Health::Online, 102));
    }

    #[test]
    fn a_mismatched_claim_on_a_silent_link_closes_it_and_records_needs_update() {
        let mut registry = Registry::new();
        let silent = online(&mut registry, "a", 100);
        registry.tick(silent, at(9));
        assert_eq!(health(&registry, "a"), (Health::Offline, 100));
        assert!(matches!(
            registry.claim(&old("a"), t0()),
            Claim::NeedsUpdate { .. }
        ));
        assert_eq!(health(&registry, "a").0, Health::NeedsUpdate);
        assert_eq!(registry.answered(silent, at(10), 110).0, LinkAction::Stale);
        assert_eq!(registry.tick(silent, at(20)), (LinkAction::Stale, None));
        assert_eq!(health(&registry, "a").0, Health::NeedsUpdate);
    }

    #[test]
    fn a_mismatched_claim_on_a_reserved_id_is_already_linked() {
        let mut registry = Registry::new();
        reserve(&mut registry, &ann("a", "A"));
        assert_eq!(
            registry.claim(&old("a"), t0()),
            Claim::Refused(RefuseReason::AlreadyLinked)
        );
        assert!(registry.list().is_empty());
    }

    #[test]
    fn a_needs_update_daemon_that_relinks_on_the_current_version_is_online() {
        let mut registry = Registry::new();
        registry.claim(&old("a"), t0());
        let (link, _) = reserve(&mut registry, &ann("a", "a"));
        registry.confirm(link, t0(), 50).unwrap();
        assert_eq!(health(&registry, "a"), (Health::Online, 50));
        assert_eq!(record(&registry, "a").protocol_version, PROTOCOL_VERSION);
    }

    #[test]
    fn needs_update_keeps_the_last_seen_of_the_record_it_replaces() {
        let mut registry = Registry::new();
        let link = online(&mut registry, "a", 100);
        registry.closed(link);
        registry.claim(&old("a"), t0());
        assert_eq!(health(&registry, "a"), (Health::NeedsUpdate, 100));
    }

    #[test]
    fn a_mismatched_claim_leaves_other_daemons_unchanged() {
        let mut registry = Registry::new();
        online(&mut registry, "b", 100);
        let before = record(&registry, "b");
        registry.claim(&old("a"), t0());
        assert_eq!(record(&registry, "b"), before);
    }

    #[test]
    fn a_failed_reservation_for_the_version_records_needs_update_and_frees_the_id() {
        let mut registry = Registry::new();
        let (link, _) = reserve(&mut registry, &ann("a", "A"));
        let (action, snapshot) =
            registry.claim_failed(link, ClaimFailure::VersionMismatch { daemon_version: 70 });
        assert_eq!(action, LinkAction::Idle);
        assert_eq!(snapshot.unwrap().records, registry.list());
        let listed = record(&registry, "a");
        assert_eq!(listed.health, Health::NeedsUpdate);
        assert_eq!(listed.name, "A");
        assert_eq!(listed.protocol_version, 70, "the version the Hello named");
        assert!(matches!(
            registry.claim(&ann("a", "A"), t0()),
            Claim::Reserved { .. }
        ));
    }

    #[test]
    fn a_failed_reservation_never_overwrites_a_live_record() {
        let mut registry = Registry::new();
        let live = online(&mut registry, "a", 100);
        let before = registry.list();
        for reason in [
            ClaimFailure::VersionMismatch { daemon_version: 70 },
            ClaimFailure::Dropped,
        ] {
            assert_eq!(
                registry.claim_failed(live, reason),
                (LinkAction::Stale, None)
            );
        }
        assert_eq!(registry.list(), before);
        assert_eq!(registry.answered(live, at(1), 101).0, LinkAction::Idle);
    }

    #[test]
    fn build_mismatch_auth_rejected_and_dropped_change_no_record_and_release() {
        for reason in [
            ClaimFailure::BuildMismatch,
            ClaimFailure::AuthRejected,
            ClaimFailure::Dropped,
        ] {
            let mut registry = Registry::new();
            let (link, _) = reserve(&mut registry, &ann("a", "A"));
            assert_eq!(registry.claim_failed(link, reason).0, LinkAction::Idle);
            assert!(registry.list().is_empty(), "{reason:?}");
            assert!(matches!(
                registry.claim(&ann("a", "A"), t0()),
                Claim::Reserved { .. }
            ));
            assert_eq!(
                registry.claim_failed(link, reason),
                (LinkAction::Stale, None),
                "a released token is stale"
            );
        }
    }

    #[test]
    fn a_failed_reservation_leaves_an_existing_record_as_it_was() {
        let mut registry = Registry::new();
        let first = online(&mut registry, "a", 100);
        registry.closed(first);
        let before = registry.list();
        let (link, _) = reserve(&mut registry, &ann("a", "A"));
        registry.claim_failed(link, ClaimFailure::AuthRejected);
        assert_eq!(registry.list(), before);
    }

    // M4 (FR-007, US4, SC-004): one live link per id.

    /// `a` online on a link confirmed at `t0()`, then silent past the deadline (`offline`).
    fn silent(registry: &mut Registry, id: &str) -> LinkToken {
        let link = online(registry, id, 100);
        assert_eq!(registry.tick(link, at(9)).0, LinkAction::Expired);
        link
    }

    fn reserve_at(registry: &mut Registry, a: &LinkAnnouncement, now: Instant) -> LinkToken {
        match registry.claim(a, now) {
            Claim::Reserved { link, .. } => link,
            other => panic!("not reserved: {other:?}"),
        }
    }

    #[test]
    fn a_live_link_refuses_a_second_claim_and_its_record_is_untouched() {
        let mut registry = Registry::new();
        let live = online(&mut registry, "a", 100);
        let before = registry.list();
        assert_eq!(
            registry.claim(&ann("a", "rival"), at(1)),
            Claim::Refused(RefuseReason::AlreadyLinked)
        );
        assert_eq!(registry.list(), before);
        assert_eq!(registry.answered(live, at(2), 102).0, LinkAction::Idle);
    }

    #[test]
    fn a_closed_transport_accepts_a_new_link_that_replaces_it() {
        let mut registry = Registry::new();
        let first = online(&mut registry, "a", 100);
        registry.closed(first);
        let second = reserve_at(&mut registry, &ann("a", "new"), at(1));
        registry.confirm(second, at(1), 101).unwrap();
        assert_eq!(health(&registry, "a"), (Health::Online, 101));
        assert_eq!(record(&registry, "a").name, "new");
        assert_eq!(registry.tick(first, at(2)), (LinkAction::Stale, None));
    }

    #[test]
    fn a_silent_link_is_replaced_and_its_late_frames_cannot_move_the_new_record() {
        let mut registry = Registry::new();
        let old_link = silent(&mut registry, "a");
        let new_link = reserve_at(&mut registry, &ann("a", "new"), at(10));
        registry.confirm(new_link, at(10), 110).unwrap();
        assert_eq!(health(&registry, "a"), (Health::Online, 110));
        assert_eq!(
            registry.answered(old_link, at(11), 111),
            (LinkAction::Stale, None)
        );
        assert_eq!(registry.tick(old_link, at(30)), (LinkAction::Stale, None));
        assert_eq!(registry.closed(old_link), (LinkAction::Stale, None));
        assert_eq!(health(&registry, "a"), (Health::Online, 110));
        assert_eq!(registry.answered(new_link, at(12), 112).0, LinkAction::Idle);
    }

    #[test]
    fn an_id_with_a_record_and_no_link_accepts_a_claim() {
        // A restored record (M5) has no link, as an id whose link has gone does.
        let mut registry = Registry::new();
        let first = online(&mut registry, "a", 100);
        registry.closed(first);
        registry.tick(first, at(9));
        let link = reserve_at(&mut registry, &ann("a", "a"), at(20));
        registry.confirm(link, at(20), 120).unwrap();
        assert_eq!(health(&registry, "a"), (Health::Online, 120));
    }

    #[test]
    fn a_silent_link_that_answers_during_a_reservation_keeps_the_id() {
        let mut registry = Registry::new();
        let old_link = silent(&mut registry, "a");
        let new_link = reserve_at(&mut registry, &ann("a", "new"), at(10));
        assert_eq!(registry.answered(old_link, at(11), 111).0, LinkAction::Idle);
        assert_eq!(
            registry.confirm(new_link, at(12), 112).unwrap_err(),
            ConfirmRefused::AlreadyLinked
        );
        assert_eq!(health(&registry, "a"), (Health::Online, 111));
        assert_eq!(record(&registry, "a").name, "a");
        assert_eq!(
            registry.claim_failed(new_link, ClaimFailure::Dropped),
            (LinkAction::Stale, None),
            "the refused reservation is released"
        );
        assert_eq!(registry.answered(old_link, at(13), 113).0, LinkAction::Idle);
        assert_eq!(
            registry.claim(&ann("a", "rival"), at(13)),
            Claim::Refused(RefuseReason::AlreadyLinked)
        );
    }

    #[test]
    fn a_reservation_refuses_rivals_for_at_most_the_deadline() {
        let mut registry = Registry::new();
        let first = reserve_at(&mut registry, &ann("a", "first"), at(0));
        assert_eq!(
            registry.claim(&ann("a", "rival"), at(8)),
            Claim::Refused(RefuseReason::AlreadyLinked)
        );
        let rival = reserve_at(&mut registry, &ann("a", "rival"), at(9));
        assert!(registry.list().is_empty(), "an expiry changes no record");
        assert_eq!(
            registry.confirm(first, at(9), 109).unwrap_err(),
            ConfirmRefused::Stale
        );
        registry.confirm(rival, at(9), 109).unwrap();
        assert_eq!(record(&registry, "a").name, "rival");
    }

    #[test]
    fn a_dropped_reservation_over_a_silent_link_leaves_it_silent() {
        let mut registry = Registry::new();
        let old_link = silent(&mut registry, "a");
        let before = registry.list();
        let new_link = reserve_at(&mut registry, &ann("a", "new"), at(10));
        assert_eq!(
            registry.claim_failed(new_link, ClaimFailure::Dropped),
            (LinkAction::Idle, None)
        );
        assert_eq!(registry.list(), before);
        assert_eq!(registry.answered(old_link, at(11), 111).0, LinkAction::Idle);
    }

    #[test]
    fn a_version_failure_over_a_silent_link_closes_it_and_records_needs_update() {
        let mut registry = Registry::new();
        let old_link = silent(&mut registry, "a");
        let new_link = reserve_at(&mut registry, &ann("a", "a"), at(10));
        registry.claim_failed(
            new_link,
            ClaimFailure::VersionMismatch { daemon_version: 70 },
        );
        assert_eq!(health(&registry, "a"), (Health::NeedsUpdate, 100));
        assert_eq!(
            registry.answered(old_link, at(11), 111),
            (LinkAction::Stale, None)
        );
    }

    #[test]
    fn a_version_failure_never_overwrites_an_old_link_that_answered() {
        let mut registry = Registry::new();
        let old_link = silent(&mut registry, "a");
        let new_link = reserve_at(&mut registry, &ann("a", "a"), at(10));
        registry.answered(old_link, at(11), 111);
        let before = registry.list();
        registry.claim_failed(
            new_link,
            ClaimFailure::VersionMismatch { daemon_version: 70 },
        );
        assert_eq!(registry.list(), before);
        assert_eq!(registry.answered(old_link, at(12), 112).0, LinkAction::Idle);
    }

    #[test]
    fn of_two_simultaneous_claims_exactly_one_is_reserved() {
        use std::sync::{Arc, Barrier, Mutex};
        for _ in 0..50 {
            let registry = Arc::new(Mutex::new(Registry::new()));
            let barrier = Arc::new(Barrier::new(2));
            let claims: Vec<_> = (0..2)
                .map(|_| {
                    let (registry, barrier) = (Arc::clone(&registry), Arc::clone(&barrier));
                    std::thread::spawn(move || {
                        barrier.wait();
                        registry.lock().unwrap().claim(&ann("a", "a"), t0())
                    })
                })
                .collect();
            let reserved = claims
                .into_iter()
                .map(|claim| claim.join().unwrap())
                .filter(|claim| matches!(claim, Claim::Reserved { .. }))
                .count();
            assert_eq!(reserved, 1);
        }
    }

    #[test]
    fn an_ended_transport_keeps_its_health_until_the_deadline() {
        let mut registry = Registry::new();
        let old_link = online(&mut registry, "a", 100);
        assert_eq!(registry.ended(old_link).0, LinkAction::Idle);
        assert_eq!(health(&registry, "a"), (Health::Online, 100));
        assert_eq!(registry.tick(old_link, at(9)).0, LinkAction::Expired);
        assert_eq!(health(&registry, "a"), (Health::Offline, 100));
        assert_eq!(registry.ended(LinkToken(999)), (LinkAction::Stale, None));
    }

    #[test]
    fn a_link_is_live_only_while_confirmed_and_not_ended() {
        let mut registry = Registry::new();
        let id = WireDaemonId::new("a").unwrap();
        assert!(!registry.link_live(&id), "unknown id");
        let reserved = reserve_at(&mut registry, &ann("a", "a"), at(0));
        assert!(!registry.link_live(&id), "reserved only");
        registry.confirm(reserved, at(0), 100).unwrap();
        assert!(registry.link_live(&id), "confirmed");
        registry.ended(reserved);
        assert!(!registry.link_live(&id), "transport ended");
    }

    #[test]
    fn an_ended_transport_frees_the_id_for_a_new_link_at_once() {
        let mut registry = Registry::new();
        let old_link = online(&mut registry, "a", 100);
        registry.ended(old_link);
        let new_link = reserve_at(&mut registry, &ann("a", "new"), at(1));
        registry.confirm(new_link, at(1), 101).unwrap();
        assert_eq!(health(&registry, "a"), (Health::Online, 101));
        assert_eq!(registry.tick(old_link, at(9)), (LinkAction::Stale, None));
        assert_eq!(health(&registry, "a"), (Health::Online, 101));
    }

    #[test]
    fn restore_lists_every_saved_record_offline_with_no_link() {
        let mut saved = Registry::new();
        online(&mut saved, "a", 100);
        let mut mismatched = ann("b", "B");
        mismatched.protocol_version = MIN_COMPATIBLE_PROTOCOL_VERSION - 1;
        saved.claim(&mismatched, t0());
        let before = saved.list();
        assert_eq!(before[1].health, Health::NeedsUpdate);

        let restored = Registry::restore(before.clone());
        let after = restored.list();
        assert!(
            after.iter().all(|r| r.health == Health::Offline),
            "{after:?}"
        );
        let unhealthy = |records: &[DaemonRecord]| {
            records
                .iter()
                .map(|r| DaemonRecord {
                    health: Health::Offline,
                    ..r.clone()
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(after, unhealthy(&before));
        // No link: a current-version claim on either id is reserved, and confirming it lists the
        // record `online`.
        let mut restored = restored;
        for id in ["a", "b"] {
            let (link, _) = reserve(&mut restored, &ann(id, id));
            restored.confirm(link, t0(), 200).unwrap();
        }
        assert!(restored.list().iter().all(|r| r.health == Health::Online));
        assert_eq!(restored.list().len(), 2);
    }

    #[test]
    fn a_restored_registry_stamps_its_first_snapshot_after_zero() {
        let mut restored = Registry::restore(Vec::new());
        let (_, snapshot) = reserve(&mut restored, &ann("a", "A"));
        assert!(snapshot.seq > 0);
    }
}
