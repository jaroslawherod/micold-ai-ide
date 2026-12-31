//! The approval in force of each task and what a change of it reaches (#3247, data-model.md
//! *Approval* and *Preview*). Pure: the orchestrator loads the values and stores the change.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{resolve, Approval, InForce, Source};
use crate::coordination::board::Phase;
pub use crate::platform::setting_wire::{ApprovalChange, ApprovalPreview};

/// A task's own "not required", as `approval_waived` stores it (data-model.md, *Storage*).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Waiver {
    /// The task's pull requests when the owner set it, as `<repository>#<number>`.
    pub prs: BTreeSet<String>,
    /// Once it is void: the task that needs the approval of a pull request reported since (R5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub void_by: Option<String>,
}

/// What the approval of a task depends on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApprovalTask {
    /// Its id.
    pub id: String,
    /// Its project's registry identity.
    pub project: String,
    /// The coordinator whose queue holds it.
    pub coordinator: String,
    /// Its phase; `None` once it ended.
    pub phase: Option<Phase>,
    /// Its title, which names it as the source of a linked "required".
    pub title: String,
    /// Its GitHub issue: the repository's label and the number.
    pub issue: Option<(String, u64)>,
    /// Every pull request it reported, as `<repository>#<number>`.
    pub prs: BTreeSet<String>,
    /// When it was queued, in any unit that orders tasks.
    pub created_at: i64,
    /// When the owner set "required" here, Unix milliseconds.
    pub required: Option<i64>,
    /// Its own "not required".
    pub waived: Option<Waiver>,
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

/// What [`approvals`] computes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Approvals {
    /// The approval in force of each task, ended ones too, by task id.
    pub in_force: BTreeMap<String, InForce<Approval>>,
    /// The waivers that are void now and not marked so: task id to the other task (R5).
    pub voided: BTreeMap<String, String>,
}

/// What the control of a task's approval shows (FR-018, FR-038).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// The choice shown; `None` is "default".
    pub choice: Option<Approval>,
    /// The value in force.
    pub in_force: InForce<Approval>,
    /// What "default" stands for.
    pub default: InForce<Approval>,
}

/// What an owner's choice did to the task list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applied {
    /// The waivers that [`settle`] marked before the choice: task id to the other task.
    pub voided: BTreeMap<String, String>,
    /// The ids of the tasks whose `required` or `waived` the choice itself changed.
    pub changed: BTreeSet<String>,
    /// Whether it lifted a "required" of linked tasks.
    pub lift: bool,
}

/// The approval in force of each task and the waivers that became void (data-model.md, *Approval*).
/// The order of `tasks` does not matter.
pub fn approvals(tasks: &[ApprovalTask], values: &ApprovalValues) -> Approvals {
    Linked::new(tasks, values).approvals()
}

/// Marks on `tasks` the waivers that are void now, and returns them: what the orchestrator stores
/// before any change (R5).
pub fn settle(tasks: &mut [ApprovalTask], values: &ApprovalValues) -> BTreeMap<String, String> {
    let voided = approvals(tasks, values).voided;
    for task in tasks {
        if let (Some(by), Some(waiver)) = (voided.get(&task.id), task.waived.as_mut()) {
            waiver.void_by = Some(by.clone());
        }
    }
    voided
}

/// The choice shown and what "default" stands for, per task id.
pub fn shown(tasks: &[ApprovalTask], values: &ApprovalValues) -> BTreeMap<String, Shown> {
    let linked = Linked::new(tasks, values);
    let mut held = linked.approvals().in_force;
    let row = |(i, task): (usize, &ApprovalTask)| {
        let in_force = held.remove(&task.id)?;
        let choice = choice_of(&in_force);
        let default = match choice {
            None => in_force.clone(),
            // It loses its waiver and follows the "required" of its group, if there is one.
            Some(Approval::NotRequired) => linked
                .required_of_group(i)
                .unwrap_or_else(|| values.in_force(&task.coordinator, &task.project)),
            // The lift leaves nothing above the coordinator.
            Some(Approval::Required) => values.in_force(&task.coordinator, &task.project),
        };
        let shown = Shown {
            choice,
            in_force,
            default,
        };
        Some((task.id.clone(), shown))
    };
    tasks.iter().enumerate().filter_map(row).collect()
}

/// Applies the owner's choice `value` (`None` is "default") at task `id`, set at `now_ms`, after
/// [`settle`] (data-model.md, *Changes*). A choice that is shown already changes nothing, and so
/// does an unknown task. An ended task is for the caller to refuse.
pub fn apply(
    tasks: &mut [ApprovalTask],
    values: &ApprovalValues,
    id: &str,
    value: Option<Approval>,
    now_ms: i64,
) -> Applied {
    let mut done = Applied {
        voided: settle(tasks, values),
        ..Applied::default()
    };
    let Some(at) = tasks.iter().position(|t| t.id == id) else {
        return done;
    };
    let shown = approvals(tasks, values)
        .in_force
        .get(id)
        .and_then(choice_of);
    if shown == value {
        return done;
    }
    let task = &mut tasks[at];
    match value {
        Some(Approval::Required) => {
            task.required.get_or_insert(now_ms);
            task.waived = None;
        }
        Some(Approval::NotRequired) => {
            task.waived = Some(Waiver {
                prs: task.prs.clone(),
                void_by: None,
            });
        }
        None if shown == Some(Approval::NotRequired) => task.waived = None,
        None => {
            done.lift = true;
            let groups = groups(tasks);
            let lifted = groups[at];
            for (task, group) in tasks.iter_mut().zip(groups) {
                if group != lifted {
                    continue;
                }
                let void = task.waived.as_ref().is_some_and(|w| w.void_by.is_some());
                if void {
                    task.waived = None;
                }
                if task.required.take().is_some() || void {
                    done.changed.insert(task.id.clone());
                }
            }
            return done;
        }
    }
    done.changed.insert(id.to_string());
    done
}

/// The choice that shows a value held: one that comes from a task is chosen (FR-038).
fn choice_of(held: &InForce<Approval>) -> Option<Approval> {
    matches!(held.source, Source::Task | Source::LinkedTask { .. }).then_some(held.value)
}

/// The group of each task, named by the place of one of its tasks: tasks of one project with the
/// same issue or a common pull request, joined transitively.
fn groups(tasks: &[ApprovalTask]) -> Vec<usize> {
    fn root(parents: &mut [usize], mut at: usize) -> usize {
        while parents[at] != at {
            parents[at] = parents[parents[at]];
            at = parents[at];
        }
        at
    }
    let mut parents: Vec<usize> = (0..tasks.len()).collect();
    let mut of_issue = BTreeMap::new();
    let mut of_pr = BTreeMap::new();
    for (at, task) in tasks.iter().enumerate() {
        let project = task.project.as_str();
        let issue = task.issue.as_ref();
        let by_issue = issue.map(|issue| *of_issue.entry((project, issue)).or_insert(at));
        let by_prs = task
            .prs
            .iter()
            .map(|pr| *of_pr.entry((project, pr)).or_insert(at));
        for other in by_issue.into_iter().chain(by_prs) {
            let (a, b) = (root(&mut parents, at), root(&mut parents, other));
            parents[a] = b;
        }
    }
    (0..tasks.len()).map(|at| root(&mut parents, at)).collect()
}

/// The tasks with their groups.
struct Linked<'a> {
    tasks: &'a [ApprovalTask],
    values: &'a ApprovalValues,
    /// See [`groups`].
    groups: Vec<usize>,
    /// By group, the place of the task where "required" was set earliest, then the smallest id.
    required: BTreeMap<usize, usize>,
    titles: BTreeMap<&'a str, &'a str>,
}

impl<'a> Linked<'a> {
    fn new(tasks: &'a [ApprovalTask], values: &'a ApprovalValues) -> Self {
        let groups = groups(tasks);
        let mut required = BTreeMap::new();
        let set_at = |at: usize| (tasks[at].required, &tasks[at].id);
        for (at, task) in tasks.iter().enumerate() {
            if task.required.is_some() {
                let first = required.entry(groups[at]).or_insert(at);
                if set_at(at) < set_at(*first) {
                    *first = at;
                }
            }
        }
        let titles = tasks
            .iter()
            .map(|t| (t.id.as_str(), t.title.as_str()))
            .collect();
        Self {
            tasks,
            values,
            groups,
            required,
            titles,
        }
    }

    fn linked_to(&self, id: &str) -> InForce<Approval> {
        InForce {
            value: Approval::Required,
            source: Source::LinkedTask {
                id: id.to_string(),
                title: self.titles.get(id).copied().unwrap_or_default().to_string(),
            },
        }
    }

    /// The "required" that the group of the task at `at` has, as that task reads it.
    fn required_of_group(&self, at: usize) -> Option<InForce<Approval>> {
        let first = *self.required.get(&self.groups[at])?;
        Some(if first == at {
            InForce {
                value: Approval::Required,
                source: Source::Task,
            }
        } else {
            self.linked_to(&self.tasks[first].id)
        })
    }

    /// The value of the task at `at`; `voided` is the other task when its waiver is void now.
    fn held(&self, at: usize, voided: Option<&str>) -> InForce<Approval> {
        let task = &self.tasks[at];
        let void_by = task
            .waived
            .as_ref()
            .map(|waiver| waiver.void_by.as_deref().or(voided));
        if void_by == Some(None) {
            return InForce {
                value: Approval::NotRequired,
                source: Source::Task,
            };
        }
        self.required_of_group(at)
            .or_else(|| void_by.flatten().map(|by| self.linked_to(by)))
            .unwrap_or_else(|| self.values.in_force(&task.coordinator, &task.project))
    }

    /// The waivers that are void now and not marked so, by the places of both tasks (R5): the
    /// least fixed point, found outwards from the tasks that need the approval without this rule.
    fn void_waivers(&self) -> BTreeMap<usize, usize> {
        // By pull request, the tasks whose waiver it would make void.
        let mut waiting: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (at, task) in self.tasks.iter().enumerate() {
            let Some(waiver) = task.waived.as_ref().filter(|w| w.void_by.is_none()) else {
                continue;
            };
            for pr in task.prs.difference(&waiver.prs) {
                waiting.entry(pr).or_default().push(at);
            }
        }
        let mut voided = BTreeMap::new();
        if waiting.is_empty() {
            return voided;
        }
        let mut found: Vec<usize> = (0..self.tasks.len())
            .filter(|at| self.held(*at, None).value == Approval::Required)
            .collect();
        // Level by level, so that the other task is the earliest of those that needed it first.
        while !found.is_empty() {
            found.sort_by_key(|at| (self.tasks[*at].created_at, &self.tasks[*at].id));
            let mut next = Vec::new();
            for by in found {
                for pr in &self.tasks[by].prs {
                    for at in waiting.remove(pr.as_str()).unwrap_or_default() {
                        voided.entry(at).or_insert_with(|| {
                            next.push(at);
                            by
                        });
                    }
                }
            }
            found = next;
        }
        voided
    }

    fn approvals(&self) -> Approvals {
        let voided = self.void_waivers();
        let id = |at: usize| self.tasks[at].id.clone();
        let in_force = (0..self.tasks.len())
            .map(|at| {
                let by = voided.get(&at).map(|by| self.tasks[*by].id.as_str());
                (id(at), self.held(at, by))
            })
            .collect();
        Approvals {
            in_force,
            voided: voided.iter().map(|(at, by)| (id(*at), id(*by))).collect(),
        }
    }
}

/// What `change` reaches, from the values before and after it. Both are taken after [`settle`].
pub fn preview(
    change: &ApprovalChange,
    tasks: &[ApprovalTask],
    values: &ApprovalValues,
) -> ApprovalPreview {
    let mut before = tasks.to_vec();
    settle(&mut before, values);
    let mut tasks_after = before.clone();
    let mut after = values.clone();
    let mut lift = false;
    let (projects, loosens_coordinator): (BTreeSet<&str>, bool) = match change {
        ApprovalChange::Task { task, value } => {
            // The time only orders sources, which a preview does not show.
            let done = apply(&mut tasks_after, values, task, *value, i64::MAX);
            let of_task = tasks.iter().find(|t| &t.id == task);
            let Some(of_task) = of_task.filter(|_| !done.changed.is_empty()) else {
                return ApprovalPreview::default();
            };
            lift = done.lift;
            (BTreeSet::from([of_task.project.as_str()]), false)
        }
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
    let was = approvals(&before, values).in_force;
    let will = approvals(&tasks_after, &after).in_force;
    let held = |of: &BTreeMap<String, InForce<Approval>>, id| of.get(id).map(|held| held.value);
    let loosened: Vec<&ApprovalTask> = tasks
        .iter()
        .filter(|t| t.phase.is_some())
        .filter(|t| held(&was, &t.id) == Some(Approval::Required))
        .filter(|t| held(&will, &t.id) == Some(Approval::NotRequired))
        .collect();
    let named: BTreeSet<&str> = loosened
        .iter()
        .filter(|t| lift || t.phase == Some(Phase::ReviewShip))
        .map(|t| t.id.as_str())
        .collect();
    let owned = |set: BTreeSet<&str>| set.into_iter().map(str::to_string).collect();
    let no_checks_green = projects
        .iter()
        .copied()
        .filter(|p| values.projects.get(*p).is_some_and(|v| v.no_checks_green))
        .collect();
    ApprovalPreview {
        needs_confirm: lift || loosens_coordinator || !loosened.is_empty(),
        projects: owned(projects),
        tasks: owned(named),
        no_checks_green: owned(no_checks_green),
        lift,
    }
}
