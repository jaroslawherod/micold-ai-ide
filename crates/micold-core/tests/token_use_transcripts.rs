//! `analyze` over recorded and hand-made transcripts (contracts/analysis.md §7).

use micold_core::sessions::token_use::context::Setup;
use micold_core::sessions::token_use::estimate::median_difference;
use micold_core::sessions::token_use::{
    analyze, in_order, Context, EntryKind, Excess, Input, Kinds, LaunchNote, Output, Owner,
    PartKind, Source, State, SubagentMeta, UseRecord,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const TOOLS: &str = include_str!("fixtures/transcripts/tools-subagent-resume.jsonl");
const SUB: &str = include_str!("fixtures/transcripts/subagents/agent-a3b6d004d8873a0df.jsonl");
const COMPACT: &str = include_str!("fixtures/transcripts/compact.jsonl");
const FORK: &str = include_str!("fixtures/transcripts/fork.jsonl");
const REFERENCE: &str = include_str!("fixtures/transcripts/tool-reference.jsonl");

fn state(note: Option<Excess>, copied: &[&str]) -> State {
    let setup = Setup {
        home: "/home/u".into(),
        ..Setup::default()
    };
    let copied: BTreeSet<String> = copied.iter().map(|s| (*s).to_owned()).collect();
    State::new("c", note, copied, setup, true)
}

/// Adds what one `analyze` gave, as the daemon and the orchestrator do.
fn add(all: &mut Output, one: Output) {
    all.requests.extend(one.requests);
    for (kind, entry) in one.entries {
        all.entries.retain(|(k, e)| *k != kind || e.id != entry.id);
        all.entries.push((kind, entry));
    }
    all.entries.sort_by_key(|(k, e)| (*k as u8, e.id.clone()));
    all.steps.extend(one.steps);
    all.excess = one.excess;
    all.at_least = one.at_least;
    all.unreadable |= one.unreadable;
}

fn run(state: &mut State, inputs: Vec<Input<'_>>) -> Output {
    let mut all = Output::default();
    for input in inputs {
        add(&mut all, analyze(state, input));
    }
    all
}

/// One look over a finished session: its files, then the process is gone.
fn look(state: &mut State, main: &[&str], subs: &[(&str, &str, &[&str])]) -> Output {
    let note = LaunchNote::default();
    let mut inputs = vec![Input::Launch(&note)];
    inputs.push(Input::Lines {
        context: Context::Main,
        lines: main,
    });
    for (agent, call, lines) in subs {
        let meta = SubagentMeta {
            agent_type: "general-purpose".into(),
            tool_use: (*call).into(),
        };
        inputs.push(Input::Subagent { agent, meta });
        inputs.push(Input::Lines {
            context: Context::Subagent(agent),
            lines,
        });
        inputs.push(Input::SubagentEnd { agent });
    }
    inputs.push(Input::ProcessGone { at: i64::MAX });
    run(state, in_order(true, inputs))
}

fn lines(text: &str) -> Vec<&str> {
    text.lines().collect()
}

fn recorded(main: &str, copied: &[&str], subs: &[(&str, &str, &[&str])]) -> Output {
    look(
        &mut state(Some(Excess::default()), copied),
        &lines(main),
        subs,
    )
}

fn sum<'a>(kinds: impl Iterator<Item = &'a Kinds>) -> Kinds {
    kinds.fold(Kinds::default(), |a, b| Kinds {
        input: a.input + b.input,
        write_5m: a.write_5m + b.write_5m,
        write_1h: a.write_1h + b.write_1h,
        read: a.read + b.read,
        output: a.output + b.output,
    })
}

fn of(record: &UseRecord, wanted: impl Fn(&Owner) -> bool) -> u64 {
    record
        .sources
        .iter()
        .filter(|(o, _)| wanted(o))
        .map(|(_, k)| k.total())
        .sum()
}

fn sources_add_up(output: &Output) {
    for record in &output.requests {
        assert_eq!(
            sum(record.sources.iter().map(|(_, k)| k)),
            record.kinds,
            "{}",
            record.id
        );
    }
}

/// No large startup text of the first request is there twice in the next of the same context.
fn no_startup_twice(records: &[&UseRecord]) {
    let large = records[0]
        .startup
        .iter()
        .filter(|(_, tokens)| *tokens > 200);
    for (owner, tokens) in large {
        let later = of(records[1], |o| o == owner);
        assert!(later * 2 < tokens * 3, "{owner:?}: {tokens} then {later}");
    }
}

fn main_of(output: &Output) -> Vec<&UseRecord> {
    output.requests.iter().filter(|r| !r.subagent).collect()
}

fn has_tools(record: &UseRecord) -> bool {
    let tool = |o: &Owner| o.source == Source::ClaudeCode && o.part == PartKind::Tool;
    record.startup.iter().any(|(o, t)| tool(o) && *t > 0)
}

#[test]
fn tools_a_subagent_and_a_resume() {
    let sub = lines(SUB);
    let out = recorded(TOOLS, &[], &[("a3", "toolu_0002", &sub)]);
    sources_add_up(&out);
    let main = main_of(&out);
    assert_eq!((main.len(), out.requests.len() - main.len()), (6, 2));
    assert!(has_tools(main[0]) && !out.unreadable);
    no_startup_twice(&main);
    assert!(of(main[1], |o| o.part == PartKind::ToolOutputs) > 0);
    let subs: Vec<_> = out.requests.iter().filter(|r| r.subagent).collect();
    assert!(has_tools(subs[0]));
    no_startup_twice(&subs);
    let agent = out
        .entries
        .iter()
        .find(|(k, _)| *k == EntryKind::Agent)
        .unwrap();
    assert_eq!(agent.1.tokens, sum(subs.iter().map(|r| &r.kinds)).total());
}

#[test]
fn a_compaction() {
    let out = recorded(COMPACT, &[], &[]);
    sources_add_up(&out);
    let main = main_of(&out);
    assert_eq!(
        main.iter()
            .filter(|r| r.id.starts_with("msg") || !r.id.starts_with("excess"))
            .count(),
        4
    );
    assert!(has_tools(main[0]));
    no_startup_twice(&main);
    assert!(out.entries.iter().any(|(k, _)| *k == EntryKind::Compaction));
}

#[test]
fn a_fork_with_its_original_read_first_and_alone() {
    let compact = recorded(COMPACT, &[], &[]);
    let ids: Vec<&str> = compact.requests.iter().map(|r| r.id.as_str()).collect();
    let own = |out: &Output| {
        out.requests
            .iter()
            .filter(|r| !r.id.starts_with("excess"))
            .count()
    };
    let copied = look(&mut state(None, &ids), &lines(FORK), &[]);
    sources_add_up(&copied);
    assert_eq!(own(&copied), 1);
    let alone = look(&mut state(None, &[]), &lines(FORK), &[]);
    sources_add_up(&alone);
    assert_eq!(own(&alone), 2);
    assert!(copied.at_least && copied.excess.start.is_some());
}

#[test]
fn a_loaded_tool_is_micolds() {
    let out = recorded(REFERENCE, &[], &[]);
    sources_add_up(&out);
    let main = main_of(&out);
    assert!(has_tools(main[0]));
    no_startup_twice(&main);
    let tool =
        |o: &Owner| o.source == Source::Micold && o.part == PartKind::Tool && o.name == "tool_3";
    assert!(of(main[1], tool) > 0);
    assert!(
        main.iter().any(|r| r.used.iter().any(tool))
            || main[0].tools.iter().any(|(n, _)| n == "ToolSearch")
    );
}

fn time(seconds: u32) -> String {
    format!("2026-12-28T10:{:02}:{:02}.000Z", seconds / 60, seconds % 60)
}

fn ms(seconds: u32) -> i64 {
    micold_core::sessions::token_use::transcript::time_ms(&time(seconds)).unwrap()
}

fn prompt(at: u32, text: &str) -> String {
    json!({"type": "user", "timestamp": time(at), "cwd": "/repo", "message": {"content": text}})
        .to_string()
}

fn answer(id: &str, at: u32, input: u64, call: Option<(&str, &str)>) -> String {
    let content: Vec<Value> = call
        .iter()
        .map(|(id, name)| json!({"type": "tool_use", "id": id, "name": name, "input": {}}))
        .collect();
    json!({"type": "assistant", "timestamp": time(at), "message": {"id": id, "model": "m",
        "content": content, "usage": {"input_tokens": input, "output_tokens": 0}}})
    .to_string()
}

fn cost_state(input: u64) -> String {
    json!({"type": "cost-state", "modelUsage": {"m": {"inputTokens": input}}}).to_string()
}

fn instructions(bytes: usize) -> String {
    json!({"type": "attachment", "timestamp": time(0), "cwd": "/repo", "attachment": {"type": "instructions",
        "files": [{"path": "/repo/CLAUDE.md", "type": "Project", "content": "a".repeat(bytes)}]}})
    .to_string()
}

fn reading(at: u32, input: u64) -> Input<'static> {
    let kinds = Kinds {
        input,
        ..Kinds::default()
    };
    Input::Reading {
        at: ms(at),
        usage: BTreeMap::from([("m".to_owned(), kinds)]),
    }
}

fn total(output: &Output) -> u64 {
    sum(output.requests.iter().map(|r| &r.kinds)).total()
}

#[test]
fn two_conversations_that_differ_in_claude_md_differ_under_the_harness_by_that() {
    let harness = |bytes: usize, input: u64| {
        let text = [
            prompt(0, "go"),
            instructions(bytes),
            answer("a", 1, input, None),
        ];
        let text: Vec<&str> = text.iter().map(String::as_str).collect();
        let out = look(&mut state(Some(Excess::default()), &[]), &text, &[]);
        of(&out.requests[0], |o| o.source == Source::Harness)
    };
    // 4,520 bytes of prose more are 2,000 tokens.
    assert_eq!(harness(5_520, 9_000) - harness(1_000, 9_000), 2_000);
}

#[test]
fn a_killed_turn_and_a_resume_count_nothing_twice() {
    let first = [prompt(0, "go"), answer("a", 1, 900, None)];
    let killed = [prompt(10, "more"), answer("b", 11, 400, None)];
    let resumed = [prompt(20, "again"), answer("c", 21, 200, None)];
    let last = [prompt(30, "and"), answer("d", 31, 300, None)];
    let parts: Vec<Vec<&str>> = [&first, &killed, &resumed, &last]
        .iter()
        .map(|p| p.iter().map(String::as_str).collect())
        .collect();
    let note = LaunchNote::default();
    let main = |n: usize| Input::Lines {
        context: Context::Main,
        lines: &parts[n],
    };
    let mut s = state(Some(Excess::default()), &[]);
    let out = run(
        &mut s,
        vec![
            Input::Launch(&note),
            main(0),
            reading(2, 1_000),
            main(1),
            Input::ProcessGone { at: ms(12) },
            Input::Launch(&note),
            main(2),
            reading(22, 1_250),
            main(3),
            reading(32, 1_600),
        ],
    );
    sources_add_up(&out);
    // 1,000 reported and the killed 400 and 200 known, then 50 of the last turn's excess.
    assert_eq!(total(&out), 1_000 + 400 + 200 + 300 + 50);
    assert!(out.at_least);
}

#[test]
fn a_background_subagent_open_at_a_result_counts_once() {
    let main = [
        prompt(0, "go"),
        answer("a", 1, 100, Some(("toolu_1", "Agent"))),
    ];
    let sub = [answer("s", 2, 50, None)];
    let more = [prompt(10, "more"), answer("b", 11, 10, None)];
    let main: Vec<&str> = main.iter().map(String::as_str).collect();
    let sub: Vec<&str> = sub.iter().map(String::as_str).collect();
    let more: Vec<&str> = more.iter().map(String::as_str).collect();
    let meta = SubagentMeta {
        agent_type: "x".into(),
        tool_use: "toolu_1".into(),
    };
    let lines = |context, lines| Input::Lines { context, lines };
    let out = run(
        &mut state(Some(Excess::default()), &[]),
        vec![
            lines(Context::Main, &main[..]),
            Input::Subagent { agent: "s1", meta },
            lines(Context::Subagent("s1"), &sub[..]),
            reading(3, 160),
            Input::SubagentEnd { agent: "s1" },
            lines(Context::Main, &more[..]),
            reading(12, 170),
        ],
    );
    assert_eq!(total(&out), 170);
}

#[test]
fn a_late_look_keeps_the_request_out_of_both_known() {
    for (note, given) in [(None, 50), (Some(Excess::default()), 150)] {
        let file = [
            prompt(0, "go"),
            answer("a", 1, 900, None),
            prompt(2, "next"),
            answer("b", 3, 0, None),
            prompt(11, "late"),
            answer("c", 11, 200, None),
        ];
        let file: Vec<&str> = file.iter().map(String::as_str).collect();
        let launch = LaunchNote::default();
        // The look that finds the first reading of an unnoted conversation finds all of it.
        let inputs = vec![
            Input::Launch(&launch),
            Input::Lines {
                context: Context::Main,
                lines: &file,
            },
            reading(10, 1_000),
            reading(12, 1_250),
        ];
        let out = run(&mut state(note, &[]), in_order(true, inputs));
        // `b` has no figures, so it is skipped.
        assert_eq!(total(&out), 1_100 + given, "{given}");
    }
}

/// What the order of a look looks like: one word for each input.
fn words(inputs: &[Input<'_>]) -> String {
    let word = |input: &Input<'_>| match input {
        Input::Launch(_) => "launch".to_owned(),
        Input::Subagent { .. } => "meta".to_owned(),
        Input::SubagentEnd { .. } => "end".to_owned(),
        Input::Lines { lines, .. } => lines
            .iter()
            .map(|l| {
                let v: Value = serde_json::from_str(l).unwrap();
                v["id"].as_str().unwrap().to_owned()
            })
            .collect::<Vec<_>>()
            .join(" "),
        Input::Reading { .. } => "reading".to_owned(),
        Input::Idle { .. } => "idle".to_owned(),
        Input::ProcessGone { .. } => "gone".to_owned(),
    };
    inputs.iter().map(word).collect::<Vec<_>>().join(" ")
}

fn line(id: &str, at: Option<u32>) -> String {
    let mut line = json!({"type": "x", "id": id});
    if let Some(at) = at {
        line["timestamp"] = json!(time(at));
    }
    line.to_string()
}

fn state_line(id: &str) -> String {
    json!({"type": "cost-state", "id": id}).to_string()
}

#[test]
fn a_look_is_in_the_order_of_time() {
    let main = [
        line("m1", Some(1)),
        line("m2", None),
        state_line("c1"),
        line("m3", Some(20)),
        state_line("c2"),
    ];
    let sub = [line("s1", Some(10)), line("s2", Some(30))];
    let main: Vec<&str> = main.iter().map(String::as_str).collect();
    let sub: Vec<&str> = sub.iter().map(String::as_str).collect();
    let meta = SubagentMeta::default();
    let order = |main: &[&str], events: Vec<Input<'static>>, first: bool| {
        let mut inputs = vec![Input::Lines {
            context: Context::Main,
            lines: main,
        }];
        inputs.extend(events);
        words(&in_order(first, inputs))
    };
    // A line without a time has the time before it, a `cost-state` that after it.
    let merged = in_order(
        false,
        vec![
            Input::Lines {
                context: Context::Main,
                lines: &main,
            },
            Input::Subagent { agent: "a", meta },
            Input::Lines {
                context: Context::Subagent("a"),
                lines: &sub,
            },
            Input::SubagentEnd { agent: "a" },
        ],
    );
    assert_eq!(words(&merged), "m1 m2 meta s1 c1 m3 s2 end c2");
    assert_eq!(
        order(&main, vec![reading(1, 0)], false),
        "m1 m2 reading c1 m3 c2"
    );
    // An end and a resume found in one look come behind the `cost-state`.
    let resume = vec![Input::ProcessGone { at: ms(5) }, reading(1, 0)];
    assert_eq!(order(&main[..4], resume, false), "m1 m2 reading c1 gone m3");
    let note: &'static LaunchNote = Box::leak(Box::new(LaunchNote {
        at: ms(50),
        ..LaunchNote::default()
    }));
    assert_eq!(
        order(&main[3..4], vec![Input::Launch(note)], true),
        "launch m3"
    );
    assert_eq!(
        order(&main[3..4], vec![Input::Launch(note)], false),
        "m3 launch"
    );
}

#[test]
fn an_end_and_a_resume_in_one_look_note_no_restart() {
    let main = [
        prompt(0, "go"),
        answer("a", 1, 900, None),
        cost_state(900),
        prompt(20, "on"),
        answer("b", 21, 10, None),
    ];
    let main: Vec<&str> = main.iter().map(String::as_str).collect();
    let resume = LaunchNote {
        at: ms(10),
        ..LaunchNote::default()
    };
    let inputs = vec![
        Input::Launch(&resume),
        Input::ProcessGone { at: ms(5) },
        Input::Lines {
            context: Context::Main,
            lines: &main,
        },
    ];
    let out = run(
        &mut state(Some(Excess::default()), &[]),
        in_order(false, inputs),
    );
    assert!(
        !out.excess.restart && out.excess.start.is_none(),
        "{:?}",
        out.excess
    );
}

/// A small generator, for cuts that are the same in every run.
fn next(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

#[test]
fn however_the_lines_are_cut_the_output_is_the_same() {
    let (main, sub) = (lines(TOOLS), lines(SUB));
    let note = LaunchNote::default();
    let inputs = vec![
        Input::Launch(&note),
        Input::Lines {
            context: Context::Main,
            lines: &main,
        },
        Input::Subagent {
            agent: "a3",
            meta: SubagentMeta {
                agent_type: "g".into(),
                tool_use: "toolu_0002".into(),
            },
        },
        Input::Lines {
            context: Context::Subagent("a3"),
            lines: &sub,
        },
        Input::SubagentEnd { agent: "a3" },
        Input::ProcessGone { at: i64::MAX },
    ];
    let ordered = in_order(true, inputs);
    let whole = run(&mut state(Some(Excess::default()), &[]), ordered.clone());
    for seed in 1..30u64 {
        let mut seed = seed * 0x9e37_79b9;
        let mut cut = Vec::new();
        for input in &ordered {
            let Input::Lines { context, mut lines } = input.clone() else {
                cut.push(input.clone());
                continue;
            };
            while !lines.is_empty() {
                let n = 1 + (next(&mut seed) as usize % lines.len().min(4));
                let (head, tail) = lines.split_at(n);
                cut.push(Input::Lines {
                    context,
                    lines: head,
                });
                lines = tail;
            }
        }
        assert_eq!(run(&mut state(Some(Excess::default()), &[]), cut), whole);
    }
}

/// #3141 T064, SC-004: the sizes of 15 real conversations of pods (`token-use-check --sizes`, no
/// text). The estimates are within a fifth of the reported growth at the median.
#[test]
fn the_estimates_of_real_sessions_are_within_a_fifth_of_the_reported_growth() {
    #[derive(serde::Deserialize)]
    struct Sizes {
        steps: Vec<micold_core::sessions::token_use::Step>,
    }
    let sizes: Sizes = serde_json::from_str(include_str!("fixtures/transcripts/real-sizes.json"))
        .expect("the recorded sizes");
    let median = median_difference(&sizes.steps).expect("steps that grew");
    assert!(median <= 200, "{median} thousandths");
}
