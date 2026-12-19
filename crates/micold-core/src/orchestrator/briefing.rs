//! The coordinator session's first prompt (#2460, FR-011, FR-021, SC-006).
//!
//! A briefing is built from orchestrator state only: the coordinator's name and its selected
//! projects. It has no daemon field, so no briefing can name a daemon (#2450 FR-009). Milestone 3
//! adds the briefings after a loss and after a session end.

/// The sentence a coordinator with no selected project is briefed with (FR-021).
pub const NO_PROJECTS: &str = "You have no projects selected yet.";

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
}

impl Briefing {
    /// The briefing of a coordinator's first session (FR-011 first start, FR-021).
    pub fn first(name: impl Into<String>, projects: Vec<String>) -> Self {
        Self::First {
            name: name.into(),
            projects,
        }
    }

    /// The session's first prompt.
    pub fn render(&self) -> String {
        match self {
            Self::First { name, projects } => {
                let mut text = format!("You are the coordinator \"{name}\".\n\n");
                text.push_str(&projects_paragraph(projects));
                text.push_str(STATE_AREA);
                text
            }
        }
    }
}

/// The selection paragraph: each project on its own line, or the no-projects sentence.
fn projects_paragraph(projects: &[String]) -> String {
    if projects.is_empty() {
        return format!("{NO_PROJECTS}\n\n");
    }
    let mut text = String::from("Your projects:\n");
    for project in projects {
        text.push_str(&format!("- {project}\n"));
    }
    text.push('\n');
    text
}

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

    #[test]
    fn a_briefing_never_names_a_daemon() {
        // The inputs carry no daemon; the fixed text must not mention one either (SC-006).
        let text = first("Release", &["p"]).to_lowercase();
        assert!(!text.contains("daemon"), "{text}");
    }

    #[test]
    fn the_ledger_mirror_lists_each_unit_or_says_there_is_none() {
        use crate::orchestrator::unit::{UnitId, UnitRecord, UnitState};
        assert!(ledger_mirror("Release", &[]).contains("No units yet."));
        let unit = UnitRecord {
            id: UnitId::new("u1"),
            project: "remote:github.com/o/app".into(),
            worktree: "fix-1".into(),
            coordinator: crate::orchestrator::CoordinatorId::new("c1"),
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
