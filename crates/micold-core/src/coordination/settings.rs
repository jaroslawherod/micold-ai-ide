//! Coordinator-level settings with per-task overrides (#3247): the one rule that says which value
//! holds (FR-002) and the values a coordinator stores. Pure: the orchestrator reads and writes the
//! rows.

pub mod approval;

use std::ops::RangeInclusive;

// Part of the platform, which carries them on the wire and may not import them from here.
pub use crate::platform::setting_wire::{
    Approval, CoordinatorSetting, Source, TaskSetting, MAX_CI_BOUNCES, MAX_WAITING_IN_PLAN,
    REVIEW_REMINDER_HOURS,
};

use approval::Waiver;

use super::kanban::{KanbanOverride, Pace};

/// A value and where it comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InForce<T> {
    /// The value.
    pub value: T,
    /// Its level.
    pub source: Source,
}

/// The value in force (FR-002): the task's, else the coordinator's, else the project's with its
/// identity, else the installation's `default`. A setting without a level passes `None` for it.
pub fn resolve<T>(
    task: Option<T>,
    coordinator: Option<T>,
    project: Option<(&str, T)>,
    default: T,
) -> InForce<T> {
    let (value, source) = match (task, coordinator, project) {
        (Some(value), _, _) => (value, Source::Task),
        (None, Some(value), _) => (value, Source::Coordinator),
        (None, None, Some((identity, value))) => (
            value,
            Source::Project {
                identity: identity.to_string(),
            },
        ),
        (None, None, None) => (default, Source::Installation),
    };
    InForce { value, source }
}

/// The values of one coordinator; `None`: it has none of its own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoordinatorSettings {
    /// See [`CoordinatorSetting::Approval`].
    pub approval: Option<Approval>,
    /// Whether its workers fix failed checks and conflicts themselves (#3072): `Some(false)` for
    /// off, `None` for on, which counts as the installation default (FR-019).
    pub auto_fix: Option<bool>,
    /// See [`CoordinatorSetting::MaxCiBounces`].
    pub max_ci_bounces: Option<u32>,
    /// See [`CoordinatorSetting::AutoStart`].
    pub auto_start: Option<bool>,
    /// See [`CoordinatorSetting::MaxWaitingInPlan`].
    pub max_waiting_in_plan: Option<u32>,
    /// See [`CoordinatorSetting::ReviewReminderHours`].
    pub review_reminder_hours: Option<u32>,
}

/// The pace in force for a coordinator's tasks of one project, or for one of its tasks, each value
/// with where it comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaceInForce {
    /// See [`Pace::max_ci_bounces`].
    pub max_ci_bounces: InForce<u32>,
    /// See [`Pace::auto_start`].
    pub auto_start: InForce<bool>,
    /// See [`Pace::max_waiting_in_plan`].
    pub max_waiting_in_plan: InForce<u32>,
    /// See [`Pace::review_reminder_hours`].
    pub review_reminder_hours: InForce<u32>,
}

impl PaceInForce {
    /// These values with the overrides of one task: only `max_ci_bounces` has that level.
    pub fn with_task(mut self, task: &TaskSettings) -> Self {
        if let Some(value) = task.max_ci_bounces {
            self.max_ci_bounces = InForce {
                value,
                source: Source::Task,
            };
        }
        self
    }

    /// The values alone.
    pub fn values(&self) -> Pace {
        Pace {
            max_ci_bounces: self.max_ci_bounces.value,
            review_reminder_hours: self.review_reminder_hours.value,
            auto_start: self.auto_start.value,
            max_waiting_in_plan: self.max_waiting_in_plan.value,
        }
    }
}

impl CoordinatorSettings {
    /// The values of a coordinator's stored `(setting, value)` rows and its `auto_fix` column, and
    /// the names of the settings that could not be read, for the caller to log. An unreadable
    /// approval counts as required, anything else unreadable as absent.
    pub fn read<'a>(
        rows: impl IntoIterator<Item = (&'a str, &'a str)>,
        auto_fix: bool,
    ) -> (Self, Vec<&'a str>) {
        let mut settings = Self {
            approval: None,
            auto_fix: (!auto_fix).then_some(false),
            ..Self::default()
        };
        let mut unreadable = Vec::new();
        for (setting, value) in rows {
            match CoordinatorSetting::parse(setting, value) {
                Some(CoordinatorSetting::Approval(value)) => settings.approval = Some(value),
                Some(CoordinatorSetting::MaxCiBounces(value)) => {
                    settings.max_ci_bounces = Some(value);
                }
                Some(CoordinatorSetting::AutoStart(value)) => settings.auto_start = Some(value),
                Some(CoordinatorSetting::MaxWaitingInPlan(value)) => {
                    settings.max_waiting_in_plan = Some(value);
                }
                Some(CoordinatorSetting::ReviewReminderHours(value)) => {
                    settings.review_reminder_hours = Some(value);
                }
                None => {
                    if setting == "approval" {
                        settings.approval = Some(Approval::default());
                    }
                    unreadable.push(setting);
                }
            }
        }
        (settings, unreadable)
    }

    /// The pace for its tasks of the project `identity`: its own value, else the one `project` sets,
    /// else the `installation`'s.
    pub fn pace(
        &self,
        identity: &str,
        project: Option<&KanbanOverride>,
        installation: &Pace,
    ) -> PaceInForce {
        let rules = project.map(|own| &own.rules);
        // A value the project wrote outside its range does not hold there.
        let number = |written: Option<i64>, range: RangeInclusive<u32>| {
            written
                .and_then(|written| u32::try_from(written).ok())
                .filter(|written| range.contains(written))
                .map(|written| (identity, written))
        };
        PaceInForce {
            max_ci_bounces: resolve(
                None,
                self.max_ci_bounces,
                number(rules.and_then(|r| r.max_ci_bounces), MAX_CI_BOUNCES),
                installation.max_ci_bounces,
            ),
            auto_start: resolve(
                None,
                self.auto_start,
                rules.and_then(|r| r.auto_start).map(|on| (identity, on)),
                installation.auto_start,
            ),
            max_waiting_in_plan: resolve(
                None,
                self.max_waiting_in_plan,
                number(
                    rules.and_then(|r| r.max_waiting_in_plan),
                    MAX_WAITING_IN_PLAN,
                ),
                installation.max_waiting_in_plan,
            ),
            review_reminder_hours: resolve(
                None,
                self.review_reminder_hours,
                number(
                    rules.and_then(|r| r.review_reminder_hours),
                    REVIEW_REMINDER_HOURS,
                ),
                installation.review_reminder_hours,
            ),
        }
    }
}

/// The `setting` of the row that says when the owner set "required" at a task.
pub const APPROVAL_REQUIRED: &str = "approval_required";
/// The `setting` of the row that holds a task's [`Waiver`] as JSON.
pub const APPROVAL_WAIVED: &str = "approval_waived";

/// The overrides of one task; `None`: it has none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskSettings {
    /// When the owner set "required" here, Unix milliseconds; `i64::MAX` when that cannot be read.
    pub approval_required: Option<i64>,
    /// Its own "not required".
    pub approval_waived: Option<Waiver>,
    /// See [`TaskSetting::MaxCiBounces`].
    pub max_ci_bounces: Option<u32>,
}

impl TaskSettings {
    /// The overrides of a task's stored `(setting, value)` rows, and the names of the settings that
    /// could not be read, for the caller to log. An unreadable approval counts as required, anything
    /// else unreadable as absent.
    pub fn read<'a>(rows: impl IntoIterator<Item = (&'a str, &'a str)>) -> (Self, Vec<&'a str>) {
        let mut settings = Self::default();
        let mut unreadable = Vec::new();
        let mut required_unreadable = false;
        for (setting, value) in rows {
            match setting {
                APPROVAL_REQUIRED => match value.parse() {
                    Ok(at) => settings.approval_required = Some(at),
                    Err(_) => {
                        unreadable.push(setting);
                        required_unreadable = true;
                    }
                },
                APPROVAL_WAIVED => match serde_json::from_str(value) {
                    Ok(waiver) => settings.approval_waived = Some(waiver),
                    Err(_) => {
                        unreadable.push(setting);
                        required_unreadable = true;
                    }
                },
                _ => match TaskSetting::parse(setting, value) {
                    Some(TaskSetting::MaxCiBounces(value)) => {
                        settings.max_ci_bounces = Some(value);
                    }
                    // The approval is stored in the two rows above, not under its own name.
                    Some(TaskSetting::Approval(_)) | None => unreadable.push(setting),
                },
            }
        }
        if required_unreadable {
            settings.approval_required.get_or_insert(i64::MAX);
        }
        (settings, unreadable)
    }
}
