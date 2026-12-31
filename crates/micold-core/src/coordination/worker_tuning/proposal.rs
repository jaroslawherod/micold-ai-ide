//! What a coordinator proposes to change of its project's workers (#2996, FR-006, FR-010 to FR-014,
//! FR-018, FR-025, FR-039): the states of a proposal and the checks before a user is asked. Pure:
//! [`judge`] decides over what the store and the cluster say now.

use std::cmp::Ordering;

use serde_json::{json, Value};

pub use crate::platform::client_api::worker_tuning::{
    Cited, PodMemory, PodMemoryChange, ProposalState,
};

use super::{EvidenceKind, EvidenceRecord};
use crate::access::credential_shape::holds_credential;
use crate::coordination::worker_resize::Size;
use crate::coordination::worker_settings_view::{Setting, Unfit};
use crate::fleet::daemon_instance::spec::parse_cpu_milli;
use crate::fleet::daemon_instance::worker_settings::{
    effective_cpu, effective_memory, effective_request, uncut_request, Addition, EnvSetting,
    NameSetting, SettingChange, SizeOf, SizeSetting, TextSetting,
};
use crate::fleet::daemon_instance::{DaemonTemplateSpec, SizeRange, WorkerSettingsSpec};
use crate::fleet::kube_settings::Quantity;
use crate::sessions::additions::{Kind, Misfit};
use crate::sessions::structured::effort::{EffortLevel, EFFORT_LEVELS};
use crate::sessions::structured::model::{ModelName, MODEL_SHORTCUTS};

/// The longest reason, in characters (FR-006).
pub const MAX_REASON_CHARS: usize = 2_000;
/// The longest note of a user's answer, in characters (FR-015).
pub const MAX_NOTE_CHARS: usize = 2_000;
/// The most that the values of one project may take in the cluster, in bytes (FR-039).
pub const MAX_VALUES_BYTES: usize = 512 * 1024;

impl From<&EvidenceRecord> for Cited {
    fn from(record: &EvidenceRecord) -> Self {
        let last = &record.last;
        Self {
            id: record.id.clone(),
            kind: last.kind,
            measured: last.measured.clone(),
            value_in_force: last.value_in_force.clone(),
            // A record from before has one value for both.
            request_in_force: last
                .request_in_force
                .clone()
                .or_else(|| Some(last.value_in_force.clone()))
                .filter(|request| last.kind.names_request() && !request.is_empty()),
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
    /// The user's note; of an outdated one, why it is.
    pub note: Option<String>,
    /// When it was made, in Unix seconds.
    pub created_at: i64,
}

/// What a proposal that passed every check asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    /// The value in force: a size always, a model or an effort only when the project has one.
    pub old_value: Option<String>,
    /// Of a memory request, what its old value comes from ([`request_basis`]); `None` of any other
    /// setting (#3110).
    pub old_basis: Option<String>,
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
    pub setting: &'a Setting,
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

/// The setting `name`, when this release can change it (FR-025).
pub fn setting_of(name: &str) -> Result<Setting, Refused> {
    let Some(setting) = Setting::parse(name) else {
        return Err(refused(
            "not_changeable",
            "a coordinator can propose memory, memory_request, cpu, model, effort, startup_script, \
             instructions, env:<name>, skill:<name>, hook:<name> and mcp_server:<name> of the project's workers, \
             nothing else",
        ));
    };
    // Its name alone can be what is refused; the name is not repeated.
    match setting.unfit_name() {
        Some(unfit) => Err(unfit.into()),
        None => Ok(setting),
    }
}

impl From<Unfit> for Refused {
    fn from(unfit: Unfit) -> Self {
        let code = match unfit {
            Unfit::Shape(_) | Unfit::Misfit(Misfit::Secret) => "secret_refused",
            Unfit::Misfit(Misfit::Permission) => "not_changeable",
            Unfit::TooLarge(_) => "too_large",
            Unfit::Empty
            | Unfit::Name
            | Unfit::Nul
            | Unfit::AdditionName
            | Unfit::Misfit(Misfit::Form(_)) => "unknown_value",
        };
        refused(code, unfit.message())
    }
}

/// `spec` once `setting` has `value`, confirmed above the limit `above`, as the change `change`.
#[must_use]
pub fn applied(
    spec: Option<&WorkerSettingsSpec>,
    setting: &Setting,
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
        Setting::MemoryRequest => spec.memory_request = value.map(size),
        Setting::Cpu => spec.cpu = value.map(size),
        Setting::Model => spec.model = value.map(|value| NameSetting { value }),
        Setting::Effort => spec.effort = value.map(|value| NameSetting { value }),
        Setting::StartupScript => spec.startup_script = value.map(|value| TextSetting { value }),
        Setting::Env(key) => {
            let name = key.variable();
            spec.env.retain(|variable| variable.name != name);
            spec.env.extend(value.map(|value| EnvSetting {
                name: name.to_owned(),
                value,
            }));
        }
        Setting::Instructions => spec.instructions = value.map(|value| TextSetting { value }),
        Setting::Addition(key) => {
            let all = spec.additions_mut(key.kind());
            all.retain(|one| one.name != key.name());
            all.extend(value.map(|content| Addition {
                name: key.name().to_owned(),
                content,
            }));
        }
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
fn read(setting: &Setting, value: &str) -> Result<String, Refused> {
    if setting.is_text() {
        // As it is: blanks and a last newline are part of it.
        return match setting.unfit(value) {
            Some(unfit) => Err(unfit.into()),
            None => Ok(value.to_owned()),
        };
    }
    let value = value.trim();
    let (read, form) = match setting {
        Setting::Memory | Setting::MemoryRequest => {
            (setting.renamed(value), "a quantity of memory like 8Gi")
        }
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
        _ => (Some(value.to_owned()), "a text"),
    };
    read.ok_or_else(|| refused("unknown_value", format!("the value has to be {form}")))
}

/// [`read`], for a value that is proposed: a model and an effort have one of the names that every
/// picker offers (FR-020). No list of a worker's CLI reaches the orchestrator.
fn proposed(setting: &Setting, value: &str) -> Result<String, Refused> {
    let value = read(setting, value)?;
    let known: &[&str] = match setting {
        Setting::Model => &MODEL_SHORTCUTS,
        Setting::Effort => &EFFORT_LEVELS,
        _ => return Ok(value),
    };
    if !known.contains(&value.as_str()) {
        let message = format!(
            "{value} is no {} that can be proposed: it has to be one of {}",
            setting.as_str(),
            known.join(", ")
        );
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
fn size_of(setting: &Setting, value: &str) -> Option<u64> {
    match setting {
        Setting::Memory | Setting::MemoryRequest => Quantity::parse_k8s(value).map(|q| q.0),
        _ => parse_cpu_milli(value).map(u64::from),
    }
}

/// The size of a worker's pod under `spec`; `None` for a setting that is no size.
fn in_force(
    setting: &Setting,
    spec: Option<&WorkerSettingsSpec>,
    template: &DaemonTemplateSpec,
) -> Option<String> {
    let size = match setting {
        Setting::Memory => effective_memory(spec, template)?,
        Setting::MemoryRequest => effective_request(spec, template)?,
        Setting::Cpu => effective_cpu(spec, template)?,
        _ => return None,
    };
    Some(setting.named(size.size))
}

/// What a memory request comes from that no own value of the project or the template decides.
const FOLLOWS: &str = "the memory limit";

/// What the memory request in force comes from, before the cut to the limit (#3110 FR-013): the
/// project's own, else the one that the template sets apart, else [`FOLLOWS`]. With it an open
/// proposal for the request outlives a change of the limit.
fn request_basis(
    spec: Option<&WorkerSettingsSpec>,
    template: &DaemonTemplateSpec,
) -> Option<String> {
    let request = uncut_request(spec, template)?;
    Some(match request.of {
        SizeOf::MemoryLimit => FOLLOWS.to_owned(),
        SizeOf::Project | SizeOf::Template => Setting::MemoryRequest.named(request.size),
    })
}

/// The size that holds once the project's own value of `setting` is gone: a memory request then goes
/// by the project's memory limit, not by the template alone.
fn without_own(
    setting: &Setting,
    spec: Option<&WorkerSettingsSpec>,
    template: &DaemonTemplateSpec,
) -> Option<String> {
    let without = applied(spec, setting, None, None, "");
    in_force(setting, Some(&without), template)
}

/// Why the memory limit and the memory request of a pod would not fit each other with `new` for the
/// one that `setting` is (#3110 FR-017). Only the project's own request keeps a limit from being
/// lowered: that of the template is cut to it.
fn each_other(
    setting: &Setting,
    new: u64,
    spec: Option<&WorkerSettingsSpec>,
    template: &DaemonTemplateSpec,
) -> Result<(), Refused> {
    match setting {
        Setting::MemoryRequest => {
            let limit = effective_memory(spec, template).map(|limit| limit.size);
            let Some(limit) = limit.filter(|limit| new > *limit) else {
                return Ok(());
            };
            let message = format!(
                "the memory request can be at most the memory limit in force, {}",
                setting.named(limit)
            );
            Err(refused("above_memory_limit", message))
        }
        Setting::Memory => {
            let own = uncut_request(spec, template).filter(|own| own.of == SizeOf::Project);
            let Some(own) = own.filter(|own| own.size > new) else {
                return Ok(());
            };
            let message = format!(
                "the project's memory request, {}, would be above this memory limit: change the \
                 request first",
                setting.named(own.size)
            );
            Err(refused("below_memory_request", message))
        }
        _ => Ok(()),
    }
}

/// Whether a record of `kind` speaks for `setting` getting more, or, for no raise, against what
/// was declined (FR-012, FR-013).
fn speaks(setting: &Setting, raise: bool, kind: EvidenceKind) -> bool {
    match (setting, raise) {
        (Setting::Memory, true) => {
            matches!(kind, EvidenceKind::OutOfMemory | EvidenceKind::MemoryUse)
        }
        // Use above the request is what a limit above it is for.
        (Setting::MemoryRequest, true) => {
            matches!(
                kind,
                EvidenceKind::OutOfMemory | EvidenceKind::EvictedForMemory
            )
        }
        (Setting::Cpu, true) => kind == EvidenceKind::CpuUse,
        (Setting::Memory | Setting::MemoryRequest | Setting::Cpu, false) => true,
        _ => kind.is_failure(),
    }
}

/// Whether `cited` speaks for the change: for a raise only what has seen the value in force, `old`.
fn supports(setting: &Setting, raise: bool, old: Option<&str>, cited: &Cited) -> bool {
    let had = match (setting, &cited.request_in_force) {
        (Setting::MemoryRequest, Some(request)) => request,
        _ => &cited.value_in_force,
    };
    let in_force = Some(had.as_str()) == old;
    speaks(setting, raise, cited.kind) && (!raise || in_force)
}

/// The limit that `value` is above, or why the change `sizes` is refused (FR-018). A removal takes
/// the administrator's own size, so only the doubling counts for it, and not even that for the memory
/// request, which the limit bounds.
fn within(
    setting: &Setting,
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
    let doubles = sizes.new > most && !(removal && *setting == Setting::MemoryRequest);
    if doubles || (!removal && sizes.new < min) {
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
    setting: &Setting,
    new_value: Option<&str>,
    sizes: Option<&Sizes>,
    known: &Known<'_>,
) -> Option<i64> {
    let removed = without_own(setting, known.spec, known.template);
    let size = |value: Option<&str>| size_of(setting, value.or(removed.as_deref())?);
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

/// The value in force: a size always, another only when the project has one.
fn old_value(
    setting: &Setting,
    spec: Option<&WorkerSettingsSpec>,
    template: &DaemonTemplateSpec,
) -> Option<String> {
    match setting {
        Setting::Memory | Setting::MemoryRequest | Setting::Cpu => {
            in_force(setting, spec, template)
        }
        // One that no CLI or worker can have is not in force.
        _ => {
            let (value, _) = setting.written(spec?)?;
            read(setting, value).ok()
        }
    }
}

/// A change of a setting that its rules and the limits allow.
struct Change {
    old_value: Option<String>,
    new_value: Option<String>,
    /// Of a size.
    sizes: Option<Sizes>,
    /// Of a size.
    limits: Option<SizeRange>,
    above_limit: Option<String>,
}

impl Change {
    fn is_raise(&self) -> bool {
        self.sizes
            .as_ref()
            .is_some_and(|sizes| sizes.new > sizes.old)
    }
}

/// The change of `setting` from what `spec` and `template` have to `value`, `None` to remove the
/// project's.
fn change_of(
    setting: &Setting,
    value: Option<&str>,
    spec: Option<&WorkerSettingsSpec>,
    template: &DaemonTemplateSpec,
) -> Result<Change, Refused> {
    let new_value = value.map(|value| proposed(setting, value)).transpose()?;
    let written = spec.and_then(|spec| setting.written(spec));
    let old_value = old_value(setting, spec, template);
    if let Some(new) = &new_value {
        let longest_id = "0".repeat(64);
        let above = Some(new.as_str());
        let next = applied(spec, setting, Some(new), above, &longest_id);
        if bytes(&next) > MAX_VALUES_BYTES {
            let used = spec.map_or(0, bytes);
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
        let new = new.or_else(|| without_own(setting, spec, template));
        let ends = (
            size_of(setting, old),
            new.and_then(|new| size_of(setting, &new)),
        );
        if let (true, (Some(old), Some(new))) = (setting.is_size(), ends) {
            each_other(setting, new, spec, template)?;
            let range = template.limits();
            let range = match setting {
                Setting::Cpu => range.cpu,
                _ => range.memory,
            };
            let ends = Sizes { old, new };
            above_limit = within(setting, &ends, new_value.is_none(), &range)?;
            limits = Some(range);
            sizes = Some(ends);
        }
    }
    if sizes.is_none() && setting.is_size() {
        return Err(refused("busy", "the template could not be read, try again"));
    }
    Ok(Change {
        old_value,
        new_value,
        sizes,
        limits,
        above_limit,
    })
}

/// The memory of the next pods without `proposal` and with it, by what the cluster has now (#3110):
/// of one for a memory setting that still holds.
#[must_use]
pub fn memory_change(
    proposal: &Proposal,
    spec: Option<&WorkerSettingsSpec>,
    template: &DaemonTemplateSpec,
) -> Option<PodMemoryChange> {
    if !matches!(proposal.setting, Setting::Memory | Setting::MemoryRequest) {
        return None;
    }
    let next = next_spec(proposal, spec, template)?;
    Some(PodMemoryChange {
        now: pod_memory(spec, template)?,
        next: pod_memory(Some(&next), template)?,
    })
}

/// The size of the next pods without `proposal` and with it (#3079), of one for a size that
/// still holds.
#[must_use]
pub fn size_change(
    proposal: &Proposal,
    spec: Option<&WorkerSettingsSpec>,
    template: &DaemonTemplateSpec,
) -> Option<(Size, Size)> {
    if !matches!(
        proposal.setting,
        Setting::Memory | Setting::MemoryRequest | Setting::Cpu
    ) {
        return None;
    }
    let next = next_spec(proposal, spec, template)?;
    Some((
        Size::in_force(spec, template)?,
        Size::in_force(Some(&next), template)?,
    ))
}

/// The project's values once `proposal` is confirmed; `None` for one that no longer holds.
fn next_spec(
    proposal: &Proposal,
    spec: Option<&WorkerSettingsSpec>,
    template: &DaemonTemplateSpec,
) -> Option<WorkerSettingsSpec> {
    let above = recheck(proposal, spec, template).ok()?;
    let value = proposal.draft.new_value.as_deref();
    Some(applied(
        spec,
        &proposal.setting,
        value,
        above.as_deref(),
        &proposal.id,
    ))
}

/// The memory of a pod made now.
fn pod_memory(
    spec: Option<&WorkerSettingsSpec>,
    template: &DaemonTemplateSpec,
) -> Option<PodMemory> {
    Some(PodMemory {
        limit: in_force(&Setting::Memory, spec, template)?,
        request: in_force(&Setting::MemoryRequest, spec, template)?,
        follows: effective_request(spec, template)?.of == SizeOf::MemoryLimit,
    })
}

/// Whether `ask` is put to a user, by the checks of data-model.md from the third on.
pub fn judge(ask: &Ask<'_>, known: &Known<'_>) -> Result<Judged, Refused> {
    let setting = ask.setting;
    let length = ask.reason.chars().count();
    if ask.reason.trim().is_empty() || length > MAX_REASON_CHARS {
        let message = format!("reason must have 1 to {MAX_REASON_CHARS} characters");
        return Err(refused("invalid_argument", message));
    }
    if holds_credential(ask.reason) {
        let message = "the reason holds what looks like a credential; it is stored and shown";
        return Err(refused("secret_refused", message));
    }
    let change = change_of(setting, ask.value, known.spec, known.template)?;

    let evidence = cited(ask, known)?;
    let ids = |evidence: &[Cited]| {
        let mut ids: Vec<String> = evidence.iter().map(|cited| cited.id.clone()).collect();
        ids.sort();
        ids
    };
    if let Some(open) = known.open {
        if open.coordinator == known.coordinator
            && open.draft.new_value == change.new_value
            && open.reason == ask.reason
            && ids(&open.draft.evidence) == ids(&evidence)
        {
            return Ok(Judged::Same(open.id.clone()));
        }
    }

    let raise = change.is_raise();
    let supports = |cited: &&Cited| supports(setting, raise, change.old_value.as_deref(), cited);
    let declined = declined_at(
        setting,
        change.new_value.as_deref(),
        change.sizes.as_ref(),
        known,
    );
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
                Setting::MemoryRequest => {
                    "a larger memory request needs evidence of a worker that had the request in \
                     force: that it ran out of memory, or was evicted for want of memory"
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
        old_value: change.old_value,
        old_basis: match setting {
            Setting::MemoryRequest => request_basis(known.spec, known.template),
            _ => None,
        },
        new_value: change.new_value,
        evidence,
        user_asked: on_word,
        above_limit: change.above_limit,
        limits: change.limits,
    }))
}

/// Whether `proposal` can still be stored, by the values and the limits of now and its own copy of the
/// evidence (FR-016): the limit that its value is above now. The code `busy` says that this cannot
/// be told now; any other that the proposal is outdated, and why.
pub fn recheck(
    proposal: &Proposal,
    spec: Option<&WorkerSettingsSpec>,
    template: &DaemonTemplateSpec,
) -> Result<Option<String>, Refused> {
    let (setting, draft) = (&proposal.setting, &proposal.draft);
    let outdated = |message: String| Err(refused("outdated", message));
    let named = |value: Option<&str>| setting.in_words(value);
    // The request in force also follows a change of the limit, which ends no proposal for it.
    let (old, then) = match setting {
        Setting::MemoryRequest => (request_basis(spec, template), &draft.old_basis),
        _ => (old_value(setting, spec, template), &draft.old_value),
    };
    if old != *then && *setting == Setting::StartupScript {
        return outdated("the start-up script is another one now".into());
    }
    if old != *then {
        return outdated(format!(
            "{} is {} now, no longer {}",
            setting.as_str(),
            named(old.as_deref()),
            named(then.as_deref()),
        ));
    }
    let change = change_of(setting, draft.new_value.as_deref(), spec, template)?;
    if let (Some(above), Some(then), Some(now)) =
        (&change.above_limit, &draft.limits, &change.limits)
    {
        let max = |limits: &SizeRange| size_of(setting, &limits.max);
        if max(now) < max(then) {
            return outdated(format!(
                "the largest limit was lowered to {above}, below the proposed value"
            ));
        }
    }
    // The larger limit that made the removal of a request a raise was confirmed itself.
    let of_limit = *setting == Setting::MemoryRequest && draft.new_value.is_none();
    let raise = change.is_raise() && !of_limit;
    let backed = |cited: &Cited| supports(setting, raise, draft.old_value.as_deref(), cited);
    if raise && !draft.user_asked && !draft.evidence.iter().any(backed) {
        return outdated(
            "it gives the workers more now, which its evidence does not support".into(),
        );
    }
    Ok(change.above_limit)
}

/// The merge patch that brings `setting` and the list of changes to what `spec` has of them.
#[must_use]
pub fn patch_of(setting: &Setting, spec: &WorkerSettingsSpec) -> Value {
    let written = setting.written(spec);
    // A list is replaced as a whole.
    let (field, written) = match setting {
        // A merge would keep the mark of the value before.
        Setting::Memory | Setting::MemoryRequest | Setting::Cpu => (
            match setting {
                Setting::MemoryRequest => "memoryRequest",
                named => named.as_str(),
            },
            json!(written.map(|(value, above)| json!({"value": value, "aboveLimit": above}))),
        ),
        Setting::Env(_) => ("env", json!(spec.env)),
        Setting::Addition(key) => {
            let field = match key.kind() {
                Kind::Skill => "skills",
                Kind::Hook => "hooks",
                Kind::McpServer => "mcpServers",
            };
            (field, json!(spec.additions(key.kind())))
        }
        Setting::Model | Setting::Effort | Setting::StartupScript | Setting::Instructions => (
            match setting {
                Setting::StartupScript => "startupScript",
                named => named.as_str(),
            },
            json!(written.map(|(value, _)| json!({ "value": value }))),
        ),
    };
    json!({field: written, "changes": spec.changes})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::worker_tuning::Sighting;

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
                request_in_force: None,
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
                setting: &setting,
                value,
                reason: "it needs it",
                evidence: &evidence,
                user_asked: false,
            }))
        }

        fn on_request(&self, setting: Setting, value: Option<&str>) -> Outcome {
            Outcome(self.ask(&Ask {
                setting: &setting,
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

    use Setting::{Cpu, Effort, Memory, MemoryRequest, Model, StartupScript};

    #[test]
    fn only_a_setting_of_the_workers_can_be_changed() {
        for setting in [Memory, Cpu, Model, Effort, StartupScript, Setting::env("A")] {
            assert_eq!(setting_of(setting.as_str()), Ok(setting.clone()));
        }
        for addition in ["instructions", "skill:a", "hook:a-b", "mcp_server:A_1"] {
            assert_eq!(setting_of(addition).unwrap().as_str(), addition);
        }
        for never in [
            "image",
            "permissions",
            "limits",
            "places",
            "worker_model",
            "",
            "environment",
            "env",
            "env:",
            "skill",
            "skill:",
            "hook",
            "agent:a",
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
            // The form of a level, and none that a CLI has.
            (Effort, "huge"),
            (Effort, "auto"),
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
                setting: &Model,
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
        case.evidence[0].last.at = 150;
        assert_eq!(
            case.with(Memory, Some("12Gi"), &["oom"]).code(),
            "declined_before",
            "of the same second, so not after the decline"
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
            setting: &Memory,
            value: Some("8Gi"),
            reason: "it needs it",
            evidence: &evidence,
            user_asked: true,
        };
        assert!(!Outcome(case.ask(&ask)).draft().user_asked);
    }

    /// The open proposal of `draft`, as it is stored.
    fn stored(setting: Setting, draft: Draft) -> Proposal {
        Proposal {
            id: "p1".into(),
            project: "p".into(),
            setting,
            coordinator: "c1".into(),
            reason: "it needs it".into(),
            draft,
            replaces: None,
            state: ProposalState::Open,
            answered_by: None,
            answered_at: None,
            note: None,
            created_at: 100,
        }
    }

    fn limited(max: &str, min: &str) -> DaemonTemplateSpec {
        let mut template = template();
        let mut limits = template.limits();
        limits.memory.max = max.into();
        limits.memory.min = min.into();
        template.worker_limits = Some(limits);
        template
    }

    /// FR-016: nothing changed since, so it holds; the records themselves are not needed.
    #[test]
    fn a_proposal_holds_while_nothing_changed() {
        let case = Case::new();
        let raise = stored(Memory, case.with(Memory, Some("8Gi"), &["oom"]).draft());
        assert_eq!(recheck(&raise, None, &template()), Ok(None));
        let model = stored(Model, case.with(Model, Some("opus"), &[]).draft());
        assert_eq!(recheck(&model, None, &template()), Ok(None));
        // Another setting changed.
        let cpu = spec(json!({"cpu": {"value": "2"}}));
        assert_eq!(recheck(&raise, Some(&cpu), &template()), Ok(None));
    }

    /// #3143 FR-023: where the template sets the two processor numbers apart, its value of the
    /// processor is the limit.
    #[test]
    fn the_template_value_of_the_processor_is_the_limit() {
        let mut apart = template();
        apart.roles.worker.cpu.requests = "1".into();
        apart.roles.worker.cpu.limits = Some("4".into());
        let of = |t| in_force(&Setting::Cpu, None, t);
        assert!(of(&apart).is_some());
        assert_eq!(of(&apart), of(&template()));
    }

    /// FR-016: another value is in force than the user was shown.
    #[test]
    fn a_proposal_is_outdated_by_another_old_value() {
        let case = Case::new();
        let raise = stored(Memory, case.with(Memory, Some("8Gi"), &["oom"]).draft());
        let changed = spec(json!({"memory": {"value": "5Gi"}}));
        let why = recheck(&raise, Some(&changed), &template()).unwrap_err();
        assert_ne!(why.code, "busy");
        assert!(
            why.message.contains("5Gi") && why.message.contains("6Gi"),
            "{why:?}"
        );
        let mut grown = template();
        grown.roles.worker.memory = serde_json::from_value(json!({"requests": "7Gi"})).unwrap();
        assert!(recheck(&raise, None, &grown).is_err());
        let model = stored(Model, case.with(Model, Some("opus"), &[]).draft());
        for now in ["opus", "haiku"] {
            let changed = spec(json!({"model": {"value": now}}));
            assert!(recheck(&model, Some(&changed), &template()).is_err());
        }
        // A removal of what is gone already, though the size in force is the same.
        let mut had = Case::new();
        had.spec = Some(spec(json!({"memory": {"value": "6Gi"}})));
        let removal = stored(Memory, had.with(Memory, None, &[]).draft());
        assert_eq!(recheck(&removal, had.spec.as_ref(), &template()), Ok(None));
        assert!(recheck(&removal, None, &template()).is_err());
    }

    /// FR-016: a limit was raised over the value, or lowered under it; US2.8: one that was above
    /// the limit all along is confirmed against the limit of now.
    #[test]
    fn a_proposal_is_outdated_by_a_limit_that_leaves_its_value_out() {
        let case = Case::new();
        let lower = stored(Memory, case.with(Memory, Some("2Gi"), &[]).draft());
        assert!(recheck(&lower, None, &limited("12Gi", "3Gi")).is_err());
        let raise = stored(Memory, case.with(Memory, Some("10Gi"), &["oom"]).draft());
        let why = recheck(&raise, None, &limited("8Gi", "1Gi")).unwrap_err();
        assert!(why.message.contains("8Gi"), "{why:?}");
        assert_eq!(recheck(&raise, None, &limited("10Gi", "1Gi")), Ok(None));

        let mut tight = Case::new();
        tight.template = limited("8Gi", "1Gi");
        let above = tight.with(Memory, Some("12Gi"), &["oom"]).draft();
        assert_eq!(above.above_limit.as_deref(), Some("8Gi"));
        let above = stored(Memory, above);
        for (max, marked) in [("8Gi", Some("8Gi")), ("9Gi", Some("9Gi")), ("16Gi", None)] {
            let now = recheck(&above, None, &limited(max, "1Gi"));
            assert_eq!(now, Ok(marked.map(str::to_owned)), "{max}");
        }
        assert!(recheck(&above, None, &limited("7Gi", "1Gi")).is_err());
    }

    /// FR-016: a removal that has become a raise needs what a raise needs, of its own evidence.
    #[test]
    fn a_removal_is_outdated_when_the_template_grew() {
        let mut case = Case::new();
        case.spec = Some(spec(json!({"memory": {"value": "6Gi"}})));
        let mut grown = template();
        grown.roles.worker.memory = serde_json::from_value(json!({"requests": "8Gi"})).unwrap();
        let bare = stored(Memory, case.with(Memory, None, &[]).draft());
        assert!(recheck(&bare, case.spec.as_ref(), &grown).is_err());
        let backed = stored(Memory, case.with(Memory, None, &["oom"]).draft());
        assert_eq!(recheck(&backed, case.spec.as_ref(), &grown), Ok(None));
        grown.roles.worker.memory = serde_json::from_value(json!({"requests": "13Gi"})).unwrap();
        assert!(recheck(&backed, case.spec.as_ref(), &grown).is_err());
    }

    /// The patch leaves nothing of the value before it, and takes a removed one away.
    #[test]
    fn a_patch_has_the_setting_and_the_changes_and_nothing_else() {
        let old = spec(json!({"memory": {"value": "16Gi", "aboveLimit": "12Gi"},
            "cpu": {"value": "2"}, "changes": [{"setting": "cpu", "id": "a"}]}));
        let new = applied(Some(&old), &Memory, Some("8Gi"), None, "b");
        let changes = json!([{"setting": "cpu", "id": "a"}, {"setting": "memory", "id": "b"}]);
        assert_eq!(
            patch_of(&Memory, &new),
            json!({"memory": {"value": "8Gi", "aboveLimit": null}, "changes": changes})
        );
        let none = applied(Some(&old), &Memory, None, None, "b");
        assert_eq!(
            patch_of(&Memory, &none),
            json!({"memory": null, "changes": changes})
        );
        // #3110 FR-010: one memory value leaves the other.
        let request = applied(Some(&old), &MemoryRequest, Some("4Gi"), None, "b");
        assert_eq!(request.memory, old.memory);
        let changes = json!([{"setting": "cpu", "id": "a"},
            {"setting": "memory_request", "id": "b"}]);
        assert_eq!(
            patch_of(&MemoryRequest, &request),
            json!({"memoryRequest": {"value": "4Gi", "aboveLimit": null}, "changes": changes})
        );
        let limit = applied(Some(&request), &Memory, Some("8Gi"), None, "c");
        assert_eq!(limit.memory_request, request.memory_request);
        assert!(patch_of(&Memory, &limit).get("memoryRequest").is_none());
        let none = applied(Some(&request), &MemoryRequest, None, None, "b");
        assert_eq!(
            (none.memory, none.memory_request),
            (old.memory.clone(), None)
        );
        let model = applied(Some(&old), &Model, Some("opus"), None, "b");
        assert_eq!(patch_of(&Model, &model)["model"], json!({"value": "opus"}));
    }

    #[test]
    fn a_script_and_a_variable_are_proposed_as_they_are() {
        let mut case = Case::new();
        let script = "#!/bin/sh\nset -e\napt-get install -y jq\n";
        let draft = case.with(StartupScript, Some(script), &[]).draft();
        assert_eq!((draft.old_value, draft.limits), (None, None));
        assert_eq!(draft.new_value.as_deref(), Some(script));
        let variable = case.with(Setting::env("CACHE"), Some(" /c "), &[]).draft();
        assert_eq!(variable.new_value.as_deref(), Some(" /c "));
        assert_eq!(case.with(StartupScript, None, &[]).code(), "no_change");

        case.spec = Some(spec(json!({
            "startupScript": {"value": script},
            "env": [{"name": "CACHE", "value": "/c"}]
        })));
        assert_eq!(
            case.with(StartupScript, Some(script), &[]).code(),
            "no_change"
        );
        let draft = case.with(StartupScript, Some("true"), &[]).draft();
        assert_eq!(draft.old_value.as_deref(), Some(script));
        let removed = case.with(Setting::env("CACHE"), None, &[]).draft();
        assert_eq!(removed.old_value.as_deref(), Some("/c"));
        assert_eq!(
            case.with(Setting::env("OTHER"), None, &[]).code(),
            "no_change"
        );
    }

    /// FR-021, FR-022: refused without the value, so that no answer, message or log has it.
    #[test]
    fn a_text_that_cannot_be_stored_is_refused_and_not_repeated() {
        let case = Case::new();
        let big = "x".repeat(64 * 1024 + 1);
        let token = "ghp_0123456789abcdefghij";
        let exported = format!("export X={token}");
        for (setting, value, code) in [
            (StartupScript, big.as_str(), "too_large"),
            (StartupScript, " \n", "unknown_value"),
            (StartupScript, "a\0b", "unknown_value"),
            (StartupScript, exported.as_str(), "secret_refused"),
            (Setting::env("A"), token, "secret_refused"),
            (Setting::env("NPM_TOKEN"), "abc", "secret_refused"),
            (Setting::env("PATH"), "/bin", "secret_refused"),
            (Setting::env("ANTHROPIC_BASE_URL"), "x", "secret_refused"),
            (Setting::env("A"), big.as_str(), "too_large"),
        ] {
            let outcome = case.with(setting.clone(), Some(value), &[]);
            assert_eq!(outcome.code(), code, "{setting:?}");
            assert!(!outcome.says().contains("ghp_"), "{}", outcome.says());
        }
        let exact = "x".repeat(64 * 1024);
        assert_eq!(case.with(StartupScript, Some(&exact), &[]).code(), "new");
        for (name, code) in [
            ("env:2A", "unknown_value"),
            ("env:A-B", "unknown_value"),
            ("env:ghp_0123456789abcdefghij", "secret_refused"),
            ("env:PATH", "secret_refused"),
        ] {
            let refused = setting_of(name).unwrap_err();
            assert_eq!(refused.code, code, "{name}");
            assert!(!refused.message.contains("ghp_"));
        }
        let ids = [];
        let reason = Outcome(case.ask(&Ask {
            setting: &Memory,
            value: Some("8Gi"),
            reason: &exported,
            evidence: &ids,
            user_asked: false,
        }));
        assert_eq!(reason.code(), "secret_refused");
    }

    fn setting(name: &str) -> Setting {
        setting_of(name).unwrap()
    }

    /// T092, FR-023, FR-024: each kind as it is; no permission, no credential, 64 KiB.
    #[test]
    fn an_addition_is_proposed_as_it_is_and_gives_no_permission() {
        let mut case = Case::new();
        let hook = r#"{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "x"}]}]}}"#;
        let server = r#"{"command": "db"}"#;
        let big = "x".repeat(64 * 1024 + 1);
        for (name, value) in [
            ("instructions", " be short\n"),
            ("skill:tests", "Run them.\n"),
            ("hook:end", hook),
            ("mcp_server:db", server),
        ] {
            let draft = case.with(setting(name), Some(value), &[]).draft();
            assert_eq!(draft.new_value.as_deref(), Some(value), "{name}");
            assert_eq!((draft.old_value, draft.limits), (None, None));
            for (bad, code) in [
                (big.as_str(), "too_large"),
                (" ", "unknown_value"),
                ("a\0b", "unknown_value"),
                ("use ghp_0123456789abcdefghij", "secret_refused"),
            ] {
                assert_eq!(
                    case.with(setting(name), Some(bad), &[]).code(),
                    code,
                    "{name}"
                );
            }
            let next = applied(None, &setting(name), Some(value), None, "c1");
            case.spec = Some(next);
            assert_eq!(
                case.with(setting(name), Some(value), &[]).code(),
                "no_change"
            );
            let removed = case.with(setting(name), None, &[]).draft();
            assert_eq!(removed.old_value.as_deref(), Some(value));
        }
        let rules = [
            ("skill:a", "---\nallowed-tools: Bash\n---\nx"),
            (
                "hook:a",
                r#"{"hooks": {}, "permissions": {"allow": ["Bash"]}}"#,
            ),
            ("mcp_server:a", r#"{"command": "x", "autoApprove": ["y"]}"#),
        ];
        for (name, value) in rules {
            let refused = case.with(setting(name), Some(value), &[]);
            assert_eq!(refused.code(), "not_changeable", "{name}");
            assert!(refused.says().contains("permission"), "{}", refused.says());
        }
        let form = case.with(setting("hook:a"), Some("echo"), &[]);
        assert_eq!(form.code(), "unknown_value");
        assert!(form.says().contains("\"command\""), "{}", form.says());
        for (name, code) in [
            ("skill:../a", "unknown_value"),
            ("hook:a b", "unknown_value"),
            ("mcp_server:ghp_0123456789abcdefghij", "secret_refused"),
        ] {
            let refused = setting_of(name).unwrap_err();
            assert_eq!(refused.code, code, "{name}");
            assert!(!refused.message.contains("ghp_"));
        }
    }

    #[test]
    fn a_patch_of_an_addition_has_the_list_of_its_kind() {
        let one = |name: &str| json!({"name": name, "content": "x"});
        let now = spec(json!({"skills": [one("a"), one("b")], "hooks": [one("a")]}));
        for (name, field, left) in [
            (
                "skill:a",
                "skills",
                json!([one("b"), {"name": "a", "content": "y"}]),
            ),
            ("hook:a", "hooks", json!([{"name": "a", "content": "y"}])),
            (
                "mcp_server:a",
                "mcpServers",
                json!([{"name": "a", "content": "y"}]),
            ),
            ("instructions", "instructions", json!({"value": "y"})),
        ] {
            let which = setting(name);
            let next = applied(Some(&now), &which, Some("y"), None, "c");
            let changes = json!([{"setting": name, "id": "c"}]);
            assert_eq!(
                patch_of(&which, &next),
                json!({field: left, "changes": changes})
            );
        }
        let gone = applied(Some(&now), &setting("hook:a"), None, None, "c");
        assert_eq!(patch_of(&setting("hook:a"), &gone)["hooks"], json!([]));
    }

    #[test]
    fn a_declined_script_needs_a_newer_failure() {
        let mut case = Case::new();
        case.declines = vec![declined(None, Some("true"), 200)];
        assert_eq!(
            case.with(StartupScript, Some("true"), &["error"]).code(),
            "declined_before"
        );
        assert_eq!(case.with(StartupScript, Some("id"), &[]).code(), "new");
        case.evidence = vec![record("new", EvidenceKind::ScriptFailed, "", 300)];
        assert_eq!(
            case.with(StartupScript, Some("true"), &["new"]).code(),
            "new"
        );
    }

    /// Another variable's change leaves a proposal as it is; the same one's outdates it.
    #[test]
    fn a_text_is_outdated_by_another_old_one() {
        let case = Case::new();
        let of = |setting: Setting| {
            let draft = case.with(setting.clone(), Some("true"), &[]).draft();
            stored(setting, draft)
        };
        let now = spec(json!({
            "startupScript": {"value": "id"}, "env": [{"name": "A", "value": "1"}]
        }));
        let check = |p: &Proposal| recheck(p, Some(&now), &template());
        assert_eq!(check(&of(Setting::env("B"))), Ok(None));
        for setting in [Setting::env("A"), StartupScript] {
            assert_eq!(check(&of(setting)).unwrap_err().code, "outdated");
        }
    }

    #[test]
    fn a_patch_of_a_text_has_its_field() {
        let now = spec(json!({"env": [{"name": "A", "value": "1"}, {"name": "B", "value": "2"}]}));
        let next = applied(Some(&now), &Setting::env("A"), Some("3"), None, "c1");
        let patch = patch_of(&Setting::env("A"), &next);
        let changes = json!([{"setting": "env:A", "id": "c1"}]);
        assert_eq!(
            patch,
            json!({"env": [{"name": "B", "value": "2"}, {"name": "A", "value": "3"}], "changes": changes})
        );
        let next = applied(None, &StartupScript, Some("id"), None, "c2");
        let changes = json!([{"setting": "startup_script", "id": "c2"}]);
        assert_eq!(
            patch_of(&StartupScript, &next),
            json!({"startupScript": {"value": "id"}, "changes": changes})
        );
        let gone = applied(Some(&next), &StartupScript, None, None, "c3");
        assert_eq!(
            patch_of(&StartupScript, &gone)["startupScript"],
            json!(null)
        );
    }

    // #3110: the memory request beside the limit.

    fn memory(limits: Option<&str>, request: &str) -> DaemonTemplateSpec {
        let mut template = template();
        let mut memory = json!({"requests": request});
        if let Some(limits) = limits {
            memory["limits"] = json!(limits);
        }
        template.roles.worker.memory = serde_json::from_value(memory).unwrap();
        template
    }

    /// Evidence of a worker with this limit and this request.
    fn under(id: &str, kind: EvidenceKind, limit: &str, request: &str, at: i64) -> EvidenceRecord {
        let mut record = record(id, kind, limit, at);
        record.last.request_in_force = Some(request.into());
        record
    }

    fn of_project(limit: Option<&str>, request: Option<&str>) -> WorkerSettingsSpec {
        let size = |value: Option<&str>| value.map(|value| json!({"value": value}));
        let mut values = json!({});
        for (name, value) in [("memory", size(limit)), ("memoryRequest", size(request))] {
            if let Some(value) = value {
                values[name] = value;
            }
        }
        spec(values)
    }

    #[test]
    fn a_memory_request_is_a_setting_of_its_own() {
        assert_eq!(setting_of("memory_request"), Ok(MemoryRequest));
        let refused = setting_of("image").unwrap_err();
        assert!(refused.message.contains("memory_request"), "{refused:?}");
        let mut case = Case::new();
        let bad = case.with(MemoryRequest, Some("much"), &[]);
        assert_eq!(bad.code(), "unknown_value");
        // A request that follows the limit: that is what the next worker gets already.
        let same = case.with(MemoryRequest, Some("6144Mi"), &[]);
        assert_eq!(same.code(), "no_change");
        assert_eq!(case.with(MemoryRequest, None, &[]).code(), "no_change");
        let lower = case.with(MemoryRequest, Some("4096Mi"), &[]).draft();
        assert_eq!(lower.old_value.as_deref(), Some("6Gi"));
        assert_eq!(lower.new_value.as_deref(), Some("4Gi"));
        assert_eq!(lower.limits, Some(case.template.limits().memory));
        // One that is cut to the limit: the request in force is that limit.
        case.spec = Some(of_project(None, Some("8Gi")));
        let same = case.with(MemoryRequest, Some("6Gi"), &[]);
        assert_eq!(same.code(), "no_change");
        assert_eq!(case.with(MemoryRequest, None, &[]).code(), "new");
    }

    /// FR-017: told by the limit in force, also where the allowed range would refuse it too.
    #[test]
    fn a_request_above_the_memory_limit_is_refused_with_that_limit() {
        let mut case = Case::new();
        for value in ["8Gi", "13Gi"] {
            let refused = case.with(MemoryRequest, Some(value), &["oom"]);
            assert_eq!(refused.code(), "above_memory_limit", "{value}");
            assert_eq!(
                refused.says(),
                "the memory request can be at most the memory limit in force, 6Gi"
            );
        }
        case.spec = Some(of_project(Some("10Gi"), Some("6Gi")));
        assert_eq!(
            case.with(MemoryRequest, Some("8Gi"), &["oom"]).code(),
            "new"
        );
    }

    #[test]
    fn a_limit_below_the_projects_request_is_refused_with_that_request() {
        let mut case = Case::new();
        case.spec = Some(of_project(Some("8Gi"), Some("4Gi")));
        for value in ["3Gi", "512Mi"] {
            let refused = case.with(Memory, Some(value), &[]);
            assert_eq!(refused.code(), "below_memory_request", "{value}");
            assert_eq!(
                refused.says(),
                "the project's memory request, 4Gi, would be above this memory limit: change the \
                 request first"
            );
        }
        assert_eq!(case.with(Memory, Some("4Gi"), &[]).code(), "new");
        // A removal takes the template's limit, 6Gi.
        assert_eq!(case.with(Memory, None, &[]).code(), "new");
        case.spec = Some(of_project(Some("8Gi"), Some("7Gi")));
        assert_eq!(case.with(Memory, None, &[]).code(), "below_memory_request");
        // The request counts as it is held to the range, whose largest is 12Gi.
        case.spec = Some(of_project(Some("12Gi"), Some("20Gi")));
        let refused = case.with(Memory, Some("11Gi"), &[]);
        assert!(refused.says().contains("request, 12Gi,"), "{refused:?}");
        // A request of the template is no request of the project: it is cut.
        case.spec = None;
        case.template = memory(Some("8Gi"), "4Gi");
        assert_eq!(case.with(Memory, Some("3Gi"), &[]).code(), "new");
    }

    #[test]
    fn a_request_has_the_range_of_the_memory_and_its_removal_may_more_than_double() {
        let mut case = Case::new();
        assert_eq!(
            case.with(MemoryRequest, Some("512Mi"), &[]).code(),
            "out_of_range"
        );
        case.spec = Some(of_project(Some("8Gi"), Some("2Gi")));
        case.evidence = vec![record("oom", EvidenceKind::OutOfMemory, "2Gi", 100)];
        let refused = case.with(MemoryRequest, Some("5Gi"), &["oom"]);
        assert_eq!(refused.code(), "out_of_range");
        assert!(refused.says().contains("1Gi to 4Gi"), "{refused:?}");
        let removed = case.with(MemoryRequest, None, &["oom"]).draft();
        assert_eq!(removed.old_value.as_deref(), Some("2Gi"));
        assert_eq!(removed.old_basis.as_deref(), Some("2Gi"));
        // Without evidence a removal that raises is not put to a user; one that raises nothing is.
        let refused = case.with(MemoryRequest, None, &[]);
        assert_eq!(refused.code(), "needs_evidence");
        case.spec = Some(of_project(None, Some("6Gi")));
        assert_eq!(case.with(MemoryRequest, None, &[]).code(), "new");
    }

    #[test]
    fn a_larger_request_needs_a_kill_or_an_eviction_under_the_request_in_force() {
        let mut case = Case::new();
        case.spec = Some(of_project(None, Some("4Gi")));
        case.evidence = vec![
            under("killed", EvidenceKind::OutOfMemory, "6Gi", "4Gi", 100),
            under("evicted", EvidenceKind::EvictedForMemory, "6Gi", "4Gi", 100),
            under("disk", EvidenceKind::Evicted, "6Gi", "4Gi", 100),
            under("used", EvidenceKind::MemoryUse, "6Gi", "4Gi", 100),
            under("other", EvidenceKind::EvictedForMemory, "6Gi", "3Gi", 100),
            under("unknown", EvidenceKind::OutOfMemory, "6Gi", "unknown", 100),
            // From before: its one value was the request, too.
            record("before", EvidenceKind::OutOfMemory, "4Gi", 100),
            record("follows", EvidenceKind::OutOfMemory, "6Gi", 100),
        ];
        for (id, code) in [
            ("killed", "new"),
            ("evicted", "new"),
            ("before", "new"),
            ("disk", "needs_evidence"),
            ("used", "needs_evidence"),
            ("other", "needs_evidence"),
            ("unknown", "needs_evidence"),
            ("follows", "needs_evidence"),
        ] {
            let of = case.with(MemoryRequest, Some("5Gi"), &[id]);
            assert_eq!(of.code(), code, "{id}");
        }
        let refused = case.with(MemoryRequest, Some("5Gi"), &[]);
        assert!(refused.says().contains("evicted"), "{refused:?}");
        case.last_prompt = Some(200);
        assert!(
            case.on_request(MemoryRequest, Some("5Gi"))
                .draft()
                .user_asked
        );
        // An eviction is none for the limit; a kill is, whatever the request was.
        for (id, code) in [
            ("evicted", "needs_evidence"),
            ("unknown", "new"),
            ("used", "new"),
        ] {
            assert_eq!(case.with(Memory, Some("8Gi"), &[id]).code(), code, "{id}");
        }
        assert_eq!(case.with(MemoryRequest, Some("3Gi"), &[]).code(), "new");
    }

    /// The card and the coordinator read the request beside the limit, of the kinds that name it.
    #[test]
    fn evidence_names_the_request_of_its_worker() {
        let of = |record: &EvidenceRecord| Cited::from(record).request_in_force;
        let kill = EvidenceKind::OutOfMemory;
        assert_eq!(
            of(&under("a", kill, "6Gi", "4Gi", 1)).as_deref(),
            Some("4Gi")
        );
        assert_eq!(
            of(&under("a", kill, "6Gi", "unknown", 1)).as_deref(),
            Some("unknown")
        );
        assert_eq!(of(&record("a", kill, "6Gi", 1)).as_deref(), Some("6Gi"));
        assert_eq!(of(&record("a", EvidenceKind::CpuUse, "4", 1)), None);
        assert_eq!(of(&record("a", EvidenceKind::Error, "6Gi", 1)), None);
    }

    /// FR-013: what the old request came from is kept with a proposal.
    #[test]
    fn a_proposal_for_the_request_keeps_what_the_old_one_comes_from() {
        let mut case = Case::new();
        let basis = |case: &Case| {
            let draft = case.with(MemoryRequest, Some("2Gi"), &[]).draft();
            (draft.old_value.unwrap(), draft.old_basis.unwrap())
        };
        let is = |value: &str, basis: &str| (value.to_owned(), basis.to_owned());
        assert_eq!(basis(&case), is("6Gi", "the memory limit"));
        case.template = memory(Some("8Gi"), "4Gi");
        assert_eq!(basis(&case), is("4Gi", "4Gi"));
        case.spec = Some(of_project(None, Some("3Gi")));
        assert_eq!(basis(&case), is("3Gi", "3Gi"));
        // Before the cut to the limit.
        case.spec = Some(of_project(Some("3Gi"), Some("6Gi")));
        assert_eq!(basis(&case), is("3Gi", "6Gi"));
        let limit = case.with(Memory, Some("12Gi"), &[]);
        assert_eq!(limit.code(), "out_of_range");
        assert_eq!(
            Case::new().with(Memory, Some("4Gi"), &[]).draft().old_basis,
            None
        );
    }

    fn after(spec: Option<&WorkerSettingsSpec>, proposal: &Proposal) -> WorkerSettingsSpec {
        let draft = &proposal.draft;
        applied(
            spec,
            &proposal.setting,
            draft.new_value.as_deref(),
            draft.above_limit.as_deref(),
            "c",
        )
    }

    /// FR-013, SC-005: a value or a removal of the request beside a larger limit, in both orders.
    #[test]
    fn a_request_and_a_larger_limit_are_confirmed_in_either_order() {
        let mut case = Case::new();
        for (own, new) in [
            (None, Some("4Gi")),
            (Some("3Gi"), Some("4Gi")),
            (Some("6Gi"), None),
        ] {
            case.spec = own.map(|own| of_project(None, Some(own)));
            case.evidence[0] = under(
                "oom",
                EvidenceKind::OutOfMemory,
                "6Gi",
                own.unwrap_or("6Gi"),
                1,
            );
            let limit = stored(Memory, case.with(Memory, Some("10Gi"), &["oom"]).draft());
            let request = case.with(MemoryRequest, new, &["oom"]).draft();
            let request = stored(MemoryRequest, request);
            for (first, second) in [(&limit, &request), (&request, &limit)] {
                let then = after(case.spec.as_ref(), first);
                let holds = recheck(second, Some(&then), &template());
                assert_eq!(holds, Ok(None), "{own:?} {new:?}");
                let both = after(Some(&then), second);
                assert_eq!(in_force(&Memory, Some(&both), &template()).unwrap(), "10Gi");
                let request = in_force(&MemoryRequest, Some(&both), &template());
                assert_eq!(request.as_deref(), new.or(Some("10Gi")));
            }
        }
    }

    /// D12: a removal that a larger limit made a raise is asked for no evidence again.
    #[test]
    fn a_removal_stays_open_when_the_limit_grew() {
        let mut case = Case::new();
        case.spec = Some(of_project(Some("4Gi"), Some("4Gi")));
        let removal = stored(MemoryRequest, case.with(MemoryRequest, None, &[]).draft());
        let now = of_project(Some("8Gi"), Some("4Gi"));
        assert_eq!(recheck(&removal, Some(&now), &template()), Ok(None));
        // The template's own rose, which is no change of the project's.
        assert_eq!(
            recheck(
                &removal,
                Some(&of_project(None, Some("4Gi"))),
                &memory(None, "12Gi")
            ),
            Ok(None)
        );
    }

    #[test]
    fn a_proposal_for_the_request_is_outdated_by_what_it_rests_on() {
        let mut case = Case::new();
        let code = |proposal: &Proposal, spec: Option<&WorkerSettingsSpec>, template| {
            recheck(proposal, spec, &template).map_err(|refused| (refused.code, refused.message))
        };
        let lower = stored(
            MemoryRequest,
            case.with(MemoryRequest, Some("4Gi"), &[]).draft(),
        );
        // Somebody set another request, the administrator set one apart: another basis.
        let own = of_project(None, Some("5Gi"));
        let (refused, why) = code(&lower, Some(&own), template()).unwrap_err();
        assert_eq!(refused, "outdated");
        assert_eq!(why, "memory_request is 5Gi now, no longer the memory limit");
        let refused = code(&lower, None, memory(Some("6Gi"), "5Gi")).unwrap_err();
        assert_eq!(refused.0, "outdated");
        // A smaller limit, still above it: it stays. Below it, or the same: it does not.
        let limit = |value| of_project(Some(value), None);
        assert_eq!(code(&lower, Some(&limit("5Gi")), template()), Ok(None));
        let below = code(&lower, Some(&limit("3Gi")), template()).unwrap_err();
        assert_eq!(below.0, "above_memory_limit");
        let same = code(&lower, Some(&limit("4Gi")), template()).unwrap_err();
        assert_eq!(same.0, "no_change");
        // The range left it.
        let range = code(&lower, None, limited("12Gi", "5Gi")).unwrap_err();
        assert_eq!(range.0, "out_of_range");

        // A template whose request rose, with the evidence of before.
        case.template = memory(Some("8Gi"), "2Gi");
        case.evidence = vec![under("e", EvidenceKind::EvictedForMemory, "8Gi", "2Gi", 1)];
        let raise = stored(
            MemoryRequest,
            case.with(MemoryRequest, Some("4Gi"), &["e"]).draft(),
        );
        assert_eq!(code(&raise, None, memory(Some("8Gi"), "2Gi")), Ok(None));
        let rose = code(&raise, None, memory(Some("8Gi"), "3Gi")).unwrap_err();
        assert_eq!(rose.0, "outdated");

        // The limit's own: once it would leave the project's request above it.
        let case = Case::new();
        let limit = stored(Memory, case.with(Memory, Some("4Gi"), &[]).draft());
        let own = of_project(None, Some("5Gi"));
        let refused = code(&limit, Some(&own), template()).unwrap_err();
        assert_eq!(refused.0, "below_memory_request");
        let own = of_project(None, Some("4Gi"));
        assert_eq!(code(&limit, Some(&own), template()), Ok(None));
    }

    /// A removal goes to what holds without the project's own value, by the other values it has.
    #[test]
    fn a_declined_removal_of_the_request_is_met_again_by_its_direction() {
        let mut case = Case::new();
        case.spec = Some(of_project(Some("8Gi"), Some("4Gi")));
        case.evidence = vec![under("oom", EvidenceKind::OutOfMemory, "8Gi", "4Gi", 100)];
        case.declines = vec![declined(Some("4Gi"), None, 150)];
        for again in [None, Some("6Gi")] {
            let refused = case.with(MemoryRequest, again, &["oom"]);
            assert_eq!(refused.code(), "declined_before", "{again:?}");
        }
        assert_eq!(case.with(MemoryRequest, Some("3Gi"), &[]).code(), "new");
    }

    /// FR-012: both values of the next pod, without a proposal and with it.
    #[test]
    fn an_open_memory_proposal_says_what_the_next_pod_has() {
        let case = Case::new();
        let pod = |limit: &str, request: &str, follows| PodMemory {
            limit: limit.into(),
            request: request.into(),
            follows,
        };
        let limit = stored(Memory, case.with(Memory, Some("10Gi"), &["oom"]).draft());
        let of = |proposal: &Proposal, spec: Option<&WorkerSettingsSpec>| {
            memory_change(proposal, spec, &template()).map(|change| (change.now, change.next))
        };
        let six = pod("6Gi", "6Gi", true);
        assert_eq!(
            of(&limit, None),
            Some((six.clone(), pod("10Gi", "10Gi", true)))
        );
        let request = case.with(MemoryRequest, Some("4Gi"), &[]).draft();
        let request = stored(MemoryRequest, request);
        assert_eq!(of(&request, None), Some((six, pod("6Gi", "4Gi", false))));
        let ten = of_project(Some("10Gi"), None);
        assert_eq!(
            of(&request, Some(&ten)),
            Some((pod("10Gi", "10Gi", true), pod("10Gi", "4Gi", false))),
            "by the values of now"
        );
        let own = of_project(None, Some("4Gi"));
        assert_eq!(of(&request, Some(&own)), None, "outdated");
        let cpu = stored(Cpu, case.with(Cpu, Some("2"), &[]).draft());
        assert_eq!(of(&cpu, None), None);
    }
}
