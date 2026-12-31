//! What the settings of a coordinator and of a task (#3247) say on the wire. The rules that use them
//! are in [`crate::coordination::settings`].

use std::borrow::Cow;
use std::ops::RangeInclusive;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The range of `max_ci_bounces`, at every level.
pub const MAX_CI_BOUNCES: RangeInclusive<u32> = 1..=20;
/// The range of `max_waiting_in_plan`, at every level.
pub const MAX_WAITING_IN_PLAN: RangeInclusive<u32> = 1..=100;
/// The range of `review_reminder_hours`, at every level.
pub const REVIEW_REMINDER_HOURS: RangeInclusive<u32> = 1..=720;

/// The whole number `text` says, when `range` has it.
fn number(text: &str, range: RangeInclusive<u32>) -> Option<u32> {
    text.parse().ok().filter(|number| range.contains(number))
}

/// Where a value in force comes from (FR-019). On the wire `{ level, id?, name? }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "level", rename_all = "snake_case")]
#[schemars(rename = "SettingSource")]
pub enum Source {
    /// The task's own override.
    Task,
    /// A "required" of a task linked to this one (FR-038).
    LinkedTask {
        /// That task's id.
        id: String,
        /// Its title.
        #[serde(rename = "name")]
        title: String,
    },
    /// The task's coordinator.
    Coordinator,
    /// The task's project.
    Project {
        /// Its registry identity.
        #[serde(rename = "id")]
        identity: String,
    },
    /// Nobody set it.
    Installation,
}

impl Source {
    /// Its text in the store and in the audit entry of a merge (FR-015). A linked task's "required"
    /// is a task's.
    pub fn as_text(&self) -> String {
        match self {
            Self::Task | Self::LinkedTask { .. } => "task".to_string(),
            Self::Coordinator => "coordinator".to_string(),
            Self::Project { identity } => format!("project:{identity}"),
            Self::Installation => "installation".to_string(),
        }
    }
}

/// Whether a merge needs the owner's approval.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Approval {
    /// The owner approves each merge. What holds where nobody set it.
    #[default]
    Required,
    /// A green pull request merges without one.
    NotRequired,
}

impl Approval {
    /// Its text in the store, on the wire and in the audit log.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Required => "required",
            Self::NotRequired => "not_required",
        }
    }

    /// The value `text` names.
    pub fn parse(text: &str) -> Option<Self> {
        [Self::Required, Self::NotRequired]
            .into_iter()
            .find(|value| value.as_str() == text)
    }

    /// The value of a project's `require_approval`.
    pub fn of_required(required: bool) -> Self {
        if required {
            Self::Required
        } else {
            Self::NotRequired
        }
    }
}

/// One value of a coordinator. One variant per setting that has the level: another one cannot be
/// named (FR-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "setting", content = "value", rename_all = "snake_case")]
pub enum CoordinatorSetting {
    /// Whether its tasks' merges need the owner's approval.
    Approval(Approval),
    /// How often failed checks return one of its tasks before a user is asked.
    MaxCiBounces(u32),
    /// Whether its queued tasks start by themselves when the board has room.
    AutoStart(bool),
    /// The most items of a project that wait in PLAN for IMPLEMENT before its tasks stop starting.
    MaxWaitingInPlan(u32),
    /// Hours in REVIEW/SHIP after which the user is reminded of one of its tasks.
    ReviewReminderHours(u32),
}

impl CoordinatorSetting {
    /// The setting's name in the store and in the audit log.
    pub fn name(self) -> &'static str {
        match self {
            Self::Approval(_) => "approval",
            Self::MaxCiBounces(_) => "max_ci_bounces",
            Self::AutoStart(_) => "auto_start",
            Self::MaxWaitingInPlan(_) => "max_waiting_in_plan",
            Self::ReviewReminderHours(_) => "review_reminder_hours",
        }
    }

    /// The value's text in the store and in the audit log.
    pub fn value_text(self) -> Cow<'static, str> {
        match self {
            Self::Approval(value) => value.as_str().into(),
            Self::AutoStart(on) => if on { "on" } else { "off" }.into(),
            Self::MaxCiBounces(number)
            | Self::MaxWaitingInPlan(number)
            | Self::ReviewReminderHours(number) => number.to_string().into(),
        }
    }

    /// The value of the setting `name` that `text` names; none for another setting or a value
    /// outside its range or choices.
    pub fn parse(name: &str, text: &str) -> Option<Self> {
        match name {
            "approval" => Approval::parse(text).map(Self::Approval),
            "max_ci_bounces" => number(text, MAX_CI_BOUNCES).map(Self::MaxCiBounces),
            "auto_start" => match text {
                "on" => Some(Self::AutoStart(true)),
                "off" => Some(Self::AutoStart(false)),
                _ => None,
            },
            "max_waiting_in_plan" => number(text, MAX_WAITING_IN_PLAN).map(Self::MaxWaitingInPlan),
            "review_reminder_hours" => {
                number(text, REVIEW_REMINDER_HOURS).map(Self::ReviewReminderHours)
            }
            _ => None,
        }
    }
}

/// One override of a task. One variant per setting with the level that is stored here: another one
/// cannot be named (FR-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "setting", content = "value", rename_all = "snake_case")]
pub enum TaskSetting {
    /// Whether its merge needs the owner's approval.
    Approval(Approval),
    /// How often failed checks return it before a user is asked.
    MaxCiBounces(u32),
}

impl TaskSetting {
    /// The setting's name in the audit log.
    pub fn name(self) -> &'static str {
        match self {
            Self::Approval(_) => "approval",
            Self::MaxCiBounces(_) => "max_ci_bounces",
        }
    }

    /// The value's text in the audit log.
    pub fn value_text(self) -> Cow<'static, str> {
        match self {
            Self::Approval(value) => value.as_str().into(),
            Self::MaxCiBounces(number) => number.to_string().into(),
        }
    }

    /// The value of the setting `name` that `text` names; none for a setting without this level
    /// here or a value outside its range or choices.
    pub fn parse(name: &str, text: &str) -> Option<Self> {
        match name {
            "approval" => Approval::parse(text).map(Self::Approval),
            "max_ci_bounces" => number(text, MAX_CI_BOUNCES).map(Self::MaxCiBounces),
            _ => None,
        }
    }
}

/// A change of the approval that an owner is about to make.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ApprovalChange {
    /// Choose for one task.
    Task {
        /// Its id.
        task: String,
        /// The choice; absent is "default".
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<Approval>,
    },
    /// Set or remove a coordinator's value.
    Coordinator {
        /// Its id.
        coordinator: String,
        /// The value; absent removes it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<Approval>,
    },
    /// Replace a coordinator's project selection.
    Projects {
        /// Its id.
        coordinator: String,
        /// The whole selection.
        projects: Vec<String>,
    },
    /// Set a project's `require_approval`.
    Project {
        /// Its registry identity.
        project: String,
        /// The value.
        required: bool,
    },
}

/// What an [`ApprovalChange`] reaches (FR-014). Every list is sorted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ApprovalPreview {
    /// The identities of the projects it reaches.
    pub projects: Vec<String>,
    /// The ids of the open tasks in REVIEW/SHIP that would no longer need the approval; for a
    /// lift, of all open tasks that would no longer need it, in any phase.
    pub tasks: Vec<String>,
    /// The projects of `projects` that count pull requests without checks as green.
    pub no_checks_green: Vec<String>,
    /// Whether the change needs the owner's confirmation.
    pub needs_confirm: bool,
    /// Whether it lifts a "required" of linked tasks: the confirmation then counts `tasks` too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lift: bool,
}
