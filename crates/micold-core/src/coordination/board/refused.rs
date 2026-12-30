//! A report that was refused for a missing step (#3061 FR-007): the task stays in IMPLEMENT as long as the
//! refusal stands, and what was reported beside it takes effect afterwards.

use super::tests::{item, pr, see, tight, With, A, NOW};
use super::*;

const REFUSED: &str = "b#2";

/// `a#7` in `state` with `ci`, reported at 10 and read since.
fn reported(state: PrState, ci: Ci) -> Facts {
    Facts {
        plan: true,
        reported_at: Some(10),
        prs: vec![pr("a", 7, state, ci)],
        ..Facts::default()
    }
}

fn refused(facts: &Facts) -> Facts {
    Facts {
        refused: [REFUSED.to_owned()].into(),
        ..facts.clone()
    }
}

/// What `facts` mean for a task in `phase`, with the refusal and once it ended.
fn both(phase: Phase, facts: &Facts) -> (Observation, Observation) {
    (see(phase, &refused(facts)), see(phase, facts))
}

#[test]
fn no_report_takes_a_task_to_ci_beside_a_refused_one() {
    for ci in [Ci::Passing, Ci::Pending, Ci::Failing] {
        let (held, free) = both(Phase::Implement, &reported(PrState::Open, ci));
        assert_eq!(held.want, None, "{ci:?}");
        assert_eq!(free.want, Some((Phase::Ci, MoveCause::Reported)), "{ci:?}");
        assert_eq!(held.judged, free.judged, "a report is judged as before");
    }
}

#[test]
fn a_task_does_not_end_by_itself_past_a_refused_report() {
    let merged = reported(PrState::Merged, Ci::Passing);
    let said_done = Facts {
        done: Some(Outcome::Succeeded),
        plan: true,
        ..Facts::default()
    };
    let last_part = Facts {
        evidence: Evidence::earlier_part(&["a#7".to_owned()]),
        ..said_done.clone()
    };
    for phase in [Phase::Plan, Phase::Implement] {
        for (facts, cause) in [
            (&merged, MoveCause::Merged),
            (&said_done, MoveCause::DoneWithoutPr),
            (&last_part, MoveCause::Merged),
        ] {
            let (held, free) = both(phase, facts);
            assert_eq!(held.ending, None, "{phase:?} {cause:?}");
            assert_eq!(free.ending, Some((Ending::Done, cause)), "{phase:?}");
        }
    }
}

#[test]
fn every_other_ending_and_every_other_move_stays() {
    let of = |change: fn(&mut Facts)| {
        let mut facts = reported(PrState::Open, Ci::Passing);
        change(&mut facts);
        both(Phase::Implement, &facts)
    };
    let (held, free) = of(|f| f.worker = Worker::Closed);
    assert_eq!(held.ending, Some((Ending::Failed, MoveCause::Closed)));
    assert_eq!(held.ending, free.ending);
    let (held, free) = of(|f| f.coordinator_removed = true);
    assert!(held.ending.is_some());
    assert_eq!(held.ending, free.ending);
    // One that would have ended as merged: nobody is left to report the refused one.
    let (held, _) = of(|f| (f.prs[0].state, f.coordinator_removed) = (PrState::Merged, true));
    assert_eq!(held.ending.unwrap().1, MoveCause::CoordinatorRemoved);
    let (held, free) = of(|f| f.plan_invalid = true);
    assert_eq!(held.want, Some((Phase::Plan, MoveCause::PlanInvalid)));
    assert_eq!(held.want, free.want);
    let planned = Facts {
        plan: true,
        ..Facts::default()
    };
    let (held, _) = both(Phase::Plan, &planned);
    assert_eq!(held.want, Some((Phase::Implement, MoveCause::Planned)));
}

#[test]
fn a_refusal_holds_nothing_in_ci_and_later() {
    for phase in [Phase::Ci, Phase::ReviewShip] {
        for state in [PrState::Open, PrState::Merged] {
            for ci in [Ci::Passing, Ci::Failing] {
                let (held, free) = both(phase, &reported(state, ci));
                assert_eq!(held, free, "{phase:?} {state:?} {ci:?}");
            }
        }
    }
}

#[test]
fn a_returned_task_is_told_what_is_still_wrong_beside_a_refused_report() {
    let mut facts = reported(PrState::Open, Ci::Failing);
    facts.evidence = Evidence(
        [(
            "a#7".to_owned(),
            PrEvidence {
                checks: [("h1".to_owned(), "t1".to_owned())].into(),
                ..PrEvidence::default()
            },
        )]
        .into(),
    );
    let (held, free) = both(Phase::Implement, &facts);
    assert_eq!(free.judged, Judged::StillFailed);
    assert_eq!((held.judged, held.want), (Judged::StillFailed, None));
}

#[test]
fn a_held_task_leaves_the_place_in_ci_to_another_one() {
    let mut board = tight(
        vec![
            item("held", Phase::Implement),
            item("next", Phase::Implement).of("c2", A),
        ],
        9,
    );
    board.limits.get_mut(A).unwrap().implement = 2;
    let facts = reported(PrState::Open, Ci::Pending);
    let look = |board: &mut Board, id: &str, facts: &Facts, now| {
        let seen = observe(board, board.item(id).unwrap(), facts).unwrap();
        absorb(board, id, &seen, now);
    };
    look(&mut board, "held", &refused(&facts), NOW);
    look(&mut board, "next", &facts, NOW + 1);
    settle(&mut board, NOW + 1);
    let phase = |board: &Board, id: &str| board.item(id).unwrap().phase();
    assert_eq!(phase(&board, "held"), Some(Phase::Implement));
    assert_eq!(phase(&board, "next"), Some(Phase::Ci));
    // The refusal ended: it waits for the place, and gets it.
    look(&mut board, "held", &facts, NOW + 2);
    settle(&mut board, NOW + 2);
    assert_eq!(phase(&board, "held"), Some(Phase::Implement));
    board.items.retain(|i| i.id == "held");
    settle(&mut board, NOW + 3);
    assert_eq!(phase(&board, "held"), Some(Phase::Ci));
}

#[test]
fn a_part_that_is_over_is_handed_over_beside_a_refused_report() {
    let facts = Facts {
        more_follows: true,
        ..reported(PrState::Merged, Ci::Passing)
    };
    let (held, free) = both(Phase::Implement, &facts);
    assert_eq!(
        (&held.part, &free.part),
        (&vec!["a#7".to_owned()], &held.part)
    );
    assert_eq!((held.want, held.ending), (None, None));
    // Its report is used up: the task waits for that of the refused one.
    let handed = Facts {
        reported_at: None,
        more_follows: false,
        evidence: Evidence::earlier_part(&held.part),
        ..facts
    };
    let (held, free) = both(Phase::Implement, &handed);
    assert_eq!((held.want, held.ending), (None, None));
    assert_eq!((free.want, free.ending), (None, None));
}
