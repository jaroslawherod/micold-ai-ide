//! The tool handlers (feature 034, contracts/mcp-tools.md).
//!
//! Every call is scoped to the caller's own project (FR-010): the caller is the session its
//! credential names, and a target outside that project is `not_found` with the same message as one
//! that does not exist at all, so the tools never reveal another project's contents.
//!
//! The read tools answer from the same catalog snapshot the sidebar renders, so an agent and the
//! user see the same worktrees and sessions. The mutating tools call the same operations the
//! sidebar's protocol messages do ([`crate::workspaces::ops`]), so an agent's change is the user's (FR-009).
//!
//! The destructive tools (`stop_session`, `interrupt_session`, `delete_session`,
//! `delete_worktree`) check in the contract's order: scope, policy, state conflicts and no-ops, then
//! the user's confirmation in every window (FR-014), and only then the effect. So a refused,
//! conflicting or no-op request never shows a prompt.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::platform::mcp::peer::PeerGateway;
use micold_core::platform::mcp::errors::{ErrorCategory, OpError};
use micold_core::platform::mcp::peer::{
    qualify_rows, remote_target, PeerError, PeerOp, PeerReply, PeerTarget, ReadOp,
};
use micold_core::platform::mcp::policy::{self, Caller, ConfirmedOp, PolicyDecision, TargetFacts};
use micold_core::platform::mcp::tools::{
    is_mutating_tool, is_offered, parse_call, parse_tool_call, CreateWorktreeRequest, LineCount,
    NonEmptyText, Operation, SessionRef, StartSession, WorktreeRef, DIALOG_TOOLS,
};
use micold_core::platform::protocol::messages::{
    ActivitySignal, AdoptParent, ConfirmOperation, CoordinatorCallError, DaemonMsg, IssueDraft,
    LossSummary, ProjectSnapshot, SessionSummary, WireLifecycle, WorktreeStatus,
};
use micold_core::platform::protocol::routing::{ListKind, WireDaemonId};
use micold_core::review::comment::{CommentRef, Outcome, Reporter, Status};
use micold_core::sessions::prompt_template::PromptTemplate;
use micold_core::sessions::session::{
    AiCli, SessionId, SessionKind, SessionLocation, TerminalMode,
};
use micold_core::sessions::terminal::LaunchMode;
use micold_core::trackers::github::{
    choose_remote, GithubRepo, IssueLoadError, IssueLookup, IssueLookupError, RemoteChoice,
};
use micold_core::trackers::issue_details::{details_error_json, IssueDetails};
use micold_core::workspaces::depth::{Depth, MaxDepth, Standing};
use micold_core::workspaces::git::parse_remote_list;
use micold_core::workspaces::git::{Git, GitCli};
use micold_core::workspaces::naming::{self, DerivedNames, NamingError};
use micold_core::workspaces::project_identity::ProjectIdentity;
use micold_core::workspaces::setup::SetupStart;
use micold_core::workspaces::worktree::{
    self, explain_directory_taken, explain_reserved_name, BlockReason, BranchOrigin,
    BranchSituation, CreateError, CreateMode,
};
use micold_core::workspaces::worktree_parent::{
    depth_of, neighbourhood, AdoptRefusal, ParentChoice, ParentSide, ParentView, Placement,
};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::platform::catalog::DEFAULT_AI_CLI;
use crate::platform::mcp::confirm::{
    Binding, CallKey, ConfirmOutcome, ConfirmRequest, ConfirmTarget, FollowUp,
};
use crate::platform::state::DaemonState;
use crate::workspaces::ops;

/// The sidebar's name for the project-root row.
const DEFAULT_DISPLAY_NAME: &str = "Default";

/// Validate and run one tool call made by `caller`. Read tools run on a blocking thread (they may
/// run git or fill the worktree cache); mutating tools await the shared operations in [`crate::workspaces::ops`].
///
/// A mutating tool writes exactly one audit line here, whatever its outcome (FR-018): the caller,
/// the operation, its target and `ok` or the failure's category. Never its input text.
///
/// `hangup` is cancelled when the agent's connection closes: a request whose first call still
/// waits for the user's confirmation is then abandoned, withdrawn from every window, and changes
/// nothing. A call with `confirmation_id` has the id checked before the tool's own checks (feature
/// 2349, FR-005).
pub async fn call(
    state: Arc<DaemonState>,
    caller: SessionId,
    name: String,
    arguments: Value,
    hangup: CancellationToken,
) -> (Result<Value, OpError>, Option<Deferred>) {
    let gateway = state.peer_gateway();
    call_through(gateway, state, caller, name, arguments, hangup).await
}

/// [`call`], routed by `gateway`.
async fn call_through(
    // #1727: with a gateway, a qualified ref names a session of another daemon of the project.
    gateway: Option<Arc<dyn PeerGateway>>,
    state: Arc<DaemonState>,
    caller: SessionId,
    name: String,
    mut arguments: Value,
    hangup: CancellationToken,
) -> (Result<Value, OpError>, Option<Deferred>) {
    // The first-prompt bound is counted from here, the request (FR-017).
    let asked = tokio::time::Instant::now();
    let unlinked = gateway.is_none();
    if let Some(gateway) = &gateway {
        // A ref this daemon listed with its own prefix goes back to every tool in its local form.
        strip_own_prefix(&mut arguments, gateway.own_daemon());
        if let Some(done) = peer_read(&state, caller, gateway.as_ref(), &name, &mut arguments).await
        {
            return (done, None);
        }
        if let Some(done) =
            coordinator_route(&state, caller, gateway.as_ref(), &name, &arguments).await
        {
            return (done, None);
        }
    }
    let own_daemon = gateway.as_ref().map(|g| g.own_daemon().clone());
    let task_from = gateway.clone().filter(|_| name == "whoami");
    let merge_sessions = gateway.filter(|_| name == "list_sessions");
    let call = match parse_tool_call(&name, &arguments) {
        // #3243: the arguments are the orchestrator's, so they are not what is wrong.
        Err(_) if unlinked && waits_for_link(&state, caller, &name).await => Err(needs_link(&name)),
        call => call,
    };
    let (parsed, follow_up) = match call {
        Ok(call) => (Ok(call.operation), call.follow_up),
        Err(error) => (Err(error), None),
    };
    let audited = is_mutating_tool(&name).then(|| {
        parsed
            .as_ref()
            .map(Operation::audit_target)
            .unwrap_or_default()
    });
    // What a create call picked (#2226, FR-013; `structured`, #2225): names and values, never
    // the prompt.
    let picks = parsed
        .as_ref()
        .ok()
        .and_then(Operation::session_parameters)
        .filter(|p| p.forces_structured() || p.structured.is_some())
        .cloned();
    let mut deferred = None;
    // `send_parent_input`'s session and parent ref, once chosen (FR-018).
    let mut reached = None;
    let claimed = match (&parsed, follow_up) {
        (Ok(operation), Some(id)) => state
            .claim_confirmation(id, caller, &CallKey::of(&name, operation))
            .map(Some),
        _ => Ok(None),
    };
    let parsed = claimed.and_then(|follow_up| {
        parsed.map(|operation| {
            let asking = Asking {
                hangup,
                key: CallKey::of(&name, &operation),
                follow_up,
            };
            (operation, asking)
        })
    });
    let result = match parsed {
        Ok((
            Operation::DeleteWorktree {
                worktree,
                stop_sessions,
                delete_branch,
            },
            asking,
        )) => delete_worktree(
            &state,
            caller,
            worktree,
            stop_sessions,
            delete_branch,
            &asking,
        )
        .await
        .map(|(value, later)| {
            deferred = later;
            value
        }),
        Ok((Operation::StopSession { session }, asking)) => {
            session_lifecycle(&state, caller, session, false, &asking)
                .await
                .map(|(value, later)| {
                    deferred = later;
                    value
                })
        }
        Ok((Operation::DeleteSession { session }, asking)) => {
            session_lifecycle(&state, caller, session, true, &asking)
                .await
                .map(|(value, later)| {
                    deferred = later;
                    value
                })
        }
        Ok((Operation::SendParentInput { text }, _)) => {
            let typed = text.as_str().to_owned();
            let sent = send_parent_input(&state, caller, text, &mut reached).await;
            if sent.is_ok() {
                record_parent_input(state.peer_gateway().as_deref(), caller, &typed).await;
            }
            sent
        }
        Ok((
            Operation::Message {
                tool: tool @ ("create_issue" | "comment_on_issue"),
                arguments,
            },
            asking,
        )) => issue_write(&state, caller, tool, arguments, &asking).await,
        Ok((operation, asking)) => {
            dispatch(Arc::clone(&state), caller, operation, asked, &asking).await
        }
        Err(error) => Err(error),
    };
    // A local `get_session` row names its daemon too once a gateway exists (FR-002).
    let result = match (result, &own_daemon) {
        (Ok(mut row), Some(own)) if name == "get_session" => {
            qualify_rows(std::slice::from_mut(&mut row), own, true);
            Ok(row)
        }
        (result, _) => result,
    };
    let result = match (result, &merge_sessions) {
        (Ok(rows), Some(gateway)) => {
            Ok(merge_session_rows(&state, caller, gateway.as_ref(), &arguments, rows).await)
        }
        (result, _) => result,
    };
    // A coordinator is no worker of a task: it reads today's answer (#2903 FR-007).
    let result = match (result, &task_from) {
        (Ok(who), Some(gateway)) if !is_coordinator(&state, caller).await => {
            Ok(with_task(gateway.as_ref(), caller, who).await)
        }
        (result, _) => result,
    };
    if let Some(mut object) = audited {
        let parent = reached.map(|(session, parent): (SessionId, String)| {
            object = session.0.to_string();
            parent
        });
        let outcome = match &result {
            Ok(_) => "ok",
            Err(error) => error.category.as_str(),
        };
        let (confirmation, confirmation_outcome) = confirmation_audit(&result, follow_up);
        tracing::info!(
            target: "micold::mcp",
            caller = %caller.0,
            op = %name,
            target = %object,
            parent = parent.as_deref().map(tracing::field::display),
            model = picks_field(&picks, "model").as_deref(),
            effort = picks_field(&picks, "effort").as_deref(),
            permission_mode = picks_field(&picks, "permission_mode").as_deref(),
            structured = picks_field(&picks, "structured").as_deref(),
            bypass = picks
                .as_ref()
                .map(|p| p.permission_mode == Some(micold_core::sessions::session::PermissionMode::Bypass))
                .filter(|bypass| *bypass),
            confirmation = confirmation,
            confirmation_outcome = confirmation_outcome.map(tracing::field::display),
            outcome = %outcome,
            "tool call"
        );
    }
    (result, deferred)
}

/// [`call`] made by the `micold` command (#3180). A tool that the session's permission rules always
/// ask about, and that shows no dialog of Micold's own, is refused before anything is done: over MCP
/// the AI CLI asks the user, and about a shell command it does not.
pub async fn call_by_command(
    state: Arc<DaemonState>,
    caller: SessionId,
    name: String,
    arguments: Value,
    hangup: CancellationToken,
) -> (Result<Value, OpError>, Option<Deferred>) {
    // Read once: a link that comes up after the check would take the call past the dialog that the
    // check counted on.
    let gateway = state.peer_gateway();
    match is_mcp_only(&state, gateway.is_some(), caller, &name).await {
        Ok(false) => call_through(gateway, state, caller, name, arguments, hangup).await,
        Ok(true) => {
            let error = OpError::mcp_only(&name);
            if is_mutating_tool(&name) {
                let target = parse_call(&name, &arguments).map(|op| op.audit_target());
                tracing::info!(
                    target: "micold::mcp",
                    caller = %caller.0,
                    op = %name,
                    target = %target.unwrap_or_default(),
                    outcome = %error.category.as_str(),
                    "tool call"
                );
            }
            (Err(error), None)
        }
        Err(error) => (Err(error), None),
    }
}

/// Whether only the MCP call can ask the user about `tool`, for `caller` (#3180, research R4), when
/// the call is routed with an orchestrator (`linked`) or without.
async fn is_mcp_only(
    state: &Arc<DaemonState>,
    linked: bool,
    caller: SessionId,
    tool: &str,
) -> Result<bool, OpError> {
    if !is_offered(tool) {
        return Ok(false);
    }
    let (st, name) = (Arc::clone(state), tool.to_owned());
    blocking(move || {
        let (who, project) = resolve_caller(&st, caller)?;
        let coordinator = who.role == micold_core::workspaces::depth::Role::Coordinator;
        // The orchestrator serves this one before any dialog (`coordinator_route`).
        let no_dialog = coordinator && name == "delete_worktree" && linked;
        let asks_itself = DIALOG_TOOLS.contains(&name.as_str()) && !no_dialog;
        Ok(!asks_itself && st.always_asks(caller, coordinator, &project.path, &name))
    })
    .await
}

/// The request id a mutating call carried or produced, and how its confirmation ended, for its
/// audit line (feature 2349 FR-016): `allowed` for a follow-up that was performed. Never the text.
fn confirmation_audit(
    result: &Result<Value, OpError>,
    carried: Option<u64>,
) -> (Option<u64>, Option<&'static str>) {
    match result {
        Err(OpError {
            confirmation: Some(failure),
            ..
        }) => (failure.id, failure.id.map(|_| failure.outcome.as_str())),
        Ok(_) => (carried, carried.map(|_| "allowed")),
        Err(_) => (carried, None),
    }
}

/// The value of audit field `name` among the session parameters a call gave (#2226, FR-013).
/// Drop this daemon's own prefix from the `session` argument: its refs are local.
fn strip_own_prefix(arguments: &mut Value, own: &WireDaemonId) {
    let Some(text) = arguments.get("session").and_then(Value::as_str) else {
        return;
    };
    let (daemon, local_ref) = remote_target(text, own);
    if daemon.is_none() && local_ref != text {
        let local_ref = local_ref.to_owned();
        arguments["session"] = Value::String(local_ref);
    }
}

fn peer_failure(error: PeerError) -> OpError {
    OpError::new(error.category, error.message)
}

/// `get_session` and `read_session_output` on a ref naming another daemon: asked through the
/// gateway, after the caller's own cross-session policy (FR-010). A ref naming this daemon is
/// rewritten to its local form. `None` leaves the call to the local path.
async fn peer_read(
    state: &Arc<DaemonState>,
    caller: SessionId,
    gateway: &dyn PeerGateway,
    name: &str,
    arguments: &mut Value,
) -> Option<Result<Value, OpError>> {
    if name != "get_session" && name != "read_session_output" {
        return None;
    }
    let text = arguments.get("session")?.as_str()?.to_owned();
    let (daemon, local_ref) = remote_target(&text, gateway.own_daemon());
    let Some(daemon) = daemon else {
        if local_ref != text {
            arguments["session"] = Value::String(local_ref.to_owned());
        }
        return None;
    };
    let local_ref = local_ref.to_owned();
    // Validate the other arguments as for a local call, with a stand-in for the session.
    let mut stand_in = arguments.clone();
    stand_in["session"] = Value::String(uuid::Uuid::new_v4().to_string());
    let operation = match parse_call(name, &stand_in) {
        Ok(operation) => operation,
        Err(error) => return Some(Err(error)),
    };
    let st = Arc::clone(state);
    let checked = blocking(move || {
        let (who, project) = resolve_caller(&st, caller)?;
        if matches!(operation, Operation::ReadSessionOutput { .. }) {
            check_policy(&who, &operation)?;
        }
        let op = match operation {
            Operation::ReadSessionOutput { lines, .. } => ReadOp::ReadOutput { lines },
            _ => ReadOp::GetSession,
        };
        Ok((project.identity, op))
    })
    .await;
    let (identity, op) = match checked {
        Ok(checked) => checked,
        Err(error) => return Some(Err(error)),
    };
    let target = PeerTarget { daemon, local_ref };
    Some(
        match gateway.call(identity, PeerOp::Read { target, op }).await {
            Ok(PeerReply::Value(blob)) => Ok(blob.value()),
            Ok(_) => Err(OpError::service_error(
                "the orchestrator answered a read unexpectedly",
            )),
            Err(error) => Err(peer_failure(error)),
        },
    )
}

/// The tools a coordinator's session makes against the orchestrator (#2778 M2, research R3).
const COORDINATOR_TOOLS: &[&str] = &[
    "create_worktree",
    "create_session",
    "start_session",
    "get_session",
    "list_sessions",
    "read_session_output",
    "send_session_input",
    "delete_worktree",
    "neighbourhood",
];

/// The messaging tools (contracts/mcp-tools.md, *Messaging tools*), served by the orchestrator.
const MESSAGE_TOOLS: &[&str] = &[
    "ask_coordinator",
    "report_done",
    "read_inbox",
    "answer_question",
    "escalate_question",
    "close_unit",
    // The queue tools (#2778 M5): the orchestrator refuses a worker `worker_queue`.
    "enqueue_task",
    "list_queue",
    "get_worker_diagnostics",
    "list_worker_settings",
    "propose_worker_setting",
    "withdraw_worker_proposal",
    "start_task",
    "reorder_task",
    "set_task_after",
    "cancel_task",
    "hold_task",
    "resume_task",
    "run_task_first",
    "clear_task_first",
    // The PR tools (#2778 M6): report_pr from a worker, the others from a coordinator.
    "report_pr",
    "record_plan",
    "report_not_ready",
    "report_hand_off",
    "report_plan_invalid",
    "watch_pr",
    "list_prs",
    "get_pr",
    // The issue tools that only read (#2816); the two that write ask the user (`issue_write`).
    "list_issues",
    "get_issue",
];

/// A coordinator session's project-qualified tool call goes to the orchestrator as a
/// `CoordinatorCall`; its refusal row becomes the MCP error. `None`: not a coordinator's call.
async fn coordinator_route(
    state: &Arc<DaemonState>,
    caller: SessionId,
    gateway: &dyn PeerGateway,
    name: &str,
    arguments: &Value,
) -> Option<Result<Value, OpError>> {
    // The messaging tools go to the orchestrator from any session: it tells a coordinator from a
    // worker by its records (#2778 M3).
    let message = MESSAGE_TOOLS.contains(&name);
    // About a project only the orchestrator can answer (#2816); without one it is this daemon's room.
    let project_room = name == "start_capacity" && !arguments["project"].is_null();
    if !message && !project_room && !COORDINATOR_TOOLS.contains(&name) {
        return None;
    }
    if message {
        // Checked against the tool's schema first: a malformed call never leaves the daemon.
        if let Err(error) = parse_tool_call(name, arguments) {
            return Some(Err(error));
        }
    } else if !is_coordinator(state, caller).await {
        return None;
    }
    let done = gateway
        .coordinator_call(caller.0.to_string(), name.to_owned(), arguments.to_string())
        .await;
    // Not a worker of the coordinator: a session of its own project, started here. With no answer
    // only one this daemon holds in that project is, the state area, where no worker lives (#2823).
    if let ("start_session", Err(error)) = (name, &done) {
        let own = error.code == "not_found"
            || (error.code == super::peer::NO_ANSWER
                && beside_caller(state, caller, arguments).await);
        if own {
            return None;
        }
    }
    Some(match done {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| OpError::service_error(format!("unreadable answer: {e}"))),
        Err(error) => Err(refused_call(error)),
    })
}

/// Whether `caller` is stored here as a coordinator; no when that cannot be read.
async fn is_coordinator(state: &Arc<DaemonState>, caller: SessionId) -> bool {
    let st = Arc::clone(state);
    blocking(move || {
        let (who, _) = resolve_caller(&st, caller)?;
        Ok(who.role == micold_core::workspaces::depth::Role::Coordinator)
    })
    .await
    .unwrap_or(false)
}

/// The refusal of a call that only the orchestrator can serve, made while it is not linked.
fn needs_link(tool: &str) -> OpError {
    OpError::service_error(format!(
        "{tool} needs this daemon linked to an orchestrator"
    ))
}

/// Whether `tool` of `caller` is the orchestrator's to serve, on a daemon that dials one: what
/// [`coordinator_route`] sends it while the link stands.
async fn waits_for_link(state: &Arc<DaemonState>, caller: SessionId, tool: &str) -> bool {
    COORDINATOR_TOOLS.contains(&tool)
        && state
            .config_current()
            .is_some_and(|config| crate::fleet::orchestrator_link::orchestrated(&config))
        && is_coordinator(state, caller).await
}

/// How long `whoami` waits for the caller's task.
const TASK_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// The answer `who` of `whoami` with the task `caller` works on, as the orchestrator gives it (#2903
/// FR-007): as it is for a session that works on none, and with a note when that cannot be read (FR-008).
async fn with_task(gateway: &dyn PeerGateway, caller: SessionId, mut who: Value) -> Value {
    let (session, tool) = (caller.0.to_string(), "task_state".to_owned());
    let asked = gateway.coordinator_call(session, tool, "{}".to_owned());
    let answer = match tokio::time::timeout(TASK_WAIT, asked).await {
        Ok(Ok(text)) => serde_json::from_str::<Value>(&text).ok(),
        Ok(Err(_)) | Err(_) => None,
    };
    let task = answer.as_ref().and_then(|answer| answer.get("task"));
    match task {
        Some(Value::Null) => {}
        Some(task @ Value::Object(_)) => who["task"] = task.clone(),
        _ => {
            who["task"] = json!({
                "state": "unknown",
                "note": "the state of your task could not be read; ask again",
            });
        }
    }
    who
}

/// The MCP error of a call the orchestrator refused.
fn refused_call(error: CoordinatorCallError) -> OpError {
    // The full phase of a `no_capacity` (#2814); a machine without room names none.
    let full = micold_core::coordination::board::Full::read(&error.message)
        .filter(|_| error.code == "no_capacity")
        .map(|full| full.value());
    coordinator_failure(&error.code, error.message)
        .with_full(full)
        .with_access(error.access)
}

/// How long a write waits until the orchestrator knows that its answer arrived.
const HEARD_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// `create_issue` and `comment_on_issue` (#2816, contracts/mcp-tools.md *When a write asks the
/// user*): the orchestrator writes it, or answers with the draft to ask the user about. What an
/// allow sends is that draft, in which the orchestrator masked tokens, and not the call's text.
async fn issue_write(
    state: &Arc<DaemonState>,
    caller: SessionId,
    tool: &'static str,
    arguments: Value,
    asking: &Asking,
) -> Result<Value, OpError> {
    let Some(gateway) = state.peer_gateway() else {
        return Err(OpError::service_error(format!(
            "{tool} needs this daemon linked to an orchestrator"
        )));
    };
    let session = caller.0.to_string();
    let send = |arguments: Value| {
        let call =
            gateway.coordinator_call(session.clone(), tool.to_owned(), arguments.to_string());
        async move {
            let answer = match call.await {
                Ok(text) => serde_json::from_str::<Value>(&text)
                    .map_err(|e| OpError::service_error(format!("unreadable answer: {e}"))),
                Err(error) if error.code == super::peer::NO_ANSWER => {
                    state.issue_write_unanswered(caller, asking.key, true);
                    let why = format!(
                        "{}: it may be on GitHub or not. Look before you repeat the call; the user \
                         is asked again",
                        error.message
                    );
                    return Err(coordinator_failure("issue_unknown", why));
                }
                Err(error) => return Err(refused_call(error)),
            };
            // The orchestrator knows by now that an earlier answer was lost.
            state.issue_write_unanswered(caller, asking.key, false);
            answer
        }
    };
    // The orchestrator keeps a write as unknown until this daemon has the answer to it.
    let heard = |mut written: Value| {
        for word in ["allowed", "unanswered"] {
            written.as_object_mut().map(|args| args.remove(word));
        }
        written["heard"] = json!(true);
        let call = gateway.coordinator_call(session.clone(), tool.to_owned(), written.to_string());
        async move {
            // With no answer the draft only asks once more.
            if !matches!(tokio::time::timeout(HEARD_WAIT, call).await, Ok(Ok(_))) {
                tracing::warn!(
                    tool,
                    "the orchestrator does not know that its answer arrived"
                );
            }
        }
    };
    let mut first = arguments.clone();
    // A draft that was shown to the user is sent on the answer to that prompt only.
    if asking.follow_up.is_some() || state.issue_write_asks(caller, asking.key) {
        first["unanswered"] = json!(true);
    }
    let answer = send(first.clone()).await?;
    if answer["confirm"].is_null() {
        heard(first).await;
        return Ok(answer);
    }
    let draft: IssueDraft = serde_json::from_value(answer["confirm"].clone())
        .map_err(|e| OpError::service_error(format!("unreadable draft: {e}")))?;
    let op = match draft.number {
        Some(_) => ConfirmedOp::CommentOnIssue,
        None => ConfirmedOp::CreateIssue,
    };
    let mut allowed = arguments;
    allowed["allowed"] = json!(true);
    allowed["body"] = json!(draft.body);
    if draft.number.is_none() {
        allowed["title"] = json!(draft.title);
    }
    let st = Arc::clone(state);
    let (who, project) = blocking(move || resolve_caller(&st, caller)).await?;
    let repository = draft.repository.clone();
    ask_user(
        state,
        asking,
        &who,
        &project,
        Some(op),
        draft.into(),
        repository,
        Binding::None,
        false,
    )
    .await?;
    let written = send(allowed.clone()).await?;
    heard(allowed).await;
    Ok(written)
}

/// Whether the session `arguments` name is one of `caller`'s own project on this daemon.
async fn beside_caller(state: &Arc<DaemonState>, caller: SessionId, arguments: &Value) -> bool {
    let Ok(call) = parse_tool_call("start_session", arguments) else {
        return false;
    };
    let Operation::StartSession { session, .. } = call.operation else {
        return false;
    };
    let state = Arc::clone(state);
    blocking(move || {
        let project = caller_project(&state, caller)?;
        Ok(project.sessions.iter().any(|s| s.id.0 == session.0))
    })
    .await
    .unwrap_or(false)
}

/// The MCP error of an orchestrator refusal `code`; a code with no row is a service error.
fn coordinator_failure(code: &str, message: String) -> OpError {
    match micold_core::platform::mcp::errors::refusal(code) {
        Some(row) => OpError::new(row.category, message).with_code(row.code),
        None => OpError::new(ErrorCategory::ServiceError, message),
    }
}

/// `list_sessions` with a gateway: this daemon's rows and those of the other daemons of the
/// project, each naming its daemon with a qualified `ref`, and the daemons that could not be asked
/// (FR-002, FR-003). A worktree filter names a worktree of this daemon only.
async fn merge_session_rows(
    state: &Arc<DaemonState>,
    caller: SessionId,
    gateway: &dyn PeerGateway,
    arguments: &Value,
    mut value: Value,
) -> Value {
    let mut rows = match value.get_mut("sessions").map(Value::take) {
        Some(Value::Array(rows)) => rows,
        _ => Vec::new(),
    };
    qualify_rows(&mut rows, gateway.own_daemon(), true);
    let mut unreachable = Vec::new();
    if arguments.get("worktree").is_none_or(Value::is_null) {
        let st = Arc::clone(state);
        let identity = blocking(move || caller_project(&st, caller).map(|p| p.identity)).await;
        let asked = match identity {
            Ok(identity) => {
                gateway
                    .call(
                        identity,
                        PeerOp::List {
                            kind: ListKind::Sessions,
                        },
                    )
                    .await
            }
            Err(error) => Err(PeerError {
                category: error.category,
                message: error.message,
                daemon: None,
            }),
        };
        match asked {
            Ok(PeerReply::Rows {
                rows: theirs,
                unreachable: missing,
            }) => {
                if let Value::Array(theirs) = theirs.value() {
                    rows.extend(theirs);
                }
                unreachable.extend(missing.into_iter().map(
                    |m| json!({ "daemon": m.daemon.to_string(), "reason": m.reason.to_string() }),
                ));
            }
            Ok(_) => {}
            Err(error) => {
                unreachable.push(json!({ "daemon": "orchestrator", "reason": error.message }))
            }
        }
    }
    json!({ "sessions": rows, "unreachable": unreachable })
}

fn picks_field(
    picks: &Option<micold_core::platform::mcp::tools::SessionParameters>,
    name: &str,
) -> Option<String> {
    picks
        .as_ref()?
        .audit_fields()
        .into_iter()
        .find_map(|(field, value)| (field == name).then_some(value))
}

/// A forcing parameter needs a CLI with a structured mode (FR-006): refused with the existing
/// sentence, before anything is created.
fn check_structured_mode(
    cli: AiCli,
    parameters: &micold_core::platform::mcp::tools::SessionParameters,
) -> Result<(), OpError> {
    if parameters.forces_structured() {
        micold_core::sessions::session::SessionKind::Structured
            .check(cli)
            .map_err(|refusal| OpError::invalid_input(refusal.to_string()))?;
    }
    Ok(())
}

/// An accepted operation that ends the caller's own session, run only after the tool's result has
/// been written to the agent (#1602, FR-003): the caller is killed by it. Built only after the
/// user's confirmation returned `Ok`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Deferred {
    DeleteWorktree {
        caller: SessionId,
        project: std::path::PathBuf,
        dir_name: String,
        delete_branch: bool,
        /// The worktree's display name, for the failure notice.
        label: String,
    },
    /// The caller stopped itself (#1602, FR-011).
    StopSession {
        caller: SessionId,
        project: std::path::PathBuf,
        label: String,
    },
    /// The caller deleted itself (#1602, FR-011).
    DeleteSession {
        caller: SessionId,
        project: std::path::PathBuf,
        label: String,
    },
}

impl Deferred {
    /// Do it. A failure is logged, audited as an `error` line, and shown in every window (FR-009,
    /// FR-010); there is no retry and no rollback.
    pub async fn run(self, state: &Arc<DaemonState>) {
        let (caller, project, dir_name, delete_branch, label) = match self {
            Self::DeleteWorktree {
                caller,
                project,
                dir_name,
                delete_branch,
                label,
            } => (caller, project, dir_name, delete_branch, label),
            Self::StopSession {
                caller,
                project,
                label,
            } => return Self::run_session(state, caller, project, label, false).await,
            Self::DeleteSession {
                caller,
                project,
                label,
            } => return Self::run_session(state, caller, project, label, true).await,
        };
        let reason = match ops::delete_worktree(
            state,
            project.clone(),
            dir_name.clone(),
            true,
            delete_branch,
        )
        .await
        {
            Ok(deleted) if deleted.leftovers.is_empty() && !deleted.branch_delete_failed => return,
            Ok(deleted) if !deleted.leftovers.is_empty() => format!(
                "the worktree was deregistered but its directory could not be fully removed: {}",
                deleted
                    .leftovers
                    .iter()
                    .map(|l| native(&l.path))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Ok(_) => "the worktree was removed but its branch could not be deleted".to_string(),
            Err(ops::DeleteFailure::NotARepository) => {
                "this project is not a git repository".to_string()
            }
            Err(ops::DeleteFailure::LiveSessions(_)) => {
                "a session in it could not be stopped".to_string()
            }
            Err(ops::DeleteFailure::Git(e)) => format!("git failed to remove the worktree: {e}"),
            Err(ops::DeleteFailure::Task(e)) => format!("the worktree delete failed: {e}"),
        };
        tracing::error!(project = %project.display(), worktree = %dir_name, %reason, "deferred worktree delete failed");
        tracing::info!(
            target: "micold::mcp",
            caller = %caller.0,
            op = %"delete_worktree",
            target = %dir_name,
            outcome = %"error",
            "tool call"
        );
        state.broadcast(DaemonMsg::DeferredActionFailed {
            project,
            subject: label,
            reason,
        });
    }
}

impl Deferred {
    /// Stop or delete the caller's own session. A failure is logged, audited and shown, as for a
    /// worktree delete (FR-009).
    async fn run_session(
        state: &Arc<DaemonState>,
        caller: SessionId,
        project: std::path::PathBuf,
        label: String,
        delete: bool,
    ) {
        let (op, done) = if delete {
            (
                "delete_session",
                perform_delete_session(state, caller).await,
            )
        } else {
            ("stop_session", perform_stop_session(state, caller).await)
        };
        let Err(error) = done else { return };
        tracing::error!(session = %caller.0, op, reason = %error.message, "deferred session action failed");
        tracing::info!(
            target: "micold::mcp",
            caller = %caller.0,
            op,
            target = %"self",
            outcome = %"error",
            "tool call"
        );
        state.broadcast(DaemonMsg::DeferredActionFailed {
            project,
            subject: label,
            reason: error.message,
        });
    }
}

async fn dispatch(
    state: Arc<DaemonState>,
    caller: SessionId,
    operation: Operation,
    asked: tokio::time::Instant,
    asking: &Asking,
) -> Result<Value, OpError> {
    match operation {
        Operation::CreateWorktree(request) => create_worktree(&state, caller, request, asked).await,
        Operation::CreateSession {
            worktree,
            ai_cli,
            prompt,
            additional,
            parameters,
        } => {
            let call = SessionCall {
                ai_cli,
                prompt,
                additional,
                parameters,
            };
            create_session(&state, caller, worktree, call, asked).await
        }
        Operation::StartSession {
            session,
            additional,
        } => start_session(&state, caller, session, additional).await,
        Operation::RenameWorktree {
            worktree,
            display_name,
        } => rename_worktree(&state, caller, worktree, display_name).await,
        Operation::AdoptWorktree { worktree, parent } => {
            adopt_worktree(&state, caller, worktree, parent, asking).await
        }
        Operation::InterruptSession { session } => {
            interrupt_session(&state, caller, session, asking).await
        }
        Operation::SendSessionInput { session, text } => {
            send_session_input(&state, caller, session, text).await
        }
        Operation::ReadSessionOutput { session, lines } => {
            blocking(move || {
                let requester = Requester::Local(resolve_caller(&state, caller)?.0);
                read_output(&state, &requester, session, lines)
            })
            .await
        }
        Operation::ReportReviewComment {
            comment,
            outcome,
            reply,
        } => report_review_comment(&state, caller, comment, outcome, reply).await,
        // Served by the orchestrator through `coordinator_route`: a daemon with no gateway has
        // no coordinator to message.
        Operation::Message { tool, .. } => Err(needs_link(tool)),
        read => {
            blocking(move || {
                let requester = Requester::Local(resolve_caller(&state, caller)?.0);
                read_call(&state, &requester, read)
            })
            .await
        }
    }
}

/// `report_review_comment` (feature 946, contracts/agent-tool.md): the caller reports on its own
/// entry's comment — its worktree, or the Default entry for a session in the project root (D5).
/// Never waits for the user; the reply is never logged.
async fn report_review_comment(
    state: &Arc<DaemonState>,
    caller: SessionId,
    reference: CommentRef,
    outcome: Outcome,
    reply: String,
) -> Result<Value, OpError> {
    let st = Arc::clone(state);
    blocking(move || {
        let (who, project) = resolve_caller(&st, caller)?;
        check_policy(
            &who,
            &Operation::ReportReviewComment {
                comment: reference,
                outcome,
                reply: String::new(),
            },
        )?;
        let dir = match &who.location {
            SessionLocation::Worktree(dir) => dir.as_str(),
            SessionLocation::Default => "",
        };
        let by = Reporter::Agent { session: caller.0 };
        let (comment, previous) =
            st.review_report(&project.path, dir, reference, outcome, &reply, by)?;
        let range = comment.range;
        let lines = if range.start() == range.end() {
            range.start().to_string()
        } else {
            format!("{}-{}", range.start(), range.end())
        };
        Ok(json!({
            "comment": reference.to_string(),
            "status": comment_status_name(comment.state.status()),
            "file": comment.path.as_str(),
            "lines": lines,
            "previous_status": comment_status_name(previous),
        }))
    })
    .await
}

/// A comment status as the tool's result names it.
fn comment_status_name(status: Status) -> &'static str {
    match status {
        Status::Draft => "draft",
        Status::Sent => "sent",
        Status::Applied => "applied",
        Status::Answered => "answered",
    }
}

/// Run `work` on the blocking pool; a task that panicked is a `service_error`.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, OpError> + Send + 'static,
) -> Result<T, OpError> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|_| Err(OpError::service_error("the tool call failed unexpectedly")))
}

/// Who asks a read: a session of this daemon, or another daemon on behalf of a session it
/// authenticated (spec 1727, research R5). A remote requester has no session here: no row is its
/// own, it is never narrowed to a neighbourhood, and the cross-session policy was decided by its
/// own daemon.
#[derive(Debug, Clone)]
pub(crate) enum Requester {
    /// A session of this daemon.
    Local(Caller),
    /// A session of `daemon`, asking about the project `identity` names.
    #[allow(dead_code)] // `daemon` is read once the peer serve task (T012) audits by it
    Remote {
        daemon: WireDaemonId,
        identity: ProjectIdentity,
    },
}

impl Requester {
    /// The calling session, if it is one of this daemon's.
    fn session(&self) -> Option<SessionId> {
        match self {
            Self::Local(who) => Some(who.session),
            Self::Remote { .. } => None,
        }
    }

    /// What the requester may see and address in `project`. **Blocking.**
    fn scope(&self, state: &DaemonState, project: &ProjectSnapshot) -> Scope {
        match self {
            Self::Local(who) => scope_of(state, project, who.session),
            Self::Remote { .. } => Scope::unrestricted(),
        }
    }

    /// For the tools that describe the calling session itself: a remote requester asking one is a
    /// programmer error.
    fn require_local(&self) -> Result<(), OpError> {
        match self {
            Self::Local(_) => Ok(()),
            Self::Remote { .. } => Err(OpError::invalid_input(
                "this tool describes the calling session and is not available to a remote requester",
            )),
        }
    }
}

/// The project `requester` reads, with its worktrees discovered. A remote requester's is the one
/// whose identity it names; a daemon whose catalogue holds none answers as for a missing project.
/// **Blocking.**
fn requester_project(
    state: &DaemonState,
    requester: &Requester,
) -> Result<ProjectSnapshot, OpError> {
    match requester {
        Requester::Local(who) => caller_project(state, who.session),
        Requester::Remote { identity, .. } => {
            let find = |state: &DaemonState| {
                state
                    .catalog_snapshot()
                    .projects
                    .into_iter()
                    .find(|p| &p.identity == identity)
            };
            let not_found = || OpError::not_found("no such project on this daemon");
            let project = find(state).ok_or_else(not_found)?;
            state.ensure_worktrees(&project.path);
            find(state).ok_or_else(not_found)
        }
    }
}

/// Run `read` over the catalog snapshot of `requester`'s project. **Blocking.**
fn with_context<T>(
    state: &DaemonState,
    requester: &Requester,
    read: impl FnOnce(&Context<'_>) -> Result<T, OpError>,
) -> Result<T, OpError> {
    let project = requester_project(state, requester)?;
    let modes = state.session_modes(&project.path);
    let skips = state.resume_skips(&project.path);
    let parents = state.worktree_parent_views(&project.path);
    let scope = requester.scope(state, &project);
    read(&Context {
        caller: requester.session(),
        project: &project,
        modes: &modes,
        resume_skips: &skips,
        parents: &parents,
        scope: &scope,
        standings: &Standings::of(state, &project.path),
    })
}

/// `list_sessions`: the sessions of the requester's project it may see, optionally of one
/// worktree. **Blocking.**
pub(crate) fn read_sessions(
    state: &DaemonState,
    requester: &Requester,
    filter: Option<&WorktreeRef>,
) -> Result<Value, OpError> {
    with_context(state, requester, |c| c.list_sessions(filter))
}

/// `list_worktrees`: `default` and the worktrees the requester may see, or only the direct
/// children of `parent`. **Blocking.**
pub(crate) fn read_worktrees(
    state: &DaemonState,
    requester: &Requester,
    parent: Option<&WorktreeRef>,
) -> Result<Value, OpError> {
    with_context(state, requester, |c| {
        Ok(json!({ "worktrees": c.list_worktrees(parent) }))
    })
}

/// `get_session`: one session's row. **Blocking.**
pub(crate) fn read_get_session(
    state: &DaemonState,
    requester: &Requester,
    session: SessionRef,
) -> Result<Value, OpError> {
    with_context(state, requester, |c| {
        c.get_session(SessionId::from_uuid(session.0))
    })
}

/// Answer a read-only tool from the catalog snapshot. **Blocking.**
fn read_call(
    state: &DaemonState,
    requester: &Requester,
    operation: Operation,
) -> Result<Value, OpError> {
    match operation {
        Operation::Whoami => {
            requester.require_local()?;
            with_context(state, requester, |c| Ok(c.whoami()))
        }
        Operation::Neighbourhood => {
            requester.require_local()?;
            with_context(state, requester, |c| Ok(c.neighbourhood(state.max_depth())))
        }
        Operation::StartCapacity => Ok(start_capacity(state)),
        // A coordinator's went to the orchestrator (`coordinator_route`).
        Operation::ProjectStartCapacity { .. } => Err(coordinator_failure(
            "worker_queue",
            "only a coordinator may ask whether work on a project would start".to_owned(),
        )),
        Operation::ListWorktrees { parent } => read_worktrees(state, requester, parent.as_ref()),
        Operation::ListBranches => {
            requester.require_local()?;
            with_context(state, requester, |c| c.list_branches(state))
        }
        Operation::ListSessions { worktree } => read_sessions(state, requester, worktree.as_ref()),
        Operation::GetSession { session } => read_get_session(state, requester, session),
        Operation::ListResumableSessions {
            limit,
            offset,
            worktree,
        } => with_context(state, requester, |c| {
            Ok(list_resumable_sessions(
                state,
                c.project,
                limit,
                offset,
                worktree.as_ref(),
                c.scope,
            ))
        }),
        Operation::CreateWorktree(_)
        | Operation::CreateSession { .. }
        | Operation::StartSession { .. }
        | Operation::RenameWorktree { .. }
        | Operation::SendSessionInput { .. }
        | Operation::SendParentInput { .. }
        | Operation::StopSession { .. }
        | Operation::InterruptSession { .. }
        | Operation::DeleteSession { .. }
        | Operation::DeleteWorktree { .. }
        | Operation::AdoptWorktree { .. }
        | Operation::Message { .. }
        | Operation::ReportReviewComment { .. } => {
            unreachable!("mutating tools are dispatched by call")
        }
        Operation::ReadSessionOutput { .. } => {
            unreachable!("read_session_output has its own handler, with a policy check")
        }
    }
}

/// What a caller may see and address (spec 1857, FR-015; spec 1945, FR-001): its own worktree, its
/// parent, its siblings and its direct children, by worktree ref, built on
/// [`neighbourhood`]: a worktree with no recorded parent is a child of `default` for this. `None`
/// is everything: a caller in `default`. A removed parent links no one, and a caller whose own
/// worktree is gone sees only itself. The project root is kept apart from the directory names, so
/// a worktree directory named `default` never grants the root (review A round 2, F1).
struct Scope {
    visible: Option<Visible>,
    /// The paths of the worktrees outside the scope, so an error that names the holder of a branch
    /// can leave out one the caller cannot see.
    hidden: Vec<PathBuf>,
}

/// A restricted [`Scope`]: whether the project root is in it, and the worktree directories that are.
struct Visible {
    root: bool,
    dirs: BTreeSet<String>,
}

impl Scope {
    /// Everything: for the row of what the caller itself just made or changed, which may be a
    /// child of a sibling, and so outside its scope.
    fn unrestricted() -> Self {
        Self {
            visible: None,
            hidden: Vec::new(),
        }
    }

    fn new(
        project: &ProjectSnapshot,
        parents: &BTreeMap<String, ParentView>,
        caller: SessionId,
    ) -> Self {
        let Some(own) = project
            .sessions
            .iter()
            .find(|s| s.id == caller)
            .and_then(|s| s.worktree_dir.as_deref())
        else {
            return Self::unrestricted();
        };
        let near = neighbourhood(&live_dirs(project), parents, Some(own));
        let mut set = BTreeSet::from([own.to_string()]);
        let mut root = false;
        match near.parent {
            Some(ParentSide::Known { root: true, .. }) => root = true,
            Some(ParentSide::Known { name, .. }) => {
                set.insert(name);
            }
            Some(ParentSide::Removed { .. }) | None => {}
        }
        set.extend(near.siblings);
        set.extend(near.children.into_iter().map(|c| c.name));
        let hidden = project
            .worktrees
            .iter()
            .filter(|wt| !set.contains(&wt.dir_name))
            .map(|wt| wt.path.clone())
            .collect();
        Self {
            visible: Some(Visible { root, dirs: set }),
            hidden,
        }
    }

    /// The project root, `default`.
    fn allows_root(&self) -> bool {
        self.visible.as_ref().is_none_or(|v| v.root)
    }

    /// The worktree in directory `dir`, whatever its name.
    fn allows_dir(&self, dir: &str) -> bool {
        self.visible.as_ref().is_none_or(|v| v.dirs.contains(dir))
    }

    /// The worktree `worktree` names: the ref `default` is the root.
    fn allows_ref(&self, worktree: &WorktreeRef) -> bool {
        match worktree {
            WorktreeRef::Default => self.allows_root(),
            WorktreeRef::Named(dir) => self.allows_dir(dir),
        }
    }

    /// The worktree session `worktree_dir` runs in (`None` is the root).
    fn allows_place(&self, worktree_dir: Option<&str>) -> bool {
        worktree_dir.map_or_else(|| self.allows_root(), |dir| self.allows_dir(dir))
    }

    /// [`BlockReason::explain`], without the holder when it is a worktree outside the scope
    /// (spec 1857, FR-015): the project's own root is `default`, which a restricted caller may not
    /// see either.
    fn explain(&self, reason: &BlockReason, branch: &str) -> String {
        let hidden = match reason {
            BlockReason::CheckedOutAt { path } => self.hidden.contains(path),
            BlockReason::CheckedOutInProjectRoot => !self.allows_root(),
            BlockReason::CheckedOutOutsideApp { .. } => false,
        };
        if hidden {
            format!("'{branch}' is already checked out in another worktree.")
        } else {
            reason.explain(branch)
        }
    }

    fn allows_session(&self, session: &SessionSummary) -> bool {
        self.allows_place(session.worktree_dir.as_deref())
    }

    /// `not_found`, worded as for a worktree that does not exist, outside the scope.
    fn worktree(&self, worktree: &WorktreeRef) -> Result<(), OpError> {
        if self.allows_ref(worktree) {
            Ok(())
        } else {
            Err(OpError::not_found(format!(
                "no worktree \"{}\" in this project",
                worktree.as_str()
            )))
        }
    }

    /// `not_found`, worded as for a session that does not exist, outside the scope.
    fn session(&self, session: &SessionSummary) -> Result<(), OpError> {
        if self.allows_session(session) {
            Ok(())
        } else {
            Err(OpError::not_found(format!(
                "no session {} in this project",
                session.id.0
            )))
        }
    }
}

/// The directory names of `project`'s live worktrees.
fn live_dirs(project: &ProjectSnapshot) -> BTreeSet<String> {
    project
        .worktrees
        .iter()
        .map(|wt| wt.dir_name.clone())
        .collect()
}

/// What `caller` may see and address in `project`. **Blocking.**
fn scope_of(state: &DaemonState, project: &ProjectSnapshot, caller: SessionId) -> Scope {
    Scope::new(project, &state.worktree_parent_views(&project.path), caller)
}

/// The caller as policy sees it, and its project. **Blocking.**
fn resolve_caller(
    state: &DaemonState,
    caller: SessionId,
) -> Result<(Caller, ProjectSnapshot), OpError> {
    let project = caller_project(state, caller)?;
    let me = project
        .sessions
        .iter()
        .find(|s| s.id == caller)
        .expect("caller_project found the caller in this project");
    let who = Caller {
        session: caller,
        project: project.path.clone(),
        location: match &me.worktree_dir {
            Some(dir) => SessionLocation::Worktree(dir.clone()),
            None => SessionLocation::Default,
        },
        provider: me.provider,
        role: state
            .session_standings(&project.path)
            .get(&caller)
            .map_or(micold_core::workspaces::depth::Role::Worker, |standing| {
                standing.role()
            }),
        rules: state
            .config_current()
            .map(|config| config.session.role_rules)
            .unwrap_or_default(),
    };
    Ok((who, project))
}

/// What policy says about `operation` from `who`: `None` to go ahead, `Some` to ask the user
/// first (FR-014), or the refusal that is the call's failure.
fn policy_for(who: &Caller, operation: &Operation) -> Result<Option<ConfirmedOp>, OpError> {
    warn_role_rows(who, operation);
    decided(policy::decide(who, operation, &TargetFacts::default()))
}

/// The gate's settings and what it reads (spec 2449), the one pair [`check_start_gate`] and
/// `start_capacity` both take, from the daemon's own readings (#2452).
fn start_gate_inputs(
    state: &DaemonState,
) -> (
    micold_core::sessions::start_gate::StartGate,
    micold_core::sessions::start_gate::Readings,
) {
    (
        crate::fleet::facts_readings::gate(state),
        crate::fleet::facts_readings::readings(state),
    )
}

/// The start gate and cap (spec 2449): refuse `no_capacity` when this daemon cannot hold one more
/// worker, or its memory or load is short; in `warn` mode only log it. Reads the daemon's own
/// cgroup through the sampler's last figures, the load and the live sessions, on every call.
/// `start_capacity` reads through the same [`start_gate_inputs`], so the refusal and the view
/// cannot disagree.
fn check_start_gate(state: &DaemonState, who: &Caller) -> Result<(), OpError> {
    use micold_core::sessions::start_gate as gate;
    let (settings, readings) = start_gate_inputs(state);
    // Sessions a tool creates are stored as workers (spec 2414).
    let Err(refusal) = gate::decide(
        &readings,
        &settings,
        micold_core::workspaces::depth::Role::Worker,
    ) else {
        return Ok(());
    };
    if settings.mode == micold_core::platform::mcp::policy::RuleMode::Warn {
        tracing::warn!(
            "start gate in warn mode, start allowed: session={} no_capacity: {}",
            who.session.0,
            refusal.reason
        );
        return Ok(());
    }
    Err(OpError::no_capacity(&refusal.reason))
}

/// `start_capacity` (spec 2449 FR-007, FR-008): the cap, the live counts, the free worker slots
/// and the verdict a worker start gets, from the readings a start is judged by. Read-only; the
/// mode is reported, and in `warn` mode `admit` is still the verdict, not what a start does.
fn start_capacity(state: &DaemonState) -> Value {
    use micold_core::sessions::start_gate as gate;
    let (settings, readings) = start_gate_inputs(state);
    let view = gate::capacity(
        &readings,
        &settings,
        micold_core::workspaces::depth::Role::Worker,
    );
    json!({
        "mode": settings.mode,
        "cap": view.cap,
        "live_workers": view.live_workers,
        "live_coordinators": view.live_coordinators,
        "free_workers": view.free_workers,
        "admit": view.verdict.is_ok(),
        "reason": view.verdict.as_ref().err().map(|refusal| refusal.reason.as_str()),
    })
}

/// Logs each role row (spec 2416) that only warns for this call: it goes through this release.
fn warn_role_rows(who: &Caller, operation: &Operation) {
    for row in policy::role_warnings(who, operation) {
        let line = format!(
            "role rule in warn mode, call allowed: session={} tool={} code={}: {}",
            who.session.0,
            operation.tool_name(),
            row.code(),
            row.reason()
        );
        tracing::warn!("{line}");
    }
}

/// A policy decision as a call's result.
fn decided(decision: PolicyDecision) -> Result<Option<ConfirmedOp>, OpError> {
    match decision {
        PolicyDecision::Proceed => Ok(None),
        PolicyDecision::Confirm(op) => Ok(Some(op)),
        PolicyDecision::Refuse(error) => Err(error),
    }
}

/// For a tool that never waits for a confirmation: an operation that would is refused as needing
/// it, rather than performed unasked.
fn unconfirmed(confirm: Option<ConfirmedOp>) -> Result<(), OpError> {
    match confirm {
        None => Ok(()),
        Some(_) => Err(OpError::new(
            ErrorCategory::NeedsConfirmation,
            "this operation needs the user's confirmation in an app window",
        )),
    }
}

/// [`policy_for`] for a tool that never waits for a confirmation.
fn check_policy(who: &Caller, operation: &Operation) -> Result<(), OpError> {
    unconfirmed(policy_for(who, operation)?)
}

/// The wire form of a confirmed operation, as the prompt names it.
fn wire_operation(op: ConfirmedOp) -> ConfirmOperation {
    match op {
        ConfirmedOp::DeleteWorktree {
            stop_sessions,
            delete_branch,
        } => ConfirmOperation::DeleteWorktree {
            stop_sessions,
            delete_branch,
        },
        ConfirmedOp::AdoptWorktree { dir_name, parent } => {
            ConfirmOperation::AdoptWorktree { dir_name, parent }
        }
        ConfirmedOp::DeleteSession => ConfirmOperation::DeleteSession,
        ConfirmedOp::StopSession => ConfirmOperation::StopSession,
        ConfirmedOp::InterruptSession => ConfirmOperation::InterruptSession,
        ConfirmedOp::CreateIssue => ConfirmOperation::CreateIssue,
        ConfirmedOp::CommentOnIssue => ConfirmOperation::CommentOnIssue,
    }
}

/// How a call asks for the user's confirmation (feature 034 FR-014; feature 2349).
struct Asking {
    /// Cancelled when the agent's connection closes.
    hangup: CancellationToken,
    /// The tool and its arguments, which a prompt's answer is bound to (FR-011).
    key: CallKey,
    /// The request this call repeats with `confirmation_id`, its id already checked.
    follow_up: Option<FollowUp>,
}

/// Ask the user, in every window, to allow `op` on `target` (FR-014), naming the calling session,
/// the operation and the target. `Ok` means allowed; every other answer is the call's failure. An
/// agent that hangs up while its first call waits abandons the request: the prompt is withdrawn
/// and nothing is done.
///
/// A follow-up opens no prompt: it gets the answer to the request it repeats (feature 2349,
/// FR-005 to FR-007). An allow is used only while `target` and `binding`, read for this call, are
/// still what the prompt was about; otherwise it is used up and the call fails `conflict` (FR-017,
/// FR-018). With `op` `None` the policy asks nothing now, and a follow-up's request is used by this
/// call.
#[allow(clippy::too_many_arguments)] // one confirmation: caller, target, binding and asking are all distinct inputs
async fn ask_user(
    state: &Arc<DaemonState>,
    asking: &Asking,
    who: &Caller,
    project: &ProjectSnapshot,
    op: Option<ConfirmedOp>,
    target: ConfirmTarget,
    target_label: String,
    binding: Binding,
    self_targeted: bool,
) -> Result<(), OpError> {
    let Some(op) = op else {
        if let Some(follow_up) = asking.follow_up {
            state.spend_confirmation(follow_up);
        }
        return Ok(());
    };
    if let Some(follow_up) = asking.follow_up {
        let (asked_target, asked_binding) = tokio::select! {
            biased; // an answer already given wins over a hangup in the same poll (#2466)
            answer = state.follow_up(follow_up) => answer?,
            () = asking.hangup.cancelled() => return ConfirmOutcome::Abandoned.into_result(),
        };
        if asked_target != target || !asked_binding.holds(&binding) {
            return Err(asked_binding.changed());
        }
        return Ok(());
    }
    let caller_label = project
        .sessions
        .iter()
        .find(|s| s.id == who.session)
        .map(|s| s.title.display().to_string())
        .unwrap_or_default();
    let loss = match &binding {
        Binding::Loss(loss) => Some(loss.clone()),
        _ => None,
    };
    let request = ConfirmRequest {
        project: project.path.clone(),
        caller: who.session,
        caller_label,
        operation: wire_operation(op),
        target,
        target_label,
        loss,
        self_targeted,
    };
    unless_hung_up(state.confirm(request, asking.key, binding), &asking.hangup)
        .await
        .into_result()
}

/// The user's answer to `confirm`, or [`ConfirmOutcome::Abandoned`] when the agent hangs up first.
/// An answer already given wins over a hangup seen in the same poll: the user accepted before the
/// agent left, so the accepted operation runs (#2466). Unbiased, `select!` picks either at random.
async fn unless_hung_up(
    confirm: impl std::future::Future<Output = ConfirmOutcome>,
    hangup: &CancellationToken,
) -> ConfirmOutcome {
    tokio::select! {
        biased;
        outcome = confirm => outcome,
        () = hangup.cancelled() => ConfirmOutcome::Abandoned,
    }
}

/// The caller, its project, and `session` in it (`not_found` outside it). **Blocking.**
fn resolve_session_target(
    state: &DaemonState,
    caller: SessionId,
    session: SessionId,
) -> Result<(Caller, ProjectSnapshot, SessionSummary), OpError> {
    let (who, project) = resolve_caller(state, caller)?;
    let target = project
        .sessions
        .iter()
        .find(|s| s.id == session)
        .cloned()
        .ok_or_else(|| OpError::not_found(format!("no session {} in this project", session.0)))?;
    scope_of(state, &project, caller).session(&target)?;
    Ok((who, project, target))
}

/// [`resolve_session_target`] for a tool's `target`, off the async thread.
async fn session_target(
    state: &Arc<DaemonState>,
    caller: SessionId,
    target: SessionRef,
) -> Result<(SessionId, Caller, ProjectSnapshot, SessionSummary), OpError> {
    let session = SessionId::from_uuid(target.0);
    let st = Arc::clone(state);
    let (who, project, summary) =
        blocking(move || resolve_session_target(&st, caller, session)).await?;
    Ok((session, who, project, summary))
}

/// Ask the user to allow the operation policy named, when it named one, on the session `summary`,
/// the allow bound to `binding` ([`ask_user`]).
async fn confirm_session_op(
    state: &Arc<DaemonState>,
    asking: &Asking,
    who: &Caller,
    project: &ProjectSnapshot,
    summary: &SessionSummary,
    confirm: Option<ConfirmedOp>,
    binding: Binding,
) -> Result<(), OpError> {
    let label = summary.title.display().to_string();
    ask_user(
        state,
        asking,
        who,
        project,
        confirm,
        ConfirmTarget::Session(summary.id),
        label,
        binding,
        false,
    )
    .await
}

/// `get_session`'s row for `session`, off the async thread.
async fn session_row_now(
    state: &Arc<DaemonState>,
    caller: SessionId,
    session: SessionId,
) -> Result<Value, OpError> {
    let st = Arc::clone(state);
    blocking(move || {
        let project = caller_project(&st, caller)?;
        let modes = st.session_modes(&project.path);
        let skips = st.resume_skips(&project.path);
        let parents = st.worktree_parent_views(&project.path);
        let scope = Scope::new(&project, &parents, caller);
        Context {
            caller: Some(caller),
            project: &project,
            modes: &modes,
            resume_skips: &skips,
            parents: &parents,
            scope: &scope,
            standings: &Standings::of(&st, &project.path),
        }
        .get_session(session)
    })
    .await
}

/// `stop_session` and `delete_session` (contracts/mcp-tools.md): scope, then policy, then (stop
/// only) the no-op for a session with no process (FR-012a), then the user's confirmation, then
/// the sidebar's own stop or delete. An omitted id or the caller's own is the caller itself
/// (#1602, FR-011): the result is returned first and the action is deferred (FR-003).
async fn session_lifecycle(
    state: &Arc<DaemonState>,
    caller: SessionId,
    target: Option<SessionRef>,
    delete: bool,
    asking: &Asking,
) -> Result<(Value, Option<Deferred>), OpError> {
    let target = target.unwrap_or(SessionRef(caller.0));
    let (session, who, project, summary) = session_target(state, caller, target).await?;
    let operation = if delete {
        Operation::DeleteSession {
            session: Some(target),
        }
    } else {
        Operation::StopSession {
            session: Some(target),
        }
    };
    let confirm = policy_for(&who, &operation)?;
    let own = policy::is_self_targeted(&who, &operation);
    if !delete && !state.session_has_process(session) {
        // Nothing to stop: a follow-up's request is used by this call, and its prompt withdrawn.
        if let Some(follow_up) = asking.follow_up {
            state.spend_confirmation(follow_up);
        }
        return Ok((
            json!({ "lifecycle": lifecycle_name(&summary.lifecycle) }),
            None,
        ));
    }
    let label = summary.title.display().to_string();
    ask_user(
        state,
        asking,
        &who,
        &project,
        confirm,
        ConfirmTarget::Session(summary.id),
        label,
        Binding::None,
        own,
    )
    .await?;
    if own {
        let label = summary.title.display().to_string();
        let later = if delete {
            Deferred::DeleteSession {
                caller,
                project: project.path.clone(),
                label,
            }
        } else {
            Deferred::StopSession {
                caller,
                project: project.path.clone(),
                label,
            }
        };
        return Ok((json!({ "scheduled": true }), Some(later)));
    }
    let value = if delete {
        perform_delete_session(state, session).await?
    } else {
        perform_stop_session(state, session).await?
    };
    Ok((value, None))
}

/// The sidebar's own stop: processes end, the record is `Idle` in every window, and the
/// conversation stays resumable (US3 s2).
async fn perform_stop_session(
    state: &Arc<DaemonState>,
    session: SessionId,
) -> Result<Value, OpError> {
    let st = Arc::clone(state);
    if !blocking(move || Ok(st.stop_session(session))).await? {
        return Err(OpError::not_found(format!(
            "session {} was deleted while waiting for confirmation",
            session.0
        )));
    }
    Ok(json!({ "lifecycle": "idle" }))
}

/// `interrupt_session` (contracts/mcp-tools.md): scope, then policy (a session may not interrupt
/// itself, FR-015), then the conflict for a session that is not running (FR-012a), then the
/// user's confirmation, then `Ctrl-C` (`0x03`) typed into its primary terminal, as the sidebar's
/// interrupt does. The session keeps running (US3 s2).
async fn interrupt_session(
    state: &Arc<DaemonState>,
    caller: SessionId,
    target: SessionRef,
    asking: &Asking,
) -> Result<Value, OpError> {
    let (session, who, project, summary) = session_target(state, caller, target).await?;
    let confirm = policy_for(&who, &Operation::InterruptSession { session: target })?;
    let not_running = || {
        OpError::new(
            ErrorCategory::Conflict,
            format!(
                "session {} is not running, so there is nothing to interrupt",
                session.0
            ),
        )
    };
    if summary.lifecycle != WireLifecycle::Running {
        return Err(not_running());
    }
    if state.session_kind(session) == Some(SessionKind::Structured) {
        // A structured session has no terminal: its open turn is interrupted with the CLI's
        // `interrupt` request, as the transcript's stop button does (#2225 D23).
        if !state.structured_running(session) {
            return Err(not_running());
        }
        let no_turn = || {
            OpError::new(
                ErrorCategory::Conflict,
                format!(
                    "session {} has no turn in progress, so there is nothing to interrupt",
                    session.0
                ),
            )
        };
        // Refused before anyone is asked; the process and turn the user is asked about are the
        // ones interrupted, as the terminal path binds its process.
        let asked_about = state.open_turn(session).ok_or_else(no_turn)?;
        confirm_session_op(
            state,
            asking,
            &who,
            &project,
            &summary,
            confirm,
            Binding::Turn(asked_about),
        )
        .await?;
        let pending = state
            .ask_open_turn_interrupt(session, asked_about)
            .ok_or_else(no_turn)?;
        tokio::spawn(crate::sessions::input_driver::interrupt(
            Arc::clone(state),
            pending,
        ));
        return Ok(json!({}));
    }
    // The process the user is asked about: a restart while the prompt waits is another process,
    // and the approval does not carry over to it.
    let asked_about = state.primary_pty(session).ok_or_else(not_running)?;
    confirm_session_op(
        state,
        asking,
        &who,
        &project,
        &summary,
        confirm,
        Binding::Process(Arc::downgrade(&asked_about)),
    )
    .await?;
    let pty = state.primary_pty(session).ok_or_else(not_running)?;
    if !Arc::ptr_eq(&pty, &asked_about) {
        return Err(not_running());
    }
    pty.write_input(&[0x03])
        .map_err(|e| OpError::service_error(format!("could not type the interrupt: {e}")))?;
    Ok(json!({}))
}

/// The sidebar's own delete: the record is archived, its processes end, its credential is
/// revoked, and every window is told.
async fn perform_delete_session(
    state: &Arc<DaemonState>,
    session: SessionId,
) -> Result<Value, OpError> {
    let st = Arc::clone(state);
    let (owner, _) = blocking(move || {
        st.delete_session(session)
            .map_err(|e| OpError::service_error(format!("could not delete the session: {e}")))
    })
    .await?;
    if owner.is_none() {
        return Err(OpError::not_found(format!(
            "session {} was deleted while waiting for confirmation",
            session.0
        )));
    }
    state.broadcast_catalog();
    Ok(json!({}))
}

/// `delete_worktree` (contracts/mcp-tools.md): scope, then policy (the caller's own worktree,
/// FR-015), then the live-session conflict unless
/// `stop_sessions` (US3 s3), then the user's confirmation, then the sidebar's own delete.
async fn delete_worktree(
    state: &Arc<DaemonState>,
    caller: SessionId,
    worktree: WorktreeRef,
    stop_sessions: bool,
    delete_branch: bool,
    asking: &Asking,
) -> Result<(Value, Option<Deferred>), OpError> {
    let WorktreeRef::Named(dir_name) = worktree.clone() else {
        return Err(OpError::invalid_input(
            "\"default\" is the project root, not a worktree; it cannot be deleted",
        ));
    };
    let st = Arc::clone(state);
    let name = dir_name.clone();
    let (who, project, wt) = blocking(move || {
        let (who, project) = resolve_caller(&st, caller)?;
        scope_of(&st, &project, caller).worktree(&WorktreeRef::Named(name.clone()))?;
        let wt = project
            .worktrees
            .iter()
            .find(|wt| wt.dir_name == name)
            .cloned()
            .ok_or_else(|| OpError::not_found(format!("no worktree \"{name}\" in this project")))?;
        Ok((who, project, wt))
    })
    .await?;
    let operation = Operation::DeleteWorktree {
        worktree,
        stop_sessions,
        delete_branch,
    };
    let confirm = policy_for(&who, &operation)?;
    let own = policy::is_self_targeted(&who, &operation);
    let live = state.worktree_live_sessions(&project.path, &dir_name);
    if !live.is_empty() && !stop_sessions {
        let mut error = live_sessions_conflict(&project, &dir_name, &live);
        if own {
            error
                .message
                .push_str(" (your own session is one of them: pass stop_sessions: true)");
        }
        return Err(error);
    }
    // What the delete would lose is read only when the user is asked, or a follow-up's allow is
    // re-checked against it (FR-017).
    let binding = match confirm {
        Some(_) => Binding::Loss(worktree_loss(wt.path.clone()).await),
        None => Binding::None,
    };
    ask_user(
        state,
        asking,
        &who,
        &project,
        confirm,
        ConfirmTarget::Worktree {
            dir_name: dir_name.clone(),
        },
        wt.display_name.clone(),
        binding,
        own,
    )
    .await?;
    // The caller is a session of this worktree: answer first, and let the connection handler end
    // it afterwards (FR-003).
    if own {
        let value = json!({
            "scheduled": true,
            "removed": dir_name,
            "directory": native(&wt.path),
            "branch_will_be_deleted": delete_branch && wt.branch.is_some(),
        });
        let later = Deferred::DeleteWorktree {
            caller,
            project: project.path.clone(),
            dir_name,
            delete_branch,
            label: wt.display_name.clone(),
        };
        return Ok((value, Some(later)));
    }
    match ops::delete_worktree(
        state,
        project.path.clone(),
        dir_name.clone(),
        stop_sessions,
        delete_branch,
    )
    .await
    {
        Ok(deleted) => Ok((
            json!({
                "removed": dir_name,
                "branch_deleted": delete_branch && wt.branch.is_some() && !deleted.branch_delete_failed,
                "leftovers": deleted
                    .leftovers
                    .iter()
                    .map(|l| native(&l.path))
                    .collect::<Vec<_>>(),
            }),
            None,
        )),
        Err(ops::DeleteFailure::LiveSessions(live)) => {
            Err(live_sessions_conflict(&project, &dir_name, &live))
        }
        Err(ops::DeleteFailure::NotARepository) => Err(OpError::invalid_input(
            "this project is not a git repository, so it has no worktrees",
        )),
        Err(ops::DeleteFailure::Git(e)) => Err(OpError::service_error(format!(
            "git failed to remove the worktree: {e}"
        ))),
        Err(ops::DeleteFailure::Task(e)) => Err(OpError::service_error(format!(
            "the worktree delete failed: {e}"
        ))),
    }
}

/// What deleting the worktree at `path` would lose, read when the prompt opens (FR-006). A git
/// that cannot be read gives an `unreadable` summary: the user may still decide.
async fn worktree_loss(path: std::path::PathBuf) -> LossSummary {
    let read = tokio::task::spawn_blocking(move || GitCli::new().worktree_loss(&path)).await;
    match read {
        Ok(Ok(loss)) => LossSummary::bounded(loss),
        Ok(Err(e)) => {
            tracing::warn!(error = %e, "could not read what a worktree delete would lose");
            LossSummary::unreadable()
        }
        Err(_) => LossSummary::unreadable(),
    }
}

/// The refusal for a worktree whose sessions are live, naming each (US3 s3).
fn live_sessions_conflict(
    project: &ProjectSnapshot,
    dir_name: &str,
    live: &[SessionId],
) -> OpError {
    let names: Vec<String> = live
        .iter()
        .map(|id| {
            let label = project
                .sessions
                .iter()
                .find(|s| s.id == *id)
                .map(|s| s.title.display().to_string())
                .unwrap_or_default();
            format!("\"{label}\" ({})", id.0)
        })
        .collect();
    OpError::new(
        ErrorCategory::Conflict,
        format!(
            "worktree \"{dir_name}\" has live sessions: {}; stop them first or pass stop_sessions: true",
            names.join(", ")
        ),
    )
}

/// What a successful `create_worktree` tells the agent to do next (FR-010).
const WORKTREE_NEXT_STEP: &str = "Do not work in this worktree from this session. Hand the work to a dedicated session with create_session for this worktree.";

/// `create_worktree` (contracts/mcp-tools.md, 550 contracts/create-worktree-tool.md): a literal
/// branch, or the form's derived inputs. A success carries the hand-off in `next_step`.
async fn create_worktree(
    state: &Arc<DaemonState>,
    caller: SessionId,
    request: CreateWorktreeRequest,
    asked: tokio::time::Instant,
) -> Result<Value, OpError> {
    let mut row = create_worktree_row(state, caller, request, asked).await?;
    if let Some(row) = row.as_object_mut() {
        row.insert("next_step".into(), WORKTREE_NEXT_STEP.into());
    }
    Ok(row)
}

async fn create_worktree_row(
    state: &Arc<DaemonState>,
    caller: SessionId,
    request: CreateWorktreeRequest,
    asked: tokio::time::Instant,
) -> Result<Value, OpError> {
    match request {
        CreateWorktreeRequest::Literal {
            branch,
            name,
            mode,
            start,
            parent,
        } => create_literal_worktree(state, caller, branch, name, mode, start, parent, asked).await,
        derived @ CreateWorktreeRequest::Derived { .. } => {
            create_derived_worktree(state, caller, derived, asked).await
        }
    }
}

/// A derived request: policy, then the form's `naming::derive` (its error text is the refusal),
/// git's ref check, a branch that is free, and the form's own create (FR-003, FR-004, FR-014).
async fn create_derived_worktree(
    state: &Arc<DaemonState>,
    caller: SessionId,
    request: CreateWorktreeRequest,
    asked: tokio::time::Instant,
) -> Result<Value, OpError> {
    let st = Arc::clone(state);
    let (who, project, scope) = blocking(move || {
        let (who, project) = resolve_caller(&st, caller)?;
        let scope = scope_of(&st, &project, caller);
        Ok((who, project, scope))
    })
    .await?;
    let parent = parent_choice(&who, &project, &scope, request.parent())?;
    let parent = admit(state, &project.path, parent, None)?;
    let Some((repo, true)) = state.project_repo(&project.path) else {
        return Err(OpError::invalid_input(
            "this project is not a git repository, so it has no worktrees",
        ));
    };
    check_policy(&who, &Operation::CreateWorktree(request.clone()))?;

    let from = caller_cwd(&project, caller);
    let (naming, details) = resolve_naming(state, &project, &from, &repo, &request).await?;
    let names = naming::derive(&naming).map_err(|e| OpError::invalid_input(e.to_string()))?;
    let checked = names.branch.clone();
    let probe_repo = repo.clone();
    blocking(move || {
        GitCli::new()
            .check_branch_name(&repo, &checked)
            .map_err(|e| OpError::invalid_input(e.to_string()))
    })
    .await?;

    match ops::branch_situation(state, &project.path, &names).await {
        Some(Ok(BranchSituation::Free)) => {}
        Some(Ok(situation)) => {
            let probed = names.branch.clone();
            let branch_taken = match situation {
                BranchSituation::DirectoryTaken { .. } => {
                    blocking(move || {
                        GitCli::new()
                            .branch_exists(&probe_repo, &probed)
                            .map_err(|e| {
                                OpError::service_error(format!("could not check the branch: {e}"))
                            })
                    })
                    .await?
                }
                _ => true,
            };
            return Err(OpError::new(
                ErrorCategory::Conflict,
                describe_derived_collision(&scope, &names.branch, &situation, branch_taken),
            ));
        }
        Some(Err(e)) => {
            return Err(OpError::service_error(format!(
                "could not check the branch: {e}"
            )))
        }
        None => {
            return Err(OpError::invalid_input(
                "this project is not a git repository, so it has no worktrees",
            ))
        }
    }

    let started = create_with_optional_session(
        state,
        caller,
        &who,
        &scope,
        &project.path,
        &from,
        names.clone(),
        CreateMode::NewBranch,
        request.start(),
        parent.as_ref(),
        asked,
    )
    .await?;

    let mut row = worktree_row(state, caller, names.dir_name.clone()).await?;
    merge_session_reply(&mut row, started);
    if let Some(row) = row.as_object_mut() {
        row.insert("branch".into(), names.branch.into());
        row.insert("directory".into(), names.dir_name.into());
        if let Some(type_) = naming.type_ {
            row.insert("type".into(), type_.as_str().into());
        }
        let ticket = naming.ticket.as_deref().map(naming::slugify);
        if let Some(ticket) = ticket.filter(|t| !t.is_empty()) {
            row.insert("ticket".into(), ticket.into());
        }
    }
    if let Some(details) = details {
        let issue = details.finish().await;
        if let Some(row) = row.as_object_mut() {
            row.insert("issue".into(), issue);
        }
    }
    Ok(row)
}

/// How much earlier than the bound the read itself must end, so that a read whose last run is cut
/// at its own deadline still returns what it read before [`PendingDetails::finish`] stops waiting:
/// a run's overrun past its deadline, and time to parse (review A M1, finding 1).
const DETAILS_MARGIN: std::time::Duration = micold_core::platform::process::RUN_OVERRUN
    .saturating_add(std::time::Duration::from_millis(200));

/// An issue's details read started beside the lookup (837 contracts/tool-result.md "Timing").
struct PendingDetails {
    handle: tokio::task::JoinHandle<Result<IssueDetails, IssueLoadError>>,
    started: tokio::time::Instant,
    bound: std::time::Duration,
    number: u32,
    repo: GithubRepo,
}

impl PendingDetails {
    /// Start reading issue `number`'s details on the blocking pool, due `bound` from now.
    fn start(
        lookup: Arc<dyn IssueLookup>,
        repo: GithubRepo,
        number: u32,
        bound: std::time::Duration,
    ) -> Self {
        let deadline = std::time::Instant::now() + bound.saturating_sub(DETAILS_MARGIN);
        let read_repo = repo.clone();
        Self {
            handle: tokio::task::spawn_blocking(move || {
                lookup.read_details(&read_repo, number, deadline)
            }),
            started: tokio::time::Instant::now(),
            bound,
            number,
            repo,
        }
    }

    /// The result's `issue` object: the details, or the one sentence of a failed read. It waits
    /// at most what is left of the bound (FR-011); a read still running then is the timeout 550's
    /// lookup reports, whose words name the production bound whatever a test set (T029). The read
    /// ends [`DETAILS_MARGIN`] before the bound, so a read cut at its own deadline still wins.
    async fn finish(self) -> Value {
        let left = self.bound.saturating_sub(self.started.elapsed());
        let result = match tokio::time::timeout(left, self.handle).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(IssueLoadError::Other(
                "the details read failed unexpectedly".into(),
            )),
            Err(_) => Err(IssueLoadError::TimedOut),
        };
        match result {
            Ok(mut details) => {
                details.number = u64::from(self.number);
                details.to_json()
            }
            Err(error) => details_error_json(u64::from(self.number), &error, &self.repo),
        }
    }
}

/// The form's inputs of a derived request. With `github_issue` the issue fills them as the form's
/// pick does and the explicit values replace its (550 FR-005, FR-006); without it nothing leaves
/// the machine (FR-008). The remote is read and `gh` run on the blocking pool, after the policy
/// check.
async fn resolve_naming(
    state: &Arc<DaemonState>,
    project: &ProjectSnapshot,
    from: &Path,
    repo: &Path,
    request: &CreateWorktreeRequest,
) -> Result<(naming::WorktreeNaming, Option<PendingDetails>), OpError> {
    let explicit = request.naming().expect("a derived request has form inputs");
    let CreateWorktreeRequest::Derived {
        github_issue: Some(number),
        type_,
        ticket,
        name,
        ..
    } = request
    else {
        return Ok((explicit, None));
    };
    let number = *number;
    // 1102 FR-010: refused before the remote is read or any request is made.
    // #2341 FR-010: the project's held tracker decides, then this daemon's own switch (FR-013).
    let held = state
        .github_issues_for(&project.path)
        .map_err(|off| OpError::invalid_input(off.message()))?;

    let (st, repo) = (Arc::clone(state), repo.to_path_buf());
    let github = blocking(move || {
        if let Some(repository) = held {
            return Ok(repository);
        }
        let raw = GitCli::new()
            .remote_list(&repo)
            .map_err(|e| OpError::service_error(format!("could not read the remotes: {e}")))?;
        match choose_remote(&st.resolve_ssh_aliases(parse_remote_list(&raw))) {
            RemoteChoice::Github { repo, .. } => Ok(repo),
            RemoteChoice::NoGithubRemote => Err(OpError::invalid_input(
                "This repository has no GitHub remote.",
            )),
        }
    })
    .await?;

    // BUG-2222: read with the project token of the caller's location, when it holds one.
    let identity = project.identity.as_str().to_owned();
    let (st, project, from) = (Arc::clone(state), project.path.clone(), from.to_path_buf());
    let (lookup, mapping, tasked) = blocking(move || {
        let tasked = st.task_at(&from).is_some();
        Ok((
            st.issue_lookup_at(&project, &from),
            st.label_mapping(),
            tasked,
        ))
    })
    .await?;
    // The details are read beside the lookup and the create, and awaited last (837 FR-011).
    let details = lookup.as_ref().map(|lookup| {
        PendingDetails::start(
            Arc::clone(lookup),
            github.clone(),
            number,
            state.details_bound(),
        )
    });
    let lookup_repo = github.clone();
    let result = blocking(move || {
        Ok(match lookup {
            Some(lookup) => lookup.read_issue(&lookup_repo, number),
            None => Err(IssueLookupError::Load(IssueLoadError::ToolMissing)),
        })
    })
    .await?;
    let issue = result.map_err(|e| {
        let message = e.message(&github, number);
        // An orchestrator's daemon has no GitHub sign-in of its own: the project's token is
        // handed to the task of its caller's location, and none reached it (BUG-2222). A caller
        // with no task was handed nothing, and gets `gh`'s own words (review A nit 10).
        if tasked
            && matches!(
                e,
                IssueLookupError::Load(IssueLoadError::NotSignedIn | IssueLoadError::ToolMissing)
            )
        {
            return OpError::service_error(format!(
                "Couldn't read issues: no GitHub token reached this session for project \
                 {identity}; map a token to the project in the orchestrator's settings"
            ));
        }
        match e {
            IssueLookupError::NotOpenIssue { .. } => OpError::invalid_input(message),
            IssueLookupError::Load(_) => OpError::service_error(message),
        }
    })?;
    let naming = naming::naming_for_issue(&issue.into_issue(), &mapping).overridden_by(
        *type_,
        ticket.clone(),
        name.clone(),
    );
    Ok((naming, details))
}

/// A literal branch: scope, then the naming rules and git's ref check, then policy, then
/// the dialog's pre-flight, then the dialog's own create (FR-009).
#[allow(clippy::too_many_arguments)]
async fn create_literal_worktree(
    state: &Arc<DaemonState>,
    caller: SessionId,
    branch: String,
    name: Option<String>,
    mode: CreateMode,
    start: Option<StartSession>,
    parent: Option<WorktreeRef>,
    asked: tokio::time::Instant,
) -> Result<Value, OpError> {
    let st = Arc::clone(state);
    let (who, project, scope) = blocking(move || {
        let (who, project) = resolve_caller(&st, caller)?;
        let scope = scope_of(&st, &project, caller);
        Ok((who, project, scope))
    })
    .await?;
    // The parent as the agent passed it, for the role row on an explicit parent (spec 2416).
    let named_parent = parent.clone();
    let parent = parent_choice(&who, &project, &scope, parent.as_ref())?;
    let dir_name = match &name {
        Some(name) => checked_dir_name(name)?,
        None => {
            let derived = naming::dir_name_from_branch(&branch);
            if derived.is_empty() {
                return Err(OpError::invalid_input(
                    NamingError::EmptyNameAfterSlug.to_string(),
                ));
            }
            derived
        }
    };
    let parent = admit(state, &project.path, parent, Some(&dir_name))?;
    let Some((repo, true)) = state.project_repo(&project.path) else {
        return Err(OpError::invalid_input(
            "this project is not a git repository, so it has no worktrees",
        ));
    };

    let checked = branch.clone();
    blocking(move || {
        GitCli::new()
            .check_branch_name(&repo, &checked)
            .map_err(|e| OpError::invalid_input(e.to_string()))
    })
    .await?;

    check_policy(
        &who,
        &Operation::CreateWorktree(CreateWorktreeRequest::Literal {
            branch: branch.clone(),
            name,
            mode: mode.clone(),
            start: start.clone(),
            parent: named_parent,
        }),
    )?;

    let names = DerivedNames {
        dir_name: dir_name.clone(),
        branch: branch.clone(),
    };
    match ops::branch_situation(state, &project.path, &names).await {
        Some(Ok(situation)) if mode.is_compatible_with(&situation) => {}
        Some(Ok(situation)) => {
            return Err(OpError::new(
                ErrorCategory::Conflict,
                describe_situation(&scope, &branch, &situation),
            ))
        }
        Some(Err(e)) => {
            return Err(OpError::service_error(format!(
                "could not check the branch: {e}"
            )))
        }
        None => {
            return Err(OpError::invalid_input(
                "this project is not a git repository, so it has no worktrees",
            ))
        }
    }

    let started = create_with_optional_session(
        state,
        caller,
        &who,
        &scope,
        &project.path,
        &caller_cwd(&project, caller),
        names,
        mode,
        start.as_ref(),
        parent.as_ref(),
        asked,
    )
    .await?;

    let mut row = worktree_row(state, caller, dir_name).await?;
    merge_session_reply(&mut row, started);
    Ok(row)
}

/// The `depth_limit` of a worktree whose parent was adopted while git created it (spec 1857 FR-018).
fn created_too_deep(refusal: micold_core::workspaces::depth::DepthRefusal) -> OpError {
    OpError::new(ErrorCategory::DepthLimit, refusal.message())
}

/// Create the worktree and, when the call defined a session (feature 776, FR-006), its one session
/// with it; the session's `create_session` reply is returned, with the result's `setup` (feature
/// 1289, contract C4) in either case. Policy is checked for the session as
/// `create_session` would, before anything exists; a missing CLI fails before the worktree does.
#[allow(clippy::too_many_arguments)]
async fn create_with_optional_session(
    state: &Arc<DaemonState>,
    caller: SessionId,
    who: &Caller,
    scope: &Scope,
    project: &Path,
    from: &Path,
    names: DerivedNames,
    mode: CreateMode,
    start: Option<&StartSession>,
    parent: Option<&Placement>,
    asked: tokio::time::Instant,
) -> Result<Option<Value>, OpError> {
    let _shared = SharedTask::new(
        state,
        from,
        crate::coordination::work_orders::location_cwd(project, &names.dir_name),
    );
    let Some(start) = start else {
        let dir_name = names.dir_name.clone();
        let setup = ops::create_worktree(state, project.to_path_buf(), names, mode, None)
            .await
            .map_err(|failure| create_failure(scope, failure))?;
        // The depth limit counts from the link (spec 2286): a link asked for must be recorded,
        // as in the path that starts a session.
        match parent {
            Some(_) => state
                .try_record_worktree_parent(project, &dir_name, parent)
                .map_err(|e| {
                    OpError::service_error(format!(
                        "worktree \"{dir_name}\" was created, but its parent link could not be \
                         recorded: {e}; delete it, or retry under another name"
                    ))
                })?
                .map_err(created_too_deep)?,
            None => state.record_worktree_parent(project, &dir_name, None),
        }
        return Ok(Some(serde_json::json!({ "setup": setup_word(setup) })));
    };
    let cli = start.ai_cli.unwrap_or(DEFAULT_AI_CLI);
    check_policy(
        who,
        &Operation::CreateSession {
            worktree: WorktreeRef::Named(names.dir_name.clone()),
            ai_cli: Some(cli),
            prompt: None,
            additional: micold_core::sessions::occupancy::Additional::No,
            parameters: Default::default(),
        },
    )?;
    check_start_gate(state, who)?;
    // Before the worktree exists, so a refused call leaves none (FR-007).
    check_structured_mode(cli, &start.parameters)?;
    let prompt = first_prompt_for(
        state,
        project,
        &names.dir_name,
        &names.branch,
        start.prompt.clone(),
    )
    .await;
    let first = prompt.as_deref().map(|text| ops::FirstPrompt {
        text,
        asked,
        // A terminal without bracketed paste still gets the prompt, as one plain submission.
        require_bracketed: false,
    });
    let created = ops::create_worktree_with_session(
        state,
        project.to_path_buf(),
        names,
        mode,
        None,
        ops::StartDefinition {
            cli,
            prompt: first,
            parent,
            parameters: Some(&start.parameters),
        },
    )
    .await;
    let (session, typed, setup) = created.map_err(|failure| match failure {
        ops::WorktreeStartFailure::CliUnavailable(why) => OpError::service_error(why),
        ops::WorktreeStartFailure::Create(failure) => create_failure(scope, failure),
        ops::WorktreeStartFailure::Link { dir_name, error } => OpError::service_error(format!(
            "worktree \"{dir_name}\" was created, but its parent link could not be recorded: \
             {error}; it has no session, and create_session starts one"
        )),
        ops::WorktreeStartFailure::TooDeep { refusal, .. } => created_too_deep(refusal),
        ops::WorktreeStartFailure::Session { dir_name, error } => OpError::service_error(format!(
            "worktree \"{dir_name}\" was created, but its session could not be: {error}; it has \
             no session, and create_session starts one"
        )),
    })?;
    let mut reply = session_reply(
        state,
        caller,
        session,
        cli,
        prompt.is_some(),
        typed,
        &start.parameters,
    )
    .await?;
    if let Some(fields) = reply.as_object_mut() {
        fields.insert("setup".into(), setup_word(setup).into());
    }
    Ok(Some(reply))
}

/// The `create_worktree` result's `setup` (feature 1289, contract C4). Nothing waits for setup,
/// and a create never fails because of it (FR-013).
fn setup_word(setup: SetupStart) -> &'static str {
    match setup {
        SetupStart::Started(_) => "started",
        SetupStart::NotConfigured => "none",
        SetupStart::Busy => "already running",
    }
}

/// The first prompt a new session in worktree `dir_name` gets (1161 FR-008, FR-009, R8): a
/// non-blank `explicit` prompt as it is, the template not even parsed; otherwise the default
/// template rendered against the worktree's facts. A blank template, one that does not parse or
/// one that renders blank leaves `explicit` as it came, so the call is as it was before the
/// template existed (SC-003, FR-012).
async fn first_prompt_for(
    state: &Arc<DaemonState>,
    project: &Path,
    dir_name: &str,
    branch: &str,
    explicit: Option<String>,
) -> Option<String> {
    if explicit
        .as_deref()
        .is_some_and(|text| !text.trim().is_empty())
    {
        return explicit;
    }
    let st = Arc::clone(state);
    let template = tokio::task::spawn_blocking(move || st.default_prompt_template())
        .await
        .unwrap_or_default();
    let Ok(template) = PromptTemplate::parse(&template) else {
        return explicit;
    };
    let facts = ops::prompt_facts(state, project, dir_name, branch).await;
    template.render(&facts).or(explicit)
}

/// Add a session's `create_session` reply fields to a worktree row.
fn merge_session_reply(row: &mut Value, reply: Option<Value>) {
    if let (Some(row), Some(Value::Object(fields))) = (row.as_object_mut(), reply) {
        row.extend(fields);
    }
}

/// The `list_worktrees` row of worktree `dir_name`, as it is now, after a change to it. A row
/// missing then is the service's fault: the change was made.
async fn worktree_row(
    state: &Arc<DaemonState>,
    caller: SessionId,
    dir_name: String,
) -> Result<Value, OpError> {
    let st = Arc::clone(state);
    blocking(move || {
        let project = caller_project(&st, caller)?;
        let modes = st.session_modes(&project.path);
        let skips = st.resume_skips(&project.path);
        let parents = st.worktree_parent_views(&project.path);
        let context = Context {
            caller: Some(caller),
            project: &project,
            modes: &modes,
            resume_skips: &skips,
            parents: &parents,
            scope: &Scope::unrestricted(),
            standings: &Standings::of(&st, &project.path),
        };
        context
            .worktree_rows()
            .into_iter()
            .find(|row| row["ref"] == dir_name.as_str())
            .ok_or_else(|| {
                OpError::service_error(format!(
                    "worktree \"{dir_name}\" was changed but is no longer in the catalog"
                ))
            })
    })
    .await
}

/// `rename_worktree` (contracts/mcp-tools.md): scope, then policy, then the sidebar's own
/// rename, which every window receives (FR-009, SC-003). The name was checked and trimmed by
/// `parse_call`, as the rename dialog does.
async fn rename_worktree(
    state: &Arc<DaemonState>,
    caller: SessionId,
    worktree: WorktreeRef,
    display_name: String,
) -> Result<Value, OpError> {
    let WorktreeRef::Named(dir_name) = worktree.clone() else {
        return Err(OpError::invalid_input(
            micold_core::sessions::naming::ROOT_NOT_RENAMABLE,
        ));
    };
    let st = Arc::clone(state);
    let name = dir_name.clone();
    let (who, project) = blocking(move || {
        let (who, project) = resolve_caller(&st, caller)?;
        scope_of(&st, &project, caller).worktree(&WorktreeRef::Named(name.clone()))?;
        if !project.worktrees.iter().any(|wt| wt.dir_name == name) {
            return Err(OpError::not_found(format!(
                "no worktree \"{name}\" in this project"
            )));
        }
        Ok((who, project))
    })
    .await?;
    check_policy(
        &who,
        &Operation::RenameWorktree {
            worktree,
            display_name: display_name.clone(),
        },
    )?;

    let st = Arc::clone(state);
    let name = dir_name.clone();
    blocking(move || {
        ops::rename_worktree(&st, &project.path, &name, &display_name).map_err(|e| match e {
            ops::RenameFailure::Invalid(_) => {
                OpError::invalid_input("display_name cannot be empty or only whitespace")
            }
            ops::RenameFailure::Io(e) => {
                OpError::service_error(format!("could not save the new name: {e}"))
            }
        })
    })
    .await?;
    worktree_row(state, caller, dir_name).await
}

/// `adopt_worktree` (spec 1857 FR-018): the policy (only a session in `default`), then every check
/// of the target and the parent, then always the user's confirmation, then the record, checked
/// again against the identities the user was asked about.
async fn adopt_worktree(
    state: &Arc<DaemonState>,
    caller: SessionId,
    worktree: WorktreeRef,
    parent: WorktreeRef,
    asking: &Asking,
) -> Result<Value, OpError> {
    let WorktreeRef::Named(dir_name) = worktree.clone() else {
        return Err(OpError::invalid_input(
            "\"default\" is the project root, not a worktree; it has no parent",
        ));
    };
    let st = Arc::clone(state);
    let (who, project) = blocking(move || resolve_caller(&st, caller)).await?;
    let confirm = policy_for(
        &who,
        &Operation::AdoptWorktree {
            worktree,
            parent: parent.clone(),
        },
    )?;
    let find = |dir: &str| project.worktrees.iter().find(|wt| wt.dir_name == dir);
    // A follow-up answers for the prompt it repeats: what that named and is gone has changed.
    let gone = |error: OpError| match asking.follow_up {
        Some(_) => target_changed(),
        None => error,
    };
    let unknown_worktree =
        || OpError::not_found(format!("no worktree \"{dir_name}\" in this project"));
    let unknown_parent = || {
        OpError::invalid_input(format!(
            "parent \"{}\" is not \"default\" or a worktree of this project; see list_worktrees",
            parent.as_str()
        ))
    };
    let target = find(&dir_name).ok_or_else(|| gone(unknown_worktree()))?;
    let (choice, named_parent, parent_path) = match &parent {
        WorktreeRef::Default => (ParentChoice::Default, AdoptParent::ProjectRoot, None),
        WorktreeRef::Named(name) => {
            let wt = find(name).ok_or_else(|| gone(unknown_parent()))?;
            (
                ParentChoice::Worktree(name.clone()),
                AdoptParent::Worktree {
                    dir_name: name.clone(),
                    display_name: wt.display_name.clone(),
                },
                Some(&wt.path),
            )
        }
    };
    let refused = |refusal: AdoptRefusal| match refusal {
        AdoptRefusal::UnknownWorktree => gone(unknown_worktree()),
        AdoptRefusal::UnknownParent => gone(unknown_parent()),
        AdoptRefusal::HasParent(name) => OpError::new(
            ErrorCategory::Conflict,
            format!("worktree \"{dir_name}\" has a live parent, \"{name}\"; it keeps it"),
        ),
        AdoptRefusal::Itself => {
            OpError::invalid_input(format!("worktree \"{dir_name}\" cannot be its own parent"))
        }
        AdoptRefusal::Below => OpError::invalid_input(format!(
            "worktree \"{}\" is below \"{dir_name}\" and cannot be its parent",
            parent.as_str()
        )),
        AdoptRefusal::TooDeep(refusal) => {
            OpError::new(ErrorCategory::DepthLimit, refusal.message())
        }
        AdoptRefusal::Changed => target_changed(),
    };
    let asked = state
        .check_adoption(&project.path, &dir_name, &choice)
        .map_err(refused)?;
    ask_user(
        state,
        asking,
        &who,
        &project,
        // The prompt names the parent as the app shows it, and both by directory: a display name
        // can be another worktree's, or `default`.
        confirm.map(|_| ConfirmedOp::AdoptWorktree {
            dir_name: dir_name.clone(),
            parent: named_parent,
        }),
        ConfirmTarget::Worktree {
            dir_name: dir_name.clone(),
        },
        target.display_name.clone(),
        Binding::Adoption(asked),
        false,
    )
    .await?;
    // A worktree removed outside the app keeps its id until the next refresh.
    if !target.path.exists() || parent_path.is_some_and(|path| !path.exists()) {
        return Err(target_changed());
    }
    match state.adopt_worktree(&project.path, &dir_name, asked, &choice) {
        Ok(Ok(())) => {}
        Ok(Err(AdoptRefusal::UnknownWorktree | AdoptRefusal::UnknownParent)) => {
            return Err(target_changed());
        }
        Ok(Err(refusal)) => return Err(refused(refusal)),
        Err(e) => {
            return Err(OpError::service_error(format!(
                "could not save the new parent: {e}"
            )));
        }
    }
    state.broadcast_catalog();
    worktree_row(state, caller, dir_name.clone()).await
}

/// The `conflict` of an allow whose target is no longer the one the user was asked about.
fn target_changed() -> OpError {
    OpError::new(
        ErrorCategory::Conflict,
        crate::platform::mcp::confirm::TARGET_CHANGED,
    )
}

/// `list_resumable_sessions` (feature 582, contracts/list-resumable-sessions-tool.md): what the
/// provider stores hold for this project that the catalog does not, newest first. Read-only toward
/// the stores. **Blocking.** Discovery caps at 200 sessions, so `total` counts at most those.
fn list_resumable_sessions(
    state: &DaemonState,
    project: &ProjectSnapshot,
    limit: usize,
    offset: usize,
    worktree: Option<&WorktreeRef>,
    scope: &Scope,
) -> Value {
    use micold_core::workspaces::attach::{
        AttachTarget, ResumableStatus, SkipReason, UnresumableReason,
    };
    let report = state.attach_discover(&project.path);
    let target_ref = |t: &AttachTarget| match t {
        AttachTarget::Default => WorktreeRef::DEFAULT.to_string(),
        AttachTarget::Worktree { dir_name } => dir_name.clone(),
    };
    let matching: Vec<_> = report
        .sessions
        .iter()
        .filter(|s| match &s.target {
            AttachTarget::Default => scope.allows_root(),
            AttachTarget::Worktree { dir_name } => scope.allows_dir(dir_name),
        })
        .filter(|s| worktree.is_none_or(|w| w.as_str() == target_ref(&s.target)))
        .collect();
    let rows: Vec<Value> = matching
        .iter()
        .skip(offset)
        .take(limit)
        .map(|s| {
            let (status, reason) = match s.status {
                ResumableStatus::Resumable => ("resumable", None),
                ResumableStatus::Unresumable(UnresumableReason::WorktreeMissing) => {
                    ("unresumable", Some("its worktree's directory is missing"))
                }
                ResumableStatus::Unresumable(UnresumableReason::WorktreeInvalid) => (
                    "unresumable",
                    Some("its worktree's directory is not a valid worktree"),
                ),
                ResumableStatus::Unresumable(UnresumableReason::NoLocation) => (
                    "unresumable",
                    Some("the worktree it ran in no longer exists"),
                ),
            };
            json!({
                "session": s.id.to_string(),
                "provider": s.provider.tool_name(),
                "title": s.title,
                "last_activity": micold_core::platform::local_time::rfc3339_utc(
                    micold_core::platform::local_time::unix_secs_of(s.last_activity),
                ),
                "worktree": target_ref(&s.target),
                "status": status,
                "reason": reason,
            })
        })
        .collect();
    let notes: Vec<Value> = report
        .notes
        .iter()
        .map(|n| {
            json!({
                "provider": n.provider.map(|p| p.tool_name()),
                "reason": match n.reason {
                    SkipReason::StoreMissing => "the provider has no store here",
                    SkipReason::StoreUnreadable => "the provider's store could not be read",
                    SkipReason::EntryCorrupt => "an entry of the provider's store is unreadable",
                    SkipReason::SandboxStoreNotReadable => {
                        "the project runs in a sandbox whose provider store is not readable here"
                    }
                },
            })
        })
        .collect();
    json!({"sessions": rows, "total": matching.len(), "notes": notes})
}

/// `start_session` (contracts/mcp-tools.md): scope, then policy, then the no-op for a session that
/// is already starting, running or restarting (FR-012a), then the sidebar's own start (FR-009),
/// shown as `Starting` in every window until its process runs (US3 s1).
async fn start_session(
    state: &Arc<DaemonState>,
    caller: SessionId,
    target: SessionRef,
    additional: micold_core::sessions::occupancy::Additional,
) -> Result<Value, OpError> {
    let session = SessionId::from_uuid(target.0);
    let st = Arc::clone(state);
    let (who, lifecycle, (from, cwd)) = blocking(move || {
        let (who, project) = resolve_caller(&st, caller)?;
        let summary = project
            .sessions
            .iter()
            .find(|s| s.id == session)
            .ok_or_else(|| {
                OpError::not_found(format!("no session {} in this project", session.0))
            })?;
        scope_of(&st, &project, caller).session(summary)?;
        let dir = summary.worktree_dir.as_deref().unwrap_or("");
        let cwd = crate::coordination::work_orders::location_cwd(&project.path, dir);
        Ok((
            who,
            summary.lifecycle.clone(),
            (caller_cwd(&project, caller), cwd),
        ))
    })
    .await?;
    check_policy(
        &who,
        &Operation::StartSession {
            session: target,
            additional,
        },
    )?;

    if !matches!(
        lifecycle,
        WireLifecycle::Starting | WireLifecycle::Running | WireLifecycle::Restarting { .. }
    ) {
        // Another session of its worktree is live (feature 776, FR-013): refused, naming it,
        // before the session is shown `Starting` or anything is spawned.
        if let Some(refusal) = state.start_refusal_in(
            session,
            additional,
            micold_core::sessions::occupancy::agent_start_block_text,
        ) {
            return Err(OpError::new(ErrorCategory::Conflict, refusal));
        }
        // The sidebar's `SessionStart`: bringing an existing session back is a resume. Every
        // window sees it `Starting` while the start runs.
        state.begin_start(session);
        state.broadcast_catalog();
        let _shared = SharedTask::new(state, &from, cwd);
        let started = ops::start_session(state, session, LaunchMode::Resume, additional)
            .await
            .unwrap_or(false);
        if !started {
            // A failed start is the call's failure (FR-013), with the reason the sidebar shows.
            let row = session_row_now(state, caller, session).await?;
            let reason = row["failure_reason"]
                .as_str()
                .filter(|r| !r.is_empty())
                .unwrap_or("its process could not be started");
            return Err(OpError::service_error(format!(
                "the session did not start: {reason}"
            )));
        }
    }
    let lifecycle = session_row_now(state, caller, session).await?["lifecycle"].clone();
    Ok(json!({ "lifecycle": lifecycle }))
}

/// `session` must be one of `project`'s, and in `scope`. A session of another project, or out of
/// scope (spec 1857, FR-015), fails exactly as one that does not exist (FR-010).
fn session_in(project: &ProjectSnapshot, scope: &Scope, session: SessionId) -> Result<(), OpError> {
    match project.sessions.iter().find(|s| s.id == session) {
        Some(summary) => scope.session(summary),
        None => Err(OpError::not_found(format!(
            "no session {} in this project",
            session.0
        ))),
    }
}

/// A cross-session tool aimed at a session with no running primary process: there is no terminal
/// to read and nothing to type into.
fn not_running(session: SessionId) -> OpError {
    OpError::new(
        ErrorCategory::Conflict,
        format!(
            "session {} has no running process; start it with start_session first",
            session.0
        ),
    )
}

/// `read_session_output` (contracts/mcp-tools.md): scope, then policy with the option as it is
/// now (FR-015, FR-016), then the last lines of the target's **primary** terminal as plain text,
/// whichever of its processes the user has attached (FR-012). **Blocking.**
pub(crate) fn read_output(
    state: &DaemonState,
    requester: &Requester,
    target: SessionRef,
    lines: LineCount,
) -> Result<Value, OpError> {
    let session = SessionId::from_uuid(target.0);
    let project = requester_project(state, requester)?;
    session_in(&project, &requester.scope(state, &project), session)?;
    // A remote requester's daemon has already decided the cross-session policy.
    if let Requester::Local(who) = requester {
        check_policy(
            who,
            &Operation::ReadSessionOutput {
                session: target,
                lines,
            },
        )?;
    }

    if state.session_kind(session) == Some(SessionKind::Structured) {
        return read_structured_output(state, session, lines);
    }
    let (Some(pty), Some(framer)) = (state.primary_pty(session), state.primary_framer(session))
    else {
        return Err(not_running(session));
    };
    if !pty.is_alive() {
        return Err(not_running(session));
    }
    let mask = state.secret_mask();
    let asked = usize::from(lines.get());
    // So many rows more that a token the first one ends with is seen from its start.
    let (mut text, mut truncated) = framer
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .plain_tail(pty.term(), asked + mask.longest());
    text = mask.apply_rows(text);
    let (text, cut) = micold_core::platform::mcp::tail::tail(text, asked);
    truncated |= cut;
    Ok(json!({ "lines": text, "truncated": truncated }))
}

/// [`read_session_output`] of a structured session: the last lines of its transcript as plain
/// text ([`micold_core::sessions::structured::plain`], #2225 D23). A session that never ran has none to read.
/// **Blocking.**
fn read_structured_output(
    state: &DaemonState,
    session: SessionId,
    lines: LineCount,
) -> Result<Value, OpError> {
    use micold_core::sessions::structured::plain;
    let stream = state
        .event_stream_loading(session, false)
        .ok_or_else(|| not_running(session))?;
    let (_, events, _) = stream.saved_snapshot();
    let (text, truncated) = micold_core::platform::mcp::tail::tail(
        plain::plain_lines(&events),
        usize::from(lines.get()),
    );
    Ok(json!({ "lines": text, "truncated": truncated }))
}

/// `send_session_input` (contracts/mcp-tools.md): scope, then policy (FR-015, FR-016), then the
/// conflict for a target with no running process or whose CLI would ask to trust its folder, then
/// the text typed into the target's primary process as one submission (research R12), as the first
/// prompt of `create_session` is.
async fn send_session_input(
    state: &Arc<DaemonState>,
    caller: SessionId,
    target: SessionRef,
    text: NonEmptyText,
) -> Result<Value, OpError> {
    let (_, who, project, summary) = session_target(state, caller, target).await?;
    deliver_input(state, &who, &project, &summary, text).await
}

/// [`send_session_input`] past its resolution: `summary` is the target session of `project`, in
/// the scope of `who`.
async fn deliver_input(
    state: &Arc<DaemonState>,
    who: &Caller,
    project: &ProjectSnapshot,
    summary: &SessionSummary,
    text: NonEmptyText,
) -> Result<Value, OpError> {
    let session = summary.id;
    check_policy(
        who,
        &Operation::SendSessionInput {
            session: SessionRef(session.0),
            text: text.clone(),
        },
    )?;

    if state.session_kind(session) == Some(SessionKind::Structured) {
        return deliver_structured(state, session, text).await;
    }
    let running = || {
        state
            .primary_pty(session)
            .filter(|pty| pty.is_alive())
            .ok_or_else(|| not_running(session))
    };
    running()?;
    // A CLI with no record that it trusts the folder may be showing its trust question, which the
    // submission's Enter would answer; as for a first prompt, nothing is typed (research R12).
    let cli = summary.provider;
    let cwd = match &summary.worktree_dir {
        None => project.path.clone(),
        Some(dir) => project
            .worktrees
            .iter()
            .find(|wt| &wt.dir_name == dir)
            .map_or_else(
                || project.path.join(".claude/worktrees").join(dir),
                |wt| wt.path.clone(),
            ),
    };
    let st = Arc::clone(state);
    if blocking(move || Ok(st.cli_would_ask_trust(&cwd, cli))).await? {
        let display = cli.provider().display_name();
        return Err(OpError::new(
            ErrorCategory::Conflict,
            format!(
                "{display} has no record that it trusts the folder of session {}, and may be \
                 asking about it, so nothing was typed; trust the project in {display} first",
                session.0
            ),
        ));
    }
    let pty = running()?;
    // A terminal without bracketed paste still gets the text, as one plain submission.
    ops::write_submission(state, session, &pty, text.as_str(), false).map_err(|why| {
        let message = why.message(session);
        match why {
            ops::Undelivered::Held => OpError::new(ErrorCategory::Conflict, message),
            _ => OpError::service_error(message),
        }
    })?;
    Ok(json!({}))
}

/// [`deliver_input`] to a structured session: the text is one user message, delivered now or queued behind the open turn, as the transcript's composer sends it (#2225
/// D23). Its CLI asks no trust question on a terminal, so there is no trust check.
async fn deliver_structured(
    state: &Arc<DaemonState>,
    session: SessionId,
    text: NonEmptyText,
) -> Result<Value, OpError> {
    use crate::sessions::structured::UserMessageUndelivered::{Refused, WriteFailed};
    if !state.structured_running(session) {
        return Err(not_running(session));
    }
    let st = Arc::clone(state);
    blocking(move || {
        st.send_user_message(session, text.as_str())
            .map_err(|why| match why {
                Refused(refusal) => OpError::new(
                    ErrorCategory::Conflict,
                    format!("session {} did not take the text: {refusal}", session.0),
                ),
                WriteFailed(e) => OpError::service_error(format!("could not send the text: {e}")),
            })
    })
    .await?;
    Ok(json!({}))
}

/// After a `send_parent_input` typed `text`, the orchestrator records it as a message when the
/// caller is a coordinator's worker (#2778 FR-031). Best effort: the text was delivered, so a
/// failed record (no gateway, or the caller is no worker) is logged and the reply stands.
async fn record_parent_input(gateway: Option<&dyn PeerGateway>, caller: SessionId, text: &str) {
    let Some(gateway) = gateway else {
        return;
    };
    let args = json!({ "text": text }).to_string();
    if let Err(error) = gateway
        .coordinator_call(caller.0.to_string(), "send_parent_input".to_owned(), args)
        .await
    {
        tracing::debug!(code = %error.code, "send_parent_input not recorded: {}", error.message);
    }
}

/// `send_parent_input` (spec 1945, contracts/mcp-neighbourhood.md, D4): the caller's parent and its
/// target session, refused per the contract's table with nothing typed; then exactly what
/// [`send_session_input`] does with that session ([`deliver_input`]), so its policy,
/// trust check and atomic submission apply unchanged (FR-008). The caller, project and target are
/// resolved once, from one snapshot. `reached` gets the session and the parent's ref once chosen,
/// for the audit line; the reply adds both.
async fn send_parent_input(
    state: &Arc<DaemonState>,
    caller: SessionId,
    text: NonEmptyText,
    reached: &mut Option<(SessionId, String)>,
) -> Result<Value, OpError> {
    let st = Arc::clone(state);
    let (who, project, summary, parent) = blocking(move || {
        let (who, project) = resolve_caller(&st, caller)?;
        let views = st.worktree_parent_views(&project.path);
        let modes = st.session_modes(&project.path);
        let (target, parent) = parent_session(&project, &views, &modes, caller)?;
        let summary = project
            .sessions
            .iter()
            .find(|s| s.id == target)
            .cloned()
            .expect("parent_session picked a session of this project");
        // The target is the caller's own parent, which its scope always holds (FR-015): the check
        // `send_session_input` runs on its target cannot fail here.
        debug_assert!(
            Scope::new(&project, &views, caller)
                .session(&summary)
                .is_ok(),
            "the parent's session is outside the caller's scope"
        );
        Ok((who, project, summary, parent))
    })
    .await?;
    *reached = Some((summary.id, parent.clone()));
    let mut reply = deliver_input(state, &who, &project, &summary, text).await?;
    reply["session"] = json!(summary.id.0.to_string());
    reply["parent_worktree"] = json!(parent);
    Ok(reply)
}

/// The session `send_parent_input` from `caller` types into, and its parent worktree's ref, or the
/// contract's refusal naming the cause (FR-007). Only an AI CLI session is a target: a plain
/// shell would run the text as a command (research R3).
fn parent_session(
    project: &ProjectSnapshot,
    parents: &BTreeMap<String, ParentView>,
    modes: &BTreeMap<SessionId, TerminalMode>,
    caller: SessionId,
) -> Result<(SessionId, String), OpError> {
    let undetermined = || {
        OpError::invalid_input(
            "this session's worktree is not known to the daemon, so no parent could be determined",
        )
    };
    let own = project
        .sessions
        .iter()
        .find(|s| s.id == caller)
        .expect("caller_project found the caller in this project")
        .worktree_dir
        .as_deref()
        .ok_or_else(|| {
            OpError::invalid_input("this session runs in \"default\", and default has no parent")
        })?;
    let live = live_dirs(project);
    if !live.contains(own) {
        return Err(undetermined());
    }
    if own == WorktreeRef::DEFAULT {
        return Err(OpError::invalid_input(NAMED_DEFAULT_HAS_NO_PARENT));
    }
    match neighbourhood(&live, parents, Some(own)).parent {
        Some(ParentSide::Known { name, root, .. }) => {
            let dir = (!root).then_some(name.as_str());
            let sessions = || {
                project
                    .sessions
                    .iter()
                    .map(|s| (s.id, s.worktree_dir.as_deref(), &s.lifecycle))
            };
            let is_ai_cli = |id: &SessionId| modes.get(id) == Some(&TerminalMode::AiCli);
            let ai_cli = sessions().filter(|(id, ..)| is_ai_cli(id));
            if let Some(target) = parent_target(ai_cli, dir) {
                return Ok((target, name));
            }
            // A running shell is listed by neighbourhood, so say it was passed over on purpose, but
            // only when the parent has no AI CLI session at all (a stopped one is not "a shell").
            let what = if parent_target(sessions(), dir).is_none() {
                "no running session"
            } else if sessions().any(|(id, d, _)| d == dir && is_ai_cli(&id)) {
                "no running AI CLI session"
            } else {
                "no running AI CLI session (only shell sessions)"
            };
            Err(OpError::new(
                ErrorCategory::Conflict,
                format!(
                    "the parent worktree \"{name}\" has {what}, so nothing was typed; see \
                     neighbourhood"
                ),
            ))
        }
        Some(ParentSide::Removed { last_name }) => Err(OpError::not_found(format!(
            "the parent worktree \"{last_name}\" was removed, so nothing was typed"
        ))),
        None => Err(undetermined()),
    }
}

/// Why a session in a live worktree directory named `default` has no parent: the name is not the
/// project root's.
const NAMED_DEFAULT_HAS_NO_PARENT: &str =
    "this session's worktree directory is named \"default\", \
     which is not the project root, so it has no parent";

/// The session a message to the parent worktree `parent` (`None` is `default`) reaches: the first
/// `Running` one in `sessions`, which are in the project's catalog order (research R3), so repeated
/// sends reach the same session. The caller passes only AI CLI sessions.
fn parent_target<'a>(
    sessions: impl IntoIterator<Item = (SessionId, Option<&'a str>, &'a WireLifecycle)>,
    parent: Option<&str>,
) -> Option<SessionId> {
    sessions
        .into_iter()
        .find(|(_, dir, lifecycle)| *dir == parent && matches!(lifecycle, WireLifecycle::Running))
        .map(|(id, ..)| id)
}

/// What a `create_session` call asks for besides the worktree.
struct SessionCall {
    ai_cli: Option<AiCli>,
    prompt: Option<String>,
    additional: micold_core::sessions::occupancy::Additional,
    parameters: micold_core::platform::mcp::tools::SessionParameters,
}

/// `create_session` (contracts/mcp-tools.md): scope and the worktree, then the CLI's availability
/// where the session would run, then the sidebar's own create and start (FR-009), then the
/// optional first prompt once the CLI is ready for it (FR-017).
async fn create_session(
    state: &Arc<DaemonState>,
    caller: SessionId,
    worktree: WorktreeRef,
    call: SessionCall,
    asked: tokio::time::Instant,
) -> Result<Value, OpError> {
    let SessionCall {
        ai_cli,
        prompt,
        additional,
        parameters,
    } = call;
    let st = Arc::clone(state);
    let place = worktree.clone();
    let (who, project, cwd) = blocking(move || {
        let (who, project) = resolve_caller(&st, caller)?;
        scope_of(&st, &project, caller).worktree(&place)?;
        let cwd = match &place {
            WorktreeRef::Default => project.path.clone(),
            WorktreeRef::Named(name) => project
                .worktrees
                .iter()
                .find(|wt| &wt.dir_name == name)
                .map(|wt| wt.path.clone())
                .ok_or_else(|| {
                    OpError::not_found(format!("no worktree \"{name}\" in this project"))
                })?,
        };
        Ok((who, project, cwd))
    })
    .await?;
    // Before policy, mode, occupancy and the CLI (spec 2286, FR-005); `start_session` and resume
    // are never refused for depth.
    let depth = match &worktree {
        WorktreeRef::Default => Depth(0),
        WorktreeRef::Named(dir) => micold_core::workspaces::worktree_parent::depth_of(
            &state.worktree_parent_views(&project.path),
            Some(dir),
        ),
    };
    if let WorktreeRef::Named(dir) = &worktree {
        let max = state.max_depth();
        if depth.0 > max.get() {
            let refusal = micold_core::workspaces::depth::DepthRefusal {
                attempted: depth,
                max,
                target: micold_core::workspaces::depth::RefusalTarget::Session(dir.clone()),
            };
            return Err(OpError::new(ErrorCategory::DepthLimit, refusal.message()));
        }
    }
    let cli = match ai_cli {
        Some(cli) => cli,
        None => DEFAULT_AI_CLI,
    };
    check_policy(
        &who,
        &Operation::CreateSession {
            worktree: worktree.clone(),
            ai_cli: Some(cli),
            prompt: None,
            additional,
            parameters: Default::default(),
        },
    )?;
    check_start_gate(state, &who)?;
    // Before the occupancy check and anything created (FR-006, FR-007).
    check_structured_mode(cli, &parameters)?;

    // A worktree has at most one session (feature 776, FR-002): said before the CLI is looked at,
    // so the answer does not depend on what is installed. `create_session` below checks again
    // under the catalog lock, which is what makes two simultaneous calls yield one session.
    let dir = match &worktree {
        WorktreeRef::Default => String::new(),
        WorktreeRef::Named(name) => name.clone(),
    };
    if !additional.is_yes() {
        if let micold_core::sessions::occupancy::Occupancy::Taken(existing) =
            state.occupancy(&project.path, &dir)
        {
            return Err(occupied(&existing, &dir));
        }
    }

    // Checked before the record exists, so a missing CLI leaves nothing behind (US2 s5). The
    // words are `cli_reason`'s: "is not installed" was said here in every state, and is true in
    // none that the service can tell apart (FR-009a, FR-002). The reply tells the agent what to
    // change, so the call it makes afterwards has to look again (D18, review B F1).
    if let Some(why) = ops::cli_unavailable(state, &cwd, cli).await {
        return Err(OpError::service_error(why));
    }

    let branch = project
        .worktrees
        .iter()
        .find(|wt| wt.dir_name == dir)
        .and_then(|wt| wt.branch.clone())
        .unwrap_or_default();
    let _shared = SharedTask::new(state, &caller_cwd(&project, caller), cwd.clone());
    let prompt = first_prompt_for(state, &project.path, &dir, &branch, prompt).await;
    let prompt_given = prompt.is_some();
    let first = prompt.as_deref().map(|text| ops::FirstPrompt {
        text,
        asked,
        // A terminal without bracketed paste still gets the prompt, as one plain submission.
        require_bracketed: false,
    });
    let (session, typed) = ops::create_session_with_prompt(
        state,
        ops::NewSession {
            project: &project.path,
            worktree_dir: &dir,
            cwd: &cwd,
            cli,
            // #2225 FR-002 (6): omitted is structured for Claude Code, `false` a terminal one.
            structured: parameters.structured,
            additional,
            parameters: Some(&parameters),
            // What the limit check above admitted; the catalog stores the depth the worktree has
            // when the session is recorded, which an adoption keeps within the limit (spec 1857
            // FR-018). No argument of the call reaches the role or the depth (spec 2414 FR-001).
            standing: micold_core::workspaces::depth::Standing::worker(depth),
        },
        first,
    )
    .await
    .map_err(|e| match e {
        crate::platform::catalog::CreateSessionError::Occupied(existing, _) => {
            occupied(&existing, &dir)
        }
        e => OpError::service_error(format!("could not create the session: {e}")),
    })?;
    session_reply(
        state,
        caller,
        session,
        cli,
        prompt_given,
        typed,
        &parameters,
    )
    .await
}

/// The reply of `create_session`, and of `create_worktree` for the session it created: the id, the
/// lifecycle now, and whether the first prompt was typed and why not.
async fn session_reply(
    state: &Arc<DaemonState>,
    caller: SessionId,
    session: SessionId,
    cli: AiCli,
    prompt_given: bool,
    typed: Result<(), ops::FirstPromptUndelivered>,
    parameters: &micold_core::platform::mcp::tools::SessionParameters,
) -> Result<Value, OpError> {
    let undelivered = typed.err().map(|why| match why {
        // A terminal that went away or refused the write: said as for a CLI never ready.
        ops::FirstPromptUndelivered::Typing(_) => {
            ops::FirstPromptUndelivered::NotReady(cli, state.first_prompt_bound()).message(session)
        }
        why => why.message(session),
    });
    let st = Arc::clone(state);
    let row = blocking(move || {
        let project = caller_project(&st, caller)?;
        let modes = st.session_modes(&project.path);
        let skips = st.resume_skips(&project.path);
        let parents = st.worktree_parent_views(&project.path);
        let context = Context {
            caller: Some(caller),
            project: &project,
            modes: &modes,
            resume_skips: &skips,
            parents: &parents,
            scope: &Scope::unrestricted(),
            standings: &Standings::of(&st, &project.path),
        };
        context.get_session(session)
    })
    .await?;
    let mut out = json!({
        "session": session.0.to_string(),
        "lifecycle": row["lifecycle"].clone(),
        "prompt_delivered": prompt_given.then_some(undelivered.is_none()),
    });
    if let Some(reason) = undelivered {
        out["prompt_reason"] = json!(reason);
    }
    // What the daemon holds for the picks the call made (FR-010).
    if parameters.forces_structured() {
        if let Some((mode, model, effort)) = state.session_picks(session) {
            out["permission_mode"] = json!(
                micold_core::platform::mcp::tools::permission_mode_name(mode)
            );
            out["model"] = json!(model.cli_value());
            out["effort"] = json!(effort.to_string().to_ascii_lowercase());
        }
    }
    Ok(out)
}

/// The refusal of a second session in a worktree (feature 776): category `Conflict`, naming the
/// existing session, in `occupancy::agent_refusal_text`'s words (no flag: an agent cannot pass it).
fn occupied(existing: &micold_core::sessions::occupancy::ExistingSession, dir: &str) -> OpError {
    OpError::new(
        ErrorCategory::Conflict,
        micold_core::sessions::occupancy::agent_refusal_text(
            existing,
            &crate::platform::catalog::location_of(dir),
        ),
    )
}

/// A worktree directory name given by the agent: accepted only as the dialog would write it
/// (`naming::dir_name_from_branch` leaves it unchanged).
fn checked_dir_name(name: &str) -> Result<String, OpError> {
    let normal = naming::dir_name_from_branch(name);
    if normal.is_empty() {
        return Err(OpError::invalid_input(
            NamingError::EmptyNameAfterSlug.to_string(),
        ));
    }
    if normal != name {
        return Err(OpError::invalid_input(format!(
            "\"{name}\" is not a worktree name the create dialog would write; it would use \
             \"{normal}\" (lowercase letters, digits and '-')"
        )));
    }
    Ok(normal)
}

/// The pre-flight's situation in the dialog's words, with the mode that fits it (US2 s2).
fn describe_situation(scope: &Scope, branch: &str, situation: &BranchSituation) -> String {
    match situation {
        BranchSituation::Free => {
            format!("branch '{branch}' does not exist yet; use mode new_branch to create it")
        }
        BranchSituation::LocalAvailable { branch } => format!(
            "branch '{branch}' already exists locally and no worktree has it checked out; use \
             mode existing_local to check it out"
        ),
        BranchSituation::RemoteOnly { branch, remotes } => format!(
            "branch '{branch}' exists only on the remote(s) {}; use mode track_remote with one \
             of them as remote, or new_branch to start a fresh branch",
            remotes.join(", ")
        ),
        BranchSituation::Blocked { branch, reason } => scope.explain(reason, branch),
        BranchSituation::DirectoryTaken { dir } => explain_directory_taken(dir).to_string(),
    }
}

/// A derived request found its branch taken (FR-011): the message names the branch and says to
/// retry with `branch` and `mode` `existing_local` or `track_remote`. A taken directory with a
/// free branch keeps the dialog's own text; the branch wins when both are taken.
fn describe_derived_collision(
    scope: &Scope,
    branch: &str,
    situation: &BranchSituation,
    branch_taken: bool,
) -> String {
    let fact = match situation {
        BranchSituation::DirectoryTaken { dir } if !branch_taken => {
            return explain_directory_taken(dir).to_string()
        }
        BranchSituation::RemoteOnly { remotes, .. } => {
            format!(
                "Branch '{branch}' exists only on the remote(s) {}.",
                remotes.join(", ")
            )
        }
        BranchSituation::Blocked { reason, .. } => scope.explain(reason, branch),
        _ => format!("Branch '{branch}' already exists."),
    };
    format!(
        "{fact} create_worktree will not reuse or overwrite it. To use it, retry with branch \
         \"{branch}\" and mode existing_local (a local branch) or track_remote (a remote one); \
         otherwise choose a different name"
    )
}

/// A create the shared operation refused or could not complete.
fn create_failure(scope: &Scope, failure: ops::CreateFailure) -> OpError {
    match failure {
        ops::CreateFailure::NotARepository => {
            OpError::invalid_input("this project is not a git repository, so it has no worktrees")
        }
        ops::CreateFailure::Create(CreateError::BranchInUse { branch, reason }) => {
            OpError::new(ErrorCategory::Conflict, scope.explain(&reason, &branch))
        }
        ops::CreateFailure::Create(CreateError::SituationChanged) => OpError::new(
            ErrorCategory::Conflict,
            "the branch changed while the worktree was being created, so nothing was done",
        ),
        ops::CreateFailure::Create(CreateError::DuplicateDir { dir }) => OpError::new(
            ErrorCategory::Conflict,
            explain_directory_taken(&dir).to_string(),
        ),
        ops::CreateFailure::Create(CreateError::ReservedName { dir }) => {
            OpError::invalid_input(explain_reserved_name(&dir))
        }
        ops::CreateFailure::Create(CreateError::RolledBack(stderr)) => {
            OpError::service_error(format!("git failed to create the worktree: {stderr}"))
        }
        ops::CreateFailure::Task(e) => {
            OpError::service_error(format!("the worktree create failed: {e}"))
        }
    }
}

/// The working directory of `caller`, a session of `project`, or the project's root if it is gone.
fn caller_cwd(project: &ProjectSnapshot, caller: SessionId) -> PathBuf {
    project
        .sessions
        .iter()
        .find(|s| s.id == caller)
        .map_or_else(
            || project.path.clone(),
            |s| {
                crate::coordination::work_orders::location_cwd(
                    &project.path,
                    s.worktree_dir.as_deref().unwrap_or(""),
                )
            },
        )
}

/// BUG-2222: the caller's location task, shared with `cwd` for the session a call starts there
/// ([`DaemonState::share_location_task`]); dropped once the start is done, which ends the wait it
/// set, and only one it set (review A F3).
struct SharedTask(Arc<DaemonState>, Option<PathBuf>);

impl SharedTask {
    fn new(state: &Arc<DaemonState>, from: &Path, cwd: PathBuf) -> Self {
        let waits = state.share_location_task(from, &cwd);
        Self(Arc::clone(state), waits.then_some(cwd))
    }
}

impl Drop for SharedTask {
    fn drop(&mut self) {
        if let Some(cwd) = &self.1 {
            self.0
                .location_create_settled(crate::platform::state::AGENT_CLIENT, cwd);
        }
    }
}

/// The project that holds `caller`, with its worktrees discovered. A caller no longer in any project
/// is `not_found`: its credential outlived its session only for the instant before revocation.
fn caller_project(state: &DaemonState, caller: SessionId) -> Result<ProjectSnapshot, OpError> {
    let find = |state: &DaemonState| {
        state
            .catalog_snapshot()
            .projects
            .into_iter()
            .find(|p| p.sessions.iter().any(|s| s.id == caller))
    };
    let project = find(state).ok_or_else(|| OpError::not_found("the calling session is gone"))?;
    state.ensure_worktrees(&project.path);
    find(state).ok_or_else(|| OpError::not_found("the calling session is gone"))
}

struct Context<'a> {
    /// `None` for a remote requester, which has no session here.
    caller: Option<SessionId>,
    project: &'a ProjectSnapshot,
    modes: &'a BTreeMap<SessionId, TerminalMode>,
    /// Why the startup resume sweep left a session that was running down, by session (#2479).
    resume_skips: &'a BTreeMap<SessionId, String>,
    /// Each linked worktree's parent (spec 1857), by directory name.
    parents: &'a BTreeMap<String, ParentView>,
    /// What the caller may see (spec 1857, FR-015).
    scope: &'a Scope,
    /// The role and depth stored for each session and worktree (spec 2414).
    standings: &'a Standings,
}

/// What was stored at creation for a project's sessions and worktrees (spec 2414 FR-005): the
/// answers of `neighbourhood`, read from the records and never computed from `max_depth`.
#[derive(Default)]
struct Standings {
    sessions: BTreeMap<SessionId, Standing>,
    worktrees: BTreeMap<String, Standing>,
}

impl Standings {
    fn of(state: &DaemonState, project: &std::path::Path) -> Self {
        Self {
            sessions: state.session_standings(project),
            worktrees: state.worktree_standings(project),
        }
    }
}

/// A row's `parent` and `parent_state` (spec 1857, FR-008, FR-009); both omitted when there is no
/// link.
fn insert_parent(row: &mut Value, view: Option<&ParentView>) {
    if let Some(view) = view {
        row["parent"] = json!(view.name);
        row["parent_state"] = json!(view.state.as_str());
    }
}

/// Admit a new worktree under `parent` at the maximum depth in force (spec 2286, FR-004): the
/// placement to record, or `depth_limit` before anything is created. `dir` is the new worktree's
/// directory when the call already knows it.
fn admit(
    state: &DaemonState,
    project: &Path,
    parent: Option<ParentChoice>,
    dir: Option<&str>,
) -> Result<Option<Placement>, OpError> {
    state.place_worktree(project, parent).map_err(|refusal| {
        let refusal = match dir {
            Some(dir) => refusal.naming(dir),
            None => refusal,
        };
        OpError::new(ErrorCategory::DepthLimit, refusal.message())
    })
}

/// The parent a new worktree is recorded with (spec 1857, FR-001, FR-002; research R4, R5): the
/// explicit one when given, which must be `default` or a live worktree of the project, else the
/// caller's own worktree, or none when that cannot be resolved.
fn parent_choice(
    who: &Caller,
    project: &ProjectSnapshot,
    scope: &Scope,
    explicit: Option<&WorktreeRef>,
) -> Result<Option<ParentChoice>, OpError> {
    let live = |dir: &str| project.worktrees.iter().any(|wt| wt.dir_name == dir);
    // FR-016: a caller outside `default` names only a worktree it can see.
    if let Some(parent) = explicit.filter(|p| !scope.allows_ref(p)) {
        return Err(OpError::invalid_input(format!(
            "parent \"{}\" is not a worktree you can see; see list_worktrees",
            parent.as_str()
        )));
    }
    match explicit {
        Some(WorktreeRef::Default) => Ok(Some(ParentChoice::Default)),
        Some(WorktreeRef::Named(name)) if live(name) => {
            Ok(Some(ParentChoice::Worktree(name.clone())))
        }
        Some(WorktreeRef::Named(name)) => Err(OpError::invalid_input(format!(
            "parent \"{name}\" is not \"default\" or a worktree of this project; see \
             list_worktrees"
        ))),
        None => Ok(match &who.location {
            SessionLocation::Default => Some(ParentChoice::Default),
            SessionLocation::Worktree(dir) if live(dir) => {
                Some(ParentChoice::Worktree(dir.clone()))
            }
            SessionLocation::Worktree(_) => None,
        }),
    }
}

impl Context<'_> {
    fn me(&self) -> &SessionSummary {
        self.project
            .sessions
            .iter()
            .find(|s| Some(s.id) == self.caller)
            .expect("a local requester's session is in its project")
    }

    fn whoami(&self) -> Value {
        let me = self.me();
        json!({
            "session": me.id.0.to_string(),
            "project": {
                "name": self.project.display_name,
                "path": native(&self.project.path),
            },
            "worktree": worktree_ref(me),
            "ai_cli": self.ai_cli(me),
        })
    }

    /// `neighbourhood` (spec 1945, contracts/mcp-neighbourhood.md): the caller's worktree, parent,
    /// siblings and direct children, each with its sessions as `list_sessions` gives them, from the
    /// same derivation as [`Scope`]. Rows pass the scope too, as a defence in depth (SC-005).
    ///
    /// Spec 2286 (contracts/mcp-depth.md): the answer carries `max`, the maximum in force. Spec 2414
    /// (contracts/mcp-role.md): each entry and each session row carries the depth and role stored
    /// at creation, and `session` is the caller's own, so no role is derived from the depth.
    fn neighbourhood(&self, max: MaxDepth) -> Value {
        let own = self.me().worktree_dir.as_deref();
        let live = live_dirs(self.project);
        if own.is_some_and(|dir| !live.contains(dir)) {
            return json!({
                "max_depth": max.get(),
                "session": standing_json(self.caller_standing()),
                "worktree": null, "parent": null, "siblings": [], "children": [],
                "note": "this session's worktree is not known to the daemon",
            });
        }
        let near = neighbourhood(&live, self.parents, own);
        // `dir` is a worktree directory, `None` the project root; a live directory named
        // `default` is a worktree like any other.
        let entry = |dir: Option<&str>| {
            let mut entry = standing_json(self.worktree_standing(dir));
            entry["ref"] = json!(dir.unwrap_or(WorktreeRef::DEFAULT));
            entry["sessions"] = json!(self.rows_in(dir));
            entry
        };
        let (parent, note) = match near.parent {
            // Only the root, or a live directory named `default`, has no parent here.
            None => (
                Value::Null,
                Some(
                    match own {
                        None => "default has no parent",
                        Some(_) => NAMED_DEFAULT_HAS_NO_PARENT,
                    }
                    .to_string(),
                ),
            ),
            Some(ParentSide::Known {
                name,
                recorded,
                root,
            }) => {
                let mut parent = entry((!root).then_some(name.as_str()));
                parent["state"] = json!("known");
                parent["recorded"] = json!(recorded);
                let note = (!recorded).then(|| {
                    "no recorded parent: \"default\" is taken as the parent for visibility"
                        .to_string()
                });
                (parent, note)
            }
            // A removed parent keeps the depth it had: one above the caller's. Nothing is stored
            // for it any more, so it reads as a worker.
            Some(ParentSide::Removed { last_name }) => (
                {
                    let own_depth = self.worktree_standing(own).depth();
                    let mut parent =
                        standing_json(Standing::worker(Depth(own_depth.0.saturating_sub(1))));
                    parent["ref"] = json!(last_name);
                    parent["state"] = json!("removed");
                    parent["recorded"] = json!(true);
                    parent["sessions"] = json!([]);
                    parent
                },
                Some(format!("the parent worktree \"{last_name}\" was removed")),
            ),
        };
        let visible = |name: &&String| self.scope.allows_dir(name);
        let siblings: Vec<Value> = near
            .siblings
            .iter()
            .filter(visible)
            .map(|n| entry(Some(n)))
            .collect();
        let children: Vec<Value> = near
            .children
            .iter()
            .filter(|c| self.scope.allows_dir(&c.name))
            .map(|c| {
                let mut child = entry(Some(&c.name));
                if c.implicit {
                    child["implicit"] = json!(true);
                }
                child
            })
            .collect();
        let mut out = json!({
            "max_depth": max.get(),
            "session": standing_json(self.caller_standing()),
            "worktree": entry(own),
            "parent": parent,
            "siblings": siblings,
            "children": children,
        });
        if let Some(note) = note {
            out["note"] = json!(note);
        }
        out
    }

    /// The rows of the sessions in worktree `dir` (`None` is `default`) that the caller may see.
    fn rows_in(&self, dir: Option<&str>) -> Vec<Value> {
        self.project
            .sessions
            .iter()
            .filter(|s| s.worktree_dir.as_deref() == dir && self.scope.allows_session(s))
            .map(|s| {
                let mut row = self.session_row(s);
                let standing = self.session_standing(s);
                row["depth"] = json!(standing.depth().0);
                row["role"] = json!(standing.role());
                row
            })
            .collect()
    }

    /// The standing stored for worktree `dir` (`None` is the project root, a worker at depth 0);
    /// a worktree with no record reads as a worker at the depth its link gives (FR-007).
    fn worktree_standing(&self, dir: Option<&str>) -> Standing {
        match dir {
            None => Standing::worker(Depth(0)),
            Some(dir) => self
                .standings
                .worktrees
                .get(dir)
                .copied()
                .unwrap_or_else(|| Standing::worker(depth_of(self.parents, Some(dir)))),
        }
    }

    /// The standing stored with session `s`, read from its record and never from the call; a
    /// session with no record of one is a worker at the depth of its location (FR-007).
    fn session_standing(&self, s: &SessionSummary) -> Standing {
        self.standings
            .sessions
            .get(&s.id)
            .copied()
            .unwrap_or_else(|| {
                Standing::worker(self.worktree_standing(s.worktree_dir.as_deref()).depth())
            })
    }

    /// The caller's own stored role and depth (spec 2414 FR-005).
    fn caller_standing(&self) -> Standing {
        self.session_standing(self.me())
    }

    /// `default` first, then every worktree the sidebar lists.
    fn worktree_rows(&self) -> Vec<Value> {
        let root_count = self
            .project
            .sessions
            .iter()
            .filter(|s| s.worktree_dir.is_none())
            .count();
        let mut rows = Vec::new();
        if self.scope.allows_root() {
            rows.push(json!({
                "ref": WorktreeRef::DEFAULT,
                "display_name": DEFAULT_DISPLAY_NAME,
                "branch": Value::Null,
                "path": native(&self.project.path),
                "status": "clean",
                "session_count": root_count,
            }));
        }
        for wt in self
            .project
            .worktrees
            .iter()
            .filter(|wt| self.scope.allows_dir(&wt.dir_name))
        {
            let session_count = self
                .project
                .sessions
                .iter()
                .filter(|s| s.worktree_dir.as_deref() == Some(wt.dir_name.as_str()))
                .count();
            let mut row = json!({
                "ref": wt.dir_name,
                "display_name": wt.display_name,
                "branch": wt.branch,
                "path": native(&wt.path),
                "status": status_name(wt.status),
                "session_count": session_count,
            });
            insert_parent(&mut row, self.parents.get(&wt.dir_name));
            rows.push(row);
        }
        rows
    }

    /// [`Self::worktree_rows`], or only the direct children of `parent` (spec 1857, FR-008): a
    /// removed parent's children are no one's, and a name that is no worktree has none.
    fn list_worktrees(&self, parent: Option<&WorktreeRef>) -> Vec<Value> {
        let rows = self.worktree_rows();
        let Some(parent) = parent else { return rows };
        rows.into_iter()
            .filter(|row| row["parent"] == parent.as_str() && row["parent_state"] == "known")
            .collect()
    }

    fn list_branches(&self, state: &DaemonState) -> Result<Value, OpError> {
        let path = &self.project.path;
        let Some((repo, true)) = state.project_repo(path) else {
            return Ok(json!({"branches": []}));
        };
        let included = state.included_worktrees(path);
        let candidates = worktree::branch_candidates(
            &micold_core::workspaces::git::GitCli::new(),
            &repo,
            &included,
        )
        .map_err(|e| OpError::service_error(format!("could not list the branches: {e}")))?;
        let branches: Vec<Value> = candidates
            .iter()
            .map(|c| {
                let checked_out_in = match &c.blocked_by {
                    // A worktree the caller cannot see is not named (spec 1857, FR-015).
                    Some(BlockReason::CheckedOutAt { path }) => Some(self.worktree_ref_at(path))
                        .filter(|dir| self.scope.allows_dir(dir)),
                    Some(BlockReason::CheckedOutInProjectRoot) => self
                        .scope
                        .allows_root()
                        .then(|| WorktreeRef::DEFAULT.to_string()),
                    Some(BlockReason::CheckedOutOutsideApp { .. }) | None => None,
                };
                json!({
                    "name": c.name,
                    "kind": match c.origin {
                        BranchOrigin::Local => "local",
                        BranchOrigin::Remote { .. } => "remote",
                    },
                    "checked_out_in": checked_out_in,
                    "unavailable_reason": c.blocked_by.as_ref().map(|r| self.scope.explain(r, &c.name)),
                })
            })
            .collect();
        Ok(json!({ "branches": branches }))
    }

    /// The ref of the worktree at `path`: its row's `dir_name`, which is the folder name unless
    /// discovery had to disambiguate it.
    fn worktree_ref_at(&self, path: &std::path::Path) -> String {
        self.project
            .worktrees
            .iter()
            .find(|wt| wt.path == path)
            .map(|wt| wt.dir_name.clone())
            .unwrap_or_else(|| worktree::folder_name(path))
    }

    fn list_sessions(&self, filter: Option<&WorktreeRef>) -> Result<Value, OpError> {
        if let Some(filter) = filter {
            self.scope.worktree(filter)?;
        }
        if let Some(WorktreeRef::Named(name)) = filter {
            if !self.project.worktrees.iter().any(|wt| &wt.dir_name == name) {
                return Err(OpError::not_found(format!(
                    "no worktree \"{name}\" in this project"
                )));
            }
        }
        let sessions: Vec<Value> = self
            .project
            .sessions
            .iter()
            .filter(|s| self.scope.allows_session(s))
            .filter(|s| filter.is_none_or(|f| worktree_ref(s) == f.as_str()))
            .map(|s| self.session_row(s))
            .collect();
        Ok(json!({ "sessions": sessions }))
    }

    fn get_session(&self, session: SessionId) -> Result<Value, OpError> {
        let summary = self
            .project
            .sessions
            .iter()
            .find(|s| s.id == session)
            .ok_or_else(|| {
                OpError::not_found(format!("no session {} in this project", session.0))
            })?;
        self.scope.session(summary)?;
        let mut row = self.session_row(summary);
        if let WireLifecycle::Failed { reason, .. } = &summary.lifecycle {
            row["failure_reason"] = json!(reason);
        }
        Ok(row)
    }

    fn session_row(&self, s: &SessionSummary) -> Value {
        let mut row = json!({
            "ref": s.id.0.to_string(),
            "label": s.title.display(),
            "ai_cli": self.ai_cli(s),
            "lifecycle": lifecycle_name(&s.lifecycle),
            "activity": activity_name(&s.activity),
            "worktree": worktree_ref(s),
            "is_caller": Some(s.id) == self.caller,
        });
        // A session that was running when the daemon stopped, not running now: say why (#2479).
        if let Some(reason) = self.resume_skips.get(&s.id) {
            row["resume"] = json!(format!("skipped: {reason}"));
        }
        // The worktree's parent (spec 1857, FR-009); independent of `origin` below (FR-011).
        if let Some(dir) = &s.worktree_dir {
            insert_parent(&mut row, self.parents.get(dir));
        }
        // The session that started this one (feature 551, FR-013); both omitted when top-level.
        if let Some(origin) = &s.origin {
            row["origin"] = json!(origin.id.0.to_string());
            row["origin_state"] = json!(origin.status.as_str());
        }
        row
    }

    /// The CLI a session runs, or `regular_terminal` when its pane is a plain shell.
    fn ai_cli(&self, s: &SessionSummary) -> &'static str {
        match self.modes.get(&s.id) {
            Some(TerminalMode::Regular) => "regular_terminal",
            _ => s.provider.tool_name(),
        }
    }
}

/// A stored standing as the `depth` and `role` fields of a tool answer.
fn standing_json(standing: Standing) -> Value {
    json!({"depth": standing.depth().0, "role": standing.role()})
}

/// A path in the platform's native form (EC-17). Git prints Windows paths with forward slashes;
/// re-assembling the components joins them with the platform separator.
fn native(path: &std::path::Path) -> String {
    path.components()
        .collect::<std::path::PathBuf>()
        .display()
        .to_string()
}

fn worktree_ref(s: &SessionSummary) -> &str {
    s.worktree_dir.as_deref().unwrap_or(WorktreeRef::DEFAULT)
}

fn status_name(status: WorktreeStatus) -> &'static str {
    match status {
        WorktreeStatus::Clean => "clean",
        WorktreeStatus::Missing => "missing",
        WorktreeStatus::Locked => "locked",
        WorktreeStatus::Prunable => "prunable",
    }
}

pub fn lifecycle_name(lifecycle: &WireLifecycle) -> &'static str {
    match lifecycle {
        WireLifecycle::Idle => "idle",
        WireLifecycle::Starting => "starting",
        WireLifecycle::Running => "running",
        WireLifecycle::Restarting { .. } => "restarting",
        WireLifecycle::Failed { .. } => "failed",
        WireLifecycle::InterruptedResumable => "interrupted_resumable",
        WireLifecycle::WaitingForMemory => "waiting_for_memory",
    }
}

fn activity_name(activity: &ActivitySignal) -> &'static str {
    match activity {
        ActivitySignal::Unknown => "unknown",
        ActivitySignal::Working => "working",
        ActivitySignal::AwaitingInput => "awaiting_input",
        ActivitySignal::Ended { .. } => "ended",
    }
}

#[cfg(test)]
mod parent_target_tests {
    use super::*;

    fn sid(n: u128) -> SessionId {
        SessionId::from_uuid(uuid::Uuid::from_u128(n))
    }

    const RUNNING: WireLifecycle = WireLifecycle::Running;
    const IDLE: WireLifecycle = WireLifecycle::Idle;

    /// Spec 1945 D4, research R3: the first `Running` session of the parent worktree in catalog
    /// order; sessions elsewhere and sessions not running are skipped.
    #[test]
    fn the_first_running_session_of_the_parent_worktree_in_catalog_order() {
        let sessions = [
            (sid(1), Some("P"), &IDLE),
            (sid(2), Some("other"), &RUNNING),
            (sid(3), None, &RUNNING),
            (sid(4), Some("P"), &RUNNING),
            (sid(5), Some("P"), &RUNNING),
        ];
        assert_eq!(parent_target(sessions, Some("P")), Some(sid(4)));
        assert_eq!(
            parent_target(sessions, Some("P")),
            parent_target(sessions, Some("P")),
            "the same session every time"
        );
        assert_eq!(parent_target(sessions, None), Some(sid(3)), "default");
    }

    #[test]
    fn a_parent_with_no_running_session_has_no_target() {
        let failed = WireLifecycle::InterruptedResumable;
        let sessions = [(sid(1), Some("P"), &IDLE), (sid(2), Some("P"), &failed)];
        assert_eq!(parent_target(sessions, Some("P")), None);
        assert_eq!(parent_target(sessions, None), None);
    }
}

#[cfg(test)]
mod unless_hung_up_tests {
    use super::*;

    /// #2466: the user answered, then the agent hung up before the call task ran again. The
    /// answer stands, so an accepted removal still runs. Repeated because an unordered race
    /// loses only about half the time.
    #[tokio::test]
    async fn an_answer_given_before_the_hangup_wins() {
        let hangup = CancellationToken::new();
        hangup.cancel();
        for _ in 0..64 {
            let outcome =
                unless_hung_up(std::future::ready(ConfirmOutcome::Allowed), &hangup).await;
            assert!(matches!(outcome, ConfirmOutcome::Allowed), "{outcome:?}");
        }
    }

    #[tokio::test]
    async fn a_hangup_with_no_answer_abandons_the_request() {
        let hangup = CancellationToken::new();
        hangup.cancel();
        let outcome = unless_hung_up(std::future::pending(), &hangup).await;
        assert!(matches!(outcome, ConfirmOutcome::Abandoned), "{outcome:?}");
    }
}

#[cfg(test)]
mod lifecycle_name_tests {
    use super::*;

    /// #2383: the waiting lifecycle has its own name in the MCP session rows.
    #[test]
    fn a_session_waiting_for_memory_is_named_so() {
        assert_eq!(
            lifecycle_name(&WireLifecycle::WaitingForMemory),
            "waiting_for_memory"
        );
        assert_eq!(lifecycle_name(&WireLifecycle::Running), "running");
    }
}

/// Spec 1727, research R5: a requester from another daemon reads a project by its identity.
#[cfg(test)]
mod requester_tests {
    use super::*;
    use crate::platform::catalog::Catalog;
    use micold_core::platform::settings::JsonFileSettingsStore;
    use micold_core::sessions::session::{Session, SessionLabel};
    use micold_core::workspaces::project::{Availability, Project};
    use micold_core::workspaces::store::FakeProjectStore;
    use micold_core::workspaces::workspace::Workspace;

    fn sid(n: u128) -> SessionId {
        SessionId::from_uuid(uuid::Uuid::from_u128(n))
    }

    fn session(n: u128, worktree: Option<&str>) -> Session {
        let location = match worktree {
            Some(dir) => SessionLocation::Worktree(dir.to_string()),
            None => SessionLocation::Default,
        };
        Session::restored(
            sid(n),
            location,
            SessionLabel::Pending,
            TerminalMode::AiCli,
            AiCli::ClaudeCode,
        )
    }

    /// One non-git project holding `sessions`.
    fn state_with(sessions: Vec<Session>) -> (DaemonState, tempfile::TempDir, tempfile::TempDir) {
        let project = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        let path = project.path().to_path_buf();
        let workspace = Workspace {
            active: Some(path.clone()),
            projects: vec![Project::new(path.clone(), false, Availability::Available)],
            sessions: BTreeMap::from([(path, sessions)]),
            ..Default::default()
        };
        let catalog = Catalog::load(
            Box::new(FakeProjectStore::loaded(workspace)),
            Box::new(JsonFileSettingsStore::at(
                store.path().join("settings.json"),
            )),
        );
        (DaemonState::new(catalog), project, store)
    }

    fn remote(state: &DaemonState) -> Requester {
        Requester::Remote {
            daemon: WireDaemonId::new("peer").unwrap(),
            identity: state.catalog_snapshot().projects[0].identity.clone(),
        }
    }

    fn unknown() -> Requester {
        Requester::Remote {
            daemon: WireDaemonId::new("peer").unwrap(),
            identity: ProjectIdentity::new("override:nowhere").unwrap(),
        }
    }

    #[test]
    fn a_remote_requester_sees_the_projects_sessions_and_none_is_its_own() {
        let (state, _p, _s) = state_with(vec![session(1, None), session(2, Some("x"))]);
        let out = read_sessions(&state, &remote(&state), None).unwrap();
        let rows = out["sessions"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r["is_caller"] == false));
        let one = read_get_session(&state, &remote(&state), SessionRef(sid(2).0)).unwrap();
        assert_eq!(one["is_caller"], false);
    }

    #[test]
    fn a_remote_requester_is_not_narrowed_by_a_neighbourhood() {
        let (state, _p, _s) = state_with(vec![session(1, Some("mine")), session(2, Some("far"))]);
        let wts = |v: &Value| -> Vec<String> {
            v["sessions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["worktree"].as_str().unwrap().to_string())
                .collect()
        };
        let all = read_sessions(&state, &remote(&state), None).unwrap();
        assert_eq!(wts(&all), ["mine", "far"]);
        let worktrees = read_worktrees(&state, &remote(&state), None).unwrap();
        assert_eq!(worktrees["worktrees"][0]["ref"], "default");
    }

    #[test]
    fn a_remote_requester_with_an_unknown_identity_gets_not_found() {
        let (state, _p, _s) = state_with(vec![session(1, None)]);
        let category = |r: Result<Value, OpError>| r.unwrap_err().category;
        assert_eq!(
            category(read_sessions(&state, &unknown(), None)),
            ErrorCategory::NotFound
        );
        assert_eq!(
            category(read_worktrees(&state, &unknown(), None)),
            ErrorCategory::NotFound
        );
        assert_eq!(
            category(read_get_session(&state, &unknown(), SessionRef(sid(1).0))),
            ErrorCategory::NotFound
        );
        let lines = LineCount::DEFAULT;
        assert_eq!(
            category(read_output(&state, &unknown(), SessionRef(sid(1).0), lines)),
            ErrorCategory::NotFound
        );
    }

    #[test]
    fn whoami_is_for_a_local_requester_only() {
        let (state, _p, _s) = state_with(vec![session(1, None)]);
        let err = read_call(&state, &remote(&state), Operation::Whoami).unwrap_err();
        assert_eq!(err.category, ErrorCategory::InvalidInput);
    }

    // Spec 1727, T015: the tools over a fake gateway.
    use crate::platform::mcp::peer::FakeGateway;
    use micold_core::platform::mcp::peer::{JsonBlob, PeerError, PeerReply};
    use micold_core::platform::protocol::routing::{MissingDaemon, MissingReason};

    fn fake(answers: Vec<Result<PeerReply, PeerError>>) -> FakeGateway {
        FakeGateway {
            own: WireDaemonId::new("a").unwrap(),
            answers: std::sync::Mutex::new(answers),
            seen: std::sync::Mutex::new(Vec::new()),
        }
    }

    fn rows(value: Value, missing: Vec<MissingDaemon>) -> Result<PeerReply, PeerError> {
        Ok(PeerReply::Rows {
            rows: JsonBlob::new(&value),
            unreachable: missing,
        })
    }

    #[tokio::test]
    async fn listed_rows_are_merged_qualified_and_name_the_daemons_not_asked() {
        let (state, _p, _s) = state_with(vec![session(1, None)]);
        let gateway = fake(vec![rows(
            json!([{ "ref": "b:s9", "daemon": "b" }]),
            vec![MissingDaemon {
                daemon: WireDaemonId::new("c").unwrap(),
                reason: MissingReason::Offline,
            }],
        )]);
        let local = json!({ "sessions": [{ "ref": "s1" }] });
        let out = merge_session_rows(&Arc::new(state), sid(1), &gateway, &json!({}), local).await;
        assert_eq!(out["sessions"][0]["ref"], "a:s1");
        assert_eq!(out["sessions"][0]["daemon"], "a");
        assert_eq!(out["sessions"][1]["ref"], "b:s9");
        assert_eq!(out["unreachable"][0]["daemon"], "c");
    }

    #[test]
    fn a_ref_with_this_daemons_prefix_goes_back_to_any_tool_in_local_form() {
        let own = WireDaemonId::new("a").unwrap();
        let mut own_ref = json!({ "session": "a:abc" });
        strip_own_prefix(&mut own_ref, &own);
        assert_eq!(own_ref["session"], "abc");
        let mut foreign = json!({ "session": "b:abc" });
        strip_own_prefix(&mut foreign, &own);
        assert_eq!(foreign["session"], "b:abc");
    }

    #[tokio::test]
    async fn a_list_with_a_gateway_always_holds_the_unreachable_array() {
        let (state, _p, _s) = state_with(vec![session(1, None)]);
        let gateway = fake(vec![rows(json!([]), Vec::new())]);
        let local = json!({ "sessions": [] });
        let out = merge_session_rows(&Arc::new(state), sid(1), &gateway, &json!({}), local).await;
        assert_eq!(out["unreachable"], json!([]));
    }

    #[tokio::test]
    async fn a_qualified_read_is_asked_through_the_gateway_and_comes_back_unchanged() {
        let (state, _p, _s) = state_with(vec![session(1, None)]);
        let state = Arc::new(state);
        let row = json!({ "ref": "b:s2", "daemon": "b" });
        let gateway = fake(vec![Ok(PeerReply::Value(JsonBlob::new(&row)))]);
        let mut args = json!({ "session": "b:s2" });
        let done = peer_read(&state, sid(1), &gateway, "get_session", &mut args).await;
        assert_eq!(done.unwrap().unwrap(), row);
        assert_eq!(gateway.seen.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn an_unqualified_or_own_prefixed_ref_stays_local() {
        let (state, _p, _s) = state_with(vec![session(1, None)]);
        let state = Arc::new(state);
        let gateway = fake(Vec::new());
        let id = sid(2).0.to_string();
        let mut plain = json!({ "session": id });
        assert!(
            peer_read(&state, sid(1), &gateway, "get_session", &mut plain)
                .await
                .is_none()
        );
        let mut own = json!({ "session": format!("a:{id}") });
        assert!(peer_read(&state, sid(1), &gateway, "get_session", &mut own)
            .await
            .is_none());
        assert_eq!(own["session"], id.as_str(), "own prefix is dropped");
        assert!(gateway.seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_session_the_orchestrator_cannot_find_is_not_found() {
        let (state, _p, _s) = state_with(vec![session(1, None)]);
        let state = Arc::new(state);
        let gateway = fake(vec![Err(PeerError {
            category: ErrorCategory::NotFound,
            message: "no such session".into(),
            daemon: None,
        })]);
        let mut args = json!({ "session": "zz:s2" });
        let done = peer_read(&state, sid(1), &gateway, "get_session", &mut args).await;
        assert_eq!(done.unwrap().unwrap_err().category, ErrorCategory::NotFound);
    }

    /// #2823: with no answer from the orchestrator a coordinator still starts a session of its own
    /// project, which this daemon holds; for any other session, a worker's, the call fails.
    #[tokio::test]
    async fn an_unreachable_orchestrator_leaves_a_session_of_the_own_project_to_this_daemon() {
        let mut me = session(1, None);
        me.standing = Some(micold_core::workspaces::depth::Standing::coordinator_area());
        let (state, _p, _s) = state_with(vec![me, session(2, None)]);
        let state = Arc::new(state);
        // The link went away with the call: its queue has no reader.
        let (out, _) = tokio::sync::mpsc::channel(1);
        let gateway =
            crate::platform::mcp::peer::LinkGateway::new(WireDaemonId::new("a").unwrap(), out);
        let route = |tool: &'static str, target: u128| {
            let (state, gateway) = (Arc::clone(&state), Arc::clone(&gateway));
            async move {
                let args = json!({ "session": sid(target).0.to_string() });
                coordinator_route(&state, sid(1), &*gateway, tool, &args).await
            }
        };
        assert!(route("start_session", 2).await.is_none());
        let worker = route("start_session", 3).await.expect("not started here");
        assert_eq!(worker.unwrap_err().category, ErrorCategory::ServiceError);
        assert!(route("get_session", 2).await.unwrap().is_err());
    }
}

#[cfg(test)]
mod coordinator_route_tests {
    use super::*;

    /// A refusal code with a table row keeps its code and category; an unknown one is a service
    /// error. The message names no daemon.
    #[test]
    fn an_orchestrator_refusal_keeps_its_row() {
        let known = coordinator_failure("project_not_assigned", "p".into());
        assert_eq!(known.code, Some("project_not_assigned"));
        assert_eq!(known.category, ErrorCategory::RefusedByPolicy);
        let unknown = coordinator_failure("mystery", "x".into());
        assert_eq!(unknown.code, None);
        assert_eq!(unknown.category, ErrorCategory::ServiceError);
    }
}
