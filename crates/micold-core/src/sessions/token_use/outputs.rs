//! Tool outputs, savings and measurements of one context's requests (contracts/analysis.md §4).

use super::context::{Context, Fitted, ToolResult};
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

/// An output over this many tokens is oversized; a return over [`RETURN_OVER`] is large.
const OUTPUT_OVER: u64 = 8_000;
const RETURN_OVER: u64 = 4_000;
/// What an output or a return could have been.
const KEPT: u64 = 2_000;
const REBUILD_FROM: u64 = 30_000;
const PAUSE_MS: i64 = 5 * 60_000;
const PAUSE_1H_MS: i64 = 60 * 60_000;

/// One tool output, as long as requests send it.
#[derive(Debug, Clone)]
struct Item {
    tool: String,
    owner: Owner,
    failed: bool,
    /// The rule it breaks by its own size, with that rule's key.
    large: Option<(Rule, String)>,
    /// The key of the read it repeats.
    repeats: Option<String>,
    entry: Entry,
}

/// The identical reads of one file since the last compaction.
#[derive(Debug, Clone)]
struct Reads {
    hash: [u8; 32],
    reads: u64,
    /// What the repeats would save, until the third read reports them.
    waiting: (u64, u64),
    entry: Entry,
}

#[derive(Debug, Clone)]
struct Last {
    at: i64,
    model: String,
    effort: Option<String>,
    wrote_1h: bool,
    total: u64,
}

/// What one request does to one output.
struct Sending {
    call: String,
    tokens: u64,
    added: bool,
}

/// One context's outputs, rebuilds and compactions.
#[derive(Debug, Clone, Default)]
pub struct Outputs {
    context: u32,
    items: HashMap<String, Item>,
    reads: HashMap<String, Reads>,
    last: Option<Last>,
    /// The trigger of a compaction since the last request.
    compacted: Option<String>,
    changed: BTreeMap<(u8, String), (EntryKind, Entry)>,
}

type Savings = BTreeMap<(Rule, String, String), Saving>;

#[allow(clippy::too_many_arguments)]
fn save(
    savings: &mut Savings,
    rule: Rule,
    key: &str,
    owner: &Owner,
    case: (&str, i64),
    cases: u32,
    tokens: u64,
    weighted: u64,
) {
    let (id, began_at) = case;
    let saving = savings
        .entry((rule, key.to_owned(), id.to_owned()))
        .or_insert_with(|| Saving {
            rule,
            key: key.to_owned(),
            owner: owner.clone(),
            id: id.to_owned(),
            began_at,
            cases: 0,
            tokens: 0,
            weighted: 0,
        });
    saving.cases += cases;
    saving.tokens += tokens;
    saving.weighted += weighted;
}

fn agent_type(input: &Value) -> &str {
    input["subagent_type"].as_str().unwrap_or("general-purpose")
}

/// What a call was made on.
fn label(context: &Context, tool: &str, input: &Value) -> String {
    let labels = context.labels();
    let text = |key: &str| input[key].as_str().unwrap_or_default();
    match tool {
        "Bash" => labels.command(text("command")),
        "Read" => labels.path(text("file_path")),
        "WebFetch" => labels.web(text("url")),
        "Agent" => labels.name(agent_type(input)),
        _ => labels.name(tool),
    }
}

fn used(context: &Context, calls: &[Call]) -> Vec<Owner> {
    let mut used = BTreeSet::new();
    for call in calls {
        used.insert(context.tool_owner(&call.name));
        if call.name == "Skill" {
            if let Some(skill) = call.input["skill"].as_str() {
                used.insert(context.named(Thing::Skill, skill));
            }
        }
        if call.name == "Agent" {
            used.insert(context.named(Thing::Agent, agent_type(&call.input)));
        }
    }
    let invoked = context.blocks().iter();
    for block in invoked.filter(|b| b.added && !b.startup && b.owner.thing == Thing::Skill) {
        used.insert(block.owner.clone());
    }
    used.into_iter().collect()
}

impl Outputs {
    pub fn new(context: u32) -> Self {
        Self {
            context,
            ..Self::default()
        }
    }

    /// The history was compacted: a read after it is no repeat.
    pub fn compaction(&mut self, trigger: &str) {
        self.compacted = Some(trigger.to_owned());
        self.reads.clear();
    }

    /// The size at which the output of this call came in; 0 when there is none.
    pub fn size_of(&self, call: &str) -> u64 {
        self.items.get(call).map_or(0, |item| item.entry.tokens)
    }

    /// The entries that changed since this was last asked.
    pub fn take_entries(&mut self) -> Vec<(EntryKind, Entry)> {
        std::mem::take(&mut self.changed).into_values().collect()
    }

    fn note(&mut self, kind: EntryKind, entry: Entry) {
        self.changed
            .insert((kind as u8, entry.id.clone()), (kind, entry));
    }

    /// Takes a request that `context` has just fitted.
    pub fn request(
        &mut self,
        context: &Context,
        request: &Request,
        fitted: &Fitted,
        opener: Opener,
    ) -> Figured {
        let usage = request.usage;
        let write = usage.write_5m + usage.write_1h;
        let write_weight = if usage.write_1h > 0 { 2_000 } else { 1_250 };
        let total = fitted.context;
        let compacted = self.compacted.take();
        let mut savings = Savings::new();
        let mut rebuild = false;
        if let Some(last) = &self.last {
            if total >= REBUILD_FROM && write > total / 2 {
                rebuild = true;
                let pause = if last.wrote_1h { PAUSE_1H_MS } else { PAUSE_MS };
                let cause = if compacted.is_some() {
                    "compaction"
                } else if last.model != request.model || last.effort != request.effort {
                    "changed"
                } else if request.at - last.at > pause {
                    "pause"
                } else {
                    "unknown"
                };
                let micold =
                    cause == "pause" && matches!(opener, Opener::Pointer | Opener::Runtime);
                let (owner, name) = if micold {
                    (
                        Owner::new(Source::Micold, PartKind::RuntimeMessages, Thing::Other, ""),
                        "micold",
                    )
                } else {
                    (
                        Owner::new(Source::Harness, PartKind::Instructions, Thing::Other, ""),
                        "harness",
                    )
                };
                let room = if compacted.is_some() {
                    0
                } else {
                    fitted.room().max(0) as u64
                };
                let again = write.saturating_sub(room);
                let weighted = again * (write_weight - 100);
                let case = (request.id.as_str(), request.at);
                save(
                    &mut savings,
                    Rule::CacheRebuilt,
                    cause,
                    &owner,
                    case,
                    1,
                    0,
                    weighted,
                );
                let extra = Extra::Rebuild {
                    cause: cause.to_owned(),
                    owner: name.to_owned(),
                };
                let entry = self.of_request(request, again, weighted, extra);
                self.note(EntryKind::Rebuild, entry);
            }
        }
        if let (Some(trigger), Some(before)) = (compacted, self.last.as_ref().map(|l| l.total)) {
            let extra = Extra::Compaction {
                before,
                after: total,
                trigger,
            };
            let entry = self.of_request(request, total, 0, extra);
            self.note(EntryKind::Compaction, entry);
        }
        self.last = Some(Last {
            at: request.at,
            model: request.model.clone(),
            effort: request.effort.clone(),
            wrote_1h: usage.write_1h > 0,
            total,
        });
        let carry_weight = if rebuild { write_weight } else { 100 };

        let mut tools: BTreeMap<String, ToolUse> = BTreeMap::new();
        let failed: BTreeSet<&str> = context
            .pending()
            .iter()
            .filter_map(|b| b.output.as_ref())
            .filter(|o| o.failed)
            .map(|o| o.call.as_str())
            .collect();
        for call in &request.calls {
            let tool = tools.entry(context.labels().name(&call.name)).or_default();
            tool.calls += 1;
            tool.failed += u64::from(failed.contains(call.id.as_str()));
        }

        // One output may be several blocks.
        let mut sendings: Vec<Sending> = Vec::new();
        let mut at: HashMap<&str, usize> = HashMap::new();
        for block in context.blocks() {
            let Some(output) = &block.output else {
                continue;
            };
            let index = *at.entry(output.call.as_str()).or_insert_with(|| {
                sendings.push(Sending {
                    call: output.call.clone(),
                    tokens: 0,
                    added: block.added,
                });
                sendings.len() - 1
            });
            sendings[index].tokens += block.tokens;
            if block.added && !self.items.contains_key(&output.call) {
                let entry = Entry {
                    id: output.call.clone(),
                    request_id: request.id.clone(),
                    began_at: request.at,
                    label: label(context, &output.tool, &output.input),
                    context: self.context,
                    tokens: 0,
                    requests: 0,
                    carried: 0,
                    weighted: 0,
                    extra: Extra::None,
                };
                self.items.insert(
                    output.call.clone(),
                    Item {
                        tool: context.labels().name(&output.tool),
                        owner: block.owner.clone(),
                        failed: output.failed,
                        large: None,
                        repeats: None,
                        entry,
                    },
                );
            }
        }
        for sending in &sendings {
            let output = context
                .blocks()
                .iter()
                .filter_map(|b| b.output.as_ref())
                .find(|o| o.call == sending.call);
            if let (true, Some(output)) = (sending.added, output) {
                self.came_in(context, output, sending.tokens);
            }
            self.sent(
                sending,
                write_weight,
                carry_weight,
                &mut tools,
                &mut savings,
            );
        }
        Figured {
            tools: tools.into_iter().collect(),
            savings: savings.into_values().collect(),
            used: used(context, &request.calls),
        }
    }

    /// An entry of the request itself: a rebuild, a compaction.
    fn of_request(&self, request: &Request, tokens: u64, weighted: u64, extra: Extra) -> Entry {
        Entry {
            id: request.id.clone(),
            request_id: request.id.clone(),
            began_at: request.at,
            label: String::new(),
            context: self.context,
            tokens,
            requests: 1,
            carried: 0,
            weighted,
            extra,
        }
    }

    /// What a new output is: a repeat, an oversized output, a large return, or none of them.
    fn came_in(&mut self, context: &Context, output: &ToolResult, tokens: u64) {
        let Some(item) = self.items.get_mut(&output.call) else {
            return;
        };
        if output.is_return {
            if tokens > RETURN_OVER {
                let key = context.labels().name(agent_type(&output.input));
                item.large = Some((Rule::SubagentReturn, key));
            }
            return;
        }
        if output.tool == "Read" && !output.failed {
            let key = format!(
                "{} {} {}",
                output.input["file_path"], output.input["offset"], output.input["limit"]
            );
            match self.reads.get_mut(&key) {
                Some(reads) if reads.hash == output.hash => {
                    reads.reads += 1;
                    item.repeats = Some(key);
                    return;
                }
                _ => {
                    let reads = Reads {
                        hash: output.hash,
                        reads: 1,
                        waiting: (0, 0),
                        entry: item.entry.clone(),
                    };
                    self.reads.insert(key, reads);
                }
            }
        }
        if tokens > OUTPUT_OVER {
            let key = if output.tool == "Bash" {
                item.entry.label.clone()
            } else {
                item.tool.clone()
            };
            item.large = Some((Rule::OversizedOutput, key));
        }
    }

    /// Counts one request's sending of an output.
    fn sent(
        &mut self,
        sending: &Sending,
        write_weight: u64,
        carry_weight: u64,
        tools: &mut BTreeMap<String, ToolUse>,
        savings: &mut Savings,
    ) {
        let Some(item) = self.items.get_mut(&sending.call) else {
            return;
        };
        let size = sending.tokens;
        let weighted = size
            * if sending.added {
                write_weight
            } else {
                carry_weight
            };
        let tool = tools.entry(item.tool.clone()).or_default();
        if sending.added {
            tool.added += size;
            tool.added_weighted += weighted;
            item.entry.tokens = size;
        } else {
            tool.carried += size;
            tool.carried_weighted += weighted;
            item.entry.requests += 1;
            item.entry.carried += size;
        }
        if item.failed {
            tool.failed_tokens += size;
        }
        item.entry.weighted += weighted;
        let case = (item.entry.id.as_str(), item.entry.began_at);
        let begins = u32::from(sending.added);
        if let Some((rule, key)) = &item.large {
            let over = size.saturating_sub(KEPT);
            let over_weighted = over
                * if sending.added {
                    write_weight
                } else {
                    carry_weight
                };
            save(
                savings,
                *rule,
                key,
                &item.owner,
                case,
                begins,
                over,
                over_weighted,
            );
        }
        let entry = item.entry.clone();
        if let Some(reads) = item.repeats.as_ref().and_then(|k| self.reads.get_mut(k)) {
            let first = &mut reads.entry;
            if sending.added {
                first.tokens += size;
            } else {
                first.carried += size;
                first.requests += 1;
            }
            first.weighted += weighted;
            first.extra = Extra::Read { reads: reads.reads };
            let case = (first.id.as_str(), first.began_at);
            if reads.reads < 3 {
                reads.waiting.0 += size;
                reads.waiting.1 += weighted;
            } else {
                let (tokens, waited) = std::mem::take(&mut reads.waiting);
                let cases = u32::from(sending.added && reads.reads == 3);
                save(
                    savings,
                    Rule::ReadAgain,
                    &first.label,
                    &item.owner,
                    case,
                    cases,
                    tokens + size,
                    waited + weighted,
                );
            }
            let mut listed = first.clone();
            listed.requests += reads.reads;
            self.note(EntryKind::Read, listed);
        }
        self.note(EntryKind::Output, entry);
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
        let output = &run.entry(EntryKind::Output)[0];
        assert_eq!(
            output.extra,
            Extra::Output {
                tool: "Read".into()
            }
        );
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
