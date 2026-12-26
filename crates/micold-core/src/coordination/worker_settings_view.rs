//! What a coordinator reads of the settings of its workers (#2996, FR-002, FR-032): the value in
//! force, where it comes from, the one that waits for the next pod, and how the project's value
//! stands to the limits. Pure.

use serde::Serialize;

use super::worker_tuning::{cpu_value, memory_value};
use crate::fleet::daemon_instance::worker_settings::{EffectiveSize, LimitMark};
use crate::fleet::daemon_instance::{SizeRange, WorkerSettingsSpec};
use crate::sessions::structured::effort::EffortLevel;
use crate::sessions::structured::model::ModelName;

/// The value of a setting that the CLI decides.
pub const CLI_DEFAULT: &str = "default";

/// A setting of a project's workers that has a value in every installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    /// Memory of the pod.
    Memory,
    /// Processor of the pod.
    Cpu,
    /// Model of the session.
    Model,
    /// Effort of the session.
    Effort,
}

impl Setting {
    /// Its name, as proposals, changes and the cluster have it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::Cpu => "cpu",
            Self::Model => "model",
            Self::Effort => "effort",
        }
    }

    /// What `spec` holds for it, with the limit it was confirmed above.
    fn written(self, spec: &WorkerSettingsSpec) -> Option<(&str, Option<&str>)> {
        let size = match self {
            Self::Memory => &spec.memory,
            Self::Cpu => &spec.cpu,
            Self::Model => return spec.model.as_ref().map(|name| (name.value.as_str(), None)),
            Self::Effort => return spec.effort.as_ref().map(|name| (name.value.as_str(), None)),
        };
        let size = size.as_ref()?;
        Some((size.value.as_str(), size.above_limit.as_deref()))
    }

    /// `size` in bytes or millicpus as evidence names it.
    fn named(self, size: u64) -> String {
        match self {
            Self::Memory => memory_value(size >> 20),
            _ => cpu_value(size),
        }
    }
}

/// Where the value in force comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// The administrator's template.
    Template,
    /// The CLI's own.
    Default,
    /// Named when the worker was started: by the call, or as the workers' default of its
    /// coordinator (#2811).
    ChosenAtStart,
    /// Confirmed by a user for the project.
    Project,
    /// Written, changed or removed in the cluster, past the runtime.
    Cluster,
}

/// How the project's value stands to what is allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    /// Outside the limits: the nearest one is used.
    CutToLimit,
    /// Above the largest limit, as the user confirmed it.
    AboveLimit,
    /// Not used, because of something that is said beside it.
    NotInEffect,
}

/// The newest change of one setting that a user confirmed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LastChange {
    /// Its id.
    pub id: String,
    /// The value it wrote; `None` when it removed the value.
    pub value: Option<String>,
    /// The limit that this value was confirmed above.
    pub above_limit: Option<String>,
}

/// One setting as a coordinator reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SettingView {
    /// Which.
    pub setting: &'static str,
    /// The value in force.
    pub value: String,
    /// Where it comes from; `None` when that could not be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    /// The value that waits for the worker's next pod.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waiting_value: Option<String>,
    /// How the project's value stands to what is allowed: that is `waiting_value` when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark: Option<Mark>,
    /// Why it is not in effect.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub because: Option<&'static str>,
    /// The range the administrator allows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed: Option<SizeRange>,
}

/// The project's values as they were read: the object, and the newest confirmed change of the
/// setting that is looked at.
#[derive(Debug, Clone, Copy, Default)]
pub struct Project<'a> {
    /// What the cluster has; `None` without an object.
    pub spec: Option<&'a WorkerSettingsSpec>,
    /// What the runtime wrote last.
    pub last: Option<&'a LastChange>,
}

impl Project<'_> {
    fn written(&self, setting: Setting) -> Option<(&str, Option<&str>)> {
        self.spec.and_then(|spec| setting.written(spec))
    }

    /// Whether what the cluster has is not what the last confirmed change wrote (data-model.md).
    fn is_of_cluster(&self, setting: Setting) -> bool {
        let changes = self.spec.map_or(&[][..], |spec| &spec.changes);
        let entry = changes.iter().find(|c| c.setting == setting.as_str());
        let wrote = self.last.and_then(|last| {
            let value = last.value.as_deref()?;
            Some((value, last.above_limit.as_deref()))
        });
        entry.map(|c| c.id.as_str()) != self.last.map(|last| last.id.as_str())
            || self.written(setting) != wrote
    }

    /// Where the value comes from that the next worker gets, `from_project` or `else_`.
    fn source(&self, setting: Setting, from_project: bool, else_: Source) -> Source {
        if self.is_of_cluster(setting) {
            Source::Cluster
        } else if from_project {
            Source::Project
        } else {
            else_
        }
    }
}

/// A size of the next pod of a worker of the project: `now` by its template and values. With
/// `running`, the one its pod has, which is in force until then.
#[must_use]
pub fn size(
    setting: Setting,
    running: Option<&str>,
    now: &EffectiveSize,
    template: u64,
    project: Project<'_>,
    allowed: SizeRange,
) -> SettingView {
    let next = setting.named(now.size);
    let mut view = SettingView {
        setting: setting.as_str(),
        value: next.clone(),
        source: Some(if now.ignored.is_some() {
            Source::Template
        } else {
            project.source(setting, now.from_project, Source::Template)
        }),
        waiting_value: None,
        mark: now.mark.map(|mark| match mark {
            LimitMark::CutToLimit => Mark::CutToLimit,
            LimitMark::AboveLimit => Mark::AboveLimit,
        }),
        because: now.ignored,
        allowed: Some(allowed),
    };
    if now.ignored.is_some() {
        view.mark = Some(Mark::NotInEffect);
    }
    if let Some(running) = running.filter(|running| *running != next) {
        // What the pod was made from is over: a value of the project, if it ever had one.
        let had = project.written(setting).is_some() || project.last.is_some();
        let of_project = had && running != setting.named(template);
        view.source = Some(if of_project {
            Source::Project
        } else {
            Source::Template
        });
        view.waiting_value = Some(next);
        view.value = running.to_owned();
    }
    view
}

/// The model or the effort that the next worker of the project gets when its start names none.
#[must_use]
pub fn name(setting: Setting, project: Project<'_>) -> SettingView {
    let written = project.written(setting).map(|(value, _)| value);
    let known = written.filter(|name| match setting {
        Setting::Effort => EffortLevel::parse(name).is_ok(),
        _ => ModelName::parse(name).is_ok(),
    });
    let ignored = written.is_some() && known.is_none();
    SettingView {
        source: Some(if ignored {
            Source::Default
        } else {
            project.source(setting, known.is_some(), Source::Default)
        }),
        mark: ignored.then_some(Mark::NotInEffect),
        because: ignored.then_some("the value is no name that a CLI can have"),
        ..in_session(setting, known)
    }
}

/// The model or the effort that a worker's session was started with.
#[must_use]
pub fn in_session(setting: Setting, chosen: Option<&str>) -> SettingView {
    SettingView {
        source: Some(chosen.map_or(Source::Default, |_| Source::ChosenAtStart)),
        ..untold(setting, chosen.unwrap_or(CLI_DEFAULT))
    }
}

/// A setting of which no more is known than `value`.
#[must_use]
pub fn untold(setting: Setting, value: &str) -> SettingView {
    SettingView {
        setting: setting.as_str(),
        value: value.to_owned(),
        source: None,
        waiting_value: None,
        mark: None,
        because: None,
        allowed: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::daemon_instance::worker_settings::{SettingChange, SizeSetting};

    const GIB: u64 = 1 << 30;

    fn limits() -> SizeRange {
        SizeRange {
            min: "1Gi".into(),
            max: "12Gi".into(),
        }
    }

    fn spec(memory: Option<&str>, change: Option<&str>) -> WorkerSettingsSpec {
        WorkerSettingsSpec {
            memory: memory.map(|value| SizeSetting {
                value: value.into(),
                above_limit: None,
            }),
            changes: change
                .map(|id| SettingChange {
                    setting: "memory".into(),
                    id: id.into(),
                })
                .into_iter()
                .collect(),
            ..WorkerSettingsSpec::default()
        }
    }

    fn wrote(id: &str, value: Option<&str>) -> LastChange {
        LastChange {
            id: id.into(),
            value: value.map(str::to_owned),
            above_limit: None,
        }
    }

    fn now(gib: u64, from_project: bool) -> EffectiveSize {
        EffectiveSize {
            size: gib * GIB,
            from_project,
            mark: None,
            ignored: None,
        }
    }

    /// The memory of a project whose template has 4Gi.
    fn memory(
        running: Option<&str>,
        now: &EffectiveSize,
        spec: Option<&WorkerSettingsSpec>,
        last: Option<&LastChange>,
    ) -> SettingView {
        let project = Project { spec, last };
        size(Setting::Memory, running, now, 4 * GIB, project, limits())
    }

    #[test]
    fn a_value_is_the_projects_only_when_the_runtime_wrote_it() {
        let source = |spec: Option<&WorkerSettingsSpec>, last: Option<&LastChange>| {
            let of_project = spec.is_some_and(|s| s.memory.is_some());
            let now = now(if of_project { 8 } else { 4 }, of_project);
            memory(None, &now, spec, last).source.unwrap()
        };
        let (eight, gone) = (wrote("c1", Some("8Gi")), wrote("c2", None));
        assert_eq!(source(None, None), Source::Template);
        let confirmed = spec(Some("8Gi"), Some("c1"));
        assert_eq!(source(Some(&confirmed), Some(&eight)), Source::Project);
        assert_eq!(source(Some(&confirmed), None), Source::Cluster);
        let other = spec(Some("8Gi"), None);
        assert_eq!(source(Some(&other), Some(&eight)), Source::Cluster);
        let edited = spec(Some("6Gi"), Some("c1"));
        assert_eq!(source(Some(&edited), Some(&eight)), Source::Cluster);
        let removed = spec(None, Some("c1"));
        assert_eq!(source(Some(&removed), Some(&eight)), Source::Cluster);
        assert_eq!(source(None, Some(&eight)), Source::Cluster);
        let confirmed_away = spec(None, Some("c2"));
        assert_eq!(source(Some(&confirmed_away), Some(&gone)), Source::Template);
    }

    #[test]
    fn a_running_pod_keeps_its_size_and_the_new_one_waits() {
        let (confirmed, eight) = (spec(Some("8Gi"), Some("c1")), wrote("c1", Some("8Gi")));
        let view = |running| memory(Some(running), &now(8, true), Some(&confirmed), Some(&eight));
        let of = |view: SettingView| (view.value, view.source.unwrap(), view.waiting_value);
        let waits = Some("8Gi".to_owned());
        assert_eq!(of(view("8Gi")), ("8Gi".into(), Source::Project, None));
        assert_eq!(
            of(view("4Gi")),
            ("4Gi".into(), Source::Template, waits.clone())
        );
        assert_eq!(of(view("6Gi")), ("6Gi".into(), Source::Project, waits));
        // The administrator changed the template, and the project never had a value.
        let view = memory(Some("3Gi"), &now(4, false), None, None);
        assert_eq!(
            of(view),
            ("3Gi".into(), Source::Template, Some("4Gi".into()))
        );
    }

    #[test]
    fn a_mark_says_how_the_projects_value_is_used() {
        let mark = |mark, ignored| {
            let now = EffectiveSize {
                mark,
                ignored,
                ..now(4, true)
            };
            let view = memory(None, &now, None, None);
            (view.mark, view.because)
        };
        assert_eq!(mark(None, None), (None, None));
        let cut = Some(LimitMark::CutToLimit);
        assert_eq!(mark(cut, None), (Some(Mark::CutToLimit), None));
        let above = Some(LimitMark::AboveLimit);
        assert_eq!(mark(above, None), (Some(Mark::AboveLimit), None));
        let ignored = (Some(Mark::NotInEffect), Some("no quantity"));
        assert_eq!(mark(None, Some("no quantity")), ignored);
    }

    #[test]
    fn a_name_that_no_cli_can_have_is_not_in_effect() {
        let named = |value: &str| {
            let spec = WorkerSettingsSpec {
                effort: Some(
                    crate::fleet::daemon_instance::worker_settings::NameSetting {
                        value: value.into(),
                    },
                ),
                ..WorkerSettingsSpec::default()
            };
            let project = Project {
                spec: Some(&spec),
                last: None,
            };
            name(Setting::Effort, project)
        };
        let good = named("high");
        assert_eq!((good.value.as_str(), good.mark), ("high", None));
        let bad = named("no such level");
        assert_eq!(
            (bad.value.as_str(), bad.mark),
            (CLI_DEFAULT, Some(Mark::NotInEffect))
        );
        let none = name(Setting::Model, Project::default());
        assert_eq!(
            (none.value.as_str(), none.source),
            (CLI_DEFAULT, Some(Source::Default))
        );
    }
}
