//! The tool server's policy table (feature 034, data-model TM4/TM7; FR-014, FR-015, FR-016). A
//! session in the project root (Default) may use every worktree operation (#2327, constitution
//! 3.1.0): its create, rename and delete go through the same rows as a worktree session's.
//!
//! [`decide`] is evaluated after the call's input is validated and its target resolved, and before
//! anything changes (contracts/mcp-tools.md *Order of checks*). It is pure, so every rule is pinned
//! by a table test rather than by a daemon round trip. A row this table does not have means
//! "proceed".

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::errors::{ErrorCategory, OpError};
use super::tools::{Operation, SessionRef, WorktreeRef};
use crate::session::{AiCli, SessionId, SessionLocation};

/// The session a call comes from, resolved per request from its credential and the catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    pub session: SessionId,
    /// The project that holds the caller; every target is resolved inside it (FR-010).
    pub project: PathBuf,
    /// Where the caller runs: `Default` (the project root) or a worktree.
    pub location: SessionLocation,
    pub provider: AiCli,
}

/// What the service knows about a call's target when policy is decided. Empty until a row needs a
/// fact.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TargetFacts {}

/// The user's option for reading and typing into sibling sessions (FR-016), "Let agents read and
/// type into other sessions". `Auto` is the default (decision D6). Stored in the settings file and
/// carried on the wire; the tool server reads it on every request.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrossSessionAccess {
    /// Both operations work without confirmation.
    #[default]
    Auto,
    /// Reading works without confirmation; each send waits for the user's.
    ConfirmEachSend,
    /// Both operations are refused by policy.
    Off,
}

impl CrossSessionAccess {
    /// Every value, in the order Settings offers them.
    pub const ALL: [CrossSessionAccess; 3] = [
        CrossSessionAccess::Auto,
        CrossSessionAccess::ConfirmEachSend,
        CrossSessionAccess::Off,
    ];

    /// The value's name in the Settings select.
    pub fn display_name(self) -> &'static str {
        match self {
            CrossSessionAccess::Auto => "Auto",
            CrossSessionAccess::ConfirmEachSend => "Confirm each send",
            CrossSessionAccess::Off => "Off",
        }
    }
}

impl std::fmt::Display for CrossSessionAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.display_name())
    }
}

/// What policy says about one call. A refusal is always decided before a confirmation, so the user
/// is never asked about a request that would be refused anyway (FR-014).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyDecision {
    Proceed,
    Confirm(ConfirmedOp),
    Refuse(OpError),
}

/// A destructive operation that waits for the user's confirmation (FR-014, data-model TM5). Names
/// the operation and the options the user is asked to allow; the target travels beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmedOp {
    DeleteWorktree {
        stop_sessions: bool,
        delete_branch: bool,
    },
    DeleteSession,
    StopSession,
    InterruptSession,
    /// Type into another session while the FR-016 option is "Confirm each send". The prompt names
    /// the target only, never the text.
    SendInput,
}

/// The refusal both cross-session tools get while the FR-016 option is Off.
const CROSS_SESSION_OFF: &str = "reading and typing into other sessions is turned off in Settings \
    (\"Let agents read and type into other sessions\")";

/// The refusal of an agent's `allow_additional_session: true` (spec 2415, FR-001).
const BOUND_TO_ONE_SESSION: &str = "a worktree is bound to one session and an agent may not add \
    another beside it (allow_additional_session is for a person to ask in the app); resume the \
    existing session with start_session, or create a worktree of its own";

/// Whether `operation` ends the caller's own session: a delete of the worktree it runs in, or a
/// stop or delete of itself, by an omitted id or its own (#1602). The prompt says so, and the
/// daemon replies first and acts after.
pub fn is_self_targeted(caller: &Caller, operation: &Operation) -> bool {
    match operation {
        Operation::DeleteWorktree {
            worktree: WorktreeRef::Named(name),
            ..
        } => matches!(&caller.location, SessionLocation::Worktree(mine) if mine == name),
        Operation::StopSession { session } | Operation::DeleteSession { session } => {
            session.as_ref().is_none_or(|s| s.0 == caller.session.0)
        }
        _ => false,
    }
}

/// Decide `operation` for `caller`. The refusals come first: the caller's own session (FR-015),
/// then the cross-session
/// option at Off (FR-016); only then does an operation wait for the user (FR-014). `access` is the
/// FR-016 option as it is for this request.
pub fn decide(
    caller: &Caller,
    operation: &Operation,
    _facts: &TargetFacts,
    access: CrossSessionAccess,
) -> PolicyDecision {
    let refused = |message: &str| {
        PolicyDecision::Refuse(OpError::new(ErrorCategory::RefusedByPolicy, message))
    };
    let is_me = |session: &SessionRef| session.0 == caller.session.0;
    match operation {
        // The binding (spec 2415, FR-001): a worktree has one session, and no agent lifts that,
        // whether or not the worktree has one yet. Decided here, on every call, before anything
        // is read or created; only a person's own request (the wire) carries the soft limit.
        Operation::CreateSession { additional, .. }
        | Operation::StartSession { additional, .. }
            if additional.is_yes() =>
        {
            refused(BOUND_TO_ONE_SESSION)
        }
        Operation::InterruptSession { session } if is_me(session) => {
            PolicyDecision::Refuse(OpError::invalid_input(
                "a session may not interrupt itself: the interrupt would abort the turn waiting \
                 for this result",
            ))
        }
        // The caller's own session is invalid input under every value of the option, Off
        // included: validation comes before policy (contracts/mcp-tools.md *Order of checks*).
        Operation::ReadSessionOutput { session, .. } if is_me(session) => {
            PolicyDecision::Refuse(OpError::invalid_input(
                "a session may not read its own output through this tool; it already has it",
            ))
        }
        Operation::SendSessionInput { session, .. } if is_me(session) => {
            PolicyDecision::Refuse(OpError::invalid_input(
                "a session may not type into itself: the text would arrive as its own next input",
            ))
        }
        // `send_parent_input` is a send to the session the daemon picks (spec 1945, D4); the
        // daemon decides that send again as `SendSessionInput`, with its target.
        Operation::ReadSessionOutput { .. }
        | Operation::SendSessionInput { .. }
        | Operation::SendParentInput { .. }
            if access == CrossSessionAccess::Off =>
        {
            refused(CROSS_SESSION_OFF)
        }
        Operation::SendSessionInput { .. } | Operation::SendParentInput { .. }
            if access == CrossSessionAccess::ConfirmEachSend =>
        {
            PolicyDecision::Confirm(ConfirmedOp::SendInput)
        }
        Operation::DeleteWorktree {
            stop_sessions,
            delete_branch,
            ..
        } => PolicyDecision::Confirm(ConfirmedOp::DeleteWorktree {
            stop_sessions: *stop_sessions,
            delete_branch: *delete_branch,
        }),
        Operation::StopSession { .. } => PolicyDecision::Confirm(ConfirmedOp::StopSession),
        Operation::InterruptSession { .. } => {
            PolicyDecision::Confirm(ConfirmedOp::InterruptSession)
        }
        Operation::DeleteSession { .. } => PolicyDecision::Confirm(ConfirmedOp::DeleteSession),
        // A report changes only a comment's status and reply, never a worktree: no confirmation,
        // and a Default session may report on the Default entry (feature 946, D4, D5).
        Operation::ReportReviewComment { .. } => PolicyDecision::Proceed,
        _ => PolicyDecision::Proceed,
    }
}
