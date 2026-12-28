//! What a coordinator reads of the settings of its workers (#2996, FR-002, FR-032): the value in
//! force, where it comes from, the one that waits for the next pod, and how the project's value
//! stands to the limits. Pure.

use std::collections::BTreeMap;

pub use crate::platform::client_api::worker_tuning::{Mark, SettingView, Source};

use super::worker_tuning::{cpu_of, cpu_value, memory_of, memory_value};
use crate::access::credential_shape::{holds_credential, of_variable, Shape};
use crate::fleet::daemon_instance::worker_settings::{EffectiveSize, LimitMark, SizeOf};
use crate::fleet::daemon_instance::{SizeRange, WorkerSettingsSpec};
use crate::fleet::worker_report::NotInEffectCause;
use crate::sessions::additions::{is_name, misfit, Kind, Misfit, INSTRUCTIONS};
use crate::sessions::session_env::is_valid_name;
use crate::sessions::structured::effort::EffortLevel;
use crate::sessions::structured::model::ModelName;

/// The value of a setting that the CLI decides.
pub const CLI_DEFAULT: &str = "default";

/// The value of what was never measured, or cannot be read now.
pub const UNKNOWN: &str = "unknown";

/// What stands for a text or a variable that the project does not have.
pub const NONE: &str = "none";

/// The largest text of one setting, in bytes (FR-021, FR-023).
pub const MAX_TEXT_BYTES: usize = 64 * 1024;

/// How the name of a variable's setting begins.
const ENV: &str = "env:";

/// A setting of a project's workers that this release can change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Setting {
    /// Memory limit of the pod.
    Memory,
    /// Memory request of the pod (#3110).
    MemoryRequest,
    /// Processor of the pod.
    Cpu,
    /// Model of the session.
    Model,
    /// Effort of the session.
    Effort,
    /// The script that runs before the worker's sessions.
    StartupScript,
    /// A variable of the session and the script.
    Env(EnvKey),
    /// Instructions beside those of the repositories.
    Instructions,
    /// A skill, a hook or an MCP server.
    Addition(AdditionKey),
}

/// The setting of one addition: its kind, `:` and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdditionKey {
    kind: Kind,
    setting: String,
}

impl AdditionKey {
    /// What it is.
    #[must_use]
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// Its name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.setting[self.kind.as_str().len() + 1..]
    }
}

/// The setting of one variable: `env:` and the variable's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvKey(String);

impl EnvKey {
    /// The variable.
    #[must_use]
    pub fn variable(&self) -> &str {
        &self.0[ENV.len()..]
    }
}

impl Setting {
    /// The setting of the variable `name`.
    #[must_use]
    pub fn env(name: &str) -> Self {
        Self::Env(EnvKey(format!("{ENV}{name}")))
    }

    /// The setting of the addition `name` of `kind`.
    #[must_use]
    pub fn addition(kind: Kind, name: &str) -> Self {
        let setting = kind.setting(name);
        Self::Addition(AdditionKey { kind, setting })
    }

    /// Its name, as proposals, changes and the cluster have it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Memory => "memory",
            Self::MemoryRequest => "memory_request",
            Self::Cpu => "cpu",
            Self::Model => "model",
            Self::Effort => "effort",
            Self::StartupScript => "startup_script",
            Self::Env(key) => &key.0,
            Self::Instructions => INSTRUCTIONS,
            Self::Addition(key) => &key.setting,
        }
    }

    /// The setting with the name `text`; `None` for any other text.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "memory" => Self::Memory,
            "memory_request" => Self::MemoryRequest,
            "cpu" => Self::Cpu,
            "model" => Self::Model,
            "effort" => Self::Effort,
            "startup_script" => Self::StartupScript,
            INSTRUCTIONS => Self::Instructions,
            _ => {
                let (kind, name) = text.split_once(':').filter(|(_, name)| !name.is_empty())?;
                if kind == ENV.trim_end_matches(':') {
                    return Some(Self::env(name));
                }
                let kind = Kind::ALL.into_iter().find(|known| known.as_str() == kind)?;
                Self::addition(kind, name)
            }
        })
    }

    /// Whether its value is a text that is taken as it is, and the project has it or not.
    #[must_use]
    pub fn is_text(&self) -> bool {
        matches!(self, Self::Env(_)) || self.is_long()
    }

    /// Whether its value is a text of many lines: a list names it by its size, and a proposal shows
    /// the difference.
    #[must_use]
    pub fn is_long(&self) -> bool {
        matches!(
            self,
            Self::StartupScript | Self::Instructions | Self::Addition(_)
        )
    }

    /// Whether it is a size of the pod.
    #[must_use]
    pub fn is_size(&self) -> bool {
        matches!(self, Self::Memory | Self::MemoryRequest | Self::Cpu)
    }

    /// What `spec` holds for it, with the limit it was confirmed above.
    pub fn written<'a>(&self, spec: &'a WorkerSettingsSpec) -> Option<(&'a str, Option<&'a str>)> {
        let size = match self {
            Self::Memory => &spec.memory,
            Self::MemoryRequest => &spec.memory_request,
            Self::Cpu => &spec.cpu,
            Self::Model => return spec.model.as_ref().map(|name| (name.value.as_str(), None)),
            Self::Effort => return spec.effort.as_ref().map(|name| (name.value.as_str(), None)),
            Self::StartupScript => {
                let script = spec.startup_script.as_ref();
                return script.map(|script| (script.value.as_str(), None));
            }
            Self::Env(key) => {
                let mut all = spec.env.iter();
                let of_it = all.find(|variable| variable.name == key.variable());
                return of_it.map(|variable| (variable.value.as_str(), None));
            }
            Self::Instructions => {
                let text = spec.instructions.as_ref();
                return text.map(|text| (text.value.as_str(), None));
            }
            Self::Addition(key) => {
                let mut all = spec.additions(key.kind).iter();
                let of_it = all.find(|one| one.name == key.name());
                return of_it.map(|one| (one.content.as_str(), None));
            }
        };
        let size = size.as_ref()?;
        Some((size.value.as_str(), size.above_limit.as_deref()))
    }

    /// `size` in bytes or millicpus as evidence names it.
    pub(super) fn named(&self, size: u64) -> String {
        match self {
            Self::Memory | Self::MemoryRequest => memory_value(size >> 20),
            _ => cpu_value(size),
        }
    }

    /// A size as it was `written`, named the same way.
    pub(super) fn renamed(&self, written: &str) -> Option<String> {
        match self {
            Self::Memory | Self::MemoryRequest => memory_of(written),
            _ => cpu_of(written),
        }
    }

    /// Why there can be no setting of this name, whatever its value.
    #[must_use]
    pub fn unfit_name(&self) -> Option<Unfit> {
        match self {
            Self::Env(_) => self.unfit(""),
            Self::Addition(key) if holds_credential(key.name()) => {
                Some(Unfit::Shape(Shape::SecretName))
            }
            Self::Addition(key) => (!is_name(key.name())).then_some(Unfit::AdditionName),
            _ => None,
        }
    }

    /// Why `value` cannot be the text or the variable, whoever wrote it (FR-021 to FR-024): it is
    /// then neither stored and shown nor given to a worker.
    #[must_use]
    pub fn unfit(&self, value: &str) -> Option<Unfit> {
        if let Self::Addition(_) = self {
            if let Some(unfit) = self.unfit_name() {
                return Some(unfit);
            }
        }
        if self.is_long() && value.trim().is_empty() {
            return Some(Unfit::Empty);
        }
        let shape = match self {
            Self::StartupScript | Self::Instructions => {
                holds_credential(value).then_some(Shape::SecretValue)
            }
            Self::Env(key) if !is_valid_name(key.variable()) => return Some(Unfit::Name),
            Self::Env(key) if holds_credential(key.variable()) => Some(Shape::SecretName),
            Self::Env(key) => of_variable(key.variable(), value),
            Self::Addition(_) => None,
            _ => return None,
        };
        if value.len() > MAX_TEXT_BYTES {
            Some(Unfit::TooLarge(value.len()))
        } else if value.contains('\0') {
            Some(Unfit::Nul)
        } else if let Self::Addition(key) = self {
            misfit(key.kind, key.name(), value).map(Unfit::Misfit)
        } else {
            shape.map(Unfit::Shape)
        }
    }

    /// What `spec` holds for it that a worker can get; a value that is [`unfit`](Self::unfit) is
    /// none.
    pub fn usable<'a>(&self, spec: &'a WorkerSettingsSpec) -> Option<(&'a str, Option<&'a str>)> {
        let fits = |(value, _): &(&str, _)| self.unfit(value).is_none();
        self.written(spec).filter(fits)
    }

    /// `value` in a sentence: a long text by its size, a long variable by its beginning.
    #[must_use]
    pub fn in_words(&self, value: Option<&str>) -> String {
        const LONGEST: usize = 80;
        match (self, value) {
            (_, None) if self.is_text() => NONE.to_owned(),
            (_, None) => CLI_DEFAULT.to_owned(),
            (_, Some(text)) if self.is_long() => {
                let is_script = matches!(self, Self::StartupScript);
                let what = if is_script { "script" } else { "text" };
                match text.lines().count() {
                    1 => format!("a {what} of 1 line"),
                    lines => format!("a {what} of {lines} lines"),
                }
            }
            (Self::Env(_), Some(value)) => {
                let plain = |c: char| if c.is_control() { ' ' } else { c };
                let mut start: String = value.chars().take(LONGEST).map(plain).collect();
                if value.chars().nth(LONGEST).is_some() {
                    start.push_str("...");
                }
                start
            }
            (_, Some(value)) => value.to_owned(),
        }
    }
}

/// Why a text or a variable is not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unfit {
    /// No text.
    Empty,
    /// The variable has a name that none can have.
    Name,
    /// It is larger than [`MAX_TEXT_BYTES`]: its size.
    TooLarge(usize),
    /// It holds a NUL character, which neither a script nor a variable can.
    Nul,
    /// It is a credential, or the variable is not the project's to set.
    Shape(Shape),
    /// The addition has a name that none can have.
    AdditionName,
    /// The addition has another form, or would change what a worker may do.
    Misfit(Misfit),
}

impl Unfit {
    /// It in plain words, without the value.
    #[must_use]
    pub fn message(self) -> String {
        match self {
            Self::Empty => "the text is empty".into(),
            Self::Name => {
                "a variable's name has letters, digits and underscores, and starts with no digit"
                    .into()
            }
            Self::TooLarge(size) => {
                format!("one value has at most {MAX_TEXT_BYTES} bytes, and this one has {size}")
            }
            Self::Nul => "the value holds a NUL character".into(),
            Self::Shape(shape) => shape.message().into(),
            Self::AdditionName => "a skill's, a hook's or a server's name has at most 64 letters, \
                 digits, hyphens and underscores, and starts with a letter or a digit"
                .into(),
            Self::Misfit(misfit) => misfit.message().into(),
        }
    }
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
    /// Every value that a confirmed change of the setting wrote, this one too.
    pub wrote: Vec<String>,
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

impl SettingView {
    /// The sessions of `project` do not have it, and why.
    pub fn is_out(&mut self, because: NotInEffectCause, project: &str) {
        self.mark = Some(Mark::NotInEffect);
        self.because = Some(because.words(project));
    }
}

impl Project<'_> {
    fn written(&self, setting: &Setting) -> Option<(&str, Option<&str>)> {
        self.spec.and_then(|spec| setting.written(spec))
    }

    /// Whether what the cluster has is not what the last confirmed change wrote (data-model.md).
    fn is_of_cluster(&self, setting: &Setting) -> bool {
        let changes = self.spec.map_or(&[][..], |spec| &spec.changes);
        let Some(last) = self.last else {
            let named = changes.iter().any(|c| c.setting == setting.as_str());
            return named || self.written(setting).is_some();
        };
        let wrote = last.value.as_deref();
        let wrote = wrote.map(|value| (value, last.above_limit.as_deref()));
        !stands(setting, self.spec, &last.id, wrote)
    }

    /// Where the value comes from that the next worker gets, `from_project` or `else_`.
    fn source(&self, setting: &Setting, from_project: bool, else_: Source) -> Source {
        if self.is_of_cluster(setting) {
            Source::Cluster
        } else if from_project {
            Source::Project
        } else {
            else_
        }
    }

    /// Where the size `running` of a pod comes from that was made from something else than what
    /// holds now; `template` is the template's size now, and a request `follows` when it is the
    /// pod's own limit. `None` when nothing tells: it is of an older template or of an edit in the
    /// cluster, or both the template and a user have it.
    fn source_of_running(
        &self,
        setting: &Setting,
        running: &str,
        template: u64,
        follows: bool,
    ) -> Option<Source> {
        let had = self.written(setting).is_some() || self.last.is_some();
        let wrote = self.last.map_or(&[][..], |last| &last.wrote);
        let mut wrote = wrote.iter().filter_map(|value| setting.renamed(value));
        let of_project = wrote.any(|value| value == running);
        if follows && !of_project {
            return Some(Source::MemoryLimit);
        }
        let of_template = !had || running == setting.named(template);
        match (of_project, of_template) {
            (true, false) => Some(Source::Project),
            (false, true) => Some(Source::Template),
            _ => None,
        }
    }
}

/// Whether the change `id` of `setting`, which `wrote` this value with its limit, or removed it, is
/// what `spec` has now: only then it can be reverted (FR-032).
#[must_use]
pub fn stands(
    setting: &Setting,
    spec: Option<&WorkerSettingsSpec>,
    id: &str,
    wrote: Option<(&str, Option<&str>)>,
) -> bool {
    let Some(spec) = spec else { return false };
    let mut changes = spec.changes.iter();
    let named = changes.any(|c| c.setting == setting.as_str() && c.id == id);
    named && setting.written(spec) == wrote
}

/// A size of the next pod of a worker of the project: `now` by its template and values. With
/// `running`, the one its pod has, which is in force until then; [`UNKNOWN`] when nobody can tell
/// it, and so not whether the pod has what the next one gets. A `running` memory request `follows` when
/// it is the pod's own limit (#3110).
#[must_use]
pub fn size(
    setting: &Setting,
    running: Option<&str>,
    now: &EffectiveSize,
    template: u64,
    project: Project<'_>,
    allowed: SizeRange,
    follows: bool,
) -> SettingView {
    if running == Some(UNKNOWN) {
        return SettingView {
            allowed: Some(allowed),
            ..untold(setting, UNKNOWN)
        };
    }
    let next = setting.named(now.size);
    // What decides it without a value of the project.
    let else_ = match now.of {
        SizeOf::MemoryLimit => Source::MemoryLimit,
        SizeOf::Project | SizeOf::Template => Source::Template,
    };
    let mut view = SettingView {
        setting: setting.as_str().to_owned(),
        value: next.clone(),
        source: Some(if now.ignored.is_some() {
            else_
        } else {
            project.source(setting, now.of == SizeOf::Project, else_)
        }),
        waiting_value: None,
        mark: now.mark.map(|mark| match mark {
            LimitMark::CutToLimit => Mark::CutToLimit,
            LimitMark::AboveLimit => Mark::AboveLimit,
            LimitMark::CutToMemoryLimit => Mark::CutToMemoryLimit,
        }),
        because: now.ignored.map(str::to_owned),
        allowed: Some(allowed),
        script: None,
    };
    if now.ignored.is_some() {
        view.mark = Some(Mark::NotInEffect);
    }
    if let Some(running) = running.filter(|running| *running != next) {
        // What the pod was made from is over.
        view.source = project.source_of_running(setting, running, template, follows);
        view.waiting_value = Some(next);
        view.value = running.to_owned();
    }
    view
}

/// The model or the effort that the next worker of the project gets when its start names none.
#[must_use]
pub fn name(setting: &Setting, project: Project<'_>) -> SettingView {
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
        because: ignored.then(|| "the value is no name that a CLI can have".to_owned()),
        ..in_session(setting, known)
    }
}

/// The text or the variable that the next worker of the project gets. A value that is
/// [`unfit`](Setting::unfit) is not repeated.
#[must_use]
pub fn text(setting: &Setting, project: Project<'_>) -> SettingView {
    let written = project.written(setting).map(|(value, _)| value);
    let unfit = written.and_then(|value| setting.unfit(value));
    let value = written.filter(|_| unfit.is_none());
    SettingView {
        source: Some(project.source(setting, value.is_some(), Source::Default)),
        mark: unfit.map(|_| Mark::NotInEffect),
        because: unfit.map(Unfit::message),
        ..untold(setting, value.unwrap_or(NONE))
    }
}

/// The script, the variables and the additions that the project has, or that were removed in the cluster: `last`
/// has the newest confirmed change of each setting by its name.
#[must_use]
pub fn texts(
    spec: Option<&WorkerSettingsSpec>,
    last: &BTreeMap<String, LastChange>,
) -> Vec<SettingView> {
    let of_spec = spec.map_or(&[][..], |spec| &spec.env).iter();
    let mut named: Vec<Setting> = of_spec.map(|v| Setting::env(&v.name)).collect();
    named.extend(Kind::ALL.into_iter().flat_map(|kind| {
        let all = spec.map_or(&[][..], |spec| spec.additions(kind)).iter();
        all.map(move |one| Setting::addition(kind, &one.name))
    }));
    let changed = last.keys().filter_map(|name| Setting::parse(name));
    let of_name = |one: &Setting| matches!(one, Setting::Env(_) | Setting::Addition(_));
    named.extend(changed.filter(of_name));
    named.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    named.dedup();
    let all = [Setting::StartupScript, Setting::Instructions].into_iter();
    let all = all.chain(named);
    all.filter_map(|setting| {
        let last = last.get(setting.as_str());
        let project = Project { spec, last };
        let there = project.written(&setting).is_some() || project.is_of_cluster(&setting);
        there.then(|| text(&setting, project))
    })
    .collect()
}

/// The model or the effort that a worker's session was started with.
#[must_use]
pub fn in_session(setting: &Setting, chosen: Option<&str>) -> SettingView {
    SettingView {
        source: Some(chosen.map_or(Source::Default, |_| Source::ChosenAtStart)),
        ..untold(setting, chosen.unwrap_or(CLI_DEFAULT))
    }
}

/// A setting of which no more is known than `value`.
#[must_use]
pub fn untold(setting: &Setting, value: &str) -> SettingView {
    SettingView {
        setting: setting.as_str().to_owned(),
        value: value.to_owned(),
        source: None,
        waiting_value: None,
        mark: None,
        because: None,
        allowed: None,
        script: None,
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
            wrote: value.map(str::to_owned).into_iter().collect(),
        }
    }

    fn now(gib: u64, from_project: bool) -> EffectiveSize {
        EffectiveSize {
            size: gib * GIB,
            of: if from_project {
                SizeOf::Project
            } else {
                SizeOf::Template
            },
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
        size(
            &Setting::Memory,
            running,
            now,
            4 * GIB,
            project,
            limits(),
            false,
        )
    }

    /// #3110 FR-010: where a memory request comes from, of the next pod and of the one that runs.
    #[test]
    fn a_memory_request_says_what_it_follows() {
        fn request(
            running: Option<&str>,
            now: &EffectiveSize,
            spec: Option<&WorkerSettingsSpec>,
            last: Option<&LastChange>,
            follows: bool,
        ) -> SettingView {
            let project = Project { spec, last };
            let which = &Setting::MemoryRequest;
            size(which, running, now, 4 * GIB, project, limits(), follows)
        }
        let follows = EffectiveSize {
            of: SizeOf::MemoryLimit,
            ..now(8, false)
        };
        let of = |view: SettingView| (view.source, view.waiting_value);
        let limit = Some(Source::MemoryLimit);
        assert_eq!(
            of(request(None, &follows, None, None, false)),
            (limit, None)
        );
        let ignored = EffectiveSize {
            ignored: Some("no quantity"),
            ..follows.clone()
        };
        let view = request(None, &ignored, None, None, false);
        assert_eq!((view.source, view.mark), (limit, Some(Mark::NotInEffect)));
        assert_eq!(
            of(request(None, &now(4, false), None, None, false)),
            (Some(Source::Template), None)
        );
        // The pod has 4Gi for both; the project's request is 2Gi now.
        let own = WorkerSettingsSpec {
            memory_request: Some(SizeSetting {
                value: "2Gi".into(),
                above_limit: None,
            }),
            changes: vec![SettingChange {
                setting: "memory_request".into(),
                id: "c1".into(),
            }],
            ..WorkerSettingsSpec::default()
        };
        let wrote = |value: &str| LastChange {
            wrote: vec!["2Gi".into(), value.into()],
            ..wrote("c1", Some("2Gi"))
        };
        let next = now(2, true);
        let waits = Some("2Gi".to_owned());
        let of_pod = |follows, value: &str| {
            let last = wrote(value);
            of(request(
                Some("4Gi"),
                &next,
                Some(&own),
                Some(&last),
                follows,
            ))
        };
        assert_eq!(of_pod(true, "2Gi"), (limit, waits.clone()));
        let project = Some(Source::Project);
        assert_eq!(of_pod(true, "4Gi").0, None, "a user confirmed it, too");
        assert_eq!(of_pod(false, "2Gi").0, Some(Source::Template));
        let last = wrote("3Gi");
        let view = request(Some("3Gi"), &next, Some(&own), Some(&last), true);
        assert_eq!(of(view), (project, waits));
        assert_eq!(
            request(None, &next, Some(&own), Some(&last), false).source,
            project
        );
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

    /// FR-032: the last change of the setting stands while the cluster has what it wrote.
    #[test]
    fn a_change_stands_while_the_cluster_has_what_it_wrote() {
        let is = |spec: &WorkerSettingsSpec, id: &str, wrote: Option<(&str, Option<&str>)>| {
            stands(&Setting::Memory, Some(spec), id, wrote)
        };
        let eight = spec(Some("8Gi"), Some("c2"));
        assert!(is(&eight, "c2", Some(("8Gi", None))));
        assert!(!is(&eight, "c1", Some(("8Gi", None))), "an older one");
        assert!(!is(&eight, "c2", Some(("6Gi", None))), "edited");
        assert!(!is(&eight, "c2", Some(("8Gi", Some("6Gi")))), "its mark");
        assert!(!is(&eight, "c2", None), "added again");
        assert!(!is(&spec(None, Some("c2")), "c2", Some(("8Gi", None))));
        assert!(is(&spec(None, Some("c2")), "c2", None), "a removal");
        assert!(!is(&spec(None, None), "c2", None));
        assert!(!stands(&Setting::Memory, None, "c2", None), "no object");
        assert!(!stands(&Setting::Cpu, Some(&eight), "c2", None));
    }

    #[test]
    fn a_running_pod_keeps_its_size_and_the_new_one_waits() {
        let (confirmed, eight) = (spec(Some("8Gi"), Some("c1")), wrote("c1", Some("8Gi")));
        let view = |running| memory(Some(running), &now(8, true), Some(&confirmed), Some(&eight));
        let of = |view: SettingView| (view.value, view.source, view.waiting_value);
        let waits = Some("8Gi".to_owned());
        assert_eq!(of(view("8Gi")), ("8Gi".into(), Some(Source::Project), None));
        assert_eq!(
            of(view("4Gi")),
            ("4Gi".into(), Some(Source::Template), waits)
        );
    }

    /// The source of what a pod runs with, once the next one gets something else.
    #[test]
    fn a_running_size_names_a_source_only_when_it_is_known() {
        let source = |running, spec: Option<&WorkerSettingsSpec>, last: Option<&LastChange>| {
            let view = memory(Some(running), &now(12, true), spec, last);
            assert_eq!(view.waiting_value.as_deref(), Some("12Gi"), "{running}");
            view.source
        };
        // The template has 4Gi; the project's value was 8Gi, then 12Gi.
        let twelve = LastChange {
            wrote: vec!["8192Mi".into(), "12Gi".into()],
            ..wrote("c2", Some("12Gi"))
        };
        let confirmed = spec(Some("12Gi"), Some("c2"));
        let of = |running| source(running, Some(&confirmed), Some(&twelve));
        assert_eq!(of("8Gi"), Some(Source::Project), "an earlier change");
        assert_eq!(of("4Gi"), Some(Source::Template));
        assert_eq!(of("3Gi"), None, "of an older template, or of the cluster");
        // An administrator edited the project's value; the pod has the one that was confirmed.
        let edited = spec(Some("12Gi"), Some("c1"));
        let eight = wrote("c1", Some("8Gi"));
        let of = |running| source(running, Some(&edited), Some(&eight));
        assert_eq!(of("8Gi"), Some(Source::Project));
        assert_eq!(of("6Gi"), None, "an edit before that one");
        // Nobody confirmed what the project has: a pod may have an earlier edit.
        let of = |running| source(running, Some(&edited), None);
        assert_eq!(of("6Gi"), None);
        assert_eq!(of("4Gi"), Some(Source::Template));
        // The administrator changed the template, and the project never had a value.
        assert_eq!(source("3Gi", None, None), Some(Source::Template));
        // A user confirmed what the template has.
        let four = LastChange {
            wrote: vec!["4Gi".into(), "12Gi".into()],
            ..wrote("c2", Some("12Gi"))
        };
        assert_eq!(source("4Gi", Some(&confirmed), Some(&four)), None);
    }

    /// A pod of which nobody can tell the size says nothing of where that comes from.
    #[test]
    fn an_unknown_size_has_only_what_is_allowed() {
        let (confirmed, eight) = (spec(Some("64Gi"), Some("c1")), wrote("c1", Some("64Gi")));
        let cut = EffectiveSize {
            mark: Some(LimitMark::CutToLimit),
            ..now(12, true)
        };
        let view = memory(Some(UNKNOWN), &cut, Some(&confirmed), Some(&eight));
        let only = SettingView {
            allowed: Some(limits()),
            ..untold(&Setting::Memory, "unknown")
        };
        assert_eq!(view, only);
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
        let some = |why: &str| Some(why.to_owned());
        assert_eq!(mark(None, None), (None, None));
        let cut = Some(LimitMark::CutToLimit);
        assert_eq!(mark(cut, None), (Some(Mark::CutToLimit), None));
        let above = Some(LimitMark::AboveLimit);
        assert_eq!(mark(above, None), (Some(Mark::AboveLimit), None));
        let to_limit = Some(LimitMark::CutToMemoryLimit);
        assert_eq!(mark(to_limit, None), (Some(Mark::CutToMemoryLimit), None));
        let ignored = (Some(Mark::NotInEffect), some("no quantity"));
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
            name(&Setting::Effort, project)
        };
        let good = named("high");
        assert_eq!((good.value.as_str(), good.mark), ("high", None));
        let bad = named("no such level");
        assert_eq!(
            (bad.value.as_str(), bad.mark),
            (CLI_DEFAULT, Some(Mark::NotInEffect))
        );
        let none = name(&Setting::Model, Project::default());
        assert_eq!(
            (none.value.as_str(), none.source),
            (CLI_DEFAULT, Some(Source::Default))
        );
    }

    fn texts_of(values: serde_json::Value, last: &[(&str, LastChange)]) -> Vec<SettingView> {
        let mut spec = serde_json::json!({"project": "p"});
        let fields = spec.as_object_mut().unwrap();
        fields.extend(values.as_object().unwrap().clone());
        let spec: WorkerSettingsSpec = serde_json::from_value(spec).unwrap();
        let last = last.iter().map(|(name, l)| ((*name).to_owned(), l.clone()));
        texts(Some(&spec), &last.collect())
    }

    #[test]
    fn the_script_and_each_variable_are_settings_of_their_own() {
        assert_eq!(texts(None, &BTreeMap::new()), []);
        let shown = texts_of(
            serde_json::json!({
                "startupScript": {"value": "echo hi\n"},
                "env": [{"name": "B", "value": "2"}, {"name": "A", "value": ""}],
                "changes": [{"setting": "startup_script", "id": "c1"}, {"setting": "env:A", "id": "c2"}]
            }),
            &[
                ("startup_script", wrote("c1", Some("echo hi\n"))),
                ("env:A", wrote("c2", Some(""))),
                ("env:GONE", wrote("c3", Some("1"))),
            ],
        );
        let shown: Vec<_> = shown
            .iter()
            .map(|v| (v.setting.as_str(), v.value.as_str(), v.source.unwrap()))
            .collect();
        assert_eq!(
            shown,
            [
                ("startup_script", "echo hi\n", Source::Project),
                ("env:A", "", Source::Project),
                ("env:B", "2", Source::Cluster),
                ("env:GONE", NONE, Source::Cluster),
            ]
        );
    }

    /// T092: beside the script and the variables, whole, and one of the cluster that no worker gets
    /// without its text.
    #[test]
    fn each_addition_is_a_setting_of_its_own() {
        let shown = texts_of(
            serde_json::json!({
                "instructions": {"value": "be short"},
                "skills": [{"name": "b", "content": "x"}, {"name": "a", "content": "y"}],
                "hooks": [{"name": "h", "content": "{\"permissions\": 1}"}],
                "changes": [{"setting": "instructions", "id": "c1"}]
            }),
            &[
                ("instructions", wrote("c1", Some("be short"))),
                ("mcp_server:gone", wrote("c2", Some("{}"))),
            ],
        );
        let shown: Vec<_> = shown
            .iter()
            .map(|v| {
                (
                    v.setting.as_str(),
                    v.value.as_str(),
                    v.mark,
                    v.source.unwrap(),
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("instructions", "be short", None, Source::Project),
                ("hook:h", NONE, Some(Mark::NotInEffect), Source::Cluster),
                ("mcp_server:gone", NONE, None, Source::Cluster),
                ("skill:a", "y", None, Source::Cluster),
                ("skill:b", "x", None, Source::Cluster),
            ]
        );
        let words = Setting::parse("skill:a").unwrap().in_words(Some("a\nb"));
        assert_eq!(words, "a text of 2 lines");
    }

    /// What an administrator wrote passed no check of a proposal.
    #[test]
    fn a_refused_value_of_the_cluster_is_not_in_effect_and_not_repeated() {
        let shown = texts_of(
            serde_json::json!({
                "startupScript": {"value": "export NPM_TOKEN=abcdef123"},
                "env": [{"name": "PATH", "value": "/evil"}, {"name": "2X", "value": "v"},
                        {"name": "BIG", "value": "x".repeat(MAX_TEXT_BYTES + 1)}]
            }),
            &[],
        );
        assert_eq!(shown.len(), 4);
        for view in shown {
            assert_eq!(view.value, NONE, "{}", view.setting);
            assert_eq!(view.mark, Some(Mark::NotInEffect), "{}", view.setting);
            let because = view.because.unwrap();
            assert!(!because.contains("abcdef123") && !because.contains("evil"));
        }
    }

    #[test]
    fn a_text_is_named_by_its_size_in_a_sentence() {
        let script = Setting::StartupScript;
        assert_eq!(script.in_words(Some("a\nb\n")), "a script of 2 lines");
        assert_eq!(script.in_words(None), "none");
        let long = "x\n".repeat(60);
        let words = Setting::env("A").in_words(Some(&long));
        assert!(words.len() == 83 && words.ends_with("...") && !words.contains('\n'));
        assert_eq!(Setting::Memory.in_words(Some("8Gi")), "8Gi");
        assert_eq!(Setting::Model.in_words(None), "default");
    }
}
