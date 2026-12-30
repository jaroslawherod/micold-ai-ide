//! Coordinator-level settings with per-task overrides (#3247): the one rule that says which value
//! holds (FR-002) and the values a coordinator stores. Pure: the orchestrator reads and writes the
//! rows.

pub mod approval;

// Part of the platform, which carries them on the wire and may not import them from here.
pub use crate::platform::setting_wire::{Approval, CoordinatorSetting, Source};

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
