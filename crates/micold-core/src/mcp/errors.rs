//! Tool results and the seven failure categories (contracts/mcp-tools.md §Results, FR-013; the
//! seventh, `depth_limit`, is spec 2286 M1).
//!
//! Every tool call answers a `CallToolResult`: on success the output object as both pretty JSON
//! text and `structuredContent`; on failure a `"<category>: <message>"` text, the same pair under
//! `structuredContent.error`, and `isError: true`. A tool failure is a *result*, not a JSON-RPC
//! error: the agent reads it and can act on the category.

use serde::Serialize;
use serde_json::{json, Value};

/// Why a tool call failed. The set is closed (SC-010): every failure carries exactly one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCategory {
    /// The target does not exist, or is outside the caller's project (FR-010).
    NotFound,
    /// The arguments are malformed, or the request makes no sense for its target.
    InvalidInput,
    /// The target's current state does not allow the operation.
    Conflict,
    /// A rule forbids the operation, or the user declined it.
    RefusedByPolicy,
    /// The operation needs the user's answer and none came.
    NeedsConfirmation,
    /// The service could not carry out an allowed, valid operation.
    ServiceError,
    /// The call would create a worktree deeper than `session.max_depth`, or a new session in a
    /// worktree deeper than it (spec 2286 FR-004, FR-005).
    DepthLimit,
}

impl ErrorCategory {
    /// Every category, in contract order.
    pub const ALL: [ErrorCategory; 7] = [
        ErrorCategory::NotFound,
        ErrorCategory::InvalidInput,
        ErrorCategory::Conflict,
        ErrorCategory::RefusedByPolicy,
        ErrorCategory::NeedsConfirmation,
        ErrorCategory::ServiceError,
        ErrorCategory::DepthLimit,
    ];

    /// The category's wire name, as the agent sees it.
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCategory::NotFound => "not_found",
            ErrorCategory::InvalidInput => "invalid_input",
            ErrorCategory::Conflict => "conflict",
            ErrorCategory::RefusedByPolicy => "refused_by_policy",
            ErrorCategory::NeedsConfirmation => "needs_confirmation",
            ErrorCategory::ServiceError => "service_error",
            ErrorCategory::DepthLimit => "depth_limit",
        }
    }
}

/// How a confirmation ended, when a call failed for want of one (spec 2349 FR-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfirmOutcomeKind {
    /// Unanswered within the wait; the user can still answer the request.
    Pending,
    /// The user declined it.
    Declined,
    /// Unanswered within the retained period, or its allow was already used.
    Expired,
    /// No application window was open to ask in.
    NoWindow,
    /// The target or the calling session went away while waiting.
    TargetGone,
}

impl ConfirmOutcomeKind {
    /// The outcome's wire name, as the agent and the audit line show it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Declined => "declined",
            Self::Expired => "expired",
            Self::NoWindow => "no_window",
            Self::TargetGone => "target_gone",
        }
    }
}

/// The confirmation part of a failure: its outcome and, when a request was opened, its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ConfirmationFailure {
    pub outcome: ConfirmOutcomeKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
}

/// A failed operation: its category and a message for the agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpError {
    pub category: ErrorCategory,
    pub message: String,
    /// Set when the call failed for want of a confirmation.
    pub confirmation: Option<ConfirmationFailure>,
}

impl OpError {
    pub fn new(category: ErrorCategory, message: impl Into<String>) -> Self {
        Self {
            category,
            message: message.into(),
            confirmation: None,
        }
    }

    fn confirmation(
        category: ErrorCategory,
        message: String,
        outcome: ConfirmOutcomeKind,
        id: u64,
    ) -> Self {
        Self {
            category,
            message,
            confirmation: Some(ConfirmationFailure {
                outcome,
                id: Some(id),
            }),
        }
    }

    /// Request `id` was not answered within the wait; the user can still answer it.
    pub fn pending(id: u64) -> Self {
        Self::confirmation(
            ErrorCategory::NeedsConfirmation,
            format!(
                "no answer in an application window within 60 seconds; the user can still \
                 answer request {id} for 10 minutes: repeat this call with \"confirmation_id\": \
                 {id} to get the answer"
            ),
            ConfirmOutcomeKind::Pending,
            id,
        )
    }

    /// Request `id` expired unanswered, or its allow was already used.
    pub fn expired(id: u64) -> Self {
        Self::confirmation(
            ErrorCategory::NeedsConfirmation,
            format!(
                "request {id} expired: it was not answered in time, or its answer was already \
                 used; make the call again without confirmation_id to ask again"
            ),
            ConfirmOutcomeKind::Expired,
            id,
        )
    }

    /// The user declined request `id`.
    pub fn declined(id: u64) -> Self {
        Self::confirmation(
            ErrorCategory::RefusedByPolicy,
            format!("declined by the user (request {id})"),
            ConfirmOutcomeKind::Declined,
            id,
        )
    }

    /// No application window was open to ask in: no request was opened, so no id.
    pub fn no_window() -> Self {
        Self {
            category: ErrorCategory::NeedsConfirmation,
            message: "no application window is open to confirm it".to_string(),
            confirmation: Some(ConfirmationFailure {
                outcome: ConfirmOutcomeKind::NoWindow,
                id: None,
            }),
        }
    }

    /// The target or the calling session went away while request `id` was live.
    pub fn target_gone(id: u64) -> Self {
        Self::confirmation(
            ErrorCategory::NotFound,
            format!(
                "the target or the calling session went away while waiting for confirmation \
                 (request {id})"
            ),
            ConfirmOutcomeKind::TargetGone,
            id,
        )
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCategory::NotFound, message)
    }

    /// A role row's refusal (spec 2416): `refused_by_policy`, the row's code leading the message
    /// until the refusal-code table (M23) gives it a field of its own.
    pub fn refused_by_role(code: &str, reason: &str) -> Self {
        Self::new(ErrorCategory::RefusedByPolicy, format!("{code}: {reason}"))
    }

    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new(ErrorCategory::InvalidInput, message)
    }

    pub fn service_error(message: impl Into<String>) -> Self {
        Self::new(ErrorCategory::ServiceError, message)
    }
}

impl std::fmt::Display for OpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.category.as_str(), self.message)
    }
}

impl std::error::Error for OpError {}

/// The `CallToolResult` of a successful call whose output is `output`. An output with a string
/// `next_step` field repeats it as the last line of the text, where an agent reads it.
pub fn tool_success(output: &Value) -> Value {
    let mut text = serde_json::to_string_pretty(output).expect("a JSON value always serialises");
    if let Some(next) = output.get("next_step").and_then(Value::as_str) {
        text.push_str("\n\n");
        text.push_str(next);
    }
    json!({
        "content": [{"type": "text", "text": text}],
        "structuredContent": output,
        "isError": false,
    })
}

/// The `CallToolResult` of a failed call.
pub fn tool_failure(error: &OpError) -> Value {
    let mut detail = json!({"category": error.category.as_str(), "message": error.message});
    if let Some(confirmation) = error.confirmation {
        detail["confirmation"] =
            serde_json::to_value(confirmation).expect("a confirmation always serialises");
    }
    json!({
        "content": [{"type": "text", "text": error.to_string()}],
        "structuredContent": {"error": detail},
        "isError": true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PENDING_17: &str = "no answer in an application window within 60 seconds; the user can \
        still answer request 17 for 10 minutes: repeat this call with \"confirmation_id\": 17 to \
        get the answer";
    const EXPIRED_17: &str = "request 17 expired: it was not answered in time, or its answer was \
        already used; make the call again without confirmation_id to ask again";

    #[test]
    fn outcome_kinds_serialise_snake_case() {
        let kinds = [
            (ConfirmOutcomeKind::Pending, "pending"),
            (ConfirmOutcomeKind::Declined, "declined"),
            (ConfirmOutcomeKind::Expired, "expired"),
            (ConfirmOutcomeKind::NoWindow, "no_window"),
            (ConfirmOutcomeKind::TargetGone, "target_gone"),
        ];
        for (kind, wire) in kinds {
            assert_eq!(serde_json::to_value(kind).unwrap(), json!(wire));
        }
    }

    #[test]
    fn a_confirmation_failure_carries_its_outcome_and_id_inside_the_error() {
        let error = OpError::pending(17);
        let result = tool_failure(&error);
        assert_eq!(
            result,
            json!({
                "content": [{"type": "text", "text": format!("needs_confirmation: {PENDING_17}")}],
                "structuredContent": {"error": {
                    "category": "needs_confirmation",
                    "message": PENDING_17,
                    "confirmation": {"outcome": "pending", "id": 17},
                }},
                "isError": true,
            })
        );
    }

    #[test]
    fn a_confirmation_failure_without_an_id_has_no_id_key() {
        let mut error = OpError::new(
            ErrorCategory::NeedsConfirmation,
            "no application window is open to confirm it",
        );
        error.confirmation = Some(ConfirmationFailure {
            outcome: ConfirmOutcomeKind::NoWindow,
            id: None,
        });
        let result = tool_failure(&error);
        assert_eq!(
            result["structuredContent"]["error"]["confirmation"],
            json!({"outcome": "no_window"})
        );
    }

    #[test]
    fn an_error_without_a_confirmation_has_no_confirmation_key() {
        let result = tool_failure(&OpError::invalid_input("bad"));
        let error = result["structuredContent"]["error"].as_object().unwrap();
        assert!(!error.contains_key("confirmation"), "{error:?}");
        assert_eq!(OpError::not_found("x").confirmation, None);
    }

    #[test]
    fn pending_and_expired_carry_the_contract_messages() {
        let pending = OpError::pending(17);
        assert_eq!(pending.category, ErrorCategory::NeedsConfirmation);
        assert_eq!(pending.message, PENDING_17);
        assert_eq!(
            pending.confirmation,
            Some(ConfirmationFailure {
                outcome: ConfirmOutcomeKind::Pending,
                id: Some(17)
            })
        );
        let expired = OpError::expired(17);
        assert_eq!(expired.category, ErrorCategory::NeedsConfirmation);
        assert_eq!(expired.message, EXPIRED_17);
        assert_eq!(
            expired.confirmation,
            Some(ConfirmationFailure {
                outcome: ConfirmOutcomeKind::Expired,
                id: Some(17)
            })
        );
    }

    #[test]
    fn declined_no_window_and_target_gone_carry_the_contract_messages() {
        let declined = OpError::declined(17);
        assert_eq!(declined.category, ErrorCategory::RefusedByPolicy);
        assert_eq!(declined.message, "declined by the user (request 17)");
        assert_eq!(
            declined.confirmation,
            Some(ConfirmationFailure {
                outcome: ConfirmOutcomeKind::Declined,
                id: Some(17)
            })
        );
        let no_window = OpError::no_window();
        assert_eq!(no_window.category, ErrorCategory::NeedsConfirmation);
        assert_eq!(
            no_window.message,
            "no application window is open to confirm it"
        );
        assert_eq!(
            no_window.confirmation,
            Some(ConfirmationFailure {
                outcome: ConfirmOutcomeKind::NoWindow,
                id: None
            })
        );
        let gone = OpError::target_gone(17);
        assert_eq!(gone.category, ErrorCategory::NotFound);
        assert_eq!(
            gone.message,
            "the target or the calling session went away while waiting for confirmation \
             (request 17)"
        );
        assert_eq!(
            gone.confirmation,
            Some(ConfirmationFailure {
                outcome: ConfirmOutcomeKind::TargetGone,
                id: Some(17)
            })
        );
    }

    #[test]
    fn the_five_outcome_messages_are_pairwise_distinct() {
        let messages = [
            OpError::pending(17).message,
            OpError::declined(17).message,
            OpError::expired(17).message,
            OpError::no_window().message,
            OpError::target_gone(17).message,
        ];
        for (i, a) in messages.iter().enumerate() {
            for b in &messages[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }
}
