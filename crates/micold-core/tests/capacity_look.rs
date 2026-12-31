//! #2915 T040: what the look at the startable tasks tells (research R7, FR-014, data-model
//! invariants 4 and 5).

use std::collections::BTreeSet;

use micold_core::coordination::board::{
    start_check, Board, Item, ItemState, Limits, Open, Phase, Slot,
};
use micold_core::coordination::queue::{
    covered, judge, look, startable, Announced, Judged, Looked, OfferRow, OpenOffer, Room,
    Startable, Task, TaskState, TaskSummary,
};

/// A task as it is stored, with what a start left on it.
#[derive(Clone)]
struct Stored {
    task: Task,
    phase: Phase,
    failed: bool,
    auto: bool,
    told: bool,
}

fn stored(n: usize) -> Stored {
    Stored {
        task: Task {
            id: format!("t{n}"),
            coordinator: format!("c{}", n % 2),
            project: "a".into(),
            title: format!("title {n}"),
            state: TaskState::Queued,
            cause: None,
            after: None,
            position: u32::try_from(n).unwrap(),
            version: 1,
        },
        phase: Phase::Todo,
        failed: false,
        auto: false,
        told: false,
    }
}

/// A board that takes `plan` items into PLAN.
fn board(tasks: &[Stored], plan: u32) -> Board {
    let item = |t: &Stored| Item {
        position: t.task.position,
        ..Item::new(
            &t.task.id,
            &t.task.coordinator,
            &t.task.project,
            ItemState::Open(Open {
                phase: t.phase,
                since: 0,
                slot: Slot::Taken,
                want: None,
                blocks: BTreeSet::new(),
            }),
        )
    };
    let limits = Limits {
        plan,
        ..Limits::default()
    };
    Board {
        items: tasks.iter().map(item).collect(),
        limits: [("a".to_owned(), limits)].into(),
        global_cap: 8,
        rooms: None,
    }
}

fn looked(tasks: &[Stored]) -> Vec<Looked<'_>> {
    tasks
        .iter()
        .map(|t| Looked {
            task: &t.task,
            fast_path: false,
            failed: t.failed,
            auto: t.auto,
            told: t.told,
        })
        .collect()
}

/// The look of a sender with pods: a quiet time makes room that is there unknown. Each coordinator
/// of `unread` has an open offer of all its tasks, under its own name as the message id.
fn at(
    tasks: &[Stored],
    plan: u32,
    room: bool,
    quiet: bool,
    unread: &BTreeSet<String>,
) -> Announced {
    let room = match (room, quiet) {
        (false, _) => Room::Full,
        (true, true) => Room::Unknown,
        (true, false) => Room::Free,
    };
    let open: Vec<OpenOffer> = unread
        .iter()
        .map(|c| OpenOffer {
            message: c.clone(),
            coordinator: c.clone(),
            tasks: tasks
                .iter()
                .filter(|t| t.task.coordinator == *c)
                .map(|t| t.task.id.clone())
                .collect(),
        })
        .collect();
    let running = ["c0".to_owned(), "c1".to_owned()];
    look(
        &running,
        &board(tasks, plan),
        &looked(tasks),
        room,
        &open,
        &[],
    )
}

fn ids(seen: &Announced) -> Vec<(&str, Vec<&str>)> {
    seen.told
        .iter()
        .map(|(c, list)| (c.as_str(), list.iter().map(|t| t.id.as_str()).collect()))
        .collect()
}

#[test]
fn a_coordinator_hears_of_everything_it_can_start_when_one_task_is_new_to_it() {
    let mut tasks = vec![stored(0), stored(1), stored(2)];
    let none = BTreeSet::new();
    let seen = at(&tasks, 3, true, false, &none);
    assert_eq!(ids(&seen), [("c0", vec!["t0", "t2"]), ("c1", vec!["t1"])]);
    tasks.iter_mut().for_each(|t| t.told = true);
    assert_eq!(at(&tasks, 3, true, false, &none), Announced::default());
    tasks[2].told = false;
    let seen = at(&tasks, 3, true, false, &none);
    assert_eq!(ids(&seen), [("c0", vec!["t0", "t2"])]);
    assert!(seen.forgotten.is_empty());
    let unread = ["c0".to_owned()].into();
    let seen = at(&tasks, 3, true, false, &unread);
    assert!(seen.told.is_empty(), "the last one is not read yet");
}

#[test]
fn a_failed_start_and_a_quiet_time_are_not_announced() {
    let mut tasks = vec![stored(0), stored(1)];
    tasks[0].failed = true;
    let none = BTreeSet::new();
    assert_eq!(
        ids(&at(&tasks, 3, true, false, &none)),
        [("c1", vec!["t1"])]
    );
    assert!(at(&tasks, 3, true, true, &none).told.is_empty());
}

#[test]
fn a_told_task_without_room_is_forgotten_and_a_quiet_time_keeps_a_full_phase() {
    let mut tasks = vec![stored(0), stored(1)];
    tasks[0].told = true;
    let none = BTreeSet::new();
    for quiet in [false, true] {
        let full = at(&tasks, 3, false, quiet, &none);
        assert_eq!((full.forgotten, full.told), (vec!["t0".to_owned()], vec![]));
        // A full phase is a want of room: with unknown room it says nothing (#3230).
        let busy = at(&tasks, 0, true, quiet, &none);
        let expected: &[&str] = if quiet { &[] } else { &["t0"] };
        assert_eq!(busy.forgotten, expected, "its phase is full");
        // A quiet time alone does not touch what was told.
        assert!(at(&tasks, 3, true, quiet, &none).forgotten.is_empty());
    }
}

/// Whatever starts, fails, finds no room, is refused or ends, in whatever order: the look names only
/// what a start would be admitted for, never a task whose last start failed, and a task after a
/// start without room not before the quiet time is over. Nothing that can be started stays untold.
#[test]
fn no_sequence_tells_what_would_be_refused_or_forgets_what_would_not() {
    const PLAN: u32 = 2;
    for seed in 1..=300_u64 {
        let mut state = seed;
        let mut next = |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            usize::try_from(state % 1_000).unwrap() % below
        };
        let places = 1 + next(3);
        let mut tasks: Vec<Stored> = (0..6).map(stored).collect();
        let mut unread: BTreeSet<String> = BTreeSet::new();
        let mut quiet_until = 0;
        for now in (0..2_000).step_by(10) {
            let running =
                |tasks: &[Stored]| tasks.iter().filter(|t| t.phase != Phase::Todo).count();
            let n = next(6);
            let admitted = |tasks: &[Stored], n: usize| {
                let t: &Task = &tasks[n].task;
                let on = board(tasks, PLAN);
                let selection = ["a".to_owned()];
                start_check(&on, &t.coordinator, &t.id, &selection, Phase::Plan).is_ok()
                    && running(tasks) < places
            };
            match next(6) {
                // A start: taken, or refused for want of room.
                0 | 1 if tasks[n].phase == Phase::Todo => {
                    if admitted(&tasks, n) {
                        tasks[n].phase = Phase::Plan;
                    }
                    (tasks[n].failed, tasks[n].told) = (false, false);
                }
                // It ends: failed, without room in the cluster, or released after it ran.
                2 if tasks[n].phase != Phase::Todo => {
                    (tasks[n].phase, tasks[n].failed) = (Phase::Todo, true);
                }
                3 if tasks[n].phase != Phase::Todo => {
                    tasks[n].phase = Phase::Todo;
                    quiet_until = quiet_until.max(now + 300);
                }
                4 if tasks[n].phase != Phase::Todo => {
                    tasks[n].phase = Phase::Todo;
                    quiet_until = 0;
                }
                5 => unread.clear(),
                _ => {}
            }
            let room = running(&tasks) < places;
            let seen = at(&tasks, PLAN, room, now < quiet_until, &unread);
            for (coordinator, list) in &seen.told {
                assert!(now >= quiet_until, "seed {seed} at {now}: not quiet");
                assert!(!unread.contains(coordinator), "seed {seed} at {now}");
                unread.insert(coordinator.clone());
                for told in list {
                    let n = tasks.iter().position(|t| t.task.id == told.id).unwrap();
                    assert!(admitted(&tasks, n), "seed {seed} at {now}: refused");
                    assert!(!tasks[n].failed, "seed {seed} at {now}: it failed");
                    tasks[n].told = true;
                }
            }
            for withdrawn in &seen.offers.withdrawn {
                unread.remove(withdrawn);
            }
            for id in &seen.forgotten {
                let n = tasks.iter().position(|t| t.task.id == *id).unwrap();
                assert!(!admitted(&tasks, n), "seed {seed} at {now}: forgotten");
                tasks[n].told = false;
            }
        }
        let room = tasks.iter().filter(|t| t.phase != Phase::Todo).count() < places;
        let seen = at(&tasks, PLAN, room, false, &BTreeSet::new());
        let told: Vec<&str> = seen
            .told
            .iter()
            .flat_map(|(_, l)| l)
            .map(|t| t.id.as_str())
            .collect();
        for t in tasks.iter().filter(|t| t.phase == Phase::Todo && !t.failed) {
            let busy = tasks.iter().filter(|t| t.phase == Phase::Plan).count();
            let startable = room && busy < usize::try_from(PLAN).unwrap();
            assert_eq!(
                startable,
                t.told && startable || told.contains(&t.task.id.as_str()),
                "seed {seed}: {} is not told",
                t.task.id
            );
        }
    }
}

/// #2910 with #2915: what starts by itself is told of by its start, not by the look.
#[test]
fn a_task_that_starts_by_itself_is_not_announced() {
    let mut tasks = vec![stored(0), stored(2)];
    tasks[0].auto = true;
    let none = BTreeSet::new();
    let seen = at(&tasks, 3, true, false, &none);
    assert_eq!(ids(&seen), [("c0", vec!["t2"])]);
    tasks[1].auto = true;
    assert_eq!(at(&tasks, 3, true, false, &none), Announced::default());
}

// ---- the offers that count (#3230) ----

fn row(message: &str, task: &str) -> OfferRow {
    OfferRow {
        message: message.into(),
        coordinator: "c0".into(),
        task: task.into(),
        phase: Phase::Plan,
        held: true,
        acked: true,
        withdrawn: false,
    }
}

fn open(message: &str, tasks: &[&str]) -> OpenOffer {
    OpenOffer {
        message: message.into(),
        coordinator: "c0".into(),
        tasks: tasks.iter().map(|t| (*t).to_owned()).collect(),
    }
}

fn summaries(ids: &[&str]) -> Vec<TaskSummary> {
    ids.iter()
        .map(|id| TaskSummary {
            id: (*id).into(),
            title: String::new(),
            project: "a".into(),
            target: Phase::Plan,
        })
        .collect()
}

#[test]
fn a_task_is_startable_or_wants_room_or_cannot_be_started() {
    let mut tasks = vec![stored(0), stored(2)];
    let of = |tasks: &[Stored], plan| startable(&board(tasks, plan), &looked(tasks)[0]);
    assert_eq!(of(&tasks, 3), Startable::Yes);
    assert_eq!(of(&tasks, 0), Startable::NoRoom);
    tasks[0].failed = true;
    assert_eq!(of(&tasks, 3), Startable::Not);
    tasks[0].failed = false;
    tasks[0].auto = true;
    assert_eq!(of(&tasks, 0), Startable::Not, "other reasons come first");
    tasks[0].auto = false;
    tasks[0].phase = Phase::Plan;
    assert_eq!(of(&tasks, 3), Startable::Not, "it runs");
}

#[test]
fn one_offer_that_was_held_acknowledged_and_not_withdrawn_covers() {
    let list = summaries(&["t0", "t2"]);
    let one = [row("m1", "t0"), row("m1", "t2")];
    assert!(covered(&one, "c0", &list));
    assert!(covered(&one, "c0", &summaries(&["t2"])), "fewer");
    assert!(!covered(&one, "c1", &list), "another coordinator");
    assert!(
        !covered(&one, "c0", &summaries(&["t0", "t2", "t4"])),
        "more"
    );
    let two = [row("m1", "t0"), row("m2", "t2")];
    assert!(!covered(&two, "c0", &list), "a union does not count");
    let broken: [fn(&mut OfferRow); 4] = [
        |r| r.held = false,
        |r| r.acked = false,
        |r| r.withdrawn = true,
        |r| r.phase = Phase::Implement,
    ];
    for (n, breaks) in broken.iter().enumerate() {
        let mut rows = one.clone();
        rows.iter_mut().for_each(breaks);
        assert!(!covered(&rows, "c0", &list), "case {n}");
    }
}

/// The table of research R10.
#[test]
fn an_open_offer_is_withdrawn_or_stays_held_or_not() {
    let tasks = vec![stored(0), stored(2)];
    let offers = [open("m1", &["t0", "t2"])];
    let rows = |held: bool| {
        ["t0", "t2"].map(|t| OfferRow {
            held,
            acked: false,
            ..row("m1", t)
        })
    };
    let of = |plan, room: Room, held| {
        judge(
            &board(&tasks, plan),
            &looked(&tasks),
            &offers,
            &rows(held),
            &|_| room,
        )
    };
    let withdrawn = Judged {
        withdrawn: vec!["m1".into()],
        ..Judged::default()
    };
    for room in [Room::Free, Room::Full, Room::Unknown] {
        assert_eq!(of(0, room, true), withdrawn, "nothing passes: {room:?}");
    }
    assert_eq!(of(3, Room::Full, true), withdrawn);
    let changed = |held: bool| Judged {
        held: vec![("m1".into(), held)],
        ..Judged::default()
    };
    assert_eq!(of(3, Room::Unknown, true), changed(false));
    assert_eq!(of(3, Room::Free, false), changed(true));
    assert_eq!(
        of(3, Room::Free, true),
        Judged::default(),
        "written on a change"
    );
    // Its rows may be gone: it is judged by its body.
    let gone = judge(&board(&tasks, 0), &looked(&tasks), &offers, &[], &|_| {
        Room::Free
    });
    assert_eq!(gone, withdrawn);
}

#[test]
fn a_row_goes_when_its_task_cannot_be_started_for_another_reason_than_room() {
    let mut tasks = vec![stored(0), stored(2)];
    let rows = [row("m1", "t0"), row("m1", "t2"), row("m1", "gone")];
    let spent = |tasks: &[Stored], plan| {
        judge(&board(tasks, plan), &looked(tasks), &[], &rows, &|_| {
            Room::Full
        })
        .spent
    };
    let gone = ("m1".to_owned(), "gone".to_owned());
    assert_eq!(
        spent(&tasks, 0),
        std::slice::from_ref(&gone),
        "want of room keeps them"
    );
    tasks[0].failed = true;
    assert_eq!(spent(&tasks, 3), [("m1".to_owned(), "t0".to_owned()), gone]);
}

#[test]
fn a_covered_list_is_not_told_and_a_withdrawn_offer_does_not_hold_back_the_next() {
    let tasks = vec![stored(0), stored(2)];
    let running = ["c0".to_owned()];
    let on = board(&tasks, 3);
    let rows = [row("m1", "t0"), row("m1", "t2")];
    let seen = look(&running, &on, &looked(&tasks), Room::Free, &[], &rows);
    assert_eq!((seen.told, seen.covered.len()), (vec![], 2));
    let mut tasks = tasks;
    tasks[0].failed = true;
    let offers = [open("m1", &["t0"])];
    let seen = look(&running, &on, &looked(&tasks), Room::Free, &offers, &[]);
    assert_eq!(seen.offers.withdrawn, ["m1"]);
    assert_eq!(ids(&seen), [("c0", vec!["t2"])]);
}
