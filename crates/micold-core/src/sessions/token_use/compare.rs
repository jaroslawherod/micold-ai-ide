//! Before and after a suggestion was marked done (contracts/client-api.md §4, FR-024). Pure.

use super::day::{DayUse, OTHER};
use super::kinds::Kinds;
use super::owner::{Part, Rule};
use super::suggest::{part_key, removable};
use super::view::{plus, thing_name, whole, SubjectUse};
use crate::platform::client_api::token_use::{Comparison, SideRow, SubjectKind};
use std::collections::BTreeMap;

/// The fewest and the most of a side.
const FEWEST: usize = 3;
const MOST: usize = 20;
const DAY_S: i64 = 86_400;

/// What a task, or a coordinator's day, spent; thousandths where weighted.
#[derive(Debug, Clone, Copy, Default)]
struct Spent {
    saving: u64,
    total: Kinds,
    /// The finding's key stands in it.
    found: bool,
    /// Its rule stands in it only under *other names*.
    folded: bool,
    /// Turns that started, of a day.
    turns: u64,
    /// It has a request.
    requests: bool,
}

/// The values of one task or day.
#[derive(Debug, Clone, Copy)]
struct Value {
    saving: u64,
    total: u64,
    weighted: u64,
}

impl Spent {
    fn add(&mut self, day: &DayUse, rule: Rule, key: &str) {
        for (cell, used) in &day.parts {
            plus(&mut self.total, &used.kinds);
            self.requests = true;
            if rule == Rule::CiFixes && matches!(cell.part, Part::CiFixes(_)) {
                self.saving += used.kinds.weighted();
                self.found = true;
            }
        }
        self.turns += day.turns.values().sum::<u64>();
        match rule {
            Rule::CiFixes => {}
            Rule::NeverUsed => {
                for (owner, used) in &day.sources {
                    if part_key(owner) == key && removable(owner) {
                        self.saving += used.kinds.weighted();
                        self.found = true;
                    } else if owner.name == OTHER && key.starts_with(thing_name(owner.thing)) {
                        self.folded = true;
                    }
                }
            }
            rule => {
                for (row, saving) in day.savings.iter().filter(|(k, _)| k.rule == rule) {
                    if row.key == key {
                        self.saving += saving.weighted;
                        self.found = true;
                    } else if row.key == OTHER {
                        self.folded = true;
                    }
                }
            }
        }
    }

    fn left_out(&self) -> bool {
        self.folded && !self.found
    }

    /// Its values, each divided by `per`.
    fn value(&self, per: u64) -> Value {
        Value {
            saving: whole(self.saving) / per,
            total: self.total.total() / per,
            weighted: whole(self.total.weighted()) / per,
        }
    }
}

/// The middle, or the mean of the two middle ones, rounded down.
fn median(values: &[Value], of: impl Fn(&Value) -> u64) -> u64 {
    let mut all: Vec<u64> = values.iter().map(of).collect();
    all.sort_unstable();
    let middle = all.len() / 2;
    match all.len() % 2 {
        1 => all[middle],
        _ => (all[middle - 1] + all[middle]) / 2,
    }
}

fn side(values: &[Value]) -> SideRow {
    SideRow {
        n: values.len() as u32,
        saving: median(values, |v| v.saving),
        total: median(values, |v| v.total),
        weighted: median(values, |v| v.weighted),
    }
}

/// The ended tasks of a project, by when they started, each with whether it is before `done_on`.
fn tasks(subject: &SubjectUse, rule: Rule, key: &str, done_on: i64) -> Vec<(bool, Spent)> {
    let mut spent: BTreeMap<(i64, &str), Spent> = BTreeMap::new();
    for session in &subject.sessions {
        let Some(task) = session.task.as_deref() else {
            continue;
        };
        let Some(started) = subject.ended.get(task) else {
            continue;
        };
        let task = spent.entry((*started, task)).or_default();
        for (_, day) in &session.days {
            task.add(day, rule, key);
        }
    }
    spent
        .into_iter()
        .filter(|(_, spent)| spent.requests)
        .map(|((started, _), spent)| (started.div_euclid(DAY_S) < done_on, spent))
        .collect()
}

/// A coordinator's days with requests, but the day itself.
fn days(subject: &SubjectUse, rule: Rule, key: &str, done_on: i64) -> Vec<(bool, Spent)> {
    let mut spent: BTreeMap<i64, Spent> = BTreeMap::new();
    for session in &subject.sessions {
        for (on, day) in &session.days {
            spent.entry(*on).or_default().add(day, rule, key);
        }
    }
    spent
        .into_iter()
        .filter(|(on, spent)| *on != done_on && spent.requests)
        .map(|(on, spent)| (on < done_on, spent))
        .collect()
}

/// The medians of the ended tasks of a project, or the days of a coordinator, before the day
/// `done_on` and from it on, of the finding of `rule` and `key` and of the total.
pub fn compare(subject: &SubjectUse, rule: Rule, key: &str, done_on: i64) -> Comparison {
    let by_day = subject.subject.kind == SubjectKind::Coordinator;
    let units = if by_day {
        days(subject, rule, key, done_on)
    } else {
        tasks(subject, rule, key, done_on)
    };
    let (mut before, mut after) = (Vec::new(), Vec::new());
    let mut left_out = 0;
    for (early, spent) in &units {
        // A day on which no turn started has nothing per turn.
        let per = if by_day { spent.turns } else { 1 };
        if per == 0 {
            continue;
        }
        if spent.left_out() {
            left_out += 1;
            continue;
        }
        let side = if *early { &mut before } else { &mut after };
        side.push(spent.value(per));
    }
    // Both are in order of time: the nearest are the last before and the first after.
    before.drain(..before.len().saturating_sub(MOST));
    after.truncate(MOST);
    let missing = |values: &[Value]| FEWEST.saturating_sub(values.len()) as u32;
    let (missing_before, missing_after) = (missing(&before), missing(&after));
    let both = missing_before == 0 && missing_after == 0;
    Comparison {
        before: both.then(|| side(&before)),
        after: both.then(|| side(&after)),
        missing_before,
        missing_after,
        left_out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::client_api::token_use::{Nothing, Period, SideRow, Subject, SubjectKind};
    use crate::sessions::token_use::day::{Cell, CellUse, DayUse, SourceUse, OTHER};
    use crate::sessions::token_use::suggest::Marks;
    use crate::sessions::token_use::view::SessionUse;
    use crate::sessions::token_use::{Owner, PartKind, Saving, Source, Thing};

    /// The mark's day.
    const DAY: i64 = 20_000;
    const DAY_S: i64 = 86_400;

    fn read() -> Owner {
        Owner::new(Source::ClaudeCode, PartKind::Tool, Thing::Tool, "Read")
    }

    /// A day with `turns` turns, `total` input tokens and, unless 0, a saving of `saving`
    /// weighted tokens under `key`.
    fn day(turns: u64, total: u64, key: &str, saving: u64) -> DayUse {
        let mut day = DayUse::default();
        let cell = Cell {
            part: Part::Implementation,
            model: "m".into(),
            effort: None,
        };
        let kinds = Kinds {
            input: total,
            ..Kinds::default()
        };
        day.parts.insert(cell, CellUse { kinds, requests: 1 });
        if turns > 0 {
            day.turns.insert(Part::Implementation, turns);
        }
        if saving > 0 {
            day.add_saving(&Saving {
                rule: Rule::OversizedOutput,
                key: key.into(),
                owner: read(),
                id: "a".into(),
                began_at: 0,
                cases: 1,
                tokens: saving,
                weighted: saving * 1_000,
            });
        }
        day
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

    /// Ended tasks of a project, each `(days after the mark, total, key, saving)`.
    fn project(tasks: &[(i64, u64, &str, u64)]) -> SubjectUse {
        let mut sessions = Vec::new();
        let mut ended = BTreeMap::new();
        for (n, (on, total, key, saving)) in tasks.iter().enumerate() {
            let id = format!("t{n:02}");
            ended.insert(id.clone(), (DAY + on) * DAY_S + n as i64);
            sessions.push(SessionUse {
                id: format!("s{n:02}"),
                task: Some(id),
                days: vec![(DAY + on, day(1, *total, key, *saving))],
                ..SessionUse::default()
            });
        }
        let mut view = subject(SubjectKind::Project, sessions);
        view.ended = ended;
        view
    }

    fn of(view: &SubjectUse) -> Comparison {
        compare(view, Rule::OversizedOutput, "Read", DAY)
    }

    fn side(n: u32, saving: u64, total: u64) -> Option<SideRow> {
        Some(SideRow {
            n,
            saving,
            total,
            weighted: total,
        })
    }

    #[test]
    fn the_example_of_the_contract() {
        let view = project(&[
            (-4, 100, "Read", 40),
            (-3, 100, "Read", 10),
            (-2, 100, "Read", 0),
            (-1, 100, "Read", 30),
            (1, 60, "Read", 0),
            (2, 60, "Read", 0),
            (3, 60, "Read", 5),
        ]);
        let found = of(&view);
        assert_eq!(found.before, side(4, 20, 100));
        assert_eq!(found.after, side(3, 0, 60));
        assert_eq!(
            (found.missing_before, found.missing_after, found.left_out),
            (0, 0, 0)
        );
    }

    #[test]
    fn fewer_than_3_on_a_side_gives_what_is_missing_and_no_figures() {
        let view = project(&[
            (-2, 1, "Read", 1),
            (-1, 1, "Read", 1),
            (1, 1, "Read", 1),
            (2, 1, "Read", 1),
            (3, 1, "Read", 1),
        ]);
        let found = of(&view);
        assert_eq!((found.before, found.after), (None, None));
        assert_eq!((found.missing_before, found.missing_after), (1, 0));
    }

    #[test]
    fn a_side_has_at_most_the_20_nearest() {
        let mut tasks: Vec<(i64, u64, &str, u64)> = vec![(1, 1, "Read", 0); 3];
        // 21 before: the furthest, of 1,000 tokens, is not among them.
        tasks.push((-30, 1_000, "Read", 1_000));
        tasks.extend(vec![(-1, 10, "Read", 10); 20]);
        let found = of(&project(&tasks));
        assert_eq!(found.before, side(20, 10, 10));
        assert_eq!(found.after, side(3, 0, 1));
    }

    #[test]
    fn the_middle_of_an_even_number_is_the_mean_rounded_down() {
        let view = project(&[
            (-4, 1, "Read", 1),
            (-3, 2, "Read", 2),
            (-2, 5, "Read", 5),
            (-1, 9, "Read", 9),
            (1, 1, "Read", 0),
            (2, 1, "Read", 0),
            (3, 1, "Read", 0),
        ]);
        assert_eq!(of(&view).before, side(4, 3, 3));
    }

    #[test]
    fn a_task_of_the_marks_day_is_after_and_one_that_runs_is_not_counted() {
        let mut view = project(&[
            (-3, 1, "Read", 3),
            (-2, 1, "Read", 3),
            (-1, 1, "Read", 3),
            (0, 1, "Read", 3),
            (1, 1, "Read", 3),
            (2, 1, "Read", 3),
        ]);
        assert_eq!(of(&view).after.map(|s| s.n), Some(3));
        view.ended.remove("t03");
        assert_eq!(of(&view).missing_after, 1);
    }

    #[test]
    fn an_ended_task_without_a_request_is_not_compared() {
        let mut view = project(&[
            (-2, 1, "Read", 1),
            (-1, 1, "Read", 1),
            (1, 1, "Read", 1),
            (2, 1, "Read", 1),
            (3, 1, "Read", 1),
        ]);
        view.ended.insert("t90".into(), (DAY - 3) * DAY_S);
        view.sessions.push(SessionUse {
            id: "s90".into(),
            task: Some("t90".into()),
            ..SessionUse::default()
        });
        assert_eq!(of(&view).missing_before, 1);
    }

    #[test]
    fn a_task_with_the_finding_only_in_other_names_is_left_out_and_counted() {
        let view = project(&[
            (-3, 1, "Read", 6),
            (-2, 1, "Read", 6),
            (-1, 1, "Read", 6),
            (-1, 1, OTHER, 9),
            (1, 1, "Read", 0),
            (2, 1, "Read", 0),
            (3, 1, "Read", 0),
        ]);
        let found = of(&view);
        assert_eq!(found.before, side(3, 6, 1));
        assert_eq!(found.left_out, 1);
    }

    #[test]
    fn a_part_never_used_and_repeated_ci_fixes_count_what_a_task_spent_on_them() {
        let server = Owner::new(Source::Harness, PartKind::McpServer, Thing::Server, "jira");
        let mut view = project(&[
            (-3, 100, "Read", 0),
            (-2, 100, "Read", 0),
            (-1, 100, "Read", 0),
            (1, 100, "Read", 0),
            (2, 100, "Read", 0),
            (3, 100, "Read", 0),
        ]);
        for session in &mut view.sessions[..3] {
            let used = SourceUse {
                kinds: Kinds {
                    input: 40,
                    ..Kinds::default()
                },
                ..SourceUse::default()
            };
            session.days[0].1.sources.insert(server.clone(), used);
            let cell = Cell {
                part: Part::CiFixes(1),
                model: "m".into(),
                effort: None,
            };
            let kinds = Kinds {
                input: 20,
                ..Kinds::default()
            };
            session.days[0]
                .1
                .parts
                .insert(cell, CellUse { kinds, requests: 1 });
        }
        let found = compare(&view, Rule::NeverUsed, "server:jira", DAY);
        assert_eq!(found.before.map(|s| (s.saving, s.total)), Some((40, 120)));
        assert_eq!(found.after.map(|s| (s.saving, s.total)), Some((0, 100)));
        let found = compare(&view, Rule::CiFixes, "ci_fixes", DAY);
        assert_eq!(found.before.map(|s| s.saving), Some(20));
    }

    /// A coordinator's days, each `(days after the mark, turns, total, saving)`.
    fn coordinator(days: &[(i64, u64, u64, u64)]) -> SubjectUse {
        let days = days
            .iter()
            .map(|(on, turns, total, saving)| (DAY + on, day(*turns, *total, "Read", *saving)))
            .collect();
        subject(
            SubjectKind::Coordinator,
            vec![SessionUse {
                id: "s".into(),
                days,
                ..SessionUse::default()
            }],
        )
    }

    #[test]
    fn a_coordinator_compares_its_days_by_tokens_per_turn() {
        let view = coordinator(&[
            (-4, 1, 10_000, 4_000),
            (-3, 2, 40_000, 10_000),
            (-2, 1, 30_000, 6_000),
            // No turn started on it, and the day itself: neither counts.
            (-1, 0, 90_000, 90_000),
            (0, 1, 90_000, 90_000),
            (1, 1, 100, 0),
            (2, 1, 200, 0),
            (3, 1, 300, 0),
        ]);
        let found = of(&view);
        assert_eq!(found.before, side(3, 5_000, 20_000));
        assert_eq!(found.after, side(3, 0, 200));
    }

    #[test]
    fn a_coordinators_day_of_two_sessions_is_one() {
        let mut view = coordinator(&[
            (-3, 1, 10, 0),
            (-2, 1, 10, 0),
            (-1, 1, 10, 0),
            (1, 1, 10, 0),
            (2, 1, 10, 0),
            (3, 1, 10, 0),
        ]);
        let mut other = view.sessions[0].clone();
        other.id = "t".into();
        other.days = vec![(DAY + 1, day(1, 50, "Read", 0))];
        view.sessions.push(other);
        // 60 tokens over 2 turns.
        assert_eq!(of(&view).after, side(3, 0, 10));
    }
}
