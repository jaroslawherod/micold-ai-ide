//! The tables of the approval gate (#2814 M3): decisions, the hold of a merge, what voids an
//! approval, the merge conditions with the table of FR-049, and the reminder.

use super::tests::{ended, item, pr, reported, tight, With, NOW};
use super::*;

fn green() -> PrFacts {
    pr("web", 1, PrState::Open, Ci::Passing)
}

pub(super) fn decided(kind: DecisionKind, prs: &[PrFacts]) -> Decision {
    Decision {
        id: "d1".into(),
        kind,
        open: true,
        merging: false,
        heads: prs
            .iter()
            .map(|pr| DecidedPr {
                repository: pr.repository.clone(),
                number: pr.number,
                head: pr.head.clone(),
                result: None,
                result_at: None,
                reason: None,
                refused_facts: None,
                ready: None,
                tries: None,
            })
            .collect(),
    }
}

/// Facts of an item with `prs` that the owner approved as they are.
fn approved(prs: Vec<PrFacts>) -> Facts {
    let decision = decided(DecisionKind::Approve, &prs);
    Facts {
        decisions: vec![decision],
        ..reported(prs)
    }
}

fn seen(facts: &Facts) -> Observation {
    let board = tight(vec![item("t", Phase::ReviewShip)], 8);
    observe(&board, &board.items[0], facts).unwrap()
}

fn gate_of(facts: &Facts) -> Gate {
    let board = tight(vec![item("t", Phase::ReviewShip)], 8);
    gate(&board, &board.items[0], facts)
}

fn merge_of(repository: &str, number: u64) -> Gate {
    Gate::Merge {
        repository: repository.into(),
        number,
        head: "h1".into(),
    }
}

// The decision rows of FR-006.

#[test]
fn a_decision_moves_or_ends_the_item() {
    let of = |kind| {
        let facts = Facts {
            decisions: vec![decided(kind, &[green()])],
            ..reported(vec![green()])
        };
        let seen = seen(&facts);
        (seen.want, seen.ending)
    };
    assert_eq!(of(DecisionKind::Approve), (None, None));
    assert_eq!(
        of(DecisionKind::Changes),
        (Some((Phase::Implement, MoveCause::ChangesRequested)), None)
    );
    assert_eq!(
        of(DecisionKind::RejectTodo),
        (Some((Phase::Todo, MoveCause::RejectedToTodo)), None)
    );
    assert_eq!(
        of(DecisionKind::RejectClose),
        (None, Some((Ending::Rejected, MoveCause::Rejected)))
    );
}

#[test]
fn a_decision_goes_before_a_new_commit_and_a_closed_one_does_nothing() {
    let mut pushed = green();
    pushed.head = "h2".into();
    let mut facts = Facts {
        decisions: vec![decided(DecisionKind::Changes, &[green()])],
        ..reported(vec![pushed])
    };
    let changes = Some((Phase::Implement, MoveCause::ChangesRequested));
    assert_eq!(seen(&facts).want, changes);
    facts.decisions[0].open = false;
    assert_eq!(seen(&facts).want, None);
}

#[test]
fn an_item_sent_back_to_todo_moves_though_it_is_blocked_and_every_phase_is_full() {
    let mut item = item("t", Phase::ReviewShip).blocked(BlockCause::WorkerStopped);
    item.open_mut().unwrap().want = Some(Want {
        to: Phase::Todo,
        cause: MoveCause::RejectedToTodo,
        since: NOW,
    });
    let mut board = tight(vec![item], 1);
    settle(&mut board, NOW);
    assert_eq!(board.items[0].phase(), Some(Phase::Todo));
}

// The hold (FR-042).

#[test]
fn nothing_moves_ends_or_voids_an_item_while_a_merge_is_under_way() {
    let mut failed = green();
    failed.ci = Ci::Failing;
    let mut pushed = green();
    pushed.head = "h2".into();
    let mut merged = green();
    merged.state = PrState::Merged;
    for pr in [failed, pushed, merged] {
        let mut facts = approved(vec![green()]);
        facts.prs = vec![pr];
        facts.decisions[0].merging = true;
        facts.worker = Worker::Closed;
        facts.coordinator_removed = true;
        let held = seen(&facts);
        assert_eq!((held.want, held.ending, held.void), (None, None, None));
        assert_eq!(gate_of(&facts), Gate::Merging);
        facts.decisions[0].merging = false;
        assert!(seen(&facts).ending.is_some(), "applied after the hold");
    }
}

// What voids an approval (FR-042).

#[test]
fn an_approval_is_void_once_the_item_has_to_leave() {
    let mut failed = green();
    failed.ci = Ci::Failing;
    let mut pushed = green();
    pushed.head = "h2".into();
    let mut asked = green();
    asked.changes_review = Some("r1".into());
    let mut conflict = green();
    conflict.conflict = true;
    let mut behind = green();
    behind.behind = true;
    for (pr, to, cause) in [
        (failed, Phase::Implement, MoveCause::ChecksFailed),
        (pushed, Phase::Ci, MoveCause::NewHead),
        (asked, Phase::Implement, MoveCause::ChangesRequested),
        (conflict, Phase::Implement, MoveCause::Conflict),
        (behind, Phase::Implement, MoveCause::Behind),
    ] {
        let mut facts = approved(vec![green()]);
        facts.prs = vec![pr];
        let left = seen(&facts);
        assert_eq!(left.want, Some((to, cause)));
        assert_eq!(left.void, Some(cause));
        assert_eq!(gate_of(&facts), Gate::Closed);
    }
    let mut again = green();
    again.ci = Ci::Pending;
    let mut facts = approved(vec![green()]);
    facts.prs = vec![again];
    assert_eq!((seen(&facts).want, seen(&facts).void), (None, None));
    assert_eq!(gate_of(&facts), Gate::Checks);
}

#[test]
fn a_pull_request_the_owner_did_not_see_is_a_new_commit() {
    let mut facts = approved(vec![green()]);
    facts.prs.push(pr("api", 2, PrState::Open, Ci::Passing));
    assert_eq!(seen(&facts).want, Some((Phase::Ci, MoveCause::NewHead)));
}

#[test]
fn a_known_conflict_returns_an_approved_item_once_per_approval() {
    let mut conflict = green();
    conflict.conflict = true;
    let mut facts = reported(vec![conflict.clone()]);
    facts.evidence = seen(&facts).evidence;
    assert_eq!(seen(&facts).want, None, "it returned the item before");
    facts.decisions = vec![decided(DecisionKind::Approve, &[conflict])];
    let left = seen(&facts);
    assert_eq!(left.want, Some((Phase::Implement, MoveCause::Conflict)));
    facts.evidence.add(left.evidence);
    assert_eq!(seen(&facts).want, None);
    assert_eq!(gate_of(&facts), Gate::GithubRule);
    facts.decisions[0].id = "d2".into();
    assert!(seen(&facts).want.is_some(), "the next approval");
}

#[test]
fn a_failed_request_waits_twice_as_long_each_time_up_to_an_hour() {
    let mut tries = None;
    let mut waits = Vec::new();
    for _ in 0..12 {
        let failed = Tries::failed(tries, NOW);
        let wait = (0..).find(|wait| failed.is_due(NOW + wait)).unwrap();
        waits.push(wait);
        tries = Some(failed);
    }
    assert_eq!(waits[..4], [10, 20, 40, 80]);
    assert_eq!(waits[8..], [2560, 3600, 3600, 3600]);
    assert!(Tries {
        count: u32::MAX,
        at: 0
    }
    .is_due(3600));
    let ahead = Tries {
        count: 12,
        at: NOW + 3600,
    };
    assert!(ahead.is_due(NOW), "the clock went back");
}

// The merge conditions (FR-043, FR-044) and the table of FR-049.

#[test]
fn the_setting_and_the_rule_of_github_make_the_four_rows() {
    let row = |off: bool, rule: bool, approve: bool| {
        let mut pr = green();
        pr.review_required = rule;
        let mut facts = if approve {
            approved(vec![pr])
        } else {
            reported(vec![pr])
        };
        facts.approval_off = off;
        gate_of(&facts)
    };
    let merge = merge_of("web", 1);
    assert_eq!(row(false, false, false), Gate::Decision);
    assert_eq!(row(false, false, true), merge);
    assert_eq!(row(false, true, false), Gate::Decision);
    assert_eq!(row(false, true, true), Gate::GithubReview);
    assert_eq!(row(true, true, false), Gate::GithubReview);
    assert_eq!(row(true, false, false), merge);
}

#[test]
fn each_condition_holds_the_merge_with_the_setting_on_and_off() {
    let with = |change: &dyn Fn(&mut PrFacts)| {
        let mut pr = green();
        change(&mut pr);
        pr
    };
    let rows = [
        (with(&|p| p.ci = Ci::Pending), Gate::Checks),
        (with(&|p| p.ci = Ci::None), Gate::NoChecks),
        (with(&|p| p.facts_at = 5), Gate::Checks),
        (
            with(&|p| {
                p.ci = Ci::Unknown;
                p.reason = Some(CiReason::RateLimited);
            }),
            Gate::Unreadable(CiReason::RateLimited),
        ),
        (with(&|p| p.rule_blocks = true), Gate::GithubRule),
        (with(&|p| p.rules_unknown = true), Gate::GithubRule),
        (
            with(&|p| (p.draft, p.rules_unknown) = (true, true)),
            Gate::GithubRule,
        ),
        // GitHub calls every draft blocked.
        (
            with(&|p| (p.draft, p.rule_blocks) = (true, true)),
            Gate::Draft { pr: "web#1".into() },
        ),
        (
            with(&|p| (p.draft, p.review_required) = (true, true)),
            Gate::GithubReview,
        ),
        (
            with(&|p| p.draft = true),
            Gate::Draft { pr: "web#1".into() },
        ),
        (with(&|p| p.state = PrState::Closed), Gate::Blocked),
    ];
    for (pr, want) in rows {
        for off in [false, true] {
            let mut facts = if off {
                reported(vec![pr.clone()])
            } else {
                approved(vec![pr.clone()])
            };
            facts.approval_off = off;
            assert_eq!(gate_of(&facts), want, "{pr:?} off={off}");
        }
    }
}

#[test]
fn a_merge_waits_for_the_dependency_the_slot_and_the_marks() {
    let facts = approved(vec![green()]);
    let of = |item: Item, dependency: Item, facts: &Facts| {
        let board = tight(vec![item, dependency], 8);
        gate(&board, &board.items[0], facts)
    };
    let task = || item("t", Phase::ReviewShip).after("dep");
    let done = || ended("dep", Ending::Done);
    assert_eq!(of(task(), done(), &facts), merge_of("web", 1));
    let ready = item("dep", Phase::ReviewShip);
    assert_eq!(of(task(), ready, &facts), Gate::Dependency);
    assert_eq!(of(task().slotless(), done(), &facts), Gate::Dependency);
    let failed = ended("dep", Ending::Failed);
    assert_eq!(of(task(), failed, &facts), Gate::Blocked);
    let mut asked = facts.clone();
    asked.open_question = true;
    assert_eq!(of(task(), done(), &asked), Gate::Blocked);
    let elsewhere = item("t", Phase::Ci);
    assert_eq!(of(elsewhere, done(), &facts), Gate::Closed);
}

#[test]
fn a_refused_merge_is_not_sent_again_for_the_same_facts() {
    let mut facts = approved(vec![green()]);
    let entry = &mut facts.decisions[0].heads[0];
    entry.result = Some(PrResult::Refused);
    entry.reason = Some("no permission".into());
    entry.refused_facts = Some(green().fingerprint());
    assert_eq!(gate_of(&facts), Gate::Refused("no permission".into()));
    assert_eq!(seen(&facts).void, None);
    facts.prs[0].checks_key = "t2".into();
    assert_eq!(gate_of(&facts), merge_of("web", 1));
}

#[test]
fn several_pull_requests_merge_one_by_one_and_all_of_them_have_to_be_ready() {
    let api = pr("api", 7, PrState::Open, Ci::Passing);
    let mut facts = approved(vec![green(), api]);
    assert_eq!(gate_of(&facts), merge_of("api", 7));
    facts.prs[0].review_required = true;
    assert_eq!(gate_of(&facts), Gate::GithubReview);
    facts.prs[0].review_required = false;
    facts.prs[1].state = PrState::Merged;
    assert_eq!(gate_of(&facts), merge_of("web", 1));
}

// The endings of a merge (FR-047).

#[test]
fn only_a_merge_that_no_decision_holds_is_without_approval() {
    let mut merged = green();
    merged.state = PrState::Merged;
    merged.merged_head = Some("h1".into());
    let mut facts = approved(vec![merged]);
    assert!(merged_without_approval(&facts), "approved, merged by hand");
    facts.decisions[0].merging = true;
    assert!(!merged_without_approval(&facts), "its result is not read");
    facts.decisions[0].merging = false;
    facts.decisions[0].heads[0].result = Some(PrResult::Merged);
    facts.decisions[0].open = false;
    assert!(!merged_without_approval(&facts), "a void one counts");
    facts.prs[0].merged_head = Some("h2".into());
    assert!(merged_without_approval(&facts), "another commit");
    facts.approval_off = true;
    assert!(!merged_without_approval(&facts), "none is required");
    assert!(!merged_without_approval(&reported(vec![green()])));
}

#[test]
fn an_item_whose_latest_pull_requests_the_runtime_merged_is_done_beside_an_older_open_one() {
    let mut newer = pr("web", 2, PrState::Merged, Ci::Passing);
    newer.merged_head = Some("h1".into());
    let mut facts = approved(vec![newer]);
    facts.prs.push(green());
    assert_eq!(seen(&facts).ending, None);
    facts.decisions[0].heads[0].result = Some(PrResult::Merged);
    let done = Some((Ending::Done, MoveCause::Merged));
    assert_eq!(seen(&facts).ending, done);
}

// The reminder (FR-046).

#[test]
fn the_reminder_comes_once_per_stay_and_not_for_time_paused() {
    const HOUR: i64 = 3600;
    let limits = Limits::default();
    let review = || item("t", Phase::ReviewShip);
    let clock = ReviewClock::default().tick(&review(), 0);
    assert_eq!(clock.tick(&review(), HOUR), clock, "it runs on");
    assert!(!clock.is_due(false, &limits, 24 * HOUR - 1));
    assert!(clock.is_due(false, &limits, 24 * HOUR));
    assert!(!clock.is_due(true, &limits, 48 * HOUR));

    let paused = clock.tick(&review().slotless(), 20 * HOUR);
    assert_eq!(paused.seconds(90 * HOUR), 20 * HOUR);
    assert!(!paused.is_due(false, &limits, 90 * HOUR));
    let on = paused.tick(&review(), 100 * HOUR);
    assert!(!on.is_due(false, &limits, 103 * HOUR));
    assert!(on.is_due(false, &limits, 104 * HOUR));

    let left = on.tick(&item("t", Phase::Ci), 105 * HOUR);
    assert_eq!(left, ReviewClock::default());
}
