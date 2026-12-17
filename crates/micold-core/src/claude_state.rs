//! A daemon's Claude Code sign-in state, as it goes on the wire (#1952, FR-005, FR-006).
//!
//! The report carries the state, the method and, when the state is unknown, the reason, plus
//! the time of the check. It never carries an account identifier, an email, an organisation or a
//! credential: the daemon reads none of them (FR-006, FR-010).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Whether Claude Code is signed in on a daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeSignIn {
    /// Claude Code reports it is signed in (or a provider route is selected).
    SignedIn,
    /// Claude Code reports it is not signed in.
    SignedOut,
    /// The state could not be determined; see [`ClaudeStateReport::reason`].
    Unknown,
}

/// How Claude Code is signed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeMethod {
    /// The user's own sign-in (`claude.ai`).
    OwnSignIn,
    /// An API key.
    ApiKey,
    /// Amazon Bedrock.
    Bedrock,
    /// Google Vertex AI.
    Vertex,
    /// Microsoft Foundry.
    Foundry,
}

/// Why a state is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum ClaudeUnknownReason {
    /// The `claude` binary is not on the daemon's host.
    #[serde(rename = "not installed")]
    NotInstalled,
    /// The check did not finish in time.
    #[serde(rename = "timed out")]
    TimedOut,
    /// The check ran but its output was not the expected shape.
    #[serde(rename = "unrecognised output")]
    UnrecognisedOutput,
    /// No check has run yet, or the daemon predates the report.
    #[serde(rename = "not checked")]
    NotChecked,
    /// A provider route is selected; its credential cannot be verified from here.
    #[serde(rename = "provider route not verifiable")]
    ProviderRouteNotVerifiable,
}

/// The Claude state of one daemon (contracts/claude-state.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ClaudeStateReport {
    /// Signed in, signed out or unknown.
    pub state: ClaudeSignIn,
    /// The method, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<ClaudeMethod>,
    /// Why the state is unknown; absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<ClaudeUnknownReason>,
    /// Unix seconds of the check; 0 when none ran.
    pub checked_at: u64,
}

impl ClaudeStateReport {
    /// What an orchestrator shows for a daemon that never reported (an older daemon): unknown,
    /// never signed in.
    #[must_use]
    pub fn not_reported() -> Self {
        Self {
            state: ClaudeSignIn::Unknown,
            method: None,
            reason: Some(ClaudeUnknownReason::NotChecked),
            checked_at: 0,
        }
    }
}
