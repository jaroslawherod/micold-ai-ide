//! The approval in force of each task and what a change of it reaches (#3247, data-model.md
//! *Approval* and *Preview*). Pure: the orchestrator loads the values and stores the change.

use std::collections::{BTreeMap, BTreeSet};

use super::{resolve, Approval, InForce};
use crate::coordination::board::Phase;
pub use crate::platform::setting_wire::{ApprovalChange, ApprovalPreview};

/// What the approval of a task depends on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalTask {
    /// Its id.
    pub id: String,
    /// Its project's registry identity.
    pub project: String,
    /// The coordinator whose queue holds it.
    pub coordinator: String,
    /// Its phase; `None` once it ended.
    pub phase: Option<Phase>,
}

/// What a coordinator says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoordinatorValues {
    /// Its own value.
    pub approval: Option<Approval>,
    /// The projects it may use.
    pub projects: BTreeSet<String>,
}

/// What a registered project says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectValues {
    /// Its `require_approval`.
    pub required: bool,
    /// Its rule that counts pull requests without checks as green.
    pub no_checks_green: bool,
}

/// The values the approval comes from, below the task.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApprovalValues {
    /// By coordinator id.
    pub coordinators: BTreeMap<String, CoordinatorValues>,
    /// The registered projects, by identity.
    pub projects: BTreeMap<String, ProjectValues>,
}

impl ApprovalValues {
    /// The approval of a task of `coordinator` in `project`. A registered project's
    /// `require_approval` is its value; an unregistered one has none (research R12).
    pub fn in_force(&self, coordinator: &str, project: &str) -> InForce<Approval> {
        let own = self.coordinators.get(coordinator).and_then(|c| c.approval);
        let of_project = self
            .projects
            .get(project)
            .map(|p| (project, Approval::of_required(p.required)));
        resolve(None, own, of_project, Approval::default())
    }

    /// Whether going to `after` lets a merge of `coordinator` in `project` go without approval.
    fn loosens(&self, after: &Self, coordinator: &str, project: &str) -> bool {
        self.in_force(coordinator, project).value == Approval::Required
            && after.in_force(coordinator, project).value == Approval::NotRequired
    }
}

/// The approval in force of each task, ended ones too, by task id.
pub fn approvals(
    tasks: &[ApprovalTask],
    values: &ApprovalValues,
) -> BTreeMap<String, InForce<Approval>> {
    tasks
        .iter()
        .map(|t| (t.id.clone(), values.in_force(&t.coordinator, &t.project)))
        .collect()
}

/// What `change` reaches, from the values before and after it.
pub fn preview(
    change: &ApprovalChange,
    tasks: &[ApprovalTask],
    values: &ApprovalValues,
) -> ApprovalPreview {
    let mut after = values.clone();
    let (projects, loosens_coordinator): (BTreeSet<&str>, bool) = match change {
        ApprovalChange::Coordinator { coordinator, value } => {
            let Some(own) = after.coordinators.get_mut(coordinator) else {
                return ApprovalPreview::default();
            };
            own.approval = *value;
            // Its selection, and the projects of its open tasks that it selects no more.
            let of_tasks = tasks
                .iter()
                .filter(|t| t.phase.is_some() && &t.coordinator == coordinator)
                .map(|t| t.project.as_str());
            let reached: BTreeSet<&str> = values.coordinators[coordinator]
                .projects
                .iter()
                .map(String::as_str)
                .chain(of_tasks)
                .filter(|p| values.in_force(coordinator, p) != after.in_force(coordinator, p))
                .collect();
            let loosens = reached
                .iter()
                .any(|p| values.loosens(&after, coordinator, p));
            (reached, loosens)
        }
        ApprovalChange::Projects {
            coordinator,
            projects,
        } => {
            let Some(own) = values.coordinators.get(coordinator) else {
                return ApprovalPreview::default();
            };
            let added: BTreeSet<&str> = projects
                .iter()
                .filter(|p| !own.projects.contains(*p))
                .map(String::as_str)
                .collect();
            // FR-012: whatever the added project's own value is.
            let loosens = own.approval == Some(Approval::NotRequired) && !added.is_empty();
            (added, loosens)
        }
        ApprovalChange::Project { project, required } => {
            let Some(own) = after.projects.get_mut(project) else {
                return ApprovalPreview::default();
            };
            let changes = own.required != *required;
            own.required = *required;
            (
                changes.then_some(project.as_str()).into_iter().collect(),
                false,
            )
        }
    };
    let loosened: Vec<&ApprovalTask> = tasks
        .iter()
        .filter(|t| t.phase.is_some() && values.loosens(&after, &t.coordinator, &t.project))
        .collect();
    let in_review: BTreeSet<&str> = loosened
        .iter()
        .filter(|t| t.phase == Some(Phase::ReviewShip))
        .map(|t| t.id.as_str())
        .collect();
    let owned = |set: BTreeSet<&str>| set.into_iter().map(str::to_string).collect();
    let no_checks_green = projects
        .iter()
        .copied()
        .filter(|p| values.projects.get(*p).is_some_and(|v| v.no_checks_green))
        .collect();
    ApprovalPreview {
        needs_confirm: loosens_coordinator || !loosened.is_empty(),
        projects: owned(projects),
        tasks: owned(in_review),
        no_checks_green: owned(no_checks_green),
    }
}
