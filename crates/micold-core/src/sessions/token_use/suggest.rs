//! The changes a view suggests (contracts/client-api.md §4, FR-021 to FR-023). Pure.
//!
//! The bounds on a size (an output over 8,000 tokens, a return over 4,000, a third read) are
//! applied where a record is made ([`super::outputs`]); here stand the bounds on counts, the 1%,
//! the owners and the marks.

use super::compare::compare;
use super::day::{DayUse, OTHER};
use super::kinds::Kinds;
use super::outputs::RETURN_SUFFIX;
use super::owner::{Owner, Part, PartKind, Rule, Source, Thing};
use super::view::{plus, thing_name, whole, SessionUse, SubjectUse, MICOLD_TOOL};
use crate::platform::client_api::token_use::{
    DoneRow, Evidence, SubjectKind, SuggestionOwner, SuggestionRow, TokenRule,
};
use std::collections::{BTreeMap, BTreeSet};

/// What someone said of a suggestion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    NotUseful,
    /// Done, on this day since 1970-01-01 UTC.
    Done(i64),
}

/// The marks of a project or coordinator, by rule and key.
pub type Marks = BTreeMap<(Rule, String), Mark>;

/// The three lists of a view.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Suggested {
    pub suggestions: Vec<SuggestionRow>,
    pub done: Vec<DoneRow>,
    pub not_useful: Vec<SuggestionRow>,
}

/// A part never used: what it needs of its average start and of the sessions or days that had it.
const NEVER_TOKENS: u64 = 1_000;
const NEVER_SEEN: usize = 5;
/// The rebuilds of one cause in one session, and the CI rounds of one task.
const REBUILDS: u64 = 2;
const ROUNDS: usize = 2;
const CI_KEY: &str = "ci_fixes";

type Key = (Rule, String);

/// What is found under one rule and key.
#[derive(Default)]
struct Finding<'a> {
    cases: u64,
    tokens: u64,
    /// Thousandths, as `micold`.
    weighted: u64,
    /// The part of `weighted` that is Micold's.
    micold: u64,
    tasks: BTreeSet<&'a str>,
    sessions: BTreeSet<&'a str>,
    /// The size and weighted saving of the largest case, and where it is.
    largest: Option<((u64, u64), Place<'a>)>,
}

#[derive(Clone, Copy)]
enum Place<'a> {
    /// An entry of a session's lists.
    Entry(&'a SessionUse, &'a str),
    Task(&'a SessionUse, &'a str),
}

impl<'a> Finding<'a> {
    fn add(&mut self, session: &'a SessionUse, micold: bool, tokens: u64, weighted: u64) {
        self.tokens += tokens;
        self.weighted += weighted;
        if micold {
            self.micold += weighted;
        }
        self.sessions.insert(&session.id);
        self.tasks.extend(session.task.as_deref());
    }

    fn case(&mut self, size: (u64, u64), place: Place<'a>) {
        if self.largest.is_none_or(|(held, _)| size > held) {
            self.largest = Some((size, place));
        }
    }
}

type Findings<'a> = BTreeMap<Key, Finding<'a>>;

/// The days of `session` from `first` on.
fn days(session: &SessionUse, first: i64) -> impl Iterator<Item = &(i64, DayUse)> {
    session.days.iter().filter(move |(on, _)| *on >= first)
}

/// Micold's own: its parts, and what its tools put out, which counts as the conversation's text.
fn micolds(owner: &Owner) -> bool {
    owner.source == Source::Micold
        || (owner.part == PartKind::ToolOutputs && owner.name.starts_with(MICOLD_TOOL))
}

/// A rebuild that something can be done about: after a pause or a change (FR-021).
fn avoidable(cause: &str) -> bool {
    matches!(cause, "pause" | "changed")
}

/// The savings the records hold.
fn recorded<'a>(subject: &'a SubjectUse, first: i64, found: &mut Findings<'a>) {
    for session in &subject.sessions {
        let mut rebuilds: BTreeMap<&str, u64> = BTreeMap::new();
        for (_, day) in days(session, first) {
            for (key, saving) in &day.savings {
                if key.rule == Rule::CacheRebuilt {
                    *rebuilds.entry(&key.key).or_default() += saving.cases;
                }
            }
        }
        for (_, day) in days(session, first) {
            for (key, saving) in &day.savings {
                let few = key.rule == Rule::CacheRebuilt
                    && (!avoidable(&key.key)
                        || rebuilds.get(key.key.as_str()).copied().unwrap_or_default() < REBUILDS);
                if few || key.key == OTHER {
                    continue;
                }
                let finding = found.entry((key.rule, key.key.clone())).or_default();
                finding.add(session, micolds(&key.owner), saving.tokens, saving.weighted);
                finding.cases += saving.cases;
                let size = (saving.largest, saving.weighted);
                finding.case(size, Place::Entry(session, &saving.id));
            }
        }
    }
}

/// A task's CI fixes in the days that count.
#[derive(Default)]
struct Fixes<'a> {
    rounds: BTreeSet<u32>,
    /// The first day of one of its sessions.
    began: Option<i64>,
    sessions: Vec<(&'a SessionUse, Kinds)>,
}

/// The tasks whose CI was fixed in two rounds or more.
fn repeated_fixes(subject: &SubjectUse, first: i64) -> BTreeMap<&str, Fixes<'_>> {
    let mut tasks: BTreeMap<&str, Fixes> = BTreeMap::new();
    if !matches!(
        subject.subject.kind,
        SubjectKind::Task | SubjectKind::Project
    ) {
        return tasks;
    }
    for session in &subject.sessions {
        let Some(task) = session.task.as_deref() else {
            continue;
        };
        let fixes = tasks.entry(task).or_default();
        let began = session.days.iter().map(|(on, _)| *on).min();
        fixes.began = fixes.began.into_iter().chain(began).min();
        let mut sum = Kinds::default();
        for (_, day) in days(session, first) {
            for (cell, used) in &day.parts {
                if let Part::CiFixes(round) = cell.part {
                    fixes.rounds.insert(round);
                    plus(&mut sum, &used.kinds);
                }
            }
        }
        if sum != Kinds::default() {
            fixes.sessions.push((session, sum));
        }
    }
    tasks.retain(|_, fixes| fixes.rounds.len() >= ROUNDS);
    tasks
}

fn ci_fixes<'a>(subject: &'a SubjectUse, first: i64, found: &mut Findings<'a>) {
    for (task, fixes) in repeated_fixes(subject, first) {
        let finding = found.entry((Rule::CiFixes, CI_KEY.to_owned())).or_default();
        finding.cases += 1;
        let mut size = (0, 0);
        for (session, kinds) in &fixes.sessions {
            finding.add(session, false, kinds.total(), kinds.weighted());
            size = (size.0 + kinds.total(), size.1 + kinds.weighted());
        }
        if let Some((session, _)) = fixes.sessions.first() {
            finding.case(size, Place::Task(session, task));
        }
    }
}

/// Whether *never used* can be said of it: a part that is seen to be used and can be removed.
pub(super) fn removable(owner: &Owner) -> bool {
    matches!(
        owner.thing,
        Thing::Tool | Thing::Server | Thing::Skill | Thing::Agent
    ) && !matches!(owner.part, PartKind::UserConfiguration)
        && owner.source != Source::Conversation
        && !owner.name.is_empty()
        && owner.name != OTHER
}

pub(super) fn part_key(owner: &Owner) -> String {
    format!("{}:{}", thing_name(owner.thing), owner.name)
}

/// The startup parts of a project or coordinator that nothing used.
fn never_used<'a>(subject: &'a SubjectUse, first: i64, found: &mut Findings<'a>) {
    let coordinator = match subject.subject.kind {
        SubjectKind::Project => false,
        SubjectKind::Coordinator => true,
        SubjectKind::Task | SubjectKind::Session => return,
    };
    #[derive(Default)]
    struct Seen<'a> {
        startup: u64,
        contexts: u64,
        uses: u64,
        days: BTreeSet<i64>,
        by: Vec<(&'a SessionUse, Kinds)>,
    }
    let mut parts: BTreeMap<&Owner, Seen> = BTreeMap::new();
    for session in &subject.sessions {
        let mut own: BTreeMap<&Owner, Kinds> = BTreeMap::new();
        for (on, day) in days(session, first) {
            for (owner, used) in day.sources.iter().filter(|(owner, _)| removable(owner)) {
                let seen = parts.entry(owner).or_default();
                seen.startup += used.startup;
                seen.contexts += used.contexts;
                seen.uses += used.uses;
                if used.contexts > 0 || used.kinds != Kinds::default() {
                    seen.days.insert(*on);
                    plus(own.entry(owner).or_default(), &used.kinds);
                }
            }
        }
        for (owner, kinds) in own {
            parts.entry(owner).or_default().by.push((session, kinds));
        }
    }
    for (owner, seen) in parts {
        let often = if coordinator {
            seen.days.len()
        } else {
            seen.by.len()
        };
        let large = seen.contexts > 0 && seen.startup >= NEVER_TOKENS * seen.contexts;
        if seen.uses > 0 || often < NEVER_SEEN || !large {
            continue;
        }
        let finding = found.entry((Rule::NeverUsed, part_key(owner))).or_default();
        for (session, kinds) in seen.by {
            finding.add(session, micolds(owner), kinds.total(), kinds.weighted());
        }
        finding.cases = finding.sessions.len() as u64;
    }
}

/// What the entry `id` of `session` says of itself, where a list keeps it.
fn evidence(subject: &SubjectUse, rule: Rule, place: Place) -> Evidence {
    match place {
        Place::Task(session, task) => Evidence {
            session: session.id.clone(),
            task: Some(task.to_owned()),
            label: subject.tasks.get(task).cloned().unwrap_or_default(),
            at: None,
        },
        Place::Entry(session, id) => {
            let listed = |id: &str| {
                session.days.iter().find_map(|(_, day)| {
                    [&day.outputs, &day.reads, &day.rebuilds, &day.agents]
                        .into_iter()
                        .flatten()
                        .find(|e| e.id == id)
                })
            };
            // A return's saving names the output; the page's row is its agent's, under the call,
            // where a background agent's launch result stands too.
            let agent = (rule == Rule::SubagentReturn)
                .then(|| id.strip_suffix(RETURN_SUFFIX))
                .flatten()
                .and_then(|call| {
                    session
                        .days
                        .iter()
                        .find_map(|(_, day)| day.agents.iter().find(|e| e.id == call))
                });
            let entry = agent.or_else(|| listed(id));
            Evidence {
                session: session.id.clone(),
                task: None,
                label: entry.map(|e| e.label.clone()).unwrap_or_default(),
                at: entry.map(|e| e.began_at),
            }
        }
    }
}

fn rule_name(rule: Rule) -> TokenRule {
    match rule {
        Rule::OversizedOutput => TokenRule::OversizedOutput,
        Rule::ReadAgain => TokenRule::ReadAgain,
        Rule::NeverUsed => TokenRule::NeverUsed,
        Rule::CacheRebuilt => TokenRule::CacheRebuilt,
        Rule::SubagentReturn => TokenRule::SubagentReturn,
        Rule::CiFixes => TokenRule::CiFixes,
    }
}

/// The rule a client names `name`.
pub fn rule_named(name: &str) -> Option<Rule> {
    [
        Rule::OversizedOutput,
        Rule::ReadAgain,
        Rule::NeverUsed,
        Rule::CacheRebuilt,
        Rule::SubagentReturn,
        Rule::CiFixes,
    ]
    .into_iter()
    .find(|rule| {
        serde_json::to_value(rule_name(*rule)).is_ok_and(|said| said.as_str() == Some(name))
    })
}

/// The row of a finding; of a key that is found no more, with `None`.
fn suggestion(subject: &SubjectUse, (rule, key): &Key, finding: Option<&Finding>) -> SuggestionRow {
    let own = match subject.subject.kind {
        SubjectKind::Coordinator => SuggestionOwner::Coordinator,
        _ => SuggestionOwner::Project,
    };
    let by_source = matches!(
        rule,
        Rule::OversizedOutput | Rule::NeverUsed | Rule::CacheRebuilt
    );
    let empty = Finding::default();
    let found = finding.unwrap_or(&empty);
    let micold = by_source && found.micold > found.weighted - found.micold;
    SuggestionRow {
        rule: rule_name(*rule),
        key: key.clone(),
        owner: if micold { SuggestionOwner::Micold } else { own },
        cases: found.cases,
        tasks: found.tasks.len() as u32,
        sessions: found.sessions.len() as u32,
        tokens: found.tokens,
        weighted: whole(found.weighted),
        evidence: found
            .largest
            .map(|(_, place)| evidence(subject, *rule, place)),
    }
}

/// Whether the finding `key` began again after `day`.
fn occurs_after(subject: &SubjectUse, (rule, key): &Key, day: i64, found: bool) -> bool {
    let after = day.saturating_add(1);
    let mut later = subject.sessions.iter().flat_map(|s| days(s, after));
    match rule {
        Rule::CiFixes => repeated_fixes(subject, i64::MIN)
            .values()
            .any(|fixes| fixes.began.is_some_and(|began| began > day)),
        Rule::NeverUsed => {
            found
                && later.any(|(_, d)| {
                    // A context that only goes on from before the day has not started after it.
                    d.sources.iter().any(|(owner, used)| {
                        used.contexts > 0 && removable(owner) && part_key(owner) == *key
                    })
                })
        }
        rule => later.any(|(_, d)| {
            d.savings
                .iter()
                .any(|(k, u)| k.rule == *rule && k.key == *key && u.cases > 0)
        }),
    }
}

/// The suggestions of `subject` over its days from `first` on; `total` is the view's weighted
/// total in thousandths.
pub fn suggest(subject: &SubjectUse, first: i64, total: u64) -> Suggested {
    let mut found = Findings::new();
    recorded(subject, first, &mut found);
    ci_fixes(subject, first, &mut found);
    never_used(subject, first, &mut found);

    let marked = matches!(
        subject.subject.kind,
        SubjectKind::Project | SubjectKind::Coordinator
    );
    let none = Marks::new();
    let marks = if marked { &subject.marks } else { &none };

    let mut open: Vec<_> = found
        .iter()
        .filter(|(key, finding)| {
            !marks.contains_key(*key) && u128::from(finding.weighted) * 100 >= u128::from(total)
        })
        .collect();
    open.sort_by(|(a, x), (b, y)| y.weighted.cmp(&x.weighted).then_with(|| a.cmp(b)));
    let mut lists = Suggested {
        suggestions: open
            .into_iter()
            .map(|(key, finding)| suggestion(subject, key, Some(finding)))
            .collect(),
        ..Suggested::default()
    };
    for (key, mark) in marks {
        let finding = found.get(key);
        match mark {
            Mark::NotUseful => lists.not_useful.push(suggestion(subject, key, finding)),
            Mark::Done(on) => lists.done.push(DoneRow {
                compare: compare(subject, key.0, &key.1, *on),
                rule: rule_name(key.0),
                key: key.1.clone(),
                done_on: *on,
                still_occurs: occurs_after(subject, key, *on, finding.is_some()),
                suggestion: finding.map(|f| suggestion(subject, key, Some(f))),
            }),
        }
    }
    lists
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::client_api::token_use::{Nothing, Period, Subject};
    use crate::sessions::token_use::day::{Cell, CellUse, SourceUse};
    use crate::sessions::token_use::{Entry, Extra, Saving};

    const DAY: i64 = 20_000;

    fn owner(source: Source, part: PartKind, thing: Thing, name: &str) -> Owner {
        Owner::new(source, part, thing, name)
    }

    fn built_in(tool: &str) -> Owner {
        owner(Source::ClaudeCode, PartKind::Tool, Thing::Tool, tool)
    }

    fn saving(rule: Rule, key: &str, owner: Owner, id: &str, tokens: u64) -> Saving {
        Saving {
            rule,
            key: key.into(),
            owner,
            id: id.into(),
            began_at: 0,
            cases: 1,
            tokens,
            weighted: tokens * 1_000,
        }
    }

    fn day(savings: &[Saving]) -> DayUse {
        let mut day = DayUse::default();
        savings.iter().for_each(|s| day.add_saving(s));
        day
    }

    fn session(id: &str, task: Option<&str>, days: Vec<(i64, DayUse)>) -> SessionUse {
        SessionUse {
            id: id.into(),
            task: task.map(Into::into),
            days,
            ..SessionUse::default()
        }
    }

    fn subject(kind: SubjectKind, sessions: Vec<SessionUse>) -> SubjectUse {
        SubjectUse {
            subject: Subject {
                kind,
                id: "x".into(),
            },
            name: None,
            removed: false,
            nothing_if_empty: Nothing::NotYet,
            period: Period::All,
            today: DAY,
            sessions,
            tasks: BTreeMap::new(),
            beside: vec![],
            coordinators: vec![],
            marks: Marks::new(),
            ended: BTreeMap::new(),
        }
    }

    fn one(kind: SubjectKind, savings: &[Saving]) -> SubjectUse {
        subject(kind, vec![session("s", None, vec![(DAY, day(savings))])])
    }

    fn run(subject: &SubjectUse) -> Suggested {
        suggest(subject, i64::MIN, 0)
    }

    fn open(subject: &SubjectUse) -> Vec<(TokenRule, String, SuggestionOwner)> {
        let rows = run(subject).suggestions;
        rows.into_iter().map(|r| (r.rule, r.key, r.owner)).collect()
    }

    fn row(
        rule: TokenRule,
        key: &str,
        owner: SuggestionOwner,
    ) -> (TokenRule, String, SuggestionOwner) {
        (rule, key.into(), owner)
    }

    const KINDS: [SubjectKind; 4] = [
        SubjectKind::Session,
        SubjectKind::Task,
        SubjectKind::Project,
        SubjectKind::Coordinator,
    ];

    /// The owner of a finding of the project's: a coordinator's own in its view.
    fn of(kind: SubjectKind) -> SuggestionOwner {
        match kind {
            SubjectKind::Coordinator => SuggestionOwner::Coordinator,
            _ => SuggestionOwner::Project,
        }
    }

    #[test]
    fn a_finding_of_a_size_rule_is_a_suggestion_of_every_view_with_its_owner() {
        let micold = owner(Source::Micold, PartKind::Tool, Thing::Tool, "read_inbox");
        for kind in KINDS {
            let found = |s: Saving| open(&one(kind, &[s]));
            assert_eq!(
                found(saving(
                    Rule::OversizedOutput,
                    "Read",
                    built_in("Read"),
                    "a",
                    6_001
                )),
                [row(TokenRule::OversizedOutput, "Read", of(kind))]
            );
            assert_eq!(
                found(saving(
                    Rule::OversizedOutput,
                    "read_inbox",
                    micold.clone(),
                    "a",
                    7_000
                )),
                [row(
                    TokenRule::OversizedOutput,
                    "read_inbox",
                    SuggestionOwner::Micold
                )]
            );
            // A file read again and a subagent's return are the project's, whoever's tool it was.
            assert_eq!(
                found(saving(Rule::ReadAgain, "a.rs", micold.clone(), "a", 9_000)),
                [row(TokenRule::ReadAgain, "a.rs", of(kind))]
            );
            assert_eq!(
                found(saving(
                    Rule::SubagentReturn,
                    "reviewer",
                    micold.clone(),
                    "a",
                    2_001
                )),
                [row(TokenRule::SubagentReturn, "reviewer", of(kind))]
            );
        }
    }

    #[test]
    fn a_session_without_a_finding_says_nothing() {
        assert_eq!(run(&one(SubjectKind::Session, &[])), Suggested::default());
    }

    fn rebuild(owner: Owner, id: &str, weighted: u64) -> Saving {
        Saving {
            weighted,
            ..saving(Rule::CacheRebuilt, "pause", owner, id, 0)
        }
    }

    fn harness() -> Owner {
        owner(Source::Harness, PartKind::Instructions, Thing::Other, "")
    }

    fn runtime() -> Owner {
        owner(Source::Micold, PartKind::RuntimeMessages, Thing::Other, "")
    }

    #[test]
    fn a_rebuild_needs_two_of_its_cause_in_one_session() {
        let two = one(
            SubjectKind::Session,
            &[
                rebuild(harness(), "a", 5_000),
                rebuild(harness(), "b", 7_000),
            ],
        );
        let found = run(&two).suggestions;
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].tokens, found[0].weighted, found[0].cases),
            (0, 12, 2)
        );
        let apart = subject(
            SubjectKind::Project,
            ["a", "b"]
                .map(|id| session(id, None, vec![(DAY, day(&[rebuild(harness(), id, 5_000)]))]))
                .into(),
        );
        assert_eq!(open(&apart), []);
        // One that goes on the next day is one.
        let more = Saving {
            cases: 0,
            ..rebuild(harness(), "a", 5_000)
        };
        let carried = subject(
            SubjectKind::Session,
            vec![session(
                "s",
                None,
                vec![
                    (DAY, day(&[rebuild(harness(), "a", 5_000)])),
                    (DAY + 1, day(&[more])),
                ],
            )],
        );
        assert_eq!(open(&carried), []);
    }

    #[test]
    fn a_key_with_two_owners_goes_to_the_larger_saving() {
        for (micold, project, expected) in [
            (9_000, 5_000, SuggestionOwner::Micold),
            (5_000, 9_000, SuggestionOwner::Project),
        ] {
            let view = one(
                SubjectKind::Session,
                &[
                    rebuild(runtime(), "a", micold),
                    rebuild(harness(), "b", project),
                ],
            );
            assert_eq!(
                open(&view),
                [row(TokenRule::CacheRebuilt, "pause", expected)]
            );
        }
    }

    /// A day on which a context started with `tokens` of `owner`, used `uses` times.
    fn startup(owner: Owner, tokens: u64, uses: u64) -> DayUse {
        let mut day = DayUse::default();
        let used = SourceUse {
            kinds: Kinds {
                input: tokens,
                ..Kinds::default()
            },
            startup: tokens,
            contexts: 1,
            uses,
        };
        day.sources.insert(owner, used);
        day
    }

    fn server() -> Owner {
        owner(Source::Harness, PartKind::McpServer, Thing::Server, "jira")
    }

    fn sessions_with(kind: SubjectKind, n: u64, owner: &Owner, tokens: u64) -> SubjectUse {
        let sessions = (0..n)
            .map(|i| {
                let day = startup(owner.clone(), tokens, 0);
                session(&format!("s{i}"), None, vec![(DAY, day)])
            })
            .collect();
        subject(kind, sessions)
    }

    #[test]
    fn a_part_never_used_needs_1_000_tokens_and_5_sessions_of_the_period() {
        let found = sessions_with(SubjectKind::Project, 5, &server(), 1_000);
        assert_eq!(
            open(&found),
            [row(
                TokenRule::NeverUsed,
                "server:jira",
                SuggestionOwner::Project
            )]
        );
        let rows = run(&found).suggestions;
        assert_eq!(
            (rows[0].tokens, rows[0].weighted, rows[0].sessions),
            (5_000, 5_000, 5)
        );
        let none = |view: SubjectUse| assert_eq!(open(&view), []);
        none(sessions_with(SubjectKind::Project, 5, &server(), 999));
        none(sessions_with(SubjectKind::Project, 4, &server(), 1_000));
        let mut used = sessions_with(SubjectKind::Project, 5, &server(), 1_000);
        used.sessions[0].days.push((DAY, startup(server(), 0, 1)));
        none(used);
        // One session is no proof.
        none(sessions_with(SubjectKind::Session, 5, &server(), 1_000));
        none(sessions_with(SubjectKind::Task, 5, &server(), 1_000));
        for owner in [
            owner(
                Source::ClaudeCode,
                PartKind::UserConfiguration,
                Thing::Server,
                "mine",
            ),
            owner(
                Source::Conversation,
                PartKind::ToolOutputs,
                Thing::Tool,
                "Read",
            ),
            owner(
                Source::Harness,
                PartKind::Instructions,
                Thing::File,
                "rules.md",
            ),
            owner(Source::Harness, PartKind::McpServer, Thing::Server, OTHER),
        ] {
            none(sessions_with(SubjectKind::Project, 5, &owner, 1_000));
        }
        // Claude Code's own tools are the project's to turn off; Micold's are Micold's.
        let own = built_in("WebSearch");
        assert_eq!(
            open(&sessions_with(SubjectKind::Project, 5, &own, 1_000))[0].2,
            SuggestionOwner::Project
        );
        let micold = owner(Source::Micold, PartKind::Tool, Thing::Tool, "report_pr");
        assert_eq!(
            open(&sessions_with(SubjectKind::Project, 5, &micold, 1_000))[0].2,
            SuggestionOwner::Micold
        );
    }

    #[test]
    fn a_coordinator_needs_5_days_with_requests() {
        let days = |n: i64| {
            let days = (0..n).map(|i| (DAY + i, startup(server(), 1_000, 0)));
            subject(
                SubjectKind::Coordinator,
                vec![session("s", None, days.collect())],
            )
        };
        assert_eq!(open(&days(4)), []);
        assert_eq!(
            open(&days(5)),
            [row(
                TokenRule::NeverUsed,
                "server:jira",
                SuggestionOwner::Coordinator
            )]
        );
    }

    /// A day with `tokens` in CI fix round `round`.
    fn ci(round: u32, tokens: u64) -> DayUse {
        let mut day = DayUse::default();
        let cell = Cell {
            part: Part::CiFixes(round),
            model: "m".into(),
            effort: None,
        };
        let kinds = Kinds {
            input: tokens,
            ..Kinds::default()
        };
        day.parts.insert(cell, CellUse { kinds, requests: 1 });
        day
    }

    #[test]
    fn repeated_ci_fixes_need_two_rounds_in_one_task() {
        let tasks = |of: [&str; 2]| {
            let sessions = vec![
                session("a", Some(of[0]), vec![(DAY, ci(1, 300))]),
                session("b", Some(of[1]), vec![(DAY, ci(2, 500))]),
            ];
            let mut view = subject(SubjectKind::Project, sessions);
            view.tasks.insert("t1".into(), "Fix it".into());
            view
        };
        let view = tasks(["t1", "t1"]);
        assert_eq!(
            open(&view),
            [row(
                TokenRule::CiFixes,
                "ci_fixes",
                SuggestionOwner::Project
            )]
        );
        let found = &run(&view).suggestions[0];
        assert_eq!((found.tokens, found.weighted, found.tasks), (800, 800, 1));
        let evidence = found.evidence.as_ref().unwrap();
        assert_eq!(
            (evidence.task.as_deref(), evidence.label.as_str()),
            (Some("t1"), "Fix it")
        );
        assert_eq!(open(&tasks(["t1", "t2"])), []);
        let mut task = tasks(["t1", "t1"]);
        task.subject.kind = SubjectKind::Task;
        assert_eq!(open(&task).len(), 1);
        task.subject.kind = SubjectKind::Session;
        assert_eq!(open(&task), []);
    }

    #[test]
    fn a_saving_under_1_percent_of_the_views_total_is_not_shown() {
        let view = one(
            SubjectKind::Session,
            &[saving(
                Rule::OversizedOutput,
                "Read",
                built_in("Read"),
                "a",
                1_000,
            )],
        );
        // 1,000,000 thousandths are 1 % of 100,000,000.
        assert_eq!(suggest(&view, i64::MIN, 100_000_000).suggestions.len(), 1);
        assert_eq!(suggest(&view, i64::MIN, 100_000_001).suggestions, []);
    }

    #[test]
    fn other_names_give_no_suggestion() {
        for rule in [Rule::OversizedOutput, Rule::ReadAgain, Rule::SubagentReturn] {
            let view = one(
                SubjectKind::Session,
                &[saving(rule, OTHER, built_in("Read"), "a", 9_000)],
            );
            assert_eq!(open(&view), []);
        }
    }

    fn output(id: &str, label: &str, tokens: u64) -> Entry {
        Entry {
            id: id.into(),
            request_id: "r".into(),
            began_at: 7,
            label: label.into(),
            context: 0,
            tokens,
            requests: 1,
            carried: 0,
            weighted: 0,
            extra: Extra::Output {
                tool: "Read".into(),
            },
        }
    }

    #[test]
    fn findings_of_several_tasks_are_one_with_its_largest_case_first() {
        let in_task = |id: &str, task: &str, call: &str, tokens| {
            let mut day = day(&[saving(
                Rule::OversizedOutput,
                "Read",
                built_in("Read"),
                call,
                tokens,
            )]);
            day.outputs
                .push(output(call, &format!("{call}.txt"), tokens + 2_000));
            session(id, Some(task), vec![(DAY, day)])
        };
        let view = subject(
            SubjectKind::Project,
            vec![
                in_task("a", "t1", "small", 6_500),
                in_task("b", "t2", "large", 9_000),
            ],
        );
        let rows = run(&view).suggestions;
        assert_eq!(rows.len(), 1);
        let found = &rows[0];
        assert_eq!(
            (found.tokens, found.weighted, found.cases),
            (15_500, 15_500, 2)
        );
        assert_eq!((found.tasks, found.sessions), (2, 2));
        let evidence = found.evidence.as_ref().unwrap();
        assert_eq!(
            (
                evidence.session.as_str(),
                evidence.label.as_str(),
                evidence.at
            ),
            ("b", "large.txt", Some(7))
        );
    }

    #[test]
    fn suggestions_are_ordered_by_weighted_saving_then_rule_then_key() {
        let of = |rule, key, tokens| saving(rule, key, built_in("Read"), "a", tokens);
        let view = one(
            SubjectKind::Session,
            &[
                of(Rule::ReadAgain, "b.rs", 7_000),
                of(Rule::OversizedOutput, "Bash", 7_000),
                of(Rule::ReadAgain, "a.rs", 7_000),
                of(Rule::SubagentReturn, "reviewer", 9_000),
            ],
        );
        let keys: Vec<_> = open(&view).into_iter().map(|r| r.1).collect();
        assert_eq!(keys, ["reviewer", "Bash", "a.rs", "b.rs"]);
    }

    #[test]
    fn a_period_leaves_the_findings_of_earlier_days_out() {
        let view = one(
            SubjectKind::Project,
            &[saving(
                Rule::OversizedOutput,
                "Read",
                built_in("Read"),
                "a",
                9_000,
            )],
        );
        assert_eq!(suggest(&view, DAY, 0).suggestions.len(), 1);
        assert_eq!(suggest(&view, DAY + 1, 0).suggestions, []);
    }

    #[test]
    fn a_mark_moves_a_suggestion_to_its_list() {
        let savings = [
            saving(Rule::OversizedOutput, "Read", built_in("Read"), "a", 9_000),
            saving(Rule::ReadAgain, "a.rs", built_in("Read"), "b", 8_000),
        ];
        let mut view = one(SubjectKind::Project, &savings);
        view.marks
            .insert((Rule::OversizedOutput, "Read".into()), Mark::Done(DAY - 1));
        view.marks
            .insert((Rule::ReadAgain, "a.rs".into()), Mark::NotUseful);
        // Under 1 %, and still in its list.
        let marked = suggest(&view, i64::MIN, u64::MAX);
        assert_eq!(marked.suggestions, []);
        assert_eq!(marked.not_useful.len(), 1);
        assert_eq!(marked.not_useful[0].weighted, 8_000);
        let done = &marked.done[0];
        assert_eq!(
            (
                done.rule,
                done.key.as_str(),
                done.done_on,
                done.still_occurs
            ),
            (TokenRule::OversizedOutput, "Read", DAY - 1, true)
        );
        assert_eq!(done.suggestion.as_ref().unwrap().weighted, 9_000);

        // What began on the day or before it says nothing of what came after.
        view.marks
            .insert((Rule::OversizedOutput, "Read".into()), Mark::Done(DAY));
        assert!(!run(&view).done[0].still_occurs);

        // A key that is found no more stays marked.
        let mut gone = one(SubjectKind::Coordinator, &[]);
        gone.marks
            .insert((Rule::ReadAgain, "a.rs".into()), Mark::Done(DAY));
        gone.marks
            .insert((Rule::CacheRebuilt, "pause".into()), Mark::NotUseful);
        let marked = run(&gone);
        assert_eq!(marked.done[0].suggestion, None);
        assert_eq!(marked.not_useful[0].key, "pause");
        assert_eq!(marked.not_useful[0].weighted, 0);

        // A session and a task have no marks.
        view.subject.kind = SubjectKind::Task;
        assert_eq!(open(&view).len(), 2);
        assert_eq!(run(&view).done, []);
    }

    /// FR-021: only a pause and a changed model or effort are asked to be avoided.
    #[test]
    fn only_a_pause_and_a_change_give_a_rebuild_suggestion() {
        for (cause, expected) in [
            ("pause", 1),
            ("changed", 1),
            ("compaction", 0),
            ("unknown", 0),
        ] {
            let of = |id| Saving {
                key: cause.into(),
                ..rebuild(harness(), id, 5_000)
            };
            let view = one(SubjectKind::Session, &[of("a"), of("b")]);
            assert_eq!(open(&view).len(), expected, "{cause}");
        }
    }

    /// FR-022: Micold's own tools' outputs are the conversation's text, and still Micold's.
    #[test]
    fn an_oversized_output_of_a_micold_tool_is_micolds() {
        let name = "mcp__micold__read_inbox";
        let owner = owner(
            Source::Conversation,
            PartKind::ToolOutputs,
            Thing::Tool,
            name,
        );
        let view = one(
            SubjectKind::Project,
            &[saving(Rule::OversizedOutput, name, owner, "a", 7_000)],
        );
        assert_eq!(
            open(&view),
            [row(
                TokenRule::OversizedOutput,
                name,
                SuggestionOwner::Micold
            )]
        );
    }

    #[test]
    fn a_part_marked_done_still_occurs_only_in_work_that_started_after() {
        let marked = |contexts: u64| {
            let mut view = sessions_with(SubjectKind::Project, 5, &server(), 1_000);
            let mut later = startup(server(), 1_000, 0);
            later
                .sources
                .values_mut()
                .for_each(|u| u.contexts = contexts);
            view.sessions[0].days.push((DAY + 1, later));
            let key = (Rule::NeverUsed, "server:jira".to_owned());
            view.marks.insert(key, Mark::Done(DAY));
            run(&view).done[0].still_occurs
        };
        // A context of before the day that only carries it on.
        assert!(!marked(0));
        assert!(marked(1));
    }

    fn listed(id: &str, began_at: i64, extra: Extra) -> Entry {
        Entry {
            id: id.into(),
            began_at,
            extra,
            ..output(id, "reviewer", 0)
        }
    }

    #[test]
    fn the_evidence_of_rebuilds_is_the_largest_of_them() {
        let mut held = day(&[
            rebuild(harness(), "a", 5_000),
            rebuild(harness(), "b", 9_000),
        ]);
        for (id, at) in [("a", 1), ("b", 2)] {
            let extra = Extra::Rebuild {
                cause: "pause".into(),
                owner: "harness".into(),
            };
            held.rebuilds.push(listed(id, at, extra));
        }
        let view = subject(
            SubjectKind::Session,
            vec![session("s", None, vec![(DAY, held)])],
        );
        let found = run(&view).suggestions;
        assert_eq!(found[0].evidence.as_ref().unwrap().at, Some(2));
    }

    /// The row of the page is the agent's, which began before its return was sent.
    #[test]
    fn the_evidence_of_a_large_return_is_its_agent() {
        let reviewer = owner(
            Source::Conversation,
            PartKind::ToolOutputs,
            Thing::Tool,
            "Agent",
        );
        let mut held = day(&[saving(
            Rule::SubagentReturn,
            "reviewer",
            reviewer,
            "c1:return",
            9_000,
        )]);
        let extra = Extra::Output {
            tool: "Agent".into(),
        };
        held.outputs.push(listed("c1:return", 50, extra));
        // A background agent's launch result is listed under the call itself.
        let extra = Extra::Output {
            tool: "Agent".into(),
        };
        held.outputs.push(listed("c1", 3, extra));
        let extra = Extra::Agent {
            agent_type: "reviewer".into(),
            own_total: 1,
            returned: 1,
            model: "m".into(),
        };
        held.agents.push(listed("c1", 7, extra));
        let view = subject(
            SubjectKind::Session,
            vec![session("s", None, vec![(DAY, held)])],
        );
        let found = run(&view).suggestions;
        assert_eq!(found[0].evidence.as_ref().unwrap().at, Some(7));
    }
}
