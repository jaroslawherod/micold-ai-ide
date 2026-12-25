//! #2915 T040: what the look at the startable tasks tells (research R7, FR-014, data-model
//! invariants 4 and 5).

use std::collections::BTreeSet;

use micold_core::coordination::board::{
    start_check, Board, Item, ItemState, Limits, Open, Phase, Slot,
};
use micold_core::coordination::queue::{look, Announced, Looked, Task, TaskState};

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

fn at(
    tasks: &[Stored],
    plan: u32,
    room: bool,
    quiet: bool,
    unread: &BTreeSet<String>,
) -> Announced {
    let seen: Vec<Looked<'_>> = tasks
        .iter()
        .map(|t| Looked {
            task: &t.task,
            fast_path: false,
            failed: t.failed,
            auto: t.auto,
            told: t.told,
        })
        .collect();
    let running = ["c0".to_owned(), "c1".to_owned()];
    look(&running, &board(tasks, plan), &seen, room, quiet, unread)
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
fn a_told_task_without_room_is_forgotten_quiet_or_not() {
    let mut tasks = vec![stored(0), stored(1)];
    tasks[0].told = true;
    let none = BTreeSet::new();
    for quiet in [false, true] {
        let full = at(&tasks, 3, false, quiet, &none);
        assert_eq!((full.forgotten, full.told), (vec!["t0".to_owned()], vec![]));
        let busy = at(&tasks, 0, true, quiet, &none);
        assert_eq!(busy.forgotten, ["t0"], "its phase is full");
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
