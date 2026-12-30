//! Coordinator-level settings with per-task overrides (#3247): the one rule that says which value
//! holds (FR-002) and the values a coordinator stores. Pure: the orchestrator reads and writes the
//! rows.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub mod approval;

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
}

impl CoordinatorSetting {
    /// The setting's name in the store and in the audit log.
    pub fn name(self) -> &'static str {
        match self {
            Self::Approval(_) => "approval",
        }
    }

    /// The value's text in the store and in the audit log.
    pub fn value_text(self) -> &'static str {
        match self {
            Self::Approval(value) => value.as_str(),
        }
    }
}

/// The values of one coordinator; `None`: it has none of its own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoordinatorSettings {
    /// See [`CoordinatorSetting::Approval`].
    pub approval: Option<Approval>,
    /// Whether its workers fix failed checks and conflicts themselves (#3072): `Some(false)` for
    /// off, `None` for on, which counts as the installation default (FR-019).
    pub auto_fix: Option<bool>,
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
        };
        let mut unreadable = Vec::new();
        for (setting, value) in rows {
            if setting == "approval" {
                let read = Approval::parse(value);
                if read.is_none() {
                    unreadable.push(setting);
                }
                settings.approval = Some(read.unwrap_or_default());
            } else {
                unreadable.push(setting);
            }
        }
        (settings, unreadable)
    }
}
