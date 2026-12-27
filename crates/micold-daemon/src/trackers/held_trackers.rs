//! The issue tracker of each project a work order handed this daemon (#2341, FR-010): held in
//! memory with the task that carried it and dropped when the task ends. Never written to disk, so a
//! restart reads as "none held" and the daemon follows its own switches again (FR-013).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use micold_core::coordination::work_order::{OrderTracker, TaskId};
use micold_core::trackers::github::GithubRepo;
use micold_core::workspaces::project_registry::TrackerKind;

/// Why a project's GitHub issues cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssuesOff {
    /// No tracker is held and the daemon's own *GitHub issues* switch is off.
    Switch,
    /// The project's tracker is another kind (`Jira` or `None`).
    Tracker(TrackerKind),
}

impl IssuesOff {
    /// The refusal text of an agent's `create_worktree` from an issue.
    pub fn message(self) -> String {
        match self {
            Self::Switch => "GitHub issues are turned off in Settings (GitHub). Give a branch, or \
                 type, ticket and name instead."
                .to_owned(),
            Self::Tracker(kind) => {
                let name = if kind == TrackerKind::Jira {
                    "Jira"
                } else {
                    "None"
                };
                format!(
                    "this project's issue tracker is {name} (its Issue tracker settings). Give a \
                     branch, or type, ticket and name instead."
                )
            }
        }
    }
}

/// The trackers held, oldest first, so the latest order of a project decides.
#[derive(Default)]
pub struct HeldTrackers(Mutex<Vec<(TaskId, PathBuf, OrderTracker)>>);

impl HeldTrackers {
    fn locked(&self) -> std::sync::MutexGuard<'_, Vec<(TaskId, PathBuf, OrderTracker)>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Hold `tracker` for `project` with `task`, replacing what `task` held. The project's other
    /// tasks take it too, so a task that ends later cannot bring an older setting back.
    pub fn hold(&self, task: &TaskId, project: &Path, tracker: OrderTracker) {
        let mut held = self.locked();
        held.retain(|(t, _, _)| t != task);
        for (_, _, t) in held.iter_mut().filter(|(_, p, _)| p == project) {
            *t = tracker.clone();
        }
        held.push((task.clone(), project.to_path_buf(), tracker));
    }

    /// Drop what `task` held.
    pub fn end(&self, task: &TaskId) {
        self.locked().retain(|(t, _, _)| t != task);
    }

    /// The tracker last held for `project`.
    pub fn of(&self, project: &Path) -> Option<OrderTracker> {
        self.locked()
            .iter()
            .rev()
            .find(|(_, p, _)| p == project)
            .map(|(_, _, tracker)| tracker.clone())
    }

    /// Where `project`'s GitHub issues are read from: the repository to read, `None` for the
    /// project's remote, or why they are not read. With no tracker held the daemon's own switch
    /// `github_switch` decides (FR-013).
    pub fn github_issues(
        &self,
        project: &Path,
        github_switch: bool,
    ) -> Result<Option<GithubRepo>, IssuesOff> {
        match self.of(project) {
            Some(OrderTracker {
                kind: TrackerKind::GithubIssues,
                github_repository,
            }) => Ok(github_repository),
            Some(other) => Err(IssuesOff::Tracker(other.kind)),
            None if github_switch => Ok(None),
            None => Err(IssuesOff::Switch),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracker(kind: TrackerKind, repo: Option<&str>) -> OrderTracker {
        OrderTracker {
            kind,
            github_repository: repo.and_then(|r| GithubRepo::parse_entry(r).ok()),
        }
    }

    #[test]
    fn a_held_tracker_decides_over_the_switch_and_the_latest_order_wins() {
        let held = HeldTrackers::default();
        let project = Path::new("/p");
        assert_eq!(held.github_issues(project, true), Ok(None), "switch on");
        assert_eq!(held.github_issues(project, false), Err(IssuesOff::Switch));
        held.hold(&TaskId::new("a"), project, tracker(TrackerKind::Jira, None));
        assert_eq!(
            held.github_issues(project, true),
            Err(IssuesOff::Tracker(TrackerKind::Jira)),
            "the switch no longer decides"
        );
        held.hold(
            &TaskId::new("b"),
            project,
            tracker(TrackerKind::GithubIssues, Some("acme/issues")),
        );
        assert_eq!(
            held.github_issues(project, false),
            Ok(GithubRepo::parse_entry("acme/issues").ok()),
            "the later order, whatever the switch"
        );
        held.end(&TaskId::new("b"));
        assert_eq!(
            held.github_issues(project, true),
            Ok(GithubRepo::parse_entry("acme/issues").ok()),
            "an older task does not bring its older setting back"
        );
        held.end(&TaskId::new("a"));
        assert_eq!(
            held.github_issues(project, true),
            Ok(None),
            "dropped with its task"
        );
        assert_eq!(held.github_issues(Path::new("/q"), true), Ok(None));
    }

    #[test]
    fn the_refusal_names_the_projects_tracker_setting() {
        let jira = IssuesOff::Tracker(TrackerKind::Jira).message();
        assert!(jira.contains("tracker is Jira") && jira.contains("Issue tracker settings"));
        assert!(IssuesOff::Tracker(TrackerKind::None)
            .message()
            .contains("tracker is None"));
        assert!(IssuesOff::Switch
            .message()
            .contains("turned off in Settings (GitHub)"));
    }
}
