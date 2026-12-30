//! Auto-compact of a worker session (#2891) and of a coordinator session (#3229): whether the CLI
//! compacts its own context when it fills, and at which threshold.
//!
//! Pure: a setting, how settings combine, and the launch environment each CLI gets for one. The
//! default is the CLI's own behaviour, so it adds nothing to a launch.

use serde::Deserialize;

use crate::platform::daemon_config::CoordinatorAutoCompactConfig;
use crate::sessions::session::AiCli;

/// The highest threshold, in percent of the context window, a setting may name.
pub const MAX_THRESHOLD_PCT: u8 = 95;

/// The smallest window, in tokens, a setting may name: Claude Code takes a smaller one for this.
pub const MIN_WINDOW_TOKENS: u64 = 100_000;

/// The window of a coordinator session when nothing is configured. Claude Code compacts about 33K
/// tokens before the window is full, so near 147K.
pub const COORDINATOR_WINDOW_TOKENS: u64 = 180_000;

/// When a CLI compacts by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Threshold {
    /// At this percent of the model's window, `1..=95`.
    Pct(u8),
    /// As if the window had this many tokens, at least [`MIN_WINDOW_TOKENS`].
    Tokens(u64),
}

/// What a session is told about auto-compact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AutoCompact {
    /// The CLI's own behaviour (Claude Code: on, at its own threshold). Adds nothing to a launch.
    #[default]
    Default,
    /// Never compact by itself.
    Off,
    /// Compact by itself, at `threshold` when one is named.
    On { threshold: Option<Threshold> },
}

/// Why a setting is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutoCompactError {
    /// The mode is none of `default`, `on`, `off`.
    Mode(String),
    /// The threshold is outside `1..=95`.
    Threshold(i64),
    /// A threshold with a mode that has no use for it.
    ThresholdWithoutOn,
}

impl std::fmt::Display for AutoCompactError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Mode(m) => write!(f, "auto-compact mode must be `default`, `on` or `off`, not `{m}`"),
            Self::Threshold(n) => write!(
                f,
                "the auto-compact threshold must be a whole number from 1 to {MAX_THRESHOLD_PCT} percent, not {n}"
            ),
            Self::ThresholdWithoutOn => f.write_str("a threshold applies to `on` only"),
        }
    }
}

impl std::error::Error for AutoCompactError {}

impl AutoCompact {
    /// The setting from its two written parts: `mode` (`default`, `on`, `off`; absent is
    /// `default`) and `threshold_pct`.
    pub fn parse(mode: Option<&str>, threshold_pct: Option<i64>) -> Result<Self, AutoCompactError> {
        let threshold = match threshold_pct {
            None => None,
            Some(n) => Some(
                u8::try_from(n)
                    .ok()
                    .filter(|p| (1..=MAX_THRESHOLD_PCT).contains(p))
                    .ok_or(AutoCompactError::Threshold(n))?,
            ),
        };
        match (mode.map(str::trim).unwrap_or("default"), threshold) {
            ("default", None) => Ok(Self::Default),
            ("off", None) => Ok(Self::Off),
            ("on", pct) => Ok(Self::On {
                threshold: pct.map(Threshold::Pct),
            }),
            ("default" | "off", Some(_)) => Err(AutoCompactError::ThresholdWithoutOn),
            (other, _) => Err(AutoCompactError::Mode(other.to_owned())),
        }
    }

    /// The setting a launch uses: the one `named` for it, else the `fallback` (the project or
    /// daemon default). An explicit `Default` is a choice too: it stays the CLI's own.
    pub fn resolve(named: Option<Self>, fallback: Self) -> Self {
        named.unwrap_or(fallback)
    }

    /// The environment variables `cli` gets for this setting. Only Claude Code has a control:
    /// `DISABLE_AUTO_COMPACT` and `CLAUDE_AUTOCOMPACT_PCT_OVERRIDE` (verified in 2.1.337), and
    /// `CLAUDE_CODE_AUTO_COMPACT_WINDOW` (in 2.1.358).
    /// `DISABLE_COMPACT` is never used: it also turns off a manual `/compact`.
    pub fn env(self, cli: AiCli) -> Vec<(String, String)> {
        let pair = |k: &str, v: String| vec![(k.to_owned(), v)];
        match (cli, self) {
            (AiCli::ClaudeCode, Self::Off) => pair("DISABLE_AUTO_COMPACT", "1".into()),
            (
                AiCli::ClaudeCode,
                Self::On {
                    threshold: Some(Threshold::Pct(p)),
                },
            ) => pair("CLAUDE_AUTOCOMPACT_PCT_OVERRIDE", p.to_string()),
            (
                AiCli::ClaudeCode,
                Self::On {
                    threshold: Some(Threshold::Tokens(n)),
                },
            ) => pair("CLAUDE_CODE_AUTO_COMPACT_WINDOW", n.to_string()),
            _ => Vec::new(),
        }
    }

    /// Add this setting's variables for `cli` to a launch `env`. A variable the launch already
    /// sets stays: what a user wrote in `[[ai.cli]].env` or `[session.env]` is more specific.
    pub fn apply(self, cli: AiCli, env: &mut Vec<(String, String)>) {
        for (key, value) in self.env(cli) {
            if !env.iter().any(|(k, _)| *k == key) {
                env.push((key, value));
            }
        }
    }

    /// Whether `cli` has a control for a setting that is not [`Self::Default`].
    pub fn supported_by(cli: AiCli) -> bool {
        matches!(cli, AiCli::ClaudeCode)
    }
}

/// `[session.worker_auto_compact]` of `daemon.toml`: the default for worker sessions.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutoCompactConfig {
    /// `default`, `on` or `off`.
    #[serde(default)]
    pub mode: Option<String>,
    /// Percent of the context window, with `on`.
    #[serde(default)]
    pub threshold_pct: Option<i64>,
}

impl AutoCompactConfig {
    /// The setting this table says, or why it is refused.
    pub fn setting(&self) -> Result<AutoCompact, AutoCompactError> {
        AutoCompact::parse(self.mode.as_deref(), self.threshold_pct)
    }
}

impl CoordinatorAutoCompactConfig {
    /// The setting this table says.
    pub fn setting(&self) -> Result<AutoCompact, AutoCompactError> {
        Ok(AutoCompact::On {
            threshold: Some(Threshold::Tokens(COORDINATOR_WINDOW_TOKENS)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(s: AutoCompact, cli: AiCli) -> Vec<(String, String)> {
        s.env(cli)
    }

    #[test]
    fn absent_and_default_add_nothing() {
        assert_eq!(AutoCompact::parse(None, None), Ok(AutoCompact::Default));
        assert!(env(AutoCompact::Default, AiCli::ClaudeCode).is_empty());
    }

    #[test]
    fn claude_off_disables_and_on_with_threshold_overrides() {
        assert_eq!(
            env(AutoCompact::Off, AiCli::ClaudeCode),
            [("DISABLE_AUTO_COMPACT".to_owned(), "1".to_owned())]
        );
        let on = AutoCompact::parse(Some("on"), Some(70)).unwrap();
        assert_eq!(
            env(on, AiCli::ClaudeCode),
            [(
                "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE".to_owned(),
                "70".to_owned()
            )]
        );
        assert!(env(AutoCompact::On { threshold: None }, AiCli::ClaudeCode).is_empty());
    }

    /// #3229 FR-003, FR-011, FR-012.
    #[test]
    fn a_threshold_in_tokens_is_the_window_of_claude_and_nothing_elsewhere() {
        let on = AutoCompact::On {
            threshold: Some(Threshold::Tokens(180_000)),
        };
        assert_eq!(
            env(on, AiCli::ClaudeCode),
            [(
                "CLAUDE_CODE_AUTO_COMPACT_WINDOW".to_owned(),
                "180000".to_owned()
            )]
        );
        for cli in [AiCli::Copilot, AiCli::Pi, AiCli::Codex, AiCli::OpenCode] {
            assert!(env(on, cli).is_empty(), "{cli:?}");
        }
    }

    /// #3229 FR-004, FR-005: what `[session.coordinator_auto_compact]` says without a threshold.
    #[test]
    fn a_coordinator_table_without_a_threshold_is_on_at_the_default_window() {
        let default = AutoCompact::On {
            threshold: Some(Threshold::Tokens(180_000)),
        };
        assert_eq!(
            CoordinatorAutoCompactConfig::default().setting(),
            Ok(default),
            "no table"
        );
        for written in ["", "mode = \"on\"\n"] {
            let table: CoordinatorAutoCompactConfig = toml::from_str(written).unwrap();
            assert_eq!(table.setting(), Ok(default), "{written:?}");
        }
    }

    #[test]
    fn other_providers_get_nothing_and_say_so() {
        for cli in [AiCli::Copilot, AiCli::Pi, AiCli::Codex, AiCli::OpenCode] {
            assert!(env(AutoCompact::Off, cli).is_empty(), "{cli:?}");
            assert!(!AutoCompact::supported_by(cli));
        }
        assert!(AutoCompact::supported_by(AiCli::ClaudeCode));
    }

    #[test]
    fn a_bad_setting_is_refused() {
        assert_eq!(
            AutoCompact::parse(Some("on"), Some(0)),
            Err(AutoCompactError::Threshold(0))
        );
        assert_eq!(
            AutoCompact::parse(Some("on"), Some(96)),
            Err(AutoCompactError::Threshold(96))
        );
        assert_eq!(
            AutoCompact::parse(Some("off"), Some(50)),
            Err(AutoCompactError::ThresholdWithoutOn)
        );
        assert!(matches!(
            AutoCompact::parse(Some("sometimes"), None),
            Err(AutoCompactError::Mode(_))
        ));
    }

    #[test]
    fn apply_keeps_a_variable_the_launch_already_sets() {
        let mut env = vec![("DISABLE_AUTO_COMPACT".to_owned(), "0".to_owned())];
        AutoCompact::Off.apply(AiCli::ClaudeCode, &mut env);
        assert_eq!(env, [("DISABLE_AUTO_COMPACT".to_owned(), "0".to_owned())]);
        let mut env = Vec::new();
        AutoCompact::Off.apply(AiCli::ClaudeCode, &mut env);
        assert_eq!(env.len(), 1);
    }

    #[test]
    fn a_named_setting_wins_over_the_fallback_even_when_it_is_default() {
        assert_eq!(
            AutoCompact::resolve(Some(AutoCompact::Default), AutoCompact::Off),
            AutoCompact::Default
        );
        assert_eq!(
            AutoCompact::resolve(None, AutoCompact::Off),
            AutoCompact::Off
        );
    }
}
