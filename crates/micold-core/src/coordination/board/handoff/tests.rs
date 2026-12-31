use super::super::tests::{item, pr, reported, tight};
use super::super::*;
use super::*;

fn merged_pr(number: u64) -> PrFacts {
    pr("web", number, PrState::Merged, Ci::None)
}

/// A task with a flow, whose worker can be asked.
fn asked(facts: Facts) -> Facts {
    Facts {
        hands_off: true,
        ..facts
    }
}

fn answers(changes: &[&str]) -> Handoff {
    Handoff {
        prs_merged: true,
        changes_needed: changes.iter().map(|c| (*c).to_owned()).collect(),
        issue: IssueAnswer::Closed,
        remaining: Vec::new(),
    }
}

/// Puts `facts` into a board of one item in `phase` and applies what they mean.
fn run(board: &mut Board, facts: &Facts) -> Option<Change> {
    let seen = observe(board, &board.items[0], facts).unwrap();
    absorb(board, "t", &seen, 100)
}

fn board(phase: Phase) -> Board {
    tight(vec![item("t", phase)], 8)
}

fn moved(change: Option<Change>) -> Option<(Phase, MoveCause)> {
    match change? {
        Change::Moved { to, cause, .. } => Some((to, cause)),
        _ => None,
    }
}

#[test]
fn a_merge_moves_a_started_item_to_handoff_at_once() {
    for phase in [Phase::Plan, Phase::Implement, Phase::Ci, Phase::ReviewShip] {
        let mut board = board(phase);
        let change = run(&mut board, &asked(reported(vec![merged_pr(1)])));
        assert_eq!(
            moved(change),
            Some((Phase::Handoff, MoveCause::Merged)),
            "{phase:?}"
        );
        assert_eq!(board.items[0].phase(), Some(Phase::Handoff));
    }
}

#[test]
fn a_blocked_or_waiting_item_is_moved_too() {
    let mut board = board(Phase::ReviewShip);
    let open = board.items[0].open_mut().unwrap();
    open.blocks.insert(BlockCause::GoAhead);
    open.slot = Slot::Paused;
    run(&mut board, &asked(reported(vec![merged_pr(1)])));
    let open = board.items[0].open().unwrap();
    assert_eq!((open.phase, open.holds_slot()), (Phase::Handoff, true));
}

#[test]
fn a_merged_item_with_nobody_to_ask_is_done() {
    for facts in [
        Facts {
            worker: Worker::Closed,
            ..asked(reported(vec![merged_pr(1)]))
        },
        Facts {
            coordinator_removed: true,
            ..asked(reported(vec![merged_pr(1)]))
        },
        Facts {
            no_unit: true,
            ..asked(reported(vec![merged_pr(1)]))
        },
    ] {
        for phase in [Phase::Ci, Phase::Handoff] {
            let mut board = board(phase);
            run(&mut board, &facts);
            assert_eq!(
                board.items[0].state,
                ItemState::Ended(Ending::Done),
                "{phase:?}"
            );
        }
    }
}

#[test]
fn handoff_ends_with_the_report_and_not_before() {
    let mut board = board(Phase::Handoff);
    let mut facts = Facts {
        done: Some(Outcome::Succeeded),
        evidence: handed(&reported(vec![merged_pr(1)])),
        ..asked(reported(vec![merged_pr(1)]))
    };
    assert_eq!(run(&mut board, &facts), None);
    assert_eq!(board.items[0].phase(), Some(Phase::Handoff));

    facts.handoff = Some(answers(&[]));
    let seen = observe(&board, &board.items[0], &facts).unwrap();
    assert_eq!(seen.ending, Some((Ending::Done, MoveCause::HandedOff)));
}

#[test]
fn work_left_returns_it_to_implement_and_the_old_merge_keeps_it_there() {
    let mut board = board(Phase::Handoff);
    let mut facts = Facts {
        handoff: Some(answers(&["the docs"])),
        evidence: handed(&reported(vec![merged_pr(1)])),
        reported_at: Some(10),
        prs: vec![merged_pr(1)],
        hands_off: true,
        ..Facts::default()
    };
    let seen = observe(&board, &board.items[0], &facts).unwrap();
    assert_eq!(seen.want, Some((Phase::Implement, MoveCause::WorkLeft)));

    board.items[0].enter(Phase::Implement, 100);
    facts.handoff = None;
    facts.reported_at = None;
    assert_eq!(run(&mut board, &facts), None);
    assert_eq!(board.items[0].phase(), Some(Phase::Implement));

    // A new pull request that merges is handed off again.
    facts.prs.push(merged_pr(2));
    assert_eq!(
        moved(run(&mut board, &facts)),
        Some((Phase::Handoff, MoveCause::Merged))
    );
}

#[test]
fn a_returned_item_whose_worker_reports_success_is_handed_off_again() {
    let mut board = board(Phase::Implement);
    let facts = Facts {
        done: Some(Outcome::Succeeded),
        evidence: handed(&reported(vec![merged_pr(1)])),
        ..asked(reported(vec![merged_pr(1)]))
    };
    assert_eq!(
        moved(run(&mut board, &facts)),
        Some((Phase::Handoff, MoveCause::Merged))
    );
}

#[test]
fn a_success_without_a_pull_request_is_handed_off_and_a_given_up_hand_off_ends_it() {
    let mut board = board(Phase::Implement);
    let mut facts = asked(Facts {
        done: Some(Outcome::Succeeded),
        ..Facts::default()
    });
    assert_eq!(
        moved(run(&mut board, &facts)),
        Some((Phase::Handoff, MoveCause::DoneWithoutPr))
    );
    assert_eq!(run(&mut board, &facts), None);
    facts.handoff_over = true;
    run(&mut board, &facts);
    assert_eq!(board.items[0].state, ItemState::Ended(Ending::Done));
}

#[test]
fn a_failed_worker_marks_the_item_and_does_not_end_it() {
    let mut board = board(Phase::Handoff);
    let facts = Facts {
        worker: Worker::Failed,
        ..asked(reported(vec![merged_pr(1)]))
    };
    run(&mut board, &facts);
    let open = board.items[0].open().unwrap();
    assert!(open.blocks.contains(&BlockCause::WorkerFailed));
}

#[test]
fn handoff_has_no_limit_and_the_hand_off_brings_its_worker() {
    assert_eq!(Limits::default().of(Phase::Handoff), None);
    let it = item("t", Phase::Handoff);
    assert!(!wants_session(&it, Judged::Accepted));
}

#[test]
fn a_report_that_contradicts_itself_or_the_reads_is_refused() {
    let ok = answers(&[]);
    assert_eq!(ok.contradiction(false), None);
    assert!(ok.contradiction(true).is_some());
    let unmerged = Handoff {
        prs_merged: false,
        ..answers(&[])
    };
    assert!(unmerged.contradiction(false).is_some());
    let open = Handoff {
        issue: IssueAnswer::Open,
        ..answers(&[])
    };
    assert!(open.contradiction(false).is_some());
    assert!(answers(&["  "]).contradiction(false).is_some());
}

#[test]
fn the_report_reads_as_text() {
    let report = Handoff {
        remaining: vec!["#9 follow-up".into()],
        ..answers(&["the docs"])
    };
    assert_eq!(
        report.text(),
        "Handoff: pull requests merged: yes; issue: closed.\nChanges needed:\n- the docs\n\
         Remaining:\n- #9 follow-up"
    );
}
