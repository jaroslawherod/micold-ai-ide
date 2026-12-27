//! `WorkerSettings` (`micold.dev/v1alpha1`, #2996, data-model.md): the values a user confirmed for
//! a project's workers, one object per project, and which value a worker's pod gets of them. Pure:
//! the orchestrator writes the object, the listener reads it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::spec::{memory_bytes, parse_cpu_milli, DaemonTemplateSpec};
use crate::coordination::coordinator::{NamedPicks, OfProject, SessionPicks, WorkerSession};
use crate::coordination::worker_settings_view::CLI_DEFAULT;
use crate::fleet::provisioning::worker_file::WorkerFile;
use crate::platform::protocol::hashing::sha256_hex;
use crate::sessions::additions::Kind;

/// A size, with the limit it was confirmed against when that limit is lower than it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SizeSetting {
    /// The size, a Kubernetes quantity.
    #[schemars(length(min = 1, max = 64))]
    pub value: String,
    /// The administrator's largest limit that this value was confirmed above.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 64))]
    pub above_limit: Option<String>,
}

/// A name that the worker's CLI knows, a model's or an effort's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NameSetting {
    /// The name.
    #[schemars(length(min = 1, max = 256))]
    pub value: String,
}

/// A text, up to 64 KiB.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TextSetting {
    /// The text.
    #[schemars(length(max = 65536))]
    pub value: String,
}

/// One environment variable of the project's workers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnvSetting {
    /// The variable's name.
    #[schemars(length(min = 1, max = 256))]
    pub name: String,
    /// Its value.
    #[serde(default)]
    pub value: String,
}

/// One skill, hook or MCP server of the project's workers, up to 64 KiB.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Addition {
    /// Its name.
    #[schemars(length(min = 1, max = 256))]
    pub name: String,
    /// Its content.
    #[schemars(length(max = 65536))]
    pub content: String,
}

/// The last confirmed change of one setting, also of one that has no value now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SettingChange {
    /// The setting.
    #[schemars(length(min = 1, max = 320))]
    pub setting: String,
    /// The id of its change.
    #[schemars(length(min = 1, max = 64))]
    pub id: String,
}

/// The confirmed values of one project. An absent field is a setting without a value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkerSettingsSpec {
    /// The project's id; never changed.
    #[schemars(length(min = 1, max = 2048))]
    pub project: String,
    /// Memory of a worker's pod.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<SizeSetting>,
    /// Processor of a worker's pod.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu: Option<SizeSetting>,
    /// The model of a worker's session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<NameSetting>,
    /// The effort of a worker's session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<NameSetting>,
    /// The script that runs before a worker's sessions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub startup_script: Option<TextSetting>,
    /// Instructions beside those of the repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<TextSetting>,
    /// Environment variables.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<EnvSetting>,
    /// Skills.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<Addition>,
    /// Hooks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hooks: Vec<Addition>,
    /// MCP servers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp_servers: Vec<Addition>,
    /// The last confirmed change of each setting.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<SettingChange>,
}

impl WorkerSettingsSpec {
    /// The skills, hooks or MCP servers.
    #[must_use]
    pub fn additions(&self, kind: Kind) -> &[Addition] {
        match kind {
            Kind::Skill => &self.skills,
            Kind::Hook => &self.hooks,
            Kind::McpServer => &self.mcp_servers,
        }
    }

    /// [`Self::additions`], to change them.
    pub fn additions_mut(&mut self, kind: Kind) -> &mut Vec<Addition> {
        match kind {
            Kind::Skill => &mut self.skills,
            Kind::Hook => &mut self.hooks,
            Kind::McpServer => &mut self.mcp_servers,
        }
    }
}

/// The object's name for `project` of `tenant`: `project-` and 16 hex digits. The tenant's length
/// stands before it, so that no two pairs hash the same text.
pub fn settings_name(tenant: &str, project: &str) -> String {
    let digest = sha256_hex(format!("{}:{tenant}{project}", tenant.len()).as_bytes());
    format!("project-{}", &digest[..16])
}

/// How a project value differs from what the administrator's limits allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitMark {
    /// Outside the limits: the nearest limit is in force instead.
    CutToLimit,
    /// Above the largest limit and in force, as the user confirmed it.
    AboveLimit,
}

/// The size a worker's pod gets, in bytes or millicpus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveSize {
    /// The size.
    pub size: u64,
    /// Whether the project's value decided it; else the template's did.
    pub from_project: bool,
    /// How it stands to the limits.
    pub mark: Option<LimitMark>,
    /// Why the project's value was ignored.
    pub ignored: Option<&'static str>,
}

/// One size out of the project's `value`, the `template`'s size and the limits, all read by `read`.
fn effective(
    value: Option<&SizeSetting>,
    template: u64,
    (min, max): (u64, u64),
    read: impl Fn(&str) -> Option<u64>,
    not_read: &'static str,
) -> EffectiveSize {
    let of_template = |ignored| EffectiveSize {
        size: template,
        from_project: false,
        mark: None,
        ignored,
    };
    let Some(value) = value else {
        return of_template(None);
    };
    let Some(size) = read(&value.value) else {
        return of_template(Some(not_read));
    };
    let confirmed_above = value.above_limit.as_deref().and_then(&read);
    let (size, mark) = if size < min {
        (min, Some(LimitMark::CutToLimit))
    } else if size <= max {
        (size, None)
    } else if confirmed_above.is_some_and(|limit| max >= limit) {
        (size, Some(LimitMark::AboveLimit))
    } else {
        (max, Some(LimitMark::CutToLimit))
    };
    EffectiveSize {
        size,
        from_project: true,
        mark,
        ignored: None,
    }
}

/// The memory of a worker's pod in bytes. `None` when the template's own is not valid.
pub fn effective_memory(
    settings: Option<&WorkerSettingsSpec>,
    template: &DaemonTemplateSpec,
) -> Option<EffectiveSize> {
    Some(effective(
        settings.and_then(|s| s.memory.as_ref()),
        template.roles.worker.memory_bytes()?,
        template.limits().memory.range(memory_bytes)?,
        memory_bytes,
        "the memory value is not a quantity like 8Gi",
    ))
}

/// The processor of a worker's pod in millicpus. `None` when the template's own is not valid.
pub fn effective_cpu(
    settings: Option<&WorkerSettingsSpec>,
    template: &DaemonTemplateSpec,
) -> Option<EffectiveSize> {
    let read = |text: &str| parse_cpu_milli(text).map(u64::from);
    Some(effective(
        settings.and_then(|s| s.cpu.as_ref()),
        template.roles.worker.cpu_milli()?.into(),
        template.limits().cpu.range(read)?,
        read,
        "the cpu value is not a quantity like 500m",
    ))
}

/// A start that names another model or effort than the one confirmed for its project (FR-020).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotTheProjects {
    /// `model` or `effort`.
    pub setting: &'static str,
    /// The project's.
    pub value: String,
    /// The one that the start named.
    pub named: String,
}

/// How a worker's session starts (FR-020), for the model and the effort each on its own: on the
/// project's value, and a start that `named` another one is refused; without one on what the start
/// `named`, else on `workers`, the default for them. A value that no CLI can have is none. A start
/// with `structured: false` is a terminal session's, which takes and refuses nothing (#2811 FR-004a).
pub fn choice(
    named: NamedPicks,
    structured: Option<bool>,
    settings: Option<&WorkerSettingsSpec>,
    workers: &SessionPicks,
) -> Result<WorkerSession, NotTheProjects> {
    let picks = |spec: &WorkerSettingsSpec| {
        let value = |name: &Option<NameSetting>| name.as_ref().map(|name| name.value.clone());
        SessionPicks::stored(value(&spec.model), value(&spec.effort))
    };
    let of_project = settings.map(picks).unwrap_or_default();
    let has = OfProject {
        model: !of_project.model.is_default(),
        effort: !of_project.effort.is_default(),
    };
    let session = WorkerSession::resolve(
        named,
        structured,
        &SessionPicks {
            model: if has.model {
                of_project.model.clone()
            } else {
                workers.model.clone()
            },
            effort: if has.effort {
                of_project.effort.clone()
            } else {
                workers.effort.clone()
            },
        },
    );
    if session.terminal {
        return Ok(session);
    }
    let name = |name: Option<String>| name.unwrap_or_else(|| CLI_DEFAULT.to_owned());
    let (value, taken) = (of_project.to_stored(), session.picks.to_stored());
    for (setting, bound, value, taken) in [
        ("model", has.model, value.0, taken.0),
        ("effort", has.effort, value.1, taken.1),
    ] {
        if bound && value != taken {
            return Err(NotTheProjects {
                setting,
                value: name(value),
                named: name(taken),
            });
        }
    }
    Ok(WorkerSession {
        of_project: has,
        ..session
    })
}

/// What a worker's pod is made from besides its template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PodValues {
    /// Memory, in bytes.
    pub memory_bytes: u64,
    /// Processor, in millicpus.
    pub cpu_milli: u32,
    /// The hash of the values in force, after the cut to the limits.
    pub settings_hash: String,
    /// [`source_hash`] of the same values.
    pub source_hash: String,
    /// What its daemon reads of them.
    pub file: WorkerFile,
}

/// The hash of the project's values as they are written, before the cut to the limits: with it a
/// waiting pod can be told from an outdated one also without a template. No object and one without
/// a value are the same. Model and effort are not in it: a session's start reads them, not a pod.
pub fn source_hash(settings: Option<&WorkerSettingsSpec>) -> String {
    let settings = settings.cloned().unwrap_or_default();
    short_hash(&json!(of_a_pod(settings)))
}

/// `settings` with only what a pod is made from.
fn of_a_pod(settings: WorkerSettingsSpec) -> WorkerSettingsSpec {
    WorkerSettingsSpec {
        project: String::new(),
        model: None,
        effort: None,
        changes: Vec::new(),
        ..settings
    }
}

/// The first 16 hex digits of the hash of `inputs`.
pub(super) fn short_hash(inputs: &Value) -> String {
    let mut digest = sha256_hex(inputs.to_string().as_bytes());
    digest.truncate(16);
    digest
}

/// The values in force for a worker's pod of `template`. `None` when the template's own sizes are
/// not valid.
pub fn pod_values(
    settings: Option<&WorkerSettingsSpec>,
    template: &DaemonTemplateSpec,
) -> Option<PodValues> {
    let memory_bytes = effective_memory(settings, template)?.size;
    let cpu_milli = u32::try_from(effective_cpu(settings, template)?.size).unwrap_or(u32::MAX);
    let beside_sizes = WorkerSettingsSpec {
        memory: None,
        cpu: None,
        ..of_a_pod(settings.cloned().unwrap_or_default())
    };
    let in_force = json!({"memory": memory_bytes, "cpu": cpu_milli, "others": beside_sizes});
    Some(PodValues {
        memory_bytes,
        cpu_milli,
        settings_hash: short_hash(&in_force),
        source_hash: source_hash(settings),
        file: WorkerFile::of(settings),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    /// 6 GiB and 4 cores for a worker; the limits are the defaults, 1 to 12 GiB and 0.5 to 8 cores.
    fn template() -> DaemonTemplateSpec {
        serde_json::from_value(json!({
            "image": "micold-daemon:1",
            "roles": {
                "coordinator": {"cpu": {"requests": "1"}, "memory": {"requests": "2Gi"}},
                "worker": {"cpu": {"requests": "4"}, "memory": {"requests": "6Gi"}}
            },
            "storage": {"size": "1Gi"}
        }))
        .unwrap()
    }

    fn of(setting: &str, value: &str, above: Option<&str>) -> WorkerSettingsSpec {
        let mut size = json!({ "value": value });
        if let Some(above) = above {
            size["aboveLimit"] = json!(above);
        }
        serde_json::from_value(json!({"project": "p", setting: size})).unwrap()
    }

    fn memory(value: &str, above: Option<&str>) -> EffectiveSize {
        effective_memory(Some(&of("memory", value, above)), &template()).unwrap()
    }

    fn project(size: u64, mark: Option<LimitMark>) -> EffectiveSize {
        EffectiveSize {
            size,
            from_project: true,
            mark,
            ignored: None,
        }
    }

    #[test]
    fn without_a_project_value_the_template_decides() {
        let only_cpu = of("cpu", "2", None);
        for settings in [None, Some(&only_cpu)] {
            let got = effective_memory(settings, &template()).unwrap();
            assert_eq!((got.size, got.from_project), (6 * GIB, false));
            assert_eq!((got.mark, got.ignored), (None, None));
        }
        assert_eq!(effective_cpu(None, &template()).unwrap().size, 4000);
    }

    #[test]
    fn a_template_size_outside_the_limits_is_not_cut() {
        let mut small = template();
        small.roles.worker.memory.requests = "512Mi".into();
        let got = effective_memory(None, &small).unwrap();
        assert_eq!((got.size, got.mark), (GIB / 2, None));
    }

    #[test]
    fn a_value_within_the_limits_is_in_force_and_so_are_the_limits_themselves() {
        assert_eq!(memory("8Gi", None), project(8 * GIB, None));
        assert_eq!(memory("1Gi", None), project(GIB, None));
        assert_eq!(memory("12Gi", None), project(12 * GIB, None));
        let cpu = effective_cpu(Some(&of("cpu", "500m", None)), &template()).unwrap();
        assert_eq!(cpu, project(500, None));
    }

    #[test]
    fn a_value_below_the_smallest_is_the_smallest_marked_cut() {
        let cut = Some(LimitMark::CutToLimit);
        assert_eq!(memory("512Mi", None), project(GIB, cut));
        assert_eq!(memory("512Mi", Some("12Gi")), project(GIB, cut));
        let cpu = effective_cpu(Some(&of("cpu", "0.1", None)), &template()).unwrap();
        assert_eq!(cpu, project(500, cut));
    }

    #[test]
    fn a_value_above_the_largest_stays_only_while_the_limit_is_not_lower_than_when_confirmed() {
        let above = Some(LimitMark::AboveLimit);
        let cut = Some(LimitMark::CutToLimit);
        assert_eq!(memory("16Gi", Some("12Gi")), project(16 * GIB, above));
        assert_eq!(
            memory("16Gi", Some("8Gi")),
            project(16 * GIB, above),
            "raised since"
        );
        assert_eq!(
            memory("16Gi", Some("14Gi")),
            project(12 * GIB, cut),
            "lowered since"
        );
        assert_eq!(
            memory("16Gi", None),
            project(12 * GIB, cut),
            "written without a mark"
        );
        assert_eq!(memory("16Gi", Some("lots")), project(12 * GIB, cut));
        let cpu = effective_cpu(Some(&of("cpu", "10", Some("8"))), &template()).unwrap();
        assert_eq!(cpu, project(10_000, above));
    }

    #[test]
    fn a_mark_on_a_value_that_the_limit_now_allows_says_nothing() {
        assert_eq!(memory("10Gi", Some("8Gi")), project(10 * GIB, None));
    }

    #[test]
    fn a_value_that_is_no_quantity_is_ignored_with_that_reason() {
        let got = memory("lots", None);
        assert_eq!((got.size, got.from_project), (6 * GIB, false));
        assert!(got.ignored.unwrap().contains("not a quantity"));
        let cpu = effective_cpu(Some(&of("cpu", "many", None)), &template()).unwrap();
        assert_eq!((cpu.size, cpu.from_project), (4000, false));
        assert!(cpu.ignored.unwrap().contains("not a quantity"));
    }

    #[test]
    fn the_limits_of_the_template_replace_the_defaults() {
        let mut t = template();
        t.worker_limits = serde_json::from_value(json!({
            "memory": {"min": "2Gi", "max": "4Gi"}, "cpu": {"min": "1", "max": "2"}
        }))
        .unwrap();
        let got = effective_memory(Some(&of("memory", "8Gi", None)), &t).unwrap();
        assert_eq!(got, project(4 * GIB, Some(LimitMark::CutToLimit)));
        let got = effective_cpu(Some(&of("cpu", "500m", None)), &t).unwrap();
        assert_eq!(got, project(1000, Some(LimitMark::CutToLimit)));
    }

    #[test]
    fn the_object_is_named_by_tenant_and_project() {
        let name = settings_name("default", "github.com/octo/repo");
        let digits = name.strip_prefix("project-").unwrap();
        assert_eq!(digits.len(), 16);
        assert!(digits.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));
        assert_eq!(name, settings_name("default", "github.com/octo/repo"));
        assert_ne!(name, settings_name("default", "github.com/octo/other"));
        assert_ne!(name, settings_name("other", "github.com/octo/repo"));
        assert_ne!(settings_name("ab", "c"), settings_name("a", "bc"));
    }

    /// The hashes of `settings` (the JSON of a spec without its project).
    fn hashes(settings: serde_json::Value, template: &DaemonTemplateSpec) -> (String, String) {
        let mut settings = settings;
        settings["project"] = json!("p");
        let spec = serde_json::from_value(settings).unwrap();
        let made = pod_values(Some(&spec), template).unwrap();
        (made.settings_hash, made.source_hash)
    }

    #[test]
    fn a_pods_values_are_those_in_force() {
        let made = pod_values(Some(&of("memory", "16Gi", None)), &template()).unwrap();
        assert_eq!((made.memory_bytes, made.cpu_milli), (12 * GIB, 4000));
    }

    #[test]
    fn both_hashes_follow_what_a_pod_is_made_from_and_nothing_else() {
        let t = template();
        let none = pod_values(None, &t).unwrap();
        assert_eq!(none.settings_hash.len(), 16);
        assert_eq!(none.source_hash.len(), 16);
        let base = (none.settings_hash, none.source_hash);
        assert_eq!(hashes(json!({}), &t), base, "no value is no object");
        let at_start = json!({"model": {"value": "opus"}, "effort": {"value": "high"},
            "changes": [{"setting": "model", "id": "c1"}]});
        assert_eq!(hashes(at_start, &t), base, "read at a start, not by a pod");
        for value in [
            json!({"memory": {"value": "8Gi"}}),
            json!({"cpu": {"value": "2"}}),
            json!({"startupScript": {"value": "true"}}),
            json!({"instructions": {"value": "be short"}}),
            json!({"env": [{"name": "A", "value": "1"}]}),
            json!({"skills": [{"name": "a", "content": "b"}]}),
            json!({"hooks": [{"name": "a", "content": "b"}]}),
            json!({"mcpServers": [{"name": "a", "content": "b"}]}),
        ] {
            let got = hashes(value.clone(), &t);
            assert!(got.0 != base.0 && got.1 != base.1, "{value}");
        }
    }

    /// Research R3: the first hash is of the values after the cut, the second of those before it.
    #[test]
    fn a_limit_changes_the_hash_of_what_it_cuts_and_never_the_source() {
        let mut lower = template();
        lower.worker_limits = serde_json::from_value(json!({
            "memory": {"min": "1Gi", "max": "7Gi"}
        }))
        .unwrap();
        let cut = json!({"memory": {"value": "8Gi"}});
        let (before, after) = (hashes(cut.clone(), &template()), hashes(cut, &lower));
        assert_ne!(before.0, after.0);
        assert_eq!(before.1, after.1);
        let within = json!({"memory": {"value": "6Gi"}});
        let kept = hashes(within.clone(), &template());
        assert_eq!(kept, hashes(within, &lower));
        let (a, b) = (
            json!({"memory": {"value": "13Gi"}}),
            json!({"memory": {"value": "14Gi"}}),
        );
        let (a, b) = (hashes(a, &template()), hashes(b, &template()));
        assert_eq!(a.0, b.0, "both are cut to the largest");
        assert_ne!(a.1, b.1);
    }

    fn named(model: Option<&str>, effort: Option<&str>) -> NamedPicks {
        let picks = |name: &str| SessionPicks::stored(Some(name.into()), Some(name.into()));
        let of = |name: &str| match name {
            "default" => Default::default(),
            name => picks(name),
        };
        NamedPicks {
            model: model.map(|name| of(name).model),
            effort: effort.map(|name| of(name).effort),
        }
    }

    /// The model and the effort of a start of a project with `values`, and which are the project's;
    /// the default for workers is haiku, low.
    fn starts(
        values: Value,
        (model, effort): (Option<&str>, Option<&str>),
    ) -> Result<(String, String, bool, bool), NotTheProjects> {
        let mut spec = json!({"project": "p"});
        let fields = values.as_object().unwrap().clone();
        spec.as_object_mut().unwrap().extend(fields);
        let spec: WorkerSettingsSpec = serde_json::from_value(spec).unwrap();
        let workers = SessionPicks::stored(Some("haiku".into()), Some("low".into()));
        let session = choice(named(model, effort), None, Some(&spec), &workers)?;
        let (model, effort) = session.picks.to_stored();
        let or = |name: Option<String>| name.unwrap_or_else(|| "default".into());
        let of = session.of_project;
        Ok((or(model), or(effort), of.model, of.effort))
    }

    /// FR-020, US4.2, US4.5: the project's value goes before the default for workers, for the model
    /// and the effort each on its own.
    #[test]
    fn a_start_takes_the_projects_value_and_else_what_it_took_before() {
        let took = |model: &str, effort: &str, of_model, of_effort| {
            Ok((model.to_owned(), effort.to_owned(), of_model, of_effort))
        };
        let opus = json!({"model": {"value": "opus"}});
        let high = json!({"effort": {"value": "high"}});
        let both = json!({"model": {"value": "opus"}, "effort": {"value": "high"}});
        for (values, start, want) in [
            (json!({}), (None, None), took("haiku", "low", false, false)),
            (
                json!({}),
                (Some("sonnet"), Some("max")),
                took("sonnet", "max", false, false),
            ),
            (opus.clone(), (None, None), took("opus", "low", true, false)),
            (
                opus.clone(),
                (Some("opus"), Some("max")),
                took("opus", "max", true, false),
            ),
            (
                high.clone(),
                (None, None),
                took("haiku", "high", false, true),
            ),
            (
                high,
                (Some("default"), None),
                took("default", "high", false, true),
            ),
            (both, (None, None), took("opus", "high", true, true)),
        ] {
            assert_eq!(starts(values.clone(), start), want, "{values} {start:?}");
        }
        // An administrator wrote it: a full id is in force, what no CLI can have is no value.
        let id = json!({"model": {"value": "claude-opus-5-6"}});
        assert_eq!(
            starts(id, (None, None)),
            took("claude-opus-5-6", "low", true, false)
        );
        let wrong = json!({"model": {"value": "no model"}, "effort": {"value": "no level"}});
        assert_eq!(
            starts(wrong, (Some("sonnet"), None)),
            took("sonnet", "low", false, false)
        );
    }

    /// FR-020: another one is refused, and `default` is another one too.
    #[test]
    fn a_start_that_names_another_value_than_the_projects_is_refused() {
        let refused = |setting, value: &str, named: &str| {
            Err(NotTheProjects {
                setting,
                value: value.into(),
                named: named.into(),
            })
        };
        let both = json!({"model": {"value": "opus"}, "effort": {"value": "high"}});
        for (start, want) in [
            ((Some("haiku"), None), refused("model", "opus", "haiku")),
            ((Some("default"), None), refused("model", "opus", "default")),
            (
                (Some("opus"), Some("low")),
                refused("effort", "high", "low"),
            ),
            (
                (None, Some("default")),
                refused("effort", "high", "default"),
            ),
        ] {
            assert_eq!(starts(both.clone(), start), want, "{start:?}");
        }
    }

    /// #2811 FR-004a: a terminal session takes no model and no effort, so none is refused either.
    #[test]
    fn a_terminal_session_skips_the_projects_values() {
        let spec: WorkerSettingsSpec =
            serde_json::from_value(json!({"project": "p", "model": {"value": "opus"}})).unwrap();
        let workers = SessionPicks::stored(Some("haiku".into()), None);
        for model in [None, Some("haiku")] {
            let session = choice(named(model, None), Some(false), Some(&spec), &workers);
            let terminal = WorkerSession {
                terminal: true,
                ..WorkerSession::default()
            };
            assert_eq!(session, Ok(terminal));
        }
        let without = choice(named(None, None), Some(true), None, &workers).unwrap();
        assert_eq!(without.picks, workers, "a project without an object");
    }
}
