//! What a worker's daemon tells of the settings of its project (#2996, FR-021, FR-022): how the
//! start-up script went, and which confirmed value its session does not have. Pure.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::sessions::secret_mask::SecretMask;

/// The most bytes of a script's output that are kept: its end.
pub const TAIL_BYTES: usize = 4096;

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

/// The last run of the start-up script.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ScriptReport {
    /// The SHA-256 of the script's text, in hexadecimal.
    pub hash: String,
    pub result: ScriptResult,
    /// Absent when a signal or the time limit ended it, or when it did not start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
    /// The end of its output, masked, at most [`TAIL_BYTES`].
    #[serde(default)]
    pub tail: String,
}

impl ScriptReport {
    /// How it ended, after "it" or "the script".
    #[must_use]
    pub fn words(&self) -> String {
        match (self.result, self.exit_code) {
            (ScriptResult::Ok, _) => "ended well".to_owned(),
            (ScriptResult::TimedOut, _) => "did not end in its time".to_owned(),
            (ScriptResult::Failed, Some(code)) => format!("failed (exit code {code})"),
            (ScriptResult::Failed, None) => "failed".to_owned(),
        }
    }
}

/// A confirmed setting that the session does not have.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NotInEffect {
    /// The setting's name, such as `env:CARGO_HOME`.
    pub setting: String,
    pub because: NotInEffectCause,
}

/// Why a session does not have a confirmed setting. The daemon does not know its repository's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotInEffectCause {
    /// The repository of the harness sets it itself.
    Repository,
    /// A cause of a later release.
    #[serde(other)]
    Unknown,
}

/// All of it, and which values it is about.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorkerReport {
    /// The hash of the project's values that the pod was made with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_source: Option<String>,
    /// Absent before the script has ended, and without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<ScriptReport>,
    /// Absent before a session started: nobody has looked yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_in_effect: Option<Vec<NotInEffect>>,
}

impl NotInEffectCause {
    /// It in plain words, for the `project` with this identity.
    #[must_use]
    pub fn words(self, project: &str) -> String {
        match self {
            Self::Repository => {
                let repository = project.strip_prefix("remote:").unwrap_or(project);
                format!("set by the repository {repository}")
            }
            Self::Unknown => "the worker does not use it".to_owned(),
        }
    }
}

impl WorkerReport {
    /// It with the secrets of `mask` gone: the daemon knows only what a credential looks like
    /// (SC-007).
    #[must_use]
    pub fn masked(&self, mask: &SecretMask) -> Self {
        let mut masked = mask.apply_to(self.clone());
        if let Some(script) = &mut masked.script {
            script.tail = tail_of(&script.tail).to_owned();
        }
        masked
    }
}

/// The last [`TAIL_BYTES`] of `text`, from the begin of a character on.
#[must_use]
pub fn tail_of(text: &str) -> &str {
    let mut at = text.len().saturating_sub(TAIL_BYTES);
    while !text.is_char_boundary(at) {
        at += 1;
    }
    &text[at..]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_tail_is_the_end_of_the_output_and_no_half_character() {
        assert_eq!(tail_of("short"), "short");
        let long = format!("x{}", "é".repeat(TAIL_BYTES));
        let tail = tail_of(&long);
        assert!(tail.len() <= TAIL_BYTES && tail.starts_with('é'));
        let odd = format!("{}y", "é".repeat(TAIL_BYTES));
        assert_eq!(tail_of(&odd).len(), TAIL_BYTES - 1);
    }

    #[test]
    fn a_report_is_optional_on_the_wire_in_each_part() {
        let of = |value| serde_json::from_value::<WorkerReport>(value).unwrap();
        assert_eq!(of(json!({})), WorkerReport::default());
        assert_eq!(
            serde_json::to_value(WorkerReport::default()).unwrap(),
            json!({})
        );
        let failed = json!({"settings_source": "s", "script": {"hash": "h", "result": "timed_out",
            "duration_ms": 5, "tail": ""},
            "not_in_effect": [{"setting": "env:A", "because": "repository"}]});
        assert_eq!(serde_json::to_value(of(failed.clone())).unwrap(), failed);
        let later = json!({"not_in_effect": [{"setting": "skill:a", "because": "newer"}]});
        let because = of(later).not_in_effect.unwrap()[0].because;
        assert_eq!(because, NotInEffectCause::Unknown);
    }
}
