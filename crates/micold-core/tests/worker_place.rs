//! #2968 T003, T017, T035: a finished worker gives its pod back, stays without one, and comes back on its
//! files (data-model.md *Transitions of `pod`*, FR-001 to FR-003, FR-008 to FR-011).

use micold_core::coordination::worker_place::{still_quiet_on_hold, PodAt};
use micold_core::coordination::worker_pod::{
    step, Accepted, Bounds, Change, CloneSeen, Effect, Ended, Failure, InstanceSeen, Over, Seen,
    SessionSeen, StartStep, Stepped, TaskSeen, UnsavedSeen, WorkerCause, WorkerRecord, WorkerState,
};
use micold_core::coordination::worker_resize::Resize;

const T0: i64 = 100_000;

fn row(state: WorkerState, pod: PodAt) -> WorkerRecord {
    let is_over = !matches!(state, WorkerState::Running | WorkerState::Unreachable);
    WorkerRecord {
        state,
        pod,
        step: None,
        instance: Some("i1".into()),
        briefed: true,
        on_node: pod == PodAt::Present,
        running_since: Some(T0 - 900),
        over: is_over.then_some(Over::Closed),
        over_at: is_over.then_some(T0),
        unsaved: Some("old".into()),
        checked_at: Some(T0),
        ..WorkerRecord::accepted(
            Accepted {
                unit: "u1".into(),
                coordinator: "c1".into(),
                project: "p".into(),
                branch: "feat/x".into(),
                worktree: "x".into(),
                task: Some("t1".into()),
                start_id: "s1".into(),
                has_prompt: true,
                session: Default::default(),
            },
            T0 - 1_000,
        )
    }
}

fn wanted(pod: PodAt) -> WorkerRecord {
    WorkerRecord {
        wanted_since: Some(T0),
        by_hand: true,
        ..row(WorkerState::Kept, pod)
    }
}

fn seen(at: i64) -> Seen {
    Seen::nothing(T0 + at, "i-next")
}

/// Its daemon is linked and shows `session`.
fn linked(at: i64, session: Option<SessionSeen>) -> Seen {
    Seen {
        instance: Some(InstanceSeen::Running),
        linked: Some(true),
        session,
        ..seen(at)
    }
}

fn offline(at: i64) -> Seen {
    Seen {
        instance: Some(InstanceSeen::Running),
        linked: Some(false),
        ..seen(at)
    }
}

fn failed(at: i64, failure: Failure) -> Seen {
    Seen {
        instance: Some(InstanceSeen::Failed(failure)),
        ..seen(at)
    }
}

fn counted(at: i64) -> Seen {
    failed(at, Failure::Counted(WorkerCause::NotOnline, None))
}

fn run(record: &WorkerRecord, seen: &Seen) -> Stepped {
    step(record, seen, &Bounds::default())
}

const ENDED: Option<SessionSeen> = Some(SessionSeen::Ended);

#[test]
fn a_kept_worker_is_read_once_more_and_gives_its_pod_back() {
    let resized = WorkerRecord {
        resize: Resize::Starting,
        resize_memory: Some("8Gi".into()),
        ..row(WorkerState::Kept, PodAt::Present)
    };
    let asked = run(&resized, &linked(1, ENDED));
    assert_eq!(asked.effects, [Effect::Check]);
    let left = Seen {
        unsaved: Some(UnsavedSeen::Left("new".into())),
        ..linked(2, ENDED)
    };
    let given = run(&resized, &left);
    assert_eq!(given.record.pod, PodAt::Suspending);
    assert_eq!(given.record.state, WorkerState::Kept);
    assert_eq!(given.record.unsaved.as_deref(), Some("new"));
    assert_eq!(given.record.checked_at, Some(T0 + 2));
    let resize = (given.record.resize, &given.record.resize_memory);
    assert_eq!(
        resize,
        (Resize::None, &None),
        "the next pod has what is in force"
    );
    assert_eq!(given.effects, [Effect::GiveBack]);
    assert_eq!(
        given.change, None,
        "its coordinator was told when it was kept"
    );
    // What cannot be read now was read when its session had ended.
    let unread = Seen {
        unsaved: Some(UnsavedSeen::Unknown("why".into())),
        ..linked(2, ENDED)
    };
    let given = run(&resized, &unread).record;
    assert_eq!(
        (given.pod, given.unsaved.as_deref()),
        (PodAt::Suspending, Some("old"))
    );
    let nothing = Seen {
        unsaved: Some(UnsavedSeen::Nothing),
        ..linked(2, ENDED)
    };
    let released = run(&resized, &nothing);
    assert_eq!(released.record.state, WorkerState::Releasing);
    assert_eq!(released.effects, [Effect::Remove("i1".into())]);
}

/// FR-006: also after a restart, on which every daemon links anew and lists nothing at first.
#[test]
fn a_kept_worker_whose_daemon_is_away_or_silent_goes_after_a_minute_with_what_was_read_last() {
    let kept = row(WorkerState::Kept, PodAt::Present);
    for away in [offline as fn(i64) -> Seen, |at| linked(at, None)] {
        let first = run(&kept, &away(0));
        assert_eq!(first.record.pod, PodAt::Present);
        assert_eq!(run(&first.record, &away(59)).record.pod, PodAt::Present);
        let given = run(&first.record, &away(60));
        assert_eq!(given.record.pod, PodAt::Suspending);
        assert_eq!(given.record.unsaved.as_deref(), Some("old"));
    }
    // Without anything read the files are kept as unknown.
    let unread = WorkerRecord {
        unsaved: None,
        unlinked_since: Some(T0),
        ..kept
    };
    assert_eq!(run(&unread, &offline(60)).effects, [Effect::Check]);
    // A daemon that answers again meanwhile is looked at anew: its files are not removed on that.
    let nothing = Seen {
        unsaved: Some(UnsavedSeen::Nothing),
        ..offline(60)
    };
    let stays = run(&unread, &nothing);
    assert_eq!((stays.record, stays.effects), (unread.clone(), vec![]));
    let why = Seen {
        unsaved: Some(UnsavedSeen::Unknown("offline".into())),
        ..offline(60)
    };
    let given = run(&unread, &why).record;
    assert_eq!(
        (given.pod, given.unsaved.as_deref()),
        (PodAt::Suspending, Some("offline"))
    );
}

#[test]
fn a_pod_is_away_only_once_none_of_it_is_left() {
    let going = WorkerRecord {
        on_node: true,
        unlinked_since: Some(T0),
        ..wanted(PodAt::Suspending)
    };
    for away in [None, Some(false)] {
        let asked = run(
            &going,
            &Seen {
                away,
                ..offline(5_000)
            },
        );
        assert_eq!(
            (asked.record, asked.effects),
            (going.clone(), vec![Effect::GiveBack])
        );
    }
    let gone = run(
        &going,
        &Seen {
            away: Some(true),
            ..seen(9)
        },
    );
    assert_eq!(gone.record.pod, PodAt::Away);
    assert_eq!(gone.record.away_since, Some(T0 + 9));
    assert!(!gone.record.on_node);
    assert_eq!(
        gone.record.wanted_since,
        Some(T0),
        "a wish that came meanwhile stays"
    );
    assert_eq!(gone.effects, []);
}

/// No rule for a daemon that is not linked runs while there is no pod.
#[test]
fn a_worker_without_a_pod_is_never_unreachable_but_lost_with_its_instance() {
    for pod in [PodAt::Suspending, PodAt::Away, PodAt::Resuming] {
        for state in [WorkerState::Running, WorkerState::Kept] {
            let away = row(state, pod);
            let stepped = run(&away, &offline(50_000));
            assert_eq!(
                (stepped.record.state, stepped.change),
                (state, None),
                "{pod:?}"
            );
            let gone = Seen {
                instance: Some(InstanceSeen::Absent),
                ..seen(1)
            };
            let lost = run(&away, &gone);
            assert_eq!(lost.record.state, WorkerState::Releasing);
            assert_eq!(lost.record.cause.as_deref(), Some(WorkerCause::Lost.key()));
            let told = (state == WorkerState::Running).then_some(Change::Lost);
            assert_eq!(lost.change, told, "{state:?}");
        }
    }
}

#[test]
fn a_wanted_worker_takes_its_place_and_is_back_once_its_session_runs() {
    let idle = row(WorkerState::Kept, PodAt::Away);
    assert_eq!(run(&idle, &seen(1)).effects, []);
    let wish = idle.wanted_by_hand(T0 + 1);
    assert_eq!((wish.wanted_since, wish.by_hand), (Some(T0 + 1), true));
    assert_eq!(
        wish.wanted_by_hand(T0 + 9).wanted_since,
        Some(T0 + 1),
        "two users, one wish"
    );
    assert_eq!(run(&wish, &seen(2)).effects, [Effect::TakePlace]);

    let back = wish.admitted(T0 + 3);
    assert_eq!(back.pod, PodAt::Resuming);
    // The instance is still as the giving back left it: that is no failure.
    let asked = run(&back, &counted(3));
    assert_eq!(
        (asked.record.attempts, asked.effects),
        (0, vec![Effect::BringBack])
    );
    let starts = |instance| Seen {
        instance: Some(instance),
        ..seen(4)
    };
    let back = run(&back, &starts(InstanceSeen::Starting)).record;
    assert_eq!(back.step, Some(StartStep::Pod));
    let no_node = InstanceSeen::Waiting(WorkerCause::NoNode, None);
    let waits = run(&back, &starts(no_node)).record;
    assert_eq!(waits.cause.as_deref(), Some(WorkerCause::NoNode.key()));
    let placed = run(&waits, &starts(InstanceSeen::Placed)).record;
    assert_eq!((placed.on_node, &placed.cause), (true, &None));

    let up = run(&placed, &linked(20, ENDED));
    assert_eq!(up.effects, [Effect::RestartSession]);
    assert_eq!(
        up.record.pod,
        PodAt::Resuming,
        "not over before its session runs"
    );
    // Also while the board has no work for it: a user asked for its session.
    let at_rest = Seen {
        at_rest: true,
        ..linked(20, ENDED)
    };
    let rests = run(&placed, &at_rest);
    assert_eq!(rests.effects, [Effect::RestartSession]);
    assert_eq!(rests.record.pod, PodAt::Resuming);
    let here = run(&up.record, &linked(30, Some(SessionSeen::InTurn))).record;
    assert_eq!(here.pod, PodAt::Present);
    assert_eq!(
        (here.wanted_since, here.by_hand, here.attempts),
        (None, true, 0)
    );
    assert_eq!(here.active_at, Some(T0 + 30));
    assert_eq!(here.away_since, None);
    let read = (here.unsaved.as_deref(), here.checked_at);
    assert_eq!(read, (Some("old"), Some(T0)), "it is over, and still shown");
}

#[test]
fn three_failed_come_backs_give_up_and_keep_the_files() {
    let mut row = WorkerRecord {
        step: Some(StartStep::Pod),
        ..wanted(PodAt::Resuming)
    };
    for attempt in 1..=2 {
        let again = run(&row, &counted(attempt));
        assert_eq!(again.record.attempts, u32::try_from(attempt).unwrap());
        assert_eq!(again.record.pod, PodAt::Resuming);
        assert_eq!(again.effects, [Effect::BringBack]);
        // Seen again before it was started: one failure is counted once.
        let same = run(&again.record, &counted(attempt));
        assert_eq!(
            (&same.record, same.effects),
            (&again.record, vec![Effect::BringBack])
        );
        row = WorkerRecord {
            step: Some(StartStep::Pod),
            ..again.record
        };
    }
    let up = run(&row, &counted(3));
    assert_eq!((up.record.pod, up.record.attempts), (PodAt::Suspending, 3));
    assert_eq!((up.record.wanted_since, up.record.by_hand), (None, false));
    assert_eq!(
        up.record.cause.as_deref(),
        Some(WorkerCause::NotOnline.key())
    );
    assert_eq!(up.effects, [Effect::GiveBack]);
    let gone = run(
        &up.record,
        &Seen {
            away: Some(true),
            ..seen(9)
        },
    )
    .record;
    assert_eq!((gone.state, gone.attempts), (WorkerState::Kept, 3));
    assert_eq!(
        run(&gone, &seen(99)).effects,
        [],
        "nothing until somebody starts it"
    );
    let again = gone.wanted_by_hand(T0 + 100);
    assert_eq!((again.attempts, &again.cause), (0, &None));
}

#[test]
fn what_is_not_a_failed_attempt_of_a_come_back_is_not_counted() {
    let back = WorkerRecord {
        step: Some(StartStep::Pod),
        attempts: 2,
        ..wanted(PodAt::Resuming)
    };
    for failure in [Failure::ListenerNotRunning, Failure::Interrupted] {
        let again = run(&back, &failed(1, failure));
        assert_eq!(
            (again.record.attempts, again.effects),
            (2, vec![Effect::BringBack])
        );
    }
    let full = failed(
        1,
        Failure::NoRoom(WorkerCause::NoNode, Some("0/3 nodes".into())),
    );
    let waits = run(&back, &full);
    assert_eq!(waits.record.pod, PodAt::Suspending);
    assert_eq!(waits.record.attempts, 2);
    assert_eq!(
        (waits.record.wanted_since, waits.record.by_hand),
        (Some(T0), true)
    );
    assert_eq!(
        waits.record.cause.as_deref(),
        Some(WorkerCause::NoNode.key())
    );
    assert_eq!(waits.change, Some(Change::NoRoomToComeBack));
}

/// A daemon of a version that is not supported runs: a start of it is refused, so it is stopped first.
#[test]
fn a_come_back_in_an_unsupported_version_is_stopped_and_counted() {
    let why = || Some("its version".to_owned());
    let unsupported = |at| failed(at, Failure::Unsupported(why()));
    let mut back = WorkerRecord {
        step: Some(StartStep::Pod),
        ..wanted(PodAt::Resuming)
    };
    for attempt in 1..=2 {
        let again = run(&back, &unsupported(attempt));
        assert_eq!(again.record.attempts, u32::try_from(attempt).unwrap());
        assert_eq!(again.record.cause_detail, why());
        assert_eq!(again.effects, [Effect::GiveBack]);
        // It is not stopped yet: asked again, and counted once.
        let same = run(&again.record, &unsupported(attempt));
        assert_eq!(
            (&same.record, same.effects),
            (&again.record, vec![Effect::GiveBack])
        );
        // Then it is, and starts again.
        let stopped = failed(attempt, Failure::Counted(WorkerCause::Failed, None));
        let starts = run(&same.record, &stopped);
        assert_eq!(starts.effects, [Effect::BringBack]);
        back = WorkerRecord {
            step: Some(StartStep::Pod),
            ..starts.record
        };
    }
    let up = run(&back, &unsupported(3));
    assert_eq!((up.record.pod, up.record.attempts), (PodAt::Suspending, 3));
    assert_eq!(up.record.wanted_since, None);
    assert_eq!(up.effects, [Effect::GiveBack]);
}

/// One that ran and lost its link before it was over, or whose session does not start.
#[test]
fn a_come_back_that_hangs_is_a_failed_attempt_and_is_stopped_first() {
    let back = WorkerRecord {
        step: Some(StartStep::Pod),
        ..wanted(PodAt::Resuming)
    };
    let away = run(&back, &offline(0)).record;
    assert_eq!(run(&away, &offline(179)).record.attempts, 0);
    let given_up = run(&away, &offline(180));
    assert_eq!(given_up.record.attempts, 1);
    assert_eq!(given_up.effects, [Effect::GiveBack]);
    let up = run(&back, &linked(0, ENDED)).record;
    let given_up = run(&up, &linked(600, ENDED));
    assert_eq!(given_up.record.attempts, 1);
    assert_eq!(
        given_up.record.cause.as_deref(),
        Some(WorkerCause::Failed.key())
    );
}

#[test]
fn a_unit_that_ends_or_a_wish_that_goes_during_the_come_back_gives_the_pod_back() {
    let ended = WorkerRecord {
        state: WorkerState::Checking,
        ..wanted(PodAt::Resuming)
    };
    let unwanted = WorkerRecord {
        wanted_since: None,
        ..wanted(PodAt::Resuming)
    };
    for row in [ended, unwanted] {
        let given = run(&row, &linked(1, Some(SessionSeen::Idle))).record;
        assert_eq!(given.pod, PodAt::Suspending);
        assert_eq!((given.wanted_since, given.by_hand), (None, false));
    }
    let open = row(WorkerState::Running, PodAt::Resuming);
    let closed = run(
        &open,
        &Seen {
            unit_closed: true,
            ..seen(2)
        },
    )
    .record;
    assert_eq!(
        (closed.state, closed.over),
        (WorkerState::Checking, Some(Over::Closed))
    );
}

/// FR-011: what was read last decides about a worker that ends without a pod.
#[test]
fn a_close_without_a_pod_goes_by_what_was_read_last() {
    let left = row(WorkerState::Checking, PodAt::Away);
    let kept = run(&left, &seen(1));
    assert_eq!(
        (kept.record.state, kept.change),
        (WorkerState::Kept, Some(Change::Kept))
    );
    assert_eq!(kept.effects, []);
    let clean = WorkerRecord {
        unsaved: None,
        ..left.clone()
    };
    let released = run(&clean, &seen(1));
    assert_eq!(released.record.state, WorkerState::Releasing);
    assert_eq!(released.effects, [Effect::Remove("i1".into())]);
    let never_read = WorkerRecord {
        checked_at: None,
        ..clean
    };
    assert_eq!(run(&never_read, &seen(1)).record.state, WorkerState::Kept);
}

#[test]
fn a_discard_wins_wherever_the_pod_is() {
    for pod in [PodAt::Suspending, PodAt::Away, PodAt::Resuming] {
        let by = "jo".to_owned();
        let gone = wanted(pod).ended(Ended::Discarded { by }, T0).unwrap();
        assert_eq!(gone.state, WorkerState::Releasing);
        let removed = run(&gone, &linked(1, Some(SessionSeen::InTurn)));
        assert_eq!(removed.effects, [Effect::Remove("i1".into())], "{pod:?}");
        // The removal is seen as gone and revoked, as any other.
        let absent = Seen {
            instance: Some(InstanceSeen::Absent),
            revoked: true,
            ..seen(2)
        };
        assert_eq!(run(&gone, &absent).change, Some(Change::Released));
    }
}

/// FR-010: a session that a user started keeps its pod until no turn ran in it for ten minutes.
#[test]
fn a_started_session_keeps_its_pod_for_ten_idle_minutes() {
    let here = WorkerRecord {
        by_hand: true,
        active_at: Some(T0),
        ..row(WorkerState::Kept, PodAt::Present)
    };
    let idle = |at| linked(at, Some(SessionSeen::Idle));
    assert_eq!(run(&here, &idle(599)).record.pod, PodAt::Present);
    assert_eq!(run(&here, &idle(600)).effects, [Effect::EndSession]);
    let turn = run(&here, &linked(590, Some(SessionSeen::InTurn))).record;
    assert_eq!(turn.active_at, Some(T0 + 590));
    let ended = Seen {
        turn_ended: true,
        ..idle(1_000)
    };
    let turn = run(&turn, &ended).record;
    assert_eq!(turn.active_at, Some(T0 + 1_000));
    assert_eq!(run(&turn, &idle(1_599)).record.pod, PodAt::Present);

    assert_eq!(run(&here, &linked(601, ENDED)).effects, [Effect::Check]);
    let left = Seen {
        unsaved: Some(UnsavedSeen::Unknown("why".into())),
        ..linked(602, ENDED)
    };
    let given = run(&here, &left);
    assert_eq!((given.record.pod, given.change), (PodAt::Suspending, None));
    assert_eq!(
        given.record.unsaved.as_deref(),
        Some("why"),
        "work was done since the last read"
    );
    assert!(!given.record.by_hand);
}

/// The session of a pod kept before the upgrade may run already: it is not cut off.
#[test]
fn a_kept_worker_with_a_live_session_counts_as_started_by_hand() {
    let old = row(WorkerState::Kept, PodAt::Present);
    let now = run(&old, &linked(5_000, Some(SessionSeen::InTurn))).record;
    assert_eq!((now.pod, now.by_hand), (PodAt::Present, true));
    assert_eq!(now.active_at, Some(T0 + 5_000));
}

#[test]
fn work_that_cannot_be_read_is_asked_for_again_for_a_minute() {
    let over = WorkerRecord {
        unsaved: None,
        checked_at: None,
        ..row(WorkerState::Checking, PodAt::Present)
    };
    let unread = |seen: Seen| Seen {
        unsaved: Some(UnsavedSeen::Unknown("why".into())),
        ..seen
    };
    for away in [offline as fn(i64) -> Seen, |at| linked(at, ENDED)] {
        assert_eq!(run(&over, &away(5)).effects, [Effect::Check]);
        let first = run(&over, &unread(away(5)));
        assert_eq!(
            (first.record.state, first.change),
            (WorkerState::Checking, None)
        );
        assert_eq!(run(&first.record, &away(20)).effects, [Effect::Check]);
        let still = run(&first.record, &unread(away(64)));
        assert_eq!(still.record, first.record, "the minute began at the first");
        let kept = run(&first.record, &unread(away(65)));
        assert_eq!(
            (kept.record.state, kept.change),
            (WorkerState::Kept, Some(Change::Kept))
        );
        assert_eq!(kept.record.checked_at, Some(T0 + 65));
    }
    let read = Seen {
        unsaved: Some(UnsavedSeen::Nothing),
        ..linked(30, ENDED)
    };
    let first = run(&over, &unread(linked(5, ENDED))).record;
    assert_eq!(run(&first, &read).record.state, WorkerState::Releasing);
    // One that was away when the look began may answer in it: the next look goes by that.
    // Its session may still live then, and would keep the pod as one that a user started.
    for found in [UnsavedSeen::Nothing, UnsavedSeen::Left("[1]".into())] {
        let read = Seen {
            unsaved: Some(found),
            ..offline(30)
        };
        let back = run(&first, &read);
        assert_eq!((&back.record, back.effects), (&first, vec![]));
        let linked = run(&back.record, &linked(31, Some(SessionSeen::Idle)));
        assert_eq!(linked.effects, [Effect::EndSession]);
    }
}

#[test]
fn a_session_that_cannot_be_told_is_ended_and_checked_after_ten_minutes() {
    let over = row(WorkerState::Checking, PodAt::Present);
    assert_eq!(run(&over, &linked(599, None)).effects, []);
    let asked = run(&over, &linked(600, None)).effects;
    assert_eq!(asked, [Effect::EndSession, Effect::Check]);
    let left = Seen {
        unsaved: Some(UnsavedSeen::Left("x".into())),
        ..linked(600, None)
    };
    assert_eq!(run(&over, &left).record.state, WorkerState::Kept);
}

#[test]
fn what_a_worker_received_is_stored_with_its_clone() {
    let start = WorkerRecord {
        state: WorkerState::Starting,
        step: Some(StartStep::Clone),
        over: None,
        ..row(WorkerState::Running, PodAt::Present)
    };
    let cloned = Seen {
        clone: Some(CloneSeen::Listed),
        received: Some(vec!["a".into()]),
        ..linked(1, None)
    };
    assert_eq!(
        run(&start, &cloned).record.received,
        Some(vec!["a".to_owned()])
    );
}

/// #3080 starts a session that a larger pod left down. A pod that was given back on purpose is no such
/// pod: only a wish brings the session back, and what was said of the old one is over with it.
#[test]
fn a_pod_given_back_starts_no_session_by_itself() {
    let not_resumed = WorkerRecord {
        cause: Some(WorkerCause::NotResumed.key().into()),
        resize: Resize::Starting,
        online_at: Some(T0),
        ..row(WorkerState::Kept, PodAt::Present)
    };
    let left = Seen {
        unsaved: Some(UnsavedSeen::Left("new".into())),
        ..linked(200, ENDED)
    };
    let given = run(&not_resumed, &left);
    assert_eq!(given.effects, [Effect::GiveBack]);
    assert_eq!(given.record.cause, None);

    for pod in [PodAt::Suspending, PodAt::Away, PodAt::Resuming] {
        for away in [None, Some(false), Some(true)] {
            let look = Seen {
                away,
                ..linked(200, ENDED)
            };
            let next = run(&row(WorkerState::Kept, pod), &look);
            let starts = |e: &Effect| matches!(e, Effect::ResumeSession | Effect::RestartSession);
            assert!(!next.effects.iter().any(starts), "{pod:?} {away:?}");
            assert_eq!(next.change, None, "{pod:?} {away:?}");
        }
    }
}

/// #3060 FR-035: the pod in which a person runs the session of a finished task.
fn by_person(at: i64, session: Option<SessionSeen>) -> Seen {
    Seen {
        unit_closed: true,
        by_person: true,
        ..linked(at, session)
    }
}

const LIVE: [SessionSeen; 2] = [SessionSeen::InTurn, SessionSeen::Idle];

/// US6.9: it stays however long its session rests, also with nothing unsaved, and goes once the person
/// has ended the session.
#[test]
fn a_kept_pod_stays_while_a_person_runs_its_session() {
    for by_hand in [true, false] {
        for session in LIVE {
            let mut worker = WorkerRecord {
                by_hand,
                active_at: by_hand.then_some(T0),
                ..row(WorkerState::Kept, PodAt::Present)
            };
            for (at, unsaved) in [
                (601, UnsavedSeen::Left("new".into())),
                (7_200, UnsavedSeen::Nothing),
                (72_000, UnsavedSeen::Nothing),
            ] {
                let asked = run(&worker, &by_person(at, Some(session)));
                assert_eq!(asked.effects, [Effect::Check], "{at}");
                let read = Seen {
                    unsaved: Some(unsaved),
                    ..by_person(at, Some(session))
                };
                let stepped = run(&asked.record, &read);
                assert_eq!((stepped.effects, stepped.change), (vec![], None), "{at}");
                worker = stepped.record;
                assert_eq!(
                    (worker.state, worker.pod),
                    (WorkerState::Kept, PodAt::Present)
                );
            }
            // The person ended it: the last check counts, and the pod goes.
            let asked = run(&worker, &linked(72_100, ENDED));
            assert_eq!(asked.effects, [Effect::Check]);
            let read = Seen {
                unsaved: Some(UnsavedSeen::Nothing),
                ..linked(72_100, ENDED)
            };
            let gone = run(&asked.record, &read).record;
            assert_eq!(gone.state, WorkerState::Releasing);
        }
    }
}

/// A session that is only just being started, or a daemon that does not answer, ends nothing.
#[test]
fn a_persons_start_and_a_pod_out_of_reach_keep_the_pod() {
    for by_hand in [true, false] {
        let worker = WorkerRecord {
            by_hand,
            ..row(WorkerState::Kept, PodAt::Present)
        };
        for unsaved in [None, Some(UnsavedSeen::Nothing)] {
            for seen in [
                by_person(1, ENDED),
                by_person(1, None),
                by_person(5_000, ENDED),
                Seen {
                    by_person: true,
                    ..offline(5_000)
                },
            ] {
                let seen = Seen {
                    unsaved: unsaved.clone(),
                    ..seen
                };
                let mut worker = worker.clone();
                worker.unlinked_since = (seen.linked == Some(false)).then_some(T0);
                let stepped = run(&worker, &seen);
                let at = (stepped.record.state, stepped.record.pod);
                assert_eq!(at, (WorkerState::Kept, PodAt::Present), "{seen:?}");
                let ends = stepped.effects.contains(&Effect::EndSession);
                assert!(!ends, "{seen:?}");
            }
        }
    }
}

/// Nobody works in a pod that failed: it is given back after the time in which its daemon may come back, and
/// what was read last is what is known. The person starts it again on the files.
#[test]
fn a_persons_pod_that_failed_is_given_back() {
    let look = |at, unsaved| Seen {
        unsaved,
        linked: Some(false),
        by_person: true,
        ..counted(at)
    };
    for unsaved in [Some("old"), None] {
        let worker = WorkerRecord {
            by_hand: true,
            unlinked_since: Some(T0),
            unsaved: unsaved.map(str::to_owned),
            ..row(WorkerState::Kept, PodAt::Present)
        };
        let waits = run(&worker, &look(100, None));
        assert_eq!((waits.record.pod, waits.effects), (PodAt::Present, vec![]));
        let mut gone = run(&worker, &look(181, None));
        if unsaved.is_none() {
            assert_eq!(gone.effects, [Effect::Check]);
            let unknown = Some(UnsavedSeen::Unknown("it does not answer".into()));
            gone = run(&gone.record, &look(181, unknown));
        }
        assert_eq!(gone.record.pod, PodAt::Suspending, "{unsaved:?}");
        assert_eq!(gone.effects, [Effect::GiveBack], "{unsaved:?}");
        assert_eq!(gone.record.state, WorkerState::Kept);
        assert!(gone.record.unsaved.is_some());
    }
}

/// US6.8: the unit is closed with its hand-off while a person has its session. The session is not ended;
/// its pod is kept, with nothing said unless something is unsaved.
#[test]
fn a_worker_that_is_over_while_a_person_runs_its_session_is_kept() {
    let told = Some(Change::Kept);
    for session in LIVE {
        for (unsaved, left, change) in [
            (UnsavedSeen::Nothing, None, None),
            (UnsavedSeen::Left("new".into()), Some("new"), told),
        ] {
            let running = row(WorkerState::Running, PodAt::Present);
            let mut checking = run(&running, &by_person(1, Some(session))).record;
            assert_eq!(checking.state, WorkerState::Checking);
            // Longer than a last turn may go on.
            let asked = run(&checking, &by_person(700, Some(session)));
            assert_eq!(asked.effects, [Effect::Check]);
            checking = asked.record;
            let read = Seen {
                unsaved: Some(unsaved),
                ..by_person(700, Some(session))
            };
            let kept = run(&checking, &read);
            assert_eq!(kept.record.state, WorkerState::Kept);
            assert_eq!(
                (kept.record.by_hand, kept.record.pod),
                (true, PodAt::Present)
            );
            assert_eq!(kept.record.unsaved.as_deref(), left);
            assert_eq!(kept.change, change);
        }
    }
    // One that is only just being started is waited for.
    let checking = WorkerRecord {
        state: WorkerState::Checking,
        ..row(WorkerState::Running, PodAt::Present)
    };
    for session in [ENDED, None] {
        let read = Seen {
            unsaved: Some(UnsavedSeen::Nothing),
            ..by_person(700, session)
        };
        let stepped = run(&checking, &read);
        assert_eq!(stepped.record.state, WorkerState::Checking);
        assert!(!stepped.effects.contains(&Effect::EndSession));
    }
    // A deleted worktree takes the session with it.
    let deleted = WorkerRecord {
        over: Some(Over::Deleted),
        ..checking
    };
    let ended = run(&deleted, &by_person(700, Some(SessionSeen::Idle)));
    assert_eq!(ended.effects, [Effect::EndSession]);
}

/// A worker whose unit is not over, in a pod.
fn at_work() -> WorkerRecord {
    WorkerRecord {
        unsaved: None,
        checked_at: None,
        ..row(WorkerState::Running, PodAt::Present)
    }
}

fn asked_of(task: TaskSeen, seen: Seen) -> Seen {
    Seen {
        task: Some(task),
        ..seen
    }
}

/// What it does once its work was read as `unsaved`.
fn read(record: &WorkerRecord, seen: &Seen, unsaved: UnsavedSeen) -> Stepped {
    let asks = run(record, seen);
    assert_eq!(asks.effects, [Effect::Check], "{asks:?}");
    let seen = Seen {
        unsaved: Some(unsaved),
        ..seen.clone()
    };
    run(&asks.record, &seen)
}

/// FR-004: the pod of a held worker goes once its session ended, that of a parked one once no turn runs
/// in it, with what is unsaved read once.
#[test]
fn a_held_and_a_parked_worker_give_their_pod_back_once_no_turn_runs() {
    let left = || UnsavedSeen::Left("draft".into());
    let ends = [
        (TaskSeen::OnHold, SessionSeen::Ended),
        (TaskSeen::Parked, SessionSeen::Ended),
        (TaskSeen::Parked, SessionSeen::Idle),
    ];
    for (task, session) in ends {
        let seen = asked_of(task, linked(5, Some(session)));
        let gone = read(&at_work(), &seen, left());
        assert_eq!(gone.record.pod, PodAt::Suspending, "{task:?}");
        assert_eq!(gone.record.state, WorkerState::Running);
        assert_eq!(gone.record.unsaved.as_deref(), Some("draft"));
        assert_eq!(gone.record.checked_at, Some(T0 + 5));
        assert_eq!(
            (gone.change, &gone.effects[..]),
            (None, &[Effect::GiveBack][..])
        );
        let clean = read(&at_work(), &seen, UnsavedSeen::Nothing).record;
        assert_eq!((clean.pod, clean.unsaved), (PodAt::Suspending, None));
        let unread = read(&at_work(), &seen, UnsavedSeen::Unknown("why".into()));
        assert_eq!(unread.record.unsaved.as_deref(), Some("why"), "once");
        assert_eq!(unread.record.pod, PodAt::Suspending);
    }
    let still = [
        (TaskSeen::OnHold, SessionSeen::InTurn),
        (TaskSeen::Parked, SessionSeen::InTurn),
        (TaskSeen::Wants, SessionSeen::Ended),
        (TaskSeen::Other, SessionSeen::Idle),
        (TaskSeen::Other, SessionSeen::Ended),
    ];
    for (task, session) in still {
        let stays = run(&at_work(), &asked_of(task, linked(5, Some(session))));
        assert_eq!(
            (stays.record, stays.effects),
            (at_work(), vec![]),
            "{task:?}"
        );
    }
}

/// FR-004: the board stops the session of a held worker alone, so any other one that is left idle on its
/// daemon is ended here, and the pod goes then.
#[test]
fn a_session_left_idle_beside_that_of_a_held_worker_is_ended_first() {
    let held = |session| asked_of(TaskSeen::OnHold, linked(5, Some(session)));
    let idle = run(&at_work(), &held(SessionSeen::Idle));
    assert_eq!(
        (idle.record, &idle.effects[..]),
        (at_work(), &[Effect::EndSession][..])
    );
    let gone = read(&at_work(), &held(SessionSeen::Ended), UnsavedSeen::Nothing);
    assert_eq!(gone.record.pod, PodAt::Suspending);
}

/// FR-004: it is not ended when the task was resumed, or a turn began, since the look that asked for it.
#[test]
fn a_session_of_a_worker_that_was_resumed_meanwhile_is_not_ended() {
    let still = |task, session| still_quiet_on_hold(&asked_of(task, linked(5, session)));
    assert!(still(TaskSeen::OnHold, Some(SessionSeen::Idle)));
    for task in [TaskSeen::Wants, TaskSeen::Parked, TaskSeen::Other] {
        assert!(!still(task, Some(SessionSeen::Idle)), "{task:?}");
    }
    for session in [None, Some(SessionSeen::InTurn), Some(SessionSeen::Ended)] {
        assert!(!still(TaskSeen::OnHold, session), "{session:?}");
    }
}

/// FR-004: one that cannot be reached goes after the bound, marks nobody, and clears a mark once.
#[test]
fn a_worker_without_work_that_is_away_goes_after_the_bound() {
    for task in [TaskSeen::OnHold, TaskSeen::Parked] {
        let away = run(&at_work(), &asked_of(task, offline(0))).record;
        assert_eq!(away.unlinked_since, Some(T0));
        let waits = run(&away, &asked_of(task, offline(179)));
        assert!(waits.effects.is_empty() && waits.record.pod == PodAt::Present);
        // A daemon that answers again meanwhile is looked at anew.
        let nothing = read(&away, &asked_of(task, offline(180)), UnsavedSeen::Nothing);
        assert_eq!((nothing.record, nothing.effects), (away.clone(), vec![]));
        let unknown = || UnsavedSeen::Unknown("offline".into());
        let gone = read(&away, &asked_of(task, offline(180)), unknown());
        assert_eq!((gone.record.pod, gone.change), (PodAt::Suspending, None));

        let told = WorkerRecord {
            state: WorkerState::Unreachable,
            cause: Some(WorkerCause::Unreachable.key().into()),
            ..away.clone()
        };
        let gone = read(&told, &asked_of(task, offline(200)), unknown());
        assert_eq!(gone.change, Some(Change::PutAway));
        assert_eq!(gone.record.state, WorkerState::Running);
        assert_eq!(
            (gone.record.cause, gone.record.unlinked_since),
            (None, None)
        );
    }
    // A daemon that is back and cannot tell its session is no longer waited for either.
    let silent = run(&at_work(), &asked_of(TaskSeen::Parked, linked(0, None))).record;
    let gone = read(
        &silent,
        &asked_of(TaskSeen::Parked, linked(180, None)),
        UnsavedSeen::Nothing,
    );
    assert_eq!(gone.record.pod, PodAt::Suspending);
}

/// FR-010: the session that a user started for a parked worker keeps its pod for ten idle minutes, and
/// a hold or a board that wants the worker makes nothing of that.
#[test]
fn a_parked_workers_session_started_by_hand_keeps_its_pod_for_ten_idle_minutes() {
    let by_hand = WorkerRecord {
        by_hand: true,
        active_at: Some(T0),
        ..at_work()
    };
    let parked = |at, session| asked_of(TaskSeen::Parked, linked(at, Some(session)));
    let turn = run(&by_hand, &parked(300, SessionSeen::InTurn)).record;
    assert_eq!(turn.active_at, Some(T0 + 300));
    let idle = run(&turn, &parked(899, SessionSeen::Idle));
    assert_eq!((&idle.record, idle.effects), (&turn, vec![]));
    let over = run(&turn, &parked(900, SessionSeen::Idle));
    assert_eq!(over.effects, [Effect::EndSession]);
    let gone = read(
        &turn,
        &parked(901, SessionSeen::Ended),
        UnsavedSeen::Nothing,
    );
    assert_eq!(
        (gone.record.pod, gone.record.by_hand),
        (PodAt::Suspending, false)
    );
    for task in [TaskSeen::Wants, TaskSeen::OnHold] {
        let taken = run(
            &by_hand,
            &asked_of(task, linked(5, Some(SessionSeen::Ended))),
        );
        assert!(!taken.record.by_hand && taken.record.pod == PodAt::Present);
    }
}

/// The come-back of an open worker: the board's takes no place by itself, a hold ends any, and the third
/// failure is told and clears the wish, while no room keeps it.
#[test]
fn the_come_back_of_an_open_worker_is_the_boards_or_a_users() {
    let away = WorkerRecord {
        wanted_since: Some(T0),
        ..row(WorkerState::Running, PodAt::Away)
    };
    let parked = |seen| asked_of(TaskSeen::Parked, seen);
    assert!(run(&away, &parked(seen(1))).effects.is_empty());
    let by_hand = WorkerRecord {
        by_hand: true,
        ..away.clone()
    };
    assert_eq!(run(&by_hand, &parked(seen(1))).effects, [Effect::TakePlace]);
    let held = run(&by_hand, &asked_of(TaskSeen::OnHold, seen(1))).record;
    assert_eq!((held.wanted_since, held.by_hand), (None, false));

    let back = away.admitted_by_board(T0 + 2);
    assert_eq!((back.pod, back.by_hand), (PodAt::Resuming, false));
    let held = run(&back, &asked_of(TaskSeen::OnHold, seen(3)));
    assert_eq!(held.record.pod, PodAt::Suspending);
    assert_eq!(held.record.wanted_since, None);
    // None is due while it is parked: the board starts the session.
    let up = Seen {
        at_rest: true,
        ..asked_of(TaskSeen::Wants, linked(9, Some(SessionSeen::Ended)))
    };
    let there = run(&back, &up).record;
    assert_eq!((there.pod, there.wanted_since), (PodAt::Present, None));
    let read = (there.unsaved, there.checked_at);
    assert_eq!(read, (None, None), "what was read before says nothing now");

    let no_room = Failure::NoRoom(WorkerCause::NoNode, None);
    let full = run(
        &WorkerRecord {
            step: Some(StartStep::Pod),
            attempts: 2,
            ..back.clone()
        },
        &asked_of(TaskSeen::Wants, failed(5, no_room)),
    );
    assert_eq!(
        (full.record.pod, full.record.attempts),
        (PodAt::Suspending, 2)
    );
    assert_eq!(full.record.wanted_since, Some(T0));

    let last = WorkerRecord {
        step: Some(StartStep::Pod),
        attempts: 2,
        ..back
    };
    let gave_up = run(&last, &asked_of(TaskSeen::Wants, counted(6)));
    assert_eq!(gave_up.change, Some(Change::ComeBackFailed));
    let row = gave_up.record;
    assert!(row.gave_up() && row.wanted_since.is_none() && row.cause.is_some());
    assert!(run(&row, &asked_of(TaskSeen::Other, seen(7)))
        .record
        .gave_up());
    let again = WorkerRecord {
        pod: PodAt::Away,
        ..row
    };
    let again = again.admitted_by_board(T0 + 8);
    assert_eq!((again.attempts, again.cause), (0, None));
}

/// #3060 FR-028: the pod of a finished worker comes back for its hand-off by its driver, for the task holds no slot,
/// and with its session down: the hand-off resumes that, or makes a new one. A person's start waits for it.
#[test]
fn a_pod_comes_back_for_a_hand_off_without_a_slot_and_without_its_session() {
    let hands_off = |seen| asked_of(TaskSeen::HandsOff, seen);
    let away = WorkerRecord {
        by_hand: true,
        ..wanted(PodAt::Away)
    };
    let away = WorkerRecord {
        state: WorkerState::Running,
        over: None,
        ..away
    };
    assert_eq!(run(&away, &hands_off(seen(1))).effects, [Effect::TakePlace]);
    let back = away.admitted(T0 + 2);
    // Whether the board parked it or not.
    for at_rest in [true, false] {
        let up = Seen {
            at_rest,
            ..hands_off(linked(9, ENDED))
        };
        let there = run(&back, &up);
        assert_eq!(
            (there.record.pod, there.record.wanted_since),
            (PodAt::Present, None),
            "at rest: {at_rest}"
        );
        assert_eq!(there.effects, []);
        let theirs = Seen {
            by_person: true,
            ..up
        };
        let waits = run(&back, &theirs);
        assert_eq!(waits.record.pod, PodAt::Resuming);
        assert_eq!(waits.effects, [Effect::RestartSession]);
    }

    for by_hand in [false, true] {
        let worker = WorkerRecord {
            by_hand,
            ..at_work()
        };
        for session in [SessionSeen::Idle, SessionSeen::Ended] {
            let stays = run(&worker, &hands_off(linked(5_000, Some(session))));
            assert_eq!(
                (stays.record.pod, stays.record.state),
                (PodAt::Present, WorkerState::Running)
            );
            assert_eq!((stays.record.by_hand, stays.effects), (false, vec![]));
        }
    }
}

/// #3060 FR-035: whatever the look at its task says, the pod in which a person runs the session stays.
#[test]
fn the_pod_of_a_persons_session_is_not_given_back_for_its_task() {
    for task in [TaskSeen::OnHold, TaskSeen::Parked] {
        for session in [SessionSeen::Idle, SessionSeen::Ended] {
            for by_hand in [false, true] {
                let worker = WorkerRecord {
                    by_hand,
                    active_at: by_hand.then_some(T0),
                    ..at_work()
                };
                let seen = Seen {
                    by_person: true,
                    ..asked_of(task, linked(5_000, Some(session)))
                };
                let stays = run(&worker, &seen);
                assert_eq!((stays.record, stays.effects), (worker, vec![]), "{task:?}");
            }
        }
    }
}

/// #3060 FR-035: the unit ends while a pod is on its way that a person asked for: it comes all the same, also
/// when nothing in it is unsaved. Any other one goes no further.
#[test]
fn a_persons_start_goes_on_when_the_unit_ends_before_the_pod_is_back() {
    for pod in [PodAt::Suspending, PodAt::Away, PodAt::Resuming] {
        for unsaved in [None, Some("draft".to_owned())] {
            let worker = WorkerRecord {
                state: WorkerState::Running,
                over: None,
                over_at: None,
                by_hand: true,
                unsaved: unsaved.clone(),
                checked_at: Some(T0),
                ..wanted(pod)
            };
            let closed = Seen {
                unit_closed: true,
                by_person: true,
                ..seen(5)
            };
            let kept = run(&worker, &closed);
            assert_eq!(kept.record.state, WorkerState::Kept, "{pod:?}");
            assert_eq!((kept.record.pod, kept.record.by_hand), (pod, true));
            assert_eq!(kept.record.over, Some(Over::Closed));
            assert!(kept.record.wanted_since.is_some());
            let told = unsaved.is_some().then_some(Change::Kept);
            assert_eq!((kept.change, &kept.record.unsaved), (told, &unsaved));

            let next = run(&kept.record, &closed);
            assert_eq!(next.record.state, WorkerState::Kept, "{pod:?}");
            assert!(next.record.wanted_since.is_some());
            if pod == PodAt::Away {
                assert_eq!(next.effects, [Effect::TakePlace]);
            }

            let nobodys = Seen {
                by_person: false,
                ..closed
            };
            let over = run(&worker, &nobodys).record;
            assert_eq!(over.state, WorkerState::Checking);
            // They ended it before its pod was there.
            let left = run(&kept.record, &nobodys);
            if pod == PodAt::Away && unsaved.is_none() {
                assert_eq!(left.record.state, WorkerState::Releasing);
            }
        }
    }
}
