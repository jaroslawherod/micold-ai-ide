//! From the days of the sessions of a task or a session to what a client reads
//! (contracts/client-api.md §1). Pure.

use super::day::DayUse;
use super::record::Incomplete;
use crate::platform::client_api::token_use::{Nothing, Subject, TokenUseView};

/// One session's record.
#[derive(Debug, Clone, Default)]
pub struct SessionUse {
    pub id: String,
    pub name: Option<String>,
    /// Its first request, Unix ms.
    pub first_at: i64,
    /// Why it lacks something, and its last collected turn.
    pub incomplete: Option<(String, Option<i64>)>,
    pub at_least: bool,
    /// Its days, merged or not.
    pub days: Vec<DayUse>,
}

/// What a view is made of.
#[derive(Debug, Clone)]
pub struct SubjectUse {
    pub subject: Subject,
    pub name: Option<String>,
    pub removed: bool,
    /// Said when no session has a request.
    pub nothing_if_empty: Nothing,
    pub sessions: Vec<SessionUse>,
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
    todo!("T048: {}", subject.sessions.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::client_api::token_use::{Figures, SubjectKind};
    use crate::sessions::token_use::day::{Cell, CellUse, SourceUse, OTHER};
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
            days: vec![day],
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
            sessions,
        }
    }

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
            s.days = vec![day()];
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
}
