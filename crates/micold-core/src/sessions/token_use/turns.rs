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

#[derive(Debug, Clone, Default)]
struct Turn {
    opener: Option<Opener>,
    at: i64,
    closed: bool,
    /// Its requests, in the order they began.
    requests: Vec<usize>,
    /// A main request of it went out.
    started: bool,
}

#[derive(Debug, Clone, Default)]
struct Req {
    id: String,
    at: i64,
    last_at: i64,
    model: String,
    usage: Kinds,
    turn: usize,
    subagent: bool,
    copied: bool,
    complete: bool,
    sent: bool,
}

/// The turns of one conversation with its subagents.
#[derive(Debug, Clone, Default)]
pub struct Turns {
    conversation: String,
    first: bool,
    terminal: bool,
    note: Excess,
    /// The conversation has a note of its excess.
    noted: bool,
    /// The noted `read_to`, until the lines read again have passed it.
    replay: Option<String>,
    turns: Vec<Turn>,
    requests: Vec<Req>,
    by_id: HashMap<String, usize>,
    /// Tool call to the turn that made it.
    calls: HashMap<String, usize>,
    last_main: Option<usize>,
    /// The last main request a `cost-state` came behind.
    costed: Option<usize>,
}

/// The five figures, signed, in the order input, write 5m, write 1h, read, output.
type Figures = [i64; 5];

fn figures(k: Kinds) -> Figures {
    [k.input, k.write_5m, k.write_1h, k.read, k.output].map(|n| n as i64)
}

fn kinds(f: Figures) -> Kinds {
    let [input, write_5m, write_1h, read, output] = f.map(|n| n.max(0) as u64);
    Kinds {
        input,
        write_5m,
        write_1h,
        read,
        output,
    }
}

fn plus(a: Kinds, b: Kinds) -> Kinds {
    let (a, b) = (figures(a), figures(b));
    kinds(std::array::from_fn(|i| a[i] + b[i]))
}

/// The text a user typed or was sent; none for a record that starts no turn.
pub(crate) fn prompt(record: &Value) -> Option<String> {
    if record["isMeta"] == true || record["isCompactSummary"] == true {
        return None;
    }
    let text = match content(record)? {
        Value::String(text) => text.clone(),
        _ => {
            let blocks = content_blocks(record);
            if blocks.iter().any(|b| b["type"] == "tool_result") {
                return None;
            }
            blocks
                .iter()
                .filter_map(|b| b["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        }
    };
    let echo = text.starts_with("<local-command-") || text.starts_with("<command-name>");
    (!echo).then_some(text)
}

fn is_pointer(text: &str) -> bool {
    let count = text.split(' ').next().and_then(|n| n.parse().ok());
    count.is_some_and(|n| text == pointer_text(n))
}

impl Turns {
    /// `note`: the conversation's note of its excess; `first`: it is the session's first.
    pub fn new(conversation: &str, note: Option<Excess>, first: bool) -> Self {
        let noted = note.is_some();
        let note = note.unwrap_or_default();
        Self {
            conversation: conversation.to_owned(),
            first,
            replay: note.read_to.clone(),
            noted,
            note,
            ..Self::default()
        }
    }

    /// A process is about to run: the one before is gone.
    pub fn launch(&mut self, terminal: bool) -> Vec<Sent> {
        self.terminal = terminal;
        self.gone()
    }

    pub fn user(&mut self, record: &Value, at: i64) -> Vec<Sent> {
        let Some(text) = prompt(record) else {
            return Vec::new();
        };
        let opener = if text.starts_with("<task-notification>") {
            notified_call(record)
                .and_then(|call| self.calls.get(call))
                .and_then(|&turn| self.turns[turn].opener)
                .unwrap_or(Opener::Unknown)
        } else if self.first && self.turns.is_empty() {
            Opener::Start
        } else if self.terminal {
            Opener::Unknown
        } else if is_pointer(&text) {
            Opener::Pointer
        } else if is_runtime_text(&text) {
            Opener::Runtime
        } else {
            Opener::User
        };
        let sent = self.idle();
        self.turns.push(Turn {
            opener: Some(opener),
            at,
            ..Turn::default()
        });
        sent
    }

    /// A request, new or with more records than before.
    pub fn request(&mut self, seen: Seen<'_>) {
        let index = match self.by_id.get(seen.id) {
            Some(&index) => index,
            None => {
                let started_by = seen.agent_call.and_then(|c| self.calls.get(c).copied());
                let turn = started_by.unwrap_or_else(|| {
                    if self.turns.is_empty() {
                        self.turns.push(Turn {
                            opener: Some(if self.first {
                                Opener::Start
                            } else {
                                Opener::Unknown
                            }),
                            at: seen.at,
                            ..Turn::default()
                        });
                    }
                    self.turns.len() - 1
                });
                let index = self.requests.len();
                self.requests.push(Req {
                    id: seen.id.to_owned(),
                    turn,
                    subagent: seen.subagent,
                    copied: seen.copied,
                    at: seen.at,
                    ..Req::default()
                });
                self.by_id.insert(seen.id.to_owned(), index);
                self.turns[turn].requests.push(index);
                if !seen.subagent {
                    self.last_main = Some(index);
                    // More of a turn that was closed: it is open again.
                    self.turns[turn].closed = false;
                }
                index
            }
        };
        let request = &mut self.requests[index];
        request.model = seen.model.to_owned();
        request.usage = seen.usage;
        request.last_at = seen.last_at;
        for call in seen.calls {
            self.calls.insert(call.to_owned(), request.turn);
        }
    }

    /// The opener of the turn of a request.
    pub fn opener_of(&self, id: &str) -> Option<Opener> {
        let request = &self.requests[*self.by_id.get(id)?];
        self.turns[request.turn].opener
    }

    /// The request's figures are final; a subagent's goes out with it.
    pub fn complete(&mut self, id: &str) -> Vec<Sent> {
        let Some(&index) = self.by_id.get(id) else {
            return Vec::new();
        };
        let request = &mut self.requests[index];
        request.complete = true;
        if request.subagent && !request.sent && !request.copied {
            request.sent = true;
            return vec![self.sent(index, false)];
        }
        Vec::new()
    }

    fn sent(&self, index: usize, starts_turn: bool) -> Sent {
        let request = &self.requests[index];
        let turn = &self.turns[request.turn];
        Sent {
            id: request.id.clone(),
            at: request.at,
            model: request.model.clone(),
            opener: turn.opener.unwrap_or(Opener::Unknown),
            turn_at: turn.at,
            starts_turn,
            subagent: request.subagent,
            excess: Kinds::default(),
            own: false,
        }
    }

    fn main_of(&self, turn: usize) -> impl Iterator<Item = usize> + '_ {
        let requests = self.turns[turn].requests.iter().copied();
        requests.filter(|&i| !self.requests[i].subagent)
    }

    fn own(&self, turn: usize, model: &str, excess: Kinds, id: &str) -> Option<Sent> {
        let last = self.main_of(turn).last()?;
        Some(Sent {
            id: id.to_owned(),
            model: model.to_owned(),
            excess,
            own: true,
            ..self.sent(last, false)
        })
    }

    /// Splits `given` among the turn's main requests of its model, by their size in each kind.
    fn shares(&self, given: &Given) -> Vec<(usize, Kinds)> {
        let Some(&first) = self.by_id.get(&given.turn) else {
            return Vec::new();
        };
        let of: Vec<usize> = self
            .main_of(self.requests[first].turn)
            .filter(|&i| self.requests[i].model == given.model && !self.requests[i].copied)
            .collect();
        let sizes: Vec<Figures> = of
            .iter()
            .map(|&i| figures(self.requests[i].usage))
            .collect();
        let excess = figures(given.kinds);
        let split: [Vec<u64>; 5] = std::array::from_fn(|kind| {
            let weights: Vec<u64> = sizes.iter().map(|s| s[kind] as u64).collect();
            split(excess[kind] as u64, &weights)
        });
        of.iter()
            .enumerate()
            .map(|(n, &i)| (i, kinds(std::array::from_fn(|kind| split[kind][n] as i64))))
            .collect()
    }

    /// Sends the turn's main requests that have not gone, with what was given to them.
    fn send(&mut self, turn: usize) -> Vec<Sent> {
        let due: Vec<usize> = self
            .main_of(turn)
            .filter(|&i| !self.requests[i].sent && !self.requests[i].copied)
            .collect();
        if due.is_empty() {
            return Vec::new();
        }
        let mut sent = Vec::new();
        for &index in &due {
            let starts_turn = !std::mem::replace(&mut self.turns[turn].started, true);
            sent.push(self.sent(index, starts_turn));
        }
        let mut own = Vec::new();
        for given in &self.note.given {
            let of_turn = self.by_id.get(&given.turn);
            if of_turn.map(|&i| self.requests[i].turn) != Some(turn) {
                continue;
            }
            if let Some(id) = &given.own_id {
                own.extend(self.own(turn, &given.model, given.kinds, id));
                continue;
            }
            for (index, share) in self.shares(given) {
                if let Some(at) = due.iter().position(|&d| d == index) {
                    sent[at].excess = plus(sent[at].excess, share);
                }
            }
        }
        for index in due {
            self.requests[index].sent = true;
        }
        sent.extend(own);
        sent
    }

    /// Closes the current turn.
    pub fn idle(&mut self) -> Vec<Sent> {
        let Some(turn) = self.turns.len().checked_sub(1) else {
            return Vec::new();
        };
        self.turns[turn].closed = true;
        self.send(turn)
    }

    /// The process is gone.
    pub fn gone(&mut self) -> Vec<Sent> {
        let sent = self.idle();
        if let Some(last) = self.last_main {
            let id = &self.requests[last].id;
            if self.costed != Some(last) && !self.note.killed.contains(id) {
                self.note.killed.push(id.clone());
                self.note.restart = true;
            }
        }
        sent
    }

    /// The known figures of `model`: all requests, or those that were over by `until`.
    fn known(&self, until: Option<i64>) -> BTreeMap<String, Kinds> {
        let mut known: BTreeMap<String, Kinds> = BTreeMap::new();
        for r in &self.requests {
            if until.is_some_and(|at| !r.complete || r.last_at > at) {
                continue;
            }
            let sum = known.entry(r.model.clone()).or_default();
            *sum = plus(*sum, r.usage);
        }
        known
    }

    /// A `result` (`cost_state` false, it closes the turn) or a `cost-state`.
    pub fn reading(
        &mut self,
        at: i64,
        usage: &BTreeMap<String, Kinds>,
        cost_state: bool,
    ) -> Vec<Sent> {
        let mut sent = self.give(at, usage);
        if cost_state {
            self.costed = self.last_main;
        } else {
            sent.splice(0..0, self.idle());
        }
        sent
    }

    /// Takes the excess of a reading, or makes it the start; returns the records of their own.
    fn give(&mut self, at: i64, usage: &BTreeMap<String, Kinds>) -> Vec<Sent> {
        let last = self.last_main.map(|i| self.requests[i].id.clone());
        // A reading that was judged before, seen again after a restart of the daemon.
        if let Some(noted) = &self.replay {
            match self.by_id.get(noted) {
                None => return Vec::new(),
                Some(_) if last.as_ref() != Some(noted) => self.replay = None,
                Some(_) => {}
            }
        }
        let replayed = self.replay.is_some();
        if !replayed {
            self.note.read_to = last.clone();
        }
        let restart = self.note.restart
            && !replayed
            && self
                .note
                .killed
                .last()
                .is_some_and(|k| self.by_id.contains_key(k) && last.as_ref() != Some(k));
        let unnoted =
            !std::mem::replace(&mut self.noted, true) && self.turns.iter().any(|t| t.closed);
        if restart || unnoted {
            self.note.restart = false;
            self.note.start = Some(Start {
                reported: usage.clone(),
                known: self.known(Some(at)),
                given: self.note.given.len(),
            });
            return Vec::new();
        }
        let Some(turn) = self.last_main.map(|i| self.requests[i].turn) else {
            return Vec::new();
        };
        let known = self.known(None);
        let start = self.note.start.clone().unwrap_or_default();
        let mut own = Vec::new();
        for (model, &reported) in usage {
            let of = |map: &BTreeMap<String, Kinds>| {
                figures(map.get(model).copied().unwrap_or_default())
            };
            let (total, known, from, known_from) = (
                figures(reported),
                of(&known),
                of(&start.reported),
                of(&start.known),
            );
            let mut given = [0; 5];
            for g in self.note.given.iter().skip(start.given) {
                if &g.model == model {
                    let g = figures(g.kinds);
                    given = std::array::from_fn(|i| given[i] + g[i]);
                }
            }
            let mut excess: Figures = std::array::from_fn(|i| {
                (total[i] - from[i]) - (known[i] - known_from[i]) - given[i]
            });
            if reported.write_1h == 0 {
                excess[1] += excess[2];
                excess[2] = 0;
            }
            let excess = kinds(excess);
            if excess.total() == 0 {
                continue;
            }
            let mine: Vec<usize> = self
                .main_of(turn)
                .filter(|&i| self.requests[i].model == *model && !self.requests[i].copied)
                .collect();
            let unsent = !mine.is_empty() && mine.iter().all(|&i| !self.requests[i].sent);
            let gone_out = self.main_of(turn).any(|i| self.requests[i].sent);
            let own_id = (!unsent)
                .then(|| format!("excess:{}:{model}:{}", self.conversation, reported.total()));
            // The turn's first main request names it.
            let Some(first) = self.main_of(turn).next() else {
                continue;
            };
            if let (Some(id), true) = (&own_id, gone_out) {
                own.extend(self.own(turn, model, excess, id));
            }
            self.note.given.push(Given {
                turn: self.requests[first].id.clone(),
                model: model.clone(),
                kinds: excess,
                own_id,
            });
        }
        own
    }

    pub fn excess(&self) -> &Excess {
        &self.note
    }

    /// The last closed turn has a request after the last reading, or a reading was a start.
    pub fn at_least(&self) -> bool {
        if self.note.start.is_some() {
            return true;
        }
        let Some(turn) = self.turns.iter().rev().find(|t| t.closed) else {
            return false;
        };
        match &self.note.read_to {
            None => !turn.requests.is_empty(),
            // Not read again yet: it is ahead of all that was.
            Some(id) => self
                .by_id
                .get(id)
                .is_some_and(|&read| turn.requests.iter().any(|&i| i > read)),
        }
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
