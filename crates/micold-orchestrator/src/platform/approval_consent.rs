//! What a user's request hands to a change of the approval (#3247).

use micold_core::platform::client_api::messages::ApprovalConfirmation;

/// What a user brings to a change that can let merges go without approval (#3247).
#[derive(Debug, Clone, Default)]
pub struct ApprovalConsent {
    /// Whether the user may approve.
    pub owner: bool,
    /// What the user confirmed.
    pub confirm: Option<ApprovalConfirmation>,
}
