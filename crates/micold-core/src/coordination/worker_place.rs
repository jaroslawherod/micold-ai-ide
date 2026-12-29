//! A worker without a pod (#2968, data-model.md *Transitions of `pod`* and *State table*): when a
//! worker gives its pod back and keeps its files, how it goes away and how it comes back on them. Pure, as the rest of
//! [`super::worker_pod::step`], which hands every row here whose pod is not [`PodAt::Present`].

use super::worker_pod::{
    lost, released, Bounds, Change, Effect, Failure, InstanceSeen, Over, Seen, SessionSeen,
    StartStep, Stepped, TaskSeen, UnsavedSeen, WorkerCause, WorkerRecord, WorkerState,
    MAX_ATTEMPTS,
};
use super::worker_resize::{without_resize, Resize};

use super::coordinator_pod::text_enum;

/// Where the pod of a worker is, beside the worker's state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PodAt {
    /// It is there, or on its way as a start makes it.
    #[default]
    Present,
    /// It is being given back: it keeps its place until it is gone.
    Suspending,
    /// There is none, and it takes no place. The files are on the volume.
    Away,
    /// It has its place and comes back on the files.
    Resuming,
}

text_enum!(PodAt {
    Present => "present",
    Suspending => "suspending",
    Away => "away",
    Resuming => "resuming",
});

impl WorkerRecord {
    /// Whether it has no pod that anybody can work in.
    pub fn is_without_pod(&self) -> bool {
        self.pod != PodAt::Present
    }

    /// The row once somebody asked for its session (FR-008): at once in a pod that is there, and
    /// with three new attempts in one that has to come back.
    #[must_use]
    pub fn wanted_by_hand(&self, now: i64) -> Self {
        let wanted = Self {
            by_hand: true,
            updated_at: now,
            ..self.clone()
        };
        if self.pod == PodAt::Present {
            return Self {
                active_at: Some(now),
                ..wanted
            };
        }
        Self {
            wanted_since: self.wanted_since.or(Some(now)),
            attempts: 0,
            cause: None,
            cause_detail: None,
            ..wanted
        }
    }

    /// Whether its last come-back failed for good: nothing asks for its pod until a user starts its
    /// session (FR-009).
    pub fn gave_up(&self) -> bool {
        self.is_without_pod() && self.attempts >= MAX_ATTEMPTS
    }

    /// The row once a user asked for its session and the board brings it back, as its task asks for it.
    #[must_use]
    pub fn tried_again(&self, now: i64) -> Self {
        Self {
            attempts: 0,
            cause: None,
            cause_detail: None,
            updated_at: now,
            ..self.clone()
        }
    }

    /// The row once the board gave its pod a place.
    #[must_use]
    pub fn admitted_by_board(&self, now: i64) -> Self {
        // A resume of its task tries anew after a come-back that failed for good.
        let row = if self.gave_up() {
            self.tried_again(now)
        } else {
            self.clone()
        };
        Self {
            wanted_since: self.wanted_since.or(Some(now)),
            by_hand: false,
            ..row.admitted(now)
        }
    }

    /// The row once its pod has its place again.
    #[must_use]
    pub fn admitted(&self, now: i64) -> Self {
        Self {
            pod: PodAt::Resuming,
            step: None,
            online_at: None,
            unlinked_since: None,
            updated_at: now,
            ..self.clone()
        }
    }

    /// The row without a wish to come back.
    fn unwanted(&self) -> Self {
        Self {
            wanted_since: None,
            by_hand: false,
            ..self.clone()
        }
    }
}

/// The transition of a worker whose pod is not present.
pub(super) fn step(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Stepped {
    if seen.instance == Some(InstanceSeen::Absent) {
        return Stepped {
            change: record.over.is_none().then_some(Change::Lost),
            ..lost(record)
        };
    }
    let is_open = matches!(
        record.state,
        WorkerState::Running | WorkerState::Unreachable
    );
    if seen.unit_closed && is_open && asked_by_person(record, seen) {
        return Stepped {
            change: record.unsaved.is_some().then_some(Change::Kept),
            ..Stepped::stay(&WorkerRecord {
                state: WorkerState::Kept,
                over: Some(Over::Closed),
                over_at: Some(seen.now),
                ..record.reached()
            })
        };
    }
    if seen.unit_closed && is_open {
        return Stepped::stay(&WorkerRecord {
            state: WorkerState::Checking,
            over: Some(Over::Closed),
            over_at: Some(seen.now),
            ..record.reached()
        });
    }
    // A hold takes the wish of a user back.
    if is_open && seen.task == Some(TaskSeen::OnHold) && record.by_hand {
        let held = record.unwanted();
        return match record.pod {
            PodAt::Resuming => give_back(&held, seen),
            _ => Stepped::stay(&held),
        };
    }
    match record.pod {
        PodAt::Present | PodAt::Suspending => suspending(record, seen),
        PodAt::Away => away(record, seen),
        PodAt::Resuming => resuming(record, seen, bounds),
    }
}

/// Whether its pod is on its way back for a person, whose session of a finished task goes on in it: also when
/// its unit is over by then, and with nothing unsaved in it (#3060 FR-035).
fn asked_by_person(record: &WorkerRecord, seen: &Seen) -> bool {
    seen.by_person && record.by_hand && record.wanted_since.is_some()
}

fn suspending(record: &WorkerRecord, seen: &Seen) -> Stepped {
    if seen.away != Some(true) {
        return Stepped::ask(record, Effect::GiveBack);
    }
    Stepped::stay(&WorkerRecord {
        pod: PodAt::Away,
        away_since: Some(seen.now),
        // The store counts its node as free with this.
        on_node: false,
        online_at: None,
        unlinked_since: None,
        ..record.clone()
    })
}

fn away(record: &WorkerRecord, seen: &Seen) -> Stepped {
    // What was read last decides, without a pod (FR-011).
    let has_nothing = record.checked_at.is_some() && record.unsaved.is_none();
    match record.state {
        WorkerState::Checking | WorkerState::Kept
            if has_nothing && !asked_by_person(record, seen) =>
        {
            released(record, seen)
        }
        WorkerState::Checking => Stepped {
            change: Some(Change::Kept),
            ..Stepped::stay(&WorkerRecord {
                state: WorkerState::Kept,
                ..record.unwanted()
            })
        },
        // The board takes the place of one that it wants itself, with a slot.
        _ if record.wanted_since.is_some() && record.by_hand => {
            Stepped::ask(record, Effect::TakePlace)
        }
        _ => Stepped::stay(record),
    }
}

fn resuming(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Stepped {
    // Its unit ended or its task was put on hold meanwhile, or nobody asks any more.
    let is_held = seen.task == Some(TaskSeen::OnHold);
    if record.state == WorkerState::Checking || is_held || record.wanted_since.is_none() {
        return give_back(&record.unwanted(), seen);
    }
    let under_way = |record: WorkerRecord| WorkerRecord {
        step: Some(StartStep::Pod),
        ..record
    };
    let is_new = record.step.is_none();
    match &seen.instance {
        None | Some(InstanceSeen::Absent) => Stepped::stay(record),
        Some(InstanceSeen::Starting) => Stepped::stay(&under_way(record.placed())),
        Some(InstanceSeen::Placed) => Stepped::stay(&under_way(WorkerRecord {
            on_node: true,
            ..record.placed()
        })),
        Some(InstanceSeen::Waiting(cause, detail)) => Stepped::stay(&under_way(WorkerRecord {
            on_node: false,
            ..record.with_cause(*cause, detail.clone())
        })),
        Some(InstanceSeen::Running) => {
            let record = under_way(WorkerRecord {
                on_node: true,
                ..record.placed()
            });
            up(&record, seen, bounds)
        }
        // It runs, so a start of it would be refused.
        Some(InstanceSeen::Failed(Failure::Unsupported(_))) if is_new => {
            Stepped::ask(record, Effect::GiveBack)
        }
        // What the last attempt, or the giving back, left of the instance.
        Some(InstanceSeen::Failed(_)) if is_new => Stepped::ask(record, Effect::BringBack),
        Some(InstanceSeen::Failed(Failure::ListenerNotRunning)) => Stepped::ask(
            &record.with_cause(WorkerCause::ListenerNotRunning, None),
            Effect::BringBack,
        ),
        Some(InstanceSeen::Failed(Failure::Interrupted)) => Stepped::ask(record, Effect::BringBack),
        Some(InstanceSeen::Failed(Failure::NoRoom(cause, detail))) => Stepped {
            change: Some(Change::NoRoomToComeBack),
            ..leave(
                &WorkerRecord {
                    on_node: false,
                    ..record.with_cause(*cause, detail.clone())
                },
                seen,
            )
        },
        Some(InstanceSeen::Failed(Failure::Counted(cause, detail))) => {
            failed(record, *cause, detail.clone(), seen, bounds)
        }
        Some(InstanceSeen::Failed(Failure::Unsupported(detail))) => {
            failed(record, WorkerCause::Failed, detail.clone(), seen, bounds)
        }
    }
}

/// Its pod runs: the come-back is over once its daemon is linked and its session runs (FR-009).
fn up(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Stepped {
    let linked = match seen.linked {
        None => return Stepped::stay(record),
        Some(linked) => linked,
    };
    if !linked {
        let since = record.unlinked_since.unwrap_or(seen.now);
        if seen.now.saturating_sub(since) >= bounds.relink {
            return failed(record, WorkerCause::NotOnline, None, seen, bounds);
        }
        return Stepped::stay(&WorkerRecord {
            unlinked_since: Some(since),
            ..record.clone()
        });
    }
    let online = record.online_at.unwrap_or(seen.now);
    let record = WorkerRecord {
        online_at: Some(online),
        unlinked_since: None,
        ..record.clone()
    };
    // The hand-off resumes the session itself, or makes a new one where that fails (#3060 FR-031).
    let hands_off = seen.task == Some(TaskSeen::HandsOff) && !seen.by_person;
    let is_back = match seen.session {
        Some(SessionSeen::InTurn | SessionSeen::Idle) => true,
        Some(SessionSeen::Ended) => hands_off || (!record.by_hand && seen.at_rest),
        None => false,
    };
    if is_back {
        // What was read before the pod went says nothing of a worker that works on.
        let is_kept = record.state == WorkerState::Kept;
        return Stepped::stay(&WorkerRecord {
            pod: PodAt::Present,
            step: None,
            attempts: 0,
            cause: None,
            cause_detail: None,
            away_since: None,
            wanted_since: None,
            active_at: Some(seen.now),
            unsaved: record.unsaved.clone().filter(|_| is_kept),
            checked_at: record.checked_at.filter(|_| is_kept),
            ..record
        });
    }
    if seen.now.saturating_sub(online) >= bounds.clone {
        let why = Some("its session did not start".to_owned());
        return failed(&record, WorkerCause::Failed, why, seen, bounds);
    }
    if seen.session == Some(SessionSeen::Ended) {
        Stepped::ask(&record, Effect::RestartSession)
    } else {
        Stepped::stay(&record)
    }
}

/// A failed attempt of a come-back: again on the same instance, and the third gives up (FR-009).
fn failed(
    record: &WorkerRecord,
    cause: WorkerCause,
    detail: Option<String>,
    seen: &Seen,
    bounds: &Bounds,
) -> Stepped {
    let attempts = record.attempts.saturating_add(1);
    let failed = WorkerRecord {
        attempts,
        step: None,
        online_at: None,
        unlinked_since: None,
        ..record.with_cause(cause, detail)
    };
    if attempts >= bounds.max_attempts {
        let is_open = matches!(
            record.state,
            WorkerState::Running | WorkerState::Unreachable
        );
        return Stepped {
            change: is_open.then_some(Change::ComeBackFailed),
            ..leave(&failed.unwanted(), seen)
        };
    }
    // One that runs and is of no use is stopped first: a start of it would be refused.
    let again = match &seen.instance {
        Some(InstanceSeen::Running | InstanceSeen::Failed(Failure::Unsupported(_))) => {
            Effect::GiveBack
        }
        _ => Effect::BringBack,
    };
    Stepped::ask(&failed, again)
}

/// Its pod goes, and what is known of its come-back stays.
fn leave(record: &WorkerRecord, seen: &Seen) -> Stepped {
    let leaving = WorkerRecord {
        pod: PodAt::Suspending,
        step: None,
        online_at: None,
        unlinked_since: None,
        updated_at: seen.now,
        ..without_resize(record.clone())
    };
    Stepped::ask(&leaving, Effect::GiveBack)
}

/// The pod of a worker that has nothing to do goes: a resize under way is not gone on with, its
/// next pod has the size in force then (plan *Design* 8).
fn give_back(record: &WorkerRecord, seen: &Seen) -> Stepped {
    leave(
        &WorkerRecord {
            attempts: 0,
            cause: None,
            cause_detail: None,
            ..record.unwanted()
        },
        seen,
    )
}

/// A worker whose unit is not over and whose pod is there: that goes while its task is on hold or waits
/// for something else than its worker (FR-004). `None`: it has work, or not all is over yet.
pub(super) fn without_work(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Option<Stepped> {
    let on_hold = match seen.task? {
        // A person's session of a finished task is not the board's to end (#3060 FR-035).
        _ if seen.by_person => return None,
        TaskSeen::Other => return None,
        TaskSeen::Wants | TaskSeen::HandsOff | TaskSeen::OnHold if record.by_hand => {
            return Some(Stepped::stay(&record.unwanted()))
        }
        TaskSeen::Wants | TaskSeen::HandsOff => return None,
        TaskSeen::OnHold => true,
        TaskSeen::Parked => false,
    };
    if record.resize == Resize::Suspending {
        return None;
    }
    let linked = seen.linked?;
    // One that lists no session yet, or cannot tell its state, may in a moment.
    if !linked || seen.session.is_none() {
        let starts_over = seen.first_look && record.state == WorkerState::Running;
        let since = record.unlinked_since.filter(|_| !starts_over);
        if since.is_some_and(|since| seen.now.saturating_sub(since) >= bounds.relink) {
            return Some(put_aside(record, seen));
        }
        return linked.then(|| {
            Stepped::stay(&WorkerRecord {
                unlinked_since: Some(since.unwrap_or(seen.now)),
                ..record.clone()
            })
        });
    }
    let session = seen.session?;
    if record.by_hand {
        return in_use(record, session, seen, bounds);
    }
    match session {
        SessionSeen::InTurn => None,
        // The board stops the session of its unit alone, and any other one may be left at its prompt.
        SessionSeen::Idle if on_hold => Some(Stepped::ask(record, Effect::EndSession)),
        SessionSeen::Idle | SessionSeen::Ended => Some(put_aside(record, seen)),
    }
}

/// Whether [`Effect::EndSession`] of a held worker still holds, as its task and its sessions were read `again`
/// since: one that was resumed in between, or got a turn, goes on in its session.
pub fn still_quiet_on_hold(again: &Seen) -> bool {
    again.task == Some(TaskSeen::OnHold) && again.session == Some(SessionSeen::Idle)
}

/// A user runs the session of a parked worker: its pod stays until no turn ran in it for a while
/// (FR-010).
fn in_use(
    record: &WorkerRecord,
    session: SessionSeen,
    seen: &Seen,
    bounds: &Bounds,
) -> Option<Stepped> {
    let in_turn = session == SessionSeen::InTurn || seen.turn_ended;
    let last = record.active_at.unwrap_or(i64::MIN);
    let quiet = seen.now.saturating_sub(last);
    if record.active_at.is_none() || in_turn && quiet >= bounds.recheck {
        return Some(Stepped::stay(&WorkerRecord {
            active_at: Some(seen.now),
            ..record.clone()
        }));
    }
    if in_turn || quiet < bounds.idle {
        return None;
    }
    Some(match session {
        SessionSeen::Ended => put_aside(record, seen),
        SessionSeen::InTurn | SessionSeen::Idle => Stepped::ask(record, Effect::EndSession),
    })
}

/// What is unsaved in it is read, once, and its pod goes.
fn put_aside(record: &WorkerRecord, seen: &Seen) -> Stepped {
    let unsaved = match &seen.unsaved {
        None => return Stepped::ask(record, Effect::Check),
        // It was away when this look began, and answers: the next look finds it linked.
        Some(UnsavedSeen::Nothing) if seen.linked == Some(false) => return Stepped::stay(record),
        Some(UnsavedSeen::Nothing) => None,
        Some(UnsavedSeen::Left(left) | UnsavedSeen::Unknown(left)) => Some(left.clone()),
    };
    Stepped {
        change: (record.state == WorkerState::Unreachable).then_some(Change::PutAway),
        ..give_back(
            &WorkerRecord {
                state: WorkerState::Running,
                // It worked until now, or until it was seen last.
                active_at: record
                    .active_at
                    .filter(|_| record.by_hand)
                    .or(record.unlinked_since)
                    .or(Some(seen.now)),
                unsaved,
                checked_at: Some(seen.now),
                ..record.clone()
            },
            seen,
        )
    }
}

/// A finished worker with unsaved work whose pod is there: it is given back at once, or, once
/// somebody runs its session, after no turn ran in it for a while (FR-001, FR-010). While that is a
/// person's of a finished task it stays, whatever is saved and however long nothing runs, unless it failed
/// (#3060 FR-035).
pub(super) fn kept(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Stepped {
    if seen.instance == Some(InstanceSeen::Absent) {
        return lost(record);
    }
    let lives = matches!(seen.session, Some(SessionSeen::InTurn | SessionSeen::Idle));
    // Nobody works in a pod that failed.
    let has_failed = matches!(seen.instance, Some(InstanceSeen::Failed(_)));
    match seen.linked {
        None => return Stepped::stay(record),
        Some(false) if seen.by_person && !has_failed => {
            return Stepped::stay(&WorkerRecord {
                unlinked_since: record.unlinked_since.or(Some(seen.now)),
                ..record.clone()
            })
        }
        Some(false) => return kept_offline(record, seen, bounds),
        // One that has just linked lists nothing yet, which tells nothing.
        Some(true) if seen.by_person => {}
        Some(true) if !record.by_hand && seen.session.is_none() => {
            return kept_offline(record, seen, bounds)
        }
        Some(true) if !record.by_hand && !lives => return put_away(record, seen),
        Some(true) => {}
    }
    // The session of one kept before the upgrade may have been started by hand (FR-006).
    let since = record.active_at.filter(|_| record.by_hand);
    let in_turn = seen.session == Some(SessionSeen::InTurn) || seen.turn_ended;
    let active = match since {
        Some(at) if !in_turn || seen.now.saturating_sub(at) < bounds.recheck => at,
        _ => seen.now,
    };
    let record = WorkerRecord {
        by_hand: true,
        active_at: Some(active),
        unlinked_since: None,
        ..record.clone()
    };
    let is_idle = !seen.by_person && !in_turn && seen.now.saturating_sub(active) >= bounds.idle;
    if is_idle {
        return match seen.session {
            Some(SessionSeen::Ended) => put_away(&record, seen),
            Some(SessionSeen::Idle | SessionSeen::InTurn) => {
                Stepped::ask(&record, Effect::EndSession)
            }
            None if seen.unsaved.is_none() => {
                Stepped::new(record, vec![Effect::EndSession, Effect::Check])
            }
            None => put_away(&record, seen),
        };
    }
    checked_in_use(&record, seen, bounds)
}

/// Its session is over: what is unsaved is read once more, and the pod goes.
fn put_away(record: &WorkerRecord, seen: &Seen) -> Stepped {
    match &seen.unsaved {
        None => Stepped::ask(record, Effect::Check),
        Some(UnsavedSeen::Nothing) => released(record, seen),
        // No session ran since the last read, so that one still holds.
        Some(UnsavedSeen::Unknown(_)) if !record.by_hand && record.unsaved.is_some() => {
            give_back(record, seen)
        }
        Some(UnsavedSeen::Left(left) | UnsavedSeen::Unknown(left)) => give_back(
            &WorkerRecord {
                unsaved: Some(left.clone()),
                checked_at: Some(seen.now),
                ..record.clone()
            },
            seen,
        ),
    }
}

/// Its daemon is away: it may be back in a moment, and else what was read last is what is known.
fn kept_offline(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Stepped {
    let starts_over = seen.first_look;
    let since = record.unlinked_since.filter(|_| !starts_over);
    let since = since.unwrap_or(seen.now);
    let waits = if record.by_hand {
        bounds.relink
    } else {
        bounds.unread
    };
    let record = WorkerRecord {
        unlinked_since: Some(since),
        ..record.clone()
    };
    if seen.now.saturating_sub(since) < waits {
        return Stepped::stay(&record);
    }
    if record.unsaved.is_some() {
        return give_back(&record, seen);
    }
    // A daemon that does not answer has nothing "nothing" could be read of.
    match &seen.unsaved {
        Some(UnsavedSeen::Left(_) | UnsavedSeen::Unknown(_)) => put_away(&record, seen),
        Some(UnsavedSeen::Nothing) => Stepped::stay(&record),
        None => Stepped::ask(&record, Effect::Check),
    }
}

/// The pod of a finished worker whose session somebody runs is checked again and again, and goes
/// for good once all is saved (#2915 FR-019).
fn checked_in_use(record: &WorkerRecord, seen: &Seen, bounds: &Bounds) -> Stepped {
    match &seen.unsaved {
        Some(UnsavedSeen::Left(left) | UnsavedSeen::Unknown(left)) => {
            return Stepped::stay(&WorkerRecord {
                unsaved: Some(left.clone()),
                checked_at: Some(seen.now),
                ..record.clone()
            })
        }
        Some(UnsavedSeen::Nothing) => {
            let saved = WorkerRecord {
                unsaved: None,
                checked_at: Some(seen.now),
                ..record.clone()
            };
            return match seen.session {
                _ if seen.by_person => Stepped::stay(&saved),
                Some(SessionSeen::Ended) => released(&saved, seen),
                Some(SessionSeen::Idle) => Stepped::ask(&saved, Effect::EndSession),
                Some(SessionSeen::InTurn) | None => Stepped::stay(&saved),
            };
        }
        None => {}
    }
    // The last check found nothing, but the session still lived: the one that counts comes now.
    let last_was_empty = record.checked_at.is_some() && record.unsaved.is_none();
    let due = record
        .checked_at
        .is_none_or(|at| seen.now.saturating_sub(at) >= bounds.recheck);
    if due || seen.turn_ended || (last_was_empty && seen.session == Some(SessionSeen::Ended)) {
        Stepped::ask(record, Effect::Check)
    } else {
        Stepped::stay(record)
    }
}
