//! The part of a task's or a coordinator's request, from plain data (contracts/link.md *The part
//! of a task's request at time `t`*, *The part of a coordinator's request*).

use super::owner::{Opener, Part};

/// A move of a task on the board, in the order of its `seq`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    /// Unix ms.
    pub at_ms: i64,
    pub to_phase: String,
    pub cause: String,
}

/// A message of a worker's to its coordinator. All times are Unix seconds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    pub kind: String,
    pub event_type: Option<String>,
    pub created_at: i64,
    pub acknowledged_at: Option<i64>,
    pub answered_at: Option<i64>,
    pub dismissed_at: Option<i64>,
    /// When its asker left it.
    pub left_at: Option<i64>,
}

/// The part of a task's request at `t_ms`: that of the last move not after it.
pub fn task_part(moves: &[Move], t_ms: i64) -> Part {
    let until = || moves.iter().filter(|m| m.at_ms <= t_ms);
    let Some(last) = until().next_back() else {
        return Part::Other;
    };
    match last.to_phase.as_str() {
        "plan" => Part::Plan,
        "ci" => Part::Ci,
        "review_ship" => Part::ReviewAndShip,
        "implement" => match last.cause.as_str() {
            "checks_failed" => {
                let round = until()
                    .filter(|m| m.to_phase == "implement" && m.cause == "checks_failed")
                    .count();
                Part::CiFixes(round as u32)
            }
            "changes_requested" => Part::ReviewChanges,
            "conflict" | "behind" => Part::ConflictFixes,
            _ => Part::Implementation,
        },
        _ => Part::Other,
    }
}

/// The part of a coordinator's request, by what started its turn at `turn_at_ms`.
pub fn coordinator_part(opener: Opener, messages: &[Message], turn_at_ms: i64) -> Part {
    match opener {
        Opener::Start => Part::Start,
        Opener::User => Part::User,
        Opener::Unknown => Part::Unknown,
        Opener::Runtime => Part::OtherEvents,
        Opener::Pointer => {
            let turn = turn_at_ms.div_euclid(1000);
            // What happened in the turn's own second is not before it.
            let waits = |m: &&Message| {
                m.created_at <= turn
                    && [m.acknowledged_at, m.answered_at, m.dismissed_at, m.left_at]
                        .into_iter()
                        .flatten()
                        .all(|at| at >= turn)
            };
            messages
                .iter()
                .filter(waits)
                .map(|m| match (m.kind.as_str(), m.event_type.as_deref()) {
                    ("question", _) => (0, Part::WorkerQuestions),
                    ("done", _) => (1, Part::WorkerReports),
                    ("event", Some("returned" | "ci_failed" | "review_changes")) => {
                        (2, Part::ReturnedWork)
                    }
                    _ => (3, Part::OtherEvents),
                })
                .min()
                .map_or(Part::OtherEvents, |(_, part)| part)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(at_ms: i64, to_phase: &str, cause: &str) -> Move {
        Move {
            at_ms,
            to_phase: to_phase.into(),
            cause: cause.into(),
        }
    }

    /// contracts/link.md's example.
    fn example() -> Vec<Move> {
        vec![
            moved(0, "plan", "started"),
            moved(100, "implement", "planned"),
            moved(200, "ci", "reported"),
            moved(300, "implement", "checks_failed"),
            moved(400, "ci", "reported"),
        ]
    }

    #[test]
    fn the_example_of_the_contract() {
        let parts: Vec<Part> = [50, 100, 199, 200, 350, 400]
            .into_iter()
            .map(|t| task_part(&example(), t))
            .collect();
        assert_eq!(
            parts,
            [
                Part::Plan,
                Part::Implementation,
                Part::Implementation,
                Part::Ci,
                Part::CiFixes(1),
                Part::Ci
            ]
        );
    }

    #[test]
    fn each_row_of_the_table_of_tasks() {
        for (phase, cause, part) in [
            ("todo", "made", Part::Other),
            ("done", "merged", Part::Other),
            ("failed", "checks_failed", Part::Other),
            ("cancelled", "removed", Part::Other),
            ("plan", "started", Part::Plan),
            ("ci", "reported", Part::Ci),
            ("review_ship", "checks_passed", Part::ReviewAndShip),
            ("implement", "checks_failed", Part::CiFixes(1)),
            ("implement", "changes_requested", Part::ReviewChanges),
            ("implement", "conflict", Part::ConflictFixes),
            ("implement", "behind", Part::ConflictFixes),
            ("implement", "planned", Part::Implementation),
        ] {
            assert_eq!(
                task_part(&[moved(5, phase, cause)], 9),
                part,
                "{phase} {cause}"
            );
        }
        // No move yet.
        assert_eq!(task_part(&[], 9), Part::Other);
        assert_eq!(task_part(&[moved(10, "plan", "started")], 9), Part::Other);
    }

    #[test]
    fn a_time_equal_to_a_moves_is_in_that_move() {
        assert_eq!(task_part(&example(), 300), Part::CiFixes(1));
        assert_eq!(task_part(&example(), 299), Part::Ci);
    }

    #[test]
    fn the_second_failed_check_is_round_two() {
        let mut moves = example();
        moves.push(moved(500, "implement", "checks_failed"));
        assert_eq!(task_part(&moves, 450), Part::Ci);
        assert_eq!(task_part(&moves, 500), Part::CiFixes(2));
    }

    fn message(kind: &str, event_type: Option<&str>) -> Message {
        Message {
            kind: kind.into(),
            event_type: event_type.map(Into::into),
            created_at: 10,
            ..Message::default()
        }
    }

    #[test]
    fn each_opener_of_a_coordinators_turn() {
        for (opener, part) in [
            (Opener::Start, Part::Start),
            (Opener::User, Part::User),
            (Opener::Unknown, Part::Unknown),
            (Opener::Runtime, Part::OtherEvents),
            (Opener::Pointer, Part::OtherEvents),
        ] {
            assert_eq!(coordinator_part(opener, &[], 20_000), part);
        }
        // Only a pointer looks at the messages.
        let waiting = [message("question", None)];
        assert_eq!(
            coordinator_part(Opener::Runtime, &waiting, 20_000),
            Part::OtherEvents
        );
    }

    #[test]
    fn each_row_of_the_table_of_waiting_messages() {
        for (kind, event, part) in [
            ("question", None, Part::WorkerQuestions),
            ("done", None, Part::WorkerReports),
            ("event", Some("returned"), Part::ReturnedWork),
            ("event", Some("ci_failed"), Part::ReturnedWork),
            ("event", Some("review_changes"), Part::ReturnedWork),
            ("event", Some("started"), Part::OtherEvents),
            ("note", None, Part::OtherEvents),
        ] {
            let got = coordinator_part(Opener::Pointer, &[message(kind, event)], 20_000);
            assert_eq!(got, part, "{kind} {event:?}");
        }
    }

    #[test]
    fn the_first_row_that_fits_wins_among_several_messages() {
        let mut messages = vec![
            message("event", Some("returned")),
            message("done", None),
            message("question", None),
        ];
        let part = |m: &[Message]| coordinator_part(Opener::Pointer, m, 20_000);
        assert_eq!(part(&messages), Part::WorkerQuestions);
        messages.pop();
        assert_eq!(part(&messages), Part::WorkerReports);
        messages.pop();
        assert_eq!(part(&messages), Part::ReturnedWork);
    }

    #[test]
    fn a_message_waits_until_before_the_turn() {
        let part = |m: Message| coordinator_part(Opener::Pointer, &[m], 20_999);
        let done = message("done", None);
        let made_at = |created_at| Message {
            created_at,
            ..done.clone()
        };
        assert_eq!(part(made_at(20)), Part::WorkerReports);
        assert_eq!(part(made_at(21)), Part::OtherEvents);
        for set in [
            |m: &mut Message, at| m.acknowledged_at = Some(at),
            |m: &mut Message, at| m.answered_at = Some(at),
            |m: &mut Message, at| m.dismissed_at = Some(at),
            |m: &mut Message, at| m.left_at = Some(at),
        ] as [fn(&mut Message, i64); 4]
        {
            let mut before = done.clone();
            set(&mut before, 19);
            assert_eq!(part(before), Part::OtherEvents);
            // The same second is not before the turn.
            let mut same = done.clone();
            set(&mut same, 20);
            assert_eq!(part(same), Part::WorkerReports);
        }
    }
}
