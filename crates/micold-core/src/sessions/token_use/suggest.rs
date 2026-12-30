//! The changes a view suggests (contracts/client-api.md §4, FR-021 to FR-023). Pure.
//!
//! The bounds on a size (an output over 8,000 tokens, a return over 4,000, a third read) are
//! applied where a record is made ([`super::outputs`]); here stand the bounds on counts, the 1%,
//! the owners and the marks.

use super::owner::Rule;
use super::view::SubjectUse;
use crate::platform::client_api::token_use::{DoneRow, SuggestionRow};
use std::collections::BTreeMap;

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

/// The suggestions of `subject` over its days from `first` on; `total` is the view's weighted
/// total in thousandths.
pub fn suggest(subject: &SubjectUse, first: i64, total: u64) -> Suggested {
    let _ = (subject, first, total);
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::client_api::token_use::{
        Nothing, Period, Subject, SubjectKind, SuggestionOwner, TokenRule,
    };
    use crate::sessions::token_use::day::{Cell, CellUse, DayUse, SourceUse, OTHER};
    use crate::sessions::token_use::view::SessionUse;
    use crate::sessions::token_use::{
        Entry, Extra, Kinds, Owner, Part, PartKind, Saving, Source, Thing,
    };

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
                "CLAUDE.md",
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
}
