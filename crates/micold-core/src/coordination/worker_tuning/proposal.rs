//! What a coordinator proposes to change of its project's workers (#2996, FR-006, FR-010 to FR-014,
//! FR-018, FR-025, FR-039): the states of a proposal and the checks before a user is asked. Pure:
//! [`judge`] decides over what the store and the cluster say now.

use std::cmp::Ordering;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{EvidenceKind, EvidenceRecord};
use crate::coordination::coordinator_pod::text_enum;
use crate::coordination::worker_settings_view::Setting;
use crate::fleet::daemon_instance::spec::parse_cpu_milli;
use crate::fleet::daemon_instance::worker_settings::{
    effective_cpu, effective_memory, NameSetting, SettingChange, SizeSetting,
};
use crate::fleet::daemon_instance::{DaemonTemplateSpec, SizeRange, WorkerSettingsSpec};
use crate::fleet::kube_settings::Quantity;
use crate::sessions::structured::effort::EffortLevel;
use crate::sessions::structured::model::{ModelName, MODEL_SHORTCUTS};

/// The longest reason, in characters (FR-006).
pub const MAX_REASON_CHARS: usize = 2_000;
/// The longest note of a user's answer, in characters (FR-015).
pub const MAX_NOTE_CHARS: usize = 2_000;
/// The most that the values of one project may take in the cluster, in bytes (FR-039).
pub const MAX_VALUES_BYTES: usize = 512 * 1024;

/// How far a proposal is. Only an open one takes an answer, a withdrawal or a replacement; all but
/// `Open` and `Applying` are final.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProposalState {
    /// It waits for a user.
    Open,
    /// A user confirmed it and its value is being written to the cluster.
    Applying,
    /// Its value is in the cluster.
    Confirmed,
    /// A user declined it.
    Declined,
    /// Its coordinator took it back, was removed, or lost the project.
    Withdrawn,
    /// What it was made for no longer holds.
    Outdated,
    /// A newer one for the same setting took its place.
    Replaced,
}

text_enum!(ProposalState {
    Open => "open",
    Applying => "applying",
    Confirmed => "confirmed",
    Declined => "declined",
    Withdrawn => "withdrawn",
    Outdated => "outdated",
    Replaced => "replaced",
});

/// A record of evidence as a proposal keeps it: a copy, which outlives the record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Cited {
    /// The record's id.
    pub id: String,
    /// What it is evidence of.
    pub kind: EvidenceKind,
    /// What was measured last.
    pub measured: String,
    /// The limit that the worker had; empty when nobody said.
    pub value_in_force: String,
    /// The exit code, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// The queue task of the worker, when there was one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// How often it was seen.
    pub count: u32,
    /// When it was seen first, in Unix seconds.
    pub first_at: i64,
    /// When it was seen last, in Unix seconds.
    pub last_at: i64,
}

impl From<&EvidenceRecord> for Cited {
    fn from(record: &EvidenceRecord) -> Self {
        let last = &record.last;
        Self {
            id: record.id.clone(),
            kind: last.kind,
            measured: last.measured.clone(),
            value_in_force: last.value_in_force.clone(),
            exit_code: last.exit_code,
            task: record.task.clone(),
            count: record.count,
            first_at: record.first_at,
            last_at: last.at,
        }
    }
}

/// A row of `worker_proposals`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    /// Its id, which is the request id of its question too.
    pub id: String,
    /// The project's identity.
    pub project: String,
    /// The setting it changes.
    pub setting: Setting,
    /// The coordinator that made it.
    pub coordinator: String,
    /// Why.
    pub reason: String,
    /// What it asks for.
    pub draft: Draft,
    /// The open one whose place it took.
    pub replaces: Option<String>,
    /// How far it is.
    pub state: ProposalState,
    /// The user who answered it.
    pub answered_by: Option<String>,
    /// When it was answered or closed, in Unix seconds.
    pub answered_at: Option<i64>,
    /// The user's note.
    pub note: Option<String>,
    /// When it was made, in Unix seconds.
    pub created_at: i64,
}

/// What a proposal that passed every check asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    /// The value in force: a size always, a model or an effort only when the project has one.
    pub old_value: Option<String>,
    /// The new value of the project; `None` removes it.
    pub new_value: Option<String>,
    /// The evidence it names.
    pub evidence: Vec<Cited>,
    /// It rests on the coordinator's word that a user asked for it (FR-014).
    pub user_asked: bool,
    /// The largest limit, when the new value is above it (FR-018).
    pub above_limit: Option<String>,
    /// The limits when it was made, of a size.
    pub limits: Option<SizeRange>,
}

/// A proposal as a coordinator asks for it.
#[derive(Debug, Clone, Copy)]
pub struct Ask<'a> {
    /// The setting.
    pub setting: Setting,
    /// The new value; `None` removes the project's.
    pub value: Option<&'a str>,
    /// Why.
    pub reason: &'a str,
    /// The ids of the evidence records it names.
    pub evidence: &'a [String],
    /// The coordinator says that a user asked for it.
    pub user_asked: bool,
}

/// A decline of an earlier proposal for the setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decline {
    /// The value that was in force.
    pub old_value: Option<String>,
    /// The value that was declined; `None` for its removal.
    pub new_value: Option<String>,
    /// When, in Unix seconds.
    pub at: i64,
}

/// What a proposal is judged by.
#[derive(Debug, Clone, Copy)]
pub struct Known<'a> {
    /// The coordinator that asks.
    pub coordinator: &'a str,
    /// The project's values in the cluster; `None` without an object.
    pub spec: Option<&'a WorkerSettingsSpec>,
    /// The template of the workers, with the limits.
    pub template: &'a DaemonTemplateSpec,
    /// The project's evidence records.
    pub evidence: &'a [EvidenceRecord],
    /// The open proposal for the setting, whoever made it.
    pub open: Option<&'a Proposal>,
    /// The declines for the setting in the project.
    pub declines: &'a [Decline],
    /// When a user last wrote to the coordinator, in Unix seconds.
    pub last_prompt: Option<i64>,
    /// When the coordinator last proposed a change of the setting on a user's word.
    pub last_on_request: Option<i64>,
}

/// What came of a proposal that is not refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Judged {
    /// The coordinator's own open one says the same: its id.
    Same(String),
    /// A user is asked.
    New(Draft),
}

/// Why nothing is proposed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// The code of the refusal (contracts/agent-tools.md).
    pub code: &'static str,
    /// It in plain words.
    pub message: String,
}

fn refused(code: &'static str, message: impl Into<String>) -> Refused {
    Refused {
        code,
        message: message.into(),
    }
}

/// The settings that a later release changes, by name or by the kind before the colon.
const LATER: [&str; 6] = [
    "startup_script",
    "instructions",
    "env",
    "skill",
    "hook",
    "mcp_server",
];

/// The setting `name`, when this release can change it (FR-025).
pub fn setting_of(name: &str) -> Result<Setting, Refused> {
    if let Some(setting) = Setting::parse(name) {
        return Ok(setting);
    }
    let kind = name.split_once(':').map_or(name, |(kind, _)| kind);
    Err(if LATER.contains(&kind) {
        refused(
            "not_supported_yet",
            format!("this release cannot change {kind}; it changes memory, cpu, model and effort"),
        )
    } else {
        refused(
            "not_changeable",
            "a coordinator can propose memory, cpu, model and effort of the project's workers, \
             nothing else",
        )
    })
}

/// `spec` once `setting` has `value`, confirmed above the limit `above`, as the change `change`.
#[must_use]
pub fn applied(
    spec: Option<&WorkerSettingsSpec>,
    setting: Setting,
    value: Option<&str>,
    above: Option<&str>,
    change: &str,
) -> WorkerSettingsSpec {
    let mut spec = spec.cloned().unwrap_or_default();
    let value = value.map(str::to_owned);
    let above_limit = above.map(str::to_owned);
    let size = |value| SizeSetting { value, above_limit };
    match setting {
        Setting::Memory => spec.memory = value.map(size),
        Setting::Cpu => spec.cpu = value.map(size),
        Setting::Model => spec.model = value.map(|value| NameSetting { value }),
        Setting::Effort => spec.effort = value.map(|value| NameSetting { value }),
    }
    spec.changes.retain(|c| c.setting != setting.as_str());
    spec.changes.push(SettingChange {
        setting: setting.as_str().to_owned(),
        id: change.to_owned(),
    });
    spec
}

/// How many bytes `spec` takes in the cluster.
fn bytes(spec: &WorkerSettingsSpec) -> usize {
    serde_json::to_string(spec).map_or(usize::MAX, |text| text.len())
}

/// `value` in the one form that is stored and compared.
fn read(setting: Setting, value: &str) -> Result<String, Refused> {
    let value = value.trim();
    let (read, form) = match setting {
        Setting::Memory => (setting.renamed(value), "a quantity of memory like 8Gi"),
        Setting::Cpu => (
            setting.renamed(value),
            "a quantity of processors like 2 or 500m",
        ),
        Setting::Model => (
            ModelName::parse(value).ok().map(String::from),
            "the name of a model",
        ),
        Setting::Effort => (
            EffortLevel::parse(value)
                .ok()
                .map(|e| e.as_str().to_owned()),
            "an effort level",
        ),
    };
    read.ok_or_else(|| refused("unknown_value", format!("the value has to be {form}")))
}

/// [`read`], for a value that is proposed: a model has one of the names that every picker offers
/// (FR-020). No list of a worker's CLI reaches the orchestrator.
fn proposed(setting: Setting, value: &str) -> Result<String, Refused> {
    let value = read(setting, value)?;
    if setting == Setting::Model && !MODEL_SHORTCUTS.contains(&value.as_str()) {
        let known = MODEL_SHORTCUTS.join(", ");
        let message =
            format!("{value} is no model that can be proposed: it has to be one of {known}");
        return Err(refused("unknown_value", message));
    }
    Ok(value)
}

/// The two ends of a change of a size, in bytes or millicpus.
struct Sizes {
    old: u64,
    new: u64,
}

/// A size as [`Setting::named`] writes it, in bytes or millicpus.
fn size_of(setting: Setting, value: &str) -> Option<u64> {
    match setting {
        Setting::Memory => Quantity::parse_k8s(value).map(|q| q.0),
        _ => parse_cpu_milli(value).map(u64::from),
    }
}

/// The size of a worker's pod under `spec`; `None` for a setting that is no size.
fn in_force(
    setting: Setting,
    spec: Option<&WorkerSettingsSpec>,
    template: &DaemonTemplateSpec,
) -> Option<String> {
    let size = match setting {
        Setting::Memory => effective_memory(spec, template)?,
        Setting::Cpu => effective_cpu(spec, template)?,
        Setting::Model | Setting::Effort => return None,
    };
    Some(setting.named(size.size))
}

/// Whether a record of `kind` speaks for `setting` getting more, or, for no raise, against what
/// was declined (FR-012, FR-013).
fn speaks(setting: Setting, raise: bool, kind: EvidenceKind) -> bool {
    match (setting, raise) {
        (Setting::Memory, true) => {
            matches!(kind, EvidenceKind::OutOfMemory | EvidenceKind::MemoryUse)
        }
        (Setting::Cpu, true) => kind == EvidenceKind::CpuUse,
        (Setting::Memory | Setting::Cpu, false) => true,
        (Setting::Model | Setting::Effort, _) => kind.is_failure(),
    }
}

/// The limit that `value` is above, or why the change `sizes` is refused (FR-018). A removal takes
/// the administrator's own size, so only the doubling counts for it.
fn within(
    setting: Setting,
    sizes: &Sizes,
    removal: bool,
    limits: &SizeRange,
) -> Result<Option<String>, Refused> {
    let ends = (size_of(setting, &limits.min), size_of(setting, &limits.max));
    let (Some(min), Some(max)) = ends else {
        return Err(refused("busy", "the limits could not be read, try again"));
    };
    let most = sizes.old.saturating_mul(2);
    let name = setting.as_str();
    if sizes.new > most || (!removal && sizes.new < min) {
        return Err(refused(
            "out_of_range",
            if most < min {
                format!(
                    "no {name} can be proposed: the template has less than half of the smallest \
                     limit, {}; the administrator can change the template",
                    limits.min
                )
            } else {
                format!(
                    "{name} can be {} to {}, the smallest limit and double the value in force",
                    setting.named(min),
                    setting.named(most)
                )
            },
        ));
    }
    Ok((!removal && sizes.new > max).then(|| setting.named(max)))
}

/// The records that `ask` names, each once.
fn cited(ask: &Ask<'_>, known: &Known<'_>) -> Result<Vec<Cited>, Refused> {
    let mut all: Vec<Cited> = Vec::new();
    for id in ask.evidence {
        let record = known.evidence.iter().find(|record| record.id == *id);
        let Some(record) = record else {
            return Err(refused(
                "needs_evidence",
                "the project has no evidence record of one of the ids: list_worker_settings has \
                 those it has",
            ));
        };
        if all.iter().all(|cited| cited.id != *id) {
            all.push(record.into());
        }
    }
    Ok(all)
}

/// The newest decline that `new_value` meets again: of the same value, or of a size in the same
/// direction (FR-012).
fn declined_at(
    setting: Setting,
    new_value: Option<&str>,
    sizes: Option<&Sizes>,
    known: &Known<'_>,
) -> Option<i64> {
    let of_template = in_force(setting, None, known.template);
    let size = |value: Option<&str>| size_of(setting, value.or(of_template.as_deref())?);
    let direction = |old: u64, new: u64| new.cmp(&old);
    let again = |decline: &&Decline| {
        if decline.new_value.as_deref() == new_value {
            return true;
        }
        let Some(sizes) = sizes else { return false };
        let then = (
            size(decline.old_value.as_deref()),
            size(decline.new_value.as_deref()),
        );
        let (Some(old), Some(new)) = then else {
            return false;
        };
        let now = direction(sizes.old, sizes.new);
        now != Ordering::Equal && now == direction(old, new)
    };
    known.declines.iter().filter(again).map(|d| d.at).max()
}

/// Whether a user wrote to the coordinator since it last used their word for the setting, and since
/// the last decline (FR-014).
fn users_word(known: &Known<'_>) -> bool {
    let declines = known.declines.iter().map(|decline| decline.at);
    let used = declines.chain(known.last_on_request).max();
    known
        .last_prompt
        .is_some_and(|at| used.is_none_or(|used| at > used))
}

/// Whether `ask` is put to a user, by the checks of data-model.md from the third on.
pub fn judge(ask: &Ask<'_>, known: &Known<'_>) -> Result<Judged, Refused> {
    let setting = ask.setting;
    let length = ask.reason.chars().count();
    if ask.reason.trim().is_empty() || length > MAX_REASON_CHARS {
        let message = format!("reason must have 1 to {MAX_REASON_CHARS} characters");
        return Err(refused("invalid_argument", message));
    }
    let new_value = ask
        .value
        .map(|value| proposed(setting, value))
        .transpose()?;
    let written = known.spec.and_then(|spec| setting.written(spec));
    let old_value = match setting {
        Setting::Memory | Setting::Cpu => in_force(setting, known.spec, known.template),
        // One that no CLI can have is not in force.
        _ => written.and_then(|(value, _)| read(setting, value).ok()),
    };
    if let Some(new) = &new_value {
        let longest_id = "0".repeat(64);
        let above = Some(new.as_str());
        let next = applied(known.spec, setting, Some(new), above, &longest_id);
        if bytes(&next) > MAX_VALUES_BYTES {
            let used = known.spec.map_or(0, bytes);
            return Err(refused(
                "too_large",
                format!(
                    "the values of a project have {MAX_VALUES_BYTES} bytes together, of which \
                     {used} are in use"
                ),
            ));
        }
    }
    let same = match &new_value {
        Some(new) => old_value.as_ref() == Some(new),
        None => written.is_none(),
    };
    if same {
        return Err(refused(
            "no_change",
            "that is what the next worker gets already",
        ));
    }

    let mut sizes = None;
    let mut limits = None;
    let mut above_limit = None;
    if let Some(old) = &old_value {
        let new = new_value.clone();
        let new = new.or_else(|| in_force(setting, None, known.template));
        let ends = (
            size_of(setting, old),
            new.and_then(|new| size_of(setting, &new)),
        );
        if let (Setting::Memory | Setting::Cpu, (Some(old), Some(new))) = (setting, ends) {
            let range = known.template.limits();
            let range = match setting {
                Setting::Memory => range.memory,
                _ => range.cpu,
            };
            let ends = Sizes { old, new };
            above_limit = within(setting, &ends, new_value.is_none(), &range)?;
            limits = Some(range);
            sizes = Some(ends);
        }
    }
    if sizes.is_none() && matches!(setting, Setting::Memory | Setting::Cpu) {
        return Err(refused("busy", "the template could not be read, try again"));
    }

    let evidence = cited(ask, known)?;
    let ids = |evidence: &[Cited]| {
        let mut ids: Vec<String> = evidence.iter().map(|cited| cited.id.clone()).collect();
        ids.sort();
        ids
    };
    if let Some(open) = known.open {
        if open.coordinator == known.coordinator
            && open.draft.new_value == new_value
            && open.reason == ask.reason
            && ids(&open.draft.evidence) == ids(&evidence)
        {
            return Ok(Judged::Same(open.id.clone()));
        }
    }

    let raise = sizes.as_ref().is_some_and(|sizes| sizes.new > sizes.old);
    let in_force = |cited: &Cited| Some(&cited.value_in_force) == old_value.as_ref();
    // What speaks for a raise has seen the value in force, also after a decline.
    let supports =
        |cited: &&Cited| speaks(setting, raise, cited.kind) && (!raise || in_force(cited));
    let declined = declined_at(setting, new_value.as_deref(), sizes.as_ref(), known);
    let newer = |at| {
        let mut supporting = evidence.iter().filter(supports);
        supporting.any(|cited| cited.last_at > at)
    };
    let missing = if declined.is_some_and(|at| !newer(at)) {
        Some(refused(
            "declined_before",
            "a user declined this change; propose it again with evidence that is newer than that, \
             or when a user asks you for it",
        ))
    } else if raise && !evidence.iter().any(|cited| supports(&cited)) {
        Some(refused(
            "needs_evidence",
            match setting {
                Setting::Memory => {
                    "more memory needs evidence of a worker that had the value in force: that it \
                     ran out of memory, or used over 90% of it"
                }
                _ => {
                    "more processor needs evidence of a worker that had the value in force: that \
                     it used over 90% of it for a minute"
                }
            },
        ))
    } else {
        None
    };
    // What a record supports does not rest on a user's word.
    let on_word = ask.user_asked && (missing.is_some() || evidence.is_empty());
    if on_word && !users_word(known) {
        return Err(missing.unwrap_or_else(|| {
            refused(
                "needs_evidence",
                "no user wrote to you since you last said that one asked for a change of this \
                 setting, or since one declined it; propose it without user_asked",
            )
        }));
    }
    if let (Some(missing), false) = (missing, on_word) {
        return Err(missing);
    }
    Ok(Judged::New(Draft {
        old_value,
        new_value,
        evidence,
        user_asked: on_word,
        above_limit,
        limits,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::worker_tuning::Sighting;
    use serde_json::json;

    /// Workers have 6Gi and 4 processors by the template; 1Gi to 12Gi and 500m to 8 are allowed.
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

    fn spec(values: serde_json::Value) -> WorkerSettingsSpec {
        let mut spec = json!({"project": "p"});
        spec.as_object_mut()
            .unwrap()
            .extend(values.as_object().unwrap().clone());
        serde_json::from_value(spec).unwrap()
    }

    fn record(id: &str, kind: EvidenceKind, value: &str, at: i64) -> EvidenceRecord {
        EvidenceRecord {
            id: id.into(),
            project: "p".into(),
            coordinator: "c1".into(),
            unit: "u1".into(),
            task: Some("t1".into()),
            count: 1,
            first_at: at,
            last: Sighting {
                kind,
                measured: "much".into(),
                value_in_force: value.into(),
                exit_code: None,
                at,
                source: "s".into(),
            },
        }
    }

    /// A project, and what was proposed there before.
    #[derive(Clone)]
    struct Case {
        spec: Option<WorkerSettingsSpec>,
        evidence: Vec<EvidenceRecord>,
        open: Option<Proposal>,
        declines: Vec<Decline>,
        last_prompt: Option<i64>,
        last_on_request: Option<i64>,
        template: DaemonTemplateSpec,
    }

    impl Case {
        /// A worker ran out of memory under 6Gi at 100, another used 6Gi and 4 processors.
        fn new() -> Self {
            Self {
                spec: None,
                evidence: vec![
                    record("oom", EvidenceKind::OutOfMemory, "6Gi", 100),
                    record("full", EvidenceKind::MemoryUse, "6Gi", 100),
                    record("busy", EvidenceKind::CpuUse, "4", 100),
                    record("old", EvidenceKind::OutOfMemory, "4Gi", 100),
                    record("error", EvidenceKind::Error, "6Gi", 100),
                ],
                open: None,
                declines: vec![],
                last_prompt: None,
                last_on_request: None,
                template: template(),
            }
        }

        fn ask(&self, ask: &Ask<'_>) -> Result<Judged, Refused> {
            judge(
                ask,
                &Known {
                    coordinator: "c1",
                    spec: self.spec.as_ref(),
                    template: &self.template,
                    evidence: &self.evidence,
                    open: self.open.as_ref(),
                    declines: &self.declines,
                    last_prompt: self.last_prompt,
                    last_on_request: self.last_on_request,
                },
            )
        }

        fn with(&self, setting: Setting, value: Option<&str>, evidence: &[&str]) -> Outcome {
            let evidence: Vec<String> = evidence.iter().map(|id| (*id).into()).collect();
            Outcome(self.ask(&Ask {
                setting,
                value,
                reason: "it needs it",
                evidence: &evidence,
                user_asked: false,
            }))
        }

        fn on_request(&self, setting: Setting, value: Option<&str>) -> Outcome {
            Outcome(self.ask(&Ask {
                setting,
                value,
                reason: "it needs it",
                evidence: &[],
                user_asked: true,
            }))
        }
    }

    #[derive(Debug)]
    struct Outcome(Result<Judged, Refused>);

    impl Outcome {
        fn code(&self) -> &'static str {
            match &self.0 {
                Ok(Judged::New(_)) => "new",
                Ok(Judged::Same(_)) => "same",
                Err(refused) => refused.code,
            }
        }

        fn draft(self) -> Draft {
            match self.0 {
                Ok(Judged::New(draft)) => draft,
                other => panic!("{other:?}"),
            }
        }

        fn says(&self) -> &str {
            &self.0.as_ref().unwrap_err().message
        }
    }

    use Setting::{Cpu, Effort, Memory, Model};

    #[test]
    fn only_a_setting_of_the_workers_can_be_changed() {
        for setting in [Memory, Cpu, Model, Effort] {
            assert_eq!(setting_of(setting.as_str()), Ok(setting));
        }
        for later in [
            "startup_script",
            "instructions",
            "env:A",
            "skill:a",
            "hook:a",
            "mcp_server:a",
        ] {
            assert_eq!(setting_of(later).unwrap_err().code, "not_supported_yet");
        }
        for never in [
            "image",
            "permissions",
            "limits",
            "places",
            "worker_model",
            "",
            "environment",
        ] {
            assert_eq!(setting_of(never).unwrap_err().code, "not_changeable");
        }
    }

    #[test]
    fn a_value_has_the_form_of_its_setting() {
        let case = Case::new();
        for (setting, value) in [
            (Memory, "much"),
            (Memory, ""),
            (Memory, "99999999999999Pi"),
            (Cpu, "4 cores"),
            (Model, "two words"),
            (Model, ""),
            (Effort, "level 3"),
            (Effort, ""),
        ] {
            assert_eq!(
                case.with(setting, Some(value), &[]).code(),
                "unknown_value",
                "{value}"
            );
        }
        let effort = case.with(Effort, Some("High"), &[]).draft();
        assert_eq!(effort.new_value.as_deref(), Some("high"));
        assert_eq!((effort.old_value, effort.limits), (None, None));
    }

    #[test]
    fn a_reason_has_1_to_2000_characters() {
        let case = Case::new();
        let of = |reason: &str| {
            let ask = Ask {
                setting: Model,
                value: Some("opus"),
                reason,
                evidence: &[],
                user_asked: false,
            };
            Outcome(case.ask(&ask)).code()
        };
        assert_eq!(of("  \n"), "invalid_argument");
        assert_eq!(of(&"ż".repeat(2_000)), "new");
        assert_eq!(of(&"ż".repeat(2_001)), "invalid_argument");
    }

    #[test]
    fn the_values_of_a_project_have_512_kib() {
        let mut case = Case::new();
        let script = "x".repeat(MAX_VALUES_BYTES - 40);
        case.spec = Some(spec(
            json!({"startupScript": {"value": script}, "effort": {"value": "low"}}),
        ));
        let refused = case.with(Model, Some("opus"), &[]);
        assert_eq!(refused.code(), "too_large");
        let used = serde_json::to_string(case.spec.as_ref().unwrap()).unwrap();
        assert!(
            refused.says().contains(&used.len().to_string()),
            "{refused:?}"
        );
        assert_eq!(
            case.with(Effort, None, &[]).code(),
            "new",
            "a removal takes no room"
        );
    }

    #[test]
    fn a_value_in_force_is_no_change() {
        let mut case = Case::new();
        assert_eq!(case.with(Memory, Some("6144Mi"), &[]).code(), "no_change");
        assert_eq!(case.with(Cpu, Some("4000m"), &[]).code(), "no_change");
        for setting in [Memory, Cpu, Model, Effort] {
            assert_eq!(
                case.with(setting, None, &[]).code(),
                "no_change",
                "nothing to remove"
            );
        }
        case.spec = Some(spec(
            json!({"model": {"value": "opus"}, "memory": {"value": "8Gi"}}),
        ));
        assert_eq!(case.with(Model, Some("opus"), &[]).code(), "no_change");
        assert_eq!(case.with(Memory, Some("8Gi"), &[]).code(), "no_change");
        let removed = case.with(Model, None, &[]).draft();
        assert_eq!(
            (removed.old_value.as_deref(), removed.new_value),
            (Some("opus"), None)
        );
        // A value that no worker can have is not in force, and can be taken away.
        case.spec = Some(spec(
            json!({"effort": {"value": "level 3"}, "memory": {"value": "much"}}),
        ));
        assert_eq!(case.with(Effort, None, &[]).code(), "new");
        let removed = case.with(Memory, None, &[]).draft();
        assert_eq!(removed.old_value.as_deref(), Some("6Gi"));
    }

    /// FR-018, US2.5 and US2.8.
    #[test]
    fn a_size_has_a_range_and_the_largest_limit_only_marks_it() {
        let mut case = Case::new();
        let refused = case.with(Memory, Some("13Gi"), &["oom"]);
        assert_eq!(refused.code(), "out_of_range");
        assert!(refused.says().contains("1Gi to 12Gi"), "{refused:?}");
        assert_eq!(
            case.with(Memory, Some("512Mi"), &["oom"]).code(),
            "out_of_range"
        );
        assert_eq!(case.with(Cpu, Some("499m"), &[]).code(), "out_of_range");
        let refused = case.with(Cpu, Some("8001m"), &["busy"]);
        assert!(refused.says().contains("500m to 8"), "{refused:?}");
        let most = case.with(Memory, Some("12Gi"), &["oom"]).draft();
        assert_eq!(
            (most.old_value.as_deref(), most.new_value.as_deref()),
            (Some("6Gi"), Some("12Gi"))
        );
        assert_eq!(most.above_limit, None);
        assert_eq!(most.limits, Some(case.template.limits().memory));

        case.spec = Some(spec(json!({"memory": {"value": "12Gi"}})));
        case.evidence
            .push(record("again", EvidenceKind::OutOfMemory, "12Gi", 200));
        let above = case.with(Memory, Some("16Gi"), &["again"]).draft();
        assert_eq!(above.above_limit.as_deref(), Some("12Gi"));
        assert_eq!(
            case.with(Memory, Some("16Gi"), &[]).code(),
            "needs_evidence"
        );
        assert_eq!(
            case.with(Memory, Some("25Gi"), &["again"]).code(),
            "out_of_range"
        );
    }

    /// A template below half of the smallest limit leaves nothing to propose.
    #[test]
    fn a_range_can_be_empty() {
        let mut case = Case::new();
        case.spec = None;
        case.template.roles.worker.memory =
            serde_json::from_value(json!({"requests": "128Mi"})).unwrap();
        let refused = case.with(Memory, Some("1Gi"), &["oom"]);
        assert_eq!(refused.code(), "out_of_range");
        assert!(refused.says().contains("template"), "{refused:?}");
    }

    #[test]
    fn a_removal_that_raises_is_a_raise() {
        let mut case = Case::new();
        case.spec = Some(spec(json!({"memory": {"value": "4Gi"}})));
        assert_eq!(case.with(Memory, None, &[]).code(), "needs_evidence");
        assert_eq!(case.with(Memory, None, &["old"]).code(), "new");
        case.spec = Some(spec(json!({"memory": {"value": "2Gi"}})));
        assert_eq!(case.with(Memory, None, &["old"]).code(), "out_of_range");
        case.spec = Some(spec(json!({"memory": {"value": "8Gi"}})));
        assert_eq!(case.with(Memory, None, &[]).code(), "new");
    }

    fn open(coordinator: &str, value: &str, evidence: &[&str]) -> Proposal {
        let case = Case::new();
        Proposal {
            id: "p1".into(),
            project: "p".into(),
            setting: Memory,
            coordinator: coordinator.into(),
            reason: "it needs it".into(),
            draft: case.with(Memory, Some(value), evidence).draft(),
            replaces: None,
            state: ProposalState::Open,
            answered_by: None,
            answered_at: None,
            note: None,
            created_at: 100,
        }
    }

    #[test]
    fn the_same_proposal_again_is_answered_with_the_open_one() {
        let mut case = Case::new();
        case.open = Some(open("c1", "12Gi", &["oom", "full"]));
        let same = case.with(Memory, Some("12288Mi"), &["full", "oom"]);
        assert_eq!(same.0, Ok(Judged::Same("p1".into())));
        assert_eq!(case.with(Memory, Some("12Gi"), &["oom"]).code(), "new");
        assert_eq!(
            case.with(Memory, Some("10Gi"), &["oom", "full"]).code(),
            "new"
        );
        case.open.as_mut().unwrap().reason = "another".into();
        assert_eq!(
            case.with(Memory, Some("12Gi"), &["oom", "full"]).code(),
            "new"
        );
        case.open = Some(open("c2", "12Gi", &["oom"]));
        assert_eq!(case.with(Memory, Some("12Gi"), &["oom"]).code(), "new");
    }

    fn declined(old: Option<&str>, new: Option<&str>, at: i64) -> Decline {
        Decline {
            old_value: old.map(str::to_owned),
            new_value: new.map(str::to_owned),
            at,
        }
    }

    /// FR-012, US3.3.
    #[test]
    fn a_declined_change_needs_something_new() {
        let mut case = Case::new();
        case.declines = vec![declined(Some("6Gi"), Some("12Gi"), 150)];
        for again in ["12Gi", "10Gi"] {
            let refused = case.with(Memory, Some(again), &["oom", "full"]);
            assert_eq!(refused.code(), "declined_before", "{again}");
        }
        assert_eq!(
            case.with(Memory, Some("4Gi"), &[]).code(),
            "new",
            "the other direction"
        );
        case.evidence
            .push(record("newer", EvidenceKind::Error, "6Gi", 151));
        assert_eq!(
            case.with(Memory, Some("12Gi"), &["oom", "newer"]).code(),
            "declined_before",
            "it does not speak for more memory"
        );
        case.evidence[0].last.at = 151;
        assert_eq!(case.with(Memory, Some("12Gi"), &["oom"]).code(), "new");
        assert_eq!(
            case.with(Memory, Some("12Gi"), &["full"]).code(),
            "declined_before"
        );

        // An older decline still counts behind a newer one of the other direction.
        case.evidence[0].last.at = 100;
        case.declines.push(declined(Some("6Gi"), Some("4Gi"), 160));
        assert_eq!(
            case.with(Memory, Some("10Gi"), &["oom"]).code(),
            "declined_before"
        );
        assert_eq!(
            case.with(Memory, Some("5Gi"), &["oom"]).code(),
            "declined_before"
        );
        assert_eq!(
            case.with(Memory, Some("5Gi"), &["newer"]).code(),
            "declined_before"
        );
        case.evidence[4].last.at = 161;
        assert_eq!(case.with(Memory, Some("5Gi"), &["error"]).code(), "new");
    }

    /// FR-012, FR-013: one record is newer than the decline and under the value in force, not two that
    /// have one of the two each.
    #[test]
    fn one_record_lifts_the_decline_of_a_raise() {
        let mut case = Case::new();
        case.declines = vec![declined(Some("6Gi"), Some("12Gi"), 150)];
        case.evidence
            .push(record("smaller", EvidenceKind::OutOfMemory, "4Gi", 151));
        assert_eq!(
            case.with(Memory, Some("12Gi"), &["oom", "smaller"]).code(),
            "declined_before"
        );
        case.evidence
            .push(record("again", EvidenceKind::OutOfMemory, "6Gi", 151));
        let lifted = case.with(Memory, Some("12Gi"), &["oom", "again"]);
        assert_eq!(lifted.code(), "new");
        // Less memory is not asked for because of the value in force.
        case.declines = vec![declined(Some("6Gi"), Some("4Gi"), 150)];
        assert_eq!(case.with(Memory, Some("5Gi"), &["smaller"]).code(), "new");
    }

    /// FR-020, US4.3.
    #[test]
    fn a_model_that_the_cli_does_not_know_is_refused_by_name() {
        let mut case = Case::new();
        for name in MODEL_SHORTCUTS {
            assert_eq!(case.with(Model, Some(name), &[]).code(), "new", "{name}");
        }
        for name in ["gpt-9", "default", "Opus"] {
            let refused = case.with(Model, Some(name), &[]);
            assert_eq!(refused.code(), "unknown_value", "{name}");
            assert!(
                refused.says().contains(name) && refused.says().contains("opus"),
                "{refused:?}"
            );
        }
        // An administrator can name any model, and that one is in force.
        case.spec = Some(spec(json!({"model": {"value": "claude-opus-5-5"}})));
        let changed = case.with(Model, Some("opus"), &[]).draft();
        assert_eq!(changed.old_value.as_deref(), Some("claude-opus-5-5"));
    }

    #[test]
    fn another_model_than_the_declined_one_is_another_change() {
        let mut case = Case::new();
        case.declines = vec![
            declined(None, Some("opus"), 150),
            declined(Some("haiku"), None, 150),
        ];
        assert_eq!(
            case.with(Model, Some("opus"), &["oom"]).code(),
            "declined_before"
        );
        assert_eq!(case.with(Model, Some("sonnet"), &[]).code(), "new");
        case.spec = Some(spec(json!({"model": {"value": "haiku"}})));
        assert_eq!(case.with(Model, None, &[]).code(), "declined_before");
        case.evidence
            .push(record("used", EvidenceKind::MemoryUse, "6Gi", 151));
        assert_eq!(
            case.with(Model, None, &["used"]).code(),
            "declined_before",
            "no failure"
        );
        case.evidence
            .push(record("newer", EvidenceKind::CouldNotStart, "", 151));
        assert_eq!(case.with(Model, None, &["newer"]).code(), "new");
    }

    /// FR-013, US2.6.
    #[test]
    fn a_raise_needs_evidence_under_the_value_in_force() {
        let case = Case::new();
        for (evidence, code) in [
            (&["oom"][..], "new"),
            (&["full"], "new"),
            (&["old", "full"], "new"),
            (&[], "needs_evidence"),
            (&["old"], "needs_evidence"),
            (&["error"], "needs_evidence"),
            (&["busy"], "needs_evidence"),
            (&["oom", "gone"], "needs_evidence"),
        ] {
            assert_eq!(
                case.with(Memory, Some("8Gi"), evidence).code(),
                code,
                "{evidence:?}"
            );
        }
        assert_eq!(case.with(Cpu, Some("6"), &["busy"]).code(), "new");
        assert_eq!(case.with(Cpu, Some("6"), &["oom"]).code(), "needs_evidence");
        assert_eq!(
            case.with(Memory, Some("4Gi"), &[]).code(),
            "new",
            "a lower one needs none"
        );
        let draft = case.with(Memory, Some("8Gi"), &["oom", "oom"]).draft();
        assert_eq!(draft.evidence, [Cited::from(&case.evidence[0])]);
        assert!(!draft.user_asked);
    }

    /// FR-014.
    #[test]
    fn a_users_word_stands_for_evidence_once() {
        let mut case = Case::new();
        assert_eq!(
            case.on_request(Memory, Some("8Gi")).code(),
            "needs_evidence",
            "nobody wrote"
        );
        case.last_prompt = Some(200);
        assert!(case.on_request(Memory, Some("8Gi")).draft().user_asked);
        case.last_on_request = Some(200);
        assert_eq!(
            case.on_request(Memory, Some("8Gi")).code(),
            "needs_evidence"
        );
        case.last_on_request = Some(199);
        case.declines = vec![declined(Some("6Gi"), Some("8Gi"), 200)];
        assert_eq!(
            case.on_request(Memory, Some("8Gi")).code(),
            "declined_before"
        );
        assert_eq!(
            case.on_request(Memory, Some("4Gi")).code(),
            "needs_evidence",
            "a false word"
        );
        case.last_prompt = Some(201);
        assert!(case.on_request(Memory, Some("8Gi")).draft().user_asked);
    }

    /// "No measurement supports it" is not said of a proposal that one does support.
    #[test]
    fn evidence_goes_before_a_users_word() {
        let case = Case::new();
        let evidence = ["oom".to_owned()];
        let ask = Ask {
            setting: Memory,
            value: Some("8Gi"),
            reason: "it needs it",
            evidence: &evidence,
            user_asked: true,
        };
        assert!(!Outcome(case.ask(&ask)).draft().user_asked);
    }
}
