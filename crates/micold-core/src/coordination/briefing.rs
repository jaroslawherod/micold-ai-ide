//! The coordinator session's first prompt (#2460, FR-011, FR-021, SC-006).
//!
//! A briefing is built from orchestrator state only: the coordinator's name and its selected
//! projects, and after a loss or a session end its units as the unit records say. No input has a
//! daemon field and the fixed text names none, so no briefing can name a daemon (#2450 FR-009).

use super::unit::UnitRecord;

/// The sentence a coordinator with no selected project is briefed with (FR-021).
pub const NO_PROJECTS: &str = "You have no projects selected yet.";

/// A running unit as a briefing names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningUnit {
    /// Its record.
    pub unit: UnitRecord,
    /// A restart cut its worker off in a turn, and no turn began since (#2995 FR-037).
    pub interrupted: bool,
}

/// What a coordinator session is told when it starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Briefing {
    /// The coordinator's first session: its name and its selected projects, nothing lost.
    First {
        /// The coordinator's name.
        name: String,
        /// Its selected projects, as the user named them (identities); may be empty.
        projects: Vec<String>,
    },
    /// A session on a new pod after the old one was lost (FR-011, US3.2): the state area is new,
    /// and the units that were live on the lost pod are named, now stopped.
    AfterLoss {
        /// The coordinator's name.
        name: String,
        /// Its selected projects.
        projects: Vec<String>,
        /// Its units that were live on the lost pod.
        units: Vec<UnitRecord>,
        /// Its units whose workers run elsewhere and go on (#2915 FR-025).
        running: Vec<RunningUnit>,
    },
    /// A new session in the kept state area after the last one ended (FR-009).
    AfterSessionEnd {
        /// The coordinator's name.
        name: String,
        /// Its selected projects.
        projects: Vec<String>,
        /// Its live units.
        units: Vec<RunningUnit>,
    },
}

impl Briefing {
    /// The briefing of a coordinator's first session (FR-011 first start, FR-021).
    pub fn first(name: impl Into<String>, projects: Vec<String>) -> Self {
        Self::First {
            name: name.into(),
            projects,
        }
    }

    /// The briefing after the coordinator's pod was lost (FR-011, US3.2).
    pub fn after_loss(
        name: impl Into<String>,
        projects: Vec<String>,
        units: Vec<UnitRecord>,
        running: Vec<RunningUnit>,
    ) -> Self {
        Self::AfterLoss {
            name: name.into(),
            projects,
            units,
            running,
        }
    }

    /// The briefing after the coordinator's session ended in a kept state area (FR-009).
    pub fn after_session_end(
        name: impl Into<String>,
        projects: Vec<String>,
        units: Vec<RunningUnit>,
    ) -> Self {
        Self::AfterSessionEnd {
            name: name.into(),
            projects,
            units,
        }
    }

    /// The session's first prompt.
    pub fn render(&self) -> String {
        let (name, projects) = match self {
            Self::First { name, projects }
            | Self::AfterLoss { name, projects, .. }
            | Self::AfterSessionEnd { name, projects, .. } => (name, projects),
        };
        let mut text = format!("{OPENING}{name}\".\n\n");
        match self {
            Self::First { .. } => {}
            Self::AfterLoss { units, running, .. } => {
                text.push_str(LOST);
                if !units.is_empty() || running.is_empty() {
                    text.push_str(&units_paragraph(
                        units.iter().map(|unit| (unit, false)),
                        INTERRUPTED,
                    ));
                }
                if !running.is_empty() {
                    text.push_str(&units_paragraph(live(running), RUNNING));
                }
            }
            Self::AfterSessionEnd { units, .. } => {
                text.push_str(ENDED);
                text.push_str(&units_paragraph(live(units), LIVE));
            }
        }
        text.push_str(&projects_paragraph(projects));
        text.push_str(LATE_EVENTS);
        text.push_str(STATE_AREA);
        text
    }
}

/// The implementation rules of the coordinator's projects (#3160), `(project, rules)`, after a
/// rendered briefing; `text` as it is when none has rules.
#[must_use]
pub fn append_rules(mut text: String, rules: &[(String, String)]) -> String {
    for (project, rules) in rules.iter().filter(|(_, rules)| !rules.trim().is_empty()) {
        text.push_str(&format!(
            "\n\nThe user's implementation rules for tasks of {project}. Workers get them from \
             the runtime; write no brief that goes against them:\n\n{}",
            rules.trim()
        ));
    }
    text
}

/// What became of the coordinator's state area on a start that tried a restore, or after a loss
/// (#2460 M5, FR-011, FR-024): the sentence a briefing ends with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AreaFate {
    /// The area was restored from the orchestrator's backup, whose `state` commit is `head`.
    Restored {
        /// The backup's `state` commit.
        head: String,
    },
    /// No backup could be restored: the area is new.
    Gone,
}

impl AreaFate {
    /// `text`, a rendered briefing, with this fate's sentence after it.
    #[must_use]
    pub fn append_to(&self, mut text: String) -> String {
        match self {
            Self::Restored { head } => text.push_str(&format!("{RESTORED}{head}{RESTORED_REST}")),
            Self::Gone => text.push_str(GONE),
        }
        text
    }
}

/// What every briefing begins with, up to the coordinator's name.
const OPENING: &str = "You are the coordinator \"";

const INTERRUPTED: &str = "These units were interrupted and are now stopped:";
const LIVE: &str = "Your live units:";
const NO_UNITS: &str = "You have no live units.";
const PROJECTS: &str = "Your projects:";
const RESTORED: &str = "\nYour state area was restored from its last backup (commit ";
const RESTORED_REST: &str = "): read memory.md, decisions.md and notes/ before you go on. Changes \
made after that backup may be missing.\n";
const HELD: &str =
    "\nThese tasks are on hold. They are not dead: do not restart, replace or close \
them, and do not start their work elsewhere. resume_task takes a hold away, only when the user \
asks for it:\n";
const FIRST: &str =
    "\nThese tasks run before all others, in this order. Room is kept for them and \
they start by themselves:\n";

/// The fixed sentences Micold writes into a user turn, so that the token analysis counts them as
/// Micold's (#3141). Each is the constant the message is built from.
pub const RUNTIME_TEXTS: [&str; 17] = [
    OPENING,
    NO_PROJECTS,
    GONE,
    LOST,
    RUNNING,
    ENDED,
    CUT_OFF,
    LATE_EVENTS,
    STATE_AREA,
    INTERRUPTED,
    LIVE,
    NO_UNITS,
    PROJECTS,
    RESTORED,
    RESTORED_REST,
    HELD,
    FIRST,
];

/// The area sentence when no backup could be restored (FR-011, SC-007).
const GONE: &str = "\nYour previous state area is gone: memory.md, decisions.md and notes/ start \
empty again.\n";

/// What a session after a loss is told first (FR-009); what became of the state area is the
/// start's to say ([`AreaFate`]).
const LOST: &str = "Your previous session was lost with the pod it ran on, and the worktrees \
in that pod with it. What follows is from the orchestrator's records.\n\n";

/// The units that a loss did not touch.
const RUNNING: &str = "These units are running: each worker has a workspace of its own, which was \
not lost. Do not start them again; their questions and reports reach you:";

/// What a session after a session end is told first: the area is kept.
const ENDED: &str = "Your previous session ended. Your state area is kept: read memory.md, \
decisions.md and notes/ before you go on.\n\n";

/// What a unit whose worker a restart cut off is named with.
const CUT_OFF: &str = ": a restart cut off its last turn; send it on with send_session_input";

/// `units`, each with whether it is interrupted.
fn live(units: &[RunningUnit]) -> impl Iterator<Item = (&UnitRecord, bool)> {
    units.iter().map(|live| (&live.unit, live.interrupted))
}

/// Each unit with its project, worktree, attempt and PR, and whether its turn was cut off, under
/// `heading`; or that there is none.
fn units_paragraph<'a>(
    units: impl Iterator<Item = (&'a UnitRecord, bool)>,
    heading: &str,
) -> String {
    let mut text = format!("{heading}\n");
    let mut any = false;
    for (unit, interrupted) in units {
        any = true;
        let pr = unit.pr.map_or_else(String::new, |pr| format!(", PR #{pr}"));
        text.push_str(&format!(
            "- {} in worktree {}, attempt {}{pr}{}\n",
            without_daemon(&unit.project),
            unit.worktree,
            unit.attempt,
            if interrupted { CUT_OFF } else { "" }
        ));
    }
    if !any {
        return format!("{NO_UNITS}\n\n");
    }
    text.push('\n');
    text
}

/// `project` as a briefing names it: a repository with no remote (`local:<daemon>:<path>`) by its
/// path alone, since a briefing names no daemon (FR-011).
fn without_daemon(project: &str) -> std::borrow::Cow<'_, str> {
    match project
        .strip_prefix("local:")
        .and_then(|rest| rest.split_once(':'))
    {
        Some((_daemon, path)) => format!("local:{path}").into(),
        None => project.into(),
    }
}

/// The selection paragraph: each project on its own line, or the no-projects sentence.
fn projects_paragraph(projects: &[String]) -> String {
    if projects.is_empty() {
        return format!("{NO_PROJECTS}\n\n");
    }
    let mut text = format!("{PROJECTS}\n");
    for project in projects {
        text.push_str(&format!("- {project}\n"));
    }
    text.push('\n');
    text
}

/// A task on hold as a briefing names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldTask {
    /// Its id.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Who put it on hold.
    pub by: String,
    /// Since when, Unix seconds.
    pub since: i64,
}

/// The tasks on `hold` and the ones that run `first` (id and title, the next one first), which every new
/// session of their coordinator is told of (#2956 FR-022); empty without any.
pub fn orders_paragraph(hold: &[HeldTask], first: &[(String, String)]) -> String {
    let mut text = String::new();
    if !hold.is_empty() {
        text.push_str(HELD);
        for t in hold {
            text.push_str(&format!(
                "- \"{}\" ({}), put on hold by {} at {}\n",
                t.title,
                t.id,
                t.by,
                crate::platform::local_time::rfc3339_utc(t.since)
            ));
        }
    }
    if !first.is_empty() {
        text.push_str(FIRST);
        for (id, title) in first {
            text.push_str(&format!("- \"{title}\" ({id})\n"));
        }
    }
    text
}

/// How events reach a coordinator that has nothing to do about them (#3230 FR-020).
const LATE_EVENTS: &str = "An event that needs nothing from you can reach your inbox late and \
together with others: the time in it says when it happened.\n";

/// Where the session keeps what it must remember (FR-017, FR-019).
const STATE_AREA: &str = "You work in your state area. Keep what you learn in memory.md, your \
decisions in decisions.md and anything else under notes/; each change is committed for you. \
ledger.md lists your units and is written for you: do not edit it.\n";

/// The `ledger.md` mirror of coordinator `name`'s units (FR-017): written only by the runtime,
/// from unit records, which carry no daemon (SC-006).
pub fn ledger_mirror(name: &str, units: &[super::unit::UnitRecord]) -> String {
    let mut text = format!(
        "# Ledger of {name}\n\nWritten by the runtime from the orchestrator's records; do not edit.\n\n"
    );
    if units.is_empty() {
        text.push_str("No units yet.\n");
        return text;
    }
    text.push_str("| project | worktree | attempt | state | PR |\n|---|---|---|---|---|\n");
    for unit in units {
        let pr = unit.pr.map_or_else(String::new, |pr| format!("#{pr}"));
        text.push_str(&format!(
            "| {} | {} | {} | {} | {pr} |\n",
            unit.project,
            unit.worktree,
            unit.attempt,
            unit.state.as_str()
        ));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(name: &str, projects: &[&str]) -> String {
        Briefing::first(name, projects.iter().map(|p| p.to_string()).collect()).render()
    }

    #[test]
    fn the_first_briefing_names_the_coordinator_and_each_selected_project() {
        let text = first(
            "Release",
            &["remote:github.com/o/app", "remote:github.com/o/lib"],
        );
        assert!(text.contains("Release"), "{text}");
        assert!(text.contains("remote:github.com/o/app"), "{text}");
        assert!(text.contains("remote:github.com/o/lib"), "{text}");
        assert!(!text.contains(NO_PROJECTS), "{text}");
    }

    #[test]
    fn an_empty_selection_is_briefed_as_no_projects() {
        let text = first("Release", &[]);
        assert!(text.contains("Release"), "{text}");
        assert!(text.contains(NO_PROJECTS), "{text}");
    }

    #[test]
    fn the_first_briefing_points_at_the_state_area_and_says_nothing_was_lost() {
        let text = first("Release", &["p"]);
        for file in ["memory.md", "decisions.md", "notes/", "ledger.md"] {
            assert!(text.contains(file), "{file} missing: {text}");
        }
        assert!(
            !text.contains("gone"),
            "a first start loses nothing: {text}"
        );
    }

    /// #3230 FR-020.
    #[test]
    fn every_briefing_says_that_an_event_can_come_late() {
        let (name, projects) = ("Release".to_owned(), vec!["p".to_owned()]);
        for briefing in [
            Briefing::first(name.clone(), projects.clone()),
            Briefing::after_loss(name.clone(), projects.clone(), vec![], vec![]),
            Briefing::after_session_end(name, projects, vec![]),
        ] {
            let text = briefing.render();
            assert!(text.contains("late and together with others"), "{text}");
        }
    }

    #[test]
    fn a_briefing_never_names_a_daemon() {
        // The inputs carry no daemon; the fixed text must not mention one either (SC-006).
        let text = first("Release", &["p"]).to_lowercase();
        assert!(!text.contains("daemon"), "{text}");
    }

    fn unit(project: &str, worktree: &str, pr: Option<u64>) -> UnitRecord {
        use crate::coordination::unit::{UnitId, UnitState};
        UnitRecord {
            id: UnitId::new("u1"),
            project: project.into(),
            worktree: worktree.into(),
            coordinator: crate::coordination::unit::CoordinatorId::new("c1"),
            attempt: 2,
            state: UnitState::Stopped,
            pr,
        }
    }

    fn runs(unit: UnitRecord, interrupted: bool) -> RunningUnit {
        RunningUnit { unit, interrupted }
    }

    /// #2995 FR-037: only the worker that a restart cut off is said to need a push.
    #[test]
    fn a_new_session_is_told_which_running_units_were_cut_off() {
        let units = vec![
            runs(unit("p", "cut", Some(7)), true),
            runs(unit("p", "whole", None), false),
        ];
        let line =
            "- p in worktree cut, attempt 2, PR #7: a restart cut off its last turn; send it on \
                    with send_session_input\n- p in worktree whole, attempt 2\n";
        for text in [
            Briefing::after_loss("Release", vec![], vec![], units.clone()).render(),
            Briefing::after_session_end("Release", vec![], units).render(),
        ] {
            assert!(text.contains(line), "{text}");
            assert!(!text.to_lowercase().contains("daemon"), "{text}");
        }
    }

    #[test]
    fn the_briefing_after_a_loss_names_projects_and_each_interrupted_unit_and_no_daemon() {
        let text = Briefing::after_loss(
            "Release",
            vec!["remote:github.com/o/app".into()],
            vec![unit("remote:github.com/o/app", "fix-1", Some(7))],
            vec![],
        )
        .render();
        assert!(text.contains("Release"), "{text}");
        assert!(text.contains("remote:github.com/o/app"), "{text}");
        assert!(
            text.contains("remote:github.com/o/app in worktree fix-1, attempt 2, PR #7"),
            "{text}"
        );
        assert!(!text.to_lowercase().contains("daemon"), "{text}");
    }

    #[test]
    fn the_briefing_after_a_loss_lists_workers_in_pods_as_running() {
        let own = vec![runs(unit("remote:github.com/o/app", "own", None), false)];
        let render =
            |stopped| Briefing::after_loss("Release", vec![], stopped, own.clone()).render();
        let text = render(vec![unit("remote:github.com/o/app", "with-me", None)]);
        let (stopped, running) = text
            .split_once("These units are running")
            .expect("a list of its own");
        assert!(stopped.contains("in worktree with-me"), "{text}");
        assert!(!stopped.contains("in worktree own"), "{text}");
        assert!(running.contains("in worktree own, attempt 2"), "{text}");
        let none_stopped = render(vec![]);
        assert!(!none_stopped.contains("no live units"), "{none_stopped}");
        assert!(!none_stopped.contains("now stopped"), "{none_stopped}");
        assert!(none_stopped.contains("in worktree own"), "{none_stopped}");
        for text in [text, none_stopped] {
            assert!(!text.to_lowercase().contains("daemon"), "{text}");
            assert!(!text.contains("gone"), "{text}");
        }
    }

    const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn the_briefing_after_a_loss_says_nothing_about_the_area_until_its_fate_is_known() {
        // #2460 M5 (FR-011 amended): the area sentence is the start's to add (AreaFate).
        let text = Briefing::after_loss("Release", vec![], vec![], vec![]).render();
        assert!(text.contains("previous session was lost"), "{text}");
        assert!(!text.contains("gone"), "{text}");
        assert!(!text.contains("restored"), "{text}");
    }

    #[test]
    fn a_restored_area_is_named_with_its_backup_head_and_what_may_be_missing() {
        for base in [
            Briefing::after_loss(
                "Release",
                vec!["p".into()],
                vec![unit("p", "w", None)],
                vec![],
            ),
            Briefing::first("Release", vec!["p".into()]),
        ] {
            let text = AreaFate::Restored { head: HEAD.into() }.append_to(base.render());
            assert!(text.starts_with(&base.render()), "{text}");
            assert!(text.contains("restored from its last backup"), "{text}");
            assert!(text.contains(HEAD), "{text}");
            assert!(text.contains("may be missing"), "{text}");
            assert!(!text.contains("gone"), "{text}");
            assert!(!text.to_lowercase().contains("daemon"), "{text}");
        }
    }

    /// #2956 FR-022: only what is there is named, and what a hold means is said with it.
    #[test]
    fn a_new_session_is_told_of_the_tasks_on_hold_and_the_first_tasks() {
        assert_eq!(orders_paragraph(&[], &[]), "");
        let held = HeldTask {
            id: "t1".into(),
            title: "Paging".into(),
            by: "jaro".into(),
            since: 1_700_000_000,
        };
        let text = orders_paragraph(&[held], &[("t2".into(), "Fix the checks".into())]);
        for said in [
            "\"Paging\" (t1), put on hold by jaro at 2023-11-14T22:13:20Z",
            "do not restart, replace or close them",
            "only when the user asks",
            "\"Fix the checks\" (t2)",
        ] {
            assert!(text.contains(said), "{said}: {text}");
        }
        let first_only = orders_paragraph(&[], &[("t2".into(), "x".into())]);
        assert!(!first_only.contains("on hold"));
    }

    #[test]
    fn a_gone_area_is_named_as_gone_and_starting_empty() {
        for base in [
            Briefing::after_loss("Release", vec![], vec![], vec![]),
            Briefing::first("Release", vec![]),
        ] {
            let text = AreaFate::Gone.append_to(base.render());
            assert!(text.starts_with(&base.render()), "{text}");
            assert!(text.contains("state area is gone"), "{text}");
            assert!(
                text.contains("memory.md, decisions.md and notes/"),
                "{text}"
            );
            assert!(!text.contains("restored"), "{text}");
            assert!(!text.to_lowercase().contains("daemon"), "{text}");
        }
    }

    #[test]
    fn a_unit_of_a_repository_with_no_remote_is_named_by_its_path_alone() {
        let text = Briefing::after_loss(
            "Release",
            vec![],
            vec![unit("local:prov-0a1b:/var/lib/repo", "w", None)],
            vec![],
        )
        .render();
        assert!(
            text.contains("- local:/var/lib/repo in worktree w"),
            "{text}"
        );
        assert!(!text.contains("prov-0a1b"), "{text}");
    }

    #[test]
    fn the_briefing_after_a_session_end_keeps_the_area_and_lists_live_units() {
        let none = Briefing::after_session_end("Release", vec![], vec![]).render();
        assert!(none.contains("no live units"), "{none}");
        assert!(none.contains(NO_PROJECTS), "{none}");
        let text =
            Briefing::after_session_end("Release", vec![], vec![runs(unit("p", "w", None), false)])
                .render();
        assert!(text.contains("p in worktree w, attempt 2\n"), "{text}");
        assert!(text.contains("is kept"), "{text}");
        assert!(!text.contains("gone"), "{text}");
        assert!(!text.to_lowercase().contains("daemon"), "{text}");
    }

    #[test]
    fn the_ledger_mirror_lists_each_unit_or_says_there_is_none() {
        use crate::coordination::unit::{UnitId, UnitRecord, UnitState};
        assert!(ledger_mirror("Release", &[]).contains("No units yet."));
        let unit = UnitRecord {
            id: UnitId::new("u1"),
            project: "remote:github.com/o/app".into(),
            worktree: "fix-1".into(),
            coordinator: crate::coordination::unit::CoordinatorId::new("c1"),
            attempt: 2,
            state: UnitState::Running,
            pr: Some(7),
        };
        let text = ledger_mirror("Release", &[unit]);
        assert!(text.starts_with("# Ledger of Release\n"), "{text}");
        assert!(
            text.contains("| remote:github.com/o/app | fix-1 | 2 | running | #7 |"),
            "{text}"
        );
    }
}
