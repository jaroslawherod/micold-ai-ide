//! One session's use on one UTC day: the body of a `token_use_days` row (data-model.md
//! *DayUse*). Merging, the limits, and its compact JSON.

use super::kinds::Kinds;
use super::owner::{Owner, Part, PartKind, Rule, Source, Thing};
use super::record::{Entry, EntryKind, Extra, Saving, ToolUse, UseRecord};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// What a folded name or model is called; no label can be this.
pub const OTHER: &str = "*other*";
const NAMES_PER_THING: usize = 100;
const PART_ROWS: usize = 100;
const LIST_ROWS: usize = 20;
const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cell {
    pub part: Part,
    pub model: String,
    pub effort: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CellUse {
    pub kinds: Kinds,
    pub requests: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SourceUse {
    pub kinds: Kinds,
    pub startup: u64,
    /// Contexts that had it at the start.
    pub contexts: u64,
    pub uses: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SavingKey {
    pub rule: Rule,
    /// A name of the owner's thing.
    pub key: String,
    pub owner: Owner,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SavingUse {
    pub cases: u64,
    pub tokens: u64,
    /// Thousandths.
    pub weighted: u64,
    /// The largest case and its size.
    pub id: String,
    pub largest: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DayUse {
    pub parts: BTreeMap<Cell, CellUse>,
    /// Turns that started this day.
    pub turns: BTreeMap<Part, u64>,
    pub subagents: Kinds,
    /// Given as excess: an estimated split.
    pub excess: Kinds,
    pub sources: BTreeMap<Owner, SourceUse>,
    pub tools: BTreeMap<String, ToolUse>,
    pub savings: BTreeMap<SavingKey, SavingUse>,
    pub outputs: Vec<Entry>,
    pub reads: Vec<Entry>,
    pub rebuilds: Vec<Entry>,
    pub compactions: Vec<Entry>,
    pub agents: Vec<Entry>,
    /// The lists that lost entries to their limit.
    pub cut: Vec<EntryKind>,
    /// The largest context and its time.
    pub peak: (u64, i64),
}

fn add(sum: &mut Kinds, k: &Kinds) {
    sum.input += k.input;
    sum.write_5m += k.write_5m;
    sum.write_1h += k.write_1h;
    sum.read += k.read;
    sum.output += k.output;
}

fn add_tool(sum: &mut ToolUse, t: &ToolUse) {
    sum.calls += t.calls;
    sum.failed += t.failed;
    sum.added += t.added;
    sum.carried += t.carried;
    sum.added_weighted += t.added_weighted;
    sum.carried_weighted += t.carried_weighted;
    sum.failed_tokens += t.failed_tokens;
}

impl DayUse {
    /// A request of this day, in `part`. Its savings and entries have their own days.
    pub fn add_record(&mut self, part: Part, record: &UseRecord) {
        let cell = self
            .parts
            .entry(Cell {
                part,
                model: record.model.clone(),
                effort: record.effort.clone(),
            })
            .or_default();
        add(&mut cell.kinds, &record.kinds);
        cell.requests += 1;
        if record.subagent {
            add(&mut self.subagents, &record.kinds);
        }
        add(&mut self.excess, &record.excess);
        for (owner, kinds) in &record.sources {
            add(
                &mut self.sources.entry(owner.clone()).or_default().kinds,
                kinds,
            );
        }
        for (owner, tokens) in &record.startup {
            let source = self.sources.entry(owner.clone()).or_default();
            source.startup += tokens;
            source.contexts += 1;
        }
        for owner in &record.used {
            self.sources.entry(owner.clone()).or_default().uses += 1;
        }
        for (name, tool) in &record.tools {
            add_tool(self.tools.entry(name.clone()).or_default(), tool);
        }
        if record.context > self.peak.0 {
            self.peak = (record.context, record.at);
        }
    }

    pub fn add_turn(&mut self, part: Part) {
        *self.turns.entry(part).or_default() += 1;
    }

    pub fn add_saving(&mut self, saving: &Saving) {
        let row = SavingUse {
            cases: saving.cases.into(),
            tokens: saving.tokens,
            weighted: saving.weighted,
            id: saving.id.clone(),
            // A case carried on says nothing of its size.
            // A rebuild saves no plain tokens: its size is what it weighs.
            largest: match saving {
                Saving { cases: 0, .. } => 0,
                Saving { tokens: 0, .. } => saving.weighted,
                _ => saving.tokens,
            },
        };
        let key = SavingKey {
            rule: saving.rule,
            key: saving.key.clone(),
            owner: saving.owner.clone(),
        };
        merge_saving(&mut self.savings, key, row);
    }

    /// Replaces the stored entry of its id when it saw no fewer requests; never adds.
    pub fn add_entry(&mut self, kind: EntryKind, entry: &Entry) {
        let list = self.list_mut(kind);
        match list.iter_mut().find(|e| e.id == entry.id) {
            Some(old) if entry.requests >= old.requests => *old = entry.clone(),
            Some(_) => {}
            None => list.push(entry.clone()),
        }
    }

    fn list_mut(&mut self, kind: EntryKind) -> &mut Vec<Entry> {
        match kind {
            EntryKind::Output => &mut self.outputs,
            EntryKind::Read => &mut self.reads,
            EntryKind::Rebuild => &mut self.rebuilds,
            EntryKind::Compaction => &mut self.compactions,
            EntryKind::Agent => &mut self.agents,
        }
    }

    /// The limits of data-model.md, to apply after each merge. Sums are kept.
    pub fn limit(&mut self) {
        self.fold_names();
        self.fold_parts();
        for kind in LISTS {
            let list = self.list_mut(kind);
            if list.len() > LIST_ROWS {
                list.sort_by_key(|e| std::cmp::Reverse((e.tokens, e.weighted)));
                list.truncate(LIST_ROWS);
                if !self.cut.contains(&kind) {
                    self.cut.push(kind);
                }
            }
        }
    }

    fn fold_names(&mut self) {
        // (thing, name) -> (has uses, all its tokens).
        let mut names: BTreeMap<(Thing, String), (bool, u64)> = BTreeMap::new();
        let mut see = |thing: Thing, name: &str, used: bool, tokens: u64| {
            if !matches!(thing, Thing::Step | Thing::Other) && !name.is_empty() && name != OTHER {
                let n = names.entry((thing, name.to_owned())).or_default();
                n.0 |= used;
                n.1 += tokens;
            }
        };
        for (owner, s) in &self.sources {
            see(owner.thing, &owner.name, s.uses > 0, s.kinds.total());
        }
        for (name, t) in &self.tools {
            see(Thing::Tool, name, false, t.added + t.carried);
        }
        for (key, s) in &self.savings {
            see(key.owner.thing, &key.owner.name, false, s.tokens);
            if key.key != key.owner.name {
                see(key.owner.thing, &key.key, false, s.tokens);
            }
        }

        let mut by_thing: BTreeMap<Thing, Vec<(bool, u64, String)>> = BTreeMap::new();
        for ((thing, name), (used, tokens)) in names {
            by_thing
                .entry(thing)
                .or_default()
                .push((used, tokens, name));
        }
        let mut gone: BTreeSet<(Thing, String)> = BTreeSet::new();
        for (thing, mut list) in by_thing {
            if list.len() > NAMES_PER_THING {
                list.sort();
                let over = list.len() - NAMES_PER_THING;
                gone.extend(list.into_iter().take(over).map(|(_, _, n)| (thing, n)));
            }
        }
        if gone.is_empty() {
            return;
        }
        let folded = |thing: Thing, name: String| {
            if gone.contains(&(thing, name.clone())) {
                OTHER.to_owned()
            } else {
                name
            }
        };

        for (mut owner, s) in std::mem::take(&mut self.sources) {
            owner.name = folded(owner.thing, owner.name);
            let row = self.sources.entry(owner).or_default();
            add(&mut row.kinds, &s.kinds);
            row.startup += s.startup;
            row.contexts += s.contexts;
            row.uses += s.uses;
        }
        for (name, t) in std::mem::take(&mut self.tools) {
            add_tool(self.tools.entry(folded(Thing::Tool, name)).or_default(), &t);
        }
        for (mut key, s) in std::mem::take(&mut self.savings) {
            key.key = folded(key.owner.thing, key.key);
            key.owner.name = folded(key.owner.thing, key.owner.name);
            merge_saving(&mut self.savings, key, s);
        }
    }

    /// Over 100 rows, the smallest go to the model `*other*` of their part.
    fn fold_parts(&mut self) {
        while self.parts.len() > PART_ROWS {
            let mut rows: BTreeMap<Part, usize> = BTreeMap::new();
            for cell in self.parts.keys() {
                *rows.entry(cell.part).or_default() += 1;
            }
            // Only a part with a second row gets shorter by it.
            let Some(smallest) = self
                .parts
                .iter()
                .filter(|(c, _)| c.model != OTHER && rows[&c.part] > 1)
                .min_by_key(|(_, u)| u.kinds.total())
                .map(|(c, _)| c.clone())
            else {
                return;
            };
            let gone = self.parts.remove(&smallest).unwrap_or_default();
            let other = self
                .parts
                .entry(Cell {
                    part: smallest.part,
                    model: OTHER.to_owned(),
                    effort: None,
                })
                .or_default();
            add(&mut other.kinds, &gone.kinds);
            other.requests += gone.requests;
        }
    }
}

fn merge_saving(rows: &mut BTreeMap<SavingKey, SavingUse>, key: SavingKey, new: SavingUse) {
    let row = rows.entry(key).or_default();
    row.cases += new.cases;
    row.tokens += new.tokens;
    row.weighted += new.weighted;
    if row.id.is_empty() || new.largest > row.largest {
        row.id = new.id;
        row.largest = new.largest;
    }
}

// The wire form: rows as arrays, each name once in `n`, enums as their place in these tables.

const LISTS: [EntryKind; 5] = [
    EntryKind::Output,
    EntryKind::Read,
    EntryKind::Rebuild,
    EntryKind::Compaction,
    EntryKind::Agent,
];
const THINGS: [Thing; 9] = [
    Thing::Tool,
    Thing::Server,
    Thing::Skill,
    Thing::Agent,
    Thing::Hook,
    Thing::File,
    Thing::Command,
    Thing::Step,
    Thing::Other,
];
/// Name kinds beyond the things.
const MODEL: u8 = 9;
const EFFORT: u8 = 10;
const SOURCES: [Source; 4] = [
    Source::Micold,
    Source::Harness,
    Source::ClaudeCode,
    Source::Conversation,
];
const PART_KINDS: [PartKind; 18] = [
    PartKind::RolePrompt,
    PartKind::Tool,
    PartKind::FlowInstructions,
    PartKind::FlowStep,
    PartKind::RuntimeMessages,
    PartKind::Instructions,
    PartKind::PromptExtension,
    PartKind::AddedInstructions,
    PartKind::Skill,
    PartKind::Agent,
    PartKind::Hook,
    PartKind::McpServer,
    PartKind::OwnInstructions,
    PartKind::UserConfiguration,
    PartKind::NotExplained,
    PartKind::Messages,
    PartKind::Answers,
    PartKind::ToolOutputs,
];
const RULES: [Rule; 6] = [
    Rule::OversizedOutput,
    Rule::ReadAgain,
    Rule::NeverUsed,
    Rule::CacheRebuilt,
    Rule::SubagentReturn,
    Rule::CiFixes,
];
/// The parts without a number; `CiFixes` has its round beside code `CI_FIXES`.
const PARTS: [Part; 15] = [
    Part::Plan,
    Part::Implementation,
    Part::Ci,
    Part::ReviewChanges,
    Part::ConflictFixes,
    Part::ReviewAndShip,
    Part::Other,
    Part::User,
    Part::WorkerQuestions,
    Part::WorkerReports,
    Part::ReturnedWork,
    Part::OtherEvents,
    Part::Start,
    Part::Unknown,
    Part::None,
];
const CI_FIXES: u8 = 15;

fn code<T: PartialEq>(table: &[T], value: &T) -> u8 {
    // Every variant is in its table; `every_variant_survives` holds that.
    table.iter().position(|v| v == value).unwrap_or(0) as u8
}

fn part_code(part: Part) -> (u8, u32) {
    match part {
        Part::CiFixes(round) => (CI_FIXES, round),
        other => (code(&PARTS, &other), 0),
    }
}

/// `[in, 5m, 1h, read, out]`.
type K = (u64, u64, u64, u64, u64);

fn pack(k: &Kinds) -> K {
    (k.input, k.write_5m, k.write_1h, k.read, k.output)
}

fn unpack((input, write_5m, write_1h, read, output): K) -> Kinds {
    Kinds {
        input,
        write_5m,
        write_1h,
        read,
        output,
    }
}

type PartRow = (u8, u32, u32, Option<u32>, u64, u64, u64, u64, u64, u64);
type SourceRow = (u8, u8, u32, u64, u64, u64, u64, u64, u64, u64, u64);
type ToolRow = (u32, u64, u64, u64, u64, u64, u64, u64);
type SavingRow = (u8, u32, u8, u8, u32, u64, u64, u64, String, u64);
type EntryRow = (
    String,
    String,
    i64,
    String,
    u32,
    u64,
    u64,
    u64,
    u64,
    Vec<serde_json::Value>,
);

#[derive(Serialize, Deserialize)]
struct Body {
    v: u32,
    /// The kind as one character, then the name.
    n: Vec<String>,
    p: Vec<PartRow>,
    t: Vec<(u8, u32, u64)>,
    sa: K,
    x: K,
    s: Vec<SourceRow>,
    o: Vec<ToolRow>,
    g: Vec<SavingRow>,
    lo: Vec<EntryRow>,
    lr: Vec<EntryRow>,
    lb: Vec<EntryRow>,
    lc: Vec<EntryRow>,
    la: Vec<EntryRow>,
    /// The places in `LISTS` of the lists that were cut.
    cut: Vec<u8>,
    k: (u64, i64),
}

#[derive(Default)]
struct Names {
    list: Vec<String>,
    index: BTreeMap<(u8, String), u32>,
}

impl Names {
    fn of(&mut self, kind: u8, name: &str) -> u32 {
        let key = (kind, name.to_owned());
        if let Some(i) = self.index.get(&key) {
            return *i;
        }
        let i = self.list.len() as u32;
        self.list.push(format!(
            "{}{name}",
            char::from_digit(kind.into(), 36).unwrap_or('?')
        ));
        self.index.insert(key, i);
        i
    }
}

/// An output's tool is its place in `n`, where the tools stand already; a folded one is *other*.
fn entry_row(e: &Entry, names: &mut Names) -> EntryRow {
    use serde_json::Value;
    let extra: Vec<Value> = match &e.extra {
        Extra::None => vec![],
        Extra::Output { tool } => {
            let kind = code(&THINGS, &Thing::Tool);
            let known = names.index.contains_key(&(kind, tool.clone()));
            vec![names.of(kind, if known { tool } else { OTHER }).into()]
        }
        Extra::Rebuild { cause, owner } => vec![cause.clone().into(), owner.clone().into()],
        Extra::Compaction {
            before,
            after,
            trigger,
        } => vec![(*before).into(), (*after).into(), trigger.clone().into()],
        Extra::Agent {
            agent_type,
            own_total,
            returned,
            model,
        } => vec![
            agent_type.clone().into(),
            (*own_total).into(),
            (*returned).into(),
            model.clone().into(),
        ],
        Extra::Read { reads } => vec![(*reads).into()],
    };
    (
        e.id.clone(),
        e.request_id.clone(),
        e.began_at,
        e.label.clone(),
        e.context,
        e.tokens,
        e.requests,
        e.carried,
        e.weighted,
        extra,
    )
}

fn entry<'a>(
    kind: EntryKind,
    row: EntryRow,
    name: &impl Fn(u32) -> Result<(u8, &'a str), serde_json::Error>,
) -> Result<Entry, serde_json::Error> {
    let (id, request_id, began_at, label, context, tokens, requests, carried, weighted, x) = row;
    let text = |i: usize| {
        x.get(i)
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_owned()
    };
    let num = |i: usize| x.get(i).and_then(|v| v.as_u64()).unwrap_or_default();
    let extra = match kind {
        _ if x.is_empty() => Extra::None,
        EntryKind::Output => Extra::Output {
            tool: name(num(0) as u32)?.1.to_owned(),
        },
        EntryKind::Rebuild => Extra::Rebuild {
            cause: text(0),
            owner: text(1),
        },
        EntryKind::Compaction => Extra::Compaction {
            before: num(0),
            after: num(1),
            trigger: text(2),
        },
        EntryKind::Agent => Extra::Agent {
            agent_type: text(0),
            own_total: num(1),
            returned: num(2),
            model: text(3),
        },
        EntryKind::Read => Extra::Read { reads: num(0) },
    };
    Ok(Entry {
        id,
        request_id,
        began_at,
        label,
        context,
        tokens,
        requests,
        carried,
        weighted,
        extra,
    })
}

impl DayUse {
    /// Compact JSON with `"v": 1`.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        let mut names = Names::default();
        let p = self
            .parts
            .iter()
            .map(|(cell, u)| {
                let (part, round) = part_code(cell.part);
                let model = names.of(MODEL, &cell.model);
                let effort = cell.effort.as_deref().map(|e| names.of(EFFORT, e));
                let k = &u.kinds;
                (
                    part, round, model, effort, k.input, k.write_5m, k.write_1h, k.read, k.output,
                    u.requests,
                )
            })
            .collect();
        let s = self
            .sources
            .iter()
            .map(|(o, u)| {
                let name = names.of(code(&THINGS, &o.thing), &o.name);
                let k = &u.kinds;
                (
                    code(&SOURCES, &o.source),
                    code(&PART_KINDS, &o.part),
                    name,
                    k.input,
                    k.write_5m,
                    k.write_1h,
                    k.read,
                    k.output,
                    u.startup,
                    u.contexts,
                    u.uses,
                )
            })
            .collect();
        let tool = code(&THINGS, &Thing::Tool);
        let o = self
            .tools
            .iter()
            .map(|(name, t)| {
                (
                    names.of(tool, name),
                    t.calls,
                    t.failed,
                    t.added,
                    t.carried,
                    t.added_weighted,
                    t.carried_weighted,
                    t.failed_tokens,
                )
            })
            .collect();
        let g = self
            .savings
            .iter()
            .map(|(k, u)| {
                let thing = code(&THINGS, &k.owner.thing);
                (
                    code(&RULES, &k.rule),
                    names.of(thing, &k.key),
                    code(&SOURCES, &k.owner.source),
                    code(&PART_KINDS, &k.owner.part),
                    names.of(thing, &k.owner.name),
                    u.cases,
                    u.tokens,
                    u.weighted,
                    u.id.clone(),
                    u.largest,
                )
            })
            .collect();
        let mut rows = |list: &[Entry]| list.iter().map(|e| entry_row(e, &mut names)).collect();
        let body = Body {
            v: VERSION,
            p,
            t: self
                .turns
                .iter()
                .map(|(part, n)| {
                    let (part, round) = part_code(*part);
                    (part, round, *n)
                })
                .collect(),
            sa: pack(&self.subagents),
            x: pack(&self.excess),
            s,
            o,
            g,
            lo: rows(&self.outputs),
            lr: rows(&self.reads),
            lb: rows(&self.rebuilds),
            lc: rows(&self.compactions),
            la: rows(&self.agents),
            cut: self.cut.iter().map(|k| code(&LISTS, k)).collect(),
            k: self.peak,
            n: names.list,
        };
        serde_json::to_string(&body)
    }

    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        use serde::de::Error;
        let body: Body = serde_json::from_str(text)?;
        if body.v != VERSION {
            return Err(Error::custom(format!("day body version {}", body.v)));
        }
        let bad = || serde_json::Error::custom("day body: index out of range");
        let name = |i: u32| -> Result<(u8, &str), serde_json::Error> {
            let row = body.n.get(i as usize).ok_or_else(bad)?;
            let mut chars = row.chars();
            let kind = chars.next().and_then(|c| c.to_digit(36)).ok_or_else(bad)?;
            Ok((kind as u8, chars.as_str()))
        };
        let part = |c: u8, round: u32| match c {
            CI_FIXES => Ok(Part::CiFixes(round)),
            c => PARTS.get(c as usize).copied().ok_or_else(bad),
        };
        let owner = |source: u8, kind: u8, i: u32| -> Result<Owner, serde_json::Error> {
            let (thing, name) = name(i)?;
            Ok(Owner::new(
                *SOURCES.get(source as usize).ok_or_else(bad)?,
                *PART_KINDS.get(kind as usize).ok_or_else(bad)?,
                *THINGS.get(thing as usize).ok_or_else(bad)?,
                name,
            ))
        };
        let mut day = DayUse {
            subagents: unpack(body.sa),
            excess: unpack(body.x),
            peak: body.k,
            ..DayUse::default()
        };
        for (c, round, model, effort, input, w5, w1, read, output, requests) in body.p {
            let cell = Cell {
                part: part(c, round)?,
                model: name(model)?.1.into(),
                effort: effort.map(|e| name(e).map(|n| n.1.into())).transpose()?,
            };
            let use_ = CellUse {
                kinds: unpack((input, w5, w1, read, output)),
                requests,
            };
            day.parts.insert(cell, use_);
        }
        for (c, round, n) in body.t {
            day.turns.insert(part(c, round)?, n);
        }
        for (source, kind, i, input, w5, w1, read, output, startup, contexts, uses) in body.s {
            let use_ = SourceUse {
                kinds: unpack((input, w5, w1, read, output)),
                startup,
                contexts,
                uses,
            };
            day.sources.insert(owner(source, kind, i)?, use_);
        }
        for (i, calls, failed, added, carried, added_weighted, carried_weighted, failed_tokens) in
            body.o
        {
            let use_ = ToolUse {
                calls,
                failed,
                added,
                carried,
                added_weighted,
                carried_weighted,
                failed_tokens,
            };
            day.tools.insert(name(i)?.1.into(), use_);
        }
        for (rule, key, source, kind, i, cases, tokens, weighted, id, largest) in body.g {
            let key = SavingKey {
                rule: *RULES.get(rule as usize).ok_or_else(bad)?,
                key: name(key)?.1.into(),
                owner: owner(source, kind, i)?,
            };
            let use_ = SavingUse {
                cases,
                tokens,
                weighted,
                id,
                largest,
            };
            day.savings.insert(key, use_);
        }
        for (kind, rows) in LISTS
            .into_iter()
            .zip([body.lo, body.lr, body.lb, body.lc, body.la])
        {
            let read: Result<Vec<_>, _> = rows.into_iter().map(|r| entry(kind, r, &name)).collect();
            *day.list_mut(kind) = read?;
        }
        for c in body.cut {
            day.cut.push(*LISTS.get(c as usize).ok_or_else(bad)?);
        }
        Ok(day)
    }
}

#[cfg(test)]
#[path = "day_tests.rs"]
mod tests;
