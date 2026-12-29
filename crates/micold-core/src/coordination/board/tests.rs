//! The board's tables (#2814): starts, observations, moves, slots and endings.

use super::room::tests::{machine, with_pool};
use super::*;

pub(super) const A: &str = "remote:github.com/acme/a";
pub(super) const B: &str = "remote:github.com/acme/b";
pub(super) const NOW: i64 = 1_000;

/// An open item `id` of coordinator `c1` in `phase` of project [`A`].
pub(super) fn item(id: &str, phase: Phase) -> Item {
    let mut item = Item::new(id, "c1", A, ItemState::Ended(Ending::Done));
    item.enter(phase, 1);
    item
}

pub(super) fn ended(id: &str, ending: Ending) -> Item {
    Item {
        state: ItemState::Ended(ending),
        ..item(id, Phase::Todo)
    }
}

pub(super) trait With: Sized {
    fn of(self, coordinator: &str, project: &str) -> Self;
    fn at(self, position: u32) -> Self;
    fn after(self, id: &str) -> Self;
    fn wants(self, to: Phase, since: i64) -> Self;
    fn blocked(self, cause: BlockCause) -> Self;
    fn slotless(self) -> Self;
    fn slot(self, slot: Slot) -> Self;
    fn first(self, order: u64) -> Self;
}

impl With for Item {
    fn of(mut self, coordinator: &str, project: &str) -> Self {
        self.coordinator = coordinator.into();
        self.project = project.into();
        self
    }
    fn at(mut self, position: u32) -> Self {
        self.position = position;
        self
    }
    fn after(mut self, id: &str) -> Self {
        self.after = Some(id.into());
        self
    }
    fn wants(mut self, to: Phase, since: i64) -> Self {
        let cause = MoveCause::Planned;
        self.open_mut().unwrap().want = Some(Want { to, cause, since });
        self
    }
    fn blocked(mut self, cause: BlockCause) -> Self {
        self.open_mut().unwrap().blocks.insert(cause);
        self
    }
    fn slotless(mut self) -> Self {
        self.open_mut().unwrap().slot = Slot::Paused;
        self
    }
    fn slot(mut self, slot: Slot) -> Self {
        self.open_mut().unwrap().slot = slot;
        self
    }
    fn first(mut self, order: u64) -> Self {
        self.first = Some(FirstMark { order });
        self
    }
}

/// A board of `items` where every phase of both projects has the limit 1 and the cap is `cap`.
pub(super) fn tight(items: Vec<Item>, cap: u32) -> Board {
    let one = Limits {
        plan: 1,
        implement: 1,
        ci: 1,
        review_ship: 1,
        ..Limits::default()
    };
    Board {
        items,
        limits: [(A.to_owned(), one.clone()), (B.to_owned(), one)].into(),
        global_cap: cap,
        rooms: None,
    }
}

fn start(board: &Board, task: &str) -> Result<Phase, StartRefusal> {
    start_check(board, "c1", task, &[A.into(), B.into()], Phase::Plan)
}

fn phases(board: &Board) -> Vec<(&str, Phase, bool)> {
    board
        .items
        .iter()
        .filter_map(|i| i.open().map(|o| (i.id.as_str(), o.phase, o.holds_slot())))
        .collect()
}

pub(super) fn pr(repository: &str, number: u64, state: PrState, ci: Ci) -> PrFacts {
    PrFacts {
        repository: repository.into(),
        number,
        state,
        ci,
        reason: None,
        facts_at: 20,
        head: "h1".into(),
        checks_key: "t1".into(),
        checks: Vec::new(),
        checks_unfinished: false,
        changes_review: None,
        conflict: false,
        conflict_unknown: false,
        base: None,
        behind: false,
        draft: false,
        review_required: false,
        rule_blocks: false,
        rules_unknown: false,
        merged_head: None,
    }
}

/// Facts of an item whose pull requests `prs` were reported at 10 ms.
pub(super) fn reported(prs: Vec<PrFacts>) -> Facts {
    Facts {
        reported_at: Some(10),
        prs,
        ..Facts::default()
    }
}

fn see(phase: Phase, facts: &Facts) -> Observation {
    let board = tight(vec![item("t", phase)], 8);
    observe(&board, &board.items[0], facts).unwrap()
}

// Texts.

#[test]
fn every_stored_text_reads_back() {
    for p in Phase::ALL {
        assert_eq!(Phase::parse(p.as_str()), Some(p));
        assert_eq!(serde_json::to_value(p).unwrap(), p.as_str());
        assert_eq!(Ending::parse(p.as_str()), None, "a phase is no ending");
    }
    for e in Ending::ALL {
        assert_eq!(Ending::parse(e.as_str()), Some(e));
        assert_eq!(serde_json::to_value(e).unwrap(), e.as_str());
    }
    for c in MoveCause::ALL {
        assert_eq!(MoveCause::parse(c.as_str()), Some(c));
        assert_eq!(serde_json::to_value(c).unwrap(), c.as_str());
    }
    for c in BlockCause::ALL {
        assert_eq!(BlockCause::parse(c.as_str()), Some(c));
        assert_eq!(serde_json::to_value(c).unwrap(), c.as_str());
    }
}

/// #2915: neither end of a start without a worker is a return, which would count a bounce.
#[test]
fn an_item_whose_worker_starts_holds_its_slot_and_goes_back_without_a_bounce() {
    assert!(!MoveCause::NoRoom.is_return() && !MoveCause::StartCancelled.is_return());
    let mut item = item("a", Phase::Implement).at(3);
    let observed = |item: &Item| {
        let starting = Facts {
            no_unit: true,
            ..Facts::default()
        };
        observe(&tight(vec![item.clone()], 8), item, &starting).unwrap()
    };
    let seen = observed(&item);
    assert_eq!((seen.ending, seen.blocks.len()), (None, 0));
    let held = tight(vec![item.clone()], 8);
    assert_eq!(Occupancy::of(&held).count(A, Phase::Implement), 1);
    let place = item.position;
    item.enter(Phase::Todo, 9);
    assert_eq!((item.bounces, item.position), (0, place));
    assert_eq!(item.phase(), Some(Phase::Todo));
    let free = tight(vec![item], 8);
    assert_eq!(Occupancy::of(&free).count(A, Phase::Implement), 0);
}

// Starts (FR-004, FR-013, FR-015, FR-017, FR-024).

#[test]
fn a_start_goes_to_its_target_when_there_is_room() {
    let board = tight(vec![item("t", Phase::Todo)], 1);
    assert_eq!(start(&board, "t"), Ok(Phase::Plan));
    let fast = start_check(&board, "c1", "t", &[A.into()], Phase::Implement);
    assert_eq!(fast, Ok(Phase::Implement));
}

#[test]
fn a_full_phase_is_named_with_its_count_and_limit() {
    // The other item is another coordinator's: a phase counts every coordinator (FR-010).
    let other = item("o", Phase::Plan)
        .of("c2", A)
        .blocked(BlockCause::Question);
    let board = tight(vec![item("t", Phase::Todo), other], 8);
    let full = Full::Phase {
        phase: Phase::Plan,
        count: 1,
        limit: 1,
    };
    let refusal = start(&board, "t").unwrap_err();
    assert_eq!(refusal, StartRefusal::NoCapacity { full });
    assert_eq!(refusal.code(), "no_capacity");
    // The fast path looks at IMPLEMENT, which is free, and the other way round.
    let fast = start_check(&board, "c1", "t", &[A.into()], Phase::Implement);
    assert_eq!(fast, Ok(Phase::Implement));
    let board = tight(vec![item("t", Phase::Todo), item("o", Phase::Implement)], 8);
    assert_eq!(start(&board, "t"), Ok(Phase::Plan));
    let fast = start_check(&board, "c1", "t", &[A.into()], Phase::Implement).unwrap_err();
    let full = Full::Phase {
        phase: Phase::Implement,
        count: 1,
        limit: 1,
    };
    assert_eq!(fast, StartRefusal::NoCapacity { full });
}

#[test]
fn a_phase_over_its_lowered_limit_refuses_with_the_real_count() {
    let mut items: Vec<_> = (0..3)
        .map(|n| item(&format!("o{n}"), Phase::Plan))
        .collect();
    items.push(item("t", Phase::Todo));
    let full = Full::Phase {
        phase: Phase::Plan,
        count: 3,
        limit: 1,
    };
    let got = start(&tight(items, 8), "t");
    assert_eq!(got, Err(StartRefusal::NoCapacity { full }));
}

#[test]
fn the_global_cap_counts_plan_and_implement_over_all_projects() {
    let items = vec![
        item("t", Phase::Todo),
        item("o1", Phase::Plan).of("c2", B),
        item("o2", Phase::Implement).of("c2", B),
        item("o3", Phase::Ci),
        item("o4", Phase::ReviewShip),
    ];
    assert_eq!(start(&tight(items.clone(), 3), "t"), Ok(Phase::Plan));
    let full = Full::GlobalCap { count: 2, limit: 2 };
    let got = start(&tight(items, 2), "t");
    assert_eq!(got, Err(StartRefusal::NoCapacity { full }));
}

#[test]
fn a_start_refuses_what_is_no_waiting_item_of_the_queue() {
    let items = vec![
        item("theirs", Phase::Todo).of("c2", A),
        item("runs", Phase::Ci),
        ended("over", Ending::Cancelled),
        item("held", Phase::Todo).blocked(BlockCause::ProjectUnselected),
        item("far", Phase::Todo).of("c1", "remote:github.com/acme/z"),
    ];
    let board = tight(items, 8);
    for (task, code) in [
        ("none", "unknown_task"),
        ("theirs", "unknown_task"),
        ("runs", "task_running"),
        ("over", "task_finished"),
        ("held", "task_blocked"),
        ("far", "project_not_assigned"),
    ] {
        assert_eq!(start(&board, task).unwrap_err().code(), code, "{task}");
    }
}

#[test]
fn an_item_starts_once_its_dependency_is_in_ci() {
    for (dep, starts) in [
        (item("d", Phase::Todo), false),
        (item("d", Phase::Plan), false),
        (item("d", Phase::Implement), false),
        (item("d", Phase::Ci), true),
        (item("d", Phase::Ci).slotless(), true),
        (item("d", Phase::ReviewShip), true),
        (ended("d", Ending::Done), true),
        (ended("d", Ending::Failed), false),
    ] {
        let state = dep.state.clone();
        let board = tight(vec![dep.of("c1", B), item("t", Phase::Todo).after("d")], 8);
        let want = if starts {
            Ok(Phase::Plan)
        } else {
            Err(StartRefusal::TaskWaiting { after: "d".into() })
        };
        assert_eq!(start(&board, "t"), want, "{state:?}");
    }
}

// Observations: forward moves (FR-006, FR-018, FR-023).

#[test]
fn the_forward_moves_are_those_of_the_table() {
    let plan = |plan, open_question| Facts {
        plan,
        open_question,
        ..Facts::default()
    };
    let one = |ci| reported(vec![pr("web", 1, PrState::Open, ci)]);
    let to_implement = Some((Phase::Implement, MoveCause::Planned));
    let to_ci = Some((Phase::Ci, MoveCause::Reported));
    let to_review = Some((Phase::ReviewShip, MoveCause::Green));
    for (phase, facts, want) in [
        (Phase::Todo, plan(true, false), None),
        (Phase::Plan, plan(false, false), None),
        (Phase::Plan, plan(true, false), to_implement),
        (Phase::Plan, plan(true, true), None),
        (Phase::Implement, plan(true, false), None),
        (Phase::Implement, reported(vec![]), None),
        (Phase::Implement, one(Ci::Unknown), to_ci),
        (Phase::Implement, one(Ci::Failing), to_ci),
        (Phase::Ci, one(Ci::Passing), to_review),
        (Phase::Ci, one(Ci::Pending), None),
        (Phase::Ci, one(Ci::None), None),
        (Phase::Ci, one(Ci::Unknown), None),
        (Phase::ReviewShip, one(Ci::Passing), None),
    ] {
        assert_eq!(see(phase, &facts).want, want, "{phase:?} {facts:?}");
    }
}

#[test]
fn green_is_the_latest_pull_request_of_every_repository() {
    let green = |prs| see(Phase::Ci, &reported(prs)).checks;
    let (open, merged) = (PrState::Open, PrState::Merged);
    for (prs, want) in [
        (vec![], Checks::NotReported),
        (
            vec![
                pr("api", 1, open, Ci::Passing),
                pr("web", 1, open, Ci::Pending),
            ],
            Checks::Pending,
        ),
        (
            vec![
                pr("api", 1, open, Ci::Pending),
                pr("web", 1, open, Ci::Failing),
            ],
            Checks::Failed,
        ),
        (
            vec![
                pr("web", 9, open, Ci::Passing),
                pr("web", 1, PrState::Closed, Ci::Failing),
            ],
            Checks::Green,
        ),
        (
            vec![
                pr("api", 1, merged, Ci::None),
                pr("web", 1, open, Ci::Passing),
            ],
            Checks::Green,
        ),
        (
            vec![pr("web", 1, PrState::Closed, Ci::Passing)],
            Checks::Pending,
        ),
    ] {
        assert_eq!(green(prs.clone()), want, "{prs:?}");
    }
}

#[test]
fn a_result_read_before_the_report_moves_nothing() {
    let mut facts = reported(vec![pr("web", 1, PrState::Open, Ci::Passing)]);
    for (facts_at, checks) in [
        (0, Checks::Pending),
        (9, Checks::Pending),
        (10, Checks::Green),
    ] {
        facts.prs[0].facts_at = facts_at;
        let seen = see(Phase::Ci, &facts);
        assert_eq!(seen.checks, checks, "{facts_at}");
        assert_eq!(seen.want.is_some(), checks == Checks::Green);
    }
}

#[test]
fn no_check_is_green_only_with_the_projects_setting() {
    let facts = reported(vec![pr("web", 1, PrState::Open, Ci::None)]);
    let mut board = tight(vec![item("t", Phase::Ci)], 8);
    let seen = observe(&board, &board.items[0], &facts).unwrap();
    assert_eq!((seen.checks, seen.want), (Checks::NoChecks, None));
    board.limits.get_mut(A).unwrap().no_checks_green = true;
    let seen = observe(&board, &board.items[0], &facts).unwrap();
    assert_eq!(seen.checks, Checks::Green);
    assert_eq!(seen.want, Some((Phase::ReviewShip, MoveCause::Green)));
}

// Observations: endings.

#[test]
fn the_endings_are_those_of_the_table() {
    let succeeded = Some(Outcome::Succeeded);
    let failed = Some(Outcome::Failed);
    let open = || vec![pr("web", 1, PrState::Open, Ci::Passing)];
    let merged = || vec![pr("web", 1, PrState::Merged, Ci::None)];
    let facts = |worker, done, prs: Vec<PrFacts>| Facts {
        worker,
        done,
        ..reported(prs)
    };
    let removed = |f: Facts| Facts {
        coordinator_removed: true,
        ..f
    };
    let no_unit = || Facts {
        no_unit: true,
        ..Facts::default()
    };
    let run = Worker::Running;
    let closed = |e| Some((e, MoveCause::Closed));
    let left = |e| Some((e, MoveCause::CoordinatorRemoved));
    let all_merged = Some((Ending::Done, MoveCause::Merged));
    for (phase, facts, want) in [
        // Merged by anyone: the worker is asked first (#3159), so nothing ends here.
        (Phase::Implement, facts(run, None, merged()), None),
        (Phase::Ci, facts(run, None, merged()), None),
        (Phase::ReviewShip, facts(run, None, merged()), None),
        (
            Phase::Ci,
            facts(
                run,
                None,
                [merged(), vec![pr("api", 2, PrState::Open, Ci::Passing)]].concat(),
            ),
            None,
        ),
        // A succeeded `done` without a pull request, before CI only.
        (
            Phase::Plan,
            facts(run, succeeded, vec![]),
            Some((Ending::Done, MoveCause::DoneWithoutPr)),
        ),
        (
            Phase::Implement,
            facts(run, succeeded, vec![]),
            Some((Ending::Done, MoveCause::DoneWithoutPr)),
        ),
        (Phase::Implement, facts(run, succeeded, open()), None),
        (Phase::Implement, facts(run, failed, vec![]), None),
        // The coordinator closes the unit.
        (
            Phase::Implement,
            facts(Worker::Closed, succeeded, vec![]),
            closed(Ending::Done),
        ),
        (
            Phase::Implement,
            facts(Worker::Closed, None, vec![]),
            closed(Ending::Failed),
        ),
        (
            Phase::ReviewShip,
            facts(Worker::Closed, succeeded, open()),
            closed(Ending::Failed),
        ),
        (
            Phase::Ci,
            facts(Worker::Closed, succeeded, merged()),
            all_merged,
        ),
        // A worker that failed is a mark, no end (FR-036).
        (Phase::Implement, facts(Worker::Failed, None, vec![]), None),
        // The coordinator is removed.
        (
            Phase::Todo,
            removed(Facts::default()),
            left(Ending::Cancelled),
        ),
        (
            Phase::Ci,
            removed(facts(run, succeeded, open())),
            left(Ending::Done),
        ),
        (
            Phase::Ci,
            removed(facts(run, None, open())),
            left(Ending::Failed),
        ),
        (Phase::Plan, removed(Facts::default()), left(Ending::Failed)),
        // Its worker had not started yet (#2915).
        (
            Phase::Implement,
            removed(no_unit()),
            left(Ending::Cancelled),
        ),
        (Phase::Implement, no_unit(), None),
        (Phase::Ci, facts(run, None, open()), None),
    ] {
        assert_eq!(see(phase, &facts).ending, want, "{phase:?} {facts:?}");
    }
}

// Observations: marks (FR-036).

#[test]
fn an_item_is_blocked_while_a_cause_holds() {
    let question = Facts {
        open_question: true,
        ..Facts::default()
    };
    let unselected = Facts {
        project_unselected: true,
        ..Facts::default()
    };
    let removed = Facts {
        project_removed: true,
        ..unselected.clone()
    };
    for (phase, facts, want) in [
        (Phase::Implement, &question, vec![BlockCause::Question]),
        (Phase::ReviewShip, &question, vec![BlockCause::Question]),
        (Phase::Todo, &question, vec![]),
        (
            Phase::Todo,
            &unselected,
            vec![BlockCause::ProjectUnselected],
        ),
        (Phase::Todo, &removed, vec![BlockCause::ProjectRemoved]),
        // A started item goes on when its project leaves the selection.
        (Phase::Ci, &removed, vec![]),
    ] {
        let got: Vec<_> = see(phase, facts).blocks.into_iter().collect();
        assert_eq!(got, want, "{phase:?} {facts:?}");
    }
}

#[test]
fn a_dependency_that_ended_undone_blocks_in_every_phase() {
    for phase in Phase::ALL {
        for (ending, blocked) in [
            (Ending::Failed, true),
            (Ending::Cancelled, true),
            (Ending::Rejected, true),
            (Ending::Done, false),
        ] {
            let board = tight(vec![ended("d", ending), item("t", phase).after("d")], 8);
            let seen = observe(&board, &board.items[1], &Facts::default()).unwrap();
            let got = seen.blocks.contains(&BlockCause::Dependency);
            assert_eq!(got, blocked, "{phase:?} {ending:?}");
        }
    }
}

#[test]
fn absorbing_keeps_since_when_an_item_waits_and_ends_it_without_a_want() {
    let mut board = tight(vec![item("t", Phase::Plan)], 8);
    let ready = Facts {
        plan: true,
        ..Facts::default()
    };
    let seen = observe(&board, &board.items[0], &ready).unwrap();
    for now in [100, 200] {
        assert_eq!(absorb(&mut board, "t", &seen, now), None);
        assert_eq!(board.items[0].open().unwrap().want.unwrap().since, 100);
    }
    let over = Facts {
        coordinator_removed: true,
        ..ready
    };
    let seen = observe(&board, &board.items[0], &over).unwrap();
    let change = absorb(&mut board, "t", &seen, 300);
    let want = Change::Ended {
        item: "t".into(),
        from: Phase::Plan,
        ending: Ending::Failed,
        cause: MoveCause::CoordinatorRemoved,
    };
    assert_eq!(change, Some(want));
    assert_eq!(board.items[0].state, ItemState::Ended(Ending::Failed));
    assert_eq!(observe(&board, &board.items[0], &over), None);
}

// Moves (FR-005, FR-008, FR-010).

#[test]
fn a_ready_item_enters_a_phase_below_its_limit_only() {
    let waiting = item("t", Phase::Plan).wants(Phase::Implement, 5);
    let mut board = tight(vec![waiting.clone(), item("o", Phase::Implement)], 8);
    assert_eq!(settle(&mut board, NOW), []);
    assert_eq!(
        wait_cause(&board, &board.items[0], Checks::NotReported),
        Some(WaitCause::Phase {
            phase: Phase::Implement,
            position: Some(1),
        })
    );
    board.items.pop();
    let moved = Change::Moved {
        item: "t".into(),
        from: Phase::Plan,
        to: Phase::Implement,
        cause: MoveCause::Planned,
    };
    assert_eq!(settle(&mut board, NOW), [moved]);
    let open = board.items[0].open().unwrap();
    assert_eq!((open.since, open.want), (NOW, None));
    assert_eq!(settle(&mut board, NOW), [], "running it again is nothing");
}

#[test]
fn one_free_slot_starts_a_row_of_moves() {
    let mut board = tight(
        vec![
            item("p", Phase::Plan).wants(Phase::Implement, 9),
            item("i", Phase::Implement).wants(Phase::Ci, 8),
            item("c", Phase::Ci).wants(Phase::ReviewShip, 7),
        ],
        8,
    );
    assert_eq!(settle(&mut board, NOW).len(), 3);
    assert_eq!(
        phases(&board),
        [
            ("p", Phase::Implement, true),
            ("i", Phase::Ci, true),
            ("c", Phase::ReviewShip, true)
        ]
    );
}

#[test]
fn a_planned_item_passes_the_global_cap() {
    let mut board = tight(vec![item("t", Phase::Plan).wants(Phase::Implement, 1)], 1);
    assert_eq!(settle(&mut board, NOW).len(), 1);
}

#[test]
fn a_slot_goes_to_each_coordinators_best_position_the_longest_waiting_first() {
    let plan = |id, coordinator, position, since| {
        item(id, Phase::Plan)
            .of(coordinator, A)
            .at(position)
            .wants(Phase::Implement, since)
    };
    let mut board = tight(
        vec![
            // The oldest wait of all, but not its coordinator's best position.
            plan("a2", "c1", 4, 1),
            plan("a1", "c1", 2, 30),
            plan("b1", "c2", 7, 20),
            plan("b2", "c2", 8, 10),
        ],
        8,
    );
    let mut order = Vec::new();
    for _ in 0..4 {
        for change in settle(&mut board, NOW) {
            let Change::Moved { item, .. } = change else {
                panic!("{change:?}")
            };
            board.items.retain(|i| i.id != item);
            order.push(item);
        }
    }
    assert_eq!(order, ["b1", "b2", "a1", "a2"]);
}

#[test]
fn a_blocked_item_is_passed_over_and_keeps_its_slot() {
    let mut board = tight(
        vec![
            item("t", Phase::Plan)
                .wants(Phase::Implement, 1)
                .blocked(BlockCause::Question),
            item("o", Phase::Plan).at(5).wants(Phase::Implement, 9),
        ],
        8,
    );
    settle(&mut board, NOW);
    assert_eq!(
        phases(&board),
        [("t", Phase::Plan, true), ("o", Phase::Implement, true)]
    );
    assert_eq!(
        wait_cause(&board, &board.items[0], Checks::NotReported),
        None,
        "BLOCKED says it already"
    );
}

// Paused dependents (FR-019).

/// A green item in CI, waiting for REVIEW/SHIP since `since`.
fn green(id: &str, since: i64) -> Item {
    item(id, Phase::Ci).wants(Phase::ReviewShip, since)
}

#[test]
fn a_green_dependent_gives_its_slot_to_the_item_it_comes_after() {
    let mut board = tight(
        vec![
            green("t", 1).after("d"),
            item("d", Phase::Implement).wants(Phase::Ci, 5),
        ],
        8,
    );
    let changes = settle(&mut board, NOW);
    let slot = Change::Slot {
        item: "t".into(),
        holds: false,
    };
    assert_eq!(changes[0], slot);
    assert_eq!(
        phases(&board),
        [("t", Phase::Ci, false), ("d", Phase::Ci, true)]
    );
    assert_eq!(Occupancy::of(&board).count(A, Phase::Ci), 1);
    assert_eq!(
        wait_cause(&board, &board.items[0], Checks::Green),
        Some(WaitCause::Dependency)
    );
    // Its dependency is ready in REVIEW/SHIP but fills it; CI has room again.
    board.items[1] = item("d", Phase::ReviewShip);
    settle(&mut board, NOW);
    assert_eq!(
        phases(&board),
        [("t", Phase::Ci, true), ("d", Phase::ReviewShip, true)]
    );
    // Merged: the dependent enters.
    board.items[1] = ended("d", Ending::Done);
    settle(&mut board, NOW);
    assert_eq!(phases(&board), [("t", Phase::ReviewShip, true)]);
}

#[test]
fn a_running_dependent_keeps_its_slot() {
    let mut board = tight(
        vec![item("t", Phase::Ci).after("d"), item("d", Phase::Implement)],
        8,
    );
    assert_eq!(settle(&mut board, NOW), []);
}

#[test]
fn a_chain_over_two_projects_is_paused_together() {
    let mut board = tight(
        vec![
            item("t3", Phase::ReviewShip).after("t2"),
            item("t2", Phase::ReviewShip).of("c1", B).after("t1"),
            item("t1", Phase::Ci).wants(Phase::ReviewShip, 1),
            item("o", Phase::ReviewShip).of("c2", "z"),
        ],
        8,
    );
    settle(&mut board, NOW);
    // Both dependents gave way, so the first of the chain entered and the next is ready again.
    // `t3` is ready too, but its slot in REVIEW/SHIP is taken by `t1`.
    assert_eq!(
        phases(&board),
        [
            ("t3", Phase::ReviewShip, false),
            ("t2", Phase::ReviewShip, true),
            ("t1", Phase::ReviewShip, true),
            ("o", Phase::ReviewShip, true),
        ]
    );
    assert_eq!(
        wait_cause(&board, &board.items[0], Checks::Green),
        Some(WaitCause::Phase {
            phase: Phase::ReviewShip,
            position: None,
        })
    );
    board.items[2] = ended("t1", Ending::Done);
    settle(&mut board, NOW);
    assert_eq!(phases(&board)[0], ("t3", Phase::ReviewShip, true));
}

#[test]
fn an_item_back_from_its_pause_goes_before_one_that_enters() {
    let mut board = tight(
        vec![
            green("new", 1),
            item("t", Phase::ReviewShip).after("d").at(9).slotless(),
            ended("d", Ending::Done),
        ],
        8,
    );
    settle(&mut board, NOW);
    assert_eq!(
        phases(&board),
        [("new", Phase::Ci, true), ("t", Phase::ReviewShip, true)]
    );
}

#[test]
fn a_slotless_item_in_ci_takes_a_slot_only_below_the_limit() {
    let ready = item("d", Phase::ReviewShip);
    let slotless = item("t", Phase::Ci)
        .after("d")
        .wants(Phase::ReviewShip, 1)
        .slotless();
    let mut board = tight(vec![slotless, ready, item("o", Phase::Ci)], 8);
    assert_eq!(settle(&mut board, NOW), [], "CI and REVIEW/SHIP are full");
    assert_eq!(phases(&board)[0], ("t", Phase::Ci, false));
    assert_eq!(Occupancy::of(&board).count(A, Phase::Ci), 1);
    board.items.pop();
    settle(&mut board, NOW);
    assert_eq!(phases(&board)[0], ("t", Phase::Ci, true));
}

#[test]
fn a_slotless_item_never_enters_a_full_phase() {
    // Its dependency is done and REVIEW/SHIP is full by another item: no exception (FR-019).
    let mut board = tight(
        vec![
            green("t", 1).after("d").slotless(),
            ended("d", Ending::Done),
            item("o1", Phase::ReviewShip),
            item("o2", Phase::Ci),
        ],
        8,
    );
    assert_eq!(settle(&mut board, NOW), []);
}

#[test]
fn what_an_item_in_ci_waits_for_is_its_checks() {
    let board = tight(vec![item("t", Phase::Ci)], 8);
    let reason = CiReason::NoAccess;
    for (checks, want) in [
        (Checks::Pending, Some(WaitCause::Checks)),
        (Checks::NoChecks, Some(WaitCause::NoChecks)),
        (Checks::Failed, Some(WaitCause::ChecksFailed)),
        (
            Checks::Unreadable(reason),
            Some(WaitCause::GithubUnreadable { reason }),
        ),
        (Checks::Green, None),
    ] {
        assert_eq!(wait_cause(&board, &board.items[0], checks), want);
    }
    let todo = item("t", Phase::Todo).after("d");
    let board = tight(vec![todo, item("d", Phase::Plan)], 8);
    let got = wait_cause(&board, &board.items[0], Checks::NotReported);
    assert_eq!(got, Some(WaitCause::Dependency));
}

#[test]
fn what_is_full_is_read_back_from_the_refusals_text() {
    for full in [
        Full::Phase {
            phase: Phase::Plan,
            count: 1,
            limit: 1,
        },
        Full::Phase {
            phase: Phase::ReviewShip,
            count: 11,
            limit: 10,
        },
        Full::GlobalCap { count: 8, limit: 8 },
    ] {
        let message = format!("{}: wait (now)", full.text());
        assert_eq!(Full::read(&message), Some(full), "{message}");
    }
    assert_eq!(Full::read("every daemon is full (2/2)"), None);
    assert_eq!(Full::read("no daemon has room"), None);
}

// The position in the wait for IMPLEMENT (#2903 FR-001, FR-003).

/// The items of `project` that wait for IMPLEMENT, by position: 1..=k without gap or repeat.
fn line<'a>(board: &'a Board, project: &str) -> Vec<&'a str> {
    let mut line = BTreeMap::new();
    for item in board.items.iter().filter(|i| i.project == project) {
        let cause = wait_cause(board, item, Checks::NotReported);
        if let Some(WaitCause::Phase {
            phase: Phase::Implement,
            position,
        }) = cause
        {
            let position = position.expect(&item.id);
            assert_eq!(line.insert(position, item.id.as_str()), None, "{position}");
        }
    }
    let count = u32::try_from(line.len()).unwrap();
    assert!(line.keys().copied().eq(1..=count), "{line:?}");
    line.into_values().collect()
}

/// One more place in IMPLEMENT of `project` goes to the item at position 1.
fn the_next_place_goes_to_the_first(board: &Board, project: &str) {
    let first = line(board, project)[0].to_owned();
    let mut freed = board.clone();
    freed.limits.get_mut(project).unwrap().implement += 1;
    settle(&mut freed, NOW);
    let open = freed.item(&first).unwrap().open().unwrap();
    assert_eq!((open.phase, open.holds_slot()), (Phase::Implement, true));
    assert_eq!(line(&freed, project), line(board, project)[1..]);
}

fn planned(id: &str, since: i64) -> Item {
    item(id, Phase::Plan).wants(Phase::Implement, since)
}

fn returned(id: &str, since: i64) -> Item {
    let mut item = item(id, Phase::Ci).wants(Phase::Implement, since);
    if let Some(want) = &mut item.open_mut().unwrap().want {
        want.cause = MoveCause::ChecksFailed;
    }
    item
}

/// A board on which IMPLEMENT is full, and no overflow is left for a return.
fn full(items: Vec<Item>) -> Board {
    let holder = item("full", Phase::Implement).at(90);
    let mut board = tight([vec![holder], items].concat(), 20);
    for limits in board.limits.values_mut() {
        limits.return_overflow = 0;
    }
    assert_eq!(settle(&mut board, NOW), []);
    board
}

#[test]
fn the_line_for_implement_is_in_the_order_in_which_places_are_given() {
    let mut board = full(vec![
        planned("late", 9).at(1),
        planned("early", 3).of("c2", A).at(7),
        item("resumed", Phase::Implement).slot(Slot::AfterHold { since: 8 }),
        returned("return", 8),
        planned("first", 9).first(1),
    ]);
    board = with_pool(board, &machine(), 5, &["full"]);
    let order = ["first", "return", "resumed", "early", "late"];
    assert_eq!(line(&board, A), order);
    for from in 0..order.len() {
        assert_eq!(line(&board, A), order[from..]);
        the_next_place_goes_to_the_first(&board, A);
        board.items.retain(|i| i.id != order[from]);
    }
}

#[test]
fn what_does_not_wait_for_implement_has_no_position_and_is_not_counted() {
    let mut held = planned("held", 1);
    held.open_mut().unwrap().slot = Slot::OnHold;
    let board = full(vec![
        planned("blocked", 1).blocked(BlockCause::Question),
        held,
        item("todo", Phase::Todo),
        item("plan", Phase::Plan),
        planned("dependent", 1).after("plan").slotless(),
        planned("waits", 5),
    ]);
    assert_eq!(line(&board, A), ["waits"]);
    the_next_place_goes_to_the_first(&board, A);
}

#[test]
fn a_task_that_waits_for_its_machine_only_has_no_position() {
    let back = item("resumed", Phase::Implement).slot(Slot::AfterHold { since: 3 });
    let mut board = with_pool(full(vec![back, planned("waits", 5)]), &machine(), 0, &[]);
    assert_eq!(line(&board, A), ["resumed", "waits"], "IMPLEMENT is full");
    board.limits.get_mut(A).unwrap().implement = 2;
    let cause = wait_cause(&board, &board.items[1], Checks::NotReported);
    assert_eq!(cause, Some(WaitCause::Machine));
    assert_eq!(line(&board, A), ["waits"]);
}

#[test]
fn a_paused_task_in_plan_that_is_ready_for_implement_stands_with_its_move() {
    let board = full(vec![
        item("plan", Phase::Plan),
        planned("early", 3).at(1),
        planned("paused", 5).slotless().at(2),
        planned("late", 7).at(3),
    ]);
    assert_eq!(line(&board, A), ["early", "paused", "late"]);
    the_next_place_goes_to_the_first(&board, A);
}

#[test]
fn a_task_that_also_lacks_the_limit_over_all_projects_keeps_its_position() {
    let back = item("resumed", Phase::Implement).slot(Slot::AfterHold { since: 3 });
    let mut board = full(vec![back, planned("behind", 5)]);
    board.global_cap = 2;
    assert_eq!(line(&board, A), ["resumed", "behind"]);
    board.limits.get_mut(A).unwrap().implement = 2;
    settle(&mut board, NOW);
    assert_eq!(phases(&board)[2], ("behind", Phase::Implement, true));
    assert_eq!(line(&board, A), ["resumed"]);
}

#[test]
fn a_place_kept_for_a_first_task_leaves_the_positions_of_the_others() {
    let first = item("first", Phase::Implement)
        .slot(Slot::AfterHold { since: 9 })
        .first(1);
    let mut board = full(vec![first, planned("early", 3), planned("late", 5).at(1)]);
    board = with_pool(board, &machine(), 0, &["full"]);
    let kept = |board: &Board| {
        line(board, A)
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(kept(&board), ["first", "early", "late"]);
    board.limits.get_mut(A).unwrap().implement = 2;
    assert_eq!(settle(&mut board, NOW), [], "the free place is kept");
    assert_eq!(
        kept(&board),
        ["early", "late"],
        "the first lacks its machine"
    );
}

#[test]
fn a_blocked_task_that_returns_has_no_position_and_is_placed_first() {
    let blocked = returned("blocked", 9).blocked(BlockCause::Question);
    let mut board = full(vec![planned("waits", 5), blocked]);
    assert_eq!(line(&board, A), ["waits"]);
    board.limits.get_mut(A).unwrap().implement = 2;
    settle(&mut board, NOW);
    assert_eq!(phases(&board)[2].1, Phase::Implement);
    assert_eq!(line(&board, A), ["waits"]);
}

#[test]
fn coordinators_share_the_line_of_a_project_and_projects_have_their_own() {
    let mut board = full(vec![
        planned("a1", 5).at(1),
        planned("a2", 1).at(2),
        planned("b1", 3).of("c2", A).at(9),
        item("other", Phase::Implement).of("c1", B),
        planned("p1", 8).of("c1", B),
        planned("p2", 4).of("c2", B),
    ]);
    assert_eq!(line(&board, A), ["b1", "a1", "a2"]);
    assert_eq!(line(&board, B), ["p2", "p1"]);
    the_next_place_goes_to_the_first(&board, A);
    the_next_place_goes_to_the_first(&board, B);
    board.items.retain(|i| i.id != "a1");
    assert_eq!(line(&board, A), ["a2", "b1"], "the longest waiting first");
}

// A task with several pull requests (#2814 FR-039).

/// Facts of an item whose worker said that more follows, with `prs` reported.
fn more(prs: Vec<PrFacts>) -> Facts {
    Facts {
        more_follows: true,
        ..reported(prs)
    }
}

fn merged(repository: &str, number: u64) -> PrFacts {
    pr(repository, number, PrState::Merged, Ci::Passing)
}

#[test]
fn a_part_with_more_to_follow_brings_the_item_back_and_ends_nothing() {
    let back = Some((Phase::Implement, MoveCause::PartMerged));
    for phase in [Phase::Ci, Phase::ReviewShip] {
        let seen = see(phase, &more(vec![merged("a", 7)]));
        assert_eq!((seen.ending, seen.want), (None, back), "{phase:?}");
        assert_eq!(seen.part, ["a#7"]);
    }
    for phase in [Phase::Plan, Phase::Implement] {
        let seen = see(phase, &more(vec![merged("a", 7)]));
        assert_eq!((seen.ending, seen.want), (None, None), "{phase:?}");
        assert_eq!(seen.part, ["a#7"]);
    }
}

#[test]
fn a_part_is_over_when_the_latest_of_every_repository_merged() {
    let open = pr("b", 2, PrState::Open, Ci::Passing);
    let seen = see(Phase::Ci, &more(vec![merged("a", 7), open]));
    assert!(seen.part.is_empty(), "{seen:?}");
    let older = pr("a", 6, PrState::Open, Ci::Passing);
    let seen = see(Phase::Ci, &more(vec![older, merged("a", 7)]));
    assert_eq!((seen.ending, seen.part.len()), (None, 0));
    let seen = see(Phase::Ci, &more(vec![merged("a", 7), merged("b", 2)]));
    assert_eq!(seen.part, ["a#7", "b#2"]);
}

#[test]
fn the_rules_read_no_pull_request_of_an_earlier_part() {
    let handed = |prs: Vec<PrFacts>| Facts {
        evidence: Evidence::earlier_part(&["a#7".to_owned()]),
        ..reported(prs)
    };
    // Waiting for room in IMPLEMENT, it still wants back.
    let back = Some((Phase::Implement, MoveCause::PartMerged));
    assert_eq!(see(Phase::Ci, &handed(vec![merged("a", 7)])).want, back);
    let seen = see(Phase::Implement, &handed(vec![merged("a", 7)]));
    assert_eq!((seen.ending, seen.want, seen.part.len()), (None, None, 0));
    // The next one, which says nothing, ends it.
    let prs = vec![merged("a", 7), merged("a", 8)];
    let next = Some((Phase::Handoff, MoveCause::Merged));
    assert_eq!(see(Phase::Ci, &handed(prs)).want, next);
}

#[test]
fn done_with_success_ends_an_item_whose_parts_all_merged() {
    let facts = Facts {
        done: Some(Outcome::Succeeded),
        evidence: Evidence::earlier_part(&["a#7".to_owned()]),
        prs: vec![merged("a", 7)],
        ..Facts::default()
    };
    let done = Some((Ending::Done, MoveCause::Merged));
    for phase in [Phase::Implement, Phase::Ci, Phase::ReviewShip] {
        assert_eq!(see(phase, &facts).ending, done, "{phase:?}");
    }
    let closed = Facts {
        done: None,
        worker: Worker::Closed,
        ..facts
    };
    let failed = Some((Ending::Failed, MoveCause::Closed));
    assert_eq!(see(Phase::Implement, &closed).ending, failed);
}

#[test]
fn the_latest_word_of_a_worker_decides_whether_more_follows() {
    let mut follow = Follow::default();
    follow.say(true);
    follow.done();
    assert_eq!(follow, Follow::default(), "done withdraws it");
    follow.say(true);
    assert!(follow.more && follow.done_void, "the earlier done is void");
    follow.say(false);
    assert!(!follow.more && follow.done_void);
    follow.hand(&["a#7".to_owned()], 5);
    assert_eq!((follow.parts, follow.more, follow.part_at), (1, false, 5));
}

/// #3155 F7: a part that merges while its task is on hold ends the count of its returns too.
#[test]
fn a_part_that_merged_on_hold_starts_the_bounce_count_anew() {
    let mut held = item("a", Phase::Ci).slot(Slot::OnHold);
    held.bounces = 3;
    held.open_mut()
        .unwrap()
        .blocks
        .insert(BlockCause::BounceLimit);
    let mut board = tight(vec![held], 8);
    let seen = observe(&board, &board.items[0].clone(), &more(vec![merged("a", 7)])).unwrap();
    assert_eq!(seen.part, ["a#7"]);
    absorb(&mut board, "a", &seen, NOW);
    let item = &board.items[0];
    let blocked = item
        .open()
        .unwrap()
        .blocks
        .contains(&BlockCause::BounceLimit);
    assert_eq!((item.bounces, blocked), (0, false));
}
