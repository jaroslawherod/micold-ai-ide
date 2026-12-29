//! #2915 T005: who gets a place of a template (data-model *Places*, FR-012, FR-015, FR-016).

use micold_core::coordination::places::{Asks, Book, Claim, ComesBack, Refused, Waiting};

fn book(limit: u32) -> Book {
    Book {
        limit,
        ..Book::default()
    }
}

fn waiting(coordinator: &str, since: i64) -> Waiting {
    Waiting {
        coordinator: coordinator.into(),
        since,
    }
}

#[test]
fn a_place_is_counted_once_whoever_names_it() {
    let book = Book {
        // Being deleted or not, an instance in the cluster holds its place.
        in_cluster: ["a".into(), "b".into()].into(),
        claims: vec![
            Claim::Named("b".into()),
            Claim::Named("not-made-yet".into()),
            Claim::Unnamed,
            Claim::Unnamed,
        ],
        ..book(10)
    };
    assert_eq!(book.taken(), 5);
}

#[test]
fn a_worker_is_admitted_up_to_the_limit() {
    let mut book = book(2);
    assert_eq!(book.judge(Asks::Worker { first: false }), Ok(()));
    book.claims.push(Claim::Unnamed);
    assert_eq!(book.judge(Asks::Worker { first: false }), Ok(()));
    book.claims.push(Claim::Unnamed);
    assert_eq!(
        book.judge(Asks::Worker { first: false }),
        Err(Refused::Full { limit: 2 })
    );
    // A limit that was lowered below what runs refuses too.
    book.limit = 1;
    assert_eq!(
        book.judge(Asks::Worker { first: false }),
        Err(Refused::Full { limit: 1 })
    );
}

#[test]
fn a_waiting_coordinator_goes_first_and_the_longest_waiting_one_of_them() {
    let mut book = Book {
        waiting: vec![waiting("young", 20), waiting("old", 10)],
        ..book(3)
    };
    assert!(book.hold());
    assert_eq!(
        book.judge(Asks::Worker { first: false }),
        Err(Refused::Hold)
    );
    assert_eq!(book.judge(Asks::Coordinator("young")), Err(Refused::Hold));
    assert_eq!(book.judge(Asks::Coordinator("old")), Ok(()));
    // Two that wait equally long are told apart by their ids, so that one of them goes.
    book.waiting = vec![waiting("b", 10), waiting("a", 10)];
    assert_eq!(book.judge(Asks::Coordinator("a")), Ok(()));
    assert_eq!(book.judge(Asks::Coordinator("b")), Err(Refused::Hold));
    book.limit = 0;
    assert_eq!(
        book.judge(Asks::Coordinator("a")),
        Err(Refused::Full { limit: 0 })
    );
}

#[test]
fn a_coordinator_that_is_replaced_and_not_placed_holds_workers_back() {
    let book = Book {
        recovering_unplaced: true,
        ..book(3)
    };
    assert!(book.hold());
    assert_eq!(
        book.judge(Asks::Worker { first: false }),
        Err(Refused::Hold)
    );
}

/// Whatever is asked for, given back or lost in whatever order: never more places than the limit
/// are given, and no worker gets one while a coordinator waits.
#[test]
fn no_sequence_goes_above_the_limit_or_past_a_waiting_coordinator() {
    for seed in 1..=200_u64 {
        let mut state = seed;
        let mut next = |below: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % below
        };
        let limit = u32::try_from(next(5)).unwrap();
        let mut book = book(limit);
        let mut made = 0;
        for now in 0..200 {
            match next(6) {
                0 | 1 => {
                    let held = !book.waiting.is_empty();
                    let admitted = book.judge(Asks::Worker { first: false }).is_ok();
                    assert!(!(held && admitted), "seed {seed}: a worker went first");
                    if admitted {
                        book.claims.push(Claim::Unnamed);
                    }
                }
                2 => book.waiting.push(waiting(&format!("c{now}"), now)),
                3 => {
                    let first = book.waiting.iter().min_by_key(|w| w.since).cloned();
                    if let Some(first) = first {
                        if book.judge(Asks::Coordinator(&first.coordinator)).is_ok() {
                            book.waiting.retain(|w| *w != first);
                            made += 1;
                            book.claims.push(Claim::Named(format!("i{made}")));
                        } else {
                            assert_eq!(book.taken(), limit, "seed {seed}: refused with room");
                        }
                    }
                }
                4 => {
                    // The instance of a claim appears in the cluster: the same place.
                    let before = book.taken();
                    if let Some(Claim::Named(name)) = book.claims.first().cloned() {
                        book.in_cluster.insert(name);
                    }
                    assert_eq!(book.taken(), before, "seed {seed}: counted twice");
                }
                _ => {
                    if let Some(Claim::Named(name)) = book.claims.pop() {
                        book.in_cluster.remove(&name);
                    }
                }
            }
            assert!(book.taken() <= limit, "seed {seed}: above the limit");
        }
    }
}

/// A worker that comes back, wanted since `since`.
fn back(unit: &str, since: i64, by_hand: bool) -> ComesBack {
    ComesBack {
        unit: unit.into(),
        since,
        by_hand,
    }
}

/// #2968 FR-007: what waits to come back keeps its place from every start but a first task's.
#[test]
fn a_waiting_come_back_goes_before_a_start_and_after_a_first_task_and_a_coordinator() {
    let mut book = Book {
        coming_back: vec![back("a", 10, false), back("b", 20, true)],
        ..book(2)
    };
    let start = |first| Asks::Worker { first };
    assert_eq!(book.judge(start(false)), Err(Refused::ComesBack));
    assert_eq!(book.judge(start(true)), Ok(()));
    book.limit = 3;
    assert_eq!(book.judge(start(false)), Ok(()), "one more than is kept");
    book.waiting = vec![waiting("c", 99)];
    assert_eq!(book.judge(Asks::ComeBack("b")), Err(Refused::Hold));
    assert_eq!(book.judge(Asks::Coordinator("c")), Ok(()));
    book.limit = 1;
    let first = book.judge(Asks::Coordinator("c"));
    assert_eq!(first, Ok(()), "nothing is kept from a coordinator");
    book.limit = 3;
    book.waiting.clear();
    book.claims = vec![Claim::Unnamed; 3];
    let full = Err(Refused::Full { limit: 3 });
    for asks in [start(false), start(true), Asks::ComeBack("b")] {
        assert_eq!(book.judge(asks), full);
    }
}

/// #2968: a user's **Start session** is ordered against its kind only. The board counts it as kept,
/// so one that also waited for an older return of the board would wait for ever, as would that one.
#[test]
fn of_two_started_sessions_the_longer_waiting_goes_and_none_waits_for_the_board() {
    let book = Book {
        coming_back: vec![
            back("board", 1, false),
            back("young", 20, true),
            back("old", 10, true),
        ],
        ..book(1)
    };
    assert_eq!(book.judge(Asks::ComeBack("old")), Ok(()));
    assert_eq!(book.judge(Asks::ComeBack("young")), Err(Refused::ComesBack));
    assert_eq!(book.reserved(), 2);
}
