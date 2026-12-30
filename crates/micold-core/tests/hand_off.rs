//! The hand-off of a finished task (#3060, T070): each row of data-model.md, *Transitions*.

use micold_core::coordination::hand_off::{
    message_to_finished, step, HandOff, HandOffOutcome, HandOffState, Message, Observation,
    TRY_SECS,
};
use HandOffState::{Due, Ended, GivenUp, Running};
use Observation::{Failed, Lost, NoRoom, Ready, Reported, Waits};

const T0: i64 = 1_000;

/// The state and the tries after all of `seen`, each at its time.
fn after(seen: &[(i64, Observation<'_>)]) -> HandOff {
    let due = HandOff::due(T0);
    seen.iter()
        .fold(due, |hand_off, &(at, seen)| step(hand_off, seen, at))
}

fn at(hand_off: &HandOff) -> (HandOffState, u32, i64) {
    (hand_off.state, hand_off.tries, hand_off.since)
}

#[test]
fn a_wait_for_room_is_not_counted() {
    let late = T0 + 10 * TRY_SECS;
    let hand_off = after(&[(late, NoRoom)]);
    assert_eq!(at(&hand_off), (Due, 0, late));
    // The time runs from the last look that found no room.
    let hand_off = after(&[(late, NoRoom), (late + TRY_SECS - 1, Waits)]);
    assert_eq!(at(&hand_off), (Due, 0, late));
    let hand_off = after(&[(late, NoRoom), (late + TRY_SECS, Waits)]);
    assert_eq!(at(&hand_off), (Due, 1, late + TRY_SECS));
}

#[test]
fn a_start_that_failed_counts_and_the_second_gives_up() {
    let once = after(&[(T0 + 60, Failed("no session"))]);
    assert_eq!(at(&once), (Due, 1, T0 + 60));
    assert!(once.is_open() && !once.takes_report());
    let twice = step(once, Failed("again none"), T0 + 120);
    assert_eq!(at(&twice), (GivenUp, 2, T0 + 120));
    assert_eq!(twice.note.as_deref(), Some("again none"));
    assert!(!twice.is_open());
}

#[test]
fn a_session_that_is_never_free_is_waited_for_twice_as_long_as_a_try() {
    let once = after(&[(T0 + TRY_SECS - 1, Waits), (T0 + TRY_SECS, Waits)]);
    assert_eq!(at(&once), (Due, 1, T0 + TRY_SECS));
    let twice = step(once, Waits, T0 + 2 * TRY_SECS);
    assert_eq!(at(&twice), (GivenUp, 2, T0 + 2 * TRY_SECS));
    let why = twice.note.unwrap();
    assert!(why.contains("30 minutes"), "{why}");
}

#[test]
fn a_prompt_counts_and_starts_the_time_of_the_turn() {
    let ready = after(&[(T0 + 100, Ready)]);
    assert_eq!((ready.state, ready.tries), (Running, 1));
    assert_eq!(ready.prompted_at, Some(T0 + 100));
    let turn = step(ready.clone(), Waits, T0 + 99 + TRY_SECS);
    assert_eq!(turn, ready);
    // Another prompt is none.
    assert_eq!(step(ready.clone(), Ready, T0 + 200), ready);
    let over = step(ready, Waits, T0 + 100 + TRY_SECS);
    assert_eq!(at(&over), (Due, 1, T0 + 100 + TRY_SECS));
}

#[test]
fn a_turn_without_a_report_is_tried_once_more_and_then_given_up() {
    let once = after(&[(T0 + 10, Ready), (T0 + 90, Failed("no report"))]);
    assert_eq!(at(&once), (Due, 1, T0 + 90));
    let again = step(once.clone(), Ready, T0 + 100);
    assert_eq!((again.state, again.tries), (Running, 2));
    let over = step(again.clone(), Failed("no report"), T0 + 200);
    assert_eq!(at(&over), (GivenUp, 2, T0 + 200));
    let late = step(again, Waits, T0 + 100 + TRY_SECS);
    assert_eq!(late.state, GivenUp);
    // A start that failed after a prompt is the second try too.
    assert_eq!(step(once, Failed("no session"), T0 + 150).state, GivenUp);
}

#[test]
fn a_report_ends_it_also_one_that_comes_after_the_time() {
    let said = Reported(HandOffOutcome::Finished, "all holds");
    let ended = after(&[(T0 + 10, Ready), (T0 + 20, said)]);
    assert_eq!(at(&ended), (Ended, 1, T0 + 20));
    assert_eq!(ended.outcome, Some(HandOffOutcome::Finished));
    assert_eq!(ended.note.as_deref(), Some("all holds"));
    let late = [
        (T0, Ready),
        (T0 + TRY_SECS, Waits),
        (T0 + TRY_SECS + 5, said),
    ];
    assert_eq!(after(&late).state, Ended);
    // Nobody was asked yet.
    let early = after(&[(T0 + 20, said)]);
    assert_eq!(early, HandOff::due(T0));
}

#[test]
fn a_worker_that_is_gone_gives_it_up_at_once() {
    for before in [&[][..], &[(T0 + 1, Ready)], &[(T0 + 1, NoRoom)]] {
        let lost = step(after(before), Lost("its workspace is gone"), T0 + 9);
        assert_eq!(lost.state, GivenUp, "{before:?}");
        assert_eq!(lost.note.as_deref(), Some("its workspace is gone"));
    }
}

#[test]
fn one_that_is_over_stays_so() {
    let said = Reported(HandOffOutcome::Left, "one line does not hold");
    let ended = after(&[(T0, Ready), (T0 + 1, said)]);
    let given_up = after(&[(T0, Lost("gone"))]);
    for over in [ended, given_up] {
        for seen in [NoRoom, Waits, Ready, Failed("x"), Lost("x"), said] {
            assert_eq!(step(over.clone(), seen, T0 + 9 * TRY_SECS), over);
        }
    }
}

/// Every open state has an exit by time but the wait for room: whatever the session does, it is over within
/// the two tries.
#[test]
fn it_ends_within_two_hours() {
    let mut hand_off = HandOff::due(T0);
    let mut now = T0;
    while hand_off.is_open() {
        let idle = hand_off.state == Due && now - hand_off.since >= TRY_SECS - 60;
        hand_off = step(hand_off, if idle { Ready } else { Waits }, now);
        now += 60;
        assert!(now <= T0 + 4 * TRY_SECS, "{hand_off:?}");
    }
    assert_eq!(hand_off.state, GivenUp);
}

#[test]
fn what_is_stored_is_read_again() {
    for state in HandOffState::ALL {
        assert_eq!(HandOffState::parse(state.as_str()), Some(state));
    }
    for outcome in [HandOffOutcome::Finished, HandOffOutcome::Left] {
        assert_eq!(HandOffOutcome::parse(outcome.as_str()), Some(outcome));
    }
    assert_eq!(HandOffState::parse("other"), None);
}

/// FR-033, FR-034: the worker of a finished task gets a message while its hand-off is open, and after it
/// the sender is told that more work needs a new task; so also where there was no hand-off.
#[test]
fn a_message_to_a_finished_worker_is_delivered_until_its_hand_off_is_over() {
    for state in [Due, Running] {
        assert_eq!(message_to_finished(Some(state)), Message::Deliver);
    }
    for state in [Some(Ended), Some(GivenUp), None] {
        let Message::Refuse(why) = message_to_finished(state) else {
            panic!("{state:?} is refused")
        };
        assert!(
            why.contains("finished") && why.contains("new task"),
            "{why}"
        );
    }
}
