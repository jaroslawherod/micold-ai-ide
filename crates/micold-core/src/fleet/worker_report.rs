//! What a worker's daemon tells of the settings of its project (#2996, FR-021, FR-022): how the
//! start-up script went, and which confirmed value its session does not have. Pure.

use serde::{Deserialize, Serialize};

use crate::platform::client_api::worker_tuning::ScriptRun;
use crate::sessions::secret_mask::SecretMask;

pub use crate::platform::client_api::worker_tuning::ScriptResult;

/// The most bytes of a script's output that are kept: its end.
pub const TAIL_BYTES: usize = 4096;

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

impl From<&ScriptReport> for ScriptRun {
    fn from(report: &ScriptReport) -> Self {
        Self {
            result: report.result,
            exit_code: report.exit_code,
            duration_ms: report.duration_ms,
            tail: report.tail.clone(),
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
    /// The worker's CLI is one that cannot take it.
    Cli,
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
            Self::Cli => "the worker's CLI cannot take it".to_owned(),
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

/// The last [`TAIL_BYTES`] of `text`, without the word that the cut falls in: a part of a secret is
/// not known as one any more, so nobody after this could mask it.
#[must_use]
pub fn tail_of(text: &str) -> &str {
    let mut at = text.len().saturating_sub(TAIL_BYTES);
    while !text.is_char_boundary(at) {
        at += 1;
    }
    let (gone, kept) = text.split_at(at);
    if gone.is_empty() || gone.ends_with(char::is_whitespace) {
        return kept;
    }
    let word_ends = kept.find(char::is_whitespace);
    word_ends.map_or("", |end| kept[end..].trim_start())
}

/// The first [`TAIL_BYTES`] of `text`, cut as in [`tail_of`].
#[must_use]
pub fn head_of(text: &str) -> &str {
    let mut at = text.len().min(TAIL_BYTES);
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let (kept, gone) = text.split_at(at);
    if gone.is_empty() || gone.starts_with(char::is_whitespace) {
        return kept;
    }
    let word_begins = kept.rfind(char::is_whitespace);
    word_begins.map_or("", |end| kept[..end].trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_tail_is_the_end_of_the_output_and_no_half_character() {
        assert_eq!(tail_of("short"), "short");
        let long = format!("x{}", " é".repeat(TAIL_BYTES));
        let tail = tail_of(&long);
        assert!(tail.len() > TAIL_BYTES - 4 && tail.len() <= TAIL_BYTES && tail.starts_with('é'));
    }

    /// SC-007: a part of a secret has no shape and is in no mask, so neither cut leaves one.
    #[test]
    fn no_cut_leaves_a_part_of_a_word() {
        let word = "é".repeat(TAIL_BYTES);
        assert_eq!((tail_of(&word), head_of(&word)), ("", ""));
        assert_eq!(head_of("short"), "short");
        // How many characters after the space beside `fill` are inside the cut.
        for within in 0..10 {
            let fill = "x".repeat(TAIL_BYTES - 1 - within);
            let whole = within >= "secret1".len();
            for kept in [
                tail_of(&format!("a secret1 {fill}")),
                head_of(&format!("{fill} secret1 a")),
            ] {
                assert_eq!(kept.contains("secret1"), whole, "{within}");
                assert_eq!(kept.contains('s'), whole, "{within}");
                assert_eq!(kept.contains('1'), whole, "{within}");
            }
        }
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
