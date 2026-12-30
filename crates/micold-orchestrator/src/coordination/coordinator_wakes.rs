//! What wakes a coordinator again (#2995 FR-038): its own restart can swallow a pointer that was
//! typed, and a turn can end before it read its inbox. The board's tick looks at every live
//! coordinator and parks one more pointer for either.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

use micold_core::coordination::message::{
    inbox, pointer_text, MessageState, MessageStore, StoredMessage,
};
use micold_core::coordination::wake::CoordinatorEvent;
use micold_core::platform::client_api::messages::{Session, Snapshot};

use super::board_sessions::{state_of, Seen};
use super::messages::Pointer;
use super::outbox::outstanding;

/// How long a coordinator is in no turn with a message whose pointer was typed, in seconds, before
/// it is typed one more.
pub(super) const REMIND_SECS: i64 = 30;

/// Whether `session` is in no turn, and at no prompt that a line typed into it would answer.
pub(super) fn rests(session: &Session) -> bool {
    state_of(session) == Seen::Live { idle: true } && !session.paused_on_user
}

/// One coordinator, as a look sees it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Look {
    session: Option<String>,
    /// Its process runs, on a daemon that answers.
    up: bool,
    /// Its daemon does not answer, or does not list the session.
    away: bool,
    /// It is in no turn, and at no prompt that a line typed into it would answer.
    quiet: bool,
    interrupted_at: Option<i64>,
}

impl Look {
    fn of(snapshot: &Snapshot, session: Option<&str>) -> Self {
        let row: Option<&Session> =
            session.and_then(|id| snapshot.sessions.iter().find(|s| s.id == id));
        let seen = row.map_or(Seen::Unknown, state_of);
        Self {
            session: session.map(str::to_owned),
            up: matches!(seen, Seen::Live { .. }),
            away: seen == Seen::Unknown,
            quiet: row.is_some_and(rests),
            interrupted_at: row.and_then(|s| s.interrupted_at),
        }
    }
}

/// What the looks at one coordinator remember.
#[derive(Debug, Default)]
struct Row {
    /// The session last seen up.
    session: Option<String>,
    /// It was away since it was last seen up.
    away: bool,
    interrupted_at: Option<i64>,
    /// Since when it is in no turn.
    quiet_since: Option<i64>,
    /// Since when each message waits with its pointer typed, and whether a pointer reminded of it.
    waiting: BTreeMap<String, (i64, bool)>,
}

impl Row {
    fn new(look: &Look, now: i64) -> Self {
        Self {
            session: look.session.clone(),
            away: look.away,
            interrupted_at: look.interrupted_at,
            quiet_since: look.quiet.then_some(now),
            waiting: BTreeMap::new(),
        }
    }

    /// Whether `look` shows the session back: again reachable, another one, or cut off faster than a
    /// look. Said once for each.
    fn is_back(&mut self, look: &Look) -> bool {
        self.away |= look.away;
        if !look.up {
            return false;
        }
        let cut = look.interrupted_at.is_some() && look.interrupted_at != self.interrupted_at;
        let back = std::mem::take(&mut self.away) || self.session != look.session || cut;
        self.session.clone_from(&look.session);
        self.interrupted_at = look.interrupted_at.or(self.interrupted_at);
        back
    }

    /// Whether one of the messages `ids` is due for its reminder; then none of those due is again.
    fn reminds(&mut self, look: &Look, ids: &BTreeSet<&str>, now: i64) -> bool {
        self.quiet_since = look.quiet.then(|| self.quiet_since.unwrap_or(now));
        self.waiting.retain(|id, _| ids.contains(id.as_str()));
        for id in ids {
            self.waiting.entry((*id).to_owned()).or_insert((now, false));
        }
        let long = |since: i64| now.saturating_sub(since) >= REMIND_SECS;
        if !self.quiet_since.is_some_and(long) {
            return false;
        }
        let mut due = false;
        for (since, reminded) in self.waiting.values_mut() {
            if !*reminded && long(*since) {
                *reminded = true;
                due = true;
            }
        }
        due
    }
}

/// The unread messages of the coordinator's own session that ask for a reaction, while one of them
/// has a pointer outstanding: as long as it has, no other message types one. With the count of its inbox.
fn unread(all: &[(StoredMessage, MessageState)]) -> (BTreeSet<&str>, usize) {
    if outstanding(all, None).is_empty() {
        return (BTreeSet::new(), 0);
    }
    let listed = inbox(all, None);
    let rows = [
        &listed.questions,
        &listed.dones,
        &listed.events,
        &listed.notices,
    ];
    let quiet = |m: &&StoredMessage| {
        m.message.event_type.as_deref() == Some(CoordinatorEvent::Compacted.as_str())
    };
    let listed_ids: BTreeSet<&str> = rows
        .into_iter()
        .flatten()
        .filter(|m| !quiet(m))
        .map(|m| m.id.as_str())
        .collect();
    let ids = all.iter().map(|(m, _)| m.id.as_str());
    let ids = ids.filter(|id| listed_ids.contains(id)).collect();
    (ids, listed.len())
}

/// What the looks at the coordinators remember, in memory: a new process parks every outstanding
/// pointer at its boot.
#[derive(Debug, Default)]
pub struct Wakes(Mutex<BTreeMap<String, Row>>);

impl Wakes {
    /// The pointer that `look` at `coordinator` makes due at `now`, if any.
    fn wake(
        &self,
        messages: &dyn MessageStore,
        coordinator: &str,
        look: &Look,
        parked: bool,
        now: i64,
    ) -> Option<Pointer> {
        // Messages that cannot be read leave the look to the next one.
        let all = messages.list(coordinator).ok()?;
        let (ids, count) = unread(&all);
        let mut rows = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let known = rows.contains_key(coordinator);
        let row = rows
            .entry(coordinator.to_owned())
            .or_insert_with(|| Row::new(look, now));
        let back = row.is_back(look) && known;
        let none = BTreeSet::new();
        // A message whose pointer still waits to be typed is not waited for yet.
        let reminded = row.reminds(look, if parked { &none } else { &ids }, now);
        ((back || reminded) && count > 0).then(|| Pointer {
            coordinator: coordinator.to_owned(),
            session: None,
            text: pointer_text(count),
        })
    }

    /// Forgets every coordinator that is not in `live`.
    fn keep(&self, live: &BTreeSet<&str>) {
        let mut rows = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        rows.retain(|coordinator, _| live.contains(coordinator.as_str()));
    }
}

/// Looks at the session of every live coordinator and parks the pointers that are due. Rows that
/// cannot be read leave it to the next tick. **Blocking.**
pub(super) fn look(
    coordination: &crate::coordination::service::CoordinationService,
    directory: &dyn super::daemons::SendPrompt,
    handle: &tokio::runtime::Handle,
) {
    let Ok(live) = coordination.coordinator_runtime.live() else {
        return;
    };
    coordination
        .wakes
        .keep(&live.iter().map(|r| r.coordinator.as_str()).collect());
    if live.is_empty() {
        return;
    }
    let snapshot = handle.block_on(directory.list());
    let now = coordination.now();
    for row in &live {
        let look = Look::of(&snapshot, row.session.as_deref());
        let parked = coordination.outbox.holds_one_of(&row.coordinator);
        let due = coordination.wakes.wake(
            &*coordination.messages,
            &row.coordinator,
            &look,
            parked,
            now,
        );
        coordination.outbox.park(now, due);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::messages::{event, store_event, MessageEnv};
    use micold_core::coordination::message::{MemoryMessageStore, StatePatch};
    use micold_core::fleet::store::MemoryUnitStore;

    fn idle(session: &str) -> Look {
        Look {
            session: Some(session.into()),
            up: true,
            quiet: true,
            ..Look::default()
        }
    }

    fn away(session: &str) -> Look {
        Look {
            session: Some(session.into()),
            away: true,
            ..Look::default()
        }
    }

    fn working(session: &str) -> Look {
        Look {
            quiet: false,
            ..idle(session)
        }
    }

    #[derive(Default)]
    struct Rig {
        wakes: Wakes,
        messages: MemoryMessageStore,
        units: MemoryUnitStore,
    }

    impl Rig {
        /// An event whose pointer was typed.
        fn event(&self, key: &str) {
            let env = MessageEnv {
                messages: &self.messages,
                units: &self.units,
                now: 0,
            };
            let done = CoordinatorEvent::WorkerIdle;
            store_event(&env, "c", key, done, "s", "b").unwrap();
        }

        fn ack_all(&self) {
            let patch = StatePatch {
                acked_at: Some(1),
                ..Default::default()
            };
            for (m, _) in self.messages.list("c").unwrap() {
                self.messages.patch(&m.id, &patch).unwrap();
            }
        }

        fn woken(&self, look: &Look, now: i64) -> bool {
            self.look(look, false, now)
        }

        fn look(&self, look: &Look, parked: bool, now: i64) -> bool {
            let due = self.wakes.wake(&self.messages, "c", look, parked, now);
            if let Some(due) = &due {
                assert_eq!((due.coordinator.as_str(), &due.session), ("c", &None));
            }
            due.is_some()
        }
    }

    #[test]
    fn a_coordinator_that_is_back_is_woken_once_for_each_time() {
        let r = Rig::default();
        r.event("a");
        assert!(!r.woken(&working("s"), 0), "the first look is not back");
        assert!(!r.woken(&away("s"), 2));
        // Its daemon answers, and its process starts.
        let starting = Look {
            session: Some("s".into()),
            ..Look::default()
        };
        assert!(!r.woken(&starting, 4));
        assert!(r.woken(&working("s"), 6), "relinked");
        assert!(!r.woken(&working("s"), 8));
        assert!(r.woken(&working("t"), 10), "another session");
        assert!(!r.woken(&working("t"), 12));
        let cut = |at| Look {
            interrupted_at: Some(at),
            ..working("t")
        };
        assert!(r.woken(&cut(13), 14), "cut off faster than a look");
        assert!(!r.woken(&cut(13), 16));
        assert!(!r.woken(&working("t"), 18), "its next turn began");
        assert!(r.woken(&cut(19), 20));
    }

    #[test]
    fn a_restart_with_nothing_outstanding_is_not_told_later() {
        let r = Rig::default();
        r.woken(&working("s"), 0);
        r.woken(&away("s"), 2);
        assert!(!r.woken(&working("s"), 4), "nothing is outstanding");
        r.event("a");
        assert!(!r.woken(&working("s"), 6));
        r.ack_all();
        r.woken(&away("s"), 8);
        assert!(!r.woken(&working("s"), 10), "it was acknowledged");
    }

    #[test]
    fn a_turn_that_ended_before_the_inbox_was_read_is_reminded_once_per_message() {
        let r = Rig::default();
        r.event("a");
        assert!(!r.woken(&working("s"), 0));
        assert!(!r.woken(&working("s"), 40), "it is in a turn");
        assert!(!r.woken(&idle("s"), 42));
        assert!(!r.woken(&idle("s"), 71));
        assert!(r.woken(&idle("s"), 72));
        assert!(!r.woken(&idle("s"), 200), "once");
        // The first one is still outstanding, so the second types no pointer of its own.
        r.event("b");
        assert!(!r.woken(&idle("s"), 202));
        assert!(!r.woken(&idle("s"), 231));
        assert!(r.woken(&idle("s"), 232));
        assert!(!r.woken(&idle("s"), 300));
    }

    #[test]
    fn a_message_whose_pointer_is_parked_is_not_waited_for_yet() {
        let r = Rig::default();
        r.event("a");
        for now in [0, 40, 80] {
            assert!(!r.look(&idle("s"), true, now), "{now}");
        }
        assert!(!r.woken(&idle("s"), 82));
        assert!(r.woken(&idle("s"), 112));
    }

    #[test]
    fn a_compaction_alone_reminds_of_nothing() {
        let r = Rig::default();
        let event = event("c", None, "k", CoordinatorEvent::Compacted, "s", "b");
        r.messages.insert(event, 0).unwrap();
        assert!(!r.woken(&idle("s"), 0));
        assert!(!r.woken(&idle("s"), 100));
    }
}
