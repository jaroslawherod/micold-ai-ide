//! What a coordinator and a user read of the tuning of workers (#2996): the types of it that the
//! client API carries. The rules over them are in `coordination` and `fleet`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::platform::text_enum::text_enum;

/// The smallest and the largest size a project may give its workers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SizeRange {
    /// The smallest, a Kubernetes quantity.
    #[schemars(length(min = 1))]
    pub min: String,
    /// The largest, a Kubernetes quantity.
    #[schemars(length(min = 1))]
    pub max: String,
}

impl SizeRange {
    pub(crate) fn new(min: &str, max: &str) -> Self {
        Self {
            min: min.into(),
            max: max.into(),
        }
    }

    /// Both sizes as `read` reads them; `None` when one is not a quantity.
    pub(crate) fn range(&self, read: impl Fn(&str) -> Option<u64>) -> Option<(u64, u64)> {
        Some((read(&self.min)?, read(&self.max)?))
    }
}

/// What a record is evidence of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    /// A process of the worker, or all of it, was killed for want of memory.
    OutOfMemory,
    /// It ended with an error.
    Error,
    /// The cluster evicted it.
    Evicted,
    /// The cluster evicted it because its node ran low on memory (#3110).
    EvictedForMemory,
    /// The cluster has no room for it.
    NoRoom,
    /// The project's start-up script failed.
    ScriptFailed,
    /// It could not start for another reason.
    CouldNotStart,
    /// It failed and nothing says why.
    Unknown,
    /// Its memory was above 90% of the limit.
    MemoryUse,
    /// Its processor use was above 90% of the limit over [`CPU_HIGH_SECS`] or longer.
    CpuUse,
}

text_enum!(EvidenceKind {
    OutOfMemory => "out_of_memory",
    Error => "error",
    Evicted => "evicted",
    EvictedForMemory => "evicted_for_memory",
    NoRoom => "no_room",
    ScriptFailed => "script_failed",
    CouldNotStart => "could_not_start",
    Unknown => "unknown",
    MemoryUse => "memory_use",
    CpuUse => "cpu_use",
});

impl EvidenceKind {
    /// Whether it is a failure (FR-002), not a use of a limit.
    #[must_use]
    pub fn is_failure(self) -> bool {
        !matches!(self, Self::MemoryUse | Self::CpuUse)
    }

    /// The kind as messages and diagnostics give the reason of a failure: of an eviction its words
    /// say what it was for.
    #[must_use]
    pub fn reason(self) -> &'static str {
        match self {
            Self::EvictedForMemory => Self::Evicted.as_str(),
            other => other.as_str(),
        }
    }

    /// Whether its record names the memory request that the worker had, too (#3110).
    #[must_use]
    pub fn names_request(self) -> bool {
        matches!(
            self,
            Self::OutOfMemory | Self::Evicted | Self::EvictedForMemory | Self::MemoryUse
        )
    }

    /// What happened to the worker, in plain words after "it" or "its workspace".
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::OutOfMemory => "ran out of memory",
            Self::Error => "ended with an error",
            Self::Evicted => "was evicted by the cluster",
            Self::EvictedForMemory => "was evicted by the cluster for want of memory",
            Self::NoRoom => "finds no room in the cluster",
            Self::ScriptFailed => "had a start-up script that failed",
            Self::CouldNotStart => "could not start",
            Self::Unknown => "failed for an unknown reason",
            Self::MemoryUse => "used nearly all its memory",
            Self::CpuUse => "used nearly all its processor time",
        }
    }
}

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
    /// The memory request that it had, of a kind that names memory; `unknown` when nobody could tell
    /// (#3110).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_in_force: Option<String>,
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

/// The two memory values of a worker's pod (#3110).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PodMemory {
    /// The most that the worker may use, a Kubernetes quantity.
    pub limit: String,
    /// What its node reserves for it, a Kubernetes quantity.
    pub request: String,
    /// Nobody set a request apart from the limit, so it follows that.
    pub follows: bool,
}

/// What a proposal changes in the memory of the next pods, by what the cluster has now (#3110).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PodMemoryChange {
    /// What a pod made now gets.
    pub now: PodMemory,
    /// What one gets once the proposal is confirmed.
    pub next: PodMemory,
}

/// Where the value in force comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// The administrator's template.
    Template,
    /// The CLI's own.
    Default,
    /// Named when the worker was started: by the call, or as the workers' default of its
    /// coordinator (#2811) or of Settings (#2992).
    ChosenAtStart,
    /// Confirmed by a user for the project.
    Project,
    /// The memory limit in force, which a memory request follows that nobody set apart.
    MemoryLimit,
    /// Written, changed or removed in the cluster, past the runtime.
    Cluster,
}

/// How the project's value stands to what is allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    /// Outside the limits: the nearest one is used.
    CutToLimit,
    /// Above the largest limit, as the user confirmed it.
    AboveLimit,
    /// A memory request above the memory limit, which is used instead.
    CutToMemoryLimit,
    /// Not used, because of something that is said beside it.
    NotInEffect,
}

/// How a start-up script ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScriptResult {
    /// It ended well.
    Ok,
    /// It ended with an error, or did not run.
    Failed,
    /// It did not end in its time.
    TimedOut,
}

/// How the start-up script of a project's workers ran last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScriptRun {
    /// How it ended.
    pub result: ScriptResult,
    /// Its exit code, when it had one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// How long it ran.
    pub duration_ms: u64,
    /// The end of its output, without secrets.
    pub tail: String,
}

/// One setting as a coordinator reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SettingView {
    /// Which.
    pub setting: String,
    /// The value in force.
    pub value: String,
    /// Where it comes from; `None` when that could not be read or is not known any more.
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
    pub because: Option<String>,
    /// The range the administrator allows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed: Option<SizeRange>,
    /// How the script that is the value ran last, of the newest worker that has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub script: Option<ScriptRun>,
}
