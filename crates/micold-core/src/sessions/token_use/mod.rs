//! From a CLI's transcript to use records (specs/3141-token-usage-dashboard,
//! contracts/analysis.md). Pure: no clock, no file access.

pub mod context;
pub mod day;
pub mod estimate;
pub mod kinds;
pub mod labels;
pub mod outputs;
pub mod owner;
pub mod part;
pub mod record;
pub mod split;
pub mod transcript;
pub mod turns;
pub mod view;

pub use kinds::Kinds;
pub use owner::{Opener, Owner, Part, PartKind, Rule, Source, Thing};
pub use record::{Entry, EntryKind, Extra, Incomplete, Saving, ToolUse, UseBatch, UseRecord};

use context::Setup;
use outputs::Outputs;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use transcript::{time_ms, Event, Reader, Request};
use turns::{Seen, Sent, Turns};

/// What a launch passed to the CLI: names and sizes, no text (data-model.md *State of the daemon*).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchNote {
    pub at: i64,
    pub conversation: String,
    pub terminal: bool,
    pub role: String,
    pub pieces: Vec<Piece>,
    pub tools: Vec<ToolSize>,
    pub servers: BTreeMap<String, Source>,
    pub skills: BTreeMap<String, Source>,
    pub agents: BTreeMap<String, Source>,
    pub hooks: BTreeMap<String, Source>,
}

/// One piece of the system prompt the launch passed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub owner: Owner,
    pub bytes: u64,
    pub code: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolSize {
    pub name: String,
    pub bytes: u64,
}

/// The reported and the known figures of a reading that is the start (contracts/analysis.md §5).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Start {
    pub reported: BTreeMap<String, Kinds>,
    pub known: BTreeMap<String, Kinds>,
    /// The entries of `Excess::given` before this one are no longer summed.
    pub given: usize,
}

/// An excess that was given out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Given {
    /// The request that began the turn.
    pub turn: String,
    pub model: String,
    pub kinds: Kinds,
    /// Set when it became a record of its own.
    pub own_id: Option<String>,
}

/// A conversation's note of its excess.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Excess {
    pub start: Option<Start>,
    /// The next reading is a new start.
    pub restart: bool,
    /// The last request before the last reading.
    pub read_to: Option<String>,
    pub given: Vec<Given>,
    /// The last requests at which a killed process was judged, so a replay does not judge again.
    pub killed: Vec<String>,
}

/// Sizes of what one request added (contracts/analysis.md §8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// 0 = the conversation, then its subagents.
    pub context: u32,
    pub boundary: bool,
    /// The reported growth.
    pub room: i64,
    /// The new blocks.
    pub blocks: Vec<StepBlock>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepBlock {
    pub kind: StepKind,
    pub bytes: u64,
    pub code: bool,
    /// Set where the estimate is not made from bytes.
    pub tokens: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepKind {
    Text,
    Message,
    Result,
    Image,
    Answer,
    Reference,
}

/// Which file of a conversation lines come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Context<'a> {
    Main,
    Subagent(&'a str),
}

/// A subagent's `.meta.json`, as far as it is used.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubagentMeta {
    pub agent_type: String,
    pub tool_use: String,
}

/// What `analyze` takes; the order of inputs matters (contracts/analysis.md, head).
#[derive(Debug, Clone)]
pub enum Input<'a> {
    Launch(&'a LaunchNote),
    Subagent {
        agent: &'a str,
        meta: SubagentMeta,
    },
    SubagentEnd {
        agent: &'a str,
    },
    /// Whole lines, in the file's order.
    Lines {
        context: Context<'a>,
        lines: &'a [&'a str],
    },
    /// `modelUsage` of a `result`; `at`: when its line arrived, Unix ms.
    Reading {
        at: i64,
        usage: BTreeMap<String, Kinds>,
    },
    /// Terminal session: the turn ended.
    Idle {
        at: i64,
    },
    ProcessGone {
        at: i64,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Output {
    pub requests: Vec<UseRecord>,
    pub entries: Vec<(EntryKind, Entry)>,
    pub steps: Vec<Step>,
    pub excess: Excess,
    pub at_least: bool,
    pub unreadable: bool,
}

/// One context as it is read.
#[derive(Clone, Default)]
struct Reading {
    reader: Reader,
    context: context::Context,
    outputs: Outputs,
    /// Of a subagent.
    meta: SubagentMeta,
    /// The figures of its requests, for its entry.
    own: Kinds,
    weighted: u64,
    requests: u64,
    first: Option<(String, i64, String)>,
    /// The entry of the subagent as last given.
    listed: Option<Entry>,
}

/// One conversation with its subagents, as far as it is read.
#[derive(Clone, Default)]
pub struct State {
    setup: Setup,
    copied: BTreeSet<String>,
    note: LaunchNote,
    turns: Turns,
    main: Reading,
    subagents: Vec<(String, Reading)>,
    /// Fitted requests that have not gone out.
    built: HashMap<String, UseRecord>,
    unreadable: bool,
}

fn record_at(record: &serde_json::Value) -> i64 {
    record["timestamp"].as_str().and_then(time_ms).unwrap_or(0)
}

fn seen<'a>(request: &'a Request, meta: Option<&'a SubagentMeta>) -> Seen<'a> {
    Seen {
        id: &request.id,
        at: request.at,
        last_at: request.last_at,
        model: &request.model,
        usage: request.usage,
        agent_call: meta.map(|m| m.tool_use.as_str()),
        subagent: meta.is_some(),
        copied: request.copied,
        calls: request.calls.iter().map(|c| c.id.as_str()).collect(),
    }
}

fn add(sum: &mut Kinds, more: Kinds) {
    sum.input += more.input;
    sum.write_5m += more.write_5m;
    sum.write_1h += more.write_1h;
    sum.read += more.read;
    sum.output += more.output;
}

/// Where an excess counts: its output as answers, the rest as not explained.
fn excess_sources(sources: &mut Vec<(Owner, Kinds)>, excess: Kinds) {
    let answers = Kinds {
        output: excess.output,
        ..Kinds::default()
    };
    let rest = Kinds {
        output: 0,
        ..excess
    };
    let owners = [
        (Source::Conversation, PartKind::Answers, answers),
        (Source::ClaudeCode, PartKind::NotExplained, rest),
    ];
    for (source, part, kinds) in owners {
        if kinds.total() == 0 {
            continue;
        }
        let owner = Owner::new(source, part, Thing::Other, "");
        match sources.iter_mut().find(|(o, _)| *o == owner) {
            Some((_, sum)) => add(sum, kinds),
            None => sources.push((owner, kinds)),
        }
    }
}

type Entries = BTreeMap<(u8, String), (EntryKind, Entry)>;

impl State {
    /// `note`: the conversation's note of its excess; `copied`: the request ids of the older
    /// conversations of this daemon; `first`: it is the session's first conversation.
    pub fn new(
        conversation: &str,
        note: Option<Excess>,
        copied: BTreeSet<String>,
        setup: Setup,
        first: bool,
    ) -> Self {
        let main = Reading {
            reader: Reader::new(copied.clone()),
            context: context::Context::new(0, None, setup.clone()),
            outputs: Outputs::new(0),
            ..Reading::default()
        };
        Self {
            turns: Turns::new(conversation, note, first),
            setup,
            copied,
            main,
            ..Self::default()
        }
    }

    fn subagent(&mut self, agent: &str, meta: SubagentMeta) -> usize {
        if let Some(at) = self.subagents.iter().position(|(a, _)| a == agent) {
            return at;
        }
        let index = self.subagents.len() as u32 + 1;
        let kind = Some(meta.agent_type.clone());
        let mut context = context::Context::new(index, kind, self.setup.clone());
        context.launch(&self.note);
        let reading = Reading {
            reader: Reader::new(self.copied.clone()),
            context,
            outputs: Outputs::new(index),
            meta,
            ..Reading::default()
        };
        self.subagents.push((agent.to_owned(), reading));
        self.subagents.len() - 1
    }

    fn take(&mut self, sent: Vec<Sent>, out: &mut Output) {
        for sent in sent {
            let record = if sent.own {
                Some(UseRecord {
                    id: sent.id,
                    at: sent.at,
                    opener: sent.opener,
                    turn_at: sent.turn_at,
                    starts_turn: false,
                    subagent: false,
                    model: sent.model,
                    effort: None,
                    kinds: Kinds::default(),
                    excess: Kinds::default(),
                    context: 0,
                    sources: Vec::new(),
                    startup: Vec::new(),
                    used: Vec::new(),
                    tools: Vec::new(),
                    savings: Vec::new(),
                })
            } else {
                self.built.remove(&sent.id).map(|record| UseRecord {
                    opener: sent.opener,
                    turn_at: sent.turn_at,
                    starts_turn: sent.starts_turn,
                    ..record
                })
            };
            let Some(mut record) = record else {
                continue;
            };
            add(&mut record.kinds, sent.excess);
            record.excess = sent.excess;
            excess_sources(&mut record.sources, sent.excess);
            out.requests.push(record);
        }
    }

    /// Ends what is open in one context (`None`: the conversation) and fits its last request.
    fn finish(&mut self, which: Option<usize>, out: &mut Output, entries: &mut Entries) {
        let reading = match which {
            None => &mut self.main,
            Some(at) => &mut self.subagents[at].1,
        };
        reading.reader.end();
        if !reading.context.is_open() {
            return;
        }
        let requests = reading.reader.requests();
        // The open one is the last that began and was complete when the context began it.
        let Some(request) = requests.last() else {
            return;
        };
        let request = request.clone();
        self.fit(which, &request, out, entries);
    }

    fn fit(
        &mut self,
        which: Option<usize>,
        request: &Request,
        out: &mut Output,
        entries: &mut Entries,
    ) {
        let reading = match which {
            None => &mut self.main,
            Some(at) => &mut self.subagents[at].1,
        };
        let Some(fitted) = reading.context.fit(request) else {
            return;
        };
        let meta = which.map(|_| &reading.meta);
        let opener = self.turns.opener_of(&request.id).unwrap_or(Opener::Unknown);
        let figured = reading
            .outputs
            .request(&reading.context, request, &fitted, opener);
        let changed = reading.outputs.take_entries();
        out.steps.push(fitted.step);
        if !request.copied {
            for (kind, entry) in changed {
                entries.insert((kind as u8, entry.id.clone()), (kind, entry));
            }
            if which.is_some() {
                add(&mut reading.own, request.usage);
                reading.weighted += request.usage.weighted();
                reading.requests += 1;
                reading
                    .first
                    .get_or_insert_with(|| (request.id.clone(), request.at, request.model.clone()));
            }
            let record = UseRecord {
                id: request.id.clone(),
                at: request.at,
                opener,
                turn_at: request.at,
                starts_turn: false,
                subagent: which.is_some(),
                model: request.model.clone(),
                effort: request.effort.clone(),
                kinds: request.usage,
                excess: Kinds::default(),
                context: fitted.context,
                sources: fitted.sources,
                startup: fitted.startup,
                used: figured.used,
                tools: figured.tools,
                savings: figured.savings,
            };
            self.built.insert(request.id.clone(), record);
        }
        self.turns.request(seen(request, meta));
        let sent = self.turns.complete(&request.id);
        self.take(sent, out);
    }

    fn finish_all(&mut self, out: &mut Output, entries: &mut Entries) {
        self.finish(None, out, entries);
        for at in 0..self.subagents.len() {
            self.finish(Some(at), out, entries);
        }
    }

    fn line(&mut self, which: Option<usize>, line: &str, out: &mut Output, entries: &mut Entries) {
        let reading = match which {
            None => &mut self.main,
            Some(at) => &mut self.subagents[at].1,
        };
        for event in reading.reader.read(line) {
            let reading = match which {
                None => &mut self.main,
                Some(at) => &mut self.subagents[at].1,
            };
            let meta = which.map(|_| &reading.meta);
            match event {
                Event::Begun(i) => {
                    let requests = reading.reader.requests();
                    let new = requests[i].clone();
                    let before = i.checked_sub(1).map(|p| requests[p].clone());
                    if let (true, Some(before)) = (reading.context.is_open(), before) {
                        self.fit(which, &before, out, entries);
                    }
                    let reading = match which {
                        None => &mut self.main,
                        Some(at) => &mut self.subagents[at].1,
                    };
                    reading.context.calls(&new.calls);
                    reading.context.begin();
                    self.turns.request(seen(&new, which.map(|_| &reading.meta)));
                }
                Event::Grown(i) => {
                    let request = &reading.reader.requests()[i];
                    reading.context.calls(&request.calls);
                    if !request.complete {
                        self.turns.request(seen(request, meta));
                    }
                }
                Event::Record(record) => {
                    if which.is_none() && turns::prompt(&record).is_some() {
                        self.finish(None, out, entries);
                        let sent = self.turns.user(&record, record_at(&record));
                        self.take(sent, out);
                    }
                    let reading = match which {
                        None => &mut self.main,
                        Some(at) => &mut self.subagents[at].1,
                    };
                    reading.context.record(&record);
                }
                Event::Boundary { preserved, trigger } => {
                    self.finish(which, out, entries);
                    let reading = match which {
                        None => &mut self.main,
                        Some(at) => &mut self.subagents[at].1,
                    };
                    reading.context.compact(&preserved);
                    reading.outputs.compaction(&trigger);
                }
                Event::CostState(usage) if which.is_none() => {
                    self.finish(None, out, entries);
                    let sent = self.turns.reading(i64::MAX, &usage, true);
                    self.take(sent, out);
                }
                Event::CostState(_) => {}
                Event::AgentEnded(call) => {
                    let ended = self
                        .subagents
                        .iter()
                        .position(|(_, s)| s.meta.tool_use == call);
                    if let Some(at) = ended {
                        self.finish(Some(at), out, entries);
                    }
                }
                Event::Unreadable => self.unreadable = true,
            }
        }
    }

    /// The entries of the subagents that changed.
    fn agents(&mut self, entries: &mut Entries) {
        for (agent, reading) in &mut self.subagents {
            let Some((request, began_at, model)) = &reading.first else {
                continue;
            };
            let call = &reading.meta.tool_use;
            let id = if call.is_empty() { agent } else { call };
            let agent_type = reading.context.labels().name(&reading.meta.agent_type);
            let entry = Entry {
                id: id.clone(),
                request_id: request.clone(),
                began_at: *began_at,
                label: agent_type.clone(),
                context: 0,
                tokens: reading.own.total(),
                requests: reading.requests,
                carried: 0,
                weighted: reading.weighted,
                extra: Extra::Agent {
                    agent_type,
                    own_total: reading.own.total(),
                    returned: self.main.outputs.size_of(call),
                    model: model.clone(),
                },
            };
            if reading.listed.as_ref() != Some(&entry) {
                reading.listed = Some(entry.clone());
                let kind = EntryKind::Agent;
                entries.insert((kind as u8, entry.id.clone()), (kind, entry));
            }
        }
    }
}

/// Takes one input and gives what is new for the orchestrator.
pub fn analyze(state: &mut State, input: Input<'_>) -> Output {
    let mut out = Output::default();
    let mut entries = Entries::new();
    match input {
        Input::Launch(note) => {
            state.finish_all(&mut out, &mut entries);
            let sent = state.turns.launch(note.terminal);
            state.take(sent, &mut out);
            state.note = note.clone();
            state.main.context.launch(note);
            for (_, subagent) in &mut state.subagents {
                subagent.context.launch(note);
            }
        }
        Input::Subagent { agent, meta } => {
            state.subagent(agent, meta);
        }
        Input::SubagentEnd { agent } => {
            if let Some(at) = state.subagents.iter().position(|(a, _)| a == agent) {
                state.finish(Some(at), &mut out, &mut entries);
            }
        }
        Input::Lines { context, lines } => {
            let which = match context {
                Context::Main => None,
                Context::Subagent(agent) => Some(state.subagent(agent, SubagentMeta::default())),
            };
            for line in lines {
                state.line(which, line, &mut out, &mut entries);
            }
        }
        Input::Reading { at, usage } => {
            state.finish(None, &mut out, &mut entries);
            let sent = state.turns.reading(at, &usage, false);
            state.take(sent, &mut out);
        }
        Input::Idle { .. } => {
            state.finish(None, &mut out, &mut entries);
            let sent = state.turns.idle();
            state.take(sent, &mut out);
        }
        Input::ProcessGone { .. } => {
            state.finish_all(&mut out, &mut entries);
            let sent = state.turns.gone();
            state.take(sent, &mut out);
        }
    }
    state.agents(&mut entries);
    out.entries = entries.into_values().collect();
    out.excess = state.turns.excess().clone();
    out.at_least = state.turns.at_least();
    out.unreadable = state.unreadable;
    out
}

/// One file of a look: its lines with their times.
struct File<'a> {
    context: Context<'a>,
    meta: Option<SubagentMeta>,
    end: bool,
    /// Runs of lines, and each line's time and whether it is a `cost-state`.
    runs: Vec<&'a [&'a str]>,
    times: Vec<(i64, bool)>,
    /// The next line: run, index in it, index in `times`.
    next: (usize, usize, usize),
}

/// The time of each line: its own, else that of the line before; a `cost-state` that of the
/// next line with a time, else behind all.
fn line_times<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<(i64, bool)> {
    let mut times: Vec<(i64, bool)> = Vec::new();
    let mut waiting = Vec::new();
    let mut before = i64::MIN;
    for line in lines {
        let record: serde_json::Value = serde_json::from_str(line).unwrap_or_default();
        let own = record["timestamp"].as_str().and_then(time_ms);
        let cost_state = record["type"] == "cost-state";
        if let Some(own) = own {
            for index in waiting.drain(..) {
                let (at, _): &mut (i64, bool) = &mut times[index];
                *at = own;
            }
            before = own;
        }
        if cost_state {
            waiting.push(times.len());
            times.push((i64::MAX, true));
        } else {
            times.push((own.unwrap_or(before), false));
        }
    }
    times
}

/// Gives what stands behind the last line of a file that is at its end.
fn close<'a>(out: &mut Vec<Input<'a>>, file: &mut File<'a>) {
    if let Context::Subagent(agent) = file.context {
        if let Some(meta) = file.meta.take() {
            out.push(Input::Subagent { agent, meta });
        }
        if std::mem::take(&mut file.end) {
            out.push(Input::SubagentEnd { agent });
        }
    }
}

/// What one look found, in the order in which `analyze` takes it.
pub fn in_order<'a>(first_launch: bool, inputs: Vec<Input<'a>>) -> Vec<Input<'a>> {
    let mut files: Vec<File<'a>> = Vec::new();
    let mut events: Vec<(i64, Input<'a>)> = Vec::new();
    let mut first_launch = first_launch;
    let file = |files: &mut Vec<File<'a>>, context: Context<'a>| -> usize {
        files
            .iter()
            .position(|f| f.context == context)
            .unwrap_or_else(|| {
                files.push(File {
                    context,
                    meta: None,
                    end: false,
                    runs: Vec::new(),
                    times: Vec::new(),
                    next: (0, 0, 0),
                });
                files.len() - 1
            })
    };
    for input in inputs {
        match input {
            Input::Lines { context, lines } => {
                let at = file(&mut files, context);
                if !lines.is_empty() {
                    files[at].runs.push(lines);
                }
            }
            Input::Subagent { agent, meta } => {
                let at = file(&mut files, Context::Subagent(agent));
                files[at].meta = Some(meta);
            }
            Input::SubagentEnd { agent } => {
                let at = file(&mut files, Context::Subagent(agent));
                files[at].end = true;
            }
            Input::Launch(note) => {
                let at = if std::mem::take(&mut first_launch) {
                    i64::MIN
                } else {
                    note.at
                };
                events.push((at, Input::Launch(note)));
            }
            Input::Reading { at, usage } => events.push((at, Input::Reading { at, usage })),
            Input::Idle { at } => events.push((at, Input::Idle { at })),
            Input::ProcessGone { at } => events.push((at, Input::ProcessGone { at })),
        }
    }
    for f in &mut files {
        f.times = line_times(f.runs.iter().flat_map(|r| r.iter().copied()));
    }
    events.sort_by_key(|(at, _)| *at);
    let mut events = events.into_iter().peekable();
    let mut out = Vec::new();
    // The time of the Main line given last.
    let mut main_at = i64::MIN;
    loop {
        let next = files
            .iter()
            .enumerate()
            .filter_map(|(i, f)| f.times.get(f.next.2).map(|t| (t.0, i, t.1)))
            .min_by_key(|(at, i, _)| (*at, *i));
        let Some((at, index, cost_state)) = next else {
            break;
        };
        let behind_main = cost_state && files[index].context == Context::Main;
        while let Some((event_at, event)) = events.peek() {
            let ends = matches!(event, Input::Launch(_) | Input::ProcessGone { .. });
            // The ending process wrote the `cost-state`.
            let held = behind_main && ends && main_at != i64::MIN && main_at <= *event_at;
            if *event_at >= at || held {
                break;
            }
            out.extend(events.next().map(|(_, e)| e));
        }
        let f = &mut files[index];
        let context = f.context;
        if let (Context::Subagent(agent), Some(meta)) = (context, f.meta.take()) {
            out.push(Input::Subagent { agent, meta });
        }
        let (run, line, seen) = f.next;
        let lines: &[&str] = f.runs[run];
        let lines = &lines[line..=line];
        out.push(Input::Lines { context, lines });
        f.next = if line + 1 < f.runs[run].len() {
            (run, line + 1, seen + 1)
        } else {
            (run + 1, 0, seen + 1)
        };
        if context == Context::Main {
            main_at = at;
        }
        if f.next.2 == f.times.len() {
            close(&mut out, f);
        }
    }
    for f in &mut files {
        close(&mut out, f);
    }
    out.extend(events.map(|(_, e)| e));
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A batch with every field set.
    pub(crate) fn full_batch() -> UseBatch {
        let kinds = Kinds {
            input: 1,
            write_5m: 2,
            write_1h: 3,
            read: 4,
            output: 5,
        };
        let owner = Owner::new(Source::Micold, PartKind::Tool, Thing::Tool, "report_pr");
        let entry = Entry {
            id: "toolu_1".into(),
            request_id: "msg_1".into(),
            began_at: 7,
            label: "git log".into(),
            context: 1,
            tokens: 10,
            requests: 2,
            carried: 20,
            weighted: 30,
            extra: Extra::Compaction {
                before: 9,
                after: 3,
                trigger: "manual".into(),
            },
        };
        UseBatch {
            n: 1,
            sent_at: 2,
            session: "s".into(),
            terminal: false,
            project: Some("p".into()),
            requests: vec![UseRecord {
                id: "msg_1".into(),
                at: 7,
                opener: Opener::Pointer,
                turn_at: 6,
                starts_turn: true,
                subagent: false,
                model: "claude-sonnet-5".into(),
                effort: Some("high".into()),
                kinds,
                excess: Kinds::default(),
                context: 10,
                sources: vec![(owner.clone(), kinds)],
                startup: vec![(owner.clone(), 4)],
                used: vec![owner.clone()],
                tools: vec![(
                    "Bash".into(),
                    ToolUse {
                        calls: 1,
                        ..Default::default()
                    },
                )],
                savings: vec![Saving {
                    rule: Rule::OversizedOutput,
                    key: "git log".into(),
                    owner,
                    id: "toolu_1".into(),
                    began_at: 7,
                    cases: 1,
                    tokens: 100,
                    weighted: 200,
                }],
            }],
            entries: vec![(EntryKind::Compaction, entry)],
            at_least: true,
            incomplete: Some(Incomplete::Unreadable),
        }
    }

    #[test]
    fn a_full_batch_survives_a_json_round_trip() {
        let batch = full_batch();
        let text = serde_json::to_string(&batch).unwrap();
        assert_eq!(serde_json::from_str::<UseBatch>(&text).unwrap(), batch);
    }
}
