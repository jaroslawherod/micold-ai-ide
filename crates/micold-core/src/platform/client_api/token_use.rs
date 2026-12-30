//! The token use of a task, a session, a project or a coordinator as a client reads it (#3141,
//! specs/3141-token-usage-dashboard/contracts/client-api.md §1). Numbers are whole tokens.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Whose token use is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SubjectKind {
    /// A task of the board: all sessions that worked on it.
    Task,
    /// One session.
    Session,
    /// A project, by its registry identity: its tasks and its sessions without a task.
    Project,
    /// A coordinator: its own sessions, with the tasks it handed out beside them.
    Coordinator,
}

/// The thing whose token use this is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Subject {
    /// What it is.
    pub kind: SubjectKind,
    /// Its id.
    pub id: String,
}

/// The days that count. Ignored for a task and a session.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Period {
    /// Today and the 6 days before, UTC.
    D7,
    /// Today and the 29 days before.
    D30,
    /// Today and the 89 days before.
    D90,
    /// All there is.
    #[default]
    All,
}

/// What `mark_suggestion` sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MarkState {
    /// Done on this day, since 1970-01-01 UTC.
    Done(i64),
    /// Not useful.
    NotUseful,
    /// No mark: open again.
    Open,
}

/// Why there is nothing to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Nothing {
    /// No turn has been collected yet.
    NotYet,
    /// It worked before token use was recorded.
    BeforeRecording,
    /// Its AI CLI is one whose token use is not read.
    OtherCli,
    /// Its daemon is of a release that records none.
    OldDaemon,
    /// Nothing in the period.
    NoneInPeriod,
}

/// Tokens of requests, by kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Figures {
    /// Input tokens neither written to nor read from the cache.
    pub input: u64,
    /// Written to the cache.
    pub written: u64,
    /// Read from the cache.
    pub read: u64,
    /// Output tokens.
    pub output: u64,
    /// The sum of the four.
    pub total: u64,
    /// The price-weighted figure.
    pub weighted: u64,
    /// The part of `total` whose kinds and models are estimated.
    pub split_estimated: u64,
}

/// A session whose figures lack something.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IncompleteNote {
    /// The session.
    pub session: String,
    /// `unreadable`, `other_cli` or `lost`.
    pub reason: String,
    /// The last collected turn, in Unix milliseconds.
    pub at: Option<i64>,
}

/// The tokens of one model and effort.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ModelRow {
    /// The model's id.
    pub model: String,
    /// The effort, where it is known.
    pub effort: Option<String>,
    /// Its tokens.
    pub figures: Figures,
}

/// The tokens of one part of the work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PartRow {
    /// `plan`, `implementation`, `ci`, `ci_fixes`, `review_changes`, `conflict_fixes`,
    /// `review_and_ship` or `other` for a task.
    pub part: String,
    /// The round of `ci_fixes`, from 1.
    pub round: Option<u32>,
    /// Turns that started in it.
    pub turns: u64,
    /// Its tokens.
    pub figures: Figures,
    /// By model and effort.
    pub models: Vec<ModelRow>,
}

/// One named thing under a source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SourceItem {
    /// `role_prompt`, `tool`, `instructions`, ...
    pub part: String,
    /// What the name names: `tool`, `server`, `skill`, `file`, ...
    pub thing: String,
    /// Empty when there is one of its kind.
    pub name: String,
    /// Its tokens.
    pub figures: Figures,
    /// The figures are an estimate.
    pub estimated: bool,
}

/// The tokens one source put into the context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SourceRow {
    /// `micold`, `harness`, `claude_code` or `conversation`.
    pub source: String,
    /// The sum of its items.
    pub figures: Figures,
    /// By name, largest first.
    pub items: Vec<SourceItem>,
}

/// The outputs of one tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ToolRow {
    /// The tool's name.
    pub tool: String,
    /// Its calls.
    pub calls: u64,
    /// Those that failed.
    pub failed: u64,
    /// Tokens its outputs added.
    pub added: u64,
    /// Tokens later requests carried of them.
    pub carried: u64,
    /// `added` and `carried`.
    pub sum: u64,
}

/// One large output, or one file read again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EntryRow {
    /// The session.
    pub session: String,
    /// The tool.
    pub tool: String,
    /// What it was called on.
    pub label: String,
    /// When it began, in Unix milliseconds.
    pub at: i64,
    /// Its size.
    pub tokens: u64,
    /// Requests that carried it.
    pub requests: u64,
    /// Tokens they carried of it.
    pub carried: u64,
    /// Price-weighted.
    pub weighted: u64,
    /// How often the file was read, for `reads`.
    pub reads: u32,
}

/// The tokens of one part, in a row of the list of sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RowPart {
    /// As in [`PartRow`].
    pub part: String,
    /// As in [`PartRow`].
    pub round: Option<u32>,
    /// Its tokens.
    pub figures: Figures,
}

/// One task or session in a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UseRow {
    /// `task` or `session`: what `id` names and which page it opens.
    pub kind: SubjectKind,
    /// The task or session.
    pub id: String,
    /// Its name, where it is known.
    pub name: Option<String>,
    /// Its first request, in Unix milliseconds.
    pub started: i64,
    /// Its tokens.
    pub figures: Figures,
    /// By part.
    pub parts: Vec<RowPart>,
}

/// A coordinator a project's or a task's page leads to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CoordinatorLink {
    /// Its id.
    pub id: String,
    /// Its name; `None` once it was removed.
    pub name: Option<String>,
}

/// The largest context of the subject's sessions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PeakRow {
    /// Its tokens.
    pub tokens: u64,
    /// When, in Unix milliseconds.
    pub at: i64,
}

/// One named part of what a context started with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartupRow {
    /// As in [`SourceRow`].
    pub source: String,
    /// As in [`SourceItem`].
    pub part: String,
    /// As in [`SourceItem`].
    pub thing: String,
    /// As in [`SourceItem`].
    pub name: String,
    /// Its tokens at the start, of all contexts.
    pub tokens: u64,
    /// A tool, server, skill or agent that no session of the view used.
    pub not_used: bool,
}

/// A cache that was written again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RebuildRow {
    /// The session.
    pub session: String,
    /// When, in Unix milliseconds.
    pub at: i64,
    /// The tokens written again.
    pub tokens: u64,
    /// `compaction`, `changed`, `pause` or `unknown`.
    pub cause: String,
    /// `micold` or `harness`.
    pub owner: String,
}

/// The rebuilds of one cause among those listed and kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CauseRow {
    /// As in [`RebuildRow`].
    pub cause: String,
    /// How many.
    pub count: u64,
    /// Their tokens.
    pub tokens: u64,
}

/// A compaction of a context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CompactionRow {
    /// The session.
    pub session: String,
    /// When, in Unix milliseconds.
    pub at: i64,
    /// The context's tokens before it.
    pub before: u64,
    /// The context's tokens after it.
    pub after: u64,
    /// What started it.
    pub trigger: String,
}

/// A subagent's run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentRow {
    /// The session.
    pub session: String,
    /// When it began, in Unix milliseconds.
    pub at: i64,
    /// Its type.
    pub agent_type: String,
    /// Its model.
    pub model: String,
    /// The tokens of its own requests.
    pub total: u64,
    /// The size of what it returned.
    pub returned: u64,
}

/// The failed calls of one tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FailedRow {
    /// The tool.
    pub tool: String,
    /// Its failed calls.
    pub failed: u64,
    /// The tokens their outputs added and cost to carry.
    pub tokens: u64,
}

/// The tokens of one round of CI fixes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CiRoundRow {
    /// From 1.
    pub round: u32,
    /// Its tokens.
    pub figures: Figures,
}

/// What helps to see why a session is expensive.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Measures {
    /// The startup parts, largest first.
    pub startup: Vec<StartupRow>,
    /// The largest context; `None` without a request.
    pub peak: Option<PeakRow>,
    /// The 20 largest rebuilds.
    pub rebuilds: Vec<RebuildRow>,
    /// All kept rebuilds by cause, the largest first.
    pub rebuild_causes: Vec<CauseRow>,
    /// A day's list of rebuilds was cut: the figures of `rebuild_causes` are lower bounds.
    pub causes_at_least: bool,
    /// The 20 latest compactions.
    pub compactions: Vec<CompactionRow>,
    /// The 20 largest subagent runs.
    pub agents: Vec<AgentRow>,
    /// The tools with failed calls, the most tokens first.
    pub failed: Vec<FailedRow>,
    /// A task's or project's CI fix rounds.
    pub ci_rounds: Vec<CiRoundRow>,
    /// `rebuilds` is not all.
    pub more_rebuilds: bool,
    /// `compactions` is not all.
    pub more_compactions: bool,
    /// `agents` is not all.
    pub more_agents: bool,
}

/// A rule of the suggested changes (FR-021).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TokenRule {
    /// An oversized tool output.
    OversizedOutput,
    /// An unchanged file read again.
    ReadAgain,
    /// A startup part never used.
    NeverUsed,
    /// The cache rebuilt after a pause, or after a changed model or effort.
    CacheRebuilt,
    /// A subagent returned too much.
    SubagentReturn,
    /// Repeated CI fixes.
    CiFixes,
}

/// Whose change a suggestion is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionOwner {
    /// Micold's own tools, skills, agents and messages.
    Micold,
    /// The project's instructions and settings.
    Project,
    /// The coordinator's state area.
    Coordinator,
}

/// Where the largest case of a finding is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Evidence {
    /// The session.
    pub session: String,
    /// The task, for repeated CI fixes.
    pub task: Option<String>,
    /// What it was called on; the task's title for CI fixes; empty where no list keeps it.
    pub label: String,
    /// When it began, in Unix milliseconds, where a list keeps it.
    pub at: Option<i64>,
}

/// One suggested change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SuggestionRow {
    /// The rule it comes from.
    pub rule: TokenRule,
    /// The tool, file, part (`<thing>:<name>`), cause or agent type; `ci_fixes` for that rule.
    pub key: String,
    /// Who can make the change.
    pub owner: SuggestionOwner,
    /// How many cases.
    pub cases: u64,
    /// The tasks it was found in.
    pub tasks: u32,
    /// The sessions it was found in.
    pub sessions: u32,
    /// The tokens the change would have saved; 0 for a rebuild, which saves weighted only.
    pub tokens: u64,
    /// The same, price-weighted.
    pub weighted: u64,
    /// The largest case; `None` for a part never used.
    pub evidence: Option<Evidence>,
}

/// The medians of one side of a comparison, per task or per turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SideRow {
    /// The tasks or days.
    pub n: u32,
    /// The finding's expected saving, price-weighted.
    pub saving: u64,
    /// The total tokens.
    pub total: u64,
    /// The total, price-weighted.
    pub weighted: u64,
}

/// Before and after the day a suggestion was done. `before` and `after` are both there, or
/// neither while a side has fewer than 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Comparison {
    /// Before that day.
    pub before: Option<SideRow>,
    /// From that day on; a coordinator: after it.
    pub after: Option<SideRow>,
    /// How many tasks or days the first side lacks.
    pub missing_before: u32,
    /// The same of the second.
    pub missing_after: u32,
    /// Tasks or days whose record has the finding only within *other names*.
    pub left_out: u32,
}

/// A suggestion marked done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DoneRow {
    /// As in [`SuggestionRow`].
    pub rule: TokenRule,
    /// As in [`SuggestionRow`].
    pub key: String,
    /// The day it was done, since 1970-01-01 UTC.
    pub done_on: i64,
    /// It was found again in work that began after that day.
    pub still_occurs: bool,
    /// Before and after.
    pub compare: Comparison,
    /// What is found of it in the period.
    pub suggestion: Option<SuggestionRow>,
}

/// The token use of a task, a session, a project or a coordinator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TokenUseView {
    /// What it is of.
    pub subject: Subject,
    /// Its name.
    pub name: Option<String>,
    /// It is gone and only its record is left.
    pub removed: bool,
    /// Why there is nothing to show.
    pub nothing: Option<Nothing>,
    /// Sessions that lack something.
    pub incomplete: Vec<IncompleteNote>,
    /// A session's figures are lower bounds.
    pub at_least: bool,
    /// All requests.
    pub total: Figures,
    /// The part of `total` that subagents used.
    pub subagents: Figures,
    /// By part of the work, largest first.
    pub parts: Vec<PartRow>,
    /// By source, largest first.
    pub sources: Vec<SourceRow>,
    /// Micold's tools' outputs, counted as conversation and named beside Micold.
    pub micold_tool_outputs: u64,
    /// By tool, largest first.
    pub tools: Vec<ToolRow>,
    /// The 20 largest outputs.
    pub outputs: Vec<EntryRow>,
    /// The files read again, the 20 largest.
    pub reads: Vec<EntryRow>,
    /// `outputs` is not all.
    pub more_outputs: bool,
    /// `reads` is not all.
    pub more_reads: bool,
    /// The measurements.
    pub measures: Measures,
    /// The open suggestions, the largest weighted saving first. Savings can overlap.
    pub suggestions: Vec<SuggestionRow>,
    /// Those marked done.
    pub done: Vec<DoneRow>,
    /// Those marked not useful.
    pub not_useful: Vec<SuggestionRow>,
    /// A task's sessions; a project's tasks and sessions without one; a coordinator's sessions
    /// and the tasks it handed out. The 500 newest.
    pub rows: Vec<UseRow>,
    /// Rows that are not in `rows`.
    pub rows_left: u32,
    /// Not part of `total`: a project's coordinators', or the tasks a coordinator handed out.
    pub beside: Option<Figures>,
    /// The coordinators of a project, or the one that handed out a task.
    pub coordinators: Vec<CoordinatorLink>,
}
