//! From the days of the sessions of a task or a session to what a client reads
//! (contracts/client-api.md §1). Pure.

use super::day::{DayUse, OTHER};
use super::kinds::Kinds;
use super::owner::{Owner, Part, PartKind, Source, Thing};
use super::record::{Entry, EntryKind, Extra, Incomplete, ToolUse};
use super::suggest::{suggest, Marks, Suggested};
use crate::platform::client_api::token_use::{
    AgentRow, CauseRow, CiRoundRow, CompactionRow, CoordinatorLink, EntryRow, FailedRow, Figures,
    IncompleteNote, Measures, ModelRow, Nothing, PartRow, PeakRow, Period, RebuildRow, RowPart,
    SourceItem, SourceRow, StartupRow, Subject, SubjectKind, TokenUseView, ToolRow, UseRow,
};
use std::cmp::Reverse;
use std::collections::BTreeMap;

const DAY_MS: i64 = 86_400_000;
/// The entries of a list, and the sessions of a task, that a view names.
const LISTED: usize = 20;
const ROWS: usize = 500;
/// Micold's own tools, whose outputs count as conversation.
pub(super) const MICOLD_TOOL: &str = "mcp__micold__";

/// One session's record.
#[derive(Debug, Clone, Default)]
pub struct SessionUse {
    pub id: String,
    pub name: Option<String>,
    /// Its first request, Unix ms.
    pub first_at: i64,
    /// Its last request, Unix ms.
    pub last_at: i64,
    /// Why it lacks something, and its last collected turn.
    pub incomplete: Option<(String, Option<i64>)>,
    pub at_least: bool,
    /// The task it worked on.
    pub task: Option<String>,
    /// Its days, each with its number since 1970-01-01 UTC, merged or not.
    pub days: Vec<(i64, DayUse)>,
}

/// What a view is made of.
#[derive(Debug, Clone)]
pub struct SubjectUse {
    pub subject: Subject,
    pub name: Option<String>,
    pub removed: bool,
    /// Said when no session has a request.
    pub nothing_if_empty: Nothing,
    /// Which days of a project or coordinator count.
    pub period: Period,
    /// Today, in days since 1970-01-01 UTC.
    pub today: i64,
    pub sessions: Vec<SessionUse>,
    /// The titles of the tasks that rows name.
    pub tasks: BTreeMap<String, String>,
    /// Sessions whose figures stand beside the total and are not part of it.
    pub beside: Vec<SessionUse>,
    pub coordinators: Vec<CoordinatorLink>,
    /// The marks of a project or coordinator.
    pub marks: Marks,
    /// The ended tasks of a project, with when each started, in Unix seconds.
    pub ended: BTreeMap<String, i64>,
}

/// The reason of `incomplete` as a client reads it.
pub fn reason(incomplete: Incomplete) -> &'static str {
    match incomplete {
        Incomplete::Unreadable => "unreadable",
        Incomplete::OtherCli => "other_cli",
    }
}

/// The view of `subject`.
pub fn view(subject: SubjectUse) -> TokenUseView {
    let kind = subject.subject.kind;
    let first = first_day(kind, subject.period, subject.today);
    let mut all = Sum::default();
    let mut peak: Option<PeakRow> = None;
    let mut rows = Rows::default();
    let mut incomplete = Vec::new();
    let mut outputs = Vec::new();
    let mut reads = Vec::new();
    let mut cut = Vec::new();
    let mut measured = Measured::default();
    let mut at_least = false;
    for session in &subject.sessions {
        let mut own = Sum::default();
        let (mut large, mut again) = (BTreeMap::new(), BTreeMap::new());
        let mut lists = Lists::default();
        for (_, day) in session.days.iter().filter(|(on, _)| *on >= first) {
            own.add(day);
            all.add(day);
            latest(&mut large, &day.outputs);
            latest(&mut again, &day.reads);
            lists.add(day);
            cut.extend(day.cut.iter().copied());
            let (tokens, at) = day.peak;
            if tokens > peak.map_or(0, |p| p.tokens) {
                peak = Some(PeakRow { tokens, at });
            }
        }
        measured.add(&session.id, lists);
        outputs.extend(large.into_values().map(|e| entry_row(&session.id, e)));
        reads.extend(again.into_values().map(|e| entry_row(&session.id, e)));
        // What is missing of a session with nothing in the period says nothing of the period.
        let touched = |at: i64| at.div_euclid(DAY_MS) >= first;
        let in_period = session.days.iter().any(|(on, _)| *on >= first)
            || touched(session.last_at)
            || session
                .incomplete
                .as_ref()
                .is_some_and(|(_, at)| at.is_some_and(touched));
        at_least |= in_period && session.at_least;
        if let Some((reason, at)) = session.incomplete.as_ref().filter(|_| in_period) {
            incomplete.push(IncompleteNote {
                session: session.id.clone(),
                reason: reason.clone(),
                at: *at,
            });
        }
        match (kind, &session.task) {
            (SubjectKind::Task | SubjectKind::Coordinator, _) => {
                rows.add(SubjectKind::Session, &session.id, session, own)
            }
            (SubjectKind::Project, Some(task)) => rows.add(SubjectKind::Task, task, session, own),
            (SubjectKind::Project, None) => {
                rows.add(SubjectKind::Session, &session.id, session, own)
            }
            (SubjectKind::Session, _) => {}
        }
    }
    let mut beside = Kinds::default();
    for session in &subject.beside {
        let mut own = Sum::default();
        for (_, day) in session.days.iter().filter(|(on, _)| *on >= first) {
            own.add(day);
        }
        plus(&mut beside, &own.total);
        // A coordinator lists the tasks it handed out; a project's coordinators are no rows.
        if let (SubjectKind::Coordinator, Some(task)) = (kind, &session.task) {
            rows.add(SubjectKind::Task, task, session, own);
        }
    }
    let (rows, rows_left) = rows.newest(&subject);
    // A loss is said on the page itself, also when nothing of the session was ever stored.
    let lost = incomplete.iter().any(|note| note.reason == "lost");
    let recorded = subject
        .sessions
        .iter()
        .any(|s| s.days.iter().any(|(_, day)| !day.parts.is_empty()));
    // What stands beside is shown also where the subject has no request of its own (FR-018).
    let empty = all.total == Kinds::default() && beside == Kinds::default();
    let nothing = (empty && !lost).then_some(if recorded {
        Nothing::NoneInPeriod
    } else {
        subject.nothing_if_empty
    });
    let micold_tool_outputs = all
        .sources
        .iter()
        .filter(|(owner, _)| {
            owner.part == PartKind::ToolOutputs && owner.name.starts_with(MICOLD_TOOL)
        })
        .map(|(_, kinds)| kinds.total())
        .sum();
    let Suggested {
        suggestions,
        done,
        not_useful,
    } = suggest(&subject, first, all.total.weighted());
    let (outputs, more_outputs) = largest(outputs, cut.contains(&EntryKind::Output));
    let (reads, more_reads) = largest(reads, cut.contains(&EntryKind::Read));
    TokenUseView {
        name: subject.name,
        removed: subject.removed,
        nothing,
        incomplete,
        at_least,
        total: figures(&all.total, all.excess.total()),
        subagents: figures(&all.subagents, 0),
        parts: all.part_rows(),
        sources: all.source_rows(),
        micold_tool_outputs,
        tools: all.tool_rows(),
        outputs,
        reads,
        more_outputs,
        more_reads,
        measures: measured.measures(&all, peak, &cut, kind),
        suggestions,
        done,
        not_useful,
        rows,
        rows_left,
        beside: (beside != Kinds::default()).then(|| figures(&beside, 0)),
        coordinators: subject.coordinators,
        subject: subject.subject,
    }
}

/// The first day that counts.
fn first_day(kind: SubjectKind, period: Period, today: i64) -> i64 {
    let days = match (kind, period) {
        (SubjectKind::Task | SubjectKind::Session, _) | (_, Period::All) => return i64::MIN,
        (_, Period::D7) => 7,
        (_, Period::D30) => 30,
        (_, Period::D90) => 90,
    };
    today - (days - 1)
}

/// One row of the list in the making: the days of the sessions it stands for.
#[derive(Default)]
struct Row {
    sum: Sum,
    first_at: i64,
    last_at: i64,
}

/// The rows by what they name.
#[derive(Default)]
struct Rows(BTreeMap<(bool, String), Row>);

impl Rows {
    /// Adds `sum`, the days of `session` that count, to the row of `id`.
    fn add(&mut self, kind: SubjectKind, id: &str, session: &SessionUse, sum: Sum) {
        if sum.parts.is_empty() {
            return;
        }
        let key = (kind == SubjectKind::Task, id.to_owned());
        let row = self.0.entry(key).or_insert_with(|| Row {
            first_at: session.first_at,
            ..Row::default()
        });
        row.first_at = row.first_at.min(session.first_at);
        row.last_at = row.last_at.max(session.last_at);
        row.sum.merge(sum);
    }

    /// The [`ROWS`] newest, and how many there are besides.
    fn newest(self, subject: &SubjectUse) -> (Vec<UseRow>, u32) {
        let mut rows: Vec<_> = self.0.into_iter().collect();
        rows.sort_by(|((_, a), x), ((_, b), y)| {
            (y.last_at, y.first_at)
                .cmp(&(x.last_at, x.first_at))
                .then_with(|| a.cmp(b))
        });
        let left = rows.len().saturating_sub(ROWS) as u32;
        let rows = rows
            .into_iter()
            .take(ROWS)
            .map(|((task, id), row)| {
                let name = if task {
                    subject.tasks.get(&id).cloned()
                } else {
                    let own = subject.sessions.iter().find(|s| s.id == id);
                    own.and_then(|s| s.name.clone())
                };
                UseRow {
                    kind: if task {
                        SubjectKind::Task
                    } else {
                        SubjectKind::Session
                    },
                    id,
                    name,
                    started: row.first_at,
                    figures: figures(&row.sum.total, 0),
                    parts: row
                        .sum
                        .part_rows()
                        .into_iter()
                        .map(|p| RowPart {
                            part: p.part,
                            round: p.round,
                            figures: p.figures,
                        })
                        .collect(),
                }
            })
            .collect();
        (rows, left)
    }
}

/// One session's lists, an entry of two days once.
#[derive(Default)]
struct Lists<'a> {
    rebuilds: BTreeMap<&'a str, &'a Entry>,
    compactions: BTreeMap<&'a str, &'a Entry>,
    agents: BTreeMap<&'a str, &'a Entry>,
}

impl<'a> Lists<'a> {
    fn add(&mut self, day: &'a DayUse) {
        latest(&mut self.rebuilds, &day.rebuilds);
        latest(&mut self.compactions, &day.compactions);
        latest(&mut self.agents, &day.agents);
    }
}

/// The lists of all sessions.
#[derive(Default)]
struct Measured {
    rebuilds: Vec<RebuildRow>,
    compactions: Vec<CompactionRow>,
    agents: Vec<AgentRow>,
}

impl Measured {
    fn add(&mut self, session: &str, lists: Lists) {
        for entry in lists.rebuilds.values() {
            if let Extra::Rebuild { cause, owner } = &entry.extra {
                self.rebuilds.push(RebuildRow {
                    session: session.to_owned(),
                    at: entry.began_at,
                    tokens: entry.tokens,
                    cause: cause.clone(),
                    owner: owner.clone(),
                });
            }
        }
        for entry in lists.compactions.values() {
            if let Extra::Compaction {
                before,
                after,
                trigger,
            } = &entry.extra
            {
                self.compactions.push(CompactionRow {
                    session: session.to_owned(),
                    at: entry.began_at,
                    before: *before,
                    after: *after,
                    trigger: trigger.clone(),
                });
            }
        }
        for entry in lists.agents.values() {
            if let Extra::Agent {
                agent_type,
                own_total,
                returned,
                model,
            } = &entry.extra
            {
                self.agents.push(AgentRow {
                    session: session.to_owned(),
                    at: entry.began_at,
                    agent_type: agent_type.clone(),
                    model: model.clone(),
                    total: *own_total,
                    returned: *returned,
                });
            }
        }
    }

    /// The measurements of the view whose days `all` adds up; `cut` names the lists of a day
    /// that lost entries.
    fn measures(
        mut self,
        all: &Sum,
        peak: Option<PeakRow>,
        cut: &[EntryKind],
        kind: SubjectKind,
    ) -> Measures {
        let mut causes: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
        for row in &self.rebuilds {
            let sum = causes.entry(&row.cause).or_default();
            sum.0 += 1;
            sum.1 += row.tokens;
        }
        let mut rebuild_causes: Vec<CauseRow> = causes
            .into_iter()
            .map(|(cause, (count, tokens))| CauseRow {
                cause: cause.to_owned(),
                count,
                tokens,
            })
            .collect();
        rebuild_causes.sort_by_key(|c| Reverse(c.tokens));
        self.rebuilds.sort_by_key(|r| (Reverse(r.tokens), r.at));
        self.compactions.sort_by_key(|c| Reverse(c.at));
        self.agents.sort_by_key(|a| (Reverse(a.total), a.at));
        let more_rebuilds = capped(&mut self.rebuilds, cut.contains(&EntryKind::Rebuild));
        let more_compactions = capped(&mut self.compactions, cut.contains(&EntryKind::Compaction));
        let more_agents = capped(&mut self.agents, cut.contains(&EntryKind::Agent));

        let mut startup: Vec<StartupRow> = all
            .startup
            .iter()
            .filter(|(_, (tokens, _))| *tokens > 0)
            .map(|(owner, (tokens, uses))| StartupRow {
                source: source_name(owner.source).to_owned(),
                part: kind_name(owner.part).to_owned(),
                thing: thing_name(owner.thing).to_owned(),
                name: owner.name.clone(),
                tokens: *tokens,
                // Only of what can be seen to be used (FR-016): never of instructions.
                // Nor of the names folded into *other*, which may hold used ones.
                not_used: *uses == 0
                    && owner.name != OTHER
                    && matches!(
                        owner.thing,
                        Thing::Tool | Thing::Server | Thing::Skill | Thing::Agent
                    ),
            })
            .collect();
        startup.sort_by_key(|r| Reverse(r.tokens));

        let mut failed: Vec<FailedRow> = all
            .tools
            .iter()
            .filter(|(_, t)| t.failed > 0)
            .map(|(tool, t)| FailedRow {
                tool: tool.clone(),
                failed: t.failed,
                tokens: t.failed_tokens,
            })
            .collect();
        failed.sort_by_key(|r| Reverse(r.tokens));

        let ci_rounds = match kind {
            SubjectKind::Coordinator => Vec::new(),
            _ => all
                .parts
                .iter()
                .filter_map(|(part, models)| {
                    let Part::CiFixes(round) = *part else {
                        return None;
                    };
                    let mut sum = Kinds::default();
                    models.values().for_each(|k| plus(&mut sum, k));
                    Some(CiRoundRow {
                        round,
                        figures: figures(&sum, 0),
                    })
                })
                .collect(),
        };
        Measures {
            startup,
            peak,
            rebuilds: self.rebuilds,
            rebuild_causes,
            causes_at_least: cut.contains(&EntryKind::Rebuild),
            compactions: self.compactions,
            agents: self.agents,
            failed,
            ci_rounds,
            more_rebuilds,
            more_compactions,
            more_agents,
        }
    }
}

/// Keeps the [`LISTED`] first of `rows`; whether there are others.
fn capped<T>(rows: &mut Vec<T>, cut: bool) -> bool {
    let more = cut || rows.len() > LISTED;
    rows.truncate(LISTED);
    more
}

/// The days of one or more sessions added up.
#[derive(Default)]
struct Sum {
    total: Kinds,
    excess: Kinds,
    subagents: Kinds,
    parts: BTreeMap<Part, BTreeMap<(String, Option<String>), Kinds>>,
    turns: BTreeMap<Part, u64>,
    sources: BTreeMap<Owner, Kinds>,
    /// What each part was at the start of a context, and how often it was used.
    startup: BTreeMap<Owner, (u64, u64)>,
    tools: BTreeMap<String, ToolUse>,
}

pub(super) fn plus(sum: &mut Kinds, k: &Kinds) {
    sum.input += k.input;
    sum.write_5m += k.write_5m;
    sum.write_1h += k.write_1h;
    sum.read += k.read;
    sum.output += k.output;
}

/// Thousandths to whole tokens, half up.
pub(super) fn whole(thousandths: u64) -> u64 {
    (thousandths + 500) / 1_000
}

fn figures(k: &Kinds, split_estimated: u64) -> Figures {
    Figures {
        input: k.input,
        written: k.write_5m + k.write_1h,
        read: k.read,
        output: k.output,
        total: k.total(),
        weighted: whole(k.weighted()),
        split_estimated,
    }
}

impl Sum {
    /// Adds what a row needs of `other`: its total and its parts.
    fn merge(&mut self, other: Sum) {
        plus(&mut self.total, &other.total);
        for (part, models) in other.parts {
            let row = self.parts.entry(part).or_default();
            for (model, kinds) in models {
                plus(row.entry(model).or_default(), &kinds);
            }
        }
    }

    fn add(&mut self, day: &DayUse) {
        for (cell, used) in &day.parts {
            plus(&mut self.total, &used.kinds);
            let model = (cell.model.clone(), cell.effort.clone());
            let row = self.parts.entry(cell.part).or_default();
            plus(row.entry(model).or_default(), &used.kinds);
        }
        for (part, turns) in &day.turns {
            *self.turns.entry(*part).or_default() += turns;
        }
        plus(&mut self.excess, &day.excess);
        plus(&mut self.subagents, &day.subagents);
        for (owner, used) in &day.sources {
            // A part that was only used has no tokens of its own.
            if used.kinds != Kinds::default() {
                plus(self.sources.entry(owner.clone()).or_default(), &used.kinds);
            }
            let start = self.startup.entry(owner.clone()).or_default();
            start.0 += used.startup;
            start.1 += used.uses;
        }
        for (name, t) in &day.tools {
            let sum = self.tools.entry(name.clone()).or_default();
            sum.calls += t.calls;
            sum.failed += t.failed;
            sum.added += t.added;
            sum.carried += t.carried;
            sum.failed_tokens += t.failed_tokens;
        }
    }

    fn part_rows(&self) -> Vec<PartRow> {
        let mut rows: Vec<PartRow> = self
            .parts
            .iter()
            .map(|(part, models)| {
                let mut sum = Kinds::default();
                models.values().for_each(|k| plus(&mut sum, k));
                let mut models: Vec<ModelRow> = models
                    .iter()
                    .map(|((model, effort), k)| ModelRow {
                        model: model.clone(),
                        effort: effort.clone(),
                        figures: figures(k, 0),
                    })
                    .collect();
                models.sort_by_key(|m| Reverse(m.figures.total));
                let (name, round) = part_name(*part);
                PartRow {
                    part: name.to_owned(),
                    round,
                    turns: self.turns.get(part).copied().unwrap_or_default(),
                    figures: figures(&sum, 0),
                    models,
                }
            })
            .collect();
        rows.sort_by_key(|r| Reverse(r.figures.total));
        rows
    }

    fn source_rows(&self) -> Vec<SourceRow> {
        let mut by_source: BTreeMap<Source, (Kinds, Vec<SourceItem>)> = BTreeMap::new();
        for (owner, kinds) in &self.sources {
            let row = by_source.entry(owner.source).or_default();
            plus(&mut row.0, kinds);
            row.1.push(SourceItem {
                part: kind_name(owner.part).to_owned(),
                thing: thing_name(owner.thing).to_owned(),
                name: owner.name.clone(),
                figures: figures(kinds, 0),
                estimated: true,
            });
        }
        let mut rows: Vec<SourceRow> = by_source
            .into_iter()
            .map(|(source, (kinds, mut items))| {
                items.sort_by_key(|i| Reverse(i.figures.total));
                SourceRow {
                    source: source_name(source).to_owned(),
                    figures: figures(&kinds, 0),
                    items,
                }
            })
            .collect();
        rows.sort_by_key(|r| Reverse(r.figures.total));
        rows
    }

    fn tool_rows(&self) -> Vec<ToolRow> {
        let mut rows: Vec<ToolRow> = self
            .tools
            .iter()
            .map(|(tool, t)| ToolRow {
                tool: tool.clone(),
                calls: t.calls,
                failed: t.failed,
                added: t.added,
                carried: t.carried,
                sum: t.added + t.carried,
            })
            .collect();
        rows.sort_by_key(|r| Reverse(r.sum));
        rows
    }
}

/// An entry replaces that of its id from another day when its `requests` is not smaller.
fn latest<'a>(by_id: &mut BTreeMap<&'a str, &'a Entry>, entries: &'a [Entry]) {
    for entry in entries {
        let held = by_id.entry(&entry.id).or_insert(entry);
        if entry.requests >= held.requests {
            *held = entry;
        }
    }
}

fn entry_row(session: &str, entry: &Entry) -> EntryRow {
    let (tool, reads) = match &entry.extra {
        Extra::Output { tool } => (tool.clone(), 0),
        Extra::Read { reads } => ("Read".to_owned(), *reads as u32),
        _ => (String::new(), 0),
    };
    EntryRow {
        session: session.to_owned(),
        tool,
        label: entry.label.clone(),
        at: entry.began_at,
        tokens: entry.tokens,
        requests: entry.requests,
        carried: entry.carried,
        weighted: whole(entry.weighted),
        reads,
    }
}

/// The largest rows, and whether there are others.
fn largest(mut rows: Vec<EntryRow>, cut: bool) -> (Vec<EntryRow>, bool) {
    rows.sort_by_key(|r| (Reverse(r.tokens), Reverse(r.weighted)));
    let more = cut || rows.len() > LISTED;
    rows.truncate(LISTED);
    (rows, more)
}

fn part_name(part: Part) -> (&'static str, Option<u32>) {
    let name = match part {
        Part::Plan => "plan",
        Part::Implementation => "implementation",
        Part::Ci => "ci",
        Part::CiFixes(round) => return ("ci_fixes", Some(round)),
        Part::ReviewChanges => "review_changes",
        Part::ConflictFixes => "conflict_fixes",
        Part::ReviewAndShip => "review_and_ship",
        Part::Other => "other",
        Part::User => "user",
        Part::WorkerQuestions => "worker_questions",
        Part::WorkerReports => "worker_reports",
        Part::ReturnedWork => "returned_work",
        Part::OtherEvents => "other_events",
        Part::Start => "start",
        Part::Unknown => "unknown",
        Part::None => "none",
    };
    (name, None)
}

fn source_name(source: Source) -> &'static str {
    match source {
        Source::Micold => "micold",
        Source::Harness => "harness",
        Source::ClaudeCode => "claude_code",
        Source::Conversation => "conversation",
    }
}

fn kind_name(kind: PartKind) -> &'static str {
    match kind {
        PartKind::RolePrompt => "role_prompt",
        PartKind::Tool => "tool",
        PartKind::FlowInstructions => "flow_instructions",
        PartKind::FlowStep => "flow_step",
        PartKind::RuntimeMessages => "runtime_messages",
        PartKind::Instructions => "instructions",
        PartKind::PromptExtension => "prompt_extension",
        PartKind::AddedInstructions => "added_instructions",
        PartKind::Skill => "skill",
        PartKind::Agent => "agent",
        PartKind::Hook => "hook",
        PartKind::McpServer => "mcp_server",
        PartKind::OwnInstructions => "own_instructions",
        PartKind::UserConfiguration => "user_configuration",
        PartKind::NotExplained => "not_explained",
        PartKind::Messages => "messages",
        PartKind::Answers => "answers",
        PartKind::ToolOutputs => "tool_outputs",
    }
}

pub(super) fn thing_name(thing: Thing) -> &'static str {
    match thing {
        Thing::Tool => "tool",
        Thing::Server => "server",
        Thing::Skill => "skill",
        Thing::Agent => "agent",
        Thing::Hook => "hook",
        Thing::File => "file",
        Thing::Command => "command",
        Thing::Step => "step",
        Thing::Other => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::client_api::token_use::{Figures, SubjectKind};
    use crate::sessions::token_use::day::{Cell, CellUse, SourceUse};
    use crate::sessions::token_use::{
        Entry, EntryKind, Extra, Kinds, Owner, Part, PartKind, Source, Thing, ToolUse,
    };

    fn kinds(input: u64, w5: u64, read: u64, output: u64) -> Kinds {
        Kinds {
            input,
            write_5m: w5,
            write_1h: 0,
            read,
            output,
        }
    }

    fn cell(part: Part, model: &str, effort: Option<&str>) -> Cell {
        Cell {
            part,
            model: model.into(),
            effort: effort.map(Into::into),
        }
    }

    fn requests(kinds: Kinds) -> CellUse {
        CellUse { kinds, requests: 1 }
    }

    fn owner(source: Source, part: PartKind, thing: Thing, name: &str) -> Owner {
        Owner::new(source, part, thing, name)
    }

    fn source(kinds: Kinds) -> SourceUse {
        SourceUse {
            kinds,
            ..SourceUse::default()
        }
    }

    fn entry(id: &str, label: &str, tool: &str, tokens: u64) -> Entry {
        Entry {
            id: id.into(),
            request_id: "r".into(),
            began_at: 5,
            label: label.into(),
            context: 0,
            tokens,
            requests: 2,
            carried: tokens * 2,
            weighted: tokens * 1_000 + 500,
            extra: Extra::Output { tool: tool.into() },
        }
    }

    fn session(id: &str, first_at: i64, day: DayUse) -> SessionUse {
        SessionUse {
            id: id.into(),
            first_at,
            days: vec![(DAY, day)],
            ..SessionUse::default()
        }
    }

    fn subject(sessions: Vec<SessionUse>) -> SubjectUse {
        SubjectUse {
            subject: Subject {
                kind: SubjectKind::Task,
                id: "t1".into(),
            },
            name: Some("one".into()),
            removed: false,
            nothing_if_empty: Nothing::NotYet,
            period: Period::All,
            today: DAY,
            sessions,
            tasks: BTreeMap::new(),
            beside: Vec::new(),
            coordinators: Vec::new(),
            marks: Marks::new(),
            ended: BTreeMap::new(),
        }
    }

    /// Today in the tests.
    const DAY: i64 = 20_000;

    /// A day with a plan request and a CI fix of a subagent.
    fn day() -> DayUse {
        let mut day = DayUse::default();
        let (plan, fix) = (kinds(10, 100, 0, 5), kinds(1, 0, 200, 2));
        day.parts
            .insert(cell(Part::Plan, "m1", Some("high")), requests(plan));
        day.parts
            .insert(cell(Part::CiFixes(2), "m2", None), requests(fix));
        day.turns.insert(Part::Plan, 1);
        day.subagents = fix;
        day.sources.insert(
            owner(Source::Micold, PartKind::RolePrompt, Thing::Other, ""),
            source(plan),
        );
        day.sources.insert(
            owner(
                Source::Conversation,
                PartKind::ToolOutputs,
                Thing::Tool,
                "Read",
            ),
            source(fix),
        );
        day
    }

    fn total(figures: &Figures) -> u64 {
        figures.total
    }

    #[test]
    fn the_total_is_the_sum_of_the_cells_and_parts_and_sources_add_up_to_it() {
        let view = view(subject(vec![session("s1", 9, day())]));
        assert_eq!(total(&view.total), 318);
        assert_eq!(
            (view.total.input, view.total.written, view.total.read),
            (11, 100, 200)
        );
        assert_eq!(view.total.output, 7);
        assert_eq!(view.parts.iter().map(|p| p.figures.total).sum::<u64>(), 318);
        assert_eq!(
            view.sources.iter().map(|s| s.figures.total).sum::<u64>(),
            318
        );
        assert_eq!(total(&view.subagents), 203);
        assert_eq!(view.nothing, None);
    }

    #[test]
    fn a_part_has_its_round_turns_and_models_and_comes_sorted_by_total() {
        let view = view(subject(vec![session("s1", 9, day())]));
        let parts: Vec<_> = view
            .parts
            .iter()
            .map(|p| (p.part.as_str(), p.round, p.turns, p.figures.total))
            .collect();
        assert_eq!(
            parts,
            [("ci_fixes", Some(2), 0, 203), ("plan", None, 1, 115)]
        );
        let model = &view.parts[1].models[0];
        assert_eq!(
            (model.model.as_str(), model.effort.as_deref()),
            ("m1", Some("high"))
        );
    }

    #[test]
    fn each_source_has_its_items_marked_estimated() {
        let view = view(subject(vec![session("s1", 9, day())]));
        let names: Vec<_> = view.sources.iter().map(|s| s.source.as_str()).collect();
        assert_eq!(names, ["conversation", "micold"]);
        let item = &view.sources[0].items[0];
        assert_eq!(
            (item.part.as_str(), item.thing.as_str(), item.name.as_str()),
            ("tool_outputs", "tool", "Read")
        );
        assert!(item.estimated);
        assert_eq!(view.sources[1].items[0].part, "role_prompt");
    }

    #[test]
    fn weighted_is_summed_in_thousandths_and_rounded_once() {
        let one = |id: &str| {
            let mut day = DayUse::default();
            // 3 tokens read weigh 0.3 tokens.
            day.parts
                .insert(cell(Part::Plan, id, None), requests(kinds(0, 0, 3, 0)));
            session(id, 1, day)
        };
        let view = view(subject(vec![one("a"), one("b")]));
        assert_eq!(view.total.weighted, 1, "0.6 rounds to 1, not 0 + 0");
    }

    #[test]
    fn micold_tool_outputs_are_named_beside_micold_and_not_in_it() {
        let mut d = day();
        d.sources.insert(
            owner(
                Source::Conversation,
                PartKind::ToolOutputs,
                Thing::Tool,
                "mcp__micold__read_inbox",
            ),
            source(kinds(7, 0, 0, 0)),
        );
        let view = view(subject(vec![session("s1", 9, d)]));
        assert_eq!(view.micold_tool_outputs, 7);
    }

    #[test]
    fn the_tools_and_entries_of_all_sessions_are_merged_and_sorted() {
        let mut a = day();
        a.tools.insert(
            "Read".into(),
            ToolUse {
                calls: 1,
                added: 10,
                carried: 20,
                ..ToolUse::default()
            },
        );
        a.outputs.push(entry("t1", "a.rs", "Read", 10));
        let mut b = DayUse::default();
        b.tools.insert(
            "Read".into(),
            ToolUse {
                calls: 2,
                failed: 1,
                added: 5,
                ..ToolUse::default()
            },
        );
        b.tools.insert(
            "Bash".into(),
            ToolUse {
                calls: 1,
                added: 100,
                ..ToolUse::default()
            },
        );
        b.outputs.push(entry("t2", "git log", "Bash", 50));
        let mut read = entry("t3", "a.rs", "Read", 3);
        read.extra = Extra::Read { reads: 3 };
        b.reads.push(read);
        let view = view(subject(vec![session("s1", 9, a), session("s2", 20, b)]));
        let tools: Vec<_> = view
            .tools
            .iter()
            .map(|t| (t.tool.as_str(), t.calls, t.failed, t.sum))
            .collect();
        assert_eq!(tools, [("Bash", 1, 0, 100), ("Read", 3, 1, 35)]);
        let largest = &view.outputs[0];
        assert_eq!(
            (
                largest.session.as_str(),
                largest.tool.as_str(),
                largest.label.as_str()
            ),
            ("s2", "Bash", "git log")
        );
        assert_eq!(largest.weighted, 51, "50,500 thousandths round half up");
        assert_eq!(view.outputs.len(), 2);
        assert_eq!(
            (view.reads[0].tool.as_str(), view.reads[0].reads),
            ("Read", 3)
        );
        assert!(!view.more_outputs);
    }

    #[test]
    fn twenty_outputs_are_shown_and_more_says_so() {
        let mut d = day();
        for n in 0..21 {
            d.outputs.push(entry(&format!("t{n}"), "x", "Read", n));
        }
        let many = view(subject(vec![session("s1", 9, d)]));
        assert_eq!((many.outputs.len(), many.more_outputs), (20, true));
        let mut cut = day();
        cut.cut.push(EntryKind::Read);
        assert!(view(subject(vec![session("s1", 9, cut)])).more_reads);
    }

    #[test]
    fn a_task_has_a_row_for_each_session_newest_first_that_add_up() {
        let view = view(subject(vec![
            session("s1", 9, day()),
            session("s2", 20, day()),
        ]));
        let ids: Vec<_> = view
            .rows
            .iter()
            .map(|r| (r.id.as_str(), r.started))
            .collect();
        assert_eq!(ids, [("s2", 20), ("s1", 9)]);
        assert_eq!(view.rows.iter().map(|r| r.figures.total).sum::<u64>(), 636);
        assert_eq!(view.rows[0].parts.len(), 2);
        assert_eq!(view.rows_left, 0);
    }

    #[test]
    fn a_session_has_no_rows() {
        let mut of = subject(vec![session("s1", 9, day())]);
        of.subject.kind = SubjectKind::Session;
        assert_eq!(view(of).rows, []);
    }

    #[test]
    fn over_500_sessions_are_counted_as_left() {
        let sessions = (0..501)
            .map(|n| session(&format!("s{n}"), n, DayUse::default()))
            .collect::<Vec<_>>();
        let mut sessions = sessions;
        for s in &mut sessions {
            s.days = vec![(DAY, day())];
        }
        let view = view(subject(sessions));
        assert_eq!((view.rows.len(), view.rows_left), (500, 1));
    }

    #[test]
    fn what_is_missing_and_that_figures_are_lower_bounds_is_said() {
        let mut lost = session("s1", 9, day());
        lost.incomplete = Some(("lost".into(), Some(8)));
        lost.at_least = true;
        let view = view(subject(vec![lost]));
        assert!(view.at_least);
        let note = &view.incomplete[0];
        assert_eq!(
            (note.session.as_str(), note.reason.as_str(), note.at),
            ("s1", "lost", Some(8))
        );
    }

    #[test]
    fn without_a_request_it_says_why_there_is_nothing() {
        let view = view(subject(vec![session("s1", 9, DayUse::default())]));
        assert_eq!(view.nothing, Some(Nothing::NotYet));
        assert_eq!(view.total, Figures::default());
        assert_eq!(view.rows, []);
    }

    /// A worker lost in its first turn: the page says so, not that nothing was recorded yet.
    #[test]
    fn a_lost_session_without_a_request_is_said_to_be_lost() {
        let mut lost = session("s1", 9, DayUse::default());
        lost.incomplete = Some(("lost".into(), Some(9)));
        let view = view(subject(vec![lost]));
        assert_eq!(view.nothing, None);
        assert_eq!(view.incomplete.len(), 1);
    }

    #[test]
    fn a_folded_name_shows_as_other() {
        let mut d = day();
        d.sources.insert(
            owner(Source::Harness, PartKind::Instructions, Thing::File, OTHER),
            source(kinds(1, 0, 0, 0)),
        );
        let view = view(subject(vec![session("s1", 9, d)]));
        assert!(view
            .sources
            .iter()
            .any(|s| s.items.iter().any(|i| i.name == OTHER)));
    }

    #[test]
    fn excess_is_marked_as_an_estimated_split() {
        let mut d = day();
        d.excess = kinds(4, 0, 0, 0);
        let view = view(subject(vec![session("s1", 9, d)]));
        assert_eq!(view.total.split_estimated, 4);
    }

    /// A plan day of `input` tokens, a turn, a tool call, a read context and an output.
    fn used_day(input: u64) -> DayUse {
        let mut day = DayUse::default();
        day.parts.insert(
            cell(Part::Plan, "m1", None),
            requests(kinds(input, 0, 0, 0)),
        );
        day.turns.insert(Part::Plan, 1);
        day.sources.insert(
            owner(Source::Micold, PartKind::RolePrompt, Thing::Other, ""),
            source(kinds(input, 0, 0, 0)),
        );
        day.tools.insert(
            "Read".into(),
            ToolUse {
                calls: 1,
                added: input,
                ..ToolUse::default()
            },
        );
        day.outputs
            .push(entry(&format!("o{input}"), "x", "Read", input));
        day.peak = (input, input as i64);
        day
    }

    fn of_task(id: &str, task: Option<&str>, days: Vec<(i64, DayUse)>) -> SessionUse {
        SessionUse {
            id: id.into(),
            first_at: 1,
            last_at: 2,
            task: task.map(Into::into),
            days,
            ..SessionUse::default()
        }
    }

    fn kind_of(kind: SubjectKind, period: Period, sessions: Vec<SessionUse>) -> SubjectUse {
        let mut of = subject(sessions);
        of.subject.kind = kind;
        of.period = period;
        of
    }

    #[test]
    fn a_period_is_today_and_the_days_before_it_in_whole_utc_days() {
        for (period, first) in [
            (Period::D7, DAY - 6),
            (Period::D30, DAY - 29),
            (Period::D90, DAY - 89),
        ] {
            let days = vec![(first - 1, used_day(1)), (first, used_day(10))];
            let view = view(kind_of(
                SubjectKind::Project,
                period,
                vec![of_task("s1", None, days)],
            ));
            assert_eq!(view.total.total, 10, "{period:?}");
        }
    }

    #[test]
    fn every_section_is_of_the_period() {
        let days = vec![(DAY - 7, used_day(100)), (DAY, used_day(10))];
        let view = view(kind_of(
            SubjectKind::Coordinator,
            Period::D7,
            vec![of_task("s1", None, days)],
        ));
        assert_eq!(view.total.total, 10);
        assert_eq!(view.parts[0].figures.total, 10);
        assert_eq!(view.parts[0].turns, 1, "turns by the day they started");
        assert_eq!(view.sources[0].figures.total, 10);
        assert_eq!(view.tools[0].calls, 1);
        assert_eq!(view.outputs.len(), 1);
        assert_eq!(view.outputs[0].tokens, 10);
        assert_eq!(view.rows[0].figures.total, 10);
        assert_eq!(view.measures.peak, Some(PeakRow { tokens: 10, at: 10 }));
    }

    #[test]
    fn a_task_and_a_session_show_all_there_is() {
        for kind in [SubjectKind::Task, SubjectKind::Session] {
            let days = vec![(DAY - 400, used_day(100)), (DAY, used_day(10))];
            let view = view(kind_of(kind, Period::D7, vec![of_task("s1", None, days)]));
            assert_eq!(view.total.total, 110);
        }
    }

    #[test]
    fn the_peak_is_the_largest_of_all_days_and_not_their_sum() {
        let days = vec![(DAY - 1, used_day(70)), (DAY, used_day(30))];
        let view = view(subject(vec![of_task("s1", None, days)]));
        assert_eq!(view.measures.peak, Some(PeakRow { tokens: 70, at: 70 }));
    }

    #[test]
    fn a_period_without_requests_says_so() {
        let days = vec![(DAY - 40, used_day(100))];
        let view = view(kind_of(
            SubjectKind::Project,
            Period::D30,
            vec![of_task("s1", Some("t"), days)],
        ));
        assert_eq!(view.nothing, Some(Nothing::NoneInPeriod));
        assert_eq!(view.rows, []);
        assert_eq!(view.parts, []);
    }

    #[test]
    fn a_project_has_a_row_for_each_task_and_each_session_without_one() {
        let sessions = vec![
            of_task("s1", Some("t1"), vec![(DAY, used_day(1))]),
            of_task("s2", Some("t1"), vec![(DAY, used_day(2))]),
            of_task("s3", None, vec![(DAY, used_day(4))]),
        ];
        let mut of = kind_of(SubjectKind::Project, Period::All, sessions);
        of.tasks.insert("t1".into(), "one".into());
        let view = view(of);
        let rows: Vec<_> = view
            .rows
            .iter()
            .map(|r| (r.kind, r.id.as_str(), r.name.as_deref(), r.figures.total))
            .collect();
        assert!(
            rows.contains(&(SubjectKind::Task, "t1", Some("one"), 3)),
            "{rows:?}"
        );
        assert!(
            rows.contains(&(SubjectKind::Session, "s3", None, 4)),
            "{rows:?}"
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(
            view.rows.iter().map(|r| r.figures.total).sum::<u64>(),
            view.total.total
        );
        let row = view.rows.iter().find(|r| r.id == "t1").unwrap();
        assert_eq!(row.parts.len(), 1);
        assert_eq!(row.parts[0].figures.total, 3);
    }

    #[test]
    fn a_coordinator_has_its_sessions_and_the_tasks_it_handed_out() {
        let mut of = kind_of(
            SubjectKind::Coordinator,
            Period::All,
            vec![of_task("c1", None, vec![(DAY, used_day(5))])],
        );
        of.beside = vec![of_task("s1", Some("t1"), vec![(DAY, used_day(40))])];
        let view = view(of);
        assert_eq!(view.total.total, 5);
        assert_eq!(view.beside.map(|b| b.total), Some(40));
        let rows: Vec<_> = view
            .rows
            .iter()
            .map(|r| (r.kind, r.id.as_str(), r.figures.total))
            .collect();
        assert!(rows.contains(&(SubjectKind::Session, "c1", 5)), "{rows:?}");
        assert!(rows.contains(&(SubjectKind::Task, "t1", 40)), "{rows:?}");
    }

    #[test]
    fn a_project_has_its_coordinators_beside_it_in_the_period() {
        let link = CoordinatorLink {
            id: "c".into(),
            name: None,
        };
        let mut of = kind_of(
            SubjectKind::Project,
            Period::D7,
            vec![of_task("s1", Some("t"), vec![(DAY, used_day(5))])],
        );
        of.beside = vec![of_task(
            "c1",
            None,
            vec![(DAY - 7, used_day(100)), (DAY, used_day(40))],
        )];
        of.coordinators = vec![link.clone()];
        let view = view(of);
        assert_eq!(view.total.total, 5);
        assert_eq!(view.beside.map(|b| b.total), Some(40));
        assert_eq!(view.coordinators, [link]);
        assert_eq!(view.rows.len(), 1, "a coordinator is no row of a project");
    }

    #[test]
    fn a_task_and_a_session_have_nothing_beside() {
        let view = view(subject(vec![session("s1", 9, day())]));
        assert_eq!(view.beside, None);
    }

    #[test]
    fn over_500_tasks_of_a_project_are_counted_as_left() {
        let sessions = (0..501)
            .map(|n| of_task(&format!("s{n}"), Some(&format!("t{n}")), vec![(DAY, day())]))
            .collect();
        let view = view(kind_of(SubjectKind::Project, Period::All, sessions));
        assert_eq!((view.rows.len(), view.rows_left), (500, 1));
    }

    fn listed(id: &str, at: i64, tokens: u64, extra: Extra) -> Entry {
        Entry {
            began_at: at,
            tokens,
            extra,
            ..entry(id, "", "Read", tokens)
        }
    }

    /// A day with a startup of a tool, a server, a skill, an agent and instructions; `used` of
    /// them were used.
    fn started_with(used: &[Thing]) -> DayUse {
        let mut day = DayUse::default();
        for (source, part, thing, name, startup) in [
            (
                Source::Micold,
                PartKind::Tool,
                Thing::Tool,
                "report_pr",
                500,
            ),
            (
                Source::Harness,
                PartKind::McpServer,
                Thing::Server,
                "docs",
                400,
            ),
            (Source::Harness, PartKind::Skill, Thing::Skill, "ui", 300),
            (Source::Harness, PartKind::Agent, Thing::Agent, "unit", 200),
            (
                Source::Harness,
                PartKind::Instructions,
                Thing::File,
                "rules.md",
                100,
            ),
            (
                Source::ClaudeCode,
                PartKind::UserConfiguration,
                Thing::Skill,
                "own",
                50,
            ),
        ] {
            day.sources.insert(
                owner(source, part, thing, name),
                SourceUse {
                    startup,
                    contexts: 1,
                    uses: u64::from(used.contains(&thing)),
                    ..SourceUse::default()
                },
            );
        }
        day
    }

    /// The names marked *not used*, in the order of the rows.
    fn not_used(view: &TokenUseView) -> Vec<&str> {
        view.measures
            .startup
            .iter()
            .filter(|s| s.not_used)
            .map(|s| s.name.as_str())
            .collect()
    }

    #[test]
    fn the_startup_is_split_by_named_part_and_the_unused_are_marked() {
        let view = view(subject(vec![session(
            "s1",
            9,
            started_with(&[Thing::Skill]),
        )]));
        let rows: Vec<_> = view
            .measures
            .startup
            .iter()
            .map(|s| (s.name.as_str(), s.source.as_str(), s.tokens))
            .collect();
        assert_eq!(
            rows,
            [
                ("report_pr", "micold", 500),
                ("docs", "harness", 400),
                ("ui", "harness", 300),
                ("unit", "harness", 200),
                ("rules.md", "harness", 100),
                ("own", "claude_code", 50),
            ]
        );
        // The skills were used; instructions are never marked; the user's own configuration is.
        assert_eq!(not_used(&view), ["report_pr", "docs", "unit"]);
    }

    #[test]
    fn a_part_that_any_session_used_is_not_marked() {
        let view = view(subject(vec![
            session("s1", 9, started_with(&[])),
            session("s2", 9, started_with(&[Thing::Tool, Thing::Server])),
        ]));
        assert_eq!(not_used(&view), ["ui", "unit", "own"]);
        assert_eq!(view.measures.startup[0].tokens, 1_000);
    }

    #[test]
    fn rebuilds_are_listed_and_summed_by_cause() {
        let mut day = day();
        for (id, at, tokens, cause, owner) in [
            ("a", 1, 40_000, "pause", "micold"),
            ("b", 2, 90_000, "changed", "harness"),
            ("c", 3, 10_000, "pause", "harness"),
        ] {
            day.rebuilds.push(listed(
                id,
                at,
                tokens,
                Extra::Rebuild {
                    cause: cause.into(),
                    owner: owner.into(),
                },
            ));
        }
        let view = view(subject(vec![session("s1", 9, day)]));
        let row = |at, tokens, cause: &str, owner: &str| RebuildRow {
            session: "s1".into(),
            at,
            tokens,
            cause: cause.into(),
            owner: owner.into(),
        };
        assert_eq!(
            view.measures.rebuilds,
            [
                row(2, 90_000, "changed", "harness"),
                row(1, 40_000, "pause", "micold"),
                row(3, 10_000, "pause", "harness"),
            ]
        );
        let cause = |cause: &str, count, tokens| CauseRow {
            cause: cause.into(),
            count,
            tokens,
        };
        assert_eq!(
            view.measures.rebuild_causes,
            [cause("changed", 1, 90_000), cause("pause", 2, 50_000)]
        );
    }

    #[test]
    fn compactions_and_subagents_are_listed_with_their_sizes() {
        let mut day = day();
        day.compactions.push(listed(
            "c1",
            5,
            0,
            Extra::Compaction {
                before: 150_000,
                after: 30_000,
                trigger: "auto".into(),
            },
        ));
        day.agents.push(listed(
            "g1",
            6,
            0,
            Extra::Agent {
                agent_type: "reviewer".into(),
                own_total: 70_000,
                returned: 5_000,
                model: "m".into(),
            },
        ));
        let view = view(subject(vec![session("s1", 9, day)]));
        assert_eq!(
            view.measures.compactions,
            [CompactionRow {
                session: "s1".into(),
                at: 5,
                before: 150_000,
                after: 30_000,
                trigger: "auto".into(),
            }]
        );
        assert_eq!(
            view.measures.agents,
            [AgentRow {
                session: "s1".into(),
                at: 6,
                agent_type: "reviewer".into(),
                model: "m".into(),
                total: 70_000,
                returned: 5_000,
            }]
        );
        assert!(!view.measures.more_agents && !view.measures.more_compactions);
    }

    #[test]
    fn twenty_rebuilds_and_agents_are_listed_and_more_says_so() {
        let mut day = day();
        for n in 0..21 {
            day.rebuilds.push(listed(
                &format!("r{n}"),
                n,
                n as u64,
                Extra::Rebuild {
                    cause: "pause".into(),
                    owner: "harness".into(),
                },
            ));
        }
        day.cut.push(EntryKind::Agent);
        let view = view(subject(vec![session("s1", 9, day)]));
        assert_eq!(view.measures.rebuilds.len(), 20);
        assert!(view.measures.more_rebuilds && view.measures.more_agents);
        assert_eq!(view.measures.rebuild_causes[0].count, 21);
    }

    #[test]
    fn failed_calls_are_counted_by_tool_with_their_tokens() {
        let mut day = day();
        for (name, calls, failed, failed_tokens) in
            [("Bash", 5, 2, 300), ("Read", 3, 1, 900), ("Grep", 1, 0, 0)]
        {
            day.tools.insert(
                name.into(),
                ToolUse {
                    calls,
                    failed,
                    failed_tokens,
                    ..ToolUse::default()
                },
            );
        }
        let view = view(subject(vec![session("s1", 9, day)]));
        let row = |tool: &str, failed, tokens| FailedRow {
            tool: tool.into(),
            failed,
            tokens,
        };
        assert_eq!(
            view.measures.failed,
            [row("Read", 1, 900), row("Bash", 2, 300)]
        );
    }

    #[test]
    fn a_task_has_the_tokens_of_each_ci_fix_round() {
        let mut d = day();
        d.parts.insert(
            cell(Part::CiFixes(1), "m1", None),
            requests(kinds(7, 0, 0, 0)),
        );
        let view = view(subject(vec![session("s1", 9, d)]));
        let rounds: Vec<_> = view
            .measures
            .ci_rounds
            .iter()
            .map(|r| (r.round, r.figures.total))
            .collect();
        assert_eq!(rounds, [(1, 7), (2, 203)]);
        let _: Option<CiRoundRow> = view.measures.ci_rounds.first().cloned();
    }

    #[test]
    fn a_coordinator_has_the_same_measurements_and_no_ci_rounds() {
        let mut d = started_with(&[]);
        d.parts
            .insert(cell(Part::User, "m1", None), requests(kinds(1, 0, 0, 0)));
        d.rebuilds.push(listed(
            "r",
            1,
            50_000,
            Extra::Rebuild {
                cause: "pause".into(),
                owner: "micold".into(),
            },
        ));
        d.peak = (90_000, 4);
        let view = view(kind_of(
            SubjectKind::Coordinator,
            Period::All,
            vec![of_task("c1", None, vec![(DAY, d)])],
        ));
        assert_eq!(view.measures.startup.len(), 6);
        assert_eq!(view.measures.rebuilds.len(), 1);
        assert_eq!(
            view.measures.peak,
            Some(PeakRow {
                tokens: 90_000,
                at: 4
            })
        );
        assert_eq!(view.measures.ci_rounds, []);
    }

    #[test]
    fn a_session_lost_before_the_period_says_nothing_of_the_period() {
        let mut old = of_task("old", Some("t1"), vec![(DAY - 100, used_day(5))]);
        old.incomplete = Some(("lost".into(), Some((DAY - 100) * 86_400_000)));
        old.at_least = true;
        old.last_at = (DAY - 100) * 86_400_000;
        let new = of_task("new", Some("t2"), vec![(DAY, used_day(7))]);
        let sessions = vec![old, new];
        let month = view(kind_of(SubjectKind::Project, Period::D30, sessions.clone()));
        assert!(month.incomplete.is_empty() && !month.at_least);
        let all = view(kind_of(SubjectKind::Project, Period::All, sessions));
        assert_eq!(all.incomplete.len(), 1);
        assert!(all.at_least);
    }

    #[test]
    fn a_session_lost_in_the_period_without_a_day_is_said() {
        let mut lost = of_task("s", Some("t1"), Vec::new());
        lost.incomplete = Some(("lost".into(), Some(DAY * 86_400_000)));
        lost.last_at = DAY * 86_400_000;
        let view = view(kind_of(SubjectKind::Project, Period::D7, vec![lost]));
        assert_eq!(view.incomplete.len(), 1);
        assert_eq!(view.nothing, None);
    }

    #[test]
    fn what_stands_beside_is_shown_also_without_requests_of_its_own() {
        for kind in [SubjectKind::Coordinator, SubjectKind::Project] {
            let mut subject = kind_of(kind, Period::D30, Vec::new());
            subject.beside = vec![of_task("w", Some("t1"), vec![(DAY, used_day(7))])];
            let view = view(subject);
            assert_eq!(view.nothing, None, "{kind:?}");
            assert_eq!(view.beside.map(|f| f.total), Some(7));
        }
    }

    #[test]
    fn folded_names_are_never_said_to_be_unused() {
        let mut day = used_day(1);
        day.sources.insert(
            owner(Source::Harness, PartKind::McpServer, Thing::Server, OTHER),
            SourceUse {
                startup: 900,
                ..SourceUse::default()
            },
        );
        let mut two = session("s1", 9, day.clone());
        two.days.push((DAY - 1, day));
        let view = view(subject(vec![two]));
        assert_eq!(view.measures.startup[0].name, OTHER);
        assert!(!view.measures.startup[0].not_used);
    }

    #[test]
    fn causes_of_a_cut_list_of_rebuilds_are_at_least() {
        let mut day = day();
        day.rebuilds.push(listed(
            "r",
            1,
            10,
            Extra::Rebuild {
                cause: "pause".into(),
                owner: "harness".into(),
            },
        ));
        let whole = view(subject(vec![session("s1", 9, day.clone())]));
        assert!(!whole.measures.causes_at_least);
        day.cut.push(EntryKind::Rebuild);
        let cut = view(subject(vec![session("s1", 9, day)]));
        assert!(cut.measures.causes_at_least);
    }
}
