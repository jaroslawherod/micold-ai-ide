//! Dead workers (#2904, data-model.md *Transitions*).

use std::collections::BTreeSet;

use super::approval::decided;
use super::holds::with_room;
use super::tests::{item, pr, reported, tight, With, A, NOW};
use super::*;

fn released(phase: Phase) -> Item {
    Item {
        dead_since: Some(NOW - DEAD_SECS),
        ..item("t", phase).slot(Slot::Released)
    }
}

/// `item` with a pending move for `cause`.
fn moves(mut item: Item, to: Phase, cause: MoveCause) -> Item {
    let since = NOW;
    item.open_mut().unwrap().want = Some(Want { to, cause, since });
    item
}

// The state of a released item.

#[test]
fn a_released_item_counts_in_no_phase_and_not_against_the_cap() {
    let board = tight(vec![released(Phase::Implement)], 1);
    let held = Occupancy::of(&board);
    assert_eq!((held.count(A, Phase::Implement), held.active()), (0, 0));
}

#[test]
fn a_released_item_asks_only_for_its_move_to_todo() {
    let asks = [
        (None, false),
        (Some((Phase::ReviewShip, MoveCause::Green)), false),
        (Some((Phase::Implement, MoveCause::ChecksFailed)), false),
        (Some((Phase::Implement, MoveCause::Conflict)), false),
        (Some((Phase::Todo, MoveCause::RejectedToTodo)), true),
    ];
    for (want, goes) in asks {
        let t = match want {
            Some((to, cause)) => moves(released(Phase::Ci), to, cause),
            None => released(Phase::Ci),
        };
        // With and without a mark: a moment without one gives it nothing (FR-005).
        for t in [t.clone(), t.blocked(BlockCause::WorkerStopped)] {
            let mut board = tight(vec![t], 8);
            let before = board.clone();
            let changes = settle(&mut board, NOW);
            assert_eq!(!changes.is_empty(), goes, "{want:?}: {changes:?}");
            if !goes {
                assert_eq!(board, before, "{want:?}");
            }
        }
    }
}

#[test]
fn a_released_item_does_not_merge() {
    let prs = vec![pr("web", 1, PrState::Open, Ci::Passing)];
    let mut facts = reported(prs.clone());
    facts.decisions = vec![decided(DecisionKind::Approve, &prs)];
    let board = tight(vec![released(Phase::ReviewShip)], 8);
    assert_eq!(gate(&board, &board.items[0], &facts), Gate::NoSlot);
}

#[test]
fn a_released_item_is_not_paused_for_the_item_it_comes_after() {
    let first = item("a", Phase::Implement);
    let mut board = tight(vec![first, released(Phase::ReviewShip).after("a")], 8);
    assert_eq!(settle(&mut board, NOW), []);
    let t = board.item("t").unwrap().open().unwrap();
    assert_eq!(t.slot, Slot::Released, "it stays released");
}

#[test]
fn entering_a_phase_keeps_nothing_of_the_release() {
    let mut t = released(Phase::Ci);
    t.enter(Phase::Todo, NOW);
    assert_eq!(t.open().unwrap().slot, Slot::Taken);
    assert_eq!(t.dead_since, None);
}

#[test]
fn the_causes_of_a_dead_worker_are_four() {
    let dead: BTreeSet<BlockCause> = BlockCause::DEAD.into();
    let texts: Vec<&str> = dead.into_iter().map(BlockCause::as_str).collect();
    let all = [
        "worker_failed",
        "worker_stopped",
        "workspace_lost",
        "unreachable",
    ];
    assert_eq!(texts, all);
}

#[test]
fn a_move_with_its_slot_keeps_since_when_the_worker_is_dead() {
    let t = Item {
        dead_since: Some(400),
        ..moves(
            item("t", Phase::Ci),
            Phase::Implement,
            MoveCause::ChecksFailed,
        )
    };
    for (to, cause, kept) in [
        (Phase::Implement, MoveCause::ChecksFailed, Some(400)),
        (Phase::Todo, MoveCause::RejectedToTodo, None),
    ] {
        let mut board = tight(vec![moves(t.clone(), to, cause)], 8);
        settle(&mut board, NOW);
        let t = board.item("t").unwrap();
        assert_eq!((t.phase(), t.dead_since), (Some(to), kept));
    }
}

// Dead since, the release and the way back.

/// The facts of an item whose worker is dead for `cause`, or of any other for another cause.
fn facts_of(cause: Option<BlockCause>) -> Facts {
    let mut facts = Facts::default();
    match cause {
        Some(BlockCause::WorkerFailed) => facts.worker = Worker::Failed,
        Some(BlockCause::WorkerStopped) => facts.worker = Worker::Stopped,
        Some(BlockCause::WorkspaceLost) => facts.worker = Worker::WorkspaceLost,
        Some(BlockCause::Unreachable) => facts.machine = Machine::Unreachable,
        Some(BlockCause::Question) => facts.open_question = true,
        Some(other) => panic!("{other:?} is no fact here"),
        None => {}
    }
    facts
}

fn back() -> Facts {
    Facts {
        back: true,
        ..Facts::default()
    }
}

/// What a look at `t` with `facts` makes of the item alone.
fn take_in(board: &mut Board, facts: &Facts, now: i64) -> Option<Change> {
    let seen = observe(board, board.item("t").unwrap(), facts).unwrap();
    absorb(board, "t", &seen, now)
}

/// The same with what the board makes of it.
fn look(board: &mut Board, facts: &Facts, now: i64) -> Vec<Change> {
    let mut changes: Vec<Change> = take_in(board, facts, now).into_iter().collect();
    changes.extend(settle(board, now));
    changes
}

fn state(board: &Board) -> (Slot, Option<i64>) {
    let t = board.item("t").unwrap();
    (t.open().unwrap().slot, t.dead_since)
}

fn freed(id: &str) -> Change {
    Change::Slot {
        item: id.into(),
        holds: false,
    }
}

const MARKS: [BlockCause; 4] = BlockCause::DEAD;

#[test]
fn dead_since_is_the_first_mark_and_stays_over_another_and_a_moment_without() {
    for cause in MARKS {
        for slot in [Slot::Taken, Slot::Paused, Slot::OnHold] {
            let mut board = tight(vec![item("t", Phase::Implement).slot(slot)], 8);
            take_in(&mut board, &facts_of(Some(cause)), 100);
            assert_eq!(state(&board), (slot, Some(100)), "{cause:?}");
        }
    }
    let mut board = tight(vec![item("t", Phase::Implement)], 8);
    for (at, cause) in [
        (100, Some(BlockCause::Unreachable)),
        (300, Some(BlockCause::WorkerStopped)),
        (400, None),
        (500, Some(BlockCause::WorkerFailed)),
    ] {
        look(&mut board, &facts_of(cause), at);
        assert_eq!(state(&board), (Slot::Taken, Some(100)), "{cause:?}");
    }
}

#[test]
fn a_dead_worker_gives_the_slot_up_after_fifteen_minutes_and_not_before() {
    for cause in MARKS {
        for phase in [Phase::Plan, Phase::Implement, Phase::Ci, Phase::ReviewShip] {
            for slot in [Slot::Taken, Slot::Paused] {
                // A paused item stays paused only while the item it comes after is not ready.
                let first = item("a", Phase::Plan).of("c1", super::tests::B);
                let t = item("t", phase).slot(slot).after("a");
                let mut board = tight(vec![first, t], 8);
                let mut facts = facts_of(Some(cause));
                facts.open_question = true;
                take_in(&mut board, &facts, 100);
                assert_eq!(take_in(&mut board, &facts, 100 + DEAD_SECS - 1), None);
                assert_eq!(state(&board), (slot, Some(100)));
                let changes = look(&mut board, &facts, 100 + DEAD_SECS);
                assert_eq!(changes, [freed("t")], "{cause:?} {phase:?} {slot:?}");
                assert_eq!(state(&board), (Slot::Released, Some(100)));
                assert_eq!(look(&mut board, &facts, 5_000), [], "once");
            }
        }
    }
}

#[test]
fn a_waiting_item_gets_the_slot_in_the_same_step() {
    let t = Item {
        dead_since: Some(100),
        ..item("t", Phase::Implement)
    };
    let next = item("n", Phase::Plan).wants(Phase::Implement, 5);
    let mut board = tight(vec![t, next], 1);
    board.global_cap = 2;
    let changes = look(&mut board, &facts_of(Some(MARKS[0])), 100 + DEAD_SECS);
    assert_eq!(changes[0], freed("t"));
    assert!(matches!(&changes[1], Change::Moved { item, .. } if item == "n"));
}

#[test]
fn an_item_without_a_dead_worker_keeps_its_slot() {
    let mut board = tight(vec![item("t", Phase::Implement)], 8);
    let facts = facts_of(Some(BlockCause::Question));
    look(&mut board, &facts, 100);
    assert_eq!(look(&mut board, &facts, 100_000), []);
    assert_eq!(state(&board), (Slot::Taken, None));
}

#[test]
fn a_released_item_ends_or_goes_to_todo() {
    let merged = reported(vec![pr("web", 1, PrState::Merged, Ci::Passing)]);
    let gone = Facts {
        coordinator_removed: true,
        ..Facts::default()
    };
    for (facts, ending) in [(merged, Ending::Done), (gone, Ending::Failed)] {
        let facts = Facts {
            worker: Worker::Stopped,
            ..facts
        };
        let mut board = tight(vec![released(Phase::Ci)], 8);
        look(&mut board, &facts, NOW);
        let t = board.item("t").unwrap();
        assert_eq!(t.state, ItemState::Ended(ending));
        assert_eq!(t.dead_since, None);
    }
    let prs = vec![pr("web", 1, PrState::Open, Ci::Passing)];
    let facts = Facts {
        worker: Worker::Failed,
        decisions: vec![decided(DecisionKind::RejectTodo, &prs)],
        ..reported(prs)
    };
    let mut board = tight(vec![released(Phase::ReviewShip)], 8);
    look(&mut board, &facts, NOW);
    assert_eq!(board.item("t").unwrap().phase(), Some(Phase::Todo));
    assert_eq!(state(&board), (Slot::Taken, None));
}

#[test]
fn a_hold_of_a_released_item_keeps_since_when_it_is_dead() {
    let mut board = tight(vec![released(Phase::Ci)], 8);
    let since = board.items[0].dead_since;
    assert!(board.items[0].hold());
    look(&mut board, &facts_of(Some(MARKS[1])), NOW);
    assert_eq!(state(&board), (Slot::OnHold, since));
}

/// R3: nobody but a restart brings such a worker back, and that one is refused while it waits.
#[test]
fn an_item_that_waits_for_room_is_released_at_once_when_its_worker_ends() {
    let waits = Slot::AfterHold { since: 50 };
    for (cause, slot) in [
        (BlockCause::WorkerFailed, Slot::Released),
        (BlockCause::WorkerStopped, Slot::Released),
        (BlockCause::WorkspaceLost, waits),
        (BlockCause::Unreachable, waits),
    ] {
        let mut board = tight(vec![item("t", Phase::Ci).slot(waits)], 8);
        look(&mut board, &facts_of(Some(cause)), 100);
        assert_eq!(state(&board), (slot, Some(100)), "{cause:?}");
        if slot == waits {
            assert_eq!(look(&mut board, &facts_of(Some(cause)), 5_000), []);
            assert_eq!(state(&board), (slot, Some(100)), "it takes nothing");
        }
    }
}

#[test]
fn a_worker_that_runs_again_clears_dead_since_and_waits_for_room() {
    let since = Slot::AfterHold { since: 7 };
    for (slot, then) in [
        (Slot::Taken, Slot::Taken),
        (Slot::Paused, Slot::Paused),
        (Slot::OnHold, Slot::OnHold),
        (since, since),
        (Slot::Released, Slot::AfterHold { since: NOW }),
    ] {
        let t = released(Phase::Ci).slot(slot).blocked(MARKS[0]);
        let mut board = tight(vec![t.clone()], 8);
        take_in(&mut board, &back(), NOW);
        assert_eq!(state(&board), (then, None));
        assert!(board.items[0].open().unwrap().blocks.is_empty());
        // Without its return the mark alone changes nothing.
        let mut board = tight(vec![t], 8);
        take_in(&mut board, &Facts::default(), NOW);
        assert_eq!(state(&board), (slot, Some(NOW - DEAD_SECS)));
    }
}

#[test]
fn a_mark_in_the_same_look_wins_over_the_return() {
    for cause in MARKS {
        let facts = Facts {
            back: true,
            ..facts_of(Some(cause))
        };
        let mut board = tight(vec![released(Phase::Ci)], 8);
        look(&mut board, &facts, NOW);
        assert_eq!(state(&board), (Slot::Released, Some(NOW - DEAD_SECS)));
        assert_eq!(board.items[0].open().unwrap().blocks, [cause].into());
    }
}

#[test]
fn a_worker_that_dies_after_its_return_is_dead_since_then() {
    let mut board = tight(vec![released(Phase::Ci)], 8);
    look(&mut board, &back(), 2_000);
    assert_eq!(state(&board), (Slot::Taken, None));
    look(&mut board, &facts_of(Some(MARKS[0])), 2_010);
    assert_eq!(state(&board), (Slot::Taken, Some(2_010)));
}

#[test]
fn a_return_takes_a_slot_only_with_room_and_before_new_items() {
    let holder = || item("h", Phase::Implement).at(1);
    let waits = Slot::AfterHold { since: NOW };
    let run = |others: Vec<Item>, cap| {
        let mut items = vec![released(Phase::Implement).at(9)];
        items.extend(others);
        let mut board = with_room(tight(items, cap), 5);
        look(&mut board, &back(), NOW);
        board
    };
    assert_eq!(state(&run(vec![], 1)).0, Slot::Taken);
    assert_eq!(state(&run(vec![holder()], 8)).0, waits, "the phase is full");
    let other = item("h", Phase::Plan).of("c1", super::tests::B);
    assert_eq!(state(&run(vec![other], 1)).0, waits, "the cap is reached");
    let next = item("n", Phase::Plan).wants(Phase::Implement, 1);
    let board = run(vec![next], 8);
    assert_eq!(state(&board).0, Slot::Taken);
    let next = board.item("n").unwrap();
    assert_eq!(next.phase(), Some(Phase::Plan), "it is behind the return");
}

#[test]
fn a_due_return_of_a_released_item_follows_the_rules_for_returns() {
    let facts = Facts {
        back: true,
        ..reported(vec![pr("web", 1, PrState::Open, Ci::Failing)])
    };
    let mut board = tight(vec![released(Phase::Ci), item("h", Phase::Implement)], 1);
    let project = board.limits.get_mut(A).unwrap();
    project.return_overflow = 1;
    let mut board = with_room(board, 5);
    look(&mut board, &facts, NOW);
    let t = board.item("t").unwrap();
    assert_eq!(t.phase(), Some(Phase::Implement));
    assert!(t.open().unwrap().holds_slot());
}

#[test]
fn an_approved_item_keeps_its_approval_over_the_release_and_the_return() {
    let prs = vec![pr("web", 1, PrState::Open, Ci::Passing)];
    let approved = |worker, back| Facts {
        worker,
        back,
        decisions: vec![decided(DecisionKind::Approve, &prs)],
        ..reported(prs.clone())
    };
    let mut board = tight(vec![released(Phase::ReviewShip)], 8);
    let dead = approved(Worker::Stopped, false);
    let seen = observe(&board, &board.items[0], &dead).unwrap();
    assert_eq!((seen.void, seen.want), (None, None));
    look(&mut board, &dead, NOW);
    assert_eq!(gate(&board, &board.items[0], &dead), Gate::Blocked);
    let again = approved(Worker::Running, true);
    look(&mut board, &again, NOW);
    let gate = gate(&board, &board.items[0], &again);
    assert!(matches!(gate, Gate::Merge { .. }), "{gate:?}");
}

/// Guards: both read whether the item holds a slot (FR-004).
#[test]
fn a_released_item_gets_no_review_reminder_and_is_not_ready_for_the_next() {
    let t = released(Phase::ReviewShip);
    let clock = ReviewClock {
        waited: 5,
        since: Some(100),
    };
    let stands = clock.tick(&t, 200);
    assert_eq!((stands.waited, stands.since), (105, None));
    let board = tight(vec![t.clone(), item("n", Phase::ReviewShip).after("t")], 8);
    assert!(!ready(&board, &board.items[1]));
}

// The machine of a worker (FR-018).

#[test]
fn a_shared_machine_marks_the_item_that_is_or_could_be_at_work() {
    let working = item("t", Phase::Implement);
    let idle = item("t", Phase::Ci);
    let away = |parked| Machine::Away { parked };
    let marked = |i: &Item| i.clone().blocked(BlockCause::Unreachable);
    let paused = working.clone().slot(Slot::Paused);
    let held = working.clone().slot(Slot::OnHold);
    let waits = working.clone().slot(Slot::AfterHold { since: 1 });
    for (name, t, machine, marks) in [
        ("answers", working.clone(), Machine::Answers, false),
        ("is back", marked(&working), Machine::Answers, false),
        ("unknown", working.clone(), Machine::Unknown, false),
        ("unknown, marked", marked(&idle), Machine::Unknown, true),
        ("runs", idle.clone(), away(false), true),
        ("runs on hold", held.clone(), away(false), true),
        ("parked, needed", working.clone(), away(true), true),
        ("parked, waits", waits, away(true), true),
        ("parked, released", released(Phase::Plan), away(true), true),
        ("parked, idle", idle.clone(), away(true), false),
        ("parked, paused", paused, away(true), false),
        ("parked, on hold", held, away(true), false),
        ("parked, marked", marked(&idle), away(true), true),
        ("todo", item("t", Phase::Todo), away(false), false),
    ] {
        let facts = Facts {
            machine,
            ..Facts::default()
        };
        let board = tight(vec![t], 8);
        let seen = observe(&board, &board.items[0], &facts).unwrap();
        let has = seen.blocks.contains(&BlockCause::Unreachable);
        assert_eq!(has, marks, "{name}");
    }
}

/// Its report waits for GitHub, so nobody needs its parked worker, whatever machine that is on.
#[test]
fn a_parked_worker_whose_report_was_not_read_is_not_marked_for_its_machine() {
    let mut facts = reported(vec![pr("web", 1, PrState::Open, Ci::Passing)]);
    facts.machine = Machine::Away { parked: true };
    facts.reported_at = Some(50);
    facts.prs[0].facts_at = 1;
    let before = PrEvidence {
        reviews: ["r1".to_owned()].into(),
        ..PrEvidence::default()
    };
    facts.evidence = Evidence([(facts.prs[0].key(), before)].into());
    let none = Facts {
        prs: vec![],
        ..facts.clone()
    };
    for (facts, judged, marks) in [
        (facts, Judged::Unread, false),
        (none, Judged::Accepted, true),
    ] {
        let board = tight(vec![item("t", Phase::Implement)], 8);
        let seen = observe(&board, &board.items[0], &facts).unwrap();
        assert_eq!(seen.judged, judged);
        let has = seen.blocks.contains(&BlockCause::Unreachable);
        assert_eq!(has, marks, "{judged:?}");
    }
}

#[test]
fn another_cause_of_a_dead_worker_takes_the_place_of_a_shared_machine() {
    let board = tight(vec![item("t", Phase::Ci).blocked(MARKS[3])], 8);
    for machine in [Machine::Away { parked: false }, Machine::Unknown] {
        for cause in [MARKS[0], MARKS[1], MARKS[2]] {
            let facts = Facts {
                machine,
                ..facts_of(Some(cause))
            };
            let seen = observe(&board, &board.items[0], &facts).unwrap();
            assert_eq!(seen.blocks, [cause].into());
        }
    }
}

#[test]
fn a_marked_item_needs_its_worker_for_the_work_it_would_do() {
    let needs = |i: Item| needs_worker(&i, Judged::Accepted);
    for cause in MARKS {
        assert!(needs(released(Phase::Plan).blocked(cause)));
        assert!(needs(item("t", Phase::Implement).blocked(cause)));
    }
    assert!(!needs(released(Phase::Ci)));
    assert!(!needs(released(Phase::Plan).wants(Phase::Implement, 1)));
    assert!(!needs(
        released(Phase::Implement).blocked(BlockCause::BounceLimit)
    ));
    assert!(!needs_worker(&released(Phase::Implement), Judged::Unread));
}
