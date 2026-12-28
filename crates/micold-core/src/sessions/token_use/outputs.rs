//! Tool outputs, savings and measurements of one context's requests (contracts/analysis.md §4).

use super::context::{Context, Fitted};
use super::transcript::{Call, Request};
use super::{
    Entry, EntryKind, Extra, Opener, Owner, PartKind, Rule, Saving, Source, Thing, ToolUse,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// What one request adds beside its figures.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Figured {
    pub tools: Vec<(String, ToolUse)>,
    pub savings: Vec<Saving>,
    pub used: Vec<Owner>,
}

/// One context's outputs, rebuilds and compactions.
#[derive(Debug, Clone, Default)]
pub struct Outputs;

impl Outputs {
    pub fn new(_context: u32) -> Self {
        todo!()
    }
    pub fn compaction(&mut self, _trigger: &str) {
        todo!()
    }
    pub fn request(
        &mut self,
        _context: &Context,
        _request: &Request,
        _fitted: &Fitted,
        _opener: Opener,
    ) -> Figured {
        todo!()
    }
    pub fn take_entries(&mut self) -> Vec<(EntryKind, Entry)> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::token_use::context::Setup;
    use crate::sessions::token_use::Kinds;
    use serde_json::json;

    struct Run {
        c: Context,
        o: Outputs,
        t: u64,
        n: u32,
        at: i64,
        calls: u32,
        opener: Opener,
        model: &'static str,
    }

    /// A call: tool, input, and the size of its result.
    type Ask = (&'static str, Value, u64);

    impl Run {
        fn new() -> Self {
            let setup = Setup {
                home: "/home/u".into(),
                ..Setup::default()
            };
            let mut run = Run {
                c: Context::new(0, None, setup),
                o: Outputs::new(0),
                t: 0,
                n: 0,
                at: 0,
                calls: 0,
                opener: Opener::User,
                model: "m",
            };
            run.c
                .record(&json!({"type": "user", "cwd": "/repo", "message": {"content": "go"}}));
            run
        }

        /// One request whose context is `total`, of which `write` is written, with its calls.
        fn send(&mut self, total: u64, write: u64, asks: &[Ask]) -> Figured {
            self.n += 1;
            self.at += 1_000;
            let calls: Vec<Call> = asks
                .iter()
                .map(|(tool, input, _)| {
                    self.calls += 1;
                    Call {
                        id: format!("t{}", self.calls),
                        name: (*tool).into(),
                        input: input.clone(),
                    }
                })
                .collect();
            self.c.begin();
            self.c.calls(&calls);
            for (call, (_, _, size)) in calls.iter().zip(asks) {
                let text = "x".repeat(*size as usize * 2);
                let content = json!([{"type": "tool_result", "tool_use_id": call.id, "content": text,
                    "is_error": *size == 7}]);
                self.c.record(
                    &json!({"type": "user", "cwd": "/repo", "message": {"content": content}}),
                );
            }
            let request = Request {
                id: format!("r{}", self.n),
                at: self.at,
                last_at: self.at,
                model: self.model.into(),
                effort: None,
                usage: Kinds {
                    read: total - write,
                    write_5m: write,
                    ..Kinds::default()
                },
                uuids: Vec::new(),
                calls,
                copied: false,
                complete: true,
            };
            let fitted = self.c.fit(&request).unwrap();
            self.t = total;
            self.o.request(&self.c, &request, &fitted, self.opener)
        }

        /// The next request: the context grew by `grow`, which is written.
        fn step(&mut self, grow: u64, asks: &[Ask]) -> Figured {
            self.send(self.t + grow, grow, asks)
        }

        fn entry(&mut self, kind: EntryKind) -> Vec<Entry> {
            let all = self.o.take_entries();
            all.into_iter()
                .filter(|(k, _)| *k == kind)
                .map(|(_, e)| e)
                .collect()
        }
    }

    fn bash(command: &str, size: u64) -> Ask {
        ("Bash", json!({"command": command}), size)
    }

    fn read(path: &str, size: u64) -> Ask {
        ("Read", json!({"file_path": path}), size)
    }

    fn sum(figured: &[Figured], rule: Rule) -> (u32, u64, u64) {
        let savings = figured
            .iter()
            .flat_map(|f| &f.savings)
            .filter(|s| s.rule == rule);
        savings.fold((0, 0, 0), |a, s| {
            (a.0 + s.cases, a.1 + s.tokens, a.2 + s.weighted)
        })
    }

    /// An output of `size` that comes in and is read by `later` requests.
    fn carried(ask: Ask, later: u32) -> (Run, Vec<Figured>) {
        let size = ask.2;
        let mut run = Run::new();
        let mut all = vec![run.send(100, 100, &[ask])];
        all.push(run.step(size, &[]));
        for _ in 0..later {
            all.push(run.step(0, &[]));
        }
        (run, all)
    }

    #[test]
    fn an_output_of_10_000_carried_20_times() {
        let (mut run, all) = carried(bash("git log", 10_000), 20);
        let tools = |f: &Figured| f.tools.iter().find(|(n, _)| n == "Bash").map(|(_, u)| *u);
        let used = all
            .iter()
            .filter_map(tools)
            .fold(ToolUse::default(), |a, b| ToolUse {
                calls: a.calls + b.calls,
                added: a.added + b.added,
                carried: a.carried + b.carried,
                added_weighted: a.added_weighted + b.added_weighted,
                carried_weighted: a.carried_weighted + b.carried_weighted,
                ..a
            });
        assert_eq!((used.calls, used.added, used.carried), (1, 10_000, 200_000));
        assert_eq!(used.added_weighted + used.carried_weighted, 32_500_000);
        assert_eq!(sum(&all, Rule::OversizedOutput), (1, 168_000, 26_000_000));
        let entry = &run.entry(EntryKind::Output)[0];
        assert_eq!(
            (
                entry.id.as_str(),
                entry.label.as_str(),
                entry.request_id.as_str()
            ),
            ("t1", "git log", "r2")
        );
        assert_eq!(
            (entry.tokens, entry.requests, entry.carried, entry.weighted),
            (10_000, 20, 200_000, 32_500_000)
        );
        assert_eq!(all[1].savings[0].key, "git log");
    }

    #[test]
    fn an_output_is_oversized_over_8_000() {
        assert_eq!(
            sum(&carried(bash("ls", 8_000), 1).1, Rule::OversizedOutput),
            (0, 0, 0)
        );
        assert_eq!(
            sum(&carried(bash("ls", 8_001), 0).1, Rule::OversizedOutput).1,
            6_001
        );
    }

    #[test]
    fn a_return_is_large_over_4_000_and_is_no_oversized_output() {
        let agent = |size| ("Agent", json!({"subagent_type": "reviewer"}), size);
        let (_, all) = carried(agent(9_000), 0);
        assert_eq!(sum(&all, Rule::OversizedOutput), (0, 0, 0));
        assert_eq!(sum(&all, Rule::SubagentReturn).1, 7_000);
        assert_eq!(all[1].savings[0].key, "reviewer");
        assert_eq!(
            sum(&carried(agent(4_000), 0).1, Rule::SubagentReturn),
            (0, 0, 0)
        );
        assert_eq!(
            sum(&carried(agent(4_001), 0).1, Rule::SubagentReturn).1,
            2_001
        );
    }

    #[test]
    fn the_third_identical_read_takes_the_repeats_before_it_along() {
        let mut run = Run::new();
        let ask = || [read("/repo/a.rs", 9_000)];
        let mut all = vec![run.send(100, 100, &ask())];
        all.push(run.step(9_000, &ask()));
        all.push(run.step(9_000, &ask()));
        assert_eq!(sum(&all, Rule::ReadAgain), (0, 0, 0));
        // The third comes in: the second was added and carried once, the third is added.
        all.push(run.step(9_000, &[]));
        assert_eq!(
            sum(&all, Rule::ReadAgain),
            (1, 27_000, (9_000 * (1_250 + 100) + 9_000 * 1_250))
        );
        // The first is oversized; the repeats are not.
        assert_eq!(sum(&all, Rule::OversizedOutput).0, 1);
        all.push(run.step(0, &[]));
        assert_eq!(sum(&all, Rule::ReadAgain).1, 45_000);
        let entry = &run.entry(EntryKind::Read)[0];
        assert_eq!((entry.id.as_str(), entry.label.as_str()), ("t1", "a.rs"));
        assert_eq!(
            (entry.tokens, entry.extra.clone()),
            (18_000, Extra::Read { reads: 3 })
        );
    }

    #[test]
    fn a_read_that_changed_or_follows_a_compaction_is_no_repeat() {
        let mut run = Run::new();
        run.send(100, 100, &[read("/repo/a.rs", 1_000)]);
        run.step(1_000, &[read("/repo/a.rs", 1_001)]);
        run.step(1_001, &[]);
        assert!(run.entry(EntryKind::Read).is_empty());
        run.c.compact(&[]);
        run.o.compaction("manual");
        run.step(0, &[read("/repo/a.rs", 1_001)]);
        run.step(1_001, &[]);
        assert!(run.entry(EntryKind::Read).is_empty());
    }

    #[test]
    fn a_rebuild_has_a_cause_and_an_owner() {
        let rebuild = |prepare: fn(&mut Run), write: u64| {
            let mut run = Run::new();
            run.send(40_000, 40_000, &[]);
            prepare(&mut run);
            let figured = run.send(40_000, write, &[]);
            let entries = run.entry(EntryKind::Rebuild);
            (figured.savings, entries)
        };
        let cause = |prepare: fn(&mut Run)| {
            let (savings, entries) = rebuild(prepare, 30_000);
            let Extra::Rebuild { cause, owner } = entries[0].extra.clone() else {
                panic!("{entries:?}");
            };
            assert_eq!(
                (savings[0].key.clone(), savings[0].rule),
                (cause.clone(), Rule::CacheRebuilt)
            );
            (cause, owner)
        };
        let expect = |c: &str, o: &str| (c.to_owned(), o.to_owned());
        assert_eq!(cause(|_| {}), expect("unknown", "harness"));
        assert_eq!(cause(|r| r.model = "n"), expect("changed", "harness"));
        assert_eq!(cause(|r| r.at += 5 * 60_000), expect("pause", "harness"));
        assert_eq!(
            cause(|r| {
                r.at += 5 * 60_000;
                r.opener = Opener::Pointer;
            }),
            expect("pause", "micold")
        );
        assert_eq!(
            cause(|r| r.at += 5 * 60_000 - 1_000),
            expect("unknown", "harness")
        );
        // Written again: what was written less what is new; times the write weight less a read's.
        let (savings, entries) = rebuild(|_| {}, 30_000);
        assert_eq!(
            (entries[0].tokens, savings[0].weighted),
            (30_000, 30_000 * 1_150)
        );
        // Half of the context, or a context under 30,000, is none.
        assert!(rebuild(|_| {}, 20_000).1.is_empty());
        let mut run = Run::new();
        run.send(29_999, 29_999, &[]);
        assert!(run.send(29_999, 29_999, &[]).savings.is_empty());
    }

    #[test]
    fn after_a_compaction_all_that_is_written_is_written_again() {
        let mut run = Run::new();
        run.send(90_000, 90_000, &[]);
        run.c.compact(&[]);
        run.o.compaction("auto");
        run.send(35_000, 35_000, &[]);
        let entries = run.o.take_entries();
        let of = |kind| entries.iter().find(|(k, _)| *k == kind).unwrap().1.clone();
        assert_eq!(of(EntryKind::Rebuild).tokens, 35_000);
        let compaction = Extra::Compaction {
            before: 90_000,
            after: 35_000,
            trigger: "auto".into(),
        };
        assert_eq!(of(EntryKind::Compaction).extra, compaction);
    }

    #[test]
    fn calls_and_failed_calls_count_with_the_request_that_made_them() {
        let mut run = Run::new();
        let figured = run.send(
            100,
            100,
            &[bash("false", 7), ("Skill", json!({"skill": "deploy"}), 10)],
        );
        let bash = &figured.tools.iter().find(|(n, _)| n == "Bash").unwrap().1;
        assert_eq!((bash.calls, bash.failed, bash.added), (1, 1, 0));
        let names: Vec<(Thing, &str)> = figured
            .used
            .iter()
            .map(|o| (o.thing, o.name.as_str()))
            .collect();
        assert!(
            names.contains(&(Thing::Tool, "Bash")) && names.contains(&(Thing::Skill, "deploy")),
            "{names:?}"
        );
        let next = run.step(17, &[]);
        let bash = &next.tools.iter().find(|(n, _)| n == "Bash").unwrap().1;
        assert!(bash.failed_tokens > 0 && bash.failed_tokens == bash.added);
    }
}
