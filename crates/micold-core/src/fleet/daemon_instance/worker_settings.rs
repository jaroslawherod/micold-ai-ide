//! `WorkerSettings` (`micold.dev/v1alpha1`, #2996, data-model.md): the values a user confirmed for
//! a project's workers, one object per project, and which value a worker's pod gets of them. Pure:
//! the orchestrator writes the object, the listener reads it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::spec::{memory_bytes, parse_cpu_milli, DaemonTemplateSpec};
use crate::platform::protocol::hashing::sha256_hex;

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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
}
