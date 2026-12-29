//! Tasks on hold (#2956, data-model.md *State of a hold* and *`observe` and `absorb`*).

use std::collections::BTreeSet;

use super::approval::decided;
use super::tests::{item, pr, reported, tight, With, A, NOW};
use super::*;

const BACK: Slot = Slot::AfterHold { since: 500 };

/// `board` with a look at the host room: machine `m` has `free` places, and every task needs one.
fn with_room(mut board: Board, free: u32) -> Board {
    let machine = Pool::Machine("m".into());
    let need = HostNeed::OneOf([machine.clone()].into());
    let room = PoolRoom {
        free,
        ..PoolRoom::default()
    };
    board.rooms = Some(Rooms {
        fresh: true,
        pools: [(machine, room)].into(),
        needs: board
            .items
            .iter()
            .map(|i| (i.id.clone(), need.clone()))
            .collect(),
        running: ["c1".to_owned()].into(),
        ..Rooms::default()
    });
    board
}

fn failing() -> Facts {
    reported(vec![pr("web", 1, PrState::Open, Ci::Failing)])
}

fn passing() -> Facts {
    reported(vec![pr("web", 1, PrState::Open, Ci::Passing)])
}

/// One look at `t` with `facts`, and what the board makes of it.
fn look(board: &mut Board, facts: &Facts) -> Vec<Change> {
    let seen = observe(board, board.item("t").unwrap(), facts).unwrap();
    let mut changes: Vec<Change> = absorb(board, "t", &seen, NOW).into_iter().collect();
    changes.extend(settle(board, NOW));
    changes
}

fn slot(board: &Board) -> (Phase, Slot) {
    let open = board.item("t").unwrap().open().unwrap();
    (open.phase, open.slot)
}

// The state of a hold.

#[test]
fn a_hold_frees_the_slot_and_keeps_everything_else() {
    for from in [Slot::Taken, Slot::Paused, BACK] {
        let mut t = item("t", Phase::Ci)
            .wants(Phase::ReviewShip, 7)
            .blocked(BlockCause::Question)
            .at(3)
            .first(4)
            .slot(from);
        t.bounces = 2;
        let before = t.clone();
        assert!(t.hold());
        let (open, was) = (t.open().unwrap(), before.open().unwrap());
        assert_eq!((open.slot, t.first), (Slot::OnHold, None));
        assert_eq!((open.want, &open.blocks), (was.want, &was.blocks));
        assert_eq!((t.position, t.bounces), (3, 2));
        assert_eq!((open.phase, open.since), (was.phase, was.since));
    }
}

#[test]
fn a_second_hold_and_a_resume_without_one_change_nothing() {
    let mut t = item("t", Phase::Plan).slot(Slot::OnHold);
    let before = t.clone();
    assert!(!t.hold());
    assert_eq!(t, before);
    for slot in [Slot::Taken, Slot::Paused, BACK] {
        let mut t = item("t", Phase::ReviewShip).slot(slot);
        let before = t.clone();
        assert!(!t.resume(NOW));
        assert_eq!(t, before);
    }
    let mut over = Item::new("t", "c1", A, ItemState::Ended(Ending::Done));
    assert!(!over.hold() && !over.resume(NOW));
}

#[test]
fn a_resume_waits_for_room_and_in_todo_needs_none() {
    for (phase, slot) in [
        (Phase::Todo, Slot::Taken),
        (Phase::Plan, Slot::AfterHold { since: NOW }),
        (Phase::ReviewShip, Slot::AfterHold { since: NOW }),
    ] {
        let mut t = item("t", phase).slot(Slot::OnHold);
        assert!(t.resume(NOW));
        assert_eq!(t.open().unwrap().slot, slot, "{phase:?}");
    }
}

#[test]
fn a_held_item_is_in_no_count_and_nothing_moves_it() {
    let held = item("t", Phase::Ci)
        .wants(Phase::ReviewShip, 1)
        .slot(Slot::OnHold);
    let mut board = with_room(tight(vec![held], 8), 5);
    assert_eq!(Occupancy::of(&board).count(A, Phase::Ci), 0);
    let before = board.clone();
    assert_eq!(settle(&mut board, NOW), []);
    assert_eq!(board, before);
}

#[test]
fn a_held_item_that_is_rejected_to_todo_stays_on_hold_there() {
    let facts = Facts {
        decisions: vec![decided(DecisionKind::RejectTodo, &passing().prs)],
        ..passing()
    };
    let held = item("t", Phase::ReviewShip).slot(Slot::OnHold);
    let mut board = tight(vec![held], 8);
    look(&mut board, &facts);
    assert_eq!(slot(&board), (Phase::Todo, Slot::OnHold));
    let start = start_check(&board, "c1", "t", &[A.into()], Phase::Plan);
    assert_eq!(start, Err(StartRefusal::OnHold));
}

#[test]
fn a_held_item_ends_by_an_order_or_a_merge_but_not_by_its_worker() {
    let ending = |phase, slot, facts: &Facts| {
        let board = tight(vec![item("t", phase).slot(slot)], 8);
        observe(&board, &board.items[0], facts).unwrap().ending
    };
    let done = Facts {
        done: Some(Outcome::Succeeded),
        ..Facts::default()
    };
    let without_pr = Some((Ending::Done, MoveCause::DoneWithoutPr));
    assert_eq!(ending(Phase::Implement, Slot::OnHold, &done), None);
    assert_eq!(ending(Phase::Implement, BACK, &done), without_pr);
    let merged = reported(vec![pr("web", 1, PrState::Merged, Ci::Passing)]);
    let closed = Facts {
        worker: Worker::Closed,
        ..Facts::default()
    };
    let removed = Facts {
        coordinator_removed: true,
        ..Facts::default()
    };
    let rejected = Facts {
        decisions: vec![decided(DecisionKind::RejectClose, &passing().prs)],
        ..passing()
    };
    for (facts, cause) in [
        (closed, MoveCause::Closed),
        (removed, MoveCause::CoordinatorRemoved),
        (rejected, MoveCause::Rejected),
    ] {
        let end = ending(Phase::ReviewShip, Slot::OnHold, &facts);
        assert_eq!(end.map(|e| e.1), Some(cause));
    }
    // A merge does not end it: it goes to HANDOFF, held or not (#3159).
    let board = tight(vec![item("t", Phase::ReviewShip).slot(Slot::OnHold)], 8);
    let seen = observe(&board, &board.items[0], &merged).unwrap();
    assert_eq!(seen.want, Some((Phase::Handoff, MoveCause::Merged)));
}

// What is seen during a hold (FR-008, FR-011).

#[test]
fn a_failure_during_the_hold_counts_once_as_the_item_enters_implement() {
    let mut board = with_room(tight(vec![item("t", Phase::Ci).slot(Slot::OnHold)], 8), 0);
    for _ in 0..2 {
        assert_eq!(look(&mut board, &failing()), []);
    }
    let t = board.item("t").unwrap();
    assert_eq!(t.bounces, 0);
    let want = t.open().unwrap().want.map(|w| (w.to, w.cause));
    assert_eq!(want, Some((Phase::Implement, MoveCause::ChecksFailed)));
    let shown = wait_cause(&board, t, Checks::Failed);
    assert_eq!(shown, Some(WaitCause::ChecksFailed));

    board.items[0].resume(NOW);
    assert_eq!(look(&mut board, &failing()), [], "no room on its machine");
    let t = board.item("t").unwrap();
    assert_eq!(t.bounces, 0);
    assert_eq!(
        wait_cause(&board, t, Checks::Failed),
        Some(WaitCause::Machine)
    );
    let mut board = with_room(board, 1);
    look(&mut board, &failing());
    assert_eq!(slot(&board), (Phase::Implement, Slot::Taken));
    assert_eq!(board.items[0].bounces, 1);
    let rooms = board.rooms.unwrap();
    let room = &rooms.pools[&Pool::Machine("m".into())];
    assert_eq!((room.free, room.holders.contains("t")), (0, true));
}

#[test]
fn a_green_run_after_the_failure_replaces_it() {
    let mut t = item("t", Phase::Ci).slot(Slot::OnHold);
    t.bounces = 1;
    let mut board = with_room(tight(vec![t], 8), 1);
    look(&mut board, &failing());
    look(&mut board, &passing());
    assert_eq!(board.items[0].bounces, 1, "nothing counts during the hold");
    board.items[0].resume(NOW);
    look(&mut board, &passing());
    assert_eq!(slot(&board), (Phase::ReviewShip, Slot::Taken));
    assert_eq!(board.items[0].bounces, 0);
}

#[test]
fn green_checks_do_not_lift_the_bounce_limit_during_the_hold() {
    let mut t = item("t", Phase::Ci)
        .blocked(BlockCause::BounceLimit)
        .slot(Slot::OnHold);
    t.bounces = 3;
    let mut board = tight(vec![t], 8);
    look(&mut board, &passing());
    let blocks = |board: &Board| board.items[0].open().unwrap().blocks.clone();
    assert_eq!(blocks(&board), [BlockCause::BounceLimit].into());
    assert_eq!(board.items[0].bounces, 3);
    // The user's answer resets the count, which ends the mark.
    board.items[0].bounces = 0;
    look(&mut board, &passing());
    assert_eq!(blocks(&board), BTreeSet::new());
    assert_eq!(slot(&board), (Phase::Ci, Slot::OnHold));
}

#[test]
fn an_approval_is_not_void_during_the_hold_and_is_after_it() {
    let new_commit = Facts {
        decisions: vec![decided(DecisionKind::Approve, &passing().prs)],
        ..reported(vec![PrFacts {
            head: "h2".into(),
            ..pr("web", 1, PrState::Open, Ci::Passing)
        }])
    };
    for (slot, void) in [
        (Slot::OnHold, None),
        (BACK, Some(MoveCause::NewHead)),
        (Slot::Taken, Some(MoveCause::NewHead)),
    ] {
        let board = tight(vec![item("t", Phase::ReviewShip).slot(slot)], 8);
        let seen = observe(&board, &board.items[0], &new_commit).unwrap();
        assert_eq!(seen.void, void, "{slot:?}");
    }
}

// The gate, the session, the counts.

#[test]
fn nothing_merges_without_a_slot_and_a_sent_merge_is_read_to_its_end() {
    let approved = Facts {
        decisions: vec![decided(DecisionKind::Approve, &passing().prs)],
        ..passing()
    };
    let at = |slot, facts: &Facts| {
        let board = tight(vec![item("t", Phase::ReviewShip).slot(slot)], 8);
        gate(&board, &board.items[0], facts)
    };
    assert_eq!(at(Slot::OnHold, &approved), Gate::OnHold);
    assert_eq!(at(Slot::OnHold, &passing()), Gate::OnHold);
    assert_eq!(at(BACK, &approved), Gate::NoSlot);
    assert_eq!(at(BACK, &passing()), Gate::NoSlot);
    assert!(matches!(at(Slot::Taken, &approved), Gate::Merge { .. }));
    let mut sent = approved;
    sent.decisions[0].merging = true;
    assert_eq!(at(Slot::OnHold, &sent), Gate::Merging);
}

#[test]
fn the_review_clock_stands_on_hold_and_until_there_is_a_slot() {
    let started = ReviewClock::default().tick(&item("t", Phase::ReviewShip), 100);
    let held = started.tick(&item("t", Phase::ReviewShip).slot(Slot::OnHold), 150);
    let waits = held.tick(&item("t", Phase::ReviewShip).slot(BACK), 900);
    assert_eq!((waits.waited, waits.since), (50, None));
    let on = waits.tick(&item("t", Phase::ReviewShip), 1_000);
    assert_eq!(on.seconds(1_010), 60);
}

#[test]
fn only_an_item_with_a_slot_has_a_session_and_counts_as_waiting_in_plan() {
    let planned = |slot| item("t", Phase::Plan).wants(Phase::Implement, 1).slot(slot);
    let count =
        |slot| crate::coordination::queue::waiting_in_plan(&tight(vec![planned(slot)], 8), A);
    assert_eq!(
        (count(Slot::Taken), count(Slot::OnHold), count(BACK)),
        (1, 0, 0)
    );
    for slot in [Slot::OnHold, BACK] {
        let working = item("t", Phase::Implement).slot(slot);
        assert!(!wants_session(&working, Judged::Accepted), "{slot:?}");
    }
}

#[test]
fn a_dependent_waits_for_a_held_item_and_names_the_hold() {
    let board = |dep: Phase, phase: Phase| {
        tight(
            vec![
                item("a", dep).slot(Slot::OnHold),
                item("t", phase).after("a"),
            ],
            8,
        )
    };
    let cause = |b: &Board| wait_cause(b, b.item("t").unwrap(), Checks::Pending);
    let named = Some(WaitCause::OnHoldDependency);
    assert_eq!(cause(&board(Phase::Implement, Phase::Todo)), named);
    let review = board(Phase::ReviewShip, Phase::ReviewShip);
    assert!(!ready(&review, review.item("t").unwrap()));
    assert_eq!(cause(&review), named);
}

// After the resume (FR-011, FR-014, FR-035).

#[test]
fn a_resumed_item_takes_its_slot_below_the_limit_only() {
    let resumed = item("t", Phase::Implement).slot(BACK);
    let mut board = with_room(tight(vec![resumed, item("o", Phase::Implement)], 8), 2);
    assert_eq!(settle(&mut board, NOW), []);
    let cause = wait_cause(&board, &board.items[0], Checks::NotReported);
    let (phase, position) = (Phase::Implement, Some(1));
    assert_eq!(cause, Some(WaitCause::Phase { phase, position }));
    board.items[1].state = ItemState::Ended(Ending::Done);
    settle(&mut board, NOW);
    assert_eq!(slot(&board), (Phase::Implement, Slot::Taken));
}

#[test]
fn a_resumed_item_stays_below_the_cap_over_all_projects_unless_it_returns() {
    let other = item("o", Phase::Plan).of("c1", super::tests::B);
    let resumed = item("t", Phase::Plan).slot(BACK);
    let mut board = with_room(tight(vec![resumed, other.clone()], 1), 2);
    assert_eq!(settle(&mut board, NOW), []);
    let mut back = item("t", Phase::Ci).slot(BACK);
    back.open_mut().unwrap().want = Some(Want {
        to: Phase::Implement,
        cause: MoveCause::ChecksFailed,
        since: 1,
    });
    let mut board = with_room(tight(vec![back, other], 1), 2);
    settle(&mut board, NOW);
    assert_eq!(slot(&board), (Phase::Implement, Slot::Taken));
}

#[test]
fn a_resumed_item_without_work_for_its_worker_needs_no_host_room() {
    let mut board = with_room(tight(vec![item("t", Phase::Ci).slot(BACK)], 8), 0);
    settle(&mut board, NOW);
    assert_eq!(slot(&board), (Phase::Ci, Slot::Taken));
    // Its report waits for a read: the worker has nothing to do either.
    let mut unread = item("t", Phase::Implement).slot(BACK);
    unread.judged = Judged::Unread;
    let mut board = with_room(tight(vec![unread], 8), 0);
    settle(&mut board, NOW);
    assert_eq!(slot(&board), (Phase::Implement, Slot::Taken));
}

#[test]
fn a_resumed_item_that_waits_only_for_its_dependency_is_paused() {
    let mut board = with_room(
        tight(
            vec![
                item("a", Phase::Implement),
                item("t", Phase::ReviewShip).after("a").slot(BACK),
            ],
            8,
        ),
        1,
    );
    assert_eq!(settle(&mut board, NOW), []);
    assert_eq!(slot(&board), (Phase::ReviewShip, Slot::Paused));
}

#[test]
fn a_blocked_resumed_item_takes_no_room_not_even_to_return() {
    let resumed = item("t", Phase::Implement)
        .blocked(BlockCause::Question)
        .slot(BACK);
    let mut back = item("t", Phase::Ci)
        .blocked(BlockCause::WorkspaceLost)
        .slot(BACK);
    back.open_mut().unwrap().want = Some(Want {
        to: Phase::Implement,
        cause: MoveCause::ChecksFailed,
        since: 1,
    });
    for t in [resumed, back] {
        let mut board = with_room(tight(vec![t], 8), 5);
        let before = board.clone();
        assert_eq!(settle(&mut board, NOW), []);
        assert_eq!(board, before);
    }
}

#[test]
fn host_room_is_given_only_in_the_transaction_that_looked() {
    let resumed = || tight(vec![item("t", Phase::Implement).slot(BACK)], 8);
    let mut stale = with_room(resumed(), 5);
    stale.rooms.as_mut().unwrap().fresh = false;
    let mut away = with_room(resumed(), 5);
    let needs = &mut away.rooms.as_mut().unwrap().needs;
    needs.insert("t".into(), HostNeed::Unreachable);
    let mut unseen = with_room(resumed(), 5);
    unseen.rooms.as_mut().unwrap().needs.clear();
    for mut board in [stale, away, unseen, resumed()] {
        assert_eq!(settle(&mut board, NOW), []);
        let cause = wait_cause(&board, &board.items[0], Checks::NotReported);
        assert_eq!(cause, Some(WaitCause::Machine));
    }
}
