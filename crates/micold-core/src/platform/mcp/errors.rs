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

/// One row of the refusal-code table (spec 2448, M23 of #2286): the stable `code` a failure
/// carries, its category, why it happens, and what the agent should do `next`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refusal {
    pub code: &'static str,
    pub category: ErrorCategory,
    pub reason: &'static str,
    pub next: &'static str,
}

const fn row(
    code: &'static str,
    category: ErrorCategory,
    reason: &'static str,
    next: &'static str,
) -> Refusal {
    Refusal {
        code,
        category,
        reason,
        next,
    }
}

/// The shared refusal-code table. Each category has a row named after it, used when a failure
/// names no more specific code; later milestones add their rows here.
pub const REFUSALS: &[Refusal] = &[
    row(
        "not_found",
        ErrorCategory::NotFound,
        "the target does not exist, or is outside your project",
        "list the targets (list_sessions, list_worktrees) and use one that exists",
    ),
    row(
        "invalid_input",
        ErrorCategory::InvalidInput,
        "the arguments are malformed or do not fit the target",
        "fix the arguments the message names and call again",
    ),
    row(
        "conflict",
        ErrorCategory::Conflict,
        "the target's current state does not allow the operation",
        "read the target's state, resolve what the message names, then call again",
    ),
    row(
        "refused_by_policy",
        ErrorCategory::RefusedByPolicy,
        "a rule forbids the operation, or the user declined it",
        "do not repeat the call; ask the user or your coordinator",
    ),
    row(
        "needs_confirmation",
        ErrorCategory::NeedsConfirmation,
        "the operation needs the user's answer and none came",
        "follow the message: repeat with confirmation_id, or ask again when a window is open",
    ),
    row(
        "service_error",
        ErrorCategory::ServiceError,
        "the service could not carry out an allowed, valid operation",
        "retry later; report the message to the user if it repeats",
    ),
    row(
        "depth_limit",
        ErrorCategory::DepthLimit,
        "the worktree would be deeper than session.max_depth",
        "work in an existing worktree, or ask your coordinator to do it at a shallower level",
    ),
    row(
        "no_capacity",
        ErrorCategory::ServiceError,
        "the start gate found no capacity to start another session: workers at the daemon's cap, or memory or load short",
        "wait for a running session to finish, then call again",
    ),
    row(
        "project_not_assigned",
        ErrorCategory::RefusedByPolicy,
        "the project named is not in the coordinator's selection (FR-010); nothing was created",
        "ask the user to add the project to the coordinator's selection",
    ),
    row(
        "access_missing",
        ErrorCategory::RefusedByPolicy,
        "a worker could not commit or push: the project has no usable GitHub token, or neither it nor a daemon has a git author (#2816); nothing was created and the task stays queued",
        "ask the user to set what the message names, then call again; start_capacity with the project answers the same without starting anything",
    ),
    row(
        "flow_mistakes",
        ErrorCategory::RefusedByPolicy,
        "the flow files on the default branch of the project's harness repository have mistakes (#3060); the message has every one with its file and line, nothing was created and the task stays queued",
        "have the files corrected on the default branch (micold-flow check finds the same mistakes in a checkout), then call again",
    ),
    row(
        "flow_unreadable",
        ErrorCategory::Conflict,
        "the project's flow files, the labels of the task's issue or a default branch could not be read, or the check did not come to an answer (#3060); nothing was created and the task stays queued",
        "call again later; when the message names a setting or an address, ask the user to correct it first",
    ),
    row(
        "daemon_too_old",
        ErrorCategory::ServiceError,
        "no host that could take the task runs the project's flow yet, as all are of an older release (#3060); nothing was created and the task stays queued",
        "ask the user to update the hosts to the release that the message names, then call again",
    ),
    row(
        "flow_refused",
        ErrorCategory::ServiceError,
        "no host that could take the task can run it by the project's flow (#3060): the message says what the host answered; nothing was created and the task stays queued",
        "tell the user what the message says; a call that changes nothing before is refused again",
    ),
    row(
        "several_repositories",
        ErrorCategory::RefusedByPolicy,
        "a worker in a pod of its own cannot work over several repositories, or over one that is another project's, yet (#2915); nothing was created and the task stays queued",
        "ask the user; work on a project with one repository meanwhile",
    ),
    row(
        "no_repository_url",
        ErrorCategory::RefusedByPolicy,
        "a repository of the project has no URL that a new worker can clone (#2915); nothing was created and the task stays queued",
        "ask the user to set the repository URL the message names, then call again",
    ),
    row(
        "no_template",
        ErrorCategory::RefusedByPolicy,
        "the installation cannot make a worker: its template is missing or not usable (#2915); nothing was created and the task stays queued",
        "tell the user that the owner of the installation has to repair it; do not call again before that",
    ),
    row(
        "retention_keep",
        ErrorCategory::RefusedByPolicy,
        "the installation cannot make a worker: its template keeps volumes (#2915); nothing was created and the task stays queued",
        "tell the user that the owner of the installation has to change it; do not call again before that",
    ),
    row(
        "removed",
        ErrorCategory::RefusedByPolicy,
        "the calling coordinator is being removed (#2915); nothing was created",
        "do not call again; end your turn",
    ),
    row(
        "starting",
        ErrorCategory::Conflict,
        "the worker is still starting, so its session cannot be reached yet (#2915)",
        "end your turn and wait for its worker_started message, then call again",
    ),
    row(
        "invalid_argument",
        ErrorCategory::InvalidInput,
        "a coordinator call's argument is missing or not one non-empty string",
        "fix the argument the message names and call again",
    ),
    row(
        "internal",
        ErrorCategory::ServiceError,
        "the orchestrator could not carry out an allowed call",
        "retry later; report the message to the user if it repeats",
    ),
    row(
        "request_mismatch",
        ErrorCategory::InvalidInput,
        "the request id was used before with other input (FR-033); nothing was stored",
        "use a new request_id, or repeat the first call's input exactly",
    ),
    row(
        "already_answered",
        ErrorCategory::Conflict,
        "the question was answered first by someone else (FR-033); the message names who and what",
        "read the answer the message gives; nothing more to do",
    ),
    row(
        "question_closed",
        ErrorCategory::Conflict,
        "the question's asker is gone or it was dismissed",
        "nothing to answer; call read_inbox for open questions",
    ),
    row(
        "too_large",
        ErrorCategory::InvalidInput,
        "the subject is over 200 bytes or the body over 16 KiB",
        "shorten it; put longer text in a file and give its path",
    ),
    row(
        "worker_answer",
        ErrorCategory::RefusedByPolicy,
        "only a coordinator answers, escalates questions or closes units",
        "ask your coordinator with ask_coordinator",
    ),
    row(
        "coordinator_ask",
        ErrorCategory::RefusedByPolicy,
        "a coordinator does not ask itself or report done",
        "ask the user with escalate_question, or answer the worker",
    ),
    row(
        "unit_ended",
        ErrorCategory::Conflict,
        "the worker's session is gone (#2823): it ended, or its machine did",
        "read its inbox messages; close_unit it if it reported done, unless its task is Done, where \
         the runtime closes it; else start a new worker",
    ),
    row(
        "unit_unreachable",
        ErrorCategory::ServiceError,
        "the worker's machine does not answer now",
        "retry later; a worker whose machine stays away ends as stopped",
    ),
    row(
        "unknown_task",
        ErrorCategory::NotFound,
        "no such task in the coordinator's queue",
        "call list_queue for the task ids",
    ),
    row(
        "task_running",
        ErrorCategory::Conflict,
        "the task already started",
        "nothing to do; its worker reports done when it finishes",
    ),
    row(
        "task_finished",
        ErrorCategory::Conflict,
        "the task is done, failed or cancelled",
        "enqueue a new task if more work is needed",
    ),
    row(
        "on_hold",
        ErrorCategory::Conflict,
        "the user put the task on hold (#2956)",
        "a worker stops and is told when its task goes on; a coordinator leaves the task alone, and \
         calls resume_task only when the user asks for it",
    ),
    row(
        "waits_for_room",
        ErrorCategory::Conflict,
        "the task was resumed and waits for room (#2956)",
        "nothing to do: its worker goes on by itself",
    ),
    row(
        "kept_for_first",
        ErrorCategory::Conflict,
        "the free room is kept for a task that runs first (#2956)",
        "wait: a capacity_free event says when there is room for others",
    ),
    row(
        "held_dependency",
        ErrorCategory::Conflict,
        "the task comes after one that would be put on hold for it (#2956)",
        "ask the user for another choice, without the task it comes after",
    ),
    row(
        "task_blocked",
        ErrorCategory::Conflict,
        "the task is blocked: the task it waits for did not succeed, or its project left the selection",
        "change its edge with set_task_after, ask the user to select the project again, or cancel it",
    ),
    row(
        "task_waiting",
        ErrorCategory::Conflict,
        "the task waits for another task that has not succeeded yet",
        "start the task it waits for, or clear the edge with set_task_after",
    ),
    row(
        "dependency_cycle",
        ErrorCategory::InvalidInput,
        "after would make the task wait for itself",
        "pick a task that does not wait for this one",
    ),
    row(
        "empty_plan",
        ErrorCategory::InvalidInput,
        "the plan is blank",
        "write your plan in plan",
    ),
    row(
        "wrong_phase",
        ErrorCategory::Conflict,
        "the task is not in the phase this call is for",
        "do first what the message says; nothing was stored",
    ),
    row(
        "checks_still_failed",
        ErrorCategory::Conflict,
        "the checks that brought the task back still fail and nothing new was pushed",
        "push a fix or run the checks again, then report the pull request again",
    ),
    row(
        "steps_missing",
        ErrorCategory::Conflict,
        "steps of the task's flow have not passed for the pull request's commit",
        "run the steps that the message names, then report the pull request again",
    ),
    row(
        "pr_commit_unread",
        ErrorCategory::ServiceError,
        "the pull request's commit could not be read from GitHub",
        "report again; nothing was reported",
    ),
    row(
        "steps_unread",
        ErrorCategory::ServiceError,
        "the worker's host did not say which steps ran, or is not connected",
        "report again, a coordinator once the worker is connected; nothing was reported",
    ),
    row(
        "conflict_not_resolved",
        ErrorCategory::Conflict,
        "the pull request still conflicts with its base and nothing new was pushed",
        "merge the base branch into yours (no rebase, no force push), resolve the conflict and push, \
         then report the pull request again",
    ),
    row(
        "user_only",
        ErrorCategory::RefusedByPolicy,
        "only the user answers this question",
        "tell the user to answer it on the coordinator's page, under Chat or Needs you; an answer in \
         the chat or to AskUserQuestion does not reach the runtime",
    ),
    row(
        "coordinator_record_plan",
        ErrorCategory::RefusedByPolicy,
        "a coordinator has no plan to record",
        "let the task's worker record its plan",
    ),
    row(
        "coordinator_not_ready",
        ErrorCategory::RefusedByPolicy,
        "only the worker of a task says that the task is not ready (#3060)",
        "cancel_task takes a task away; what is missing can be added to its issue",
    ),
    row(
        "empty_brief",
        ErrorCategory::InvalidInput,
        "the brief is blank",
        "write the worker's first prompt in brief",
    ),
    row(
        "queue_full",
        ErrorCategory::Conflict,
        "the queue holds 200 unfinished tasks",
        "cancel or finish tasks before adding more",
    ),
    row(
        "worker_queue",
        ErrorCategory::RefusedByPolicy,
        "only a coordinator has a task queue",
        "ask your coordinator with ask_coordinator",
    ),
    // A proposal to change how workers run (#2996).
    row(
        "out_of_range",
        ErrorCategory::InvalidInput,
        "the value is outside what can be proposed now",
        "propose a value in the range the message names",
    ),
    row(
        "needs_evidence",
        ErrorCategory::Conflict,
        "no evidence supports this change",
        "name evidence ids from list_worker_settings, or wait until a worker needs it",
    ),
    row(
        "declined_before",
        ErrorCategory::Conflict,
        "a user declined this change",
        "leave it, until newer evidence or a user asks for it",
    ),
    row(
        "above_memory_limit",
        ErrorCategory::InvalidInput,
        "the memory request can be at most the memory limit in force",
        "propose a smaller request, or propose the larger limit first",
    ),
    row(
        "below_memory_request",
        ErrorCategory::InvalidInput,
        "the memory limit would be below the project's own memory request",
        "propose the smaller request first",
    ),
    row(
        "unknown_value",
        ErrorCategory::InvalidInput,
        "the value is not one this setting can have",
        "propose a value of the form the message names",
    ),
    row(
        "not_changeable",
        ErrorCategory::RefusedByPolicy,
        "a coordinator cannot propose a change of this",
        "tell the user; an owner or the administrator changes it",
    ),
    row(
        "no_change",
        ErrorCategory::Conflict,
        "the next worker gets this value already",
        "call list_worker_settings to see what is in force",
    ),
    row(
        "no_worker_pods",
        ErrorCategory::Conflict,
        "the workers here have no pods of their own, so their settings cannot be changed",
        "go on without; tell the user when a worker needs more",
    ),
    row(
        "busy",
        ErrorCategory::ServiceError,
        "the settings of the project cannot be judged at this moment",
        "repeat the call in a minute",
    ),
    row(
        "worker_pr",
        ErrorCategory::RefusedByPolicy,
        "only a coordinator watches or lists pull requests",
        "report your pull request with report_pr",
    ),
    row(
        "worker_issues",
        ErrorCategory::RefusedByPolicy,
        "only a coordinator reads and writes issues through these tools",
        "use gh, which is signed in to your repositories",
    ),
    row(
        "github_unavailable",
        ErrorCategory::ServiceError,
        "GitHub gave no answer to a read, or limited the rate of requests; nothing was written",
        "call again in a few minutes",
    ),
    row(
        "github_refused",
        ErrorCategory::RefusedByPolicy,
        "GitHub refused the request, for example issues turned off or a token that may not read or write them; nothing was written",
        "do not repeat the call; tell the user what the message says",
    ),
    row(
        "issue_unknown",
        ErrorCategory::ServiceError,
        "GitHub, or the orchestrator, did not answer a write: the issue or comment may exist or not",
        "look for it with list_issues or get_issue; the same call asks the user again",
    ),
    row(
        "coordinator_report_pr",
        ErrorCategory::RefusedByPolicy,
        "a coordinator has no unit to report a pull request for",
        "register it with watch_pr",
    ),
    row(
        "invalid_pr",
        ErrorCategory::InvalidInput,
        "a pull request number is 1 or more",
        "give the pull request's number",
    ),
    row(
        "not_in_unit",
        ErrorCategory::RefusedByPolicy,
        "the pull request is for a project or repository outside this unit",
        "report it from a worker whose task names that project, or tell the coordinator",
    ),
    row(
        "pr_watched_elsewhere",
        ErrorCategory::RefusedByPolicy,
        "another coordinator already monitors this pull request",
        "tell your coordinator; nothing was linked",
    ),
    row(
        "unknown_repository",
        ErrorCategory::NotFound,
        "the project has no repository with that label",
        "use a repository label of the project (list_projects)",
    ),
    row(
        "unknown_pr",
        ErrorCategory::NotFound,
        "no monitored pull request has that project, repository and number",
        "call list_prs for the monitored pull requests",
    ),
    row(
        "worker_create_session",
        ErrorCategory::RefusedByPolicy,
        "a worker may not create sessions",
        "ask your coordinator for another session",
    ),
    row(
        "worker_create_worktree",
        ErrorCategory::RefusedByPolicy,
        "a worker may not create worktrees",
        "ask your coordinator for a worktree",
    ),
    row(
        "worker_delete",
        ErrorCategory::RefusedByPolicy,
        "a worker may not delete another session or worktree",
        "ask your coordinator to delete it",
    ),
    row(
        "worker_stop",
        ErrorCategory::RefusedByPolicy,
        "a worker may not stop another session",
        "ask your coordinator to stop it",
    ),
    row(
        "worker_interrupt",
        ErrorCategory::RefusedByPolicy,
        "a worker may not interrupt another session",
        "ask your coordinator to interrupt it",
    ),
    row(
        "coordinator_write_repo",
        ErrorCategory::RefusedByPolicy,
        "a coordinator may not write repository files or push",
        "hand the change to a worker",
    ),
    row(
        "agent_parent",
        ErrorCategory::RefusedByPolicy,
        "an agent may not pick a worktree's parent",
        "call create_worktree without parent",
    ),
    // The `micold` command (#3180).
    row(
        "mcp_only",
        ErrorCategory::RefusedByPolicy,
        "the user is asked about this tool before each call, which only the MCP call can do; nothing was done",
        "call the MCP tool of the same name with the same inputs",
    ),
    row(
        "not_connected",
        ErrorCategory::ServiceError,
        "the session has no connection to Micold's tools, or their server does not answer or accept it",
        "use the session's MCP tools if it has them; otherwise tell the user",
    ),
    row(
        "outcome_unknown",
        ErrorCategory::ServiceError,
        "the call was sent and no complete answer came",
        "read the target's state before calling again: the change may have been made",
    ),
    row(
        "output_not_written",
        ErrorCategory::ServiceError,
        "standard output did not take the whole result, as on a full disk; a call was made all the same",
        "do not repeat a call that changes something: the change is made. Send the output to where it fits, and read the target's state",
    ),
];

/// The table row for `code`, if there is one.
pub fn refusal(code: &str) -> Option<&'static Refusal> {
    REFUSALS.iter().find(|r| r.code == code)
}

impl ErrorCategory {
    /// The category's own row in [`REFUSALS`], used when a failure names no code.
    pub fn refusal(self) -> &'static Refusal {
        refusal(self.as_str()).expect("every category has a row in REFUSALS")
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
    /// A code from [`REFUSALS`] more specific than the category's own row.
    pub code: Option<&'static str>,
    /// What has no free place on the board (#2814), for a `no_capacity`.
    pub full: Option<Value>,
    /// What the project misses (#2816), for an `access_missing`.
    pub access: Option<Box<crate::access::worker_access::AccessRefusal>>,
    /// What the agent should do next, in place of the row's text (#3180). Boxed, for
    /// an error that is returned everywhere stays small.
    pub next: Option<Box<String>>,
}

impl OpError {
    pub fn new(category: ErrorCategory, message: impl Into<String>) -> Self {
        Self {
            category,
            message: message.into(),
            confirmation: None,
            code: None,
            full: None,
            access: None,
            next: None,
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
            code: None,
            full: None,
            access: None,
            next: None,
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
            code: None,
            full: None,
            access: None,
            next: None,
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

    /// A role row's refusal (spec 2416): `refused_by_policy`, the row's code in its `code` field
    /// (spec 2448) and still leading the message.
    pub fn refused_by_role(code: &'static str, reason: &str) -> Self {
        Self::new(ErrorCategory::RefusedByPolicy, format!("{code}: {reason}")).with_code(code)
    }

    /// The start gate's refusal (spec 2449): a service error under the `no_capacity` code, the
    /// message leading with the code like a role row's.
    pub fn no_capacity(reason: &str) -> Self {
        Self::new(
            ErrorCategory::ServiceError,
            format!("no_capacity: {reason}"),
        )
        .with_code("no_capacity")
    }

    /// This failure under a more specific `code`; it must be a row of [`REFUSALS`].
    pub fn with_code(mut self, code: &'static str) -> Self {
        debug_assert!(refusal(code).is_some(), "no refusal row for {code}");
        self.code = Some(code);
        self
    }

    /// This failure with what has no free place on the board (#2814): the `full` of a
    /// `no_capacity`.
    pub fn with_full(mut self, full: Option<Value>) -> Self {
        self.full = full;
        self
    }

    /// This failure with what the project misses (#2816): the `access` of an `access_missing`.
    pub fn with_access(
        mut self,
        access: Option<crate::access::worker_access::AccessRefusal>,
    ) -> Self {
        self.access = access.map(Box::new);
        self
    }

    /// This failure with its own `next`, in place of its row's.
    pub fn with_next(mut self, next: String) -> Self {
        self.next = Some(Box::new(next));
        self
    }

    /// The `micold` command's refusal of `tool`, about which only the MCP call asks the user (#3180).
    pub fn mcp_only(tool: &str) -> Self {
        Self::new(
            ErrorCategory::RefusedByPolicy,
            format!("the user is asked about every call of {tool}, which only the MCP call can do"),
        )
        .with_code("mcp_only")
        .with_next(format!(
            "call the MCP tool `mcp__micold__{tool}` with the same inputs"
        ))
    }

    /// The `micold` command has no use of the tools, for this `reason` (#3180).
    pub fn not_connected(reason: impl std::fmt::Display) -> Self {
        Self::service_error(format!(
            "this session is not connected to Micold's tools: {reason}"
        ))
        .with_code("not_connected")
    }

    /// The table row this failure carries: its code's, or its category's.
    pub fn refusal(&self) -> &'static Refusal {
        self.code
            .and_then(refusal)
            .unwrap_or_else(|| self.category.refusal())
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
    let row = error.refusal();
    let mut detail = json!({
        "category": error.category.as_str(),
        "code": row.code,
        "message": error.message,
        "next": error.next.as_ref().map_or(row.next, |next| next.as_str()),
    });
    if let Some(confirmation) = error.confirmation {
        detail["confirmation"] =
            serde_json::to_value(confirmation).expect("a confirmation always serialises");
    }
    if let Some(access) = &error.access {
        detail["access"] = serde_json::to_value(access).expect("a refusal always serialises");
    }
    if let Some(full) = &error.full {
        detail["full"] = full.clone();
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
    fn every_category_has_a_row_and_codes_are_unique() {
        for category in ErrorCategory::ALL {
            let row = category.refusal();
            assert_eq!(row.category, category);
        }
        for (i, a) in REFUSALS.iter().enumerate() {
            assert!(!a.next.is_empty() && !a.reason.is_empty(), "{}", a.code);
            assert!(
                REFUSALS[i + 1..].iter().all(|b| b.code != a.code),
                "{}",
                a.code
            );
        }
        for code in [
            "depth_limit",
            "no_capacity",
            "project_not_assigned",
            "invalid_argument",
            "internal",
            "request_mismatch",
            "already_answered",
            "question_closed",
            "too_large",
            "no_repository_url",
            "no_template",
            "retention_keep",
            "flow_mistakes",
            "flow_unreadable",
            "daemon_too_old",
            "flow_refused",
            "removed",
            "starting",
            "on_hold",
            "waits_for_room",
            "kept_for_first",
            "held_dependency",
            "out_of_range",
            "needs_evidence",
            "declined_before",
            "unknown_value",
            "not_changeable",
            "no_change",
            "no_worker_pods",
            "busy",
            "above_memory_limit",
            "below_memory_request",
            "steps_missing",
            "pr_commit_unread",
            "steps_unread",
        ] {
            assert!(refusal(code).is_some(), "{code}");
        }
    }

    /// #3180: the refusals of the `micold` command.
    #[test]
    fn the_commands_refusals_have_their_rows() {
        for (code, category, next) in [
            ("mcp_only", ErrorCategory::RefusedByPolicy, "MCP tool"),
            ("not_connected", ErrorCategory::ServiceError, "MCP tools"),
            (
                "outcome_unknown",
                ErrorCategory::ServiceError,
                "read the target's state",
            ),
            (
                "output_not_written",
                ErrorCategory::ServiceError,
                "do not repeat",
            ),
        ] {
            let row = refusal(code).unwrap_or_else(|| panic!("no row for {code}"));
            assert_eq!(row.category, category, "{code}");
            assert!(row.next.contains(next), "{code}: {}", row.next);
        }
        let error = OpError::mcp_only("close_unit");
        assert_eq!(error.refusal().code, "mcp_only");
        assert_eq!(
            tool_failure(&error)["structuredContent"]["error"]["next"],
            "call the MCP tool `mcp__micold__close_unit` with the same inputs"
        );
    }

    /// #3180 (FR-017): without an override of `next`, a failure is what its row says.
    #[test]
    fn a_failure_without_an_override_is_its_row() {
        for row in REFUSALS {
            let error = OpError::new(row.category, "why").with_code(row.code);
            assert_eq!(
                tool_failure(&error),
                json!({
                    "content": [{"type": "text", "text": format!("{}: why", row.category.as_str())}],
                    "structuredContent": {"error": {
                        "category": row.category.as_str(),
                        "code": row.code,
                        "message": "why",
                        "next": row.next,
                    }},
                    "isError": true,
                })
            );
            let error = error.with_next("do this".to_owned());
            let detail = &tool_failure(&error)["structuredContent"]["error"];
            assert_eq!(detail["next"], "do this");
        }
    }

    #[test]
    fn every_role_row_has_its_own_refusal_row() {
        for role in crate::platform::mcp::policy::RoleRow::ALL {
            let row = refusal(role.code()).unwrap_or_else(|| panic!("no row for {}", role.code()));
            assert_eq!(row.code, role.code());
        }
    }

    #[test]
    fn every_failure_carries_code_and_next() {
        for category in ErrorCategory::ALL {
            let result = tool_failure(&OpError::new(category, "m"));
            let error = &result["structuredContent"]["error"];
            assert_eq!(error["code"], category.as_str());
            assert_eq!(error["next"], category.refusal().next);
        }
        let role = tool_failure(&OpError::refused_by_role("worker_stop", "r"));
        assert_eq!(role["structuredContent"]["error"]["code"], "worker_stop");
        assert_eq!(
            role["structuredContent"]["error"]["next"],
            refusal("worker_stop").unwrap().next
        );
    }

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
                    "code": "needs_confirmation",
                    "message": PENDING_17,
                    "next": ErrorCategory::NeedsConfirmation.refusal().next,
                    "confirmation": {"outcome": "pending", "id": 17},
                }},
                "isError": true,
            })
        );
    }

    /// #2816 contracts/mcp-tools.md: the refusal's code, its message and everything it misses.
    #[test]
    fn a_start_with_no_access_says_what_is_missing_and_names_no_daemon() {
        use crate::access::worker_access::{AccessRefusal, MissingItem, TokenReason};
        let access = AccessRefusal {
            project: "app".into(),
            missing: vec![
                MissingItem::Token {
                    repository: "app".into(),
                    reason: TokenReason::None,
                    names: vec![],
                },
                MissingItem::Author,
            ],
        };
        let message = access.message();
        assert!(refusal(AccessRefusal::CODE).is_some());
        let error = OpError::new(ErrorCategory::RefusedByPolicy, message.clone())
            .with_code(AccessRefusal::CODE)
            .with_access(Some(access.clone()));
        let result = tool_failure(&error);
        let error = &result["structuredContent"]["error"];
        assert_eq!(error["code"], "access_missing");
        assert_eq!(error["message"], message);
        assert_eq!(
            serde_json::from_value::<AccessRefusal>(error["access"].clone()).unwrap(),
            access
        );
        assert!(message.contains("in the daemon configuration"), "{message}");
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
