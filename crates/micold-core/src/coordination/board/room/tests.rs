//! The room of the board (#2956): the generated invariants of data-model.md, the asks, the keeping
//! and what a chosen task lacks.

use super::super::returns::{seeds, small, Rng, World};
use super::super::tests::{item, tight, With, A, B, NOW};
use super::super::*;
use super::{asks, held_up, waited_for, walk, Class, Keeper, Reckoning, Step};

// `settle` of before #2956, copied as it was: the oracle of invariant 6.

fn has_room(board: &Board, project: &str, phase: Phase, returning: bool) -> bool {
    let limits = &board.limits[project];
    let most = if returning {
        limits.bound(phase)
    } else {
        limits.of(phase)
    };
    most.is_none_or(|most| Occupancy::of(board).count(project, phase) < most)
}

fn take_slots(board: &mut Board, changes: &mut Vec<Change>) {
    while let Some(at) = board
        .items
        .iter()
        .position(|i| i.open().is_some_and(Open::holds_slot) && paused(board, i))
    {
        let item = &mut board.items[at];
        let id = item.id.clone();
        if let Some(open) = item.open_mut() {
            open.slot = Slot::Paused;
        }
        changes.push(Change::Slot {
            item: id,
            holds: false,
        });
    }
}

fn admitted(
    board: &Board,
    groups: BTreeMap<(String, Phase), Vec<Waiting>>,
    returning: bool,
) -> Option<usize> {
    groups
        .into_iter()
        .filter(|((project, phase), _)| has_room(board, project, *phase, returning))
        .find_map(|(_, group)| first(group))
}

fn give_slot(board: &mut Board, changes: &mut Vec<Change>) -> bool {
    let groups = waiting(board, |item, open| {
        (!open.holds_slot() && ready(board, item))
            .then(|| ((item.project.clone(), open.phase), open.since))
    });
    let Some(at) = admitted(board, groups, false) else {
        return false;
    };
    let id = board.items[at].id.clone();
    if let Some(open) = board.items[at].open_mut() {
        open.slot = Slot::Taken;
    }
    changes.push(Change::Slot {
        item: id,
        holds: true,
    });
    true
}

fn move_one(board: &mut Board, returning: bool, now: i64, changes: &mut Vec<Change>) -> bool {
    let groups = waiting(board, |item, open| {
        movable(board, item, open)
            .filter(|w| w.cause.is_return() == returning)
            .map(|w| ((item.project.clone(), w.to), w.since))
    });
    let Some(at) = admitted(board, groups, returning) else {
        return false;
    };
    apply(board, at, now, changes);
    true
}

fn settle_before(board: &mut Board, now: i64) -> Vec<Change> {
    let mut changes = Vec::new();
    loop {
        take_slots(board, &mut changes);
        if !move_one(board, true, now, &mut changes)
            && !give_slot(board, &mut changes)
            && !move_one(board, false, now, &mut changes)
            && !exchange(board, now, &mut changes)
        {
            return changes;
        }
    }
}

/// What holds of every board that `settle` returned (data-model.md *Invariants* 3, 4 and 7).
pub(in super::super) fn check_settled(board: &Board) {
    let mut again = board.clone();
    assert_eq!(settle(&mut again, NOW), [], "it settles once: {board:#?}");
    let asks = asks(board);
    let (next, keepers) = walk(board, &asks);
    assert!(next.is_none(), "an ask that fits is left");
    let r = Reckoning::of(board);
    for keeper in &keepers {
        let need = &keeper.need;
        for kind in need.kinds.iter().filter(|k| !k.unknown()) {
            if r.free(kind, need) > 0 {
                continue;
            }
            let holders = r.holders(kind);
            assert!(
                !holders.is_empty() || r.leaving(kind),
                "nobody has {kind:?}"
            );
            for ask in asks.iter().filter(|a| holders.contains(&a.at)) {
                let by = held_up(
                    &r,
                    std::slice::from_ref(keeper),
                    Some(ask.at),
                    &ask.need.takes,
                );
                assert_eq!(by, None, "it holds up what it waits for: {board:#?}");
            }
        }
    }
    for item in &board.items {
        let first_in_todo = item.first.is_some() && item.phase() == Some(Phase::Todo);
        if first_in_todo && obstacle(board, item).is_some() {
            let at = |k: &Keeper| board.items[k.at].id == item.id;
            assert!(
                !keepers.iter().any(at),
                "{} keeps with an obstacle",
                item.id
            );
        }
    }
}

#[test]
fn no_generated_board_with_holds_and_marks_locks_up() {
    seeds(1_500, |rng| {
        let count = 3 + rng.below(8);
        World::new(rng, count, small)
            .with_orders(rng)
            .run(rng, true);
    });
}

/// Any board of up to eight items that need no host room, none on hold and none marked.
fn any_board(rng: &mut Rng) -> Board {
    let count = 2 + rng.below(7);
    let mut items = Vec::new();
    let mut paused: Option<(String, Phase)> = None;
    for n in 0..count {
        let phase = Phase::ALL[rng.below(5)];
        let mut i = item(&n.to_string(), phase)
            .of(["c1", "c2"][rng.below(2)], [A, B][rng.below(2)])
            .at(u32::try_from(n).unwrap());
        if let ItemState::Open(open) = &mut i.state {
            // The longest wait and the queue's order agree: only across groups they may differ.
            open.since = i64::try_from(n).unwrap();
            let moves = [
                (Phase::Implement, MoveCause::Planned),
                (Phase::Ci, MoveCause::Reported),
                (Phase::ReviewShip, MoveCause::Green),
                (Phase::Implement, MoveCause::ChecksFailed),
                (Phase::Ci, MoveCause::NewHead),
                (Phase::Plan, MoveCause::PlanInvalid),
                (Phase::Todo, MoveCause::RejectedToTodo),
            ];
            if phase != Phase::Todo && rng.below(3) > 0 {
                let (to, cause) = moves[rng.below(moves.len())];
                let since = i64::try_from(rng.below(50)).unwrap();
                if to != phase && (cause.is_return() || to > phase) {
                    open.want = Some(Want { to, cause, since });
                }
            }
            // Paused items of several groups go by the longest wait now: the one meant difference.
            let group = (i.project.clone(), phase);
            let same = paused.as_ref().is_none_or(|p| *p == group);
            if phase >= Phase::Ci && same && rng.below(4) == 0 {
                open.slot = Slot::Paused;
                paused = Some(group);
            }
            if rng.below(6) == 0 {
                open.blocks.insert(BlockCause::Question);
            }
        }
        if n > 0 && rng.below(3) == 0 {
            i.after = Some(rng.below(n).to_string());
        }
        items.push(i);
    }
    let mut board = tight(items, 8);
    for project in [A, B] {
        board.limits.insert(project.into(), small(rng));
    }
    board
}

/// Invariant 6 (SC-010).
#[test]
fn a_board_without_holds_and_marks_changes_as_before() {
    seeds(5_000, |rng| {
        let board = any_board(rng);
        let (mut new, mut old) = (board.clone(), board.clone());
        let mut changes = settle(&mut new, NOW);
        let mut before = settle_before(&mut old, NOW);
        for item in new.items.iter_mut().chain(&mut old.items) {
            item.judged = Judged::Accepted;
        }
        let key = |c: &Change| format!("{c:?}");
        assert_eq!(new, old, "{changes:?}\n{before:?}\n{board:#?}");
        changes.sort_by_key(key);
        before.sort_by_key(key);
        assert_eq!(changes, before);
    });
}

// The asks (data-model.md *Asks*).

pub(in super::super) fn machine() -> Pool {
    Pool::Machine("m".into())
}

/// `board` with one `pool` that every item needs and `free` places in it; `holders` have theirs.
pub(in super::super) fn with_pool(
    mut board: Board,
    pool: &Pool,
    free: u32,
    holders: &[&str],
) -> Board {
    let holders: BTreeSet<String> = holders.iter().map(|id| (*id).to_owned()).collect();
    let need = |i: &Item| {
        if holders.contains(&i.id) {
            HostNeed::Has
        } else {
            HostNeed::OneOf([pool.clone()].into())
        }
    };
    board.rooms = Some(Rooms {
        fresh: true,
        needs: board
            .items
            .iter()
            .map(|i| (i.id.clone(), need(i)))
            .collect(),
        pools: [(
            pool.clone(),
            PoolRoom {
                free,
                holders: holders.clone(),
                ..PoolRoom::default()
            },
        )]
        .into(),
        running: ["c1".to_owned(), "c2".to_owned()].into(),
        ..Rooms::default()
    });
    board
}

fn rooms(board: &mut Board) -> &mut Rooms {
    board.rooms.as_mut().unwrap()
}

fn returns(item: Item, to: Phase, since: i64) -> Item {
    let mut item = item.wants(to, since);
    if let ItemState::Open(open) = &mut item.state {
        open.want = Some(Want {
            to,
            cause: MoveCause::ChecksFailed,
            since,
        });
    }
    item
}

fn order(board: &Board) -> Vec<&str> {
    let ids = asks(board).into_iter();
    ids.map(|a| board.items[a.at].id.as_str()).collect()
}

fn start(board: &Board, task: &str) -> Result<Phase, StartRefusal> {
    let item = board.item(task).unwrap();
    let target = crate::coordination::queue::start_phase(item.fast_path);
    start_check(
        board,
        &item.coordinator,
        task,
        &[A.into(), B.into()],
        target,
    )
}

fn kept(first: &str) -> Result<Phase, StartRefusal> {
    let first = first.to_owned();
    Err(StartRefusal::KeptForFirst { first })
}

fn keeping(board: &Board) -> Vec<String> {
    keepers(board).into_iter().map(|(id, _)| id).collect()
}

const BACK: Slot = Slot::AfterHold { since: 5 };

fn slot_in(phase: Phase) -> Kind {
    Kind::Phase {
        project: A.into(),
        phase,
    }
}

#[test]
fn each_row_of_the_table_asks_for_its_room() {
    let host = Kind::Host([machine()].into());
    let all = Kind::AllProjects;
    let implement = || slot_in(Phase::Implement);
    let mut full_machine = item("t", Phase::Implement);
    full_machine.machine_wait = true;
    for (t, class, step, needs, takes) in [
        (
            returns(item("t", Phase::Ci), Phase::Implement, 1),
            Class::Return,
            Step::Move,
            vec![implement()],
            vec![implement(), all.clone()],
        ),
        (
            returns(item("t", Phase::Ci).slot(BACK), Phase::Implement, 1),
            Class::Return,
            Step::Move,
            vec![implement(), host.clone()],
            vec![implement(), all.clone(), host.clone()],
        ),
        (
            item("t", Phase::ReviewShip).slotless(),
            Class::WithoutSlot,
            Step::Slot,
            vec![slot_in(Phase::ReviewShip)],
            vec![slot_in(Phase::ReviewShip)],
        ),
        (
            item("t", Phase::Implement).slot(BACK),
            Class::WithoutSlot,
            Step::Slot,
            vec![implement(), all.clone(), host.clone()],
            vec![implement(), all.clone(), host.clone()],
        ),
        (
            item("t", Phase::Plan).wants(Phase::Implement, 1).slot(BACK),
            Class::WithoutSlot,
            Step::Move,
            vec![implement(), all.clone(), host.clone()],
            vec![implement(), all.clone(), host.clone()],
        ),
        (
            item("t", Phase::Plan).wants(Phase::Implement, 1),
            Class::Forward,
            Step::Move,
            vec![implement()],
            vec![implement()],
        ),
        (
            item("t", Phase::Todo).first(2),
            Class::First(std::cmp::Reverse(2)),
            Step::Elsewhere,
            vec![slot_in(Phase::Plan), all.clone(), host.clone()],
            vec![slot_in(Phase::Plan), all.clone(), host.clone()],
        ),
        (
            full_machine,
            Class::Return,
            Step::Elsewhere,
            vec![host.clone()],
            vec![host.clone()],
        ),
    ] {
        let board = with_pool(tight(vec![t.clone()], 8), &machine(), 0, &[]);
        let found = asks(&board);
        assert_eq!(found.len(), 1, "{t:?}");
        assert_eq!((found[0].class, found[0].step), (class, step), "{t:?}");
        assert_eq!(found[0].need.kinds, needs, "{t:?}");
        assert_eq!(found[0].need.takes, takes, "{t:?}");
    }
    for silent in [
        item("t", Phase::Todo),
        item("t", Phase::Implement),
        item("t", Phase::Ci).slot(Slot::OnHold),
        item("t", Phase::Plan)
            .wants(Phase::Implement, 1)
            .blocked(BlockCause::Question),
    ] {
        let board = with_pool(tight(vec![silent], 8), &machine(), 3, &[]);
        assert_eq!(order(&board), [""; 0]);
    }
}

#[test]
fn the_order_is_first_marks_then_returns_then_the_longest_wait_then_forward_moves() {
    let board = tight(
        vec![
            item("forward", Phase::Plan).wants(Phase::Implement, 1),
            item("late", Phase::Implement).slot(Slot::AfterHold { since: 9 }),
            item("early", Phase::Implement)
                .slot(Slot::AfterHold { since: 3 })
                .at(7),
            returns(item("return", Phase::Ci), Phase::Implement, 8),
            item("first", Phase::Plan)
                .wants(Phase::Implement, 9)
                .first(1),
            returns(item("last marked", Phase::Ci), Phase::Implement, 9).first(2),
        ],
        8,
    );
    let board = with_pool(board, &machine(), 1, &[]);
    assert_eq!(
        order(&board),
        ["last marked", "first", "return", "early", "late", "forward"]
    );
}

#[test]
fn a_resumed_item_gets_the_place_on_its_machine_after_a_return_that_waits_there() {
    let mut waits = item("return", Phase::Implement);
    waits.machine_wait = true;
    let resumed = item("resumed", Phase::Plan).slot(BACK);
    for (free, slot) in [(1, BACK), (2, Slot::Taken)] {
        let board = tight(vec![waits.clone(), resumed.clone()], 8);
        let mut board = with_pool(board, &machine(), free, &[]);
        settle(&mut board, NOW);
        assert_eq!(board.items[1].open().unwrap().slot, slot, "{free} free");
        assert_eq!(host_order(&board), [("return".to_owned(), true)]);
    }
}

#[test]
fn a_start_for_which_no_pod_can_be_made_makes_no_ask() {
    let board = || {
        let first = item("t", Phase::Todo).first(1);
        with_pool(tight(vec![first], 8), &Pool::Pods, 1, &[])
    };
    let mut quiet = board();
    rooms(&mut quiet).quiet_until = Some(77);
    let mut waits = board();
    rooms(&mut waits).coordinator_waits = true;
    let mut away = board();
    let unreachable = ("t".to_owned(), HostNeed::Unreachable);
    rooms(&mut away).needs.extend([unreachable]);
    for (board, found) in [
        (quiet, Obstacle::NoSpace { next_try: 77 }),
        (waits, Obstacle::CoordinatorFirst),
        (away, Obstacle::Unreachable),
    ] {
        assert_eq!(order(&board), [""; 0], "{found:?}");
        assert_eq!(obstacle(&board, &board.items[0]), Some(found));
    }
}

/// Plan review round 3 F1: a first task in TODO that `start_check` refuses for anything but room
/// makes no ask, so it takes no place in the reckoning (invariant 9).
#[test]
fn every_refusal_of_a_start_is_about_room_or_an_obstacle() {
    let first = || item("t", Phase::Todo).first(1);
    let check = |items: Vec<Item>, change: &dyn Fn(&mut Board), found: Option<Obstacle>| {
        let mut board = with_pool(tight(items, 8), &machine(), 1, &[]);
        change(&mut board);
        let t = board.item("t").unwrap();
        assert_eq!(obstacle(&board, t), found, "{t:?}");
        let asked = order(&board).contains(&"t");
        assert_eq!(asked, found.is_none(), "{t:?}");
    };
    let same = |_: &mut Board| {};
    check(vec![first()], &same, None);
    check(
        vec![first().after("a"), item("a", Phase::Implement)],
        &same,
        Some(Obstacle::Dependency),
    );
    for cause in [BlockCause::ProjectUnselected, BlockCause::Dependency] {
        check(vec![first().blocked(cause)], &same, Some(Obstacle::Blocked));
    }
    // PLAN is full, but of a task on the board: room.
    check(vec![first(), item("o", Phase::Plan)], &same, None);
    let failed = |b: &mut Board| b.items[0].start = StartState::Failed;
    check(vec![first()], &failed, Some(Obstacle::StartFailed));
    let no_space = |b: &mut Board| b.items[0].start = StartState::NoSpace { next_try: 9 };
    let next = Obstacle::NoSpace { next_try: 9 };
    check(vec![first()], &no_space, Some(next));
    let stopped = |b: &mut Board| rooms(b).running.clear();
    check(vec![first()], &stopped, Some(Obstacle::CoordinatorStopped));
}

/// Invariant 9: the dependency of a first task is resumed and waits for the very places that the
/// first task would take. The dependency gets them.
#[test]
fn a_resumed_dependency_gets_the_place_its_first_task_would_take() {
    let board = tight(
        vec![
            item("t", Phase::Todo).first(1).after("a"),
            item("a", Phase::Plan).slot(BACK),
        ],
        1,
    );
    let mut board = with_pool(board, &machine(), 1, &[]);
    assert_eq!(keeping(&board), [""; 0]);
    settle(&mut board, NOW);
    assert_eq!(board.items[1].open().unwrap().slot, Slot::Taken);
}

// Keeping room (FR-017, FR-018).

#[test]
fn a_first_task_keeps_the_free_place_from_a_start_and_from_the_others() {
    let items = vec![
        item("t", Phase::Todo).first(1).at(5),
        item("o", Phase::Todo),
        item("resumed", Phase::Plan).slot(BACK),
    ];
    let mut board = with_pool(tight(items, 8), &machine(), 5, &[]);
    settle(&mut board, NOW);
    assert_eq!(board.items[2].open().unwrap().slot, BACK, "it waits behind");
    assert_eq!(keeping(&board), ["t"]);
    assert_eq!(start(&board, "o"), kept("t"));
    assert_eq!(start(&board, "t"), Ok(Phase::Plan));
    // With a second place there is one for each.
    board.limits.get_mut(A).unwrap().plan = 2;
    assert_eq!(start(&board, "o"), Ok(Phase::Plan));
}

#[test]
fn a_first_task_keeps_each_kind_while_it_waits_for_another() {
    // It lacks a place on the machine only, and `run` has it: PLAN stays free for it.
    let items = vec![
        item("t", Phase::Todo).first(1),
        item("o", Phase::Todo),
        item("run", Phase::Implement),
    ];
    let board = with_pool(tight(items, 8), &machine(), 0, &["run"]);
    assert_eq!(start(&board, "o"), kept("t"));
    assert_eq!(kept_pools(&board, None).get(&machine()), Some(&"t".into()));
    // In another phase and on another machine nothing is kept.
    let mut other = board.clone();
    let elsewhere = Pool::Machine("n".into());
    let need = HostNeed::OneOf([elsewhere.clone()].into());
    rooms(&mut other).needs.insert("o".into(), need);
    let free = PoolRoom {
        free: 1,
        ..PoolRoom::default()
    };
    rooms(&mut other).pools.insert(elsewhere, free);
    other.items[1].fast_path = true;
    other.limits.get_mut(A).unwrap().implement = 2;
    assert_eq!(start(&other, "o"), Ok(Phase::Implement));
}

#[test]
fn a_first_task_keeps_nothing_when_only_the_outside_has_the_room() {
    let items = vec![item("t", Phase::Todo).first(1), item("o", Phase::Todo)];
    let mut board = with_pool(tight(items, 8), &machine(), 0, &[]);
    let pool = rooms(&mut board).pools.get_mut(&machine()).unwrap();
    pool.outside.insert(Outside::UserSessions);
    let found = obstacle(&board, &board.items[0]);
    assert_eq!(found, Some(Obstacle::Outside(vec![Outside::UserSessions])));
    assert_eq!(start(&board, "o"), Ok(Phase::Plan));
    // A place that is being given back counts as room to come.
    let pool = rooms(&mut board).pools.get_mut(&machine()).unwrap();
    pool.leaving = 1;
    assert_eq!(start(&board, "o"), kept("t"));
}

/// Its machine is full of the user's sessions, or its coordinator does not run: the place in IMPLEMENT
/// that it needs too goes to another task.
#[test]
fn a_first_task_with_an_obstacle_takes_no_place_from_others() {
    for runs in [true, false] {
        let mut first = item("t", Phase::Todo).first(1);
        first.fast_path = true;
        let items = vec![first, item("p", Phase::Plan).wants(Phase::Implement, 1)];
        let mut board = with_pool(tight(items, 1), &machine(), 0, &["p"]);
        let rooms = rooms(&mut board);
        let pool = rooms.pools.get_mut(&machine()).unwrap();
        pool.holders.clear();
        pool.outside.insert(Outside::UserSessions);
        if !runs {
            pool.free = 1;
            rooms.running.clear();
        }
        settle(&mut board, NOW);
        assert_eq!(board.items[1].phase(), Some(Phase::Implement), "{runs}");
    }
}

#[test]
fn a_marked_task_that_is_not_ready_keeps_nothing() {
    for blocked in [
        returns(item("t", Phase::Ci), Phase::Implement, 1).blocked(BlockCause::WorkspaceLost),
        item("t", Phase::Todo).blocked(BlockCause::ProjectUnselected),
        returns(item("t", Phase::Ci), Phase::Implement, 1).blocked(BlockCause::ProjectUnselected),
        item("t", Phase::ReviewShip).slotless().after("i"),
    ] {
        let items = vec![blocked.first(1), item("i", Phase::Implement)];
        let mut board = with_pool(tight(items, 8), &machine(), 1, &[]);
        board.limits.get_mut(A).unwrap().return_overflow = 0;
        assert_eq!(keeping(&board), [""; 0]);
    }
}

/// The spec's case: every place for a pod belongs to parked workers whose checks failed and who
/// wait for the slot that the first task needs too.
#[test]
fn a_first_task_does_not_hold_up_those_whose_pods_it_waits_for() {
    let mut first = item("t", Phase::Todo).first(1);
    first.fast_path = true;
    let items = vec![
        first,
        returns(item("a", Phase::Ci), Phase::Implement, 1),
        returns(item("b", Phase::Ci), Phase::Implement, 2).at(1),
        item("o", Phase::Plan).wants(Phase::Implement, 1),
    ];
    let mut board = with_pool(tight(items, 8), &Pool::Pods, 0, &["a", "b"]);
    board.limits.get_mut(A).unwrap().return_overflow = 0;
    board.items.push(item("full", Phase::Implement));
    assert_eq!(keeping(&board), ["t"]);
    board.items[4].state = ItemState::Ended(Ending::Done);
    settle(&mut board, NOW);
    assert_eq!(board.items[1].phase(), Some(Phase::Implement));
    // `o` has no pod and is not waited for: the slot that frees next is not for it.
    board.items[1].state = ItemState::Ended(Ending::Done);
    board.items[2].state = ItemState::Ended(Ending::Done);
    rooms(&mut board).pools.get_mut(&Pool::Pods).unwrap().free = 1;
    settle(&mut board, NOW);
    assert_eq!(board.items[3].phase(), Some(Phase::Plan));
    assert_eq!(start(&board, "t"), Ok(Phase::Implement));
}

/// A place under the limit over all projects that planned tasks hold, who wait for the slot.
#[test]
fn a_first_task_lets_the_planned_ones_pass_that_hold_the_last_place_over_all_projects() {
    let mut first = item("t", Phase::Todo).first(1);
    first.fast_path = true;
    let items = vec![first, item("p", Phase::Plan).wants(Phase::Implement, 1)];
    let mut board = with_pool(tight(items, 1), &machine(), 3, &["p"]);
    settle(&mut board, NOW);
    assert_eq!(board.items[1].phase(), Some(Phase::Implement));
}

#[test]
fn of_two_first_tasks_only_the_one_marked_last_keeps_room_from_the_other() {
    let items = vec![
        item("old", Phase::Todo).first(1),
        item("new", Phase::Todo).first(2).at(1),
    ];
    let board = with_pool(tight(items, 8), &machine(), 5, &[]);
    assert_eq!(start(&board, "new"), Ok(Phase::Plan));
    assert_eq!(start(&board, "old"), kept("new"));
}

#[test]
fn a_first_return_keeps_the_overflow_and_the_exchange_still_happens() {
    let items = vec![
        returns(item("t", Phase::Ci), Phase::Implement, 5).first(1),
        returns(item("o", Phase::Ci), Phase::Implement, 1).at(1),
        item("i", Phase::Implement),
    ];
    let mut board = with_pool(tight(items, 8), &machine(), 1, &[]);
    board.limits.get_mut(A).unwrap().ci = 2;
    board.limits.get_mut(A).unwrap().return_overflow = 1;
    settle(&mut board, NOW);
    assert_eq!(board.items[0].phase(), Some(Phase::Implement));
    assert_eq!(board.items[1].phase(), Some(Phase::Ci));

    let circle = vec![
        item("t", Phase::Todo).first(1),
        returns(item("o", Phase::Ci), Phase::Implement, 1),
        item("i", Phase::Implement).wants(Phase::Ci, 1),
    ];
    let mut board = with_pool(tight(circle, 8), &machine(), 1, &[]);
    board.items[0].fast_path = true;
    board.limits.get_mut(A).unwrap().return_overflow = 0;
    settle(&mut board, NOW);
    assert_eq!(board.items[1].phase(), Some(Phase::Implement));
    assert_eq!(board.items[2].phase(), Some(Phase::Ci));
}

#[test]
fn before_the_first_look_a_first_task_keeps_its_slots() {
    let items = vec![item("t", Phase::Todo).first(1), item("o", Phase::Todo)];
    let board = tight(items, 8);
    assert_eq!(start(&board, "o"), kept("t"));
}

// What a chosen task lacks (FR-019).

#[test]
fn the_takers_of_each_full_kind_are_named_and_the_task_it_comes_after_cannot_be_picked() {
    let items = vec![
        item("t", Phase::Todo).after("a"),
        item("a", Phase::Plan),
        item("b", Phase::Implement).of("c2", B),
        item("free", Phase::Ci),
        item("held", Phase::Plan).slot(Slot::OnHold),
    ];
    let board = with_pool(tight(items, 2), &machine(), 1, &[]);
    let room = first_room(&board, "t");
    let full: Vec<_> = room
        .full
        .iter()
        .map(|f| (f.kind.clone(), f.count, f.limit, f.short))
        .collect();
    assert_eq!(
        full,
        [
            (slot_in(Phase::Plan), 1, Some(1), 1),
            (Kind::AllProjects, 2, Some(2), 1),
        ]
    );
    let taker = |task: &str, frees: &[usize], pickable| Taker {
        task: task.into(),
        frees: frees.to_vec(),
        pickable,
    };
    assert_eq!(
        room.takers,
        [taker("a", &[0, 1], false), taker("b", &[1], true)]
    );
    // A lowered limit: more than one has to go.
    let mut over = board.clone();
    over.global_cap = 1;
    assert_eq!(first_room(&over, "t").full[1].short, 2);
    let done = tight(vec![item("t", Phase::Todo)], 8);
    let free = with_pool(done, &machine(), 1, &[]);
    assert_eq!(first_room(&free, "t"), FirstRoom::default());
}

/// #2968: a hold of a task gives back the pod of its worker, whether that starts or runs, as it ends the
/// session on a shared machine.
#[test]
fn a_hold_of_a_taker_frees_its_place_wherever_that_is() {
    for pool in [Pool::Pods, machine()] {
        let items = vec![item("t", Phase::Todo), item("a", Phase::Implement)];
        let board = with_pool(tight(items, 8), &pool, 0, &["a"]);
        let room = first_room(&board, "t");
        assert_eq!((room.full.len(), room.full[0].short), (1, 1));
        assert_eq!(room.takers[0].frees, [0], "{pool:?}");
    }
}

/// `items` whose workers gave their pods back, with `free` places.
fn without_pods(items: Vec<Item>, free: u32) -> Board {
    let ids = items.iter().map(|i| i.id.clone()).collect();
    let mut board = with_pool(tight(items, 8), &Pool::Pods, free, &[]);
    rooms(&mut board).gone = ids;
    board
}

/// How `id` stands after a settle: its phase, its slot, whether its pod was given a place and whether
/// that place is all it lacks.
fn settled(board: &mut Board, id: &str) -> (Phase, Slot, bool, bool) {
    settle(board, NOW);
    check_settled(board);
    let brought = rooms(board).brought.contains(id);
    let item = board.item(id).unwrap();
    let open = item.open().unwrap();
    (open.phase, open.slot, brought, lacks_pod_only(board, item))
}

fn shows(board: &Board, id: &str) -> Option<WaitCause> {
    wait_cause(board, board.item(id).unwrap(), Checks::NotReported)
}

/// #2968 FR-004, FR-007: a return, a resume and an admission get their slot only together with the place
/// of the pod, and show that they wait for room.
#[test]
fn an_item_without_a_pod_gets_slot_and_place_together() {
    let blocked = || {
        let mut item = returns(item("a", Phase::Ci), Phase::Implement, 1);
        if let Some(open) = item.open_mut() {
            open.blocks.insert(BlockCause::Dependency);
        }
        item
    };
    let returned_for = |cause| {
        let mut item = returns(item("a", Phase::ReviewShip), Phase::Implement, 1);
        if let Some(want) = item.open_mut().and_then(|o| o.want.as_mut()) {
            want.cause = cause;
        }
        item
    };
    let cases = [
        (
            returns(item("a", Phase::Ci), Phase::Implement, 1),
            Phase::Ci,
        ),
        (blocked(), Phase::Ci),
        (returned_for(MoveCause::Conflict), Phase::ReviewShip),
        (returned_for(MoveCause::ChangesRequested), Phase::ReviewShip),
        (
            item("a", Phase::Plan).wants(Phase::Implement, 1),
            Phase::Plan,
        ),
        (item("a", Phase::Implement).slot(BACK), Phase::Implement),
        (
            item("a", Phase::Implement).slot(Slot::Paused),
            Phase::Implement,
        ),
    ];
    for (case, was) in cases {
        let before = case.open().unwrap().slot;
        let mut none = without_pods(vec![case.clone()], 0);
        assert_eq!(
            settled(&mut none, "a"),
            (was, before, false, true),
            "{case:?}"
        );
        if case.open().unwrap().blocks.is_empty() {
            assert_eq!(shows(&none, "a"), Some(WaitCause::Machine), "{case:?}");
        }
        let mut one = without_pods(vec![case.clone()], 1);
        let gets = (Phase::Implement, Slot::Taken, true, false);
        assert_eq!(settled(&mut one, "a"), gets, "{case:?}");
        assert_eq!(rooms(&mut one).pools[&Pool::Pods].free, 0);
        // Only a look that was made for it gives a place.
        let mut old = without_pods(vec![case.clone()], 1);
        rooms(&mut old).fresh = false;
        assert!(!settled(&mut old, "a").2, "{case:?}");
    }
}

/// FR-016: what needs no worker needs no pod.
#[test]
fn an_item_without_a_pod_moves_on_without_one_when_its_worker_has_no_work() {
    let cases = [
        (
            item("a", Phase::Ci).wants(Phase::ReviewShip, 1),
            Phase::ReviewShip,
        ),
        (item("a", Phase::ReviewShip).slot(BACK), Phase::ReviewShip),
        (
            item("a", Phase::ReviewShip).slot(Slot::Paused),
            Phase::ReviewShip,
        ),
        (item("a", Phase::Implement).wants(Phase::Ci, 1), Phase::Ci),
    ];
    for (case, to) in cases {
        let mut board = without_pods(vec![case.clone()], 0);
        assert_eq!(
            settled(&mut board, "a"),
            (to, Slot::Taken, false, false),
            "{case:?}"
        );
    }
    // A paused one whose next phase is full takes its slot here: its work here is done.
    let done = item("a", Phase::Implement).slot(Slot::Paused);
    let next = item("full", Phase::Ci).at(2);
    let mut board = without_pods(vec![done.wants(Phase::Ci, 1), next], 0);
    rooms(&mut board).gone.remove("full");
    board.limits.values_mut().for_each(|l| l.ci = 1);
    let here = (Phase::Implement, Slot::Taken, false, false);
    assert_eq!(settled(&mut board, "a"), here);
    // The failure that reaches the limit asks the user, not the worker.
    let mut last = returns(item("a", Phase::Ci), Phase::Implement, 1);
    last.bounces = Limits::default().max_ci_bounces - 1;
    let mut board = without_pods(vec![last], 0);
    let (phase, _, brought, lacks) = settled(&mut board, "a");
    assert_eq!((phase, brought, lacks), (Phase::Implement, false, false));
}

/// #2956 FR-029: a slot whose worker has no pod gets one, or is given up for others; one of a BLOCKED
/// item, of a worker that still starts and of one of which nothing is known stays.
#[test]
fn a_slot_without_a_pod_is_given_up() {
    let works = || item("a", Phase::Implement);
    let mut one = without_pods(vec![works()], 1);
    let gets = (Phase::Implement, Slot::Taken, true, false);
    assert_eq!(settled(&mut one, "a"), gets);

    let waits = Slot::AfterHold { since: NOW };
    let mut none = without_pods(vec![works()], 0);
    let gives = (Phase::Implement, waits, false, true);
    assert_eq!(settled(&mut none, "a"), gives);
    // While the pod still goes nothing is asked of the cluster.
    let mut going = without_pods(vec![works()], 1);
    rooms(&mut going).needs = [("a".to_owned(), HostNeed::Unreachable)].into();
    assert_eq!(settled(&mut going, "a").1, waits);

    let mut asks = works();
    asks.open_mut().unwrap().blocks.insert(BlockCause::Question);
    let mut blocked = without_pods(vec![asks.clone()], 0);
    let keeps = (Phase::Implement, Slot::Taken, false, true);
    assert_eq!(settled(&mut blocked, "a"), keeps);
    assert!(settled(&mut without_pods(vec![asks], 1), "a").2);

    let mut starts = with_pool(tight(vec![works()], 8), &Pool::Pods, 0, &["a"]);
    assert_eq!(settled(&mut starts, "a").1, Slot::Taken);
    rooms(&mut starts).needs.clear();
    assert_eq!(settled(&mut starts, "a").1, Slot::Taken);
}

/// FR-007: a wish of a user for the one place goes before an older return, which waits for the next.
#[test]
fn a_return_leaves_the_place_that_a_user_waits_for() {
    let back = returns(item("a", Phase::Ci), Phase::Implement, 1);
    let mut board = without_pods(vec![back], 1);
    rooms(&mut board)
        .pools
        .get_mut(&Pool::Pods)
        .unwrap()
        .reserved = 1;
    assert_eq!(
        settled(&mut board, "a"),
        (Phase::Ci, Slot::Taken, false, true)
    );
}

/// A phase without a slot is what a return lacks then, so that it keeps no place from others.
#[test]
fn an_item_that_lacks_a_slot_too_does_not_wait_for_its_pod_alone() {
    let mut full: Vec<Item> = (0..3)
        .map(|n| item(&format!("h{n}"), Phase::Implement).at(n + 1))
        .collect();
    full.insert(0, item("a", Phase::Implement).slot(BACK));
    let mut board = without_pods(full, 0);
    let holders = ["h0", "h1", "h2"];
    rooms(&mut board)
        .gone
        .retain(|id| !holders.contains(&&**id));
    let limits = board.limits.values_mut();
    limits.for_each(|l| l.implement = 3);
    assert!(!settled(&mut board, "a").3);
    let line = WaitCause::Phase {
        phase: Phase::Implement,
        position: Some(1),
    };
    assert_eq!(shows(&board, "a"), Some(line));
}

/// FR-009: the third failed come-back leaves neither slot nor place, a hold stays a hold, and a second
/// settle changes nothing.
#[test]
fn a_come_back_that_failed_for_good_drops_the_slot() {
    let failed = |slot| {
        let mut item = item("a", Phase::Implement).slot(slot);
        let open = item.open_mut().unwrap();
        open.blocks.insert(BlockCause::WorkerFailed);
        item
    };
    for (was, then) in [
        (Slot::Taken, Slot::AfterHold { since: NOW }),
        (Slot::OnHold, Slot::OnHold),
    ] {
        let mut board = without_pods(vec![failed(was)], 1);
        rooms(&mut board).gave_up = ["a".to_owned()].into();
        assert_eq!(
            settled(&mut board, "a"),
            (Phase::Implement, then, false, false)
        );
    }
    // One that died in a pod that is there keeps its slot.
    let mut board = with_pool(tight(vec![failed(Slot::Taken)], 8), &Pool::Pods, 1, &["a"]);
    assert_eq!(settled(&mut board, "a").1, Slot::Taken);
}

#[test]
fn what_a_first_task_lacks_is_an_obstacle_or_room() {
    let items = vec![item("t", Phase::Todo).first(1), item("a", Phase::Plan)];
    let board = with_pool(tight(items, 8), &machine(), 1, &[]);
    let Some(Lacks::Room(room)) = lacks(&board, &board.items[0]) else {
        panic!("it lacks PLAN");
    };
    assert_eq!(room.takers[0].task, "a");
    let mut failed = board.clone();
    failed.items[0].start = StartState::Failed;
    let shown = lacks(&failed, &failed.items[0]);
    assert_eq!(shown, Some(Lacks::Obstacle(Obstacle::StartFailed)));
    let works = tight(vec![item("t", Phase::Plan).first(1)], 8);
    assert_eq!(lacks(&works, &works.items[0]), None);
}

/// The CPU time of the calling thread.
#[cfg(unix)]
fn thread_time() -> std::time::Duration {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `time` is a valid `timespec` for the call to write.
    let read = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut time) };
    assert_eq!(read, 0, "the thread clock reads");
    std::time::Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
}

/// The wall clock, where there is no thread clock to hand.
#[cfg(not(unix))]
fn thread_time() -> std::time::Duration {
    static BEGAN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    BEGAN.get_or_init(std::time::Instant::now).elapsed()
}

/// plan.md *Performance Goals*: under 50 ms, here with every phase just emptied by holds, and more
/// where the build is not optimized. The time is this thread's CPU time, so the tests that run beside
/// this one on a small machine do not count (#3335).
#[test]
fn a_large_board_settles_in_time() {
    let mut items = Vec::new();
    let mut limits = BTreeMap::new();
    for c in 0..5 {
        let project = format!("p{c}");
        for n in 0..200_u32 {
            let waits = Slot::AfterHold { since: n.into() };
            let mut i = match n {
                0..5 => item("i", Phase::Implement).slot(waits),
                5..10 => item("i", Phase::Plan).slot(waits),
                10..15 => returns(item("i", Phase::Ci), Phase::Implement, n.into()),
                15..20 => item("i", Phase::Ci).wants(Phase::ReviewShip, n.into()),
                _ => item("i", Phase::Todo),
            };
            i.id = format!("{c}-{n}");
            i = i.of(&format!("c{c}"), &project).at(n);
            if n % 50 == 20 {
                i = i.first(u64::from(n + c * 1_000));
            }
            items.push(i);
        }
        limits.insert(project, Limits::default());
    }
    let mut board = with_pool(tight(items, 20), &machine(), 10, &[]);
    board.limits = limits;
    let began = thread_time();
    let changes = settle(&mut board, NOW);
    let took = thread_time() - began;
    println!("{} changes in {took:?}", changes.len());
    assert!(changes.len() >= 10, "{changes:?}");
    let most = if cfg!(debug_assertions) { 500 } else { 50 };
    assert!(took.as_millis() < most, "{took:?}");
}

/// The first task lacks a place over all projects; `y` has it and waits for CI, `c` there for
/// REVIEW/SHIP, and `v` there for a slot in IMPLEMENT, which the first task and `k` need too.
#[test]
fn a_first_task_waits_for_those_that_its_holders_wait_for_in_turn() {
    let mut first = item("t", Phase::Todo).first(2);
    first.fast_path = true;
    let items = vec![
        first,
        item("y", Phase::Implement).wants(Phase::Ci, 1),
        item("c", Phase::Ci).wants(Phase::ReviewShip, 1),
        returns(item("v", Phase::ReviewShip), Phase::Implement, 1),
        returns(item("k", Phase::Ci).slotless(), Phase::Implement, 1).first(1),
        item("o", Phase::Plan)
            .wants(Phase::Implement, 1)
            .of("c1", B),
    ];
    let mut board = with_pool(tight(items, 1), &machine(), 3, &[]);
    let limits = board.limits.get_mut(A).unwrap();
    (limits.implement, limits.return_overflow) = (2, 0);
    let asks = asks(&board);
    let found = waited_for(&Reckoning::of(&board), &asks, &asks[0]);
    let named = found.iter().map(|at| board.items[*at].id.as_str());
    // `o` has a place over all projects too, and `k` goes before `v`.
    assert_eq!(named.collect::<Vec<_>>(), ["y", "c", "v", "k", "o"]);
}
