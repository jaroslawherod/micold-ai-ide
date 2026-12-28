//! The tables of the CI loop (#2814 M2): returns, the bound, closed chains, evidence, bounces and
//! parked sessions, and generated boards that must never lock up (SC-001, SC-008).

use super::approval::decided;
use super::room::tests::check_settled;
use super::tests::{item, pr, reported, tight, With, A, B, NOW};
use super::*;

const WEB: &str = "web#1";

fn seen(item: &Item, facts: &Facts) -> Observation {
    let board = tight(vec![item.clone()], 8);
    observe(&board, &board.items[0], facts).unwrap()
}

fn failing() -> PrFacts {
    pr("web", 1, PrState::Open, Ci::Failing)
}

fn passing() -> PrFacts {
    pr("web", 1, PrState::Open, Ci::Passing)
}

fn want(phase: Phase, facts: &Facts) -> Option<(Phase, MoveCause)> {
    seen(&item("t", phase), facts).want
}

/// `item` returning to IMPLEMENT for failed checks since `since`.
fn returns(item: Item, since: i64) -> Item {
    wants_for(item, Phase::Implement, MoveCause::ChecksFailed, since)
}

fn wants_for(mut item: Item, to: Phase, cause: MoveCause, since: i64) -> Item {
    item.open_mut().unwrap().want = Some(Want { to, cause, since });
    item
}

fn place(board: &Board, id: &str) -> (Phase, bool) {
    let open = board.item(id).unwrap().open().unwrap();
    (open.phase, open.holds_slot())
}

// The return rows of FR-006.

#[test]
fn the_returns_are_those_of_the_table() {
    let review = PrFacts {
        changes_review: Some("r1".into()),
        ..passing()
    };
    let conflict = PrFacts {
        conflict: true,
        ..passing()
    };
    for (phase, pr, cause) in [
        (Phase::Ci, failing(), MoveCause::ChecksFailed),
        (Phase::Ci, review.clone(), MoveCause::ChangesRequested),
        (Phase::Ci, conflict.clone(), MoveCause::Conflict),
        (Phase::ReviewShip, failing(), MoveCause::ChecksFailed),
        (Phase::ReviewShip, review, MoveCause::ChangesRequested),
        (Phase::ReviewShip, conflict, MoveCause::Conflict),
    ] {
        assert_eq!(
            want(phase, &reported(vec![pr])),
            Some((Phase::Implement, cause)),
            "{phase:?} {cause:?}"
        );
    }
    let wrong = Facts {
        plan: true,
        plan_invalid: true,
        ..reported(vec![passing()])
    };
    assert_eq!(
        want(Phase::Implement, &wrong),
        Some((Phase::Plan, MoveCause::PlanInvalid))
    );
}

#[test]
fn a_new_head_in_review_goes_to_ci_whatever_its_checks_say() {
    let mut facts = reported(vec![failing()]);
    facts.evidence.0.insert(
        WEB.into(),
        PrEvidence {
            green: Some("h0".into()),
            ..PrEvidence::default()
        },
    );
    assert_eq!(
        want(Phase::ReviewShip, &facts),
        Some((Phase::Ci, MoveCause::NewHead))
    );
    facts.prs[0].head = "h0".into();
    assert_eq!(
        want(Phase::ReviewShip, &facts),
        Some((Phase::Implement, MoveCause::ChecksFailed))
    );
    // Checks that run again on the same head move nothing.
    facts.prs[0].ci = Ci::Pending;
    assert_eq!(want(Phase::ReviewShip, &facts), None);
}

#[test]
fn a_green_item_keeps_the_head_it_was_green_with() {
    let seen = seen(&item("t", Phase::Ci), &reported(vec![passing()]));
    assert_eq!(seen.want, Some((Phase::ReviewShip, MoveCause::Green)));
    assert_eq!(seen.evidence.0[WEB].green.as_deref(), Some("h1"));
}

// Evidence (FR-018).

#[test]
fn a_result_returns_an_item_once() {
    let mut facts = reported(vec![failing()]);
    let first = seen(&item("t", Phase::Ci), &facts);
    assert_eq!(first.evidence.0[WEB].checks["h1"], "t1");
    facts.evidence.add(first.evidence);
    assert_eq!(want(Phase::Ci, &facts), None, "same head and run");
    facts.prs[0].checks_key = "t2".into();
    assert!(want(Phase::Ci, &facts).is_some(), "a newer run");
    facts.prs[0].checks_key = "t1".into();
    facts.prs[0].head = "h2".into();
    assert!(want(Phase::Ci, &facts).is_some(), "a new head");
}

#[test]
fn a_head_reset_to_a_commit_that_failed_before_returns_the_item_again() {
    // h1 failed and returned it; h2 was reported, then the branch went back to h1.
    let mut facts = reported(vec![failing()]);
    facts
        .evidence
        .add(seen(&item("t", Phase::Ci), &facts).evidence);
    facts.prs[0].head = "h2".into();
    facts.prs[0].ci = Ci::Pending;
    let report = seen(&item("t", Phase::Implement), &facts);
    assert_eq!(report.want, Some((Phase::Ci, MoveCause::Reported)));
    facts.evidence.add(report.evidence);
    facts.prs[0].ci = Ci::Failing;
    facts.prs[0].head = "h1".into();
    let again = Some((Phase::Implement, MoveCause::ChecksFailed));
    assert_eq!(want(Phase::Ci, &facts), again);
    // The same from REVIEW/SHIP, by way of CI.
    facts.evidence.add(green_heads(&Facts {
        prs: vec![PrFacts {
            head: "h2".into(),
            ..passing()
        }],
        ..facts.clone()
    }));
    let new_head = Some((Phase::Ci, MoveCause::NewHead));
    assert_eq!(want(Phase::ReviewShip, &facts), new_head);
    assert_eq!(want(Phase::Ci, &facts), again);
    // Checks of h1 that run again are reported at h1: their old failure returns nothing.
    facts.prs[0].ci = Ci::Pending;
    let report = seen(&item("t", Phase::Implement), &facts);
    facts.evidence.add(report.evidence);
    facts.prs[0].ci = Ci::Failing;
    assert_eq!(want(Phase::Ci, &facts), None);
}

#[test]
fn an_old_review_stays_known_after_another_kind_returned_the_item() {
    let mut facts = reported(vec![PrFacts {
        changes_review: Some("r1".into()),
        ..passing()
    }]);
    let ci = item("t", Phase::Ci);
    for (at, cause) in [
        (Ci::Passing, MoveCause::ChangesRequested),
        (Ci::Failing, MoveCause::ChecksFailed),
    ] {
        facts.prs[0].ci = at;
        let seen = seen(&ci, &facts);
        assert_eq!(seen.want, Some((Phase::Implement, cause)));
        facts.evidence.add(seen.evidence);
    }
    facts.prs[0].ci = Ci::Passing;
    facts.prs[0].checks_key = "t2".into();
    assert_eq!(
        want(Phase::Ci, &facts),
        Some((Phase::ReviewShip, MoveCause::Green))
    );
}

#[test]
fn a_report_after_failed_checks_needs_something_new() {
    let mut facts = reported(vec![failing()]);
    facts
        .evidence
        .add(seen(&item("t", Phase::Ci), &facts).evidence);
    let back = item("t", Phase::Implement);
    let again = seen(&back, &facts);
    assert_eq!((again.want, again.judged), (None, Judged::StillFailed));
    // The read that judges is missing.
    facts.prs[0].facts_at = 5;
    let unread = seen(&back, &facts);
    assert_eq!((unread.want, unread.judged), (None, Judged::Unread));
    facts.prs[0].facts_at = 20;
    facts.prs[0].head = "h2".into();
    let pushed = seen(&back, &facts);
    assert_eq!(pushed.want, Some((Phase::Ci, MoveCause::Reported)));
    assert_eq!(pushed.judged, Judged::Accepted);
}

#[test]
fn the_first_report_waits_for_no_read_and_requested_changes_need_no_commit() {
    let mut facts = reported(vec![PrFacts {
        facts_at: 0,
        ..failing()
    }]);
    let reported = Some((Phase::Ci, MoveCause::Reported));
    assert_eq!(want(Phase::Implement, &facts), reported);
    facts.prs[0] = PrFacts {
        changes_review: Some("r1".into()),
        ..passing()
    };
    facts
        .evidence
        .add(seen(&item("t", Phase::Ci), &facts).evidence);
    assert_eq!(want(Phase::Implement, &facts), reported);
    assert_eq!(
        want(Phase::Ci, &facts),
        Some((Phase::ReviewShip, MoveCause::Green))
    );
    facts.prs[0].facts_at = 5;
    assert_eq!(want(Phase::Ci, &facts), None, "read before the report");
}

#[test]
fn evidence_reads_back_and_an_empty_one_is_small() {
    let mut e = Evidence::default();
    assert_eq!(serde_json::to_string(&e).unwrap(), "{}");
    e.0.entry(WEB.into())
        .or_default()
        .conflicts
        .insert("h1".into());
    let text = serde_json::to_string(&e).unwrap();
    assert_eq!(text, r#"{"web#1":{"conflicts":["h1"]}}"#);
    assert_eq!(serde_json::from_str::<Evidence>(&text).unwrap(), e);
}

// The bound (FR-014) and the order of FR-008.

#[test]
fn a_return_uses_the_overflow_and_a_forward_move_does_not() {
    let mut board = tight(
        vec![
            item("here", Phase::Implement),
            returns(item("one", Phase::Ci), 5).at(1),
            returns(item("two", Phase::ReviewShip), 4).at(2),
            item("planned", Phase::Plan)
                .wants(Phase::Implement, 1)
                .at(3),
        ],
        8,
    );
    let changes = settle(&mut board, NOW);
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(place(&board, "one").0, Phase::Implement);
    assert_eq!(Occupancy::of(&board).count(A, Phase::Implement), 2);
    board.items[0].state = ItemState::Ended(Ending::Done);
    settle(&mut board, NOW);
    assert_eq!(place(&board, "two").0, Phase::Implement);
    assert_eq!(place(&board, "planned").0, Phase::Plan);
}

#[test]
fn a_return_goes_before_a_better_placed_forward_move_and_passes_a_mark() {
    let mut board = tight(
        vec![
            item("planned", Phase::Plan).wants(Phase::Implement, 1),
            returns(item("back", Phase::Ci), 9)
                .at(5)
                .blocked(BlockCause::PrClosed),
        ],
        8,
    );
    settle(&mut board, NOW);
    assert_eq!(place(&board, "back").0, Phase::Implement);
    assert_eq!(place(&board, "planned").0, Phase::Plan);
}

#[test]
fn a_return_to_plan_or_ci_has_no_overflow() {
    for (from, to, cause) in [
        (Phase::Implement, Phase::Plan, MoveCause::PlanInvalid),
        (Phase::ReviewShip, Phase::Ci, MoveCause::NewHead),
    ] {
        let mut board = tight(
            vec![item("full", to), wants_for(item("t", from), to, cause, 1)],
            8,
        );
        assert_eq!(settle(&mut board, NOW), []);
    }
}

// Closed chains (FR-009).

#[test]
fn items_that_wait_for_each_other_over_their_bound_change_places() {
    let limits = Limits {
        ci: 3,
        implement: 2,
        ..Limits::default()
    };
    let mut items: Vec<Item> = (0..5)
        .map(|n| returns(item(&format!("c{n}"), Phase::Ci), n.into()).at(n))
        .collect();
    items.extend((0..3).map(|n| {
        wants_for(
            item(&format!("i{n}"), Phase::Implement),
            Phase::Ci,
            MoveCause::Reported,
            n.into(),
        )
        .at(10 + n)
    }));
    let mut board = Board {
        items,
        limits: [(A.to_owned(), limits)].into(),
        global_cap: 8,
        rooms: None,
    };
    settle(&mut board, NOW);
    let held = Occupancy::of(&board);
    assert_eq!(held.count(A, Phase::Ci), 5);
    assert_eq!(held.count(A, Phase::Implement), 3);
    for n in 0..3 {
        assert_eq!(place(&board, &format!("i{n}")).0, Phase::Ci);
        assert_eq!(place(&board, &format!("c{n}")).0, Phase::Implement);
    }
}

#[test]
fn a_chain_takes_no_marked_item_and_no_item_without_a_slot() {
    let full = |b: Item, c: Item| {
        let mut board = tight(vec![item("x", Phase::Implement), b, c], 8);
        board.items[0].state = ItemState::Ended(Ending::Done);
        for limits in board.limits.values_mut() {
            limits.return_overflow = 0;
        }
        settle(&mut board, NOW)
    };
    let forward = || {
        wants_for(
            item("i", Phase::Implement),
            Phase::Ci,
            MoveCause::Reported,
            1,
        )
    };
    assert_eq!(full(forward(), returns(item("c", Phase::Ci), 1)).len(), 2);
    let marked = forward().blocked(BlockCause::Question);
    assert_eq!(full(marked, returns(item("c", Phase::Ci), 1)), []);
}

// Bounces (FR-035).

#[test]
fn the_third_bounce_blocks_and_only_failed_checks_count() {
    let mut t = item("t", Phase::Ci);
    t.bounces = 1;
    let mut board = tight(vec![returns(t, 1)], 8);
    settle(&mut board, NOW);
    assert_eq!(board.items[0].bounces, 2);
    assert!(board.items[0].open().unwrap().blocks.is_empty());
    for (cause, bounces, blocked) in [
        (MoveCause::Conflict, 2, false),
        (MoveCause::ChecksFailed, 3, true),
    ] {
        let mut t = item("t", Phase::ReviewShip);
        t.bounces = 2;
        let mut board = tight(vec![wants_for(t, Phase::Implement, cause, 1)], 8);
        settle(&mut board, NOW);
        let t = &board.items[0];
        assert_eq!(t.bounces, bounces);
        let marked = t.open().unwrap().blocks.contains(&BlockCause::BounceLimit);
        assert_eq!(marked, blocked);
        // The mark is a level: it holds as long as the count does.
        let seen = observe(&board, t, &Facts::default()).unwrap();
        assert_eq!(seen.blocks.contains(&BlockCause::BounceLimit), blocked);
    }
}

#[test]
fn green_checks_reset_the_count_and_a_failure_while_implementing_is_no_bounce() {
    let mut board = tight(vec![item("t", Phase::Ci)], 8);
    board.items[0].bounces = 2;
    let green = seen(&board.items[0], &reported(vec![passing()]));
    absorb(&mut board, "t", &green, NOW);
    assert_eq!(board.items[0].bounces, 0);
    let mut facts = reported(vec![failing()]);
    facts.reported_at = None;
    assert_eq!(want(Phase::Implement, &facts), None);
}

/// An item in IMPLEMENT, BLOCKED for its failed checks at `h1`, and its facts with `pr` read since a
/// new report.
fn at_the_limit(pr: PrFacts) -> (Board, Facts) {
    let mut t = item("t", Phase::Implement);
    t.bounces = 3;
    t.open_mut().unwrap().blocks.insert(BlockCause::BounceLimit);
    let mut facts = reported(vec![failing()]);
    let failed = seen(&item("t", Phase::Ci), &facts).evidence;
    facts.evidence.add(failed);
    facts.prs = vec![pr];
    (tight(vec![t], 8), facts)
}

fn judge_and_settle(board: &mut Board, facts: &Facts) {
    let observed = observe(board, board.item("t").unwrap(), facts).unwrap();
    absorb(board, "t", &observed, NOW);
    settle(board, NOW);
}

#[test]
fn green_checks_of_a_new_report_lift_the_bounce_limit() {
    let h2 = |ci| PrFacts {
        head: "h2".into(),
        ..pr("web", 1, PrState::Open, ci)
    };
    let unread = PrFacts {
        facts_at: 5,
        ..h2(Ci::Passing)
    };
    for (name, pr, phase, bounces) in [
        ("green", h2(Ci::Passing), Phase::Ci, 0),
        ("pending", h2(Ci::Pending), Phase::Implement, 3),
        ("red again", h2(Ci::Failing), Phase::Implement, 3),
        ("not read since", unread, Phase::Implement, 3),
    ] {
        let (mut board, facts) = at_the_limit(pr);
        judge_and_settle(&mut board, &facts);
        let t = board.item("t").unwrap();
        assert_eq!((t.phase(), t.bounces), (Some(phase), bounces), "{name}");
        let blocked = !t.open().unwrap().blocks.is_empty();
        assert_eq!(blocked, bounces > 0, "{name}");
    }
    let (mut board, mut facts) = at_the_limit(h2(Ci::Passing));
    facts.reported_at = None;
    judge_and_settle(&mut board, &facts);
    assert_eq!(board.item("t").unwrap().bounces, 3, "not reported again");
}

#[test]
fn a_missing_check_that_counts_as_green_does_not_lift_the_bounce_limit() {
    let web = |ci| PrFacts {
        head: "h2".into(),
        ..pr("web", 1, PrState::Open, ci)
    };
    let api = |state, ci| PrFacts {
        head: "h2".into(),
        ..pr("api", 2, state, ci)
    };
    for (name, prs, bounces) in [
        ("no check yet", vec![web(Ci::None)], 3),
        (
            "none on one of two",
            vec![web(Ci::Passing), api(PrState::Open, Ci::None)],
            3,
        ),
        (
            "passed, the other merged",
            vec![web(Ci::Passing), api(PrState::Merged, Ci::None)],
            0,
        ),
    ] {
        let (mut board, mut facts) = at_the_limit(web(Ci::None));
        board.limits.get_mut(A).unwrap().no_checks_green = true;
        facts.prs = prs;
        let t = board.item("t").unwrap();
        let checks = observe(&board, t, &facts).unwrap().checks;
        assert_eq!(checks, Checks::Green, "{name}");
        judge_and_settle(&mut board, &facts);
        let t = board.item("t").unwrap();
        assert_eq!(t.bounces, bounces, "{name}");
        let marked = t.open().unwrap().blocks.contains(&BlockCause::BounceLimit);
        assert_eq!(marked, bounces > 0, "{name}");
    }
}

#[test]
fn a_green_item_waits_for_a_place_in_ci_without_the_mark() {
    let (mut board, facts) = at_the_limit(passing());
    board.items.push(item("u", Phase::Ci));
    let mut limits = board.limits.get(&board.items[0].project).cloned().unwrap();
    limits.ci = 1;
    board.limits.insert(board.items[0].project.clone(), limits);
    judge_and_settle(&mut board, &facts);
    let t = board.item("t").unwrap();
    let open = t.open().unwrap();
    assert_eq!((open.phase, t.bounces), (Phase::Implement, 0));
    assert!(open.blocks.is_empty());
    let waits = wait_cause(&board, t, Checks::Green);
    assert_eq!(waits, Some(WaitCause::Phase { phase: Phase::Ci }));
}

// Dependents of an item that returned (US4 scenarios 13, 15, 16).

#[test]
fn dependents_of_a_returned_item_give_up_their_slots_until_it_is_ready() {
    let mut board = tight(
        vec![
            returns(item("a", Phase::ReviewShip), 1),
            item("b", Phase::ReviewShip).after("a").at(1),
            item("c", Phase::Ci)
                .after("b")
                .wants(Phase::ReviewShip, 1)
                .at(2),
        ],
        8,
    );
    settle(&mut board, NOW);
    assert_eq!(place(&board, "a"), (Phase::Implement, true));
    assert_eq!(place(&board, "b"), (Phase::ReviewShip, false));
    assert_eq!(place(&board, "c"), (Phase::Ci, false));
    // Another item takes the place in REVIEW/SHIP; b waits for it once a is done.
    board.items.push(item("d", Phase::ReviewShip));
    board.items[0].state = ItemState::Ended(Ending::Done);
    settle(&mut board, NOW);
    assert_eq!(place(&board, "b"), (Phase::ReviewShip, false));
    board.items[3].state = ItemState::Ended(Ending::Done);
    settle(&mut board, NOW);
    assert_eq!(place(&board, "b"), (Phase::ReviewShip, true));
}

#[test]
fn a_paused_item_can_still_return() {
    let mut board = tight(
        vec![
            item("a", Phase::Implement),
            returns(item("b", Phase::ReviewShip).after("a").slotless(), 1).at(1),
        ],
        8,
    );
    settle(&mut board, NOW);
    assert_eq!(place(&board, "b"), (Phase::Implement, true));
}

// The ends of a worker (FR-036).

#[test]
fn a_lost_worker_blocks_its_item_and_does_not_end_it() {
    for (worker, cause) in [
        (Worker::Failed, BlockCause::WorkerFailed),
        (Worker::Stopped, BlockCause::WorkerStopped),
        (Worker::WorkspaceLost, BlockCause::WorkspaceLost),
    ] {
        for phase in [Phase::Plan, Phase::Implement, Phase::Ci, Phase::ReviewShip] {
            let facts = Facts {
                worker,
                ..reported(vec![pr("web", 1, PrState::Open, Ci::Pending)])
            };
            let seen = seen(&item("t", phase), &facts);
            assert_eq!(seen.ending, None);
            assert_eq!(seen.blocks, [cause].into());
        }
    }
    let done = Facts {
        worker: Worker::Stopped,
        done: Some(Outcome::Succeeded),
        ..Facts::default()
    };
    assert_eq!(
        seen(&item("t", Phase::Implement), &done).ending,
        Some((Ending::Done, MoveCause::DoneWithoutPr))
    );
}

#[test]
fn a_worker_that_cannot_be_reached_blocks_its_item_beside_what_else_does() {
    let facts = Facts {
        machine: Machine::Unreachable,
        open_question: true,
        ..Facts::default()
    };
    let mut away = item("t", Phase::Implement);
    let got = seen(&away, &facts);
    assert_eq!(got.ending, None);
    assert_eq!(
        got.blocks,
        [BlockCause::Unreachable, BlockCause::Question].into()
    );
    assert!(seen(&item("t", Phase::Todo), &facts).blocks.is_empty());
    // Its session goes on when it is back, so it is not parked meanwhile.
    away = away.blocked(BlockCause::Unreachable);
    assert!(wants_session(&away, Judged::Accepted));
}

/// #2996 FR-030: the wait for a larger pod is a mark of its own, which goes with it.
#[test]
fn a_worker_that_waits_for_room_blocks_its_item() {
    let facts = Facts {
        waits_for_room: Some("8Gi, 2 CPU".into()),
        ..Facts::default()
    };
    let item = |phase| item("t", phase);
    let got = seen(&item(Phase::Implement), &facts);
    assert_eq!(
        (got.ending, got.blocks),
        (None, [BlockCause::WaitingForRoom].into())
    );
    assert!(seen(&item(Phase::Todo), &facts).blocks.is_empty());
    let waits = item(Phase::Implement).blocked(BlockCause::WaitingForRoom);
    assert!(wants_session(&waits, Judged::Accepted), "it is not parked");
    assert!(seen(&waits, &Facts::default()).blocks.is_empty());
}

#[test]
fn a_closed_pull_request_blocks_until_a_newer_one_replaces_it() {
    let closed = || pr("web", 1, PrState::Closed, Ci::None);
    let facts = reported(vec![closed()]);
    let marks = seen(&item("t", Phase::Ci), &facts).blocks;
    assert_eq!(marks, [BlockCause::PrClosed].into());
    let newer = PrFacts {
        number: 2,
        ..passing()
    };
    let facts = reported(vec![closed(), newer]);
    assert!(seen(&item("t", Phase::Ci), &facts).blocks.is_empty());
}

// Parking (FR-030).

#[test]
fn a_session_is_wanted_only_while_the_worker_has_work() {
    let on = |i: &Item| wants_session(i, Judged::Accepted);
    for (phase, wanted) in [
        (Phase::Todo, false),
        (Phase::Plan, true),
        (Phase::Implement, true),
        (Phase::Ci, false),
        (Phase::ReviewShip, false),
    ] {
        assert_eq!(on(&item("t", phase)), wanted, "{phase:?}");
    }
    assert!(!on(&item("t", Phase::Plan).wants(Phase::Implement, 1)));
    let back = item("t", Phase::Implement);
    assert!(on(&back.clone().blocked(BlockCause::Question)));
    assert!(!on(&back.clone().blocked(BlockCause::BounceLimit)));
    assert!(!on(&back.clone().blocked(BlockCause::WorkspaceLost)));
    assert!(!wants_session(&back, Judged::Unread));
    assert!(wants_session(&back, Judged::StillFailed));
}

// Generated boards (SC-001, SC-008).

pub(super) struct Rng(u64);

impl Rng {
    /// A number below `n` (xorshift; no crate for it, research R10).
    pub(super) fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % n as u64).unwrap()
    }
}

/// Something outside the board that can happen next.
#[derive(Debug, Clone, Copy)]
enum Pending {
    Start,
    Plan,
    Invalid,
    Report,
    Ci(Ci),
    Review,
    Conflict,
    Push,
    Approve,
    Reject,
    Allow,
    Merge,
    Answer,
    NoSpace,
    Hold,
    Resume,
    First,
    NoFirst,
    OutsideGoes,
    CoordinatorWaits,
    CoordinatorServed,
    QuietEnds,
    Dies,
    Returns,
    /// Ten minutes without any other event.
    Time,
}

pub(super) struct World {
    board: Board,
    facts: BTreeMap<String, Facts>,
    clock: i64,
    trouble: usize,
    /// How many holds and marks still come (#2956).
    orders: usize,
    /// How many workers still die (#2904).
    deaths: usize,
    host: Option<Host>,
}

/// The host room of a [`World`]: one pool, sessions of a machine or pods.
#[derive(Debug, Clone)]
struct Host {
    pool: Pool,
    cap: u32,
    /// The tasks with a place.
    live: BTreeSet<String>,
    /// The places that something outside the board has, and whether it ever gives them back.
    outside: u32,
    stays: bool,
    coordinator_waits: bool,
    quiet: bool,
    /// How many starts still find no space in the cluster.
    no_space: usize,
}

impl Host {
    fn new(rng: &mut Rng) -> Self {
        let cap = 1 + u32::try_from(rng.below(4)).unwrap();
        let stays = rng.below(2) == 0;
        let most = if stays { cap } else { cap + 1 };
        Self {
            pool: if rng.below(2) == 0 {
                Pool::Pods
            } else {
                Pool::Machine("m".into())
            },
            cap,
            live: BTreeSet::new(),
            outside: u32::try_from(rng.below(most as usize)).unwrap(),
            stays,
            coordinator_waits: false,
            quiet: false,
            no_space: rng.below(4),
        }
    }

    fn pods(&self) -> bool {
        self.pool == Pool::Pods
    }

    fn free(&self) -> u32 {
        let live = u32::try_from(self.live.len()).unwrap();
        self.cap.saturating_sub(live + self.outside)
    }

    /// Whether a worker gets a place now.
    fn open(&self) -> bool {
        self.free() > 0 && !(self.pods() && (self.quiet || self.coordinator_waits))
    }

    fn rooms(&self, board: &Board) -> Rooms {
        let held = |id: &str| {
            let open = board.item(id).and_then(Item::open);
            open.is_some_and(Open::on_hold)
        };
        // The pod of a held worker stays; its session on a shared machine is over at once.
        let kept = self.live.iter().any(|id| held(id));
        let outside = [
            (self.outside > 0, Outside::UserSessions),
            (kept, Outside::KeptPods),
        ];
        let room = PoolRoom {
            free: self.free(),
            holders: self.live.iter().filter(|id| !held(id)).cloned().collect(),
            outside: outside
                .into_iter()
                .filter_map(|(has, what)| has.then_some(what))
                .collect(),
            ..PoolRoom::default()
        };
        let open = board.items.iter().filter(|i| i.open().is_some());
        Rooms {
            fresh: true,
            pools: [(self.pool.clone(), room)].into(),
            needs: open
                .map(|i| {
                    let need = if self.live.contains(&i.id) {
                        HostNeed::Has
                    } else {
                        HostNeed::OneOf([self.pool.clone()].into())
                    };
                    (i.id.clone(), need)
                })
                .collect(),
            coordinator_waits: self.coordinator_waits,
            quiet_until: self.quiet.then_some(9),
            running: ["c1".to_owned(), "c2".to_owned()].into(),
        }
    }
}

impl World {
    /// `count` items with random edges, all in TODO.
    pub(super) fn new(rng: &mut Rng, count: usize, limits: impl Fn(&mut Rng) -> Limits) -> Self {
        let projects = [A, B];
        let items = (0..count)
            .map(|n| {
                let mut i = item(&n.to_string(), Phase::Todo)
                    .of(["c1", "c2"][rng.below(2)], projects[rng.below(2)])
                    .at(u32::try_from(n).unwrap());
                if n > 0 && rng.below(3) == 0 {
                    i.after = Some(rng.below(n).to_string());
                }
                i
            })
            .collect::<Vec<_>>();
        let off = projects.map(|_| rng.below(2) == 0);
        Self {
            facts: items
                .iter()
                .map(|i| {
                    let facts = Facts {
                        approval_off: off[usize::from(i.project == B)],
                        ..Facts::default()
                    };
                    (i.id.clone(), facts)
                })
                .collect(),
            board: Board {
                items,
                limits: projects.map(|p| (p.to_owned(), limits(rng))).into(),
                global_cap: 1 + u32::try_from(rng.below(8)).unwrap(),
                rooms: None,
            },
            clock: 100,
            trouble: 15,
            orders: 0,
            deaths: 0,
            host: None,
        }
    }

    /// Holds, marks and host room come in too (#2956).
    pub(super) fn with_orders(mut self, rng: &mut Rng) -> Self {
        self.orders = 12;
        self.host = Some(Host::new(rng));
        for item in &mut self.board.items {
            item.fast_path = rng.below(3) == 0;
        }
        self
    }

    /// Workers die and run again, and time passes (#2904).
    fn with_deaths(mut self) -> Self {
        self.deaths = 8;
        self
    }

    /// Whether the worker of `id` is dead, whatever the board made of it so far.
    fn dead(&self, id: &str) -> bool {
        let facts = &self.facts[id];
        facts.worker != Worker::Running || facts.machine != Machine::Answers
    }

    /// The board service and the look at the sessions, until nothing changes by itself.
    fn advance(&mut self) {
        for _ in 0..100 {
            let before = (
                self.board.items.clone(),
                self.host.as_ref().map(|h| h.live.clone()),
            );
            if let Some(host) = &self.host {
                self.board.rooms = Some(host.rooms(&self.board));
            }
            self.look();
            self.sessions();
            let live = self.host.as_ref().map(|h| h.live.clone());
            if self.host.is_none() || before == (self.board.items.clone(), live) {
                return;
            }
        }
        panic!("it never rests: {:#?}", self.board);
    }

    /// Stops the sessions that are not needed, then brings back those that are, in their order.
    fn sessions(&mut self) {
        let Some(host) = &mut self.host else { return };
        let board = &mut self.board;
        let wants = |i: &Item| wants_session(i, i.judged);
        let admitted: BTreeSet<String> = board
            .rooms
            .iter()
            .flat_map(|r| r.pools.values().flat_map(|p| p.holders.clone()))
            .collect();
        let pods = host.pods();
        let stays = |i: &Item| {
            if pods {
                i.phase().is_some_and(|p| p != Phase::Todo)
            } else {
                wants(i)
            }
        };
        host.live.retain(|id| board.item(id).is_some_and(stays));
        for item in &mut board.items {
            let live = host.live.contains(&item.id);
            if wants(item) && !live && admitted.contains(&item.id) && host.free() > 0 {
                host.live.insert(item.id.clone());
            }
            item.machine_wait = wants(item) && !host.live.contains(&item.id);
        }
        loop {
            board.rooms = Some(host.rooms(board));
            let next = host_order(board).into_iter().find(|(_, goes)| *goes);
            let Some((id, _)) = next else { return };
            assert!(host.free() > 0, "no place for {id}");
            host.live.insert(id.clone());
            let item = board.items.iter_mut().find(|i| i.id == id).unwrap();
            item.machine_wait = false;
        }
    }

    /// One run of the board service, with what it checks after each `settle`.
    fn look(&mut self) {
        let before = Occupancy::of(&self.board);
        let ids: Vec<String> = self.board.items.iter().map(|i| i.id.clone()).collect();
        let mut seen = BTreeMap::new();
        let was = self.board.items.clone();
        for id in &ids {
            // The look reads levels: a worker is back for as long as its item says that it is dead.
            let back = self.board.item(id).unwrap().dead_since.is_some() && !self.dead(id);
            self.facts.get_mut(id).unwrap().back = back;
            let item = self.board.item(id).unwrap();
            if let Some(s) = observe(&self.board, item, &self.facts[id]) {
                absorb(&mut self.board, id, &s, self.clock);
                if s.void.is_some() {
                    self.facts.get_mut(id).unwrap().decisions.clear();
                }
                seen.insert(id.clone(), s);
            }
        }
        let changes = settle(&mut self.board, self.clock);
        self.check_slots(&was, &before, &changes);
        for change in changes {
            let Change::Moved {
                item, to, cause, ..
            } = change
            else {
                continue;
            };
            let facts = self.facts.get_mut(&item).unwrap();
            facts.evidence.add(seen[&item].evidence.clone());
            facts.decisions.clear();
            if to == Phase::Todo {
                *facts = Facts {
                    approval_off: facts.approval_off,
                    ..Facts::default()
                };
            }
            if cause.is_return() && to != Phase::Ci {
                facts.reported_at = None;
            }
            if to == Phase::Plan {
                facts.plan = false;
                facts.plan_invalid = false;
            }
        }
        let after = Occupancy::of(&self.board);
        for (project, limits) in &self.board.limits {
            for phase in Phase::ALL {
                let Some(bound) = limits.bound(phase) else {
                    continue;
                };
                let (was, is) = (before.count(project, phase), after.count(project, phase));
                assert!(is <= bound.max(was), "{phase:?} {was} -> {is}/{bound}");
            }
        }
        if self.host.is_some() {
            check_settled(&self.board);
        }
    }

    /// SC-004 and SC-005 of #2904, after one look that found `was` and `held`.
    fn check_slots(&self, was: &[Item], held: &Occupancy, changes: &[Change]) {
        for before in was {
            let id = &before.id;
            let item = self.board.item(id).unwrap();
            let (Some(old), Some(new)) = (before.open(), item.open()) else {
                continue;
            };
            let released = |open: &Open| open.slot == Slot::Released;
            if self.dead(id) && new.phase != Phase::Todo {
                assert!(!released(old) || released(new), "{id} is dead: {new:?}");
                let since = item.dead_since.expect("it is dead since a moment");
                let over = self.clock - since >= DEAD_SECS;
                assert!(!over || !new.holds_slot(), "{id} is dead: {new:?}");
            } else {
                assert!(!released(new), "{id} is not dead: {new:?}");
                assert_eq!(item.dead_since, None, "{id}");
            }
        }
        // Only a return passes the limit or the cap; a worker that runs again passes neither.
        let returns = |c: &Change| matches!(c, Change::Moved { cause, .. } if cause.is_return());
        if changes.iter().any(returns) {
            return;
        }
        let now = Occupancy::of(&self.board);
        let cap = self.board.global_cap.max(held.active());
        assert!(now.active() <= cap, "{} of {cap}", now.active());
        for project in self.board.limits.keys() {
            for phase in Phase::ALL {
                let Some(limit) = self.board.limit(project, phase) else {
                    continue;
                };
                let most = limit.max(held.count(project, phase));
                let count = now.count(project, phase);
                assert!(count <= most, "{phase:?} {count} of {most}");
            }
        }
    }

    /// Whether the worker of `id` works: in a world without host room only a dead one does not.
    fn works(&self, id: &str) -> bool {
        !self.dead(id) && self.host.as_ref().is_none_or(|h| h.live.contains(id))
    }

    /// Whether the start of `id` gets its host room, as the claim judges it.
    fn places(&self, id: &str) -> bool {
        let Some(host) = &self.host else { return true };
        host.open() && !kept_pools(&self.board, Some(id)).contains_key(&host.pool)
    }

    /// What happens to the host room, and what people order.
    fn ordered(&self, found: &mut Vec<(String, Pending)>) {
        let Some(host) = &self.host else { return };
        let mut world = |on: bool, what| {
            if on {
                found.push((String::new(), what));
            }
        };
        world(host.outside > 0 && !host.stays, Pending::OutsideGoes);
        world(host.quiet, Pending::QuietEnds);
        world(host.coordinator_waits, Pending::CoordinatorServed);
        let more = self.orders > 0;
        world(more && !host.coordinator_waits, Pending::CoordinatorWaits);
        for i in &self.board.items {
            let Some(open) = i.open() else { continue };
            let mut add = |on: bool, what| {
                if on {
                    found.push((i.id.clone(), what));
                }
            };
            add(open.on_hold(), Pending::Resume);
            add(more && !open.on_hold(), Pending::Hold);
            add(more && i.first.is_none(), Pending::First);
            add(more && i.first.is_some(), Pending::NoFirst);
        }
    }

    fn pending(&self) -> Vec<(String, Pending)> {
        let mut found = Vec::new();
        for i in &self.board.items {
            let Some(open) = i.open() else { continue };
            let selection = [A.to_owned(), B.to_owned()];
            let mut add = |p| found.push((i.id.clone(), p));
            if self.deaths > 0 && open.phase != Phase::Todo && !self.dead(&i.id) {
                add(Pending::Dies);
            }
            if open.phase != Phase::Todo && self.dead(&i.id) {
                add(Pending::Returns);
                add(Pending::Time);
            }
            if open.blocks.contains(&BlockCause::BounceLimit) {
                add(Pending::Answer);
                continue;
            }
            let idle = open.want.is_none();
            match open.phase {
                Phase::Todo => {
                    if start_check(&self.board, &i.coordinator, &i.id, &selection, target(i))
                        .is_ok()
                        && self.places(&i.id)
                    {
                        add(Pending::Start);
                        if self
                            .host
                            .as_ref()
                            .is_some_and(|h| h.pods() && h.no_space > 0)
                        {
                            add(Pending::NoSpace);
                        }
                    }
                }
                Phase::Plan | Phase::Implement if !self.works(&i.id) => {}
                Phase::Plan if idle => add(Pending::Plan),
                Phase::Implement if idle => {
                    add(Pending::Report);
                    if self.trouble > 0 {
                        add(Pending::Invalid);
                    }
                }
                Phase::Ci if idle && self.facts[&i.id].prs[0].ci == Ci::Pending => {
                    add(Pending::Ci(Ci::Passing));
                    if self.trouble > 0 {
                        add(Pending::Ci(Ci::Failing));
                        add(Pending::Conflict);
                    }
                }
                Phase::ReviewShip => {
                    let facts = &self.facts[&i.id];
                    match gate(&self.board, i, facts) {
                        Gate::Merge { .. } => add(Pending::Merge),
                        Gate::GithubReview => add(Pending::Allow),
                        _ => {}
                    }
                    if idle && facts.decisions.is_empty() && !facts.approval_off {
                        add(Pending::Approve);
                    }
                    if self.trouble > 0 {
                        add(Pending::Reject);
                        add(Pending::Review);
                        add(Pending::Push);
                        add(Pending::Ci(Ci::Failing));
                    }
                }
                _ => {}
            }
        }
        self.ordered(&mut found);
        found
    }

    fn happen(&mut self, id: &str, what: Pending) {
        self.clock += 1;
        let clock = self.clock;
        if self.order(id, what) {
            return;
        }
        let at = self.board.items.iter().position(|i| i.id == id).unwrap();
        let facts = self.facts.get_mut(id).unwrap();
        let fresh = |facts: &mut Facts| {
            if let Some(pr) = facts.prs.first_mut() {
                pr.facts_at = clock;
                pr.checks_key = format!("{clock:09}");
            }
        };
        if matches!(
            what,
            Pending::Invalid
                | Pending::Ci(Ci::Failing)
                | Pending::Conflict
                | Pending::Review
                | Pending::Push
                | Pending::Reject
        ) {
            self.trouble -= 1;
        }
        match what {
            Pending::Start => {
                let to = target(&self.board.items[at]);
                self.board.items[at].enter(to, clock);
                if let Some(host) = &mut self.host {
                    host.live.insert(id.to_owned());
                }
            }
            Pending::Plan => facts.plan = true,
            Pending::Invalid => facts.plan_invalid = true,
            Pending::Report => {
                facts.reported_at = Some(clock);
                facts.prs = vec![PrFacts {
                    head: format!("h{clock}"),
                    review_required: clock % 3 == 0,
                    ..pr("web", 1, PrState::Open, Ci::Pending)
                }];
                fresh(facts);
            }
            Pending::Ci(ci) => {
                fresh(facts);
                facts.prs[0].ci = ci;
            }
            Pending::Review => {
                fresh(facts);
                facts.prs[0].changes_review = Some(format!("r{clock}"));
            }
            Pending::Conflict => {
                fresh(facts);
                facts.prs[0].conflict = true;
            }
            Pending::Push => {
                fresh(facts);
                facts.prs[0].head = format!("h{clock}");
                facts.prs[0].ci = Ci::Pending;
            }
            Pending::Approve => {
                facts.decisions = vec![decided(DecisionKind::Approve, &facts.prs)];
            }
            Pending::Reject => {
                facts.decisions = vec![decided(DecisionKind::RejectTodo, &facts.prs)];
            }
            Pending::Allow => facts.prs[0].review_required = false,
            Pending::Merge => facts.prs[0].state = PrState::Merged,
            Pending::Answer => self.board.items[at].bounces = 0,
            Pending::Dies => {
                self.deaths -= 1;
                let marks = [Worker::Failed, Worker::Stopped, Worker::WorkspaceLost];
                match marks.get(usize::try_from(clock % 4).unwrap()) {
                    Some(worker) => facts.worker = *worker,
                    None => facts.machine = Machine::Unreachable,
                }
            }
            Pending::Returns => {
                (facts.worker, facts.machine) = (Worker::Running, Machine::Answers);
                // Its death and its return can fall between two looks at the board.
                if self.deaths > 0 && clock % 5 == 0 {
                    self.deaths -= 1;
                    self.advance();
                    self.facts.get_mut(id).unwrap().worker = Worker::Stopped;
                }
            }
            Pending::Time => self.clock += 600,
            other => panic!("{other:?} is an order"),
        }
    }

    /// Makes `what` happen when it is an order of a person or concerns the host room.
    fn order(&mut self, id: &str, what: Pending) -> bool {
        let Some(host) = &mut self.host else {
            return false;
        };
        let now = self.clock;
        let item = self.board.items.iter_mut().find(|i| i.id == id);
        let mut spend = || self.orders -= 1;
        match (what, item) {
            (Pending::OutsideGoes, _) => host.outside -= 1,
            (Pending::QuietEnds, _) => host.quiet = false,
            (Pending::CoordinatorServed, _) => host.coordinator_waits = false,
            (Pending::CoordinatorWaits, _) => {
                spend();
                host.coordinator_waits = true;
            }
            (Pending::NoSpace, _) => (host.quiet, host.no_space) = (true, host.no_space - 1),
            (Pending::Hold, Some(item)) => {
                spend();
                assert!(item.hold());
            }
            (Pending::Resume, Some(item)) => assert!(item.resume(now)),
            (Pending::First, Some(item)) => {
                spend();
                item.resume(now);
                let order = u64::try_from(now).unwrap();
                item.first = Some(FirstMark { order });
            }
            (Pending::NoFirst, Some(item)) => {
                spend();
                item.first = None;
            }
            _ => return false,
        }
        true
    }

    /// Every place for a pod belongs to a worker that waits for the end of another item: today only
    /// a person helps, who allows one more here. No mark and no hold changes that.
    fn a_person_has_to_make_room(&mut self) -> bool {
        let Some(host) = self.host.as_mut().filter(|h| h.pods() && h.free() == 0) else {
            return false;
        };
        let rests = |id: &String| {
            let item = self.board.item(id).unwrap();
            item.open().is_some_and(|o| o.slot == Slot::Paused)
        };
        let all = host.live.iter().all(rests);
        host.cap += u32::from(all);
        all
    }

    /// Runs until every item ended; a board that nothing can move is a lock-up.
    pub(super) fn run(&mut self, rng: &mut Rng, lower: bool) {
        for _ in 0..2_000 {
            self.advance();
            if self.board.items.iter().all(|i| i.open().is_none()) {
                return;
            }
            if self.a_person_has_to_make_room() {
                continue;
            }
            let pending = self.pending();
            assert!(
                !pending.is_empty(),
                "locked up: {:#?} {:#?}",
                self.board,
                self.host
            );
            let (id, what) = pending[rng.below(pending.len())].clone();
            self.happen(&id, what);
            if lower && rng.below(20) == 0 {
                let project = [A, B][rng.below(2)];
                *self.board.limits.get_mut(project).unwrap() = small(rng);
            }
        }
        panic!("no end: {:#?}", self.board);
    }
}

/// The phase the start of `i` enters.
fn target(i: &Item) -> Phase {
    crate::coordination::queue::start_phase(i.fast_path)
}

pub(super) fn small(rng: &mut Rng) -> Limits {
    let mut one = || 1 + u32::try_from(rng.below(3)).unwrap();
    Limits {
        plan: one(),
        implement: one(),
        ci: one(),
        review_ship: one(),
        return_overflow: one() - 1,
        max_ci_bounces: one(),
        ..Limits::default()
    }
}

/// Runs `body` for each seed and names the one that fails.
pub(super) fn seeds(count: u64, body: impl Fn(&mut Rng) + std::panic::RefUnwindSafe) {
    for seed in 1..=count {
        let run =
            std::panic::catch_unwind(|| body(&mut Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15))));
        assert!(run.is_ok(), "seed {seed}");
    }
}

#[test]
fn no_generated_board_locks_up() {
    seeds(1_500, |rng| {
        let count = 3 + rng.below(10);
        World::new(rng, count, small).run(rng, true);
    });
}

/// #2904 SC-004, SC-005, with host room, without which no worker comes back: what [`World::check_slots`] says holds whenever workers die and return.
#[test]
fn a_dead_worker_keeps_no_board_from_its_end() {
    seeds(700, |rng| {
        let count = 3 + rng.below(8);
        World::new(rng, count, small)
            .with_orders(rng)
            .with_deaths()
            .run(rng, false);
    });
}

#[test]
fn twelve_items_end_at_the_default_limits_with_implement_at_most_three() {
    seeds(300, |rng| {
        World::new(rng, 12, |_| Limits::default()).run(rng, false);
    });
}

/// Every board of three items at the limits 1: after `settle` a holder that waits for a full phase
/// is not part of a circle, and no phase passes its bound.
#[test]
fn no_small_board_keeps_a_circle() {
    let phases = [Phase::Plan, Phase::Implement, Phase::Ci, Phase::ReviewShip];
    let one = |code: usize, id: &str| -> Item {
        let (phase, slot) = (phases[code % 4], code / 12 == 0);
        let i = item(id, phase);
        let i = if slot || phase < Phase::Ci {
            i
        } else {
            i.slotless()
        };
        let (to, cause) = match (code / 4 % 3, phase) {
            (0, _) | (1, Phase::ReviewShip) | (2, Phase::Plan) => return i,
            (1, Phase::Plan) => (Phase::Implement, MoveCause::Planned),
            (1, Phase::Implement) => (Phase::Ci, MoveCause::Reported),
            (1, _) => (Phase::ReviewShip, MoveCause::Green),
            (_, Phase::Implement) => (Phase::Plan, MoveCause::PlanInvalid),
            (_, Phase::Ci) => (Phase::Implement, MoveCause::ChecksFailed),
            _ => (Phase::Ci, MoveCause::NewHead),
        };
        wants_for(i, to, cause, 1)
    };
    for code in 0..24 * 24 * 24 * 6 {
        let mut items = vec![
            one(code % 24, "0"),
            one(code / 24 % 24, "1").at(1),
            one(code / 576 % 24, "2").at(2),
        ];
        let edges = code / 13_824;
        items[1].after = (edges % 2 == 1).then(|| "0".into());
        items[2].after = [None, Some("0".into()), Some("1".into())][edges / 2].clone();
        let mut board = tight(items, 8);
        let before = Occupancy::of(&board);
        settle(&mut board, NOW);
        let after = Occupancy::of(&board);
        for phase in phases {
            let (was, is) = (before.count(A, phase), after.count(A, phase));
            let bound = board.limits[A].bound(phase).unwrap();
            assert!(
                is <= bound.max(was),
                "board {code}: {phase:?} {was} -> {is}"
            );
        }
        // Follow each wait to the holders of the phase it waits for; it must reach one that waits
        // for something outside the board.
        let free = |i: &Item| i.open().is_some_and(|o| o.holds_slot() && o.want.is_none());
        let mut reached: BTreeSet<Phase> = phases
            .into_iter()
            .filter(|p| board.items.iter().any(|i| i.phase() == Some(*p) && free(i)))
            .collect();
        for _ in 0..4 {
            for i in &board.items {
                let open = i.open().unwrap();
                if open.holds_slot() && open.want.is_some_and(|w| reached.contains(&w.to)) {
                    reached.insert(open.phase);
                }
            }
        }
        for i in &board.items {
            let open = i.open().unwrap();
            if let Some(w) = open.want.filter(|_| open.holds_slot()) {
                assert!(reached.contains(&w.to), "board {code}: {board:#?}");
            }
        }
    }
}
