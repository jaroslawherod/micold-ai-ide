//! #2996 T060 to T062: whether a held daemon resumes in its pod, and every transition of a worker that
//! gets a pod of another size (FR-028 to FR-030, research R4 and R5).

use micold_core::coordination::last_size::{view, Stage, FLAG_SETTLES_SECS};
use micold_core::coordination::worker_place::PodAt;
use micold_core::coordination::worker_pod::{
    step, Accepted, Bounds, Change, Effect, Ended, InstanceSeen, Seen, SessionSeen, StartStep,
    Stepped, TaskSeen, UnsavedSeen, WorkerCause, WorkerRecord, WorkerState,
};
use micold_core::coordination::worker_resize::{
    answer, restarts_for, Answer, Because, Confirmed, Counted, EndSeen, HeldSeen, HoldSeen, Resize,
    Size, SizesSeen,
};
use micold_core::fleet::daemon_instance::{
    AppliedSettings, DaemonInstanceStatus, EndReason, Phase, Reason, Termination,
};
use micold_core::platform::client_api::messages::LastSizeStage;

const T0: i64 = 1_000;
const SMALL: Size = size(4096, 2000);
const LARGE: Size = size(8192, 2000);

const fn size(memory_mib: u64, cpu_milli: u64) -> Size {
    with_request(memory_mib, memory_mib, cpu_milli)
}

/// A pod whose memory request is another one than its limit (#3110).
const fn with_request(memory_mib: u64, request_mib: u64, cpu_milli: u64) -> Size {
    Size {
        memory_mib,
        request_mib,
        cpu_milli,
        cpu_request_milli: cpu_milli,
    }
}

/// A quota that counts memory limits, or one that does not.
const fn memory_limit(counted: bool) -> Counted {
    Counted {
        memory: counted,
        cpu: false,
    }
}

fn worker() -> WorkerRecord {
    let start = Accepted {
        unit: "u1".into(),
        coordinator: "c1".into(),
        project: "p".into(),
        branch: "feat/x".into(),
        worktree: "x".into(),
        task: Some("t1".into()),
        start_id: "s1".into(),
        has_prompt: false,
        session: Default::default(),
    };
    WorkerRecord {
        state: WorkerState::Running,
        step: None,
        instance: Some("i1".into()),
        running_since: Some(T0),
        ..WorkerRecord::accepted(start, T0)
    }
}

fn at(resize: Resize) -> WorkerRecord {
    WorkerRecord { resize, ..worker() }
}

/// The worker's pod is up and small, a larger value is in force, and its last failure is a kill
/// under what it has.
fn killed(now: i64) -> Seen {
    Seen {
        instance: Some(InstanceSeen::Running),
        linked: Some(true),
        session: Some(SessionSeen::Idle),
        killed_mib: Some(SMALL.memory_mib),
        killed_at: Some(T0),
        sizes: Some(SizesSeen {
            in_force: Some(LARGE),
            applied: Some(SMALL),
            bound: true,
            ..SizesSeen::default()
        }),
        ..Seen::nothing(now, "i-next")
    }
}

fn with(seen: Seen, change: impl FnOnce(&mut SizesSeen)) -> Seen {
    let mut sizes = seen.sizes.unwrap();
    change(&mut sizes);
    Seen {
        sizes: Some(sizes),
        ..seen
    }
}

fn unlinked(seen: Seen) -> Seen {
    Seen {
        linked: Some(false),
        session: None,
        ..seen
    }
}

fn run(record: &WorkerRecord, seen: &Seen) -> Stepped {
    step(record, seen, &Bounds::default())
}

fn held(starts: u64) -> HeldSeen {
    HeldSeen {
        starts: Some(starts),
    }
}

/// Research R5, in its order.
#[test]
fn a_held_daemon_goes_on_only_when_its_pod_is_right_or_the_reason_was_another() {
    let end = |out_of_memory, restarts| {
        Some(EndSeen {
            out_of_memory,
            restarts,
        })
    };
    let sizes = |in_force, end| SizesSeen {
        in_force: Some(in_force),
        applied: Some(SMALL),
        bound: true,
        end,
        ..SizesSeen::default()
    };
    let unknown = Answer::Wait(Because::ReasonUnknown);
    for (sizes, starts, want, why) in [
        (
            sizes(SMALL, end(true, 1)),
            2,
            Answer::Go,
            "1: no larger value",
        ),
        (sizes(SMALL, None), 2, Answer::Go, "1: whatever the reason"),
        (
            sizes(size(2048, 2000), None),
            2,
            Answer::Go,
            "1: a smaller one",
        ),
        (
            sizes(size(4096, 4000), None),
            2,
            Answer::Go,
            "1: only the processor",
        ),
        (
            sizes(LARGE, end(true, 1)),
            2,
            Answer::Restart,
            "2: killed for want of memory",
        ),
        (
            sizes(LARGE, end(false, 1)),
            2,
            Answer::Go,
            "2: another reason, also a good end",
        ),
        (
            sizes(LARGE, end(true, 5)),
            3,
            Answer::Restart,
            "2: more restarts than starts",
        ),
        (
            sizes(LARGE, None),
            2,
            unknown,
            "3: the listener said nothing",
        ),
        (
            sizes(LARGE, end(true, 1)),
            3,
            unknown,
            "3: the end of an earlier restart",
        ),
        (
            sizes(LARGE, end(false, 0)),
            2,
            unknown,
            "3: the count did not rise",
        ),
        (
            sizes(LARGE, None),
            1,
            Answer::Go,
            "it holds only because it was asked to",
        ),
    ] {
        assert_eq!(answer(held(starts), Some(&sizes)), want, "{why}");
    }
    let not_read = Answer::Wait(Because::NotRead);
    assert_eq!(answer(held(2), None), not_read);
    let no_values = SizesSeen {
        in_force: None,
        ..sizes(LARGE, end(false, 1))
    };
    assert_eq!(answer(held(2), Some(&no_values)), not_read);
    // The listener names no size of a pod from before it told any: the daemon's own limit counts.
    let of_daemon = SizesSeen {
        applied: None,
        limit_mib: Some(SMALL.memory_mib),
        ..sizes(SMALL, None)
    };
    assert_eq!(answer(held(2), Some(&of_daemon)), Answer::Go);
}

/// FR-028: which workers a larger value starts again.
#[test]
fn only_a_kill_under_less_than_the_value_in_force_starts_a_worker_again() {
    assert!(restarts_for(4096, Some(4096), 8192));
    assert!(
        !restarts_for(4096, None, 8192),
        "it would start again and again"
    );
    assert!(!restarts_for(4096, Some(4096), 4096));
    assert!(!restarts_for(8192, Some(8192), 4096), "a smaller one");
    assert!(
        !restarts_for(4096, Some(8192), 8192),
        "its pod has it already"
    );
    assert!(
        !restarts_for(12_288, Some(4096), 8192),
        "the value in force is less than it was killed under"
    );
}

/// The whole way: held, suspended, gone, started, back; each step is asked for again until it is
/// seen, and no attempt is spent.
#[test]
fn a_killed_worker_gets_a_new_pod_and_is_told_as_back() {
    let holding = run(&worker(), &killed(T0 + 5));
    assert_eq!(holding.record.resize, Resize::Holding);
    assert_eq!(holding.effects, [Effect::Hold]);
    assert_eq!(
        run(&holding.record, &killed(T0 + 6)).effects,
        [Effect::Hold]
    );

    let answered = Seen {
        hold_answer: Some(HoldSeen::Held),
        ..killed(T0 + 7)
    };
    let suspending = run(&holding.record, &answered);
    assert_eq!(suspending.record.resize, Resize::Suspending);
    assert_eq!(suspending.effects, [Effect::Suspend]);
    assert_eq!(
        (
            suspending.record.resize_memory.as_deref(),
            suspending.record.resize_cpu.as_deref()
        ),
        (Some("8Gi"), Some("2"))
    );
    assert_eq!(
        run(&suspending.record, &killed(T0 + 8)).effects,
        [Effect::Suspend]
    );
    let asked = with(killed(T0 + 9), |s| s.suspended = true);
    let waits = run(&suspending.record, &asked);
    assert_eq!(
        (waits.record.resize, waits.effects),
        (Resize::Suspending, vec![])
    );

    let gone = with(unlinked(killed(T0 + 20)), |s| {
        (s.suspended, s.gone, s.bound) = (true, true, false);
    });
    let starting = run(&waits.record, &gone);
    assert_eq!(starting.record.resize, Resize::Starting);
    assert_eq!(starting.effects, [Effect::Unsuspend]);
    assert_eq!(
        starting.record.unlinked_since,
        Some(T0 + 20),
        "its time begins now"
    );
    assert_eq!(run(&starting.record, &gone).effects, [Effect::Unsuspend]);
    let made = with(unlinked(killed(T0 + 30)), |s| s.bound = false);
    let made = run(&starting.record, &made);
    assert_eq!((made.change, made.effects), (None, vec![]));

    let up = with(killed(T0 + 60), |s| s.applied = Some(LARGE));
    let back = run(&made.record, &up);
    assert_eq!(back.change, Some(Change::Back { resumed: true }));
    assert_eq!(
        back.record,
        WorkerRecord {
            online_at: Some(T0 + 60),
            updated_at: T0 + 60,
            ..worker()
        }
    );
    let after = run(&back.record, &up);
    assert_eq!(
        (after.record, after.change, after.effects),
        (back.record, None, vec![])
    );
}

/// A turn that runs is not cut off, and its daemon is not asked while it is seen to run.
#[test]
fn a_restart_waits_for_the_end_of_the_turn() {
    let holding = at(Resize::Holding);
    let busy = Seen {
        hold_answer: Some(HoldSeen::Busy),
        ..killed(T0 + 5)
    };
    let stays = run(&holding, &busy);
    assert_eq!((&stays.record, stays.effects), (&holding, vec![]));
    let in_turn = Seen {
        session: Some(SessionSeen::InTurn),
        ..killed(T0 + 5)
    };
    let stays = run(&holding, &in_turn);
    assert_eq!((&stays.record, stays.effects), (&holding, vec![]));
    assert_eq!(run(&holding, &killed(T0 + 9)).effects, [Effect::Hold]);
}

/// A value that is taken back, or another failure since, ends a restart that waits for the turn.
#[test]
fn a_restart_that_is_not_wanted_any_more_lets_the_sessions_go_on() {
    let reverted = with(killed(T0 + 5), |s| s.in_force = Some(SMALL));
    let other = Seen {
        killed_mib: None,
        ..killed(T0 + 5)
    };
    for seen in [reverted, other] {
        let ends = run(&at(Resize::Holding), &seen);
        assert_eq!(ends.record.resize, Resize::None);
        assert_eq!(ends.effects, [Effect::Resume]);
    }
    // What cannot be read decides nothing.
    let unread = Seen {
        sizes: None,
        ..killed(T0 + 5)
    };
    let stays = run(&at(Resize::Holding), &unread);
    assert_eq!((stays.record, stays.effects), (at(Resize::Holding), vec![]));
}

/// FR-028: only the worker that was killed under less, and only while its unit is not over.
#[test]
fn a_worker_without_such_a_kill_is_left_alone() {
    let never = Seen {
        killed_mib: None,
        ..killed(T0 + 5)
    };
    let has_it = with(killed(T0 + 5), |s| s.applied = Some(LARGE));
    for seen in [never, has_it] {
        let stays = run(&worker(), &seen);
        assert_eq!((stays.record, stays.effects), (worker(), vec![]));
    }
    let closed = Seen {
        unit_closed: true,
        ..killed(T0 + 5)
    };
    let over = run(&at(Resize::Holding), &closed);
    assert_eq!(over.record.state, WorkerState::Checking);
}

/// A daemon that started again in the pod: its session is away for as long as it takes, which is no
/// end of it and no absence of the worker.
#[test]
fn a_held_daemon_waits_without_a_time_limit_and_then_does_what_it_is_told() {
    let waiting = |now| Seen {
        held: Some(held(2)),
        session: Some(SessionSeen::Ended),
        ..killed(now)
    };
    let holds = run(&worker(), &waiting(T0 + 5));
    assert_eq!(holds.record.resize, Resize::Held);
    assert_eq!(holds.record.unlinked_since, Some(T0 + 5), "it is away");
    assert_eq!((holds.change, &holds.effects), (None, &vec![]));
    let days = run(&holds.record, &waiting(T0 + 1_000_000));
    assert_eq!((&days.record, days.change), (&holds.record, None));

    let end = |out_of_memory| {
        with(waiting(T0 + 1_000_001), |s| {
            s.end = Some(EndSeen {
                out_of_memory,
                restarts: 1,
            });
        })
    };
    let goes = run(&holds.record, &end(false));
    assert_eq!(goes.effects, [Effect::Resume]);
    assert_eq!(
        run(&goes.record, &end(false)).effects,
        [Effect::Resume],
        "again"
    );
    // It says that it holds no more: its session has the time of any other that comes back.
    let resuming = Seen {
        session: Some(SessionSeen::Ended),
        ..killed(T0 + 1_000_010)
    };
    let resuming = Seen {
        killed_mib: None,
        ..resuming
    };
    let linked = run(&goes.record, &resuming);
    assert_eq!(linked.record.resize, Resize::None);
    assert_eq!(
        (linked.record.online_at, linked.change),
        (Some(T0 + 1_000_010), None)
    );

    let restarts = run(&holds.record, &end(true));
    assert_eq!(
        restarts.record.resize,
        Resize::Suspending,
        "it is held already"
    );
    assert_eq!(restarts.effects, [Effect::Suspend]);
    assert_eq!(restarts.change, None, "its time begins with its pod's end");
}

/// A container that ends again and again never links, so nobody can ask it: no turn runs in it.
#[test]
fn a_daemon_that_cannot_stay_up_is_not_asked() {
    let down = unlinked(killed(T0 + 5));
    let away = run(&worker(), &down);
    assert_eq!((away.record.resize, away.effects), (Resize::None, vec![]));
    let crashes = with(down, |s| s.crash_loop = true);
    for record in [worker(), at(Resize::Holding)] {
        let suspending = run(&record, &crashes);
        assert_eq!(suspending.record.resize, Resize::Suspending);
        assert_eq!(suspending.effects, [Effect::Suspend]);
    }
}

/// A next pod that stays away without a word of room is reported as before.
#[test]
fn a_new_pod_that_stays_away_for_another_reason_is_unreachable() {
    let starting = WorkerRecord {
        unlinked_since: Some(T0),
        ..at(Resize::Starting)
    };
    let away = with(unlinked(killed(T0 + 180)), |s| {
        (s.bound, s.wanted) = (false, Some(LARGE));
    });
    let gone = run(&starting, &away);
    assert_eq!(gone.change, Some(Change::Unreachable));
    let back = run(&gone.record, &killed(T0 + 300));
    assert_eq!(back.change, Some(Change::Back { resumed: true }));
    assert_eq!(back.record.resize, Resize::None);
}

fn no_room(now: i64) -> Seen {
    with(unlinked(killed(now)), |s| {
        (s.bound, s.no_room, s.wanted) = (false, true, Some(LARGE));
        s.confirmed = Confirmed {
            memory: true,
            request: false,
            cpu: true,
        };
    })
}

/// FR-030: a pod that is larger for another reason, as a changed template, is unreachable as before.
#[test]
fn only_the_values_of_the_project_make_a_worker_wait_for_room() {
    let down = WorkerRecord {
        unlinked_since: Some(T0),
        ..worker()
    };
    for (memory, cpu, want) in [
        (false, false, Change::Unreachable),
        (false, true, Change::Unreachable),
        (true, false, Change::WaitingForRoom),
    ] {
        let seen = with(no_room(T0 + 180), |s| {
            s.confirmed = Confirmed {
                memory,
                cpu,
                request: false,
            };
        });
        assert_eq!(run(&down, &seen).change, Some(want), "{memory} {cpu}");
    }
}

/// Room is there and something else keeps the pod away: it has the time of any other, and is then
/// told as unreachable.
#[test]
fn another_failure_ends_the_wait_for_room() {
    let down = WorkerRecord {
        unlinked_since: Some(T0),
        ..worker()
    };
    let waits = run(&down, &no_room(T0 + 180)).record;
    let fails = |now| {
        with(no_room(now), |s| {
            (s.no_room, s.fails) = (false, true);
        })
    };
    let ends = run(&waits, &fails(T0 + 500));
    assert_eq!(ends.record.state, WorkerState::Running);
    assert_eq!((ends.record.resize, ends.change), (Resize::Starting, None));
    assert_eq!(ends.record.unlinked_since, Some(T0 + 500));
    let gone = run(&ends.record, &fails(T0 + 680));
    assert_eq!(gone.change, Some(Change::Unreachable));
}

/// A daemon that holds is released in every state in which nothing else answers it, and what cannot
/// begin while it holds waits for that.
#[test]
fn a_held_daemon_is_released_also_while_its_worker_starts_or_is_over() {
    let seen = |now| Seen {
        held: Some(held(2)),
        session: Some(SessionSeen::Ended),
        sizes: None,
        killed_mib: None,
        ..killed(now)
    };
    let starting = WorkerRecord {
        state: WorkerState::Starting,
        step: Some(StartStep::Session),
        ..worker()
    };
    assert_eq!(run(&starting, &seen(T0 + 5)).effects, [Effect::Resume]);
    for resize in [Resize::None, Resize::Held, Resize::Holding] {
        let closed = at(resize).ended(Ended::Closed, T0 + 5).unwrap();
        let checks = run(&closed, &seen(T0 + 6));
        assert_eq!(checks.effects, [Effect::Check, Effect::Resume]);
        assert_eq!(checks.record.resize, Resize::None, "{resize:?} is over");
        let kept = WorkerRecord {
            state: WorkerState::Kept,
            checked_at: Some(T0 + 6),
            unsaved: Some(Default::default()),
            by_hand: true,
            active_at: Some(T0 + 6),
            ..closed
        };
        assert_eq!(run(&kept, &seen(T0 + 7)).effects, [Effect::Resume]);
    }
    let away = unlinked(seen(T0 + 6));
    let closed = worker().ended(Ended::Closed, T0 + 5).unwrap();
    assert_eq!(run(&closed, &away).effects, [Effect::Check]);
    // Its pod is about to go: nothing resumes in it.
    let suspending = at(Resize::Suspending).ended(Ended::Closed, T0 + 5).unwrap();
    let ends = Seen {
        held: Some(held(2)),
        ..with(killed(T0 + 6), |s| s.suspended = true)
    };
    assert_eq!(run(&suspending, &ends).effects, [Effect::Unsuspend]);
}

/// FR-030: with or without a restart of ours, a pod that asks for more and finds no room is one
/// message and one cause, and never unreachable.
#[test]
fn a_larger_pod_without_room_waits_for_it_and_is_told_once() {
    for resize in [Resize::None, Resize::Starting] {
        let down = WorkerRecord {
            unlinked_since: Some(T0),
            ..at(resize)
        };
        assert_eq!(run(&down, &no_room(T0 + 179)).change, None);
        let waits = run(&down, &no_room(T0 + 180));
        assert_eq!(waits.change, Some(Change::WaitingForRoom));
        assert_eq!(
            waits.record.cause.as_deref(),
            Some(WorkerCause::WaitingForRoom.key())
        );
        assert!(waits.record.waits_for_room());
        assert_eq!(waits.record.resize_memory.as_deref(), Some("8Gi"));
        assert!(waits.record.is_away());
        let days = run(&waits.record, &no_room(T0 + 1_000_000));
        assert_eq!((&days.record, days.change), (&waits.record, None));
        // Between two pods the listener names no reason.
        let between = with(no_room(T0 + 1_000_001), |s| s.no_room = false);
        assert_eq!(run(&waits.record, &between).record, waits.record);

        // Placed: the item is no longer blocked. Back: it is told.
        let placed = with(unlinked(killed(T0 + 1_000_002)), |s| {
            s.applied = Some(LARGE)
        });
        let placed = run(&waits.record, &placed);
        assert_eq!(placed.record.state, WorkerState::Running);
        assert_eq!(
            (placed.record.resize, placed.change),
            (Resize::Starting, None)
        );
        assert_eq!(placed.record.cause, None);
        assert_eq!(placed.record.unlinked_since, Some(T0 + 1_000_002));
        let up = with(killed(T0 + 1_000_050), |s| s.applied = Some(LARGE));
        let back = run(&placed.record, &up);
        assert_eq!(back.change, Some(Change::Back { resumed: true }));
        assert_eq!((back.record.resize_memory, back.record.attempts), (None, 0));
        // It links before anybody saw it placed.
        let back = run(&waits.record, &up);
        assert_eq!(back.change, Some(Change::Back { resumed: true }));
    }
}

/// More processor is more, too; a pod of the same size without room is unreachable as before.
#[test]
fn only_a_pod_that_asks_for_more_waits_for_room() {
    let down = WorkerRecord {
        unlinked_since: Some(T0),
        ..worker()
    };
    let wants = |wanted| with(no_room(T0 + 180), |s| s.wanted = wanted);
    let more_cpu = run(&down, &wants(Some(size(4096, 4000))));
    assert_eq!(more_cpu.change, Some(Change::WaitingForRoom));
    for wanted in [Some(SMALL), Some(size(2048, 1000)), None] {
        let gone = run(&down, &wants(wanted));
        assert_eq!(gone.change, Some(Change::Unreachable), "{wanted:?}");
    }
}

/// A revert applies at once: the pod that waited asks for no more than the last one now.
#[test]
fn a_revert_ends_the_wait_for_room() {
    let waits = WorkerRecord {
        state: WorkerState::Unreachable,
        cause: Some(WorkerCause::WaitingForRoom.key().into()),
        unlinked_since: Some(T0),
        ..at(Resize::WaitingForRoom)
    };
    let reverted = with(no_room(T0 + 500), |s| s.wanted = Some(SMALL));
    let ends = run(&waits, &reverted);
    assert_eq!(ends.record.state, WorkerState::Running);
    assert_eq!((ends.record.resize, ends.change), (Resize::Starting, None));
    assert_eq!(ends.record.unlinked_since, Some(T0 + 500));
    assert_eq!(run(&ends.record, &reverted).change, None);
    let later = Seen {
        now: T0 + 680,
        ..reverted
    };
    assert_eq!(run(&ends.record, &later).change, Some(Change::Unreachable));
}

/// A unit that ends while its pod is suspended: the pod comes up again, since what is unsaved in it is
/// still to be read.
#[test]
fn a_worker_that_is_closed_while_it_is_suspended_is_started_to_be_checked() {
    for resize in [Resize::Suspending, Resize::Starting] {
        let row = WorkerRecord {
            unlinked_since: Some(T0),
            ..at(resize)
        };
        let closed = row.ended(Ended::Closed, T0 + 5).unwrap();
        assert_eq!(closed.state, WorkerState::Checking);
        let suspended = with(unlinked(killed(T0 + 6)), |s| s.suspended = true);
        assert_eq!(run(&closed, &suspended).effects, [Effect::Unsuspend]);
        let unread = Seen {
            sizes: None,
            ..suspended.clone()
        };
        assert_eq!(run(&closed, &unread).effects, []);
        let started = with(suspended, |s| s.suspended = false);
        let checks = run(&closed, &started);
        assert_eq!(
            (checks.record.resize, checks.effects),
            (Resize::None, vec![])
        );
        assert_eq!(run(&checks.record, &started).effects, [Effect::Check]);
    }
    let holding = at(Resize::Holding).ended(Ended::Closed, T0 + 5).unwrap();
    let ends = run(&holding, &killed(T0 + 6));
    assert_eq!(ends.effects, [Effect::EndSession]);
}

/// What the listener's status says of it.
#[test]
fn the_sizes_are_read_from_the_status() {
    let of = |memory: &str| {
        Some(AppliedSettings {
            settings_hash: "h".into(),
            memory: memory.into(),
            memory_request: None,
            cpu: "2".into(),
            cpu_request: None,
        })
    };
    let up = DaemonInstanceStatus {
        pod_name: Some("a".into()),
        applied: of("4294967296"),
        last_termination: Some(Termination {
            reason: EndReason::OutOfMemory,
            exit_code: Some(137),
            finished_at: "x".into(),
            memory_limit: "4Gi".into(),
            memory_request: None,
            for_memory: false,
            pod_name: "a".into(),
            restart_count: 3,
        }),
        ..DaemonInstanceStatus::new(Phase::Ready)
    };
    let seen = |suspended, status: &DaemonInstanceStatus| {
        SizesSeen::of(Some(LARGE), suspended, Some(status))
    };
    let ready = seen(false, &up);
    assert_eq!(
        (ready.applied, ready.bound, ready.no_room),
        (Some(SMALL), true, false)
    );
    let end = ready.end.unwrap();
    assert_eq!((end.out_of_memory, end.restarts), (true, 3));
    let other = DaemonInstanceStatus {
        pod_name: Some("b".into()),
        ..up.clone()
    };
    assert_eq!(seen(false, &other).end, None, "of an earlier pod");
    let waits = |reason, pod: Option<&str>| {
        let status = DaemonInstanceStatus {
            pod_name: pod.map(Into::into),
            wanted: of("8Gi"),
            ..up.clone()
        };
        seen(false, &status.with_reason(reason))
    };
    let pending = waits(Reason::Unschedulable, Some("b"));
    assert_eq!(
        (pending.wanted, pending.bound, pending.no_room),
        (Some(LARGE), false, true)
    );
    assert!(waits(Reason::QuotaExceeded, None).no_room);
    assert!(!waits(Reason::QuotaExceeded, Some("b")).no_room);
    assert!(!waits(Reason::ImagePull, Some("b")).no_room);
    assert!(waits(Reason::CrashLoop, Some("b")).crash_loop);

    let suspended = DaemonInstanceStatus {
        pod_name: None,
        ..DaemonInstanceStatus::new(Phase::Suspended)
    };
    assert!(seen(true, &suspended).gone);
    assert!(!seen(false, &suspended).gone, "not any more");
    assert!(!seen(true, &up).gone, "not yet");
}

#[test]
fn a_step_is_stored_as_its_word() {
    for step in [
        Resize::None,
        Resize::Held,
        Resize::Holding,
        Resize::Suspending,
        Resize::Starting,
        Resize::WaitingForRoom,
    ] {
        assert_eq!(Resize::parse(step.as_str()), Some(step));
    }
}

/// #3110 FR-009, research R6: a node has to have room for the request; the limit counts only for a
/// quota that names it.
#[test]
fn a_pod_asks_for_more_by_its_request_and_its_processor() {
    let had = with_request(8192, 4096, 2000);
    for (next, node, quota_of_limits) in [
        (had, false, false),
        (with_request(8192, 6144, 2000), true, true),
        (with_request(8192, 4096, 3000), true, true),
        (with_request(10240, 4096, 2000), false, true),
        (with_request(10240, 2048, 1000), false, true),
        (with_request(6144, 2048, 2000), false, false),
    ] {
        assert_eq!(
            next.asks_more_than(had, memory_limit(false)),
            node,
            "{next:?}"
        );
        assert_eq!(
            next.asks_more_than(had, memory_limit(true)),
            quota_of_limits,
            "{next:?}"
        );
    }
}

/// #3110: the status says the request where it is another one, and which quota refused the pod.
#[test]
fn the_request_and_the_quota_are_read_from_the_status() {
    let applied = |request: Option<&str>| AppliedSettings {
        settings_hash: "h".into(),
        memory: "8Gi".into(),
        memory_request: request.map(str::to_owned),
        cpu: "2".into(),
        cpu_request: None,
    };
    assert_eq!(Size::of(&applied(None)), Some(LARGE));
    let lower = Size::of(&applied(Some("2147483648")));
    assert_eq!(lower, Some(with_request(8192, 2048, 2000)));
    assert_eq!(Size::of(&applied(Some("some"))), None);

    let counts = |reason, message: &str| {
        let status = DaemonInstanceStatus {
            message: Some(message.into()),
            ..DaemonInstanceStatus::new(Phase::Starting).with_reason(reason)
        };
        SizesSeen::of(Some(LARGE), false, Some(&status))
            .counted
            .memory
    };
    let of_limits = "pods \"a\" is forbidden: exceeded quota: q, requested: limits.memory=8Gi, \
                     used: limits.memory=8Gi, limited: limits.memory=12Gi";
    assert!(counts(Reason::QuotaExceeded, of_limits));
    assert!(!counts(Reason::Unschedulable, of_limits));
    let of_requests = of_limits.replace("limits.memory", "requests.memory");
    assert!(!counts(Reason::QuotaExceeded, &of_requests));
}

/// #3110 FR-008: a start after a kill goes by the limits alone, whatever the requests are.
#[test]
fn a_restart_goes_by_the_limit_alone() {
    const KILLED: EndSeen = EndSeen {
        out_of_memory: true,
        restarts: 1,
    };
    let of = |in_force, pod| {
        with(killed(T0 + 1), |s| {
            (s.in_force, s.applied, s.end) = (Some(in_force), Some(pod), Some(KILLED));
        })
    };
    let held = HeldSeen { starts: Some(2) };
    let pod = with_request(4096, 2048, 2000);
    for (in_force, restarts) in [
        (with_request(4096, 4096, 2000), false),
        (with_request(4096, 1024, 2000), false),
        (with_request(8192, 2048, 2000), true),
        (with_request(8192, 1024, 2000), true),
    ] {
        let seen = of(in_force, pod);
        let holds = run(&worker(), &seen).record.resize != Resize::None;
        assert_eq!(holds, restarts, "{in_force:?}");
        let want = if restarts {
            Answer::Restart
        } else {
            Answer::Go
        };
        assert_eq!(answer(held, seen.sizes.as_ref()), want, "{in_force:?}");
    }
}

/// #3110 FR-009: a worker waits for the room of its request; for that of its limit only under a quota
/// that counts limits.
#[test]
fn a_wait_for_room_names_what_found_none() {
    let down = WorkerRecord {
        unlinked_since: Some(T0),
        ..worker()
    };
    let small = with_request(8192, 2048, 2000);
    let seen = |wanted: Size, counts_limit, confirmed: (bool, bool)| {
        with(no_room(T0 + 180), |s| {
            (s.applied, s.wanted, s.counted) =
                (Some(small), Some(wanted), memory_limit(counts_limit));
            s.confirmed = Confirmed {
                memory: confirmed.0,
                request: confirmed.1,
                cpu: false,
            };
        })
    };
    let waits = |wanted, counts, confirmed| {
        let came = run(&down, &seen(wanted, counts, confirmed));
        (came.change == Some(Change::WaitingForRoom))
            .then(|| came.record.resize_memory.clone().unwrap())
    };
    let larger_request = with_request(8192, 4096, 2000);
    let four = Some("4Gi".to_owned());
    assert_eq!(waits(larger_request, false, (false, true)), four);
    assert_eq!(waits(larger_request, false, (true, true)), four);
    // The template's request grew, whatever limit the project has.
    assert_eq!(waits(larger_request, false, (true, false)), None);
    let larger_limit = with_request(10_240, 2048, 2000);
    assert_eq!(waits(larger_limit, false, (true, true)), None);
    let ten = Some("10Gi".to_owned());
    assert_eq!(waits(larger_limit, true, (true, false)), ten);
    assert_eq!(waits(larger_limit, true, (false, true)), None);
    // A request that follows a confirmed limit.
    let follows = with_request(10_240, 10_240, 2000);
    assert_eq!(waits(follows, false, (true, false)), ten);

    // Once a smaller request is in force, it waits for nothing; what is under way is its limit.
    let waiting = run(&down, &seen(larger_request, false, (false, true))).record;
    let ended = run(&waiting, &seen(small, false, (false, false))).record;
    assert_eq!(
        (ended.resize, ended.resize_memory.as_deref()),
        (Resize::Starting, Some("8Gi"))
    );
}

/// #3110 FR-009: a worker that waits for the room of its limit, since a quota counts limits, goes on
/// waiting while the listener names no refusal, as it does after each change of a value: it is told
/// once. A refusal that does not count the limit, and a limit that is no larger, end the wait.
#[test]
fn a_wait_for_the_room_of_a_limit_goes_on_while_no_refusal_is_named() {
    let down = WorkerRecord {
        unlinked_since: Some(T0),
        ..worker()
    };
    let small = with_request(8192, 2048, 2000);
    let seen = |now, wanted, refused, counts_limit| {
        with(no_room(now), |s| {
            (s.applied, s.wanted) = (Some(small), Some(wanted));
            (s.no_room, s.counted) = (refused, memory_limit(counts_limit));
        })
    };
    let larger_limit = with_request(10_240, 2048, 2000);
    let waits = run(&down, &seen(T0 + 180, larger_limit, true, true));
    assert_eq!(waits.change, Some(Change::WaitingForRoom));
    let between = run(&waits.record, &seen(T0 + 200, larger_limit, false, false));
    assert_eq!((&between.record, between.change), (&waits.record, None));
    let again = run(&between.record, &seen(T0 + 400, larger_limit, true, true));
    assert_eq!((&again.record, again.change), (&waits.record, None));
    for ends in [
        seen(T0 + 200, larger_limit, true, false),
        seen(T0 + 200, small, false, false),
        with(seen(T0 + 200, larger_limit, false, false), |s| {
            s.fails = true
        }),
    ] {
        let ended = run(&waits.record, &ends).record;
        assert_eq!(ended.resize, Resize::Starting, "{:?}", ends.sizes);
    }
}

/// #3080: the session of a new pod that does not come back by itself is started; why that failed is
/// kept on the row until it runs.
#[test]
fn a_session_that_stays_down_in_its_new_pod_is_started_or_says_why_not() {
    let starting = WorkerRecord {
        unlinked_since: Some(T0),
        online_at: Some(T0),
        ..at(Resize::Starting)
    };
    let down = |now| Seen {
        instance: Some(InstanceSeen::Running),
        linked: Some(true),
        session: Some(SessionSeen::Ended),
        ..Seen::nothing(now, "i-next")
    };

    assert_eq!(run(&starting, &down(T0 + 59)).effects, []);
    let asked = run(&starting, &down(T0 + 60));
    assert_eq!(asked.effects, [Effect::ResumeSession]);
    assert_eq!(
        (asked.change, asked.record.resize),
        (None, Resize::Starting)
    );

    let refused = Seen {
        resume_failed: Some("no such session".into()),
        ..down(T0 + 60)
    };
    for (seen, why) in [
        (refused, "no such session"),
        (down(T0 + 120), "it was started and did not stay up"),
    ] {
        let back = run(&starting, &seen);
        assert_eq!(back.change, Some(Change::Back { resumed: false }));
        assert_eq!(back.record.resize, Resize::None);
        assert_eq!(
            back.record.cause.as_deref(),
            Some(WorkerCause::NotResumed.key())
        );
        assert_eq!(back.record.cause_detail.as_deref(), Some(why));

        // Started by the user, it says nothing of that any more.
        let idle = Seen {
            session: Some(SessionSeen::Idle),
            ..down(T0 + 200)
        };
        assert_eq!(run(&back.record, &idle).record.cause, None);
    }

    let at_rest = Seen {
        at_rest: true,
        ..down(T0 + 60)
    };
    assert_eq!(run(&starting, &at_rest).effects, []);
}

/// #3143 FR-023: a node has to have room for the processor request; the limit counts only for a
/// quota that names it, and the wait names what found none.
#[test]
fn a_pod_waits_for_the_processor_it_requests_and_a_counted_limit() {
    let had = Size {
        cpu_request_milli: 1000,
        ..size(8192, 2000)
    };
    let higher_request = Size {
        cpu_request_milli: 1500,
        ..had
    };
    let higher_limit = Size {
        cpu_milli: 4000,
        ..had
    };
    let quota = Counted {
        memory: false,
        cpu: true,
    };
    for counted in [Counted::default(), quota] {
        assert!(higher_request.asks_more_than(had, counted));
    }
    assert!(!higher_limit.asks_more_than(had, Counted::default()));
    assert!(higher_limit.asks_more_than(had, quota));
    assert_eq!(
        higher_limit.cpu(Counted::default()),
        had.cpu(Counted::default())
    );
    assert_ne!(higher_limit.cpu(quota), had.cpu(quota));

    let applied = AppliedSettings {
        settings_hash: "h".into(),
        memory: "8Gi".into(),
        memory_request: None,
        cpu: "2".into(),
        cpu_request: Some("1".into()),
    };
    assert_eq!(Size::of(&applied), Some(had));
    let refusal = "pods \"a\" is forbidden: exceeded quota: q, requested: limits.cpu=4, \
                   used: limits.cpu=4, limited: limits.cpu=6";
    let status = DaemonInstanceStatus {
        message: Some(refusal.into()),
        ..DaemonInstanceStatus::new(Phase::Starting).with_reason(Reason::QuotaExceeded)
    };
    assert_eq!(
        SizesSeen::of(Some(had), false, Some(&status)).counted,
        quota
    );
}

/// #3143 FR-023: a confirmed processor limit that was below the template's request cuts it. Raising
/// that limit raises the request again, and a pod that finds no room for it is waited for.
#[test]
fn a_raised_processor_limit_that_frees_the_templates_request_is_waited_for() {
    let down = WorkerRecord {
        unlinked_since: Some(T0),
        ..worker()
    };
    let of = |request, limit| Size {
        cpu_request_milli: request,
        ..size(8192, limit)
    };
    let seen = with(no_room(T0 + 180), |s| {
        (s.applied, s.wanted) = (Some(of(500, 500)), Some(of(1000, 4000)));
        s.confirmed = Confirmed {
            cpu: true,
            ..Confirmed::default()
        };
    });
    assert_eq!(run(&down, &seen).change, Some(Change::WaitingForRoom));
}

// #3079: a worker that waits for room goes on at its last size.

/// A worker that waits for room, as [`run`] leaves it.
fn waiting() -> WorkerRecord {
    let down = WorkerRecord {
        unlinked_since: Some(T0),
        ..worker()
    };
    run(&down, &no_room(T0 + 180)).record
}

/// The waiting worker, with its last size chosen at `T0 + 500`.
fn chosen() -> WorkerRecord {
    waiting()
        .chosen("ann", T0 + 500, LARGE, Counted::default())
        .expect("it waits")
}

/// Its pod of `applied` is there, bound or not, and the instance has the flag or not.
fn pod_of(now: i64, applied: Size, bound: bool, flag: bool) -> Seen {
    with(unlinked(killed(now)), |s| {
        (s.applied, s.bound, s.keeps_last) = (Some(applied), bound, Some(flag));
        s.wanted = (!bound).then_some(applied);
    })
}

fn up(now: i64, applied: Size, flag: bool) -> Seen {
    Seen {
        linked: Some(true),
        session: Some(SessionSeen::Idle),
        ..pod_of(now, applied, true, flag)
    }
}

fn stage(row: &WorkerRecord) -> Stage {
    row.last_size
        .as_ref()
        .unwrap()
        .choice
        .as_ref()
        .unwrap()
        .stage
}

#[test]
fn a_wait_keeps_the_last_size_and_no_clock_chooses_it() {
    let waits = waiting();
    let last = waits.last_size.clone().unwrap();
    assert_eq!((last.size, last.choice), (Some(SMALL), None));
    assert!(last.out_of_memory);
    let days = run(&waits, &no_room(T0 + 1_000_000));
    assert!(days.record.waits_for_room());
    assert_eq!(days.effects, []);
    let unread = with(no_room(T0 + 600), |s| s.applied = None);
    let now = run(&waits, &unread).record;
    assert_eq!(now.last_size.as_ref().unwrap().size, None);
    assert_eq!(now.chosen("ann", T0 + 700, LARGE, Counted::default()), None);
}

#[test]
fn a_wait_says_out_of_memory_only_after_a_kill_at_no_more_than_the_last_size() {
    let down = WorkerRecord {
        unlinked_since: Some(T0),
        ..worker()
    };
    for killed_mib in [None, Some(LARGE.memory_mib)] {
        let seen = Seen {
            killed_mib,
            ..no_room(T0 + 180)
        };
        let waits = run(&down, &seen).record;
        assert!(waits.waits_for_room());
        assert!(!waits.last_size.unwrap().out_of_memory, "{killed_mib:?}");
    }
}

#[test]
fn a_choice_asks_for_the_flag_and_is_unreachable_until_the_session_is_up() {
    let row = chosen();
    assert_eq!(
        (row.state, row.resize),
        (WorkerState::Running, Resize::Starting)
    );
    assert_eq!(row.cause, None);
    assert_eq!(row.unlinked_since, Some(T0 + 500));
    assert!(row.flag_may_be_set() && row.choosing().is_some());
    assert_eq!(row.chosen("bob", T0 + 501, LARGE, Counted::default()), None);
    // The larger pod still waits and the listener saw nothing yet.
    let before = with(no_room(T0 + 501), |s| s.keeps_last = Some(false));
    let asks = run(&row, &before);
    assert_eq!(asks.effects, [Effect::KeepLastSize]);
    let late = run(
        &row,
        &with(no_room(T0 + 680), |s| s.keeps_last = Some(true)),
    );
    assert_eq!(late.change, Some(Change::Unreachable));
    assert_eq!(late.record.resize, Resize::Starting);
    assert_eq!(stage(&late.record), Stage::Asked);
    // Linked, the session not there yet: still asked.
    let linked = Seen {
        session: Some(SessionSeen::Ended),
        ..up(T0 + 700, SMALL, true)
    };
    assert_eq!(stage(&run(&late.record, &linked).record), Stage::Asked);
    // A pod that failed or was evicted ends nothing.
    let failed = with(pod_of(T0 + 710, SMALL, false, true), |s| s.fails = true);
    assert_eq!(stage(&run(&late.record, &failed).record), Stage::Asked);
    let back = run(&late.record, &up(T0 + 720, SMALL, true));
    assert_eq!(back.change, Some(Change::Back { resumed: true }));
    assert_eq!(stage(&back.record), Stage::Back);
    assert_eq!(back.effects, [Effect::DropLastSize]);
    // A patch still on its way can set it again, so it is looked at for a while.
    let soon = run(&back.record, &up(T0 + 730, SMALL, false));
    assert!(soon.record.flag_may_be_set());
    assert_eq!(soon.effects, []);
    let lands = run(&soon.record, &up(T0 + 740, SMALL, true));
    assert_eq!(lands.effects, [Effect::DropLastSize]);
    let gone = run(
        &lands.record,
        &up(T0 + 720 + FLAG_SETTLES_SECS, SMALL, false),
    );
    assert!(!gone.record.flag_may_be_set());
    assert_eq!(gone.effects, []);
}

#[test]
fn a_larger_pod_on_a_node_is_had_room_also_when_it_is_linked_at_once() {
    for seen in [
        pod_of(T0 + 510, LARGE, true, true),
        up(T0 + 510, LARGE, true),
    ] {
        let ends = run(&chosen(), &seen);
        assert_eq!(stage(&ends.record), Stage::HadRoom);
        assert!(ends.effects.contains(&Effect::DropLastSize));
    }
}

#[test]
fn a_choice_is_over_when_nothing_larger_is_in_force_or_the_worker_goes() {
    let reverted = with(pod_of(T0 + 510, SMALL, false, true), |s| {
        s.in_force = Some(SMALL)
    });
    assert_eq!(stage(&run(&chosen(), &reverted).record), Stage::Over);
    for end in [Ended::Closed, Ended::Discarded { by: "ann".into() }] {
        let ended = chosen().ended(end, T0 + 505).unwrap();
        let after = run(&ended, &pod_of(T0 + 510, SMALL, false, true));
        assert_eq!(stage(&after.record), Stage::Over);
        assert!(after.effects.contains(&Effect::DropLastSize));
    }
}

#[test]
fn a_hold_or_a_park_before_the_worker_is_back_ends_the_choice() {
    for task in [TaskSeen::OnHold, TaskSeen::Parked] {
        let seen = Seen {
            task: Some(task),
            unsaved: Some(UnsavedSeen::Unknown("[]".into())),
            ..pod_of(T0 + 700, SMALL, false, true)
        };
        let after = run(&chosen(), &seen);
        assert_eq!(stage(&after.record), Stage::Over, "{task:?}");
        assert!(after.effects.contains(&Effect::DropLastSize), "{task:?}");
    }
}

#[test]
fn a_choice_that_was_not_stored_leaves_the_worker_waiting_and_can_be_made_again() {
    let back = chosen().not_stored(T0 + 501).unwrap();
    assert!(back.waits_for_room());
    assert_eq!(stage(&back), Stage::NotStored);
    assert_eq!(back.resize_memory.as_deref(), Some("8Gi"));
    assert_eq!(back.not_stored(T0 + 502), None);
    let again = run(
        &back,
        &with(no_room(T0 + 650), |s| s.keeps_last = Some(false)),
    );
    assert!(!again.record.flag_may_be_set());
    assert!(again
        .record
        .chosen("ann", T0 + 700, LARGE, Counted::default())
        .is_some());
}

#[test]
fn a_refused_choice_does_not_undo_a_close_made_meanwhile() {
    let closed = chosen().ended(Ended::Closed, T0 + 501).unwrap();
    let back = closed.not_stored(T0 + 502).unwrap();
    assert_eq!(stage(&back), Stage::NotStored);
    assert_eq!(
        (back.state, back.resize, back.over),
        (closed.state, closed.resize, closed.over)
    );
    assert!(!back.waits_for_room());
}

#[test]
fn a_new_wait_does_not_say_that_an_earlier_choice_was_not_stored() {
    let mut last = chosen().not_stored(T0 + 501).unwrap().last_size.unwrap();
    last.choice.as_mut().unwrap().flag_may_be_set = false;
    let down = WorkerRecord {
        unlinked_since: Some(T0 + 1000),
        last_size: Some(last),
        ..worker()
    };
    let waits = run(&down, &no_room(T0 + 1180)).record;
    assert!(waits.waits_for_room());
    assert_eq!(waits.last_size.unwrap().choice, None);
}

#[test]
fn a_second_waiting_worker_is_not_touched_by_the_choice() {
    let other = waiting();
    let same = run(&other, &no_room(T0 + 600));
    assert_eq!(same.record, other);
    assert_eq!(same.effects, []);
}

#[test]
fn the_view_offers_the_choice_in_the_wait_and_shows_it_until_it_is_back() {
    let shown = view(&waiting()).expect("it waits");
    assert_eq!(shown.stage, LastSizeStage::Waits);
    assert_eq!(shown.size.as_ref().unwrap().memory, SMALL.memory());
    assert_eq!(shown.waits_for.as_ref().unwrap().memory, LARGE.memory());
    assert!(shown.can_choose && shown.out_of_memory && !shown.not_stored);
    let starting = view(&chosen()).expect("chosen");
    assert_eq!(
        (starting.stage, starting.can_choose, starting.waits_for),
        (LastSizeStage::Starting, false, None)
    );
    let refused = view(&chosen().not_stored(T0 + 501).unwrap()).unwrap();
    assert_eq!(refused.stage, LastSizeStage::Waits);
    assert!(refused.not_stored && refused.can_choose);
    let had_room = run(&chosen(), &pod_of(T0 + 510, LARGE, true, true)).record;
    assert_eq!(view(&had_room).unwrap().stage, LastSizeStage::HadRoom);
    let back = run(&chosen(), &up(T0 + 720, SMALL, true)).record;
    assert_eq!(view(&back), None);
    let unread = with(no_room(T0 + 600), |s| s.applied = None);
    let unknown = view(&run(&waiting(), &unread).record).unwrap();
    assert_eq!((unknown.size, unknown.can_choose), (None, false));
}

#[test]
fn a_kept_worker_still_has_its_flag_taken_back() {
    let kept = WorkerRecord {
        pod: PodAt::Away,
        ..chosen()
    };
    let first = run(
        &kept,
        &with(killed(T0 + 510), |s| s.keeps_last = Some(true)),
    );
    assert_eq!(stage(&first.record), Stage::Over);
    assert!(first.effects.contains(&Effect::DropLastSize));
    // Refused: asked again on the next look, until the flag is seen gone.
    let again = run(
        &first.record,
        &with(killed(T0 + 520), |s| s.keeps_last = Some(true)),
    );
    assert!(again.effects.contains(&Effect::DropLastSize));
    let gone = run(
        &again.record,
        &with(killed(T0 + 510 + FLAG_SETTLES_SECS), |s| {
            s.keeps_last = Some(false)
        }),
    );
    assert!(!gone.record.flag_may_be_set());
}

/// The worker once it is back at its last size.
fn back() -> WorkerRecord {
    run(&chosen(), &up(T0 + 520, SMALL, true)).record
}

/// What `row` does when its pod is up at `SMALL` with `in_force` wanted and its last kill at `at`.
fn after_kill(row: &WorkerRecord, in_force: Size, at: i64) -> Resize {
    let seen = with(up(T0 + 900, SMALL, false), |s| s.in_force = Some(in_force));
    let seen = Seen {
        killed_at: Some(at),
        ..seen
    };
    run(row, &seen).record.resize
}

#[test]
fn a_kill_from_before_the_choice_starts_nothing_until_the_limit_is_raised_above_it() {
    let row = back();
    assert_eq!(after_kill(&row, LARGE, T0), Resize::None);
    // Lowered since, and still above the last size.
    assert_eq!(after_kill(&row, size(6144, 2000), T0), Resize::None);
    // At the second of the choice.
    assert_eq!(after_kill(&row, LARGE, T0 + 500), Resize::None);
    assert_eq!(after_kill(&row, size(16384, 2000), T0), Resize::Holding);
    assert_eq!(after_kill(&row, LARGE, T0 + 501), Resize::Holding);
}

#[test]
fn a_choice_that_was_not_stored_spares_nothing() {
    let row = chosen().not_stored(T0 + 510).unwrap();
    let row = WorkerRecord {
        state: WorkerState::Running,
        resize: Resize::None,
        unlinked_since: None,
        ..row
    };
    assert_eq!(after_kill(&row, LARGE, T0), Resize::Holding);
}

#[test]
fn the_next_pod_without_room_waits_again_and_offers_a_new_choice() {
    let down = WorkerRecord {
        unlinked_since: Some(T0 + 600),
        ..back()
    };
    let waits = run(&down, &no_room(T0 + 800)).record;
    assert!(waits.waits_for_room());
    let offer = view(&waits).unwrap();
    assert!(offer.can_choose, "{offer:?}");
}
