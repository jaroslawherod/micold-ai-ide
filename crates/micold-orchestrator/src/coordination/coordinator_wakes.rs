//! What wakes a coordinator: every line that is typed into its session goes through [`type_line`]
//! (#3230). [`watch`] looks at every live coordinator and types the lines that are due: the first one
//! for messages that waited long enough, and one more when a line may be lost (#2995 FR-038): its own
//! restart can swallow a line that was typed, and a turn can end before it handled its messages.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use micold_core::coordination::message::{pointer_text, MessageStore, StatePatch};
use micold_core::coordination::unit::UnitState;
use micold_core::coordination::unit_ladder::{silence_over, SilenceFacts};
use micold_core::coordination::wake::{can_be_repeated, first_line, line, LineReason};
use micold_core::fleet::store::{StoreError, UnitStore};
use micold_core::platform::client_api::messages::{Session, Snapshot};
use tokio::runtime::Handle;

use super::board_sessions::{state_of, Seen};
use super::coordinator_calls::daemon_of_session;
use super::daemons::SendPrompt;
use super::service::CoordinationService;
use super::unit_supervision::{silence_of, UnitSupervisor};

/// How long a coordinator is in no turn with a message it can be told of again, in seconds, before one
/// more line is typed.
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

/// The last line typed into a coordinator's session.
#[derive(Debug, Clone)]
struct Typed {
    session: String,
    at: i64,
    /// The how-manieth line of this process it is, given when the typing ended.
    number: u64,
}

/// What the looks at one coordinator remember.
#[derive(Debug, Default)]
struct Row {
    /// The session last seen up.
    session: Option<String>,
    /// It was away since it was last seen up: how many lines were typed before the last look that
    /// showed it so asked for the sessions.
    away: Option<u64>,
    interrupted_at: Option<i64>,
    /// Since when it is in no turn.
    quiet_since: Option<i64>,
    /// Since when each message that can be repeated waits for the coordinator, and whether a line
    /// reminded of it.
    waiting: BTreeMap<String, (i64, bool)>,
    /// A repetition is due that was not typed yet.
    owed: bool,
}

impl Row {
    fn new(look: &Look, before: u64, now: i64) -> Self {
        Self {
            session: look.session.clone(),
            away: look.away.then_some(before),
            interrupted_at: look.interrupted_at,
            quiet_since: look.quiet.then_some(now),
            ..Self::default()
        }
    }

    /// Whether `look` shows the session back: again reachable, another one, or cut off faster than a
    /// look. Said once for each, and not when the line `typed` came after it.
    fn is_back(&mut self, look: &Look, before: u64, typed: Option<&Typed>) -> bool {
        if look.away {
            self.away = Some(before);
        }
        if !look.up {
            return false;
        }
        let away = self.away.take();
        let cut = look
            .interrupted_at
            .filter(|at| Some(*at) != self.interrupted_at);
        let other = self.session != look.session;
        self.session.clone_from(&look.session);
        self.interrupted_at = look.interrupted_at.or(self.interrupted_at);
        if away.is_none() && cut.is_none() && !other {
            return false;
        }
        let is_settled = typed.is_some_and(|typed| {
            look.session.as_ref() == Some(&typed.session)
                && away.is_none_or(|before| typed.number > before)
                && cut.is_none_or(|at| typed.at > at)
        });
        !is_settled
    }

    /// Whether one of the messages `ids` is due for its reminder; then none of those due is again.
    /// While a first line is due (`first`) none is, and what was not reminded of waits anew.
    fn reminds(&mut self, look: &Look, ids: &[&str], first: bool, now: i64) -> bool {
        self.quiet_since = look.quiet.then(|| self.quiet_since.unwrap_or(now));
        let listed: BTreeSet<&str> = ids.iter().copied().collect();
        self.waiting.retain(|id, _| listed.contains(id.as_str()));
        for id in ids {
            let (since, reminded) = self.waiting.entry((*id).to_owned()).or_insert((now, false));
            if first && !*reminded {
                *since = now;
            }
        }
        let long = |since: i64| now.saturating_sub(since) >= REMIND_SECS;
        if first || !self.quiet_since.is_some_and(long) {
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

#[derive(Debug, Default)]
struct Inner {
    rows: BTreeMap<String, Row>,
    /// The coordinators that a line is being typed for.
    typing: BTreeSet<String>,
    typed: BTreeMap<String, Typed>,
    /// How many lines were typed.
    count: u64,
    /// The messages that a typed line told of and whose mark is not stored yet.
    unmarked: BTreeMap<String, BTreeSet<String>>,
}

/// What this process remembers of the coordinators it types for. In memory: a new process finds what
/// is due in the stored messages.
#[derive(Debug, Default)]
pub struct Wakes(Mutex<Inner>);

/// While it lives, no other line is typed for its coordinator.
struct Guard<'a> {
    wakes: &'a Wakes,
    coordinator: &'a str,
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        self.wakes.lock().typing.remove(self.coordinator);
    }
}

impl Wakes {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `None` when a line is being typed for `coordinator`.
    fn begin<'a>(&'a self, coordinator: &'a str) -> Option<Guard<'a>> {
        let is_free = self.lock().typing.insert(coordinator.to_owned());
        // Not `then_some`: a guard that is made and dropped ends the typing of the other caller.
        is_free.then(|| Guard {
            wakes: self,
            coordinator,
        })
    }

    /// How many lines were typed until now.
    fn count(&self) -> u64 {
        self.lock().count
    }

    fn owes(&self, coordinator: &str) -> bool {
        let inner = self.lock();
        inner.rows.get(coordinator).is_some_and(|row| row.owed)
    }

    /// A line was typed into `session` that told of `messages`.
    fn note_typed(&self, coordinator: &str, session: &str, messages: Vec<String>, now: i64) {
        let mut inner = self.lock();
        inner.count += 1;
        let typed = Typed {
            session: session.to_owned(),
            at: now,
            number: inner.count,
        };
        inner.typed.insert(coordinator.to_owned(), typed);
        if let Some(row) = inner.rows.get_mut(coordinator) {
            row.owed = false;
        }
        if !messages.is_empty() {
            let unmarked = inner.unmarked.entry(coordinator.to_owned()).or_default();
            unmarked.extend(messages);
        }
    }

    /// Stores the marks of `coordinator` that are not stored yet: as long as they are not, its next
    /// line must not be judged, or the one that was typed would be typed again and again.
    fn store_marks(
        &self,
        messages: &dyn MessageStore,
        coordinator: &str,
    ) -> Result<(), StoreError> {
        let ids: Vec<String> = match self.lock().unmarked.get(coordinator) {
            Some(ids) => ids.iter().cloned().collect(),
            None => return Ok(()),
        };
        let told = StatePatch {
            pointer_pending: Some(true),
            ..StatePatch::default()
        };
        messages.mark(&ids, &told)?;
        // Only the holder of the guard adds some, and it is the one that is here.
        self.lock().unmarked.remove(coordinator);
        Ok(())
    }

    /// Why a line has to be typed for `coordinator`, as `look` shows it at `now`. `before` is how many
    /// were typed before the sessions were asked for.
    fn judge(
        &self,
        messages: &dyn MessageStore,
        coordinator: &str,
        look: &Look,
        before: u64,
        now: i64,
    ) -> Option<LineReason> {
        // Messages that cannot be read leave the look to the next one.
        let all = messages.list(coordinator).ok()?;
        let (ids, first) = (can_be_repeated(&all, now), first_line(&all, now));
        let mut inner = self.lock();
        let Inner { rows, typed, .. } = &mut *inner;
        let known = rows.contains_key(coordinator);
        let row = rows
            .entry(coordinator.to_owned())
            .or_insert_with(|| Row::new(look, before, now));
        let back = row.is_back(look, before, typed.get(coordinator)) && known;
        let reminded = row.reminds(look, &ids, first, now);
        row.owed = (row.owed || back || reminded) && !ids.is_empty();
        if !look.up {
            return None;
        }
        if first {
            return Some(LineReason::First);
        }
        row.owed.then_some(LineReason::Repeat)
    }

    /// Forgets every coordinator that is not in `live`.
    fn keep(&self, live: &BTreeSet<&str>) {
        let mut inner = self.lock();
        inner.rows.retain(|c, _| live.contains(c.as_str()));
        inner.typed.retain(|c, _| live.contains(c.as_str()));
        inner.unmarked.retain(|c, _| live.contains(c.as_str()));
    }
}

/// How [`type_line`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Typing {
    /// The line was typed.
    Typed,
    /// No line is needed.
    NotNeeded,
    /// A line may be needed and was not typed: the session is not placed or refused it, the messages
    /// could not be read, or another caller is typing.
    Left,
}

/// Types the line that `coordinator` needs for `reason` into its `session`, if it needs one, and then
/// marks the messages it told of. After, not before: a line that nobody saw must not count as told.
/// **Blocking.**
pub(super) fn type_line(
    coordination: &CoordinationService,
    directory: &dyn SendPrompt,
    handle: &Handle,
    snapshot: &Snapshot,
    (coordinator, session): (&str, Option<&str>),
    reason: LineReason,
) -> Typing {
    let (wakes, messages) = (&coordination.wakes, &*coordination.messages);
    let Some(_guard) = wakes.begin(coordinator) else {
        return Typing::Left;
    };
    let marked = wakes.store_marks(messages, coordinator);
    let all = match marked.and_then(|()| messages.list(coordinator)) {
        Ok(all) => all,
        Err(error) => {
            tracing::warn!(coordinator, %error, "a coordinator's line waits: its messages were not read");
            return Typing::Left;
        }
    };
    // Another line may have been typed since the look that found a repetition due.
    let reason = match reason {
        LineReason::Repeat if wakes.owes(coordinator) => LineReason::Repeat,
        _ => LineReason::First,
    };
    let Some(line) = line(&all, reason, coordination.now()) else {
        return Typing::NotNeeded;
    };
    let placed = session.and_then(|s| Some((daemon_of_session(snapshot, s)?, s)));
    let Some((daemon, session)) = placed else {
        tracing::debug!(coordinator, "a coordinator's session is not placed");
        return Typing::Left;
    };
    let text = pointer_text(line.count);
    if let Err(error) = handle.block_on(directory.send_prompt(&daemon, session, &text)) {
        tracing::warn!(coordinator, error = %error.message, "a coordinator's line was not typed");
        return Typing::Left;
    }
    wakes.note_typed(coordinator, session, line.tells_of, coordination.now());
    if let Err(error) = wakes.store_marks(messages, coordinator) {
        tracing::warn!(coordinator, %error, "a typed line is recorded later");
    }
    Typing::Typed
}

/// Takes each `stuck` out of the inbox of `coordinator` whose silence is over: it is no longer true
/// (#3230 FR-014). What cannot be read is judged by a later look. **Blocking.**
fn withdraw_silences(
    coordination: &CoordinationService,
    supervision: &UnitSupervisor,
    coordinator: &str,
) {
    let Ok(all) = coordination.messages.list(coordinator) else {
        return;
    };
    let silences: Vec<_> = all
        .iter()
        .filter(|(_, s)| s.acked_at.is_none() && s.withdrawn_at.is_none())
        .filter_map(|(m, _)| Some((m.id.clone(), silence_of(&m.message)?)))
        .collect();
    if silences.is_empty() {
        return;
    }
    let Ok(units) = coordination.units.units() else {
        return;
    };
    let over: Vec<String> = silences
        .into_iter()
        .filter(|(_, (id, since))| {
            let unit = units.iter().find(|u| u.record.id.as_str() == *id);
            let (ended_at, active_at) = supervision.seen_of(id);
            let facts = SilenceFacts {
                runs: unit.is_some_and(|u| u.record.state == UnitState::Running),
                parked: unit.is_some_and(|u| u.is_parked()),
                ended_at,
                active_at,
            };
            silence_over(*since, facts)
        })
        .map(|(message, _)| message)
        .collect();
    if over.is_empty() {
        return;
    }
    let gone = StatePatch {
        withdrawn_at: Some(coordination.now()),
        ..StatePatch::default()
    };
    match coordination.messages.mark(&over, &gone) {
        Ok(()) => coordination.messages_changed(),
        Err(error) => {
            tracing::warn!(coordinator, %error, "an out-of-date stuck was not withdrawn");
        }
    }
}

/// A line that a tick found due.
struct Due {
    coordinator: String,
    session: Option<String>,
    reason: LineReason,
    /// It was asked for, so it is asked for again when it cannot be typed.
    asked: bool,
}

/// What is due for the coordinators that were asked for and, with `looks`, for every live one. Rows
/// that cannot be read leave it to the next tick. **Blocking.**
fn due_lines(
    coordination: &CoordinationService,
    supervision: &UnitSupervisor,
    directory: &dyn SendPrompt,
    handle: &Handle,
    looks: bool,
) -> (Snapshot, Vec<Due>) {
    let asked = coordination.outbox.take_asked();
    if asked.is_empty() && !looks {
        return Default::default();
    }
    let Ok(live) = coordination.coordinator_runtime.live() else {
        asked.iter().for_each(|c| coordination.outbox.ask(c));
        return Default::default();
    };
    let wakes = &coordination.wakes;
    wakes.keep(&live.iter().map(|r| r.coordinator.as_str()).collect());
    if live.is_empty() {
        return Default::default();
    }
    let before = wakes.count();
    let snapshot = handle.block_on(directory.list());
    let now = coordination.now();
    let mut due = Vec::new();
    for row in live {
        let found = looks.then(|| {
            withdraw_silences(coordination, supervision, &row.coordinator);
            let look = Look::of(&snapshot, row.session.as_deref());
            wakes.judge(
                &*coordination.messages,
                &row.coordinator,
                &look,
                before,
                now,
            )
        });
        let asked = asked.contains(&row.coordinator);
        let reason = found.flatten().or(asked.then_some(LineReason::First));
        due.extend(reason.map(|reason| Due {
            coordinator: row.coordinator,
            session: row.session,
            reason,
            asked,
        }));
    }
    (snapshot, due)
}

/// Types the lines that are due every `every`, until `directory` gives none: for the coordinators that
/// were asked for on each tick, and for every live one on the first and then every second one. It
/// waits for no typing, so that one daemon that does not answer delays no other coordinator.
pub(crate) async fn watch(
    coordination: Arc<CoordinationService>,
    supervision: Arc<UnitSupervisor>,
    every: Duration,
    directory: impl Fn() -> Option<Arc<dyn SendPrompt>>,
) {
    let mut ticks = tokio::time::interval(every);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut looks = false;
    loop {
        ticks.tick().await;
        let Some(directory) = directory() else {
            return;
        };
        looks = !looks;
        let (store, daemons) = (Arc::clone(&coordination), Arc::clone(&directory));
        let (handle, supervision) = (Handle::current(), Arc::clone(&supervision));
        let judged = tokio::task::spawn_blocking(move || {
            due_lines(&store, &supervision, &*daemons, &handle, looks)
        });
        let (snapshot, due) = match judged.await {
            Ok(due) => due,
            Err(error) => {
                tracing::warn!(%error, "looking at the coordinators panicked");
                continue;
            }
        };
        let snapshot = Arc::new(snapshot);
        for due in due {
            let (store, daemons) = (Arc::clone(&coordination), Arc::clone(&directory));
            let (snapshot, handle) = (Arc::clone(&snapshot), Handle::current());
            tokio::task::spawn_blocking(move || {
                let to = (due.coordinator.as_str(), due.session.as_deref());
                let typed = type_line(&store, &*daemons, &handle, &snapshot, to, due.reason);
                if typed == Typing::Left && due.asked {
                    store.outbox.ask(&due.coordinator);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    use futures_util::future::{BoxFuture, FutureExt};
    use micold_core::coordination::coordinator_pod::PodState;
    use micold_core::coordination::message::MemoryMessageStore;
    use micold_core::coordination::unit::UnitId;
    use micold_core::coordination::unit_ladder::ActivityReport;
    use micold_core::coordination::wake::CoordinatorEvent;
    use micold_core::fleet::store::MemoryUnitStore;
    use micold_core::platform::client_api::messages::ErrorCode;
    use serde_json::json;

    use crate::coordination::coordinator_calls::{deliver_or_park, DELIVERED, DELIVERY_QUEUED};
    use crate::coordination::coordinator_runtime::fresh;
    use crate::coordination::coordinator_runtime_store::RuntimeRow;
    use crate::coordination::daemons::{Answer, ListSessions};
    use crate::coordination::messages::{store_event, MessageEnv, Pointer};
    use crate::coordination::operations::answer_question;
    use crate::coordination::operations::fixtures::{ask, listed, Board};
    use crate::fleet::directory::ApiError;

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
        /// An event of `kind`, stored at `now`. Its id.
        fn stored(&self, key: &str, kind: CoordinatorEvent, now: i64) -> String {
            let env = MessageEnv {
                messages: &self.messages,
                units: &self.units,
                now,
            };
            store_event(&env, "c", key, kind, "s", "b").unwrap();
            let all = self.messages.list("c").unwrap();
            all.last().unwrap().0.id.clone()
        }

        fn patch(&self, id: &str, patch: StatePatch) {
            self.messages.patch(id, &patch).unwrap();
        }

        fn told_of(&self, id: &str) {
            let pointer_pending = Some(true);
            self.patch(
                id,
                StatePatch {
                    pointer_pending,
                    ..Default::default()
                },
            );
        }

        fn returned(&self, id: &str) {
            let listed_at = Some(1);
            self.patch(
                id,
                StatePatch {
                    listed_at,
                    ..Default::default()
                },
            );
        }

        fn acked(&self, id: &str) {
            let acked_at = Some(1);
            self.patch(
                id,
                StatePatch {
                    acked_at,
                    ..Default::default()
                },
            );
        }

        /// An event that a typed line told of. Its id.
        fn event(&self, key: &str) -> String {
            let id = self.stored(key, CoordinatorEvent::WorkerIdle, 0);
            self.told_of(&id);
            id
        }

        fn judged(&self, look: &Look, now: i64) -> Option<LineReason> {
            let before = self.wakes.count();
            self.wakes.judge(&self.messages, "c", look, before, now)
        }

        /// Whether `look` finds a repetition due, which is typed then.
        fn woken(&self, look: &Look, now: i64) -> bool {
            let judged = self.judged(look, now);
            assert_ne!(judged, Some(LineReason::First));
            if judged.is_some() {
                self.typed(look, now);
            }
            judged.is_some()
        }

        fn typed(&self, look: &Look, now: i64) {
            let session = look.session.as_deref().unwrap();
            self.wakes.note_typed("c", session, vec![], now);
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
        let id = r.event("a");
        assert!(!r.woken(&working("s"), 6));
        r.acked(&id);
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
    fn a_message_whose_line_is_not_typed_yet_is_not_waited_for() {
        let r = Rig::default();
        let id = r.stored("a", CoordinatorEvent::WorkerIdle, 0);
        for now in [0, 40, 80] {
            assert_eq!(r.judged(&idle("s"), now), Some(LineReason::First), "{now}");
        }
        r.told_of(&id);
        r.typed(&idle("s"), 80);
        assert!(!r.woken(&idle("s"), 82));
        assert!(!r.woken(&idle("s"), 109));
        assert!(r.woken(&idle("s"), 110));
    }

    #[test]
    fn a_returned_message_is_repeated_unless_it_is_quiet() {
        for (kind, is_repeated) in [
            (CoordinatorEvent::WorkerIdle, true),
            (CoordinatorEvent::CiFailed, true),
            (CoordinatorEvent::Compacted, false),
        ] {
            for was_told in [true, false] {
                let r = Rig::default();
                let id = r.stored("a", kind, 0);
                if was_told {
                    r.told_of(&id);
                }
                r.returned(&id);
                assert!(!r.woken(&idle("s"), 5000));
                assert_eq!(r.woken(&idle("s"), 5030), is_repeated, "{kind:?} at rest");
                r.woken(&away("s"), 5032);
                assert_eq!(r.woken(&idle("s"), 5034), is_repeated, "{kind:?} back");
            }
        }
    }

    #[test]
    fn a_quiet_event_behind_an_outstanding_line_waits_its_time_and_gets_one_line() {
        let r = Rig::default();
        r.event("a");
        r.stored("b", CoordinatorEvent::Compacted, 100);
        assert!(!r.woken(&idle("s"), 100));
        assert!(r.woken(&idle("s"), 130), "for the first one");
        for now in (132..=1900).step_by(2) {
            assert!(!r.woken(&idle("s"), now), "{now}");
        }
        let lines = (1902..4000).step_by(2);
        assert_eq!(lines.filter(|now| r.woken(&idle("s"), *now)).count(), 1);
    }

    #[test]
    fn a_repetition_that_could_not_be_typed_stays_owed() {
        let r = Rig::default();
        let id = r.event("a");
        r.judged(&working("s"), 0);
        r.judged(&away("s"), 2);
        assert_eq!(r.judged(&working("s"), 4), Some(LineReason::Repeat));
        assert_eq!(r.judged(&working("s"), 6), Some(LineReason::Repeat));
        assert_eq!(r.judged(&away("s"), 8), None, "not up");
        assert!(r.woken(&working("s"), 10));
        assert!(!r.woken(&working("s"), 12), "typed");
        r.judged(&away("s"), 14);
        assert_eq!(r.judged(&working("s"), 16), Some(LineReason::Repeat));
        r.acked(&id);
        assert_eq!(
            r.judged(&working("s"), 18),
            None,
            "nothing is left to repeat"
        );
        r.event("b");
        assert_eq!(r.judged(&working("s"), 20), None, "nor is it owed later");
    }

    #[test]
    fn a_line_typed_after_the_session_is_back_is_not_followed_by_a_second_one() {
        let r = Rig::default();
        r.event("a");
        r.judged(&working("s"), 0);
        r.typed(&working("s"), 1);
        r.judged(&away("s"), 2);
        assert!(r.woken(&working("s"), 4), "that line came before");
        r.judged(&away("s"), 6);
        r.typed(&working("s"), 7);
        assert!(!r.woken(&working("s"), 8));
        r.typed(&working("t"), 9);
        assert!(!r.woken(&working("t"), 10), "another session");
        let cut = |at| Look {
            interrupted_at: Some(at),
            ..working("t")
        };
        r.typed(&working("t"), 13);
        assert!(!r.woken(&cut(12), 14), "typed after the cut");
        r.typed(&working("t"), 15);
        assert!(r.woken(&cut(15), 16), "perhaps typed before the cut");
    }

    #[test]
    fn a_reminder_is_not_given_again_after_a_line_for_another_message() {
        let r = Rig::default();
        let a = r.event("a");
        r.woken(&idle("s"), 0);
        assert!(r.woken(&idle("s"), 30));
        r.returned(&a);
        let b = r.stored("b", CoordinatorEvent::WorkerIdle, 40);
        assert_eq!(r.judged(&idle("s"), 40), Some(LineReason::First));
        r.told_of(&b);
        r.typed(&idle("s"), 40);
        assert!(!r.woken(&idle("s"), 42));
        r.acked(&b);
        assert!(!r.woken(&idle("s"), 200), "the first one was reminded of");
    }

    #[test]
    fn nothing_is_typed_while_the_session_is_not_up() {
        let r = Rig::default();
        r.stored("a", CoordinatorEvent::WorkerIdle, 0);
        let starting = Look {
            up: false,
            quiet: false,
            ..idle("s")
        };
        assert_eq!(r.judged(&away("s"), 0), None);
        assert_eq!(r.judged(&starting, 2), None);
        assert_eq!(r.judged(&working("s"), 4), Some(LineReason::First));
    }

    /// The daemons of coordinators whose sessions are `cs`, `cs2` ..., each on a daemon of its own.
    #[derive(Default)]
    struct Hosts {
        /// The state of each session that a daemon lists.
        sessions: Mutex<BTreeMap<String, &'static str>>,
        /// The sessions whose daemon does not answer to a line until it is taken out of here.
        hang: Mutex<BTreeSet<String>>,
        refuses: AtomicBool,
        typed: Mutex<Vec<String>>,
    }

    impl Hosts {
        fn with(sessions: &[&str]) -> Arc<Self> {
            let hosts = Self::default();
            sessions.iter().for_each(|s| hosts.show(s, "idle"));
            Arc::new(hosts)
        }

        fn show(&self, session: &str, state: &'static str) {
            let mut sessions = self.sessions.lock().unwrap();
            sessions.insert(session.to_owned(), state);
        }

        fn typed(&self) -> Vec<String> {
            self.typed.lock().unwrap().clone()
        }
    }

    impl ListSessions for Hosts {
        fn list(&self) -> BoxFuture<'_, Snapshot> {
            let mut all = listed("none");
            let row = all.sessions.pop().unwrap();
            for (id, state) in self.sessions.lock().unwrap().iter() {
                let mut row = serde_json::to_value(&row).unwrap();
                (row["id"], row["state"]) = (json!(id), json!(state));
                all.sessions.push(serde_json::from_value(row).unwrap());
            }
            async { all }.boxed()
        }
    }

    impl SendPrompt for Hosts {
        fn send_prompt<'a>(
            &'a self,
            _: &'a str,
            session: &'a str,
            text: &'a str,
        ) -> Answer<'a, ()> {
            async move {
                while self.hang.lock().unwrap().contains(session) {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                if self.refuses.load(Ordering::SeqCst) {
                    return Err(ApiError::new(ErrorCode::Internal, "no"));
                }
                self.typed
                    .lock()
                    .unwrap()
                    .push(format!("{session}: {text}"));
                Ok(())
            }
            .boxed()
        }
    }

    /// The clock of a [`Board`].
    const NOW: i64 = 1_000;

    fn run_coordinator(board: &Board, coordinator: &str, session: &str) {
        let row = RuntimeRow {
            state: PodState::Running,
            session: Some(session.to_owned()),
            ..fresh(coordinator, NOW)
        };
        board.coordination.coordinator_runtime.put(&row).unwrap();
    }

    /// A board whose `c1` runs in the session `cs`.
    fn board() -> Board {
        let board = Board::new();
        run_coordinator(&board, "c1", "cs");
        board
    }

    /// Stores an event for `c1` that is `age` seconds old.
    fn aged(board: &Board, key: &str, kind: CoordinatorEvent, age: i64) -> Option<Pointer> {
        let queue = board.coordination.queue_env();
        let env = MessageEnv {
            now: NOW - age,
            ..queue.message_env()
        };
        store_event(&env, "c1", key, kind, "s", "b").unwrap()
    }

    fn told(board: &Board) -> Vec<bool> {
        let all = board.coordination.messages.list("c1").unwrap();
        all.iter().map(|(_, s)| s.pointer_pending).collect()
    }

    fn type_now(board: &Board, hosts: &Hosts) -> Typing {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let snapshot = runtime.block_on(hosts.list());
        let to = ("c1", Some("cs"));
        let (coordination, handle) = (&board.coordination, runtime.handle());
        type_line(
            coordination,
            hosts,
            handle,
            &snapshot,
            to,
            LineReason::First,
        )
    }

    fn deliver(board: &Board, hosts: &Hosts, pointer: Pointer) -> &'static str {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        deliver_or_park(&board.coordination, hosts, runtime.handle(), &[pointer])
    }

    /// Runs [`watch`] with a fast tick while `during` runs.
    fn watched(board: &Board, hosts: &Arc<Hosts>, during: impl std::future::Future<Output = ()>) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let directory = Arc::clone(hosts);
            let watch = watch(
                Arc::clone(&board.coordination),
                Arc::default(),
                Duration::from_millis(5),
                move || Some(Arc::clone(&directory) as Arc<dyn SendPrompt>),
            );
            tokio::select! {
                () = watch => {}
                () = during => {}
            }
        });
    }

    async fn until(what: &str, is_so: impl Fn() -> bool) {
        for _ in 0..1000 {
            if is_so() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("never: {what}");
    }

    /// Long enough for many ticks.
    async fn a_while() {
        tokio::time::sleep(Duration::from_millis(300)).await;
    }

    fn sql(board: &Board, statement: &str) {
        let db = &board.coordination.reservations_db;
        db.run(sqlx::query(statement).execute(db.pool())).unwrap();
    }

    /// A [`board`] whose worker `unit` is silent, which its coordinator has an unread
    /// `stuck` of.
    struct Silent {
        board: Board,
        hosts: Arc<Hosts>,
        supervision: UnitSupervisor,
        unit: UnitId,
    }

    impl Silent {
        fn new() -> Self {
            let (board, hosts) = (board(), Hosts::with(&["cs"]));
            board.worker("one", "s1");
            let unit = board.unit("s1").record.id;
            let since = NOW - 200;
            let key = format!("{unit}:stuck:{since}", unit = unit.as_str());
            aged(&board, &key, CoordinatorEvent::Stuck, 100);
            let this = Self {
                board,
                hosts,
                supervision: UnitSupervisor::default(),
                unit,
            };
            this.report(since);
            this
        }

        /// The worker was last active at `last`.
        fn report(&self, last: i64) {
            let report = ActivityReport {
                context_tokens: None,
                context_window: 200_000,
                last_activity_at: last,
                open_question: false,
                parked: false,
            };
            self.supervision.on_report(self.unit.as_str(), &report, NOW);
        }

        /// The lines that a look finds due.
        fn due(&self) -> usize {
            let runtime = tokio::runtime::Runtime::new().unwrap();
            let (coordination, handle) = (&self.board.coordination, runtime.handle());
            let hosts = &*self.hosts;
            due_lines(coordination, &self.supervision, hosts, handle, true)
                .1
                .len()
        }

        fn withdrawn(&self) -> bool {
            let all = self.board.coordination.messages.list("c1").unwrap();
            all[0].1.withdrawn_at.is_some()
        }
    }

    /// #3230 FR-014, FR-018: a `stuck` of a worker that went on is gone before lines are judged.
    #[test]
    fn a_stuck_that_is_out_of_date_is_withdrawn_before_the_lines() {
        let silent = Silent::new();
        // Still silent: it is told of.
        assert_eq!(silent.due(), 1);
        assert!(!silent.withdrawn());
        silent.report(NOW - 10);
        assert_eq!(silent.due(), 0);
        assert!(silent.withdrawn());
    }

    /// #3230 FR-014: the `stuck` of a parked worker is out of date, though it did nothing since.
    #[test]
    fn a_stuck_of_a_parked_worker_is_withdrawn() {
        let silent = Silent::new();
        assert!(silent
            .board
            .coordination
            .queue
            .park_unit(&silent.unit, NOW)
            .unwrap());
        assert_eq!(silent.due(), 0);
        assert!(silent.withdrawn());
    }

    /// #3230 FR-014: so is the `stuck` of a worker that is closed or does not run.
    #[test]
    fn a_stuck_of_a_worker_that_does_not_run_is_withdrawn() {
        for state in [UnitState::Done, UnitState::Failed, UnitState::Stopped] {
            let silent = Silent::new();
            let units = &silent.board.coordination.units;
            units.set_state(&silent.unit, state).unwrap();
            assert_eq!(silent.due(), 0, "{state:?}");
            assert!(silent.withdrawn(), "{state:?}");
        }
    }

    #[test]
    fn a_now_event_flushes_the_waiting_ones() {
        let (board, hosts) = (board(), Hosts::with(&["cs"]));
        assert_eq!(aged(&board, "a", CoordinatorEvent::CiFailed, 5), None);
        assert_eq!(aged(&board, "b", CoordinatorEvent::Compacted, 5), None);
        assert_eq!(aged(&board, "c", CoordinatorEvent::CiFailed, 5), None);
        let pointer = aged(&board, "d", CoordinatorEvent::WorkerIdle, 0).unwrap();
        assert_eq!(
            told(&board),
            [false; 4],
            "nothing is marked before the line"
        );
        assert_eq!(deliver(&board, &hosts, pointer), DELIVERED);
        assert_eq!(hosts.typed(), [format!("cs: {}", pointer_text(4))]);
        assert_eq!(told(&board), [true; 4]);
        assert_eq!(type_now(&board, &hosts), Typing::NotNeeded);
        assert_eq!(aged(&board, "e", CoordinatorEvent::CiFailed, 100), None);
        assert_eq!(
            type_now(&board, &hosts),
            Typing::NotNeeded,
            "one is outstanding"
        );
    }

    #[test]
    fn a_line_that_is_not_typed_marks_nothing_and_stays_asked_for() {
        let (board, hosts) = (board(), Hosts::with(&[]));
        let pointer = aged(&board, "a", CoordinatorEvent::WorkerIdle, 0).unwrap();
        assert_eq!(deliver(&board, &hosts, pointer.clone()), DELIVERY_QUEUED);
        assert_eq!(board.coordination.outbox.take_asked().len(), 1, "away");
        hosts.show("cs", "idle");
        hosts.refuses.store(true, Ordering::SeqCst);
        assert_eq!(deliver(&board, &hosts, pointer), DELIVERY_QUEUED);
        assert_eq!(board.coordination.outbox.asked(), ["c1"], "refused");
        assert_eq!(told(&board), [false]);
        // The tick between two looks types for who was asked for.
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let supervision = UnitSupervisor::default();
        let due = |looks| {
            let (coordination, handle) = (&board.coordination, runtime.handle());
            due_lines(coordination, &supervision, &*hosts, handle, looks).1
        };
        assert_eq!(due(false).len(), 1);
        assert_eq!(due(false).len(), 0, "taken");
        hosts.refuses.store(false, Ordering::SeqCst);
        watched(&board, &hosts, async {
            until("typed", || !hosts.typed().is_empty()).await;
            a_while().await;
        });
        assert_eq!(hosts.typed().len(), 1);
    }

    #[test]
    fn two_callers_at_once_type_one_line() {
        let (board, hosts) = (board(), Hosts::with(&["cs"]));
        aged(&board, "a", CoordinatorEvent::WorkerIdle, 0);
        let guard = board.coordination.wakes.begin("c1").unwrap();
        for _ in 0..2 {
            assert_eq!(type_now(&board, &hosts), Typing::Left);
        }
        assert!(hosts.typed().is_empty());
        drop(guard);
        assert_eq!(type_now(&board, &hosts), Typing::Typed);
        assert_eq!(type_now(&board, &hosts), Typing::NotNeeded);
    }

    #[test]
    fn a_question_answered_after_its_line_holds_nothing_back() {
        let (board, hosts) = (board(), Hosts::with(&["cs"]));
        board.worker("one", "s1");
        ask(&board, "s1", "r1").unwrap();
        assert_eq!(type_now(&board, &hosts), Typing::Typed);
        let env = board.coordination.queue_env();
        answer_question::by_coordinator(&env, "c1", "cs", "r1", "yes").unwrap();
        aged(&board, "a", CoordinatorEvent::WorkerIdle, 0);
        assert_eq!(type_now(&board, &hosts), Typing::Typed);
        assert_eq!(hosts.typed()[1], format!("cs: {}", pointer_text(1)));
    }

    #[test]
    fn a_replayed_event_marks_nothing() {
        let board = board();
        for _ in 0..2 {
            aged(&board, "a", CoordinatorEvent::WorkerIdle, 0);
        }
        assert_eq!(told(&board), [false]);
    }

    #[test]
    fn a_line_whose_mark_is_not_stored_is_typed_again_by_a_new_process_alone() {
        let (board, hosts) = (board(), Hosts::with(&["cs"]));
        aged(&board, "a", CoordinatorEvent::WorkerIdle, 0);
        sql(
            &board,
            "CREATE TRIGGER no_marks BEFORE UPDATE ON message_state \
             BEGIN SELECT RAISE(ABORT, 'no'); END",
        );
        assert_eq!(type_now(&board, &hosts), Typing::Typed);
        assert_eq!(told(&board), [false]);
        assert_eq!(
            type_now(&board, &hosts),
            Typing::Left,
            "the mark comes first"
        );
        *board.coordination.wakes.lock() = Inner::default();
        sql(&board, "DROP TRIGGER no_marks");
        assert_eq!(type_now(&board, &hosts), Typing::Typed, "a new process");
        assert_eq!(told(&board), [true]);
        assert_eq!(type_now(&board, &hosts), Typing::NotNeeded);
        assert_eq!(hosts.typed().len(), 2);
    }

    #[test]
    fn the_look_types_what_is_due_and_nothing_else() {
        let (board, hosts) = (board(), Hosts::with(&["cs"]));
        aged(&board, "a", CoordinatorEvent::CiFailed, 50);
        aged(&board, "b", CoordinatorEvent::Compacted, 900);
        watched(&board, &hosts, a_while());
        assert_eq!(hosts.typed(), [""; 0]);
        aged(&board, "c", CoordinatorEvent::CiFailed, 61);
        watched(&board, &hosts, async {
            until("typed", || !hosts.typed().is_empty()).await;
            a_while().await;
        });
        assert_eq!(hosts.typed(), [format!("cs: {}", pointer_text(3))]);
    }

    #[test]
    fn a_session_that_is_not_up_gets_one_line_when_it_is_back() {
        let (board, hosts) = (board(), Hosts::with(&[]));
        aged(&board, "a", CoordinatorEvent::CiFailed, 100);
        watched(&board, &hosts, async {
            a_while().await;
            hosts.show("cs", "stopped");
            a_while().await;
            assert_eq!(hosts.typed(), [""; 0]);
            hosts.show("cs", "idle");
            until("typed", || !hosts.typed().is_empty()).await;
            a_while().await;
        });
        assert_eq!(hosts.typed().len(), 1);
    }

    #[test]
    fn a_daemon_that_does_not_answer_delays_no_other_coordinator() {
        let (board, hosts) = (board(), Hosts::with(&["cs", "cs2"]));
        sql(
            &board,
            "INSERT INTO coordinators (tenant_id, id, name) VALUES ('default', 'c2', 'two')",
        );
        run_coordinator(&board, "c2", "cs2");
        hosts.hang.lock().unwrap().insert("cs".to_owned());
        aged(&board, "a", CoordinatorEvent::CiFailed, 100);
        let queue = board.coordination.queue_env();
        let env = MessageEnv {
            now: NOW - 100,
            ..queue.message_env()
        };
        store_event(&env, "c2", "b", CoordinatorEvent::CiFailed, "s", "b").unwrap();
        watched(&board, &hosts, async {
            until("typed", || !hosts.typed().is_empty()).await;
            a_while().await;
            let typed = hosts.typed();
            hosts.hang.lock().unwrap().clear();
            assert_eq!(typed, [format!("cs2: {}", pointer_text(1))]);
            until("the other one", || hosts.typed().len() > 1).await;
            a_while().await;
            assert_eq!(hosts.typed().len(), 2);
        });
    }

    #[test]
    fn a_removed_coordinator_gets_no_line() {
        let (board, hosts) = (board(), Hosts::with(&["cs"]));
        let pointer = aged(&board, "a", CoordinatorEvent::WorkerIdle, 0);
        board.coordination.outbox.park(NOW, pointer);
        let removed = RuntimeRow {
            state: PodState::Removed,
            ..fresh("c1", NOW)
        };
        board
            .coordination
            .coordinator_runtime
            .put(&removed)
            .unwrap();
        watched(&board, &hosts, a_while());
        assert_eq!(hosts.typed(), [""; 0]);
        assert!(board.coordination.outbox.asked().is_empty());
    }
}
