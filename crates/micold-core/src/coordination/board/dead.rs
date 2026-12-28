//! Dead workers (#2904, data-model.md *Transitions*).

use std::collections::BTreeSet;

use super::approval::decided;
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
