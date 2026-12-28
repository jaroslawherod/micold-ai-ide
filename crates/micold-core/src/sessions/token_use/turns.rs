//! Turns, their openers, and the excess of the reported figures over the known requests
//! (contracts/analysis.md §5).

use super::context::is_runtime_text;
use super::split::split;
use super::transcript::{content, content_blocks, notified_call};
use super::{Excess, Given, Kinds, Opener, Start};
use crate::coordination::message::pointer_text;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

/// A request as the turns see it.
#[derive(Debug, Clone, Default)]
pub struct Seen<'a> {
    pub id: &'a str,
    /// *Made at* and the time of its latest record, Unix ms.
    pub at: i64,
    pub last_at: i64,
    pub model: &'a str,
    pub usage: Kinds,
    /// Of a subagent: the `Agent` call that started it.
    pub agent_call: Option<&'a str>,
    pub subagent: bool,
    pub copied: bool,
    /// The ids of its tool calls.
    pub calls: Vec<&'a str>,
}

/// A record that may go out now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    pub id: String,
    pub at: i64,
    pub model: String,
    pub opener: Opener,
    pub turn_at: i64,
    pub starts_turn: bool,
    pub subagent: bool,
    /// To be added to the request's figures; all of them for a record of its own.
    pub excess: Kinds,
    /// A record of its own, not a request.
    pub own: bool,
}

/// The turns of one conversation with its subagents.
#[derive(Debug, Clone, Default)]
pub struct Turns;

impl Turns {
    /// `note`: the conversation's note of its excess; `first`: it is the session's first.
    pub fn new(_conversation: &str, _note: Option<Excess>, _first: bool) -> Self {
        todo!()
    }
    pub fn launch(&mut self, _terminal: bool) -> Vec<Sent> {
        todo!()
    }
    pub fn user(&mut self, _record: &Value, _at: i64) -> Vec<Sent> {
        todo!()
    }
    pub fn request(&mut self, _seen: Seen<'_>) {
        todo!()
    }
    pub fn complete(&mut self, _id: &str) -> Vec<Sent> {
        todo!()
    }
    /// A `result` (`cost_state` false, it closes the turn) or a `cost-state`.
    pub fn reading(
        &mut self,
        _at: i64,
        _usage: &BTreeMap<String, Kinds>,
        _cost_state: bool,
    ) -> Vec<Sent> {
        todo!()
    }
    pub fn idle(&mut self) -> Vec<Sent> {
        todo!()
    }
    pub fn gone(&mut self) -> Vec<Sent> {
        todo!()
    }
    pub fn excess(&self) -> &Excess {
        todo!()
    }
    pub fn at_least(&self) -> bool {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::token_use::transcript::reading_usage;
    use serde_json::json;

    fn input(n: u64) -> Kinds {
        Kinds {
            input: n,
            ..Kinds::default()
        }
    }

    fn output(n: u64) -> Kinds {
        Kinds {
            output: n,
            ..Kinds::default()
        }
    }

    fn structured(note: Option<Excess>) -> Turns {
        let mut t = Turns::new("c", note, true);
        t.launch(false);
        t
    }

    fn noted() -> Turns {
        structured(Some(Excess::default()))
    }

    fn say(t: &mut Turns, text: &str, at: i64) -> Vec<Sent> {
        t.user(&json!({"type": "user", "message": {"content": text}}), at)
    }

    /// A main request of model `m`, begun and complete.
    fn ask(t: &mut Turns, id: &str, at: i64, usage: Kinds) {
        t.request(Seen {
            id,
            at,
            last_at: at,
            model: "m",
            usage,
            ..Seen::default()
        });
        assert!(t.complete(id).is_empty());
    }

    fn turn(t: &mut Turns, id: &str, at: i64, usage: Kinds) -> Vec<Sent> {
        let sent = say(t, "go", at);
        ask(t, id, at, usage);
        sent
    }

    fn result(t: &mut Turns, at: i64, total: Kinds) -> Vec<Sent> {
        t.reading(at, &BTreeMap::from([("m".to_owned(), total)]), false)
    }

    fn cost_state(t: &mut Turns, total: Kinds) -> Vec<Sent> {
        t.reading(i64::MAX, &BTreeMap::from([("m".to_owned(), total)]), true)
    }

    fn given(sent: &[Sent]) -> Vec<(String, u64)> {
        sent.iter()
            .map(|s| (s.id.clone(), s.excess.total()))
            .collect()
    }

    fn pairs(list: &[(&str, u64)]) -> Vec<(String, u64)> {
        list.iter().map(|(i, n)| ((*i).to_owned(), *n)).collect()
    }

    #[test]
    fn each_opener() {
        let opener = |t: &mut Turns, text: &str, n: u32| {
            say(t, text, i64::from(n));
            let id = format!("r{n}");
            t.request(Seen {
                id: &id,
                model: "m",
                usage: input(1),
                calls: if n == 2 { vec!["toolu_1"] } else { vec![] },
                ..Seen::default()
            });
            t.complete(&id);
            t.idle()[0].opener
        };
        let mut t = noted();
        assert_eq!(opener(&mut t, "hello", 1), Opener::Start);
        assert_eq!(opener(&mut t, &pointer_text(2), 2), Opener::Pointer);
        assert_eq!(opener(&mut t, "and now this", 3), Opener::User);
        let notified =
            "<task-notification>\n<tool-use-id>toolu_1</tool-use-id>\n</task-notification>";
        assert_eq!(opener(&mut t, notified, 4), Opener::Pointer);
        let lost = "<task-notification>\n<tool-use-id>nope</tool-use-id>\n</task-notification>";
        assert_eq!(opener(&mut t, lost, 5), Opener::Unknown);
        let fixed = crate::coordination::briefing::RUNTIME_TEXTS[0];
        assert_eq!(opener(&mut t, fixed, 6), Opener::Runtime);

        let mut t = Turns::new("c", Some(Excess::default()), false);
        t.launch(true);
        assert_eq!(opener(&mut t, "hello", 1), Opener::Unknown);
        assert_eq!(opener(&mut t, &pointer_text(1), 2), Opener::Unknown);
    }

    #[test]
    fn what_is_no_prompt_starts_no_turn() {
        let mut t = noted();
        say(&mut t, "go", 1);
        ask(&mut t, "a", 1, input(1));
        for record in [
            json!({"isMeta": true, "message": {"content": "x"}}),
            json!({"isCompactSummary": true, "message": {"content": "x"}}),
            json!({"message": {"content": [{"type": "tool_result", "tool_use_id": "t", "content": "x"}]}}),
            json!({"message": {"content": "<command-name>/compact</command-name>"}}),
            json!({"message": {"content": "<local-command-stdout></local-command-stdout>"}}),
        ] {
            assert!(t.user(&record, 2).is_empty(), "{record}");
        }
        let blocks = json!({"message": {"content": [{"type": "text", "text": "next"}]}});
        assert_eq!(t.user(&blocks, 3).len(), 1);
    }

    #[test]
    fn a_turn_is_closed_in_each_of_the_four_ways() {
        let mut t = noted();
        assert!(turn(&mut t, "a", 1, input(1)).is_empty());
        let sent = turn(&mut t, "b", 2, input(1));
        assert_eq!(
            (sent[0].id.as_str(), sent[0].turn_at, sent[0].starts_turn),
            ("a", 1, true)
        );
        assert_eq!(result(&mut t, 2, input(2))[0].id, "b");
        turn(&mut t, "c", 3, input(1));
        assert_eq!(t.idle()[0].id, "c");
        turn(&mut t, "d", 4, input(1));
        ask(&mut t, "e", 4, input(1));
        let sent = t.gone();
        assert_eq!(
            sent.iter()
                .map(|s| (s.id.as_str(), s.starts_turn))
                .collect::<Vec<_>>(),
            [("d", true), ("e", false)]
        );
        assert!(t.idle().is_empty());
    }

    #[test]
    fn the_excess_is_split_into_the_turn_by_each_kind() {
        // §5, *Known*: 1,001 more than known, by 100 and 300 output.
        let mut t = noted();
        turn(&mut t, "a", 1, output(100));
        ask(&mut t, "b", 1, output(300));
        let sent = result(&mut t, 2, output(1_401));
        assert_eq!(given(&sent), pairs(&[("a", 250), ("b", 751)]));
        assert_eq!(
            t.excess().given,
            [Given {
                turn: "a".into(),
                model: "m".into(),
                kinds: output(1_001),
                own_id: None
            }]
        );
        assert!(!t.at_least());
    }

    #[test]
    fn after_the_turn_was_sent_it_is_a_record_of_its_own() {
        // A terminal session: idle sends, `cost-state` follows.
        let mut t = Turns::new("c", Some(Excess::default()), true);
        t.launch(true);
        turn(&mut t, "a", 1, output(100));
        ask(&mut t, "b", 7, output(300));
        assert_eq!(given(&t.idle()), pairs(&[("a", 0), ("b", 0)]));
        assert!(t.at_least());
        let sent = cost_state(&mut t, output(1_401));
        assert_eq!(given(&sent), pairs(&[("excess:c:m:1401", 1_001)]));
        assert_eq!(
            (
                sent[0].at,
                sent[0].own,
                sent[0].starts_turn,
                sent[0].turn_at
            ),
            (7, true, false, 1)
        );
        assert!(t.gone().is_empty());
        assert!(!t.at_least() && !t.excess().restart);
    }

    #[test]
    fn a_model_without_a_main_request_gets_a_record_of_its_own() {
        let mut t = noted();
        turn(&mut t, "a", 1, input(10));
        let usage = BTreeMap::from([("m".to_owned(), input(10)), ("other".to_owned(), input(5))]);
        let sent = t.reading(2, &usage, false);
        assert_eq!(given(&sent), pairs(&[("a", 0), ("excess:c:other:5", 5)]));
    }

    #[test]
    fn a_process_killed_in_a_turn_loses_its_excess_and_the_next_reading_is_a_start() {
        // §5, *Example, killed*.
        let mut t = noted();
        turn(&mut t, "a", 1, input(900));
        assert_eq!(
            given(&result(&mut t, 1, input(1_000))),
            pairs(&[("a", 100)])
        );
        turn(&mut t, "b", 2, input(400));
        assert_eq!(given(&t.gone()), pairs(&[("b", 0)]));
        assert!(t.excess().restart && t.at_least());
        t.launch(false);
        turn(&mut t, "c", 3, input(200));
        assert_eq!(given(&result(&mut t, 3, input(1_250))), pairs(&[("c", 0)]));
        let start = t.excess().start.clone().unwrap();
        assert_eq!(
            (start.reported["m"], start.known["m"]),
            (input(1_250), input(1_500))
        );
        assert!(!t.excess().restart && t.at_least());
        turn(&mut t, "d", 4, input(300));
        assert_eq!(given(&result(&mut t, 4, input(1_600))), pairs(&[("d", 50)]));
    }

    #[test]
    fn a_process_killed_after_a_result_keeps_what_was_given_and_says_at_least_later() {
        let mut t = noted();
        turn(&mut t, "a", 1, input(900));
        result(&mut t, 1, input(1_000));
        assert!(t.gone().is_empty());
        assert!(t.excess().restart && !t.at_least());
        t.launch(false);
        turn(&mut t, "b", 2, input(10));
        result(&mut t, 2, input(1_100));
        assert!(t.at_least());
    }

    #[test]
    fn a_process_that_wrote_a_cost_state_was_not_killed() {
        let mut t = noted();
        turn(&mut t, "a", 1, input(900));
        result(&mut t, 1, input(900));
        assert!(cost_state(&mut t, input(900)).is_empty());
        t.gone();
        assert!(!t.excess().restart && !t.at_least());
    }

    #[test]
    fn without_a_note_the_first_reading_is_the_start() {
        // §5, *Example, late look*: the request after the reading is in neither known.
        let mut t = structured(None);
        turn(&mut t, "a", 1, input(900));
        turn(&mut t, "b", 2, input(0));
        assert_eq!(given(&result(&mut t, 10, input(1_000))), pairs(&[("b", 0)]));
        turn(&mut t, "c", 11, input(200));
        assert_eq!(
            given(&result(&mut t, 12, input(1_250))),
            pairs(&[("c", 50)])
        );
        assert!(t.at_least());
    }

    #[test]
    fn a_request_with_a_record_later_than_the_reading_is_not_in_the_start() {
        let mut t = structured(None);
        turn(&mut t, "a", 1, input(900));
        turn(&mut t, "b", 2, input(0));
        t.request(Seen {
            id: "late",
            at: 11,
            last_at: 11,
            model: "m",
            usage: input(200),
            ..Seen::default()
        });
        t.complete("late");
        result(&mut t, 10, input(1_000));
        assert_eq!(t.excess().start.as_ref().unwrap().known["m"], input(900));
    }

    #[test]
    fn a_first_turn_that_ends_before_the_first_look_gives_its_excess() {
        for note in [Some(Excess::default()), None] {
            let mut t = structured(note);
            turn(&mut t, "a", 1, input(900));
            assert_eq!(
                given(&result(&mut t, 2, input(1_000))),
                pairs(&[("a", 100)])
            );
            assert!(!t.at_least());
        }
    }

    #[test]
    fn a_request_of_a_subagent_open_at_a_result_counts_once() {
        let mut t = noted();
        say(&mut t, "go", 1);
        t.request(Seen {
            id: "a",
            model: "m",
            usage: input(100),
            calls: vec!["toolu_1"],
            ..Seen::default()
        });
        t.complete("a");
        t.request(Seen {
            id: "s",
            model: "m",
            usage: input(50),
            subagent: true,
            agent_call: Some("toolu_1"),
            ..Seen::default()
        });
        assert_eq!(given(&result(&mut t, 1, input(160))), pairs(&[("a", 10)]));
        let sent = t.complete("s");
        assert_eq!(
            (sent[0].subagent, sent[0].excess.total(), sent[0].opener),
            (true, 0, Opener::Start)
        );
        turn(&mut t, "b", 2, input(10));
        assert_eq!(given(&result(&mut t, 2, input(170))), pairs(&[("b", 0)]));
    }

    #[test]
    fn a_copied_request_gives_no_record() {
        let mut t = structured(None);
        say(&mut t, "go", 1);
        t.request(Seen {
            id: "a",
            model: "m",
            usage: input(1),
            copied: true,
            ..Seen::default()
        });
        t.complete("a");
        ask(&mut t, "b", 1, input(1));
        let sent = t.idle();
        assert_eq!(
            (sent.len(), sent[0].id.as_str(), sent[0].starts_turn),
            (1, "b", true)
        );
    }

    #[test]
    fn writes_the_cli_does_not_tell_apart_are_compared_as_one_sum() {
        let usage = reading_usage(&json!({"m": {"cacheCreationInputTokens": 90}}));
        let mut t = noted();
        turn(
            &mut t,
            "a",
            1,
            Kinds {
                write_5m: 30,
                write_1h: 40,
                ..Kinds::default()
            },
        );
        let sent = t.reading(2, &usage, false);
        assert_eq!(
            sent[0].excess,
            Kinds {
                write_5m: 20,
                ..Kinds::default()
            }
        );
    }

    #[test]
    fn the_same_records_come_again_from_the_noted_state() {
        let run = |note: Option<Excess>| {
            let mut t = structured(note);
            let mut sent = Vec::new();
            turn(&mut t, "a", 1, output(100));
            ask(&mut t, "b", 1, output(300));
            sent.extend(cost_state(&mut t, output(500)));
            sent.extend(turn(&mut t, "c", 2, output(10)));
            sent.extend(t.idle());
            sent.extend(cost_state(&mut t, output(560)));
            (sent, t.excess().clone())
        };
        let (first, noted) = run(Some(Excess::default()));
        assert_eq!(
            given(&first),
            pairs(&[("a", 25), ("b", 75), ("c", 0), ("excess:c:m:560", 50)])
        );
        let (again, after) = run(Some(noted.clone()));
        assert_eq!(again, first);
        assert_eq!(after, noted);
    }
}
